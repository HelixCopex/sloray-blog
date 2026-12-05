//! Owner account settings: avatar preference and credential change.
use std::{fmt::Write, path::Path};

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
use crate::{html::escape, routes::session, state::AppState};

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
            Ok(Some(user)) => user,
            Ok(None) => return redirect_login(),
            Err(error) => {
                tracing::warn!(%error, "account session unavailable");
                let mut chrome = PublicChrome::load_admin_guest(state).await;
                chrome.session = None;
                return self.render(
                    &self.unavailable,
                    &chrome,
                    headers,
                    "",
                    String::new(),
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
            if csrf.len() != 64
                || !sloray_auth::constant_time_eq(
                    csrf.as_bytes(),
                    field("csrf_token").unwrap_or_default().as_bytes(),
                )
            {
                return (
                    StatusCode::FORBIDDEN,
                    [(header::CACHE_CONTROL, "no-store")],
                    "权限不足",
                )
                    .into_response();
            }
            match field("section").as_deref() {
                Some("password") => match change_password(state, &user, field).await {
                    Ok(()) => return password_redirect(state).await,
                    Err(problem) => error = Some(problem),
                },
                Some("avatar") => match save_avatar(state, &user, field).await {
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
                        draft = Some(form.clone());
                        error = Some(problem);
                    }
                },
                _ => error = Some((StatusCode::BAD_REQUEST, "无法识别提交的表单。".into())),
            }
        }
        let (avatar, avatar_error) = load_avatar(state, user.id).await;
        let status = error.as_ref().map_or(StatusCode::OK, |(code, _)| *code);
        let page = page_body(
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
            headers,
            &user.display_name,
            page,
            status,
        )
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
            title: "账号设置".into(),
            description: None,
            canonical_path: "/admin/users".into(),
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

async fn change_password(
    state: &AppState,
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
    if let Err(message) = input.validate() {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, message));
    }
    let db = state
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
    state: &AppState,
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
    let mut choice = AvatarChoice { source, identifier };
    let url = choice
        .provider_url()
        .map_err(|message| (StatusCode::UNPROCESSABLE_ENTITY, message))?;
    let image =
        match url {
            Some(url) => Some(sloray_media::avatars::owner_thumbnail(&url).await.map_err(
                |error| {
                    tracing::warn!(%error, "avatar thumbnail failed");
                    (StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE.to_string())
                },
            )?),
            None => None,
        };
    let db = state
        .db()
        .await
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE.to_string()))?;
    profile::save(&db, user.id, choice, image)
        .await
        .map_err(|error| {
            tracing::warn!(%error, "avatar save failed");
            (StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE.to_string())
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

fn icon(name: &str) -> String {
    let name = escape(name);
    format!(
        r##"<svg class="icon" data-icon="{name}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{name}"></use></svg>"##
    )
}

fn page_body(
    user: &sloray_store::entity::users::Model,
    csrf: &str,
    avatar: Option<&AccountAvatar>,
    avatar_error: Option<&str>,
    error: Option<&str>,
    saved: bool,
    draft: Option<&[(String, String)]>,
) -> String {
    let mut body = String::new();
    if let Some(error) = error {
        let _ = write!(
            body,
            r#"<p class="notice err" role="alert">{}</p>"#,
            escape(error)
        );
    } else if saved {
        body.push_str(r#"<p class="notice ok" role="status">头像已保存。</p>"#);
    }
    body.push_str(r#"<div class="account-panels">"#);
    render_avatar_section(&mut body, user, csrf, avatar, avatar_error, draft);
    render_password_section(&mut body, user, csrf);
    body.push_str("</div>");
    body
}

fn render_avatar_section(
    body: &mut String,
    user: &sloray_store::entity::users::Model,
    csrf: &str,
    avatar: Option<&AccountAvatar>,
    avatar_error: Option<&str>,
    draft: Option<&[(String, String)]>,
) {
    let first = user
        .display_name
        .chars()
        .next()
        .map(String::from)
        .unwrap_or_default();
    body.push_str(r#"<section class="account-panel" aria-labelledby="avatar-heading"><h2 id="avatar-heading">个人头像</h2><div class="account-identity"><span class="account-avatar" aria-hidden="true">"#);
    body.push_str(&escape(&first));
    if avatar.is_some_and(|a| a.has_avatar) {
        let _ = write!(
            body,
            r#"<img width="64" height="64" alt="" data-account-image src="{AVATAR_IMAGE}" /></span>"#
        );
    } else {
        body.push_str(r#"<img width="64" height="64" alt="" data-account-image hidden /></span>"#);
    }
    let _ = write!(
        body,
        r#"<div><strong>{}</strong><p>{}</p></div></div>"#,
        escape(&user.display_name),
        escape(&user.email)
    );
    if let Some(error) = avatar_error {
        let _ = write!(
            body,
            r#"<p class="notice err" role="alert">{}</p>"#,
            escape(error)
        );
    }
    if let Some(avatar) = avatar {
        let selected = draft
            .and_then(|form| {
                form.iter()
                    .find(|(k, _)| k == "source")
                    .map(|(_, v)| v.as_str())
            })
            .unwrap_or_else(|| source_str(avatar.source));
        let _ = write!(
            body,
            r#"<form method="post" action="/admin/users" id="account-avatar" aria-labelledby="avatar-heading"><input type="hidden" name="csrf_token" value="{}" /><input type="hidden" name="section" value="avatar" /><fieldset class="avatar-options"><legend>评论头像来源</legend>"#,
            escape(csrf)
        );
        for option in &OPTIONS {
            render_option(body, option, avatar, selected, draft);
        }
        let _ = write!(
            body,
            r###"</fieldset><button type="submit" class="filled">{}保存头像</button></form>"###,
            icon("save")
        );
    }
    body.push_str("</section>");
}

fn render_option(
    body: &mut String,
    option: &AvatarOption,
    avatar: &AccountAvatar,
    selected: &str,
    draft: Option<&[(String, String)]>,
) {
    let source = source_str(option.source);
    body.push_str(r#"<div class="avatar-option"><label class="avatar-choice">"#);
    let _ = write!(
        body,
        r#"<input type="radio" name="source" value="{source}"{} required />"#,
        if selected == source { " checked" } else { "" }
    );
    let _ = write!(body, r#"<span>{}"#, escape(option.name));
    if let Some(hint) = option.hint {
        let _ = write!(body, "<small>{}</small>", escape(hint));
    }
    body.push_str("</span></label>");
    if let Some(link) = option.link {
        let _ = write!(
            body,
            r##"<a class="button-link text source-site" href="{link}" target="_blank" rel="noopener noreferrer" aria-label="打开 {} 官网（新标签页）">官网{}</a>"##,
            escape(option.name),
            icon("arrow_outward")
        );
    }
    if let Some(label) = option.field {
        let value = draft
            .and_then(|form| {
                form.iter()
                    .find(|(k, _)| k == source)
                    .map(|(_, v)| v.as_str())
            })
            .map(str::to_string)
            .unwrap_or_else(|| {
                if source_str(avatar.source) == source {
                    avatar.identifier.clone()
                } else {
                    String::new()
                }
            });
        let mode = option.mode.unwrap_or("text");
        let _ = write!(
            body,
            r#"<div class="source-fields"><label for="avatar-{source}">{}</label><input id="avatar-{source}" name="{source}" type="text" inputmode="{mode}" autocapitalize="off" spellcheck="false" maxlength="254" value="{}" /></div>"#,
            escape(label),
            escape(&value)
        );
    }
    body.push_str("</div>");
}

fn render_password_section(
    body: &mut String,
    user: &sloray_store::entity::users::Model,
    csrf: &str,
) {
    let _ = write!(
        body,
        r#"<section class="account-panel" aria-labelledby="password-heading"><h2 id="password-heading">修改密码</h2><p class="account-help">修改后，所有已登录设备都需要使用新密码重新登录。</p><form method="post" action="/admin/users" id="account-password" aria-labelledby="password-heading"><input type="hidden" name="csrf_token" value="{}" /><input type="hidden" name="section" value="password" /><input type="text" autocomplete="username" value="{}" hidden /><label for="current-password">当前密码</label><input id="current-password" type="password" name="current_password" autocomplete="current-password" required maxlength="1024" /><label for="new-password">新密码</label><input id="new-password" type="password" name="new_password" autocomplete="new-password" required minlength="8" maxlength="1024" aria-describedby="password-length" /><p class="hint" id="password-length">至少 8 个字符。</p><label for="confirm-password">确认新密码</label><input id="confirm-password" type="password" name="confirm_password" autocomplete="new-password" required maxlength="1024" /><label class="show-passwords" hidden><input type="checkbox" data-show-passwords />显示密码</label><button type="submit" class="filled">更新密码</button></form></section>"#,
        escape(csrf),
        escape(&user.email)
    );
}
