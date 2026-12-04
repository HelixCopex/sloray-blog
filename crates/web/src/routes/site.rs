use crate::{AppError, error::Result, state::AppState};
use axum::{
    Json,
    extract::State,
    http::header,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use sloray_auth::profile::{self, PublicOwner};
use utoipa::ToSchema;
#[derive(Serialize, ToSchema)]
pub struct Site {
    public_site_url: Option<String>,
    identity: sloray_content::site::SiteIdentity,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<PublicOwner>,
}
#[utoipa::path(operation_id="site_site", get,path="/api/v1/site",responses((status=200,body=Site)))]
pub async fn site(State(state): State<AppState>) -> Json<Site> {
    let (identity, author) = match state.db_optional().await {
        Some(db) => (
            sloray_content::site::get(&db).await.unwrap_or_default(),
            profile::public_owner(&db).await.ok().flatten(),
        ),
        None => (Default::default(), None),
    };
    Json(Site {
        public_site_url: state.config().await.public_site_url,
        identity,
        author,
    })
}

#[utoipa::path(operation_id="site_avatar", get,path="/api/v1/site/avatar",responses((status=200,content_type="image/webp"),(status=404)))]
pub async fn avatar(State(state): State<AppState>) -> Result<Response> {
    let bytes = profile::public_image(&state.db().await?)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/webp"),
            (header::CACHE_CONTROL, "public, max-age=300"),
        ],
        bytes,
    )
        .into_response())
}
