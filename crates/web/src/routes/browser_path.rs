//! Astro matched an optional trailing slash. Keep those browser routes working
//! without replaying POST bodies or rewriting the established Rust API paths.
use axum::{
    Router,
    extract::Request,
    http::{Method, Uri},
};
use tower::Service;

pub(super) fn compatible(router: Router) -> Router {
    Router::new().fallback_service(tower::service_fn(move |mut request: Request| {
        let mut inner = router.clone();
        if let Some(uri) = normalized(request.method(), request.uri()) {
            *request.uri_mut() = uri;
        }
        async move { inner.call(request).await }
    }))
}

fn normalized(method: &Method, uri: &Uri) -> Option<Uri> {
    let path = uri.path().strip_suffix('/')?;
    if path.is_empty() || path.ends_with('/') || path.starts_with("//") {
        return None;
    }
    let matches = match *method {
        Method::GET | Method::HEAD => browser_read(path),
        Method::POST => matches!(
            path,
            "/admin/tags"
                | "/admin/friend-requests"
                | "/admin/users"
                | "/admin/settings"
                | "/admin/settings/site"
                | "/admin/preview"
                | "/admin/pages/preview"
                | "/admin/image-source"
        ),
        _ => false,
    };
    if !matches {
        return None;
    }
    let mut parts = uri.clone().into_parts();
    parts.path_and_query = Some(match uri.query() {
        Some(query) => format!("{path}?{query}").parse().ok()?,
        None => path.parse().ok()?,
    });
    Uri::from_parts(parts).ok()
}

fn browser_read(path: &str) -> bool {
    if matches!(
        path,
        "/rss.xml"
            | "/sitemap.xml"
            | "/fragments/widgets"
            | "/admin/posts"
            | "/admin/pages"
            | "/admin/media"
            | "/admin/themes"
            | "/admin/themes/workbench"
            | "/admin/comments"
            | "/admin/messages"
            | "/admin/friend-requests"
            | "/admin/users"
            | "/admin/settings"
            | "/admin/settings/site"
            | "/admin/tags"
    ) {
        return true;
    }
    let mut segments = path[1..].split('/');
    match (
        segments.next(),
        segments.next(),
        segments.next(),
        segments.next(),
    ) {
        (Some("posts" | "tags"), Some(slug), None, None) => !slug.is_empty(),
        (Some("admin"), Some("posts" | "pages"), Some(id), None) => !id.is_empty(),
        (Some(slug), None, None, None) => {
            !slug.starts_with('_')
                && !slug.contains('.')
                && !matches!(
                    slug,
                    "api" | "admin" | "healthz" | "readyz" | "setup" | "login" | "logout"
                )
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_only_known_browser_paths_and_preserves_query() {
        for (path, expected) in [
            ("/about/", "/about"),
            ("/tags/", "/tags"),
            (
                "/tags/%E6%A0%87%E7%AD%BE/?q=%2F&after=a+b",
                "/tags/%E6%A0%87%E7%AD%BE?q=%2F&after=a+b",
            ),
            ("/admin/pages/new/", "/admin/pages/new"),
            ("/admin/comments/?view=rules", "/admin/comments?view=rules"),
        ] {
            assert_eq!(
                normalized(&Method::GET, &path.parse().unwrap())
                    .unwrap()
                    .to_string(),
                expected
            );
        }
        assert_eq!(
            normalized(&Method::POST, &"/admin/tags/?q=x".parse().unwrap())
                .unwrap()
                .to_string(),
            "/admin/tags?q=x"
        );
        for path in [
            "/",
            "/api/v1/ping/",
            "/login/",
            "/_astro/asset/",
            "/favicon.svg/",
            "/about//",
        ] {
            assert!(
                normalized(&Method::GET, &path.parse().unwrap()).is_none(),
                "{path}"
            );
        }
        assert!(normalized(&Method::POST, &"/api/v1/admin/posts/".parse().unwrap()).is_none());
    }
}
