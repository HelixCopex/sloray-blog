//! Tests for the home guestbook result-area fragment.

use chrono::{TimeZone, Utc};
use sloray_content::guestbook::{GuestbookMessage, GuestbookPage};
use uuid::Uuid;

use super::{GuestbookListState, render};

fn message(id: u128, name: &str) -> GuestbookMessage {
    GuestbookMessage {
        id: Uuid::from_u128(id),
        site_role: None,
        author_name: name.into(),
        email_verified: false,
        has_avatar: false,
        personal_website_url: None,
        body: "你好，路过留个脚印。".into(),
        status: "approved".into(),
        created_at: Utc
            .with_ymd_and_hms(2026, 12, 5, 11, 37, 0)
            .single()
            .expect("valid timestamp"),
    }
}

fn page(items: Vec<GuestbookMessage>) -> GuestbookPage {
    GuestbookPage {
        items,
        next_cursor: None,
    }
}

#[test]
fn loading_renders_skeleton_and_status() {
    let html = render(GuestbookListState::Loading);
    assert!(
        html.contains(r#"<div class="guestbook-skeleton" aria-hidden="true"><span></span></div>"#)
    );
    assert!(
        html.contains(r#"<span class="widget-loading-label" role="status">正在载入留言…</span>"#)
    );
    assert!(html.contains("启用 JavaScript 后可查看留言列表。"));
    assert!(!html.contains("guestbook-list"));
}

#[test]
fn unavailable_renders_alert_notice() {
    let html = render(GuestbookListState::Unavailable);
    assert_eq!(
        html,
        r#"<p role="alert">暂时无法读取留言，点击刷新重试。</p>"#
    );
}

#[test]
fn empty_page_renders_empty_paragraph() {
    let html = render(GuestbookListState::Loaded(&page(Vec::new())));
    assert_eq!(
        html,
        r#"<p class="guestbook-empty">还没有留言，来写下第一条吧。</p>"#
    );
    assert!(!html.contains("data-guestbook-more"));
}

#[test]
fn ready_item_has_safe_link_badge_and_timestamps() {
    let mut item = message(1, " 小林 ");
    item.site_role = Some("admin".into());
    item.personal_website_url = Some("https://example.com/blog".into());
    item.email_verified = true;
    let html = render(GuestbookListState::Loaded(&page(vec![item])));

    assert!(html.contains(r#"<ol class="guestbook-list" data-guestbook-list role="list">"#));
    assert!(html.contains(
        r#"<span class="guestbook-avatar" data-role="admin" aria-hidden="true">小</span>"#
    ));
    assert!(html.contains(
        r#"<a class="guestbook-author" href="https://example.com/blog" target="_blank" rel="noopener noreferrer ugc"> 小林 </a>"#
    ));
    // A role badge replaces the email badge, uses the site-proof class and label.
    assert!(html.contains(
        r#"<span class="email-proof site-proof" role="img" aria-label="站长" title="站长">"#
    ));
    assert!(!html.contains(r#"aria-label="GitHub 已验证邮箱""#));
    assert!(html.contains(
        r#"<time class="guestbook-time" datetime="2026-12-05T11:37:00Z" title="2026年12月5日 19:37">2026/12/05</time>"#
    ));
    assert!(html.contains(r#"<p class="guestbook-body">你好，路过留个脚印。</p>"#));
}

#[test]
fn verified_reader_without_role_gets_email_badge() {
    let mut item = message(2, "读者");
    item.email_verified = true;
    let html = render(GuestbookListState::Loaded(&page(vec![item])));
    assert!(html.contains(r#"<span class="email-proof" role="img" aria-label="GitHub 已验证邮箱" title="GitHub 已验证邮箱">"#));
    assert!(!html.contains("site-proof"));
    // No personal site: the name is a plain strong element.
    assert!(html.contains(r#"<strong class="guestbook-author">读者</strong>"#));
}

#[test]
fn an_available_avatar_is_an_image_over_the_initial_fallback() {
    let mut item = message(6, "小林");
    item.has_avatar = true;
    let html = render(GuestbookListState::Loaded(&page(vec![item])));
    let id = Uuid::from_u128(6);
    assert!(html.contains(&format!(
        r#"<span class="guestbook-avatar" aria-hidden="true">小<img width="32" height="32" loading="lazy" decoding="async" src="/api/v1/messages/{id}/avatar" alt=""></span>"#
    )));
}

#[test]
fn unsafe_website_and_body_are_escaped_or_dropped() {
    let mut item = message(3, "<b>访客</b>");
    item.personal_website_url = Some("javascript:alert(1)".into());
    item.body = "<script>alert(1)</script>".into();
    let html = render(GuestbookListState::Loaded(&page(vec![item])));

    assert!(!html.contains("javascript:"));
    assert!(!html.contains("<b>"));
    assert!(!html.contains("<script>"));
    assert!(html.contains("&lt;b&gt;访客&lt;/b&gt;"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains(r#"<strong class="guestbook-author">&lt;b&gt;访客&lt;/b&gt;</strong>"#));
}

#[test]
fn more_button_renders_escaped_cursor() {
    let mut page = page(vec![message(4, "访客")]);
    page.next_cursor = Some("a&b".into());
    let html = render(GuestbookListState::Loaded(&page));
    assert!(html.contains(
        r#"<button type="button" class="tonal guestbook-more" data-guestbook-more data-cursor="a&amp;b">查看更多留言</button>"#
    ));
}

#[test]
fn empty_cursor_is_treated_as_absent() {
    let mut page = page(vec![message(5, "访客")]);
    page.next_cursor = Some(String::new());
    let html = render(GuestbookListState::Loaded(&page));
    assert!(!html.contains("data-guestbook-more"));
}
