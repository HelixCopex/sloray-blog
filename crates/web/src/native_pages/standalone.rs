//! Native standalone pages with a whole-page handoff for unsupported embeds.
use std::{collections::BTreeMap, fmt::Write, path::Path, time::Duration};

use anyhow::Context;
use axum::{
    http::{HeaderMap, StatusCode, Uri},
    response::Response,
};
use sloray_content::page_dto::{FriendLink, PageBlock, PageHeader, PageWidth};
use url::Url;

use super::{
    NotFoundShell,
    article::legacy_reader,
    article_toc,
    embed::{Compiler, Document},
    public_shell::{PageView, PublicChrome, PublicShell, Resource, encode_component},
    template::Template,
};
use crate::{
    article_artifact::{PageLoadError, PageSnapshot, PageView as Snapshot, TocHeading, load_page},
    html::escape,
    state::AppState,
};

pub(crate) struct StandaloneShell {
    layout: PublicShell,
    missing: NotFoundShell,
    unavailable: PublicShell,
    toc: Template,
    markdown: Template,
    gallery_shadow: String,
    application: Template,
    lightbox: String,
    compiler: Option<Compiler>,
}

impl StandaloneShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        let read = |file| std::fs::read_to_string(dir.join(file));
        Ok(Self {
            layout: PublicShell::load_standalone(dir)?,
            missing: NotFoundShell::parse(&read("404.html")?)?,
            unavailable: PublicShell::load_fixed(dir, "page-unavailable.html")?,
            toc: Template::parse(
                &read("partials/article-toc.html")?,
                &[
                    (" __SLORAY_ARTICLE_TOC_HIDDEN_ATTR__", 1),
                    ("__SLORAY_ARTICLE_TOC_CURRENT_LABEL__", 1),
                    ("<!--sl:slot:article-toc-branches-->", 1),
                ],
            )?,
            markdown: Template::parse(
                &read("partials/article-markdown.html")?,
                &[
                    ("<!--sl:slot:article-gallery-shadow-->", 1),
                    ("<!--sl:slot:article-markdown-html-->", 1),
                ],
            )?,
            gallery_shadow: read("partials/article-gallery-shadow.html")?,
            application: Template::parse(
                &read("partials/friend-application.html")?,
                &[
                    ("__SLORAY_FRIEND_APPLICATION_ID__", 2),
                    ("__SLORAY_FRIEND_APPLICATION_SLUG__", 1),
                ],
            )?,
            lightbox: read("partials/page-lightbox.html")?,
            compiler: Compiler::for_shell(dir),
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
            Ok(PageSnapshot::Legacy(_)) => return legacy_reader(),
            Err(PageLoadError::NotFound) => return self.missing.respond(state, uri, false).await,
            Err(error) => {
                tracing::warn!(%error, "native standalone page artifact unavailable");
                return self.unavailable(&chrome, path, headers);
            }
        };
        let embeds =
            match tokio::time::timeout(Duration::from_secs(15), self.compile_embeds(&snapshot))
                .await
                .context("embed page compiler budget exceeded")
                .and_then(|result| result)
            {
                Ok(embeds) => embeds,
                Err(error) => {
                    tracing::warn!(%error, "native embed compiler unavailable");
                    return legacy_reader();
                }
            };
        let Some(body) = self.body(&snapshot, &embeds) else {
            return legacy_reader();
        };
        let page = &snapshot.page;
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

    async fn compile_embeds(
        &self,
        snapshot: &Snapshot,
    ) -> anyhow::Result<BTreeMap<usize, Document>> {
        let mut documents = BTreeMap::new();
        for (index, block) in snapshot.page.design.blocks.iter().enumerate() {
            if let PageBlock::Embed { html, css, ts, .. } = block {
                let compiler = self
                    .compiler
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("missing embed compiler"))?;
                documents.insert(index, compiler.document(html, css, ts).await?);
            }
        }
        Ok(documents)
    }

    fn body(&self, snapshot: &Snapshot, embeds: &BTreeMap<usize, Document>) -> Option<String> {
        let page = &snapshot.page;
        let width = match page.design.width {
            PageWidth::Reading => "reading",
            PageWidth::Wide => "wide",
        };
        let header = match page.design.header {
            PageHeader::Plain => "plain",
            PageHeader::Tonal => "tonal",
        };
        let mut body = format!(
            r#"<article class="reading-page standalone-page" data-width="{width}" data-header="{header}"><header class="reading-header standalone-header"><h1>{}</h1>"#,
            escape(&page.title)
        );
        if !page.summary.is_empty() {
            let _ = write!(
                body,
                r#"<p class="reading-summary">{}</p>"#,
                escape(&page.summary)
            );
        }
        if matches!(page.design.header, PageHeader::Tonal) {
            let _ = write!(
                body,
                r#"<span class="page-emblem" aria-hidden="true">{}</span>"#,
                icon(&page.dock_icon, "")
            );
        }
        body.push_str(r#"</header><div class="reading-layout standalone-layout">"#);
        let headings = headings(snapshot);
        let label = headings
            .first()
            .map_or_else(String::new, |heading| escape(&heading.text));
        body.push_str(&self.toc.render(&[
            if headings.is_empty() { " hidden" } else { "" },
            &label,
            &article_toc::branches(&headings),
        ]));
        body.push_str(r#"<div class="reading-content page-blocks" data-page-blocks>"#);
        let (mut first_markdown, mut shadow_seen, mut has_lightbox) = (true, false, false);
        for (index, block) in page.design.blocks.iter().enumerate() {
            let anchor = format!("page:{}", index + 1);
            match block {
                PageBlock::Body | PageBlock::Markdown { .. } => {
                    let Some(rendered) = i32::try_from(index)
                        .ok()
                        .and_then(|key| snapshot.rendered.get(&key))
                    else {
                        continue;
                    };
                    let shadow = if !shadow_seen && rendered.code.contains("data-gallery=\"\"") {
                        shadow_seen = true;
                        self.gallery_shadow.as_str()
                    } else {
                        ""
                    };
                    has_lightbox |= rendered.code.contains("data-gallery-open");
                    if first_markdown {
                        body.push_str(&self.markdown.render(&[shadow, &rendered.code]));
                        first_markdown = false;
                    } else {
                        let _ = write!(
                            body,
                            r#"{shadow}<div class="prose">{}</div>"#,
                            rendered.code
                        );
                    }
                }
                PageBlock::Action { label, url } => {
                    if sloray_content::site_link(url).is_some() {
                        let _ = write!(
                            body,
                            r#"<div class="page-action"><a class="filled button-link" href="{}">{}{}</a></div>"#,
                            escape(url),
                            escape(label),
                            icon("arrow_outward", "")
                        );
                    }
                }
                PageBlock::Links { title, items } => friend_group(&mut body, &anchor, title, items),
                PageBlock::Applications => {
                    body.push_str(&self.application.render(&[&anchor, &escape(&page.slug)]))
                }
                PageBlock::Embed { title, height, .. } => {
                    embed_block(&mut body, &anchor, title, *height, embeds.get(&index)?);
                }
            }
        }
        body.push_str("</div></div>");
        if has_lightbox {
            body.push_str(&self.lightbox);
        }
        body.push_str("</article>");
        Some(body)
    }
}

fn headings(snapshot: &Snapshot) -> Vec<TocHeading> {
    let mut headings = Vec::new();
    for (index, block) in snapshot.page.design.blocks.iter().enumerate() {
        let title = match block {
            PageBlock::Links { title, .. } => Some(title.as_str()),
            PageBlock::Embed { title, .. } => Some(title.as_str()),
            PageBlock::Applications => Some("申请友链"),
            _ => None,
        };
        if let Some(title) = title {
            headings.push(TocHeading {
                depth: 2,
                slug: format!("page:{}", index + 1),
                text: title.into(),
            });
        } else if let Some(block) = i32::try_from(index)
            .ok()
            .and_then(|key| snapshot.rendered.get(&key))
        {
            headings.extend(block.headings.iter().cloned());
        }
    }
    headings
}

fn embed_block(out: &mut String, anchor: &str, title: &str, height: u32, document: &Document) {
    let title = escape(title);
    let _ = write!(
        out,
        r#"<section class="page-embed" aria-labelledby="{anchor}"><h2 class="page-block-heading" id="{anchor}">{title}</h2>"#
    );
    match document {
        Document::Ready(srcdoc) => {
            let _ = write!(
                out,
                r#"<iframe title="{title}" height="{height}" srcdoc="{}" sandbox="allow-scripts" loading="lazy" referrerpolicy="no-referrer"></iframe>"#,
                escape(srcdoc)
            );
        }
        Document::Invalid => out.push_str(r#"<p class="notice err">这个组件暂时无法显示。</p>"#),
    }
    out.push_str("</section>");
}

fn friend_group(out: &mut String, anchor: &str, title: &str, items: &[FriendLink]) {
    let _ = write!(
        out,
        r#"<section class="friend-group" aria-labelledby="{anchor}"><h2 class="page-block-heading" id="{anchor}">{}</h2>"#,
        escape(title)
    );
    let mut links = String::new();
    for item in items {
        let Some(href) = sloray_content::external_site_link(&item.url) else {
            continue;
        };
        let Ok(url) = Url::parse(&href) else {
            continue;
        };
        let initial = item
            .name
            .trim()
            .chars()
            .next()
            .map(|ch| ch.to_string())
            .unwrap_or_default();
        let _ = write!(
            links,
            r#"<li><a href="{}" class="friend-card" rel="external" referrerpolicy="no-referrer"><span class="friend-avatar" aria-hidden="true">{}"#,
            escape(&href),
            escape(&initial)
        );
        if let Some(avatar) = item
            .avatar_url
            .as_deref()
            .and_then(sloray_content::external_site_link)
        {
            let _ = write!(
                links,
                r#"<img alt="" src="{}" width="52" height="52" loading="lazy" decoding="async" referrerpolicy="no-referrer">"#,
                escape(&avatar)
            );
        }
        let _ = write!(
            links,
            r#"</span><span class="friend-details"><strong class="friend-name">{}</strong><span class="friend-host" dir="auto">{}</span>"#,
            escape(&item.name),
            escape(url.host_str().unwrap_or_default())
        );
        if !item.description.is_empty() {
            let _ = write!(
                links,
                r#"<span class="friend-description">{}</span>"#,
                escape(&item.description)
            );
        }
        let _ = write!(
            links,
            "</span>{}</a></li>",
            icon("arrow_outward", " friend-visit")
        );
    }
    if links.is_empty() {
        let _ = write!(
            out,
            r#"<p class="friend-empty">{}这个分组还没有友链。</p>"#,
            icon("link", "")
        );
    } else {
        let _ = write!(out, r#"<ul class="friend-grid" role="list">{links}</ul>"#);
    }
    out.push_str("</section>");
}

fn icon(name: &str, class_suffix: &'static str) -> String {
    let name = escape(name);
    format!(
        r##"<svg class="icon{class_suffix}" data-icon="{name}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{name}"></use></svg>"##
    )
}
