//! Pure tests for the page-composer block row renderer.

use super::*;
use sloray_content::page_dto::{FriendLink, PageHeader, PageWidth};

const BODY: &str = concat!(
    "<body>",
    "__SLORAY_PAGE_EDITOR_MARKDOWN__|__SLORAY_PAGE_EDITOR_NOTE__|",
    "__SLORAY_PAGE_EDITOR_CHARACTER_COUNT__| __SLORAY_PAGE_EDITOR_NOTE_HIDDEN_ATTR__|",
    "<!--sl:slot:page-editor-preview-html-->",
    "</body>"
);
const MARKDOWN: &str = "<markdown>__SLORAY_PAGE_EDITOR_BLOCK_TEXT__</markdown>";
const ACTION: &str =
    "<action>__SLORAY_PAGE_EDITOR_BLOCK_LABEL__|__SLORAY_PAGE_EDITOR_BLOCK_URL__</action>";
const LINKS: &str = concat!(
    "<links>__SLORAY_PAGE_EDITOR_BLOCK_TITLE__|",
    "<!--sl:slot:page-editor-friends--></links>"
);
const APPLICATIONS: &str = "<applications></applications>";
const EMBED: &str = concat!(
    "<embed>",
    "__SLORAY_PAGE_EDITOR_BLOCK_TITLE__|__SLORAY_PAGE_EDITOR_BLOCK_HEIGHT__|",
    "__SLORAY_PAGE_EDITOR_BLOCK_HTML__|__SLORAY_PAGE_EDITOR_BLOCK_CSS__|",
    "__SLORAY_PAGE_EDITOR_BLOCK_TS__",
    "</embed>"
);
const FRIEND: &str = concat!(
    "<friend>",
    "__SLORAY_PAGE_EDITOR_FRIEND_NAME__|__SLORAY_PAGE_EDITOR_FRIEND_URL__|",
    "__SLORAY_PAGE_EDITOR_FRIEND_DESCRIPTION__|__SLORAY_PAGE_EDITOR_FRIEND_AVATAR_URL__",
    "</friend>"
);

fn blocks() -> Blocks {
    let parse = |source, slots| Template::parse(source, slots).unwrap();
    Blocks {
        body: parse(BODY, BODY_SLOTS),
        markdown: parse(MARKDOWN, MARKDOWN_SLOTS),
        action: parse(ACTION, ACTION_SLOTS),
        links: parse(LINKS, LINKS_SLOTS),
        applications: parse(APPLICATIONS, &[]),
        embed: parse(EMBED, EMBED_SLOTS),
        friend: parse(FRIEND, FRIEND_SLOTS),
    }
}

fn design(blocks: Vec<PageBlock>) -> PageDesign {
    PageDesign {
        width: PageWidth::Reading,
        header: PageHeader::Plain,
        blocks,
    }
}

fn preview(html: &str, count: usize) -> EditorPreview {
    EditorPreview {
        html: html.to_owned(),
        images: serde_json::json!([]),
        character_count: count,
        diagrams: None,
    }
}

#[test]
fn body_row_uses_preview_and_escapes_text() {
    let html = blocks().render(
        &design(vec![PageBlock::Body]),
        "<b>body</b>",
        Some("a & b"),
        &preview("<p>safe html</p>", 42),
    );
    assert_eq!(
        html,
        "<body>&lt;b&gt;body&lt;/b&gt;|a &amp; b|42||<p>safe html</p></body>"
    );

    let no_note = blocks().render(
        &design(vec![PageBlock::Body]),
        "text",
        None,
        &preview("", 0),
    );
    assert_eq!(no_note, "<body>text||0| hidden|</body>");
}

#[test]
fn every_kind_renders_in_design_order() {
    let html = blocks().render(
        &design(vec![
            PageBlock::Applications,
            PageBlock::Markdown { text: "m".into() },
            PageBlock::Action {
                label: "go".into(),
                url: "/x".into(),
            },
            PageBlock::Embed {
                title: "widget".into(),
                height: 320,
                html: "<i>".into(),
                css: "a{}".into(),
                ts: "b()".into(),
            },
        ]),
        "",
        None,
        &preview("", 0),
    );
    assert_eq!(
        html,
        "<applications></applications><markdown>m</markdown>\
         <action>go|/x</action><embed>widget|320|&lt;i&gt;|a{}|b()</embed>"
    );
}

#[test]
fn links_rows_escape_friend_fields_and_default_avatar() {
    let html = blocks().render(
        &design(vec![PageBlock::Links {
            title: "<group>".into(),
            items: vec![
                FriendLink {
                    name: "A & B".into(),
                    url: "https://example.test".into(),
                    description: "d".into(),
                    avatar_url: None,
                },
                FriendLink {
                    name: "C".into(),
                    url: "/local".into(),
                    description: String::new(),
                    avatar_url: Some("https://example.test/a.png".into()),
                },
            ],
        }]),
        "",
        None,
        &preview("", 0),
    );
    assert_eq!(
        html,
        "<links>&lt;group&gt;|<friend>A &amp; B|https://example.test|d|\
         </friend><friend>C|/local||https://example.test/a.png</friend></links>"
    );
}

#[test]
fn load_parses_the_generated_partial_filenames() {
    let dir = std::env::temp_dir().join(format!(
        "sloray-page-blocks-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let partials = dir.join("partials");
    std::fs::create_dir_all(&partials).unwrap();
    for (file, source) in [
        ("page-editor-block-body.html", BODY),
        ("page-editor-block-markdown.html", MARKDOWN),
        ("page-editor-block-action.html", ACTION),
        ("page-editor-block-links.html", LINKS),
        ("page-editor-block-applications.html", APPLICATIONS),
        ("page-editor-block-embed.html", EMBED),
        ("page-editor-friend.html", FRIEND),
    ] {
        std::fs::write(partials.join(file), source).unwrap();
    }
    let result = Blocks::load(&dir).unwrap().render(
        &design(vec![PageBlock::Body]),
        "ok",
        None,
        &preview("x", 1),
    );
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(result, "<body>ok||1| hidden|x</body>");
}
