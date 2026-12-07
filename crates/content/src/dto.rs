use chrono::{DateTime, Utc};
use sea_orm::FromQueryResult;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, FromQueryResult)]
pub struct Tag {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, FromQueryResult)]
pub struct PostSummary {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_media_id: Option<Uuid>,
    /// Smallest public WebP variant, when the cover is ready.
    #[sea_orm(skip)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_thumbnail_url: Option<String>,
    /// Public cover variants with width descriptors for responsive images.
    #[sea_orm(skip)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_srcset: Option<String>,
    pub published_at: Option<DateTime<Utc>>,
    pub author_id: Uuid,
    pub author_name: String,
    pub version: i32,
    pub updated_at: DateTime<Utc>,
    pub status: String,
    pub view_count: i64,
    pub like_count: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PostPage {
    pub items: Vec<PostSummary>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Serialize, ToSchema, FromQueryResult)]
pub struct Post {
    pub id: Uuid,
    /// Immutable rendered body selected by the public visibility snapshot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub render_key: Option<Uuid>,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub body_md: String,
    /// original, reprint or translation.
    pub source_kind: String,
    pub source_author: Option<String>,
    pub source_title: Option<String>,
    pub source_url: Option<String>,
    /// A Creative Commons license code, or unspecified.
    pub license_code: String,
    /// Generic CC version (4.0, 3.0, 2.5, 2.0 or 1.0), absent for unspecified licenses.
    pub license_version: Option<String>,
    /// Private editorial note. Returned only by authenticated editing endpoints.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor_note: Option<String>,
    pub status: String,
    pub published_at: Option<DateTime<Utc>>,
    pub author_id: Uuid,
    pub author_name: String,
    pub cover_media_id: Option<Uuid>,
    pub lang: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[sea_orm(skip)]
    pub tags: Vec<Tag>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct WritePost {
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub body_md: String,
    /// Omit to preserve the kind on update. New articles default to original.
    pub source_kind: Option<String>,
    /// Required for reprints and translations (1–200 characters).
    pub source_author: Option<String>,
    /// Original work's title (up to 200 characters). Send an empty string to clear it.
    pub source_title: Option<String>,
    /// Required for reprints and translations. An absolute HTTP(S) URL without credentials.
    pub source_url: Option<String>,
    /// by, by-sa, by-nd, by-nc, by-nc-sa, by-nc-nd, or unspecified.
    pub license_code: Option<String>,
    /// 4.0, 3.0, 2.5, 2.0 or 1.0. Omit when license_code is unspecified.
    pub license_version: Option<String>,
    /// Omit to preserve the current note, or send an empty string to clear it.
    pub editor_note: Option<String>,
    pub status: String,
    pub published_at: Option<DateTime<Utc>>,
    pub cover_media_id: Option<Uuid>,
    #[serde(default = "default_lang")]
    pub lang: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Supply the current version for updates. Omit it when creating a post.
    pub version: Option<i32>,
}
fn default_lang() -> String {
    "zh".to_owned()
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeletePost {
    pub version: i32,
}

#[derive(Debug, Serialize, ToSchema, FromQueryResult)]
pub struct Revision {
    pub id: Uuid,
    pub post_id: Uuid,
    pub title: String,
    pub body_md: String,
    pub editor_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RevisionPage {
    pub items: Vec<Revision>,
    pub next_cursor: Option<String>,
}
