//! FCaptcha v1 comment widget protocol. The database is the issuance authority.
#![forbid(unsafe_code)]

mod scoring;
mod state;
use chrono::Utc;
use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, DbErr, Statement,
    TransactionTrait,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Checkbox,
    Invisible,
}

pub const SITE_KEY: &str = "sloray-comments";
pub const MAX_SUBMISSION_BYTES: usize = 64 * 1024;

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Challenge {
    protocol_version: u8,
    challenge_id: Uuid,
    prefix: String,
    nonce: Uuid,
    difficulty: usize,
    min_age_ms: i64,
    expires_at: i64,
}
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Submission {
    pub site_key: String,
    action: Option<String>,
    signals_json: String,
    pow_solution: Proof,
    pow_timing: Option<Timing>,
}
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Proof {
    challenge_id: Uuid,
    nonce: u64,
    hash: String,
    signals_hash: String,
}
#[derive(Deserialize, ToSchema)]
pub struct Timing {
    pub duration: f64,
    pub iterations: u64,
}

#[derive(Serialize, ToSchema)]
pub struct Verdict {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
}

fn sql(text: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, text, values)
}

fn decode_signals(raw: &str, expected_hash: &str) -> Result<Value, &'static str> {
    // Keep the public verifier bounded even when invoked outside the HTTP extractor.
    if raw.len() > MAX_SUBMISSION_BYTES {
        return Err("invalid_request");
    }
    if hex::encode(Sha256::digest(raw.as_bytes())) != expected_hash {
        return Err("pow_not_satisfied");
    }
    // KI-0003：此处解析的是有界（≤ MAX_SUBMISSION_BYTES）且已按客户端 proof 校验
    // 的文本；CodeQL rust/unsafe-deserialization 对此类模式没有可用屏障，按
    // docs/known-issues.md 记录后精确排除该查询。
    let signals: Value = serde_json::from_str(raw).map_err(|_| "invalid_request")?;
    if !["behavioral", "environmental", "meta"]
        .iter()
        .all(|key| signals[key].is_object())
    {
        return Err("invalid_request");
    }
    Ok(signals)
}

pub async fn issue(
    db: &DatabaseConnection,
    subject: &[u8],
    origin: &str,
) -> Result<Challenge, DbErr> {
    let id = Uuid::new_v4();
    let nonce = Uuid::new_v4();
    let now = Utc::now().timestamp_millis();
    let (difficulty, min_age_ms) = state::cost(db, subject, origin).await?;
    let prefix = format!("{id}:{now}:{difficulty}");
    db.execute_raw(sql(
        "INSERT INTO comment_challenges(id,nonce,prefix,subject,origin,difficulty,min_age_ms,expires_at)
         VALUES($1,$2,$3,$4,$5,$6,$7,now()+interval '5 minutes')",
        vec![id.into(),nonce.into(),prefix.clone().into(),subject.to_owned().into(),origin.to_owned().into(),(difficulty as i16).into(),min_age_ms.into()],
    )).await?;
    Ok(Challenge {
        protocol_version: 1,
        challenge_id: id,
        prefix,
        nonce,
        difficulty,
        min_age_ms,
        expires_at: now + 300_000,
    })
}

pub async fn verify(
    db: &DatabaseConnection,
    subject: &[u8],
    origin: &str,
    ua: &str,
    mode: Mode,
    body: Submission,
) -> Result<Verdict, DbErr> {
    let fail = |reason| Verdict {
        success: false,
        token: None,
        reason: Some(reason),
    };
    let proof = body.pow_solution;
    if body.site_key != SITE_KEY {
        return Ok(fail("pow_not_satisfied"));
    }
    let signals = match decode_signals(&body.signals_json, &proof.signals_hash) {
        Ok(signals) => signals,
        Err(reason) => return Ok(fail(reason)),
    };
    let meta = &signals["meta"];
    let matches_mode = match mode {
        Mode::Invisible => {
            body.action.as_deref() == Some("comment_submit")
                && meta["action"] == "comment_submit"
                && meta["siteKey"] == SITE_KEY
                && meta["invisible"] == true
                && meta["sessionId"].as_str().is_some_and(|s| !s.is_empty())
        }
        Mode::Checkbox => {
            meta["invisible"] != true && meta["widgetId"].as_str().is_some_and(|s| !s.is_empty())
        }
    };
    if !matches_mode {
        return Ok(fail("invalid_request"));
    }
    let txn = db.begin().await?;
    let row = txn.query_one_raw(sql(
        "UPDATE comment_challenges SET consumed_at=now() WHERE id=$1 AND subject=$2 AND origin=$3
         AND consumed_at IS NULL AND expires_at>now() AND issued_at<=clock_timestamp()-min_age_ms*interval '1 millisecond'
         RETURNING nonce,prefix,difficulty",
        vec![proof.challenge_id.into(),subject.to_owned().into(),origin.to_owned().into()],
    )).await?;
    let Some(row) = row else {
        return Ok(fail("pow_not_satisfied"));
    };
    let nonce: Uuid = row.try_get("", "nonce")?;
    let prefix: String = row.try_get("", "prefix")?;
    let hash = hex::encode(Sha256::digest(format!(
        "{prefix}:{}:{}",
        proof.signals_hash, proof.nonce
    )));
    let difficulty: i16 = row.try_get("", "difficulty")?;
    if hash != proof.hash
        || !hash.starts_with(&"0".repeat(difficulty as usize))
        || signals
            .pointer("/meta/challengeNonce")
            .and_then(Value::as_str)
            != Some(nonce.to_string().as_str())
    {
        return Ok(fail("pow_not_satisfied"));
    }
    let assessment = scoring::assessment(&signals, ua, body.pow_timing.as_ref(), mode);
    let device_allowed = state::record(
        &txn,
        proof.challenge_id,
        &signals,
        subject,
        assessment.score,
    )
    .await?;
    if !device_allowed || assessment.rejects() {
        txn.commit().await?;
        return Ok(fail("verification_failed"));
    }
    if assessment.requires_step_up() {
        txn.commit().await?;
        return Ok(fail("additional_verification_required"));
    }
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    txn.execute_raw(sql(
        "INSERT INTO comment_tickets(digest,subject,origin,expires_at)
         VALUES($1,$2,$3,now()+interval '5 minutes')",
        vec![
            Sha256::digest(token.as_bytes()).to_vec().into(),
            subject.to_vec().into(),
            origin.to_owned().into(),
        ],
    ))
    .await?;
    txn.commit().await?;
    Ok(Verdict {
        success: true,
        token: Some(token),
        reason: None,
    })
}

pub async fn redeem(
    txn: &DatabaseTransaction,
    token: &str,
    subject: &[u8],
    origin: &str,
) -> Result<bool, DbErr> {
    if token.len() != 64 {
        return Ok(false);
    }
    let result = txn.execute_raw(sql(
        "DELETE FROM comment_tickets WHERE digest=$1 AND subject=$2 AND origin=$3 AND expires_at>now()",
        vec![
            Sha256::digest(token.as_bytes()).to_vec().into(),
            subject.to_vec().into(), origin.to_owned().into(),
        ],
    )).await?;
    Ok(result.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use super::{MAX_SUBMISSION_BYTES, Sha256, decode_signals};
    use sha2::Digest;

    fn decode(raw: &str) -> Result<serde_json::Value, &'static str> {
        decode_signals(raw, &hex::encode(Sha256::digest(raw.as_bytes())))
    }

    #[test]
    fn accepts_only_the_expected_signal_shape() {
        assert!(decode(r#"{"behavioral":{},"environmental":{},"meta":{}}"#).is_ok());
        for invalid in [
            "",
            "{}",
            r#"{"behavioral":{},"environmental":{},"meta":[]}"#,
        ] {
            assert_eq!(decode(invalid), Err("invalid_request"));
        }
    }

    #[test]
    fn bounds_the_input_before_hashing_or_parsing() {
        let oversized = " ".repeat(MAX_SUBMISSION_BYTES + 1);
        assert_eq!(decode_signals(&oversized, ""), Err("invalid_request"));
        assert_eq!(decode_signals("{}", ""), Err("pow_not_satisfied"));
    }
}
