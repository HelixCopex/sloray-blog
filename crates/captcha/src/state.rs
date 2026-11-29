//! Short-lived adaptive cost and device quotas shared by API replicas.
use crate::{DbErr, sql};
use sea_orm::{ConnectionTrait, DatabaseConnection, DatabaseTransaction};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub(super) async fn cost(
    db: &DatabaseConnection,
    subject: &[u8],
    origin: &str,
) -> Result<(usize, i64), DbErr> {
    let row = db.query_one_raw(sql(
        "SELECT count(*) FILTER(WHERE score>=0.8 AND consumed_at>now()-interval '15 minutes') AS hits,
                count(*) FILTER(WHERE issued_at>now()-interval '1 minute') AS requests
         FROM comment_challenges WHERE subject=$1 AND origin=$2 AND expires_at>now()",
        vec![subject.to_vec().into(),origin.to_owned().into()],
    )).await?.ok_or_else(||DbErr::Custom("missing challenge counters".into()))?;
    let hits: i64 = row.try_get("", "hits")?;
    let requests: i64 = row.try_get("", "requests")?;
    let (difficulty, age) = match hits {
        6..=i64::MAX => (5, 15000),
        3..=5 => (5, 8000),
        1..=2 => (4, 4000),
        _ => (4, 1500),
    };
    let request_floor = if requests >= 20 {
        10000
    } else if requests >= 10 {
        6000
    } else {
        0
    };
    Ok((difficulty, age.max(request_floor)))
}

fn instance_key(signals: &Value, subject: &[u8]) -> Option<Vec<u8>> {
    let meta = &signals["meta"];
    let instance = meta["sessionId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| meta["widgetId"].as_str())?;
    if instance.is_empty() {
        return None;
    }
    let env = &signals["environmental"];
    let mut key = Sha256::new();
    key.update(subject);
    for value in [
        &env["canvasHash"]["hash"],
        &env["webglInfo"]["renderer"],
        &env["automationFlags"]["platform"],
        &env["automationFlags"]["hardwareConcurrency"],
    ] {
        key.update(value.to_string());
        key.update([0]);
    }
    key.update(instance.chars().take(64).collect::<String>());
    Some(key.finalize().to_vec())
}

/// Protect the rolling count from concurrent verifications for the same widget.
pub(super) async fn record(
    txn: &DatabaseTransaction,
    id: Uuid,
    signals: &Value,
    subject: &[u8],
    score: f64,
) -> Result<bool, DbErr> {
    let device = instance_key(signals, subject);
    if let Some(key) = &device {
        let lock = i64::from_be_bytes(key[..8].try_into().expect("SHA-256 prefix"));
        txn.query_one_raw(sql("SELECT pg_advisory_xact_lock($1)", vec![lock.into()]))
            .await?;
    }
    txn.execute_raw(sql(
        "UPDATE comment_challenges SET score=$2,device=$3,
         expires_at=now()+interval '15 minutes' WHERE id=$1",
        vec![id.into(), score.into(), device.clone().into()],
    ))
    .await?;
    let Some(device) = device else {
        return Ok(true);
    };
    let row = txn
        .query_one_raw(sql(
            "SELECT count(*) AS n FROM comment_challenges
         WHERE device=$1 AND consumed_at>now()-interval '1 minute'",
            vec![device.into()],
        ))
        .await?
        .ok_or_else(|| DbErr::Custom("missing device count".into()))?;
    Ok(row.try_get::<i64>("", "n")? <= 10)
}
