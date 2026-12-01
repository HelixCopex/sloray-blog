//! 自包含 HTML：安装、登录与直接访问 API 回环端口的救急设置；公网设置使用 Astro。
//!
//! 刻意**不引入模板引擎**：这些页面的动态内容很少，
//! 而"少一个依赖"在部署到小 VPS 的场景下是实打实的好处（也更少一处供应链风险）。
//!
//! 代价是必须手动转义，所以约定：
//! **一切进入 HTML 的动态值都必须经过 [`escape`]**，没有例外。
//! 这条约定由模块末尾的测试守护。
//!
//! 为什么不用 Astro 渲染这几页：setup 发生在"还没有数据库、也可能还没配
//! Nginx/域名/TLS"的时刻，此时唯一确定可用的进程就是 API 自己。
//! 把它做成零依赖的自包含页面，才谈得上"打开 http://<ip>:8080/setup 就能配"。

use base64::{Engine, engine::general_purpose::STANDARD};
use std::sync::LazyLock;

// These pages also run directly from the API binary, without Astro's asset server.
static LATIN_FONT_CSS: LazyLock<String> = LazyLock::new(|| {
    let bytes = include_bytes!("../../../web/src/assets/plus-jakarta-sans-latin.woff2");
    let css = include_str!("../../../web/src/styles/latin-font.css").replace(
        "../assets/plus-jakarta-sans-latin.woff2",
        &format!("data:font/woff2;base64,{}", STANDARD.encode(bytes)),
    );
    let license = include_str!("../../../web/public/licenses/plus-jakarta-sans.txt");
    format!("/* {license} */\n{css}")
});

static ENCODED_FAVICON: LazyLock<String> = LazyLock::new(|| {
    // data URL 的空格用 %20，表单编码的 + 会被 SVG 解析成字面字符。
    url::form_urlencoded::byte_serialize(include_bytes!("../../../web/public/favicon.svg"))
        .collect::<String>()
        .replace('+', "%20")
});

/// 把任意字符串安全地放进 HTML 文本节点或双引号属性值里。
///
/// 单引号也一并转义：很多属性坑（例如某天有人写成 `attr='...'`）
/// 都是因为只转义了双引号。
pub fn escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 16);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// 提示条。`kind` 只允许 "ok" / "warn" / "err"，其余一律当 err 处理，
/// 避免调用方把用户输入当 class 名塞进来。
pub fn notice(kind: &str, message: &str) -> String {
    let kind = match kind {
        "ok" | "warn" | "err" => kind,
        _ => "err",
    };
    format!(r#"<p class="notice {kind}">{}</p>"#, escape(message))
}

/// 页面外壳。样式内联：setup 阶段可能还没有任何静态资源路由，
/// 页面必须自己就能看。
pub fn page(title: &str, body: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex, nofollow">
<meta name="description" content="{title} · sloray-blog 站点管理。">
<link rel="icon" href="data:image/svg+xml,{favicon}">
<title>{title}</title>
<script>try {{ const appearance = localStorage.getItem('sloray-appearance'); if (appearance === 'light' || appearance === 'dark') document.documentElement.dataset.appearance = appearance; }} catch {{}}</script>
<style>{latin_font}
{css}
{toast_css}
{loader_css}
{forms_css}
</style>
</head>
<body>{loader}<script>{loader_script}</script>
{icons}<a class="skip-link" href='#content'>跳到内容</a><main id="content" tabindex="-1">
{body}
</main>
<footer>sloray-blog · <code>{version}</code></footer>
<script>{toast_script}</script>
<script>const dock = document.querySelector('.settings-dock'); if (dock) {{ const compact = matchMedia('(max-width: 999px)'); const sync = () => {{ dock.open = !compact.matches; }}; sync(); compact.addEventListener('change', sync); }}</script>
<script type="module">{scroll_script}
document.querySelector('.skip-link').addEventListener('click', event => {{
  if (event.defaultPrevented || event.button || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
  event.preventDefault();
  const target = document.getElementById('content');
  void scrollFragment(target, () => {{ location.hash = 'content'; target.focus({{ preventScroll: true }}); }});
}});
</script>
</body></html>"#,
        favicon = ENCODED_FAVICON.as_str(),
        latin_font = LATIN_FONT_CSS.as_str(),
        css = include_str!("../../../web/src/styles/material.css"),
        icons = include_str!("../../../web/src/assets/material-icons.svg"),
        toast_css = include_str!("../../../web/src/styles/toasts.css"),
        loader = include_str!("../../../web/src/assets/page-loader.html"),
        loader_css = include_str!("../../../web/src/styles/page-loader.css"),
        loader_script = include_str!("../../../web/src/lib/page-loader.js"),
        forms_css = include_str!("../../../web/src/styles/forms.css"),
        scroll_script = include_str!("../../../web/src/lib/scroll-motion.js"),
        toast_script = include_str!("../../../web/src/lib/toast-runtime.js"),
        title = escape(title),
        body = body,
        version = env!("CARGO_PKG_VERSION"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_pages_embed_the_woff2_font() {
        let html = page("登录", "");
        assert!(html.contains("url(\"data:font/woff2;base64,d09GMg"));
        assert!(!html.contains("../assets/plus-jakarta-sans-latin.woff2"));
    }

    #[test]
    fn escapes_all_five_dangerous_characters() {
        assert_eq!(
            escape(r#"<script>"x" & 'y'</script>"#),
            "&lt;script&gt;&quot;x&quot; &amp; &#39;y&#39;&lt;/script&gt;"
        );
    }

    #[test]
    fn escape_is_not_double_applied_to_plain_text() {
        assert_eq!(escape("普通文本 abc 123"), "普通文本 abc 123");
    }

    #[test]
    fn attribute_injection_is_neutralised() {
        // 这是最典型的一类攻击：把值塞进 value="..." 时闭合引号。
        let evil = r#"" autofocus onfocus="alert(1)"#;
        let rendered = escape(evil);
        assert!(!rendered.contains('"'), "转义后不应再出现裸双引号");
        assert!(rendered.contains("&quot;"));
    }

    #[test]
    fn notice_rejects_arbitrary_class_names() {
        // 调用方不能借 kind 注入 class 或标签。
        let rendered = notice(r#"x" onclick="evil()"#, "hi");
        assert!(rendered.contains(r#"class="notice err""#));
    }
}
