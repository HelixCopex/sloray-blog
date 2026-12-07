//! Compile one render job into the format-1 manifest the reader stores.
//!
//! This mirrors `web/src/lib/artifact-compiler.ts`. The manifest layout is a
//! public contract (`crates/web/src/article_artifact/`); change it only with a
//! reader-format migration.

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    comment_markdown,
    render_queue::{Artifact, Job},
    rich_render::{self, MediaMode, RenderKind, RenderOptions},
};

const READING_MARKER: &str = "<!--sloray-reading-section-->";
const SLOT_OPEN: &str = "<sloray-media-slot data-index=\"";
const SLOT_CLOSE: &str = "</sloray-media-slot>";

#[derive(Deserialize)]
struct Source {
    body_md: String,
    cover_media_id: Option<Uuid>,
    #[serde(default)]
    design: Option<Design>,
    body_format: Option<String>,
}

#[derive(Deserialize)]
struct Design {
    #[serde(default)]
    blocks: Vec<DesignBlock>,
}

#[derive(Deserialize)]
struct DesignBlock {
    kind: String,
    text: Option<String>,
}

#[derive(Clone, Copy)]
struct BlockOptions<'a> {
    defer_large_images: bool,
    prioritize_lead_photo: bool,
    block_anchor_prefix: Option<&'a str>,
}

/// Compile a claimed job. An error means the worker records a retry, exactly
/// like the Node worker's `render_failed` frame.
pub fn compile(job: &Job, version: &str) -> Result<Artifact, String> {
    compile_document(&job.kind, &job.source, job.previous.as_ref(), version)
}

/// The wire-protocol entry point: compile one `{kind, source, previous}`
/// request without a database or a lease.
pub fn compile_document(
    raw_kind: &str,
    source: &Value,
    previous: Option<&Value>,
    version: &str,
) -> Result<Artifact, String> {
    let kind = match raw_kind {
        "post" | "page" | "comment" => raw_kind,
        _ => return Err("Unsupported document".into()),
    };
    let source: Source = serde_json::from_value(source.clone())
        .map_err(|_| "Expected Markdown source".to_owned())?;
    let previous = previous_blocks(previous, version, kind);
    let mut blocks: Vec<Value> = Vec::new();

    match kind {
        "page" => {
            let default = [DesignBlock {
                kind: "body".into(),
                text: None,
            }];
            let design = source.design.as_ref();
            // A missing `design` means the default single body block; an
            // explicitly empty block list stays empty (JS nullish default).
            let design_blocks = match design {
                Some(design) => design.blocks.as_slice(),
                None => &default,
            };
            for (index, block) in design_blocks.iter().enumerate() {
                if block.kind != "body" && block.kind != "markdown" {
                    continue;
                }
                let text = if block.kind == "body" {
                    source.body_md.as_str()
                } else {
                    block.text.as_deref().unwrap_or_default()
                };
                if text.trim().is_empty() {
                    continue;
                }
                let prefix = (block.kind == "markdown").then(|| format!("page:{}:", index + 1));
                let options = BlockOptions {
                    defer_large_images: false,
                    prioritize_lead_photo: false,
                    block_anchor_prefix: prefix.as_deref(),
                };
                blocks.push(append(
                    index as i64,
                    text,
                    options,
                    kind,
                    source.body_format.as_deref(),
                    version,
                    &previous,
                )?);
            }
        }
        "post" => {
            let options = BlockOptions {
                defer_large_images: true,
                prioritize_lead_photo: source.cover_media_id.is_none(),
                block_anchor_prefix: None,
            };
            blocks.push(append(
                0,
                &source.body_md,
                options,
                kind,
                source.body_format.as_deref(),
                version,
                &previous,
            )?);
        }
        "comment" => {
            let options = BlockOptions {
                defer_large_images: false,
                prioritize_lead_photo: false,
                block_anchor_prefix: None,
            };
            blocks.push(append(
                0,
                &source.body_md,
                options,
                kind,
                source.body_format.as_deref(),
                version,
                &previous,
            )?);
        }
        _ => unreachable!(),
    }

    let mut media_ids = Vec::new();
    let mut seen = HashSet::new();
    for block in &blocks {
        if let Some(parts) = block.get("parts").and_then(Value::as_array) {
            for part in parts {
                if part.get("kind").and_then(Value::as_str) != Some("media") {
                    continue;
                }
                if let Some(id) = part.get("id").and_then(Value::as_str)
                    && let Ok(id) = Uuid::parse_str(id)
                    && seen.insert(id)
                {
                    media_ids.push(id);
                }
            }
        }
    }

    Ok(Artifact {
        manifest: json!({
            "format": 1,
            "renderer_version": version,
            "kind": kind,
            "blocks": blocks,
        }),
        media_ids,
    })
}

#[allow(clippy::too_many_arguments)]
fn append(
    index: i64,
    text: &str,
    options: BlockOptions<'_>,
    kind: &str,
    body_format: Option<&str>,
    version: &str,
    previous: &[Value],
) -> Result<Value, String> {
    let hash = block_hash(version, kind, text, options, body_format);
    if let Some(cached) = previous
        .iter()
        .find(|block| block.get("input_hash").and_then(Value::as_str) == Some(hash.as_str()))
    {
        let mut cached = cached.clone();
        if let Some(object) = cached.as_object_mut() {
            object.insert("index".into(), json!(index));
        }
        return Ok(cached);
    }

    let (parts, headings) = if kind == "comment" {
        let html = if body_format == Some("markdown_v1") {
            comment_markdown::render(text)
        } else {
            text.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        (vec![Value::String(html)], Vec::new())
    } else {
        let render_kind = if kind == "page" {
            RenderKind::Page
        } else {
            RenderKind::Post
        };
        let rendered = rich_render::render(
            text,
            &RenderOptions {
                kind: render_kind,
                source_positions: false,
                measure_diagrams: false,
                defer_large_images: options.defer_large_images,
                prioritize_lead_photo: options.prioritize_lead_photo,
                block_anchor_prefix: options.block_anchor_prefix.map(str::to_owned),
                media: MediaMode::Artifact,
            },
        );
        (
            split_parts(&rendered.html, &rendered.media_slots),
            rendered.headings,
        )
    };

    let headings = headings
        .into_iter()
        .map(|heading| json!({"depth": heading.depth, "slug": heading.slug, "text": heading.text}))
        .collect::<Vec<_>>();
    Ok(json!({
        "index": index,
        "input_hash": hash,
        "parts": parts,
        "headings": headings,
    }))
}

fn previous_blocks(previous: Option<&Value>, version: &str, kind: &str) -> Vec<Value> {
    let Some(previous) = previous else {
        return Vec::new();
    };
    if previous.get("renderer_version").and_then(Value::as_str) != Some(version)
        || previous.get("kind").and_then(Value::as_str) != Some(kind)
    {
        return Vec::new();
    }
    previous
        .get("blocks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// `JSON.stringify([version, kind, text, options, body_format])` byte-for-byte.
/// Property order and `undefined`-as-absent semantics are part of the cache
/// key, so this is built explicitly instead of relying on map ordering.
fn block_hash(
    version: &str,
    kind: &str,
    text: &str,
    options: BlockOptions<'_>,
    body_format: Option<&str>,
) -> String {
    let mut options_json = format!(
        "{{\"deferLargeImages\":{},\"prioritizeLeadPhoto\":{}",
        options.defer_large_images, options.prioritize_lead_photo
    );
    if let Some(prefix) = options.block_anchor_prefix {
        options_json.push_str(",\"blockAnchorPrefix\":");
        options_json.push_str(&serde_json::to_string(prefix).expect("string"));
    }
    options_json.push('}');
    let body = match body_format {
        Some(format) => serde_json::to_string(format).expect("string"),
        None => "null".into(),
    };
    let input = format!(
        "[{},{},{},{},{}]",
        serde_json::to_string(version).expect("string"),
        serde_json::to_string(kind).expect("string"),
        serde_json::to_string(text).expect("string"),
        options_json,
        body
    );
    hex(&Sha256::digest(input.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        write!(output, "{byte:02x}").expect("hex");
    }
    output
}

/// Split rendered HTML on the reading-section comment and media-slot markers.
/// Unknown slot indexes are a renderer bug and must fail the job rather than
/// persist a manifest the reader cannot materialize.
pub fn split_parts(html: &str, slots: &[rich_render::MediaSlot]) -> Vec<Value> {
    let mut parts = Vec::new();
    let mut start = 0;
    let bytes = html.as_bytes();
    let mut cursor = 0;
    while cursor < bytes.len() {
        let section = html[cursor..].find(READING_MARKER);
        let slot = html[cursor..].find(SLOT_OPEN);
        let next = match (section, slot) {
            (Some(a), Some(b)) => {
                let a = cursor + a;
                let b = cursor + b;
                if a <= b {
                    Some((a, Marker::Section(a + READING_MARKER.len())))
                } else {
                    Some((b, Marker::Slot(b)))
                }
            }
            (Some(a), None) => Some((
                cursor + a,
                Marker::Section(cursor + a + READING_MARKER.len()),
            )),
            (None, Some(b)) => Some((cursor + b, Marker::Slot(cursor + b))),
            (None, None) => None,
        };
        let Some((offset, marker)) = next else {
            break;
        };
        if offset > start {
            parts.push(Value::String(html[start..offset].to_owned()));
        }
        match marker {
            Marker::Section(end) => {
                parts.push(json!({"kind": "section"}));
                start = end;
                cursor = end;
            }
            Marker::Slot(open) => {
                let rest = &html[open + SLOT_OPEN.len()..];
                let Some(close_quote) = rest.find('"') else {
                    break;
                };
                let Ok(index) = rest[..close_quote].parse::<usize>() else {
                    break;
                };
                let Some(close) = html[open..].find(SLOT_CLOSE) else {
                    break;
                };
                let end = open + close + SLOT_CLOSE.len();
                match slots.get(index) {
                    Some(slot) => parts.push(slot_json(slot)),
                    None => {
                        // Keep a readable string rather than silently dropping
                        // content; the job still fails via `compile`.
                        parts.push(Value::String(html[open..end].to_owned()));
                    }
                }
                start = end;
                cursor = end;
            }
        }
    }
    if start < html.len() {
        parts.push(Value::String(html[start..].to_owned()));
    }
    parts
}

enum Marker {
    Section(usize),
    Slot(usize),
}

fn slot_json(slot: &rich_render::MediaSlot) -> Value {
    let mut object = Map::new();
    object.insert("kind".into(), json!("media"));
    object.insert("id".into(), json!(slot.id));
    object.insert(
        "layout".into(),
        json!(match slot.layout {
            rich_render::SlotLayout::Inline => "inline",
            rich_render::SlotLayout::Figure => "figure",
        }),
    );
    object.insert("alt".into(), json!(slot.alt));
    if let Some(title) = &slot.title {
        object.insert("title".into(), json!(title));
    }
    if let Some(placeholder) = &slot.placeholder {
        object.insert("placeholder".into(), json!(placeholder));
    }
    if let Some(photo) = &slot.photo {
        object.insert("photo".into(), photo_json(photo));
    }
    if let Some(gallery) = &slot.gallery {
        let mut value = Map::new();
        value.insert("count".into(), json!(gallery.count));
        if let Some(place) = &gallery.place {
            value.insert("place".into(), json!(place));
        }
        object.insert("gallery".into(), Value::Object(value));
    }
    // Node's `capture` always sets this property, so `false` is part of the
    // persisted bytes even for inline and gallery slots.
    object.insert("eager".into(), json!(slot.eager));
    Value::Object(object)
}

fn photo_json(photo: &rich_render::PhotoAttributes) -> Value {
    let mut object = Map::new();
    for (key, value) in [
        ("place", &photo.place),
        ("camera", &photo.camera),
        ("lens", &photo.lens),
        ("focal_length", &photo.focal_length),
        ("aperture", &photo.aperture),
        ("shutter", &photo.shutter),
        ("iso", &photo.iso),
    ] {
        if let Some(value) = value {
            object.insert(key.into(), json!(value));
        }
    }
    Value::Object(object)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(index: usize) -> rich_render::MediaSlot {
        rich_render::MediaSlot {
            kind: "media",
            id: Uuid::from_u128(0x11),
            layout: rich_render::SlotLayout::Figure,
            alt: format!("图 {index}"),
            title: None,
            placeholder: None,
            photo: None,
            gallery: None,
            eager: false,
        }
    }

    #[test]
    fn splits_sections_and_slots() {
        let html = "a<!--sloray-reading-section-->b<sloray-media-slot data-index=\"0\">图 0</sloray-media-slot>c";
        let parts = split_parts(html, &[slot(0)]);
        assert_eq!(parts.len(), 5);
        assert_eq!(parts[0], json!("a"));
        assert_eq!(parts[1], json!({"kind": "section"}));
        assert_eq!(parts[2], json!("b"));
        assert_eq!(parts[3]["kind"], json!("media"));
        assert_eq!(parts[4], json!("c"));
    }

    #[test]
    fn omits_absent_slot_fields() {
        let value = slot_json(&slot(0));
        assert!(value.get("title").is_none());
        assert_eq!(value["eager"], json!(false));
        assert_eq!(value["layout"], json!("figure"));
    }
}
