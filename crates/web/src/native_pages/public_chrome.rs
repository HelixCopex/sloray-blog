//! Request context for public documents and cookie-aware HTML responses.
use crate::{
    routes::{feeds, session},
    state::AppState,
};
use axum::{
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use sloray_config::Config;
use sloray_content::{page_dto::PageSummary, site::SiteIdentity, theme_dto::ThemePackage};
use url::Url;
use uuid::Uuid;

pub(super) struct PublicChrome {
    pub(super) config: Config,
    pub(super) theme: ThemePackage,
    pub(super) site: SiteIdentity,
    pub(super) pages: Vec<PageSummary>,
    // Outer option records a successful lookup for a cookie-bearing request.
    // An invalid or absent session does not produce administrative controls.
    pub(super) session: Option<Option<(Uuid, bool)>>,
}

impl PublicChrome {
    pub(super) async fn load(state: &AppState, headers: &HeaderMap) -> Self {
        let config = state.config().await;
        let ((theme, site, pages), session) = tokio::join!(
            async {
                if let Some(db) = state.db_optional().await {
                    let (theme, site, pages) = tokio::join!(
                        sloray_content::themes::state(&db),
                        sloray_content::site::get(&db),
                        feeds::list_pages(&db)
                    );
                    (
                        theme.ok().map(|t| t.package).unwrap_or_default(),
                        site.unwrap_or_default(),
                        pages.unwrap_or_default(),
                    )
                } else {
                    (ThemePackage::default(), SiteIdentity::default(), Vec::new())
                }
            },
            async {
                if headers
                    .get(header::COOKIE)
                    .is_some_and(|cookie| !cookie.is_empty())
                {
                    session::optional_user(state, headers)
                        .await
                        .ok()
                        .map(|user| user.map(|user| (user.id, user.role == "admin")))
                } else {
                    None
                }
            }
        );
        Self {
            config,
            theme,
            site,
            pages,
            session,
        }
    }

    pub(super) fn canonical(&self, path: &str) -> Url {
        let base = self
            .config
            .public_site_url
            .as_deref()
            .and_then(|url| Url::parse(url).ok())
            .unwrap_or_else(|| {
                Url::parse("http://localhost:4321").expect("fixed default site URL")
            });
        let (path, query) = path
            .split_once('?')
            .map_or((path, None), |(path, query)| (path, Some(query)));
        let mut result = base;
        result.set_path(path);
        result.set_fragment(None);
        result.set_query(query);
        result
    }

    pub(super) fn response(
        &self,
        status: StatusCode,
        body: String,
        cache: &'static str,
        headers: &HeaderMap,
    ) -> Response {
        let mut response = (
            status,
            [(header::CACHE_CONTROL, cache), (header::VARY, "Cookie")],
            Html(body),
        )
            .into_response();
        if self.session.is_some() {
            let cookie = session::csrf_cookie(
                &session::csrf_token(headers),
                sloray_auth::cookie_is_secure(self.config.public_site_url.as_deref()),
            );
            if let Ok(value) = cookie.parse() {
                response.headers_mut().append(header::SET_COOKIE, value);
            }
        }
        response
    }
}
