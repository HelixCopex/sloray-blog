//! 评论 Markdown 渲染器：封闭白名单，逐节点对应 `web/src/lib/comment-markdown.ts`。
//!
//! 这是 ADR-0076 的第一阶段。评论刻意不共享文章的渲染管线：没有图片、没有高亮、
//! 没有数学公式、没有 Mermaid，只有少数能产生标记的节点类型。正因为它小，
//! 才适合先用来打通「Rust 渲染器写出成品」的整条链路。
//!
//! 安全边界由**白名单**给出，而不是由清洗器给出：每个分支都显式产出标记，
//! 未列出的节点一律丢弃。原始 HTML 不解析、不保留，只做转义 —— 因此这里不需要
//! 一个 HTML 清洗器，也就不会出现「清洗器配置漂移」这类漏洞。
//!
//! 输出必须与 TypeScript 版本逐字节一致：成品格式 1 把 HTML 直接存进 `parts`，
//! 渲染器指纹一变，全部历史评论都会被重新渲染。
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

/// Render comment Markdown to the closed-whitelist HTML the site stores.
pub fn render(source: &str) -> String {
    // The TypeScript version runs `mdast-util-from-markdown` with default options:
    // CommonMark only. No tables, strikethrough, task lists, footnotes or bare-URL
    // autolinks, so none of those extensions are enabled here either.
    let parser = Parser::new_ext(source, Options::empty());
    let mut writer = Writer::default();
    for event in parser {
        writer.event(event);
    }
    writer.output
}

#[derive(Default)]
struct Writer {
    output: String,
    /// Open list items. Each entry buffers the item's body so the renderer can add
    /// the paragraph wrapper mdast always produces, even for tight lists where
    /// pulldown-cmark omits the `Paragraph` events.
    items: Vec<Item>,
    /// Whether the list being built is ordered; one entry per nesting level.
    lists: Vec<bool>,
    /// Buffer for an open code block; its body is rendered as numbered lines.
    code: Option<String>,
    /// Whether the current link passed the protocol check and needs `</a>`.
    link_open: bool,
    /// Inside an image: everything becomes alt text and no markup is emitted.
    image_alt: bool,
    /// Inside an HTML block. pulldown-cmark reports one event per line with the
    /// line terminator attached, except for the last line; joining them restores
    /// the author's newlines.
    html_block: bool,
}

struct Item {
    body: String,
    /// Set once a real `Paragraph` was written into `body`.
    paragraph: bool,
}

impl Writer {
    /// Where markup currently goes: the innermost list item, or the document.
    fn sink(&mut self) -> &mut String {
        match self.items.last_mut() {
            Some(item) => &mut item.body,
            None => &mut self.output,
        }
    }

    fn push(&mut self, text: &str) {
        self.sink().push_str(text);
    }

    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(&text),
            Event::Code(code) => {
                if self.code.is_some() {
                    self.push_code(&code);
                    return;
                }
                self.push("<code>");
                let escaped = escape(&code);
                self.push(&escaped);
                self.push("</code>");
            }
            Event::SoftBreak | Event::HardBreak => {
                if self.code.is_some() {
                    self.push_code("\n");
                } else {
                    self.push("<br>");
                }
            }
            // Block-level HTML is escaped and emitted with no wrapper at all: mdast
            // serializes it as a bare sibling node. pulldown-cmark keeps the line
            // terminator in the event text, mdast does not, so trim it.
            Event::Html(html) => {
                let escaped = escape(&html);
                self.push(&escaped);
            }
            // A commenter who types `<b>` must see `<b>`, never interpreted markup.
            Event::InlineHtml(html) => self.text(&html),
            Event::Rule
            | Event::FootnoteReference(_)
            | Event::TaskListMarker(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_) => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => {
                if let Some(item) = self.items.last_mut() {
                    item.paragraph = true;
                }
                self.push("<p>");
            }
            Tag::BlockQuote(_) => self.push("<blockquote>"),
            Tag::Emphasis => self.push("<em>"),
            Tag::Strong => self.push("<strong>"),
            Tag::List(first) => {
                let ordered = first.is_some();
                self.lists.push(ordered);
                // A nested list is a sibling of the item's paragraph, not part of
                // it. A tight item has no paragraph of its own yet, so open and
                // close one around the text collected so far; otherwise the `<ul>`
                // would land inside the paragraph and change the markup's meaning.
                if let Some(item) = self.items.last_mut()
                    && !item.paragraph
                {
                    item.paragraph = true;
                    item.body = format!("<p>{}</p>", item.body);
                }
                self.push(if ordered { "<ol>" } else { "<ul>" });
            }
            Tag::Item => {
                self.push("<li>");
                self.items.push(Item {
                    body: String::new(),
                    paragraph: false,
                });
            }
            // Headings become paragraphs: a comment must not inject document structure.
            Tag::Heading { .. } => self.push("<p>"),
            Tag::Link { dest_url, .. } => {
                if self.image_alt {
                    // A link around an image contributes only the alt text.
                    return;
                }
                match safe_href(&dest_url) {
                    Some(href) => {
                        self.push("<a href=\"");
                        let escaped = escape(&href);
                        self.push(&escaped);
                        self.push("\" rel=\"ugc nofollow noreferrer\">");
                        self.link_open = true;
                    }
                    // A rejected target keeps the label as plain text.
                    None => self.link_open = false,
                }
            }
            Tag::Image { .. } => self.image_alt = true,
            Tag::HtmlBlock => self.html_block = true,
            Tag::CodeBlock(kind) => {
                // The fence info string never reaches the markup: the site renders
                // every comment code block identically.
                let _ = matches!(kind, CodeBlockKind::Fenced(_));
                self.code = Some(String::new());
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => self.push("</p>"),
            TagEnd::BlockQuote(_) => self.push("</blockquote>"),
            TagEnd::Emphasis => self.push("</em>"),
            TagEnd::Strong => self.push("</strong>"),
            TagEnd::List(_) => {
                if let Some(ordered) = self.lists.pop() {
                    self.push(if ordered { "</ol>" } else { "</ul>" });
                }
            }
            TagEnd::Item => {
                let Some(item) = self.items.pop() else { return };
                // mdast always gives a list item a paragraph child, so a tight item
                // still renders `<li><p>a</p></li>`. pulldown-cmark omits the
                // `Paragraph` events in tight lists, so add the wrapper here.
                let body = if item.paragraph {
                    item.body
                } else {
                    format!("<p>{}</p>", item.body)
                };
                self.sink().push_str(&body);
                self.push("</li>");
            }
            TagEnd::Heading(_) => self.push("</p>"),
            TagEnd::Link => {
                if self.link_open {
                    self.push("</a>");
                    self.link_open = false;
                }
            }
            TagEnd::Image => self.image_alt = false,
            TagEnd::HtmlBlock => {
                // pulldown-cmark keeps the terminator on every line but the last,
                // so the block's final newline survives. mdast has none.
                self.html_block = false;
                while self.output.ends_with('\n') {
                    self.output.pop();
                }
            }
            TagEnd::CodeBlock => {
                if let Some(code) = self.code.take() {
                    self.flush_code(&code);
                }
            }
            _ => {}
        }
    }

    fn text(&mut self, text: &str) {
        if self.code.is_some() {
            self.push_code(text);
            return;
        }
        let escaped = escape(text);
        self.push(&escaped);
    }

    fn push_code(&mut self, text: &str) {
        if let Some(code) = self.code.as_mut() {
            code.push_str(text);
        }
    }

    /// Render a finished code block as numbered lines.
    ///
    /// The line count fixes `--line-number-width` so the gutter never shifts while
    /// the reader scrolls, matching the TypeScript renderer exactly.
    fn flush_code(&mut self, code: &str) {
        let lines: Vec<&str> = code
            .split("\r\n")
            .flat_map(|part| part.split(['\r', '\n']))
            .collect();
        #[allow(clippy::redundant_guards)] // `Some(("", rest))` would need `&&str`.
        let lines: &[&str] = match lines.split_last() {
            // A trailing newline terminates the last line; it does not start one.
            Some((last, rest)) if last.is_empty() => rest,
            _ => &lines[..],
        };
        // An empty block still renders one empty line, so the gutter keeps its
        // width instead of collapsing to nothing.
        let lines: &[&str] = if lines.is_empty() { &[""] } else { lines };
        let width = lines.len().to_string().len();
        let mut html =
            String::from("<pre><code class=\"numbered-code\" style=\"--line-number-width:");
        html.push_str(&width.to_string());
        html.push_str("ch\">");
        for (index, line) in lines.iter().enumerate() {
            if index > 0 {
                html.push('\n');
            }
            html.push_str("<span class=\"line\">");
            html.push_str(&escape(line));
            html.push_str("</span>");
        }
        html.push_str("</code></pre>");
        self.push(&html);
    }
}

/// Only absolute `http(s)` URLs survive, matching the TypeScript `link` helper.
///
/// The TypeScript version round-trips every candidate through `new URL()`, which
/// lowercases the scheme and host, punycodes internationalized hosts and
/// percent-encodes the path. Reproducing that here matters: the stored artifact
/// must not change when the renderer changes, and a reader comparing two comments
/// would otherwise see two spellings of the same link.
///
/// Credentials in the authority are rejected because a comment must not be able to
/// disguise its destination. Anything else degrades to plain text.
fn safe_href(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let lowered = trimmed.to_ascii_lowercase();
    if !(lowered.starts_with("http://") || lowered.starts_with("https://")) {
        return None;
    }
    let parsed = url::Url::parse(trimmed).ok()?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    Some(parsed.into())
}

fn escape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            _ => output.push(character),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::render;

    #[test]
    fn raw_html_is_escaped_never_interpreted() {
        // A block-level HTML node is not wrapped in a paragraph, matching mdast.
        assert_eq!(
            render("<script>alert(1)</script>"),
            "&lt;script&gt;alert(1)&lt;/script&gt;"
        );
        assert_eq!(render("a < b & c"), "<p>a &lt; b &amp; c</p>");
        assert_eq!(
            render("<b>bold</b> text"),
            "<p>&lt;b&gt;bold&lt;/b&gt; text</p>"
        );
    }

    #[test]
    fn only_absolute_http_links_survive() {
        assert_eq!(
            render("[x](https://example.com/a?b=1)"),
            "<p><a href=\"https://example.com/a?b=1\" rel=\"ugc nofollow noreferrer\">x</a></p>"
        );
        for hostile in [
            "[x](/admin)",
            "[x](//evil.test)",
            "[x](javascript:alert(1))",
            "[x](https://u:p@evil.test)",
        ] {
            assert_eq!(render(hostile), "<p>x</p>", "{hostile}");
        }
    }

    #[test]
    fn structure_is_limited_to_the_whitelist() {
        assert_eq!(render("# 标题"), "<p>标题</p>");
        assert_eq!(
            render("- a\n- b"),
            "<ul><li><p>a</p></li><li><p>b</p></li></ul>"
        );
        assert_eq!(render("1. a"), "<ol><li><p>a</p></li></ol>");
        assert_eq!(render("> 引用"), "<blockquote><p>引用</p></blockquote>");
        assert_eq!(
            render("**粗** *斜* `码`"),
            "<p><strong>粗</strong> <em>斜</em> <code>码</code></p>"
        );
        // GFM-only constructs stay literal: the extension is not enabled.
        assert_eq!(render("~~x~~"), "<p>~~x~~</p>");
    }

    #[test]
    fn images_render_as_alt_text() {
        assert_eq!(render("![说明](https://example.com/a.png)"), "<p>说明</p>");
    }

    #[test]
    fn code_blocks_are_numbered_and_escape_their_body() {
        assert_eq!(
            render("```rust\nfn a() {}\n```"),
            "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\">fn a() {}</span></code></pre>"
        );
        assert_eq!(
            render("```\na\nb\nc\n```"),
            "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\">a</span>\n<span class=\"line\">b</span>\n<span class=\"line\">c</span></code></pre>"
        );
        assert_eq!(
            render("```\n<x>\n```"),
            "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\">&lt;x&gt;</span></code></pre>"
        );
    }

    #[test]
    fn line_number_width_follows_the_line_count() {
        let source = (1..=10)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let html = render(&format!("```\n{source}\n```"));
        assert!(html.contains("--line-number-width:2ch"), "{html}");
    }

    /// Golden entries whose bytes legitimately differ from the TypeScript output.
    ///
    /// Each entry needs a reason. This list is deliberately tiny: it exists so a
    /// real regression cannot hide behind "the corpus has a known difference".
    const ACCEPTED_DIVERGENCES: &[(&str, &str)] = &[(
        "`a\nb`",
        "A line ending inside an inline code span. CommonMark converts it to a space \
         (pulldown-cmark follows the spec); mdast keeps the raw newline. Both render \
         identically because HTML collapses the newline inside <code>. Matching it \
         byte-for-byte would require source spans the event stream does not expose.",
    )];

    /// Every golden entry is a real output of `web/src/lib/comment-markdown.ts`.
    ///
    /// This is the parity gate for ADR-0076: if the Rust renderer drifts, stored
    /// comment artifacts would silently change on the next render.
    #[test]
    fn matches_the_typescript_renderer_byte_for_byte() {
        let mut failures = Vec::new();
        let mut accepted = 0;
        for (source, expected) in crate::comment_markdown_golden::GOLDEN {
            let actual = render(source);
            if actual == *expected {
                continue;
            }
            if ACCEPTED_DIVERGENCES
                .iter()
                .any(|(known, _)| known == source)
            {
                accepted += 1;
                continue;
            }
            failures.push(format!(
                "source: {source:?}\n  expected: {expected:?}\n  actual:   {actual:?}"
            ));
        }
        assert!(
            failures.is_empty(),
            "{} of {} golden cases differ:\n{}",
            failures.len(),
            crate::comment_markdown_golden::GOLDEN.len(),
            failures.join("\n")
        );
        // A divergence that stopped diverging means the list is stale and would
        // hide a future regression; fail so it gets removed.
        assert_eq!(
            accepted,
            ACCEPTED_DIVERGENCES.len(),
            "an accepted divergence no longer differs; remove it from the list"
        );
    }

    #[test]
    fn paragraphs_and_breaks_match_the_reader() {
        assert_eq!(render("第一行\n第二行"), "<p>第一行<br>第二行</p>");
        assert_eq!(render("a\n\nb"), "<p>a</p><p>b</p>");
    }
}
