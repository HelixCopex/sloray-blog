//! Photo figures, galleries, capture metadata and deferred external images.

use super::Render;
use super::media_frames::{exceeds4k, gradient_thumbnail, source_set};
use super::tree::{Node, Span, attr, element, text};
use super::util::thumbnail_source;

const SINGLE: &str = "(min-width: 52rem) 704px, calc(100vw - 3rem)";
const TWO: &str =
    "(min-width: 52rem) 380px, (min-width: 20rem) calc((100vw - 2rem) / 2), calc(100vw - 2rem)";
const THREE: &str = "(min-width: 52rem) 252px, (min-width: 37rem) calc((100vw - 3rem) / 3), (min-width: 52rem) 380px, (min-width: 20rem) calc((100vw - 2rem) / 2), calc(100vw - 2rem)";

pub fn gallery_section(
    state: &mut Render<'_>,
    paragraph: &Node,
    gallery: &super::GalleryData,
    leading: Option<Span>,
) -> Node {
    let is_leading = leading == paragraph.span();
    let mut items = Vec::new();
    let mut index = 0;
    for child in paragraph.children() {
        if child.tag() != Some("img") {
            continue;
        }
        let Some(metadata) = super::images::image_meta(state, child) else {
            continue;
        };
        let eager = is_leading && index == 0;
        let figure = figure(state, child, child.span(), &metadata, Some(gallery), eager);
        items.push(element("li", Vec::new(), vec![figure]));
        index += 1;
    }
    let list = element(
        "ul",
        vec![attr("class", "article-gallery-grid"), attr("role", "list")],
        items,
    );
    let label = element(
        "span",
        vec![
            attr("class", "article-gallery-label"),
            attr("aria-hidden", "true"),
        ],
        vec![text(if gallery.title.is_empty() {
            "Album."
        } else {
            gallery.title.as_str()
        })],
    );
    let frame = element(
        "div",
        vec![attr("class", "article-gallery-frame")],
        vec![list, label],
    );
    element(
        "section",
        vec![
            attr("class", "article-gallery"),
            attr("data-gallery", ""),
            attr(
                "aria-label",
                if gallery.title.is_empty() {
                    "相册"
                } else {
                    gallery.title.as_str()
                },
            ),
        ],
        vec![frame],
    )
    .with_span(paragraph.span())
}

pub fn figure(
    state: &mut Render<'_>,
    content: &Node,
    span: Option<Span>,
    metadata: &super::ContentImage,
    gallery: Option<&super::GalleryData>,
    eager: bool,
) -> Node {
    if metadata.media_id.is_some() {
        if let super::MediaMode::Artifact = state.options.media {
            let slot_index = super::images::capture(
                state,
                content,
                metadata,
                super::SlotLayout::Figure,
                gallery,
                eager,
            );
            return element(
                "sloray-media-slot",
                vec![attr("data-index", slot_index.to_string())],
                vec![text(content.attr("alt").unwrap_or_default())],
            )
            .with_span(span);
        }
        let Some(media_id) = metadata.media_id else {
            return Node::text(content.attr("alt").unwrap_or_default());
        };
        let media = state.media(media_id);
        return photo_figure(
            content,
            span,
            metadata,
            gallery,
            eager,
            media,
            None,
            state.options.defer_large_images,
        );
    }
    if let Some(src) = content.attr("src") {
        state.emitted.insert(metadata.start, src.to_owned());
    }
    let editor_start = state
        .options
        .source_positions
        .then(|| super::util::utf16_offset(state.source, metadata.start));
    photo_figure(
        content,
        span,
        metadata,
        gallery,
        eager,
        None,
        editor_start,
        state.options.defer_large_images,
    )
}

#[allow(clippy::too_many_arguments)]
fn photo_figure(
    content: &Node,
    span: Option<Span>,
    metadata: &super::ContentImage,
    gallery: Option<&super::GalleryData>,
    eager: bool,
    media: Option<&super::PreviewMedia>,
    editor_start: Option<usize>,
    defer: bool,
) -> Node {
    let alt = content.attr("alt").unwrap_or_default();
    let title = content.attr("title").unwrap_or_default();
    let width = media
        .and_then(|media| media.width)
        .or(metadata.width.map(|value| value as i32));
    let height = media
        .and_then(|media| media.height)
        .or(metadata.height.map(|value| value as i32));
    let external = (metadata.media_id.is_none())
        .then(|| content.attr("src").map(str::to_owned))
        .flatten();
    let display = media.map(|media| media.variants.as_slice()).unwrap_or(&[]);
    let large = media
        .map(|media| media.detail_variants.as_slice())
        .unwrap_or(&[]);
    let full = large
        .last()
        .map(|variant| variant.url.clone())
        .or_else(|| display.last().map(|variant| variant.url.clone()))
        .or_else(|| external.clone());
    let count = gallery.map_or(1, |gallery| gallery.photos.len());
    let sizes = if count > 2 {
        THREE
    } else if count == 2 {
        TWO
    } else {
        SINGLE
    };
    let thumb = metadata.thumbnail.as_deref().and_then(thumbnail_source);
    let use_fallback = external.is_some()
        && thumb.is_none()
        && width
            .zip(height)
            .is_some_and(|(width, height)| exceeds4k(width as u32, height as u32))
        && defer;

    let mut children = Vec::new();
    if let Some(full) = full {
        let ratio = width.zip(height);
        let mut style = Vec::new();
        if let Some((width, height)) = ratio {
            style.push(format!("--image-aspect:{width}/{height}"));
        }
        placeholder_styles(&mut style, metadata.placeholder.as_deref());
        let fallback = ratio.map(|(width, height)| gradient_thumbnail(width as u32, height as u32));
        let src = display
            .last()
            .map(|variant| variant.url.clone())
            .or_else(|| thumb.clone())
            .or_else(|| use_fallback.then(|| fallback.clone()).flatten())
            .or_else(|| external.clone())
            .unwrap_or_default();
        let mut attrs = vec![attr("src", src), attr("alt", alt)];
        attrs.push(attr("decoding", "async"));
        attrs.push(attr("loading", if eager { "eager" } else { "lazy" }));
        if eager {
            attrs.push(attr("fetchpriority", "high"));
        }
        if let Some((width, height)) = ratio {
            attrs.push(attr("width", width.to_string()));
            attrs.push(attr("height", height.to_string()));
        }
        let responsive = source_set(display);
        if !responsive.is_empty() {
            attrs.push(attr("srcset", responsive));
            attrs.push(attr(
                "sizes",
                if eager {
                    sizes.to_owned()
                } else {
                    format!("auto, {sizes}")
                },
            ));
        }
        if full != external.clone().unwrap_or_default() || thumb.is_some() || use_fallback {
            attrs.push(attr("data-full-image-src", full.clone()));
        }
        let detail_set = source_set(large);
        if !detail_set.is_empty() {
            attrs.push(attr("data-full-image-srcset", detail_set));
        }
        if use_fallback {
            attrs.push(attr("data-image-preview", ""));
            attrs.push(attr(
                "data-thumbnail-error",
                if metadata.thumbnail.is_some() {
                    "load"
                } else {
                    "missing"
                },
            ));
        }
        if thumb.is_some()
            && let Some(fallback) = &fallback
        {
            attrs.push(attr("data-fallback-preview", fallback.clone()));
        }
        if let Some(editor_start) = editor_start {
            attrs.push(attr("data-editor-image-start", editor_start.to_string()));
        }
        let img = element("img", attrs, Vec::new());
        let mut frame_attrs = vec![attr("class", "image-frame")];
        if !style.is_empty() {
            frame_attrs.push(attr("style", style.join(";")));
        }
        let mut picture = element("focus-image", frame_attrs, vec![img]);
        if use_fallback
            && let (Some(fallback), Some(external)) = (fallback, external.clone())
            && let Some(picture_children) = picture.children_mut()
        {
            let _ = fallback;
            picture_children.push(element(
                "noscript",
                Vec::new(),
                vec![element(
                    "img",
                    vec![
                        attr("src", external),
                        attr("alt", alt),
                        attr("width", width.unwrap().to_string()),
                        attr("height", height.unwrap().to_string()),
                        attr("decoding", "async"),
                        attr("loading", "lazy"),
                    ],
                    Vec::new(),
                )],
            ));
        }
        let mut link_attrs = vec![
            attr("href", full.clone()),
            attr("class", "gallery-photo-link"),
            attr("data-gallery-open", ""),
            attr("data-astro-prefetch", "false"),
        ];
        if alt.is_empty() {
            link_attrs.push(attr("aria-label", "查看大图"));
        }
        children.push(element("a", link_attrs, vec![picture]));
        if let Some(info) = photo_info(metadata, gallery) {
            children.push(info);
        }
    } else {
        children.push(element(
            "p",
            vec![attr("class", "gallery-photo-missing")],
            vec![text(if alt.is_empty() {
                "照片不可用".to_owned()
            } else {
                format!("{alt}（照片不可用）")
            })],
        ));
    }
    if gallery.is_none() && !title.is_empty() {
        children.push(element("figcaption", Vec::new(), vec![text(title)]));
    }
    let class = if gallery.is_some() {
        "gallery-photo"
    } else {
        "gallery-photo gallery-photo-single"
    };
    element("figure", vec![attr("class", class)], children).with_span(span)
}

fn photo_info(
    metadata: &super::ContentImage,
    gallery: Option<&super::GalleryData>,
) -> Option<Node> {
    let photo = metadata.photo.as_ref();
    let mut rows = Vec::new();
    let mut row = |label: &str, value: Option<&str>| {
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            rows.push(element("dt", Vec::new(), vec![text(label)]));
            rows.push(element("dd", Vec::new(), vec![text(value)]));
        }
    };
    let place = photo
        .and_then(|photo| photo.place.as_deref())
        .or_else(|| gallery.and_then(|gallery| gallery.place.as_deref()));
    row("地点", place);
    row("相机", photo.and_then(|photo| photo.camera.as_deref()));
    row("镜头", photo.and_then(|photo| photo.lens.as_deref()));
    row(
        "焦距",
        photo.and_then(|photo| photo.focal_length.as_deref()),
    );
    row("光圈", photo.and_then(|photo| photo.aperture.as_deref()));
    row("快门", photo.and_then(|photo| photo.shutter.as_deref()));
    row("ISO", photo.and_then(|photo| photo.iso.as_deref()));
    if rows.is_empty() {
        return None;
    }
    Some(element(
        "template",
        vec![attr("data-photo-info", "")],
        vec![element("dl", Vec::new(), rows)],
    ))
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
