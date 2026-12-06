//! Only built public assets are available when using Axum without a proxy.
use axum::{
    Router,
    extract::State,
    http::{Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};

use crate::{AppError, AppState};

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/_astro/{*asset}", get(asset))
        .route("/licenses/{*asset}", get(asset))
        .route("/vendor/fcaptcha/{*asset}", get(asset))
        .route("/favicon.svg", get(asset))
        .route("/still-ray.svg", get(asset))
}

fn public_path(uri: &str) -> Option<(&str, bool)> {
    let name = uri.strip_prefix('/')?;
    if matches!(
        name,
        "favicon.svg"
            | "still-ray.svg"
            | "vendor/fcaptcha/fcaptcha-1.53.0.min.js"
            | "vendor/fcaptcha/LICENSE.txt"
    ) {
        return Some((name, false));
    }
    let (dir, tail) = name.split_once('/')?;
    if tail.is_empty()
        || tail.starts_with('.')
        || !tail
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return None;
    }
    match dir {
        "_astro" => Some((name, true)),
        "licenses" if tail.ends_with(".txt") => Some((name, false)),
        _ => None,
    }
}

async fn asset(State(state): State<AppState>, uri: Uri) -> Response {
    let Some((name, immutable)) = public_path(uri.path()) else {
        return AppError::NotFound.into_response();
    };
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    let Ok(path) = tokio::fs::canonicalize(web.client.join(name)).await else {
        return AppError::NotFound.into_response();
    };
    // The signed installer forbids symlinks. Also keep development symlinks
    // from exposing material outside the selected public tree.
    if !path.starts_with(&web.client) {
        return AppError::NotFound.into_response();
    }
    let Ok(bytes) = tokio::fs::read(path).await else {
        return AppError::NotFound.into_response();
    };
    let mime = match name.rsplit('.').next() {
        Some("js" | "mjs") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("woff2") => "font/woff2",
        Some("wasm") => "application/wasm",
        Some("txt") => "text/plain; charset=utf-8",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        _ => "application/octet-stream",
    };
    let cache = if immutable {
        "public, max-age=31536000, immutable"
    } else {
        "public, max-age=3600"
    };
    (
        [(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache)],
        bytes,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::public_path;

    #[test]
    fn public_paths_exclude_internal_trees_and_traversal() {
        assert_eq!(
            public_path("/_astro/code-abc.js"),
            Some(("_astro/code-abc.js", true))
        );
        assert_eq!(
            public_path("/licenses/Roboto.txt"),
            Some(("licenses/Roboto.txt", false))
        );
        for path in [
            "/server/embed-worker.mjs",
            "/_astro/../private",
            "/_astro/%2e%2e",
            "/_astro/a%2fb",
            "/licenses/cache.db",
            "/vendor/fcaptcha/other.js",
            "/__sloray-native-shell/home",
        ] {
            assert!(public_path(path).is_none(), "{path}");
        }
    }
}
