//! Only the current public snapshot can disclose a generated representation.
use std::collections::BTreeMap;

use sea_orm::{DatabaseConnection, FromQueryResult};
use serde_json::Value;
use uuid::Uuid;

use crate::{Result, query};

#[derive(FromQueryResult)]
struct Artifact {
    render_key: Uuid,
    manifest: Value,
}

pub async fn artifacts(db: &DatabaseConnection, keys: &[Uuid]) -> Result<BTreeMap<Uuid, Value>> {
    if keys.is_empty() {
        return Ok(BTreeMap::new());
    }
    let rows: Vec<Artifact> = query::all(
        db,
        "SELECT a.render_key,a.manifest FROM render_artifacts a WHERE a.render_key=ANY($1)
         AND (EXISTS(SELECT FROM render_public_posts p WHERE p.render_key=a.render_key)
           OR EXISTS(SELECT FROM render_public_pages p WHERE p.render_key=a.render_key)
           OR EXISTS(SELECT FROM render_public_comments c WHERE c.render_key=a.render_key))",
        vec![keys.to_vec().into()],
    )
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.render_key, row.manifest))
        .collect())
}
