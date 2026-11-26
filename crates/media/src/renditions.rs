use crate::{Error, Result, dto::*, storage};
use image::{ImageDecoder, ImageFormat, Limits, codecs::webp::WebPDecoder};
use sha2::{Digest, Sha256};
use std::io::Cursor;

fn scaled(width: i32, height: i32, horizontal: i32, edge: i32) -> (i32, i32) {
    let scale = (f64::from(horizontal) / f64::from(width))
        .min(f64::from(edge) / f64::from(width.max(height)))
        .min(1.0);
    let resize = |length| ((f64::from(length) * scale).round() as i32).max(1);
    (resize(width), resize(height))
}

pub fn validate(manifest: &UploadManifest) -> Result<()> {
    let UploadManifest {
        width,
        height,
        profile,
        renditions,
        photo_info,
        ..
    } = manifest;
    if ![width, height]
        .iter()
        .all(|&&edge| (1..=10_000).contains(&edge))
        || i64::from(*width) * i64::from(*height) > 32_000_000
    {
        return Err(Error::Validation("图片尺寸超过限制".into()));
    }
    let display_limit = scaled(*width, *height, *width, 1920).0;
    let mut expected: Vec<_> = storage::variant_widths(display_limit)
        .map(|w| (format!("display-{w}"), scaled(*width, *height, w, 1920)))
        .collect();
    for &edge in match profile {
        Profile::Standard => &[2560][..],
        Profile::Photography => &[2560, 3840][..],
    } {
        let size = scaled(*width, *height, *width, edge);
        if expected
            .last()
            .is_none_or(|(name, prior)| !name.starts_with("detail-") || *prior != size)
        {
            expected.push((format!("detail-{edge}"), size));
        }
    }
    if renditions.len() != expected.len()
        || renditions
            .iter()
            .zip(expected)
            .any(|(part, (name, (w, h)))| {
                part.name != name
                    || part.width != w
                    || part.height != h
                    || !(1..=storage::MAX_BYTES).contains(&part.size_bytes)
                    || part.sha256.len() != 64
                    || !part
                        .sha256
                        .bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            })
    {
        return Err(Error::Validation("成品尺寸或校验和不符合上传预设".into()));
    }
    if let Some(info) = photo_info
        && [
            &info.camera,
            &info.lens,
            &info.focal_length,
            &info.aperture,
            &info.shutter,
            &info.iso,
        ]
        .into_iter()
        .flatten()
        .any(|value| value.chars().count() > 120 || value.chars().any(char::is_control))
    {
        return Err(Error::Validation("拍摄参数无效或过长".into()));
    }
    Ok(())
}

/// The browser re-encodes pixels. Admit only the static, metadata-free WebP
/// chunks used by the encoder, and reject anything trailing the RIFF container.
fn clean_webp(bytes: &[u8]) -> bool {
    let [
        b'R',
        b'I',
        b'F',
        b'F',
        a,
        b,
        c,
        d,
        b'W',
        b'E',
        b'B',
        b'P',
        payload @ ..,
    ] = bytes
    else {
        return false;
    };
    if u64::from(u32::from_le_bytes([*a, *b, *c, *d])) + 8 != bytes.len() as u64 {
        return false;
    }
    let mut chunks = payload;
    let mut image = false;
    while !chunks.is_empty() {
        let [tag @ .., a, b, c, d] =
            match chunks.get(..8).and_then(|s| <&[u8; 8]>::try_from(s).ok()) {
                Some(header) => header,
                None => return false,
            };
        let len = u32::from_le_bytes([*a, *b, *c, *d]) as usize;
        if len > chunks.len() - 8 {
            return false;
        }
        let Some(data) = chunks.get(8..8 + len + (len & 1)) else {
            return false;
        };
        match tag {
            b"VP8 " | b"VP8L" if !image => image = true,
            b"VP8X" if chunks.len() == payload.len() && len == 10 && data[0] & !0x10 == 0 => (),
            b"ALPH" if !image => (),
            _ => return false,
        }
        chunks = &chunks[8 + data.len()..];
    }
    image
}

pub fn verify(bytes: &[u8], part: &Rendition) -> Result<()> {
    let invalid = || Error::Validation(format!("成品 {} 的字节、格式或尺寸不符", part.name));
    if bytes.len() as i64 != part.size_bytes
        || hex::encode(Sha256::digest(bytes)) != part.sha256
        || !clean_webp(bytes)
    {
        return Err(invalid());
    }
    let mut decoder = WebPDecoder::new(Cursor::new(bytes)).map_err(|_| invalid())?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(3840);
    limits.max_image_height = Some(3840);
    limits.max_alloc = Some(64 * 1024 * 1024);
    decoder.set_limits(limits).map_err(|_| invalid())?;
    if decoder.dimensions() != (part.width as u32, part.height as u32) {
        return Err(invalid());
    }
    // A valid header alone does not guarantee that the pixels can be read.
    debug_assert_eq!(image::guess_format(bytes).ok(), Some(ImageFormat::WebP));
    image::DynamicImage::from_decoder(decoder).map_err(|_| invalid())?;
    Ok(())
}
