//! Fetch from fixed avatar providers. Private addresses never enter public URLs.
use crate::{Result, query};
use image::{ImageFormat, ImageReader, Limits};
use sea_orm::{ConnectionTrait, FromQueryResult};
use std::{io::Cursor, time::Duration};
use uuid::Uuid;

#[derive(FromQueryResult)]
struct Sources {
    github_id: Option<i64>,
    qq_number: Option<String>,
    cravatar_hash: Option<Vec<u8>>,
}
impl Sources {
    fn urls(&self) -> Vec<String> {
        let mut urls = Vec::new();
        if let Some(id) = self.github_id {
            urls.push(format!("https://avatars.githubusercontent.com/u/{id}?s=96"));
        }
        if let Some(hash) = &self.cravatar_hash
            && hash.len() == 16
        {
            urls.push(format!(
                "https://cn.cravatar.com/avatar/{}?s=96&d=404",
                hex::encode(hash)
            ));
        }
        if let Some(qq) = &self.qq_number
            && (1..=20).contains(&qq.len())
            && qq.bytes().all(|b| b.is_ascii_digit())
        {
            urls.push(format!("https://q1.qlogo.cn/g?b=qq&nk={qq}&s=100"));
        }
        urls
    }
}

pub async fn public<C: ConnectionTrait>(db: &C, id: Uuid) -> Result<Option<Vec<u8>>> {
    #[derive(FromQueryResult)]
    struct Avatar {
        avatar_bytes: Option<Vec<u8>>,
    }
    let avatar = query::one::<Avatar, _>(
        db,
        "SELECT CASE WHEN a.avatar_source <> 'auto' THEN a.avatar_webp ELSE c.avatar_bytes END AS avatar_bytes
         FROM render_public_comments c
         LEFT JOIN site_account a ON c.user_id=a.user_id AND c.site_role IS NOT NULL
         WHERE c.id=$1",
        vec![id.into()],
    )
    .await?;
    Ok(avatar.and_then(|row| row.avatar_bytes))
}

/// The same lookup for a published guestbook message.
pub async fn public_guestbook<C: ConnectionTrait>(db: &C, id: Uuid) -> Result<Option<Vec<u8>>> {
    #[derive(FromQueryResult)]
    struct Avatar {
        avatar_bytes: Option<Vec<u8>>,
    }
    let avatar = query::one::<Avatar, _>(
        db,
        "SELECT CASE WHEN a.avatar_source <> 'auto' THEN a.avatar_webp ELSE g.avatar_bytes END AS avatar_bytes
         FROM guestbook_messages g
         LEFT JOIN site_account a ON g.user_id=a.user_id AND g.site_role IS NOT NULL
         WHERE g.id=$1 AND g.status='approved'",
        vec![id.into()],
    )
    .await?;
    Ok(avatar.and_then(|row| row.avatar_bytes))
}

fn thumbnail(bytes: Vec<u8>) -> Option<Vec<u8>> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().ok()?.thumbnail(96, 96);
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::WebP).ok()?;
    Some(out.into_inner())
}

pub(super) async fn fetch<C: ConnectionTrait>(db: &C, id: Uuid) -> Result<()> {
    let row = query::one::<Sources, _>(
        db,
        "SELECT c.github_id,c.qq_number,c.cravatar_hash FROM comments c
         WHERE c.id=$1 AND c.status='approved' AND c.avatar_bytes IS NULL
         AND NOT EXISTS (SELECT 1 FROM site_account a WHERE a.user_id=c.user_id
                         AND c.site_role IS NOT NULL AND a.avatar_source<>'auto')",
        vec![id.into()],
    )
    .await?;
    let Some(row) = row else {
        return Ok(());
    };
    let client = provider_client()?;
    if let Some(avatar) = first_thumbnail(&client, row.urls()).await? {
        query::exec(
            db,
            "UPDATE comments SET avatar_bytes=$2 WHERE id=$1 AND status='approved' AND avatar_bytes IS NULL",
            vec![id.into(), avatar.into()],
        ).await?;
    }
    Ok(())
}

/// Fetch provider bytes for an approved guestbook message.
///
/// A site account that picked an explicit image never reaches the provider:
/// the public query serves `site_account.avatar_webp` directly. Rows created
/// before this migration only have a provider identifier when one was stored
/// (GitHub) or when the recovery in the migration matched the original hash.
pub(super) async fn fetch_guestbook<C: ConnectionTrait>(db: &C, id: Uuid) -> Result<()> {
    let row = query::one::<Sources, _>(
        db,
        "SELECT g.github_id,g.qq_number,g.cravatar_hash FROM guestbook_messages g
         WHERE g.id=$1 AND g.status='approved' AND g.avatar_bytes IS NULL
         AND NOT EXISTS (SELECT 1 FROM site_account a WHERE a.user_id=g.user_id
                         AND g.site_role IS NOT NULL AND a.avatar_source<>'auto')",
        vec![id.into()],
    )
    .await?;
    let Some(row) = row else {
        return Ok(());
    };
    let client = provider_client()?;
    if let Some(avatar) = first_thumbnail(&client, row.urls()).await? {
        query::exec(
            db,
            "UPDATE guestbook_messages SET avatar_bytes=$2
             WHERE id=$1 AND status='approved' AND avatar_bytes IS NULL",
            vec![id.into(), avatar.into()],
        )
        .await?;
    }
    Ok(())
}

fn provider_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            if attempt.previous().len() < 2
                && url.scheme() == "https"
                && url.port_or_known_default() == Some(443)
                && matches!(
                    url.host_str(),
                    Some(
                        "cn.cravatar.com"
                            | "q1.qlogo.cn"
                            | "thirdqq.qlogo.cn"
                            | "avatars.githubusercontent.com"
                    )
                )
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(anyhow::Error::new)?)
}

/// Fetch the selected owner's image before saving anything in Postgres.
pub async fn owner_thumbnail(url: &str) -> Result<Vec<u8>> {
    let client = provider_client()?;
    match first_thumbnail(&client, vec![url.to_owned()]).await {
        Ok(Some(bytes)) => Ok(bytes),
        Ok(None) => Err(crate::Error::Validation(
            "源站没有提供可用头像，请检查账号后重试".into(),
        )),
        Err(_) => Err(crate::Error::Validation(
            "暂时无法连接头像源站，请稍后重试".into(),
        )),
    }
}

async fn first_thumbnail(client: &reqwest::Client, urls: Vec<String>) -> Result<Option<Vec<u8>>> {
    let mut transient = false;
    for url in urls {
        let Ok(mut response) = client
            .get(url)
            .header(reqwest::header::ACCEPT, "image/webp,image/png,image/jpeg")
            .send()
            .await
        else {
            transient = true;
            continue;
        };
        if !response.status().is_success() {
            transient |= response.status().is_server_error() || response.status().as_u16() == 429;
            continue;
        }
        const LIMIT: usize = 512 * 1024;
        let mut bytes = Vec::new();
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) if bytes.len() + chunk.len() <= LIMIT => {
                    bytes.extend_from_slice(&chunk)
                }
                Ok(None) => break,
                Err(_) => {
                    transient = true;
                    bytes.clear();
                    break;
                }
                _ => {
                    bytes.clear();
                    break;
                }
            }
        }
        if let Some(avatar) = tokio::task::spawn_blocking(move || thumbnail(bytes))
            .await
            .map_err(anyhow::Error::new)?
        {
            return Ok(Some(avatar));
        }
    }
    if transient {
        return Err(crate::Error::Internal(anyhow::anyhow!(
            "头像来源暂时不可用"
        )));
    }
    Ok(None)
}

#[cfg(test)]
mod tests;
