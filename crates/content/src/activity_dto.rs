use chrono::{DateTime, Utc};
use sea_orm::FromQueryResult;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, ToSchema, FromQueryResult)]
pub struct Comment {
    /// Immutable fragment for the currently public version, once rendering is activated.
    pub render_key: Option<Uuid>,
    pub id: Uuid,
    pub post_id: Uuid,
    /// Legacy response field. Flat discussions always return null.
    pub parent_id: Option<Uuid>,
    pub thread_id: Uuid,
    pub body_format: String,
    /// GitHub verified the selected address for this specific comment.
    pub email_verified: bool,
    /// Local account role at submission. Historical and reader comments have no site role.
    pub site_role: Option<String>,
    pub has_avatar: bool,
    /// Optional public website supplied by this guest or verified reader for this comment.
    pub personal_website_url: Option<String>,
    #[sea_orm(skip)]
    pub quotes: Vec<CommentQuote>,
    pub author_name: String,
    pub body_md: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema, FromQueryResult)]
pub struct CommentQuote {
    #[serde(skip)]
    pub comment_id: Uuid,
    pub target_id: Option<Uuid>,
    pub thread_id: Option<Uuid>,
    pub author_name: Option<String>,
    pub excerpt: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CommentPage {
    pub items: Vec<Comment>,
    pub next_cursor: Option<String>,
}

/// Queue-only context, keyed by comment id. Historical rows have no submission decision.
#[derive(Debug, Serialize, ToSchema, FromQueryResult)]
pub struct ReviewContext {
    #[serde(skip)]
    pub id: Uuid,
    pub post_title: String,
    pub submission_reason: Option<String>,
    pub policy_version: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReviewPage {
    pub items: Vec<Comment>,
    pub next_cursor: Option<String>,
    pub context: std::collections::BTreeMap<String, ReviewContext>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PublishedComment {
    pub id: Uuid,
    pub thread_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct WriteComment {
    /// Required for guest submissions. Authenticated readers use their GitHub login.
    #[serde(default)]
    pub guest_name: String,
    pub body_md: String,
    /// Legacy input, interpreted as the first quote.
    pub parent_id: Option<Uuid>,
    pub guest_email: Option<String>,
    /// Public HTTP(S) website for this comment. Ignored when posting as a site account.
    pub personal_website_url: Option<String>,
    /// Must match a GitHub-verified address in the current reader session.
    pub verified_email: Option<String>,
    pub captcha_token: Option<String>,
    /// Refuse submission if the site session displayed in the composer has expired.
    #[serde(default)]
    pub as_site_account: bool,
    pub thread_id: Option<Uuid>,
    #[serde(default)]
    pub quote_ids: Vec<Uuid>,
    /// Honeypot field. Clients must leave it empty.
    #[serde(default)]
    pub website: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ModerateComment {
    pub status: String,
    pub expected_status: Option<String>,
}

#[derive(Debug, Serialize, ToSchema, FromQueryResult)]
pub struct Stats {
    pub view_count: i64,
    pub like_count: i64,
    pub liked: bool,
}
