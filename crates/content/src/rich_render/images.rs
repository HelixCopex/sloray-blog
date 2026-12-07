//! Image pipeline entry point: slots, galleries and external frames.

use super::Render;
use super::tree::{Node, Span, attr, element, text};

pub fn frames(state: &mut Render<'_>, nodes: &mut [Node]) {
    let leading = if state.options.prioritize_lead_photo {
        nodes
            .iter()
            .find(|node| node.is_element())
            .and_then(Node::span)
    } else {
        None
    };
    transform(state, nodes, leading);
}

fn transform(state: &mut Render<'_>, nodes: &mut [Node], leading: Option<Span>) {
    let mut index = 0;
    while index < nodes.len() {
        let tag = nodes[index].tag().map(str::to_owned);
        let start = nodes[index].span().map(|span| span.start);
        if tag.as_deref() == Some("p")
            && let Some(start) = start
            && let Some(gallery) = state.galleries.get(&start).cloned()
        {
            nodes[index] = super::photo::gallery_section(state, &nodes[index], &gallery, leading);
            index += 1;
            continue;
        }
        if tag.as_deref() == Some("p")
            && let Some(start) = start
            && let Some(metadata) = state
                .images
                .iter()
                .find(|image| image.start == start)
                .cloned()
            && metadata.media_id.is_some()
            && paragraph_is_single_image(&nodes[index])
            && let Some(image) = nodes[index]
                .children()
                .iter()
                .find(|child| child.tag() == Some("img"))
        {
            let image = image.clone();
            nodes[index] = super::photo::figure(
                state,
                &image,
                nodes[index].span(),
                &metadata,
                None,
                leading == nodes[index].span(),
            );
            index += 1;
            continue;
        }
        if tag.as_deref() == Some("img") && nodes[index].has_attr("src") {
            let found = start.and_then(|start| {
                state
                    .images
                    .iter()
                    .find(|image| image.start == start)
                    .cloned()
            });
            let known = found.is_some();
            let metadata = found.unwrap_or_else(|| {
                let span = nodes[index].span();
                super::ContentImage {
                    url: nodes[index].attr("src").unwrap_or_default().to_owned(),
                    start: span.map_or(0, |span| span.start),
                    end: span.map_or(0, |span| span.end),
                    ..Default::default()
                }
            });
            nodes[index] = inline(state, &nodes[index], &metadata, known);
            index += 1;
            continue;
        }
        if let Some(children) = nodes[index].children_mut() {
            transform(state, children, leading);
        }
        index += 1;
    }
}

fn paragraph_is_single_image(node: &Node) -> bool {
    let mut images = 0;
    for child in node.children() {
        match child.tag() {
            Some("img") => images += 1,
            _ => {
                if let Node::Text { value, .. } = child
                    && value.trim().is_empty()
                {
                    continue;
                }
                return false;
            }
        }
    }
    images == 1
}

pub(crate) fn image_meta(state: &Render<'_>, node: &Node) -> Option<super::ContentImage> {
    let start = node.span()?.start;
    state
        .images
        .iter()
        .find(|image| image.start == start)
        .cloned()
}

fn inline(
    state: &mut Render<'_>,
    node: &Node,
    metadata: &super::ContentImage,
    known: bool,
) -> Node {
    if metadata.media_id.is_some() {
        if let super::MediaMode::Artifact = state.options.media {
            let slot_index = capture(
                state,
                node,
                metadata,
                super::SlotLayout::Inline,
                None,
                false,
            );
            return element(
                "sloray-media-slot",
                vec![attr("data-index", slot_index.to_string())],
                vec![text(node.attr("alt").unwrap_or_default())],
            )
            .with_span(node.span());
        }
        let Some(media_id) = metadata.media_id else {
            return Node::text(node.attr("alt").unwrap_or_default());
        };
        let media = state.media(media_id);
        return super::media_frames::inline_media(node, metadata, media);
    }
    super::media_frames::external_inline(state, node, metadata, known)
}

pub(crate) fn capture(
    state: &mut Render<'_>,
    node: &Node,
    metadata: &super::ContentImage,
    layout: super::SlotLayout,
    gallery: Option<&super::GalleryData>,
    eager: bool,
) -> usize {
    let slot = super::MediaSlot {
        kind: "media",
        id: metadata.media_id.expect("media id"),
        layout,
        alt: node.attr("alt").unwrap_or_default().to_owned(),
        title: node.attr("title").map(str::to_owned),
        placeholder: metadata.placeholder.clone(),
        photo: metadata.photo.clone(),
        gallery: gallery.map(|gallery| super::GalleryInfo {
            count: gallery.photos.len(),
            place: gallery.place.clone(),
        }),
        eager,
    };
    state.slots.push(slot);
    state.slots.len() - 1
}
