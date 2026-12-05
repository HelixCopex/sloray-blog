//! Owner account settings: avatar preference and credential change.
mod form;

use std::{net::IpAddr, path::Path};

use axum::{
    body::Bytes,
    http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use sloray_auth::{
    accounts::{self, ChangePassword},
    profile::{self, AccountAvatar, AvatarChoice, AvatarSource},
};

use super::public_shell::{PageView, PublicChrome, PublicShell};
use crate::{
    AppError,
    routes::{protection::AccountWrite, session},
    state::AppState,
};

const AVATAR_IMAGE: &str = "/api/v1/admin/account/avatar/image";
const PASSWORD_MISMATCH: &str = "两次输入的新密码不一致。";
const UNAVAILABLE: &str = "账号服务暂时不可用，请稍后重试。";

struct AvatarOption {
    source: AvatarSource,
    name: &'static str,
    hint: Option<&'static str>,
    link: Option<&'static str>,
    field: Option<&'static str>,
    mode: Option<&'static str>,
}

const OPTIONS: [AvatarOption; 5] = [
    AvatarOption {
        source: AvatarSource::Auto,
        name: "自动匹配",
        hint: Some("使用登录邮箱匹配评论头像"),
        link: None,
        field: None,
        mode: None,
    },
    AvatarOption {
        source: AvatarSource::Initials,
        name: "昵称首字",
        hint: None,
        link: None,
        field: None,
        mode: None,
    },
    AvatarOption {
        source: AvatarSource::Cravatar,
        name: "Cravatar",
        hint: None,
        link: Some("https://cravatar.com/"),
        field: Some("Cravatar 邮箱"),
        mode: Some("email"),
    },
    AvatarOption {
        source: AvatarSource::Github,
        name: "GitHub",
        hint: None,
        link: Some("https://github.com/settings/profile"),
        field: Some("GitHub 用户名"),
        mode: Some("text"),
    },
    AvatarOption {
        source: AvatarSource::Qq,
        name: "QQ",
        hint: None,
        link: Some("https://im.qq.com/"),
        field: Some("QQ 号"),
        mode: Some("numeric"),
    },
];

pub(crate) struct AdminUsersShell {
    allowed: PublicShell,
    unavailable: PublicShell,
}

impl AdminUsersShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        Ok(Self {
            allowed: PublicShell::load_admin(
                dir,
                "admin-users.html",
                "<!--sl:slot:admin-users-body-->",
            )?,
            unavailable: PublicShell::load_admin(
                dir,
                "admin-users-unavailable.html",
                "<!--sl:slot:admin-users-body-->",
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
        peer: Option<IpAddr>,
    ) -> Response {
        if !matches!(*method, Method::GET | Method::HEAD | Method::POST) {
            return (
                StatusCode::METHOD_NOT_ALLOWED,
                [(header::ALLOW, "GET, HEAD, POST")],
            )
                .into_response();
        }
        let saved = url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes())
            .any(|(key, value)| key == "saved" && value == "avatar");
        let user = match session::optional_user(state, headers).await {
            Ok(Some(user)) if user.is_admin() => user,
            Ok(Some(_)) => {
                return (
                    StatusCode::FORBIDDEN,
                    [(header::CACHE_CONTROL, "no-store")],
                    "权限不足",
                )
                    .into_response();
            }
            Ok(None) => return redirect_login(),
            Err(error) => {
                tracing::warn!(%error, "account session unavailable");
                let mut chrome = PublicChrome::load_admin_guest(state).await;
                chrome.session = None;
                return self.render(
                    &self.unavailable,
                    &chrome,
                    None,
                    "",
                    format!(r#"<p class="notice err" role="alert">{UNAVAILABLE}</p>"#),
                    StatusCode::SERVICE_UNAVAILABLE,
                );
            }
        };
        let chrome = PublicChrome::load_admin(state, user.id).await;
        let csrf = session::csrf_token(headers);
        let mut error: Option<(StatusCode, String)> = None;
        let mut draft: Option<Vec<(String, String)>> = None;
        if *method == Method::POST {
            let form: Vec<(String, String)> =
                url::form_urlencoded::parse(&body).into_owned().collect();
            let field = |key: &str| {
                form.iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value.clone())
            };
            if session::verify_form_csrf(headers, &field("csrf_token").unwrap_or_default()).is_err()
            {
                return (
                    StatusCode::FORBIDDEN,
                    [(header::CACHE_CONTROL, "no-store")],
                    "权限不足",
                )
                    .into_response();
            }
            let write = WriteContext {
                state,
                headers,
                peer,
            };
            match field("section").as_deref() {
                Some("password") => match change_password(&write, &user, field).await {
                    Ok(()) => return password_redirect(state).await,
                    Err(problem) => error = Some(problem),
                },
                Some("avatar") => match save_avatar(&write, &user, field).await {
                    Ok(()) => {
                        let mut response = chrome.response(
                            StatusCode::SEE_OTHER,
                            String::new(),
                            "no-store",
                            headers,
                        );
                        response.headers_mut().insert(
                            header::LOCATION,
                            HeaderValue::from_static("/admin/users?saved=avatar"),
                        );
                        return response;
                    }
                    Err(problem) => {
                        draft = Some(
                            form.into_iter()
                                .filter(|(key, _)| {
                                    matches!(key.as_str(), "source" | "github" | "qq" | "cravatar")
                                })
                                .collect(),
                        );
                        error = Some(problem);
                    }
                },
                _ => error = Some((StatusCode::BAD_REQUEST, "无法识别提交的表单。".into())),
            }
        }
        let (avatar, avatar_error) = load_avatar(state, user.id).await;
        let status = if avatar_error.is_some() {
            StatusCode::SERVICE_UNAVAILABLE
        } else {
            error.as_ref().map_or(StatusCode::OK, |(code, _)| *code)
        };
        let page = form::page_body(
            &user,
            &csrf,
            avatar.as_ref(),
            avatar_error,
            error.as_ref().map(|(_, message)| message.as_str()),
            saved,
            draft.as_deref(),
        );
        self.render(
            &self.allowed,
            &chrome,
            Some(&csrf),
            &user.display_name,
            page,
            status,
        )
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
            title: "账号设置".into(),
            description: None,
            canonical_path: "/admin/users".into(),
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

async fn load_avatar(
    state: &AppState,
    id: uuid::Uuid,
) -> (Option<AccountAvatar>, Option<&'static str>) {
    match state.db().await {
        Ok(db) => match profile::read(&db, id).await {
            Ok(avatar) => (Some(avatar), None),
            Err(db_error) => {
                tracing::warn!(%db_error, "account avatar unavailable");
                (None, Some("暂时无法读取头像设置，请刷新页面重试。"))
            }
        },
        Err(_) => (None, Some("暂时无法读取头像设置，请刷新页面重试。")),
    }
}

fn redirect_login() -> Response {
    let mut response =
        (StatusCode::SEE_OTHER, [(header::CACHE_CONTROL, "no-store")]).into_response();
    response
        .headers_mut()
        .insert(header::LOCATION, HeaderValue::from_static("/login"));
    response
}

async fn password_redirect(state: &AppState) -> Response {
    let secure = sloray_auth::cookie_is_secure(state.config().await.public_site_url.as_deref());
    let mut response =
        (StatusCode::SEE_OTHER, [(header::CACHE_CONTROL, "no-store")]).into_response();
    response.headers_mut().insert(
        header::LOCATION,
        HeaderValue::from_static("/login?password=updated"),
    );
    if let Ok(cookie) = sloray_auth::clear_session_cookie(secure).parse() {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    response
}

struct WriteContext<'a> {
    state: &'a AppState,
    headers: &'a HeaderMap,
    peer: Option<IpAddr>,
}

impl WriteContext<'_> {
    async fn charge(&self, write: AccountWrite) -> Result<(), (StatusCode, String)> {
        write
            .enforce(self.state, self.headers, self.peer)
            .await
            .map_err(|error| match error {
                AppError::RateLimited => (StatusCode::TOO_MANY_REQUESTS, error.to_string()),
                other => {
                    tracing::warn!(%other, "account write limit unavailable");
                    (StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE.into())
                }
            })
    }
}

async fn change_password(
    write: &WriteContext<'_>,
    user: &sloray_store::entity::users::Model,
    field: impl Fn(&str) -> Option<String>,
) -> Result<(), (StatusCode, String)> {
    let current = field("current_password").unwrap_or_default().to_string();
    let new = field("new_password").unwrap_or_default().to_string();
    if new != field("confirm_password").unwrap_or_default() {
        return Err((StatusCode::BAD_REQUEST, PASSWORD_MISMATCH.into()));
    }
    let input = ChangePassword {
        current_password: current,
        new_password: new,
    };
    write.charge(AccountWrite::Credentials).await?;
    if let Err(message) = input.validate() {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, message));
    }
    let db = write
        .state
        .db()
        .await
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE.to_string()))?;
    match accounts::change_password(&db, user.clone(), input).await {
        Ok(true) => Ok(()),
        Ok(false) => Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "当前密码不正确，请重新输入".into(),
        )),
        Err(error) => {
            tracing::warn!(%error, "account password change failed");
            Err((StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE.into()))
        }
    }
}

async fn save_avatar(
    write: &WriteContext<'_>,
    user: &sloray_store::entity::users::Model,
    field: impl Fn(&str) -> Option<String>,
) -> Result<(), (StatusCode, String)> {
    let Some(source) = field("source").as_deref().and_then(source_from) else {
        return Err((StatusCode::BAD_REQUEST, "请选择头像来源。".into()));
    };
    let option = OPTIONS
        .iter()
        .find(|option| source_str(option.source) == source_str(source))
        .expect("known avatar source");
    let identifier = option.field.map_or_else(String::new, |_| {
        field(source_str(source))
            .unwrap_or_default()
            .trim()
            .to_string()
    });
    if option.field.is_some() && identifier.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("请填写{}。", option.field.unwrap_or("")),
        ));
    }
    write.charge(AccountWrite::Avatar).await?;
    let choice = AvatarChoice { source, identifier };
    crate::routes::users::persist_avatar(write.state, user.id, choice)
        .await
        .map_err(|error| match error {
            AppError::Validation(message) => (StatusCode::UNPROCESSABLE_ENTITY, message),
            other => {
                tracing::warn!(%other, "avatar save failed");
                (StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE.into())
            }
        })?;
    Ok(())
}

fn source_from(value: &str) -> Option<AvatarSource> {
    match value {
        "auto" => Some(AvatarSource::Auto),
        "initials" => Some(AvatarSource::Initials),
        "cravatar" => Some(AvatarSource::Cravatar),
        "github" => Some(AvatarSource::Github),
        "qq" => Some(AvatarSource::Qq),
        _ => None,
    }
}

fn source_str(source: AvatarSource) -> &'static str {
    match source {
        AvatarSource::Auto => "auto",
        AvatarSource::Initials => "initials",
        AvatarSource::Cravatar => "cravatar",
        AvatarSource::Github => "github",
        AvatarSource::Qq => "qq",
    }
}
