//! Native standalone pages with a whole-page handoff for unsupported embeds.
use std::{path::Path, time::Duration};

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
    compiler: Option<std::sync::Arc<Compiler>>,
}

impl StandaloneShell {
    pub(crate) fn load(
        dir: &Path,
        compiler: Option<std::sync::Arc<Compiler>>,
    ) -> anyhow::Result<Self> {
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
        let chrome = PublicChrome::load(state, headers).await;
        let path = format!("/{}", encode_component(slug));
        let Ok(db) = state.db().await else {
            return self.unavailable(&chrome, path, headers);
        };
        let snapshot = match load_page(&db, &chrome.config, slug, false, self.compiler.is_some())
            .await
        {
            Ok(PageSnapshot::Rendered(view)) => view,
            Ok(PageSnapshot::Legacy(_)) => return self.unavailable(&chrome, path, headers),
            Err(PageLoadError::NotFound) => return self.missing.respond(state, uri, false).await,
            Err(error) => {
                tracing::warn!(%error, "native standalone page artifact unavailable");
                return self.unavailable(&chrome, path, headers);
            }
        };
        let embeds = match tokio::time::timeout(
            Duration::from_secs(15),
            compile_embeds(self.compiler.as_deref(), &snapshot.page.design),
        )
        .await
        .context("embed page compiler budget exceeded")
        .and_then(|result| result)
        {
            Ok(embeds) => embeds,
            Err(error) => {
                tracing::warn!(%error, "native embed compiler unavailable");
                return self.unavailable(&chrome, path, headers);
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
            return self.unavailable(&chrome, path, headers);
        };
        let view = PageView {
            title: page.title.clone(),
            description: Some(page.summary.clone()),
            canonical_path: path,
            body,
            status: StatusCode::OK,
            dock_kind: "page",
        };
        chrome.response(
            view.status,
            self.layout
                .render(&view, &chrome, Some(Resource::Page(page))),
            "no-store",
            headers,
        )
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
