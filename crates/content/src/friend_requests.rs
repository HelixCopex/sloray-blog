//! 访客申请由管理员决定。收录条目与审核结果在同一事务内提交。
use crate::{
    Actor, Error, Result as ContentResult, page_dto::FriendLink, pages, query,
    themes::administrator,
};
use chrono::{DateTime, Utc};
use sea_orm::{DatabaseConnection, FromJsonQueryResult, FromQueryResult, TransactionTrait};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum RequestStatus {
    #[default]
    Pending,
    Approved,
    Rejected,
}

impl RequestStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
        }
    }
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct ReviewGroup {
    pub index: usize,
    pub title: String,
}

#[derive(Debug, Deserialize, Serialize, FromJsonQueryResult)]
#[serde(transparent)]
pub struct ReviewGroups(Vec<ReviewGroup>);

impl ReviewGroups {
    pub fn items(&self) -> &[ReviewGroup] {
        &self.0
    }
}

#[derive(Debug, Serialize, ToSchema, FromQueryResult)]
pub struct FriendRequest {
    pub id: Uuid,
    pub name: String,
    pub url: String,
    pub description: String,
    pub avatar_url: Option<String>,
    pub created_at: DateTime<Utc>,
    pub page_id: Uuid,
    pub page_title: String,
    pub page_version: i32,
    #[schema(value_type = Vec<ReviewGroup>)]
    pub groups: ReviewGroups,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FriendRequestList {
    pub items: Vec<FriendRequest>,
    pub next_after: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(tag = "decision", rename_all = "lowercase", deny_unknown_fields)]
pub enum ReviewRequest {
    Approve {
        page_version: i32,
        block_index: usize,
    },
    Reject,
}

pub async fn submit(
    db: &DatabaseConnection,
    slug: &str,
    mut link: FriendLink,
) -> ContentResult<()> {
    link.normalize()?;
    // The share lock orders submissions with page edits and withdrawals.
    let sql = "WITH accepting AS (
        SELECT p.id,v.design FROM pages p JOIN render_public_pages v ON v.id=p.id
        WHERE v.slug=$1 AND p.deleted_at IS NULL AND p.status='published'
        AND v.design->'blocks' @> '[{\"kind\":\"applications\"}]' FOR SHARE OF p
    ), inserted AS (
        INSERT INTO friend_requests(id,page_id,name,url,description,avatar_url)
        SELECT $2,id,$3,$4,$5,$6 FROM accepting WHERE NOT EXISTS (
            SELECT FROM jsonb_array_elements(design->'blocks') b,
            jsonb_array_elements(b->'items') item WHERE b->>'kind'='links' AND item->>'url'=$4
        ) ON CONFLICT DO NOTHING RETURNING id
    ) SELECT EXISTS(SELECT FROM inserted) AS saved FROM accepting";
    #[derive(FromQueryResult)]
    struct Submission {
        saved: bool,
    }
    let result: Submission = query::one(
        db,
        sql,
        vec![
            slug.into(),
            Uuid::now_v7().into(),
            link.name.into(),
            link.url.into(),
            link.description.into(),
            link.avatar_url.into(),
        ],
    )
    .await?
    .ok_or(Error::NotFound)?;
    if !result.saved {
        return Err(Error::Conflict);
    }
    Ok(())
}

pub async fn list(
    db: &DatabaseConnection,
    actor: Actor,
    status: RequestStatus,
    after: Option<Uuid>,
) -> ContentResult<FriendRequestList> {
    administrator(actor)?;
    let mut items: Vec<FriendRequest> = query::all(db,
        "SELECT r.id,r.name,r.url,r.description,r.avatar_url,r.created_at,p.id AS page_id,
            p.title AS page_title,p.version AS page_version,
            COALESCE((SELECT jsonb_agg(jsonb_build_object('index',idx-1,'title',b->>'title') ORDER BY idx)
              FROM jsonb_array_elements(p.design->'blocks') WITH ORDINALITY AS blocks(b,idx)
              WHERE b->>'kind'='links' AND jsonb_array_length(b->'items')<100
              AND p.deleted_at IS NULL AND p.status='published'
              AND p.design->'blocks' @> '[{\"kind\":\"applications\"}]'), '[]') AS groups
         FROM friend_requests r JOIN pages p ON p.id=r.page_id
         WHERE r.status=$1 AND ($2::uuid IS NULL OR r.id<$2) ORDER BY r.id DESC LIMIT 31",
        vec![status.as_str().into(), after.into()]).await?;
    let next_after = if items.len() > 30 {
        items.truncate(30);
        items.last().map(|item| item.id)
    } else {
        None
    };
    Ok(FriendRequestList { items, next_after })
}

pub async fn review(
    db: &DatabaseConnection,
    actor: Actor,
    id: Uuid,
    decision: ReviewRequest,
) -> ContentResult<Option<(Uuid, i32)>> {
    administrator(actor)?;
    let txn = db.begin().await?;
    #[derive(FromQueryResult)]
    struct Submission {
        page_id: Uuid,
        status: String,
        name: String,
        url: String,
        description: String,
        avatar_url: Option<String>,
    }
    let request: Submission = query::one(&txn,
        "SELECT page_id,status,name,url,description,avatar_url FROM friend_requests WHERE id=$1 FOR UPDATE",
        vec![id.into()]).await?.ok_or(Error::NotFound)?;
    if request.status != "pending" {
        return Err(Error::Conflict);
    }
    let (status, page) = match decision {
        ReviewRequest::Approve {
            page_version,
            block_index,
        } => {
            let link = FriendLink {
                name: request.name,
                url: request.url,
                description: request.description,
                avatar_url: request.avatar_url,
            };
            pages::append_friend(&txn, request.page_id, page_version, block_index, link).await?;
            (
                RequestStatus::Approved,
                Some((request.page_id, page_version + 1)),
            )
        }
        ReviewRequest::Reject => (RequestStatus::Rejected, None),
    };
    query::exec(
        &txn,
        "UPDATE friend_requests SET status=$2, reviewed_by=$3, reviewed_at=now() WHERE id=$1",
        vec![id.into(), status.as_str().into(), actor.id.into()],
    )
    .await?;
    txn.commit().await?;
    Ok(page)
}
