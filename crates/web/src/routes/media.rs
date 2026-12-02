use crate::{AppError, error::Result, state::AppState};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    routing::get,
};
use serde::Deserialize;
use sloray_media::{dto::*, gc, manifests, uploads};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/admin/media", get(list).post(register))
        .route("/api/v1/admin/media/library", get(library))
        .route(
            "/api/v1/admin/media/cleanup",
            get(cleanup_preview).post(cleanup_bucket),
        )
        .route("/api/v1/admin/media/uploads", axum::routing::post(permit))
        .route(
            "/api/v1/admin/media/uploads/{id}",
            axum::routing::post(complete).delete(cancel),
        )
        .route("/api/v1/admin/media/presign", axum::routing::post(presign))
        .route("/api/v1/admin/media/{id}", get(get_media).delete(delete))
        .route("/api/v1/media", get(public_batch))
        .route("/api/v1/media/{id}", get(public_media))
}
async fn admin(state: &AppState, headers: &HeaderMap, writing: bool) -> Result<Uuid> {
    let actor = super::content::actor(state, headers, writing).await?;
    if !actor.admin {
        return Err(AppError::Forbidden);
    }
    Ok(actor.id)
}

#[utoipa::path(operation_id="media_cleanup_preview", get,path="/api/v1/admin/media/cleanup",responses((status=200,body=gc::BucketCleanup),(status=403)))]
pub async fn cleanup_preview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<gc::BucketCleanup>> {
    admin(&state, &headers, false).await?;
    Ok(Json(
        gc::cleanup_public_bucket(&state.db().await?, &state.config().await, false).await?,
    ))
}

#[utoipa::path(operation_id="media_cleanup", post,path="/api/v1/admin/media/cleanup",responses((status=200,body=gc::BucketCleanup),(status=403)))]
pub async fn cleanup_bucket(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<gc::BucketCleanup>> {
    admin(&state, &headers, true).await?;
    Ok(Json(
        gc::cleanup_public_bucket(&state.db().await?, &state.config().await, true).await?,
    ))
}

#[derive(Deserialize)]
pub struct LibraryQuery {
    before: Option<Uuid>,
}

#[utoipa::path(operation_id="media_library", get,path="/api/v1/admin/media/library",params(("before"=Option<Uuid>,Query)),responses((status=200,body=LibraryPage),(status=403)))]
pub async fn library(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(input): Query<LibraryQuery>,
) -> Result<Json<LibraryPage>> {
    admin(&state, &headers, false).await?;
    Ok(Json(
        uploads::library(&state.db().await?, &state.config().await, input.before).await?,
    ))
}

#[utoipa::path(operation_id="media_upload_permit", post,path="/api/v1/admin/media/uploads",request_body=UploadManifest,responses((status=200,body=UploadPermit),(status=403),(status=422)))]
pub async fn permit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<UploadManifest>,
) -> Result<Json<UploadPermit>> {
    let owner = admin(&state, &headers, true).await?;
    Ok(Json(
        manifests::permit(&state.db().await?, &state.config().await, owner, input).await?,
    ))
}

#[utoipa::path(operation_id="media_upload_complete", post,path="/api/v1/admin/media/uploads/{id}",params(("id"=Uuid,Path)),responses((status=201,body=LibraryItem),(status=403),(status=422)))]
pub async fn complete(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<LibraryItem>)> {
    let owner = admin(&state, &headers, true).await?;
    let media = manifests::complete(&state.db().await?, &state.config().await, owner, id).await?;
    Ok((StatusCode::CREATED, Json(media)))
}

#[utoipa::path(operation_id="media_upload_cancel", delete,path="/api/v1/admin/media/uploads/{id}",params(("id"=Uuid,Path)),responses((status=204),(status=403)))]
pub async fn cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode> {
    let owner = admin(&state, &headers, true).await?;
    manifests::cancel(&state.db().await?, owner, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct PublicMediaQuery {
    ids: String,
}

#[utoipa::path(operation_id="media_public_batch", get,path="/api/v1/media",params(("ids"=String,Query,description="Comma-separated media UUIDs, up to 100")),responses((status=200,body=Vec<Media>),(status=422)))]
pub async fn public_batch(
    State(state): State<AppState>,
    Query(input): Query<PublicMediaQuery>,
) -> Result<Json<Vec<Media>>> {
    Ok(Json(
        uploads::published_batch(&state.db().await?, &state.config().await, &input.ids).await?,
    ))
}
#[utoipa::path(operation_id="media_list", get,path="/api/v1/admin/media",responses((status=200,body=Vec<Media>),(status=403)))]
pub async fn list(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<Vec<Media>>> {
    admin(&state, &headers, false).await?;
    Ok(Json(
        uploads::list(&state.db().await?, &state.config().await).await?,
    ))
}
#[utoipa::path(operation_id="media_presign", post,path="/api/v1/admin/media/presign",request_body=PresignInput,responses((status=200,body=Presigned),(status=403),(status=422)))]
pub async fn presign(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<PresignInput>,
) -> Result<Json<Presigned>> {
    let id = admin(&state, &headers, true).await?;
    Ok(Json(
        uploads::presign(&state.db().await?, &state.config().await, id, input).await?,
    ))
}
#[utoipa::path(operation_id="media_register", post,path="/api/v1/admin/media",request_body=RegisterInput,responses((status=201,body=Media),(status=403),(status=422)))]
pub async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<RegisterInput>,
) -> Result<(StatusCode, Json<Media>)> {
    let id = admin(&state, &headers, true).await?;
    Ok((
        StatusCode::CREATED,
        Json(uploads::register(&state.db().await?, &state.config().await, id, input).await?),
    ))
}
#[utoipa::path(operation_id="media_get_media", get,path="/api/v1/admin/media/{id}",params(("id"=Uuid,Path)),responses((status=200,body=Media),(status=403),(status=404)))]
pub async fn get_media(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Media>> {
    admin(&state, &headers, false).await?;
    Ok(Json(
        uploads::get(&state.db().await?, &state.config().await, id).await?,
    ))
}
#[utoipa::path(operation_id="media_public_media", get,path="/api/v1/media/{id}",params(("id"=Uuid,Path)),responses((status=200,body=Media),(status=404)))]
pub async fn public_media(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<Media>> {
    let media = uploads::get(&state.db().await?, &state.config().await, id).await?;
    if !media.ready {
        return Err(AppError::NotFound);
    }
    Ok(Json(media))
}
#[utoipa::path(operation_id="media_delete", delete,path="/api/v1/admin/media/{id}",params(("id"=Uuid,Path)),responses((status=204),(status=403),(status=404)))]
pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    admin(&state, &headers, true).await?;
    uploads::delete(&state.db().await?, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
