//! Fenced code blocks: Shiki-compatible wrapper, CSS-variable tokens and lines.

use comrak::nodes::NodeCodeBlock;

use super::Render;
use super::code_tokens::{self, Token};
use super::tree::{Node, Span, attr, element, text};
use super::util::escape_text;

pub fn block(
    state: &mut Render<'_>,
    code: &NodeCodeBlock,
    sourcepos: comrak::nodes::Sourcepos,
) -> Node {
    let info = code.info.split_whitespace().next().unwrap_or("");
    let mut attrs = Vec::new();
    if !info.is_empty() {
        attrs.push(attr("class", format!("language-{info}")));
    }
    let mut pre = element(
        "pre",
        Vec::new(),
        vec![element("code", attrs, vec![text(code.literal.clone())])],
    );
    let span = super::parse::span_for(state, sourcepos);
    pre = pre.with_span(Some(span));
    pre
}

/// Resolve language aliases and the plaintext fallback.
pub fn resolve(lang: &str) -> &'static str {
    match lang.to_ascii_lowercase().as_str() {
        "" => "plaintext",
        "text" | "txt" => "text",
        "plaintext" | "plain" => "plaintext",
        "js" | "javascript" | "jsx" | "mjs" | "cjs" => "javascript",
        "ts" | "typescript" | "tsx" => "typescript",
        "rs" | "rust" => "rust",
        "sh" | "shell" | "zsh" | "bash" | "console" => "bash",
        "py" | "python" => "python",
        "c" => "c",
        "c++" | "cpp" | "cc" | "cxx" => "cpp",
        "cs" | "csharp" => "csharp",
        "go" | "golang" => "go",
        "json" | "jsonc" => "json",
        "html" | "htm" => "html",
        "xml" | "svg" => "xml",
        "css" => "css",
        "scss" | "sass" => "scss",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "sql" => "sql",
        "md" | "markdown" => "markdown",
        "diff" | "patch" => "diff",
        "http" => "http",
        "dockerfile" => "dockerfile",
        "makefile" | "make" => "makefile",
        "graphql" | "gql" => "graphql",
        "ini" | "properties" => "ini",
        _ => "plaintext",
    }
}

pub fn highlight(_state: &mut Render<'_>, nodes: &mut [Node]) {
    let mut index = 0;
    while index < nodes.len() {
        if nodes[index].tag() == Some("pre")
            && let Some(replacement) = highlight_pre(nodes[index].span(), &nodes[index])
        {
            nodes[index] = replacement;
            index += 1;
            continue;
        }
        if let Some(children) = nodes[index].children_mut() {
            highlight(_state, children);
        }
        index += 1;
    }
}

fn highlight_pre(span: Option<Span>, pre: &Node) -> Option<Node> {
    let code = pre
        .children()
        .iter()
        .find(|child| child.tag() == Some("code"))?;
    let literal: String = code
        .children()
        .iter()
        .filter_map(|child| match child {
            Node::Text { value, .. } => Some(value.as_str()),
            _ => None,
        })
        .collect();
    let language_class = code
        .class_list()
        .into_iter()
        .find(|class| class.starts_with("language-"))
        .map(|class| class["language-".len()..].to_owned());
    if language_class.as_deref() == Some("mermaid") {
        // Mermaid is handled by the mermaid module in `mod.rs` because it
        // needs the source offset for placeholder measurements.
        return None;
    }
    if language_class.as_deref() == Some("math") {
        return None;
    }
    let requested = language_class.as_deref().unwrap_or("");
    let language = resolve(requested);
    let data_language =
        if requested.is_empty() || (language == "plaintext" && requested != "plaintext") {
            "plaintext"
        } else {
            requested
        };
    let mut tokens = code_tokens::tokenize(language, &literal);
    for line in &mut tokens {
        merge_line(line);
    }
    let width = tokens.len().max(1).to_string().len();
    let mut body = String::new();
    for (index, line) in tokens.iter().enumerate() {
        if index > 0 {
            body.push('\n');
        }
        body.push_str("<span class=\"line\">");
        for token in line {
            body.push_str(&token_html(token));
        }
        body.push_str("</span>");
    }
    Some(rendered_code_pre(
        &body,
        &literal,
        width,
        data_language,
        span,
    ))
}

fn rendered_code_pre(
    body: &str,
    literal: &str,
    width: usize,
    language: &str,
    span: Option<Span>,
) -> Node {
    let pre = format!(
        "<pre class=\"astro-code css-variables\" style=\"background-color:var(--astro-code-background);color:var(--astro-code-foreground); overflow-x: auto;\" data-language=\"{language}\" role=\"region\" tabindex=\"0\" aria-label=\"代码块，可水平滚动\" data-horizontal-scrollport=\"\"><code class=\"numbered-code\" style=\"--line-number-width:{width}ch\">{body}</code></pre>"
    );
    element(
        "source-copy",
        vec![attr("data-kind", "code")],
        vec![Node::Raw {
            html: pre,
            text: literal.to_owned(),
            span,
        }],
    )
    .with_span(span)
}

fn token_html(token: &Token) -> String {
    let value = if token.raw {
        token.text.clone()
    } else {
        escape_text(&token.text)
    };
    match token.class {
        None => format!("<span>{value}</span>"),
        Some("foreground") => {
            format!("<span style=\"color:var(--astro-code-foreground)\">{value}</span>")
        }
        Some(class) => {
            format!("<span style=\"color:var(--astro-code-token-{class})\">{value}</span>")
        }
    }
}

/// Shiki merges adjacent tokens that resolve to the same CSS variable.
fn merge_line(line: &mut Vec<Token>) {
    let mut merged: Vec<Token> = Vec::with_capacity(line.len());
    for token in line.drain(..) {
        if let Some(last) = merged.last_mut()
            && last.class == token.class
            && !last.raw
            && !token.raw
        {
            last.text.push_str(&token.text);
            continue;
        }
        merged.push(token);
    }
    *line = merged;
}
