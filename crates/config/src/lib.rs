//! 配置 crate。
//!
//! 职责：把配置从"内置默认值 → 运行时配置文件 → `SLORAY_*` 环境变量"三层装配起来，
//! 校验它，并能把它**原子地**写回磁盘。
//!
//! 不依赖任何其它内部 crate —— 这是刻意的：配置是所有东西的最底层，
//! 一旦它开始依赖别的东西，循环依赖就会立刻出现。

#![forbid(unsafe_code)]

pub mod atomic;
pub mod config;

pub use config::{
    Config, DEFAULT_CONFIG_FILE, Environment, GithubOAuthConfig, LogFormat, S3Config,
};

/// 把数据库连接串里的密码换成 `***`，用于展示给用户看。
///
/// 设置页要显示"当前连的是哪个库"，但**绝不能在页面里回显密码** ——
/// 那会让任何一次截屏、录屏、浏览器自动填充都变成凭据泄漏。
pub fn mask_database_url(url: &str) -> String {
    let Ok(mut parsed) = url::Url::parse(url) else {
        return "***".to_owned();
    };
    if !matches!(parsed.scheme(), "postgres" | "postgresql") || parsed.cannot_be_a_base() {
        return "***".to_owned();
    }
    // 连接选项也可携带 password、证书路径等私密值，展示时仅保留目标地址。
    parsed.set_query(None);
    parsed.set_fragment(None);
    if parsed.password().is_some() && parsed.set_password(Some("***")).is_err() {
        return "***".to_owned();
    }
    parsed.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_password_but_keeps_the_rest_recognisable() {
        let masked = mask_database_url("postgres://sloray:s3cret@127.0.0.1:5432/blog");
        assert_eq!(masked, "postgres://sloray:***@127.0.0.1:5432/blog");
        assert!(!masked.contains("s3cret"), "密码绝不能出现在展示串里");
    }

    #[test]
    fn mask_handles_password_containing_at_and_colon() {
        let masked = mask_database_url("postgres://u:p@ss:w0rd@host:5432/db");
        assert_eq!(masked, "postgres://u:***@host:5432/db");
    }

    #[test]
    fn mask_omits_private_connection_options_with_or_without_userinfo() {
        assert_eq!(
            mask_database_url("postgresql://host/db?password=private#fragment"),
            "postgresql://host/db"
        );
        assert_eq!(
            mask_database_url("postgres://u:p@host/db?password=other@value"),
            "postgres://u:***@host/db"
        );
    }

    #[test]
    fn mask_is_total_for_garbage_input() {
        assert_eq!(mask_database_url("not a url"), "***");
        assert_eq!(
            mask_database_url("postgres://host/db"),
            "postgres://host/db"
        );
    }
}
