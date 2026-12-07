//! Checked-in Node golden corpus: fixture table, loader and normalization.

use serde_json::Value;

/// Sort attributes inside MathML tags; KaTeX-rs emits `display` before
/// `xmlns` while Node KaTeX emits the reverse. Attribute order is approved.
pub(super) fn normalize_parts(parts: Vec<Value>) -> Vec<Value> {
    parts
        .into_iter()
        .map(|part| match part {
            Value::String(html) => Value::String(normalize_mathml(&html)),
            other => other,
        })
        .collect()
}

pub(super) fn normalize_mathml(html: &str) -> String {
    let mut output = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(open) = rest.find("<math") {
        output.push_str(&rest[..open]);
        let after = &rest[open..];
        let Some(end) = after.find("</math>") else {
            output.push_str(after);
            return output;
        };
        let (math, tail) = after.split_at(end + "</math>".len());
        output.push_str(&sort_mathml_tags(math));
        rest = tail;
    }
    output.push_str(rest);
    output
}

fn sort_mathml_tags(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut cursor = 0;
    while let Some(open) = value[cursor..].find('<') {
        let start = cursor + open;
        output.push_str(&value[cursor..start]);
        let Some(end) = value[start..].find('>') else {
            output.push_str(&value[start..]);
            return output;
        };
        let end = start + end;
        let tag = &value[start + 1..end];
        let name_end = tag
            .find(|character: char| character.is_whitespace() || character == '/')
            .unwrap_or(tag.len());
        let name = &tag[..name_end];
        if name.starts_with('m') || name == "annotation" || name == "semantics" {
            let attrs = &tag[name_end..];
            let mut list = Vec::new();
            let mut position = 0;
            while let Some(index) = attrs[position..].find('=') {
                let name_start = attrs[..position + index]
                    .rfind(char::is_whitespace)
                    .map_or(0, |offset| offset + 1);
                let key = attrs[name_start..position + index].trim();
                let value_start = position + index + 1;
                let value_end = attrs[value_start..]
                    .find(char::is_whitespace)
                    .map_or(attrs.len(), |offset| value_start + offset);
                if !key.is_empty() {
                    list.push(format!("{key}={}", &attrs[value_start..value_end]));
                }
                position = value_end;
            }
            list.sort();
            output.push('<');
            output.push_str(name);
            for attr in list {
                output.push(' ');
                output.push_str(&attr);
            }
            output.push('>');
        } else {
            output.push_str(&value[start..=end]);
        }
        cursor = end + 1;
    }
    output.push_str(&value[cursor..]);
    output
}

/// Report the first differing region instead of dumping whole documents.
pub(super) fn first_difference(left: &str, right: &str) -> String {
    let left_bytes = left.as_bytes();
    let right_bytes = right.as_bytes();
    let mut index = 0;
    while index < left_bytes.len()
        && index < right_bytes.len()
        && left_bytes[index] == right_bytes[index]
    {
        index += 1;
    }
    let start = left.floor_char_boundary(index.saturating_sub(120));
    let left_end = left.ceil_char_boundary((index + 200).min(left.len()));
    let right_end = right.ceil_char_boundary((index + 200).min(right.len()));
    format!(
        "at byte {index}\n  ours: {:?}\n  node: {:?}",
        &left[start..left_end],
        &right[start..right_end]
    )
}

pub(super) fn fixture(name: &str, suffix: &str) -> String {
    // `name` is one of the checked-in corpus names; this is test-only.
    match format!("{name}.{}", suffix.trim_start_matches('.')).as_str() {
        "article-sample.job.json" => {
            include_str!("../../tests/fixtures/rich-render/article-sample.job.json").into()
        }
        "article-sample.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/article-sample.expected.json").into()
        }
        "post-0.job.json" => {
            include_str!("../../tests/fixtures/rich-render/post-0.job.json").into()
        }
        "post-0.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/post-0.expected.json").into()
        }
        "page-sample.job.json" => {
            include_str!("../../tests/fixtures/rich-render/page-sample.job.json").into()
        }
        "page-sample.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/page-sample.expected.json").into()
        }
        "sanitizer.job.json" => {
            include_str!("../../tests/fixtures/rich-render/sanitizer.job.json").into()
        }
        "sanitizer.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/sanitizer.expected.json").into()
        }
        "footnotes.job.json" => {
            include_str!("../../tests/fixtures/rich-render/footnotes.job.json").into()
        }
        "footnotes.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/footnotes.expected.json").into()
        }
        "media-gallery.job.json" => {
            include_str!("../../tests/fixtures/rich-render/media-gallery.job.json").into()
        }
        "media-gallery.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/media-gallery.expected.json").into()
        }
        "mermaid.job.json" => {
            include_str!("../../tests/fixtures/rich-render/mermaid.job.json").into()
        }
        "mermaid.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/mermaid.expected.json").into()
        }
        "headings-sections.job.json" => {
            include_str!("../../tests/fixtures/rich-render/headings-sections.job.json").into()
        }
        "headings-sections.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/headings-sections.expected.json").into()
        }
        "article-sample.preview.json" => {
            include_str!("../../tests/fixtures/rich-render/article-sample.preview.json").into()
        }
        "post-0.preview.json" => {
            include_str!("../../tests/fixtures/rich-render/post-0.preview.json").into()
        }
        "code-languages.job.json" => {
            include_str!("../../tests/fixtures/rich-render/code-languages.job.json").into()
        }
        "code-languages.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/code-languages.expected.json").into()
        }
        "math-edge.job.json" => {
            include_str!("../../tests/fixtures/rich-render/math-edge.job.json").into()
        }
        "math-edge.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/math-edge.expected.json").into()
        }
        "probe-p17.job.json" => {
            include_str!("../../tests/fixtures/rich-render/probe-p17.job.json").into()
        }
        "probe-p17.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/probe-p17.expected.json").into()
        }
        "probe-p18.job.json" => {
            include_str!("../../tests/fixtures/rich-render/probe-p18.job.json").into()
        }
        "probe-p18.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/probe-p18.expected.json").into()
        }
        "probe-p19.job.json" => {
            include_str!("../../tests/fixtures/rich-render/probe-p19.job.json").into()
        }
        "probe-p19.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/probe-p19.expected.json").into()
        }
        "math-flow-boundaries.job.json" => {
            include_str!("../../tests/fixtures/rich-render/math-flow-boundaries.job.json").into()
        }
        "math-flow-boundaries.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/math-flow-boundaries.expected.json")
                .into()
        }
        "markdown-sample-zh.job.json" => {
            include_str!("../../tests/fixtures/rich-render/markdown-sample-zh.job.json").into()
        }
        "markdown-sample-zh.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/markdown-sample-zh.expected.json").into()
        }
        "raw-html.job.json" => {
            include_str!("../../tests/fixtures/rich-render/raw-html.job.json").into()
        }
        "raw-html.expected.json" => {
            include_str!("../../tests/fixtures/rich-render/raw-html.expected.json").into()
        }
        other => panic!("unknown fixture {other}"),
    }
}

pub(super) fn load(name: &str) -> (Value, Value) {
    (
        serde_json::from_str(&fixture(name, "job.json")).expect("job json"),
        serde_json::from_str(&fixture(name, "expected.json")).expect("expected json"),
    )
}
