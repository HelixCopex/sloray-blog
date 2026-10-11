use crate::{
    Actor, Error, Result,
    dto::{Revision, RevisionPage},
    posts, query,
};
use sea_orm::{ConnectionTrait, DatabaseConnection};
use uuid::Uuid;

pub const RETAINED_VERSIONS: i64 = 5;

/// Called after the post's conditional update, while its row lock is still held.
/// Insertion and pruning must commit (or roll back) together with the article.
pub(crate) async fn record<C: ConnectionTrait>(
    db: &C,
    post_id: Uuid,
    title: String,
    body_md: String,
    editor_id: Uuid,
) -> Result<()> {
    query::exec(
        db,
        "INSERT INTO post_revisions(id,post_id,title,body_md,editor_id) VALUES($1,$2,$3,$4,$5)",
        vec![
            Uuid::now_v7().into(),
            post_id.into(),
            title.into(),
            body_md.into(),
            editor_id.into(),
        ],
    )
    .await?;
    query::exec(
        db,
        "DELETE FROM post_revisions WHERE id IN (SELECT id FROM post_revisions WHERE post_id=$1 ORDER BY created_at DESC,id DESC OFFSET $2)",
        vec![post_id.into(), RETAINED_VERSIONS.into()],
    )
    .await?;
    Ok(())
}

pub async fn list(
    db: &DatabaseConnection,
    actor: Actor,
    id: Uuid,
    cursor: Option<&str>,
    limit: u32,
) -> Result<RevisionPage> {
    posts::owned(db, id, actor).await?;
    let scope = format!("revisions:{id}");
    let cursor = crate::pagination::decode(cursor, &scope)?;
    let limit = limit.clamp(1, 50) as usize;
    let mut items:Vec<Revision>=query::all(db, "SELECT id,post_id,title,body_md,editor_id,created_at FROM post_revisions WHERE post_id=$1 AND ($2::timestamptz IS NULL OR (created_at,id)<($2,$3::uuid)) ORDER BY created_at DESC,id DESC LIMIT $4", vec![id.into(),cursor.as_ref().map(|c|c.time).into(),cursor.as_ref().map(|c|c.id).into(),((limit+1) as i64).into()]).await?;
    let next_cursor = if items.len() > limit {
        items.truncate(limit);
        let last = items.last().ok_or(Error::NotFound)?;
        Some(crate::pagination::encode(last.created_at, last.id, scope)?)
    } else {
        None
    };
    Ok(RevisionPage { items, next_cursor })
}
