//! `:::gallery` block recognition.
//!
//! The TS plugin runs on mdast root paragraphs and records image offsets before
//! images are converted. This module does the same on comrak's root paragraphs.

use comrak::arena_tree::Node as AstNode;
use std::cell::RefCell;

use comrak::nodes::{Ast, NodeValue};

use super::{GalleryData, Render};

/// Record every valid root gallery in `state.galleries` and `gallery_images`.
pub fn discover<'a>(state: &mut Render<'_>, root: &'a AstNode<'a, RefCell<Ast>>) {
    let children: Vec<_> = root.children().collect();
    for child in children {
        let data = child.data.borrow();
        if !matches!(data.value, NodeValue::Paragraph) {
            continue;
        }
        let span = super::parse::span_for(state, data.sourcepos);
        if !state.source[span.start..].starts_with(":::gallery") {
            continue;
        }
        let Some((title, place, photos)) = region(state, span) else {
            continue;
        };
        if photos.is_empty() {
            continue;
        }
        for photo in &photos {
            state.gallery_images.insert(*photo);
        }
        state.galleries.insert(
            span.start,
            GalleryData {
                title,
                place,
                photos,
            },
        );
    }
}

fn region(
    state: &Render<'_>,
    span: super::tree::Span,
) -> Option<(String, Option<String>, Vec<usize>)> {
    let source = state.source;
    let first_end = source[span.start..]
        .find('\n')
        .map_or(span.end, |offset| span.start + offset);
    let line = source[span.start..first_end].trim_end();
    let rest = line.strip_prefix(":::gallery")?;
    let (title, attributes) = if let Some(rest) = rest.strip_prefix('[') {
        let close = find_unescaped(rest, ']')?;
        let title = rest[..close].replace("\\[", "[").replace("\\]", "]");
        (
            title.chars().take(200).collect::<String>(),
            &rest[close + 1..],
        )
    } else {
        (String::new(), rest)
    };
    let place = if attributes.trim().is_empty() {
        None
    } else {
        let parsed = super::inline::parse_photo_attributes(attributes, &["place"])?;
        if parsed.length != attributes.len() {
            return None;
        }
        parsed.place()
    };
    let mut photos = Vec::new();
    let mut cursor = first_end.saturating_add(1);
    let mut closed = false;
    while cursor < span.end {
        let end = source[cursor..]
            .find('\n')
            .map_or(span.end, |offset| cursor + offset);
        let raw = &source[cursor..end];
        let line = raw.trim_end();
        let margin = line.len() - line.trim_start().len();
        let content = &line[margin..];
        if content == ":::" {
            if end >= span.end {
                closed = true;
            }
            break;
        }
        if content.is_empty() {
            cursor = end + 1;
            continue;
        }
        if !content.starts_with("![") {
            return None;
        }
        let image_end = image_syntax_end(content)?;
        let suffix = &content[image_end..];
        if !suffix.trim().is_empty() {
            let parsed = super::inline::parse_photo_attributes(suffix, super::inline::PHOTO_KEYS)?;
            if parsed.length != suffix.trim_end().len() {
                return None;
            }
        }
        photos.push(cursor + margin);
        cursor = end + 1;
    }
    closed.then_some((title, place, photos))
}

fn find_unescaped(value: &str, needle: char) -> Option<usize> {
    let mut escaped = false;
    for (index, character) in value.char_indices() {
        if escaped {
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == needle {
            return Some(index);
        }
    }
    None
}

/// End of one inline image (`![alt](dest "title")` or `![alt][ref]`).
fn image_syntax_end(value: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_alt = false;
    let mut escaped = false;
    let mut reference = false;
    for (index, character) in value.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' => escaped = true,
            '[' if !in_alt && !reference => in_alt = true,
            ']' if in_alt => {
                in_alt = false;
                match value[index + 1..].chars().next()? {
                    '(' => {}
                    '[' => reference = true,
                    _ => return None,
                }
            }
            '(' if !in_alt => depth += 1,
            ')' if !in_alt => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            ']' if reference => return Some(index + 1),
            _ => {}
        }
    }
    None
}
