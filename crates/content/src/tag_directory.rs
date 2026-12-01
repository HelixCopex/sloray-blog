use crate::{
    Result,
    dto::Tag,
    query,
    tag_links::{PUBLIC_TAG, TAG},
};
use sea_orm::DatabaseConnection;
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Serialize, ToSchema)]
pub struct TagDirectory {
    pub items: Vec<Tag>,
    pub next_cursor: Option<Uuid>,
}

pub async fn list(
    db: &DatabaseConnection,
    cursor: Option<Uuid>,
    limit: u32,
) -> Result<TagDirectory> {
    let limit = limit.clamp(1, 50) as usize;
    // The original, unique slug is immutable even when an administrator edits the public URL.
    let sql = format!(
        "SELECT {TAG} FROM tags t WHERE {PUBLIC_TAG}
         AND ($1::uuid IS NULL OR t.slug > (SELECT slug FROM tags WHERE id=$1))
         ORDER BY t.slug LIMIT $2"
    );
    let mut items: Vec<Tag> =
        query::all(db, &sql, vec![cursor.into(), ((limit + 1) as i64).into()]).await?;
    let next_cursor = if items.len() > limit {
        items.pop();
        items.last().map(|tag| tag.id)
    } else {
        None
    };
    Ok(TagDirectory { items, next_cursor })
}
