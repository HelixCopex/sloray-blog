//! Photo attribute suffixes, image nodes and dimension guards.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use comrak::arena_tree::Node as AstNode;
use comrak::nodes::Ast;
use regex::Regex;

use super::Render;
use super::tree::{Node, Span, attr, element};

pub(crate) const PHOTO_KEYS: &[&str] = &[
    "width",
    "height",
    "placeholder",
    "thumbnail",
    "place",
    "camera",
    "lens",
    "focal-length",
    "aperture",
    "shutter",
    "iso",
];

pub(crate) const MEDIA_PLACEHOLDER: &str = "/.well-known/sloray-media-reference";

pub(crate) struct ParsedPhoto {
    pub length: usize,
    pub values: BTreeMap<String, String>,
}

impl ParsedPhoto {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    pub fn place(&self) -> Option<String> {
        self.get("place").map(clean_field)
    }

    pub fn stored(&self) -> super::PhotoAttributes {
        super::PhotoAttributes {
            place: self.place(),
            camera: self.get("camera").map(clean_field),
            lens: self.get("lens").map(clean_field),
            focal_length: self.get("focal-length").map(clean_field),
            aperture: self.get("aperture").map(clean_field),
            shutter: self.get("shutter").map(clean_field),
            iso: self.get("iso").map(clean_field),
        }
    }
}

/// `photo-markdown.ts::parsePhotoAttributes`, including JSON string values.
pub fn parse_photo_attributes(source: &str, allowed: &[&str]) -> Option<ParsedPhoto> {
    if !source.starts_with('{') {
        return None;
    }
    let mut values = BTreeMap::new();
    let mut end = 1;
    while end < source.len() {
        if source.as_bytes()[end] == b'}' {
            return (!values.is_empty()).then_some(ParsedPhoto {
                length: end + 1,
                values,
            });
        }
        let after_space = end + source[end..].len() - source[end..].trim_start().len();
        end = after_space;
        if end >= source.len() || source.as_bytes()[end] == b'}' {
            continue;
        }
        let key_start = end;
        if !source.as_bytes()[end].is_ascii_lowercase() {
            return None;
        }
        end += 1;
        while end < source.len()
            && (source.as_bytes()[end].is_ascii_lowercase() || source.as_bytes()[end] == b'-')
        {
            end += 1;
        }
        let key = &source[key_start..end];
        if !allowed.contains(&key) || values.contains_key(key) {
            return None;
        }
        if source.as_bytes().get(end) != Some(&b'=') {
            return None;
        }
        end += 1;
        let value = if source.as_bytes().get(end) == Some(&b'"') {
            end += 1;
            let start = end;
            let mut escaped = false;
            while end < source.len() {
                let byte = source.as_bytes()[end];
                if byte == b'\n' || byte == b'\r' {
                    return None;
                }
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == b'"' {
                    break;
                }
                end += 1;
            }
            if source.as_bytes().get(end) != Some(&b'"') {
                return None;
            }
            let raw = &source[start..end];
            end += 1;
            json_unescape(raw)?
        } else {
            let start = end;
            while end < source.len() {
                let byte = source.as_bytes()[end];
                if byte.is_ascii_whitespace() || matches!(byte, b'{' | b'}' | b'"') {
                    break;
                }
                end += 1;
            }
            if start == end {
                return None;
            }
            source[start..end].to_owned()
        };
        values.insert(key.to_owned(), value);
    }
    None
}

fn json_unescape(raw: &str) -> Option<String> {
    let mut output = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            output.push(character);
            continue;
        }
        match chars.next()? {
            '"' => output.push('"'),
            '\\' => output.push('\\'),
            '/' => output.push('/'),
            'b' => output.push('\u{8}'),
            'f' => output.push('\u{c}'),
            'n' => output.push('\n'),
            'r' => output.push('\r'),
            't' => output.push('\t'),
            'u' => {
                let mut hex = String::new();
                for _ in 0..4 {
                    hex.push(chars.next()?);
                }
                output.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
            }
            _ => return None,
        }
    }
    Some(output)
}

fn clean_field(value: &str) -> String {
    let cleaned: String = value
        .trim()
        .chars()
        .filter(|character| !character.is_control())
        .take(120)
        .collect();
    cleaned
}

fn suffix_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(
            r"(?i)^\{width=(\d+) height=(\d+)(?: placeholder=(#[0-9a-f]{6},#[0-9a-f]{6}))?(?: thumbnail=([^\s}]+))?\}",
        )
        .expect("valid regex")
    })
}

/// An image node with its `media:` placeholder, attribute suffix and span.
pub(crate) fn image<'a>(
    state: &mut Render<'_>,
    node: &'a AstNode<'a, std::cell::RefCell<Ast>>,
    url: &str,
    title: &str,
    span: Span,
    next_text: Option<&str>,
) -> Node {
    let alt = super::parse::ast_text(node);
    // `remark` keeps `imageReference` as its own node type, and `imageDimensions`
    // only turns a literal `media:` URL into a media slot for `image` nodes.
    // A reference-style image therefore stays an ordinary image whose `media:`
    // URL the sanitizer later strips.
    let inline_form = state
        .source
        .get(span.start..span.end)
        .is_some_and(|text| text.ends_with(')'));
    let media = inline_form
        .then(|| super::parse::media_reference(url))
        .flatten();
    let gallery = state.gallery_images.contains(&span.start);
    let mut metadata = super::ContentImage {
        url: url.to_owned(),
        start: span.start,
        end: span.end,
        gallery,
        media_id: media,
        ..Default::default()
    };
    let after = &state.source[span.end..];
    // `imageDimensions` only consumes a suffix that fits inside the text node
    // that follows the image; an autolink inside it splits the node first.
    let mut consumed = 0;
    if let Some(next_text) = next_text.filter(|_| !url.is_empty()) {
        if gallery || media.is_some() {
            let limit = after.floor_char_boundary(after.len().min(36_000));
            if let Some(parsed) = parse_photo_attributes(&after[..limit], PHOTO_KEYS)
                && next_text.starts_with(&after[..parsed.length])
            {
                apply_photo(&mut metadata, &parsed);
                consumed = parsed.length;
            }
        } else if let Some(captures) = suffix_regex().captures(after)
            && next_text.starts_with(&captures[0])
        {
            let width: u32 = captures[1].parse().ok().unwrap_or(0);
            let height: u32 = captures[2].parse().ok().unwrap_or(0);
            if valid_dimensions(width, height) {
                metadata.width = Some(width);
                metadata.height = Some(height);
                if let Some(placeholder) = captures.get(3) {
                    metadata.placeholder = Some(placeholder.as_str().to_ascii_lowercase());
                }
                if let Some(thumbnail) = captures.get(4) {
                    metadata.thumbnail = Some(thumbnail.as_str().to_owned());
                }
                consumed = captures[0].len();
            }
        }
    }
    if consumed > 0 {
        if gallery || media.is_some() {
            metadata.attribute_start = Some(span.end);
        }
        metadata.end = span.end + consumed;
        state.trim_until = metadata.end;
    }
    // `imageDimensions` records nothing for an image without a URL, so
    // `imageFrames` cannot add the caption wrapper for `![alt]()`.
    if !url.is_empty() {
        state.images.push(metadata.clone());
    }

    let mut attrs = vec![
        attr(
            "src",
            if media.is_some() {
                MEDIA_PLACEHOLDER.to_owned()
            } else {
                super::util::normalize_uri(url)
            },
        ),
        attr("alt", alt),
    ];
    if !title.is_empty() {
        attrs.push(attr("title", title));
    }
    if let (Some(width), Some(height)) = (metadata.width, metadata.height) {
        attrs.push(attr("width", width.to_string()));
        attrs.push(attr("height", height.to_string()));
    }
    element("img", attrs, Vec::new()).with_span(Some(Span {
        start: span.start,
        end: metadata.end,
    }))
}

fn apply_photo(metadata: &mut super::ContentImage, parsed: &ParsedPhoto) {
    let width = parsed
        .get("width")
        .filter(|value| value.bytes().all(|byte| byte.is_ascii_digit()));
    let height = parsed
        .get("height")
        .filter(|value| value.bytes().all(|byte| byte.is_ascii_digit()));
    if let (Some(width), Some(height)) = (width, height) {
        let width: u32 = width.parse().unwrap_or(0);
        let height: u32 = height.parse().unwrap_or(0);
        if valid_dimensions(width, height) {
            metadata.width = Some(width);
            metadata.height = Some(height);
        }
    }
    if let Some(placeholder) = parsed.get("placeholder")
        && valid_placeholder(placeholder)
    {
        metadata.placeholder = Some(placeholder.to_ascii_lowercase());
    }
    metadata.thumbnail = parsed.get("thumbnail").map(str::to_owned);
    let photo = parsed.stored();
    metadata.photo = Some(photo);
}

fn valid_dimensions(width: u32, height: u32) -> bool {
    width > 0
        && height > 0
        && width <= 65_535
        && height <= 65_535
        && u64::from(width) * u64::from(height) <= 268_435_456
}

fn valid_placeholder(value: &str) -> bool {
    value.len() == 15
        && value.as_bytes()[0] == b'#'
        && value.as_bytes()[8] == b'#'
        && value.as_bytes()[9..]
            .iter()
            .chain(value.as_bytes()[1..7].iter())
            .all(u8::is_ascii_hexdigit)
}
