//! 首页访客留言 HTTP 编排，复用评论的身份验证、人机校验和自动审核策略。
use super::{
    activity::{AuthorSubmission, resolve_author},
    content::actor,
    protection::ClientHash,
    session,
};
use crate::{error::Result, state::AppState};
use axum::{
    Extension, Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, put},
};
use sea_orm::TransactionTrait;
use serde::Deserialize;
use sloray_content::guestbook::{
    self, GuestbookPage, GuestbookReviewPage, ModerateGuestbookMessage, PublishedGuestbookMessage,
    WriteGuestbookMessage,
};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/messages", get(list).post(create))
        .route("/api/v1/messages/{id}/avatar", get(avatar))
        .route("/api/v1/admin/messages", get(queue))
        .route("/api/v1/admin/messages/{id}", put(moderate).delete(delete))
}

#[derive(Deserialize)]
pub struct ListQuery {
    cursor: Option<String>,
    #[serde(default = "default_limit")]
    limit: u32,
}

#[derive(Deserialize)]
pub struct QueueQuery {
    cursor: Option<String>,
    #[serde(default = "default_limit")]
    limit: u32,
    #[serde(default = "default_status")]
    status: String,
}

fn default_limit() -> u32 {
    20
}

fn default_status() -> String {
    "pending".into()
}

#[utoipa::path(
    operation_id = "guestbook_list",
    get,
    path = "/api/v1/messages",
    params(("cursor" = Option<String>, Query), ("limit" = Option<u32>, Query)),
    responses((status = 200, body = GuestbookPage))
)]
pub async fn list(
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
) -> Result<Json<GuestbookPage>> {
    Ok(Json(
        guestbook::list(&state.db().await?, q.cursor.as_deref(), q.limit).await?,
    ))
}

#[utoipa::path(
    operation_id = "guestbook_create",
    post,
    path = "/api/v1/messages",
    request_body = WriteGuestbookMessage,
    responses(
        (status = 201, body = PublishedGuestbookMessage),
        (status = 202),
        (status = 403),
        (status = 422),
        (status = 429)
    )
)]
pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(hash): Extension<ClientHash>,
    Json(input): Json<WriteGuestbookMessage>,
) -> Result<Response> {
    session::verify_csrf(&headers)?;
    if !input.website.is_empty() {
        return Ok(StatusCode::ACCEPTED.into_response());
    }
    let db = state.db().await?;
    let txn = db.begin().await?;
    let author = resolve_author(
        &state,
        &txn,
        &headers,
        &hash,
        AuthorSubmission {
            as_site_account: input.as_site_account,
            verified_email: input.verified_email.as_deref(),
            guest_email: input.guest_email.as_deref(),
            guest_name: &input.guest_name,
            captcha_token: input.captcha_token.as_deref(),
        },
    )
    .await?;
    let published = guestbook::create(&txn, author, hash.0, input).await?;
    txn.commit().await?;
    Ok(match published {
        Some(message) => (StatusCode::CREATED, Json(message)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    })
}

#[utoipa::path(
    operation_id = "guestbook_avatar",
    get,
    path = "/api/v1/messages/{id}/avatar",
    params(("id" = Uuid, Path)),
    responses((status = 200, content_type = "image/webp"), (status = 304), (status = 404))
)]
/// The image for a published guestbook message.
///
/// The bytes are immutable per row *value* but not per row: an owner can switch
/// the site account back to an automatic provider, and a message can be
/// moderated away. So the validator is strong (a SHA-256 of the exact bytes),
/// the freshness window is short, and nothing is `immutable`.
pub async fn avatar(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<impl IntoResponse> {
    let bytes = sloray_media::avatars::public_guestbook(&state.db().await?, id)
        .await?
        .ok_or(crate::AppError::NotFound)?;
    let etag = crate::page_response::etag(&bytes);
    if crate::page_response::if_none_match(&headers, &etag) {
        return Ok((
            StatusCode::NOT_MODIFIED,
            [
                (header::ETAG, etag.as_str()),
                // A 304 replaces the stored headers' freshness too: without this
                // an intermediary would keep revalidating every single request.
                (header::CACHE_CONTROL, CACHE),
            ],
            (),
        )
            .into_response());
    }
    let mut response = ([(header::CONTENT_TYPE, "image/webp")], bytes).into_response();
    let out = response.headers_mut();
    if let Ok(value) = etag.parse() {
        out.insert(header::ETAG, value);
    }
    out.insert(
        header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static(CACHE),
    );
    Ok(response)
}

/// The bytes are not `immutable`: a site account can switch back to an
/// automatic provider, so a bounded freshness window plus a strong validator is
/// the safe contract.
const CACHE: &str = "public, max-age=3600";

#[utoipa::path(
    operation_id = "guestbook_queue",
    get,
    path = "/api/v1/admin/messages",
    params(
        ("status" = Option<String>, Query),
        ("cursor" = Option<String>, Query),
        ("limit" = Option<u32>, Query)
    ),
    responses((status = 200, body = GuestbookReviewPage), (status = 401), (status = 403))
)]
pub async fn queue(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<QueueQuery>,
) -> Result<Json<GuestbookReviewPage>> {
    let actor = actor(&state, &headers, false).await?;
    Ok(Json(
        guestbook::queue(
            &state.db().await?,
            actor,
            &q.status,
            q.cursor.as_deref(),
            q.limit,
        )
        .await?,
    ))
}

#[utoipa::path(
    operation_id = "guestbook_moderate",
    put,
    path = "/api/v1/admin/messages/{id}",
    params(("id" = Uuid, Path)),
    request_body = ModerateGuestbookMessage,
    responses((status = 204), (status = 401), (status = 403), (status = 404), (status = 409))
)]
pub async fn moderate(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(input): Json<ModerateGuestbookMessage>,
) -> Result<StatusCode> {
    let actor = actor(&state, &headers, true).await?;
    guestbook::moderate(&state.db().await?, actor, id, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Permanently deletes a guestbook message that is already marked as spam.
#[utoipa::path(
    operation_id = "guestbook_delete",
    delete,
    path = "/api/v1/admin/messages/{id}",
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 401), (status = 403), (status = 404), (status = 409))
)]
pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let actor = actor(&state, &headers, true).await?;
    guestbook::delete(&state.db().await?, actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
