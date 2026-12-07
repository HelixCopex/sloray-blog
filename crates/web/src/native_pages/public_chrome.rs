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
    pub(super) complete: bool,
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
        let (mut chrome, session) = tokio::join!(Self::load_context(state), async {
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
        });
        chrome.session = session;
        chrome
    }

    /// Public page chrome for a caller that already knows whether a session may
    /// be consulted.
    ///
    /// `signed_in == false` is the cacheable case: it performs no session read
    /// at all, so the rendered bytes depend only on public content. Callers must
    /// only pass `false` when the request carries no session cookie.
    pub(super) async fn load_public(
        state: &AppState,
        headers: &HeaderMap,
        signed_in: bool,
    ) -> Self {
        if signed_in {
            return Self::load(state, headers).await;
        }
        let mut chrome = Self::load_context(state).await;
        chrome.session = None;
        chrome
    }

    pub(super) async fn load_authenticated(state: &AppState, user: Uuid, is_admin: bool) -> Self {
        let mut chrome = Self::load_context(state).await;
        chrome.session = Some(Some((user, is_admin)));
        chrome
    }

    pub(super) async fn load_admin(state: &AppState, user: Uuid) -> Self {
        let mut chrome = Self::load_admin_guest(state).await;
        chrome.session = Some(Some((user, true)));
        chrome
    }

    pub(super) async fn load_admin_guest(state: &AppState) -> Self {
        let mut chrome = Self::load_context(state).await;
        // Admin pages keep the built-in colors/styles but honor configured Dock pins.
        chrome.theme = ThemePackage {
            mobile_dock: std::mem::take(&mut chrome.theme.mobile_dock),
            ..ThemePackage::default()
        };
        chrome.session = Some(None);
        chrome
    }

    pub(super) async fn load_admin_redirect(state: &AppState) -> Self {
        Self {
            complete: false,
            config: state.config().await,
            theme: ThemePackage::default(),
            site: SiteIdentity::default(),
            pages: Vec::new(),
            session: Some(None),
        }
    }

    async fn load_context(state: &AppState) -> Self {
        let config = state.config().await;
        let (complete, theme, site, pages) = if let Some(db) = state.db_optional().await {
            let (theme, site, pages) = tokio::join!(
                sloray_content::themes::state(&db),
                sloray_content::site::get(&db),
                feeds::list_pages(&db)
            );
            (
                theme.is_ok() && site.is_ok() && pages.is_ok(),
                theme.ok().map(|t| t.package).unwrap_or_default(),
                site.unwrap_or_default(),
                pages.unwrap_or_default(),
            )
        } else {
            (
                false,
                ThemePackage::default(),
                SiteIdentity::default(),
                Vec::new(),
            )
        };
        Self {
            complete,
            config,
            theme,
            site,
            pages,
            session: None,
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
        let csrf = self.session.is_some().then(|| session::csrf_token(headers));
        self.response_with_csrf(status, body, cache, csrf.as_deref())
    }

    pub(super) fn response_with_csrf(
        &self,
        status: StatusCode,
        body: String,
        cache: &'static str,
        csrf: Option<&str>,
    ) -> Response {
        let mut response = (
            status,
            [(header::CACHE_CONTROL, cache), (header::VARY, "Cookie")],
            Html(body),
        )
            .into_response();
        if let Some(csrf) = csrf {
            let cookie = session::csrf_cookie(
                csrf,
                sloray_auth::cookie_is_secure(self.config.public_site_url.as_deref()),
            );
            if let Ok(value) = cookie.parse() {
                response.headers_mut().append(header::SET_COOKIE, value);
            }
        }
        response
    }
}
