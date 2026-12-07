//! `rehype-raw` equivalent: expand authored HTML across Markdown siblings.
//!
//! HTML blocks and inline tags can open and close around Markdown content:
//! `<details>` ... Markdown ... `</details>`, or `<sup>2</sup>`. Parsing each
//! raw fragment in isolation loses that nesting. This module flattens the tree
//! into HTML-like tokens (keeping generated elements as first-class tokens) and
//! rebuilds it with a small tree builder, so raw tags can span siblings.

use super::tree::{Attr, AttrValue, Node, Span};
use super::util::decode_entities;

const VOID: &[&str] = &[
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input",
    "keygen", "link", "meta", "param", "source", "track", "wbr",
];

const RAW_TEXT: &[&str] = &[
    "script",
    "style",
    "iframe",
    "noembed",
    "noframes",
    "plaintext",
    "xmp",
    "title",
    "textarea",
];

const RCDATA: &[&str] = &["title", "textarea"];

#[derive(Clone)]
enum Token {
    Start {
        tag: String,
        attrs: Vec<Attr>,
        span: Option<Span>,
    },
    End {
        tag: String,
        span: Option<Span>,
    },
    Text {
        value: String,
        span: Option<Span>,
    },
    Opaque(Node),
}

pub fn expand(nodes: Vec<Node>) -> Vec<Node> {
    let mut tokens = Vec::new();
    flatten(nodes, &mut tokens);
    build(tokens)
}

fn flatten(nodes: Vec<Node>, output: &mut Vec<Token>) {
    for node in nodes {
        match node {
            Node::Element {
                tag,
                attrs,
                children,
                span,
            } => {
                output.push(Token::Start {
                    tag: tag.clone(),
                    attrs: attrs.clone(),
                    span,
                });
                flatten(children, output);
                output.push(Token::End { tag, span: None });
            }
            Node::Text { value, span } => output.push(Token::Text { value, span }),
            Node::Formula { .. } | Node::Raw { .. } => output.push(Token::Opaque(node)),
            Node::Html { html, span } => {
                let base = span.map_or(0, |span| span.start);
                lex(&html, base, output);
            }
            Node::Comment(_) => {}
        }
    }
}

/// Tokenize one raw HTML fragment.
fn lex(fragment: &str, base: usize, output: &mut Vec<Token>) {
    let bytes = fragment.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let rest = &fragment[index..];
        if rest.starts_with("<!--") {
            index += rest.find("-->").map_or(rest.len(), |offset| offset + 3);
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            index += rest.find('>').map_or(rest.len(), |offset| offset + 1);
            continue;
        }
        if rest.starts_with("</") {
            let mut cursor = 2;
            while cursor < rest.len()
                && !rest.as_bytes()[cursor].is_ascii_whitespace()
                && rest.as_bytes()[cursor] != b'>'
            {
                cursor += 1;
            }
            let tag = rest[2..cursor].to_ascii_lowercase();
            while cursor < rest.len() && rest.as_bytes()[cursor] != b'>' {
                cursor += 1;
            }
            if cursor < rest.len() {
                cursor += 1;
            }
            output.push(Token::End {
                tag,
                span: Some(Span {
                    start: base + index,
                    end: base + index + cursor,
                }),
            });
            index += cursor;
            continue;
        }
        if rest.starts_with('<')
            && rest
                .as_bytes()
                .get(1)
                .is_some_and(|byte| byte.is_ascii_alphabetic())
        {
            let token = start_tag(rest, base + index);
            index += token.1;
            output.push(token.0);
            if let Token::Start { tag, .. } = output.last().expect("pushed")
                && RAW_TEXT.contains(&tag.as_str())
            {
                let rest = &fragment[index..];
                let lower = rest.to_ascii_lowercase();
                let needle = format!("</{tag}");
                let end = lower.find(&needle).unwrap_or(rest.len());
                let content = &rest[..end];
                if !content.is_empty() {
                    output.push(Token::Text {
                        value: if RCDATA.contains(&tag.as_str()) {
                            decode_entities(content)
                        } else {
                            content.to_owned()
                        },
                        span: Some(Span {
                            start: base + index,
                            end: base + index + end,
                        }),
                    });
                }
                index += end;
                if index < fragment.len() {
                    let close = &fragment[index..];
                    let end = close.find('>').map_or(close.len(), |offset| offset + 1);
                    let name = close[2..]
                        .split(['>', ' ', '\t', '\n'])
                        .next()
                        .unwrap_or_default();
                    output.push(Token::End {
                        tag: name.to_ascii_lowercase(),
                        span: Some(Span {
                            start: base + index,
                            end: base + index + end,
                        }),
                    });
                    index += end;
                }
            }
            continue;
        }
        let next = rest
            .char_indices()
            .skip(1)
            .find(|(_, character)| *character == '<')
            .map_or(rest.len(), |(offset, _)| offset);
        output.push(Token::Text {
            value: decode_entities(&rest[..next]),
            span: Some(Span {
                start: base + index,
                end: base + index + next,
            }),
        });
        index += next;
    }
}

fn start_tag(rest: &str, base: usize) -> (Token, usize) {
    let mut cursor = 1;
    while cursor < rest.len()
        && !rest.as_bytes()[cursor].is_ascii_whitespace()
        && rest.as_bytes()[cursor] != b'>'
        && rest.as_bytes()[cursor] != b'/'
    {
        cursor += 1;
    }
    let tag = rest[1..cursor].to_ascii_lowercase();
    let mut attrs = Vec::new();
    loop {
        while cursor < rest.len() && rest.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= rest.len() {
            break;
        }
        match rest.as_bytes()[cursor] {
            b'>' => {
                cursor += 1;
                break;
            }
            b'/' if rest.as_bytes().get(cursor + 1) == Some(&b'>') => {
                cursor += 2;
                break;
            }
            _ => {}
        }
        let name_start = cursor;
        while cursor < rest.len()
            && !rest.as_bytes()[cursor].is_ascii_whitespace()
            && !matches!(rest.as_bytes()[cursor], b'=' | b'>' | b'/')
        {
            cursor += 1;
        }
        let name = rest[name_start..cursor].to_ascii_lowercase();
        while cursor < rest.len() && rest.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        let mut value = String::new();
        let mut has_value = false;
        if rest.as_bytes().get(cursor) == Some(&b'=') {
            cursor += 1;
            while cursor < rest.len() && rest.as_bytes()[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            has_value = true;
            if let Some(&quote) = rest.as_bytes().get(cursor)
                && (quote == b'"' || quote == b'\'')
            {
                cursor += 1;
                let value_start = cursor;
                while cursor < rest.len() && rest.as_bytes()[cursor] != quote {
                    cursor += 1;
                }
                value = decode_entities(&rest[value_start..cursor]);
                if cursor < rest.len() {
                    cursor += 1;
                }
            } else {
                let value_start = cursor;
                while cursor < rest.len()
                    && !rest.as_bytes()[cursor].is_ascii_whitespace()
                    && rest.as_bytes()[cursor] != b'>'
                {
                    cursor += 1;
                }
                value = decode_entities(&rest[value_start..cursor]);
            }
        }
        if !name.is_empty() && !attrs.iter().any(|attr: &Attr| attr.name == name) {
            attrs.push(Attr {
                name,
                value: if has_value {
                    AttrValue::Value(value)
                } else {
                    AttrValue::Boolean(true)
                },
            });
        }
    }
    let span = Span {
        start: base,
        end: base + cursor,
    };
    let token = Token::Start {
        tag,
        attrs,
        span: Some(span),
    };
    (token, cursor)
}

struct OpenElement {
    tag: String,
    attrs: Vec<Attr>,
    span: Option<Span>,
    children: Vec<Node>,
}

fn sink<'a>(stack: &'a mut [OpenElement], root: &'a mut Vec<Node>) -> &'a mut Vec<Node> {
    match stack.last_mut() {
        Some(open) => &mut open.children,
        None => root,
    }
}

fn close_one(stack: &mut Vec<OpenElement>, root: &mut Vec<Node>) {
    if let Some(open) = stack.pop() {
        let node = Node::Element {
            tag: open.tag,
            attrs: open.attrs,
            children: open.children,
            span: open.span,
        };
        sink(stack, root).push(node);
    }
}

fn close_implied(stack: &mut Vec<OpenElement>, root: &mut Vec<Node>, tag: &str) {
    // parse5 closes an open paragraph before any block-level start tag.
    const BLOCK: &[&str] = &[
        "address",
        "article",
        "aside",
        "blockquote",
        "details",
        "dialog",
        "div",
        "dl",
        "fieldset",
        "figcaption",
        "figure",
        "footer",
        "form",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "header",
        "hgroup",
        "hr",
        "main",
        "menu",
        "nav",
        "ol",
        "p",
        "pre",
        "section",
        "table",
        "ul",
    ];
    if BLOCK.contains(&tag) {
        while stack.last().is_some_and(|open| open.tag == "p") {
            close_one(stack, root);
        }
    }
    let closes: &[&str] = match tag {
        "p" => &["p"],
        "li" => &["li"],
        "dt" | "dd" => &["dt", "dd"],
        "td" | "th" => &["td", "th"],
        "tr" => &["tr", "td", "th"],
        "thead" | "tbody" | "tfoot" => &["thead", "tbody", "tfoot", "tr", "td", "th"],
        "option" => &["option"],
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => &["h1", "h2", "h3", "h4", "h5", "h6"],
        _ => return,
    };
    while let Some(open) = stack.last() {
        if closes.contains(&open.tag.as_str()) {
            close_one(stack, root);
        } else {
            break;
        }
    }
}

fn build(tokens: Vec<Token>) -> Vec<Node> {
    let mut stack: Vec<OpenElement> = Vec::new();
    let mut root = Vec::new();

    for token in tokens {
        match token {
            Token::Text { value, span } => {
                if !value.is_empty() {
                    sink(&mut stack, &mut root).push(Node::Text { value, span });
                }
            }
            Token::Opaque(node) => sink(&mut stack, &mut root).push(node),
            Token::Start { tag, attrs, span } => {
                if VOID.contains(&tag.as_str()) {
                    sink(&mut stack, &mut root).push(Node::Element {
                        tag,
                        attrs,
                        children: Vec::new(),
                        span,
                    });
                    continue;
                }
                close_implied(&mut stack, &mut root, &tag);
                if tag == "tr" && stack.last().is_some_and(|open| open.tag == "table") {
                    stack.push(OpenElement {
                        tag: "tbody".to_owned(),
                        attrs: Vec::new(),
                        span,
                        children: Vec::new(),
                    });
                }
                stack.push(OpenElement {
                    tag,
                    attrs,
                    span,
                    children: Vec::new(),
                });
            }
            Token::End { tag, span } => {
                if let Some(position) = stack.iter().rposition(|open| open.tag == tag) {
                    if let Some(span) = span
                        && let Some(open) = stack.get_mut(position)
                    {
                        open.span = Some(match open.span {
                            Some(open_span) => Span {
                                start: open_span.start,
                                end: open_span.end.max(span.end),
                            },
                            None => span,
                        });
                    }
                    while stack.len() > position + 1 {
                        close_one(&mut stack, &mut root);
                    }
                    close_one(&mut stack, &mut root);
                }
            }
        }
    }
    while !stack.is_empty() {
        close_one(&mut stack, &mut root);
    }
    root
}
