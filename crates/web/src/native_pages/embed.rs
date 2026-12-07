//! Native, in-process TypeScript embeds and request-time preview support.
//!
//! Author code is only ever turned into text: [`Compiler::document`] builds the
//! sandboxed `srcdoc` for a `PageBlock::Embed`, and preview methods render
//! Markdown through the same trusted native renderer as persisted artifacts.
//! No child process, Node binary, or network lookup is involved.

use std::sync::{Arc, LazyLock};

use anyhow::{Result, ensure};

use crate::article_artifact::RenderedBlock;

pub(crate) mod document;
mod preview;
mod transpile;

pub(crate) use preview::EditorPreview;

const INPUT_LIMIT: usize = 512_000;

/// One CPU budget for every native transpile and Markdown preview in the
/// process. Two cores must still serve unrelated Axum requests.
static WORK_PERMITS: LazyLock<Arc<tokio::sync::Semaphore>> = LazyLock::new(|| {
    let permits = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .clamp(1, 4);
    Arc::new(tokio::sync::Semaphore::new(permits))
});

/// Shared, immutable preview state loaded once at Axum startup.
pub(crate) struct Compiler {
    /// Bounded transpile cache shared by every editor and public embed request.
    transpiler: transpile::Transpiler,
}

pub(crate) enum Document {
    Ready(String),
    Invalid(Option<String>),
}

impl Compiler {
    /// Every Axum page shares this compiler; it never spawns a subprocess.
    pub(crate) fn new() -> Self {
        Self {
            transpiler: transpile::Transpiler::default(),
        }
    }

    /// Transpile the author's TypeScript and assemble the opaque-origin iframe
    /// document. The CSP nonce is fresh for every call.
    pub(crate) async fn document(&self, html: &str, css: &str, ts: &str) -> Result<Document> {
        ensure!(
            html.len()
                .saturating_add(css.len())
                .saturating_add(ts.len())
                <= INPUT_LIMIT,
            "embed input too large"
        );
        let script = if ts.trim().is_empty() {
            String::new()
        } else {
            match self.transpiler.clone().transpile(ts.to_owned()).await? {
                Ok(script) => script,
                Err(message) => return Ok(Document::Invalid(Some(message))),
            }
        };
        Ok(Document::Ready(document::render(html, css, &script)))
    }

    pub(super) async fn comments(&self, sources: &[&str]) -> Result<Vec<String>> {
        ensure!(
            sources.len() <= 20
                && sources.iter().map(|source| source.len()).sum::<usize>() <= INPUT_LIMIT,
            "comment preview batch too large"
        );
        Ok(sources
            .iter()
            .map(|source| sloray_content::comment_markdown::render(source))
            .collect())
    }

    pub(super) async fn editor_preview(
        &self,
        state: &crate::state::AppState,
        markdown: &str,
    ) -> Result<EditorPreview> {
        // The editor shell only needs the thumbnail-backfill candidates; the
        // live `/admin/preview` request asks for every image explicitly.
        self.render_preview(state, markdown, true, false, false)
            .await
    }

    pub(super) async fn render_preview(
        &self,
        state: &crate::state::AppState,
        markdown: &str,
        source_positions: bool,
        measure_diagrams: bool,
        all_images: bool,
    ) -> Result<EditorPreview> {
        preview::render(
            state,
            markdown,
            source_positions,
            measure_diagrams,
            all_images,
        )
        .await
    }

    pub(super) async fn page_preview(
        &self,
        state: &crate::state::AppState,
        blocks: Vec<PageMarkdown<'_>>,
    ) -> Result<std::collections::BTreeMap<i32, RenderedBlock>> {
        preview::page(state, blocks).await
    }
}

#[derive(serde::Serialize)]
pub(super) struct PageMarkdown<'a> {
    pub index: i32,
    pub markdown: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_prefix: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compiler() -> Compiler {
        Compiler::new()
    }

    #[tokio::test]
    async fn embeds_are_transpiled_without_a_subprocess() {
        let document = compiler()
            .document(
                "<output></output>",
                "output{color:teal}",
                "const value: number = 1;",
            )
            .await
            .unwrap();
        let Document::Ready(document) = document else {
            panic!("expected a document");
        };
        assert!(document.starts_with("<!doctype html>"));
        assert!(document.contains("default-src 'none'"));
        assert!(document.contains("data:text/javascript;base64,"));
        assert!(document.contains("data:text/css;base64,"));
        assert_eq!(document.matches(r#"rel="license""#).count(), 2);
        assert!(!document.contains(": number"));
        assert!(!document.contains("node"));
    }

    #[tokio::test]
    async fn syntax_errors_are_classified_as_invalid() {
        let result = compiler()
            .document("", "", "const value: = ;")
            .await
            .unwrap();
        match result {
            Document::Invalid(Some(message)) => {
                assert!(message.starts_with("TypeScript 语法错误"));
            }
            _ => panic!("expected a compile diagnostic"),
        }
    }

    #[tokio::test]
    async fn empty_typescript_renders_markup_only() {
        let Document::Ready(document) = compiler().document("<p>hi</p>", "", "").await.unwrap()
        else {
            panic!("expected a document");
        };
        assert!(document.contains("<p>hi</p>"));
        assert!(!document.contains(r#"<script type="module""#));
        assert!(document.contains("script-src 'nonce-"));
    }

    #[tokio::test]
    async fn over_limit_input_is_rejected_before_transpiling() {
        let html = "a".repeat(INPUT_LIMIT + 1);
        assert!(compiler().document(&html, "", "").await.is_err());
    }

    #[tokio::test]
    async fn comment_previews_use_the_closed_native_renderer() {
        let comments = compiler()
            .comments(&["**bold**", "<b>literal</b>"])
            .await
            .unwrap();
        assert_eq!(comments[0], "<p><strong>bold</strong></p>");
        assert!(comments[1].contains("&lt;b&gt;"));
        assert!(!comments[1].contains("<b>"));
    }
}
