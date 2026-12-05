//! Native revision-history rows and seed for the article editor.
//!
//! This is a pure port of the server-rendered part of
//! `web/src/components/RevisionHistory.astro` plus `revision-view.ts` and
//! `revision-diff.ts`. Only the *dynamic* pieces are produced here; the static
//! wrapper and the real custom element stay in the build fixture
//! `partials/post-editor-revisions.html`, which consumes:
//!
//! * `<!--sl:slot:post-editor-revision-rows-->` — the `<tbody>` rows below.
//! * `__SLORAY_POST_EDITOR_REVISION_SEED__` — the JSON seed text below.
//! * ` __SLORAY_POST_EDITOR_REVISION_FAILED_HIDDEN_ATTR__` (used twice),
//!   ` __SLORAY_POST_EDITOR_REVISION_TABLE_HIDDEN_ATTR__`, and
//!   ` __SLORAY_POST_EDITOR_REVISION_EMPTY_HIDDEN_ATTR__` — ` hidden` or empty.
//!
//! Revision history exists only for article (post) editors, so there is no page
//! variant. No dependencies: the diff uses a bounded `u32` LCS table.

use std::fmt::Write;

use chrono::{DateTime, Datelike, Duration, SecondsFormat, Timelike, Utc};
use sloray_content::dto::{Revision, RevisionPage};

use crate::html::escape;

/// Dynamic pieces for the static `post-editor-revisions.html` fixture.
pub(super) struct RevisionSlots {
    pub rows: String,
    pub seed: String,
    /// ` hidden` unless the last read failed (drives error + retry buttons).
    pub failed_hidden: &'static str,
    /// ` hidden` when there are no revisions.
    pub table_hidden: &'static str,
    /// ` hidden` when failed or any revision exists.
    pub empty_hidden: &'static str,
}

/// Build every dynamic slot for the editor's revision-history fixture.
pub(super) fn history(
    page: Option<&RevisionPage>,
    initial_body: Option<&str>,
    failed: bool,
) -> RevisionSlots {
    let items = page.map(|page| page.items.as_slice()).unwrap_or(&[]);
    let items = &items[..items.len().min(5)];
    RevisionSlots {
        rows: rows(items),
        seed: seed(items, initial_body),
        failed_hidden: hidden(!failed),
        table_hidden: hidden(items.is_empty()),
        empty_hidden: hidden(failed || !items.is_empty()),
    }
}

/// Render ` hidden` or nothing, for optional attributes in the fixture.
pub(super) fn hidden(value: bool) -> &'static str {
    if value { " hidden" } else { "" }
}

/// The initial revision list: one `<tbody>` per revision, newest first.
pub(super) fn rows(items: &[Revision]) -> String {
    let mut out = String::new();
    for (index, revision) in items.iter().enumerate() {
        let view = revision_view(revision, items.get(index + 1));
        let id = revision.id;
        let detail_id = format!("revision-detail-{id}");
        let expanded = if index == 0 { "true" } else { "false" };
        let _ = write!(
            out,
            r#"<tbody data-revision-id="{id}" data-expanded="{expanded}"><tr class="revision-entry">"#
        );
        let _ = write!(
            out,
            r#"<th scope="row"><time datetime="{}">{}</time>"#,
            escape(&iso(revision.created_at)),
            escape(&view.time),
        );
        if index == 0 {
            out.push_str(r#"<span class="revision-badge">最新版本</span>"#);
        }
        out.push_str("</th><td>");
        let label = format!("查看差异（{}），{}", view.time, view.summary);
        let _ = write!(
            out,
            r#"<button type="button" class="text revision-toggle" data-revision-toggle aria-expanded="{expanded}" aria-controls="{}" aria-label="{}">"#,
            escape(&detail_id),
            escape(&label),
        );
        match view.counts() {
            Some(diff) => {
                let _ = write!(
                    out,
                    r#"<span class="revision-added">+{}</span><span class="revision-removed">−{}</span>"#,
                    diff.added, diff.removed,
                );
            }
            None => out.push_str(&escape(&view.summary)),
        }
        out.push_str(&icon("expand"));
        out.push_str("</button></td><td>");
        let restore = format!("重置正文到此版本（{}）", view.time);
        let _ = write!(
            out,
            r#"<button type="button" class="text revision-restore" data-revision-restore="{id}" aria-label="{}">{}重置正文</button>"#,
            escape(&restore),
            icon("refresh"),
        );
        out.push_str("</td></tr>");

        let _ = write!(
            out,
            r#"<tr class="revision-detail" id="{}"><td colspan="3"><div class="revision-detail-panel"><div class="revision-detail-clip"><div class="revision-detail-content">"#,
            escape(&detail_id),
        );
        if !view.message.is_empty() {
            let _ = write!(out, r#"<p class="hint">{}</p>"#, escape(&view.message));
        }
        if view.title_changed {
            let _ = write!(
                out,
                r#"<section class="revision-title-diff" aria-label="标题差异"><h3>标题</h3><p class="diff-remove">− 删除：{}</p><p class="diff-add">+ 新增：{}</p></section>"#,
                escape(view.older_title.as_deref().unwrap_or("")),
                escape(&revision.title),
            );
        }
        if let Some(body) = &view.body {
            if body.too_large {
                out.push_str(
                    r#"<p class="hint">正文较长或变化较大，暂不展示差异；仍可重置到此版本。</p>"#,
                );
            }
            if !body.rows.is_empty() {
                let _ = write!(
                    out,
                    r#"<section aria-label="正文差异"><h3>正文 <span class="hint">新增 {} 行，删除 {} 行</span></h3><div class="revision-diff" role="list" aria-label="正文变更行">"#,
                    body.added, body.removed,
                );
                diff_rows(&mut out, &body.rows);
                out.push_str("</div></section>");
            }
        }
        out.push_str("</div></div></div></td></tr></tbody>");
    }
    out
}

/// Ordered `{ id: body_md | null }` seed, with `<` escaped as `\u003c`.
///
/// A revision whose body round-trips exactly through the editor textarea seeds
/// `null`, so restoring it falls back to the textarea default value.
pub(super) fn seed(items: &[Revision], initial_body: Option<&str>) -> String {
    // A textarea normalizes CR and strips one leading newline.
    let reusable = initial_body.filter(|body| !body.contains('\r') && !body.starts_with('\n'));
    let mut out = String::from("{");
    for (index, revision) in items.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('"');
        out.push_str(&escape_json(&revision.id.to_string()));
        out.push_str("\":");
        if reusable == Some(revision.body_md.as_str()) {
            out.push_str("null");
        } else {
            out.push('"');
            out.push_str(&escape_json(&revision.body_md));
            out.push('"');
        }
    }
    out.push('}');
    out.replace('<', "\\u003c")
}

struct RevisionView {
    time: String,
    title_changed: bool,
    older_title: Option<String>,
    body: Option<LineDiff>,
    summary: String,
    message: String,
}

impl RevisionView {
    /// The diff when it is small enough to display; `None` for "too large" or
    /// "no older revision".
    fn counts(&self) -> Option<&LineDiff> {
        self.body.as_ref().filter(|body| !body.too_large)
    }
}

fn revision_view(revision: &Revision, older: Option<&Revision>) -> RevisionView {
    let body = older.map(|older| line_diff(&older.body_md, &revision.body_md));
    let summary = match body.as_ref().filter(|body| !body.too_large) {
        Some(diff) => format!("正文新增 {} 行，删除 {} 行", diff.added, diff.removed),
        None if older.is_some() => "差异过大".to_owned(),
        None => "无对比版本".to_owned(),
    };
    let message = match older {
        None => "无更早版本可比较".to_owned(),
        Some(older) if older.title == revision.title && older.body_md == revision.body_md => {
            "标题与正文无变化".to_owned()
        }
        Some(_) => String::new(),
    };
    RevisionView {
        time: local_time(revision.created_at),
        title_changed: older.is_some_and(|older| older.title != revision.title),
        older_title: older.map(|older| older.title.clone()),
        body,
        summary,
        message,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiffKind {
    Add,
    Remove,
    Skip,
}

impl DiffKind {
    fn class(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Remove => "remove",
            Self::Skip => "skip",
        }
    }
}

struct DiffRow {
    kind: DiffKind,
    text: String,
    old_line: Option<usize>,
    new_line: Option<usize>,
    ending: Option<&'static str>,
}

struct LineDiff {
    rows: Vec<DiffRow>,
    added: usize,
    removed: usize,
    too_large: bool,
}

/// Exact line comparison with bounded memory and output; unchanged lines stay
/// hidden. Mirrors `lineDiff` in `web/src/lib/revision-diff.ts`.
fn line_diff(before: &str, after: &str) -> LineDiff {
    let mut result = LineDiff {
        rows: Vec::new(),
        added: 0,
        removed: 0,
        too_large: false,
    };
    if before == after {
        return result;
    }
    let old = split_lines(before);
    let next = split_lines(after);
    let mut start = 0;
    while start < old.len() && start < next.len() && old[start] == next[start] {
        start += 1;
    }
    let mut end = 0;
    while end < old.len() - start
        && end < next.len() - start
        && old[old.len() - end - 1] == next[next.len() - end - 1]
    {
        end += 1;
    }
    let a = &old[start..old.len() - end];
    let b = &next[start..next.len() - end];
    if a.len() + b.len() > 2000 || (a.len() + 1) * (b.len() + 1) > 2_000_000 {
        result.too_large = true;
        return result;
    }
    let width = b.len() + 1;
    let mut table = vec![0_u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            table[i * width + j] = if a[i] == b[j] {
                1 + table[(i + 1) * width + j + 1]
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }
    let mut i = 0;
    let mut j = 0;
    if start > 0 {
        push_skip(&mut result.rows);
    }
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            push_skip(&mut result.rows);
            i += 1;
            j += 1;
            continue;
        }
        let remove =
            i < a.len() && (j == b.len() || table[(i + 1) * width + j] >= table[i * width + j + 1]);
        let source = if remove { a[i] } else { b[j] };
        result.rows.push(DiffRow {
            kind: if remove {
                DiffKind::Remove
            } else {
                DiffKind::Add
            },
            text: strip_ending(source),
            old_line: if remove { Some(start + i + 1) } else { None },
            new_line: if remove { None } else { Some(start + j + 1) },
            ending: if source.ends_with("\r\n") {
                Some("CRLF")
            } else if source.ends_with('\n') {
                None
            } else {
                Some("无行尾换行")
            },
        });
        if remove {
            i += 1;
            result.removed += 1;
        } else {
            j += 1;
            result.added += 1;
        }
    }
    if end > 0 {
        push_skip(&mut result.rows);
    }
    result
}

fn diff_rows(out: &mut String, rows: &[DiffRow]) {
    for row in rows {
        let class = row.kind.class();
        match row.kind {
            DiffKind::Skip => {
                let _ = write!(
                    out,
                    r#"<div role="listitem" class="diff-row diff-{class}">{}</div>"#,
                    escape(&row.text),
                );
            }
            DiffKind::Remove | DiffKind::Add => {
                let number = row.old_line.or(row.new_line).unwrap_or_default();
                let label = if row.kind == DiffKind::Remove {
                    format!("删除，原行号 {}", row.old_line.unwrap_or_default())
                } else {
                    format!("新增，新行号 {}", row.new_line.unwrap_or_default())
                };
                let sign = if row.kind == DiffKind::Remove {
                    "−"
                } else {
                    "+"
                };
                let _ = write!(
                    out,
                    r#"<div role="listitem" class="diff-row diff-{class}" aria-label="{}"><span class="diff-line" aria-hidden="true">{number}</span>{sign}<span class="diff-text">{}"#,
                    escape(&label),
                    escape(&row.text),
                );
                if let Some(ending) = row.ending {
                    let _ = write!(
                        out,
                        r#"<small class="diff-ending"> [{}]</small>"#,
                        escape(ending),
                    );
                }
                out.push_str("</span></div>");
            }
        }
    }
}

/// `text.match(/[^\n]*\n|[^\n]+$/g) ?? []`: each line keeps its `\n`, and a
/// final line without a newline is included once.
fn split_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (index, unit) in text.char_indices() {
        if unit == '\n' {
            lines.push(&text[start..=index]);
            start = index + 1;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

fn strip_ending(line: &str) -> String {
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(line)
        .to_owned()
}

fn push_skip(rows: &mut Vec<DiffRow>) {
    if rows.last().map(|row| row.kind) != Some(DiffKind::Skip) {
        rows.push(DiffRow {
            kind: DiffKind::Skip,
            text: "… 未变化的行已省略".to_owned(),
            old_line: None,
            new_line: None,
            ending: None,
        });
    }
}

/// Raw serialized timestamp for the `datetime` attribute, matching chrono's
/// serde output (and therefore what Astro writes today).
fn iso(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

/// Visible `toLocaleString('zh-CN', {timeZone:'Asia/Shanghai'})` text. The zone
/// has no DST, so a fixed +08:00 matches `Intl`; month and day are unpadded.
fn local_time(value: DateTime<Utc>) -> String {
    let Some(local) = value.checked_add_signed(Duration::hours(8)) else {
        return String::new();
    };
    format!(
        "{}/{}/{} {:02}:{:02}:{:02}",
        local.year(),
        local.month(),
        local.day(),
        local.hour(),
        local.minute(),
        local.second(),
    )
}

/// Global sprite icon, matching `Icon.astro`.
fn icon(name: &'static str) -> String {
    format!(
        r##"<svg class="icon" data-icon="{name}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{name}"></use></svg>"##
    )
}

/// JSON string escaping equivalent to `JSON.stringify` for a Rust `&str`.
fn escape_json(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{0c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests;
