//! Presentation CSS for the same theme DTO that Astro and the preview use.

use std::{collections::HashMap, fmt::Write, sync::LazyLock};

use serde::Deserialize;
use sloray_content::theme_dto::ThemePackage;
use url::Url;

#[derive(Deserialize)]
struct Tokens {
    palettes: HashMap<String, [String; 6]>,
    neutrals: HashMap<String, [[String; 7]; 2]>,
    roles: [String; 7],
    fonts: HashMap<String, String>,
}

static TOKENS: LazyLock<Tokens> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../web/src/lib/theme-tokens.json"))
        .expect("checked-in theme tokens")
});

/// Escape the HTML parser delimiter in a CSS context. HTML entity escaping
/// changes the contents of a style element instead of protecting its boundary.
pub(super) fn for_style(css: &str) -> String {
    css.replace('<', "\\3c ")
}

fn declarations(colors: &[String; 7]) -> String {
    TOKENS
        .roles
        .iter()
        .zip(colors)
        .map(|(role, color)| format!("--{role}:{color}"))
        .collect::<Vec<_>>()
        .join(";")
}

pub(super) fn safe_image_url(value: &str) -> bool {
    !value.is_empty()
        && value.encode_utf16().count() <= 2048
        && !value
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '\u{feff}' | '\\'))
        && (value.starts_with('/') && !value.starts_with("//")
            || value.starts_with("https://") && Url::parse(value).is_ok_and(|url| url.has_host()))
}

fn css_image(value: &str) -> String {
    if !safe_image_url(value) {
        return "none".into();
    }
    let mut css = String::from("url(\"");
    for ch in value.chars() {
        if ch == '"' {
            let _ = write!(css, "\\{:x} ", u32::from(ch));
        } else {
            css.push(ch);
        }
    }
    css.push_str("\")");
    css
}

pub(super) fn base_css(theme: &ThemePackage) -> String {
    let [
        primary,
        container,
        on_container,
        dark,
        dark_container,
        on_dark,
    ] = TOKENS
        .palettes
        .get(&theme.palette)
        .unwrap_or(&TOKENS.palettes["violet"]);
    let [light_neutral, dark_neutral] = TOKENS
        .neutrals
        .get(&theme.palette)
        .unwrap_or(&TOKENS.neutrals["violet"]);
    let font = TOKENS
        .fonts
        .get(&theme.font)
        .unwrap_or(&TOKENS.fonts["sans"]);
    let width = if theme.layout.width == 0 {
        1120
    } else {
        theme.layout.width.clamp(640, 1600)
    };
    let columns = if theme.layout.columns == 0 {
        2
    } else {
        theme.layout.columns.clamp(1, 3)
    };
    let (image, blur, overlay, panel_blur) =
        theme
            .background
            .as_ref()
            .map_or(("none".into(), 0, 0.7, 24), |background| {
                (
                    css_image(&background.image_url),
                    background.blur.min(40),
                    f64::from(background.overlay.min(100)) / 100.0,
                    background.panel_blur.min(40),
                )
            });
    let light_neutral = declarations(light_neutral);
    let dark_neutral = declarations(dark_neutral);
    let dark_declarations = format!(
        "{dark_neutral};--primary:{dark};--primary-container:{dark_container};--on-primary:{on_dark};--on-primary-container:{container}"
    );
    for_style(&format!(
        ":root{{{light_neutral};--primary:{primary};--primary-container:{container};--on-primary-container:{on_container};--font:{font};--content-width:{width}px;--post-columns:{columns};--background-image:{image};--background-blur:{blur}px;--background-overlay:{overlay};--panel-blur:{panel_blur}px}}\n\
         @media(prefers-color-scheme:dark){{:root:not([data-appearance=\"light\"]){{{dark_declarations}}}}}\n\
         :root[data-appearance=\"dark\"]{{{dark_declarations}}}\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sloray_content::theme_dto::ThemeBackground;

    #[test]
    fn default_css_uses_the_shared_material_tokens() {
        let css = base_css(&ThemePackage::default());
        assert!(css.starts_with(":root{--surface:#f9f9ff"));
        assert!(css.contains("--primary:#005ac1"));
        assert!(css.contains("--content-width:1120px;--post-columns:1"));
        assert!(css.contains("--background-image:none;--background-blur:0px;--background-overlay:0.7;--panel-blur:24px"));
        assert!(css.contains(r#":root[data-appearance="dark"]{--surface:#111318"#));
    }

    #[test]
    fn style_contents_cannot_end_the_html_element() {
        let theme = ThemePackage {
            background: Some(ThemeBackground {
                image_url: r#"/theme-"x<y.svg"#.into(),
                blur: 80,
                overlay: 150,
                panel_blur: 50,
            }),
            ..ThemePackage::default()
        };
        let css = base_css(&theme);
        assert!(css.contains(r#"url("/theme-\22 x\3c y.svg")"#));
        assert!(!css.contains('<'));
        assert_eq!(for_style("</style>"), r#"\3c /style>"#);
        assert_eq!(css_image("//other.invalid/image"), "none");
    }
}
