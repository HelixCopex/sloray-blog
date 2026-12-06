//! 评论渲染器的金标语料：每一条都是 `web/src/lib/comment-markdown.ts` 的真实输出。
//!
//! 语料由 TypeScript 版本生成后固化，Rust 实现必须逐字节复现。
//! 新增条目请先用 `node --experimental-strip-types` 跑一遍 TypeScript 版本，
//! 不要凭印象手写期望值 —— 那样测试只会证明实现与自己一致。

/// `(Markdown 源, TypeScript 渲染器的输出)`
pub const GOLDEN: &[(&str, &str)] = &[
    (
        "你好，这是一条普通评论。\n第一行\n第二行\n\n两个段落。\n\n**加粗** 和 *斜体* 和 `行内代码`。\n\n- 项目一\n- 项目二\n  - 嵌套\n\n1. 有序\n2. 第二\n\n> 引用一段话\n> 第二行\n\n```rust\nfn main() {\n    println!(\"hi\");\n}\n```\n\n```text\na\nb\n```\n\n# 标题会被降级\n\n[正常链接](https://example.com/path?a=1&b=2)\n[危险链接](javascript:alert(1))\n[相对链接](/admin)\n[凭据链接](https://user:pass@evil.test/)\n[协议相对](//evil.test/x)\n\n![图片说明](https://example.com/a.png)\n<img src=x onerror=alert(1)>\n<script>alert(1)</script>\n\n~~删除线~~ 不应生效\n\n| 表格 | 不生效 |\n| --- | --- |\n| a | b |\n\n一个 & 符号，小于号 <，大于号 >，引号 \"。\n\n结尾没有换行\n",
        "<p>你好，这是一条普通评论。<br>第一行<br>第二行</p><p>两个段落。</p><p><strong>加粗</strong> 和 <em>斜体</em> 和 <code>行内代码</code>。</p><ul><li><p>项目一</p></li><li><p>项目二</p><ul><li><p>嵌套</p></li></ul></li></ul><ol><li><p>有序</p></li><li><p>第二</p></li></ol><blockquote><p>引用一段话<br>第二行</p></blockquote><pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\">fn main() {</span>\n<span class=\"line\">    println!(&quot;hi&quot;);</span>\n<span class=\"line\">}</span></code></pre><pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\">a</span>\n<span class=\"line\">b</span></code></pre><p>标题会被降级</p><p><a href=\"https://example.com/path?a=1&amp;b=2\" rel=\"ugc nofollow noreferrer\">正常链接</a><br>危险链接<br>相对链接<br>凭据链接<br>协议相对</p><p>图片说明<br>&lt;img src=x onerror=alert(1)&gt;</p>&lt;script&gt;alert(1)&lt;/script&gt;<p>~~删除线~~ 不应生效</p><p>| 表格 | 不生效 |<br>| --- | --- |<br>| a | b |</p><p>一个 &amp; 符号，小于号 &lt;，大于号 &gt;，引号 &quot;。</p><p>结尾没有换行</p>",
    ),
    (
        "你好，这是一条普通评论。\n第一行\n第二行",
        "<p>你好，这是一条普通评论。<br>第一行<br>第二行</p>",
    ),
    ("两个段落。", "<p>两个段落。</p>"),
    (
        "**加粗** 和 *斜体* 和 `行内代码`。",
        "<p><strong>加粗</strong> 和 <em>斜体</em> 和 <code>行内代码</code>。</p>",
    ),
    (
        "- 项目一\n- 项目二\n  - 嵌套",
        "<ul><li><p>项目一</p></li><li><p>项目二</p><ul><li><p>嵌套</p></li></ul></li></ul>",
    ),
    (
        "1. 有序\n2. 第二",
        "<ol><li><p>有序</p></li><li><p>第二</p></li></ol>",
    ),
    (
        "> 引用一段话\n> 第二行",
        "<blockquote><p>引用一段话<br>第二行</p></blockquote>",
    ),
    (
        "```rust\nfn main() {\n    println!(\"hi\");\n}\n```",
        "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\">fn main() {</span>\n<span class=\"line\">    println!(&quot;hi&quot;);</span>\n<span class=\"line\">}</span></code></pre>",
    ),
    (
        "```text\na\nb\n```",
        "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\">a</span>\n<span class=\"line\">b</span></code></pre>",
    ),
    ("# 标题会被降级", "<p>标题会被降级</p>"),
    (
        "[正常链接](https://example.com/path?a=1&b=2)\n[危险链接](javascript:alert(1))\n[相对链接](/admin)\n[凭据链接](https://user:pass@evil.test/)\n[协议相对](//evil.test/x)",
        "<p><a href=\"https://example.com/path?a=1&amp;b=2\" rel=\"ugc nofollow noreferrer\">正常链接</a><br>危险链接<br>相对链接<br>凭据链接<br>协议相对</p>",
    ),
    (
        "![图片说明](https://example.com/a.png)\n<img src=x onerror=alert(1)>\n<script>alert(1)</script>",
        "<p>图片说明<br>&lt;img src=x onerror=alert(1)&gt;</p>&lt;script&gt;alert(1)&lt;/script&gt;",
    ),
    ("~~删除线~~ 不应生效", "<p>~~删除线~~ 不应生效</p>"),
    (
        "| 表格 | 不生效 |\n| --- | --- |\n| a | b |",
        "<p>| 表格 | 不生效 |<br>| --- | --- |<br>| a | b |</p>",
    ),
    (
        "一个 & 符号，小于号 <，大于号 >，引号 \"。",
        "<p>一个 &amp; 符号，小于号 &lt;，大于号 &gt;，引号 &quot;。</p>",
    ),
    ("结尾没有换行\n", "<p>结尾没有换行</p>"),
    (
        "你好，这是一条普通评论。",
        "<p>你好，这是一条普通评论。</p>",
    ),
    ("第一行", "<p>第一行</p>"),
    ("第二行", "<p>第二行</p>"),
    ("两个段落。", "<p>两个段落。</p>"),
    (
        "**加粗** 和 *斜体* 和 `行内代码`。",
        "<p><strong>加粗</strong> 和 <em>斜体</em> 和 <code>行内代码</code>。</p>",
    ),
    ("- 项目一", "<ul><li><p>项目一</p></li></ul>"),
    ("- 项目二", "<ul><li><p>项目二</p></li></ul>"),
    ("  - 嵌套", "<ul><li><p>嵌套</p></li></ul>"),
    ("1. 有序", "<ol><li><p>有序</p></li></ol>"),
    ("2. 第二", "<ol><li><p>第二</p></li></ol>"),
    ("> 引用一段话", "<blockquote><p>引用一段话</p></blockquote>"),
    ("> 第二行", "<blockquote><p>第二行</p></blockquote>"),
    (
        "```rust",
        "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\"></span></code></pre>",
    ),
    ("fn main() {", "<p>fn main() {</p>"),
    (
        "    println!(\"hi\");",
        "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\">println!(&quot;hi&quot;);</span></code></pre>",
    ),
    ("}", "<p>}</p>"),
    (
        "```",
        "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\"></span></code></pre>",
    ),
    (
        "```text",
        "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\"></span></code></pre>",
    ),
    ("a", "<p>a</p>"),
    ("b", "<p>b</p>"),
    (
        "```",
        "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\"></span></code></pre>",
    ),
    ("# 标题会被降级", "<p>标题会被降级</p>"),
    (
        "[正常链接](https://example.com/path?a=1&b=2)",
        "<p><a href=\"https://example.com/path?a=1&amp;b=2\" rel=\"ugc nofollow noreferrer\">正常链接</a></p>",
    ),
    ("[危险链接](javascript:alert(1))", "<p>危险链接</p>"),
    ("[相对链接](/admin)", "<p>相对链接</p>"),
    (
        "[凭据链接](https://user:pass@evil.test/)",
        "<p>凭据链接</p>",
    ),
    ("[协议相对](//evil.test/x)", "<p>协议相对</p>"),
    ("![图片说明](https://example.com/a.png)", "<p>图片说明</p>"),
    (
        "<img src=x onerror=alert(1)>",
        "&lt;img src=x onerror=alert(1)&gt;",
    ),
    (
        "<script>alert(1)</script>",
        "&lt;script&gt;alert(1)&lt;/script&gt;",
    ),
    ("~~删除线~~ 不应生效", "<p>~~删除线~~ 不应生效</p>"),
    ("| 表格 | 不生效 |", "<p>| 表格 | 不生效 |</p>"),
    ("| --- | --- |", "<p>| --- | --- |</p>"),
    ("| a | b |", "<p>| a | b |</p>"),
    (
        "一个 & 符号，小于号 <，大于号 >，引号 \"。",
        "<p>一个 &amp; 符号，小于号 &lt;，大于号 &gt;，引号 &quot;。</p>",
    ),
    ("结尾没有换行", "<p>结尾没有换行</p>"),
    ("", ""),
    (" ", ""),
    ("\n", ""),
    ("\n\n\n", ""),
    ("单个字", "<p>单个字</p>"),
    ("a", "<p>a</p>"),
    ("。", "<p>。</p>"),
    ("&amp;", "<p>&amp;</p>"),
    ("&#65;", "<p>A</p>"),
    ("&nbsp;", "<p> </p>"),
    ("a<b", "<p>a&lt;b</p>"),
    ("a>b", "<p>a&gt;b</p>"),
    ("a\"b", "<p>a&quot;b</p>"),
    ("a'b", "<p>a'b</p>"),
    (
        "`code with <tag>`",
        "<p><code>code with &lt;tag&gt;</code></p>",
    ),
    ("`a\nb`", "<p><code>a\nb</code></p>"),
    ("***粗斜***", "<p><em><strong>粗斜</strong></em></p>"),
    ("**a *b* c**", "<p><strong>a <em>b</em> c</strong></p>"),
    (
        "> 引用\n>\n> 第二段",
        "<blockquote><p>引用</p><p>第二段</p></blockquote>",
    ),
    (
        "> > 嵌套引用",
        "<blockquote><blockquote><p>嵌套引用</p></blockquote></blockquote>",
    ),
    (
        "- 一\n\n- 二",
        "<ul><li><p>一</p></li><li><p>二</p></li></ul>",
    ),
    (
        "1. 一\n\n2. 二",
        "<ol><li><p>一</p></li><li><p>二</p></li></ol>",
    ),
    (
        "- 一\n  - 二\n    - 三",
        "<ul><li><p>一</p><ul><li><p>二</p><ul><li><p>三</p></li></ul></li></ul></li></ul>",
    ),
    ("- [ ] 任务", "<ul><li><p>[ ] 任务</p></li></ul>"),
    ("- [x] 完成", "<ul><li><p>[x] 完成</p></li></ul>"),
    (
        "```\n\n```",
        "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\"></span></code></pre>",
    ),
    (
        "```\n  indented\n```",
        "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\">  indented</span></code></pre>",
    ),
    (
        "    indented code block",
        "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\">indented code block</span></code></pre>",
    ),
    ("***", ""),
    ("---", ""),
    ("___", ""),
    (
        "[链接](https://例子.测试/路径)",
        "<p><a href=\"https://xn--fsqu00a.xn--0zwm56d/%E8%B7%AF%E5%BE%84\" rel=\"ugc nofollow noreferrer\">链接</a></p>",
    ),
    (
        "[链接](HTTPS://EXAMPLE.COM)",
        "<p><a href=\"https://example.com/\" rel=\"ugc nofollow noreferrer\">链接</a></p>",
    ),
    (
        "[链接](https://example.com) 后文",
        "<p><a href=\"https://example.com/\" rel=\"ugc nofollow noreferrer\">链接</a> 后文</p>",
    ),
    (
        "[a](https://a.test) [b](https://b.test)",
        "<p><a href=\"https://a.test/\" rel=\"ugc nofollow noreferrer\">a</a> <a href=\"https://b.test/\" rel=\"ugc nofollow noreferrer\">b</a></p>",
    ),
    (
        "文字[链接](https://x.test)文字",
        "<p>文字<a href=\"https://x.test/\" rel=\"ugc nofollow noreferrer\">链接</a>文字</p>",
    ),
    ("![alt](https://x.test/a.png)", "<p>alt</p>"),
    ("![alt](/relative.png)", "<p>alt</p>"),
    (
        "![a](https://x.test/1.png)![b](https://x.test/2.png)",
        "<p>ab</p>",
    ),
    ("\\*转义\\*", "<p>*转义*</p>"),
    ("\\\\", "<p>\\</p>"),
    ("\\`", "<p>`</p>"),
    ("emoji 🎉 和中文", "<p>emoji 🎉 和中文</p>"),
    ("line1  \nline2", "<p>line1<br>line2</p>"),
    ("line1\\\nline2", "<p>line1<br>line2</p>"),
    ("<!-- 注释 -->", "&lt;!-- 注释 --&gt;"),
    ("<?php echo 1; ?>", "&lt;?php echo 1; ?&gt;"),
    ("<div>\n内容\n</div>", "&lt;div&gt;\n内容\n&lt;/div&gt;"),
    (
        "文字 <span>行内</span> 文字",
        "<p>文字 &lt;span&gt;行内&lt;/span&gt; 文字</p>",
    ),
    ("# H1\n## H2\n### H3", "<p>H1</p><p>H2</p><p>H3</p>"),
    ("####### 七个井号", "<p>####### 七个井号</p>"),
    ("| a |\n| - |\n| 1 |", "<p>| a |<br>| - |<br>| 1 |</p>"),
    ("~~x~~ **y**", "<p>~~x~~ <strong>y</strong></p>"),
    (
        "https://bare.example.com",
        "<p>https://bare.example.com</p>",
    ),
    ("www.example.com", "<p>www.example.com</p>"),
    ("user@example.com", "<p>user@example.com</p>"),
    (
        "1. a\n2. b\n\n- c\n- d",
        "<ol><li><p>a</p></li><li><p>b</p></li></ol><ul><li><p>c</p></li><li><p>d</p></li></ul>",
    ),
    (
        "> - 列表在引用里",
        "<blockquote><ul><li><p>列表在引用里</p></li></ul></blockquote>",
    ),
    (
        "```js\nconst a = '<b>';\n```",
        "<pre><code class=\"numbered-code\" style=\"--line-number-width:1ch\"><span class=\"line\">const a = '&lt;b&gt;';</span></code></pre>",
    ),
    (
        "```\nline1\nline2\nline3\nline4\nline5\nline6\nline7\nline8\nline9\nline10\n```",
        "<pre><code class=\"numbered-code\" style=\"--line-number-width:2ch\"><span class=\"line\">line1</span>\n<span class=\"line\">line2</span>\n<span class=\"line\">line3</span>\n<span class=\"line\">line4</span>\n<span class=\"line\">line5</span>\n<span class=\"line\">line6</span>\n<span class=\"line\">line7</span>\n<span class=\"line\">line8</span>\n<span class=\"line\">line9</span>\n<span class=\"line\">line10</span></code></pre>",
    ),
];
