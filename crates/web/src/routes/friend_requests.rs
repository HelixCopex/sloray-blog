use crate::{error::Result, state::AppState};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, post, put},
};
use serde::Deserialize;
use sloray_content::{
    friend_requests::{self, FriendRequestList, RequestStatus, ReviewRequest},
    page_dto::FriendLink,
};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/pages/{slug}/friend-requests", post(submit))
        .route("/api/v1/admin/friend-requests", get(queue))
        .route("/api/v1/admin/friend-requests/{id}", put(review))
}

#[utoipa::path(operation_id="friend_requests_submit", post, path="/api/v1/pages/{slug}/friend-requests",
    params(("slug" = String, Path)), request_body=FriendLink, responses((status=201, description="申请已进入待审队列")))]
pub async fn submit(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Json(link): Json<FriendLink>,
) -> Result<StatusCode> {
    super::session::verify_csrf(&headers)?;
    friend_requests::submit(&state.db().await?, &slug, link).await?;
    Ok(StatusCode::CREATED)
}

#[derive(Deserialize)]
pub struct QueueQuery {
    #[serde(default)]
    status: RequestStatus,
    after: Option<Uuid>,
}

#[utoipa::path(operation_id="friend_requests_queue", get, path="/api/v1/admin/friend-requests",
    params(("status" = Option<RequestStatus>, Query),("after" = Option<Uuid>, Query)), responses((status=200, body=FriendRequestList)))]
pub async fn queue(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<QueueQuery>,
) -> Result<Json<FriendRequestList>> {
    let actor = super::content::actor(&state, &headers, false).await?;
    Ok(Json(
        friend_requests::list(&state.db().await?, actor, q.status, q.after).await?,
    ))
}

#[utoipa::path(operation_id="friend_requests_review", put, path="/api/v1/admin/friend-requests/{id}",
    params(("id" = Uuid, Path)), request_body=ReviewRequest, responses((status=204, description="审核已保存")))]
pub async fn review(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(decision): Json<ReviewRequest>,
) -> Result<Response> {
    let actor = super::content::actor(&state, &headers, true).await?;
    let db = state.db().await?;
    let updated = friend_requests::review(&db, actor, id, decision).await?;
    let render = match updated {
        Some((page, version)) => {
            super::rendering::after_save(&state, &db, "page", page, Some(version)).await
        }
        None => super::rendering::RenderState::Ready,
    };
    Ok(render.response(StatusCode::NO_CONTENT, ()))
}
