use crate::{
    Error, Result,
    dto::{Post, WritePost},
};

const ORIGINAL_LICENSE: &str = "by-nc-sa";
const CURRENT_VERSION: &str = "4.0";

#[derive(PartialEq, Eq)]
pub(crate) struct Attribution {
    pub source_kind: String,
    pub source_author: Option<String>,
    pub source_title: Option<String>,
    pub source_url: Option<String>,
    pub license_code: String,
    pub license_version: Option<String>,
}

impl From<&Post> for Attribution {
    fn from(post: &Post) -> Self {
        Self {
            source_kind: post.source_kind.clone(),
            source_author: post.source_author.clone(),
            source_title: post.source_title.clone(),
            source_url: post.source_url.clone(),
            license_code: post.license_code.clone(),
            license_version: post.license_version.clone(),
        }
    }
}

impl Default for Attribution {
    fn default() -> Self {
        Self {
            source_kind: "original".into(),
            source_author: None,
            source_title: None,
            source_url: None,
            license_code: ORIGINAL_LICENSE.into(),
            license_version: Some(CURRENT_VERSION.into()),
        }
    }
}

impl Attribution {
    /// Merge after locking the article so an older editor can omit these fields.
    pub fn with_changes(&self, input: &WritePost) -> Result<Self> {
        let kind = input.source_kind.as_deref().unwrap_or(&self.source_kind);
        if !matches!(kind, "original" | "reprint" | "translation") {
            return Err(Error::Validation("文章来源类型无效".into()));
        }
        let (author, title, url) = if kind == "original" {
            (None, None, None)
        } else {
            let author = credit(
                input
                    .source_author
                    .as_deref()
                    .or(self.source_author.as_deref()),
            )?
            .ok_or_else(|| Error::Validation("请填写原作者".into()))?;
            let title = credit(
                input
                    .source_title
                    .as_deref()
                    .or(self.source_title.as_deref()),
            )?;
            let url = input
                .source_url
                .as_deref()
                .or(self.source_url.as_deref())
                .and_then(|s| crate::public_url::parse(s.trim()))
                .ok_or_else(|| {
                    Error::Validation(
                        "原文链接须为不含账号密码的完整 HTTP(S) 地址，最多 2048 字节".into(),
                    )
                })?;
            (Some(author), title, Some(url))
        };

        // A change between original and sourced work also changes whose license applies.
        let (default_code, default_version) =
            match (self.source_kind == "original", kind == "original") {
                (true, false) => ("unspecified", CURRENT_VERSION),
                (false, true) => (ORIGINAL_LICENSE, CURRENT_VERSION),
                _ => (
                    self.license_code.as_str(),
                    self.license_version.as_deref().unwrap_or(CURRENT_VERSION),
                ),
            };
        let code = input.license_code.as_deref().unwrap_or(default_code);
        let version = match code {
            "unspecified" => None,
            "by" | "by-sa" | "by-nd" | "by-nc" | "by-nc-sa" | "by-nc-nd" => {
                let version = input.license_version.as_deref().unwrap_or(default_version);
                if !matches!(version, "1.0" | "2.0" | "2.5" | "3.0" | "4.0") {
                    return Err(Error::Validation(
                        "许可版本须为 4.0、3.0、2.5、2.0 或 1.0".into(),
                    ));
                }
                Some(version.to_owned())
            }
            _ => return Err(Error::Validation("文章许可协议无效".into())),
        };
        Ok(Self {
            source_kind: kind.to_owned(),
            source_author: author,
            source_title: title,
            source_url: url,
            license_code: code.to_owned(),
            license_version: version,
        })
    }
}

fn credit(value: Option<&str>) -> Result<Option<String>> {
    let value = value.map(str::trim).filter(|s| !s.is_empty());
    if value.is_some_and(|s| s.chars().count() > 200) {
        return Err(Error::Validation("原作者和原文标题各限 200 字".into()));
    }
    Ok(value.map(str::to_owned))
}
