//! Public feed representations. Read the same projections as the public API.

use std::{collections::HashSet, fmt::Write};

use axum::{
    Router,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use chrono::SecondsFormat;
use sea_orm::DatabaseConnection;
use sloray_content::{dto::PostSummary, page_dto::PageSummary, pages, posts, site};
use url::Url;

use crate::{AppError, error::Result, state::AppState};

const PAGE_SIZE: u32 = 50;
const XML_DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8"?>"#;

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route("/rss.xml", get(rss))
        .route("/sitemap.xml", get(sitemap))
}

async fn rss(State(state): State<AppState>) -> Response {
    let result = async {
        let base = site_url(&state).await?;
        let db = state.db().await?;
        let (posts, identity) = tokio::try_join!(
            list_posts(&db),
            async { Ok(site::get(&db).await.unwrap_or_default()) }
        )?;
        let mut body = format!(
            r#"{XML_DECLARATION}<rss version="2.0"><channel><title>{}</title><link>{}</link><description>最新文章</description>"#,
            xml(&identity.site_name),
            xml(base.as_str())
        );
        for post in posts {
            let Some(published) = post.published_at else { continue };
            let link = site_path(&base, &["posts", &post.slug])?;
            let _ = write!(body,
                r#"<item><title>{}</title><link>{}</link><guid isPermaLink="false">{}</guid><description>{}</description><pubDate>{}</pubDate></item>"#,
                xml(&post.title), xml(link.as_str()), post.id, xml(&post.summary),
                published.format("%a, %d %b %Y %H:%M:%S GMT"),
            );
        }
        body.push_str("</channel></rss>");
        Ok(body)
    }.await;
    response(result, "application/rss+xml; charset=utf-8")
}

async fn sitemap(State(state): State<AppState>) -> Response {
    let result = async {
        let base = site_url(&state).await?;
        let db = state.db().await?;
        let (posts, pages, tags) = tokio::try_join!(list_posts(&db), list_pages(&db), async {
            Ok(posts::tags(&db).await?)
        })?;
        let mut body = format!(
            r#"{XML_DECLARATION}<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">"#
        );
        let mut entry = |path: &[&str], updated: Option<chrono::DateTime<chrono::Utc>>| {
            let link = site_path(&base, path)?;
            let _ = write!(body, "<url><loc>{}</loc>", xml(link.as_str()));
            if let Some(updated) = updated {
                let _ = write!(
                    body,
                    "<lastmod>{}</lastmod>",
                    updated.to_rfc3339_opts(SecondsFormat::AutoSi, true)
                );
            }
            body.push_str("</url>");
            Ok::<_, AppError>(())
        };
        entry(&[], None)?;
        for post in posts {
            entry(&["posts", &post.slug], Some(post.updated_at))?;
        }
        for page in pages {
            entry(&[&page.slug], Some(page.updated_at))?;
        }
        entry(&["tags"], None)?;
        for tag in tags {
            entry(&["tags", &tag.slug], None)?;
        }
        body.push_str("</urlset>");
        Ok(body)
    }
    .await;
    response(result, "application/xml; charset=utf-8")
}

async fn site_url(state: &AppState) -> Result<Url> {
    let config = state.config().await;
    // Feed URLs must come from site configuration, never the inbound Host header.
    let base = config
        .public_site_url
        .as_deref()
        .ok_or(AppError::SetupRequired)?;
    Url::parse(base).map_err(|_| AppError::SetupRequired)
}

fn site_path(base: &Url, segments: &[&str]) -> Result<Url> {
    let mut target = base.join("/").map_err(|_| AppError::SetupRequired)?;
    if !segments.is_empty() {
        target
            .path_segments_mut()
            .map_err(|_| AppError::SetupRequired)?
            .extend(segments.iter().copied());
    }
    Ok(target)
}

fn xml(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            '\t'
            | '\n'
            | '\r'
            | '\u{20}'..='\u{d7ff}'
            | '\u{e000}'..='\u{fffd}'
            | '\u{10000}'..='\u{10ffff}' => output.push(ch),
            _ => {}
        }
    }
    output
}

fn response(result: Result<String>, media_type: &'static str) -> Response {
    match result {
        Ok(body) => (
            [
                (header::CONTENT_TYPE, media_type),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            body,
        )
            .into_response(),
        Err(error) => {
            tracing::warn!(%error, "public feed unavailable");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                [(header::CACHE_CONTROL, "no-store")],
                "服务暂时不可用",
            )
                .into_response()
        }
    }
}

async fn list_posts(db: &DatabaseConnection) -> Result<Vec<PostSummary>> {
    let mut cursor = None;
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    loop {
        let page = posts::list(db, cursor.as_deref(), None, PAGE_SIZE).await?;
        items.extend(page.items);
        cursor = next_cursor(&mut seen, page.next_cursor)?;
        if cursor.is_none() {
            return Ok(items);
        }
    }
}

pub(crate) async fn list_pages(db: &DatabaseConnection) -> Result<Vec<PageSummary>> {
    let mut cursor = None;
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    loop {
        let page = pages::list(db, true, cursor.as_deref(), PAGE_SIZE).await?;
        items.extend(page.items);
        cursor = next_cursor(&mut seen, page.next_cursor)?;
        if cursor.is_none() {
            return Ok(items);
        }
    }
}

fn next_cursor(seen: &mut HashSet<String>, cursor: Option<String>) -> Result<Option<String>> {
    if let Some(value) = &cursor
        && !seen.insert(value.clone())
    {
        return Err(AppError::Internal(anyhow::anyhow!(
            "repeated public feed cursor"
        )));
    }
    Ok(cursor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_urls_encode_segments_and_stay_on_configured_origin() {
        let base = Url::parse("https://blog.example/old?query").unwrap();
        assert_eq!(
            site_path(&base, &[]).unwrap().as_str(),
            "https://blog.example/"
        );
        assert_eq!(
            site_path(&base, &["posts", "文/?#&"]).unwrap().as_str(),
            "https://blog.example/posts/%E6%96%87%2F%3F%23&"
        );
    }

    #[test]
    fn xml_encodes_markup_and_strips_invalid_control_characters() {
        assert_eq!(xml("<&\"'\u{0000}>中文"), "&lt;&amp;&quot;&apos;&gt;中文");
    }

    #[test]
    fn duplicate_cursor_fails_instead_of_repeating_the_feed() {
        let mut seen = HashSet::new();
        assert!(next_cursor(&mut seen, Some("page".into())).is_ok());
        assert!(next_cursor(&mut seen, Some("page".into())).is_err());
        assert!(next_cursor(&mut seen, None).unwrap().is_none());
    }
}
