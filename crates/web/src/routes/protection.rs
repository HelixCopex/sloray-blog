//! 同源表单 CSRF 和跨实例限流在业务 handler 前执行。
use crate::{AppError, state::AppState};
use axum::{
    body::{Body, to_bytes},
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderValue, Method, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::net::{IpAddr, SocketAddr};

fn browser_origin_matches(request: &Request, site_url: Option<&str>) -> bool {
    let mut sources = request.headers().get_all(header::ORIGIN).iter();
    let Some(source) = sources.next() else {
        // Native forms and JSON writes still use their CSRF token independently.
        return true;
    };
    let Some(source) = source
        .to_str()
        .ok()
        .and_then(|value| url::Url::parse(value).ok())
    else {
        return false;
    };
    if sources.next().is_some()
        || !matches!(source.scheme(), "http" | "https")
        || source.path() != "/"
        || source.query().is_some()
        || source.fragment().is_some()
        || !source.username().is_empty()
        || source.password().is_some()
    {
        return false;
    }
    if site_url
        .and_then(|value| url::Url::parse(value).ok())
        .is_some_and(|site| site.origin() == source.origin())
    {
        return true;
    }
    let scheme = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .filter(|peer| peer.0.ip().is_loopback())
        .and_then(|_| request.headers().get("x-forwarded-proto"))
        .and_then(|value| value.to_str().ok())
        .filter(|value| matches!(*value, "http" | "https"))
        .unwrap_or("http");
    request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<axum::http::uri::Authority>().ok())
        .and_then(|host| url::Url::parse(&format!("{scheme}://{host}")).ok())
        .is_some_and(|target| target.origin() == source.origin())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_accepts_direct_and_trusted_tls_but_not_foreign_or_opaque_origins() {
        let request = |origin| {
            axum::http::Request::builder()
                .header(header::HOST, "blog.example:8443")
                .header(header::ORIGIN, origin)
                .body(Body::empty())
                .unwrap()
        };
        assert!(browser_origin_matches(
            &request("http://blog.example:8443"),
            None
        ));
        assert!(!browser_origin_matches(&request("null"), None));
        assert!(!browser_origin_matches(
            &request("https://other.example"),
            Some("https://blog.example")
        ));
        let mut tls = request("https://blog.example:8443");
        tls.headers_mut()
            .insert("x-forwarded-proto", HeaderValue::from_static("https"));
        assert!(!browser_origin_matches(&tls, None));
        tls.extensions_mut()
            .insert(ConnectInfo("127.0.0.1:1234".parse::<SocketAddr>().unwrap()));
        assert!(browser_origin_matches(&tls, None));
    }
}

#[derive(Clone)]
pub struct ClientHash(pub Vec<u8>);

type Rule = (&'static str, i64, i64);

#[derive(Clone, Copy)]
pub(crate) enum AccountWrite {
    Credentials,
    Avatar,
}

impl AccountWrite {
    fn rule(self) -> Rule {
        match self {
            Self::Credentials => ("password", 900, 10),
            Self::Avatar => ("account-avatar", 60, 30),
        }
    }

    pub(crate) async fn enforce(
        self,
        state: &AppState,
        headers: &HeaderMap,
        peer: Option<IpAddr>,
    ) -> crate::error::Result<()> {
        charge(state, headers, peer, self.rule()).await.map(|_| ())
    }
}

async fn charge(
    state: &AppState,
    headers: &HeaderMap,
    peer: Option<IpAddr>,
    (scope, window, maximum): Rule,
) -> crate::error::Result<ClientHash> {
    let db = state.db().await?;
    // Nginx is trusted only on loopback. Never use a public peer's X-Real-IP.
    let address = peer
        .filter(|peer| peer.is_loopback())
        .and_then(|_| headers.get("x-real-ip"))
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<IpAddr>().ok())
        .or(peer);
    let subject = address.map_or_else(|| "unknown".to_owned(), |address| address.to_string());
    let hash = sloray_auth::limits::private_hash(&db, &subject).await?;
    if !sloray_auth::limits::allow(&db, scope, &hash, window, maximum).await? {
        return Err(AppError::RateLimited);
    }
    Ok(ClientHash(hash))
}

pub async fn protect(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let writing = !matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    if writing
        && (path.starts_with("/admin/") || matches!(path.as_str(), "/login" | "/logout" | "/setup"))
        && request.headers().contains_key(header::ORIGIN)
    {
        let config = state.config().await;
        if !browser_origin_matches(&request, config.public_site_url.as_deref()) {
            return AppError::Forbidden.into_response();
        }
    }
    if writing
        && [
            "/login",
            "/logout",
            "/admin/settings",
            "/admin/settings/site",
        ]
        .contains(&path.as_str())
    {
        let cookie = sloray_auth::read_cookie(request.headers(), super::session::CSRF_COOKIE);
        let (parts, body) = request.into_parts();
        let bytes = match to_bytes(body, 2_000_000).await {
            Ok(bytes) => bytes,
            Err(_) => return AppError::BadRequest("表单过大或无法读取".into()).into_response(),
        };
        let token = url::form_urlencoded::parse(&bytes)
            .find(|(k, _)| k == "csrf_token")
            .map(|(_, v)| v.into_owned());
        if cookie
            .as_ref()
            .zip(token.as_ref())
            .is_none_or(|(cookie, token)| {
                cookie.len() != 64
                    || !sloray_auth::constant_time_eq(cookie.as_bytes(), token.as_bytes())
            })
        {
            return AppError::Forbidden.into_response();
        }
        request = Request::from_parts(parts, Body::from(bytes));
    }
    let rule = if writing && path == "/api/v1/admin/account/password" {
        Some(AccountWrite::Credentials.rule())
    } else if writing && path == "/api/v1/admin/account/avatar" {
        Some(AccountWrite::Avatar.rule())
    } else if writing && path == "/api/v1/admin/users" {
        Some(("users", 60, 30))
    } else if writing && path.starts_with("/api/v1/admin/media") {
        Some(("media", 60, 30))
    } else if writing && path == "/login" {
        Some(("login", 900, 10))
    } else if path.starts_with("/api/v1/comment-captcha/") {
        Some(("comment-captcha", 60, 40))
    } else if path == "/api/v1/comment-auth/github" {
        Some(("comment-oauth", 600, 20))
    } else if writing && path.ends_with("/comments") && !path.contains("/admin/") {
        Some(("comments", 600, 5))
    } else if writing && path == "/api/v1/messages" {
        Some(("messages", 600, 5))
    } else if writing && path.starts_with("/api/v1/pages/") && path.ends_with("/friend-requests") {
        Some(("friend-requests", 900, 5))
    } else if writing && path.ends_with("/view") {
        Some(("views", 60, 120))
    } else if writing && path.ends_with("/like") {
        Some(("likes", 60, 60))
    } else {
        None
    };
    if let Some(rule) = rule {
        let peer = request
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|p| p.0.ip());
        match charge(&state, request.headers(), peer, rule).await {
            Ok(hash) => {
                request.extensions_mut().insert(hash);
            }
            Err(error) => return error.into_response(),
        }
    }
    let csrf = super::session::csrf_token(request.headers());
    let secure = sloray_auth::cookie_is_secure(state.config().await.public_site_url.as_deref());
    let mut response = next.run(request).await;
    // 自渲染管理页所有 form 都插入相同 token，错误回显页也保留可重试能力。
    let rescue_settings =
        state.web.is_none() && matches!(path.as_str(), "/admin/settings" | "/admin/settings/site");
    if (path == "/login" || rescue_settings)
        && response
            .headers()
            .get(header::CONTENT_TYPE)
            .is_some_and(|v| v.as_bytes().starts_with(b"text/html"))
    {
        let (mut parts, body) = response.into_parts();
        match to_bytes(body, 2_000_000).await {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                let mut html = String::with_capacity(text.len() + 200);
                let mut rest = text.as_ref();
                while let Some(start) = rest.find("<form ") {
                    let Some(end) = rest[start..].find('>') else {
                        break;
                    };
                    let end = start + end + 1;
                    html.push_str(&rest[..end]);
                    html.push_str(&format!(
                        "<input type=\"hidden\" name=\"csrf_token\" value=\"{csrf}\">"
                    ));
                    rest = &rest[end..];
                }
                html.push_str(rest);
                parts.headers.remove(header::CONTENT_LENGTH);
                parts.headers.append(
                    header::SET_COOKIE,
                    HeaderValue::from_str(&super::session::csrf_cookie(&csrf, secure))
                        .expect("hex token cookie"),
                );
                response = Response::from_parts(parts, Body::from(html));
            }
            Err(e) => return AppError::Internal(anyhow::anyhow!(e)).into_response(),
        }
    }
    response
}
