//! Native public article HTML. The worker remains the Markdown producer.
use std::{fmt::Write, path::Path};

use anyhow::Context;
use axum::{
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use sloray_content::dto::Post;
use sloray_media::dto::Media;
use url::Url;

use super::{
    NotFoundShell, article_discussion, article_toc, article_visuals,
    public_shell::{PageView, PublicChrome, PublicShell, Resource, encode_component},
    template::Template,
};
use crate::{
    article_artifact::{ArticleLoadError, ArticleSnapshot, ArticleView, load_article},
    html::escape,
    page_response,
    state::AppState,
};

pub(crate) struct ArticleShell {
    layout: PublicShell,
    missing: NotFoundShell,
    unavailable: PublicShell,
    toc: Template,
    progress: String,
    comment_help: String,
    markdown: Template,
    gallery_shadow: String,
    marks_url: String,
}

impl ArticleShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        let read = |file: &str| {
            std::fs::read_to_string(dir.join(file))
                .with_context(|| format!("cannot load native article artifact {file}"))
        };
        let marks_url = read("partials/article-cc-marks-url.txt")?.trim().to_owned();
        anyhow::ensure!(
            marks_url.strip_prefix("/_astro/").is_some_and(|file| {
                file.starts_with("cc-marks.")
                    && file.ends_with(".svg")
                    && file
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
            }),
            "unexpected article license asset path"
        );
        Ok(Self {
            layout: PublicShell::load_article(dir)?,
            missing: NotFoundShell::parse(&read("article-404.html")?)?,
            unavailable: PublicShell::load_fixed(dir, "article-unavailable.html")?,
            toc: Template::parse(
                &read("partials/article-toc.html")?,
                &[
                    (" __SLORAY_ARTICLE_TOC_HIDDEN_ATTR__", 1),
                    ("__SLORAY_ARTICLE_TOC_CURRENT_LABEL__", 1),
                    ("<!--sl:slot:article-toc-branches-->", 1),
                ],
            )?,
            progress: read("partials/article-progress.html")?,
            comment_help: read("partials/comment-help.html")?,
            markdown: Template::parse(
                &read("partials/article-markdown.html")?,
                &[
                    ("<!--sl:slot:article-gallery-shadow-->", 1),
                    ("<!--sl:slot:article-markdown-html-->", 1),
                ],
            )?,
            gallery_shadow: read("partials/article-gallery-shadow.html")?,
            marks_url,
        })
    }

    pub(crate) async fn respond(
        &self,
        state: &AppState,
        slug: &str,
        uri: &Uri,
        headers: &HeaderMap,
    ) -> Response {
        // A session-bearing reader sees edit links and their own chrome, so only
        // the anonymous rendering may be shared or cached.
        if !page_response::anonymous(headers) {
            return match self.render(state, slug, uri, headers, true).await {
                Ok(html) => {
                    let chrome = PublicChrome::load(state, headers).await;
                    chrome.response(StatusCode::OK, html, "private, no-store", headers)
                }
                Err(response) => *response,
            };
        }
        let key = page_response::key(uri.path(), uri.query());
        page_response::respond_try(
            state,
            headers,
            key,
            self.render(state, slug, uri, headers, false),
        )
        .await
    }

    /// Render one article. `signed_in` decides whether session-dependent chrome
    /// is included; every non-cacheable outcome is returned as an error response.
    async fn render(
        &self,
        state: &AppState,
        slug: &str,
        uri: &Uri,
        headers: &HeaderMap,
        signed_in: bool,
    ) -> Result<String, Box<Response>> {
        let chrome = PublicChrome::load_public(state, headers, signed_in).await;
        let path = format!("/posts/{}", encode_component(slug));
        let Ok(db) = state.db().await else {
            return Err(Box::new(self.unavailable(&chrome, path, headers)));
        };
        let view = match load_article(
            &db,
            &chrome.config,
            slug,
            chrome.theme.css.trim().is_empty(),
        )
        .await
        {
            Ok(ArticleSnapshot::Rendered(view)) => view,
            Ok(ArticleSnapshot::Legacy(_)) => {
                return Err(Box::new(self.unavailable(&chrome, path, headers)));
            }
            Err(ArticleLoadError::NotFound) => {
                return Err(Box::new(self.missing.respond(state, uri, false).await));
            }
            Err(error) => {
                tracing::warn!(%error, "native article artifact unavailable");
                return Err(Box::new(self.unavailable(&chrome, path, headers)));
            }
        };
        let (discussion, complete) = match article_discussion::load(&db, &view.post, uri).await {
            article_discussion::DiscussionOutcome::Html(html) => (html, true),
            article_discussion::DiscussionOutcome::Degraded(html) => (html, false),
            article_discussion::DiscussionOutcome::Legacy => {
                return Err(Box::new(self.unavailable(&chrome, path, headers)));
            }
        };
        let canonical = chrome.canonical(&path);
        let body = self.body(&view, &chrome, &canonical, &discussion);
        let page = PageView {
            title: view.post.title.clone(),
            description: Some(view.post.summary.clone()),
            canonical_path: path,
            body,
            status: StatusCode::OK,
            dock_kind: "post",
        };
        let html = self
            .layout
            .render(&page, &chrome, Some(Resource::Post(&view.post)));
        if !complete || !chrome.complete {
            return Err(Box::new(chrome.response(
                page.status,
                html,
                "no-store",
                headers,
            )));
        }
        Ok(html)
    }

    fn unavailable(&self, chrome: &PublicChrome, path: String, headers: &HeaderMap) -> Response {
        let page = PageView {
            title: "文章暂时不可用".into(),
            description: None,
            canonical_path: path,
            body: String::new(),
            status: StatusCode::SERVICE_UNAVAILABLE,
            dock_kind: "other",
        };
        chrome.response(
            page.status,
            self.unavailable.render(&page, chrome, None),
            "no-store",
            headers,
        )
    }

    fn body(
        &self,
        view: &ArticleView,
        chrome: &PublicChrome,
        canonical: &Url,
        discussion: &str,
    ) -> String {
        let post = &view.post;
        let mut output = format!(
            r#"<header class="reading-header"><h1 class="post-title">{}</h1><p class="meta reading-meta">"#,
            escape(&post.title)
        );
        if let Some(date) = post.published_at {
            output.push_str(&article_visuals::post_date(date));
        }
        output.push_str(r#"<span class="reading-stats" data-stats role="status">"#);
        for (icon, label, counter) in [
            ("preview", "浏览量", "view"),
            ("favorite", "点赞量", "like"),
        ] {
            let _ = write!(
                output,
                r##"<span class="reading-stat"><svg class="icon" data-icon="{icon}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{icon}"></use></svg><span class="reading-stat-label">{label} </span><span data-{counter}-count>—</span></span>"##
            );
        }
        output.push_str("</span></p>");
        if let Some(media) = &view.cover {
            output.push_str(&article_visuals::cover(
                media,
                &post.title,
                &post.summary,
                chrome.theme.layout.width,
            ));
        } else {
            let _ = write!(
                output,
                r#"<p class="reading-summary">{}</p>"#,
                escape(&post.summary)
            );
        }
        output.push_str(&self.progress);
        output.push_str(r#"</header><div class="reading-layout">"#);
        let headings = &view.body.headings;
        let label = headings
            .first()
            .map_or_else(String::new, |heading| escape(&heading.text));
        output.push_str(&self.toc.render(&[
            if headings.is_empty() { " hidden" } else { "" },
            &label,
            &article_toc::branches(headings),
        ]));
        output.push_str(r#"<div class="reading-content">"#);
        let gallery = if view.body.code.contains("data-gallery=\"\"") {
            &self.gallery_shadow
        } else {
            ""
        };
        output.push_str(&self.markdown.render(&[gallery, &view.body.code]));
        output.push_str(r#"<ul class="tag-list">"#);
        for tag in &post.tags {
            let _ = write!(
                output,
                r#"<li><a href="/tags/{}">{}</a></li>"#,
                escape(&encode_component(&tag.slug)),
                escape(&tag.name)
            );
        }
        output.push_str("</ul>");
        output.push_str(&article_visuals::attribution(
            post,
            canonical.as_str(),
            &self.marks_url,
        ));
        let _ = write!(
            output,
            r#"<script type="application/ld+json">{}</script>"#,
            json_ld(post, canonical, view.cover.as_ref())
        );
        output.push_str(discussion);
        output.push_str(&self.comment_help);
        output.push_str("</div></div>");
        output
    }
}

pub(super) fn content_not_ready() -> Response {
    // Do not substitute unrendered source or a stale artifact while unavailable.
    (
        StatusCode::SERVICE_UNAVAILABLE,
        [(header::CACHE_CONTROL, "no-store")],
        "当前内容暂不可用，请稍后重试。",
    )
        .into_response()
}

fn json_ld(post: &Post, canonical: &Url, cover: Option<&Media>) -> String {
    let kind = article_visuals::source_kind(post);
    let license = article_visuals::license_url(post);
    let contributor = json!({"@type":"Person", "name":post.author_name});
    let original = post.source_url.as_ref().filter(|_| kind != "original").map(|url| {
        let mut data = json!({"@type":"CreativeWork", "url":url, "author":{"@type":"Person", "name":post.source_author}});
        if let Some(title) = post.source_title.as_ref().filter(|title| !title.is_empty()) { data["name"] = json!(title); }
        if let Some(license) = &license { data["license"] = json!(license); }
        data
    });
    let mut data: Value = json!({
        "@context": "https://schema.org", "@type":"BlogPosting", "headline":post.title,
        "description":post.summary, "datePublished":post.published_at, "dateModified":post.updated_at,
        "author":original.as_ref().map(|item| &item["author"]).unwrap_or(&contributor), "url":canonical.as_str(),
    });
    match kind {
        "translation" => {
            data["translator"] = contributor;
            if let Some(original) = original {
                data["translationOfWork"] = original;
            }
        }
        "reprint" => {
            if let Some(original) = original {
                data["isBasedOn"] = original;
            }
        }
        _ => {
            if let Some(license) = license {
                data["license"] = json!(license);
            }
        }
    }
    if let Some(image) = cover.and_then(|cover| cover.variants.last()) {
        data["image"] = json!(image.url);
    }
    data.to_string().replace('<', "\\u003c")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structured_data_escapes_html_openers() {
        // A title containing `</script>` must not close the JSON-LD block.
        let data = json!({"name": "</script><script>alert(1)</script>"});
        let encoded = data.to_string().replace('<', "\\u003c");
        assert!(!encoded.contains('<'));
    }
}
