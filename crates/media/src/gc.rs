use crate::{
    Error, Result,
    dto::{Rendition, UploadManifest},
    manifests::Ticket,
    query,
    storage::{self, Storage},
};
use aws_sdk_s3::types::{Delete, ObjectIdentifier};
use sea_orm::{DatabaseConnection, FromQueryResult, TransactionTrait};
use serde::Serialize;
use sloray_config::Config;
use std::collections::HashSet;
use utoipa::ToSchema;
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

/// 公开桶中超过宽限期、且不被任何媒体记录或上传许可引用的对象。
const CLEANUP_GRACE_HOURS: i64 = 24;

/// 清理结果同时用于预览和实际删除；预览时 `removed` 是待删除数量。
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct BucketCleanup {
    /// 本次列举的对象总数。
    pub scanned: u64,
    /// 仍被媒体记录引用，或尚未超过宽限期的对象。
    pub retained: u64,
    /// 预览时为待删除数量，执行时为已删除数量。
    pub removed: u64,
}

/// 删除公开桶内与现有图片记录不匹配的对象。
///
/// 只处理超过宽限期的对象：签名上传、派生图写入和登记事务都可能先落对象、
/// 后提交数据库，立即扫描会把正在生效的图片当成孤儿。宽限期与旧原图回收一致。
pub async fn cleanup_public_bucket(
    db: &DatabaseConnection,
    config: &Config,
    apply: bool,
) -> Result<BucketCleanup> {
    let storage = Storage::new(config)?;
    let expected = expected_keys(db, &storage).await?;
    let cutoff = chrono::Utc::now().timestamp() - CLEANUP_GRACE_HOURS * 3600;
    let mut report = BucketCleanup::default();
    let mut continuation = None;
    loop {
        let mut request = storage
            .client
            .list_objects_v2()
            .bucket(&storage.public_bucket);
        if let Some(token) = continuation.as_deref() {
            request = request.continuation_token(token);
        }
        let page = request.send().await.map_err(anyhow::Error::new)?;
        let mut batch = Vec::new();
        for object in page.contents() {
            let Some(key) = object.key() else { continue };
            report.scanned += 1;
            if expected.contains(key)
                || object
                    .last_modified()
                    .is_none_or(|modified| modified.secs() > cutoff)
            {
                report.retained += 1;
                continue;
            }
            if apply {
                batch.push(key.to_owned());
            } else {
                report.removed += 1;
            }
        }
        if apply && !batch.is_empty() {
            delete_batch(&storage, &batch).await?;
            queue_purge(db, config, &batch).await?;
            report.removed += batch.len() as u64;
        }
        if !page.is_truncated().unwrap_or(false) {
            break;
        }
        continuation = page.next_continuation_token().map(str::to_owned);
        if continuation.is_none() {
            return Err(Error::Validation("对象列举缺少继续游标".into()));
        }
    }
    Ok(report)
}

/// 数据库是媒体清单的权威源；对象键由记录中的档位清单或旧版本宽度派生。
async fn expected_keys(db: &DatabaseConnection, storage: &Storage) -> Result<HashSet<String>> {
    #[derive(FromQueryResult)]
    struct MediaKeys {
        id: Uuid,
        width: Option<i32>,
        renditions: Option<serde_json::Value>,
    }
    let mut keys = HashSet::new();
    let rows: Vec<MediaKeys> = query::all(
        db,
        "SELECT id,width,renditions FROM media WHERE deleted_at IS NULL",
        vec![],
    )
    .await?;
    for row in rows {
        if let Some(renditions) = row.renditions {
            let parts: Vec<Rendition> =
                serde_json::from_value(renditions).map_err(anyhow::Error::new)?;
            for part in parts {
                keys.insert(storage::rendition_key(row.id, &part.name));
            }
        } else if let Some(width) = row.width {
            for width in storage::variant_widths(width) {
                keys.insert(storage::variant_key(row.id, width));
            }
        }
    }
    #[derive(FromQueryResult)]
    struct ManifestKeys {
        media_id: Uuid,
        manifest: serde_json::Value,
    }
    // 尚在宽限期内、可能继续完成的上传许可保护其成品；过期更久的由 media-gc 回收清单。
    let manifests: Vec<ManifestKeys> = query::all(
        db,
        "SELECT media_id,manifest FROM media_upload_manifests
         WHERE bucket=$1 AND completed_at IS NULL AND cancelled_at IS NULL
           AND expires_at > now()-$2::bigint*interval '1 hour'",
        vec![
            storage.public_bucket.clone().into(),
            CLEANUP_GRACE_HOURS.into(),
        ],
    )
    .await?;
    for row in manifests {
        let manifest: UploadManifest =
            serde_json::from_value(row.manifest).map_err(anyhow::Error::new)?;
        for part in manifest.renditions {
            keys.insert(storage::rendition_key(row.media_id, &part.name));
        }
    }
    Ok(keys)
}

async fn delete_batch(storage: &Storage, keys: &[String]) -> Result<()> {
    let objects = keys
        .iter()
        .map(|key| {
            ObjectIdentifier::builder()
                .key(key)
                .build()
                .map_err(anyhow::Error::new)
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let delete = Delete::builder()
        .set_objects(Some(objects))
        .build()
        .map_err(anyhow::Error::new)?;
    let result = storage
        .client
        .delete_objects()
        .bucket(&storage.public_bucket)
        .delete(delete)
        .send()
        .await
        .map_err(anyhow::Error::new)?;
    if !result.errors().is_empty() {
        return Err(Error::Internal(anyhow::anyhow!(
            "存储桶有 {} 个对象删除失败",
            result.errors().len()
        )));
    }
    Ok(())
}

/// 孤儿对象可能仍被 CDN 缓存；删除成功后按既有 outbox 通道投递清理。
async fn queue_purge(db: &DatabaseConnection, config: &Config, keys: &[String]) -> Result<()> {
    for chunk in keys.chunks(100) {
        let urls: Vec<_> = chunk
            .iter()
            .filter_map(|key| storage::url(config, key))
            .collect();
        if urls.is_empty() {
            continue;
        }
        query::exec(
            db,
            "INSERT INTO outbox(id,topic,payload) VALUES($1,'cdn.purge',$2)",
            vec![
                Uuid::now_v7().into(),
                serde_json::json!({ "urls": urls }).into(),
            ],
        )
        .await?;
    }
    Ok(())
}
