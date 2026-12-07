//! Native standalone pages: artifact-backed blocks plus in-process embeds.
use std::{path::Path, sync::Arc, time::Duration};

use anyhow::Context;
use axum::{
    http::{HeaderMap, StatusCode, Uri},
    response::Response,
};

use super::{
    NotFoundShell,
    embed::Compiler,
    public_shell::{PageView, PublicChrome, PublicShell, Resource, encode_component},
    standalone_body::{Contents, StandaloneBody, compile_embeds},
};
use crate::{
    article_artifact::{PageLoadError, PageSnapshot, load_page},
    state::AppState,
};

pub(crate) struct StandaloneShell {
    layout: PublicShell,
    missing: NotFoundShell,
    unavailable: PublicShell,
    body: StandaloneBody,
    compiler: Arc<Compiler>,
}

impl StandaloneShell {
    pub(crate) fn load(dir: &Path, compiler: Arc<Compiler>) -> anyhow::Result<Self> {
        let read = |file| std::fs::read_to_string(dir.join(file));
        Ok(Self {
            layout: PublicShell::load_standalone(dir)?,
            missing: NotFoundShell::parse(&read("404.html")?)?,
            unavailable: PublicShell::load_fixed(dir, "page-unavailable.html")?,
            body: StandaloneBody::load(dir, false)?,
            compiler,
        })
    }

    pub(crate) async fn respond(
        &self,
        state: &AppState,
        slug: &str,
        uri: &Uri,
        headers: &HeaderMap,
    ) -> Response {
        // The shared cache only ever holds anonymous bytes. A session-bearing
        // request must be rendered privately, before the cache lookup, or it
        // could receive the anonymous navigation.
        if !crate::page_response::anonymous(headers) {
            return match self.render(state, slug, uri, headers, true).await {
                Ok((html, chrome)) => {
                    chrome.response(StatusCode::OK, html, "private, no-store", headers)
                }
                Err(response) => *response,
            };
        }
        crate::page_response::respond_try(
            state,
            headers,
            crate::page_response::key(uri.path(), uri.query()),
            async {
                match self.render(state, slug, uri, headers, false).await {
                    Ok((html, chrome)) if chrome.complete => Ok(html),
                    Ok((html, chrome)) => Err(Box::new(chrome.response(
                        StatusCode::OK,
                        html,
                        "no-store",
                        headers,
                    ))),
                    Err(response) => Err(response),
                }
            },
        )
        .await
    }

    /// Load the snapshot, compile every embed and render the whole document.
    /// The returned bytes are cacheable only when `chrome.complete` is true,
    /// `signed_in == false`, and no embed needed a fresh CSP nonce.
    async fn render(
        &self,
        state: &AppState,
        slug: &str,
        uri: &Uri,
        headers: &HeaderMap,
        signed_in: bool,
    ) -> Result<(String, PublicChrome), Box<Response>> {
        let chrome = PublicChrome::load_public(state, headers, signed_in).await;
        let path = format!("/{}", encode_component(slug));
        let Ok(db) = state.db().await else {
            return Err(Box::new(self.unavailable(&chrome, path, headers)));
        };
        let snapshot = match load_page(&db, &chrome.config, slug, false, true).await {
            Ok(PageSnapshot::Rendered(view)) => view,
            Ok(PageSnapshot::Legacy(_)) => {
                return Err(Box::new(self.unavailable(&chrome, path, headers)));
            }
            Err(PageLoadError::NotFound) => {
                return Err(Box::new(self.missing.respond(state, uri, false).await));
            }
            Err(error) => {
                tracing::warn!(%error, "native standalone page artifact unavailable");
                return Err(Box::new(self.unavailable(&chrome, path, headers)));
            }
        };
        let embeds = match tokio::time::timeout(
            Duration::from_secs(15),
            compile_embeds(self.compiler.as_ref(), &snapshot.page.design),
        )
        .await
        .context("embed page compiler budget exceeded")
        .and_then(|result| result)
        {
            Ok(embeds) => embeds,
            Err(error) => {
                tracing::warn!(%error, "native embed compiler unavailable");
                return Err(Box::new(self.unavailable(&chrome, path, headers)));
            }
        };
        let page = &snapshot.page;
        let content = Contents {
            title: &page.title,
            summary: &page.summary,
            slug: &page.slug,
            dock_icon: &page.dock_icon,
            design: &page.design,
            rendered: &snapshot.rendered,
        };
        let Some(body) = self.body.render(&content, &embeds) else {
            return Err(Box::new(self.unavailable(&chrome, path, headers)));
        };
        let view = PageView {
            title: page.title.clone(),
            description: Some(page.summary.clone()),
            canonical_path: path,
            body,
            status: StatusCode::OK,
            dock_kind: "page",
        };
        let html = self
            .layout
            .render(&view, &chrome, Some(Resource::Page(page)));
        // A compiled srcdoc includes a CSP nonce generated for this response.
        if !signed_in && !embeds.is_empty() {
            return Err(Box::new(chrome.response(
                view.status,
                html,
                "no-store",
                headers,
            )));
        }
        Ok((html, chrome))
    }

    fn unavailable(&self, chrome: &PublicChrome, path: String, headers: &HeaderMap) -> Response {
        let view = PageView {
            title: "页面暂时不可用".into(),
            description: None,
            canonical_path: path,
            body: String::new(),
            status: StatusCode::SERVICE_UNAVAILABLE,
            dock_kind: "other",
        };
        chrome.response(
            view.status,
            self.unavailable.render(&view, chrome, None),
            "no-store",
            headers,
        )
    }
}
