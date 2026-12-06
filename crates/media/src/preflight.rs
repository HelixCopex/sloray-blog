//! Read-only checks on the database that will be used after the upgrade.
use crate::{Error, Result, query};
use sea_orm::{AccessMode, DatabaseConnection, FromQueryResult, IsolationLevel, TransactionTrait};

#[derive(FromQueryResult)]
struct Inventory {
    fresh: bool,
}

#[derive(FromQueryResult)]
struct Dependencies {
    permits: i64,
    unfinished_images: i64,
    generation_jobs: i64,
    deletion_jobs: i64,
}

pub async fn check(db: &DatabaseConnection) -> Result<()> {
    let txn = db
        .begin_with_config(
            Some(IsolationLevel::RepeatableRead),
            Some(AccessMode::ReadOnly),
        )
        .await?;
    let state: Inventory = query::one(
        &txn,
        "SELECT to_regclass('media') IS NULL AND to_regclass('media_uploads') IS NULL
            AND to_regclass('outbox') IS NULL AS fresh",
        vec![],
    )
    .await?
    .ok_or(Error::NotFound)?;
    if !state.fresh {
        // A partially migrated schema fails the query. Finish the documented
        // upgrade on the previous release before installing this version.
        let deps: Dependencies = query::one(&txn,
            "SELECT (SELECT count(*) FROM media_uploads WHERE completed_at IS NULL AND expires_at>now()) AS permits,
                (SELECT count(*) FROM media WHERE deleted_at IS NULL AND renditions IS NULL
                    AND (NOT verified OR variants_generated_at IS NULL OR coalesce(width,0)<=0 OR coalesce(height,0)<=0)) AS unfinished_images,
                count(*) FILTER (WHERE topic='media.generate') AS generation_jobs,
                count(*) FILTER (WHERE topic='media.delete' AND NOT (payload ? 'rendition_keys')
                    AND (payload->>'public_v1') IS DISTINCT FROM 'true') AS deletion_jobs
             FROM outbox WHERE processed_at IS NULL", vec![])
            .await?.ok_or(Error::NotFound)?;
        if deps.permits + deps.unfinished_images + deps.generation_jobs + deps.deletion_jobs > 0 {
            return Err(Error::Validation(format!(
                "请在旧版完成媒体迁移：有效原图许可 {}，未就绪旧媒体 {}，待派生任务 {}，待删除原图任务 {}",
                deps.permits, deps.unfinished_images, deps.generation_jobs, deps.deletion_jobs
            )));
        }
    }
    txn.commit().await?;
    Ok(())
}
