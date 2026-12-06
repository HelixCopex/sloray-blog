//! 主题包契约校验，独立于持久化编排以保持职责清晰。
use crate::{Error, Result, theme_dto::*};
use chrono::NaiveDate;

pub fn validate(package: &ThemePackage) -> Result<()> {
    let layout = &package.layout;
    let blocks = &layout.home_blocks;
    if package.schema_version != 1
        || package.name.trim().is_empty()
        || package.name.chars().count() > 100
        || package.description.chars().count() > 1000
        || package.css.len() > 65_536
        || !["violet", "teal", "blue", "rose"].contains(&package.palette.as_str())
        || !["sans", "serif", "mono"].contains(&package.font.as_str())
        || !(640..=1600).contains(&layout.width)
        || !(1..=3).contains(&layout.columns)
        || !["top", "side"].contains(&layout.navigation.as_str())
        || !["cards", "list"].contains(&layout.posts.as_str())
        || blocks.is_empty()
        || blocks.len() > 3
        || !blocks.iter().any(|b| b == "posts")
        || blocks
            .iter()
            .any(|b| !["hero", "posts", "widgets"].contains(&b.as_str()))
        || blocks
            .iter()
            .enumerate()
            .any(|(i, b)| blocks[..i].contains(b))
        || layout.hero_title.chars().count() > 200
        || layout.hero_description.chars().count() > 1000
        || layout.footer.chars().count() > 300
    {
        return Err(Error::Validation(
            "主题包版本、颜色、字体、布局或长度不合法".into(),
        ));
    }
    if let Some(links) = &package.footer_links
        && (links.len() > 16
            || links.iter().any(|link| {
                link.label.trim().is_empty()
                    || link.label.chars().count() > 80
                    || link.label.chars().any(char::is_control)
                    || !crate::public_url::valid_site_link(&link.url)
            }))
    {
        return Err(Error::Validation(
            "页脚最多 16 个链接，名称限 1–80 字，地址须为本站路径或完整 HTTP(S) 地址".into(),
        ));
    }
    if let Some(links) = &package.social_links {
        let mut seen = std::collections::HashSet::new();
        if links.len() > SOCIAL_PLATFORMS.len()
            || links.iter().any(|link| {
                !SOCIAL_PLATFORMS.contains(&link.platform.as_str())
                    || !seen.insert(link.platform.as_str())
                    || !crate::public_url::valid_site_link(&link.url)
            })
        {
            return Err(Error::Validation(
                "页脚社交链接须为受支持的平台，每个平台最多一次，地址须为本站路径或完整 HTTP(S) 地址"
                    .into(),
            ));
        }
    }
    validate_rows(&layout.home_rows)?;
    validate_dock(&package.mobile_dock)?;
    validate_background(package.background.as_ref())?;
    Ok(())
}

fn validate_dock(mobile_dock: &std::collections::BTreeMap<String, Vec<String>>) -> Result<()> {
    for (page, buttons) in mobile_dock {
        let available: &[&str] = match page.as_str() {
            "home" | "search" | "admin" | "other" => {
                &["home", "search", "appearance", "up", "admin"]
            }
            "post" => &[
                "home",
                "search",
                "appearance",
                "up",
                "admin",
                "like",
                "comment",
                "edit-resource",
            ],
            "page" => &[
                "home",
                "search",
                "appearance",
                "up",
                "admin",
                "edit-resource",
            ],
            "post-editor" | "page-editor" => &[
                "home",
                "search",
                "appearance",
                "up",
                "admin",
                "editor-media",
                "editor-preview",
                "editor-delete",
                "editor-save",
                "editor-publish",
            ],
            _ => return Err(Error::Validation("Dock 页面类型不合法".into())),
        };
        let mut unique = std::collections::HashSet::new();
        if buttons.iter().any(|key| {
            let page_link = key
                .strip_prefix("page:")
                .is_some_and(crate::posts::valid_slug);
            let article_thumbnails = page == "post-editor" && key == "editor-thumbnails";
            !(available.contains(&key.as_str()) || page_link || article_thumbnails)
                || !unique.insert(key)
        }) {
            return Err(Error::Validation("Dock 按钮重复或与页面类型不匹配".into()));
        }
    }
    Ok(())
}

fn validate_background(background: Option<&ThemeBackground>) -> Result<()> {
    let Some(background) = background else {
        return Ok(());
    };
    let url = &background.image_url;
    if background.blur > 40 || background.panel_blur > 40 || background.overlay > 100 {
        return Err(Error::Validation(
            "背景/面板模糊须为 0–40px，遮罩须为 0–100%".into(),
        ));
    }
    if !url.is_empty() {
        crate::site::validate("背景", Some(url)).map_err(|_| {
            Error::Validation(
                "背景图片请使用 / 开头的同源路径或 HTTPS 地址（最多 2048 字节）".into(),
            )
        })?;
    }
    Ok(())
}

fn valid_countdown_item(item: &CountdownItem) -> bool {
    let title = item.title.trim();
    !title.is_empty()
        && title.chars().count() <= 60
        && !item.title.chars().any(char::is_control)
        && item.date.len() == 10
        && item.date.is_ascii()
        && NaiveDate::parse_from_str(&item.date, "%Y-%m-%d").is_ok()
}

fn validate_rows(rows: &[HomeRow]) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    if rows.len() > 12
        || rows.iter().filter(|r| r.kind == "posts").count() != 1
        || rows.iter().filter(|r| r.kind == "hero").count() > 1
        || rows.iter().any(|r| {
            !["hero", "posts", "widgets"].contains(&r.kind.as_str())
                || r.title.chars().count() > 100
                || r.widgets.len() > 4
                || (r.kind != "widgets" && !r.widgets.is_empty())
                || (r.kind == "widgets" && r.widgets.is_empty())
                || r.widgets.iter().any(|w| {
                    !["note", "tags", "countdown", "messages"].contains(&w.kind.as_str())
                        || w.title.chars().count() > 100
                        || w.text.chars().count() > 1000
                        || (w.kind != "countdown" && !w.items.is_empty())
                        || w.items.len() > 8
                        || w.items.iter().any(|item| !valid_countdown_item(item))
                })
        })
    {
        return Err(Error::Validation(
            "首页须含一个文章区块，最多 12 行；组件域须含 1–4 个受支持的小组件，倒计时最多 8 个有效日程".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_all_presets_are_valid() {
        let mut package = ThemePackage::default();
        for palette in ["violet", "teal", "blue", "rose"] {
            package.palette = palette.into();
            assert!(validate(&package).is_ok());
        }
    }

    #[test]
    fn invalid_layouts_and_versions_are_rejected() {
        let base = ThemePackage::default();
        for blocks in [
            vec![],
            vec!["hero"],
            vec!["posts", "posts"],
            vec!["posts", "pages"],
            vec!["posts", "script"],
        ] {
            let mut p = base.clone();
            p.layout.home_blocks = blocks.into_iter().map(String::from).collect();
            assert!(validate(&p).is_err(), "{:?}", p.layout.home_blocks);
        }
        for width in [0, 639, 1601, u32::MAX] {
            let mut p = base.clone();
            p.layout.width = width;
            assert!(validate(&p).is_err());
        }
        let mut p = base.clone();
        p.schema_version = 2;
        assert!(validate(&p).is_err());
        p = base.clone();
        p.css = "a".repeat(65_537);
        assert!(validate(&p).is_err());
        p = base;
        p.name = " ".into();
        assert!(validate(&p).is_err());
    }

    #[test]
    fn thumbnail_action_can_only_be_pinned_in_the_article_editor() {
        let mut package = ThemePackage::default();
        let key = vec!["editor-thumbnails".into()];
        package
            .mobile_dock
            .insert("post-editor".into(), key.clone());
        assert!(validate(&package).is_ok());
        package.mobile_dock.insert("page-editor".into(), key);
        assert!(validate(&package).is_err());
    }

    #[test]
    fn packages_cannot_contain_executable_fields() {
        let mut json = serde_json::to_value(ThemePackage::default()).unwrap();
        json["javascript"] = "alert(1)".into();
        assert!(serde_json::from_value::<ThemePackage>(json).is_err());
    }

    #[test]
    fn backgrounds_are_optional_passive_and_bounded() {
        let mut p = ThemePackage::default();
        for url in ["", "/wallpaper.webp", "https://cdn.example/wallpaper.webp"] {
            p.background = Some(ThemeBackground {
                image_url: url.into(),
                blur: 12,
                overlay: 60,
                panel_blur: 24,
            });
            assert!(validate(&p).is_ok());
        }
        for url in [
            "javascript:alert(1)",
            "data:image/svg+xml,x",
            "//evil.test/a",
            "/\\evil",
            "https://a\n.test",
        ] {
            p.background.as_mut().unwrap().image_url = url.into();
            assert!(validate(&p).is_err());
        }
        p.background.as_mut().unwrap().image_url.clear();
        p.background.as_mut().unwrap().blur = 41;
        assert!(validate(&p).is_err());
        p.background.as_mut().unwrap().blur = 0;
        p.background.as_mut().unwrap().overlay = 101;
        assert!(validate(&p).is_err());
        p.background.as_mut().unwrap().overlay = 70;
        p.background.as_mut().unwrap().panel_blur = 41;
        assert!(validate(&p).is_err());
        assert!(
            serde_json::from_value::<ThemePackage>(
                serde_json::to_value(ThemePackage::default()).unwrap()
            )
            .unwrap()
            .background
            .is_none()
        );
    }

    #[test]
    fn home_rows_allow_countdown_and_messages_and_reject_removed_widgets() {
        let mut package = ThemePackage::default();
        package.layout.home_rows = vec![
            HomeRow {
                kind: "posts".into(),
                title: String::new(),
                widgets: vec![],
            },
            HomeRow {
                kind: "widgets".into(),
                title: "探索".into(),
                widgets: vec![
                    HomeWidget {
                        kind: "countdown".into(),
                        title: "倒计时日历".into(),
                        text: String::new(),
                        items: vec![CountdownItem {
                            title: "2027 新年".into(),
                            date: "2027-01-01".into(),
                        }],
                    },
                    HomeWidget {
                        kind: "messages".into(),
                        title: "留言".into(),
                        text: "欢迎留言".into(),
                        items: vec![],
                    },
                    HomeWidget {
                        kind: "note".into(),
                        title: "便笺".into(),
                        text: "纯文字".into(),
                        items: vec![],
                    },
                ],
            },
        ];
        assert!(validate(&package).is_ok());

        for removed in ["pages", "subscribe", "script"] {
            let mut bad = package.clone();
            bad.layout.home_rows[1].widgets[2].kind = removed.into();
            assert!(validate(&bad).is_err(), "{removed} should be rejected");
        }

        let mut bad_date = package.clone();
        bad_date.layout.home_rows[1].widgets[0].items[0].date = "2027-02-30".into();
        assert!(validate(&bad_date).is_err());

        let mut misplaced_items = package.clone();
        misplaced_items.layout.home_rows[1].widgets[1].items = vec![CountdownItem {
            title: "误放".into(),
            date: "2027-01-01".into(),
        }];
        assert!(validate(&misplaced_items).is_err());

        package.layout.home_rows[0].kind = "hero".into();
        assert!(validate(&package).is_err());
    }

    fn link(platform: &str, url: &str) -> SocialLink {
        SocialLink {
            platform: platform.into(),
            url: url.into(),
        }
    }

    fn package_with(links: Vec<SocialLink>) -> ThemePackage {
        ThemePackage {
            social_links: Some(links),
            ..ThemePackage::default()
        }
    }

    #[test]
    fn social_links_accept_supported_platforms_once_each() {
        assert!(
            validate(&package_with(vec![
                link("github", "https://github.com/helix"),
                link("rss", "/rss.xml"),
            ]))
            .is_ok()
        );

        // Every declared platform must be accepted, or the editor offers a dead option.
        for platform in SOCIAL_PLATFORMS {
            let package = package_with(vec![link(platform, "https://example.com/me")]);
            assert!(validate(&package).is_ok(), "{platform} should be accepted");
        }
    }

    #[test]
    fn social_links_reject_unknown_duplicate_and_unsafe_targets() {
        let with = |links: Vec<SocialLink>| validate(&package_with(links));
        assert!(with(vec![link("myspace", "https://example.com")]).is_err());
        assert!(
            with(vec![
                link("github", "https://github.com/a"),
                link("github", "https://github.com/b"),
            ])
            .is_err()
        );
        for unsafe_url in [
            "javascript:alert(1)",
            "data:text/html,x",
            "//evil.test/a",
            "https://",
        ] {
            assert!(
                with(vec![link("github", unsafe_url)]).is_err(),
                "{unsafe_url} should be rejected"
            );
        }
    }
}
