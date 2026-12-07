//! Lift `$$` fences out of paragraphs.
//!
//! micromark's `mathFlow` is a block construct: it interrupts a paragraph and
//! the surrounding text becomes two paragraphs. comrak keeps everything in one
//! paragraph, so the inline pass drops the fence content and this pass splits
//! the remaining inline children around each fence.

use super::Render;
use super::math_scan::Region;
use super::tree::{Node, Span, element};

/// Split paragraphs that overlap a flow formula.
pub fn split(state: &Render<'_>, nodes: Vec<Node>, document: bool) -> Vec<Node> {
    let Some(mut span) = cover(&nodes) else {
        return nodes;
    };
    if document {
        span.end = state.source.len();
    }
    let paragraphs: Vec<_> = nodes
        .iter()
        .filter(|node| node.tag() == Some("p"))
        .filter_map(Node::span)
        .collect();
    let regions = super::math_scan::flow_regions(state.source, span, |start| {
        paragraphs
            .get(paragraphs.partition_point(|paragraph| paragraph.end <= start))
            .is_some_and(|paragraph| paragraph.start <= start)
    });
    if regions.is_empty() {
        return nodes;
    }
    let mut output = Vec::new();
    for node in nodes {
        let Some(node_span) = node.span() else {
            output.push(node);
            continue;
        };
        let overlapping: Vec<Region> = regions
            .iter()
            .filter(|region| region.start < node_span.end && node_span.start < region.end)
            .cloned()
            .collect();
        if overlapping.is_empty() {
            output.push(node);
            continue;
        }
        if node.tag() == Some("p") {
            split_paragraph(node, &overlapping, &mut output);
        }
    }
    output
}

fn cover(nodes: &[Node]) -> Option<Span> {
    let mut span: Option<Span> = None;
    for node in nodes {
        let Some(node_span) = node.span() else {
            continue;
        };
        span = Some(match span {
            Some(current) => Span {
                start: current.start.min(node_span.start),
                end: current.end.max(node_span.end),
            },
            None => node_span,
        });
    }
    span
}

fn split_paragraph(node: Node, regions: &[Region], output: &mut Vec<Node>) {
    let Some(span) = node.span() else {
        output.push(node);
        return;
    };
    let Node::Element { children, .. } = node else {
        return;
    };
    let mut children = children;
    let mut cursor = 0;
    let mut start = span.start;
    for region in regions {
        let mut piece = Vec::new();
        while cursor < children.len()
            && children[cursor]
                .span()
                .is_none_or(|child| child.start < region.start)
        {
            let child = std::mem::replace(&mut children[cursor], Node::text(""));
            piece.push(child);
            cursor += 1;
        }
        push_paragraph(output, start, piece);
        if region.start >= span.start {
            output.push(super::math::flow(&region.tex).with_span(Some(Span {
                start: region.start,
                end: region.node_end,
            })));
        }
        while cursor < children.len()
            && children[cursor]
                .span()
                .is_none_or(|child| child.start < region.end)
        {
            cursor += 1;
        }
        start = region.end;
    }
    push_paragraph(output, start, children.drain(cursor..).collect());
}

fn push_paragraph(output: &mut Vec<Node>, start: usize, mut children: Vec<Node>) {
    trim(&mut children);
    if !children.is_empty() {
        let end = children
            .iter()
            .filter_map(Node::span)
            .map(|span| span.end)
            .max()
            .unwrap_or(start);
        output.push(element("p", Vec::new(), children).with_span(Some(Span {
            start,
            end: end.max(start),
        })));
    }
}

/// Drop whitespace-only text at the paragraph edges left by the fence lines.
fn trim(nodes: &mut Vec<Node>) {
    while nodes
        .first()
        .is_some_and(|node| matches!(node, Node::Text { value, .. } if value.trim().is_empty()))
    {
        nodes.remove(0);
    }
    while nodes
        .last()
        .is_some_and(|node| matches!(node, Node::Text { value, .. } if value.trim().is_empty()))
    {
        nodes.pop();
    }
    if let Some(Node::Text { value, .. }) = nodes.first_mut()
        && let Some(rest) = value.strip_prefix('\n')
    {
        *value = rest.to_owned();
    }
    if let Some(Node::Text { value, .. }) = nodes.last_mut()
        && let Some(rest) = value.strip_suffix('\n')
    {
        *value = rest.to_owned();
    }
}
