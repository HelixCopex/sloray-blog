//! The admin themes page mounts the independently authenticated workbench.
use std::path::Path;

use axum::{
    http::{HeaderMap, StatusCode},
    response::Response,
};

use super::public_shell::{PageView, PublicChrome, PublicShell};
use crate::{routes::session, state::AppState};

pub(crate) struct AdminThemesShell {
    allowed: PublicShell,
    forbidden: PublicShell,
}

impl AdminThemesShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        Ok(Self {
            allowed: PublicShell::load_admin_themes(dir, false)?,
            forbidden: PublicShell::load_admin_themes(dir, true)?,
        })
    }

    pub(crate) async fn respond(&self, state: &AppState, headers: &HeaderMap) -> Response {
        let session = session::optional_user(state, headers).await;
        let (template, account, chrome, status) = match session {
            Ok(Some(user)) if user.is_admin() => (
                &self.allowed,
                user.display_name,
                PublicChrome::load_admin(state, user.id).await,
                StatusCode::OK,
            ),
            result => {
                let mut chrome = PublicChrome::load_admin_guest(state).await;
                if result.is_err() {
                    chrome.session = None;
                }
                (
                    &self.forbidden,
                    String::new(),
                    chrome,
                    StatusCode::FORBIDDEN,
                )
            }
        };
        let page = PageView {
            title: "主题管理".into(),
            description: None,
            canonical_path: "/admin/themes".into(),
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
