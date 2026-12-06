//! Persistent tasks, bounded worker leases and the operator-controlled cutover.
use std::time::Duration;

use sea_orm::{DatabaseConnection, FromQueryResult, TransactionTrait};
use serde_json::Value;
use uuid::Uuid;

use crate::{Error, Result, query};

#[derive(FromQueryResult)]
pub struct Job {
    pub kind: String,
    pub document_id: Uuid,
    pub source_version: i32,
    pub renderer_version: String,
    pub generation: Uuid,
    pub lease_token: Uuid,
    pub source: Value,
    pub previous: Option<Value>,
}

pub struct Artifact {
    pub manifest: Value,
    pub media_ids: Vec<Uuid>,
}

#[derive(FromQueryResult, Debug)]
pub struct Status {
    pub active_version: Option<String>,
    pub candidate_version: Option<String>,
    pub previous_version: Option<String>,
    pub remaining: i64,
    pub retrying: i64,
    pub ready: i64,
}

#[derive(FromQueryResult)]
struct Count {
    n: i32,
}
#[derive(FromQueryResult)]
struct Answer {
    yes: bool,
}

pub async fn prepare(db: &DatabaseConnection, version: &str) -> Result<i64> {
    query::exec(db, "SELECT render_prepare($1)", vec![version.into()]).await?;
    backfill(db, version).await
}

async fn backfill(db: &DatabaseConnection, version: &str) -> Result<i64> {
    let mut total = 0;
    loop {
        let added = query::one::<Count, _>(
            db,
            "SELECT render_backfill($1,100) AS n",
            vec![version.into()],
        )
        .await?
        .ok_or(Error::NotFound)?
        .n;
        total += i64::from(added);
        if added == 0 {
            return Ok(total);
        }
    }
}

/// Resume first-install rendering if no renderer has ever been active. Do not
/// replace a candidate chosen by the release operator or reverse a disable.
pub async fn prepare_first(db: &DatabaseConnection, version: &str) -> Result<bool> {
    let tx = db.begin().await?;
    let first = query::one::<Answer, _>(
        &tx,
        "SELECT true AS yes FROM render_control WHERE singleton AND active_version IS NULL
            AND previous_version IS NULL AND (candidate_version IS NULL OR candidate_version=$1)
            FOR UPDATE",
        vec![version.into()],
    )
    .await?
    .is_some();
    if first {
        query::exec(&tx, "SELECT render_prepare($1)", vec![version.into()]).await?;
    }
    tx.commit().await?;
    if first {
        backfill(db, version).await?;
    }
    Ok(first)
}

/// Returns true when first-install work is complete or has been superseded.
pub async fn activate_first(db: &DatabaseConnection, version: &str) -> Result<bool> {
    let tx = db.begin().await?;
    let first = query::one::<Answer, _>(
        &tx,
        "SELECT true AS yes FROM render_control WHERE singleton AND active_version IS NULL
            AND previous_version IS NULL AND candidate_version=$1 FOR UPDATE",
        vec![version.into()],
    )
    .await?
    .is_some();
    let done = !first
        || query::one::<Answer, _>(
            &tx,
            "SELECT render_activate($1) AS yes",
            vec![version.into()],
        )
        .await?
        .ok_or(Error::NotFound)?
        .yes;
    tx.commit().await?;
    Ok(done)
}

pub async fn status(db: &DatabaseConnection, version: &str) -> Result<Status> {
    query::one(db, "SELECT active_version,candidate_version,previous_version,
        (SELECT count(*) FROM render_jobs WHERE renderer_version=$1) AS remaining,
        (SELECT count(*) FROM render_jobs WHERE renderer_version=$1 AND last_error IS NOT NULL) AS retrying,
        (SELECT count(*) FROM render_heads WHERE renderer_version=$1) AS ready FROM render_control WHERE singleton",
        vec![version.into()]).await?.ok_or(Error::NotFound)
}

pub async fn activate(db: &DatabaseConnection, version: &str) -> Result<bool> {
    Ok(query::one::<Answer, _>(
        db,
        "SELECT render_activate($1) AS yes",
        vec![version.into()],
    )
    .await?
    .ok_or(Error::NotFound)?
    .yes)
}

/// Confirm the selected renderer has an artifact for every required document.
/// Unlike activating an already-active version, this always checks coverage.
pub async fn active_coverage(db: &DatabaseConnection, version: &str) -> Result<bool> {
    Ok(query::one::<Answer, _>(
        db,
        "SELECT COALESCE(active_version=$1, false) AND render_covered($1) AS yes FROM render_control WHERE singleton",
        vec![version.into()],
    )
    .await?
    .ok_or(Error::NotFound)?
    .yes)
}

pub async fn disable(db: &DatabaseConnection) -> Result<()> {
    if !installed(db).await? {
        return Ok(());
    }
    query::exec(db, "SELECT render_disable()", vec![]).await?;
    Ok(())
}

async fn installed(db: &DatabaseConnection) -> Result<bool> {
    Ok(query::one::<Answer, _>(
        db,
        "SELECT to_regclass('render_control') IS NOT NULL AS yes",
        vec![],
    )
    .await?
    .ok_or(Error::NotFound)?
    .yes)
}

pub async fn compatible_reader(db: &DatabaseConnection, format: i32) -> Result<bool> {
    if !installed(db).await? {
        return Ok(true);
    }
    Ok(query::one::<Answer,_>(db,"SELECT c.active_version IS NULL OR
        ($1::int > 0 AND NOT EXISTS (
            SELECT FROM render_heads h JOIN render_artifacts a ON a.render_key=h.render_key
            WHERE h.renderer_version=c.active_version AND a.manifest->'format' IS DISTINCT FROM to_jsonb($1::int)
        )) AS yes FROM render_control c",vec![format.into()]).await?.ok_or(Error::NotFound)?.yes)
}

pub async fn retained(db: &DatabaseConnection) -> Result<Vec<String>> {
    #[derive(FromQueryResult)]
    struct Version {
        version: String,
    }
    if !installed(db).await? {
        return Ok(vec![]);
    }
    Ok(query::all::<Version,_>(db,"SELECT DISTINCT version FROM render_control,
        unnest(ARRAY[active_version,candidate_version,previous_version]) version WHERE version IS NOT NULL",vec![])
        .await?.into_iter().map(|row| row.version).collect())
}

/// A NOTIFY only wakes a worker. Completion is conditional on both the input
/// generation and the lease, so superseded jobs cannot replace a newer result.
pub async fn claim(
    db: &DatabaseConnection,
    versions: &[String],
    preferred: Option<&str>,
) -> Result<Option<Job>> {
    #[derive(FromQueryResult)]
    struct Leased {
        kind: String,
        document_id: Uuid,
        renderer_version: String,
    }

    let txn = db.begin().await?;
    let leased = query::one::<Leased,_>(&txn, "WITH next AS (
        SELECT j.kind,j.document_id,j.renderer_version FROM render_jobs j CROSS JOIN render_control c
        WHERE j.renderer_version = ANY($1) AND j.renderer_version IN (c.active_version,c.candidate_version,c.previous_version)
          AND available_at<=now() AND (lease_until IS NULL OR lease_until<=now())
        ORDER BY (j.renderer_version IS NOT DISTINCT FROM $2::text) DESC, j.available_at, j.document_id, j.renderer_version
        FOR UPDATE OF j SKIP LOCKED LIMIT 1
    ) UPDATE render_jobs j SET lease_token=gen_random_uuid(),lease_until=now()+interval '120 seconds',attempts=attempts+1
        FROM next n WHERE (j.kind,j.document_id,j.renderer_version)=(n.kind,n.document_id,n.renderer_version)
        RETURNING j.kind,j.document_id,j.renderer_version",
        vec![versions.to_vec().into(),preferred.into()]).await?;
    // A writer can commit between the first statement's snapshot and its row
    // lock. A fresh READ COMMITTED snapshot pairs that leased generation with
    // its committed source. The row lock fences the next writer until commit.
    let job = match leased {
        Some(lease) => query::one(&txn, "SELECT l.kind,l.document_id,l.source_version,l.renderer_version,l.generation,l.lease_token,
            render_source(l.kind,l.document_id) AS source,a.manifest AS previous
            FROM render_jobs l LEFT JOIN render_heads h ON (h.kind,h.document_id,h.renderer_version)=(l.kind,l.document_id,l.renderer_version)
            LEFT JOIN render_artifacts a ON a.render_key=h.render_key
            WHERE l.kind=$1 AND l.document_id=$2 AND l.renderer_version=$3",
            vec![lease.kind.into(),lease.document_id.into(),lease.renderer_version.into()]).await?,
        None => None,
    };
    txn.commit().await?;
    Ok(job)
}

pub async fn finish(db: &DatabaseConnection, job: &Job, artifact: Artifact) -> Result<bool> {
    Ok(query::one::<Answer, _>(
        db,
        "SELECT render_publish($1,$2,$3,$4,$5,$6,$7) AS yes",
        vec![
            job.kind.as_str().into(),
            job.document_id.into(),
            job.generation.into(),
            job.lease_token.into(),
            job.renderer_version.as_str().into(),
            artifact.manifest.into(),
            artifact.media_ids.into(),
        ],
    )
    .await?
    .ok_or(Error::NotFound)?
    .yes)
}

pub async fn failed(db: &DatabaseConnection, job: &Job) -> Result<()> {
    query::exec(db, "UPDATE render_jobs SET lease_until=NULL,lease_token=NULL,
        available_at=now()+interval '1 second' * least(300, 1 << least(attempts,9)),
        last_error='render_failed'
        WHERE kind=$1 AND document_id=$2 AND generation=$3 AND lease_token=$4 AND renderer_version=$5",
        vec![job.kind.as_str().into(),job.document_id.into(),job.generation.into(),job.lease_token.into(),job.renderer_version.as_str().into()]).await?;
    Ok(())
}

pub async fn wait_for(
    db: &DatabaseConnection,
    kind: &str,
    id: Uuid,
    source_version: Option<i32>,
    timeout: Duration,
) -> Result<bool> {
    let result = tokio::time::timeout(timeout, async {
        loop {
            let pending = query::one::<Answer,_>(db,"SELECT EXISTS(
                SELECT 1 FROM render_jobs j JOIN render_control c ON c.active_version=j.renderer_version
                WHERE j.kind=$1 AND j.document_id=$2 AND ($3::int IS NULL OR j.source_version>=$3)
            ) AS yes", vec![kind.into(),id.into(),source_version.into()]).await?.ok_or(Error::NotFound)?.yes;
            if !pending { return Ok(true); }
            tokio::time::sleep(Duration::from_millis(35)).await;
        }
    }).await;
    result.unwrap_or(Ok(false))
}
