use crate::{error::Result, state::AppState};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::HeaderMap,
    routing::{get, put},
};
use serde::Deserialize;
use sloray_content::{
    dto::Tag,
    tag_links::{self, AdminTagPage, UpdateTagLink},
};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/tags/by-slug/{slug}", get(public_tag))
        .route("/api/v1/admin/tags", get(admin_list))
        .route("/api/v1/admin/tags/{id}", put(update))
}

#[utoipa::path(operation_id="tags_resolve", get, path="/api/v1/tags/by-slug/{slug}", params(("slug"=String,Path)), responses((status=200,body=Tag),(status=404)))]
pub async fn public_tag(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Json<Tag>> {
    Ok(Json(
        tag_links::public_tag(&state.db().await?, &slug).await?,
    ))
}

#[derive(Deserialize)]
pub struct TagFilter {
    #[serde(default)]
    q: String,
    after: Option<Uuid>,
}

#[utoipa::path(operation_id="tags_admin_list", get,path="/api/v1/admin/tags",params(("q"=Option<String>,Query),("after"=Option<Uuid>,Query)),responses((status=200,body=AdminTagPage),(status=401),(status=403)))]
pub async fn admin_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(filter): Query<TagFilter>,
) -> Result<Json<AdminTagPage>> {
    let actor = super::content::actor(&state, &headers, false).await?;
    Ok(Json(
        tag_links::admin_list(&state.db().await?, actor, &filter.q, filter.after).await?,
    ))
}

#[utoipa::path(operation_id="tags_update_link", put,path="/api/v1/admin/tags/{id}",params(("id"=Uuid,Path)),request_body=UpdateTagLink,responses((status=200,body=Tag),(status=401),(status=403),(status=404),(status=409),(status=422)))]
pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(edit): Json<UpdateTagLink>,
) -> Result<Json<Tag>> {
    let actor = super::content::actor(&state, &headers, true).await?;
    Ok(Json(
        tag_links::update(&state.db().await?, actor, id, edit).await?,
    ))
}
