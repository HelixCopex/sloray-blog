//! 设置的 JSON 契约；鉴权、部署期配置与站点标识的提交边界相互独立。
use crate::{AppError, error::Result, state::AppState};
use axum::{
    Json, Router,
    extract::State,
    http::HeaderMap,
    routing::{get, put},
};
use serde::{Deserialize, Serialize};
use sloray_content::{
    Actor,
    site::{self, SiteIdentity},
};
use utoipa::ToSchema;

#[derive(Default, Deserialize, ToSchema)]
pub struct SettingsUpdate {
    #[serde(default)]
    pub site_url: String,
    pub github_client_id: Option<String>,
    #[serde(default)]
    pub github_client_secret: String,
    #[serde(default)]
    pub clear_github_oauth: bool,
    #[serde(default)]
    pub db_url: String,
    #[serde(default)]
    pub s3_endpoint: String,
    #[serde(default)]
    pub s3_region: String,
    #[serde(default)]
    pub s3_bucket: String,
    #[serde(default)]
    pub s3_access_key_id: String,
    #[serde(default)]
    pub s3_secret_access_key: String,
    #[serde(default)]
    pub media_public_base_url: String,
    #[serde(default)]
    pub media_public_bucket: String,
    #[serde(default)]
    pub cloudflare_zone_id: String,
    #[serde(default)]
    pub cloudflare_api_token: String,
    #[serde(default)]
    pub clear_cdn: bool,
}

impl From<SettingsUpdate> for sloray_setup::settings::Changes {
    fn from(input: SettingsUpdate) -> Self {
        Self {
            site_url: input.site_url,
            github_client_id: input.github_client_id,
            github_client_secret: input.github_client_secret,
            clear_github_oauth: input.clear_github_oauth,
            db_url: input.db_url,
            s3_endpoint: input.s3_endpoint,
            s3_region: input.s3_region,
            s3_bucket: input.s3_bucket,
            s3_access_key_id: input.s3_access_key_id,
            s3_secret_access_key: input.s3_secret_access_key,
            media_public_base_url: input.media_public_base_url,
            media_public_bucket: input.media_public_bucket,
            cloudflare_zone_id: input.cloudflare_zone_id,
            cloudflare_api_token: input.cloudflare_api_token,
            clear_cdn: input.clear_cdn,
        }
    }
}

/// 显式读取 DTO：凭据仅提供已配置标志，数据库地址仅提供脱敏值。
#[derive(Serialize, ToSchema)]
pub struct RuntimeSettings {
    site_url: String,
    github_client_id: String,
    github_secret_configured: bool,
    github_env_override: bool,
    github_callback_url: Option<String>,
    database_url_masked: String,
    s3_endpoint: String,
    s3_region: String,
    s3_bucket: String,
    s3_access_key_id: String,
    s3_secret_configured: bool,
    media_public_base_url: String,
    media_public_bucket: String,
    cloudflare_zone_id: String,
    cdn_token_configured: bool,
}

impl From<sloray_config::Config> for RuntimeSettings {
    fn from(config: sloray_config::Config) -> Self {
        Self {
            database_url_masked: config
                .database_url
                .as_deref()
                .map(sloray_config::mask_database_url)
                .unwrap_or_else(|| "（未配置）".into()),
            github_callback_url: sloray_auth::readers::Github::callback_url(
                config.public_site_url.as_deref(),
            ),
            github_secret_configured: config.github_oauth.is_some(),
            github_client_id: config
                .github_oauth
                .map(|app| app.client_id)
                .unwrap_or_default(),
            github_env_override: sloray_config::GithubOAuthConfig::environment_override().is_some(),
            site_url: config.public_site_url.unwrap_or_default(),
            s3_endpoint: config.s3.endpoint.unwrap_or_default(),
            s3_region: config.s3.region.unwrap_or_default(),
            s3_bucket: config.s3.bucket.unwrap_or_default(),
            s3_access_key_id: config.s3.access_key_id.unwrap_or_default(),
            s3_secret_configured: config.s3.secret_access_key.is_some(),
            media_public_base_url: config.media_public_base_url.unwrap_or_default(),
            media_public_bucket: config.media_public_bucket.unwrap_or_default(),
            cloudflare_zone_id: config.cloudflare_zone_id.unwrap_or_default(),
            cdn_token_configured: config.cloudflare_api_token.is_some(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SettingsState {
    runtime: RuntimeSettings,
    identity: Option<SiteIdentity>,
}

async fn view(state: &AppState) -> SettingsState {
    let identity = match state.db_optional().await {
        Some(db) => site::get(&db).await.ok(),
        None => None,
    };
    SettingsState {
        runtime: state.config().await.into(),
        identity,
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/admin/settings", get(read).put(update))
        .route("/api/v1/admin/settings/site", put(update_site))
}

async fn admin(state: &AppState, headers: &HeaderMap, writing: bool) -> Result<Actor> {
    let actor = super::content::actor(state, headers, writing).await?;
    if !actor.admin {
        return Err(AppError::Forbidden);
    }
    Ok(actor)
}

/// 原生救急表单和 JSON API 使用同一业务准备与原子切换。
pub(crate) async fn save_runtime(state: &AppState, input: SettingsUpdate) -> Result<()> {
    let (_writer, current, db) = state.begin_settings_update().await?;
    let prepared = sloray_setup::settings::prepare(current, db, input.into())
        .await
        .map_err(AppError::BadRequest)?;
    state
        .reconfigure(prepared.config, prepared.database)
        .await?;
    Ok(())
}

#[utoipa::path(operation_id="settings_read", get, path="/api/v1/admin/settings", responses((status=200,body=SettingsState)))]
pub async fn read(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SettingsState>> {
    admin(&state, &headers, false).await?;
    Ok(Json(view(&state).await))
}

#[utoipa::path(operation_id="settings_update", put, path="/api/v1/admin/settings", request_body=SettingsUpdate, responses((status=200,body=SettingsState)))]
pub async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<SettingsUpdate>,
) -> Result<Json<SettingsState>> {
    let actor = admin(&state, &headers, true).await?;
    save_runtime(&state, input).await?;
    tracing::info!(actor = %actor.id, "设置已更新");
    Ok(Json(view(&state).await))
}

#[utoipa::path(operation_id="settings_update_site", put, path="/api/v1/admin/settings/site", request_body=SiteIdentity, responses((status=200,body=SiteIdentity)))]
pub async fn update_site(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<SiteIdentity>,
) -> Result<Json<SiteIdentity>> {
    let actor = admin(&state, &headers, true).await?;
    Ok(Json(site::save(&state.db().await?, actor, input).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_read_contract_never_serializes_saved_credentials() {
        let config = sloray_config::Config {
            database_url: Some("postgres://user:database-private@localhost/blog".into()),
            s3: sloray_config::S3Config {
                secret_access_key: Some("s3-private".into()),
                ..Default::default()
            },
            github_oauth: Some(sloray_config::GithubOAuthConfig {
                client_id: "public-id".into(),
                client_secret: "github-private".into(),
            }),
            cloudflare_api_token: Some("cdn-private".into()),
            ..Default::default()
        };
        let value = serde_json::to_value(RuntimeSettings::from(config)).unwrap();
        let text = value.to_string();
        for secret in [
            "database-private",
            "s3-private",
            "cdn-private",
            "github-private",
        ] {
            assert!(!text.contains(secret));
        }
        for key in [
            "database_url",
            "github_client_secret",
            "s3_secret_access_key",
            "cloudflare_api_token",
        ] {
            assert!(value.get(key).is_none());
        }
        assert_eq!(value["github_secret_configured"], true);
        assert_eq!(value["github_client_id"], "public-id");
        assert_eq!(value["s3_secret_configured"], true);
        assert_eq!(value["cdn_token_configured"], true);
    }
}
