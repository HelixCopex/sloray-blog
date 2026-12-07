//! 内容业务；HTTP 路由只编排这些操作，DTO 与数据库结构分离。
#![forbid(unsafe_code)]

pub mod activity_dto;
pub mod comment_markdown;
#[cfg(test)]
mod comment_markdown_golden;
pub mod comments;
pub mod dto;
pub mod epoch;
pub mod friend_requests;
pub mod guestbook;
pub mod moderation;
mod page_design;
pub mod page_dto;
pub mod pages;
mod pagination;
mod post_attribution;
pub mod posts;
mod public_url;
pub use public_url::site_link;

/// Canonicalize an external link without accepting local or credentialed URLs.
pub fn external_site_link(raw: &str) -> Option<String> {
    public_url::parse(raw)
}
mod query;
pub mod render;
pub mod render_public;
pub mod render_queue;
pub mod revisions;
pub mod rich_render;
pub mod search;
pub mod search_index;
pub mod site;
pub mod stats;
pub mod tag_directory;
pub mod tag_links;
pub mod tag_network;
pub mod theme_dto;
mod theme_validate;
pub mod themes;
pub mod worker;

use thiserror::Error;
use uuid::Uuid;

#[derive(Clone, Copy)]
pub struct Actor {
    pub id: Uuid,
    pub admin: bool,
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("not found")]
    NotFound,
    #[error("forbidden")]
    Forbidden,
    #[error("article was changed by another editor")]
    Conflict,
    #[error("{0}")]
    Validation(String),
    #[error(transparent)]
    Database(#[from] sea_orm::DbErr),
}

pub type Result<T> = std::result::Result<T, Error>;
