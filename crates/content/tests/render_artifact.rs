//! End-to-end tests for the native format-1 compiler and renderer fingerprint.
//!
//! These exercise the same `compile_document` entry point the persisted worker
//! and the stdin/stdout parity protocol use, without a database.

use serde_json::{Value, json};
use sloray_content::render::{self, compile_document};

const VERSION: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn compile(kind: &str, source: Value, previous: Option<&Value>) -> Value {
    let artifact = compile_document(kind, &source, previous, VERSION).expect("compile");
    assert_eq!(artifact.manifest["format"], json!(1));
    assert_eq!(artifact.manifest["renderer_version"], json!(VERSION));
    artifact.manifest
}

#[test]
fn fingerprint_is_a_stable_hex_digest() {
    let fingerprint = render::fingerprint();
    assert_eq!(fingerprint.len(), 64);
    assert!(fingerprint.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_eq!(fingerprint, render::fingerprint());
}

#[test]
fn comment_block_uses_the_closed_whitelist_and_plain_escaping() {
    let markdown = compile(
        "comment",
        json!({"body_md": "**hi** <script>x</script>", "body_format": "markdown_v1"}),
        None,
    );
    let parts = &markdown["blocks"][0]["parts"];
    assert_eq!(
        parts[0],
        json!("<p><strong>hi</strong> &lt;script&gt;x&lt;/script&gt;</p>")
    );
    assert_eq!(markdown["blocks"][0]["headings"], json!([]));

    let plain = compile(
        "comment",
        json!({"body_md": "<b>纯文本</b>", "body_format": "plain"}),
        None,
    );
    assert_eq!(
        plain["blocks"][0]["parts"][0],
        json!("&lt;b&gt;纯文本&lt;/b&gt;")
    );
}

#[test]
fn post_blocks_keep_section_markers_and_media_slots() {
    let media = "11111111-1111-4111-8111-111111111111";
    let source = json!({
        "body_md": format!("![照片](media:{media})\n\n# 标题\n\n段落"),
        "cover_media_id": null,
    });
    let manifest = compile("post", source, None);
    let block = &manifest["blocks"][0];
    let parts = block["parts"].as_array().expect("parts");
    let media_part = parts
        .iter()
        .find(|part| part["kind"] == json!("media"))
        .expect("media slot");
    assert_eq!(media_part["id"], json!(media));
    assert_eq!(media_part["layout"], json!("figure"));
    // Node always emits `eager`, including `false`.
    assert_eq!(media_part["eager"], json!(true));
    assert_eq!(block["headings"][0]["slug"], json!("标题"));
    assert_eq!(block["headings"][0]["depth"], json!(2));

    let artifact = compile_document(
        "post",
        &json!({"body_md": format!("![x](media:{media})")}),
        None,
        VERSION,
    )
    .expect("compile");
    assert_eq!(
        artifact.media_ids,
        vec![uuid::Uuid::parse_str(media).expect("uuid")]
    );
}

#[test]
fn page_blocks_keep_original_design_indexes_and_anchor_prefixes() {
    let source = json!({
        "body_md": "# 正文",
        "design": {"blocks": [
            {"kind": "embed"},
            {"kind": "body"},
            {"kind": "markdown", "text": "# 第二段\n\n[链接](#第二段)"},
            {"kind": "markdown", "text": "   "}
        ]},
    });
    let manifest = compile("page", source, None);
    let blocks = manifest["blocks"].as_array().expect("blocks");
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0]["index"], json!(1));
    assert_eq!(blocks[0]["headings"][0]["slug"], json!("正文"));
    assert_eq!(blocks[1]["index"], json!(2));
    assert_eq!(blocks[1]["headings"][0]["slug"], json!("page:3:第二段"));
    let html = blocks[1]["parts"][0].as_str().expect("html");
    assert!(html.contains("id=\"page:3:第二段\""), "{html}");
    // Node encodes the whole id, including the page-prefix colons.
    assert!(
        html.contains("href=\"#page%3A3%3A%E7%AC%AC%E4%BA%8C%E6%AE%B5\""),
        "{html}"
    );
}

#[test]
fn empty_design_stays_empty_but_missing_design_uses_the_body() {
    let empty = compile(
        "page",
        json!({"body_md": "# 正文", "design": {"blocks": []}}),
        None,
    );
    assert_eq!(empty["blocks"], json!([]));
    let missing = compile("page", json!({"body_md": "# 正文"}), None);
    assert_eq!(missing["blocks"][0]["index"], json!(0));
}

#[test]
fn previous_blocks_are_reused_only_for_the_same_renderer_and_kind() {
    let source = json!({"body_md": "# 正文"});
    let first = compile("page", source.clone(), None);
    let mut previous = first.clone();
    previous["blocks"][0]["parts"] = json!(["cached"]);
    let reused = compile("page", source.clone(), Some(&previous));
    assert_eq!(reused["blocks"][0]["parts"], json!(["cached"]));
    assert_eq!(reused["blocks"][0]["index"], json!(0));

    let mut other_version = previous.clone();
    other_version["renderer_version"] = json!("f".repeat(64));
    let fresh = compile("page", source.clone(), Some(&other_version));
    assert_ne!(fresh["blocks"][0]["parts"], json!(["cached"]));

    let mut other_kind = previous.clone();
    other_kind["kind"] = json!("post");
    let fresh = compile("page", source, Some(&other_kind));
    assert_ne!(fresh["blocks"][0]["parts"], json!(["cached"]));
}

#[test]
fn unknown_kind_and_missing_body_fail_the_job() {
    assert!(compile_document("unknown", &json!({"body_md": "x"}), None, VERSION).is_err());
    assert!(compile_document("post", &json!({"body_md": 1}), None, VERSION).is_err());
}
