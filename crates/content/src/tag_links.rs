//! Stable tag identity, editable public addresses and their history.
use crate::{Actor, Error, Result, dto::Tag, posts, query};
use sea_orm::{ConnectionTrait, DatabaseConnection, FromQueryResult, TransactionTrait};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

pub(super) const TAG: &str = "t.id, t.name, COALESCE(t.link_slug,t.slug) AS slug";
pub(super) const PUBLIC_TAG: &str = "EXISTS (
    SELECT 1 FROM post_tags pt JOIN posts p ON p.id=pt.post_id
    WHERE pt.tag_id=t.id AND p.status='published' AND p.deleted_at IS NULL AND p.published_at<=now()
)";

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateTagLink {
    pub slug: String,
    /// The address shown when editing began. Reject a conflicting edit from another session.
    pub previous_slug: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminTagPage {
    pub items: Vec<Tag>,
    pub next_after: Option<Uuid>,
}

pub async fn public_tag(db: &DatabaseConnection, slug: &str) -> Result<Tag> {
    let sql = format!(
        "SELECT {TAG} FROM tag_links l JOIN tags t ON t.id=l.tag_id
         WHERE l.slug=$1 AND {PUBLIC_TAG}"
    );
    query::one(db, &sql, vec![slug.to_owned().into()])
        .await?
        .ok_or(Error::NotFound)
}

pub async fn admin_list(
    db: &DatabaseConnection,
    actor: Actor,
    filter: &str,
    after: Option<Uuid>,
) -> Result<AdminTagPage> {
    if !actor.admin {
        return Err(Error::Forbidden);
    }
    if filter.len() > 640 {
        return Err(Error::Validation("筛选词过长".into()));
    }
    let sql = format!(
        "SELECT {TAG} FROM tags t
         WHERE ($1='' OR strpos(lower(t.name),lower($1))>0
                      OR strpos(lower(COALESCE(t.link_slug,t.slug)),lower($1))>0)
           AND ($2::uuid IS NULL OR (t.name,t.id)>(SELECT name,id FROM tags WHERE id=$2))
         ORDER BY t.name,t.id LIMIT 31"
    );
    let mut items: Vec<Tag> = query::all(
        db,
        &sql,
        vec![filter.trim().to_owned().into(), after.into()],
    )
    .await?;
    let next_after = if items.len() == 31 {
        items.pop();
        items.last().map(|tag| tag.id)
    } else {
        None
    };
    Ok(AdminTagPage { items, next_after })
}

pub async fn update(
    db: &DatabaseConnection,
    actor: Actor,
    id: Uuid,
    edit: UpdateTagLink,
) -> Result<Tag> {
    if !actor.admin {
        return Err(Error::Forbidden);
    }
    if !posts::valid_slug(&edit.slug) {
        return Err(Error::Validation(
            "链接名须为 1–160 字节，只能使用字母、汉字、数字、短横线或下划线".into(),
        ));
    }
    let txn = db.begin().await?;
    let sql = format!("SELECT {TAG} FROM tags t WHERE t.id=$1 FOR UPDATE");
    let mut tag: Tag = query::one(&txn, &sql, vec![id.into()])
        .await?
        .ok_or(Error::NotFound)?;
    if tag.slug != edit.slug {
        if tag.slug != edit.previous_slug {
            return Err(Error::Conflict);
        }
        // A path belongs to one tag forever, including when two editors claim it concurrently.
        let claimed = query::exec(
            &txn,
            "INSERT INTO tag_links(slug,tag_id) VALUES($1,$2)
             ON CONFLICT(slug) DO UPDATE SET tag_id=EXCLUDED.tag_id
             WHERE tag_links.tag_id=EXCLUDED.tag_id",
            vec![edit.slug.clone().into(), id.into()],
        )
        .await?;
        if claimed == 0 {
            return Err(Error::Conflict);
        }
        query::exec(
            &txn,
            "UPDATE tags SET link_slug=NULLIF($1,slug) WHERE id=$2",
            vec![edit.slug.clone().into(), id.into()],
        )
        .await?;
        tag.slug = edit.slug;
    }
    txn.commit().await?;
    Ok(tag)
}

/// Both display names originally entered in the editor and previously returned URL slugs
/// resolve to the same tag. New names are still created by the article-writing workflow.
pub(super) async fn article_tag_ids<C: ConnectionTrait>(
    db: &C,
    names: &[String],
) -> Result<Vec<Uuid>> {
    #[derive(FromQueryResult)]
    struct TagId {
        tag_id: Uuid,
    }
    if names.is_empty() {
        return Ok(Vec::new());
    }
    query::exec(
        db,
        "INSERT INTO tags(id,slug,name)
         SELECT gen_random_uuid(),candidate,candidate
         FROM (SELECT DISTINCT unnest($1::text[]) AS candidate) names
         WHERE NOT EXISTS(SELECT FROM tag_links l WHERE l.slug=candidate)
         ORDER BY candidate ON CONFLICT(slug) DO NOTHING",
        vec![names.to_vec().into()],
    )
    .await?;
    let ids: Vec<TagId> = query::all(
        db,
        "SELECT DISTINCT tag_id FROM tag_links WHERE slug=ANY($1::text[]) ORDER BY tag_id",
        vec![names.to_vec().into()],
    )
    .await?;
    Ok(ids.into_iter().map(|tag| tag.tag_id).collect())
}
