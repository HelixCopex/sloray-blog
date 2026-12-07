//! `articleComponents`, reading-section markers and page anchor scoping.

use std::collections::BTreeSet;

use super::Render;
use super::tree::{Node, attr, element};
use super::util::{decode_uri_component, encode_uri_component};

/// Heading shift, table scroll wrapper, disclosure wrapper, local-link repair.
pub fn article_components(_state: &mut Render<'_>, nodes: &mut [Node]) {
    transform(nodes);
    local_links(nodes);
}

fn transform(nodes: &mut [Node]) {
    let mut index = 0;
    while index < nodes.len() {
        // Table scroll wrapper.
        if nodes[index].tag() == Some("table") {
            let span = nodes[index].span();
            let table = std::mem::replace(&mut nodes[index], Node::text(""));
            let div = element(
                "div",
                vec![
                    attr("class", "markdown-table"),
                    attr("role", "region"),
                    attr("tabindex", "0"),
                    attr("aria-label", "数据表，可水平滚动"),
                    attr("data-horizontal-scrollport", ""),
                ],
                vec![table],
            );
            nodes[index] = element("markdown-scroll", Vec::new(), vec![div]).with_span(span);
            index += 1;
            continue;
        }

        // Heading shift: keep the page title as the only h1.
        if let Some(depth) = nodes[index]
            .tag()
            .and_then(|tag| tag.strip_prefix('h'))
            .and_then(|value| value.parse::<u8>().ok())
            && let Node::Element { tag, .. } = &mut nodes[index]
        {
            *tag = format!("h{}", (depth + 1).min(6));
        }

        // Task labels are added after sanitization, so they survive the
        // attribute allowlist (an authored aria-label never does).
        if nodes[index].tag() == Some("li") && nodes[index].has_class("task-list-item") {
            let label = task_label(&nodes[index]);
            if let Some(children) = nodes[index].children_mut()
                && let Some(input) = children
                    .iter_mut()
                    .find(|child| child.tag() == Some("input"))
            {
                input.set_attr("aria-label", label);
            }
        }

        // Disclosure animation wrapper.
        if nodes[index].tag() == Some("details")
            && let Some(children) = nodes[index].children_mut()
        {
            let summary = children
                .iter()
                .position(|child| child.tag() == Some("summary"));
            if let Some(position) = summary {
                let summary_node = children.remove(position);
                let rest = std::mem::take(children);
                children.push(summary_node);
                children.push(element("markdown-disclosure", Vec::new(), rest));
            }
        }

        if let Some(children) = nodes[index].children_mut() {
            transform(children);
        }
        index += 1;
    }
}

/// `articleComponents` reconnects sanitized ids and footnote links.
pub fn local_links(nodes: &mut [Node]) {
    let mut ids = BTreeSet::new();
    collect_ids(nodes, &mut ids);
    reconnect(nodes, &ids);
}

fn collect_ids(nodes: &[Node], ids: &mut BTreeSet<String>) {
    for node in nodes {
        if let Some(id) = node.attr("id") {
            ids.insert(id.to_owned());
        }
        collect_ids(node.children(), ids);
    }
}

fn reconnect(nodes: &mut [Node], ids: &BTreeSet<String>) {
    for node in nodes.iter_mut() {
        if node.tag() == Some("a")
            && let Some(href) = node.attr("href").map(str::to_owned)
            && let Some(fragment) = href.strip_prefix('#')
        {
            let decoded = decode_uri_component(fragment);
            for candidate in [fragment, decoded.as_str()] {
                let target = format!("user-content-{candidate}");
                if ids.contains(&target) {
                    node.set_attr("href", format!("#{}", encode_uri_component(&target)));
                    break;
                }
            }
        }
        if let Some(children) = node.children_mut() {
            reconnect(children, ids);
        }
    }
}

/// `markReadingSections`: top-level only, after four element blocks.
pub fn reading_breaks(nodes: &mut Vec<Node>) {
    let mut output = Vec::with_capacity(nodes.len() + 4);
    let mut blocks = 0usize;
    for node in std::mem::take(nodes) {
        if blocks >= 4 && matches!(node.tag(), Some("h2" | "h3" | "h4" | "h5" | "h6")) {
            output.push(Node::Comment("sloray-reading-section".into()));
            blocks = 0;
        }
        if node.is_element() || matches!(node, Node::Raw { .. }) {
            blocks += 1;
        }
        output.push(node);
    }
    *nodes = output;
}

/// `scopePageAnchors`: prefix ids, heading slugs and local references.
pub fn page_anchors(state: &Render<'_>, nodes: &mut [Node], headings: &mut [super::Heading]) {
    let Some(prefix) = state.options.block_anchor_prefix.as_deref() else {
        return;
    };
    let mut ids = BTreeSet::new();
    collect_ids(nodes, &mut ids);
    prefix_ids(nodes, prefix);
    for heading in headings.iter_mut() {
        heading.slug = format!("{prefix}{}", heading.slug);
    }
    prefix_references(nodes, prefix, &ids);
}

fn prefix_ids(nodes: &mut [Node], prefix: &str) {
    for node in nodes.iter_mut() {
        if let Some(id) = node.attr("id").map(str::to_owned) {
            node.set_attr("id", format!("{prefix}{id}"));
        }
        if let Some(children) = node.children_mut() {
            prefix_ids(children, prefix);
        }
    }
}

fn prefix_references(nodes: &mut [Node], prefix: &str, ids: &BTreeSet<String>) {
    for node in nodes.iter_mut() {
        if let Some(href) = node.attr("href").map(str::to_owned)
            && let Some(fragment) = href.strip_prefix('#')
        {
            let decoded = decode_uri_component(fragment);
            for candidate in [fragment, decoded.as_str()] {
                if ids.contains(candidate) {
                    node.set_attr(
                        "href",
                        format!("#{}", encode_uri_component(&format!("{prefix}{candidate}"))),
                    );
                    break;
                }
                let prefixed = format!("user-content-{candidate}");
                if ids.contains(&prefixed) {
                    node.set_attr(
                        "href",
                        format!("#{}", encode_uri_component(&format!("{prefix}{prefixed}"))),
                    );
                    break;
                }
            }
        }
        for key in ["aria-describedby", "aria-labelledby"] {
            if let Some(tokens) = node.attr(key).map(str::to_owned) {
                let mapped = tokens
                    .split_ascii_whitespace()
                    .map(|token| {
                        if ids.contains(token) {
                            format!("{prefix}{token}")
                        } else if ids.contains(&format!("user-content-{token}")) {
                            format!("{prefix}user-content-{token}")
                        } else {
                            token.to_owned()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                node.set_attr(key, mapped);
            }
        }
        if let Some(children) = node.children_mut() {
            prefix_references(children, prefix, ids);
        }
    }
}

fn task_label(item: &Node) -> String {
    let mut label = String::new();
    for child in item.children() {
        if matches!(
            child.tag(),
            Some("ul" | "ol" | "blockquote" | "pre" | "p" | "table")
        ) {
            break;
        }
        label.push_str(&super::tree::text_content(child));
    }
    let label: String = label.trim().chars().take(160).collect();
    if label.is_empty() {
        "任务状态".into()
    } else {
        label
    }
}
