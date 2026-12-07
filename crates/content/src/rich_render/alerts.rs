//! GitHub alerts with the site's Chinese labels and Material icons.

use super::Render;
use super::tree::{Node, attr, element, text};

const KINDS: &[(&str, &str, &str)] = &[
    ("note", "说明", "info"),
    ("tip", "提示", "lightbulb"),
    ("important", "重要", "priority_high"),
    ("warning", "警告", "warning"),
    ("caution", "当心", "report"),
];

fn marker(source: &str) -> Option<String> {
    let rest = source.strip_prefix('>')?;
    let rest = rest.trim_start_matches([' ', '\t']);
    let rest = rest.strip_prefix("[!")?;
    let close = rest.find(']')?;
    let kind = rest[..close].to_ascii_lowercase();
    if !KINDS.iter().any(|(name, _, _)| *name == kind) {
        return None;
    }
    let tail = &rest[close + 1..];
    if !(tail.is_empty() || tail.starts_with('\n') || tail.starts_with('\r')) {
        return None;
    }
    Some(kind)
}

fn strip_marker(value: &str) -> String {
    let Some(rest) = value.strip_prefix("[!") else {
        return value.to_owned();
    };
    let Some(close) = rest.find(']') else {
        return value.to_owned();
    };
    let tail = &rest[close + 1..];
    let tail = tail.trim_start_matches([' ', '\t']);
    tail.strip_prefix('\n')
        .or_else(|| tail.strip_prefix("\r\n"))
        .or_else(|| tail.strip_prefix('\r'))
        .unwrap_or(tail)
        .to_owned()
}

pub fn apply(state: &mut Render<'_>, nodes: &mut [Node]) {
    for node in nodes.iter_mut() {
        let Some(span) = node.span() else {
            continue;
        };
        if node.tag() != Some("blockquote") {
            continue;
        }
        let source = &state.source[span.start.min(state.source.len())..];
        let Some(kind) = marker(source) else {
            continue;
        };
        let Some(&(_, label, icon)) = KINDS.iter().find(|(name, _, _)| *name == kind) else {
            continue;
        };
        let Some(children) = node.children_mut() else {
            continue;
        };
        let Some(first) = children.iter_mut().find(|child| child.tag() == Some("p")) else {
            continue;
        };
        let Some(first_children) = first.children_mut() else {
            continue;
        };
        let Some(Node::Text { value, .. }) = first_children.first_mut() else {
            continue;
        };
        *value = strip_marker(value);
        if value.is_empty() {
            first_children.remove(0);
            if let Some(Node::Text { value, .. }) = first_children.first_mut()
                && let Some(rest) = value.strip_prefix('\n')
            {
                *value = rest.to_owned();
            }
            if first_children
                .first()
                .is_some_and(|child| child.tag() == Some("br"))
            {
                first_children.remove(0);
            }
        }
        if first_children.is_empty()
            && let Some(position) = children.iter().position(|child| child.tag() == Some("p"))
        {
            children.remove(position);
        }
        let title = element(
            "p",
            vec![attr("class", "markdown-alert-title")],
            vec![
                element(
                    "svg",
                    vec![
                        attr("class", "icon"),
                        attr("viewBox", "0 0 24 24"),
                        attr("aria-hidden", "true"),
                        attr("focusable", "false"),
                    ],
                    vec![element(
                        "use",
                        vec![attr("href", format!("#mi-{icon}"))],
                        Vec::new(),
                    )],
                ),
                text(label),
            ],
        );
        children.insert(0, title);
        let _ = kind;
        *node = element(
            "div",
            vec![
                attr("class", format!("markdown-alert markdown-alert-{kind}")),
                attr("role", "note"),
            ],
            std::mem::take(children),
        )
        .with_span(Some(span));
    }
}
