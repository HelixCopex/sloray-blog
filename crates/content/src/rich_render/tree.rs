//! A tiny HAST-like tree with byte spans.
//!
//! The TypeScript pipeline is mdast -> HAST -> (sanitize, transforms) -> HTML.
//! Reproducing its byte output means keeping the same node kinds, the same
//! attribute order, and the same explicit newline text nodes that
//! `mdast-util-to-hast` inserts. This tree is deliberately small: no property
//! metadata, no reactive nodes, no optional-tag omission.

use super::util::{escape_attr, escape_text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttrValue {
    Value(String),
    Boolean(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attr {
    pub name: String,
    pub value: AttrValue,
}

#[derive(Clone, Debug)]
pub enum Node {
    Element {
        tag: String,
        attrs: Vec<Attr>,
        children: Vec<Node>,
        span: Option<Span>,
    },
    Text {
        value: String,
        span: Option<Span>,
    },
    Comment(String),
    /// Trusted, already-serialized markup produced by the renderer itself
    /// (highlighted code lines, MathML wrappers). Never built from author input
    /// without escaping first.
    /// Authored HTML that `rehype-raw` must parse.
    Html {
        html: String,
        span: Option<Span>,
    },
    Raw {
        html: String,
        /// Visible text for preview character counts (code/tex); `html` is not parsed.
        text: String,
        span: Option<Span>,
    },
    /// A rendered display/inline formula. Heading text and preview character
    /// counting see the TeX source; serialization emits the already-rendered
    /// MathML wrapper.
    Formula {
        /// Index into `RenderState.formulas`.
        index: usize,
        /// Formula source used for heading text.
        tex: String,
        span: Option<Span>,
    },
}

impl Node {
    pub fn element(tag: impl Into<String>, attrs: Vec<Attr>, children: Vec<Node>) -> Self {
        Self::Element {
            tag: tag.into(),
            attrs,
            children,
            span: None,
        }
    }

    pub fn text(value: impl Into<String>) -> Self {
        Self::Text {
            value: value.into(),
            span: None,
        }
    }

    pub fn newline() -> Self {
        Self::text("\n")
    }

    pub fn with_span(mut self, span: Option<Span>) -> Self {
        match &mut self {
            Self::Element { span: slot, .. }
            | Self::Text { span: slot, .. }
            | Self::Formula { span: slot, .. }
            | Self::Html { span: slot, .. }
            | Self::Raw { span: slot, .. } => {
                *slot = span;
            }
            Self::Comment(_) => {}
        }
        self
    }

    pub fn span(&self) -> Option<Span> {
        match self {
            Self::Element { span, .. }
            | Self::Text { span, .. }
            | Self::Formula { span, .. }
            | Self::Html { span, .. }
            | Self::Raw { span, .. } => *span,
            Self::Comment(_) => None,
        }
    }

    pub fn tag(&self) -> Option<&str> {
        match self {
            Self::Element { tag, .. } => Some(tag),
            _ => None,
        }
    }

    pub fn children(&self) -> &[Node] {
        match self {
            Self::Element { children, .. } => children,
            _ => &[],
        }
    }

    pub fn children_mut(&mut self) -> Option<&mut Vec<Node>> {
        match self {
            Self::Element { children, .. } => Some(children),
            _ => None,
        }
    }

    pub fn is_element(&self) -> bool {
        matches!(self, Self::Element { .. })
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        let Self::Element { attrs, .. } = self else {
            return None;
        };
        attrs
            .iter()
            .find(|attr| attr.name == name)
            .and_then(|attr| match &attr.value {
                AttrValue::Value(value) => Some(value.as_str()),
                AttrValue::Boolean(true) => Some(""),
                AttrValue::Boolean(false) => None,
            })
    }

    pub fn has_attr(&self, name: &str) -> bool {
        let Self::Element { attrs, .. } = self else {
            return false;
        };
        attrs
            .iter()
            .any(|attr| attr.name == name && !matches!(attr.value, AttrValue::Boolean(false)))
    }

    /// Set an attribute, keeping its position if it already exists.
    pub fn set_attr(&mut self, name: &str, value: impl Into<String>) {
        let Self::Element { attrs, .. } = self else {
            return;
        };
        let value = AttrValue::Value(value.into());
        if let Some(attr) = attrs.iter_mut().find(|attr| attr.name == name) {
            attr.value = value;
        } else {
            attrs.push(Attr {
                name: name.to_owned(),
                value,
            });
        }
    }

    pub fn remove_attr(&mut self, name: &str) {
        if let Self::Element { attrs, .. } = self {
            attrs.retain(|attr| attr.name != name);
        }
    }

    pub fn class_list(&self) -> Vec<&str> {
        self.attr("class")
            .map(|value| value.split_ascii_whitespace().collect())
            .unwrap_or_default()
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.attr("class")
            .is_some_and(|value| value.split_ascii_whitespace().any(|item| item == class))
    }
}

pub fn attr(name: &str, value: impl Into<String>) -> Attr {
    Attr {
        name: name.to_owned(),
        value: AttrValue::Value(value.into()),
    }
}

pub fn bool_attr(name: &str) -> Attr {
    Attr {
        name: name.to_owned(),
        value: AttrValue::Boolean(true),
    }
}

pub fn element(tag: &str, attrs: Vec<Attr>, children: Vec<Node>) -> Node {
    Node::element(tag, attrs, children)
}

pub fn text(value: impl Into<String>) -> Node {
    Node::text(value)
}

const VOID: &[&str] = &[
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input",
    "keygen", "link", "meta", "param", "source", "track", "wbr",
];

pub fn serialize(nodes: &[Node], formulas: &[String]) -> String {
    let mut output = String::new();
    for node in nodes {
        serialize_node(node, formulas, &mut output);
    }
    output
}

pub fn serialize_node(node: &Node, formulas: &[String], output: &mut String) {
    match node {
        Node::Text { value, .. } => output.push_str(&escape_text(value)),
        Node::Comment(value) => {
            output.push_str("<!--");
            output.push_str(value);
            output.push_str("-->");
        }
        Node::Html { html, .. } | Node::Raw { html, .. } => output.push_str(html),
        Node::Formula { index, .. } => {
            if let Some(html) = formulas.get(*index) {
                output.push_str(html);
            }
        }
        Node::Element {
            tag,
            attrs,
            children,
            ..
        } => {
            output.push('<');
            output.push_str(tag);
            for Attr { name, value } in attrs {
                match value {
                    AttrValue::Value(value) => {
                        output.push(' ');
                        output.push_str(name);
                        output.push_str("=\"");
                        output.push_str(&escape_attr(value));
                        output.push('"');
                    }
                    AttrValue::Boolean(true) => {
                        output.push(' ');
                        output.push_str(name);
                    }
                    AttrValue::Boolean(false) => {}
                }
            }
            output.push('>');
            if VOID.contains(&tag.as_str()) {
                return;
            }
            for child in children {
                serialize_node(child, formulas, output);
            }
            output.push_str("</");
            output.push_str(tag);
            output.push('>');
        }
    }
}

/// Concatenate the visible text of a node, including TeX placeholders.
pub fn text_content(node: &Node) -> String {
    let mut output = String::new();
    text_content_into(node, &mut output);
    output
}

fn text_content_into(node: &Node, output: &mut String) {
    match node {
        Node::Text { value, .. } => output.push_str(value),
        Node::Formula { tex, .. } => output.push_str(tex),
        Node::Element { children, .. } => {
            for child in children {
                text_content_into(child, output);
            }
        }
        Node::Comment(_) => {}
        Node::Html { .. } => {}
        Node::Raw { text, .. } => output.push_str(text),
    }
}
