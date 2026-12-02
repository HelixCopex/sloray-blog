# 安全策略

本项目（SloRAY，中文名「静缐博客」）是单人自托管博客框架。我们重视安全，也欢迎安全问题被负责任地报告。本文件说明支持范围、私有报告方式、仓库内已启用的检查，以及部署时需要自行守住的边界。

## 支持的版本

只维护以下版本的安全修复：

- 最新发布标签（`main` 分支当前的 `v*` 标签，见 Releases）
- `dev` 分支的最新提交（下一版本）

更旧的发布版本不单独回补安全修复。收到报告后，我们会先确认问题在最新发布和 `dev` 上是否仍可复现；能复现时优先在 `dev` 修复，再通过正常版本发布。

## 私密报告漏洞

**请勿在公开 issue、PR、评论或讨论区披露未修复漏洞的细节。**

首选渠道是 GitHub 的私有漏洞报告：

<https://github.com/HelixCopex/sloray-blog/security/advisories/new>

也可以发送邮件到 `i@sloray.com`，主题以 `[SloRAY security]` 开头。请不要附带真实用户数据、生产密钥或他人站点的敏感信息；必要时先说明情况，我们会提供更安全的传输方式。

为了尽快定位，报告中请尽量包含：

- 受影响的版本或提交，以及部署方式（本地开发、Debian 手工部署或 SV1 自动部署）
- 浏览器、数据库与对象存储配置中与问题相关的部分（隐去凭据）
- 复现步骤、实际影响，以及最小化的概念验证
- 是否已在公开渠道出现、是否已有可用缓解措施

## 响应与披露

- 3 个工作日内确认收到报告；复杂问题会说明还需要哪些信息。
- 严重问题尽快修复；一般问题在 30 天内给出修复或缓解计划，进展变化时同步。
- 修复进入 `dev` 并通过完整 CI 后，按维护者批准的版本发布到 `main`。
- 修复发布后，经报告者同意，在 GitHub Security Advisory 中公开致谢（可以匿名）。请在我们发布修复前不要公开细节。
- 本项目不提供漏洞赏金。

## 报告范围

以下类型属于本项目的安全范围（示例，不限于）：

- 认证、会话、Cookie、CSRF、Origin 或转发头校验绕过
- 评论验证码（FCaptcha）评分或一次性票据绕过、GitHub 邮箱认证伪造
- 存储型或反射型 XSS、Markdown 渲染或沙箱逃逸、评论内容注入
- SQL 注入、路径穿越、模板注入、服务端请求伪造（SSRF）
- 媒体上传、对象存储预签名、派生图与对象删除中的越权或任意写入
- 设置、主题、独立页面、友链、账号等后台功能的越权
- 秘密泄漏：`api.env`、`config.json`、setup token、OAuth/S3/CDN 凭据、会话 Cookie
- 发布流程与部署脚本中的代码执行、供应链或提权问题
- 本项目直接依赖中的已知漏洞，且在当前锁定版本中可利用
- 会使读者或站长泄露隐私的其他问题

## 不属于安全范围

- 需要物理接触设备、恶意浏览器扩展、恶意输入法或已被入侵终端的攻击
- 社会工程、钓鱼、对维护者或托管平台的攻击
- 纯扫描器输出、没有概念验证或无法说明影响的告警
- 缺少某个安全响应头但没有可利用影响
- 站点运营者自行配置错误造成的问题，例如把管理后台暴露给不可信网络、使用弱密码或公开对象存储桶
- 已由 Dependabot 或 RustSec 公告跟踪、且当前版本不受影响的依赖问题
- 压测、拒绝服务、刷评论或垃圾内容；限流改进建议欢迎提出，但不按本政策处理
- 站长自行发布的内容或第三方链接

## 仓库内的自动化安全检查

- **CodeQL 代码扫描**：覆盖 Rust、JavaScript/TypeScript 与 GitHub Actions，在 pull request、`dev`/`main` 推送和每周计划运行时分析（`.github/workflows/codeql.yml`）。结果在 GitHub 的 Security → Code scanning 中查看。
- **依赖审查**：pull request 引入已知漏洞依赖，或许可证不符合 `deny.toml` 策略时失败（`.github/workflows/dependency-review.yml`）。
- **Dependabot**：按 `.github/dependabot.yml` 每周检查 Cargo、pnpm（`web/`）与 GitHub Actions 的更新；Dependabot alerts 与 security updates 已启用。
- **Secret scanning 与 push protection**：阻止把支持的密钥格式提交进仓库。有效性检查与非提供方模式属于 GitHub Secret Protection 的附加能力，按仓库当前计划开启。
- **依赖合规门禁**：CI 与本地共用 `./scripts/check-architecture.sh`，其中 `cargo deny check` 检查安全公告、许可证、来源与禁用依赖（[deny.toml](deny.toml)）。
- **OpenSSF Scorecard**：每周评估分支保护、Token 权限、依赖更新等供应链实践并上传 SARIF（`.github/workflows/scorecard.yml`）。
- **发布溯源**：发布包由 GitHub Actions 构建并生成 SLSA provenance，部署端在安装前验证来源与摘要。
- **分支与标签规则**：`dev`/`main` 要求线性历史，禁止强推与删除；`main` 只允许维护者更新，并以 main 推送触发的完整 CI 作为发布门禁；`v*` 发布标签创建后不可改写或删除。
- **最小权限的 Actions**：工作流按作业声明 `permissions`，发布、部署与签名工作流固定到提交 SHA。

如果你发现上述检查本身失效、可被绕过或配置错误，也请按私有报告流程告知。

## 部署时请自行加固

自动化检查不能替代正确的部署。至少做到：

- 全站 HTTPS；管理后台不要暴露在不可信网络。Nginx 使用仓库模板，保留 Origin 与转发头校验。
- 妥善保护 `/etc/sloray/api.env`、`/srv/sloray/shared/config.json`、`setup-token` 与对象存储、OAuth、CDN 凭据，不要粘贴到公开日志或 issue。
- 数据库只监听回环地址，应用角色保持最小权限；定期按[备份与恢复](docs/backup.md)验证可恢复性。
- 保持版本更新：优先跟随最新发布标签，升级前阅读[部署手册](docs/deployment.md)。
- 只安装来自本项目 Releases 的发布包，或自行从受信源码构建。
- 按[架构说明的安全章节](docs/architecture.md#6-安全与配置)检查 Cookie、CSRF、限流与反向代理配置。

## 已知问题与依赖策略

已知但暂未修复的依赖问题记录在[已知问题](docs/known-issues.md)。记录问题不等于安全门禁已通过；发布前仍以实际检查结果为准。依赖引入与许可证策略见 [AGENTS.md](AGENTS.md) 第 4 节和 [deny.toml](deny.toml)。

## 安全测试边界

我们欢迎在**你自己部署的实例**或本地开发环境进行安全测试。未经授权不要测试他人站点；不要访问、修改或公开他人数据；不要进行拒绝服务、破坏性操作或大规模自动化扫描。如果你在测试中接触到真实用户数据，请立即停止并在报告中说明。对善意、克制并遵守本文件的研究，我们不会主动采取法律行动。

## 相关文档

- [架构说明 §6 安全与配置](docs/architecture.md#6-安全与配置)
- [部署手册](docs/deployment.md)
- [备份与恢复](docs/backup.md)
- [贡献指南](CONTRIBUTING.md)
- [已知问题](docs/known-issues.md)
