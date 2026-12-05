use super::*;
use chrono::TimeZone;
use sloray_media::dto::Variant;
use uuid::Uuid;

fn post() -> Post {
    Post {
        id: Uuid::nil(),
        render_key: None,
        slug: "hello".into(),
        title: "标题 <x>".into(),
        summary: "概要 & 摘要".into(),
        body_md: String::new(),
        source_kind: "original".into(),
        source_author: None,
        source_title: None,
        source_url: None,
        license_code: "by-nc-sa".into(),
        license_version: Some("4.0".into()),
        editor_note: None,
        status: "published".into(),
        published_at: Some(Utc.with_ymd_and_hms(2024, 1, 2, 20, 4, 5).unwrap()),
        author_id: Uuid::nil(),
        author_name: "作者".into(),
        cover_media_id: None,
        lang: "zh".into(),
        version: 1,
        created_at: Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
        updated_at: Utc.with_ymd_and_hms(2024, 1, 3, 4, 5, 6).unwrap(),
        tags: Vec::new(),
    }
}

fn media() -> Media {
    Media {
        id: Uuid::nil(),
        mime: "image/webp".into(),
        size_bytes: 1,
        width: Some(1200),
        height: Some(630),
        ready: true,
        variants: vec![
            Variant {
                width: 480,
                url: "/m/480.webp".into(),
            },
            Variant {
                width: 1200,
                url: "/m/1200.webp".into(),
            },
        ],
        detail_variants: Vec::new(),
        created_at: Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
    }
}

#[test]
fn cover_matches_astro_contract_and_marks_only_its_own_elements() {
    let html = cover(&media(), "标题 <x>", "概要", 1500);
    for part in [
        r#"<div class="reading-hero" data-article-cover>"#,
        r#"<cover-summary data-article-cover>"#,
        r#"id="cover-summary-text" data-article-cover"#,
        r#"aria-expanded="false" hidden data-article-cover"#,
        r#"style="--image-aspect:1200/630;--image-width:1200px""#,
        r#"srcset="/m/480.webp 480w, /m/1200.webp 1200w""#,
        r#"sizes="(min-width: 1000px) min(100vw - 112px, 1120px), min(100vw, 1120px)""#,
        r#"alt="标题 &lt;x&gt;封面"#,
        r#"width="1200""#,
        r#"height="630""#,
        r#"decoding="async""#,
    ] {
        assert!(html.contains(part), "missing: {part}");
    }
    let img = &html[html.find("<img").unwrap()..];
    assert!(!img[..img.find('>').unwrap()].contains("data-article-cover"));
    assert!(!html.contains(r#"<focus-image class="image-frame reading-cover" data-article-cover"#));
    assert!(!html.contains(r#"data-icon="expand" viewBox="0 0 24 24" aria-hidden="true" focusable="false" data-article-cover"#));
    assert!(!cover(&media(), "t", "   ", 1120).contains("<cover-summary"));
    let mut unready = media();
    unready.ready = false;
    assert_eq!(cover(&unready, "t", "s", 1120), "");
    let mut empty = media();
    empty.variants.clear();
    assert_eq!(cover(&empty, "t", "s", 1120), "");
}

#[test]
fn license_matches_component_mapping_including_1_0_nd_nc() {
    let cc = license(&post()).unwrap();
    assert_eq!(
        (cc.name.as_str(), cc.terms),
        ("CC BY-NC-SA 4.0", "署名—非商业性使用—相同方式共享")
    );
    assert_eq!(cc.marks, vec!["by", "nc", "sa"]);
    assert!(cc.url.ends_with("/by-nc-sa/4.0/deed.zh-hans"));
    let mut edited = post();
    edited.license_code = "by-nc-nd".into();
    edited.license_version = Some("1.0".into());
    let cc = license(&edited).unwrap();
    assert_eq!(
        (cc.name.as_str(), cc.terms),
        ("CC BY-ND-NC 1.0", "署名—禁止演绎—非商业性使用")
    );
    assert_eq!(cc.marks, vec!["by", "nd", "nc"]);
    assert!(cc.url.ends_with("/by-nd-nc/1.0/deed.zh-hans"));
    for (code, version) in [
        ("unspecified", Some("4.0")),
        ("by", None),
        ("by", Some("9.9")),
        ("nope", Some("4.0")),
    ] {
        let mut edited = post();
        edited.license_code = code.into();
        edited.license_version = version.map(str::to_owned);
        assert!(license(&edited).is_none(), "{code} {version:?}");
    }
    assert!(license_url(&post()).is_some());
}

#[test]
fn attribution_marks_styled_elements_and_source_rows() {
    let html = attribution(
        &post(),
        "https://blog.example/posts/hello",
        "/_astro/cc.abc.svg",
    );
    for part in [
        r#"<section class="article-license" aria-label="文章署名与许可" data-article-license>"#,
        r#"<div class="attribution" data-article-license>"#,
        r#"<svg class="watermark" aria-hidden="true" data-article-license>"#,
        r#"<a class="permalink" href="https://blog.example/posts/hello" rel="bookmark" data-article-license>"#,
        r#"<span class="work-heading" data-article-license>"#,
        r#"<span class="work-kind" data-article-license>原创</span>"#,
        r#"<span class="work-url" data-article-license>"#,
        r#"<dl class="credits" data-article-license>"#,
        r#"<dt data-article-license>作者</dt>"#,
        r#"<a class="license-link" href="https://creativecommons.org/licenses/by-nc-sa/4.0/deed.zh-hans" rel="license" data-article-license>"#,
        r#"<span class="license-description" data-article-license>"#,
        r#"<span class="license-name" data-article-license>"#,
        r#"<span class="license-label" data-article-license>文章许可</span>"#,
        r#"<strong data-article-license>CC BY-NC-SA 4.0</strong>"#,
        r#"<span class="terms" data-article-license>署名—非商业性使用—相同方式共享</span>"#,
        r#"<span class="marks" aria-hidden="true" data-article-license>"#,
        r#"<svg data-article-license><use href="/_astro/cc.abc.svg#by"></use></svg>"#,
        r#"<svg data-article-license><use href="/_astro/cc.abc.svg#nc"></use></svg>"#,
        r#"<svg data-article-license><use href="/_astro/cc.abc.svg#sa"></use></svg>"#,
    ] {
        assert!(html.contains(part), "missing: {part}");
    }
    assert!(html.contains(r#"<span class="work-title">标题 &lt;x&gt;</span>"#));
    assert!(!html.contains(r#"data-icon="up" viewBox="0 0 24 24" aria-hidden="true" focusable="false" data-article-license"#));
    let mut sourced = post();
    sourced.source_kind = "reprint".into();
    sourced.source_author = Some("原作者".into());
    sourced.source_url = Some("https://origin.example/a".into());
    sourced.source_title = Some(String::new());
    sourced.license_code = "unspecified".into();
    sourced.license_version = None;
    let html = attribution(&sourced, "https://blog.example/posts/x", "/cc.svg");
    assert!(html.contains(r#"<span class="work-kind" data-article-license>转载</span>"#));
    assert!(html.contains(r#"<dl class="source" data-article-license>"#));
    assert!(html.contains(
        r#"<a href="https://origin.example/a" data-article-license>https://origin.example/a</a>"#
    ));
    assert!(html.contains(
        r#"<p class="unspecified" data-article-license>原作许可<span>未注明 CC 协议</span></p>"#
    ));
}

#[test]
fn date_and_decode_uri_match_the_astro_helpers() {
    assert_eq!(
        post_date(Utc.with_ymd_and_hms(2024, 1, 2, 20, 4, 5).unwrap()),
        r#"<time datetime="2024-01-02T20:04:05Z">2024/01/03</time>"#
    );
    assert_eq!(decode_uri("/posts/%E4%B8%AD%E6%96%87"), "/posts/中文");
    assert_eq!(decode_uri("/a%20b?q=%2F&x=%26"), "/a b?q=%2F&x=%26");
    assert_eq!(decode_uri("100%25"), "100%");
    assert_eq!(decode_uri("bad%zz"), "bad%zz");
}
