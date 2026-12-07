//! Small helpers shared by the renderer: escaping, offsets and fingerprints.

use std::collections::HashMap;
use std::sync::OnceLock;

use sha2::{Digest, Sha256};

/// Serialize a text node the way Astro's `hast-util-to-html` configuration does:
/// only `&` and `<` need escaping; quotes and `>` stay literal.
pub fn escape_text(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => output.push_str("&#x26;"),
            '<' => output.push_str("&#x3C;"),
            _ => output.push(character),
        }
    }
    output
}

/// Attribute values escape `&`, `"` and `'`; `<` and `>` stay literal.
pub fn escape_attr(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => output.push_str("&#x26;"),
            '"' => output.push_str("&#x22;"),
            '\'' => output.push_str("&#x27;"),
            _ => output.push(character),
        }
    }
    output
}

/// Convert a byte offset into the source to a UTF-16 code-unit offset.
///
/// JavaScript positions and editor textareas count UTF-16 code units. The
/// renderer works with byte spans because Rust strings are UTF-8; this is the
/// single conversion point at the public boundary.
pub fn utf16_offset(source: &str, byte: usize) -> usize {
    let byte = byte.min(source.len());
    let prefix = &source[..byte];
    if prefix.is_ascii() {
        return prefix.len();
    }
    prefix.encode_utf16().count()
}

/// `encodeURIComponent` without pulling in a URL crate: unreserved ASCII stays,
/// every other UTF-8 byte becomes uppercase `%XX`.
pub fn encode_uri_component(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            output.push(char::from(byte));
        } else {
            use std::fmt::Write as _;
            let _ = write!(output, "%{byte:02X}");
        }
    }
    output
}

/// First 16 hex characters of the SHA-256 digest, matching Mermaid's
/// `createHash('sha256').update(source).digest('hex').slice(0, 16)`.
pub fn fingerprint(source: &str) -> String {
    let digest = Sha256::digest(source.as_bytes());
    let mut output = String::with_capacity(16);
    for byte in digest.iter().take(8) {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

/// Decode HTML character references with the HTML5 entity table.
pub fn decode_entities(value: &str) -> String {
    if !value.contains('&') {
        return value.to_owned();
    }
    let mut output = String::with_capacity(value.len());
    let bytes = value.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'&' {
            let next = value[index..]
                .find('&')
                .map_or(value.len(), |offset| index + offset);
            output.push_str(&value[index..next]);
            index = next;
            continue;
        }
        let rest = &value[index..];
        let end = rest.find(';').map(|offset| offset + 1);
        if let Some(end) = end
            && end > 2
            && end <= 34
        {
            let entity = &rest[..end];
            if let Some(decoded) = decode_entity(entity) {
                output.push_str(&decoded);
                index += end;
                continue;
            }
        }
        output.push('&');
        index += 1;
    }
    output
}

fn decode_entity(entity: &str) -> Option<String> {
    if let Some(number) = entity.strip_prefix("&#") {
        let (digits, radix) = match number.strip_prefix(['x', 'X']) {
            Some(hex) => (hex, 16),
            None => (number, 10),
        };
        let digits = digits.strip_suffix(';')?;
        let value = u32::from_str_radix(digits, radix).ok()?;
        // HTML replaces out-of-range references with U+FFFD and remaps the
        // C1 control block to Windows-1252. The corpus only uses valid
        // references, but never produce a surrogate or NUL.
        if value == 0 || (0xD800..=0xDFFF).contains(&value) || value > 0x10FFFF {
            return Some("\u{FFFD}".to_owned());
        }
        return Some(char::from_u32(value)?.to_string());
    }
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        entities::ENTITIES
            .iter()
            .map(|entity| (entity.entity, entity.characters))
            .collect()
    });
    table.get(entity).map(|value| (*value).to_owned())
}

/// `thumbnailSource` in `web/src/lib/image-thumbnails.ts`.
pub fn thumbnail_source(token: &str) -> Option<String> {
    if token.is_empty() || token.len() > 32_768 {
        return None;
    }
    if let Some(data) = token.strip_prefix("webp:") {
        return small_webp(data).then(|| format!("data:image/webp;base64,{data}"));
    }
    let url = percent_decode(token)?;
    if url.len() > 2048
        || url
            .chars()
            .any(|c| c <= '\u{20}' || c == '\u{7f}' || c == '\\')
    {
        return None;
    }
    if let Some(rest) = url.strip_prefix('/')
        && !rest.starts_with('/')
    {
        return Some(url);
    }
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') || authority.chars().any(char::is_whitespace)
    {
        return None;
    }
    Some(url)
}

fn percent_decode(value: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(value.len());
    let input = value.as_bytes();
    let mut index = 0;
    while index < input.len() {
        if input[index] == b'%' {
            let hex = value.get(index + 1..index + 3)?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            bytes.push(input[index]);
            index += 1;
        }
    }
    String::from_utf8(bytes).ok()
}

fn small_webp(data: &str) -> bool {
    if data.is_empty()
        || !data.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || byte == b'+' || byte == b'/' || byte == b'='
        })
    {
        return false;
    }
    let Some(binary) = base64_decode(data) else {
        return false;
    };
    if binary.len() < 30 || &binary[0..4] != b"RIFF" || &binary[8..12] != b"WEBP" {
        return false;
    }
    let byte = |index: usize| binary.get(index).copied().unwrap_or(0) as u32;
    let (width, height) = match &binary[12..16] {
        b"VP8 " => {
            if &binary[23..26] != b"\x9d\x01\x2a" {
                return false;
            }
            (
                byte(26) + (byte(27) & 63) * 256,
                byte(28) + (byte(29) & 63) * 256,
            )
        }
        b"VP8L" => {
            if byte(20) != 47 {
                return false;
            }
            (
                1 + byte(21) + (byte(22) & 63) * 256,
                1 + (byte(22) >> 6) + byte(23) * 4 + (byte(24) & 15) * 1024,
            )
        }
        b"VP8X" => {
            if byte(20) & 2 != 0 {
                return false;
            }
            (
                1 + byte(24) + byte(25) * 256 + byte(26) * 65536,
                1 + byte(27) + byte(28) * 256 + byte(29) * 65536,
            )
        }
        _ => return false,
    };
    width >= 1 && height >= 1 && width.max(height) <= 640
}

fn base64_decode(value: &str) -> Option<Vec<u8>> {
    let mut output = Vec::with_capacity(value.len() * 3 / 4);
    let mut accumulator = 0u32;
    let mut bits = 0u32;
    for byte in value.bytes() {
        let digit = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        accumulator = (accumulator << 6) | u32::from(digit);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push((accumulator >> bits) as u8);
        }
    }
    Some(output)
}

/// Decode `%XX` sequences; malformed input keeps the literal `%`.
pub fn decode_uri_component(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = &value[index + 1..index + 3];
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                output.push(byte);
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}

/// `mdast-util-to-hast`'s URL normalization (`encodeURI` semantics): keep URI
/// reserved characters, percent-encode everything else (including CJK).
pub fn normalize_uri(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b';' | b'/'
                    | b'?'
                    | b':'
                    | b'@'
                    | b'&'
                    | b'='
                    | b'+'
                    | b'$'
                    | b','
                    | b'-'
                    | b'_'
                    | b'.'
                    | b'!'
                    | b'~'
                    | b'*'
                    | b'\''
                    | b'('
                    | b')'
                    | b'#'
                    | b'%'
                    | b'['
                    | b']'
            )
        {
            output.push(char::from(byte));
        } else {
            use std::fmt::Write as _;
            let _ = write!(output, "%{byte:02X}");
        }
    }
    output
}
