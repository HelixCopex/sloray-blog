//! Published tag detail, including aliases, listing and tag-specific 404.
use std::{fmt::Write, path::Path};

use axum::{
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use sloray_content::{dto::PostPage, posts, tag_links};

use super::{
    NotFoundShell, post_card,
    public_shell::{PageView, PublicShell, encode_component},
};
use crate::{AppError, html::escape, routes::content, state::AppState};

pub(crate) struct TagDetailShell {
    layout: PublicShell,
    missing: NotFoundShell,
}

impl TagDetailShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        let missing = std::fs::read_to_string(dir.join("tag-detail-404.html"))?;
        Ok(Self {
            layout: PublicShell::load(dir, "tag-detail.html", "<!--sl:slot:tag-detail-body-->")?,
            missing: NotFoundShell::parse(&missing)?.titled("标签不存在"),
        })
    }

    pub(crate) async fn respond(
        &self,
        state: &AppState,
        requested: &str,
        uri: &Uri,
        headers: &HeaderMap,
    ) -> Response {
        self.layout
            .respond(state, uri, headers, async {
                let cursor = uri.query().and_then(|query| {
                    url::form_urlencoded::parse(query.as_bytes())
                        .find(|(key, _)| key == "cursor")
                        .and_then(|(_, value)| (!value.is_empty()).then(|| value.into_owned()))
                });
                let resolved = async {
                    let db = state.db().await?;
                    let tag = tag_links::public_tag(&db, requested).await?;
                    Ok::<_, AppError>((db, tag))
                }
                .await;
                let (title, page) = match resolved {
                    Ok((db, tag)) => {
                        if tag.slug != requested {
                            let mut location = format!("/tags/{}", encode_component(&tag.slug));
                            if let Some(query) = uri.query().filter(|query| !query.is_empty()) {
                                location.push('?');
                                location.push_str(query);
                            }
                            return Err(Box::new(
                                (
                                    StatusCode::MOVED_PERMANENTLY,
                                    [
                                        (header::LOCATION, location),
                                        (header::CACHE_CONTROL, "no-store".into()),
                                    ],
                                )
                                    .into_response(),
                            ));
                        }
                        let mut page = posts::list(&db, cursor.as_deref(), Some(&tag.slug), 20)
                            .await
                            .map_err(AppError::from);
                        if let Ok(page) = &mut page {
                            content::attach_cover_variants(state, &db, page).await;
                        }
                        (format!("标签：{}", tag.name), page)
                    }
                    Err(error) => ("标签暂时不可用".into(), Err(error)),
                };
                if matches!(page, Err(AppError::NotFound)) {
                    return Err(Box::new(self.missing.respond(state, uri, false).await));
                }
                let mut canonical_path = format!("/tags/{}", encode_component(requested));
                if page.is_ok()
                    && let Some(cursor) = cursor
                {
                    let query = url::form_urlencoded::Serializer::new(String::new())
                        .append_pair("cursor", &cursor)
                        .finish();
                    canonical_path.push('?');
                    canonical_path.push_str(&query);
                }
                let (status, body) = match page {
                    Ok(page) => (StatusCode::OK, body(&title, Some(page))),
                    Err(error) => (error.into_response().status(), body(&title, None)),
                };
                Ok(PageView {
                    title,
                    description: None,
                    canonical_path,
                    body,
                    status,
                    dock_kind: "other",
                })
            })
            .await
    }
}

fn body(title: &str, page: Option<PostPage>) -> String {
    let mut html = format!("<h1>{}</h1>", escape(title));
    if let Some(page) = page {
        html.push_str(r#"<ul class="post-list">"#);
        for post in &page.items {
            html.push_str("<li>");
            post_card::render(&mut html, post);
            html.push_str("</li>");
        }
        html.push_str("</ul>");
        if let Some(cursor) = page.next_cursor {
            let _ = write!(
                html,
                r#"<a rel="next" href="?cursor={}">下一页</a>"#,
                escape(&encode_component(&cursor))
            );
        }
    } else {
        html.push_str("<p>文章暂时不可用。</p>");
    }
    html
}
