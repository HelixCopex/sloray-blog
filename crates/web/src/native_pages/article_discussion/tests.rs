use std::collections::BTreeMap;

use chrono::{TimeZone, Utc};
use serde_json::json;
use sloray_content::activity_dto::{Comment, CommentPage, CommentQuote};
use sloray_content::dto::Post;
use uuid::Uuid;

use super::render::{comment_website, render_section};
use super::{DiscussionQuery, artifact_html, unavailable};

fn post() -> Post {
    Post {
        id: Uuid::from_u128(1),
        render_key: Some(Uuid::from_u128(2)),
        slug: "hello".into(),
        title: "标题".into(),
        summary: String::new(),
        body_md: String::new(),
        source_kind: "original".into(),
        source_author: None,
        source_title: None,
        source_url: None,
        license_code: "unspecified".into(),
        license_version: None,
        editor_note: None,
        status: "published".into(),
        published_at: None,
        author_id: Uuid::from_u128(3),
        author_name: "作者".into(),
        cover_media_id: None,
        lang: "zh".into(),
        version: 1,
        created_at: Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
        updated_at: Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
        tags: Vec::new(),
    }
}

fn comment(id: u128, body_format: &str, render_key: Option<u128>) -> Comment {
    Comment {
        render_key: render_key.map(Uuid::from_u128),
        id: Uuid::from_u128(id),
        post_id: Uuid::from_u128(1),
        parent_id: None,
        thread_id: Uuid::from_u128(500),
        body_format: body_format.into(),
        email_verified: false,
        site_role: None,
        has_avatar: false,
        personal_website_url: None,
        quotes: Vec::new(),
        author_name: "读者".into(),
        body_md: "正文".into(),
        status: "approved".into(),
        created_at: Utc.with_ymd_and_hms(2024, 1, 2, 20, 4, 5).unwrap(),
    }
}

fn page(items: Vec<Comment>, next: Option<&str>) -> CommentPage {
    CommentPage {
        items,
        next_cursor: next.map(str::to_owned),
    }
}

fn render(
    items: Vec<Comment>,
    next: Option<&str>,
    query: DiscussionQuery,
    bodies: &BTreeMap<Uuid, String>,
) -> Option<String> {
    render_section(&post(), "/posts/hello", &query, &page(items, next), bodies)
}

#[test]
fn plain_legacy_comment_is_escaped_not_legacy() {
    let mut c = comment(10, "plain", None);
    c.body_md = "<b>x</b> & y".into();
    let html = render(vec![c], None, DiscussionQuery::default(), &BTreeMap::new()).unwrap();
    assert!(html.contains(r#"<section id="discussion" class="discussion" data-post-id="00000000-0000-0000-0000-000000000001" data-post-slug="hello" aria-label="读者讨论">"#));
    assert!(html.contains(r#"<p class="comment-body">&lt;b&gt;x&lt;/b&gt; &amp; y</p>"#));
    assert!(html.contains(r#"<div class="discussion-heading"><h2>评论</h2>"#));
    assert!(html.contains(r#"<time datetime="2024-01-02T20:04:05Z">2024/1/3 04:04:05</time>"#));
    assert!(html.ends_with("</section>"));
}

#[test]
fn markdown_comment_without_artifact_is_legacy() {
    let c = comment(11, "markdown_v1", None);
    assert!(render(vec![c], None, DiscussionQuery::default(), &BTreeMap::new()).is_none());
}

#[test]
fn markdown_comment_uses_persisted_html() {
    let c = comment(12, "markdown_v1", Some(900));
    let mut bodies = BTreeMap::new();
    bodies.insert(
        Uuid::from_u128(900),
        "<p><strong>hi</strong></p>".to_string(),
    );
    let html = render(vec![c], None, DiscussionQuery::default(), &bodies).unwrap();
    assert!(html.contains(r#"<div class="comment-markdown"><p><strong>hi</strong></p></div>"#));
}

#[test]
fn keyed_comment_with_withdrawn_artifact_is_skipped() {
    // render_key present but the artifact was withdrawn: Astro filters it out,
    // so it must neither fall back to source nor force legacy.
    let mut c = comment(13, "markdown_v1", Some(901));
    c.author_name = "隐藏".into();
    let html = render(vec![c], None, DiscussionQuery::default(), &BTreeMap::new());
    let html = html.expect("a withdrawn key must not force legacy");
    assert!(!html.contains("<article"));
    assert!(!html.contains("隐藏"));
    assert!(html.ends_with("</section>"));
}

#[test]
fn avatar_link_badge_and_first_character() {
    let mut c = comment(14, "plain", None);
    c.author_name = "测<试>".into();
    c.email_verified = true;
    c.has_avatar = true;
    c.personal_website_url = Some("https://visitor.example/notes".into());
    let html = render(vec![c], None, DiscussionQuery::default(), &BTreeMap::new()).unwrap();
    assert!(html.contains(r#"<span aria-hidden="true">测</span>"#));
    assert!(html.contains(r#"<strong>测&lt;试&gt;</strong>"#));
    assert!(html.contains(
        r#"<a class="comment-avatar" href="https://visitor.example/notes" target="_blank" rel="ugc nofollow noopener noreferrer""#
    ));
    assert!(html.contains(r#"aria-label="访问测&lt;试&gt;的个人网站""#));
    assert!(html.contains(r#"src="/api/v1/comments/00000000-0000-0000-0000-00000000000e/avatar"#));
    assert!(html.contains(
        r#"<span class="email-proof" role="img" aria-label="本条评论由经 GitHub 验证的邮箱所有者发表""#
    ));
    assert!(html.contains(r##"<use href="#mi-check"></use>"##));
}

#[test]
fn site_role_is_a_badge_without_website_link() {
    let mut c = comment(15, "plain", None);
    c.site_role = Some("admin".into());
    c.personal_website_url = Some("https://ignored.example/".into());
    let html = render(vec![c], None, DiscussionQuery::default(), &BTreeMap::new()).unwrap();
    assert!(html.contains(r#"<span class="comment-avatar">"#));
    assert!(!html.contains("https://ignored.example/"));
    assert!(html.contains(
        r#"<span class="email-proof site-proof" role="img" aria-label="站长" title="站长">"#
    ));
    assert!(html.contains("<small>站长</small>"));
}

#[test]
fn quote_uses_permalink_to_target() {
    let mut c = comment(16, "plain", None);
    c.quotes = vec![CommentQuote {
        comment_id: Uuid::from_u128(16),
        target_id: Some(Uuid::from_u128(77)),
        thread_id: Some(Uuid::from_u128(500)),
        author_name: Some("甲".into()),
        excerpt: Some("片段 & 更多".into()),
    }];
    let html = render(vec![c], None, DiscussionQuery::default(), &BTreeMap::new()).unwrap();
    assert!(html.contains(
        r#"<blockquote class="quote-card"><a href="?thread=00000000-0000-0000-0000-0000000001f4&amp;focus=00000000-0000-0000-0000-00000000004d#comment-00000000-0000-0000-0000-00000000004d">甲：片段 &amp; 更多</a></blockquote>"#
    ));
}

#[test]
fn next_cursor_and_thread_markup() {
    let query = DiscussionQuery {
        thread: Some(Uuid::from_u128(500)),
        ..DiscussionQuery::default()
    };
    let c = comment(17, "plain", None);
    let html = render(vec![c], Some("abcd"), query, &BTreeMap::new()).unwrap();
    assert!(html.contains(r#"data-thread="00000000-0000-0000-0000-0000000001f4""#));
    assert!(html.contains(r#"<h2>讨论串</h2>"#));
    assert!(html.contains(r#"<a href="/posts/hello#discussion">返回全部评论</a>"#));
    assert!(html.contains(
        r#"<a href="?thread=00000000-0000-0000-0000-0000000001f4&amp;comments=abcd#discussion">更多讨论</a>"#
    ));
    assert!(!html.contains("只看此串"));
}

#[test]
fn timeline_comment_has_thread_link() {
    let c = comment(18, "plain", None);
    let html = render(vec![c], None, DiscussionQuery::default(), &BTreeMap::new()).unwrap();
    assert!(html.contains(
        r#"<a class="button-link text" href="?thread=00000000-0000-0000-0000-0000000001f4#discussion">只看此串</a>"#
    ));
    assert!(html.contains(r#"data-quote="00000000-0000-0000-0000-000000000012""#));
}

#[test]
fn empty_timeline_and_thread_states() {
    let timeline = render(
        Vec::new(),
        None,
        DiscussionQuery::default(),
        &BTreeMap::new(),
    )
    .unwrap();
    assert!(timeline.contains("<p>还没有评论。</p>"));
    let thread = render(
        Vec::new(),
        None,
        DiscussionQuery {
            thread: Some(Uuid::from_u128(500)),
            ..DiscussionQuery::default()
        },
        &BTreeMap::new(),
    )
    .unwrap();
    assert!(thread.contains("<p>此处没有可见评论。</p>"));
}

#[test]
fn unavailable_section_renders_error_state() {
    let uri = format!("/posts/hello?thread={}", Uuid::from_u128(500))
        .parse()
        .unwrap();
    let html = unavailable(&post(), &uri);
    assert!(html.starts_with(r#"<section id="discussion" class="discussion""#));
    assert!(html.contains(r#"data-thread="00000000-0000-0000-0000-0000000001f4""#));
    assert!(html.contains(r#"<a href="/posts/hello#discussion">返回全部评论</a>"#));
    assert!(html.contains("<p>评论暂时不可用。</p>"));
    assert!(!html.contains("<article"));
    assert!(html.ends_with("</section>"));
}

#[test]
fn artifact_html_accepts_only_single_text_block_comment() {
    let ok =
        json!({"format": 1, "kind": "comment", "blocks": [{"index": 0, "parts": ["<p>hi</p>"]}]});
    assert_eq!(artifact_html(&ok).as_deref(), Some("<p>hi</p>"));

    let wrong_kind = json!({"format": 1, "kind": "post", "blocks": [{"index": 0, "parts": ["x"]}]});
    assert_eq!(artifact_html(&wrong_kind), None);

    let wrong_format =
        json!({"format": 2, "kind": "comment", "blocks": [{"index": 0, "parts": ["x"]}]});
    assert_eq!(artifact_html(&wrong_format), None);

    let two_blocks = json!({"format": 1, "kind": "comment", "blocks": [
        {"index": 0, "parts": ["a"]}, {"index": 1, "parts": ["b"]}
    ]});
    assert_eq!(artifact_html(&two_blocks), None);

    let media_part = json!({"format": 1, "kind": "comment", "blocks": [{"index": 0, "parts": [{"kind": "section"}]}]});
    assert_eq!(artifact_html(&media_part), None);
}

#[test]
fn website_validation_matches_comment_website() {
    assert_eq!(
        comment_website(Some("https://example.com/a?b=1")).as_deref(),
        Some("https://example.com/a?b=1")
    );
    // `new URL("http://example.com").href` normalises to a trailing slash.
    assert_eq!(
        comment_website(Some("http://example.com")).as_deref(),
        Some("http://example.com/")
    );
    for bad in [
        None,
        Some(""),
        Some("   "),
        Some("javascript:alert(1)"),
        Some("https://user:pass@example.com"),
        Some("https://example.com/a b"),
        Some("//example.com"),
        Some("ftp://example.com"),
        Some("https://"),
    ] {
        assert_eq!(comment_website(bad), None, "{bad:?}");
    }
    let too_long = format!("https://example.com/{}", "a".repeat(2050));
    assert_eq!(comment_website(Some(too_long.as_str())), None);
}

#[test]
fn query_parsing_matches_discussion_forwarding() {
    let thread = Uuid::from_u128(7);
    let focus = Uuid::from_u128(8);
    let uri = format!("/posts/hello?thread={thread}&focus={focus}")
        .parse()
        .unwrap();
    let query = DiscussionQuery::from_uri(&uri);
    assert_eq!(query.thread, Some(thread));
    assert_eq!(query.focus, Some(focus));
    assert_eq!(query.cursor, None);

    // A cursor wins and drops focus, like `if (focus && !cursor)`.
    let uri = format!("/posts/hello?thread={thread}&focus={focus}&comments=abcd")
        .parse()
        .unwrap();
    let query = DiscussionQuery::from_uri(&uri);
    assert_eq!(query.cursor.as_deref(), Some("abcd"));
    assert_eq!(query.focus, None);
}
