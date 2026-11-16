//! 部署期配置变更：保持未提交密钥，先验证和迁移，再交给调用方原子落盘。
use sea_orm::DatabaseConnection;
use sloray_config::{Config, S3Config};

#[derive(Default)]
pub struct Changes {
    pub site_url: String,
    pub db_url: String,
    pub s3_endpoint: String,
    pub s3_region: String,
    pub s3_bucket: String,
    pub s3_access_key_id: String,
    pub s3_secret_access_key: String,
    pub media_public_base_url: String,
    pub media_public_bucket: String,
    pub cloudflare_zone_id: String,
    pub cloudflare_api_token: String,
    pub clear_cdn: bool,
}

pub struct Prepared {
    pub config: Config,
    pub database: Option<DatabaseConnection>,
}

fn non_empty(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn merge(mut config: Config, input: &Changes) -> Config {
    config.public_site_url = non_empty(&input.site_url);
    let secret_provided = non_empty(&input.s3_secret_access_key);
    config.s3 = S3Config {
        endpoint: non_empty(&input.s3_endpoint),
        region: non_empty(&input.s3_region),
        bucket: non_empty(&input.s3_bucket),
        access_key_id: non_empty(&input.s3_access_key_id),
        secret_access_key: secret_provided.clone().or(config.s3.secret_access_key),
    };
    if config.s3.endpoint.is_none()
        && config.s3.region.is_none()
        && config.s3.bucket.is_none()
        && config.s3.access_key_id.is_none()
        && secret_provided.is_none()
    {
        config.s3 = S3Config::default();
    }
    config.media_public_base_url = non_empty(&input.media_public_base_url);
    config.media_public_bucket = non_empty(&input.media_public_bucket);
    if input.clear_cdn {
        config.cloudflare_zone_id = None;
        config.cloudflare_api_token = None;
    } else {
        config.cloudflare_zone_id = non_empty(&input.cloudflare_zone_id);
        if let Some(token) = non_empty(&input.cloudflare_api_token) {
            config.cloudflare_api_token = Some(token);
        }
    }
    config
}

pub async fn prepare(
    config: Config,
    database: Option<DatabaseConnection>,
    input: Changes,
) -> Result<Prepared, String> {
    let mut config = merge(config, &input);
    let new_db = non_empty(&input.db_url);
    if let Some(url) = &new_db {
        if !url.starts_with("postgres://") && !url.starts_with("postgresql://") {
            return Err("数据库连接串格式不正确。".into());
        }
        config.database_url = Some(url.clone());
    }
    config
        .validate()
        .map_err(|e| format!("配置校验失败：{e}"))?;
    let database = if let Some(url) = new_db {
        let db = super::probe_database(&url, &config).await?;
        super::run_migrations(&db).await.map_err(|error| {
            tracing::error!(%error, "settings：新数据库迁移失败");
            "连接成功但迁移失败，配置未改动。".to_owned()
        })?;
        Some(db)
    } else {
        database
    };
    Ok(Prepared { config, database })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_secrets_retain_values_but_explicit_service_removal_clears_them() {
        let config = Config {
            s3: S3Config {
                secret_access_key: Some("private".into()),
                ..Default::default()
            },
            cloudflare_api_token: Some("cdn-private".into()),
            ..Default::default()
        };
        let kept = merge(
            config.clone(),
            &Changes {
                s3_endpoint: "https://objects.example".into(),
                ..Default::default()
            },
        );
        assert_eq!(kept.s3.secret_access_key.as_deref(), Some("private"));
        assert_eq!(kept.cloudflare_api_token.as_deref(), Some("cdn-private"));
        let removed = merge(
            config,
            &Changes {
                clear_cdn: true,
                ..Default::default()
            },
        );
        assert!(removed.s3.secret_access_key.is_none());
        assert!(removed.cloudflare_api_token.is_none());
    }
}
