//! Inline Markdown conversion: emphasis, code, links, images and formulas.

use comrak::arena_tree::Node as AstNode;
use comrak::nodes::{Ast, NodeValue, Sourcepos};

use super::Render;
use super::tree::{Node, Span, attr, element, text};

pub(crate) use super::photo_attrs::{PHOTO_KEYS, parse_photo_attributes};

/// Source span of a comrak node, clamped to character boundaries.
///
/// comrak reports table-cell ends inside `\|` escapes and can land between the
/// bytes of a multi-byte character; slicing the source at such an offset would
/// silently drop the text.
pub(crate) fn span_of(state: &Render<'_>, position: Sourcepos) -> Span {
    let span = super::parse::span_for(state, position);
    let start = state
        .source
        .floor_char_boundary(span.start.min(state.source.len()));
    let end = state
        .source
        .ceil_char_boundary(span.end.min(state.source.len()));
    Span {
        start,
        end: end.max(start),
    }
}

pub(crate) fn container<'a>(
    state: &mut Render<'_>,
    parent: &'a AstNode<'a, std::cell::RefCell<Ast>>,
) -> Vec<Node> {
    let span = span_of(state, parent.data.borrow().sourcepos);
    let regions = super::math_scan::container(state.source, span);
    let previous = std::mem::replace(&mut state.regions, regions);
    let previous_cursor = std::mem::replace(&mut state.region_cursor, 0);
    let previous_suppress = state.suppress_until.take();
    let previous_text = std::mem::replace(&mut state.text_cursor, span.start);
    let output = nodes(state, parent);
    state.regions = previous;
    state.region_cursor = previous_cursor;
    state.suppress_until = previous_suppress;
    state.text_cursor = previous_text;
    output
}

/// First unconsumed formula that opens exactly at `offset`.
fn starting_region(state: &Render<'_>, offset: usize) -> Option<(usize, super::math_scan::Region)> {
    state
        .regions
        .iter()
        .enumerate()
        .skip(state.region_cursor)
        .find(|(_, region)| region.start == offset)
        .map(|(index, region)| (index, region.clone()))
}

/// True when the node lies entirely inside an unconsumed formula.
fn inside_region(state: &Render<'_>, span: Span) -> bool {
    state
        .regions
        .iter()
        .skip(state.region_cursor)
        .any(|region| region.start <= span.start && span.end <= region.end)
}

pub(crate) fn nodes<'a>(
    state: &mut Render<'_>,
    parent: &'a AstNode<'a, std::cell::RefCell<Ast>>,
) -> Vec<Node> {
    let children: Vec<_> = parent.children().collect();
    let mut output = Vec::new();
    for (index, child) in children.iter().enumerate() {
        let data = child.data.borrow();
        let span = span_of(state, data.sourcepos);
        if let Some(end) = state.suppress_until {
            if span.start < end {
                let tail = match &data.value {
                    NodeValue::Text(value) if span.end > end => Some(value.clone()),
                    _ => None,
                };
                if let Some(value) = tail {
                    state.suppress_until = None;
                    let located = super::inline_text::locate(state, &value, span);
                    state.text_cursor = located.end;
                    super::inline_text::push_text(state, &value, located, end, &mut output);
                    continue;
                }
                if span.end <= end {
                    continue;
                }
            }
            state.suppress_until = None;
        }
        if !matches!(data.value, NodeValue::Text(_))
            && let Some((position, region)) = starting_region(state, span.start)
        {
            state.region_cursor = position + 1;
            if region.flow {
                state.suppress_until = Some(region.end);
                continue;
            }
            output.extend(super::math::inline_region(state, &region));
            if region.end > span.end {
                state.suppress_until = Some(region.end);
            }
            continue;
        }
        if inside_region(state, span) {
            continue;
        }
        match &data.value {
            NodeValue::Text(value) => {
                let mut value = value.as_str();
                let mut from = span.start;
                if state.trim_until > span.start {
                    let skip = (state.trim_until - span.start).min(value.len());
                    value = &value[skip..];
                    from += skip;
                    state.trim_until = 0;
                }
                let located = super::inline_text::locate(
                    state,
                    value,
                    Span {
                        start: from,
                        ..span
                    },
                );
                state.text_cursor = located.end;
                super::inline_text::push_text(state, value, located, from, &mut output);
            }
            NodeValue::SoftBreak => output.push(Node::Text {
                value: "\n".into(),
                span: Some(span),
            }),
            NodeValue::LineBreak => {
                output.push(element("br", Vec::new(), Vec::new()).with_span(Some(span)));
                output.push(Node::Text {
                    value: "\n".into(),
                    span: Some(span),
                });
            }
            NodeValue::Code(code) => {
                output.push(
                    element("code", Vec::new(), vec![text(code.literal.clone())])
                        .with_span(Some(span)),
                );
            }
            NodeValue::HtmlInline(value) => {
                output.push(Node::Html {
                    html: value.clone(),
                    span: Some(span),
                });
            }
            NodeValue::Emph => {
                let children = nodes(state, child);
                output.push(element("em", Vec::new(), children).with_span(Some(span)));
            }
            NodeValue::Strong => {
                let children = nodes(state, child);
                output.push(element("strong", Vec::new(), children).with_span(Some(span)));
            }
            NodeValue::Strikethrough => {
                let children = nodes(state, child);
                output.push(element("del", Vec::new(), children).with_span(Some(span)));
            }
            NodeValue::Link(link) => {
                let children = nodes(state, child);
                let mut attrs = vec![attr("href", super::util::normalize_uri(&link.url))];
                if !link.title.is_empty() {
                    attrs.push(attr("title", link.title.clone()));
                }
                output.push(element("a", attrs, children).with_span(Some(span)));
            }
            NodeValue::Image(link) => {
                let next = children.get(index + 1).map(|next| next.data.borrow());
                let next_text = next.as_ref().and_then(|next| match &next.value {
                    NodeValue::Text(value) => Some(value.as_str()),
                    _ => None,
                });
                output.push(super::photo_attrs::image(
                    state,
                    child,
                    &link.url,
                    &link.title,
                    span,
                    next_text,
                ));
            }
            NodeValue::Math(math) => {
                let display = math.display_math;
                let nodes = super::math::node(state, &math.literal, display, false);
                output.extend(nodes.into_iter().map(|node| node.with_span(Some(span))));
            }
            NodeValue::FootnoteReference(reference) => {
                output.push(footnote_reference(state, &reference.name).with_span(Some(span)));
            }
            _ => {}
        }
    }
    output
}

fn footnote_reference(state: &mut Render<'_>, name: &str) -> Node {
    let count = state
        .footnote_counts
        .entry(name.to_owned())
        .and_modify(|count| *count += 1)
        .or_insert(1);
    if !state.footnote_order.iter().any(|item| item == name) {
        state.footnote_order.push(name.to_owned());
    }
    let index = state
        .footnote_order
        .iter()
        .position(|item| item == name)
        .map_or(1, |position| position + 1);
    let suffix = if *count > 1 {
        format!("-{count}")
    } else {
        String::new()
    };
    let encoded = super::util::encode_uri_component(name);
    let anchor = element(
        "a",
        vec![
            attr("href", format!("#fn-{encoded}")),
            attr("id", format!("fnref-{encoded}{suffix}")),
            attr("data-footnote-ref", ""),
            attr("aria-describedby", "footnote-label"),
        ],
        vec![text(index.to_string())],
    );
    element("sup", Vec::new(), vec![anchor])
}
