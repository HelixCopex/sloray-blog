//! GFM tables and the whitespace `parse5` foster-parents out of them.
//!
//! `mdast-util-to-hast` puts newline text nodes inside `table`/`thead`/`tbody`
//! and `tr`. `rehype-raw` reparses the serialized HTML with parse5, which moves
//! those whitespace-only nodes in front of the table. The blank lines are part
//! of the persisted artifact, so they are reproduced exactly here.

use comrak::arena_tree::Node as AstNode;
use comrak::nodes::{Ast, NodeTable, NodeValue};
use std::cell::RefCell;

use super::Render;
use super::parse;
use super::tree::{Node, element, text};

pub fn build<'a>(
    state: &mut Render<'_>,
    node: &'a AstNode<'a, RefCell<Ast>>,
    table: &NodeTable,
) -> Node {
    let mut children = vec![Node::newline()];
    let mut rows = node.children();
    if let Some(header) = rows.next() {
        let mut head_children = vec![Node::newline()];
        head_children.push(row(state, header, table));
        head_children.push(Node::newline());
        children.push(element("thead", Vec::new(), head_children));
        children.push(Node::newline());
    }
    let mut body_children = vec![Node::newline()];
    for (index, row_node) in rows.enumerate() {
        if index > 0 {
            body_children.push(Node::newline());
        }
        body_children.push(row(state, row_node, table));
    }
    body_children.push(Node::newline());
    children.push(element("tbody", Vec::new(), body_children));
    children.push(Node::newline());
    element("table", Vec::new(), children)
}

fn row<'a>(state: &mut Render<'_>, node: &'a AstNode<'a, RefCell<Ast>>, table: &NodeTable) -> Node {
    let mut children = vec![Node::newline()];
    for (index, cell) in node.children().enumerate() {
        if index > 0 {
            children.push(Node::newline());
        }
        let data = cell.data.borrow();
        let tag = if matches!(data.value, NodeValue::TableCell) {
            // The row's first child tells us header vs body via the row node.
            if node.data.borrow().value.eq(&NodeValue::TableRow(true)) {
                "th"
            } else {
                "td"
            }
        } else {
            continue;
        };
        let mut attrs = Vec::new();
        if let Some(alignment) = table
            .alignments
            .get(index)
            .copied()
            .and_then(parse::alignment)
        {
            attrs.push(super::tree::attr("align", alignment));
        }
        let inline = super::inline::container(state, cell);
        children.push(element(tag, attrs, inline));
    }
    children.push(Node::newline());
    element("tr", Vec::new(), children)
}

/// Move whitespace-only text out of table contexts, before the table.
pub fn foster(nodes: &mut Vec<Node>) {
    let mut index = 0;
    while index < nodes.len() {
        if nodes[index].tag() == Some("table") {
            let mut whitespace = Vec::new();
            take_whitespace(&mut nodes[index], &mut whitespace, true);
            let count = whitespace.len();
            for (offset, node) in whitespace.into_iter().enumerate() {
                nodes.insert(index + offset, node);
            }
            index += count + 1;
            continue;
        }
        if let Some(children) = nodes[index].children_mut() {
            foster(children);
        }
        index += 1;
    }
}

fn take_whitespace(node: &mut Node, output: &mut Vec<Node>, inside: bool) {
    let Some(children) = node.children_mut() else {
        return;
    };
    let mut index = 0;
    while index < children.len() {
        let tag = children[index].tag().map(str::to_owned);
        if let Node::Text { value, .. } = &children[index]
            && inside
            && value.chars().all(char::is_whitespace)
        {
            let node = children.remove(index);
            output.push(node);
            continue;
        }
        if let Some(tag) = tag
            && matches!(tag.as_str(), "table" | "thead" | "tbody" | "tfoot" | "tr")
        {
            take_whitespace(&mut children[index], output, true);
        }
        index += 1;
    }
}

#[allow(dead_code)]
fn _text(value: &str) -> Node {
    text(value)
}
