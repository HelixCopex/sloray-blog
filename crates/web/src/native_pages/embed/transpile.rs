//! Transpile-only TypeScript for sandboxed standalone-page embeds.
//!
//! Author code never runs here: the generated JavaScript is a string inside the
//! iframe document, and the browser executes it in the opaque-origin sandbox
//! defined by the CSP nonce (ADR-0066, ADR-0076). The output contract mirrors
//! TypeScript's `transpileModule` with `target: ES2022`, `module: ESNext`:
//! syntax errors become one deterministic diagnostic and successful output has
//! all type-only syntax removed.

use std::{collections::HashMap, path::Path, sync::Arc, time::Duration};

use anyhow::Context;
use oxc_allocator::Allocator;
use oxc_codegen::IndentChar;
use oxc_codegen::{Codegen, CodegenOptions};
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::SourceType;
use oxc_transformer::{ESTarget, TransformOptions, Transformer};
use tokio::{sync::Mutex, task, time::timeout};

const FILE_NAME: &str = "page-block.ts";
const MAX_CACHE_BYTES: usize = 4 * 1024 * 1024;
const MAX_CACHE_ENTRIES: usize = 64;
const COMPILE_TIMEOUT: Duration = Duration::from_secs(5);

struct Entry {
    result: Result<String, String>,
    bytes: usize,
}

#[derive(Default)]
struct Cache {
    entries: HashMap<String, Entry>,
    order: std::collections::VecDeque<String>,
    bytes: usize,
}

impl Cache {
    fn get(&self, source: &str) -> Option<Result<String, String>> {
        self.entries.get(source).map(|entry| entry.result.clone())
    }

    fn insert(&mut self, source: &str, result: Result<String, String>, bytes: usize) {
        if bytes > MAX_CACHE_BYTES {
            return;
        }
        if let Some(previous) = self.entries.remove(source) {
            self.bytes -= previous.bytes;
            self.order.retain(|key| key != source);
        }
        while !self.order.is_empty()
            && (self.entries.len() >= MAX_CACHE_ENTRIES || self.bytes + bytes > MAX_CACHE_BYTES)
        {
            if let Some(oldest) = self.order.pop_front()
                && let Some(entry) = self.entries.remove(&oldest)
            {
                self.bytes -= entry.bytes;
            }
        }
        self.order.push_back(source.to_owned());
        self.bytes += bytes;
        self.entries
            .insert(source.to_owned(), Entry { result, bytes });
    }
}

/// One process-wide cache shared by every preview and embed request.
#[derive(Clone, Default)]
pub(super) struct Transpiler {
    cache: Arc<Mutex<Cache>>,
}

impl Transpiler {
    /// Transpile and cache one source. Cache keys are the exact source text, so
    /// editing a published embed takes effect on the next preview.
    pub(super) async fn transpile(self, source: String) -> anyhow::Result<Result<String, String>> {
        if let Some(hit) = self.cache.lock().await.get(&source) {
            return Ok(hit);
        }
        // A timed-out or disconnected caller must not let the blocking task
        // escape the concurrency budget: the owned permit is moved into the
        // closure and released only when the computation actually finishes.
        let permit = super::WORK_PERMITS
            .clone()
            .acquire_owned()
            .await
            .context("TypeScript 转译队列已关闭")?;
        let cache = Arc::clone(&self.cache);
        let result = timeout(
            COMPILE_TIMEOUT,
            task::spawn_blocking(move || {
                let _permit = permit;
                let result = transpile(&source);
                // Two UTF-16 code units per JS string character, matching the
                // previous worker's byte accounting.
                let bytes = match &result {
                    Ok(output) => {
                        2 * (source.encode_utf16().count() + output.encode_utf16().count())
                    }
                    Err(message) => {
                        2 * (source.encode_utf16().count() + message.encode_utf16().count())
                    }
                };
                let mut cache = cache.blocking_lock();
                cache.insert(&source, result.clone(), bytes);
                result
            }),
        )
        .await
        .context("TypeScript 转译超时")?
        .map_err(|error| anyhow::anyhow!("TypeScript 转译任务失败: {error}"))?;
        Ok(result)
    }
}

/// The equivalent of `ts.transpileModule(..., { reportDiagnostics: true })`.
/// Returns `Err` for the first syntax diagnostic; type errors are not reported
/// because the previous worker was transpile-only (`isolatedModules`).
pub(super) fn transpile(source: &str) -> Result<String, String> {
    let path = Path::new(FILE_NAME);
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).unwrap_or_else(|_| SourceType::ts());
    let parsed = Parser::new(&allocator, source, source_type).parse();
    if let Some(error) = parsed.diagnostics.first() {
        return Err(diagnostic(
            source,
            error.message.as_ref(),
            error
                .labels
                .iter()
                .find(|label| label.primary())
                .or_else(|| error.labels.first())
                .map(|label| label.offset()),
        ));
    }
    let mut program = parsed.program;
    let semantic = SemanticBuilder::new()
        .with_excess_capacity(2.0)
        .with_enum_eval(true)
        .build(&program);
    let options = TransformOptions::from(ESTarget::ES2022);
    let transformed = Transformer::new(&allocator, path, &options)
        .build_with_scoping(semantic.semantic.into_scoping(), &mut program);
    if let Some(error) = transformed.diagnostics.first() {
        return Err(diagnostic(
            source,
            error.message.as_ref(),
            error
                .labels
                .iter()
                .find(|label| label.primary())
                .or_else(|| error.labels.first())
                .map(|label| label.offset()),
        ));
    }
    Ok(Codegen::new()
        .with_options(CodegenOptions {
            indent_char: IndentChar::Space,
            indent_width: 4,
            single_quote: prefer_single_quote(source),
            ..CodegenOptions::default()
        })
        .build(&program)
        .code)
}

/// TypeScript's emitter keeps each literal's original quote character, while
/// oxc codegen has a single global quote style. Use the style of the first
/// string literal in the source; uniform files then match byte-for-byte, and a
/// mixed-quote file only differs in quote characters (never semantics).
fn prefer_single_quote(source: &str) -> bool {
    let mut chars = source.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        match ch {
            '/' if chars.peek().is_some_and(|(_, next)| *next == '/') => {
                for (_, next) in chars.by_ref() {
                    if next == '\n' {
                        break;
                    }
                }
            }
            '/' if chars.peek().is_some_and(|(_, next)| *next == '*') => {
                chars.next();
                let mut previous = '\0';
                for (_, next) in chars.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    previous = next;
                }
            }
            '`' => {
                let mut escaped = false;
                for (_, next) in chars.by_ref() {
                    if escaped {
                        escaped = false;
                    } else if next == '\\' {
                        escaped = true;
                    } else if next == '`' {
                        break;
                    }
                }
            }
            '\'' => return true,
            '"' => return false,
            _ => {
                let _ = index;
            }
        }
    }
    false
}

/// The site has always shown a localized one-line diagnostic. Keep that shape,
/// including the 1-based line and UTF-16 column TypeScript reports.
fn diagnostic(source: &str, message: &str, offset: Option<u32>) -> String {
    let message = typescript_message(source, message, offset);
    match offset.and_then(|offset| line_column(source, offset)) {
        Some((line, column)) => {
            format!("TypeScript 语法错误（第 {line} 行，第 {column} 列）：{message}")
        }
        None => format!("TypeScript 语法错误：{message}"),
    }
}

fn typescript_message(source: &str, message: &str, offset: Option<u32>) -> String {
    if let Some(expected) = expected_token(message) {
        return format!("'{expected}' expected.");
    }
    match message {
        "Unexpected token" => {
            let token = offset
                .map(|offset| token_at(source, offset as usize))
                .unwrap_or("");
            match token {
                "=" if previous_char(source, offset.unwrap_or(0) as usize) == Some(':') => {
                    "Type expected.".into()
                }
                ";" | ")" | "]" | "}" | "," => "Expression expected.".into(),
                _ if previous_word(source, offset.unwrap_or(0) as usize)
                    .is_some_and(|word| matches!(word, "const" | "let" | "var")) =>
                {
                    "Variable declaration expected.".into()
                }
                _ => "Expression expected.".into(),
            }
        }
        "Expected function name" => "Identifier expected.".into(),
        "Unterminated string" => {
            if offset.is_some_and(|offset| {
                source
                    .get(..offset as usize)
                    .is_some_and(|before| before.contains('`'))
            }) {
                "Unterminated template literal.".into()
            } else {
                "Unterminated string literal.".into()
            }
        }
        other if other.ends_with('.') => other.into(),
        other => format!("{other}."),
    }
}

fn expected_token(message: &str) -> Option<&str> {
    let rest = message.strip_prefix("Expected `")?;
    rest.split('`').next().filter(|token| !token.is_empty())
}

fn token_at(source: &str, offset: usize) -> &str {
    let mut start = offset.min(source.len());
    while start > 0 && !source.is_char_boundary(start) {
        start -= 1;
    }
    let rest = &source[start..];
    let start = rest
        .find(|ch: char| !ch.is_whitespace())
        .unwrap_or(rest.len());
    let rest = &rest[start..];
    let end = rest
        .find(|ch: char| ch.is_whitespace() || "=;,()[]{}".contains(ch))
        .filter(|end| *end > 0)
        .unwrap_or_else(|| {
            if rest.starts_with(|ch: char| ch.is_ascii_punctuation()) {
                1
            } else {
                rest.len()
            }
        });
    &rest[..end]
}

fn previous_char(source: &str, offset: usize) -> Option<char> {
    source
        .get(..offset.min(source.len()))
        .and_then(|before| before.chars().rev().find(|ch| !ch.is_whitespace()))
}

fn previous_word(source: &str, offset: usize) -> Option<&str> {
    let before = source.get(..offset.min(source.len()))?;
    let trimmed = before.trim_end();
    let start = trimmed
        .rfind(|ch: char| !ch.is_alphanumeric() && ch != '_')
        .map_or(0, |index| index + 1);
    Some(&trimmed[start..]).filter(|word| !word.is_empty())
}

fn line_column(source: &str, offset: u32) -> Option<(usize, usize)> {
    let mut offset = (offset as usize).min(source.len());
    while !source.is_char_boundary(offset) {
        offset -= 1;
    }
    let before = &source[..offset];
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |index| index + 1);
    Some((line, before[line_start..].encode_utf16().count() + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_types_and_annotations() {
        let output = transpile("const value: number = 1;\nconsole.log(value);").unwrap();
        assert_eq!(output, "const value = 1;\nconsole.log(value);\n");
    }

    #[test]
    fn keeps_the_source_quote_style() {
        let single = transpile("const el = document.querySelector('output');").unwrap();
        assert_eq!(single, "const el = document.querySelector('output');\n");
        let double = transpile(r#"const el = document.querySelector("output");"#).unwrap();
        assert_eq!(double, "const el = document.querySelector(\"output\");\n");
        // Quotes in comments and template literals do not decide the style.
        let commented =
            transpile("// don't switch\nconst el = document.querySelector(\"out\");").unwrap();
        assert_eq!(
            commented,
            "// don't switch\nconst el = document.querySelector(\"out\");\n"
        );
    }

    #[test]
    fn reports_a_localized_syntax_diagnostic() {
        let error = transpile("const value: = ;").unwrap_err();
        assert_eq!(
            error,
            "TypeScript 语法错误（第 1 行，第 14 列）：Type expected."
        );
    }

    #[test]
    fn counts_utf16_columns() {
        let error = transpile("const 值: = 1").unwrap_err();
        assert!(error.contains("第 1 行，第 10 列"), "{error}");
    }

    #[tokio::test]
    async fn caches_identical_sources() {
        let cache = Transpiler::default();
        let first = cache
            .clone()
            .transpile("const a: number = 1;".into())
            .await
            .unwrap();
        let second = cache
            .transpile("const a: number = 1;".into())
            .await
            .unwrap();
        assert_eq!(first, second);
    }
}
