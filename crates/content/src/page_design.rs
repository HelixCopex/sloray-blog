//! 独立页面的可排序区块。正文占位始终引用 pages.body_md，旧编辑器仍能维护正文。
use crate::{Error, public_url};
use sea_orm::FromJsonQueryResult;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum PageWidth {
    Reading,
    Wide,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum PageHeader {
    Plain,
    Tonal,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FriendLink {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum PageBlock {
    Body,
    Markdown {
        text: String,
    },
    Action {
        label: String,
        url: String,
    },
    Links {
        title: String,
        items: Vec<FriendLink>,
    },
    Embed {
        title: String,
        html: String,
        css: String,
        ts: String,
        height: u32,
    },
    Applications,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, FromJsonQueryResult)]
#[serde(deny_unknown_fields)]
pub struct PageDesign {
    pub width: PageWidth,
    pub header: PageHeader,
    pub blocks: Vec<PageBlock>,
}

impl Default for PageDesign {
    fn default() -> Self {
        Self {
            width: PageWidth::Reading,
            header: PageHeader::Plain,
            blocks: vec![PageBlock::Body],
        }
    }
}

fn label_valid(label: &str) -> bool {
    !label.trim().is_empty() && label.chars().count() <= 120 && !label.chars().any(char::is_control)
}

impl FriendLink {
    pub(crate) fn normalize(&mut self) -> crate::Result<()> {
        self.name = self.name.trim().to_owned();
        self.description = self.description.trim().to_owned();
        if !label_valid(&self.name)
            || self.name.chars().count() > 80
            || self.description.chars().count() > 300
        {
            return Err(Error::Validation(
                "友链名称限 1–80 字，介绍限 300 字".into(),
            ));
        }
        let normalize_url = |url: &str| {
            public_url::parse(url.trim()).ok_or_else(|| {
                Error::Validation(
                    "友链与头像须为不含凭据的完整 HTTP(S) 地址，最多 2048 字节".into(),
                )
            })
        };
        self.url = normalize_url(&self.url)?;
        self.avatar_url = self
            .avatar_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(normalize_url)
            .transpose()?;
        Ok(())
    }
}

fn action_url_valid(url: &str) -> bool {
    let local = url.starts_with('/')
        && !url.starts_with("//")
        && url.len() <= 2048
        && !url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\');
    local || public_url::parse(url).is_some()
}

impl PageDesign {
    pub(crate) fn validate(&mut self, body_md: &str) -> crate::Result<()> {
        if self.blocks.len() > 32
            || self
                .blocks
                .iter()
                .filter(|b| matches!(b, PageBlock::Body))
                .count()
                != 1
            || self
                .blocks
                .iter()
                .filter(|b| matches!(b, PageBlock::Applications))
                .count()
                > 1
        {
            return Err(Error::Validation(
                "每页最多 32 个区块，须放置一个正文，友链申请最多出现一次".into(),
            ));
        }
        let mut text_bytes = body_md.len();
        for block in &mut self.blocks {
            match block {
                PageBlock::Body | PageBlock::Applications => {}
                PageBlock::Markdown { text } => text_bytes += text.len(),
                PageBlock::Action { label, url } => {
                    if !label_valid(label) || !action_url_valid(url) {
                        return Err(Error::Validation(
                            "按钮文字限 1–120 字，地址须为本站路径或完整 HTTP(S) 地址".into(),
                        ));
                    }
                }
                PageBlock::Links { title, items } => {
                    if !label_valid(title) || items.len() > 100 {
                        return Err(Error::Validation(
                            "友链分组名称限 1–120 字，每组最多 100 项".into(),
                        ));
                    }
                    for item in items {
                        item.normalize()?;
                    }
                }
                PageBlock::Embed {
                    title,
                    html,
                    css,
                    ts,
                    height,
                } => {
                    if !label_valid(title) || !(120..=1200).contains(height) {
                        return Err(Error::Validation(
                            "自定义区块标题限 1–120 字，高度须在 120–1200 像素之间".into(),
                        ));
                    }
                    text_bytes += html.len() + css.len() + ts.len();
                }
            }
        }
        if text_bytes > 512_000 {
            return Err(Error::Validation(
                "页面正文、Markdown 和自定义代码合计限 512000 字节".into(),
            ));
        }
        // Manual and incremental (moderated) edits must remain writable through the
        // 2 MiB HTTP entry point. Leave 64 KiB for metadata and JSON keys. Count
        // encoded strings, which include escaping; preserve the legacy body-only limit.
        if !matches!(self.blocks.as_slice(), [PageBlock::Body]) {
            let payload = serde_json::to_vec(&(&self, body_md))
                .map_err(|e| Error::Validation(e.to_string()))?;
            if payload.len() > 1984 * 1024 {
                return Err(Error::Validation(
                    "页面编排与正文编码后合计限 1984 KiB，请缩短内容或拆分友链分组到其他页面"
                        .into(),
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_keep_one_legacy_body_and_one_application_form() {
        let mut design = PageDesign::default();
        assert!(design.validate(&"x".repeat(512_000)).is_ok());
        design
            .blocks
            .push(PageBlock::Markdown { text: "文".into() });
        assert!(design.validate(&"x".repeat(511_997)).is_ok());
        assert!(design.validate(&"x".repeat(511_998)).is_err());
        design.blocks.push(PageBlock::Body);
        assert!(design.validate("").is_err());
        design.blocks = vec![PageBlock::Applications];
        assert!(design.validate("").is_err());
        design
            .blocks
            .extend([PageBlock::Body, PageBlock::Applications]);
        assert!(design.validate("").is_err());
    }

    #[test]
    fn compositions_fit_back_through_the_editor_after_incremental_updates() {
        let mut design = PageDesign::default();
        let escaped_body = "\u{1}".repeat(512_000);
        assert!(design.validate(&escaped_body).is_ok());
        design.blocks.push(PageBlock::Applications);
        assert!(design.validate(&escaped_body).is_err());

        let link = FriendLink {
            name: "site".into(),
            url: format!("https://example.org/{}", "a".repeat(2000)),
            avatar_url: None,
            description: String::new(),
        };
        let group = PageBlock::Links {
            title: "Sites".into(),
            items: vec![link; 100],
        };
        design.blocks.extend(vec![group; 9]);
        assert!(design.validate("").is_ok());
        let group = design.blocks.last().unwrap().clone();
        design.blocks.push(group);
        assert!(design.validate("").is_err());
    }

    #[test]
    fn links_are_canonical_for_the_editor_and_moderation_queue() {
        let mut link: FriendLink = serde_json::from_str(
            r#"{"name":" 友站 ","url":"HTTPS://Example.test:443","avatar_url":""}"#,
        )
        .unwrap();
        link.normalize().unwrap();
        assert_eq!(link.name, "友站");
        assert_eq!(link.url, "https://example.test/");
        assert!(link.avatar_url.is_none());
        for url in [
            "javascript:noop",
            "//example.test",
            "https://user@example.test",
        ] {
            link.avatar_url = Some(url.into());
            assert!(link.normalize().is_err());
        }
        assert!(action_url_valid("/about"));
        assert!(!action_url_valid("//example.test"));
        assert!(!action_url_valid("/\\example.test"));
    }
}
