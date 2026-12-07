//! Database-free stdin/stdout oracle for previews and embeds.
//!
//! This is the native counterpart of the old `embed-worker.mjs --worker` and is
//! used only by the build-time differential gate (`sloray render-worker
//! --preview-worker`). It never runs authored code and never opens a network
//! connection; media hydration is intentionally empty, exactly like a preview
//! whose local media lookup failed.

use std::{collections::BTreeSet, io::Write};

use serde_json::{Map, Value, json};

use crate::native_pages::Compiler;

const PROTOCOL: u8 = 1;
const INPUT_LIMIT: usize = 512_000;
const MARKDOWN_LIMIT: usize = 2_100_000;
const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const MAX_COMMENTS: usize = 20;
const MAX_BLOCKS: usize = 32;

enum Request {
    Embed {
        html: String,
        css: String,
        ts: String,
    },
    Comments(Vec<String>),
    Editor {
        markdown: String,
        source_positions: bool,
        measure_diagrams: bool,
        all_images: bool,
    },
    Page(Vec<(String, i64, Option<String>)>),
}

impl Request {
    fn embed(html: String, css: String, ts: String) -> Self {
        Self::Embed { html, css, ts }
    }
}

pub async fn run() -> anyhow::Result<()> {
    let compiler = Compiler::new();
    let input = std::io::stdin();
    write_line(&format!(r#"{{"ready":true,"protocol":{PROTOCOL}}}"#))?;
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let request = line.trim_end_matches(['\r', '\n']);
        let reply = match parse(request) {
            Ok(request) => respond(&compiler, request).await,
            Err(()) => json!({ "error": "invalid" }).to_string(),
        };
        let reply = if reply.len() > MAX_RESPONSE_BYTES {
            json!({ "error": "render_failed" }).to_string()
        } else {
            reply
        };
        write_line(&reply)?;
    }
}

fn write_line(line: &str) -> std::io::Result<()> {
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    writeln!(output, "{line}")?;
    output.flush()
}

async fn respond(compiler: &Compiler, request: Request) -> String {
    match request {
        Request::Embed { html, css, ts } => match compiler.document(&html, &css, &ts).await {
            Ok(crate::native_pages::Document::Ready(srcdoc)) => {
                json!({ "srcdoc": srcdoc }).to_string()
            }
            Ok(crate::native_pages::Document::Invalid(Some(message))) => {
                json!({ "error": "compile", "message": message }).to_string()
            }
            Ok(crate::native_pages::Document::Invalid(None)) => {
                json!({ "error": "invalid" }).to_string()
            }
            Err(_) => json!({ "error": "render_failed" }).to_string(),
        },
        Request::Comments(sources) => {
            let comments = sources
                .iter()
                .map(|source| sloray_content::comment_markdown::render(source))
                .collect::<Vec<_>>();
            json!({ "comments": comments }).to_string()
        }
        Request::Editor {
            markdown,
            source_positions,
            measure_diagrams,
            all_images,
        } => {
            let preview = sloray_content::render::render_preview(
                &markdown,
                &sloray_content::render::PreviewOptions {
                    source_positions,
                    measure_diagrams,
                    all_images,
                },
                &sloray_content::render::PreviewMediaMap::new(),
            );
            match serde_json::to_value(preview) {
                Ok(preview) => json!({ "preview": preview }).to_string(),
                Err(_) => json!({ "error": "render_failed" }).to_string(),
            }
        }
        Request::Page(blocks) => {
            let media = sloray_content::render::PreviewMediaMap::new();
            let blocks = blocks
                .into_iter()
                .map(|(markdown, index, anchor_prefix)| {
                    let rendered = sloray_content::render::render_page_block(
                        &markdown,
                        anchor_prefix.as_deref(),
                        &media,
                    );
                    json!({
                        "index": index,
                        "code": rendered.code,
                        "headings": rendered.headings,
                    })
                })
                .collect::<Vec<_>>();
            json!({ "blocks": blocks }).to_string()
        }
    }
}

fn parse(line: &str) -> Result<Request, ()> {
    if line.len() >= MAX_FRAME_BYTES {
        return Err(());
    }
    let value: Value = serde_json::from_str(line).map_err(|_| ())?;
    let object = value.as_object().ok_or(())?;
    match object.get("kind").and_then(Value::as_str) {
        Some("comment_preview") => comments(object),
        Some("page_preview") => page(object),
        Some("editor_preview") => editor(object),
        _ => embed(object),
    }
}

fn text<'a>(object: &'a Map<String, Value>, name: &str) -> Result<&'a str, ()> {
    object.get(name).and_then(Value::as_str).ok_or(())
}

fn comments(object: &Map<String, Value>) -> Result<Request, ()> {
    let sources = object.get("sources").and_then(Value::as_array).ok_or(())?;
    if sources.len() > MAX_COMMENTS {
        return Err(());
    }
    let mut bytes = 0usize;
    let mut parsed = Vec::with_capacity(sources.len());
    for source in sources {
        let source = source.as_str().ok_or(())?;
        bytes = bytes.saturating_add(source.len());
        if bytes > INPUT_LIMIT {
            return Err(());
        }
        parsed.push(source.to_owned());
    }
    Ok(Request::Comments(parsed))
}

fn page(object: &Map<String, Value>) -> Result<Request, ()> {
    let blocks = object.get("blocks").and_then(Value::as_array).ok_or(())?;
    if blocks.len() > MAX_BLOCKS {
        return Err(());
    }
    let mut seen = BTreeSet::new();
    let mut bytes = 0usize;
    let mut parsed = Vec::with_capacity(blocks.len());
    for block in blocks {
        let block = block.as_object().ok_or(())?;
        let index = block.get("index").and_then(integer).ok_or(())?;
        if !(0..MAX_BLOCKS as i64).contains(&index) || !seen.insert(index) {
            return Err(());
        }
        let markdown = text(block, "markdown")?;
        let anchor_prefix = match block.get("anchor_prefix") {
            None => None,
            Some(Value::String(prefix)) => Some(prefix.clone()),
            Some(_) => return Err(()),
        };
        if let Some(prefix) = &anchor_prefix
            && prefix != &format!("page:{}:", index + 1)
        {
            return Err(());
        }
        bytes = bytes.saturating_add(markdown.len());
        if bytes > MARKDOWN_LIMIT {
            return Err(());
        }
        parsed.push((markdown.to_owned(), index, anchor_prefix));
    }
    Ok(Request::Page(parsed))
}

fn editor(object: &Map<String, Value>) -> Result<Request, ()> {
    let markdown = text(object, "markdown")?;
    if markdown.len() > MARKDOWN_LIMIT {
        return Err(());
    }
    let flag = |name: &str, default: bool| match object.get(name) {
        None => Ok(default),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(()),
    };
    Ok(Request::Editor {
        markdown: markdown.to_owned(),
        source_positions: flag("source_positions", true)?,
        measure_diagrams: flag("measure_diagrams", false)?,
        all_images: flag("all_images", false)?,
    })
}

fn embed(object: &Map<String, Value>) -> Result<Request, ()> {
    let html = text(object, "html")?;
    let css = text(object, "css")?;
    let ts = text(object, "ts")?;
    let bytes = html
        .len()
        .saturating_add(css.len())
        .saturating_add(ts.len());
    if bytes > INPUT_LIMIT {
        return Err(());
    }
    Ok(Request::embed(
        html.to_owned(),
        css.to_owned(),
        ts.to_owned(),
    ))
}

fn integer(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| {
        value
            .as_f64()
            .filter(|value| value.fract() == 0.0)
            .map(|value| value as i64)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embed_requests_accept_extra_fields_but_require_strings() {
        let line = r#"{"html":"<p>x</p>","css":"","ts":"const a: number = 1;","height":320}"#;
        assert!(matches!(parse(line), Ok(Request::Embed { .. })));
        assert!(parse(r#"{"html":1,"css":"","ts":""}"#).is_err());
        assert!(parse("not json").is_err());
    }

    #[test]
    fn comment_lists_are_bounded_like_the_previous_worker() {
        let twenty = json!({
            "kind": "comment_preview",
            "sources": vec!["x"; MAX_COMMENTS],
        });
        assert!(matches!(
            parse(&twenty.to_string()),
            Ok(Request::Comments(sources)) if sources.len() == MAX_COMMENTS
        ));
        let twenty_one = json!({
            "kind": "comment_preview",
            "sources": vec!["x"; MAX_COMMENTS + 1],
        });
        assert!(parse(&twenty_one.to_string()).is_err());
    }

    #[test]
    fn editor_flags_default_to_the_worker_contract() {
        let line = r#"{"kind":"editor_preview","markdown":"x"}"#;
        match parse(line).unwrap() {
            Request::Editor {
                source_positions,
                measure_diagrams,
                all_images,
                ..
            } => {
                assert!(source_positions);
                assert!(!measure_diagrams);
                assert!(!all_images);
            }
            _ => panic!("wrong request kind"),
        }
        assert!(parse(r#"{"kind":"editor_preview","markdown":"x","all_images":null}"#).is_err());
    }

    #[test]
    fn page_blocks_reject_duplicate_indexes_and_wrong_prefixes() {
        let duplicate = r#"{"kind":"page_preview","blocks":[{"index":1,"markdown":"a"},{"index":1,"markdown":"b"}]}"#;
        assert!(parse(duplicate).is_err());
        let prefix = r#"{"kind":"page_preview","blocks":[{"index":3,"markdown":"a","anchor_prefix":"page:1:"}]}"#;
        assert!(parse(prefix).is_err());
        let valid = r#"{"kind":"page_preview","blocks":[{"index":3,"markdown":"a","anchor_prefix":"page:4:"}]}"#;
        assert!(matches!(parse(valid), Ok(Request::Page(_))));
    }

    #[tokio::test]
    async fn embed_reply_is_a_sandboxed_document() {
        let reply = respond(
            &Compiler::new(),
            Request::Embed {
                html: "<output></output>".into(),
                css: "output{color:teal}".into(),
                ts: "const value: number = 1;".into(),
            },
        )
        .await;
        let reply: Value = serde_json::from_str(&reply).unwrap();
        let srcdoc = reply["srcdoc"].as_str().unwrap();
        assert!(srcdoc.contains("default-src 'none'"));
        assert!(srcdoc.contains("data:text/javascript;base64,"));
    }

    #[tokio::test]
    async fn editor_reply_matches_the_editor_json_shape() {
        let reply = respond(
            &Compiler::new(),
            Request::Editor {
                markdown: "hello world".into(),
                source_positions: true,
                measure_diagrams: false,
                all_images: true,
            },
        )
        .await;
        let reply: Value = serde_json::from_str(&reply).unwrap();
        assert!(
            reply["preview"]["html"]
                .as_str()
                .unwrap()
                .contains("hello world")
        );
        assert_eq!(reply["preview"]["character_count"], 10);
        assert!(reply["preview"]["images"].is_array());
        assert!(reply["preview"].get("diagrams").is_none());
    }
}
