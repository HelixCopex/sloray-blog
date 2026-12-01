//! 页面 HTTP 编排；权限、校验和版本控制在 content 内。
use crate::{error::Result, state::AppState};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use sloray_content::{dto::DeletePost, page_dto::*, pages};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/pages", get(list))
        .route("/api/v1/admin/pages/validate-design", post(validate_design))
        .route("/api/v1/pages/{slug}", get(public_page))
        .route("/api/v1/admin/pages/{id}/revisions", get(revisions))
        .route("/api/v1/admin/pages", get(admin_list).post(create))
        .route(
            "/api/v1/admin/pages/{id}",
            get(detail).put(update).delete(delete),
        )
}

#[derive(Deserialize)]
pub struct ListQuery {
    cursor: Option<String>,
    limit: Option<u32>,
}

#[utoipa::path(operation_id="pages_list", get, path="/api/v1/pages", params(("cursor"=Option<String>,Query),("limit"=Option<u32>,Query)), responses((status=200,body=PageList)))]
pub async fn list(
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
) -> Result<Json<PageList>> {
    Ok(Json(
        pages::list(
            &state.db().await?,
            true,
            q.cursor.as_deref(),
            q.limit.unwrap_or(20),
        )
        .await?,
    ))
}

#[utoipa::path(operation_id="pages_public_page", get, path="/api/v1/pages/{slug}", params(("slug"=String,Path)), responses((status=200,body=Page),(status=404)))]
pub async fn public_page(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
) -> Result<Response> {
    let mut page = pages::by_slug(&state.db().await?, &slug).await?;
    if page.render_key.is_some() && super::rendering::wants_manifest(&headers) {
        page.body_md.clear();
        for block in &mut page.design.blocks {
            if let PageBlock::Markdown { text } = block {
                text.clear();
            }
        }
    }
    Ok((
        [(axum::http::header::VARY, super::rendering::MANIFEST_HEADER)],
        Json(page),
    )
        .into_response())
}

#[utoipa::path(operation_id="pages_admin_list", get, path="/api/v1/admin/pages", params(("cursor"=Option<String>,Query),("limit"=Option<u32>,Query)), responses((status=200,body=PageList)))]
pub async fn admin_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ListQuery>,
) -> Result<Json<PageList>> {
    let actor = super::content::actor(&state, &headers, false).await?;
    Ok(Json(
        pages::admin_list(
            &state.db().await?,
            actor,
            q.cursor.as_deref(),
            q.limit.unwrap_or(20),
        )
        .await?,
    ))
}

#[utoipa::path(operation_id="pages_detail", get, path="/api/v1/admin/pages/{id}", params(("id"=Uuid,Path)), responses((status=200,body=Page)))]
pub async fn detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Page>> {
    let actor = super::content::actor(&state, &headers, false).await?;
    Ok(Json(pages::get(&state.db().await?, actor, id).await?))
}

#[utoipa::path(operation_id="pages_create", post, path="/api/v1/admin/pages", request_body=WritePage, responses((status=201,body=Page)))]
pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<WritePage>,
) -> Result<Response> {
    let actor = super::content::actor(&state, &headers, true).await?;
    let db = state.db().await?;
    let saved = pages::save(&db, actor, None, input).await?;
    let state =
        super::rendering::after_save(&state, &db, "page", saved.id, Some(saved.version)).await;
    Ok(state.response(StatusCode::CREATED, Json(saved)))
}

#[utoipa::path(operation_id="pages_update", put, path="/api/v1/admin/pages/{id}", params(("id"=Uuid,Path)), request_body=WritePage, responses((status=200,body=Page)))]
pub async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(input): Json<WritePage>,
) -> Result<Response> {
    let actor = super::content::actor(&state, &headers, true).await?;
    let db = state.db().await?;
    let saved = pages::save(&db, actor, Some(id), input).await?;
    let state =
        super::rendering::after_save(&state, &db, "page", saved.id, Some(saved.version)).await;
    Ok(state.response(StatusCode::OK, Json(saved)))
}

#[utoipa::path(operation_id="pages_delete", delete, path="/api/v1/admin/pages/{id}", params(("id"=Uuid,Path)), request_body=DeletePost, responses((status=204)))]
pub async fn delete(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(input): Json<DeletePost>,
) -> Result<StatusCode> {
    let actor = super::content::actor(&state, &headers, true).await?;
    pages::delete(&state.db().await?, actor, id, input.version).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(operation_id="pages_revisions", get, path="/api/v1/admin/pages/{id}/revisions", params(("id"=Uuid,Path)), responses((status=200,body=PageRevisions)))]
pub async fn revisions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<PageRevisions>> {
    let actor = super::content::actor(&state, &headers, false).await?;
    Ok(Json(pages::revisions(&state.db().await?, actor, id).await?))
}

#[utoipa::path(operation_id="pages_validate_design", post, path="/api/v1/admin/pages/validate-design", request_body=PreviewPageDesign, responses((status=200,body=PageDesign)))]
pub async fn validate_design(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<PreviewPageDesign>,
) -> Result<Json<PageDesign>> {
    let actor = super::content::actor(&state, &headers, true).await?;
    Ok(Json(pages::preview_design(actor, input)?))
}
