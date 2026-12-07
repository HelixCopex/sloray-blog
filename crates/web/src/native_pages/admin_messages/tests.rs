use std::collections::BTreeMap;

use chrono::{TimeZone, Utc};
use sloray_content::guestbook::{GuestbookMessage, GuestbookReviewContext, GuestbookReviewPage};
use uuid::Uuid;

use super::{current_state, list_body, local_date_time, reason_label, tabs, unavailable_body};

fn message(
    id: u128,
    role: Option<&str>,
    verified: bool,
    website: Option<&str>,
    body: &str,
) -> GuestbookMessage {
    GuestbookMessage {
        id: Uuid::from_u128(id),
        site_role: role.map(str::to_owned),
        author_name: "访客A".into(),
        email_verified: verified,
        has_avatar: false,
        personal_website_url: website.map(str::to_owned),
        body: body.into(),
        status: "pending".into(),
        created_at: Utc.with_ymd_and_hms(2026, 12, 5, 11, 13, 44).unwrap(),
    }
}

fn page(
    items: Vec<GuestbookMessage>,
    next: Option<&str>,
    contexts: Vec<(u128, &str, i32)>,
) -> GuestbookReviewPage {
    let mut context = BTreeMap::new();
    for (id, reason, version) in contexts {
        context.insert(
            Uuid::from_u128(id).to_string(),
            GuestbookReviewContext {
                id: Uuid::from_u128(id),
                submission_reason: Some(reason.into()),
                policy_version: Some(version),
            },
        );
    }
    GuestbookReviewPage {
        items,
        next_cursor: next.map(str::to_owned),
        context,
    }
}

#[test]
fn status_falls_back_to_pending_and_matches_known_tabs() {
    assert_eq!(current_state(None).id, "pending");
    assert_eq!(current_state(Some("nope")).id, "pending");
    assert_eq!(current_state(Some("approved")).id, "approved");
    assert_eq!(current_state(Some("spam")).id, "spam");
}

#[test]
fn tabs_mark_only_the_current_status() {
    let current = current_state(Some("approved"));
    let html = tabs(current);
    assert_eq!(html.matches("aria-current=\"page\"").count(), 1);
    assert!(html.contains(r#"<a href="?status=approved" aria-current="page">已通过</a>"#));
    assert!(html.contains(r#"<a href="?status=pending">待审核</a>"#));
    assert!(html.contains(r#"<a href="?status=spam">垃圾留言</a>"#));
    assert!(html.starts_with(r#"<nav class="review-tabs" aria-label="留言状态">"#));
}

#[test]
fn list_contract_and_row_markup_match_messages_astro() {
    let item = message(
        10,
        Some("admin"),
        true,
        Some("https://visitor.example/notes"),
        "正文 <b>x</b> & y",
    );
    let pending = current_state(Some("pending"));
    let html = list_body(
        &page(vec![item], None, vec![(10, "term", 2)]),
        pending,
        None,
    );

    assert!(html.contains(
        r#"<ul class="review-list" data-moderation data-queue="pending" data-endpoint="/admin/messages" data-noun="留言">"#
    ));
    assert!(html.contains(
        r#"<li class="review-surface review-item" data-id="00000000-0000-0000-0000-00000000000a">"#
    ));
    // First character of the trimmed name, role badge and role label.
    assert!(
        html.contains(r#"<span class="comment-avatar"><span aria-hidden="true">访</span></span>"#)
    );
    assert!(html.contains(r#"<strong>访客A</strong>"#));
    assert!(html.contains(r#"<span class="email-proof site-proof" aria-hidden="true">"#));
    assert!(html.contains("<small>站长</small>"));
    // Timestamp: raw ISO datetime + zh-CN medium/short in Asia/Shanghai.
    assert!(html.contains(r#"<time datetime="2026-12-05T11:13:44Z">2026年12月5日 19:13</time>"#));
    // Website and body are escaped text, never markup.
    assert!(html.contains(
        r#"<p class="review-website"><span>个人网站</span> https://visitor.example/notes</p>"#
    ));
    assert!(html.contains(r#"<p class="comment-body">正文 &lt;b&gt;x&lt;/b&gt; &amp; y</p>"#));
    // Reason + policy version.
    assert!(html.contains(
        r#"<small class="review-reason">提交时命中留审词<span>（规则 v2）</span></small>"#
    ));
    // Pending shows approve + spam, not "移回待审核".
    assert!(html.contains(r#"data-status="approved""#));
    assert!(html.contains(r#"data-status="spam""#));
    assert!(!html.contains(r#"data-status="pending""#));
    // Non-empty list hides the placeholder.
    assert!(html.contains(r#"<div class="review-empty" data-review-empty hidden>"#));
    // No cursor -> no "返回第一页".
    assert!(!html.contains("返回第一页"));
}

#[test]
fn email_badge_and_approved_buttons() {
    let item = message(11, None, true, None, "hi");
    let approved = current_state(Some("approved"));
    let html = list_body(&page(vec![item], None, Vec::new()), approved, None);
    // Verified, no site role -> GitHub email badge with accessible label.
    assert!(html.contains(
        r#"<span class="email-proof" role="img" aria-label="GitHub 已验证邮箱" title="GitHub 已验证邮箱">"#
    ));
    assert!(!html.contains("site-proof"));
    // Approved shows pending + spam, not approve.
    assert!(html.contains(r#"data-status="pending""#));
    assert!(html.contains(r#"data-status="spam""#));
    assert!(!html.contains(r#"data-status="approved""#));
}

#[test]
fn spam_tab_shows_approve_and_pending() {
    let item = message(12, Some("author"), false, None, "x");
    let spam = current_state(Some("spam"));
    let html = list_body(&page(vec![item], None, Vec::new()), spam, None);
    assert!(html.contains("<small>作者</small>"));
    assert!(html.contains(r#"data-status="approved""#));
    assert!(html.contains(r#"data-status="pending""#));
    assert!(!html.contains(r#"data-status="spam""#));
}

#[test]
fn empty_state_and_pagination() {
    let pending = current_state(Some("pending"));
    let empty = list_body(&page(Vec::new(), None, Vec::new()), pending, None);
    assert!(empty.contains(r#"<div class="review-empty" data-review-empty>"#));
    assert!(empty.contains("<p>没有待审核的留言</p>"));

    let item = message(13, None, false, None, "x");
    let with_next = list_body(
        &page(vec![item], Some("abcd"), Vec::new()),
        pending,
        Some("prev"),
    );
    assert!(with_next.contains(
        r#"<a class="button-link outlined" data-review-next href="?status=pending&amp;cursor=abcd">下一页</a>"#
    ));
    assert!(
        with_next.contains(r#"<a class="button-link text" href="?status=pending">返回第一页</a>"#)
    );
    // A cursor present changes the empty label.
    let empty_with_cursor = list_body(&page(Vec::new(), None, Vec::new()), pending, Some("c"));
    assert!(empty_with_cursor.contains("<p>本页没有更多留言</p>"));
}

#[test]
fn website_and_body_escape_hostile_input() {
    let item = message(
        14,
        None,
        false,
        Some(r#"https://x/"><script>alert(1)</script>"#),
        "<script>bad</script>",
    );
    let html = list_body(
        &page(vec![item], None, Vec::new()),
        current_state(None),
        None,
    );
    assert!(!html.contains("<script>"));
    assert!(html.contains("&lt;script&gt;"));
    assert!(html.contains(r#"&quot;&gt;&lt;script&gt;"#));
}

#[test]
fn unavailable_body_shows_tabs_then_alert() {
    let body = unavailable_body(current_state(Some("spam")), None);
    assert!(body.starts_with(r#"<nav class="review-tabs""#));
    assert!(body.contains(r#"<a href="?status=spam" aria-current="page">垃圾留言</a>"#));
    assert!(body.ends_with(r#"<p role="alert">留言列表暂时不可用。</p>"#));
}

#[test]
fn timestamp_and_reason_helpers() {
    let value = Utc.with_ymd_and_hms(2026, 1, 2, 20, 4, 5).unwrap();
    // 20:04:05Z is 2026/01/03 04:04 in Asia/Shanghai.
    assert_eq!(local_date_time(value), "2026年1月3日 04:04");
    assert_eq!(reason_label("auto_approved"), "符合规则，自动放行");
    assert_eq!(reason_label("unknown_reason"), "已记录审核决定");
}

#[test]
fn only_the_spam_tab_offers_permanent_deletion() {
    for state in ["pending", "approved"] {
        let item = message(15, None, false, None, "x");
        let html = list_body(
            &page(vec![item], None, Vec::new()),
            current_state(Some(state)),
            None,
        );
        assert!(!html.contains("data-delete"), "{state} offered deletion");
    }
    let item = message(15, None, false, None, "x");
    let html = list_body(
        &page(vec![item], None, Vec::new()),
        current_state(Some("spam")),
        None,
    );
    assert!(html.contains(r#"data-delete>"#));
    assert!(html.contains("<use href=\"#mi-delete\"></use>"));
    assert!(html.contains("删除</button>"));
}
