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
    /// 页脚文字后按顺序显示。更新时省略保留已有链接，空数组清除链接。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer_links: Option<Vec<FooterLink>>,
    /// 页脚最左侧的社交媒体图标。点击图标直接跳转。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub social_links: Option<Vec<SocialLink>>,
    /// Mobile Dock buttons kept visible, keyed by page type.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mobile_dock: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ThemeBackground {
    /// 空字符串使用纯色；其他值仅允许同源绝对路径或 HTTPS 图片。
    pub image_url: String,
    pub blur: u32,
    /// 主题表面颜色遮罩的百分比，0–100。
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
    /// 为空时继续解释旧版 home_blocks，保持已发布主题兼容。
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
    /// 图标与可访问名称使用的平台标识，见 `SOCIAL_PLATFORMS`。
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
    /// 公历目标日期（YYYY-MM-DD，按 Asia/Shanghai 解释）。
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
    /// 倒计时事件列表；仅 `countdown` 小组件可用，留空默认倒数下一公历新年。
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
    /// null 恢复内置主题；version 为 ThemeState 的版本。
    pub theme_id: Option<Uuid>,
    /// 启用时必须与已预览的主题库版本相同；恢复默认为 null。
    pub theme_version: Option<i32>,
    pub version: i32,
}
