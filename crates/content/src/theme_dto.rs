//! 数据主题包是公开契约，不包含可执行模板或脚本。
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ThemePackage {
    pub schema_version: u32,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub palette: String,
    pub font: String,
    pub layout: ThemeLayout,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<ThemeBackground>,
    #[serde(default)]
    pub css: String,
    /// Links appear in order after the footer text. Omit this field on update to keep existing links. Send an empty array to clear them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer_links: Option<Vec<FooterLink>>,
    /// Social links appear at the left of the footer. Each icon opens its linked site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub social_links: Option<Vec<SocialLink>>,
    /// Mobile Dock buttons kept visible, keyed by page type.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mobile_dock: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ThemeBackground {
    /// Use an empty string for a solid background, a same-origin absolute path, or an HTTPS image URL.
    pub image_url: String,
    pub blur: u32,
    /// Opacity of the theme surface color overlay, from 0 to 100 percent.
    pub overlay: u32,
    pub panel_blur: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ThemeLayout {
    pub width: u32,
    pub navigation: String,
    pub posts: String,
    pub columns: u32,
    pub home_blocks: Vec<String>,
    pub hero_title: String,
    pub hero_description: String,
    pub footer: String,
    /// If empty, the renderer uses home_blocks from the published theme.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub home_rows: Vec<HomeRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FooterLink {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SocialLink {
    /// Platform identifier for the icon and its accessible name. See `SOCIAL_PLATFORMS`.
    pub platform: String,
    pub url: String,
}

/// Platforms the footer can render. Order is the picker order in the theme editor.
pub const SOCIAL_PLATFORMS: [&str; 14] = [
    "github",
    "x",
    "mastodon",
    "bluesky",
    "bilibili",
    "zhihu",
    "juejin",
    "douban",
    "youtube",
    "telegram",
    "instagram",
    "facebook",
    "tiktok",
    "rss",
];

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct HomeRow {
    pub kind: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub widgets: Vec<HomeWidget>,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CountdownItem {
    pub title: String,
    /// Target date in YYYY-MM-DD format in the Asia/Shanghai time zone.
    pub date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct HomeWidget {
    pub kind: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    /// Events for the `countdown` widget. An empty list counts down to the next Gregorian New Year.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<CountdownItem>,
}

impl Default for ThemePackage {
    fn default() -> Self {
        Self {
            schema_version: 1,
            name: "Material".into(),
            description: "默认 Material 3 主题".into(),
            palette: "blue".into(),
            font: "sans".into(),
            layout: ThemeLayout {
                width: 1120,
                navigation: "side".into(),
                posts: "list".into(),
                columns: 1,
                home_blocks: vec!["posts".into(), "widgets".into()],
                hero_title: String::new(),
                hero_description: String::new(),
                footer: String::new(),
                home_rows: vec![],
            },
            css: String::new(),
            footer_links: None,
            social_links: None,
            mobile_dock: BTreeMap::new(),
            background: None,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Theme {
    pub id: Uuid,
    pub package: ThemePackage,
    pub version: i32,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ThemeState {
    pub active_theme_id: Option<Uuid>,
    pub package: ThemePackage,
    pub version: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WriteTheme {
    pub package: ThemePackage,
    pub version: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ActivateTheme {
    /// Set the theme to null to restore the built-in theme. Supply the current ThemeState version.
    pub theme_id: Option<Uuid>,
    /// To activate a theme, supply the library version you previewed. Use null when restoring defaults.
    pub theme_version: Option<i32>,
    pub version: i32,
}
