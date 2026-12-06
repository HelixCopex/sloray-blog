use chrono::{TimeZone, Utc};
use sloray_content::activity_dto::{CommentQuote, ReviewContext};

use super::*;

fn page(body_format: &str) -> ReviewPage {
    let id = Uuid::from_u128(1);
    ReviewPage {
        items: vec![Comment {
            render_key: None,
            id,
            post_id: Uuid::from_u128(2),
            parent_id: None,
            thread_id: Uuid::from_u128(3),
            body_format: body_format.into(),
            email_verified: true,
            site_role: None,
            has_avatar: true,
            personal_website_url: Some("https://visitor.example/?a=1&b=2".into()),
            quotes: vec![
                CommentQuote {
                    comment_id: id,
                    target_id: Some(Uuid::from_u128(4)),
                    thread_id: Some(Uuid::from_u128(3)),
                    author_name: Some("<引用者>".into()),
                    excerpt: Some("引用 & 摘要".into()),
                },
                CommentQuote {
                    comment_id: id,
                    target_id: None,
                    thread_id: None,
                    author_name: None,
                    excerpt: None,
                },
            ],
            author_name: "<访客>".into(),
            body_md: "<b>原文</b>".into(),
            status: "pending".into(),
            created_at: Utc.with_ymd_and_hms(2026, 1, 2, 20, 4, 5).unwrap(),
        }],
        next_cursor: Some("a&b #".into()),
        context: BTreeMap::from([(
            id.to_string(),
            ReviewContext {
                id,
                post_title: "<文章>".into(),
                submission_reason: Some("quotes".into()),
                policy_version: Some(2),
            },
        )]),
    }
}

#[test]
fn preserves_queue_hooks_and_escapes_review_only_fields() {
    let page = page("plain");
    let output = render(Some(&page), "pending", true, &BTreeMap::new());
    for expected in [
        r#"<ul class="review-list" data-moderation data-queue="pending">"#,
        r#"data-id="00000000-0000-0000-0000-000000000001""#,
        r#"class="review-post" href="/admin/posts/00000000-0000-0000-0000-000000000002""#,
        "&lt;文章&gt;</a>",
        r#"<span class="comment-avatar"><span aria-hidden="true">&lt;</span>"#,
        r#"src="/api/v1/comments/00000000-0000-0000-0000-000000000001/avatar""#,
        "<strong>&lt;访客&gt;</strong>",
        r#"class="email-proof" role="img" aria-label="本条评论由经 GitHub 验证的邮箱所有者发表""#,
        r#"<time datetime="2026-01-02T20:04:05Z">2026年1月3日 04:04</time>"#,
        r#"<p class="review-website"><span>个人网站</span> https://visitor.example/?a=1&amp;b=2</p>"#,
        r#"<blockquote class="quote-card">&lt;引用者&gt;：引用 &amp; 摘要</blockquote>"#,
        r#"<blockquote class="quote-card">引用的评论已不可见</blockquote>"#,
        r#"<p class="comment-body">&lt;b&gt;原文&lt;/b&gt;</p>"#,
        "提交时引用评论数量超限<span>（规则 v2）</span>",
        "data-review-empty hidden",
        r#"data-review-next href="?status=pending&amp;cursor=a%26b%20%23""#,
        r#"href="?status=pending">返回第一页"#,
    ] {
        assert!(output.contains(expected), "missing {expected}");
    }
    assert!(!output.contains("href=\"https://visitor.example"));
    assert!(!output.contains("<a class=\"comment-avatar"));
}

#[test]
fn only_worker_preview_crosses_the_markup_boundary() {
    let mut page = page("markdown_v1");
    let previews = BTreeMap::from([(page.items[0].id, "<p><em>预览</em></p>".into())]);
    let html = render(Some(&page), "pending", false, &previews);
    assert!(html.contains(r#"<div class="comment-markdown"><p><em>预览</em></p></div>"#));
    assert!(!html.contains("原文"));
    let html = render(Some(&page), "pending", false, &BTreeMap::new());
    assert!(html.contains("&lt;b&gt;原文&lt;/b&gt;"));
    page.items[0].body_format = "plain".into();
    let html = render(Some(&page), "pending", false, &previews);
    assert!(html.contains(r#"<p class="comment-body">&lt;b&gt;原文&lt;/b&gt;</p>"#));
    assert!(!html.contains("预览"));
}

#[test]
fn current_state_controls_tabs_actions_and_empty_labels() {
    let mut page = page("plain");
    page.items[0].site_role = Some("author".into());
    for state in ["pending", "approved", "spam"] {
        let html = render(Some(&page), state, false, &BTreeMap::new());
        assert_eq!(html.matches("aria-current=\"page\"").count(), 1);
        for action in ["pending", "approved", "spam"] {
            assert_eq!(
                html.contains(&format!(r#"data-status="{action}""#)),
                action != state
            );
        }
        assert!(
            html.contains(r#"class="email-proof site-proof" role="img" aria-label="本站作者""#)
        );
        assert!(!html.contains("GitHub"));
    }
    page.items.clear();
    let html = render(Some(&page), "unrecognized", false, &BTreeMap::new());
    assert!(html.contains(r#"href="?status=pending" aria-current="page""#));
    assert!(html.contains(r#"data-review-empty>"#));
    assert!(html.contains("没有待审核的评论"));
    let html = render(Some(&page), "spam", true, &BTreeMap::new());
    assert!(html.contains("本页没有更多评论"));
    let unavailable = render(None, "approved", false, &BTreeMap::new());
    assert!(unavailable.contains(r#"href="?status=approved" aria-current="page""#));
    assert!(unavailable.ends_with(r#"<p role="alert">评论暂时不可用。</p>"#));
}

#[test]
fn only_the_spam_tab_offers_permanent_deletion() {
    let page = page("plain");
    for state in ["pending", "approved"] {
        let html = render(Some(&page), state, false, &BTreeMap::new());
        assert!(!html.contains("data-delete"), "{state} offered deletion");
    }
    let html = render(Some(&page), "spam", false, &BTreeMap::new());
    assert!(html.contains(r#"data-delete>"#));
    assert!(html.contains("<use href=\"#mi-delete\"></use>"));
    assert!(html.contains("删除</button>"));
    assert!(!html.contains(r#"data-status="spam""#));
}
