//! External image frames and hydrated media frames for previews.

use std::collections::BTreeMap;

use super::Render;
use super::tree::{Node, attr, element, text};
use super::util::{encode_uri_component, thumbnail_source};

const INLINE_SIZES: &str = "auto, (min-width: 52rem) 704px, calc(100vw - 3rem)";

pub fn external_inline(
    state: &mut Render<'_>,
    node: &Node,
    metadata: &super::ContentImage,
    known: bool,
) -> Node {
    let alt = node.attr("alt").unwrap_or_default();
    let src = node.attr("src").unwrap_or_default().to_owned();
    let width = metadata.width;
    let height = metadata.height;
    let sized = width.is_some() && height.is_some();
    let mut styles = Vec::new();
    if let (Some(width), Some(height)) = (width, height) {
        styles.push(format!("--image-aspect:{width}/{height}"));
        styles.push(format!("--image-width:{width}px"));
    }
    placeholder_styles(&mut styles, metadata.placeholder.as_deref());

    let mut img = element("img", Vec::new(), Vec::new());
    img.set_attr("src", src.clone());
    if node.has_attr("alt") {
        img.set_attr("alt", alt);
    }
    if let Some(title) = node.attr("title") {
        img.set_attr("title", title);
    }
    if let (Some(width), Some(height)) = (width, height) {
        img.set_attr("width", width.to_string());
        img.set_attr("height", height.to_string());
    }
    img.set_attr("decoding", "async");
    img.set_attr("loading", "lazy");
    if state.options.source_positions && known {
        img.set_attr(
            "data-editor-image-start",
            super::util::utf16_offset(state.source, metadata.start).to_string(),
        );
    }
    let mut frame_children = vec![img];
    if state.options.defer_large_images && sized && exceeds4k(width.unwrap(), height.unwrap()) {
        let original = frame_children[0].clone();
        let candidate = metadata.thumbnail.as_deref().and_then(thumbnail_source);
        let thumb = candidate
            .filter(|candidate| *candidate != src)
            .map(|candidate| candidate.to_owned());
        let fallback = gradient_thumbnail(width.unwrap(), height.unwrap());
        let current = &mut frame_children[0];
        current.set_attr("data-full-image-src", src.clone());
        current.set_attr("src", thumb.clone().unwrap_or_else(|| fallback.clone()));
        current.remove_attr("srcset");
        current.remove_attr("sizes");
        if thumb.is_some() {
            current.set_attr("data-fallback-preview", fallback);
        } else {
            current.set_attr("data-image-preview", "");
            current.set_attr(
                "data-thumbnail-error",
                if metadata.thumbnail.is_some() {
                    "load"
                } else {
                    "missing"
                },
            );
        }
        frame_children.push(element("noscript", Vec::new(), vec![original]));
    }
    let mut frame_attrs = vec![attr("class", "image-frame")];
    if !sized {
        frame_attrs.push(attr("data-unsized", ""));
    }
    if !styles.is_empty() {
        frame_attrs.push(attr("style", styles.join(";")));
    }
    let frame = element("focus-image", frame_attrs, frame_children).with_span(node.span());
    if known {
        state.emitted.insert(metadata.start, src);
    }
    let alt = alt.trim();
    if alt.is_empty() || !known {
        return frame;
    }
    let mut span_attrs = vec![attr("class", "markdown-image")];
    if let (Some(width), _) = (width, height) {
        span_attrs.push(attr("style", format!("--image-width:{width}px")));
    }
    element(
        "span",
        span_attrs,
        vec![
            frame,
            element(
                "span",
                vec![
                    attr("class", "markdown-image-caption"),
                    attr("aria-hidden", "true"),
                ],
                vec![text(alt)],
            ),
        ],
    )
    .with_span(node.span())
}

pub fn inline_media(
    node: &Node,
    metadata: &super::ContentImage,
    media: Option<&super::PreviewMedia>,
) -> Node {
    let alt = node.attr("alt").unwrap_or_default();
    let Some(media) = media else {
        return text(if alt.is_empty() {
            "照片不可用"
        } else {
            alt
        });
    };
    let Some(variant) = media.variants.last() else {
        return text(if alt.is_empty() {
            "照片不可用"
        } else {
            alt
        });
    };
    let width = media.width;
    let height = media.height;
    let sized = width.zip(height).is_some();
    let mut styles = Vec::new();
    if let (Some(width), Some(height)) = (width, height) {
        styles.push(format!("--image-aspect:{width}/{height}"));
        styles.push(format!("--image-width:{width}px"));
    }
    placeholder_styles(&mut styles, metadata.placeholder.as_deref());

    let mut attrs = vec![attr("src", variant.url.clone()), attr("alt", alt)];
    if let Some(title) = node.attr("title") {
        attrs.push(attr("title", title));
    }
    if let (Some(width), Some(height)) = (width, height) {
        attrs.push(attr("width", width.to_string()));
        attrs.push(attr("height", height.to_string()));
    }
    attrs.push(attr("srcset", source_set(&media.variants)));
    attrs.push(attr("sizes", INLINE_SIZES));
    attrs.push(attr("decoding", "async"));
    attrs.push(attr("loading", "lazy"));
    if let Some(detail) = media.detail_variants.last() {
        attrs.push(attr("data-full-image-src", detail.url.clone()));
        attrs.push(attr(
            "data-full-image-srcset",
            source_set(&media.detail_variants),
        ));
    }
    let img = element("img", attrs, Vec::new());
    let mut frame_attrs = vec![attr("class", "image-frame")];
    if !sized {
        frame_attrs.push(attr("data-unsized", ""));
    }
    if !styles.is_empty() {
        frame_attrs.push(attr("style", styles.join(";")));
    }
    let frame = element("focus-image", frame_attrs, vec![img]).with_span(node.span());
    if alt.trim().is_empty() {
        return frame;
    }
    let mut span_attrs = vec![attr("class", "markdown-image")];
    if let (Some(width), _) = (width, height) {
        span_attrs.push(attr("style", format!("--image-width:{width}px")));
    }
    element(
        "span",
        span_attrs,
        vec![
            frame,
            element(
                "span",
                vec![
                    attr("class", "markdown-image-caption"),
                    attr("aria-hidden", "true"),
                ],
                vec![text(alt.trim())],
            ),
        ],
    )
    .with_span(node.span())
}

pub(crate) fn placeholder_styles(styles: &mut Vec<String>, placeholder: Option<&str>) {
    let valid = |value: &str| {
        value.len() == 7
            && value.starts_with('#')
            && value[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
    };
    if let Some((top, bottom)) = placeholder.and_then(|value| value.split_once(','))
        && valid(top)
        && valid(bottom)
    {
        styles.push(format!("--image-placeholder-top:{top}"));
        styles.push(format!("--image-placeholder-bottom:{bottom}"));
    }
}

pub(crate) fn source_set(variants: &[super::PreviewVariant]) -> String {
    let mut order = Vec::new();
    let mut urls: BTreeMap<i32, &str> = BTreeMap::new();
    for variant in variants {
        if !urls.contains_key(&variant.width) {
            order.push(variant.width);
        }
        urls.insert(variant.width, variant.url.as_str());
    }
    order
        .iter()
        .filter_map(|width| urls.get(width).map(|url| format!("{url} {width}w")))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn exceeds4k(width: u32, height: u32) -> bool {
    width.max(height) > 3840
}

pub(crate) fn gradient_thumbnail(width: u32, height: u32) -> String {
    let scale = 1.0_f64.min(640.0 / f64::from(width.max(height)));
    let width = ((f64::from(width) * scale).round() as u32).max(1);
    let height = ((f64::from(height) * scale).round() as u32).max(1);
    format!(
        "data:image/svg+xml,{}",
        encode_uri_component(&format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\"/>"
        ))
    )
}

/// `contentImages` after `imageFrames`: external images actually emitted, with
/// the sanitized `src` as the URL.
pub fn external(state: &Render<'_>) -> Vec<super::ContentImage> {
    state
        .images
        .iter()
        .filter(|image| image.media_id.is_none())
        .filter_map(|image| {
            state.emitted.get(&image.start).map(|url| {
                let mut image = image.clone();
                image.url = url.clone();
                image.start = super::util::utf16_offset(state.source, image.start);
                image.end = super::util::utf16_offset(state.source, image.end);
                if let Some(attribute_start) = image.attribute_start {
                    image.attribute_start =
                        Some(super::util::utf16_offset(state.source, attribute_start));
                }
                image
            })
        })
        .collect()
}
