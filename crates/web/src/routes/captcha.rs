use super::protection::ClientHash;
use crate::{AppError, error::Result, state::AppState};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Query, State},
    http::{HeaderMap, header},
    routing::{get, post},
};
use serde::Deserialize;
use sloray_captcha::{Challenge, SITE_KEY, Submission, Verdict};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/comment-captcha/api/pow/challenge", get(challenge))
        .route("/api/v1/comment-captcha/api/verify", post(verify))
        .layer(DefaultBodyLimit::max(65536))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Params {
    site_key: String,
}

pub(super) async fn origin(state: &AppState, headers: &HeaderMap) -> Result<String> {
    let site = state
        .config()
        .await
        .public_site_url
        .ok_or(AppError::SetupRequired)?;
    let origin = url::Url::parse(&site)
        .map_err(|_| AppError::SetupRequired)?
        .origin();
    let requested = headers
        .get(header::ORIGIN)
        .or_else(|| headers.get(header::REFERER))
        .and_then(|h| h.to_str().ok())
        .and_then(|s| url::Url::parse(s).ok())
        .ok_or(AppError::Forbidden)?;
    if requested.origin() != origin {
        return Err(AppError::Forbidden);
    }
    Ok(origin.ascii_serialization())
}
#[utoipa::path(get,path="/api/v1/comment-captcha/api/pow/challenge",params(("siteKey"=String,Query)),responses((status=200,body=Challenge)))]
pub async fn challenge(
    State(s): State<AppState>,
    headers: HeaderMap,
    Extension(hash): Extension<ClientHash>,
    Query(q): Query<Params>,
) -> Result<Json<Challenge>> {
    if q.site_key != SITE_KEY {
        return Err(AppError::BadRequest("验证码站点不匹配".into()));
    }
    Ok(Json(
        sloray_captcha::issue(&s.db().await?, &hash.0, &origin(&s, &headers).await?).await?,
    ))
}
#[utoipa::path(post,path="/api/v1/comment-captcha/api/verify",request_body=Submission,responses((status=200,body=Verdict)))]
pub async fn verify(
    State(s): State<AppState>,
    headers: HeaderMap,
    Extension(hash): Extension<ClientHash>,
    Json(body): Json<Submission>,
) -> Result<Json<Verdict>> {
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    Ok(Json(
        sloray_captcha::verify(
            &s.db().await?,
            &hash.0,
            &origin(&s, &headers).await?,
            ua,
            body,
        )
        .await?,
    ))
}
