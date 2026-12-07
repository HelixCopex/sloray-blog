//! Localized GFM footnotes: section, occurrence ids and back references.

use super::Render;
use super::tree::{Node, attr, element, text};

pub struct Definition {
    pub name: String,
    pub nodes: Vec<Node>,
}

/// Build the trailing footnote section, or `None` when nothing is referenced.
pub fn section(state: &mut Render<'_>) -> Option<Node> {
    if state.footnote_order.is_empty() {
        return None;
    }
    let mut items = Vec::new();
    for (index, name) in state.footnote_order.clone().into_iter().enumerate() {
        let Some(definition) = state.footnotes.iter().find(|item| item.name == name) else {
            continue;
        };
        let mut blocks: Vec<Node> = definition.nodes.iter().map(clone_node).collect();
        append_backrefs(
            &mut blocks,
            &name,
            index + 1,
            state.footnote_counts.get(&name).copied().unwrap_or(0),
        );
        let mut children = vec![Node::newline()];
        for (block_index, block) in blocks.into_iter().enumerate() {
            if block_index > 0 {
                children.push(Node::newline());
            }
            children.push(block);
        }
        children.push(Node::newline());
        let encoded = super::util::encode_uri_component(&name);
        items.push(element(
            "li",
            vec![attr("id", format!("fn-{encoded}"))],
            children,
        ));
    }
    if items.is_empty() {
        return None;
    }
    let mut ol_children = vec![Node::newline()];
    for (index, item) in items.into_iter().enumerate() {
        if index > 0 {
            ol_children.push(Node::newline());
        }
        ol_children.push(item);
    }
    ol_children.push(Node::newline());
    let ol = element("ol", Vec::new(), ol_children);
    let label = element("h1", vec![attr("id", "footnote-label")], vec![text("脚注")]);
    Some(element(
        "section",
        vec![attr("data-footnotes", ""), attr("class", "footnotes")],
        vec![label, Node::newline(), ol, Node::newline()],
    ))
}

fn append_backrefs(blocks: &mut Vec<Node>, name: &str, index: usize, count: usize) {
    if count == 0 {
        return;
    }
    let mut anchors = Vec::new();
    for occurrence in 1..=count {
        let suffix = if occurrence > 1 {
            format!("-{occurrence}")
        } else {
            String::new()
        };
        let mut children = vec![text("↩")];
        if occurrence > 1 {
            children.push(element(
                "sup",
                Vec::new(),
                vec![text(occurrence.to_string())],
            ));
        }
        anchors.push(text(" "));
        let encoded = super::util::encode_uri_component(name);
        anchors.push(element(
            "a",
            vec![
                attr("href", format!("#fnref-{encoded}{suffix}")),
                attr("data-footnote-backref", ""),
                attr(
                    "aria-label",
                    format!("返回脚注 {index} 的第 {occurrence} 处引用"),
                ),
                attr("class", "data-footnote-backref"),
            ],
            children,
        ));
    }
    match blocks.last_mut() {
        Some(Node::Element { tag, children, .. }) if tag == "p" => children.extend(anchors),
        _ => blocks.push(element("p", Vec::new(), anchors)),
    }
}

fn clone_node(node: &Node) -> Node {
    node.clone()
}
