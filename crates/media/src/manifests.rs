//! Browser-rendered WebP uploads. Ticket locks serialize registration, renewal and GC.
use crate::{
    Error, Result,
    dto::*,
    query, renditions,
    storage::{self, Storage},
    uploads,
};
use aws_sdk_s3::presigning::PresigningConfig;
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{DateTime, Utc};
use sea_orm::{ConnectionTrait, DatabaseConnection, FromQueryResult, TransactionTrait};
use sloray_config::Config;
use std::time::Duration;
use uuid::Uuid;

const PERMIT_SECONDS: u64 = 600;

#[derive(FromQueryResult)]
pub(crate) struct Ticket {
    pub id: Uuid,
    pub media_id: Uuid,
    pub bucket: String,
    pub manifest: serde_json::Value,
    expires_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
    cancelled_at: Option<DateTime<Utc>>,
}

impl Ticket {
    pub(crate) fn input(&self) -> Result<UploadManifest> {
        serde_json::from_value(self.manifest.clone()).map_err(|err| anyhow::Error::new(err).into())
    }

    fn active(&self, storage: &Storage) -> Result<()> {
        if self.cancelled_at.is_some() || self.bucket != storage.public_bucket {
            return Err(Error::Validation("这次上传已取消或存储桶已更换".into()));
        }
        Ok(())
    }
}

async fn lock<C: ConnectionTrait>(db: &C, owner: Uuid, id: Uuid) -> Result<Ticket> {
    query::one(
        db,
        "SELECT * FROM media_upload_manifests WHERE id=$1 AND owner_id=$2 FOR UPDATE",
        vec![id.into(), owner.into()],
    )
    .await?
    .ok_or(Error::NotFound)
}

async fn exists(storage: &Storage, key: &str, part: &Rendition) -> Result<bool> {
    match storage
        .client
        .head_object()
        .bucket(&storage.public_bucket)
        .key(key)
        .send()
        .await
    {
        Ok(head)
            if head.content_length() == Some(part.size_bytes)
                && head.content_type() == Some("image/webp") =>
        {
            Ok(true)
        }
        Ok(_) => Err(Error::Validation(format!(
            "成品 {} 的大小或类型无效",
            part.name
        ))),
        Err(error)
            if error
                .raw_response()
                .is_some_and(|response| response.status().as_u16() == 404) =>
        {
            Ok(false)
        }
        Err(error) => Err(anyhow::Error::new(error).into()),
    }
}

async fn sign(
    storage: &Storage,
    key: &str,
    part: &Rendition,
    config: &Config,
) -> Result<SignedRendition> {
    let hash = hex::decode(&part.sha256).map_err(anyhow::Error::new)?;
    let signed = storage
        .client
        .put_object()
        .bucket(&storage.public_bucket)
        .key(key)
        .content_type("image/webp")
        .cache_control(Storage::cache_control(
            config.cloudflare_api_token.is_some(),
        ))
        .if_none_match("*")
        .checksum_sha256(STANDARD.encode(hash))
        .presigned(
            PresigningConfig::expires_in(Duration::from_secs(PERMIT_SECONDS))
                .map_err(anyhow::Error::new)?,
        )
        .await
        .map_err(anyhow::Error::new)?;
    let headers = signed
        .headers()
        .filter(|(name, _)| *name != "host")
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
    Ok(SignedRendition {
        name: part.name.clone(),
        upload_url: signed.uri().to_owned(),
        headers,
    })
}

pub async fn permit(
    db: &DatabaseConnection,
    config: &Config,
    owner: Uuid,
    input: UploadManifest,
) -> Result<UploadPermit> {
    if !config.media_client_uploads {
        return Err(Error::Disabled);
    }
    renditions::validate(&input)?;
    let storage = Storage::new(config)?;
    let json = serde_json::to_value(&input).map_err(anyhow::Error::new)?;
    let txn = db.begin().await?;
    let inserted = query::exec(
        &txn,
        "INSERT INTO media_upload_manifests(id,media_id,owner_id,bucket,manifest,expires_at)
         VALUES($1,$2,$3,$4,$5,now()) ON CONFLICT(id) DO NOTHING",
        vec![
            input.id.into(),
            Uuid::now_v7().into(),
            owner.into(),
            storage.public_bucket.clone().into(),
            json.clone().into(),
        ],
    )
    .await?;
    let ticket = lock(&txn, owner, input.id).await?;
    if ticket.manifest != json {
        return Err(Error::Validation(
            "这次上传的成品清单已变更，请重新选择文件".into(),
        ));
    }
    if ticket.completed_at.is_some() {
        let media = uploads::library_item(&txn, config, ticket.media_id).await?;
        return Ok(UploadPermit {
            expires_at: ticket.expires_at,
            parts: vec![],
            media: Some(media),
        });
    }
    ticket.active(&storage)?;
    let mut missing = Vec::new();
    for part in &input.renditions {
        let key = storage::rendition_key(ticket.media_id, &part.name);
        if inserted > 0 || !exists(&storage, &key, part).await? {
            missing.push((key, part));
        }
    }
    let expires_at = Utc::now() + chrono::Duration::seconds(PERMIT_SECONDS as i64);
    let mut parts = Vec::with_capacity(missing.len());
    for (key, part) in missing {
        parts.push(sign(&storage, &key, part, config).await?);
    }
    // Start GC's grace period after the last signed request can expire.
    query::exec(&txn,
        "UPDATE media_upload_manifests SET expires_at=clock_timestamp()+$2::bigint*interval '1 second' WHERE id=$1",
        vec![ticket.id.into(), (PERMIT_SECONDS as i64).into()],
    ).await?;
    txn.commit().await?;
    Ok(UploadPermit {
        expires_at,
        parts,
        media: None,
    })
}

pub async fn complete(
    db: &DatabaseConnection,
    config: &Config,
    owner: Uuid,
    id: Uuid,
) -> Result<LibraryItem> {
    let txn = db.begin().await?;
    let ticket = lock(&txn, owner, id).await?;
    if ticket.completed_at.is_some() {
        return uploads::library_item(&txn, config, ticket.media_id).await;
    }
    let storage = Storage::new(config)?;
    ticket.active(&storage)?;
    let input = ticket.input()?;
    for part in &input.renditions {
        let key = storage::rendition_key(ticket.media_id, &part.name);
        if !exists(&storage, &key, part).await? {
            return Err(Error::Validation(format!("成品 {} 尚未上传", part.name)));
        }
        let bytes = storage
            .read(
                &storage.public_bucket,
                &key,
                part.size_bytes as usize,
                false,
            )
            .await?;
        let part = part.clone();
        tokio::task::spawn_blocking(move || renditions::verify(&bytes, &part))
            .await
            .map_err(anyhow::Error::new)??;
    }
    let largest = input
        .renditions
        .last()
        .ok_or_else(|| Error::Validation("成品清单为空".into()))?;
    let sha = hex::decode(&largest.sha256).map_err(anyhow::Error::new)?;
    let size = input
        .renditions
        .iter()
        .map(|part| part.size_bytes)
        .sum::<i64>();
    let parts = serde_json::to_value(&input.renditions).map_err(anyhow::Error::new)?;
    let info = input
        .photo_info
        .map(serde_json::to_value)
        .transpose()
        .map_err(anyhow::Error::new)?;
    query::exec(&txn,
        "INSERT INTO media(id,object_key,mime,size_bytes,sha256,uploaded_by,width,height,verified,variants_generated_at,renditions,photo_info)
         VALUES($1,$2,'image/webp',$3,$4,$5,$6,$7,true,now(),$8,$9)",
        vec![ticket.media_id.into(), storage::rendition_key(ticket.media_id, &largest.name).into(),
             size.into(), sha.into(), owner.into(), input.width.into(), input.height.into(), parts.into(), info.into()],
    ).await?;
    query::exec(
        &txn,
        "UPDATE media_upload_manifests SET completed_at=now() WHERE id=$1",
        vec![id.into()],
    )
    .await?;
    let media = uploads::library_item(&txn, config, ticket.media_id).await?;
    txn.commit().await?;
    Ok(media)
}

pub async fn cancel(db: &DatabaseConnection, owner: Uuid, id: Uuid) -> Result<()> {
    query::exec(
        db,
        "UPDATE media_upload_manifests SET cancelled_at=now()
         WHERE id=$1 AND owner_id=$2 AND completed_at IS NULL AND cancelled_at IS NULL",
        vec![id.into(), owner.into()],
    )
    .await?;
    Ok(())
}
