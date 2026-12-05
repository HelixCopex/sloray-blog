//! Authenticated administrator media page. Upload and delete are JSON API operations.
use std::path::Path;

use axum::{
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::Response,
};

use super::public_shell::{PageView, PublicChrome, PublicShell};
use crate::{routes::session, state::AppState};

pub(crate) struct AdminMediaShell {
    allowed: PublicShell,
    forbidden: PublicShell,
    unavailable: PublicShell,
}

impl AdminMediaShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        Ok(Self {
            allowed: PublicShell::load_admin_media(dir, "admin-media.html")?,
            forbidden: PublicShell::load_admin_media(dir, "admin-media-forbidden.html")?,
            unavailable: PublicShell::load_admin_media(dir, "admin-media-unavailable.html")?,
        })
    }

    pub(crate) async fn respond(&self, state: &AppState, headers: &HeaderMap) -> Response {
        let (template, account, chrome, status) = match session::optional_user(state, headers).await
        {
            Ok(Some(user)) if user.is_admin() => (
                &self.allowed,
                user.display_name,
                PublicChrome::load_admin(state, user.id).await,
                StatusCode::OK,
            ),
            Ok(Some(user)) => {
                let mut chrome = PublicChrome::load_admin_guest(state).await;
                chrome.session = Some(Some((user.id, false)));
                (
                    &self.forbidden,
                    user.display_name,
                    chrome,
                    StatusCode::FORBIDDEN,
                )
            }
            Ok(None) => {
                let chrome = PublicChrome::load_admin_redirect(state).await;
                let mut response =
                    chrome.response(StatusCode::FOUND, String::new(), "no-store", headers);
                response
                    .headers_mut()
                    .insert(header::LOCATION, HeaderValue::from_static("/login"));
                return response;
            }
            Err(error) => {
                tracing::warn!(%error, "administrator media session unavailable");
                let mut chrome = PublicChrome::load_admin_guest(state).await;
                chrome.session = None;
                (
                    &self.unavailable,
                    String::new(),
                    chrome,
                    StatusCode::SERVICE_UNAVAILABLE,
                )
            }
        };
        let page = PageView {
            title: "媒体管理".into(),
            description: None,
            canonical_path: "/admin/media".into(),
            body: String::new(),
            status,
            dock_kind: "admin",
        };
        chrome.response(
            status,
            template.render_admin(&page, &chrome, &account),
            "no-store",
            headers,
        )
    }
}
