//! Splitting a text node at formula delimiters.
//!
//! comrak hands over decoded text (entities and Markdown escapes already
//! resolved), while formula offsets come from the raw source. This module maps
//! one to the other so text before and after a formula is emitted unchanged.

use super::Render;
use super::tree::{Node, Span};

pub(crate) fn push_text(
    state: &mut Render<'_>,
    value: &str,
    span: Span,
    from: usize,
    output: &mut Vec<Node>,
) {
    let mut cursor = from;
    loop {
        let next = state
            .regions
            .iter()
            .enumerate()
            .skip(state.region_cursor)
            .find(|(_, region)| region.start >= cursor && region.start < span.end)
            .map(|(index, region)| (index, region.clone()));
        let Some((index, region)) = next else {
            break;
        };
        push_slice(state, value, span, cursor, region.start, output);
        state.region_cursor = index + 1;
        if region.flow {
            state.suppress_until = Some(region.end);
            if region.end >= span.end {
                return;
            }
            cursor = region.end;
            state.suppress_until = None;
            continue;
        }
        output.extend(super::math::inline_region(state, &region));
        if region.end > span.end {
            state.suppress_until = Some(region.end);
            return;
        }
        cursor = region.end;
    }
    push_slice(state, value, span, cursor, span.end, output);
}

pub(crate) fn push_slice(
    state: &Render<'_>,
    value: &str,
    span: Span,
    from: usize,
    to: usize,
    output: &mut Vec<Node>,
) {
    if to <= from {
        return;
    }
    let source = state.source.get(span.start..span.end).unwrap_or_default();
    let Some(piece) = text_slice(value, source, span, from, to) else {
        return;
    };
    if piece.is_empty() {
        return;
    }
    output.push(Node::Text {
        value: piece,
        span: Some(Span {
            start: from,
            end: to,
        }),
    });
}

/// Slice the decoded text by source offsets.
pub(crate) fn text_slice(
    value: &str,
    source: &str,
    span: Span,
    from: usize,
    to: usize,
) -> Option<String> {
    if from == span.start && to == span.end {
        return Some(value.to_owned());
    }
    if value == source {
        return Some(value.get(from - span.start..to - span.start)?.to_owned());
    }
    let (decoded, map) = decode_map(source);
    if decoded != value {
        return None;
    }
    let start = map[from - span.start]?;
    let end = map[to - span.start]?;
    Some(value.get(start..end)?.to_owned())
}

/// Decode a text node's source while recording value offsets per source byte.
pub(crate) fn decode_map(source: &str) -> (String, Vec<Option<usize>>) {
    let mut value = String::with_capacity(source.len());
    let mut map = vec![None; source.len() + 1];
    map[0] = Some(0);
    let bytes = source.as_bytes();
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] == b'\\'
            && let Some(character) = source[cursor + 1..].chars().next()
            && character.is_ascii_punctuation()
        {
            value.push(character);
            cursor += 1 + character.len_utf8();
            map[cursor] = Some(value.len());
            continue;
        }
        if bytes[cursor] == b'&'
            && let Some(end) = entity_end(source, cursor)
        {
            let original = &source[cursor..end];
            let decoded = super::util::decode_entities(original);
            if decoded != original {
                value.push_str(&decoded);
                cursor = end;
                map[cursor] = Some(value.len());
                continue;
            }
        }
        let character = source[cursor..].chars().next().expect("non-empty");
        value.push(character);
        cursor += character.len_utf8();
        map[cursor] = Some(value.len());
    }
    (value, map)
}

pub(crate) fn entity_end(source: &str, start: usize) -> Option<usize> {
    let rest = &source[start + 1..];
    let semicolon = rest.find(';')?;
    (semicolon <= 32).then_some(start + 1 + semicolon + 1)
}

/// Source range of a text node.
///
/// comrak's source position for a text node that follows a lazy continuation
/// line can point past its own content, so fall back to locating the decoded
/// value from the last converted text node onward.
pub(crate) fn locate(state: &Render<'_>, value: &str, hint: Span) -> Span {
    let source = state.source;
    let hint_end = hint.end.min(source.len());
    if hint.start < hint_end && decode_slice(&source[hint.start..hint_end]) == value {
        return Span {
            start: hint.start,
            end: hint_end,
        };
    }
    let mut start = state.text_cursor.min(source.len());
    while start < source.len() {
        if let Some(end) = match_at(source, start, value) {
            return Span { start, end };
        }
        start += source[start..].chars().next().map_or(1, char::len_utf8);
    }
    hint
}

fn decode_slice(source: &str) -> String {
    let mut decoded = String::new();
    let mut cursor = 0;
    while cursor < source.len() {
        let (chunk, next) = decode_unit(source, cursor);
        decoded.push_str(&chunk);
        cursor = next;
    }
    decoded
}

fn match_at(source: &str, start: usize, value: &str) -> Option<usize> {
    let mut decoded = String::new();
    let mut cursor = start;
    while cursor < source.len() {
        let (chunk, next) = decode_unit(source, cursor);
        decoded.push_str(&chunk);
        cursor = next;
        if decoded == value {
            return Some(cursor);
        }
        if !value.starts_with(&decoded) {
            return None;
        }
    }
    None
}

/// Decode one unit (escape, entity or character) at `cursor`.
fn decode_unit(source: &str, cursor: usize) -> (String, usize) {
    let bytes = source.as_bytes();
    if bytes[cursor] == b'\\'
        && let Some(character) = source[cursor + 1..].chars().next()
        && character.is_ascii_punctuation()
    {
        return (character.to_string(), cursor + 1 + character.len_utf8());
    }
    if bytes[cursor] == b'&'
        && let Some(end) = entity_end(source, cursor)
    {
        let original = &source[cursor..end];
        let decoded = super::util::decode_entities(original);
        if decoded != original {
            return (decoded, end);
        }
    }
    let character = source[cursor..].chars().next().expect("non-empty");
    (character.to_string(), cursor + character.len_utf8())
}
