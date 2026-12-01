use crate::{Error, Result, query, search_index};
use chrono::{DateTime, Utc};
use sea_orm::{
    AccessMode, DatabaseConnection, DatabaseTransaction, FromQueryResult, IsolationLevel,
    TransactionTrait,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, ToSchema, FromQueryResult)]
pub struct SearchHit {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub published_at: DateTime<Utc>,
    pub rank: f32,
    /// `post` links to /posts/{slug}; `page` links to /{slug}.
    pub kind: String,
    pub exact_match: bool,
    pub excerpt: String,
    /// Bounded reading aid, ordered consistently with the keyset rank.
    pub relevance: i32,
    /// text, tag, or text_and_tag.
    pub match_reason: String,
}
#[derive(Debug, Serialize, ToSchema, FromQueryResult)]
pub struct SearchTag {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub post_count: i64,
    pub relevance: i32,
    /// exact, prefix, cooccurrence, or article.
    pub match_reason: String,
    /// Name of the matching tag for a co-occurrence suggestion.
    pub via: Option<String>,
}
#[derive(Debug, Serialize, ToSchema)]
pub struct SearchPage {
    pub related_tags: Vec<SearchTag>,
    pub items: Vec<SearchHit>,
    pub next_cursor: Option<String>,
    pub relaxed: bool,
    pub highlight_terms: Vec<String>,
}
#[derive(Serialize, Deserialize)]
struct Cursor {
    #[serde(default)]
    version: u8,
    q: String,
    engine: String,
    config: String,
    relaxed: bool,
    rank: f32,
    time: DateTime<Utc>,
    id: Uuid,
    kind: String,
    exact_match: bool,
}

pub trait SearchIndex {
    fn search(
        &self,
        q: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> impl std::future::Future<Output = Result<SearchPage>> + Send;
}
pub struct PostgresSearch<'a> {
    pub db: &'a DatabaseConnection,
}

fn flush_text(text: &str, result: &mut String) {
    if text.eq_ignore_ascii_case("OR") {
        result.push_str("OR");
    } else if text == "-" {
        result.push('-');
    } else if let Some(word) = text.strip_prefix('-') {
        result.push_str(
            &search_index::segment(word, false)
                .split_whitespace()
                .map(|w| format!("-{w}"))
                .collect::<Vec<_>>()
                .join(" "),
        );
    } else {
        result.push_str(&search_index::segment(text, false));
    }
}

fn highlight_terms(q: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut excluded_phrase = false;
    for (index, part) in q.split('"').enumerate() {
        let segment = if index % 2 == 0 {
            excluded_phrase = part.ends_with('-');
            part.split_whitespace()
                .filter(|word| !word.starts_with('-') && !word.eq_ignore_ascii_case("OR"))
                .collect::<Vec<_>>()
                .join(" ")
        } else if excluded_phrase {
            continue;
        } else {
            part.to_owned()
        };
        for token in search_index::segment(&segment, false).split_whitespace() {
            let token = token.to_lowercase();
            if !terms.contains(&token) {
                terms.push(token);
            }
        }
    }
    terms
}

/// 保留 websearch 操作符与引号；分词文本片段，查询仍交给数据库安全解析。
fn query_text(q: &str) -> String {
    let mut result = String::new();
    let mut text = String::new();
    for c in q.chars() {
        if c == '"' || c.is_whitespace() {
            flush_text(&text, &mut result);
            text.clear();
            result.push(c);
        } else {
            text.push(c);
        }
    }
    flush_text(&text, &mut result);
    result
}

impl SearchIndex for PostgresSearch<'_> {
    async fn search(&self, q: &str, cursor: Option<&str>, limit: u32) -> Result<SearchPage> {
        let q = q.trim();
        if q.is_empty() || q.chars().count() > 300 {
            return Err(Error::Validation("搜索词限 1–300 字".into()));
        }
        let cursor = cursor
            .map(|c| {
                if c.len() > 4000 {
                    return Err(Error::Validation("游标过长".into()));
                }
                let cursor: Cursor = hex::decode(c)
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .ok_or_else(|| Error::Validation("游标无效".into()))?;
                if cursor.version != 2
                    || cursor.q != q
                    || !cursor.rank.is_finite()
                    || cursor.rank < 0.0
                {
                    return Err(Error::Validation("游标与查询不匹配".into()));
                }
                Ok(cursor)
            })
            .transpose()?;
        let limit = limit.clamp(1, 50) as usize;
        // Ranking, snippets and related tags use one published generation throughout a search.
        let txn = self
            .db
            .begin_with_config(
                Some(IsolationLevel::RepeatableRead),
                Some(AccessMode::ReadOnly),
            )
            .await?;
        #[derive(FromQueryResult)]
        struct PublicSettings {
            #[sea_orm(nested(prefix = ""))]
            index: search_index::Settings,
            rendered: bool,
        }
        let PublicSettings { index: config, rendered } = query::one(&txn,
            "SELECT s.engine,s.config,c.active_version IS NOT NULL AS rendered FROM search_settings s CROSS JOIN render_control c",
            vec![]).await?.ok_or(Error::NotFound)?;
        if cursor
            .as_ref()
            .is_some_and(|c| c.engine != config.engine || c.config != config.config)
        {
            return Err(Error::Validation("检索配置已经变更，请重新搜索".into()));
        }
        let text = if config.engine == "app" {
            query_text(q)
        } else {
            q.to_owned()
        };
        let simple_query = !q.contains('"')
            && !q
                .split_whitespace()
                .any(|word| word.starts_with('-') || word.eq_ignore_ascii_case("OR"));
        let input = SearchInput {
            config: &config.config,
            tables: if rendered {
                PUBLISHED_TABLES
            } else {
                SOURCE_TABLES
            },
            text: &text,
            tag_prefix: simple_query.then_some(q),
            terms: highlight_terms(q),
        };
        let mut relaxed = cursor.as_ref().is_some_and(|c| c.relaxed);
        let mut items = fetch(&txn, &input, relaxed, cursor.as_ref(), limit).await?;
        if cursor.is_none() && items.len() < limit && simple_query && !q.contains('-') {
            let loose = fetch(&txn, &input, true, None, limit).await?;
            if loose.len() > items.len() {
                items = loose;
                relaxed = true;
            }
        }
        let next_cursor = if items.len() > limit {
            items.truncate(limit);
            let last = items.last().ok_or(Error::NotFound)?;
            Some(hex::encode(
                serde_json::to_vec(&Cursor {
                    version: 2,
                    q: q.to_owned(),
                    engine: config.engine.clone(),
                    config: config.config.clone(),
                    relaxed,
                    rank: last.rank,
                    time: last.published_at,
                    id: last.id,
                    kind: last.kind.clone(),
                    exact_match: last.exact_match,
                })
                .map_err(|e| Error::Validation(e.to_string()))?,
            ))
        } else {
            None
        };
        let related_tags = if simple_query {
            let posts = items
                .iter()
                .filter(|hit| hit.kind == "post")
                .map(|hit| hit.id)
                .collect::<Vec<_>>();
            query::all(
                &txn,
                &format!("WITH {} {RELATED_TAGS_SQL}", input.tables),
                vec![
                    input.tag_prefix.map(str::to_owned).into(),
                    serde_json::json!(posts).into(),
                ],
            )
            .await?
        } else {
            vec![]
        };
        txn.commit().await?;
        Ok(SearchPage {
            related_tags,
            items,
            next_cursor,
            relaxed,
            highlight_terms: input.terms,
        })
    }
}

// The snapshot has already fixed the mode. Give PostgreSQL only the applicable relations
// so it can use the original GIN and tag indexes without planning two complete searches.
const SOURCE_TABLES: &str = "render_public_posts AS NOT MATERIALIZED (SELECT * FROM posts),
    render_public_pages AS NOT MATERIALIZED (SELECT * FROM pages),
    public_post_tags AS NOT MATERIALIZED (SELECT * FROM render_source_tags),";
const PUBLISHED_TABLES: &str =
    "render_public_posts AS NOT MATERIALIZED (SELECT * FROM render_published_posts),
    render_public_pages AS NOT MATERIALIZED (SELECT * FROM render_published_pages),
    public_post_tags AS NOT MATERIALIZED (SELECT * FROM render_published_tags),";

const SEARCH_SQL: &str = concat!(
    "input(prefix) AS (SELECT lower($11::text)), ",
    include_str!("tag_matches.sql"),
    include_str!("search.sql")
);
const RELATED_TAGS_SQL: &str = concat!(
    "input(prefix) AS (SELECT lower($1::text)), ",
    include_str!("tag_matches.sql"),
    include_str!("related_tags.sql")
);

struct SearchInput<'a> {
    config: &'a str,
    tables: &'static str,
    text: &'a str,
    tag_prefix: Option<&'a str>,
    terms: Vec<String>,
}

async fn fetch(
    db: &DatabaseTransaction,
    input: &SearchInput<'_>,
    relaxed: bool,
    cursor: Option<&Cursor>,
    limit: usize,
) -> Result<Vec<SearchHit>> {
    query::all(
        db,
        &format!("WITH {} {SEARCH_SQL}", input.tables),
        vec![
            input.config.to_owned().into(),
            input.text.to_owned().into(),
            relaxed.into(),
            cursor.map(|c| c.exact_match).into(),
            cursor.map(|c| c.rank).into(),
            cursor.map(|c| c.time).into(),
            cursor.map(|c| c.id).into(),
            cursor.map(|c| c.kind.clone()).into(),
            ((limit + 1) as i64).into(),
            serde_json::json!(input.terms).into(),
            input.tag_prefix.map(str::to_owned).into(),
        ],
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_websearch_syntax() {
        let text = query_text("\"分布式 博客\" OR rust -设计");
        assert!(text.contains("\"分布式 博客\" OR rust -设计"), "{text}");
    }

    #[test]
    fn highlights_positive_terms_and_preserves_negated_phrases() {
        let query = "Rust or \"青鹭 手记\" -草稿 -\"训练 样例\"";
        assert_eq!(
            query_text(query),
            "Rust OR \"青鹭 手记\" -草稿 -\"训练 样例\""
        );
        assert_eq!(highlight_terms(query), ["rust", "青鹭", "手记"]);
    }
}
