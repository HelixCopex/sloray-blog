//! 首页访客留言：复用全站自动审核策略，审核状态与公开列表以 Postgres 为唯一权威源。
use crate::{Actor, Error, Result, comments::Byline, pagination, query, themes::administrator};
use chrono::{DateTime, Utc};
use sea_orm::{DatabaseConnection, DatabaseTransaction, FromQueryResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use utoipa::ToSchema;
use uuid::Uuid;

const MAX_BODY_CHARS: usize = 500;
const FIELDS: &str = "m.id,m.site_role,
    coalesce(CASE WHEN m.site_role IS NOT NULL THEN m.author_name END,u.display_name,m.author_name,'访客') AS author_name,
    m.email_verified_at IS NOT NULL AS email_verified,
    m.personal_website_url,m.body,m.status,m.created_at";

#[derive(Debug, Serialize, ToSchema, FromQueryResult)]
pub struct GuestbookMessage {
    pub id: Uuid,
    /// 提交时的本站账号角色；访客或 GitHub 读者为 null。
    pub site_role: Option<String>,
    pub author_name: String,
    /// 提交时邮箱已通过 GitHub 验证。
    pub email_verified: bool,
    /// 访客或读者选填的个人网站地址。
    pub personal_website_url: Option<String>,
    pub body: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GuestbookPage {
    pub items: Vec<GuestbookMessage>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Serialize, ToSchema, FromQueryResult)]
pub struct GuestbookReviewContext {
    #[serde(skip)]
    pub id: Uuid,
    pub submission_reason: Option<String>,
    pub policy_version: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GuestbookReviewPage {
    pub items: Vec<GuestbookMessage>,
    pub next_cursor: Option<String>,
    pub context: BTreeMap<String, GuestbookReviewContext>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PublishedGuestbookMessage {
    pub id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WriteGuestbookMessage {
    /// 访客必填昵称；已登录账号或 GitHub 读者使用对应名称。
    #[serde(default)]
    pub guest_name: String,
    pub body: String,
    pub guest_email: Option<String>,
    /// 选填的公开 HTTP(S) 个人网站；本站账号发言时忽略。
    pub personal_website_url: Option<String>,
    /// 与当前读者会话匹配的已验证 GitHub 邮箱。
    pub verified_email: Option<String>,
    pub captcha_token: Option<String>,
    /// 本站登录失效时拒绝回退为访客。
    #[serde(default)]
    pub as_site_account: bool,
    /// 蜜罐，正常访客必须留空。
    #[serde(default)]
    pub website: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ModerateGuestbookMessage {
    pub status: String,
    pub expected_status: Option<String>,
}

#[derive(FromQueryResult)]
struct Id {
    #[allow(dead_code)]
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

fn validate_message(body: &str, author: &Byline) -> Result<()> {
    if body.is_empty()
        || body.chars().count() > MAX_BODY_CHARS
        || author.name.trim().is_empty()
        || (author.site_role.is_none() && author.name.chars().count() > 80)
    {
        return Err(Error::Validation(
            "留言内容限 1–500 字，昵称限 1–80 字".into(),
        ));
    }
    Ok(())
}

pub async fn list(
    db: &DatabaseConnection,
    cursor: Option<&str>,
    limit: u32,
) -> Result<GuestbookPage> {
    page(db, "guestbook:public", cursor, limit, "approved").await
}

pub async fn queue(
    db: &DatabaseConnection,
    actor: Actor,
    status: &str,
    cursor: Option<&str>,
    limit: u32,
) -> Result<GuestbookReviewPage> {
    administrator(actor)?;
    if !["pending", "approved", "spam"].contains(&status) {
        return Err(Error::Validation("留言状态无效".into()));
    }
    let result = page(
        db,
        &format!("guestbook:queue:{}:{status}", actor.id),
        cursor,
        limit,
        status,
    )
    .await?;
    let mut context = BTreeMap::new();
    if !result.items.is_empty() {
        let ids: Vec<_> = result.items.iter().map(|item| item.id).collect();
        for detail in query::all::<GuestbookReviewContext, _>(
            db,
            "SELECT id,submission_reason,policy_version FROM guestbook_messages WHERE id=ANY($1)",
            vec![ids.into()],
        )
        .await?
        {
            context.insert(detail.id.to_string(), detail);
        }
    }
    Ok(GuestbookReviewPage {
        items: result.items,
        next_cursor: result.next_cursor,
        context,
    })
}

async fn page(
    db: &DatabaseConnection,
    scope: &str,
    cursor: Option<&str>,
    limit: u32,
    status: &str,
) -> Result<GuestbookPage> {
    let cursor = pagination::decode(cursor, scope)?;
    let limit = limit.clamp(1, 50) as usize;
    let mut items: Vec<GuestbookMessage> = query::all(
        db,
        &format!(
            "SELECT {FIELDS} FROM guestbook_messages m
             LEFT JOIN users u ON u.id=m.user_id
             WHERE m.status=$1
             AND ($2::timestamptz IS NULL OR (m.created_at,m.id) < ($2,$3::uuid))
             ORDER BY m.created_at DESC, m.id DESC LIMIT $4"
        ),
        vec![
            status.to_owned().into(),
            cursor.as_ref().map(|c| c.time).into(),
            cursor.as_ref().map(|c| c.id).into(),
            ((limit + 1) as i64).into(),
        ],
    )
    .await?;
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
    Ok(GuestbookPage { items, next_cursor })
}

pub async fn create(
    txn: &DatabaseTransaction,
    author: Byline,
    ip_hash: Vec<u8>,
    input: WriteGuestbookMessage,
) -> Result<Option<PublishedGuestbookMessage>> {
    let body = input.body.trim();
    validate_message(body, &author)?;
    let website = if author.site_role.is_none() {
        personal_website(input.personal_website_url.as_deref())?
    } else {
        None
    };
    let decision = crate::moderation::decide(txn, &author, body, 0, website.is_some()).await?;
    let status = if decision.publish {
        "approved"
    } else {
        "pending"
    };
    let id = Uuid::now_v7();
    query::exec(
        txn,
        "INSERT INTO guestbook_messages(
            id,user_id,site_role,author_name,email_hash,github_id,email_verified_at,
            personal_website_url,body,status,submission_reason,policy_version,ip_hash
         ) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
        vec![
            id.into(),
            author.user_id.into(),
            author.site_role.into(),
            author.name.trim().to_owned().into(),
            author.email_hash.into(),
            author.github_id.into(),
            author.verified_at.into(),
            website.into(),
            body.to_owned().into(),
            status.into(),
            decision.reason.into(),
            decision.version.into(),
            ip_hash.into(),
        ],
    )
    .await?;
    Ok(decision.publish.then_some(PublishedGuestbookMessage { id }))
}

pub async fn moderate(
    db: &DatabaseConnection,
    actor: Actor,
    id: Uuid,
    input: ModerateGuestbookMessage,
) -> Result<()> {
    administrator(actor)?;
    if !["pending", "approved", "spam"].contains(&input.status.as_str()) {
        return Err(Error::Validation("留言状态无效".into()));
    }
    let updated = query::exec(
        db,
        "UPDATE guestbook_messages SET status=$1
         WHERE id=$2 AND ($3::text IS NULL OR status=$3)",
        vec![
            input.status.into(),
            id.into(),
            input.expected_status.clone().into(),
        ],
    )
    .await?;
    if updated == 0 {
        if input.expected_status.is_some()
            && query::one::<Id, _>(
                db,
                "SELECT id FROM guestbook_messages WHERE id=$1",
                vec![id.into()],
            )
            .await?
            .is_some()
        {
            return Err(Error::Conflict);
        }
        return Err(Error::NotFound);
    }
    Ok(())
}

/// Permanently removes a guestbook message that is already marked as spam.
///
/// The spam tab is the only place the UI offers this, so an accidental click in
/// the pending or approved list still has a reversible action instead of a
/// destructive one.
pub async fn delete(db: &DatabaseConnection, actor: Actor, id: Uuid) -> Result<()> {
    administrator(actor)?;
    let n = query::exec(
        db,
        "DELETE FROM guestbook_messages WHERE id=$1 AND status='spam'",
        vec![id.into()],
    )
    .await?;
    if n == 0 {
        return Err(
            if query::one::<Id, _>(
                db,
                "SELECT id FROM guestbook_messages WHERE id=$1",
                vec![id.into()],
            )
            .await?
            .is_some()
            {
                Error::Conflict
            } else {
                Error::NotFound
            },
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guest(name: &str) -> Byline {
        Byline {
            user_id: None,
            site_role: None,
            name: name.into(),
            email_hash: vec![],
            cravatar_hash: vec![],
            qq_number: None,
            github_id: None,
            verified_at: None,
        }
    }

    #[test]
    fn validates_guestbook_body_author_and_website() {
        assert!(validate_message("你好，路过留个脚印。", &guest("访客")).is_ok());
        assert!(validate_message("", &guest("访客")).is_err());
        assert!(validate_message(&"字".repeat(MAX_BODY_CHARS), &guest("访客")).is_ok());
        assert!(validate_message(&"字".repeat(MAX_BODY_CHARS + 1), &guest("访客")).is_err());
        assert!(validate_message("你好", &guest("  ")).is_err());
        assert!(validate_message("你好", &guest(&"名".repeat(81))).is_err());
        assert_eq!(
            personal_website(Some("https://example.com/blog")).unwrap(),
            Some("https://example.com/blog".into())
        );
        assert_eq!(personal_website(Some("   ")).unwrap(), None);
        assert!(personal_website(Some("javascript:alert(1)")).is_err());
    }
}
