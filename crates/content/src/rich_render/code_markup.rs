//! Structured lexers for JSON, diffs and markup.

use super::code_tokens::{Token, raw_token, token};
use super::util::escape_text;

pub(super) fn json(line: &str) -> Vec<Token> {
    let bytes = line.as_bytes();
    let mut output = Vec::new();
    let mut index = 0;
    let mut pending = String::new();
    while index < bytes.len() {
        match bytes[index] {
            b' ' | b'\t' => {
                pending.push(' ');
                index += 1;
            }
            b'"' => {
                let start = index;
                index += 1;
                while index < bytes.len() {
                    if bytes[index] == b'\\' {
                        index += 2;
                        continue;
                    }
                    if bytes[index] == b'"' {
                        index += 1;
                        break;
                    }
                    index += 1;
                }
                let mut look = index;
                while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                    look += 1;
                }
                let class = if look < bytes.len() && bytes[look] == b':' {
                    "keyword"
                } else {
                    "string-expression"
                };
                output.push(token(
                    Some(class),
                    format!("{pending}{}", &line[start..index]),
                ));
                pending.clear();
            }
            b'-' | b'0'..=b'9' => {
                let start = index;
                index += 1;
                while index < bytes.len()
                    && matches!(bytes[index], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
                {
                    index += 1;
                }
                output.push(token(
                    Some("constant"),
                    format!("{pending}{}", &line[start..index]),
                ));
                pending.clear();
            }
            b'{' | b'}' | b'[' | b']' => {
                output.push(token(
                    Some("foreground"),
                    format!("{pending}{}", line[index..].chars().next().unwrap()),
                ));
                pending.clear();
                index += 1;
            }
            b':' | b',' => {
                output.push(token(
                    Some("punctuation"),
                    format!("{pending}{}", line[index..].chars().next().unwrap()),
                ));
                pending.clear();
                index += 1;
            }
            b't' | b'f' | b'n' => {
                let start = index;
                while index < bytes.len() && bytes[index].is_ascii_alphabetic() {
                    index += 1;
                }
                let word = &line[start..index];
                let class = matches!(word, "true" | "false" | "null").then_some("constant");
                output.push(token(class, format!("{pending}{word}")));
                pending.clear();
            }
            _ => {
                let start = index;
                let next = line[index..]
                    .char_indices()
                    .nth(1)
                    .map_or(bytes.len(), |(offset, _)| index + offset);
                index = next;
                let character = &line[start..index];
                output.push(token(None, format!("{pending}{character}")));
                pending.clear();
            }
        }
    }
    if !pending.is_empty() {
        output.push(token(None, pending));
    }
    output
}

pub(super) fn diff(line: &str) -> Vec<Token> {
    if let Some(rest) = line.strip_prefix('-') {
        return vec![raw_token(
            "deleted",
            format!(
                "<span style=\"user-select: none;\">-</span>{}",
                escape_text(rest)
            ),
        )];
    }
    if let Some(rest) = line.strip_prefix('+') {
        return vec![raw_token(
            "inserted",
            format!(
                "<span style=\"user-select: none;\">+</span>{}",
                escape_text(rest)
            ),
        )];
    }
    vec![token(None, line)]
}

pub(super) fn markup(line: &str) -> Vec<Token> {
    if line.trim_start().starts_with("<!--") {
        return vec![token(Some("comment"), line)];
    }
    let bytes = line.as_bytes();
    let mut output = Vec::new();
    let mut index = 0;
    let mut pending = String::new();
    while index < bytes.len() {
        if bytes[index] != b'<' {
            let start = index;
            while index < bytes.len() && bytes[index] != b'<' {
                index += 1;
            }
            pending.push_str(&line[start..index]);
            continue;
        }
        let start = index;
        index += 1;
        if index < bytes.len() && matches!(bytes[index], b'/' | b'!' | b'?') {
            index += 1;
        }
        let name_start = index;
        while index < bytes.len()
            && (bytes[index].is_ascii_alphanumeric() || matches!(bytes[index], b'-' | b':' | b'_'))
        {
            index += 1;
        }
        let tag = &line[name_start..index];
        if tag.is_empty() {
            pending.push_str(&line[start..index]);
            continue;
        }
        output.push(token(
            Some("foreground"),
            format!("{pending}{}", &line[start..name_start]),
        ));
        pending.clear();
        output.push(token(Some("string-expression"), tag));
        while index < bytes.len() && bytes[index] != b'>' {
            if bytes[index].is_ascii_whitespace() {
                pending.push(char::from(bytes[index]));
                index += 1;
                continue;
            }
            if bytes[index] == b'=' {
                output.push(token(Some("keyword"), format!("{pending}=")));
                pending.clear();
                index += 1;
                continue;
            }
            if matches!(bytes[index], b'"' | b'\'') {
                let quote = bytes[index];
                let value_start = index;
                index += 1;
                while index < bytes.len() && bytes[index] != quote {
                    index += 1;
                }
                if index < bytes.len() {
                    index += 1;
                }
                output.push(token(
                    Some("string-expression"),
                    format!("{pending}{}", &line[value_start..index]),
                ));
                pending.clear();
                continue;
            }
            let attr_start = index;
            while index < bytes.len()
                && !bytes[index].is_ascii_whitespace()
                && !matches!(bytes[index], b'=' | b'>' | b'"' | b'\'')
            {
                index += 1;
            }
            output.push(token(
                Some("function"),
                format!("{pending}{}", &line[attr_start..index]),
            ));
            pending.clear();
        }
        if index < bytes.len() && bytes[index] == b'>' {
            pending.push('>');
            index += 1;
        }
    }
    if !pending.is_empty() {
        output.push(token(Some("foreground"), pending));
    }
    output
}
