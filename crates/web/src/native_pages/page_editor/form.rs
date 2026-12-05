//! Fill the generated page editor form without changing its JavaScript hooks.
use std::path::Path;

use sloray_content::page_dto::{Page, PageDesign, PageHeader, PageWidth};

use super::super::{public_shell::encode_component, template::Template};
use crate::html::escape;

const ICONS: [&str; 24] = [
    "article", "home", "person", "image", "reading", "comment", "tag", "rss", "preview", "palette",
    "settings", "edit", "info", "groups", "link", "mail", "language", "folder", "star", "code",
    "calendar", "explore", "school", "work",
];

const SLOTS: &[(&str, usize)] = &[
    ("__SLORAY_PAGE_EDITOR_ID__", 1),
    ("__SLORAY_PAGE_EDITOR_VERSION__", 1),
    ("__SLORAY_PAGE_EDITOR_PREVIEW_CSRF__", 1),
    ("__SLORAY_PAGE_EDITOR_TITLE__", 1),
    ("__SLORAY_PAGE_EDITOR_SLUG__", 1),
    ("__SLORAY_PAGE_EDITOR_NAV_ORDER__", 1),
    ("__SLORAY_PAGE_EDITOR_PUBLIC_HREF__", 1),
    ("__SLORAY_PAGE_EDITOR_SUMMARY__", 1),
    (" __SLORAY_PAGE_EDITOR_STATUS_DRAFT_ATTR__", 1),
    (" __SLORAY_PAGE_EDITOR_STATUS_PUBLISHED_ATTR__", 1),
    (" __SLORAY_PAGE_EDITOR_SHOW_IN_NAV_ATTR__", 1),
    (" __SLORAY_PAGE_EDITOR_PUBLIC_HIDDEN_ATTR__", 1),
    (" __SLORAY_PAGE_EDITOR_WIDTH_READING_ATTR__", 1),
    (" __SLORAY_PAGE_EDITOR_WIDTH_WIDE_ATTR__", 1),
    (" __SLORAY_PAGE_EDITOR_HEADER_PLAIN_ATTR__", 1),
    (" __SLORAY_PAGE_EDITOR_HEADER_TONAL_ATTR__", 1),
    ("<!--sl:slot:page-editor-blocks-->", 1),
    ("<!--sl:slot:page-editor-history-->", 1),
    ("<!--sl:slot:page-editor-delete-->", 1),
];

pub(super) struct Form {
    template: Template,
    history: String,
    delete: String,
}

impl Form {
    pub(super) fn load(dir: &Path) -> anyhow::Result<Self> {
        let read = |name| std::fs::read_to_string(dir.join("partials").join(name));
        let icon_slots = ICONS.map(|icon| {
            format!(
                " __SLORAY_PAGE_EDITOR_ICON_{}_ATTR__",
                icon.to_ascii_uppercase()
            )
        });
        let mut slots = SLOTS.to_vec();
        slots.extend(icon_slots.iter().map(|slot| (slot.as_str(), 1)));
        Ok(Self {
            template: Template::parse(&read("page-editor-form.html")?, &slots)?,
            history: read("page-editor-history.html")?,
            delete: read("page-editor-delete.html")?,
        })
    }

    pub(super) fn render(
        &self,
        id: &str,
        page: Option<&Page>,
        design: &PageDesign,
        csrf: &str,
        blocks: &str,
    ) -> String {
        let published = page.is_some_and(|page| page.status == "published");
        let icon = page.map_or("article", |page| page.dock_icon.as_str());
        let title = escape(page.map_or("", |page| &page.title));
        let slug = escape(page.map_or("", |page| &page.slug));
        let href = page.map_or_else(
            || "#".into(),
            |page| escape(&format!("/{}", encode_component(&page.slug))),
        );
        let summary = escape(page.map_or("", |page| &page.summary));
        let version = page
            .map(|page| page.version.to_string())
            .unwrap_or_default();
        let order = page.map_or(0, |page| page.nav_order).to_string();
        let id = escape(id);
        let csrf = escape(csrf);
        let mut values = vec![
            id.as_str(),
            &version,
            &csrf,
            &title,
            &slug,
            &order,
            &href,
            &summary,
            flag(!published, " selected"),
            flag(published, " selected"),
            flag(page.is_none_or(|page| page.show_in_nav), " checked"),
            flag(!published, " hidden"),
            flag(matches!(design.width, PageWidth::Reading), " selected"),
            flag(matches!(design.width, PageWidth::Wide), " selected"),
            flag(matches!(design.header, PageHeader::Plain), " selected"),
            flag(matches!(design.header, PageHeader::Tonal), " selected"),
            blocks,
            flag(page.is_some(), &self.history),
            flag(page.is_some(), &self.delete),
        ];
        values.extend(ICONS.map(|candidate| flag(candidate == icon, " checked")));
        self.template.render(&values)
    }
}

fn flag(condition: bool, value: &str) -> &str {
    if condition { value } else { "" }
}
