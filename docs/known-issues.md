# 已知问题

本文件记录尚未解决的问题、当前的处理决定和后续复查条件。记录问题不等于相关检查已通过。
提交和发布时仍须披露实际门禁结果。

## KI-0001：Chrono 已停止维护

- **状态**：已知，暂时保留使用。2026-11-18，项目维护者决定暂不替换。维护者随后明确批准，在 `deny.toml` 中只豁免 `RUSTSEC-2026-0543`。
- **公告**：[RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) 的类型为 `unmaintained`（停止维护）。公告日期为 2026-09-14。该公告未列出已修复版本，建议的替代库为 Jiff 或 time。
- **当前使用**：项目仍使用 Chrono 0.4.45 和 SeaORM / sea-orm-migration 2.0.4。项目继续保留现有的时间类型、序列化格式和依赖配置。
- **影响**：豁免前，本地依赖检查的实际输出为 `advisories FAILED, bans ok, licenses ok, sources ok`。此豁免接受当前的停止维护风险。它不表示 Chrono 恢复维护，也不豁免其它公告、许可证、来源或禁用依赖检查。
- **豁免后验证**：2026-11-18，实际执行完整的 workspace / all-features / locked 依赖门禁，输出为 `advisories ok, bans ok, licenses ok, sources ok`。详见[验证记录](verification.md)。

截至 2026-11-18，SeaORM 上游的 [Jiff 支持 PR #3018](https://github.com/SeaQL/sea-orm/pull/3018) 已经合并。但最新正式版仍是 [2.0.4](https://github.com/SeaQL/sea-orm/releases/tag/2.0.4)，尚未包含该支持。`sea-orm-migration` 启用 SeaORM 默认特性、间接带入 Chrono 的问题见 [Issue #3271](https://github.com/SeaQL/sea-orm/issues/3271)。当时该 Issue 仍开放，且没有维护者回复。应用侧单独改为 `with-time`，无法从完整依赖树中移除 Chrono。

**复查与移除条件**：上游发布相关修复，或维护者决定启动替换时，重新评估。届时先验证完整 workspace 依赖树是否仍引入 Chrono。再验证 PostgreSQL 时间映射、RFC3339 JSON 和分页游标的兼容性。完整依赖树移除 Chrono 后，删除此豁免。最后重跑 `cargo deny check` 和完整提交门禁，并更新本条状态。

## KI-0002：CodeQL `rust/hard-coded-cryptographic-value`（测试夹具误报）

- **状态**：已知误报，已用 `.github/codeql/codeql-config.yml` 精确排除该查询。
- **现象**：`crates/auth/src/lib.rs` 的 `#[cfg(test)] mod tests` 中，`hash_password`、`verify_password`、`validate_password` 收到的弱口令字面量（如 `admin`、`password`、`correct horse battery staple`）被报为“硬编码密码”。CodeQL 的 Rust 提取器不评估 `cfg` 属性，无法区分测试代码与生产代码。
- **判断**：这些是测试输入，不是生产凭据。生产代码的口令散列统一用 argon2id（`hash_password`），会话令牌由随机 UUID 生成，没有真正硬编码的密钥或口令。
- **影响**：排除只针对该查询，其余默认安全查询照常运行。代价是：若将来在**生产代码**里真的硬编码了密钥，此查询不会再提示，提交评审需人工留意。
- **复查与移除条件**：CodeQL 的 Rust 提取器能识别 `#[cfg(test)]`，或上游提供按测试路径过滤的机制时，移除该排除并改回默认扫描。

## KI-0003：CodeQL `rust/unsafe-deserialization`（有界且已校验的解析）

- **状态**：已知可接受风险，已用 `.github/codeql/codeql-config.yml` 精确排除该查询。
- **现象**：`crates/captcha/src/lib.rs::decode_signals` 用 `serde_json::from_str::<Value>` 解析评论验证码的 `signals`。该查询把所有 axum 处理函数参数视为不可信来源、把 `serde_json::from_*` 的第 0 个参数视为汇点，且只承认“数字/布尔/无字段枚举”类型的屏障，`deny_unknown_fields` 与长度上限都不能消除它。
- **判断**：解析前先做 64 KiB 上限（`MAX_SUBMISSION_BYTES`），并要求 `signals` 的 SHA-256 与客户端 proof 中的 `signals_hash` 一致，否则直接拒绝；解析后校验 `behavioral`/`environmental`/`meta` 三个顶层键均为对象。`serde_json` 默认递归深度上限为 128，`Value` 不涉及多态或 `typetag`，因此 DoS 与代码执行风险已被边界约束。
- **影响**：排除只针对该查询。代价是：若将来在别处新增对不可信数据的反序列化，此查询不会再提示，提交评审需人工留意。
- **复查与移除条件**：把该解析改为按固定结构手工读取，或 CodeQL 提供可用的数据流屏障后，移除该排除。

## KI-0004：CodeQL `js/clear-text-storage-of-sensitive-data`（评论草稿会话存储）

- **状态**：已知可接受风险，暂不修改代码；保留该告警为 open，并在发布说明中披露。
- **现象**：`web/src/lib/guestbook.ts` 为了在“通过 GitHub 验证”跳转返回后恢复用户已输入的评论正文，把正文写入 `sessionStorage`，被报为“明文存储敏感信息”。
- **决定**：维护者选择保留该草稿体验，否则用户跳转授权后会丢失已输入正文。`sessionStorage` 是会话级、同源、随标签页关闭即清除，且只保存用户自己的评论正文，不再保存昵称、邮箱、个人网站等标识字段（见提交 1865720）。跨站读不到同源 `sessionStorage`，主要风险是同源 XSS，而草稿正文本身就是用户将要公开发布的内容。
- **复查与移除条件**：若出现不需要落盘的草稿恢复方案，或该同源 XSS 面扩大，则重新评估并移除该持久化。

## KI-0005：手机文章族页面 Lighthouse 性能（渲染阻塞 CSS 与脚本开销）

- **状态**：文章页、相册、灯箱、图片灯箱已达标；评论补验等交互状态仍差 1–4 分，
  属脚本开销，非本轮样式问题。
- **现象**：整站 Lighthouse（13.6.0、隔离数据库、冷缓存、默认限速）中，手机文章页
  performance 曾为 87，低于 90 门槛。
- **判断**：该分数不是 v1.1.3 引入。同一台机器、同一时刻、同一 fixture 下，v1.1.1 基线
  （独立 worktree，`9473746`）同样只有 85 分；`docs/verification.md` 记录的 99 分来自
  2026-11-16 的另一环境。根因是 118 KiB 的渲染阻塞 CSS：Lighthouse 以
  `throttlingMethod: simulate` 按 1.6 Mbps 重算每个请求，4 个 `VeryHigh` 优先级的样式
  请求被串行放大成约 2.4 秒。
- **处理**：三轮改动，均以同一 fixture 的 A/B 对照确认。
  1. 样式全部内联（`build.inlineStylesheets`），渲染阻塞请求从 4 个降为 0。HTML 本身
     已带强 `ETag`（ADR-0075），重复访问只付一次 304，不再重复传输 CSS。A/B 对照：
     改回外链后文章页从 93 掉回 85。
  2. Mermaid 引擎（未压缩约 3 MB）不再无条件预取，改由各图表 1000px 观察边距预热。
  3. `home.css`（26.5 kB）与 `tag-network.css` 从共享布局移入首页，文章页 CSS
     125 kB → 101 kB。
- **结果**（同机同 fixture，改前 → 改后）：文章页 84 → 90，相册 85 → 89，
  图片灯箱 85 → 92，评论补验 84 → 86。评论类页面仍差 1–4 分，主导项是
  `BaseLayout` 交互脚本（脚本执行约 665 ms）与固定版本 FCaptcha 客户端，
  与样式无关。
- **影响**：读者侧没有可感知的变慢。剩余分差只在模拟限速的评分口径下存在。
- **复查与移除条件**：把 `interactions` 入口按需拆分（当前每个页面都加载
  图片加载、壁纸、动效、滚动条等全部模块）后重跑整站审计；评论类页面全部达到
  90 分即移除本条。

## KI-0006：Mermaid 服务端预渲染在当前部署形态下不可行

- **状态**：已评估并放弃，记录结论以免重复尝试。
- **现象**：为消除 Mermaid 引擎的 730 kB 传输，曾评估在服务端预渲染 SVG 并缓存。
- **判断**：生产发布包只包含 Node 与 pnpm（`deploy/cd/package-release.sh` 只下载
  Node 与 pnpm），没有浏览器引擎；而 Mermaid 的 Dagre 布局依赖真实 SVG 文字度量。
  jsdom 直接运行报 `getBBox is not a function`；补齐 `getBBox`/`getComputedTextLength`
  polyfill 后虽能出图，但纯 Node 没有字体度量，算出的 `viewBox` 宽度达到 37803 这类
  明显错误的值，成图会错位。
- **影响**：Mermaid 仍在浏览器端渲染，图表源码随 HTML 先行返回，无脚本时可作为代码块阅读。
- **复查与移除条件**：若决定为服务器引入无头浏览器（属于部署拓扑变更，须先写 ADR），
  或上游提供不依赖 DOM 文字度量的布局引擎，可重新评估服务端预渲染。
