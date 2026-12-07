//! `remark-math` delimiter semantics, reproduced on the raw source.
//!
//! `comrak`'s `math_dollars` extension is close to micromark's, but not equal:
//! it rejects `$ x + y $` (padding), cannot close on a `$` that a Markdown
//! escape produced, normalises line endings inside the formula, and treats an
//! unterminated `$$` fence at end of input as plain text. This module scans the
//! source the way `micromark-extension-math` does so both renderers agree.
//!
//! Scanning happens per inline container (paragraph, heading, table cell) so a
//! formula can never leak across blocks, and the container prefix of a
//! blockquote (`> `) is stripped from multi-line formulas exactly like
//! micromark's line-prefix tokens.

use super::tree::Span;

/// One formula found in the source.
#[derive(Clone, Debug)]
pub(crate) struct Region {
    /// Byte offset of the opening delimiter.
    pub start: usize,
    /// Byte offset just past the closing delimiter.
    pub end: usize,
    /// Formula source, already trimmed the way `mdast-util-math` trims it.
    pub tex: String,
    /// True for `$$…$$` and for `$$` fences.
    pub display: bool,
    /// True for a `$$` fence that occupies whole lines.
    pub flow: bool,
    /// End of the formula node: a closing fence stops before its line ending,
    /// while an unterminated fence runs to the end of the container.
    pub node_end: usize,
}

/// Every formula inside `span`, in source order.
pub(crate) fn container(source: &str, span: Span) -> Vec<Region> {
    let mut regions = Vec::new();
    let mut cursor = span.start;
    let flow = flow_regions(source, span, |_| true);
    for region in &flow {
        scan_inline(source, cursor, region.start, 0, &mut regions);
        cursor = region.end;
    }
    scan_inline(source, cursor, span.end, 0, &mut regions);
    regions.extend(flow);
    regions.sort_by_key(|region| region.start);
    regions
}

/// Byte range of the content after container markers on this line.
fn content_start(source: &str, line_start: usize) -> usize {
    let mut cursor = line_start;
    let bytes = source.as_bytes();
    loop {
        let mut spaces = 0;
        while cursor < bytes.len() && bytes[cursor] == b' ' && spaces < 3 {
            cursor += 1;
            spaces += 1;
        }
        if cursor < bytes.len() && bytes[cursor] == b'>' {
            cursor += 1;
            if cursor < bytes.len() && bytes[cursor] == b' ' {
                cursor += 1;
            }
            continue;
        }
        return cursor;
    }
}

fn line_end(source: &str, start: usize, limit: usize) -> usize {
    source[start..limit]
        .find('\n')
        .map_or(limit, |offset| start + offset)
}

/// `$` run at the start of a line that can open a `$$` fence.
fn fence_open(source: &str, span: Span, line_start: usize) -> Option<(usize, usize)> {
    let start = content_start(source, line_start);
    let end = line_end(source, start, span.end);
    let line = &source[start..end];
    let size = line.bytes().take_while(|byte| *byte == b'$').count();
    if size < 2 {
        return None;
    }
    let meta = line[size..].trim_start_matches([' ', '\t']);
    if meta.contains('$') {
        return None;
    }
    Some((start, size))
}

fn closing_fence(source: &str, span: Span, line_start: usize, size_open: usize) -> Option<usize> {
    let start = content_start(source, line_start);
    let end = line_end(source, start, span.end);
    let line = &source[start..end];
    let size = line.bytes().take_while(|byte| *byte == b'$').count();
    if size < size_open {
        return None;
    }
    line[size..]
        .trim_end_matches([' ', '\t', '\r'])
        .is_empty()
        .then_some(end)
}

pub(crate) fn flow_regions(
    source: &str,
    span: Span,
    can_open: impl Fn(usize) -> bool,
) -> Vec<Region> {
    let mut out = Vec::new();
    let mut line_start = span.start;
    while line_start < span.end {
        if let Some((open, size)) = fence_open(source, span, line_start)
            && can_open(open)
        {
            let open_end = line_end(source, open, span.end);
            let content_start = (open_end + 1).min(span.end);
            let mut cursor = content_start;
            let mut closing_line = None;
            while cursor < span.end {
                if let Some(node_end) = closing_fence(source, span, cursor, size) {
                    closing_line = Some((cursor, node_end));
                    break;
                }
                cursor = line_end(source, cursor, span.end) + 1;
            }
            let (body_end, node_end) = closing_line.unwrap_or((span.end, span.end));
            let end = (node_end + 1).min(span.end);
            out.push(Region {
                start: open,
                end,
                tex: build_tex(source, content_start, body_end, open - line_start),
                display: true,
                flow: true,
                node_end,
            });
            line_start = end;
        } else {
            line_start = line_end(source, line_start, span.end) + 1;
        }
    }
    out
}

/// Join content lines, stripping the fence indent and container markers.
fn build_tex(source: &str, start: usize, end: usize, indent: usize) -> String {
    let mut body = &source[start..end];
    if let Some(rest) = body.strip_suffix('\n') {
        body = rest;
    }
    let mut lines = Vec::new();
    for line in body.split('\n') {
        let mut stripped = line;
        let mut removed = 0;
        while removed < indent && stripped.starts_with(' ') {
            stripped = &stripped[1..];
            removed += 1;
        }
        while let Some(rest) = stripped.strip_prefix('>') {
            stripped = rest.strip_prefix(' ').unwrap_or(rest);
        }
        lines.push(stripped);
    }
    lines.join("\n")
}

/// micromark's `mathText`: `$…$` and `$$…$$` with padding rules.
fn scan_inline(source: &str, start: usize, end: usize, indent: usize, out: &mut Vec<Region>) {
    let bytes = source.as_bytes();
    let mut cursor = start;
    while cursor < end {
        match bytes[cursor] {
            b'\\' => {
                let next = source[cursor + 1..end].chars().next();
                cursor += match next {
                    Some(character) if character.is_ascii_punctuation() => 1 + character.len_utf8(),
                    _ => 1,
                };
            }
            b'`' => {
                let size = source[cursor..end]
                    .bytes()
                    .take_while(|byte| *byte == b'`')
                    .count();
                cursor = code_span_end(source, cursor + size, end, size).unwrap_or(cursor + size);
            }
            b'<' => {
                let tag = source[cursor + 1..end].chars().next();
                if tag.is_some_and(|character| {
                    character.is_ascii_alphabetic() || matches!(character, '/' | '!' | '?')
                }) && let Some(offset) = source[cursor..end].find('>')
                {
                    cursor += offset + 1;
                    continue;
                }
                cursor += 1;
            }
            b'$' => match inline_region(source, cursor, end) {
                Some((region, next)) => {
                    out.push(Region {
                        tex: trim_inline(&region, source, cursor, indent),
                        ..region
                    });
                    cursor = next;
                }
                None => {
                    cursor += source[cursor..end]
                        .bytes()
                        .take_while(|byte| *byte == b'$')
                        .count();
                }
            },
            byte => cursor += utf8_len(byte),
        }
    }
}

fn utf8_len(byte: u8) -> usize {
    match byte {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

fn code_span_end(source: &str, from: usize, end: usize, size: usize) -> Option<usize> {
    let mut cursor = from;
    while cursor < end {
        if source.as_bytes()[cursor] == b'`' {
            let run = source[cursor..end]
                .bytes()
                .take_while(|byte| *byte == b'`')
                .count();
            if run == size {
                return Some(cursor + run);
            }
            cursor += run;
            continue;
        }
        cursor += utf8_len(source.as_bytes()[cursor]);
    }
    None
}

/// Find the closing run for the `$` run at `start`.
fn inline_region(source: &str, start: usize, end: usize) -> Option<(Region, usize)> {
    let size = source[start..end]
        .bytes()
        .take_while(|byte| *byte == b'$')
        .count();
    let mut cursor = start + size;
    while cursor < end {
        if source.as_bytes()[cursor] == b'$' {
            let run = source[cursor..end]
                .bytes()
                .take_while(|byte| *byte == b'$')
                .count();
            if run == size {
                return Some((
                    Region {
                        start,
                        end: cursor + run,
                        tex: String::new(),
                        display: size >= 2,
                        flow: false,
                        node_end: cursor + run,
                    },
                    cursor + run,
                ));
            }
            cursor += run;
            continue;
        }
        cursor += utf8_len(source.as_bytes()[cursor]);
    }
    None
}

/// Strip one padding space/line ending on each side when both sides have one,
/// then GitHub's optional backtick pair, then container markers per line.
fn trim_inline(region: &Region, source: &str, start: usize, indent: usize) -> String {
    let open = region.start
        + source[region.start..region.end]
            .bytes()
            .take_while(|byte| *byte == b'$')
            .count();
    let close = region.end
        - source[region.start..region.end]
            .bytes()
            .rev()
            .take_while(|byte| *byte == b'$')
            .count();
    let mut body = &source[open..close];
    let padded = |value: &str, front: bool| {
        let character = if front {
            value.chars().next()
        } else {
            value.chars().next_back()
        };
        matches!(character, Some(' ') | Some('\n') | Some('\r'))
    };
    if padded(body, true) && padded(body, false) && !body.chars().all(|c| c == ' ' || c == '\n') {
        body = strip_one(body, true);
        body = strip_one(body, false);
    }
    let mut tex = build_tex(body, 0, body.len(), indent);
    if !region.display && body.starts_with('`') && body.ends_with('`') && tex.len() >= 2 {
        tex = tex.chars().skip(1).collect::<String>();
        tex.pop();
    }
    let _ = start;
    tex
}

fn strip_one(value: &str, front: bool) -> &str {
    if front {
        if let Some(rest) = value.strip_prefix("\r\n") {
            return rest;
        }
        return &value[value.chars().next().map_or(0, char::len_utf8)..];
    }
    if let Some(rest) = value.strip_suffix("\r\n") {
        return rest;
    }
    &value[..value.len() - value.chars().next_back().map_or(0, char::len_utf8)]
}
