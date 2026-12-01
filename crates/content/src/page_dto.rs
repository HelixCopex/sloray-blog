pub use crate::page_design::{FriendLink, PageBlock, PageDesign, PageHeader, PageWidth};
use chrono::{DateTime, Utc};
use sea_orm::FromQueryResult;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, ToSchema, FromQueryResult)]
pub struct PageSummary {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub status: String,
    pub show_in_nav: bool,
    pub nav_order: i32,
    pub dock_icon: String,
    pub version: i32,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema, FromQueryResult)]
pub struct Page {
    pub id: Uuid,
    /// Immutable rendered body selected by the public visibility snapshot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub render_key: Option<Uuid>,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub body_md: String,
    pub design: PageDesign,
    /// Private editorial note. Returned only by authenticated editing endpoints.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor_note: Option<String>,
    pub status: String,
    pub show_in_nav: bool,
    pub nav_order: i32,
    pub dock_icon: String,
    pub version: i32,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PageList {
    pub items: Vec<PageSummary>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PageRevisions {
    pub items: Vec<Page>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct WritePage {
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub body_md: String,
    /// Omit to preserve an existing composition or use the default reading layout on creation.
    pub design: Option<PageDesign>,
    /// Omit to preserve the current note, or send an empty string to clear it.
    pub editor_note: Option<String>,
    pub status: String,
    pub show_in_nav: bool,
    pub nav_order: i32,
    /// Omit to keep the current icon. New pages default to article.
    #[serde(default, deserialize_with = "present_icon")]
    #[schema(value_type = String, required = false)]
    pub dock_icon: Option<String>,
    pub version: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PreviewPageDesign {
    pub design: PageDesign,
    pub body_md: String,
}

// An absent field is distinct from the legacy article fallback. Explicit null
// remains invalid under the original optional-string request contract.
fn present_icon<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<String>, D::Error> {
    String::deserialize(de).map(Some)
}
