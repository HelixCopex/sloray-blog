use super::session;
use crate::{AppError, error::Result, state::AppState};
use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, header},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sloray_auth::readers::{self, Email, FLOW_COOKIE, Github, READER_COOKIE};
use utoipa::ToSchema;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/comment-auth/session", get(session_info))
        .route("/api/v1/comment-auth/github", get(start))
        .route(readers::GITHUB_CALLBACK_PATH, get(callback))
        .route("/api/v1/comment-auth/logout", post(logout))
}
#[derive(Serialize, ToSchema)]
pub struct CommentSession {
    site_account: Option<session::User>,
    github_available: bool,
    login: Option<String>,
    emails: Vec<Email>,
}
#[derive(Deserialize)]
pub struct Start {
    return_to: String,
}
#[derive(Deserialize)]
pub struct Callback {
    state: String,
    code: Option<String>,
}

fn github(config: &sloray_config::Config) -> Option<Github> {
    let credentials = config.github_credentials()?;
    Github::new(
        config.public_site_url.as_deref(),
        credentials.client_id,
        credentials.client_secret,
    )
}

fn cookie(response: &mut Response, name: &str, value: &str, age: i32, secure: bool) -> Result<()> {
    let cookie = format!(
        "{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={age}{}",
        if secure { "; Secure" } else { "" }
    );
    response.headers_mut().append(
        header::SET_COOKIE,
        cookie.parse().map_err(|_| AppError::Forbidden)?,
    );
    Ok(())
}

/// Returns the current site account when a valid site session cookie is present.
/// Otherwise the optional reader cookie supplies the GitHub login and verified email choices.
#[utoipa::path(get,path="/api/v1/comment-auth/session",responses((status=200,body=CommentSession)))]
pub async fn session_info(
    State(s): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<CommentSession>> {
    let site_account = session::optional_user(&s, &headers)
        .await?
        .map(session::User::from);
    let reader = match sloray_auth::read_cookie(&headers, READER_COOKIE) {
        Some(t) if site_account.is_none() => readers::current(&s.db().await?, &t).await?,
        _ => None,
    };
    let (login, emails) = reader.map_or((None, vec![]), |r| (Some(r.login), r.emails));
    Ok(Json(CommentSession {
        site_account,
        github_available: github(&s.config().await).is_some(),
        login,
        emails,
    }))
}

#[utoipa::path(get,path="/api/v1/comment-auth/github",params(("return_to"=String,Query)),responses((status=303)))]
pub async fn start(State(s): State<AppState>, Query(q): Query<Start>) -> Result<Response> {
    let cfg = s.config().await;
    let site = cfg.public_site_url.as_deref();
    let oauth = github(&cfg).ok_or(AppError::NotFound)?;
    let flow = oauth
        .begin(&s.db().await?, &q.return_to)
        .await
        .map_err(|_| AppError::BadRequest("无法开始邮箱验证".into()))?;
    let mut response = Redirect::to(&flow.url).into_response();
    cookie(
        &mut response,
        FLOW_COOKIE,
        &flow.binding,
        600,
        sloray_auth::cookie_is_secure(site),
    )?;
    Ok(response)
}

#[utoipa::path(get,path="/api/v1/comment-auth/github/callback",params(("state"=String,Query),("code"=Option<String>,Query)),responses((status=303)))]
pub async fn callback(
    State(s): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<Callback>,
) -> Result<Response> {
    let cfg = s.config().await;
    let site = cfg.public_site_url.as_deref();
    let oauth = github(&cfg).ok_or(AppError::NotFound)?;
    let binding = sloray_auth::read_cookie(&headers, FLOW_COOKIE).ok_or(AppError::Forbidden)?;
    let (url, token) = oauth
        .complete(&s.db().await?, &binding, &q.state, q.code.as_deref())
        .await
        .map_err(|_| AppError::BadRequest("GitHub 验证未完成，请返回文章重试".into()))?;
    let mut target = url::Url::parse(&url).map_err(|_| AppError::Forbidden)?;
    if token.is_none() {
        target.set_fragment(Some("comment-auth-incomplete"));
    }
    let mut response = Redirect::to(target.as_str()).into_response();
    let secure = sloray_auth::cookie_is_secure(site);
    response
        .headers_mut()
        .insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
    cookie(&mut response, FLOW_COOKIE, "", 0, secure)?;
    cookie(
        &mut response,
        READER_COOKIE,
        token.as_deref().unwrap_or(""),
        if token.is_some() { 900 } else { 0 },
        secure,
    )?;
    Ok(response)
}

#[utoipa::path(post,path="/api/v1/comment-auth/logout",responses((status=204)))]
pub async fn logout(State(s): State<AppState>, headers: HeaderMap) -> Result<Response> {
    session::verify_csrf(&headers)?;
    if let Some(t) = sloray_auth::read_cookie(&headers, READER_COOKIE) {
        readers::logout(&s.db().await?, &t).await?;
    }
    let mut response = axum::http::StatusCode::NO_CONTENT.into_response();
    cookie(
        &mut response,
        READER_COOKIE,
        "",
        0,
        sloray_auth::cookie_is_secure(s.config().await.public_site_url.as_deref()),
    )?;
    Ok(response)
}
