use crate::{Error, Result};
use aws_sdk_s3::{
    Client,
    config::{
        BehaviorVersion, Credentials, Region, RequestChecksumCalculation,
        ResponseChecksumValidation,
    },
};
use sloray_config::Config;
use std::time::Duration;

pub const MAX_BYTES: i64 = 10 * 1024 * 1024;
pub const WIDTHS: [i32; 5] = [320, 640, 960, 1280, 1920];

/// Include the original width when the image is smaller than the first preset.
pub fn variant_widths(width: i32) -> impl Iterator<Item = i32> {
    WIDTHS
        .into_iter()
        .take_while(move |&preset| preset <= width)
        .chain((width > 0 && width < WIDTHS[0]).then_some(width))
}

pub struct Storage {
    pub client: Client,
    pub public_bucket: String,
}

impl Storage {
    pub fn new(config: &Config) -> Result<Self> {
        let s3 = &config.s3;
        if !s3.is_complete() {
            return Err(Error::Disabled);
        }
        let cfg = aws_sdk_s3::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new(s3.region.clone().ok_or(Error::Disabled)?))
            .credentials_provider(Credentials::new(
                s3.access_key_id.clone().ok_or(Error::Disabled)?,
                s3.secret_access_key.clone().ok_or(Error::Disabled)?,
                None,
                None,
                "sloray-config",
            ))
            .endpoint_url(s3.endpoint.clone().ok_or(Error::Disabled)?)
            .force_path_style(true)
            .request_checksum_calculation(RequestChecksumCalculation::WhenRequired)
            .response_checksum_validation(ResponseChecksumValidation::WhenRequired)
            .timeout_config(
                aws_sdk_s3::config::timeout::TimeoutConfig::builder()
                    .operation_timeout(Duration::from_secs(30))
                    .build(),
            )
            .build();
        Ok(Self {
            client: Client::from_conf(cfg),
            public_bucket: config.media_public_bucket.clone().ok_or(Error::Disabled)?,
        })
    }

    pub async fn read(&self, key: &str, maximum: usize) -> Result<Vec<u8>> {
        let mut body = self
            .client
            .get_object()
            .bucket(&self.public_bucket)
            .key(key)
            .send()
            .await
            .map_err(anyhow::Error::new)?
            .body;
        let mut bytes = Vec::new();
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(anyhow::Error::new)?;
            if bytes.len() + chunk.len() > maximum {
                return Err(Error::Validation("对象读取超出限制".into()));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }

    pub async fn remove_variant(&self, key: &str) -> Result<()> {
        self.client
            .delete_object()
            .bucket(&self.public_bucket)
            .key(key)
            .send()
            .await
            .map_err(anyhow::Error::new)?;
        Ok(())
    }

    pub fn cache_control(immutable: bool) -> &'static str {
        if immutable {
            "public,max-age=31536000,immutable"
        } else {
            "public,no-cache"
        }
    }
}

pub fn variant_key(id: uuid::Uuid, width: i32) -> String {
    format!("media/{id}/v1/{width}.webp")
}
pub fn rendition_key(id: uuid::Uuid, name: &str) -> String {
    format!("media/{id}/v2/{name}.webp")
}
pub fn url(config: &Config, key: &str) -> Option<String> {
    config
        .media_public_base_url
        .as_ref()
        .map(|base| format!("{}/{}", base.trim_end_matches('/'), key))
}
