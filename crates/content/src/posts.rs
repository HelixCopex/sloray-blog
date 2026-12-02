//! 文章读写、授权、游标和修订在业务层保持一致。
use crate::post_attribution::Attribution;
use crate::tag_links::{PUBLIC_TAG, TAG};
use crate::{Actor, Error, Result, dto::*, query};
use chrono::{DateTime, Utc};
use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const SUMMARY: &str = "p.id,p.slug,p.title,p.summary,p.cover_media_id,p.published_at,p.author_id,u.display_name AS author_name,p.version,p.updated_at,p.status,coalesce(s.view_count,0)::bigint AS view_count,coalesce(s.like_count,0)::bigint AS like_count";
const DETAIL: &str = "p.id,p.slug,p.title,p.summary,p.body_md,p.status,p.published_at,p.author_id,u.display_name AS author_name,p.cover_media_id,p.lang,p.version,p.created_at,p.updated_at,p.source_kind,p.source_author,p.source_title,p.source_url,p.license_code,p.license_version";
const PUBLIC: &str = "p.status='published' AND p.deleted_at IS NULL AND p.published_at <= now()";

#[derive(Serialize, Deserialize)]
struct Cursor {
    time: DateTime<Utc>,
    id: Uuid,
    tag: Option<String>,
}

pub fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 160
        && slug
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

fn validate(input: &WritePost) -> Result<()> {
    if !valid_slug(&input.slug)
        || input.title.trim().is_empty()
        || input.title.chars().count() > 200
    {
        return Err(Error::Validation("slug 或标题不合法".into()));
    }
    if input
        .editor_note
        .as_ref()
        .is_some_and(|note| note.chars().count() > 4000)
    {
        return Err(Error::Validation("备注不能超过 4000 字".into()));
    }
    if input.body_md.len() > 512_000 || input.summary.chars().count() > 1000 {
        return Err(Error::Validation("正文或摘要过长".into()));
    }
    if !["draft", "published", "scheduled"].contains(&input.status.as_str()) {
        return Err(Error::Validation("文章状态不合法".into()));
    }
    if input.status == "scheduled" && input.published_at.is_none_or(|date| date <= Utc::now()) {
        return Err(Error::Validation("定时发布时间必须在未来".into()));
    }
    if input.status == "published" && input.published_at.is_some_and(|date| date > Utc::now()) {
        return Err(Error::Validation(
            "未来发布时间应使用 scheduled 状态".into(),
        ));
    }
    if input.tags.len() > 20
        || input.tags.iter().any(|tag| !valid_slug(tag))
        || input.lang.len() > 20
    {
        return Err(Error::Validation("标签或语言不合法".into()));
    }
    Ok(())
}

pub async fn list(
    db: &DatabaseConnection,
    cursor: Option<&str>,
    tag: Option<&str>,
    limit: u32,
) -> Result<PostPage> {
    let limit = limit.clamp(1, 50);
    let cursor = cursor
        .map(|value| {
            if value.len() > 1000 {
                return Err(Error::Validation("游标过长".into()));
            }
            let bytes = hex::decode(value).map_err(|_| Error::Validation("游标无效".into()))?;
            serde_json::from_slice::<Cursor>(&bytes)
                .map_err(|_| Error::Validation("游标无效".into()))
        })
        .transpose()?;
    // Bind the cursor to the original tag key so bookmarks keep their place after renames.
    let filter: Option<Tag> = if let Some(slug) = tag {
        let sql = format!(
            "SELECT t.id,t.slug,t.name FROM tag_links l JOIN tags t ON t.id=l.tag_id
             WHERE l.slug=$1 AND {PUBLIC_TAG}"
        );
        let Some(tag) = query::one(db, &sql, vec![slug.to_owned().into()]).await? else {
            return Ok(PostPage {
                items: Vec::new(),
                next_cursor: None,
            });
        };
        Some(tag)
    } else {
        None
    };
    let key = filter.as_ref().map(|tag| tag.slug.as_str());
    if cursor
        .as_ref()
        .is_some_and(|value| value.tag.as_deref() != key)
    {
        return Err(Error::Validation("游标与标签筛选不匹配".into()));
    }
    let sql = format!(
        "SELECT {SUMMARY} FROM render_public_posts p JOIN users u ON u.id=p.author_id LEFT JOIN post_stats s ON s.post_id=p.id WHERE {PUBLIC} AND ($1::uuid IS NULL OR EXISTS(SELECT 1 FROM public_post_tags pt WHERE pt.post_id=p.id AND pt.tag_id=$1)) AND ($2::timestamptz IS NULL OR (p.published_at,p.id) < ($2,$3::uuid)) ORDER BY p.published_at DESC,p.id DESC LIMIT $4"
    );
    let mut items: Vec<PostSummary> = query::all(
        db,
        &sql,
        vec![
            filter.as_ref().map(|tag| tag.id).into(),
            cursor.as_ref().map(|c| c.time).into(),
            cursor.as_ref().map(|c| c.id).into(),
            (i64::from(limit) + 1).into(),
        ],
    )
    .await?;
    let next_cursor = if items.len() > limit as usize {
        items.truncate(limit as usize);
        let last = items.last().ok_or(Error::NotFound)?;
        Some(hex::encode(
            serde_json::to_vec(&Cursor {
                time: last.published_at.ok_or(Error::NotFound)?,
                id: last.id,
                tag: key.map(str::to_owned),
            })
            .map_err(|e| Error::Validation(e.to_string()))?,
        ))
    } else {
        None
    };
    Ok(PostPage { items, next_cursor })
}

pub async fn by_slug(db: &DatabaseConnection, slug: &str) -> Result<Post> {
    // Read the body and its tag identities in one MVCC snapshot during a generation switch.
    #[derive(sea_orm::FromQueryResult)]
    struct PublicPost {
        #[sea_orm(nested(prefix = ""))]
        post: Post,
        tag_data: serde_json::Value,
    }
    let sql = format!(
        "SELECT {DETAIL},p.render_key,NULL::text AS editor_note,
            coalesce((SELECT jsonb_agg(jsonb_build_object('id',t.id,'slug',coalesce(t.link_slug,t.slug),'name',t.name)
                      ORDER BY coalesce(t.link_slug,t.slug)) FROM public_post_tags pt
                      JOIN tags t ON t.id=pt.tag_id WHERE pt.post_id=p.id),'[]'::jsonb) AS tag_data
         FROM render_public_posts p JOIN users u ON u.id=p.author_id WHERE p.slug=$1"
    );
    let row = query::one::<PublicPost, _>(db, &sql, vec![slug.to_owned().into()])
        .await?
        .ok_or(Error::NotFound)?;
    let mut post = row.post;
    post.tags = serde_json::from_value(row.tag_data)
        .map_err(|err| Error::Database(sea_orm::DbErr::Json(err.to_string())))?;
    Ok(post)
}

pub async fn owned<C: ConnectionTrait>(db: &C, id: Uuid, actor: Actor) -> Result<Post> {
    owned_with_lock(db, id, actor, false).await
}

async fn owned_with_lock<C: ConnectionTrait>(
    db: &C,
    id: Uuid,
    actor: Actor,
    lock: bool,
) -> Result<Post> {
    let lock = if lock { " FOR UPDATE OF p" } else { "" };
    let sql = format!(
        "SELECT {DETAIL},NULL::uuid AS render_key,p.editor_note FROM posts p JOIN users u ON u.id=p.author_id WHERE p.id=$1 AND p.deleted_at IS NULL{lock}"
    );
    let mut post = query::one::<Post, _>(db, &sql, vec![id.into()])
        .await?
        .ok_or(Error::NotFound)?;
    if !actor.admin && post.author_id != actor.id {
        return Err(Error::Forbidden);
    }
    post.tags = post_tags(db, post.id).await?;
    Ok(post)
}

pub async fn tags(db: &DatabaseConnection) -> Result<Vec<Tag>> {
    let sql = format!("SELECT {TAG} FROM tags t WHERE {PUBLIC_TAG} ORDER BY slug");
    query::all(db, &sql, vec![]).await
}

async fn post_tags<C: ConnectionTrait>(db: &C, id: Uuid) -> Result<Vec<Tag>> {
    let sql = format!(
        "SELECT {TAG} FROM tags t JOIN post_tags pt ON pt.tag_id=t.id WHERE pt.post_id=$1 ORDER BY slug"
    );
    query::all(db, &sql, vec![id.into()]).await
}

pub async fn admin_list(
    db: &DatabaseConnection,
    actor: Actor,
    cursor: Option<&str>,
    limit: u32,
) -> Result<PostPage> {
    let scope = format!("admin:{}:{}", actor.id, actor.admin);
    let cursor = crate::pagination::decode(cursor, &scope)?;
    let limit = limit.clamp(1, 50) as usize;
    let mut items:Vec<PostSummary>=query::all(db, &format!("SELECT {SUMMARY} FROM posts p JOIN users u ON u.id=p.author_id LEFT JOIN post_stats s ON s.post_id=p.id WHERE p.deleted_at IS NULL AND ($1 OR p.author_id=$2) AND ($3::timestamptz IS NULL OR (p.updated_at,p.id)<($3,$4::uuid)) ORDER BY p.updated_at DESC,p.id DESC LIMIT $5"), vec![actor.admin.into(), actor.id.into(),cursor.as_ref().map(|c|c.time).into(),cursor.as_ref().map(|c|c.id).into(),((limit+1) as i64).into()]).await?;
    let next_cursor = if items.len() > limit {
        items.truncate(limit);
        let last = items.last().ok_or(Error::NotFound)?;
        Some(crate::pagination::encode(last.updated_at, last.id, scope)?)
    } else {
        None
    };
    Ok(PostPage { items, next_cursor })
}

pub async fn save(
    db: &DatabaseConnection,
    actor: Actor,
    id: Option<Uuid>,
    input: WritePost,
) -> Result<Post> {
    validate(&input)?;
    let txn = db.begin().await?;
    if let Some(cover) = input.cover_media_id {
        #[derive(sea_orm::FromQueryResult)]
        struct Cover {
            id: Uuid,
        }
        let cover=query::one::<Cover,_>(&txn,"SELECT id FROM media WHERE id=$1 AND deleted_at IS NULL AND verified AND variants_generated_at IS NOT NULL FOR SHARE",vec![cover.into()]).await?;
        if cover.is_none() {
            return Err(Error::Validation("封面图片尚未就绪或已删除".into()));
        }
        let _ = cover.map(|cover| cover.id);
    }
    let current = if let Some(id) = id {
        let post = owned_with_lock(&txn, id, actor, true).await?;
        let expected = input
            .version
            .ok_or_else(|| Error::Validation("更新必须提供 version".into()))?;
        if post.version != expected {
            return Err(Error::Conflict);
        }
        Some(post)
    } else {
        None
    };
    let published_at = input.published_at.or_else(|| {
        (input.status == "published").then(|| {
            current
                .as_ref()
                .and_then(|post| post.published_at)
                .unwrap_or_else(Utc::now)
        })
    });
    let old_attribution = current.as_ref().map(Attribution::from).unwrap_or_default();
    let attribution = old_attribution.with_changes(&input)?;
    let tag_ids = crate::tag_links::article_tag_ids(&txn, &input.tags).await?;
    let current = match current {
        Some(mut post)
            if attribution == old_attribution
                && unchanged(&post, &input, published_at, &tag_ids) =>
        {
            if let Some(note) = &input.editor_note
                && post.editor_note.as_deref().unwrap_or_default() != note
            {
                query::exec(
                    &txn,
                    "UPDATE posts SET editor_note=$1,version=version+1 WHERE id=$2",
                    vec![note.clone().into(), post.id.into()],
                )
                .await?;
                post.editor_note = Some(note.clone());
                post.version += 1;
            }
            txn.commit().await?;
            return Ok(post);
        }
        current => current,
    };
    let id = current.as_ref().map_or_else(Uuid::now_v7, |post| post.id);
    let mut values = vec![
        id.into(),
        input.slug.into(),
        input.title.clone().into(),
        input.summary.into(),
        input.body_md.clone().into(),
        input.status.into(),
        published_at.into(),
        input.cover_media_id.into(),
        input.lang.into(),
        input.editor_note.into(),
        attribution.source_kind.into(),
        attribution.source_author.into(),
        attribution.source_title.into(),
        attribution.source_url.into(),
        attribution.license_code.into(),
        attribution.license_version.into(),
    ];
    if let Some(post) = current {
        values.push(post.version.into());
        let sql = "UPDATE posts SET slug=$2,title=$3,summary=$4,body_md=$5,status=$6,
            published_at=$7,cover_media_id=$8,lang=$9,editor_note=COALESCE($10,editor_note),
            source_kind=$11,source_author=$12,source_title=$13,source_url=$14,
            license_code=$15,license_version=$16,version=version+1,updated_at=now()
            WHERE id=$1 AND version=$17 AND deleted_at IS NULL";
        if query::exec(&txn, sql, values).await? != 1 {
            return Err(Error::Conflict);
        }
    } else {
        values.push(actor.id.into());
        let sql = "INSERT INTO posts(id,slug,title,summary,body_md,status,published_at,cover_media_id,
            lang,editor_note,source_kind,source_author,source_title,source_url,license_code,license_version,author_id)
            VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)";
        query::exec(&txn, sql, values).await?;
    }
    crate::revisions::record(&txn, id, input.title, input.body_md, actor.id).await?;
    query::exec(
        &txn,
        "DELETE FROM post_tags WHERE post_id=$1",
        vec![id.into()],
    )
    .await?;
    query::exec(
        &txn,
        "INSERT INTO post_tags(post_id,tag_id) SELECT $1,unnest($2::uuid[])",
        vec![id.into(), tag_ids.into()],
    )
    .await?;
    crate::search_index::index(&txn, crate::search_index::Document::Post, id).await?;
    let post = owned(&txn, id, actor).await?;
    txn.commit().await?;
    Ok(post)
}

fn unchanged(
    post: &Post,
    input: &WritePost,
    published_at: Option<DateTime<Utc>>,
    tag_ids: &[Uuid],
) -> bool {
    use std::collections::BTreeSet;
    post.slug == input.slug
        && post.title == input.title
        && post.summary == input.summary
        && post.body_md == input.body_md
        && post.status == input.status
        && post.published_at == published_at
        && post.cover_media_id == input.cover_media_id
        && post.lang == input.lang
        && post.tags.iter().map(|tag| &tag.id).collect::<BTreeSet<_>>()
            == tag_ids.iter().collect::<BTreeSet<_>>()
}

pub async fn delete(db: &DatabaseConnection, actor: Actor, id: Uuid, version: i32) -> Result<()> {
    let txn = db.begin().await?;
    owned(&txn, id, actor).await?;
    if query::exec(&txn, "UPDATE posts SET deleted_at=now(),updated_at=now(),version=version+1 WHERE id=$1 AND version=$2 AND deleted_at IS NULL", vec![id.into(), version.into()]).await? != 1 {
        return Err(Error::Conflict);
    }
    // 标签由文章编辑流程创建，没有独立的生命周期。文章软删除后如果没有其他
    // 未删除文章引用，就同事务回收标签本身；tag_links 与残留的 post_tags
    // 由外键级联删除，避免后台标签页继续显示只属于已删文章的条目。
    query::exec(
        &txn,
        "DELETE FROM tags t
         WHERE NOT EXISTS (
             SELECT 1 FROM post_tags pt JOIN posts p ON p.id=pt.post_id
             WHERE pt.tag_id=t.id AND p.deleted_at IS NULL
         )",
        vec![],
    )
    .await?;
    txn.commit().await?;
    Ok(())
}
