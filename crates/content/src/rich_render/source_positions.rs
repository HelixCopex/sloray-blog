//! Editor-preview source offsets and the preview character count.

use super::Render;
use super::tree::{Node, text_content};
use super::util::utf16_offset;

/// Attach `data-source-start`/`data-source-end` to top-level elements.
pub fn mark(state: &Render<'_>, nodes: &mut [Node]) {
    if !state.options.source_positions {
        return;
    }
    for node in nodes.iter_mut() {
        let Some(span) = node.span() else {
            continue;
        };
        if let Node::Raw { html, .. } = node {
            let start = utf16_offset(state.source, span.start);
            let end = utf16_offset(state.source, span.end);
            let position = html.find([' ', '>']).unwrap_or(html.len());
            let attrs = format!(" data-source-start=\"{start}\" data-source-end=\"{end}\"");
            html.insert_str(position, &attrs);
            continue;
        }
        if !node.is_element() {
            continue;
        }
        node.set_attr(
            "data-source-start",
            utf16_offset(state.source, span.start).to_string(),
        );
        node.set_attr(
            "data-source-end",
            utf16_offset(state.source, span.end).to_string(),
        );
    }
}

/// `countPreviewCharacters`: visible text only, excluding footnote machinery,
/// hidden nodes and the alert title.
pub fn character_count(nodes: &[Node]) -> usize {
    count(nodes)
}

fn count(nodes: &[Node]) -> usize {
    let mut total = 0;
    for node in nodes {
        if node.tag().is_some() {
            if node.has_attr("data-footnote-ref")
                || node.has_attr("data-footnote-backref")
                || node.attr("id") == Some("user-content-footnote-label")
                || node.attr("hidden") == Some("")
                || node.has_class("markdown-alert-title")
            {
                continue;
            }
            total += count(node.children());
            continue;
        }
        if matches!(
            node,
            Node::Text { .. } | Node::Formula { .. } | Node::Raw { .. }
        ) {
            total += text_content(node)
                .chars()
                .filter(|character| !character.is_whitespace())
                .count();
        }
    }
    total
}
