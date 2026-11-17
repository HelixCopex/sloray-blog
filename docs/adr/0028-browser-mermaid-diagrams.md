# ADR-0028：在阅读端隔离渲染 Mermaid

- 状态：已接受（源码展示方式 Superseded by ADR-0038）
- 日期：2026-11-15

文章、独立页面和后台编辑器需要显示作者在 Markdown 围栏内绘制的图。图表可以包含未公开的
草稿文字。公开页依赖可缓存的 SSR 正文，后台预览复用同一份清洗结果，窄屏读者也需要能读清节点。

1. Postgres 中的 `body_md` 保存 Mermaid 源码。共用 Markdown 管线仅将清洗后的
   `language-mermaid` 代码块包进原生源码折叠区。首次响应就能读到代码；渲染成功后默认收起，
   语法错误或禁用脚本时仍可阅读和复制。
2. 浏览器在图表接近视口时加载随站点分发的官方 `@mermaid-js/tiny` 图表引擎。
   Tiny 使用 Dagre 布局，支持流程图和时序图等常用图形。它省略了 mindmap、architecture、
   KaTeX 和完整包自带的 ELK 引擎，减少每次首次绘图的下载和执行开销。
3. 每幅图在带 `allow-scripts` 的独立沙盒 iframe 内绘制，不授予同源权限。页面从同源地址
   读取一次引擎，通过消息将引擎文件与图表源码分别传给沙盒。Mermaid 使用 strict 模式。帧的 CSP 只允许应用提供的
   脚本，限制表单、连接和外部内容。正文、草稿和作者提供的 SVG/CSS 均无需发送给第三方服务。
4. 图表使用当前主题的表面色、轮廓色和文字色。宽图在自身区域滚动，SVG 保留作者提供的
   `accTitle` / `accDescr`。离开页面或替换预览会释放旧的渲染实例。

升级时通过锁文件固定实际发布包，并回归公开页与后台预览的成图、源码回退、页面切换和深浅色。
构建包保留原始 Mermaid 脚本及 MIT 许可证，随包第三方归属文本放在站点 `/licenses/mermaid-third-party.txt`。
回滚二进制与 Web 构建后，已保存的 Mermaid 围栏仍可作为普通 Markdown 代码块阅读。

[GitHub 上的 Mermaid 语法](https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/creating-diagrams)
与 [Mermaid 官方 Tiny 构建说明](https://mermaid.js.org/config/usage.html#tiny-mermaid)。
