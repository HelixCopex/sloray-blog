//! Focused parity tests. The `GOLDEN_*` strings were produced by running the
//! real JavaScript reader (`web/src/lib/markdown-photo-frames.ts` + `toHtml`)
//! against the same media row used below, so they pin the Rust output to the
//! existing Node representation.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde_json::json;
use sloray_media::dto::{Media, Variant};
use uuid::Uuid;

use super::artifact::{ArtifactPart, Layout, RenderArtifact};
use super::materialize::materialize;
use super::media::source_set;

const PHOTO: &str = "11111111-1111-4111-8111-111111111111";

fn media(width: Option<i32>, height: Option<i32>, details: bool) -> Media {
    let created_at = DateTime::<Utc>::UNIX_EPOCH;
    Media {
        id: Uuid::parse_str(PHOTO).unwrap(),
        mime: "image/webp".into(),
        size_bytes: 1,
        width,
        height,
        ready: true,
        variants: vec![
            Variant {
                width: 150,
                url: "/v/150.webp".into(),
            },
            Variant {
                width: 300,
                url: "/v/300.webp".into(),
            },
        ],
        detail_variants: if details {
            vec![Variant {
                width: 600,
                url: "/d/600.webp".into(),
            }]
        } else {
            vec![]
        },
        created_at,
    }
}

fn map(media: Option<Media>) -> BTreeMap<Uuid, Media> {
    media
        .map(|media| BTreeMap::from([(media.id, media)]))
        .unwrap_or_default()
}

fn artifact(slot: serde_json::Value) -> RenderArtifact {
    RenderArtifact::parse(&json!({
        "format": 1,
        "renderer_version": "fixture",
        "kind": "post",
        "blocks": [{
            "index": 0,
            "input_hash": "hash",
            "parts": [slot],
            "headings": [{"depth": 2, "slug": "title", "text": "标题"}]
        }]
    }))
    .unwrap()
}

fn slot_json(layout: &str, extra: serde_json::Value) -> serde_json::Value {
    let mut value = json!({
        "kind": "media",
        "id": PHOTO,
        "layout": layout,
        "alt": "照片"
    });
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

fn render(slot: serde_json::Value, media: Option<Media>) -> String {
    let rendered = materialize(&artifact(slot), &map(media), false);
    rendered.get(&0).expect("block 0").code.clone()
}

const GOLDEN_INLINE: &str = r##"<span class="markdown-image" style="--image-width:300px"><focus-image class="image-frame" style="--image-aspect:300/200;--image-width:300px;--image-placeholder-top:#206090;--image-placeholder-bottom:#102030"><img src="/v/300.webp" alt="照片" title="图注" width="300" height="200" srcset="/v/150.webp 150w, /v/300.webp 300w" sizes="auto, (min-width: 52rem) 704px, calc(100vw - 3rem)" decoding="async" loading="lazy" data-full-image-src="/d/600.webp" data-full-image-srcset="/d/600.webp 600w"></focus-image><span class="markdown-image-caption" aria-hidden="true">照片</span></span>"##;
const GOLDEN_INLINE_NO_DETAILS: &str = r##"<span class="markdown-image" style="--image-width:300px"><focus-image class="image-frame" style="--image-aspect:300/200;--image-width:300px"><img src="/v/300.webp" alt="照片" width="300" height="200" srcset="/v/150.webp 150w, /v/300.webp 300w" sizes="auto, (min-width: 52rem) 704px, calc(100vw - 3rem)" decoding="async" loading="lazy"></focus-image><span class="markdown-image-caption" aria-hidden="true">照片</span></span>"##;
const GOLDEN_INLINE_UNSIZED: &str = r##"<span class="markdown-image"><focus-image class="image-frame" data-unsized=""><img src="/v/300.webp" alt="照片" srcset="/v/150.webp 150w, /v/300.webp 300w" sizes="auto, (min-width: 52rem) 704px, calc(100vw - 3rem)" decoding="async" loading="lazy" data-full-image-src="/d/600.webp" data-full-image-srcset="/d/600.webp 600w"></focus-image><span class="markdown-image-caption" aria-hidden="true">照片</span></span>"##;
const GOLDEN_FIGURE_SINGLE: &str = r##"<figure class="gallery-photo gallery-photo-single"><a href="/d/600.webp" class="gallery-photo-link" data-gallery-open="" data-astro-prefetch="false"><focus-image class="image-frame" style="--image-aspect:300/200;--image-placeholder-top:#206090;--image-placeholder-bottom:#102030"><img src="/v/300.webp" alt="照片" decoding="async" loading="lazy" width="300" height="200" srcset="/v/150.webp 150w, /v/300.webp 300w" sizes="auto, (min-width: 52rem) 704px, calc(100vw - 3rem)" data-full-image-src="/d/600.webp" data-full-image-srcset="/d/600.webp 600w"></focus-image></a><template data-photo-info=""><dl><dt>地点</dt><dd>京都</dd><dt>相机</dt><dd>Cam X</dd><dt>ISO</dt><dd>100</dd></dl></template><figcaption>图注</figcaption></figure>"##;
const GOLDEN_FIGURE_GALLERY_TWO: &str = r##"<figure class="gallery-photo"><a href="/d/600.webp" class="gallery-photo-link" data-gallery-open="" data-astro-prefetch="false"><focus-image class="image-frame" style="--image-aspect:300/200"><img src="/v/300.webp" alt="照片" decoding="async" loading="lazy" width="300" height="200" srcset="/v/150.webp 150w, /v/300.webp 300w" sizes="auto, (min-width: 52rem) 380px, (min-width: 20rem) calc((100vw - 2rem) / 2), calc(100vw - 2rem)" data-full-image-src="/d/600.webp" data-full-image-srcset="/d/600.webp 600w"></focus-image></a><template data-photo-info=""><dl><dt>地点</dt><dd>鸭川</dd><dt>相机</dt><dd>Cam X</dd></dl></template></figure>"##;
const GOLDEN_FIGURE_GALLERY_THREE_EAGER: &str = r##"<figure class="gallery-photo"><a href="/d/600.webp" class="gallery-photo-link" data-gallery-open="" data-astro-prefetch="false"><focus-image class="image-frame" style="--image-aspect:300/200"><img src="/v/300.webp" alt="照片" decoding="async" loading="eager" fetchpriority="high" width="300" height="200" srcset="/v/150.webp 150w, /v/300.webp 300w" sizes="(min-width: 52rem) 252px, (min-width: 37rem) calc((100vw - 3rem) / 3), (min-width: 52rem) 380px, (min-width: 20rem) calc((100vw - 2rem) / 2), calc(100vw - 2rem)" data-full-image-src="/d/600.webp" data-full-image-srcset="/d/600.webp 600w"></focus-image></a></figure>"##;
const GOLDEN_FIGURE_MISSING: &str = r##"<figure class="gallery-photo gallery-photo-single"><p class="gallery-photo-missing">照片（照片不可用）</p></figure>"##;

#[test]
fn inline_media_matches_js_golden() {
    let slot = slot_json(
        "inline",
        json!({"title": "图注", "placeholder": "#206090,#102030", "photo": {"place": "京都"}}),
    );
    assert_eq!(
        render(slot, Some(media(Some(300), Some(200), true))),
        GOLDEN_INLINE
    );
}

#[test]
fn inline_media_without_detail_variants_matches_js_golden() {
    let slot = slot_json("inline", json!({}));
    assert_eq!(
        render(slot, Some(media(Some(300), Some(200), false))),
        GOLDEN_INLINE_NO_DETAILS
    );
}

#[test]
fn inline_media_without_dimensions_is_unsized() {
    let slot = slot_json("inline", json!({}));
    assert_eq!(
        render(slot, Some(media(None, None, true))),
        GOLDEN_INLINE_UNSIZED
    );
}

#[test]
fn figure_single_matches_js_golden() {
    let slot = slot_json(
        "figure",
        json!({
            "title": "图注",
            "placeholder": "#206090,#102030",
            "photo": {"place": "京都", "camera": "Cam X", "iso": "100"}
        }),
    );
    assert_eq!(
        render(slot, Some(media(Some(300), Some(200), true))),
        GOLDEN_FIGURE_SINGLE
    );
}

#[test]
fn figure_gallery_sizes_and_inherited_place_match_js_golden() {
    let slot = slot_json(
        "figure",
        json!({"gallery": {"count": 2, "place": "鸭川"}, "photo": {"camera": "Cam X"}}),
    );
    assert_eq!(
        render(slot, Some(media(Some(300), Some(200), true))),
        GOLDEN_FIGURE_GALLERY_TWO
    );
}

#[test]
fn figure_gallery_three_columns_and_eager_priority_match_js_golden() {
    let slot = slot_json("figure", json!({"gallery": {"count": 3}, "eager": true}));
    assert_eq!(
        render(slot, Some(media(Some(300), Some(200), true))),
        GOLDEN_FIGURE_GALLERY_THREE_EAGER
    );
}

#[test]
fn missing_media_falls_back_without_touching_any_store() {
    let inline = slot_json("inline", json!({}));
    assert_eq!(render(inline, None), "照片");
    let mut empty_alt = slot_json("inline", json!({}));
    empty_alt["alt"] = json!("");
    assert_eq!(render(empty_alt, None), "照片不可用");
    let figure = slot_json("figure", json!({}));
    assert_eq!(render(figure, None), GOLDEN_FIGURE_MISSING);
}

#[test]
fn source_set_keeps_last_url_per_width_in_first_seen_order() {
    let variants = vec![
        Variant {
            width: 300,
            url: "/a.webp".into(),
        },
        Variant {
            width: 300,
            url: "/b.webp".into(),
        },
        Variant {
            width: 150,
            url: "/c.webp".into(),
        },
    ];
    assert_eq!(source_set(&variants), "/b.webp 300w, /c.webp 150w");
}

#[test]
fn reading_sections_group_only_when_requested() {
    let artifact = RenderArtifact::parse(&json!({
        "format": 1,
        "kind": "post",
        "blocks": [{
            "index": 0,
            "parts": ["<p>a</p>", {"kind": "section"}, "<p>b</p>", {"kind": "section"}, "<p>c</p>"],
            "headings": []
        }]
    }))
    .unwrap();
    let grouped = materialize(&artifact, &BTreeMap::new(), true);
    assert_eq!(
        grouped[&0].code,
        "<div class=\"reading-section\"><p>a</p></div><div class=\"reading-section\"><p>b</p></div><div class=\"reading-section\"><p>c</p></div>"
    );
    let flat = materialize(&artifact, &BTreeMap::new(), false);
    assert_eq!(flat[&0].code, "<p>a</p><p>b</p><p>c</p>");
}

#[test]
fn materialize_preserves_index_and_headings() {
    let rendered = materialize(
        &artifact(slot_json("inline", json!({}))),
        &map(Some(media(Some(300), Some(200), true))),
        false,
    );
    assert_eq!(rendered[&0].headings.len(), 1);
    assert_eq!(rendered[&0].headings[0].slug, "title");
}

#[test]
fn part_variants_parse_text_slot_and_section() {
    let value = json!([
        "<p>x</p>",
        {"kind": "section"},
        {"kind": "media", "id": PHOTO, "layout": "inline", "alt": "照片"}
    ]);
    let parts: Vec<ArtifactPart> = serde_json::from_value(value).unwrap();
    assert!(matches!(parts[0], ArtifactPart::Text(_)));
    assert!(matches!(parts[1], ArtifactPart::Section));
    assert!(matches!(parts[2], ArtifactPart::Slot(_)));
    match &parts[2] {
        ArtifactPart::Slot(slot) => assert_eq!(slot.layout, Layout::Inline),
        _ => unreachable!(),
    }
}

#[test]
fn unsupported_format_is_rejected_before_use() {
    let error = RenderArtifact::parse(&json!({"format": 2, "kind": "post", "blocks": []}))
        .expect_err("format 2 must be rejected");
    assert!(matches!(
        error,
        super::artifact::ArtifactError::UnsupportedFormat(2)
    ));
}
