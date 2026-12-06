//! The article editor reads draft and revision data only after authenticating.
mod form;
mod preview;

use std::path::Path;

use axum::{
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use sloray_content::{
    Actor,
    dto::{Post, RevisionPage},
    posts, revisions,
};
use uuid::Uuid;

use super::{
    article::content_not_ready,
    editor_revisions,
    embed::{Compiler, EditorPreview},
    public_shell::{PageView, PublicChrome, PublicShell, encode_component},
    template::Template,
};
use crate::{AppError, routes::session, state::AppState};

const BODY: &str = "<!--sl:slot:admin-post-editor-body-->";

pub(crate) struct PostEditorShell {
    allowed: PublicShell,
    unavailable: PublicShell,
    form: form::Form,
    media: String,
    new_heading: String,
    edit_heading: String,
    error_heading: String,
    dock_delete: String,
    revisions: Template,
    compiler: Option<std::sync::Arc<Compiler>>,
}

impl PostEditorShell {
    pub(crate) fn load(
        dir: &Path,
        compiler: Option<std::sync::Arc<Compiler>>,
    ) -> anyhow::Result<Self> {
        let read = |file| std::fs::read_to_string(dir.join("partials").join(file));
        Ok(Self {
            allowed: PublicShell::load_admin(dir, "admin-post-editor.html", BODY)?,
            unavailable: PublicShell::load_admin(dir, "admin-post-editor-unavailable.html", BODY)?,
            form: form::Form::load(dir)?,
            media: read("post-editor-media.html")?,
            new_heading: read("post-editor-new-heading.html")?,
            edit_heading: read("post-editor-edit-heading.html")?,
            error_heading: read("post-editor-error-heading.html")?,
            dock_delete: read("post-editor-dock-delete.html")?,
            revisions: Template::parse(
                &read("post-editor-revisions.html")?,
                &[
                    ("<!--sl:slot:post-editor-revision-rows-->", 1),
                    ("__SLORAY_POST_EDITOR_REVISION_SEED__", 1),
                    (" __SLORAY_POST_EDITOR_REVISION_FAILED_HIDDEN_ATTR__", 2),
                    (" __SLORAY_POST_EDITOR_REVISION_TABLE_HIDDEN_ATTR__", 1),
                    (" __SLORAY_POST_EDITOR_REVISION_EMPTY_HIDDEN_ATTR__", 1),
                ],
            )?,
            compiler,
        })
    }

    pub(crate) async fn respond(
        &self,
        state: &AppState,
        id: &str,
        headers: &HeaderMap,
    ) -> Response {
        let canonical_path = format!("/admin/posts/{}", encode_component(id));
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
                tracing::warn!(%error, "article editor session unavailable");
                let mut chrome = PublicChrome::load_admin_guest(state).await;
                chrome.session = None;
                let page = error_view(
                    canonical_path,
                    self.error_heading.clone(),
                    StatusCode::SERVICE_UNAVAILABLE,
                );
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
        let (post, revisions, failed) = match document {
            Ok(document) => document,
            Err(error) => {
                let page = error_view(
                    canonical_path,
                    self.error_heading.clone(),
                    error.into_response().status(),
                );
                return chrome.response(
                    page.status,
                    self.allowed.render_editor(
                        &page,
                        &chrome,
                        &user.display_name,
                        &self.dock_delete,
                    ),
                    "no-store",
                    headers,
                );
            }
        };
        let preview = match self
            .preview(post.as_ref().map_or("", |post| &post.body_md))
            .await
        {
            Ok(preview) => preview,
            Err(error) => {
                tracing::warn!(%error, "article editor preview unavailable");
                return content_not_ready();
            }
        };
        let cover = match (
            post.as_ref().and_then(|post| post.cover_media_id),
            state.db().await,
        ) {
            (Some(id), Ok(db)) => sloray_media::uploads::get(&db, &chrome.config, id)
                .await
                .ok()
                .filter(|media| media.ready),
            _ => None,
        };
        let mut body = if post.is_some() {
            self.edit_heading.clone()
        } else {
            self.new_heading.clone()
        };
        body.push_str(
            &self
                .form
                .render(id, post.as_ref(), cover.as_ref(), &preview),
        );
        body.push_str(&self.media);
        let revisions = editor_revisions::history(
            revisions.as_ref(),
            post.as_ref().map(|post| post.body_md.as_str()),
            failed,
        );
        body.push_str(&self.revisions.render(&[
            &revisions.rows,
            &revisions.seed,
            revisions.failed_hidden,
            revisions.table_hidden,
            revisions.empty_hidden,
        ]));
        let page = PageView {
            title: post
                .as_ref()
                .map_or_else(|| "新建文章".into(), |post| format!("编辑：{}", post.title)),
            description: None,
            canonical_path,
            body,
            status: StatusCode::OK,
            dock_kind: "post-editor",
        };
        let delete = if post.is_some() {
            &self.dock_delete
        } else {
            ""
        };
        chrome.response(
            page.status,
            self.allowed
                .render_editor(&page, &chrome, &user.display_name, delete),
            "no-store",
            headers,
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
}

async fn load_document(
    state: &AppState,
    actor: Actor,
    id: &str,
) -> Result<(Option<Post>, Option<RevisionPage>, bool), AppError> {
    if id == "new" {
        return Ok((None, None, false));
    }
    let id = Uuid::parse_str(id).map_err(|_| AppError::BadRequest("文章标识无效。".into()))?;
    let db = state.db().await?;
    let (post, versions) = tokio::join!(
        posts::owned(&db, id, actor),
        revisions::list(&db, actor, id, None, 5)
    );
    let failed = versions.is_err();
    Ok((Some(post?), versions.ok(), failed))
}

fn error_view(canonical_path: String, body: String, status: StatusCode) -> PageView {
    PageView {
        title: "新建文章".into(),
        description: None,
        canonical_path,
        body,
        status,
        dock_kind: "post-editor",
    }
}
