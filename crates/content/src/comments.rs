//! Flat timelines, independent moderation and ordered references.
use crate::{Actor, Error, Result, activity_dto::*, pagination, query};
use sea_orm::{DatabaseConnection, DatabaseTransaction, FromQueryResult, TransactionTrait};
use uuid::Uuid;

const PUBLIC_POST_ID: &str = "SELECT id FROM render_public_posts WHERE slug=$1";

enum CommentList {
    Timeline,
    Thread,
    Review,
}

const FIELDS: &str = "c.id,c.post_id,NULL::uuid AS parent_id,c.thread_id,
    c.site_role,coalesce(CASE WHEN c.site_role IS NOT NULL THEN c.guest_name END,u.display_name,c.guest_name,'访客') AS author_name,c.body_md,c.body_format,
    c.status,c.created_at,c.personal_website_url,c.email_verified_at IS NOT NULL AS email_verified,
    ((CASE WHEN a.avatar_source <> 'auto' THEN a.avatar_webp ELSE c.avatar_bytes END) IS NOT NULL AND c.status='approved' AND p.status='published'
     AND p.published_at<=now() AND p.deleted_at IS NULL) AS has_avatar";

pub async fn list(
    db: &DatabaseConnection,
    slug: &str,
    thread: Option<Uuid>,
    focus: Option<Uuid>,
    cursor: Option<&str>,
    limit: u32,
) -> Result<CommentPage> {
    let post = query::one::<Id, _>(db, PUBLIC_POST_ID, vec![slug.to_owned().into()])
        .await?
        .ok_or(Error::NotFound)?;
    let mut filter = "c.post_id=$1 AND c.status='approved' AND p.status='published' AND p.published_at<=now() AND p.deleted_at IS NULL".to_string();
    let mut vals = vec![post.id.into()];
    let mut scope = format!("post:{}", post.id);
    if let Some(thread) = thread {
        scope.push_str(&format!(":thread:{thread}"));
        filter.push_str(" AND c.thread_id=$2");
        vals.push(thread.into());
    }
    if let Some(focus) = focus {
        if cursor.is_some() || thread.is_none() {
            return Err(Error::Validation("定位评论需要指定讨论串".into()));
        }
        let n = vals.len() + 1;
        filter.push_str(&format!(" AND (c.created_at,c.id)>=(SELECT t.created_at,t.id FROM render_public_comments t WHERE t.id=${n} AND t.post_id=$1 AND t.thread_id=$2 AND t.status='approved')"));
        vals.push(focus.into());
    }
    let mode = if thread.is_some() {
        CommentList::Thread
    } else {
        CommentList::Timeline
    };
    page(db, &scope, cursor, limit, &filter, vals, mode).await
}

pub async fn queue(
    db: &DatabaseConnection,
    actor: Actor,
    status: &str,
    cursor: Option<&str>,
    limit: u32,
) -> Result<ReviewPage> {
    if !["pending", "approved", "spam"].contains(&status) {
        return Err(Error::Validation("评论状态无效".into()));
    }
    let page = page(
        db,
        &format!("queue:{}:{}:{status}", actor.id, actor.admin),
        cursor,
        limit,
        "c.status=$1 AND ($2 OR p.author_id=$3) AND p.deleted_at IS NULL",
        vec![
            status.to_owned().into(),
            actor.admin.into(),
            actor.id.into(),
        ],
        CommentList::Review,
    )
    .await?;
    let mut context = std::collections::BTreeMap::new();
    if !page.items.is_empty() {
        let ids: Vec<_> = page.items.iter().map(|c| c.id).collect();
        for detail in query::all::<ReviewContext, _>(db,
            "SELECT c.id,p.title AS post_title,c.submission_reason,c.policy_version FROM comments c
             JOIN posts p ON p.id=c.post_id WHERE c.id=ANY($1) AND ($2 OR p.author_id=$3) AND p.deleted_at IS NULL",
            vec![ids.into(),actor.admin.into(),actor.id.into()]).await? {
            context.insert(detail.id.to_string(), detail);
        }
    }
    Ok(ReviewPage {
        items: page.items,
        next_cursor: page.next_cursor,
        context,
    })
}

async fn page(
    db: &DatabaseConnection,
    scope: &str,
    cursor: Option<&str>,
    limit: u32,
    filter: &str,
    mut values: Vec<sea_orm::Value>,
    mode: CommentList,
) -> Result<CommentPage> {
    let cursor = pagination::decode(cursor, scope)?;
    let limit = limit.clamp(1, 50) as usize;
    let n = values.len() + 1;
    values.extend([
        cursor.as_ref().map(|c| c.time).into(),
        cursor.as_ref().map(|c| c.id).into(),
        ((limit + 1) as i64).into(),
    ]);
    let (op, order) = if matches!(mode, CommentList::Thread) {
        (">", "ASC")
    } else {
        ("<", "DESC")
    };
    let (source, key) = match mode {
        CommentList::Review => ("comments", "NULL::uuid"),
        _ => ("render_public_comments", "c.render_key"),
    };
    let query = format!(
        "SELECT {FIELDS},{key} AS render_key FROM {source} c JOIN posts p ON p.id=c.post_id
         LEFT JOIN users u ON u.id=c.user_id
         LEFT JOIN site_account a ON a.user_id=c.user_id AND c.site_role IS NOT NULL WHERE {filter}
         AND (${n}::timestamptz IS NULL OR (c.created_at,c.id) {op} (${n},${}::uuid))
         ORDER BY c.created_at {order},c.id {order} LIMIT ${}",
        n + 1,
        n + 2
    );
    let mut items: Vec<Comment> = query::all(db, &query, values).await?;
    let next_cursor = if items.len() > limit {
        items.truncate(limit);
        let last = items.last().ok_or(Error::NotFound)?;
        Some(pagination::encode(
            last.created_at,
            last.id,
            scope.to_owned(),
        )?)
    } else {
        None
    };
    if !items.is_empty() {
        let ids = items.iter().map(|c| c.id).collect::<Vec<_>>();
        let refs: Vec<CommentQuote> = query::all(db,
            "SELECT q.comment_id,t.id AS target_id,t.thread_id,
                    coalesce(CASE WHEN t.site_role IS NOT NULL THEN t.guest_name END,u.display_name,t.guest_name) AS author_name,left(t.body_md,100) AS excerpt
             FROM comment_quotes q
             LEFT JOIN render_public_comments t ON q.target_id=t.id
             LEFT JOIN users u ON u.id=t.user_id
             WHERE q.comment_id=ANY($1) ORDER BY q.position",
            vec![ids.into()],
        ).await?;
        for quote in refs {
            if let Some(c) = items.iter_mut().find(|c| c.id == quote.comment_id) {
                c.quotes.push(quote);
            }
        }
    }
    Ok(CommentPage { items, next_cursor })
}

/// Values are derived from the authenticated request, never from public DTO claims.
pub struct Byline {
    pub user_id: Option<Uuid>,
    pub site_role: Option<String>,
    pub name: String,
    pub email_hash: Vec<u8>,
    pub cravatar_hash: Vec<u8>,
    pub qq_number: Option<String>,
    pub github_id: Option<i64>,
    pub verified_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(FromQueryResult)]
struct Id {
    id: Uuid,
}

fn personal_website(input: Option<&str>) -> Result<Option<String>> {
    let Some(raw) = input.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let invalid =
        || Error::Validation("个人网站须为不含账号密码的完整 HTTP(S) 地址，最多 2048 字节".into());
    crate::public_url::parse(raw).map(Some).ok_or_else(invalid)
}

pub async fn create(
    txn: &DatabaseTransaction,
    slug: &str,
    author: Byline,
    ip_hash: Vec<u8>,
    input: WriteComment,
) -> Result<Option<PublishedComment>> {
    let body = input.body_md.trim();
    if body.is_empty()
        || input.body_md.chars().count() > 4000
        || author.name.trim().is_empty()
        || (author.site_role.is_none() && author.name.chars().count() > 80)
    {
        return Err(Error::Validation(
            "评论正文限 1–4000 字，昵称限 1–80 字".into(),
        ));
    }
    let website = if author.site_role.is_none() {
        personal_website(input.personal_website_url.as_deref())?
    } else {
        None
    };
    let post = query::one::<Id, _>(
        txn,
        "SELECT live.id FROM posts live JOIN render_public_posts public ON public.id=live.id
         WHERE public.slug=$1 AND live.status='published' AND live.deleted_at IS NULL FOR SHARE OF live",
        vec![slug.to_owned().into()],
    )
    .await?
    .ok_or(Error::NotFound)?;
    let mut quotes = input.quote_ids;
    if let Some(old) = input.parent_id {
        quotes.insert(0, old);
    }
    let mut unique = std::collections::HashSet::new();
    quotes.retain(|id| unique.insert(*id));
    if quotes.len() > 50 {
        return Err(Error::Validation("最多引用 50 条评论".into()));
    }
    #[derive(FromQueryResult)]
    struct Target {
        id: Uuid,
        thread_id: Uuid,
    }
    let targets: Vec<Target> = if quotes.is_empty() {
        Vec::new()
    } else {
        query::all(
            txn,
            "SELECT c.id,c.thread_id FROM comments c JOIN render_public_comments v ON v.id=c.id
             WHERE c.post_id=$1 AND c.status='approved' AND c.id=ANY($2) ORDER BY c.id FOR SHARE OF c",
            vec![post.id.into(), quotes.clone().into()],
        )
        .await?
    };
    if targets.len() != quotes.len() {
        return Err(Error::Validation("引用的评论已不可见，请移除后重试".into()));
    }
    let id = Uuid::now_v7();
    let thread = input
        .thread_id
        .or_else(|| {
            quotes
                .first()
                .and_then(|q| targets.iter().find(|t| t.id == *q).map(|t| t.thread_id))
        })
        .unwrap_or(id);
    if thread != id && !targets.iter().any(|t| t.thread_id == thread) {
        let member = query::one::<Id, _>(
            txn,
            "SELECT c.id FROM comments c JOIN render_public_comments v ON v.id=c.id
             WHERE c.post_id=$1 AND c.thread_id=$2 AND c.status='approved' LIMIT 1 FOR SHARE OF c",
            vec![post.id.into(), thread.into()],
        )
        .await?;
        if member.is_none() {
            return Err(Error::Validation("讨论串已不可用".into()));
        }
    }
    let decision =
        crate::moderation::decide(txn, &author, body, quotes.len(), website.is_some()).await?;
    query::exec(
        txn,
        "INSERT INTO comments(id,post_id,thread_id,user_id,guest_name,guest_email_hash,
                 qq_number,github_id,email_verified_at,body_md,body_format,ip_hash,site_role,cravatar_hash,submission_reason,policy_version,personal_website_url)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,'markdown_v1',$11,$12,$13,$14,$15,$16)",
        vec![
            id.into(),
            post.id.into(),
            thread.into(),
            author.user_id.into(),
            author.name.trim().to_owned().into(),
            author.email_hash.into(),
            author.qq_number.into(),
            author.github_id.into(),
            author.verified_at.into(),
            body.to_owned().into(),
            ip_hash.into(),
            author.site_role.into(),
            author.cravatar_hash.into(),
            decision.reason.into(),
            decision.version.into(),
            website.into(),
        ],
    )
    .await?;
    if !quotes.is_empty() {
        query::exec(
            txn,
            "INSERT INTO comment_quotes(comment_id,target_id,position)
             SELECT $1,t.id,t.ord-1 FROM unnest($2::uuid[]) WITH ORDINALITY AS t(id,ord)",
            vec![id.into(), quotes.into()],
        )
        .await?;
    }
    if decision.publish {
        // Reuse the moderation transition so avatar and cache jobs commit with the comment.
        query::exec(
            txn,
            "UPDATE comments SET status='approved' WHERE id=$1",
            vec![id.into()],
        )
        .await?;
        return Ok(Some(PublishedComment {
            id,
            thread_id: thread,
        }));
    }
    Ok(None)
}

pub async fn moderate(
    db: &DatabaseConnection,
    actor: Actor,
    id: Uuid,
    input: ModerateComment,
) -> Result<()> {
    if !["pending", "approved", "spam"].contains(&input.status.as_str()) {
        return Err(Error::Validation("评论状态无效".into()));
    }
    let n = query::exec(
        db,
        "UPDATE comments c SET status=$1 FROM posts p WHERE c.id=$2
         AND p.id=c.post_id AND p.deleted_at IS NULL AND ($3 OR p.author_id=$4)
         AND ($5::text IS NULL OR c.status=$5)",
        vec![
            input.status.into(),
            id.into(),
            actor.admin.into(),
            actor.id.into(),
            input.expected_status.clone().into(),
        ],
    )
    .await?;
    if n == 0 {
        if input.expected_status.is_some() && query::one::<Id, _>(db,
            "SELECT c.id FROM comments c JOIN posts p ON p.id=c.post_id WHERE c.id=$1 AND p.deleted_at IS NULL AND ($2 OR p.author_id=$3)",
            vec![id.into(),actor.admin.into(),actor.id.into()]).await?.is_some() {
            return Err(Error::Conflict);
        }
        return Err(Error::NotFound);
    }
    Ok(())
}

/// Permanently removes a comment that is already marked as spam.
///
/// Deleting is limited to the spam tab on purpose: the other tabs keep the
/// reversible status transitions, so a mis-click cannot erase a legitimate
/// discussion. Quote rows and rendered artifacts are removed by their foreign
/// keys and the render trigger, so no derived data outlives the row.
pub async fn delete(db: &DatabaseConnection, actor: Actor, id: Uuid) -> Result<()> {
    let txn = db.begin().await?;
    // Legacy replies still reference their parent through `parent_id`, and that
    // column cascades. Detach them first so removing one spam comment never
    // takes an unrelated discussion with it.
    let removed = query::exec(
        &txn,
        "WITH detached AS (UPDATE comments SET parent_id=NULL WHERE parent_id=$1)
         DELETE FROM comments c USING posts p WHERE c.id=$1 AND p.id=c.post_id
         AND p.deleted_at IS NULL AND ($2 OR p.author_id=$3) AND c.status='spam'",
        vec![id.into(), actor.admin.into(), actor.id.into()],
    )
    .await?;
    if removed == 0 {
        txn.rollback().await?;
        let visible = query::one::<Id, _>(
            db,
            "SELECT c.id FROM comments c JOIN posts p ON p.id=c.post_id
             WHERE c.id=$1 AND p.deleted_at IS NULL AND ($2 OR p.author_id=$3)",
            vec![id.into(), actor.admin.into(), actor.id.into()],
        )
        .await?
        .is_some();
        return Err(if visible {
            Error::Conflict
        } else {
            Error::NotFound
        });
    }
    txn.commit().await?;
    Ok(())
}
