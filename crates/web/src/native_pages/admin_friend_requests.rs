//! Friend-link applications: admin reviews a queue; the decision stays in content APIs.
use std::path::Path;

use axum::{
    body::Bytes,
    http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use sloray_content::{
    Actor,
    friend_requests::{self, RequestStatus, ReviewRequest},
};

use super::public_shell::{PageView, PublicChrome, PublicShell};
use crate::{
    routes::{rendering::after_save, session},
    state::AppState,
};

mod markup;

use markup::body_html;

const UNAVAILABLE: &str = "审核服务暂时不可用，请稍后重试。";

pub(crate) struct AdminFriendRequestsShell {
    allowed: PublicShell,
    unavailable: PublicShell,
}

impl AdminFriendRequestsShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        Ok(Self {
            allowed: PublicShell::load_admin(
                dir,
                "admin-friend-requests.html",
                "<!--sl:slot:admin-friend-requests-body-->",
            )?,
            unavailable: PublicShell::load_admin(
                dir,
                "admin-friend-requests-unavailable.html",
                "<!--sl:slot:admin-friend-requests-body-->",
            )?,
        })
    }

    pub(crate) async fn respond(
        &self,
        state: &AppState,
        uri: &Uri,
        headers: &HeaderMap,
        method: &Method,
        body: Bytes,
    ) -> Response {
        if !matches!(*method, Method::GET | Method::HEAD | Method::POST) {
            return (
                StatusCode::METHOD_NOT_ALLOWED,
                [(header::ALLOW, "GET, HEAD, POST")],
            )
                .into_response();
        }
        let params: Vec<_> =
            url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes()).collect();
        let get = |name: &str| {
            params
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_ref())
        };
        let status = match get("status") {
            Some("approved") => RequestStatus::Approved,
            Some("rejected") => RequestStatus::Rejected,
            _ => RequestStatus::Pending,
        };
        // The browser's action/redirect keeps the raw cursor; the content list
        // only understands a parsed UUID.
        let after_param = get("after")
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let after = after_param
            .as_deref()
            .and_then(|value| uuid::Uuid::parse_str(value).ok());
        let form_action = action_query(status, after_param.as_deref());
        let user = match session::optional_user(state, headers).await {
            Ok(Some(user)) if user.is_admin() => user,
            Ok(Some(_)) => {
                return (
                    StatusCode::FORBIDDEN,
                    [(header::CACHE_CONTROL, "no-store")],
                    "只有管理员可以审核友链。",
                )
                    .into_response();
            }
            Ok(None) => {
                let chrome = PublicChrome::load_admin_redirect(state).await;
                let mut response =
                    chrome.response(StatusCode::FOUND, String::new(), "no-store", headers);
                response
                    .headers_mut()
                    .insert(header::LOCATION, HeaderValue::from_static("/login"));
                return response;
            }
            Err(error) => {
                tracing::warn!(%error, "friend request session unavailable");
                let mut chrome = PublicChrome::load_admin_guest(state).await;
                chrome.session = None;
                let body = body_html(
                    status,
                    Some((StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE.into())),
                    None,
                    None,
                    "",
                    &form_action,
                );
                return self.render(
                    &self.unavailable,
                    &chrome,
                    None,
                    "",
                    body,
                    StatusCode::SERVICE_UNAVAILABLE,
                );
            }
        };
        let actor = Actor {
            id: user.id,
            admin: true,
        };
        let csrf = session::csrf_token(headers);
        let chrome = PublicChrome::load_admin(state, user.id).await;
        let mut problem: Option<(StatusCode, String)> = None;
        if *method == Method::POST {
            match self
                .review(
                    state,
                    &chrome,
                    headers,
                    actor,
                    &csrf,
                    &body,
                    status,
                    after_param.as_deref(),
                )
                .await
            {
                Ok(Some(response)) => return response,
                Ok(None) => {}
                Err(problem_state) => problem = Some(problem_state),
            }
        }
        let result = get("result").map(str::to_string);
        let listing = match state.db().await {
            Ok(db) => friend_requests::list(&db, actor, status, after)
                .await
                .map_err(|error| {
                    tracing::warn!(%error, "friend request list unavailable");
                    (
                        StatusCode::SERVICE_UNAVAILABLE,
                        "申请列表暂时不可用。".to_string(),
                    )
                }),
            Err(error) => Err((error.into_response().status(), UNAVAILABLE.to_string())),
        };
        let (code, list) = match listing {
            Ok(list) => (
                problem.as_ref().map_or(StatusCode::OK, |(code, _)| *code),
                Some(list),
            ),
            Err(error) => {
                problem = Some(error);
                (
                    problem
                        .as_ref()
                        .map_or(StatusCode::SERVICE_UNAVAILABLE, |(code, _)| *code),
                    None,
                )
            }
        };
        let body = body_html(
            status,
            problem,
            list.as_ref(),
            result.as_deref(),
            &csrf,
            &form_action,
        );
        self.render(
            &self.allowed,
            &chrome,
            Some(&csrf),
            &user.display_name,
            body,
            code,
        )
    }

    #[allow(clippy::too_many_arguments)]
    async fn review(
        &self,
        state: &AppState,
        chrome: &PublicChrome,
        headers: &HeaderMap,
        actor: Actor,
        csrf: &str,
        body: &[u8],
        status: RequestStatus,
        after: Option<&str>,
    ) -> Result<Option<Response>, (StatusCode, String)> {
        let form: Vec<(String, String)> = url::form_urlencoded::parse(body).into_owned().collect();
        let field = |key: &str| {
            form.iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.as_str())
        };
        let token = field("csrf_token").unwrap_or_default();
        // The cookie is authoritative: a token generated during the first GET
        // is not valid until that response has actually set the cookie.
        if session::verify_form_csrf(headers, token).is_err() {
            return Err((StatusCode::FORBIDDEN, "权限不足".into()));
        }
        let Some(id) = valid_id(field("id").unwrap_or_default()) else {
            return Err((StatusCode::BAD_REQUEST, "申请标识无效。".into()));
        };
        let decision = match field("decision") {
            Some("approve") => {
                let block_index = field("group")
                    .and_then(|value| value.parse::<usize>().ok())
                    .ok_or((StatusCode::BAD_REQUEST, "请选择审核操作。".into()))?;
                let page_version = field("version")
                    .and_then(|value| value.parse::<i32>().ok())
                    .ok_or((StatusCode::BAD_REQUEST, "申请标识无效。".into()))?;
                ReviewRequest::Approve {
                    page_version,
                    block_index,
                }
            }
            Some("reject") => ReviewRequest::Reject,
            _ => return Err((StatusCode::BAD_REQUEST, "请选择审核操作。".into())),
        };
        let outcome = status_result(&decision);
        let db = state
            .db()
            .await
            .map_err(|error| (error.into_response().status(), UNAVAILABLE.to_string()))?;
        let updated = friend_requests::review(&db, actor, id, decision)
            .await
            .map_err(content_problem)?;
        // The shared helper never turns a committed review into an error and
        // reports a pending render exactly like the content API does.
        let generating = match updated {
            Some((page, version)) => after_save(state, &db, "page", page, Some(version))
                .await
                .is_pending(),
            None => false,
        };
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("status", status_str(status));
        if let Some(cursor) = after {
            query.append_pair("after", cursor);
        }
        query.append_pair("result", if generating { "generating" } else { outcome });
        let mut response =
            chrome.response_with_csrf(StatusCode::SEE_OTHER, String::new(), "no-store", Some(csrf));
        if let Ok(location) = format!("/admin/friend-requests?{}", query.finish()).parse() {
            response.headers_mut().insert(header::LOCATION, location);
        }
        Ok(Some(response))
    }

    fn render(
        &self,
        template: &PublicShell,
        chrome: &PublicChrome,
        csrf: Option<&str>,
        name: &str,
        body: String,
        status: StatusCode,
    ) -> Response {
        let page = PageView {
            title: "友链申请".into(),
            description: None,
            canonical_path: "/admin/friend-requests".into(),
            body,
            status,
            dock_kind: "admin",
        };
        chrome.response_with_csrf(
            status,
            template.render_admin(&page, chrome, name),
            "no-store",
            csrf,
        )
    }
}

fn status_str(status: RequestStatus) -> &'static str {
    match status {
        RequestStatus::Pending => "pending",
        RequestStatus::Approved => "approved",
        RequestStatus::Rejected => "rejected",
    }
}

/// Legacy action/redirect query: keep the active filter and the raw `after`
/// cursor, but never the transient `result` notice.
fn action_query(status: RequestStatus, after: Option<&str>) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.append_pair("status", status_str(status));
    if let Some(after) = after {
        query.append_pair("after", after);
    }
    format!("/admin/friend-requests?{}", query.finish())
}

fn status_result(decision: &ReviewRequest) -> &'static str {
    match decision {
        ReviewRequest::Approve { .. } => "approve",
        ReviewRequest::Reject => "reject",
    }
}

fn content_problem(error: sloray_content::Error) -> (StatusCode, String) {
    use sloray_content::Error;
    match error {
        Error::Conflict => (
            StatusCode::CONFLICT,
            "页面、分组或申请已变更。请核对最新的待审列表后再操作。".into(),
        ),
        Error::Validation(message) => (StatusCode::UNPROCESSABLE_ENTITY, message),
        Error::NotFound => (StatusCode::NOT_FOUND, "申请不存在。".into()),
        Error::Forbidden => (StatusCode::FORBIDDEN, "只有管理员可以审核友链。".into()),
        Error::Database(_) => (StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE.into()),
    }
}

fn valid_id(id: &str) -> Option<uuid::Uuid> {
    (id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
        .then(|| uuid::Uuid::parse_str(id).ok())
        .flatten()
}
