//! Typed form writes reuse the existing settings business functions.
use axum::http::StatusCode;
use sloray_content::{
    Actor, Error,
    site::{self, SiteIdentity},
};

use super::{CONFLICT, UNAVAILABLE};
use crate::state::AppState;

pub(super) async fn save_site(
    state: &AppState,
    actor: Actor,
    field: &impl Fn(&str) -> Option<String>,
) -> Result<(), (StatusCode, String)> {
    let version = field("version")
        .and_then(|value| value.parse::<i32>().ok())
        .ok_or((StatusCode::BAD_REQUEST, "站点标识版本无效。".to_string()))?;
    let input = SiteIdentity {
        site_name: field("site_name").unwrap_or_default(),
        favicon_url: field("favicon_url").filter(|value| !value.trim().is_empty()),
        version,
    };
    let db = state
        .db()
        .await
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE.to_string()))?;
    site::save(&db, actor, input)
        .await
        .map_err(|error| match error {
            Error::Conflict => (StatusCode::CONFLICT, CONFLICT.into()),
            Error::Validation(message) => (StatusCode::UNPROCESSABLE_ENTITY, message),
            other => {
                tracing::warn!(%other, "settings site save failed");
                (StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE.into())
            }
        })?;
    Ok(())
}

pub(super) async fn save_runtime(
    state: &AppState,
    field: &impl Fn(&str) -> Option<String>,
) -> Result<(), (StatusCode, String)> {
    let update = crate::routes::settings::SettingsUpdate {
        site_url: field("site_url").unwrap_or_default(),
        github_client_id: field("github_client_id"),
        github_client_secret: field("github_client_secret").unwrap_or_default(),
        clear_github_oauth: field("clear_github_oauth").as_deref() == Some("true"),
        db_url: field("db_url").unwrap_or_default(),
        s3_endpoint: field("s3_endpoint").unwrap_or_default(),
        s3_region: field("s3_region").unwrap_or_default(),
        s3_bucket: field("s3_bucket").unwrap_or_default(),
        s3_access_key_id: field("s3_access_key_id").unwrap_or_default(),
        s3_secret_access_key: field("s3_secret_access_key").unwrap_or_default(),
        media_public_base_url: field("media_public_base_url").unwrap_or_default(),
        media_public_bucket: field("media_public_bucket").unwrap_or_default(),
        cloudflare_zone_id: field("cloudflare_zone_id").unwrap_or_default(),
        cloudflare_api_token: field("cloudflare_api_token").unwrap_or_default(),
        clear_cdn: field("clear_cdn").as_deref() == Some("true"),
    };
    crate::routes::settings::save_runtime(state, update)
        .await
        .map_err(|error| match error {
            crate::AppError::Conflict => (StatusCode::CONFLICT, CONFLICT.into()),
            crate::AppError::BadRequest(message) | crate::AppError::Validation(message) => {
                (StatusCode::BAD_REQUEST, message)
            }
            other => {
                tracing::error!(%other, "settings runtime save failed");
                (StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE.into())
            }
        })
}
