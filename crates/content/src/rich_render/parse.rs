//! Markdown (CommonMark + GFM) to the tree used by the rest of the pipeline.

use comrak::arena_tree::Node as AstNode;
use comrak::nodes::{Ast, ListType, NodeHeading, NodeList, NodeValue, Sourcepos, TableAlignment};
use comrak::{Arena, Options, parse_document};
use uuid::Uuid;

use super::Render;
use super::tree::{Node, Span, attr, bool_attr, element, text};
use crate::rich_render::footnotes::Definition;

pub fn line_starts(source: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (index, byte) in source.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(index + 1);
        }
    }
    starts
}

fn offset(source: &str, starts: &[usize], position: comrak::nodes::LineColumn) -> usize {
    let line = position
        .line
        .saturating_sub(1)
        .min(starts.len().saturating_sub(1));
    (starts[line] + position.column.saturating_sub(1)).min(source.len())
}

/// Exclusive byte span for a comrak source position.
pub(crate) fn span_for(state: &Render<'_>, position: Sourcepos) -> Span {
    let start = offset(state.source, &state.line_starts, position.start);
    let end = offset(state.source, &state.line_starts, position.end) + 1;
    Span {
        start,
        end: end.max(start).min(state.source.len()),
    }
}

/// Build the document tree plus collected metadata.
pub fn document(state: &mut Render<'_>) -> Vec<Node> {
    let mut options = Options::default();
    options.extension.table = true;
    options.extension.footnotes = true;
    options.extension.strikethrough = true;
    options.extension.tasklist = true;
    options.extension.autolink = true;
    options.extension.math_dollars = true;
    options.extension.math_code = true;
    options.parse.smart = false;
    let arena = Arena::new();
    let root = parse_document(&arena, state.source, &options);

    super::gallery::discover(state, root);
    let mut blocks = Vec::new();
    for child in root.children() {
        let data = child.data.borrow();
        if let NodeValue::FootnoteDefinition(definition) = &data.value {
            let nodes = block_children(state, child, false);
            state.footnotes.push(Definition {
                name: definition.name.clone(),
                nodes,
            });
            continue;
        }
        drop(data);
        blocks.extend(block(state, child));
    }
    let mut nodes = Vec::with_capacity(blocks.len() * 2 + 1);
    let blocks = super::flow::split(state, blocks, true);
    for (index, block) in blocks.into_iter().enumerate() {
        if index > 0 {
            nodes.push(Node::newline());
        }
        nodes.push(block);
    }
    if let Some(section) = super::footnotes::section(state) {
        if !nodes.is_empty() {
            nodes.push(Node::newline());
        }
        nodes.push(section);
    }
    nodes = super::raw::expand(nodes);
    super::table::foster(&mut nodes);
    nodes
}

fn block<'a>(state: &mut Render<'_>, node: &'a AstNode<'a, std::cell::RefCell<Ast>>) -> Vec<Node> {
    let data = node.data.borrow();
    let span = Some(span_for(state, data.sourcepos));
    match &data.value {
        NodeValue::Document => Vec::new(),
        NodeValue::Paragraph => {
            let mut children = super::inline::container(state, node);
            if let Some(span) = span
                && state.galleries.contains_key(&span.start)
            {
                // `galleryBlocks` rebuilds the paragraph from its images, so the
                // opener and closer lines never reach later plugins.
                children.retain(|child| child.tag() == Some("img"));
            }
            vec![element("p", Vec::new(), children).with_span(span)]
        }
        NodeValue::Heading(heading) => heading_block(state, node, data.sourcepos, heading)
            .into_iter()
            .collect(),
        NodeValue::BlockQuote => {
            let blocks = block_children(state, node, false);
            let blocks = super::flow::split(state, blocks, false);
            let mut children = vec![Node::newline()];
            for (index, block) in blocks.into_iter().enumerate() {
                if index > 0 {
                    children.push(Node::newline());
                }
                children.push(block);
            }
            children.push(Node::newline());
            vec![element("blockquote", Vec::new(), children).with_span(span)]
        }
        NodeValue::List(list) => vec![list_block(state, node, list, data.sourcepos)],
        NodeValue::Table(table) => vec![super::table::build(state, node, table).with_span(span)],
        NodeValue::ThematicBreak => vec![element("hr", Vec::new(), Vec::new()).with_span(span)],
        NodeValue::CodeBlock(code) => vec![super::code::block(state, code, data.sourcepos)],
        NodeValue::HtmlBlock(html) => {
            let mut literal = html.literal.as_str();
            while literal.ends_with('\n') {
                literal = &literal[..literal.len() - 1];
            }
            vec![Node::Html {
                html: literal.to_owned(),
                span,
            }]
        }
        _ => Vec::new(),
    }
}

fn block_children<'a>(
    state: &mut Render<'_>,
    node: &'a AstNode<'a, std::cell::RefCell<Ast>>,
    tight: bool,
) -> Vec<Node> {
    let mut output = Vec::new();
    for child in node.children() {
        let data = child.data.borrow();
        if tight && matches!(data.value, NodeValue::Paragraph) {
            let children = super::inline::container(state, child);
            output.extend(children);
        } else {
            drop(data);
            output.extend(block(state, child));
        }
    }
    output
}

fn heading_block<'a>(
    state: &mut Render<'_>,
    node: &'a AstNode<'a, std::cell::RefCell<Ast>>,
    sourcepos: Sourcepos,
    heading: &NodeHeading,
) -> Option<Node> {
    let level = heading.level.clamp(1, 6);
    let children = super::inline::container(state, node);
    Some(
        element(&format!("h{level}"), Vec::new(), children)
            .with_span(Some(span_for(state, sourcepos))),
    )
}

fn list_block<'a>(
    state: &mut Render<'_>,
    node: &'a AstNode<'a, std::cell::RefCell<Ast>>,
    list: &NodeList,
    sourcepos: Sourcepos,
) -> Node {
    let ordered = list.list_type == ListType::Ordered;
    let tag = if ordered { "ol" } else { "ul" };
    let mut attrs = Vec::new();
    if ordered && list.start != 1 {
        attrs.push(attr("start", list.start.to_string()));
    }
    if list.is_task_list {
        attrs.push(attr("class", "contains-task-list"));
    }
    let mut children = vec![Node::newline()];
    for (index, child) in node.children().enumerate() {
        if index > 0 {
            children.push(Node::newline());
        }
        children.push(item(state, child, list.tight));
    }
    children.push(Node::newline());
    // remark ends a list at its last item's last character; comrak's block
    // position can include the following blank line.
    let span = span_for(state, sourcepos);
    let end = span.start + state.source[span.start..span.end].trim_end().len();
    element(tag, attrs, children).with_span(Some(Span {
        start: span.start,
        end,
    }))
}

fn item<'a>(
    state: &mut Render<'_>,
    node: &'a AstNode<'a, std::cell::RefCell<Ast>>,
    tight: bool,
) -> Node {
    let data = node.data.borrow();
    let span = Some(span_for(state, data.sourcepos));
    let task = match &data.value {
        NodeValue::TaskItem(marker) => Some(*marker),
        _ => None,
    };
    let mut attrs = Vec::new();
    if task.is_some() {
        attrs.push(attr("class", "task-list-item"));
    }
    let mut children = Vec::new();
    if let Some(marker) = task {
        let label = task_label(node);
        let mut input_attrs = vec![attr("type", "checkbox")];
        if marker.is_some() {
            input_attrs.push(bool_attr("checked"));
        }
        input_attrs.push(bool_attr("disabled"));
        input_attrs.push(attr("aria-label", label));
        children.push(element("input", input_attrs, Vec::new()));
        children.push(text(" "));
    }
    if tight {
        let mut added_block = false;
        for child in node.children() {
            let data = child.data.borrow();
            if matches!(data.value, NodeValue::Paragraph) {
                children.extend(super::inline::container(state, child));
            } else {
                drop(data);
                if let Some(block) = block(state, child).into_iter().next() {
                    children.push(Node::newline());
                    children.push(block);
                    added_block = true;
                }
            }
        }
        if added_block {
            children.push(Node::newline());
        }
    } else {
        let blocks = block_children(state, node, false);
        let blocks = super::flow::split(state, blocks, false);
        children.push(Node::newline());
        for (index, block) in blocks.into_iter().enumerate() {
            if index > 0 {
                children.push(Node::newline());
            }
            children.push(block);
        }
        children.push(Node::newline());
    }
    element("li", attrs, children).with_span(span)
}

fn task_label<'a>(item: &'a AstNode<'a, std::cell::RefCell<Ast>>) -> String {
    let Some(paragraph) = item
        .children()
        .find(|child| matches!(child.data.borrow().value, NodeValue::Paragraph))
    else {
        return "任务状态".into();
    };
    let mut label = String::new();
    for child in paragraph.children() {
        let data = child.data.borrow();
        match &data.value {
            NodeValue::Text(value)
            | NodeValue::Code(comrak::nodes::NodeCode { literal: value, .. }) => {
                label.push_str(value)
            }
            NodeValue::SoftBreak | NodeValue::LineBreak => label.push(' '),
            NodeValue::Image(link) => label.push_str(&link.title),
            _ => {}
        }
    }
    let label: String = label.trim().chars().take(160).collect();
    if label.is_empty() {
        "任务状态".into()
    } else {
        label
    }
}

fn span_for_source(source: &str, starts: &[usize], position: Sourcepos) -> Option<(usize, usize)> {
    let start = offset(source, starts, position.start);
    let end = (offset(source, starts, position.end) + 1).min(source.len());
    (start < end).then_some((start, end))
}

/// `preview_media_ids`: first-use source order, including reference definitions.
pub fn media_ids(source: &str) -> Vec<Uuid> {
    let starts = line_starts(source);
    let mut options = Options::default();
    options.extension.table = true;
    options.extension.footnotes = true;
    options.extension.strikethrough = true;
    options.extension.tasklist = true;
    options.extension.autolink = true;
    let arena = Arena::new();
    let root = parse_document(&arena, source, &options);
    let mut ids = Vec::new();
    for node in root.descendants() {
        let data = node.data.borrow();
        if let NodeValue::Image(link) = &data.value
            && let Some(id) = media_reference(&link.url)
            && !ids.contains(&id)
            && let Some(span) = span_for_source(source, &starts, data.sourcepos)
            && source
                .get(span.0..span.1)
                .is_some_and(|text| text.ends_with(')'))
        {
            ids.push(id);
        }
    }
    ids
}

pub(crate) fn media_reference(url: &str) -> Option<Uuid> {
    let id = url.strip_prefix("media:")?;
    if id.len() != 36
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
    {
        return None;
    }
    Uuid::parse_str(id).ok()
}

pub(crate) fn alignment(alignment: TableAlignment) -> Option<&'static str> {
    match alignment {
        TableAlignment::None => None,
        TableAlignment::Left => Some("left"),
        TableAlignment::Center => Some("center"),
        TableAlignment::Right => Some("right"),
    }
}

/// Collect a plain-text label from an AST subtree.
pub(crate) fn ast_text<'a>(node: &'a AstNode<'a, std::cell::RefCell<Ast>>) -> String {
    let mut output = String::new();
    for descendant in node.descendants() {
        let data = descendant.data.borrow();
        match &data.value {
            NodeValue::Text(value)
            | NodeValue::Code(comrak::nodes::NodeCode { literal: value, .. }) => {
                output.push_str(value);
            }
            NodeValue::SoftBreak | NodeValue::LineBreak => output.push(' '),
            _ => {}
        }
    }
    output
}
