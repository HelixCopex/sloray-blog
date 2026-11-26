use crate::{
    Error, Result,
    manifests::Ticket,
    query,
    storage::{self, Storage},
};
use sea_orm::{DatabaseConnection, FromQueryResult, TransactionTrait};
use sloray_config::Config;
use uuid::Uuid;

/// 默认为 dry-run。成品以数据库上传清单为准，旧原图按历史规则扫描。
pub async fn collect(db: &DatabaseConnection, config: &Config, apply: bool) -> Result<Vec<String>> {
    let storage = Storage::new(config)?;
    let mut candidates = collect_manifests(db, config, &storage, apply).await?;
    if let Some(bucket) = storage.legacy_bucket() {
        candidates.extend(collect_legacy(db, &storage, bucket, apply).await?);
    }
    Ok(candidates)
}

async fn collect_manifests(
    db: &DatabaseConnection,
    config: &Config,
    storage: &Storage,
    apply: bool,
) -> Result<Vec<String>> {
    let expired = "bucket=$1 AND completed_at IS NULL AND expires_at<now()-interval '24 hours'";
    let args = || vec![storage.public_bucket.clone().into()];
    if !apply {
        let tickets: Vec<Ticket> = query::all(
            db,
            &format!("SELECT * FROM media_upload_manifests WHERE {expired} ORDER BY expires_at,id"),
            args(),
        )
        .await?;
        return tickets.iter().try_fold(Vec::new(), |mut keys, ticket| {
            keys.extend(manifest_keys(ticket)?);
            Ok(keys)
        });
    }
    let mut candidates = Vec::new();
    loop {
        let txn = db.begin().await?;
        let ticket: Option<Ticket> = query::one(&txn,
            &format!("SELECT * FROM media_upload_manifests WHERE {expired} ORDER BY expires_at,id LIMIT 1 FOR UPDATE SKIP LOCKED"), args()).await?;
        let Some(ticket) = ticket else {
            break;
        };
        let keys = manifest_keys(&ticket)?;
        for key in &keys {
            storage.remove_variant(key).await?;
        }
        let urls: Vec<_> = keys
            .iter()
            .filter_map(|key| storage::url(config, key))
            .collect();
        query::exec(
            &txn,
            "INSERT INTO outbox(id,topic,payload) VALUES($1,'cdn.purge',$2)",
            vec![
                Uuid::now_v7().into(),
                serde_json::json!({ "urls": urls }).into(),
            ],
        )
        .await?;
        query::exec(
            &txn,
            "DELETE FROM media_upload_manifests WHERE id=$1",
            vec![ticket.id.into()],
        )
        .await?;
        txn.commit().await?;
        candidates.extend(keys);
    }
    Ok(candidates)
}

fn manifest_keys(ticket: &Ticket) -> Result<Vec<String>> {
    Ok(ticket
        .input()?
        .renditions
        .iter()
        .map(|part| storage::rendition_key(ticket.media_id, &part.name))
        .collect())
}

async fn collect_legacy(
    db: &DatabaseConnection,
    storage: &Storage,
    bucket: &str,
    apply: bool,
) -> Result<Vec<String>> {
    let mut continuation = None;
    let mut candidates = vec![];
    loop {
        let result = storage
            .client
            .list_objects_v2()
            .bucket(bucket)
            .prefix("private/")
            .set_continuation_token(continuation)
            .send()
            .await
            .map_err(anyhow::Error::new)?;
        for object in result.contents() {
            let Some(key) = object.key() else { continue };
            let Some(modified) = object.last_modified() else {
                continue;
            };
            if modified.secs() > chrono::Utc::now().timestamp() - 86400 {
                continue;
            }
            #[derive(FromQueryResult)]
            struct Exists {
                present: bool,
            }
            let exists:Exists=query::one(db,"SELECT EXISTS(SELECT 1 FROM media WHERE object_key=$1 UNION ALL SELECT 1 FROM media_uploads WHERE object_key=$1 AND expires_at>now()) AS present",vec![key.to_owned().into()]).await?.ok_or(Error::NotFound)?;
            if !exists.present {
                if apply {
                    storage.remove_from(bucket, key).await?;
                }
                candidates.push(key.to_owned());
            }
        }
        if !result.is_truncated().unwrap_or(false) {
            break;
        }
        continuation = result.next_continuation_token().map(str::to_owned);
        if continuation.is_none() {
            return Err(Error::Validation("对象列举缺少继续游标".into()));
        }
    }
    if apply {
        query::exec(db,"DELETE FROM media_uploads WHERE completed_at IS NULL AND expires_at<now()-interval '24 hours'",vec![]).await?;
    }
    Ok(candidates)
}
