# ADR-0076　用 Rust 渲染器替换 Node 运行时

- 状态　已接受（分阶段实施中）
- 日期　2026-12-06
- 取代 [ADR-0072](0072-axum-pages-and-direct-static-assets.md) 与 [ADR-0073](0073-embed-compiler-without-astro-http.md) 中「保留私有 Node 子进程」的部分

## 背景

[ADR-0072](0072-axum-pages-and-direct-static-assets.md) 让 Axum 接管全部动态页面后，Astro 只剩构建期职责。
但运行时仍有两处 Node 依赖：

| 位置 | 职责 | 触发频率 |
|---|---|---|
| `web/dist/server/render-worker.mjs` | Markdown → 成品 v1（文章、页面、评论） | 每次保存与发布 |
| `web/dist/server/embed-worker.mjs` | TypeScript 转译与编辑器预览 | 每次独立页面预览 |

`crates/web/src/native_start.rs` 把这两个文件列为**启动必备**，缺一个就拒绝启动；
`deploy/cd/package-release.sh` 因此必须下载 Node 26.13.1 与 pnpm 12.9.1 并随包分发。

这带来三个具体成本：

1. **发布包体积与供应链面**：读者只需要一个静态链接的二进制，却附带完整 JS 运行时。
   Node 与 pnpm 各自有独立的 CVE 流，却都成了运行前置条件。
2. **运行期故障面**：`src/render_process.rs:25` 与 `crates/web/src/native_pages/embed.rs:281`
   各要拉起子进程。子进程崩溃、超时、版本漂移都是本项目独有的失败模式，
   需要租约、重试与代际核对来兜底（ADR-0068 第 2 条）。
3. **部署拓扑**：`systemd` 单元要为一个 JS 运行时留出路径与权限。

## 决定

分三阶段把 Markdown 渲染与 TypeScript 转译迁入 Rust，**保持成品格式 1 不变**，
Node 在迁移期间保留为可回滚的旧渲染器。

### 阶段划分

1. **评论**（先做）。`web/src/lib/comment-markdown.ts` 是一个封闭的白名单渲染器：
   只有 16 个节点类型能产生标记，无图片管线、无高亮、无数学公式、无 Mermaid。
   输出面最小，且已有 `docs/verification.md` 记录的语料。先做它能以最低风险
   打通「Rust 渲染器 + 成品写入 + 影子对照」的整条链路。
2. **页面**。保留设计区块索引与 `page:{i+1}:` 锚点前缀，逐区块复用缓存。
3. **文章**。风险最高：Shiki `css-variables` 的逐 token 标记、KaTeX MathML、
   GFM alerts 的中文标签与 SVG 图标、脚注 DOM、Mermaid 占位指纹、
   相册与媒体槽位、编辑器源码位置，全部要逐字节对齐。

### 硬约束

- **成品格式 1 不变**。格式 1 已经存了正确的稳定边界（HTML 字符串 + 带类型的媒体槽
  + 分节标记 + 标题），困难在渲染器对齐，不在 JSON 外壳。新增格式 2 只会同时
  引入两个变量，让对照失去意义。
- **影子对照**。Rust 渲染器先以候选渲染器版本产出，与 Node 输出逐条比对；
  语义 JSON 差异为零、HTML 差异仅为已批准的白名单项（属性顺序、MathML 注解空白）
  才允许切换。切换后 Node 与上一代成品保留一个版本用于回滚。
- **渲染器指纹继续版本化**。当前指纹是渲染器源码与配置的 SHA-256
  （`web/integrations/server-artifacts.mjs:55-72`）；换实现后仍按同一规则计算，
  使成品与渲染器版本的对应关系不变。

### 实施顺序与验收

每一步都必须先满足上一阶段的全部门禁，再进入下一阶段。切换一个 kind 时，
该 kind 的影子差异必须为零，其余 kind 继续走 Node。

## 代价

- 新增约 1,500–2,500 行 Rust 渲染器（按 500 行上限拆分）、约 150–300 行运行时接线、
  约 500–1,000 行金标语料测试。
- 需要新增依赖：Markdown 解析、语法高亮、数学公式、HTML 清洗。
  `cargo deny` 的许可证与公告检查是准入门槛，不是事后补办。
- 迁移期间两套渲染器并存，成品表要能同时容纳两个渲染器版本的输出。

## 不做什么

- **不做服务端 Mermaid 预渲染**。[KI-0006](../known-issues.md) 已确认：发布包没有浏览器，
  而 Dagre 布局依赖真实字体度量，纯 Node 算出的 `viewBox` 会明显错误。
  Mermaid 继续在浏览器端渲染。
- **不引入无头浏览器**。那是部署拓扑变更，且会让发布包重新背上比 Node 更重的依赖。

## 当前进展

- 可行性研究已完成，报告在 `.dev-cache/markdown-spike/report.md`，含逐项能力对照、
  风险排序、两套迁移策略的取舍与原型输出（`sample-rust.html`、`sample-comrak.html`）。
- 结论：`pulldown-cmark` 0.13.6 覆盖 CommonMark/GFM 事件流，但**不做**裸 URL 自动链接；
  `comrak` 的 GFM 输出更接近站点现状。`katex-rs` 0.4.0 的 MathML 在 7 个样本中
  有 6 个逐字节一致。`syntect` 无法复现 Shiki 的作用域边界，需要自建映射。
- 渲染器本体尚未开始实现。本 ADR 记录的是决定与顺序，不是已完成的迁移。
