//! outbox 行锁覆盖投递，失败保留任务并退避。
use crate::{
    Error, Result, query,
    storage::{self, Storage},
};
use sea_orm::{DatabaseConnection, FromQueryResult, TransactionTrait};
use sloray_config::Config;
use uuid::Uuid;

#[derive(FromQueryResult)]
struct Job {
    id: Uuid,
    topic: String,
    payload: serde_json::Value,
    attempts: i32,
}

pub async fn tick(db: &DatabaseConnection, config: &Config) -> Result<u64> {
    let mut completed = 0;
    for _ in 0..20 {
        let txn = db.begin().await?;
        let Some(job)=query::one::<Job,_>(&txn,"SELECT id,topic,payload,attempts FROM outbox WHERE processed_at IS NULL AND available_at<=now() AND topic IN ('media.delete','cdn.purge','comment.avatar','guestbook.avatar') ORDER BY created_at,id LIMIT 1 FOR UPDATE SKIP LOCKED",vec![]).await? else {break};
        let result = match job.topic.as_str() {
            "comment.avatar" => crate::avatars::fetch(&txn, identifier(&job.payload)?).await,
            "guestbook.avatar" => {
                crate::avatars::fetch_guestbook(&txn, identifier(&job.payload)?).await
            }
            "media.delete" => delete(config, &job.payload).await,
            "cdn.purge" => purge(config, &job.payload).await,
            _ => unreachable!("SQL restricts supported topics"),
        };
        match result {
            Ok(()) => {
                query::exec(
                    &txn,
                    "UPDATE outbox SET processed_at=now(),last_error=NULL WHERE id=$1",
                    vec![job.id.into()],
                )
                .await?;
                completed += 1;
            }
            Err(err) => {
                // 错误详情仅写日志，数据库状态不保存签名 URL / 凭据。
                tracing::warn!(job=%job.id,topic=%job.topic,kind=?std::mem::discriminant(&err),"outbox 投递失败（凭据与签名 URL 不写日志）");
                let delay = (1_i64 << (job.attempts.clamp(0, 9) + 1)).min(900);
                query::exec(&txn,"UPDATE outbox SET attempts=attempts+1,available_at=now()+$2::bigint*interval '1 second',last_error='delivery failed; inspect worker journal' WHERE id=$1",vec![job.id.into(),delay.into()]).await?;
            }
        }
        txn.commit().await?;
    }
    Ok(completed)
}

fn identifier(payload: &serde_json::Value) -> Result<Uuid> {
    payload
        .get("id")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| Error::Validation("任务媒体 ID 无效".into()))
}

async fn delete(config: &Config, payload: &serde_json::Value) -> Result<()> {
    let id = identifier(payload)?;
    let storage = Storage::new(config)?;
    let keys = if let Some(keys) = payload.get("rendition_keys") {
        let keys: Vec<String> = serde_json::from_value(keys.clone()).map_err(anyhow::Error::new)?;
        let prefix = format!("media/{id}/v2/");
        if !keys.iter().all(|key| key.starts_with(&prefix)) {
            return Err(Error::Validation("成品路径无效".into()));
        }
        keys
    } else {
        public_v1_keys(id, payload)
    };
    let mut urls = Vec::new();
    for key in keys {
        storage.remove_variant(&key).await?;
        if let Some(url) = storage::url(config, &key) {
            urls.push(url);
        }
    }
    purge(config, &serde_json::json!({"urls":urls})).await
}

fn public_v1_keys(id: Uuid, payload: &serde_json::Value) -> Vec<String> {
    // 删除所有已生成尺寸（包括小图）由任务携带的宽度补充。
    let mut widths = storage::WIDTHS.to_vec();
    if let Some(width) = payload
        .get("width")
        .and_then(|v| v.as_i64())
        .filter(|w| *w > 0 && *w < 320)
    {
        widths.push(width as i32);
    }
    widths
        .into_iter()
        .map(|width| storage::variant_key(id, width))
        .collect()
}

async fn purge(config: &Config, payload: &serde_json::Value) -> Result<()> {
    let (Some(zone), Some(token)) = (&config.cloudflare_zone_id, &config.cloudflare_api_token)
    else {
        return Ok(());
    };
    let mut urls = payload
        .get("urls")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if let Some(paths) = payload.get("paths").and_then(|v| v.as_array())
        && let Some(site) = &config.public_site_url
    {
        for path in paths.iter().filter_map(|v| v.as_str()) {
            let url = reqwest::Url::parse(site)
                .and_then(|base| base.join(path))
                .map_err(anyhow::Error::new)?;
            urls.push(serde_json::Value::String(url.to_string()));
        }
    }
    if urls.is_empty() {
        return Ok(());
    }
    let base = config
        .cloudflare_api_base_url
        .as_deref()
        .unwrap_or("https://api.cloudflare.com/client/v4");
    let response = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(anyhow::Error::new)?
        .post(format!(
            "{}/zones/{zone}/purge_cache",
            base.trim_end_matches('/')
        ))
        .bearer_auth(token)
        .json(&serde_json::json!({"files":urls}))
        .send()
        .await
        .map_err(anyhow::Error::new)?;
    let status = response.status();
    let body: serde_json::Value = response.json().await.map_err(anyhow::Error::new)?;
    if !status.is_success() || body.get("success") != Some(&serde_json::Value::Bool(true)) {
        return Err(Error::Validation("CDN 清理失败".into()));
    }
    Ok(())
}
