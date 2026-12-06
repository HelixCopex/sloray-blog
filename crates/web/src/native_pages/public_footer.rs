//! 公开页页脚：社交图标位于最左侧，其后是页脚文字和普通链接。
use crate::html;
use sloray_content::theme_dto::ThemePackage;
use std::fmt::Write;

pub(super) fn footer(theme: &ThemePackage, site_name: &str) -> String {
    let mut links = String::new();
    for link in theme
        .footer_links
        .iter()
        .flatten()
        .filter(|link| !link.label.trim().is_empty())
    {
        if let Some(url) = sloray_content::site_link(&link.url) {
            let _ = write!(
                links,
                r#"<a href="{}">{}</a>"#,
                html::escape(&url),
                html::escape(&link.label)
            );
        }
    }
    let text = if theme.layout.footer.is_empty() {
        site_name
    } else {
        &theme.layout.footer
    };
    // Icons sit in their own group pinned to the footer's left edge; the text and
    // links stay together as the centered group they have always been.
    let body = if theme.layout.footer.is_empty() && !links.is_empty() {
        links
    } else {
        format!("<span>{}</span>{links}", html::escape(text))
    };
    let social = social_icons(theme);
    if social.is_empty() {
        body
    } else {
        format!(r#"<div class="footer-bar">{social}<div class="footer-main">{body}</div></div>"#)
    }
}

/// Social icons sit at the very start of the footer, before the text and links.
///
/// Only the marks this page actually uses are inlined, so pages without social
/// links (and pages with two of them) do not carry the other twelve brands.
fn social_icons(theme: &ThemePackage) -> String {
    let mut out = String::new();
    let mut defs = String::new();
    for link in theme.social_links.iter().flatten() {
        let Some(url) = sloray_content::site_link(&link.url) else {
            continue;
        };
        let Some(label) = social_label(&link.platform) else {
            continue;
        };
        let Some(mark) = super::social_marks::mark(&link.platform) else {
            continue;
        };
        let _ = write!(
            defs,
            r#"<symbol id="mi-social-{}" viewBox="0 0 24 24">{mark}</symbol>"#,
            html::escape(&link.platform)
        );
        let _ = write!(
            out,
            r##"<a class="footer-social" href="{}" target="_blank" rel="noopener noreferrer me" aria-label="{}" title="{}"><svg class="icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-social-{}"></use></svg></a>"##,
            html::escape(&url),
            label,
            label,
            html::escape(&link.platform)
        );
    }
    if out.is_empty() {
        out
    } else {
        format!(
            r#"<svg class="icon-sprite" aria-hidden="true"><defs>{defs}</defs></svg><div class="footer-social-links">{out}</div>"#
        )
    }
}

/// Visible and accessible names for each supported platform.
fn social_label(platform: &str) -> Option<&'static str> {
    Some(match platform {
        "github" => "GitHub",
        "x" => "X",
        "mastodon" => "Mastodon",
        "bluesky" => "Bluesky",
        "bilibili" => "哔哩哔哩",
        "zhihu" => "知乎",
        "juejin" => "掘金",
        "douban" => "豆瓣",
        "youtube" => "YouTube",
        "telegram" => "Telegram",
        "instagram" => "Instagram",
        "facebook" => "Facebook",
        "tiktok" => "TikTok",
        "rss" => "RSS",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sloray_content::theme_dto::{FooterLink, SocialLink};

    fn theme_with(links: Vec<SocialLink>) -> ThemePackage {
        ThemePackage {
            social_links: Some(links),
            ..ThemePackage::default()
        }
    }
    fn link(platform: &str, url: &str) -> SocialLink {
        SocialLink {
            platform: platform.into(),
            url: url.into(),
        }
    }

    #[test]
    fn social_icons_lead_the_footer() {
        let mut package = theme_with(vec![
            link("github", "https://github.com/helix"),
            link("rss", "/rss.xml"),
        ]);
        package.layout.footer = "页脚文字".into();
        package.footer_links = Some(vec![FooterLink {
            label: "关于".into(),
            url: "/about".into(),
        }]);
        let html = footer(&package, "站点");
        // Icons lead the bar; text and links follow inside the centered group.
        assert!(html.starts_with(r#"<div class="footer-bar"><svg class="icon-sprite""#));
        assert!(html.find("footer-social-links") < html.find("footer-main"));
        assert!(html.find("页脚文字") < html.find(r#"href="/about""#));
        assert!(html.contains(r#"aria-label="GitHub""#));
        assert!(html.contains(r#"href="/rss.xml" target="_blank" rel="noopener noreferrer me""#));
        // Brand marks are inert graphics; the anchor carries the accessible name.
        assert!(html.contains(r#"<svg class="icon" viewBox="0 0 24 24" aria-hidden="true""#));
        // Only the marks this footer uses are inlined, not all fourteen brands.
        assert_eq!(html.matches("<symbol ").count(), 2);
    }

    #[test]
    fn social_icons_skip_unsafe_targets_and_unknown_platforms() {
        let package = theme_with(vec![
            link("myspace", "https://example.com"),
            link("github", "javascript:alert(1)"),
            link("bilibili", "https://space.bilibili.com/1"),
        ]);
        let html = footer(&package, "站点");
        assert_eq!(html.matches(r#"class="footer-social""#).count(), 1);
        assert!(html.contains(r#"<div class="footer-main">"#));
        assert!(!html.contains("myspace") && !html.contains("javascript:"));
        assert!(html.contains("mi-social-bilibili"));
    }

    #[test]
    fn footer_without_social_links_is_unchanged() {
        let package = ThemePackage {
            layout: sloray_content::theme_dto::ThemeLayout {
                footer: "页脚文字".into(),
                ..ThemePackage::default().layout
            },
            ..ThemePackage::default()
        };
        assert_eq!(footer(&package, "站点"), "<span>页脚文字</span>");
    }
}
