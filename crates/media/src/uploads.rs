use crate::{Error, Result, dto::*, query, storage};
use chrono::{DateTime, Utc};
use sea_orm::{ConnectionTrait, DatabaseConnection, FromQueryResult, TransactionTrait};
use sloray_config::Config;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(FromQueryResult)]
pub(crate) struct Row {
    pub id: Uuid,
    pub object_key: String,
    pub mime: String,
    pub size_bytes: i64,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub variants_generated_at: Option<DateTime<Utc>>,
    pub verified: bool,
    pub created_at: DateTime<Utc>,
    pub renditions: Option<serde_json::Value>,
    pub photo_info: Option<serde_json::Value>,
}

fn public_variants(config: &Config, id: Uuid, width: i32) -> Vec<Variant> {
    storage::variant_widths(width)
        .filter_map(|width| {
            let url = storage::url(config, &storage::variant_key(id, width))?;
            Some(Variant { width, url })
        })
        .collect()
}

fn rendered_variants(
    config: &Config,
    id: Uuid,
    width: i32,
    renditions: Option<&serde_json::Value>,
) -> (Vec<Variant>, Vec<Variant>) {
    let Some(renditions) = renditions else {
        return (public_variants(config, id, width), vec![]);
    };
    let parts: Vec<Rendition> = serde_json::from_value(renditions.clone()).unwrap_or_default();
    let mut display = Vec::new();
    let mut details = Vec::new();
    for part in parts {
        if let Some(url) = storage::url(config, &storage::rendition_key(id, &part.name)) {
            let group = if part.name.starts_with("detail-") {
                &mut details
            } else {
                &mut display
            };
            group.push(Variant {
                width: part.width,
                url,
            });
        }
    }
    (display, details)
}

impl Row {
    pub fn dto(self, config: &Config) -> Media {
        let ready = self.verified && self.variants_generated_at.is_some();
        let (variants, detail_variants) = if ready {
            rendered_variants(
                config,
                self.id,
                self.width.unwrap_or_default(),
                self.renditions.as_ref(),
            )
        } else {
            Default::default()
        };
        Media {
            id: self.id,
            mime: self.mime,
            size_bytes: self.size_bytes,
            width: self.width,
            height: self.height,
            ready,
            variants,
            detail_variants,
            created_at: self.created_at,
        }
    }

    fn library_item(mut self, config: &Config) -> LibraryItem {
        let photo_info = self
            .photo_info
            .take()
            .and_then(|value| serde_json::from_value(value).ok());
        LibraryItem {
            media: self.dto(config),
            photo_info,
        }
    }
}

pub async fn cover_variants(
    db: &DatabaseConnection,
    config: &Config,
    ids: Vec<Uuid>,
) -> Result<HashMap<Uuid, Vec<Variant>>> {
    if ids.is_empty() || config.media_public_base_url.is_none() {
        return Ok(HashMap::new());
    }
    #[derive(FromQueryResult)]
    struct Image {
        id: Uuid,
        width: i32,
        renditions: Option<serde_json::Value>,
    }
    let images: Vec<Image> = query::all(
        db,
        "SELECT id,width,renditions FROM media WHERE id = ANY($1) AND deleted_at IS NULL
         AND verified AND variants_generated_at IS NOT NULL AND width > 0",
        vec![ids.into()],
    )
    .await?;
    Ok(images
        .into_iter()
        .map(|image| {
            (
                image.id,
                rendered_variants(config, image.id, image.width, image.renditions.as_ref()).0,
            )
        })
        .collect())
}

async fn get_row<C: ConnectionTrait>(db: &C, id: Uuid) -> Result<Row> {
    query::one(
        db,
        "SELECT * FROM media WHERE id=$1 AND deleted_at IS NULL",
        vec![id.into()],
    )
    .await?
    .ok_or(Error::NotFound)
}

pub async fn get<C: ConnectionTrait>(db: &C, config: &Config, id: Uuid) -> Result<Media> {
    Ok(get_row(db, id).await?.dto(config))
}

pub(crate) async fn library_item<C: ConnectionTrait>(
    db: &C,
    config: &Config,
    id: Uuid,
) -> Result<LibraryItem> {
    Ok(get_row(db, id).await?.library_item(config))
}

pub async fn published_batch(
    db: &DatabaseConnection,
    config: &Config,
    ids: &str,
) -> Result<Vec<Media>> {
    let ids: Vec<Uuid> = ids
        .split(',')
        .take(101)
        .map(Uuid::parse_str)
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| Error::Validation("媒体 ID 无效".into()))?;
    if ids.len() > 100 {
        return Err(Error::Validation("一次最多查询 100 张图片".into()));
    }
    let rows: Vec<Row> = query::all(db,
        "SELECT * FROM media WHERE id=ANY($1) AND deleted_at IS NULL AND verified AND variants_generated_at IS NOT NULL",
        vec![ids.into()],
    ).await?;
    Ok(rows.into_iter().map(|row| row.dto(config)).collect())
}

pub async fn library(
    db: &DatabaseConnection,
    config: &Config,
    before: Option<Uuid>,
) -> Result<LibraryPage> {
    let mut rows: Vec<Row> = query::all(
        db,
        "SELECT * FROM media WHERE deleted_at IS NULL
         AND ($1::uuid IS NULL OR (created_at,id)<(SELECT created_at,id FROM media WHERE id=$1))
         ORDER BY created_at DESC,id DESC LIMIT 49",
        vec![before.into()],
    )
    .await?;
    let next = if rows.len() == 49 {
        rows.pop();
        rows.last().map(|row| row.id)
    } else {
        None
    };
    Ok(LibraryPage {
        items: rows
            .into_iter()
            .map(|row| row.library_item(config))
            .collect(),
        next,
        upload_enabled: config.media_public_bucket.is_some(),
    })
}

pub async fn list(db: &DatabaseConnection, config: &Config) -> Result<Vec<Media>> {
    let rows: Vec<Row> = query::all(
        db,
        "SELECT * FROM media WHERE deleted_at IS NULL ORDER BY created_at DESC,id DESC LIMIT 100",
        vec![],
    )
    .await?;
    Ok(rows.into_iter().map(|row| row.dto(config)).collect())
}

pub async fn delete(db: &DatabaseConnection, id: Uuid) -> Result<()> {
    let txn = db.begin().await?;
    let row: Row = query::one(
        &txn,
        "SELECT * FROM media WHERE id=$1 AND deleted_at IS NULL FOR UPDATE",
        vec![id.into()],
    )
    .await?
    .ok_or(Error::NotFound)?;
    query::exec(
        &txn,
        "UPDATE media SET deleted_at=now() WHERE id=$1",
        vec![id.into()],
    )
    .await?;
    query::exec(&txn,"UPDATE posts SET cover_media_id=NULL,updated_at=now(),version=version+1 WHERE cover_media_id=$1",vec![id.into()]).await?;
    let payload = match row.renditions {
        Some(parts) => {
            let parts: Vec<Rendition> =
                serde_json::from_value(parts).map_err(anyhow::Error::new)?;
            let keys = parts
                .iter()
                .map(|part| storage::rendition_key(id, &part.name))
                .collect::<Vec<_>>();
            serde_json::json!({"id":id,"rendition_keys":keys})
        }
        // The previous worker accepts this shape on rollback. The current worker
        // uses the id and width to delete only publicly served WebPs.
        None => {
            serde_json::json!({"id":id,"public_v1":true,"key":row.object_key,"width":row.width})
        }
    };
    query::exec(
        &txn,
        "INSERT INTO outbox(id,topic,payload) VALUES($1,'media.delete',$2)",
        vec![Uuid::now_v7().into(), payload.clone().into()],
    )
    .await?;
    if payload.get("rendition_keys").is_some() {
        // A signed PUT that was in flight during deletion can finish after the
        // first cleanup. Sweep again after the upload grace period.
        query::exec(
            &txn,
            "INSERT INTO outbox(id,topic,payload,available_at)
             SELECT $1,'media.delete',$2,expires_at+interval '24 hours' FROM media_upload_manifests
             WHERE media_id=$3 AND expires_at+interval '24 hours'>now()",
            vec![Uuid::now_v7().into(), payload.into(), id.into()],
        )
        .await?;
    }
    txn.commit().await?;
    Ok(())
}
