//! Native rendering of the page-composer block rows.
//!
//! The wrapper, heading and `RowActions` for each row are baked into the
//! build-time partials generated from `BlockFields.astro`, `FriendFields.astro`
//! and `PageComposer.astro`. This module only fills their dynamic values; the
//! surrounding form (width/header selects, block palette, clone templates and
//! styles/scripts) stays in the top-level editor shell.
//!
//! Every text value is escaped. The one raw value is the closed Markdown
//! renderer's preview HTML, which is already sanitized by the compiler.

use std::path::Path;

use sloray_content::page_dto::{PageBlock, PageDesign};

use super::super::{embed::EditorPreview, template::Template};
use crate::html::escape;

pub(super) struct Blocks {
    body: Template,
    markdown: Template,
    action: Template,
    links: Template,
    applications: Template,
    embed: Template,
    friend: Template,
}

const BODY_SLOTS: &[(&str, usize)] = &[
    ("__SLORAY_PAGE_EDITOR_MARKDOWN__", 1),
    ("__SLORAY_PAGE_EDITOR_NOTE__", 1),
    ("__SLORAY_PAGE_EDITOR_CHARACTER_COUNT__", 1),
    (" __SLORAY_PAGE_EDITOR_NOTE_HIDDEN_ATTR__", 1),
    ("<!--sl:slot:page-editor-preview-html-->", 1),
];
const MARKDOWN_SLOTS: &[(&str, usize)] = &[("__SLORAY_PAGE_EDITOR_BLOCK_TEXT__", 1)];
const ACTION_SLOTS: &[(&str, usize)] = &[
    ("__SLORAY_PAGE_EDITOR_BLOCK_LABEL__", 1),
    ("__SLORAY_PAGE_EDITOR_BLOCK_URL__", 1),
];
const LINKS_SLOTS: &[(&str, usize)] = &[
    ("__SLORAY_PAGE_EDITOR_BLOCK_TITLE__", 1),
    ("<!--sl:slot:page-editor-friends-->", 1),
];
const EMBED_SLOTS: &[(&str, usize)] = &[
    ("__SLORAY_PAGE_EDITOR_BLOCK_TITLE__", 1),
    ("__SLORAY_PAGE_EDITOR_BLOCK_HEIGHT__", 1),
    ("__SLORAY_PAGE_EDITOR_BLOCK_HTML__", 1),
    ("__SLORAY_PAGE_EDITOR_BLOCK_CSS__", 1),
    ("__SLORAY_PAGE_EDITOR_BLOCK_TS__", 1),
];
const FRIEND_SLOTS: &[(&str, usize)] = &[
    ("__SLORAY_PAGE_EDITOR_FRIEND_NAME__", 1),
    ("__SLORAY_PAGE_EDITOR_FRIEND_URL__", 1),
    ("__SLORAY_PAGE_EDITOR_FRIEND_DESCRIPTION__", 1),
    ("__SLORAY_PAGE_EDITOR_FRIEND_AVATAR_URL__", 1),
];

impl Blocks {
    pub(super) fn load(dir: &Path) -> anyhow::Result<Self> {
        let read = |file| std::fs::read_to_string(dir.join("partials").join(file));
        Ok(Self {
            body: Template::parse(&read("page-editor-block-body.html")?, BODY_SLOTS)?,
            markdown: Template::parse(&read("page-editor-block-markdown.html")?, MARKDOWN_SLOTS)?,
            action: Template::parse(&read("page-editor-block-action.html")?, ACTION_SLOTS)?,
            links: Template::parse(&read("page-editor-block-links.html")?, LINKS_SLOTS)?,
            applications: Template::parse(&read("page-editor-block-applications.html")?, &[])?,
            embed: Template::parse(&read("page-editor-block-embed.html")?, EMBED_SLOTS)?,
            friend: Template::parse(&read("page-editor-friend.html")?, FRIEND_SLOTS)?,
        })
    }

    /// Concatenate one `<section class="page-block">` row per configured block,
    /// in design order. The caller inserts this into the block collection hole.
    pub(super) fn render(
        &self,
        design: &PageDesign,
        body_md: &str,
        editor_note: Option<&str>,
        body_preview: &EditorPreview,
    ) -> String {
        let note = editor_note.unwrap_or("");
        let note_hidden = flag("hidden", note.is_empty());
        let count = body_preview.character_count.to_string();
        let mut output = String::new();
        for block in &design.blocks {
            let row = match block {
                PageBlock::Body => self.body.render(&[
                    &escape(body_md),
                    &escape(note),
                    &count,
                    &note_hidden,
                    &body_preview.html,
                ]),
                PageBlock::Markdown { text } => self.markdown.render(&[&escape(text)]),
                PageBlock::Action { label, url } => {
                    self.action.render(&[&escape(label), &escape(url)])
                }
                PageBlock::Links { title, items } => {
                    let friends = items
                        .iter()
                        .map(|friend| {
                            self.friend.render(&[
                                &escape(&friend.name),
                                &escape(&friend.url),
                                &escape(&friend.description),
                                &escape(friend.avatar_url.as_deref().unwrap_or("")),
                            ])
                        })
                        .collect::<String>();
                    self.links.render(&[&escape(title), &friends])
                }
                PageBlock::Embed {
                    title,
                    html,
                    css,
                    ts,
                    height,
                } => self.embed.render(&[
                    &escape(title),
                    &height.to_string(),
                    &escape(html),
                    &escape(css),
                    &escape(ts),
                ]),
                PageBlock::Applications => self.applications.render(&[]),
            };
            output.push_str(&row);
        }
        output
    }
}

fn flag(name: &str, enabled: bool) -> String {
    if enabled {
        format!(" {name}")
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests;
