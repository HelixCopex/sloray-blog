//! Tag directory content and its shared public layout.
use super::public_shell::{PageView, PublicShell, encode_component};
use crate::{html, state::AppState};
use axum::{
    http::{HeaderMap, StatusCode, Uri},
    response::Response,
};
use sloray_content::tag_directory::{self, TagDirectory};
use std::{fmt::Write, path::Path};
use uuid::Uuid;

const PAGE_SIZE: u32 = 48;

pub(super) struct TagsPage {
    cursor: Option<String>,
    directory: Option<TagDirectory>,
    pub(super) status: StatusCode,
}

impl TagsPage {
    pub(super) async fn load(state: &AppState, query: Option<&str>) -> Self {
        let cursor = query.and_then(|query| {
            url::form_urlencoded::parse(query.as_bytes())
                .find(|(key, _)| key == "cursor")
                .and_then(|(_, value)| (!value.is_empty()).then(|| value.into_owned()))
        });
        let token = match cursor.as_deref().map(Uuid::parse_str).transpose() {
            Ok(token) => token,
            Err(_) => {
                return Self {
                    cursor,
                    directory: None,
                    status: StatusCode::BAD_REQUEST,
                };
            }
        };
        let directory = match state.db().await {
            Ok(db) => tag_directory::list(&db, token, PAGE_SIZE).await.ok(),
            Err(_) => None,
        };
        let status = if directory.is_some() {
            StatusCode::OK
        } else {
            StatusCode::SERVICE_UNAVAILABLE
        };
        Self {
            cursor,
            directory,
            status,
        }
    }

    pub(super) fn canonical_path(&self) -> String {
        if let Some(cursor) = &self.cursor {
            format!("/tags?cursor={}", encode_component(cursor))
        } else {
            "/tags".into()
        }
    }

    pub(super) fn content(&self) -> String {
        let mut content = String::new();
        if let Some(directory) = self.directory.as_ref().filter(|d| !d.items.is_empty()) {
            content.push_str(r#"<ul class="tag-list tag-directory-list">"#);
            for tag in &directory.items {
                let slug = html::escape(&encode_component(&tag.slug));
                let _ = write!(
                    content,
                    r#"<li><a href="/tags/{slug}">{}</a></li>"#,
                    html::escape(&tag.name)
                );
            }
            content.push_str("</ul>");
        } else {
            let message = match (self.status, self.cursor.is_some()) {
                (StatusCode::OK, true) => "已经浏览完所有标签。",
                (StatusCode::OK, false) => "还没有公开标签。",
                (StatusCode::BAD_REQUEST, _) => "这个分页链接无效。",
                _ => "暂时无法读取标签，请稍后再试。",
            };
            let _ = write!(content, r#"<p class="muted">{message}</p>"#);
        }
        content.push_str(r#"<nav class="tag-directory-nav" aria-label="标签目录分页">"#);
        if self.cursor.is_some() {
            content.push_str(r#"<a class="button-link text" href="/tags">返回第一页</a>"#);
        }
        if let Some(next) = self.directory.as_ref().and_then(|page| page.next_cursor) {
            let _ = write!(
                content,
                r#"<a class="button-link tonal" rel="next" href="/tags?cursor={next}">下一页</a>"#
            );
        }
        content.push_str("</nav>");
        content
    }
}

pub(crate) struct TagsShell(PublicShell);

impl TagsShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        Ok(Self(PublicShell::load(
            dir,
            "tags.html",
            "<!--sl:slot:tags-body-->",
        )?))
    }

    pub(crate) async fn respond(
        &self,
        state: &AppState,
        uri: &Uri,
        headers: &HeaderMap,
    ) -> Response {
        let tags = TagsPage::load(state, uri.query()).await;
        self.0
            .respond(
                state,
                uri,
                headers,
                PageView {
                    title: "全部标签".into(),
                    description: Some("按标签浏览已发布的文章。".into()),
                    canonical_path: tags.canonical_path(),
                    body: tags.content(),
                    status: tags.status,
                    dock_kind: "other",
                },
            )
            .await
    }
}
