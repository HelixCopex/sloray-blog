//! Authenticated standalone page editor. Save and revisions stay on the JSON API.
mod blocks;
mod form;

use std::path::Path;

use axum::{
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use sloray_content::{
    Actor,
    page_dto::{Page, PageBlock},
    pages,
};
use uuid::Uuid;

use super::{
    article::content_not_ready,
    embed::{Compiler, EditorPreview},
    public_shell::{PageView, PublicChrome, PublicShell, encode_component},
};
use crate::{AppError, routes::session, state::AppState};

const BODY: &str = "<!--sl:slot:admin-page-editor-body-->";

pub(crate) struct PageEditorShell {
    allowed: PublicShell,
    unavailable: PublicShell,
    form: form::Form,
    blocks: blocks::Blocks,
    media: String,
    new_heading: String,
    edit_heading: String,
    error_heading: String,
    dock_delete: String,
    compiler: Option<std::sync::Arc<Compiler>>,
}

impl PageEditorShell {
    pub(crate) fn load(
        dir: &Path,
        compiler: Option<std::sync::Arc<Compiler>>,
    ) -> anyhow::Result<Self> {
        let read = |file| std::fs::read_to_string(dir.join("partials").join(file));
        Ok(Self {
            allowed: PublicShell::load_admin(dir, "admin-page-editor.html", BODY)?,
            unavailable: PublicShell::load_admin(dir, "admin-page-editor-unavailable.html", BODY)?,
            form: form::Form::load(dir)?,
            blocks: blocks::Blocks::load(dir)?,
            media: read("page-editor-media.html")?,
            new_heading: read("page-editor-new-heading.html")?,
            edit_heading: read("page-editor-edit-heading.html")?,
            error_heading: read("page-editor-error-heading.html")?,
            dock_delete: read("page-editor-dock-delete.html")?,
            compiler,
        })
    }

    pub(crate) async fn respond(
        &self,
        state: &AppState,
        id: &str,
        headers: &HeaderMap,
    ) -> Response {
        let canonical_path = format!("/admin/pages/{}", encode_component(id));
        let user = match session::optional_user(state, headers).await {
            Ok(Some(user)) if user.is_admin() => user,
            Ok(Some(_)) => return crate::AppError::Forbidden.into_response(),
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
                tracing::warn!(%error, "page editor session unavailable");
                let mut chrome = PublicChrome::load_admin_guest(state).await;
                chrome.session = None;
                let page = self.error_view(canonical_path, StatusCode::SERVICE_UNAVAILABLE);
                return chrome.response(
                    page.status,
                    self.unavailable.render_admin(&page, &chrome, ""),
                    "no-store",
                    headers,
                );
            }
        };
        let actor = Actor {
            id: user.id,
            admin: true,
        };
        let (chrome, document) = tokio::join!(
            PublicChrome::load_admin(state, user.id),
            load_document(state, actor, id)
        );
        let csrf = session::csrf_token(headers);
        let delete = if id == "new" { "" } else { &self.dock_delete };
        let page = match document {
            Ok(page) => page,
            Err(error) => {
                let page = self.error_view(canonical_path, error.into_response().status());
                return chrome.response_with_csrf(
                    page.status,
                    self.allowed
                        .render_editor(&page, &chrome, &user.display_name, delete),
                    "no-store",
                    Some(&csrf),
                );
            }
        };
        let markdown = page.as_ref().map_or("", |page| page.body_md.as_str());
        let default = Default::default();
        let design = page.as_ref().map_or(&default, |page| &page.design);
        let source = if design
            .blocks
            .iter()
            .any(|block| matches!(block, PageBlock::Body))
        {
            markdown
        } else {
            ""
        };
        let preview = match self.preview(source).await {
            Ok(preview) => preview,
            Err(error) => {
                tracing::warn!(%error, "page editor preview unavailable");
                return content_not_ready();
            }
        };
        let blocks = self.blocks.render(
            design,
            markdown,
            page.as_ref().and_then(|page| page.editor_note.as_deref()),
            &preview,
        );
        let mut body = if page.is_some() {
            self.edit_heading.clone()
        } else {
            self.new_heading.clone()
        };
        body.push_str(&self.form.render(id, page.as_ref(), design, &csrf, &blocks));
        body.push_str(&self.media);
        let view = PageView {
            title: page
                .as_ref()
                .map_or_else(|| "新建页面".into(), |page| format!("编辑：{}", page.title)),
            description: None,
            canonical_path,
            body,
            status: StatusCode::OK,
            dock_kind: "page-editor",
        };
        chrome.response_with_csrf(
            view.status,
            self.allowed
                .render_editor(&view, &chrome, &user.display_name, delete),
            "no-store",
            Some(&csrf),
        )
    }

    async fn preview(&self, markdown: &str) -> anyhow::Result<EditorPreview> {
        if markdown.is_empty() {
            return Ok(EditorPreview {
                html: String::new(),
                images: serde_json::json!([]),
                character_count: 0,
                diagrams: None,
            });
        }
        self.compiler
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("preview renderer missing"))?
            .editor_preview(markdown)
            .await
    }

    fn error_view(&self, canonical_path: String, status: StatusCode) -> PageView {
        PageView {
            title: "新建页面".into(),
            description: None,
            canonical_path,
            body: self.error_heading.clone(),
            status,
            dock_kind: "page-editor",
        }
    }
}

async fn load_document(state: &AppState, actor: Actor, id: &str) -> Result<Option<Page>, AppError> {
    if id == "new" {
        return Ok(None);
    }
    let id = Uuid::parse_str(id).map_err(|_| AppError::BadRequest("页面标识无效。".into()))?;
    Ok(Some(pages::get(&state.db().await?, actor, id).await?))
}
