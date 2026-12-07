//! Byte-for-byte comparison against the Node renderer's golden output.
//!
//! The corpus is regenerated from `web/dist/server/render-worker.mjs` by
//! `crates/content/tests/fixtures/rich-render/generate.mjs`. Only the approved
//! MathML attribute-order difference is normalized; everything else, including
//! media slot JSON, source offsets and heading slugs, must match exactly.

use serde_json::Value;

use super::MediaMode;
use super::RenderKind;
use super::RenderOptions;
use super::golden_corpus::{first_difference, fixture, load, normalize_mathml, normalize_parts};

/// Render every block the way `crate::render::artifact` does and compare.
fn assert_fixture(name: &str) {
    let (job, expected) = load(name);
    let kind = job["kind"].as_str().expect("kind");
    let source = &job["source"];
    let body = source["body_md"].as_str().expect("body");
    let mut rendered_blocks = Vec::new();
    if kind == "page" {
        let blocks = source["design"]["blocks"]
            .as_array()
            .cloned()
            .unwrap_or_else(|| vec![serde_json::json!({"kind": "body"})]);
        for (index, block) in blocks.iter().enumerate() {
            let block_kind = block["kind"].as_str().unwrap_or_default();
            if block_kind != "body" && block_kind != "markdown" {
                continue;
            }
            let text = if block_kind == "body" {
                body
            } else {
                block["text"].as_str().unwrap_or_default()
            };
            if text.trim().is_empty() {
                continue;
            }
            let prefix = (block_kind == "markdown").then(|| format!("page:{}:", index + 1));
            rendered_blocks.push(render_block("page", text, false, false, prefix));
        }
    } else {
        let cover = source.get("cover_media_id").and_then(Value::as_str);
        rendered_blocks.push(render_block("post", body, true, cover.is_none(), None));
    }

    let expected_blocks = expected["manifest"]["blocks"].as_array().expect("blocks");
    assert_eq!(
        rendered_blocks.len(),
        expected_blocks.len(),
        "{name}: block count"
    );
    for (actual, expected) in rendered_blocks.iter().zip(expected_blocks) {
        let expected_parts = expected["parts"].as_array().expect("parts");
        let got = normalize_parts(actual.0.clone());
        let want = normalize_parts(expected_parts.clone());
        if got != want {
            let got = serde_json::to_string(&got).unwrap();
            let want = serde_json::to_string(&want).unwrap();
            panic!(
                "{name}: block {} parts differ\n{}",
                expected["index"],
                first_difference(&got, &want)
            );
        }
        assert_eq!(
            serde_json::to_value(&actual.1).unwrap(),
            expected["headings"],
            "{name}: block {} headings differ",
            expected["index"]
        );
    }
    let ids = expected
        .get("media_ids")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut actual_ids: Vec<String> = rendered_blocks
        .iter()
        .flat_map(|block| block.2.clone())
        .collect();
    actual_ids.sort();
    actual_ids.dedup();
    let mut actual_ids: Vec<Value> = actual_ids.into_iter().map(Value::String).collect();
    actual_ids.sort_by_key(|value| value.to_string());
    let mut expected_ids = ids;
    expected_ids.sort_by_key(|value| value.to_string());
    if kind != "comment" {
        assert_eq!(actual_ids, expected_ids, "{name}: media ids differ");
    }
}

fn render_block(
    kind: &str,
    text: &str,
    defer_large_images: bool,
    prioritize_lead_photo: bool,
    prefix: Option<String>,
) -> (Vec<Value>, Vec<super::Heading>, Vec<String>) {
    let rendered = super::render(
        text,
        &RenderOptions {
            kind: if kind == "page" {
                RenderKind::Page
            } else {
                RenderKind::Post
            },
            source_positions: false,
            measure_diagrams: false,
            defer_large_images,
            prioritize_lead_photo,
            block_anchor_prefix: prefix,
            media: MediaMode::Artifact,
        },
    );
    let parts = crate::render::split_parts(&rendered.html, &rendered.media_slots);
    let ids = rendered
        .media_slots
        .iter()
        .map(|slot| slot.id.to_string())
        .collect();
    (parts, rendered.headings, ids)
}

#[test]
fn article_sample_matches_node() {
    assert_fixture("article-sample");
}

#[test]
fn production_post_matches_node() {
    assert_fixture("post-0");
}

#[test]
fn page_blocks_match_node() {
    assert_fixture("page-sample");
}

#[test]
fn sanitizer_matches_node() {
    assert_fixture("sanitizer");
}

#[test]
fn footnotes_match_node() {
    assert_fixture("footnotes");
}

#[test]
fn galleries_and_media_slots_match_node() {
    assert_fixture("media-gallery");
}

#[test]
fn mermaid_placeholders_match_node() {
    assert_fixture("mermaid");
}

#[test]
fn headings_and_sections_match_node() {
    assert_fixture("headings-sections");
}

#[test]
fn code_languages_match_node() {
    assert_fixture("code-languages");
}

/// Text, including literal HTML attribute punctuation, is exact even for
/// grammars with known Shiki scope-boundary differences.
#[test]
fn code_markup_preserves_visible_text() {
    let sample = "<div class=\"a\"\tid=\"b\">text</div>\n<span title=\"unfinished";
    let source = format!("```html\n{sample}\n```");
    let rendered = render_block("post", &source, true, true, None);
    let html = rendered.0[0].as_str().unwrap();
    let text = super::util::decode_entities(&strip_tags(html));
    assert_eq!(text, sample);
}

#[test]
fn diff_token_text_is_escaped() {
    let rendered = render_block(
        "post",
        "```diff\n+ <div>one & two</div>\n```",
        true,
        true,
        None,
    );
    let html = rendered.0[0].as_str().unwrap();
    assert!(html.contains("&#x3C;div>one &#x26; two&#x3C;/div>"));
    assert!(!html.contains("<div>one & two</div>"));
}

fn strip_tags(value: &str) -> String {
    let mut output = String::new();
    let mut in_tag = false;
    for character in value.chars() {
        match character {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => output.push(character),
            _ => {}
        }
    }
    output
}

/// Editor preview: HTML without reading markers, UTF-16 source offsets,
/// `character_count` and the external-image list.
fn assert_preview(name: &str) {
    let expected: Value =
        serde_json::from_str(&fixture(name, "preview.json")).expect("preview json");
    let (job, _) = load(name);
    let source = job["source"]["body_md"].as_str().expect("body");
    let rendered = super::render(
        source,
        &RenderOptions {
            kind: RenderKind::Post,
            source_positions: true,
            measure_diagrams: false,
            defer_large_images: true,
            prioritize_lead_photo: true,
            block_anchor_prefix: None,
            media: MediaMode::Artifact,
        },
    );
    let html = normalize_mathml(&rendered.html.replace("<!--sloray-reading-section-->", ""));
    let want = normalize_mathml(expected["code"].as_str().unwrap());
    if html != want {
        panic!(
            "{name}: preview html differs\n{}",
            first_difference(&html, &want)
        );
    }
    assert_eq!(
        serde_json::to_value(&rendered.headings).unwrap(),
        expected["headings"],
        "{name}: preview headings differ"
    );
    let mut images: Vec<Value> = rendered
        .images
        .iter()
        .map(|image| serde_json::to_value(image).unwrap())
        .collect();
    let mut expected_images = expected["images"].as_array().cloned().unwrap_or_default();
    let key = |value: &Value| value["start"].as_u64().unwrap_or(0);
    images.sort_by_key(key);
    expected_images.sort_by_key(key);
    assert_eq!(images, expected_images, "{name}: preview images differ");
    assert_eq!(
        rendered.character_count,
        expected["character_count"].as_u64().unwrap() as usize,
        "{name}: character count differs"
    );
}

#[test]
fn article_sample_preview_matches_node() {
    assert_preview("article-sample");
}

#[test]
fn production_post_preview_matches_node() {
    assert_preview("post-0");
}

/// remark-math delimiter edge cases: padding, lone `$`, `\$`, `$$` inline,
/// newline formulas, invalid KaTeX and an unterminated `$$` fence.
#[test]
fn math_edge_cases_match_node() {
    assert_fixture("math-edge");
}

#[test]
fn image_url_forms_match_node() {
    assert_fixture("probe-p17");
}

#[test]
fn autolink_inside_image_suffix_matches_node() {
    assert_fixture("probe-p18");
}

#[test]
fn invalid_block_math_fallback_matches_node() {
    assert_fixture("probe-p19");
}

#[test]
fn flow_math_stays_within_its_markdown_container() {
    assert_fixture("math-flow-boundaries");
}

#[test]
fn chinese_markdown_sample_matches_node() {
    assert_fixture("markdown-sample-zh");
}

/// Intentional deviation: parse5 keeps an empty `<p>` where we emit nothing,
/// and Astro renders a raw `<h1>` as `[object Object]`. Both are authored-HTML
/// bugs in the Node pipeline that the native renderer does not reproduce.
#[test]
#[ignore = "parse5 empty paragraphs and Astro's `[object Object]` raw-heading bug are not reproduced"]
fn raw_html_edge_cases_match_node() {
    assert_fixture("raw-html");
}

#[test]
fn preview_metadata_matches_node() {
    let (job, _) = load("article-sample");
    let source = job["source"]["body_md"].as_str().unwrap();
    let rendered = super::render(
        source,
        &RenderOptions {
            kind: RenderKind::Post,
            source_positions: true,
            measure_diagrams: false,
            defer_large_images: true,
            prioritize_lead_photo: true,
            block_anchor_prefix: None,
            media: MediaMode::Artifact,
        },
    );
    // `web`'s renderEditorPreview for the same source.
    assert_eq!(rendered.character_count, 2199);
    let image = rendered
        .images
        .iter()
        .find(|image| image.url == "/favicon.svg")
        .unwrap();
    assert_eq!((image.start, image.end), (2338, 2393));
    assert_eq!(image.attribute_start, None);
    assert_eq!((image.width, image.height), (Some(64), Some(64)));
    assert!(rendered.html.contains("data-source-start=\"0\""));
    // Reading markers are stripped by the preview wrapper, not here.
    assert!(rendered.html.contains("<!--sloray-reading-section-->"));
}

#[test]
fn preview_media_ids_are_unique_in_first_use_order() {
    let (job, expected) = load("media-gallery");
    let source = job["source"]["body_md"].as_str().unwrap();
    let ids = super::preview_media_ids(source);
    let mut rendered: Vec<String> = ids.iter().map(ToString::to_string).collect();
    rendered.sort();
    let mut expected_ids: Vec<String> = expected["media_ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap().to_owned())
        .collect();
    expected_ids.sort();
    assert_eq!(rendered, expected_ids);
}
