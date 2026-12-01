//! 公开文章的标签共现。一次读取确保节点计数和边来自同一快照。
use crate::{Result, query};
use sea_orm::{DatabaseConnection, FromQueryResult};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, ToSchema)]
pub struct TagNode {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub post_count: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TagEdge {
    pub source: Uuid,
    pub target: Uuid,
    pub shared_posts: i64,
    pub affinity: f64,
}

#[derive(Debug, Default, Serialize, ToSchema)]
pub struct TagNetwork {
    pub nodes: Vec<TagNode>,
    pub edges: Vec<TagEdge>,
    pub total_tags: i64,
}

#[derive(FromQueryResult)]
struct NetworkRow {
    id: Uuid,
    slug: String,
    name: String,
    post_count: i64,
    total_tags: i64,
    target: Option<Uuid>,
    shared_posts: Option<i64>,
    affinity: Option<f64>,
}

pub async fn network(db: &DatabaseConnection) -> Result<TagNetwork> {
    let rows = query::all::<NetworkRow, _>(db, include_str!("tag_network.sql"), vec![]).await?;
    let mut network = TagNetwork::default();
    for row in rows {
        network.total_tags = row.total_tags;
        if network.nodes.last().is_none_or(|node| node.id != row.id) {
            network.nodes.push(TagNode {
                id: row.id,
                slug: row.slug,
                name: row.name,
                post_count: row.post_count,
            });
        }
        if let (Some(target), Some(shared_posts), Some(affinity)) =
            (row.target, row.shared_posts, row.affinity)
        {
            network.edges.push(TagEdge {
                source: row.id,
                target,
                shared_posts,
                affinity,
            });
        }
    }
    Ok(network)
}
