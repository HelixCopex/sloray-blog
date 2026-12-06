//! Settings page: public wrapper with typed, secret-free forms over existing APIs.
mod submit;

use std::{fmt::Write, path::Path};

use axum::{
    body::Bytes,
    http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use sloray_content::{
    Actor,
    site::{self, SiteIdentity},
};

use super::{
    public_shell::{PageView, PublicChrome, PublicShell},
    template::Template,
};
use crate::{html::escape, routes::session, state::AppState};

const CONFLICT: &str = "设置保存冲突。请记下需要保留的更改，稍后刷新页面，核对最新设置后再保存。";
const UNAVAILABLE: &str = "设置服务暂时不可用，请稍后重试。";

pub(crate) struct AdminSettingsShell {
    allowed: PublicShell,
    unavailable: PublicShell,
    recovery: String,
    identity: Template,
    identity_unavailable: String,
    help: String,
    runtime: Template,
    copy_callback: String,
    github_override: String,
    github_clear: Template,
}

impl AdminSettingsShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        let read = |name| std::fs::read_to_string(dir.join(name));
        Ok(Self {
            allowed: PublicShell::load_admin(
                dir,
                "admin-settings.html",
                "<!--sl:slot:admin-settings-body-->",
            )?,
            unavailable: PublicShell::load_admin(
                dir,
                "admin-settings-unavailable.html",
                "<!--sl:slot:admin-settings-body-->",
            )?,
            recovery: read("partials/settings-recovery.html")?,
            identity: Template::parse(
                &read("partials/settings-identity.html")?,
                &[
                    ("__SLORAY_SETTINGS_CSRF__", 1),
                    ("__SLORAY_SETTINGS_IDENTITY_VERSION__", 1),
                    ("__SLORAY_SETTINGS_SITE_NAME__", 1),
                    ("__SLORAY_SETTINGS_FAVICON_URL__", 1),
                ],
            )?,
            identity_unavailable: read("partials/settings-identity-unavailable.html")?,
            help: read("partials/settings-help.html")?,
            runtime: Template::parse(
                &read("partials/settings-runtime.html")?,
                &[
                    ("__SLORAY_SETTINGS_CSRF__", 1),
                    ("__SLORAY_SETTINGS_SITE_URL__", 1),
                    ("__SLORAY_SETTINGS_GITHUB_CALLBACK_URL__", 1),
                    ("__SLORAY_SETTINGS_GITHUB_CLIENT_ID__", 1),
                    ("__SLORAY_SETTINGS_S3_ENDPOINT__", 1),
                    ("__SLORAY_SETTINGS_S3_REGION__", 1),
                    ("__SLORAY_SETTINGS_S3_ACCESS_KEY_ID__", 1),
                    ("__SLORAY_SETTINGS_MEDIA_PUBLIC_BUCKET__", 1),
                    ("__SLORAY_SETTINGS_MEDIA_PUBLIC_BASE_URL__", 1),
                    ("__SLORAY_SETTINGS_CLOUDFLARE_ZONE_ID__", 1),
                    ("__SLORAY_SETTINGS_DATABASE_URL_MASKED__", 1),
                    ("__SLORAY_SETTINGS_GITHUB_SECRET_HELP__", 1),
                    ("__SLORAY_SETTINGS_S3_SECRET_HELP__", 1),
                    ("__SLORAY_SETTINGS_CDN_TOKEN_HELP__", 1),
                    (" __SLORAY_SETTINGS_CLEAR_CDN_ATTR__", 1),
                    ("<!--sl:slot:settings-copy-callback-->", 1),
                    ("<!--sl:slot:settings-github-override-->", 1),
                    ("<!--sl:slot:settings-github-clear-->", 1),
                ],
            )?,
            copy_callback: read("partials/settings-copy-callback.html")?,
            github_override: read("partials/settings-github-override.html")?,
            github_clear: Template::parse(
                &read("partials/settings-github-clear.html")?,
                &[(" __SLORAY_SETTINGS_CLEAR_GITHUB_ATTR__", 1)],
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
        let legacy_site = uri.path() == "/admin/settings/site";
        if legacy_site && *method != Method::POST {
            return (
                StatusCode::SEE_OTHER,
                [
                    (header::LOCATION, "/admin/settings"),
                    (header::CACHE_CONTROL, "no-store"),
                ],
            )
                .into_response();
        }
        let params: Vec<_> =
            url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes()).collect();
        let saved = params
            .iter()
            .find(|(key, _)| key == "saved")
            .map(|(_, value)| value.clone());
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
            Ok(None) => {
                let mut response = PublicChrome::load_admin_redirect(state).await.response(
                    StatusCode::FOUND,
                    String::new(),
                    "no-store",
                    headers,
                );
                response
                    .headers_mut()
                    .insert(header::LOCATION, HeaderValue::from_static("/login"));
                return response;
            }
            Err(error) => {
                tracing::warn!(%error, "settings session unavailable");
                let mut chrome = PublicChrome::load_admin_guest(state).await;
                chrome.session = None;
                return self.render(
                    &self.unavailable,
                    &chrome,
                    None,
                    "",
                    format!(
                        "<p class=\"notice err\" role=\"alert\">{UNAVAILABLE}</p>{}",
                        self.recovery
                    ),
                    StatusCode::SERVICE_UNAVAILABLE,
                );
            }
        };
        // A save or its following navigation can land on different instances.
        // Refresh after authentication so the rendered form reflects the shared
        // file immediately, without waiting for the background polling tick.
        if method == Method::GET
            && let Err(error) = state.refresh().await
        {
            tracing::debug!(%error, "settings configuration refresh did not complete");
        }
        let chrome = PublicChrome::load_admin(state, user.id).await;
        let csrf = session::csrf_token(headers);
        let mut error: Option<(StatusCode, String)> = None;
        let (mut site_draft, mut runtime_draft) = (None, None);
        if *method == Method::POST {
            let form: Vec<(String, String)> =
                url::form_urlencoded::parse(&body).into_owned().collect();
            let field = |key: &str| {
                form.iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value.clone())
            };
            let section = if legacy_site {
                "site".into()
            } else {
                field("_section").unwrap_or_else(|| "runtime".into())
            };
            match section.as_str() {
                "site" => match submit::save_site(
                    state,
                    Actor {
                        id: user.id,
                        admin: true,
                    },
                    &field,
                )
                .await
                {
                    Ok(()) => return redirect(&chrome, headers, "/admin/settings?saved=site"),
                    Err(problem) => {
                        site_draft =
                            Some(public_draft(form, &["version", "site_name", "favicon_url"]));
                        error = Some(problem);
                    }
                },
                "runtime" => match submit::save_runtime(state, &field).await {
                    Ok(()) => return redirect(&chrome, headers, "/admin/settings?saved=runtime"),
                    Err(problem) => {
                        runtime_draft = Some(public_draft(form, RUNTIME_DRAFT_FIELDS));
                        error = Some(problem);
                    }
                },
                _ => error = Some((StatusCode::BAD_REQUEST, "未知的设置表单。".into())),
            }
        }
        let status = error.as_ref().map_or(StatusCode::OK, |(code, _)| *code);
        let page = self
            .page(
                state,
                &csrf,
                error.as_ref().map(|(_, m)| m.as_str()),
                saved.as_deref(),
                site_draft.as_deref(),
                runtime_draft.as_deref(),
            )
            .await;
        self.render(
            &self.allowed,
            &chrome,
            Some(&csrf),
            &user.display_name,
            page,
            status,
        )
    }

    async fn page(
        &self,
        state: &AppState,
        csrf: &str,
        error: Option<&str>,
        saved: Option<&str>,
        site_draft: Option<&[(String, String)]>,
        runtime_draft: Option<&[(String, String)]>,
    ) -> String {
        let mut body = String::new();
        if let Some(error) = error {
            let _ = write!(
                body,
                r#"<p class="notice err" role="alert">{}</p>"#,
                escape(error)
            );
        } else if let Some(message) = saved_message(saved) {
            let _ = write!(
                body,
                r#"<p class="notice ok" role="status">{}</p>"#,
                escape(message)
            );
        }
        let config = state.config().await;
        let identity = match state.db_optional().await {
            Some(db) => site::get(&db).await.ok(),
            None => None,
        };
        if identity.is_none() && !config.is_configured() {
            body.push_str(&self.recovery);
            return body;
        }
        match identity.as_ref() {
            Some(identity) => body.push_str(&self.render_identity(identity, csrf, site_draft)),
            None => body.push_str(&self.identity_unavailable),
        }
        body.push_str(&self.help);
        body.push_str(&self.render_runtime(&config, csrf, runtime_draft));
        body
    }

    fn render_identity(
        &self,
        identity: &SiteIdentity,
        csrf: &str,
        draft: Option<&[(String, String)]>,
    ) -> String {
        let get = |key: &str, fallback: &str| {
            draft
                .and_then(|form| form.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()))
                .unwrap_or_else(|| fallback.to_string())
        };
        let favicon = get("favicon_url", identity.favicon_url.as_deref().unwrap_or(""));
        self.identity.render(&[
            &escape(csrf),
            &escape(&get("version", &identity.version.to_string())),
            &escape(&get("site_name", &identity.site_name)),
            &escape(&favicon),
        ])
    }

    fn render_runtime(
        &self,
        config: &sloray_config::Config,
        csrf: &str,
        draft: Option<&[(String, String)]>,
    ) -> String {
        let get = |key: &str, fallback: &str| {
            draft
                .and_then(|form| form.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()))
                .unwrap_or_else(|| fallback.to_string())
        };
        let callback =
            sloray_auth::readers::Github::callback_url(config.public_site_url.as_deref())
                .unwrap_or_default();
        let github_id = config
            .github_oauth
            .as_ref()
            .map(|app| app.client_id.clone())
            .unwrap_or_default();
        let github_configured = config.github_oauth.is_some();
        let github_env = sloray_config::GithubOAuthConfig::environment_override().is_some();
        let masked = config
            .database_url
            .as_deref()
            .map(sloray_config::mask_database_url)
            .unwrap_or_else(|| "（未配置）".into());
        let opt = |value: &Option<String>| value.clone().unwrap_or_default();
        let copy = if !callback.is_empty() {
            self.copy_callback.as_str()
        } else {
            ""
        };
        let override_html = if github_env {
            self.github_override.as_str()
        } else {
            ""
        };
        let github_help = if github_configured {
            "已保存密钥，留空保留。更换 Client ID 时请同时填写新密钥。"
        } else {
            "填写该 OAuth App 生成的 Client Secret。"
        };
        let s3_help = if config.s3.secret_access_key.is_some() {
            "已保存密钥，不回显，留空保持当前值。"
        } else {
            "尚未配置密钥。"
        };
        let cdn_help = if config.cloudflare_api_token.is_some() {
            "已保存 Token，留空保持当前值。"
        } else {
            "尚未配置 Token。"
        };
        let clear_cdn = if draft
            .is_some_and(|form| form.iter().any(|(k, v)| k == "clear_cdn" && v == "true"))
        {
            " checked"
        } else {
            ""
        };
        let clear_github = if draft.is_some_and(|form| {
            form.iter()
                .any(|(k, v)| k == "clear_github_oauth" && v == "true")
        }) {
            " checked"
        } else {
            ""
        };
        let github_clear = if github_configured {
            self.github_clear.render(&[clear_github])
        } else {
            String::new()
        };
        self.runtime.render(&[
            &escape(csrf),
            &escape(&get("site_url", &opt(&config.public_site_url))),
            &escape(&callback),
            &escape(&get("github_client_id", &github_id)),
            &escape(&get("s3_endpoint", &opt(&config.s3.endpoint))),
            &escape(&get("s3_region", &opt(&config.s3.region))),
            &escape(&get("s3_access_key_id", &opt(&config.s3.access_key_id))),
            &escape(&get(
                "media_public_bucket",
                &opt(&config.media_public_bucket),
            )),
            &escape(&get(
                "media_public_base_url",
                &opt(&config.media_public_base_url),
            )),
            &escape(&get("cloudflare_zone_id", &opt(&config.cloudflare_zone_id))),
            &escape(&masked),
            &escape(github_help),
            &escape(s3_help),
            &escape(cdn_help),
            clear_cdn,
            copy,
            override_html,
            &github_clear,
        ])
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
            title: "设置".into(),
            description: None,
            canonical_path: "/admin/settings".into(),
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

const RUNTIME_DRAFT_FIELDS: &[&str] = &[
    "site_url",
    "github_client_id",
    "s3_endpoint",
    "s3_region",
    "s3_access_key_id",
    "media_public_bucket",
    "media_public_base_url",
    "cloudflare_zone_id",
    "clear_cdn",
    "clear_github_oauth",
];

fn public_draft(mut form: Vec<(String, String)>, fields: &[&str]) -> Vec<(String, String)> {
    form.retain(|(key, _)| fields.contains(&key.as_str()));
    form
}

fn saved_message(saved: Option<&str>) -> Option<&'static str> {
    match saved {
        Some("site") => Some("站点标识已保存，公开页面刷新后生效。"),
        Some("runtime") => Some("已保存。"),
        _ => None,
    }
}

fn redirect(chrome: &PublicChrome, headers: &HeaderMap, location: &'static str) -> Response {
    let mut response = chrome.response(StatusCode::SEE_OTHER, String::new(), "no-store", headers);
    response
        .headers_mut()
        .insert(header::LOCATION, HeaderValue::from_static(location));
    response
}
