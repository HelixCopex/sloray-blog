//! Pure tests for the revision-history rows/seed port.

use super::*;
use chrono::TimeZone;
use uuid::Uuid;

fn rev(n: u128, title: &str, body: &str) -> Revision {
    Revision {
        id: Uuid::from_u128(n),
        post_id: Uuid::nil(),
        title: title.to_owned(),
        body_md: body.to_owned(),
        editor_id: None,
        created_at: Utc.with_ymd_and_hms(2024, 1, 2, 20, 4, 5).unwrap(),
    }
}

fn page(items: Vec<Revision>) -> RevisionPage {
    RevisionPage {
        items,
        next_cursor: None,
    }
}

fn kinds(diff: &LineDiff) -> Vec<DiffKind> {
    diff.rows.iter().map(|row| row.kind).collect()
}

#[test]
fn line_diff_matches_ts_examples() {
    let a = line_diff("a\nb\nc\n", "a\nB\nc\n");
    assert_eq!(
        kinds(&a),
        vec![
            DiffKind::Skip,
            DiffKind::Remove,
            DiffKind::Add,
            DiffKind::Skip
        ]
    );
    assert_eq!((a.added, a.removed, a.too_large), (1, 1, false));
    assert_eq!(
        (a.rows[1].text.as_str(), a.rows[1].old_line),
        ("b", Some(2))
    );
    assert_eq!(
        (a.rows[2].text.as_str(), a.rows[2].new_line),
        ("B", Some(2))
    );
    assert_eq!(a.rows[1].ending, None);

    let b = line_diff("a\r\n", "a\r\nb");
    assert_eq!(kinds(&b), vec![DiffKind::Skip, DiffKind::Add]);
    assert_eq!(
        (b.rows[1].text.as_str(), b.rows[1].new_line),
        ("b", Some(2))
    );
    assert_eq!(b.rows[1].ending, Some("无行尾换行"));

    let c = line_diff("a\n", "a\nb\r\n");
    assert_eq!(c.rows[1].ending, Some("CRLF"));
    assert_eq!(c.rows[1].text, "b");

    let f = line_diff("", "x\n");
    assert_eq!(kinds(&f), vec![DiffKind::Add]);
    assert_eq!((f.rows[0].new_line, f.added), (Some(1), 1));
    assert_eq!(f.rows[0].ending, None);

    assert!(line_diff("same", "same").rows.is_empty());
}

#[test]
fn line_diff_stays_bounded() {
    let mut before = String::new();
    let mut after = String::new();
    for index in 0..1500 {
        before.push_str(&format!("x{index}\n"));
        after.push_str(&format!("y{index}\n"));
    }
    let diff = line_diff(&before, &after);
    assert!(diff.too_large);
    assert!(diff.rows.is_empty());
    assert_eq!((diff.added, diff.removed), (0, 0));
}

#[test]
fn local_time_matches_intl_zh_cn() {
    assert_eq!(
        local_time(Utc.with_ymd_and_hms(2024, 1, 2, 20, 4, 5).unwrap()),
        "2024/1/3 04:04:05"
    );
    assert_eq!(
        local_time(Utc.with_ymd_and_hms(2024, 12, 31, 16, 0, 0).unwrap()),
        "2025/1/1 00:00:00"
    );
    assert_eq!(
        iso(Utc.with_ymd_and_hms(2024, 1, 2, 20, 4, 5).unwrap()),
        "2024-01-02T20:04:05Z"
    );
}

#[test]
fn revision_view_matches_ts_semantics() {
    let latest = rev(4, "Title", "a\nb\n");
    let older = rev(3, "OlderTitle", "a\nB\n");

    let only = revision_view(&latest, None);
    assert_eq!(
        (only.summary.as_str(), only.message.as_str()),
        ("无对比版本", "无更早版本可比较")
    );
    assert!(only.body.is_none());
    assert!(!only.title_changed);
    assert_eq!(only.time, "2024/1/3 04:04:05");

    let same = revision_view(&latest, Some(&latest));
    assert_eq!(same.summary, "正文新增 0 行，删除 0 行");
    assert_eq!(same.message, "标题与正文无变化");
    assert!(!same.title_changed);

    let changed = revision_view(&latest, Some(&older));
    assert!(changed.title_changed);
    assert_eq!(changed.older_title.as_deref(), Some("OlderTitle"));
    assert_eq!(changed.message, "");
    assert_eq!(changed.summary, "正文新增 1 行，删除 1 行");
    assert!(changed.counts().is_some());
}

#[test]
fn revision_view_reports_too_large() {
    let mut older = String::new();
    let mut latest = String::new();
    for index in 0..1500 {
        older.push_str(&format!("x{index}\n"));
        latest.push_str(&format!("y{index}\n"));
    }
    let view = revision_view(&rev(2, "T", &latest), Some(&rev(1, "T", &older)));
    assert_eq!(view.summary, "差异过大");
    assert!(view.counts().is_none());
    assert!(view.body.as_ref().is_some_and(|body| body.too_large));
}

#[test]
fn rows_match_astro_initial_list() {
    let html = rows(&[rev(2, "New", "a\nb\n"), rev(1, "Old", "a\nc\n")]);
    assert!(html.contains(
        r#"<tbody data-revision-id="00000000-0000-0000-0000-000000000002" data-expanded="true">"#
    ));
    assert!(html.contains(
        r#"<tbody data-revision-id="00000000-0000-0000-0000-000000000001" data-expanded="false">"#
    ));
    assert!(html.contains(r#"<time datetime="2024-01-02T20:04:05Z">2024/1/3 04:04:05</time>"#));
    // Only the newest entry carries the badge.
    assert_eq!(
        html.matches(r#"<span class="revision-badge">最新版本</span>"#)
            .count(),
        1
    );
    assert!(html.contains(
        r#"<button type="button" class="text revision-toggle" data-revision-toggle aria-expanded="true" aria-controls="revision-detail-00000000-0000-0000-0000-000000000002" aria-label="查看差异（2024/1/3 04:04:05），正文新增 1 行，删除 1 行">"#
    ));
    assert!(html.contains(
        r#"<span class="revision-added">+1</span><span class="revision-removed">−1</span>"#
    ));
    assert!(html.contains(r#"aria-label="重置正文到此版本（2024/1/3 04:04:05）""#));
    assert!(html.contains(
        r#"<tr class="revision-detail" id="revision-detail-00000000-0000-0000-0000-000000000002">"#
    ));
    // Second entry compares against nothing: "无对比版本" / "无更早版本可比较".
    assert!(html.contains(r#"<p class="hint">无更早版本可比较</p>"#));
    assert!(html.contains(r#"<button type="button" class="text revision-toggle" data-revision-toggle aria-expanded="false" aria-controls="revision-detail-00000000-0000-0000-0000-000000000001" aria-label="查看差异（2024/1/3 04:04:05），无对比版本">无对比版本"#));
    // Initial SSR rows never set `inert` (only the client does, after refresh).
    assert!(!html.contains("inert"));
}

#[test]
fn rows_render_title_and_body_diffs_with_escaping() {
    let html = rows(&[rev(2, "N<ew>", "a\n<b>\n"), rev(1, "O<ld>", "a\nc\n")]);
    assert!(html.contains(r#"<section class="revision-title-diff" aria-label="标题差异"><h3>标题</h3><p class="diff-remove">− 删除：O&lt;ld&gt;</p><p class="diff-add">+ 新增：N&lt;ew&gt;</p></section>"#));
    // A changed title plus a body diff keeps the unchanged leading line hidden.
    assert!(
        html.contains(
            r#"<div role="listitem" class="diff-row diff-skip">… 未变化的行已省略</div>"#
        )
    );
    assert!(html.contains(r#"<span class="diff-text">&lt;b&gt;</span>"#));

    let body = rows(&[rev(2, "T", "a\nb\n"), rev(1, "T", "a\nB\n")]);
    assert!(body.contains(r#"<div role="listitem" class="diff-row diff-remove" aria-label="删除，原行号 2"><span class="diff-line" aria-hidden="true">2</span>−<span class="diff-text">B</span></div>"#));
    assert!(body.contains(r#"<div role="listitem" class="diff-row diff-add" aria-label="新增，新行号 2"><span class="diff-line" aria-hidden="true">2</span>+<span class="diff-text">b</span></div>"#));
    assert!(body.contains(r#"<h3>正文 <span class="hint">新增 1 行，删除 1 行</span></h3>"#));
}

#[test]
fn seed_matches_json_stringify_contract() {
    let items = vec![rev(1, "A", "body<1>"), rev(2, "B", "body<2>")];
    // Reusable initial body nulls the matching revision and `<` is escaped.
    assert_eq!(
        seed(&items, Some("body<1>")),
        r#"{"00000000-0000-0000-0000-000000000001":null,"00000000-0000-0000-0000-000000000002":"body\u003c2>"}"#
    );
    // A textarea-hostile initial body is not reusable: every revision is seeded.
    assert_eq!(
        seed(&items, Some("\nbody<1>")),
        r#"{"00000000-0000-0000-0000-000000000001":"body\u003c1>","00000000-0000-0000-0000-000000000002":"body\u003c2>"}"#
    );
    // Control characters match JSON.stringify.
    assert_eq!(
        escape_json("a\"b\\c\n\t\r\u{0}"),
        "a\\\"b\\\\c\\n\\t\\r\\u0000"
    );
    assert!(!seed(&items, None).contains('<'));
}

#[test]
fn history_computes_hidden_attributes_and_caps_rows() {
    let filled = page((0..6).map(|n| rev(n, "T", "x\n")).collect());
    let slots = history(Some(&filled), None, false);
    assert_eq!(slots.failed_hidden, " hidden");
    assert_eq!(slots.table_hidden, "");
    assert_eq!(slots.empty_hidden, " hidden");
    assert_eq!(slots.rows.matches("<tbody").count(), 5);

    let empty = history(None, None, false);
    assert_eq!(
        (empty.failed_hidden, empty.table_hidden, empty.empty_hidden),
        (" hidden", " hidden", "")
    );
    assert!(empty.rows.is_empty());
    assert_eq!(empty.seed, "{}");

    let failed = history(None, None, true);
    assert_eq!(
        (
            failed.failed_hidden,
            failed.table_hidden,
            failed.empty_hidden
        ),
        ("", " hidden", " hidden")
    );

    let failed_with_rows = history(Some(&page(vec![rev(1, "T", "x\n")])), None, true);
    assert_eq!(
        (
            failed_with_rows.failed_hidden,
            failed_with_rows.table_hidden,
            failed_with_rows.empty_hidden
        ),
        ("", "", " hidden")
    );
}
