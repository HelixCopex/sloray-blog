use super::{content::actor, protection::ClientHash, session};
use crate::{error::Result, state::AppState};
use axum::{
    Extension, Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use sloray_content::{
    activity_dto::*,
    comments,
    moderation::{self, ModerationPolicy},
    stats,
};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/posts/{slug}/comments", get(list).post(create))
        .route("/api/v1/comments/{id}/avatar", get(avatar))
        .route("/api/v1/posts/{id}/stats", get(get_stats))
        .route("/api/v1/posts/{id}/view", axum::routing::post(view))
        .route(
            "/api/v1/posts/{id}/like",
            axum::routing::put(like).delete(unlike),
        )
        .route("/api/v1/admin/comments", get(queue))
        .route(
            "/api/v1/admin/comments/policy",
            get(read_policy).put(save_policy),
        )
        .route(
            "/api/v1/admin/comments/{id}",
            axum::routing::put(moderate).delete(delete),
        )
}

#[derive(Deserialize)]
pub struct PageQuery {
    thread: Option<Uuid>,
    focus: Option<Uuid>,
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

/// Use the envelope when an older server must reject the submission rather than drop its website.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(untagged)]
pub enum CommentSubmission {
    Plain(WriteComment),
    Wrapped(CommentEnvelope),
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CommentEnvelope {
    comment: WriteComment,
}

#[utoipa::path(operation_id="activity_list", get,path="/api/v1/posts/{slug}/comments",params(("slug"=String,Path),("thread"=Option<Uuid>,Query),("focus"=Option<Uuid>,Query),("cursor"=Option<String>,Query),("limit"=Option<u32>,Query)),responses((status=200,body=CommentPage)))]
pub async fn list(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Query(q): Query<PageQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let mut page = comments::list(
        &state.db().await?,
        &slug,
        q.thread,
        q.focus,
        q.cursor.as_deref(),
        q.limit,
    )
    .await?;
    if super::rendering::wants_manifest(&headers) {
        for comment in &mut page.items {
            if comment.render_key.is_some() {
                comment.body_md.clear();
            }
        }
    }
    Ok((
        [(axum::http::header::VARY, super::rendering::MANIFEST_HEADER)],
        Json(page),
    )
        .into_response())
}

pub(super) struct AuthorSubmission<'a> {
    pub as_site_account: bool,
    pub verified_email: Option<&'a str>,
    pub guest_email: Option<&'a str>,
    pub guest_name: &'a str,
    pub captcha_token: Option<&'a str>,
}

pub(super) async fn resolve_author(
    state: &AppState,
    txn: &sea_orm::DatabaseTransaction,
    headers: &HeaderMap,
    hash: &ClientHash,
    input: AuthorSubmission<'_>,
) -> Result<comments::Byline> {
    use crate::AppError;
    use sloray_auth::readers;
    let account = session::optional_user(state, headers).await?;
    if let Some(account) = account {
        let mailbox = readers::Mailbox::from_address(&account.email);
        Ok(comments::Byline {
            user_id: Some(account.id),
            site_role: Some(account.role),
            name: account.display_name,
            email_hash: mailbox.digest,
            cravatar_hash: mailbox.cravatar_hash,
            qq_number: mailbox.qq_number,
            github_id: None,
            verified_at: None,
        })
    } else if input.as_site_account {
        Err(AppError::Unauthorized)
    } else if let Some(selected) = input.verified_email {
        let token = sloray_auth::read_cookie(headers, readers::READER_COOKIE)
            .ok_or(AppError::Unauthorized)?;
        let reader = readers::current(txn, &token)
            .await?
            .ok_or(AppError::Unauthorized)?;
        let mailbox = reader
            .verified_mailbox(selected)
            .ok_or(AppError::Forbidden)?;
        Ok(comments::Byline {
            user_id: None,
            site_role: None,
            name: reader.login,
            email_hash: mailbox.digest,
            cravatar_hash: mailbox.cravatar_hash,
            qq_number: mailbox.qq_number,
            github_id: Some(reader.github_id),
            verified_at: Some(reader.verified_at),
        })
    } else {
        let mailbox = input
            .guest_email
            .and_then(readers::Mailbox::guest)
            .ok_or_else(|| AppError::Validation("请填写有效邮箱".into()))?;
        let origin = super::captcha::origin(state, headers).await?;
        let token = input.captcha_token.unwrap_or("");
        if !sloray_captcha::redeem(txn, token, &hash.0, &origin).await? {
            return Err(AppError::Validation("请重新完成人机验证".into()));
        }
        Ok(comments::Byline {
            user_id: None,
            site_role: None,
            name: input.guest_name.to_owned(),
            email_hash: mailbox.digest,
            cravatar_hash: mailbox.cravatar_hash,
            qq_number: mailbox.qq_number,
            github_id: None,
            verified_at: None,
        })
    }
}

/// Site accounts publish immediately. Reader and guest visibility follows the current moderation policy.
#[utoipa::path(operation_id="activity_create", post,path="/api/v1/posts/{slug}/comments",params(("slug"=String,Path)),request_body=CommentSubmission,responses((status=201,body=PublishedComment),(status=202),(status=403),(status=422),(status=429)))]
pub async fn create(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Extension(hash): Extension<ClientHash>,
    Json(submission): Json<CommentSubmission>,
) -> Result<Response> {
    session::verify_csrf(&headers)?;
    use sea_orm::TransactionTrait;
    let input = match submission {
        CommentSubmission::Plain(comment)
        | CommentSubmission::Wrapped(CommentEnvelope { comment }) => comment,
    };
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
    let published = comments::create(&txn, &slug, author, hash.0, input).await?;
    txn.commit().await?;
    Ok(match published {
        Some(comment) => {
            let state =
                super::rendering::after_save(&state, &db, "comment", comment.id, None).await;
            let status = if state.is_pending() {
                StatusCode::ACCEPTED
            } else {
                StatusCode::CREATED
            };
            state.response(status, Json(comment))
        }
        None => StatusCode::ACCEPTED.into_response(),
    })
}

#[utoipa::path(get,path="/api/v1/comments/{id}/avatar",params(("id"=Uuid,Path)),responses((status=200,content_type="image/webp"),(status=404)))]
pub async fn avatar(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<impl axum::response::IntoResponse> {
    let bytes = sloray_media::avatars::public(&s.db().await?, id)
        .await?
        .ok_or(crate::AppError::NotFound)?;
    Ok(([(axum::http::header::CONTENT_TYPE, "image/webp")], bytes))
}

#[utoipa::path(operation_id="comment_policy_read", get,path="/api/v1/admin/comments/policy",responses((status=200,body=ModerationPolicy)))]
pub async fn read_policy(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ModerationPolicy>> {
    let actor = actor(&state, &headers, false).await?;
    Ok(Json(moderation::get(&state.db().await?, actor).await?))
}

#[utoipa::path(operation_id="comment_policy_save", put,path="/api/v1/admin/comments/policy",request_body=ModerationPolicy,responses((status=200,body=ModerationPolicy)))]
pub async fn save_policy(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(policy): Json<ModerationPolicy>,
) -> Result<Json<ModerationPolicy>> {
    let actor = actor(&state, &headers, true).await?;
    Ok(Json(
        moderation::save(&state.db().await?, actor, policy).await?,
    ))
}

#[utoipa::path(operation_id="activity_queue", get,path="/api/v1/admin/comments",params(("status"=Option<String>,Query),("cursor"=Option<String>,Query),("limit"=Option<u32>,Query)),responses((status=200,body=ReviewPage),(status=401)))]
pub async fn queue(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<PageQuery>,
) -> Result<Json<ReviewPage>> {
    let actor = actor(&state, &headers, false).await?;
    Ok(Json(
        comments::queue(
            &state.db().await?,
            actor,
            &q.status,
            q.cursor.as_deref(),
            q.limit,
        )
        .await?,
    ))
}

#[utoipa::path(operation_id="activity_moderate", put,path="/api/v1/admin/comments/{id}",params(("id"=Uuid,Path)),request_body=ModerateComment,responses((status=204),(status=401),(status=403)))]
pub async fn moderate(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(input): Json<ModerateComment>,
) -> Result<Response> {
    let actor = actor(&state, &headers, true).await?;
    let db = state.db().await?;
    let approved = input.status == "approved";
    comments::moderate(&db, actor, id, input).await?;
    if approved {
        let state = super::rendering::after_save(&state, &db, "comment", id, None).await;
        return Ok(state.response(StatusCode::NO_CONTENT, ()));
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Permanently deletes a comment that is already marked as spam.
#[utoipa::path(delete,operation_id="activity_delete",path="/api/v1/admin/comments/{id}",params(("id"=Uuid,Path)),responses((status=204),(status=401),(status=403),(status=404),(status=409)))]
pub async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let actor = actor(&state, &headers, true).await?;
    comments::delete(&state.db().await?, actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(operation_id="activity_get_stats", get,path="/api/v1/posts/{id}/stats",params(("id"=Uuid,Path)),responses((status=200,body=Stats),(status=404)))]
pub async fn get_stats(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Stats>> {
    let user = session::optional_user(&state, &headers).await?;
    Ok(Json(
        stats::get(&state.db().await?, id, user.map(|u| u.id)).await?,
    ))
}

#[utoipa::path(operation_id="activity_view", post,path="/api/v1/posts/{id}/view",params(("id"=Uuid,Path)),responses((status=204),(status=403),(status=429)))]
pub async fn view(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(hash): Extension<ClientHash>,
) -> Result<StatusCode> {
    session::verify_csrf(&headers)?;
    let agent = headers
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let visitor = sloray_auth::token_hash(&format!(
        "{}:{}",
        hex::encode(hash.0),
        agent.chars().take(512).collect::<String>()
    ));
    stats::view(&state.db().await?, id, visitor).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(operation_id="activity_like", put,path="/api/v1/posts/{id}/like",params(("id"=Uuid,Path)),responses((status=204),(status=401),(status=429)))]
pub async fn like(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    change_like(state, id, headers, true).await
}
#[utoipa::path(operation_id="activity_unlike", delete,path="/api/v1/posts/{id}/like",params(("id"=Uuid,Path)),responses((status=204),(status=401),(status=429)))]
pub async fn unlike(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    change_like(state, id, headers, false).await
}
async fn change_like(
    state: AppState,
    id: Uuid,
    headers: HeaderMap,
    liked: bool,
) -> Result<StatusCode> {
    let actor = actor(&state, &headers, true).await?;
    stats::like(&state.db().await?, id, actor.id, liked).await?;
    Ok(StatusCode::NO_CONTENT)
}
