//! Turn a resolved [`MediaSlot`] into HTML. Mirrors the media branch of
//! `web/src/lib/markdown-photo-frames.ts` so the Rust read path stays byte
//! compatible with the Astro/Node reader for media rows.
//!
//! Only media slots reach this file. External Markdown images were fully
//! rendered into string parts by the worker at compile time, so their
//! thumbnail/deferred/noscript branches are intentionally absent here.

use sloray_media::dto::{Media, Variant};

use super::artifact::{GallerySlot, PhotoAttributes};
use crate::html;

const SINGLE_SIZE: &str = "(min-width: 52rem) 704px, calc(100vw - 3rem)";
const TWO_COLUMNS: &str =
    "(min-width: 52rem) 380px, (min-width: 20rem) calc((100vw - 2rem) / 2), calc(100vw - 2rem)";
// threeColumns in JS is the three-column prefix followed by the two-column list.
const THREE_COLUMNS: &str = "(min-width: 52rem) 252px, (min-width: 37rem) calc((100vw - 3rem) / 3), (min-width: 52rem) 380px, (min-width: 20rem) calc((100vw - 2rem) / 2), calc(100vw - 2rem)";
const INLINE_SIZES: &str = "auto, (min-width: 52rem) 704px, calc(100vw - 3rem)";

/// `url widthw` pairs deduplicated by width, last URL winning, first-seen order.
pub fn source_set(variants: &[Variant]) -> String {
    let mut order: Vec<i32> = Vec::new();
    let mut urls: std::collections::HashMap<i32, &str> = std::collections::HashMap::new();
    for variant in variants {
        if !urls.contains_key(&variant.width) {
            order.push(variant.width);
        }
        urls.insert(variant.width, variant.url.as_str());
    }
    order
        .iter()
        .map(|width| format!("{} {}w", urls[width], width))
        .collect::<Vec<_>>()
        .join(", ")
}

fn push_attr(out: &mut String, name: &str, value: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    out.push_str(&html::escape(value));
    out.push('"');
}

fn text(value: &str) -> String {
    html::escape(value)
}

fn missing_text(alt: &str) -> String {
    text(if alt.is_empty() {
        "照片不可用"
    } else {
        alt
    })
}

fn sized(width: Option<i32>, height: Option<i32>) -> bool {
    matches!((width, height), (Some(w), Some(h)) if w != 0 && h != 0)
}

fn placeholder_styles(styles: &mut Vec<String>, placeholder: Option<&str>) {
    let is_color = |value: &str| {
        value.strip_prefix('#').is_some_and(|digits| {
            digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
        })
    };
    if let Some((top, bottom)) = placeholder.and_then(|value| value.split_once(','))
        && is_color(top)
        && is_color(bottom)
    {
        styles.push(format!("--image-placeholder-top:{top}"));
        styles.push(format!("--image-placeholder-bottom:{bottom}"));
    }
}

/// `inlineMedia`: a display image inside the flow of a paragraph.
pub(crate) fn inline_media(
    alt: &str,
    title: Option<&str>,
    placeholder: Option<&str>,
    media: Option<&Media>,
) -> String {
    let Some(media) = media else {
        return missing_text(alt);
    };
    let Some(variant) = media.variants.last() else {
        return missing_text(alt);
    };
    let (width, height) = (media.width, media.height);
    let sized = sized(width, height);
    let mut styles: Vec<String> = Vec::new();
    if sized {
        styles.push(format!(
            "--image-aspect:{}/{}",
            width.unwrap(),
            height.unwrap()
        ));
        styles.push(format!("--image-width:{}px", width.unwrap()));
    }
    placeholder_styles(&mut styles, placeholder);

    let mut img = String::from("<img");
    push_attr(&mut img, "src", &variant.url);
    push_attr(&mut img, "alt", alt);
    if let Some(title) = title {
        push_attr(&mut img, "title", title);
    }
    if let Some(width) = width {
        push_attr(&mut img, "width", &width.to_string());
    }
    if let Some(height) = height {
        push_attr(&mut img, "height", &height.to_string());
    }
    push_attr(&mut img, "srcset", &source_set(&media.variants));
    push_attr(&mut img, "sizes", INLINE_SIZES);
    push_attr(&mut img, "decoding", "async");
    push_attr(&mut img, "loading", "lazy");
    if let Some(detail) = media.detail_variants.last() {
        push_attr(&mut img, "data-full-image-src", &detail.url);
        push_attr(
            &mut img,
            "data-full-image-srcset",
            &source_set(&media.detail_variants),
        );
    }
    img.push('>');

    let mut frame = String::from("<focus-image");
    push_attr(&mut frame, "class", "image-frame");
    if !sized {
        frame.push_str(" data-unsized=\"\"");
    }
    if !styles.is_empty() {
        push_attr(&mut frame, "style", &styles.join(";"));
    }
    frame.push('>');
    frame.push_str(&img);
    frame.push_str("</focus-image>");

    let alt = alt.trim();
    if alt.is_empty() {
        return frame;
    }
    let mut span = String::from("<span");
    push_attr(&mut span, "class", "markdown-image");
    if sized {
        push_attr(
            &mut span,
            "style",
            &format!("--image-width:{}px", width.unwrap()),
        );
    }
    span.push('>');
    span.push_str(&frame);
    span.push_str("<span");
    push_attr(&mut span, "class", "markdown-image-caption");
    push_attr(&mut span, "aria-hidden", "true");
    span.push('>');
    span.push_str(&text(alt));
    span.push_str("</span></span>");
    span
}

/// `photoFigure`: a single media photo as a figure (also one item of a gallery,
/// where the surrounding `section/ul/li` DOM was baked into the artifact).
pub(crate) fn photo_figure(
    alt: &str,
    title: Option<&str>,
    photo: Option<&PhotoAttributes>,
    placeholder: Option<&str>,
    gallery: Option<&GallerySlot>,
    eager: bool,
    media: Option<&Media>,
) -> String {
    let display: &[Variant] = media.map_or(&[], |media| media.variants.as_slice());
    let large: &[Variant] = media.map_or(&[], |media| media.detail_variants.as_slice());
    let width = media.and_then(|media| media.width);
    let height = media.and_then(|media| media.height);
    let full = large
        .last()
        .map(|variant| variant.url.as_str())
        .or_else(|| display.last().map(|variant| variant.url.as_str()));

    let mut children = String::new();
    if let Some(full) = full {
        let ratio = sized(width, height);
        let mut style: Vec<String> = Vec::new();
        if ratio {
            style.push(format!(
                "--image-aspect:{}/{}",
                width.unwrap(),
                height.unwrap()
            ));
        }
        placeholder_styles(&mut style, placeholder);

        let responsive = source_set(display);
        let detail_set = source_set(large);
        let count = gallery.map_or(1, |gallery| gallery.count);
        let sizes = if count > 2 {
            THREE_COLUMNS
        } else if count == 2 {
            TWO_COLUMNS
        } else {
            SINGLE_SIZE
        };

        let mut img = String::from("<img");
        if let Some(src) = display.last() {
            push_attr(&mut img, "src", &src.url);
        }
        push_attr(&mut img, "alt", alt);
        push_attr(&mut img, "decoding", "async");
        push_attr(&mut img, "loading", if eager { "eager" } else { "lazy" });
        if eager {
            push_attr(&mut img, "fetchpriority", "high");
        }
        if ratio {
            push_attr(&mut img, "width", &width.unwrap().to_string());
            push_attr(&mut img, "height", &height.unwrap().to_string());
        }
        if !responsive.is_empty() {
            push_attr(&mut img, "srcset", &responsive);
            let sizes = if eager {
                sizes.to_owned()
            } else {
                format!("auto, {sizes}")
            };
            push_attr(&mut img, "sizes", &sizes);
        }
        push_attr(&mut img, "data-full-image-src", full);
        if !detail_set.is_empty() {
            push_attr(&mut img, "data-full-image-srcset", &detail_set);
        }
        img.push('>');

        let mut frame = String::from("<focus-image");
        push_attr(&mut frame, "class", "image-frame");
        if !style.is_empty() {
            push_attr(&mut frame, "style", &style.join(";"));
        }
        frame.push('>');
        frame.push_str(&img);
        frame.push_str("</focus-image>");

        let mut link = String::from("<a");
        push_attr(&mut link, "href", full);
        push_attr(&mut link, "class", "gallery-photo-link");
        push_attr(&mut link, "data-gallery-open", "");
        push_attr(&mut link, "data-astro-prefetch", "false");
        if alt.is_empty() {
            push_attr(&mut link, "aria-label", "查看大图");
        }
        link.push('>');
        link.push_str(&frame);
        link.push_str("</a>");
        children.push_str(&link);

        if let Some(info) = photo_info(photo, gallery.and_then(|gallery| gallery.place.as_deref()))
        {
            children.push_str(&info);
        }
    } else {
        let message = if alt.is_empty() {
            "照片不可用".to_owned()
        } else {
            format!("{alt}（照片不可用）")
        };
        children.push_str("<p class=\"gallery-photo-missing\">");
        children.push_str(&text(&message));
        children.push_str("</p>");
    }

    if gallery.is_none()
        && let Some(title) = title
        && !title.is_empty()
    {
        children.push_str("<figcaption>");
        children.push_str(&text(title));
        children.push_str("</figcaption>");
    }

    let mut figure = String::from("<figure");
    push_attr(
        &mut figure,
        "class",
        if gallery.is_some() {
            "gallery-photo"
        } else {
            "gallery-photo gallery-photo-single"
        },
    );
    figure.push('>');
    figure.push_str(&children);
    figure.push_str("</figure>");
    figure
}

/// `photoInfo`: a `<template>` carrying capture metadata, place first. Returns
/// `None` when there is nothing to show.
fn photo_info(photo: Option<&PhotoAttributes>, inherited_place: Option<&str>) -> Option<String> {
    let mut rows = String::new();
    let place = photo
        .and_then(|photo| photo.place.as_deref())
        .filter(|value| !value.is_empty())
        .or_else(|| inherited_place.filter(|value| !value.is_empty()));
    let mut push_row = |label: &str, value: Option<&str>| {
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            rows.push_str("<dt>");
            rows.push_str(&text(label));
            rows.push_str("</dt><dd>");
            rows.push_str(&text(value));
            rows.push_str("</dd>");
        }
    };
    push_row("地点", place);
    push_row("相机", photo.and_then(|photo| photo.camera.as_deref()));
    push_row("镜头", photo.and_then(|photo| photo.lens.as_deref()));
    push_row(
        "焦距",
        photo.and_then(|photo| photo.focal_length.as_deref()),
    );
    push_row("光圈", photo.and_then(|photo| photo.aperture.as_deref()));
    push_row("快门", photo.and_then(|photo| photo.shutter.as_deref()));
    push_row("ISO", photo.and_then(|photo| photo.iso.as_deref()));
    if rows.is_empty() {
        return None;
    }
    Some(format!(
        "<template data-photo-info=\"\"><dl>{rows}</dl></template>"
    ))
}
