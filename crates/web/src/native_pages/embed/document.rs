//! Build the opaque-origin document that hosts one standalone page embed.
//!
//! The document is returned as an iframe `srcdoc`; Axum HTML-escapes the whole
//! string as an attribute value. Authored HTML/CSS/JavaScript only ever appear
//! as text inside this document, never in the parent page.

use base64::{Engine, engine::general_purpose::STANDARD};
use uuid::Uuid;

const STYLES: &str = ":root{color-scheme:light dark}body{font:1rem/1.5 system-ui,sans-serif;overflow-wrap:anywhere}img,video{max-width:100%;height:auto}\n";
/// Sanctioned same-site copies of the TypeScript compiler's Apache-2.0 licence
/// and third-party notices (`web/public/licenses/`).
pub(crate) const COMPILER_LICENSE: &str = "/licenses/typescript.txt";
pub(crate) const COMPILER_NOTICES: &str = "/licenses/typescript-third-party.txt";

pub(super) fn render(html: &str, css: &str, script: &str) -> String {
    let nonce = STANDARD.encode(Uuid::new_v4().as_bytes());
    let script_tag = if script.is_empty() {
        String::new()
    } else {
        format!(
            r#"<script type="module" nonce="{nonce}" src="data:text/javascript;base64,{}"></script>"#,
            STANDARD.encode(script)
        )
    };
    let styles = format!("{STYLES}{css}");
    let policy = format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'unsafe-inline' data:; img-src data: https:; font-src data: https:; media-src data: https:; base-uri 'none'; form-action 'none'"
    );
    format!(
        r#"<!doctype html><html lang="zh-CN"><head>
    <meta charset="utf-8">
    <meta http-equiv="Content-Security-Policy" content="{policy}">
    <meta name="referrer" content="no-referrer">
    <meta name="viewport" content="width=device-width,initial-scale=1">
    <link rel="license" href="{COMPILER_LICENSE}">
    <link rel="license" href="{COMPILER_NOTICES}">
    <link rel="stylesheet" href="data:text/css;base64,{}">
    </head><body>{html}{script_tag}</body></html>"#,
        STANDARD.encode(styles)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_keeps_the_csp_nonce_and_base64_payloads() {
        let document = render(
            "<output></output>",
            "output{color:teal}",
            "const value = 1;",
        );
        let nonce = document
            .split("script-src 'nonce-")
            .nth(1)
            .and_then(|rest| rest.split('\'').next())
            .expect("CSP nonce");
        assert!(document.contains(&format!(r#"<script type="module" nonce="{nonce}""#)));
        assert!(document.contains("default-src 'none'"));
        assert_eq!(document.matches(r#"rel="license""#).count(), 2);
        assert!(document.contains(r#"rel="license" href="/licenses/typescript.txt""#));
        assert!(document.contains(r#"rel="license" href="/licenses/typescript-third-party.txt""#));
        assert!(document.contains("<output></output>"));
        assert!(document.contains("data:text/javascript;base64,"));
        assert!(document.contains("data:text/css;base64,"));
    }

    #[test]
    fn empty_typescript_keeps_the_nonce_but_omits_the_script() {
        let document = render("<p>hi</p>", "", "");
        assert!(document.contains("<p>hi</p>"));
        assert!(!document.contains(r#"<script type="module""#));
        assert!(document.contains("script-src 'nonce-"));
    }

    #[test]
    fn every_document_gets_a_fresh_nonce() {
        assert_ne!(render("", "", ""), render("", "", ""));
    }
}
