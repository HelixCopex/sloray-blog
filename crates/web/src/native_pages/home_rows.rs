//! Keep the persisted layout and legacy home block order in one read path.
use sloray_content::theme_dto::{HomeRow, HomeWidget, ThemePackage};

pub(super) fn rows(theme: &ThemePackage) -> Vec<HomeRow> {
    if !theme.layout.home_rows.is_empty() {
        return theme
            .layout
            .home_rows
            .iter()
            .filter_map(|row| {
                let mut row = row.clone();
                match row.kind.as_str() {
                    "hero" | "posts" => row.widgets.clear(),
                    "widgets" => {
                        row.widgets
                            .retain(|widget| widget_meta(&widget.kind).is_some());
                        if row.widgets.is_empty() {
                            return None;
                        }
                    }
                    _ => return None,
                }
                Some(row)
            })
            .collect();
    }
    theme
        .layout
        .home_blocks
        .iter()
        .filter_map(|kind| {
            let widgets = match kind.as_str() {
                "hero" | "posts" => Vec::new(),
                "widgets" => ["tags", "countdown", "messages"]
                    .into_iter()
                    .map(|kind| HomeWidget {
                        kind: kind.into(),
                        title: String::new(),
                        text: String::new(),
                        items: Vec::new(),
                    })
                    .collect(),
                _ => return None,
            };
            Some(HomeRow {
                kind: kind.clone(),
                title: String::new(),
                widgets,
            })
        })
        .collect()
}

pub(super) fn widget_meta(kind: &str) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        "tags" => ("探索标签", "tag"),
        "countdown" => ("倒计时日历", "calendar"),
        "messages" => ("留言", "comment"),
        "note" => ("便笺", "edit"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_rows_and_widget_fragment_indexes_match_astro() {
        let rows = rows(&ThemePackage::default());
        assert_eq!(rows[0].kind, "posts");
        assert_eq!(
            rows[1]
                .widgets
                .iter()
                .map(|widget| widget.kind.as_str())
                .collect::<Vec<_>>(),
            ["tags", "countdown", "messages"]
        );
    }
}
