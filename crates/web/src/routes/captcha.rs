use super::protection::ClientHash;
use crate::{AppError, error::Result, state::AppState};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Query, State},
    http::{HeaderMap, header},
    routing::{get, post},
};
use serde::Deserialize;
use sloray_captcha::{Challenge, MAX_SUBMISSION_BYTES, Mode, SITE_KEY, Submission, Verdict};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/comment-captcha/api/pow/challenge", get(challenge))
        .route("/api/v1/comment-captcha/api/verify", post(verify))
        .route("/api/v1/comment-captcha/api/score", post(score))
        .layer(DefaultBodyLimit::max(MAX_SUBMISSION_BYTES))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Params {
    site_key: String,
}

pub(super) async fn origin(state: &AppState, headers: &HeaderMap) -> Result<String> {
    let config = state.config().await;
    let site = config.public_site_url.ok_or(AppError::SetupRequired)?;
    let origin = url::Url::parse(&site)
        .map_err(|_| AppError::SetupRequired)?
        .origin();
    let requested = headers
        .get(header::ORIGIN)
        .or_else(|| headers.get(header::REFERER))
        .and_then(|h| h.to_str().ok())
        .and_then(|s| url::Url::parse(s).ok())
        .ok_or(AppError::Forbidden)?;
    let dev_port = std::env::var("SLORAY_DEV_WEB_PORT")
        .ok()
        .and_then(|port| port.parse().ok());
    if requested.origin() == origin
        || (!config.environment.is_production() && development_origin(&requested, dev_port))
    {
        return Ok(requested.origin().ascii_serialization());
    }
    tracing::debug!("comment captcha rejected an unconfigured origin");
    Err(AppError::Forbidden)
}

fn development_origin(requested: &url::Url, port: Option<u16>) -> bool {
    requested.scheme() == "http"
        && matches!(
            requested.host_str(),
            Some("localhost" | "127.0.0.1" | "[::1]")
        )
        && port.is_some()
        && requested.port_or_known_default() == port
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
    evaluate(s, headers, hash, body, Mode::Checkbox).await
}

#[utoipa::path(post,path="/api/v1/comment-captcha/api/score",request_body=Submission,responses((status=200,body=Verdict)))]
pub async fn score(
    State(s): State<AppState>,
    headers: HeaderMap,
    Extension(hash): Extension<ClientHash>,
    Json(body): Json<Submission>,
) -> Result<Json<Verdict>> {
    evaluate(s, headers, hash, body, Mode::Invisible).await
}

async fn evaluate(
    s: AppState,
    headers: HeaderMap,
    hash: ClientHash,
    body: Submission,
    mode: Mode,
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
            mode,
            body,
        )
        .await?,
    ))
}
