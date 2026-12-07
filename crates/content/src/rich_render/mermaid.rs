//! Mermaid fences stay browser-rendered (ADR-0028); the server emits the
//! source-copy wrapper, viewport placeholder and measurement protocol.

use regex::Regex;
use std::sync::OnceLock;

use super::Render;
use super::tree::{Node, Span, attr, bool_attr, element, text};
use super::util::fingerprint;

pub struct Dimensions {
    pub width: u64,
    pub height: u64,
}

fn opening_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| Regex::new(r"^(?:`{3,}|~{3,})[ \t]*mermaid").expect("regex"))
}

fn attribute_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| Regex::new(r"[ \t]placeholder=([^\s]*)").expect("regex"))
}

fn data_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"^([1-9]\d{0,5})x([1-9]\d{0,5}):([a-f0-9]{16})$").expect("regex")
    })
}

/// `mermaidPlaceholders`: parse only the opening fence line at `offset`.
pub fn placeholder(state: &mut Render<'_>, offset: usize, source: &str) -> Option<Dimensions> {
    let newline = state.source[offset..]
        .find('\n')
        .map_or(state.source.len(), |index| offset + index);
    let line = state.source[offset..newline].trim_end();
    let opening = opening_regex().find(line)?;
    if !line[opening.end()..].is_empty() && !line[opening.end()..].starts_with([' ', '\t']) {
        return None;
    }
    let attribute = attribute_regex().captures(&line[opening.end()..]);
    if attribute.is_none() && !state.options.measure_diagrams {
        return None;
    }
    let fingerprint = fingerprint(source);
    if let Some(attribute) = attribute.as_ref() {
        let data = data_regex().captures(&attribute[1])?;
        if data[3] == fingerprint {
            return Some(Dimensions {
                width: data[1].parse().ok()?,
                height: data[2].parse().ok()?,
            });
        }
    }
    if state.options.measure_diagrams {
        let (start, end) = match attribute.as_ref().and_then(|attribute| attribute.get(0)) {
            Some(attribute) => (
                offset + opening.end() + attribute.start(),
                offset + opening.end() + attribute.end(),
            ),
            None => {
                let start = offset + line.len();
                (start, start)
            }
        };
        state.diagrams.push(super::DiagramMeasurement {
            source: source.to_owned(),
            start: super::util::utf16_offset(state.source, start),
            end: super::util::utf16_offset(state.source, end),
            fingerprint,
        });
    }
    None
}

/// Build the `<mermaid-diagram>` wrapper. `code` is the original fenced literal
/// (including its trailing newline); the browser reads it verbatim.
pub fn build(
    _state: &mut Render<'_>,
    literal: &str,
    span: Option<Span>,
    dims: Option<Dimensions>,
) -> Node {
    let style = dims.map(|dims| {
        format!(
            "--diagram-placeholder-width:{}px;--diagram-placeholder-aspect:{}/{}",
            dims.width, dims.width, dims.height
        )
    });
    let mut viewport_attrs = vec![
        attr("class", "mermaid-viewport"),
        attr("role", "region"),
        attr("aria-label", "Mermaid 图表"),
    ];
    if let Some(style) = style {
        viewport_attrs.push(attr("style", style));
    }
    let viewport = element(
        "div",
        viewport_attrs,
        vec![element(
            "span",
            vec![
                attr("class", "mermaid-placeholder"),
                bool_attr("aria-hidden"),
            ],
            Vec::new(),
        )],
    );
    let figure = element(
        "source-copy",
        vec![
            attr("class", "mermaid-figure"),
            attr("data-kind", "mermaid"),
        ],
        vec![viewport],
    );
    let pre = element(
        "pre",
        vec![
            attr("role", "region"),
            attr("tabindex", "0"),
            attr("aria-label", "代码块，可水平滚动"),
        ],
        vec![element(
            "code",
            vec![attr("class", "language-mermaid")],
            vec![text(literal)],
        )],
    );
    let source = element("div", vec![attr("class", "mermaid-source")], vec![pre]);
    element("mermaid-diagram", Vec::new(), vec![figure, source]).with_span(span)
}

/// Replace `<pre><code class="language-mermaid">` after sanitization.
pub fn transform(state: &mut Render<'_>, nodes: &mut [Node]) {
    let mut index = 0;
    while index < nodes.len() {
        if nodes[index].tag() == Some("pre")
            && let Some(code) = nodes[index]
                .children()
                .iter()
                .find(|child| child.tag() == Some("code"))
            && code.has_class("language-mermaid")
        {
            let literal: String = code
                .children()
                .iter()
                .filter_map(|child| match child {
                    Node::Text { value, .. } => Some(value.as_str()),
                    _ => None,
                })
                .collect();
            let span = nodes[index].span();
            let offset = span.map_or(0, |span| span.start);
            let dims = placeholder(state, offset, &literal);
            nodes[index] = build(state, &literal, span, dims);
            index += 1;
            continue;
        }
        if let Some(children) = nodes[index].children_mut() {
            transform(state, children);
        }
        index += 1;
    }
}
