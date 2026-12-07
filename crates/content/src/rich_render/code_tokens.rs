//! A dependency-free, Shiki-compatible *visual* tokenizer.
//!
//! Shiki tokenizes with the original TextMate grammars and serializes exact
//! scope boundaries. This module keeps the same CSS-variable names, line spans
//! and wrapper attributes, but token boundaries are heuristic for the common
//! languages. `/tmp` golden diffs compare the DOM: text and line structure must
//! match; token-boundary differences are reported rather than hidden.

#[derive(Clone, Debug)]
pub struct Token {
    pub class: Option<&'static str>,
    pub text: String,
    /// Token text already contains trusted markup (diff line markers).
    pub raw: bool,
}

pub(super) fn token(class: Option<&'static str>, text: impl Into<String>) -> Token {
    Token {
        class,
        text: text.into(),
        raw: false,
    }
}

pub(super) fn raw_token(class: &'static str, text: impl Into<String>) -> Token {
    Token {
        class: Some(class),
        text: text.into(),
        raw: true,
    }
}

pub fn lines(code: &str) -> Vec<&str> {
    let lines: Vec<&str> = code.split('\n').collect();
    if lines.last() == Some(&"") {
        lines[..lines.len() - 1].to_vec()
    } else {
        lines
    }
}

pub fn tokenize(lang: &str, code: &str) -> Vec<Vec<Token>> {
    lines(code)
        .into_iter()
        .map(|line| line_tokens(lang, line.strip_suffix('\r').unwrap_or(line)))
        .collect()
}

fn line_tokens(lang: &str, line: &str) -> Vec<Token> {
    match lang {
        "plaintext" | "text" => vec![token(None, line)],
        "json" => super::code_markup::json(line),
        "diff" | "patch" => super::code_markup::diff(line),
        "html" | "xml" => super::code_markup::markup(line),
        _ => generic(lang, line),
    }
}

#[derive(Clone, Copy)]
struct Profile {
    keywords: &'static [&'static str],
    line_comment: &'static [&'static str],
    block_comment: bool,
    string_var: &'static str,
    colon_keyword: bool,
}

fn profile(lang: &str) -> Profile {
    const RUST: &[&str] = &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
        "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
        "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
        "true", "type", "unsafe", "use", "where", "while",
    ];
    const JS: &[&str] = &[
        "async",
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "debugger",
        "default",
        "delete",
        "do",
        "else",
        "export",
        "extends",
        "false",
        "finally",
        "for",
        "from",
        "function",
        "if",
        "import",
        "in",
        "instanceof",
        "let",
        "new",
        "null",
        "of",
        "return",
        "static",
        "super",
        "switch",
        "this",
        "throw",
        "true",
        "try",
        "typeof",
        "var",
        "void",
        "while",
        "with",
        "yield",
    ];
    const C: &[&str] = &[
        "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else",
        "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "register",
        "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef", "union",
        "unsigned", "void", "volatile", "while",
    ];
    const GO: &[&str] = &[
        "break",
        "case",
        "chan",
        "const",
        "continue",
        "default",
        "defer",
        "else",
        "fallthrough",
        "for",
        "func",
        "go",
        "goto",
        "if",
        "import",
        "interface",
        "map",
        "package",
        "range",
        "return",
        "select",
        "struct",
        "switch",
        "type",
        "var",
    ];
    const PY: &[&str] = &[
        "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
        "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import",
        "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True",
        "try", "while", "with", "yield",
    ];
    const SH: &[&str] = &[
        "case", "do", "done", "elif", "else", "esac", "fi", "for", "function", "if", "in",
        "select", "then", "until", "while", "echo", "cd", "export", "local", "read", "set",
        "shift", "source", "exit", "return",
    ];
    const SQL: &[&str] = &[
        "ALTER", "AND", "AS", "ASC", "BEGIN", "BETWEEN", "BY", "CASE", "CREATE", "DELETE", "DESC",
        "DISTINCT", "DROP", "ELSE", "END", "FROM", "GROUP", "HAVING", "IN", "INSERT", "INTO", "IS",
        "JOIN", "LEFT", "LIMIT", "NOT", "NULL", "OFFSET", "ON", "OR", "ORDER", "RIGHT", "SELECT",
        "SET", "TABLE", "THEN", "UNION", "UPDATE", "VALUES", "WHEN", "WHERE",
    ];
    const YAML: &[&str] = &["true", "false", "null", "yes", "no", "on", "off"];
    let (keywords, line_comment, block_comment, string_var, colon_keyword) = match lang {
        "rust" => (RUST, &["//"][..], true, "string-expression", true),
        "javascript" | "typescript" => (JS, &["//"][..], true, "string-expression", false),
        "c" | "cpp" | "java" | "csharp" => (C, &["//"][..], true, "string-expression", false),
        "go" => (GO, &["//"][..], true, "string-expression", false),
        "python" => (PY, &["#"][..], false, "string-expression", false),
        "bash" | "shell" => (SH, &["#"][..], false, "string", false),
        "sql" => (SQL, &["--"][..], true, "string-expression", false),
        "yaml" | "toml" => (YAML, &["#"][..], false, "string-expression", true),
        "css" | "scss" => (&[][..], &["//"][..], true, "string-expression", true),
        _ => (&[][..], &["//", "#"][..], true, "string-expression", false),
    };
    Profile {
        keywords,
        line_comment,
        block_comment,
        string_var,
        colon_keyword,
    }
}

fn generic(lang: &str, line: &str) -> Vec<Token> {
    let profile = profile(lang);
    let bytes = line.as_bytes();
    let mut output: Vec<Token> = Vec::new();
    let mut index = 0;
    let mut pending = String::new();
    let mut previous_keyword = false;
    while index < bytes.len() {
        let character = line[index..].chars().next().unwrap();
        if character.is_whitespace() {
            if let Some(last) = output.last_mut()
                && last.class == Some("foreground")
                && last.text.trim_end().ends_with(['{', ';'])
            {
                // An opening brace or statement terminator owns the following
                // horizontal space in the Shiki grammars for these blocks.
                last.text.push(character);
            } else {
                pending.push(character);
            }
            index += character.len_utf8();
            continue;
        }
        if let Some(prefix) = profile
            .line_comment
            .iter()
            .find(|prefix| line[index..].starts_with(**prefix))
        {
            output.push(token(
                Some("comment"),
                format!("{pending}{}", &line[index..]),
            ));
            pending.clear();
            let _ = prefix;
            index = bytes.len();
            continue;
        }
        if profile.block_comment && line[index..].starts_with("/*") {
            let close = line[index + 2..]
                .find("*/")
                .map_or(bytes.len(), |offset| index + 2 + offset + 2);
            output.push(token(
                Some("comment"),
                format!("{pending}{}", &line[index..close]),
            ));
            pending.clear();
            index = close;
            continue;
        }
        if matches!(character, '"' | '\'' | '`') {
            let quote = character;
            let start = index;
            index += 1;
            while index < bytes.len() {
                let next = line[index..].chars().next().unwrap();
                if next == '\\' {
                    index += next.len_utf8();
                    if index < bytes.len() {
                        index += line[index..].chars().next().unwrap().len_utf8();
                    }
                    continue;
                }
                index += next.len_utf8();
                if next == quote {
                    break;
                }
            }
            output.push(token(
                Some(profile.string_var),
                format!("{pending}{}", &line[start..index]),
            ));
            pending.clear();
            previous_keyword = false;
            continue;
        }
        if character.is_ascii_digit() {
            let start = index;
            while index < bytes.len() {
                let next = line[index..].chars().next().unwrap();
                if next.is_ascii_alphanumeric() || matches!(next, '.' | '_' | 'x' | 'X') {
                    index += next.len_utf8();
                } else {
                    break;
                }
            }
            output.push(token(
                Some("constant"),
                format!("{pending}{}", &line[start..index]),
            ));
            pending.clear();
            previous_keyword = false;
            continue;
        }
        if character.is_alphabetic() || character == '_' || character == '$' {
            let start = index;
            if character == '$' {
                index += 1;
            }
            while index < bytes.len() {
                let next = line[index..].chars().next().unwrap();
                if next.is_alphanumeric() || matches!(next, '_' | '-' | '$') {
                    index += next.len_utf8();
                } else {
                    break;
                }
            }
            let word = &line[start..index];
            let is_keyword = profile
                .keywords
                .contains(&word.to_ascii_uppercase().as_str())
                || profile.keywords.contains(&word);
            let mut look = index;
            while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                look += 1;
            }
            let next_char = line[look..].chars().next();
            let rust_macro = lang == "rust"
                && bytes.get(index) == Some(&b'!')
                && bytes.get(index + 1) != Some(&b'=');
            let class = if is_keyword {
                previous_keyword = matches!(
                    word,
                    "fn" | "def"
                        | "function"
                        | "class"
                        | "struct"
                        | "enum"
                        | "trait"
                        | "type"
                        | "interface"
                );
                Some("keyword")
            } else if previous_keyword
                || next_char == Some('(')
                || rust_macro
                || (lang == "rust" && is_rust_primitive(word))
            {
                previous_keyword = false;
                Some("function")
            } else if word.chars().next().is_some_and(char::is_uppercase) {
                Some("function")
            } else {
                previous_keyword = false;
                Some("foreground")
            };
            if rust_macro && !is_keyword {
                index += 1;
            }
            output.push(token(class, format!("{pending}{}", &line[start..index])));
            pending.clear();
            continue;
        }
        let start = index;
        index += character.len_utf8();
        let class = match character {
            '=' | '+' | '*' | '<' | '>' | '!' | '&' | '|' => Some("keyword"),
            ':' if profile.colon_keyword => Some("keyword"),
            _ => Some("foreground"),
        };
        output.push(token(class, format!("{pending}{character}")));
        pending.clear();
        let _ = start;
    }
    if !pending.is_empty() {
        output.push(token(None, pending));
    }
    output
}

fn is_rust_primitive(word: &str) -> bool {
    matches!(
        word,
        "u8" | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "f32"
            | "f64"
            | "bool"
            | "char"
            | "str"
            | "String"
            | "Option"
            | "Result"
            | "Vec"
            | "Box"
            | "Self"
    )
}
