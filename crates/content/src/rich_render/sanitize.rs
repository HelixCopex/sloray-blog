//! GitHub-style HTML sanitizer matching `rehype-sanitize`'s default schema plus
//! the project's explicit strip list (`web/src/lib/render-markdown.ts`).
//!
//! Authored HTML is parsed into the same tree as Markdown output, then passed
//! through this allowlist. Only tags/attributes listed here can survive, ids and
//! ARIA references are clobbered with `user-content-`, and URL-bearing
//! attributes are restricted to the protocols the reader expects.

use super::tree::{Attr, AttrValue, Node};
use super::util::decode_entities;

const TAGS: &[&str] = &[
    "a",
    "b",
    "blockquote",
    "br",
    "code",
    "dd",
    "del",
    "details",
    "div",
    "dl",
    "dt",
    "em",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "i",
    "img",
    "input",
    "ins",
    "kbd",
    "li",
    "ol",
    "p",
    "picture",
    "pre",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "samp",
    "section",
    "source",
    "span",
    "strike",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "tt",
    "ul",
    "var",
];

const STRIP: &[&str] = &[
    "script",
    "style",
    "iframe",
    "object",
    "textarea",
    "title",
    "noembed",
    "noframes",
    "xmp",
    "plaintext",
    "template",
];

const ANCESTORS: &[(&str, &str)] = &[
    ("tbody", "table"),
    ("td", "table"),
    ("th", "table"),
    ("thead", "table"),
    ("tfoot", "table"),
    ("tr", "table"),
];

const GLOBAL: &[&str] = &[
    "abbr",
    "accept",
    "accept-charset",
    "accesskey",
    "action",
    "align",
    "alt",
    "axis",
    "border",
    "cellpadding",
    "cellspacing",
    "char",
    "charoff",
    "charset",
    "checked",
    "clear",
    "colspan",
    "color",
    "cols",
    "compact",
    "coords",
    "datetime",
    "dir",
    "enctype",
    "frame",
    "hspace",
    "headers",
    "height",
    "hreflang",
    "for",
    "id",
    "ismap",
    "itemprop",
    "label",
    "lang",
    "maxlength",
    "media",
    "method",
    "multiple",
    "name",
    "nohref",
    "noshade",
    "nowrap",
    "open",
    "prompt",
    "readonly",
    "rev",
    "rowspan",
    "rows",
    "rules",
    "scope",
    "selected",
    "shape",
    "size",
    "span",
    "start",
    "summary",
    "tabindex",
    "title",
    "usemap",
    "valign",
    "value",
    "width",
];

/// Attributes allowed for one tag, with value predicates.
fn specific(tag: &str, name: &str) -> bool {
    match (tag, name) {
        ("a", "href" | "data-footnote-backref" | "data-footnote-ref") => true,
        ("a", "class") => true, // checked by class_allowed
        ("a", "aria-describedby" | "aria-label" | "aria-labelledby") => true,
        ("blockquote" | "del" | "ins" | "q", "cite") => true,
        ("code", "class") => true,
        ("div", "itemscope" | "itemtype") => true,
        ("dl", "aria-describedby" | "aria-label" | "aria-labelledby") => true,
        ("h2", "class") => true,
        ("img", "src" | "longdesc" | "aria-describedby" | "aria-label" | "aria-labelledby") => true,
        ("input", "type" | "disabled") => true,
        ("li", "class") => true,
        ("ol" | "ul", "class" | "aria-describedby" | "aria-label" | "aria-labelledby") => true,
        ("section", "data-footnotes" | "class") => true,
        ("source", "srcset") => true,
        ("summary", "aria-describedby" | "aria-label" | "aria-labelledby") => true,
        ("table", "aria-describedby" | "aria-label" | "aria-labelledby") => true,
        _ => false,
    }
}

fn class_allowed(tag: &str, token: &str) -> bool {
    match tag {
        "a" => token == "data-footnote-backref",
        "code" => token.starts_with("language-") && token.len() > "language-".len(),
        "h2" => token == "sr-only",
        "li" => token == "task-list-item",
        "ol" | "ul" => token == "contains-task-list",
        "section" => token == "footnotes",
        _ => false,
    }
}

fn protocol_allowed(name: &str, value: &str) -> bool {
    let allowed: &[&str] = match name {
        "href" => &["http", "https", "irc", "ircs", "mailto", "xmpp"],
        "src" | "cite" | "longdesc" => &["http", "https"],
        _ => return true,
    };
    let colon = value.find(':');
    let Some(colon) = colon else {
        return true;
    };
    let after = [
        value.find('?').map(|index| index < colon),
        value.find('#').map(|index| index < colon),
        value.find('/').map(|index| index < colon),
    ];
    if after.contains(&Some(true)) {
        return true;
    }
    allowed.contains(&&value[..colon])
}

/// Sanitize a tree in place, preserving element/attribute order.
pub fn sanitize(nodes: Vec<Node>) -> Vec<Node> {
    let mut stack = Vec::new();
    sanitize_children(nodes, &mut stack)
}

fn sanitize_children(nodes: Vec<Node>, stack: &mut Vec<String>) -> Vec<Node> {
    let mut output = Vec::with_capacity(nodes.len());
    for node in nodes {
        match sanitize_node(node, stack) {
            Some(Node::Element { tag, children, .. }) if tag.is_empty() => {
                output.extend(children);
            }
            Some(node) => output.push(node),
            None => {}
        }
    }
    output
}

fn sanitize_node(node: Node, stack: &mut Vec<String>) -> Option<Node> {
    match node {
        Node::Comment(_) => None,
        Node::Text { .. } | Node::Formula { .. } | Node::Raw { .. } => Some(node),
        Node::Html { .. } => None,
        Node::Element {
            tag,
            attrs,
            children,
            span,
        } => {
            if STRIP.contains(&tag.as_str()) {
                return None;
            }
            stack.push(tag.clone());
            let children = sanitize_children(children, stack);
            stack.pop();

            let safe_tag = TAGS.contains(&tag.as_str())
                && ANCESTORS
                    .iter()
                    .find(|(name, _)| *name == tag)
                    .is_none_or(|(_, parent)| stack.iter().any(|open| open == parent));
            if !safe_tag {
                // Unwrap unknown tags; their sanitized content stays, matching
                // hast-util-sanitize's `strip` semantics.
                return Some(Node::Element {
                    tag: String::new(),
                    attrs: Vec::new(),
                    children,
                    span,
                });
            }

            let mut safe_attrs = Vec::with_capacity(attrs.len());
            for attr in attrs {
                if let Some(attr) = sanitize_attr(&tag, attr) {
                    safe_attrs.push(attr);
                }
            }
            if tag == "input" {
                for (name, value) in [("disabled", true), ("type", false)] {
                    if !safe_attrs.iter().any(|attr| attr.name == name) {
                        safe_attrs.push(Attr {
                            name: name.to_owned(),
                            value: if value {
                                AttrValue::Boolean(true)
                            } else {
                                AttrValue::Value("checkbox".into())
                            },
                        });
                    }
                }
            }
            Some(Node::Element {
                tag,
                attrs: safe_attrs,
                children,
                span,
            })
        }
    }
}

fn sanitize_attr(tag: &str, attr: Attr) -> Option<Attr> {
    let Attr { name, value } = attr;
    let name = name.to_ascii_lowercase();
    let value_text = match &value {
        AttrValue::Value(value) => value.as_str(),
        AttrValue::Boolean(true) => "",
        AttrValue::Boolean(false) => return None,
    };

    if name == "class" {
        let tokens: Vec<&str> = value_text
            .split_ascii_whitespace()
            .filter(|token| class_allowed(tag, token))
            .collect();
        if tokens.is_empty() {
            return None;
        }
        return Some(Attr {
            name: "class".into(),
            value: AttrValue::Value(tokens.join(" ")),
        });
    }

    if !GLOBAL.contains(&name.as_str()) && !specific(tag, &name) {
        return None;
    }

    // Value-constrained definitions.
    match (tag, name.as_str()) {
        ("a" | "blockquote" | "del" | "div" | "ins" | "q" | "source", _) if false => {}
        ("a", "data-footnote-backref" | "data-footnote-ref")
        | ("section", "data-footnotes")
        | ("div", "itemscope")
        | ("input", "disabled")
        | ("summary", "open") => {}
        ("input", "type") if value_text == "checkbox" => {}
        ("input", "type") => return None,
        _ => {}
    }

    if !protocol_allowed(&name, value_text) {
        return None;
    }

    let clobber = matches!(
        name.as_str(),
        "id" | "name" | "aria-describedby" | "aria-labelledby"
    );
    if clobber {
        let prefixed = if name.starts_with("aria-") {
            value_text
                .split_ascii_whitespace()
                .map(|token| format!("user-content-{token}"))
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            format!("user-content-{}", decode_entities(value_text))
        };
        return Some(Attr {
            name,
            value: AttrValue::Value(prefixed),
        });
    }

    if value_text.contains('&') {
        return Some(Attr {
            name,
            value: AttrValue::Value(decode_entities(value_text)),
        });
    }
    Some(Attr { name, value })
}
