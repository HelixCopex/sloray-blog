//! Read a bounded raster image from a public origin. Each hop uses its own
//! client and a DNS result that was filtered before the socket was opened.
use std::{
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use reqwest::{
    StatusCode,
    dns::{Name, Resolve, Resolving},
    header,
    redirect::Policy,
};
use url::{Host, Url};

const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_REDIRECTS: usize = 4;
const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("图片地址无效。")]
    InvalidUrl,
    #[error("需要使用公网 HTTP(S) 图片地址。")]
    NonPublicUrl,
    #[error("图片地址未解析到公网 IP。")]
    NonPublicDns,
    #[error("图片源站没有返回可读取的原图。")]
    UpstreamStatus,
    #[error("暂时无法从图片源站读取原图。")]
    Unavailable,
    #[error("图片源站重定向过多。")]
    TooManyRedirects,
    #[error("原图超过 16 MiB，无法生成缩略图。")]
    TooLarge,
    #[error("源站返回的内容不是支持的位图。")]
    Unsupported,
}

pub struct RemoteImage {
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
}

pub async fn fetch(source: &str) -> Result<RemoteImage, Error> {
    let url = (source.len() <= 2048)
        .then(|| Url::parse(source).ok())
        .flatten()
        .ok_or(Error::InvalidUrl)?;
    tokio::time::timeout(TIMEOUT, follow(url))
        .await
        .map_err(|_| Error::Unavailable)?
}

async fn follow(mut url: Url) -> Result<RemoteImage, Error> {
    for hops in 0..=MAX_REDIRECTS {
        let response = open(&url).await?;
        if matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308)
            && let Some(location) = response.headers().get(header::LOCATION)
        {
            if hops == MAX_REDIRECTS {
                return Err(Error::TooManyRedirects);
            }
            url = url
                .join(location.to_str().map_err(|_| Error::Unavailable)?)
                .map_err(|_| Error::Unavailable)?;
            continue;
        }
        if response.status() != StatusCode::OK {
            return Err(Error::UpstreamStatus);
        }
        return read_image(response).await;
    }
    Err(Error::TooManyRedirects)
}

fn validate(url: &Url) -> Result<Host<&str>, Error> {
    if url.as_str().len() > 2048
        || !matches!(url.scheme(), "http" | "https")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(Error::NonPublicUrl);
    }
    match url.host() {
        Some(Host::Ipv4(ip)) if !public_v4(ip) => Err(Error::NonPublicUrl),
        Some(Host::Ipv6(ip)) if !public_v6(ip) => Err(Error::NonPublicUrl),
        Some(host) => Ok(host),
        None => Err(Error::NonPublicUrl),
    }
}

async fn open(url: &Url) -> Result<reqwest::Response, Error> {
    let host = validate(url)?;
    let mut builder = reqwest::Client::builder()
        .redirect(Policy::none())
        .no_proxy()
        .no_gzip()
        .no_brotli()
        .no_zstd()
        .no_deflate()
        .dns_resolver(Arc::new(NoDns));
    if let Host::Domain(name) = host {
        let port = url.port_or_known_default().ok_or(Error::NonPublicUrl)?;
        let addrs = tokio::net::lookup_host((name, port))
            .await
            .map_err(|_| Error::Unavailable)?;
        let addrs = public_addresses(addrs);
        if addrs.is_empty() {
            return Err(Error::NonPublicDns);
        }
        builder = builder.resolve_to_addrs(name, &addrs);
    }
    let client = builder.build().map_err(|_| Error::Unavailable)?;
    client
        .get(url.clone())
        .header(header::ACCEPT, "image/*")
        .header(header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(|_| Error::Unavailable)
}

// The only allowed resolutions are the explicit per-hop overrides. Never
// fall back to system DNS in the HTTP client if an override fails to match.
struct NoDns;

impl Resolve for NoDns {
    fn resolve(&self, _: Name) -> Resolving {
        Box::pin(async { Err(io::Error::other("unpinned DNS lookup").into()) })
    }
}

fn public_addresses(addresses: impl Iterator<Item = SocketAddr>) -> Vec<SocketAddr> {
    addresses
        .filter(|address| match address.ip() {
            IpAddr::V4(ip) => public_v4(ip),
            IpAddr::V6(ip) => {
                public_v6(ip) && matches!(address, SocketAddr::V6(v6) if v6.scope_id() == 0)
            }
        })
        .collect()
}

fn public_v4(ip: Ipv4Addr) -> bool {
    !matches!(
        ip.octets(),
        [0 | 10 | 127, ..]
            | [100, 64..=127, ..]
            | [169, 254, ..]
            | [172, 16..=31, ..]
            | [192, 0, 0 | 2, _]
            | [192, 88, 99, _]
            | [192, 168, ..]
            | [198, 18 | 19, ..]
            | [198, 51, 100, _]
            | [203, 0, 113, _]
            | [224..=255, ..]
    )
}

fn public_v6(ip: Ipv6Addr) -> bool {
    let [a, b, ..] = ip.segments();
    (0x2000..=0x3fff).contains(&a)
        && !(a == 0x2001 && (b <= 0x01ff || b == 0x0db8))
        && a != 0x2002
        && !(a == 0x3fff && b <= 0x0fff)
}

async fn read_image(mut response: reqwest::Response) -> Result<RemoteImage, Error> {
    let declared = response
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    if declared
        .into_iter()
        .chain(response.content_length())
        .any(|size| size > MAX_BYTES as u64)
    {
        return Err(Error::TooLarge);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Unavailable)? {
        append(&mut bytes, &chunk)?;
    }
    let content_type = raster_type(&bytes).ok_or(Error::Unsupported)?;
    Ok(RemoteImage {
        bytes,
        content_type,
    })
}

fn append(bytes: &mut Vec<u8>, chunk: &[u8]) -> Result<(), Error> {
    if chunk.len() > MAX_BYTES.saturating_sub(bytes.len()) {
        return Err(Error::TooLarge);
    }
    bytes.extend_from_slice(chunk);
    Ok(())
}

fn raster_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.get(4..8) == Some(b"ftyp")
        && matches!(bytes.get(8..12), Some(b"avif" | b"avis"))
    {
        Some("image/avif")
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
