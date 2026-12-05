//! Admin-gated, same-origin HTML fragment. No state is emitted before auth.
use std::{fmt::Write, path::Path};

use axum::{
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use sloray_content::{Actor, page_dto::PageSummary, themes};

use super::template::Template;
use crate::{
    html::escape,
    routes::{feeds, session},
    state::AppState,
};

pub(crate) struct ThemeWorkbench(Template);

impl ThemeWorkbench {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        let source = std::fs::read_to_string(dir.join("partials/theme-workbench.html"))?;
        Ok(Self(Template::parse(
            &source,
            &[
                ("__SLORAY_THEME_LIBRARY_JSON__", 1),
                ("__SLORAY_THEME_STATE_JSON__", 1),
                ("<!--sl:slot:theme-dock-pages-->", 8),
            ],
        )?))
    }

    pub(crate) async fn respond(&self, state: &AppState, headers: &HeaderMap) -> Response {
        let user = match session::optional_user(state, headers).await {
            Ok(Some(user)) if user.role == "admin" => user,
            Ok(_) => return forbidden(),
            Err(error) => {
                tracing::debug!(%error, "theme workbench session unavailable");
                return forbidden();
            }
        };
        let result = async {
            let db = state.db().await?;
            let actor = Actor {
                id: user.id,
                admin: true,
            };
            let (library, theme, pages) = tokio::join!(
                themes::list(&db, actor),
                themes::state(&db),
                feeds::list_pages(&db)
            );
            let library = serde_json::to_string(&library?).map_err(anyhow::Error::from)?;
            let theme = serde_json::to_string(&theme?).map_err(anyhow::Error::from)?;
            let choices = dock_choices(&pages.unwrap_or_default());
            Ok::<_, crate::AppError>(
                self.0
                    .render(&[&escape(&library), &escape(&theme), &choices]),
            )
        }
        .await;
        match result {
            Ok(html) => respond(StatusCode::OK, html),
            Err(error) => {
                tracing::warn!(%error, "theme workbench fragment unavailable");
                respond(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "<p role=\"alert\">暂时无法读取主题库。</p>".into(),
                )
            }
        }
    }
}

fn dock_choices(pages: &[PageSummary]) -> String {
    let mut result = String::new();
    for page in pages.iter().filter(|page| page.show_in_nav) {
        let _ = write!(
            result,
            r#"<label class="checkbox-label"><input type="checkbox" value="page:{}" data-dock-rule-choice>{}</label>"#,
            escape(&page.slug),
            escape(&page.title)
        );
    }
    result
}

fn forbidden() -> Response {
    respond(
        StatusCode::FORBIDDEN,
        "<p>请使用管理员账号登录。</p>".into(),
    )
}

fn respond(status: StatusCode, html: String) -> Response {
    (
        status,
        [
            (header::CACHE_CONTROL, "private, no-store"),
            (header::VARY, "Cookie"),
        ],
        Html(html),
    )
        .into_response()
}
