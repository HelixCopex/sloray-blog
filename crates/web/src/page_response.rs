//! 公开 HTML 的响应策略：条件请求、共享缓存头与预压缩字节。
//!
//! 与 [`crate::page_cache`] 分开：那里只管"字节还在不在"，这里只管
//! "字节怎么变成 HTTP 响应"。两者混在一起时，一个文件同时承担缓存失效、
//! 内容协商和 gzip，很难一眼看出哪条路径会写 `Cache-Control`。
use axum::{
    body::{Body, Bytes},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use std::future::Future;

use crate::{page_cache::Lookup, state::AppState};

const HTML: &str = "text/html; charset=utf-8";

/// A request may be served from (and stored into) the shared page cache only
/// when its HTML cannot depend on who is asking.
///
/// The single reliable signal is "no session cookie at all". A visitor holding
/// only the CSRF cookie gets exactly the anonymous page — the CSRF cookie is
/// never needed to *read* a page, and `clientWrite` fetches a fresh one from
/// `/api/v1/auth/session` before any write. Anything else (a session cookie,
/// however invalid) takes the uncached path, so admin navigation and edit links
/// can never be served to another reader.
pub(crate) fn anonymous(headers: &HeaderMap) -> bool {
    !cookies(headers).any(|(name, _)| name == sloray_auth::SESSION_COOKIE)
}

/// Parse the `Cookie` header into `(name, value)` pairs.
///
/// `str::contains` would treat a value or an unrelated cookie whose *name*
/// merely contains `sloray_session` as a session. Only an exact cookie name may
/// select the private path; a false negative here would let session-aware HTML
/// into the shared cache.
fn cookies<'a>(headers: &'a HeaderMap) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| {
            let pair = pair.trim();
            let (name, value) = pair.split_once('=')?;
            Some((name.trim(), value.trim()))
        })
}

/// Cache key for one public URL. The query string is part of the key because
/// pagination, tag filters and widget indices change the bytes.
pub(crate) fn key(path: &str, query: Option<&str>) -> String {
    match query.filter(|query| !query.is_empty()) {
        Some(query) => format!("{path}?{query}"),
        None => path.to_owned(),
    }
}

/// Strong validator over the exact response bytes, matching the article page.
pub(crate) fn etag(body: &[u8]) -> String {
    format!(r#""{}""#, hex::encode(sloray_auth::digest(body)))
}

pub(crate) fn if_none_match(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|tag| {
            let tag = tag.trim();
            tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == etag
        })
}

/// A rendered page plus whether its bytes may be stored for the whole epoch.
///
/// A page that rendered *degraded* — a sub-read failed and a placeholder was shown
/// instead — must not be cached: the epoch only moves on content writes, so a
/// transient database error would otherwise be served until someone next publishes.
pub(crate) struct Rendered {
    pub(crate) html: String,
    pub(crate) complete: bool,
}

impl Rendered {
    pub(crate) fn complete(html: String) -> Self {
        Self {
            html,
            complete: true,
        }
    }

    pub(crate) fn degraded(html: String) -> Self {
        Self {
            html,
            complete: false,
        }
    }
}

/// A response that must never be shared: session-aware HTML and error states.
pub(crate) fn private(html: String, cookie: Option<&str>) -> Response {
    let mut response = Html(html).into_response();
    let out = response.headers_mut();
    out.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    out.insert(header::VARY, HeaderValue::from_static("Cookie"));
    if let Some(cookie) = cookie
        && let Ok(value) = cookie.parse()
    {
        out.append(header::SET_COOKIE, value);
    }
    response
}

fn accepts_gzip(headers: &HeaderMap) -> bool {
    let mut gzip = None;
    let mut wildcard = false;
    for coding in headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|line| line.split(','))
    {
        let mut parts = coding.split(';');
        let name = parts.next().unwrap_or_default().trim();
        let quality = parts.next().map_or(1.0, |q| {
            q.trim()
                .split_once('=')
                .filter(|(key, _)| key.trim().eq_ignore_ascii_case("q"))
                .and_then(|(_, v)| v.trim().parse::<f32>().ok())
                .unwrap_or(0.0)
        });
        let allowed = quality > 0.0 && quality <= 1.0;
        if name.eq_ignore_ascii_case("gzip") {
            gzip = Some(allowed);
        } else if name == "*" {
            wildcard = allowed;
        }
    }
    gzip.unwrap_or(wildcard)
}

/// Turn final bytes into the public HTML response, honouring `If-None-Match`.
///
/// `gzip` is the pre-compressed form when the cache already holds one. Passing
/// it avoids recompressing on every hit; without it the body is compressed here,
/// which only happens on a miss.
///
/// `etag` is the validator stored with a cache entry. It is computed from the
/// identity bytes exactly once; every hit reuses it instead of hashing the
/// document again. Without it (a degraded or uncached response) the value is
/// computed here.
pub(crate) fn finish(
    body: Bytes,
    gzip: Option<&Bytes>,
    validator: Option<&str>,
    headers: &HeaderMap,
) -> Response {
    let computed;
    let validator = match validator {
        Some(validator) => validator,
        None => {
            computed = etag(&body);
            &computed
        }
    };
    let mut response = if if_none_match(headers, validator) {
        StatusCode::NOT_MODIFIED.into_response()
    } else if let Some(gzip) = gzip.filter(|_| accepts_gzip(headers)) {
        let mut response = Response::new(Body::from(gzip.clone()));
        response
            .headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static(HTML));
        response
            .headers_mut()
            .insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        response
    } else {
        let mut response = Response::new(Body::from(body));
        response
            .headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static(HTML));
        response
    };
    let out = response.headers_mut();
    if let Ok(value) = validator.parse() {
        out.insert(header::ETAG, value);
    }
    // `no-cache` means "revalidate", not "do not store": a repeat visit costs one
    // conditional request and gets a 304. A shared cache may revalidate the same
    // way, which is why the ETag is strong and covers the final bytes.
    out.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, no-cache"),
    );
    // `Vary: Cookie` because a session changes the page; `Accept-Encoding`
    // because the body may be sent compressed.
    out.insert(
        header::VARY,
        HeaderValue::from_static("Cookie, Accept-Encoding"),
    );
    response
}

/// A complete-but-degraded render: readable, but it must not acquire a
/// validator or be stored. An ETag would invite clients and shared caches to
/// revalidate bytes that are expected to change on the very next request.
fn no_store(body: Bytes) -> Response {
    let mut response = Response::new(Body::from(body));
    let out = response.headers_mut();
    out.insert(header::CONTENT_TYPE, HeaderValue::from_static(HTML));
    out.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// Like [`respond`], but the render may decline to produce a cacheable page.
///
/// `render` returns `Err(response)` for states that must not be cached — a
/// withdrawn post, an unrenderable artifact, a legacy fallback. Those responses
/// pass through untouched, so they keep their own status and `Cache-Control`.
pub(crate) async fn respond_try<F>(
    state: &AppState,
    headers: &HeaderMap,
    key: String,
    render: F,
) -> Response
where
    F: Future<Output = Result<String, Box<Response>>>,
{
    let generation = state.pages.generation();
    let epoch = if anonymous(headers) {
        state.content_epoch().await
    } else {
        None
    };
    if let Some(epoch) = epoch
        && let Lookup::Hit(page) = state.pages.get_current(&key, epoch, generation)
    {
        return finish(page.body, page.gzip.as_ref(), Some(&page.etag), headers);
    }
    let rendered = match render.await {
        Ok(rendered) => rendered,
        Err(response) => return *response,
    };
    let body = Bytes::from(rendered);
    let Some(epoch) = epoch else {
        return no_store(body);
    };
    // A write may have committed while the render ran. Installing those bytes
    // under the old epoch would serve pre-write HTML until the notification
    // reaches this process; miss the cache for this response instead.
    if state.content_epoch().await != Some(epoch) {
        return no_store(body);
    }
    match state
        .pages
        .store_current(key, epoch, generation, body.clone())
    {
        Some(page) => finish(page.body, page.gzip.as_ref(), Some(&page.etag), headers),
        None => finish(body, None, None, headers),
    }
}

/// Answer a public, anonymous HTML request from the shared cache.
///
/// `render` runs only on a miss and returns the complete document. It is never
/// called for a request that carries a session cookie — the caller decides that
/// before reaching here.
pub(crate) async fn respond<F>(
    state: &AppState,
    headers: &HeaderMap,
    key: String,
    render: F,
) -> Response
where
    F: Future<Output = Rendered>,
{
    respond_try(state, headers, key, async {
        let Rendered { html, complete } = render.await;
        if complete {
            Ok(html)
        } else {
            Err(Box::new(no_store(Bytes::from(html))))
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn one_header(name: header::HeaderName, value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(name, HeaderValue::from_str(value).unwrap());
        headers
    }

    #[test]
    fn only_an_exact_session_cookie_name_takes_the_private_path() {
        assert!(anonymous(&one_header(header::COOKIE, "sloray_csrf=abc")));
        // A different cookie whose name merely contains the session name is not
        // a session: matching by substring would needlessly bypass the cache.
        assert!(anonymous(&one_header(
            header::COOKIE,
            "not_sloray_session=abc; theme=dark"
        )));
        assert!(!anonymous(&one_header(
            header::COOKIE,
            "theme=dark; sloray_session=abc"
        )));
        assert!(!anonymous(&one_header(
            header::COOKIE,
            "sloray_session=abc"
        )));
    }

    #[test]
    fn gzip_quality_and_wildcards_are_honoured() {
        assert!(accepts_gzip(&one_header(
            header::ACCEPT_ENCODING,
            "br, gzip;q=0.8"
        )));
        assert!(accepts_gzip(&one_header(
            header::ACCEPT_ENCODING,
            "*;q=0.5"
        )));
        assert!(!accepts_gzip(&one_header(
            header::ACCEPT_ENCODING,
            "gzip;q=0"
        )));
        assert!(!accepts_gzip(&one_header(header::ACCEPT_ENCODING, "br")));
        assert!(!accepts_gzip(&one_header(
            header::ACCEPT_ENCODING,
            "*;q=1, gzip; q=0"
        )));
    }

    #[test]
    fn the_validator_covers_the_identity_bytes() {
        assert_eq!(etag(b"<p>same</p>"), etag(b"<p>same</p>"));
        assert_ne!(etag(b"<p>same</p>"), etag(b"<p>other</p>"));
        assert!(if_none_match(
            &one_header(header::IF_NONE_MATCH, "W/\"x\", \"y\""),
            "\"y\""
        ));
        assert!(if_none_match(
            &one_header(header::IF_NONE_MATCH, "*"),
            "\"y\""
        ));
        assert!(!if_none_match(
            &one_header(header::IF_NONE_MATCH, "\"x\""),
            "\"y\""
        ));
    }

    #[test]
    fn a_degraded_response_carries_no_validator() {
        let response = no_store(Bytes::from_static(b"<p>partial</p>"));
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert!(response.headers().get(header::ETAG).is_none());
    }
}
