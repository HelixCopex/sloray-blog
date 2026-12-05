//! Friend-link applications: admin reviews a queue; the decision stays in content APIs.
use std::{fmt::Write, path::Path, time::Duration};

use axum::{
    body::Bytes,
    http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use chrono::Duration as TimeSpan;
use sloray_content::{
    Actor,
    friend_requests::{self, FriendRequestList, RequestStatus, ReviewRequest},
};

use super::public_shell::{PageView, PublicChrome, PublicShell};
use crate::{html::escape, routes::session, state::AppState};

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
        let after = get("after").and_then(|value| uuid::Uuid::parse_str(value).ok());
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
                );
                return self.render(
                    &self.unavailable,
                    &chrome,
                    headers,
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
        let (chrome, _) = tokio::join!(PublicChrome::load_admin(state, user.id), async {});
        let mut problem: Option<(StatusCode, String)> = None;
        if *method == Method::POST {
            match self
                .review(
                    state,
                    &chrome,
                    headers,
                    &user.display_name,
                    actor,
                    &csrf,
                    &body,
                    status,
                    after,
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
        let body = body_html(status, problem, list.as_ref(), result.as_deref(), &csrf);
        self.render(
            &self.allowed,
            &chrome,
            headers,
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
        name: &str,
        actor: Actor,
        csrf: &str,
        body: &[u8],
        status: RequestStatus,
        after: Option<uuid::Uuid>,
    ) -> Result<Option<Response>, (StatusCode, String)> {
        let form: Vec<(String, String)> = url::form_urlencoded::parse(body).into_owned().collect();
        let field = |key: &str| {
            form.iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.as_str())
        };
        let token = field("csrf_token").unwrap_or_default();
        if csrf.len() != 64 || !sloray_auth::constant_time_eq(csrf.as_bytes(), token.as_bytes()) {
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
        let generating = match updated {
            Some((page, version)) => {
                let budget = Duration::from_millis(state.config().await.render_wait_ms);
                !matches!(
                    sloray_content::render_queue::wait_for(
                        &db,
                        "page",
                        page,
                        Some(version),
                        budget
                    )
                    .await,
                    Ok(true)
                )
            }
            None => false,
        };
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("status", status_str(status));
        if let Some(cursor) = after {
            query.append_pair("after", &cursor.to_string());
        }
        query.append_pair("result", if generating { "generating" } else { outcome });
        let mut response =
            chrome.response(StatusCode::SEE_OTHER, String::new(), "no-store", headers);
        if let Ok(location) = format!("/admin/friend-requests?{}", query.finish()).parse() {
            response.headers_mut().insert(header::LOCATION, location);
        }
        let _ = name;
        Ok(Some(response))
    }

    fn render(
        &self,
        template: &PublicShell,
        chrome: &PublicChrome,
        headers: &HeaderMap,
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
        chrome.response(
            status,
            template.render_admin(&page, chrome, name),
            "no-store",
            headers,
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

fn icon(name: &str) -> String {
    let name = escape(name);
    format!(
        r##"<svg class="icon" data-icon="{name}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{name}"></use></svg>"##
    )
}

fn body_html(
    status: RequestStatus,
    problem: Option<(StatusCode, String)>,
    list: Option<&FriendRequestList>,
    result: Option<&str>,
    csrf: &str,
) -> String {
    let mut body =
        String::from(r#"<nav class="filters" data-admin-friend-requests aria-label="筛选申请">"#);
    for (key, label) in [
        ("pending", "待审核"),
        ("approved", "已收录"),
        ("rejected", "已拒绝"),
    ] {
        let current = key == status_str(status);
        if current {
            let _ = write!(
                body,
                r##"<a data-admin-friend-requests href="?status={key}" aria-current="page">{}{label}</a>"##,
                icon("check")
            );
        } else {
            let _ = write!(
                body,
                r#"<a data-admin-friend-requests href="?status={key}">{label}</a>"#
            );
        }
    }
    body.push_str("</nav>");
    if let Some((_, message)) = &problem {
        let _ = write!(
            body,
            r#"<p role="alert" class="notice err">{}</p>"#,
            escape(message)
        );
    } else if result == Some("generating") {
        body.push_str(
            r#"<p role="status" class="notice ok">已收录，页面生成后会自动显示友链。</p>"#,
        );
    } else if result == Some("approve") {
        body.push_str(r#"<p role="status" class="notice ok">已收录，友链已显示在所选分组。</p>"#);
    } else if result == Some("reject") {
        body.push_str(r#"<p role="status" class="notice ok">已拒绝这条申请。</p>"#);
    }
    let empty = match status {
        RequestStatus::Pending => "暂无待审核的友链申请。",
        RequestStatus::Approved => "还没有通过审核的申请。",
        RequestStatus::Rejected => "还没有被拒绝的申请。",
    };
    match list {
        Some(list) if list.items.is_empty() => {
            let _ = write!(
                body,
                r#"<div class="empty" data-admin-friend-requests>{}<p>{empty}</p></div>"#,
                icon("groups")
            );
        }
        Some(list) => {
            body.push_str(r#"<ul class="requests" data-admin-friend-requests>"#);
            for item in &list.items {
                render_item(&mut body, item, status, csrf);
            }
            body.push_str("</ul>");
            if let Some(cursor) = list.next_after {
                let mut next = url::form_urlencoded::Serializer::new(String::new());
                next.append_pair("status", status_str(status));
                next.append_pair("after", &cursor.to_string());
                let _ = write!(
                    body,
                    r#"<a class="button-link outlined" href="?{}">下一页</a>"#,
                    escape(&next.finish())
                );
            }
        }
        None => {}
    }
    body
}

fn render_item(
    body: &mut String,
    item: &sloray_content::friend_requests::FriendRequest,
    status: RequestStatus,
    csrf: &str,
) {
    let name = escape(&item.name);
    let url = escape(&item.url);
    body.push_str("<li data-admin-friend-requests>");
    let _ = write!(
        body,
        r##"<div class="request-title" data-admin-friend-requests><span class="site-icon" data-admin-friend-requests>{}</span><div><h2 data-admin-friend-requests>{name}</h2><a data-admin-friend-requests href="{url}" target="_blank" rel="noopener noreferrer ugc">{url}{}</a></div></div>"##,
        icon("language"),
        icon("arrow_outward")
    );
    if !item.description.is_empty() {
        let _ = write!(body, "<p>{}</p>", escape(&item.description));
    }
    if let Some(avatar) = &item.avatar_url {
        let avatar = escape(avatar);
        let _ = write!(
            body,
            r#"<p class="avatar-url" data-admin-friend-requests>头像地址 · <a href="{avatar}" target="_blank" rel="noopener noreferrer ugc">{avatar}</a></p>"#
        );
    }
    let created = item
        .created_at
        .checked_add_signed(TimeSpan::hours(8))
        .unwrap_or(item.created_at);
    let _ = write!(
        body,
        r#"<div class="origin" data-admin-friend-requests><a href="/admin/pages/{}">{}</a><time datetime="{}">{}</time></div>"#,
        item.page_id,
        escape(&item.page_title),
        item.created_at.to_rfc3339(),
        created.format("%Y/%-m/%-d")
    );
    if matches!(status, RequestStatus::Pending) {
        let groups = item.groups.items();
        body.push_str(
            r#"<form data-admin-friend-requests method="post" action="/admin/friend-requests">"#,
        );
        let _ = write!(
            body,
            r#"<input type="hidden" name="id" value="{}" /><input type="hidden" name="version" value="{}" /><input type="hidden" name="csrf_token" value="{}" />"#,
            item.id,
            item.page_version,
            escape(csrf)
        );
        if groups.is_empty() {
            body.push_str(
                r#"<p class="hint">请在该页面保留申请入口和有余位的友链分组，再发布页面。</p>"#,
            );
        } else {
            body.push_str(r#"<label data-admin-friend-requests>收录到<select data-admin-friend-requests name="group">"#);
            for group in groups {
                let _ = write!(
                    body,
                    r#"<option value="{}">{}</option>"#,
                    group.index,
                    escape(&group.title)
                );
            }
            body.push_str("</select></label>");
        }
        let _ = write!(
            body,
            r##"<div class="actions" data-admin-friend-requests><button class="filled" name="decision" value="approve"{}>{}收录</button><button class="outlined" name="decision" value="reject">{}拒绝</button></div>"##,
            if groups.is_empty() { " disabled" } else { "" },
            icon("check"),
            icon("close")
        );
        body.push_str("</form>");
    }
    body.push_str("</li>");
}
