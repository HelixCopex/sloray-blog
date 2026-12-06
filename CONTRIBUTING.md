# 贡献指南

本指南适用于人类贡献者与 AI 编码代理。架构、依赖、迁移和验证的硬性约定以
[AGENTS.md](AGENTS.md) 为准；分支策略的决策记录见
[ADR-0019](docs/adr/0019-linear-history-and-dev-releases.md)。
安全漏洞请按 [SECURITY.md](SECURITY.md) 私有报告，不要在公开 issue、PR 或评论中披露细节。

## 开始之前

先阅读 [项目概览](README.md)、[架构](docs/architecture.md) 和
[本地开发指南](docs/development.md)。修改部署、检索或媒体时，再阅读对应专项文档。
报告或修改安全边界前，先读[安全策略](SECURITY.md)。
新增架构决策须追加 ADR，不能改写已经接受的历史决策。

## 安全与依赖

安全漏洞不要在公开 issue、PR 或评论里披露，按 [SECURITY.md](SECURITY.md)
使用 GitHub 私有漏洞报告。一般的安全加固（依赖升级、权限收紧、输入校验）
按正常改动提交，并在说明里写清威胁和验证证据。

- 不要把真实密钥、token、Cookie 或生产数据写进提交、测试夹具和 issue。
  secret scanning push protection 会拦截支持的密钥格式；被拦截时先轮换凭据，
  不要在仓库设置里加 allowlist 绕过。
- 依赖变更遵守 [AGENTS.md 第 4 节](AGENTS.md#4-依赖管理)：先确认许可证与公告，
  统一写进 `[workspace.dependencies]`，并提交 `Cargo.lock` / `web/pnpm-lock.yaml`。
- CodeQL、Dependency Review、OpenSSF Scorecard 与 Dependabot 是仓库安全门禁的一部分。
  不要删除、禁用或降低它们的检查级别；告警须在发布前处理，或在
  [已知问题](docs/known-issues.md)记录理由与复查条件。
- Dependabot 版本更新 PR 指向 `dev`。安全更新 PR 由默认分支触发时，
  先把变更整理进 `dev`（rebase 成单提交或做等效修改），不要直接合并到 `main`。
  版本更新按正常 CI 流程集成到 `dev`。

## 分支与线性历史

| 分支 | 职责 | 更新规则 |
|---|---|---|
| `dev` | 日常开发与集成 | 后续开发更改提交到这里；推送按改动范围运行相关检查 |
| `main` | 已获项目维护者批准的版本 | 每个版本只从 `dev` 快进合并一次；main 的完整 CI 是发布门禁 |
| 临时工作分支 | 短期隔离改动 | 从 `dev` 建立，整理后以线性历史集成回 `dev` |

**所有分支必须保持线性历史，不允许产生 merge commit。** 合并使用
`git merge --ff-only`；发生分叉时先整理尚未共享的工作提交，不能用普通 merge
或 `--no-ff` 绕过约束。CI 检查 `dev` / `main` 的 push 和 PR 的真实提交历史，PR 的检查对象
是源分支提交，不把 GitHub 自动生成的测试合并提交算作贡献历史。

推送 `dev` 时，`CI` 工作流先识别改动范围：纯文档改动只跑文档检查；后端、前端、
部署脚本各自运行相关作业，未识别的路径会保守地跑完整矩阵。`main` 推送和手动
`workflow_dispatch` 运行完整八项检查。**只有本仓库 `main` 推送会打包与签署**，
该次运行是唯一的发布门禁。

`main` 不接受日常开发、独立修复、直接版本提交或 cherry-pick。紧急修复也先进入
`dev`，经过同样的 CI 与维护者发布决定。发布时必须保留 `dev` 的原始提交 SHA，
因此 `dev → main` 不能使用 squash merge 或重新生成提交的 rebase merge。

本地克隆后设置快进默认值，避免 pull/merge 意外产生合并提交：

```bash
git config --local pull.ff only
git config --local merge.ff only
git switch dev
git pull --ff-only origin dev
```

每次开始开发前确认当前分支是 `dev`。未另行约定时，AI 代理也必须将本次任务的
更改提交到 `dev`；不能自行推进 `main`、递增版本或创建发布标签。

需要临时工作分支时，从最新 `dev` 创建；完成后先在工作分支上
`git rebase dev`，验证通过，再切回 `dev` 执行 `git merge --ff-only <工作分支>`。
重新整理提交后必须重跑对应验证。不要重写已共享的 `dev` / `main` 历史，
也不要强推它们；共享分支分叉时先协调，不能用强推覆盖他人的提交。

## 提交信息格式

提交标题使用 `type(scope): summary`。涉及全项目或没有明确范围时省略括号，写成
`type: summary`。类型和范围使用小写英文，冒号后留一个空格。摘要沿用仓库惯例，
以小写英文动词原形开头，写清这次改动带来的结果。

| 改动 | 标题示例 |
|---|---|
| 新功能 | `feat(comments): add personal websites to comments` |
| 修复缺陷 | `fix(deploy): keep comment writes paused on failed recovery` |
| 性能优化 | `perf(comments): avoid fetching article bodies for comments` |
| 界面样式 | `style(web): use Material shape tokens in admin controls` |
| 文档、测试或依赖维护 | `docs: document commit message format`、`test(web): cover keyboard navigation`、`chore(deps): update Astro` |
| CI 与安全配置 | `ci(security): enable code scanning and dependency review` |

标题与正文之间空一行。需要解释原因、兼容性或验证结果时，在正文记录背景和实际证据，
也可引用随提交更新的验证记录。推送前用 `git log --reverse --oneline origin/dev..HEAD`
逐条检查待推送的标题。发现格式遗漏时，在本地整理尚未共享的提交，然后按快进方式推送。

## 提交前的验证

按改动范围选择检查和回归测试。本地全量测试仅在仓库所有者明确要求时执行。
仅改文档时检查内容、引用和 diff。代码改动可按需从仓库根目录执行：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
./scripts/check-architecture.sh
cargo build --locked --bin sloray
(
  cd web
  pnpm run api:check
  pnpm run check
  pnpm run build
)
git diff --check
```

收到全量 Lighthouse 审计要求时，按 [本地验证指南](docs/development.md#5-本地验证)
准备可创建隔离测试库的 PostgreSQL 和 Playwright Chromium，对最终生产构建执行手机、桌面
完整页面矩阵，包含公开页、登录/安装页和已登录后台。每个页面在每种设备、每次运行中的
Performance、Accessibility、Best Practices、SEO **四项都须 ≥90**；仅保留登录/安装页
有意设置 `noindex` 的 SEO 豁免，原始 SEO 分数与豁免原因必须单列，其他三项仍须 ≥90。
任一适用项低于门槛、缺少评分或审计失败均不通过。不能用页面抽样、跨页/跨次平均分
或扩大豁免范围代替全量测试；
`--pages` 和单设备运行可用于日常针对性验证。新增页面或独立状态须同步维护审计清单。

保留默认限速和冷缓存，保存原始 HTML/JSON 报告、`summary.json` 与 `response-checks.json`；
全量审计须记录工具版本、覆盖页面、两种设备的逐项分数、SEO 豁免原因及报告位置。
404、重定向单列 HTTP 检查，非完整页面继续功能验证，具体边界见
[AGENTS.md 第 5.1 节](AGENTS.md#51-提交前的验证)。

涉及数据库或部署时额外执行 `deploy/scripts/test-activate-release.sh`，并按变更
范围执行真实数据库、浏览器或恢复验证。完整要求见 [AGENTS.md 第 5 节](AGENTS.md#5-提交与审查)。

仓库还会在 push 和 PR 上运行 CodeQL、Dependency Review 与 OpenSSF Scorecard。
安全相关改动不能以关闭告警、跳过检查或放宽权限的方式「通过」；失败的检查
须修复，或在提交说明与 [已知问题](docs/known-issues.md)中记录实际理由。

`dev` 的按路径检查只覆盖相关作业；提交前仍按上面的范围在本地验证。需要发布前
跑完整矩阵时，手动触发 `CI` 工作流的 `workflow_dispatch`。

提交说明应写清问题、结果与验证证据；报告实际命令输出和环境限制，不能把本地
通过等同于远程 CI 通过。生成契约、锁文件与文档应随对应改动一起提交。
已知问题及当前处理决定见 [已知问题记录](docs/known-issues.md)；已记录的问题仍须
披露实际门禁结果，不能将未通过的检查写成通过。

## 版本批准与 main 更新

**版本是否发布以及递增到哪个版本，由项目维护者（仓库所有者）决定。**
CI 通过只是发布的必要条件，不能触发自动版本递增或自动合入 `main`。

每个版本按以下顺序执行：

1. 将本次版本的全部开发改动提交到 `dev`，确认 `dev` 上按改动范围运行的检查通过。
2. 由维护者明确决定发布及目标版本号。未经决定，任何人或自动化都不能递增版本。
3. 在 `dev` 提交批准的版本更改：同步 `Cargo.toml` 的 workspace 版本、内部 path
   依赖版本及 `Cargo.lock` 的 workspace 包版本，用 `sloray openapi` 重新生成
   `docs/api/openapi.json`，更新相关发布文档；执行门禁并推送。
4. 记录维护者批准的目标版本号与提交 SHA。此后 `dev` 若新增提交，由维护者确认是
   否仍为同一个发布 SHA。
5. 将 `main` **一次快进**到该 SHA。若无法快进，停止发布并协调历史，不能改用
   squash、rebase merge、merge commit 或强推。一个版本不能分批多次推进 `main`。
6. 在 `main` 的该提交上创建批准版本对应的注解 `v<版本号>` 标签，并与 `main` 一起原子推送。
   同一提交的 `main` 完整 CI（八项检查 + 打包 + 签署）成功后，GitHub Actions 自动
   部署到 SV1；失败或取消必须停止发布，不能绕过。开发继续在 `dev`。
   [部署手册](docs/deployment.md#9-sv1-自动部署)

以下命令只在上述批准完成后执行。`APPROVED_SHA` 与 `APPROVED_VERSION`
必须替换为已记录的真实值，不能把示例当作发布授权：

```bash
(
  set -e
  git fetch origin
  APPROVED_SHA='<维护者批准并即将快进到 main 的完整 SHA>'
  APPROVED_VERSION='<维护者批准的递增版本号，不带 v>'
  test "$(git rev-parse origin/dev)" = "$APPROVED_SHA"
  test -z "$(git status --porcelain)"
  git switch main
  git merge --ff-only origin/main
  test "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)"
  git merge --ff-only "$APPROVED_SHA"
  test "$(git rev-parse HEAD)" = "$APPROVED_SHA"
  git tag -a "v$APPROVED_VERSION" -m "Release v$APPROVED_VERSION"
  git push --atomic origin main "refs/tags/v$APPROVED_VERSION"
  git switch dev
)
```

执行前确认本地 `main` 与 `origin/main` 一致；若本地有独立提交，先协调。
推送若因并发更新被拒绝，重新读取远程状态与 CI 证据，不强推。

## GitHub 配置与安全功能

仓库内的 CI 与文档不能替代 GitHub 的分支保护。当前托管侧启用并应保持生效的设置：

- `dev` / `main` 分支 ruleset：要求线性历史，禁止强推与删除；临时分支同样受线性历史约束。
- `main` ruleset：只允许维护者更新。`main` 推送触发的完整 CI（八项检查 + 打包 +
  签署）是唯一的发布门禁。
- `v*` 标签 ruleset：创建后不可改写或删除；只有维护者能创建。
- 安全功能：Code scanning（CodeQL）、Secret scanning 与 push protection、
  Dependabot alerts 与 security updates、私有漏洞报告、Dependency Review、
  OpenSSF Scorecard。

规则集为管理员保留恢复用的绕过权限。它只用于修复规则配置或仓库事故，
不能用来跳过 CI、强推共享分支或改写已经发布的标签。

GitHub 上的普通 merge 按钮会生成合并提交；发布应使用上面的快进流程。
若保护规则只允许平台 PR 合并、阻止维护者快进推送，应先调整为允许受控发布，
不能通过 squash/rebase merge 改写已经通过 CI 的发布 SHA。

工作流、Dependabot 配置与安全策略随仓库版本控制；ruleset 和安全开关属于托管设置，
不会随仓库文件自动恢复。维护者更换仓库或重建时，按本节重新核对，
不要关闭 push protection、Code scanning 或私有漏洞报告来绕过门禁。
