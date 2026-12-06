//! 公开 HTML 的响应策略：条件请求、共享缓存头与预压缩字节。
//!
//! 与 [`crate::page_cache`] 分开：那里只管"字节还在不在"，这里只管
//! "字节怎么变成 HTTP 响应"。两者混在一起时，一个文件同时承担缓存失效、
//! 内容协商和 gzip，很难一眼看出哪条路径会写 `Cache-Control`。
use axum::{
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use std::{future::Future, sync::Arc};

use crate::{page_cache::Lookup, state::AppState};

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
    !headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .any(|value| value.contains(sloray_auth::SESSION_COOKIE))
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
pub(crate) fn etag(body: &str) -> String {
    format!(r#""{}""#, hex::encode(sloray_auth::token_hash(body)))
}

fn if_none_match(headers: &HeaderMap, etag: &str) -> bool {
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
pub(crate) fn private(html: String, cookie: Option<&str>, headers: &HeaderMap) -> Response {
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
    let _ = headers;
    response
}

fn accepts_gzip(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|part| {
            let part = part.trim().to_ascii_lowercase();
            let (name, quality) = part
                .split_once(";q=")
                .map_or((part.as_str(), 1.0), |(name, quality)| {
                    (name.trim(), quality.trim().parse::<f32>().unwrap_or(0.0))
                });
            name == "gzip" && quality > 0.0
        })
}

/// Turn final bytes into the public HTML response, honouring `If-None-Match`.
///
/// `gzip` is the pre-compressed form when the cache already holds one. Passing
/// it avoids recompressing on every hit; without it the body is compressed here,
/// which only happens on a miss.
pub(crate) fn finish(body: &str, gzip: Option<&Arc<[u8]>>, headers: &HeaderMap) -> Response {
    let etag = etag(body);
    let mut response = if if_none_match(headers, &etag) {
        StatusCode::NOT_MODIFIED.into_response()
    } else if let Some(gzip) = gzip.filter(|_| accepts_gzip(headers)) {
        let mut response = (
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            gzip.to_vec(),
        )
            .into_response();
        response
            .headers_mut()
            .insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        response
    } else {
        Html(body.to_owned()).into_response()
    };
    let out = response.headers_mut();
    if let Ok(value) = etag.parse() {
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
    let epoch = state.content_epoch().await;
    if let Some(epoch) = epoch
        && let Lookup::Hit(page) = state.pages.get(&key, epoch)
    {
        return finish(&page.body, page.gzip.as_ref(), headers);
    }
    let rendered = match render.await {
        Ok(rendered) => rendered,
        Err(response) => return *response,
    };
    let Some(epoch) = epoch else {
        return finish(&rendered, None, headers);
    };
    match state
        .pages
        .store(key, epoch, std::sync::Arc::from(rendered.as_str()))
    {
        Some(page) => finish(&page.body, page.gzip.as_ref(), headers),
        None => finish(&rendered, None, headers),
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
    let epoch = state.content_epoch().await;
    if let Some(epoch) = epoch
        && let Lookup::Hit(page) = state.pages.get(&key, epoch)
    {
        return finish(&page.body, page.gzip.as_ref(), headers);
    }
    let Rendered { html, complete } = render.await;
    if !complete {
        // Retry next request instead of pinning a partial page for the whole epoch.
        let mut response = finish(&html, None, headers);
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        return response;
    }
    let rendered = html;
    let Some(epoch) = epoch else {
        return finish(&rendered, None, headers);
    };
    // One gzip pass per write, then every reader reuses those bytes.
    let stored = state
        .pages
        .store(key, epoch, std::sync::Arc::from(rendered.as_str()));
    match stored {
        Some(page) => finish(&page.body, page.gzip.as_ref(), headers),
        None => finish(&rendered, None, headers),
    }
}
