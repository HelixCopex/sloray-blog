//! Request data injected into the shared editor components. Only the closed
//! Markdown renderer's preview and generated partials enter the raw holes.
use std::path::Path;

use chrono::{Duration, SecondsFormat};
use sloray_content::dto::Post;
use sloray_media::dto::Media;

use super::super::{embed::EditorPreview, public_shell::encode_component, template::Template};
use crate::html::escape;

pub(super) struct Form {
    template: Template,
    delete: String,
}

const SLOTS: &[(&str, usize)] = &[
    ("__SLORAY_POST_EDITOR_ID__", 1),
    ("__SLORAY_POST_EDITOR_VERSION__", 1),
    ("__SLORAY_POST_EDITOR_TITLE__", 1),
    ("__SLORAY_POST_EDITOR_SLUG__", 1),
    ("__SLORAY_POST_EDITOR_SUMMARY__", 1),
    ("__SLORAY_POST_EDITOR_TAGS__", 1),
    ("__SLORAY_POST_EDITOR_PUBLISHED_LOCAL__", 1),
    ("__SLORAY_POST_EDITOR_PUBLIC_HREF__", 1),
    (" __SLORAY_POST_EDITOR_PUBLISHED_AT_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LANG_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_TAG_DESCRIBEDBY_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_PUBLIC_HIDDEN_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_STATUS_DRAFT_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_STATUS_PUBLISHED_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_STATUS_SCHEDULED_ATTR__", 1),
    ("<!--sl:slot:post-editor-tag-labels-->", 1),
    ("<!--sl:slot:post-editor-delete-->", 1),
    ("__SLORAY_POST_EDITOR_MARKDOWN__", 1),
    ("__SLORAY_POST_EDITOR_NOTE__", 1),
    ("__SLORAY_POST_EDITOR_CHARACTER_COUNT__", 1),
    ("__SLORAY_POST_EDITOR_IMAGE_CANDIDATES__", 1),
    (" __SLORAY_POST_EDITOR_NOTE_HIDDEN_ATTR__", 1),
    ("<!--sl:slot:post-editor-preview-html-->", 1),
    ("__SLORAY_POST_EDITOR_COVER_ID__", 1),
    ("__SLORAY_POST_EDITOR_COVER_STATUS__", 1),
    (" __SLORAY_POST_EDITOR_COVER_FRAME_STYLE_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_COVER_FRAME_HIDDEN_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_COVER_SRC_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_COVER_WIDTH_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_COVER_HEIGHT_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_COVER_CLEAR_HIDDEN_ATTR__", 1),
    ("__SLORAY_POST_EDITOR_SOURCE_AUTHOR__", 1),
    ("__SLORAY_POST_EDITOR_SOURCE_TITLE__", 1),
    ("__SLORAY_POST_EDITOR_SOURCE_URL__", 1),
    ("__SLORAY_POST_EDITOR_LICENSE_LABEL__", 1),
    ("__SLORAY_POST_EDITOR_LICENSE_NC_ND_LABEL__", 1),
    (" __SLORAY_POST_EDITOR_SOURCE_FIELDS_HIDDEN_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_SOURCE_INPUT_DISABLED_ATTR__", 3),
    (" __SLORAY_POST_EDITOR_LICENSE_VERSION_HIDDEN_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LICENSE_VERSION_DISABLED_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_SOURCE_ORIGINAL_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_SOURCE_REPRINT_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_SOURCE_TRANSLATION_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LICENSE_UNSPECIFIED_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LICENSE_BY_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LICENSE_BY_SA_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LICENSE_BY_ND_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LICENSE_BY_NC_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LICENSE_BY_NC_SA_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LICENSE_BY_NC_ND_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LICENSE_4_0_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LICENSE_3_0_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LICENSE_2_5_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LICENSE_2_0_ATTR__", 1),
    (" __SLORAY_POST_EDITOR_LICENSE_1_0_ATTR__", 1),
];

impl Form {
    pub(super) fn load(dir: &Path) -> anyhow::Result<Self> {
        let read = |file| std::fs::read_to_string(dir.join("partials").join(file));
        Ok(Self {
            template: Template::parse(&read("post-editor-form.html")?, SLOTS)?,
            delete: read("post-editor-delete.html")?,
        })
    }

    pub(super) fn render(
        &self,
        id: &str,
        post: Option<&Post>,
        media: Option<&Media>,
        preview: &EditorPreview,
    ) -> String {
        let status = post.map_or("draft", |post| post.status.as_str());
        let note = post
            .and_then(|post| post.editor_note.as_deref())
            .unwrap_or_default();
        let tags = post
            .map(|post| {
                post.tags
                    .iter()
                    .map(|tag| tag.slug.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let tag_labels = post
            .map(|post| {
                post.tags
                    .iter()
                    .filter(|tag| tag.name != tag.slug)
                    .map(|tag| format!("{}（{}）", tag.name, tag.slug))
                    .collect::<Vec<_>>()
                    .join("、")
            })
            .unwrap_or_default();
        let at = post.and_then(|post| post.published_at);
        let cover = post.and_then(|post| post.cover_media_id);
        let src = media
            .and_then(|media| media.variants.last())
            .map(|variant| variant.url.as_str());
        let width = media.and_then(|media| media.width);
        let height = media.and_then(|media| media.height);
        let mut values = vec![
            escape(id),
            post.map(|post| post.version.to_string())
                .unwrap_or_default(),
            escape(post.map_or("", |post| &post.title)),
            escape(post.map_or("", |post| &post.slug)),
            escape(post.map_or("", |post| &post.summary)),
            escape(&tags),
            at.and_then(|date| date.checked_add_signed(Duration::hours(8)))
                .map(|date| date.format("%Y-%m-%dT%H:%M").to_string())
                .unwrap_or_default(),
            post.map_or_else(
                || "#".into(),
                |post| escape(&format!("/posts/{}", encode_component(&post.slug))),
            ),
            attribute(
                "data-published-at",
                at.map(|date| date.to_rfc3339_opts(SecondsFormat::AutoSi, true))
                    .as_deref(),
            ),
            attribute("data-lang", post.map(|post| post.lang.as_str())),
            attribute(
                "aria-describedby",
                (!tag_labels.is_empty()).then_some("tag-display-names"),
            ),
            flag("hidden", status != "published"),
            flag("selected", status == "draft"),
            flag("selected", status == "published"),
            flag("selected", status == "scheduled"),
            if tag_labels.is_empty() {
                String::new()
            } else {
                format!(
                    r#"<p class="hint" id="tag-display-names">{}</p>"#,
                    escape(&tag_labels)
                )
            },
            if post.is_some() {
                self.delete.clone()
            } else {
                String::new()
            },
            escape(post.map_or("", |post| &post.body_md)),
            escape(note),
            preview.character_count.to_string(),
            escape(&preview.images.to_string()),
            flag("hidden", note.is_empty()),
            preview.html.clone(),
            cover.map(|id| id.to_string()).unwrap_or_default(),
            (if cover.is_some() {
                "已选择封面。"
            } else {
                "尚未选择封面。"
            })
            .into(),
            match (width, height) {
                (Some(w), Some(h)) if w > 0 && h > 0 => {
                    format!(r#" style="--image-aspect:{w}/{h};--image-width:{w}px""#)
                }
                _ => String::new(),
            },
            flag("hidden", src.is_none()),
            attribute("src", src),
            attribute("width", width.map(|value| value.to_string()).as_deref()),
            attribute("height", height.map(|value| value.to_string()).as_deref()),
            flag("hidden", cover.is_none()),
        ];
        license_values(post, &mut values);
        self.template
            .render(&values.iter().map(String::as_str).collect::<Vec<_>>())
    }
}

fn license_values(post: Option<&Post>, values: &mut Vec<String>) {
    let source = post
        .map(|post| post.source_kind.as_str())
        .filter(|source| matches!(*source, "reprint" | "translation"))
        .unwrap_or("original");
    let original = source == "original";
    let versions = ["4.0", "3.0", "2.5", "2.0", "1.0"];
    let codes = ["by", "by-sa", "by-nd", "by-nc", "by-nc-sa", "by-nc-nd"];
    let (code, version) = match post {
        None => ("by-nc-sa", "4.0"),
        Some(post) => post
            .license_version
            .as_deref()
            .filter(|v| versions.contains(v) && codes.contains(&post.license_code.as_str()))
            .map_or(("unspecified", "4.0"), |v| (post.license_code.as_str(), v)),
    };
    values.extend([
        escape(
            post.and_then(|post| post.source_author.as_deref())
                .unwrap_or_default(),
        ),
        escape(
            post.and_then(|post| post.source_title.as_deref())
                .unwrap_or_default(),
        ),
        escape(
            post.and_then(|post| post.source_url.as_deref())
                .unwrap_or_default(),
        ),
        if original {
            "文章许可".into()
        } else {
            "原作许可".into()
        },
        if version == "1.0" {
            "CC BY-ND-NC · 署名—禁止演绎—非商业性使用".into()
        } else {
            "CC BY-NC-ND · 署名—非商业性使用—禁止演绎".into()
        },
        flag("hidden", original),
        flag("disabled", original),
        flag("hidden", code == "unspecified"),
        flag("disabled", code == "unspecified"),
    ]);
    values.extend(
        ["original", "reprint", "translation"].map(|choice| flag("selected", source == choice)),
    );
    values.push(flag("selected", code == "unspecified"));
    values.extend(codes.map(|choice| flag("selected", code == choice)));
    values.extend(versions.map(|choice| flag("selected", version == choice)));
}

fn attribute(name: &str, value: Option<&str>) -> String {
    value
        .map(|value| format!(r#" {name}="{}""#, escape(value)))
        .unwrap_or_default()
}

fn flag(name: &str, enabled: bool) -> String {
    if enabled {
        format!(" {name}")
    } else {
        String::new()
    }
}
