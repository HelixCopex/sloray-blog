//! Search page presentation over the existing public search index.
use std::{fmt::Write, path::Path};

use axum::{
    http::{HeaderMap, StatusCode, Uri},
    response::Response,
};
use sloray_content::search::{PostgresSearch, SearchHit, SearchIndex, SearchPage, SearchTag};

use super::public_shell::{PageView, PublicShell, encode_component};
use crate::{AppError, html::escape, state::AppState};

pub(crate) struct SearchShell(PublicShell);

impl SearchShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        Ok(Self(PublicShell::load(
            dir,
            "search.html",
            "<!--sl:slot:search-body-->",
        )?))
    }

    pub(crate) async fn respond(
        &self,
        state: &AppState,
        uri: &Uri,
        headers: &HeaderMap,
    ) -> Response {
        self.0
            .respond(state, uri, headers, async {
                let mut q = None;
                let mut cursor = None;
                for (key, value) in
                    url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes())
                {
                    match key.as_ref() {
                        "q" if q.is_none() => q = Some(value),
                        "cursor" if cursor.is_none() => cursor = Some(value),
                        _ => {}
                    }
                }
                let q = q.as_deref().unwrap_or_default().trim();
                let cursor = cursor.as_deref().filter(|value| !value.is_empty());
                let result = async {
                    if q.is_empty() {
                        return Ok(None);
                    }
                    let db = state.db().await?;
                    Ok::<_, AppError>(Some(
                        PostgresSearch { db: &db }.search(q, cursor, 20).await?,
                    ))
                }
                .await;
                let title = if q.is_empty() {
                    "全站搜索".into()
                } else {
                    format!("“{q}”的搜索结果")
                };
                let (status, body) = match &result {
                    Ok(page) => (StatusCode::OK, body(q, page.as_ref(), None)),
                    Err(error @ AppError::Validation(_)) => (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        body(q, None, Some((&error.to_string(), cursor.is_some()))),
                    ),
                    Err(_) => (
                        StatusCode::SERVICE_UNAVAILABLE,
                        body(q, None, Some(("搜索暂时不可用，请稍后重试。", false))),
                    ),
                };
                Ok(PageView {
                    title,
                    description: None,
                    canonical_path: "/search".into(),
                    body,
                    status,
                    dock_kind: "search",
                })
            })
            .await
    }
}

fn body(q: &str, page: Option<&SearchPage>, error: Option<(&str, bool)>) -> String {
    let value = escape(q);
    let mut out = format!(
        r#"<div class="search-page" data-search-page><h1 data-search-page>全站搜索</h1><form method="get" action="/search" role="search" aria-label="全站搜索"><div class="search-bar" data-search-page><input id="search-q" type="search" name="q" value="{value}" aria-label="关键词" placeholder="搜索文章、页面或标签" required maxlength="300" data-search-page><button type="submit" class="icon-button filled" aria-label="搜索" data-search-page>{}</button></div><p class="hint" data-search-page>支持引号短语、OR 和 -排除词。</p></form>"#,
        icon("search")
    );
    if let Some((message, retry)) = error {
        let _ = write!(
            out,
            r#"<p class="notice err" role="alert" data-search-page>{}"#,
            escape(message)
        );
        if retry {
            let _ = write!(
                out,
                r#" <a href="?q={}" data-search-page>重新搜索</a>"#,
                escape(&encode_component(q))
            );
        }
        out.push_str("</p>");
    }
    if let Some(page) = page {
        let has_tags = !page.related_tags.is_empty();
        let classes = if has_tags {
            "results-layout has-tags"
        } else {
            "results-layout"
        };
        let _ = write!(out, r#"<div class="{classes}" data-search-page>"#);
        if has_tags {
            render_tags(&mut out, &page.related_tags);
        }
        out.push_str(r#"<section class="documents" aria-label="文章与页面" data-search-page>"#);
        if page.items.is_empty() {
            let noun = if has_tags {
                "匹配的文章或页面。"
            } else {
                "相关的文章、页面或标签。"
            };
            let _ = write!(
                out,
                r#"<p class="empty" data-search-page>没有找到{noun}</p>"#
            );
        } else {
            out.push_str(r#"<header data-search-page><h2 data-search-page>文章与页面</h2><details class="ranking-help" data-search-page><summary data-search-page>按关联度排序</summary><animated-disclosure><p data-search-page>完整匹配优先。分数综合标题、摘要、正文和标签的匹配程度。</p></animated-disclosure></details></header><ol class="search-results" role="list" data-search-page>"#);
            let highlighter = Highlighter::new(&page.highlight_terms);
            for hit in &page.items {
                render_hit(&mut out, hit, &highlighter);
            }
            out.push_str("</ol>");
        }
        if let Some(cursor) = &page.next_cursor {
            let _ = write!(
                out,
                r#"<a class="button-link tonal" rel="next" href="?q={}&amp;cursor={}">下一页</a>"#,
                escape(&encode_component(q)),
                escape(&encode_component(cursor))
            );
        }
        out.push_str("</section></div>");
    }
    out.push_str("</div>");
    out
}

fn icon(name: &'static str) -> String {
    format!(
        r##"<svg class="icon" data-icon="{name}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{name}"></use></svg>"##
    )
}

fn relevance(out: &mut String, score: i32) {
    let _ = write!(
        out,
        r#"<span class="relevance" data-search-relevance><meter aria-hidden="true" value="{score}" min="0" max="100" data-search-relevance></meter><span>关联度 <b data-search-relevance>{score}</b><span class="maximum" data-search-relevance>/100</span></span></span>"#
    );
}

fn render_tags(out: &mut String, tags: &[SearchTag]) {
    let _ = write!(
        out,
        r#"<section class="search-tags" aria-label="关联标签" data-search-tags><h2 data-search-tags>{}关联标签</h2>"#,
        icon("tag")
    );
    let (primary, rest) = tags.split_at(tags.len().min(3));
    out.push_str("<div><div>");
    tag_list(out, primary);
    out.push_str("</div></div>");
    if !rest.is_empty() {
        let _ = write!(
            out,
            "<details data-search-tags><summary data-search-tags>更多关联标签（{}）</summary><animated-disclosure>",
            rest.len()
        );
        tag_list(out, rest);
        out.push_str("</animated-disclosure></details>");
    }
    out.push_str("</section>");
}

fn tag_list(out: &mut String, tags: &[SearchTag]) {
    out.push_str(r#"<ul role="list" data-search-tags>"#);
    for tag in tags {
        let reason = match tag.match_reason.as_str() {
            "cooccurrence" => format!("与「{}」共同出现", tag.via.as_deref().unwrap_or_default()),
            "prefix" => "前缀匹配".into(),
            "article" => "来自命中文章".into(),
            _ => "直接匹配".into(),
        };
        let _ = write!(
            out,
            r#"<li data-search-tags><a href="/tags/{}" data-search-tags><strong data-search-tags>{}</strong><span class="tag-reason meta-items" data-search-tags><span>{}</span> <span>{} 篇文章</span></span>"#,
            escape(&encode_component(&tag.slug)),
            escape(&tag.name),
            escape(&reason),
            tag.post_count
        );
        relevance(out, tag.relevance);
        out.push_str("</a></li>");
    }
    out.push_str("</ul>");
}

fn render_hit(out: &mut String, hit: &SearchHit, highlighter: &Highlighter) {
    let is_page = hit.kind == "page";
    let id = format!("hit-{}-{}", if is_page { "page" } else { "post" }, hit.id);
    let prefix = if is_page { "/" } else { "/posts/" };
    let slug = escape(&encode_component(&hit.slug));
    let kind = if is_page { "页面" } else { "文章" };
    let _ = write!(
        out,
        r#"<li data-search-page><article><a class="result-link" aria-labelledby="{id}" href="{prefix}{slug}" data-search-page><div class="result-meta" data-search-page><span class="meta-items"><span>{kind}</span>"#
    );
    if !hit.exact_match {
        out.push_str("<span>部分匹配</span>");
    }
    match hit.match_reason.as_str() {
        "tag" => out.push_str("<span>标签命中</span>"),
        "text_and_tag" => out.push_str("<span>文字与标签命中</span>"),
        _ => {}
    }
    out.push_str("</span>");
    relevance(out, hit.relevance);
    let class = if is_page {
        ""
    } else {
        r#" class="post-title""#
    };
    let _ = write!(out, r#"</div><h3{class} id="{id}" data-search-page>"#);
    highlighter.render(out, &hit.title);
    out.push_str("</h3>");
    let excerpt = if hit.excerpt.is_empty() {
        &hit.summary
    } else {
        &hit.excerpt
    };
    if !excerpt.is_empty() {
        out.push_str(r#"<p class="search-excerpt" data-search-page>"#);
        highlighter.render(out, excerpt);
        out.push_str("</p>");
    }
    out.push_str("</a></article></li>");
}

struct Highlighter(Vec<Vec<char>>);

impl Highlighter {
    fn new(terms: &[String]) -> Self {
        let mut terms: Vec<&str> = terms
            .iter()
            .map(String::as_str)
            .filter(|term| !term.is_empty())
            .collect();
        terms.sort_by_key(|term| std::cmp::Reverse(term.encode_utf16().count()));
        Self(
            terms
                .into_iter()
                .map(|term| term.chars().collect())
                .collect(),
        )
    }

    fn render(&self, out: &mut String, text: &str) {
        let mut remaining = text;
        let mut plain = 0;
        while !remaining.is_empty() {
            let consumed = text.len() - remaining.len();
            if let Some(length) = self.0.iter().find_map(|term| match_prefix(remaining, term)) {
                out.push_str(&escape(&text[plain..consumed]));
                out.push_str("<mark data-search-page>");
                out.push_str(&escape(&remaining[..length]));
                out.push_str("</mark>");
                plain = consumed + length;
                remaining = &remaining[length..];
            } else {
                let width = remaining
                    .chars()
                    .next()
                    .expect("nonempty search text")
                    .len_utf8();
                remaining = &remaining[width..];
            }
        }
        out.push_str(&escape(&text[plain..]));
    }
}

fn match_prefix(text: &str, term: &[char]) -> Option<usize> {
    let mut text = text.chars();
    let mut length = 0;
    for expected in term {
        let actual = text.next()?;
        let lowercase = |ch: char| match ch {
            'ς' => 'σ'.to_lowercase(),
            'ſ' => 's'.to_lowercase(),
            ch => ch.to_lowercase(),
        };
        if !lowercase(actual).eq(lowercase(*expected)) {
            return None;
        }
        length += actual.len_utf8();
    }
    Some(length)
}

#[cfg(test)]
mod tests {
    use super::Highlighter;

    #[test]
    fn highlights_longest_literals_without_wrapping_unmatched_text() {
        let highlighter = Highlighter::new(&["文".into(), "文章".into(), "rust".into()]);
        let mut result = String::new();
        highlighter.render(&mut result, "&Rust 文章");
        assert_eq!(
            result,
            "&amp;<mark data-search-page>Rust</mark> <mark data-search-page>文章</mark>"
        );
    }
}
