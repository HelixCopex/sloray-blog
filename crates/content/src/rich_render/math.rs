//! KaTeX MathML rendering and the copyable fallback.

use std::sync::OnceLock;

use katex::{KatexContext, OutputFormat, Settings, StrictMode, StrictSetting, TrustSetting};

use super::Render;
use super::math_scan::Region;
use super::tree::{Node, Span, attr, element, text};
use super::util::escape_text;

static CONTEXT: OnceLock<KatexContext> = OnceLock::new();

fn context() -> &'static KatexContext {
    CONTEXT.get_or_init(KatexContext::default)
}

pub fn render(tex: &str, display: bool) -> Option<String> {
    let settings = Settings::builder()
        .display_mode(display)
        .output(OutputFormat::Mathml)
        .trust(TrustSetting::Bool(false))
        .strict(StrictSetting::Mode(StrictMode::Ignore))
        .max_size(20.0)
        .max_expand(1000)
        .throw_on_error(true)
        .build();
    katex::render_to_string(context(), tex, &settings).ok()
}

/// Inline formula: MathML directly, or the readable `language-math` code span.
fn inline(state: &mut Render<'_>, literal: &str, display: bool) -> Vec<Node> {
    if let Some(mathml) = render(literal, display) {
        let html = if display {
            format!(
                "<source-copy data-kind=\"math\"><span class=\"math-display\" role=\"region\" aria-label=\"数学公式，可水平滚动\" tabindex=\"0\" data-horizontal-scrollport>{mathml}</span></source-copy>"
            )
        } else {
            mathml
        };
        let index = state.formulas.len();
        state.formulas.push(html);
        return vec![Node::Formula {
            index,
            tex: literal.to_owned(),
            span: None,
        }];
    }
    vec![element(
        "code",
        vec![attr("class", "language-math")],
        vec![text(literal)],
    )]
}

pub fn inline_region(state: &mut Render<'_>, region: &Region) -> impl Iterator<Item = Node> {
    let span = Some(Span {
        start: region.start,
        end: region.node_end,
    });
    inline(state, &region.tex, region.display)
        .into_iter()
        .map(move |node| node.with_span(span))
}

/// Flow/display formula: trusted markup emitted as a top-level block.
pub fn flow(tex: &str) -> Node {
    flow_with_fallback(tex, tex)
}

/// Like [`flow`], but an invalid formula keeps `literal` as its visible text.
/// A fenced `math` block retains the trailing newline of its code literal.
fn flow_with_fallback(tex: &str, literal: &str) -> Node {
    if literal.is_empty() || literal == "\n" {
        return Node::Raw {
            html: math_pre(""),
            text: String::new(),
            span: None,
        };
    }
    if let Some(mathml) = render(tex, true) {
        let html = format!(
            "<source-copy data-kind=\"math\"><div class=\"math-display\" role=\"region\" aria-label=\"数学公式，可水平滚动\" tabindex=\"0\" data-horizontal-scrollport>{mathml}</div></source-copy>"
        );
        return Node::Raw {
            html,
            text: tex.to_owned(),
            span: None,
        };
    }
    fallback(literal)
}

/// Invalid block math remains copyable code, wrapped like `articleMath`.
pub fn fallback(literal: &str) -> Node {
    Node::Raw {
        html: format!(
            "<source-copy data-kind=\"code\">{}</source-copy>",
            math_pre(literal)
        ),
        text: literal.to_owned(),
        span: None,
    }
}

fn math_pre(literal: &str) -> String {
    format!(
        "<pre role=\"region\" tabindex=\"0\" aria-label=\"代码块，可水平滚动\" data-horizontal-scrollport=\"\"><code class=\"language-math\">{}</code></pre>",
        escape_text(literal)
    )
}

/// Inline math from comrak. `block` is true only for a sole display-math
/// paragraph (handled by the parser).
pub fn node(state: &mut Render<'_>, literal: &str, display: bool, block: bool) -> Vec<Node> {
    if block {
        return vec![flow(trim_block(literal))];
    }
    inline(state, literal, display)
}

/// Fenced `math` block from comrak: convert to flow math in the transform pass.
pub fn insert(nodes: &mut [Node]) {
    let mut index = 0;
    while index < nodes.len() {
        if nodes[index].tag() == Some("pre")
            && let Some(code) = nodes[index]
                .children()
                .iter()
                .find(|child| child.tag() == Some("code"))
            && code.has_class("language-math")
            && code.children().len() == 1
            && let Some(Node::Text { value, .. }) = code.children().first()
        {
            let literal = value.clone();
            let tex = literal.strip_suffix('\n').unwrap_or(&literal);
            let span = nodes[index].span();
            let replacement = flow_with_fallback(tex, &literal).with_span(span);
            nodes[index] = replacement;
            index += 1;
            continue;
        }
        if let Some(children) = nodes[index].children_mut() {
            insert(children);
        }
        index += 1;
    }
}

fn trim_block(literal: &str) -> &str {
    let mut value = literal;
    if let Some(rest) = value.strip_prefix('\n') {
        value = rest;
    }
    if let Some(rest) = value.strip_suffix('\n') {
        value = rest;
    }
    value
}
