# 本地验证记录

日期：2026-10-09（Asia/Shanghai）。以下是本次实际执行结果。这些结果不表示远程 CI 已部署，也不表示目标 VPS 已部署。环境：Rust stable 1.98.1，以及实际安装验证的 MSRV 1.94.1。Node 24.19.0、pnpm 12.9.1、PostgreSQL 18.6。Nginx 1.30.5、ShellCheck 0.11.0、actionlint 1.7.12。Playwright 1.62.1 对应 Chromium 151.0.7922.34，axe-core 4.11.1。系统 Node 20 不满足要求，因此本次前端使用独立 Node 24。

## 1. 贡献指南门禁

实际执行：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
./scripts/check-architecture.sh
cd web
pnpm run api:check
pnpm run check
pnpm run build
```

fmt 退出 0，无输出。clippy 退出 0，最后输出：

```text
Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.20s
```

Rust 单元/HTTP 测试合计 **53 passed / 0 failed**。各非空测试组实际输出摘录：

```text
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

架构与依赖门禁输出：

```text
== 单文件行数上限：500 行（*.rs 与 *.sh） ==
  ✓ 全部合规
advisories ok, bans ok, licenses ok, sources ok
  ✓ advisories / bans / licenses / sources 全部通过
  ✓ crate 依赖方向 / workspace 版本引用 / unsafe 禁令通过
结果：全部通过
```

另以独立目标目录实际验证最低 Rust 版本：

```bash
CARGO_TARGET_DIR=target/msrv cargo +1.94.1 check --locked --offline --workspace --all-targets
```

```text
Checking sloray v0.1.0
Finished `dev` profile [unoptimized + debuginfo] target(s) in 39.11s
```

OpenAPI 生成文件与 Rust 输出逐字节相同。TS api:check 退出 0。astro check：

```text
Result (27 files):
- 0 errors
- 0 warnings
- 0 hints
```

生产 build 成功，额外以首次发布的空 SLORAY_PUBLIC_SITE_URL 构建也成功：

```text
[build] Server built in 1.01s
[build] Complete!
```

build 仍有 **5 条第三方空字符串 MODULE_LEVEL_DIRECTIVE 警告**，来自 MDX/hast 的打包。
这是实际存在的构建警告，未屏蔽，不能把 build 报告为“零警告”。发布包移至无 node_modules
目录后，SSR/Markdown/SEO 与浏览器流程通过。

## 2. 真实 Postgres 集成与恢复

使用回环临时 PG。每个测试创建一个 UUID 命名的 UTF8 数据库，并在结束时删除。这些测试不使用生产库。运行命令（连接串仅为本地示例）：

```bash
export SLORAY_TEST_DATABASE_URL=postgres://sloray@127.0.0.1:55432/sloray
python3 scripts/smoke-setup.py
python3 scripts/smoke-migrations.py
python3 scripts/smoke-content.py
python3 scripts/smoke-activity.py
python3 scripts/smoke-search.py
python3 scripts/smoke-media.py
python3 scripts/smoke-backup.py
python3 scripts/smoke-pitr.py
```

实际输出摘录：

```text
PASS 损坏配置下 setup-token 可用；16 个并发创建共享一个私有 token
PASS 仅配置连接串但无管理员时 setup 可用；两个实例使用各自 --bind 端口
PASS 并发 setup 只创建一位管理员；共享配置后两实例自动就绪并关闭 setup
PASS 登录会话跨实例可用；配置以 0600 写入，扁平 S3 环境变量正确映射
PASS 四条迁移 Applied；down all → up、down 1 → up、fresh，17 张表重建成功
PASS 文章创建/发布/标签/修订，未登录和缺少 CSRF 拒绝写入，旧版本更新返回 409
PASS 会话与作者权限，公共详情支持 ETag/304
PASS 无 node_modules 的 SSR 发布包、内网 API 故障切换、Markdown 清洗、SEO、后台登录和 HTML ETag
PASS 撤回后旧 ETag 不会返回 304；软删除后后台和公开接口不可见
PASS 评论先审后发、蜜罐丢弃、回复校验、CSRF 和共享数据库限流
PASS 24 次并发浏览仅计一次，重复点赞/取消幂等，计数可从权威记录重建
PASS 两个 worker 只发布一次；HTML 登录缺少 CSRF 被拒绝
PASS 中文 FTS，草稿排除、同排序值 keyset 分页、游标范围校验、OR 兜底和排除语法
PASS SQL 绕过应用修改使旧向量失效；worker 从原文修复后中文子词可查
PASS 1007 篇文章 / 8 并发 / 100 请求：搜索 P95=9.91ms，中位数=4.81ms（本机临时 PG）
PASS 预签名直传、条件创建、防重放覆盖、两阶段登记、私有原图与验证后的 SHA-256 秒传
PASS worker 生成 WebP 派生图，元数据标记消失，登记重试幂等
PASS magic bytes 拒绝伪装 SVG，删除立即隐藏，CDN 失败退避/重试，孤儿 GC 默认 dry-run
PASS 0600 逻辑备份、SHA-256 校验、空库完整恢复，17 张表内容与迁移记录逐表一致
PASS 物理基础备份 + WAL 归档 + recovery_target_time 恢复并提升；保留目标前记录，排除目标后记录
```

媒体测试仅连接本机 S3/CDN 协议模拟器。测试验证私有 bucket 无匿名读取，公开 bucket 无原图，只有完整 SHA-256 校验后才公开 URL。测试故意制造 CDN 500，日志出现一次预期 WARN，随后重试成功。检索压力测试使用本机小数据集和应用分词模式，共 100 请求量。该结果不能代表目标 VPS 容量或生产 SLO。pg_jieba 上游递归子模块 + CMake 在 PG 18 开发头文件下编译成功。该扩展未安装到宿主，也未在线上验证扩展。

## 3. 浏览器、a11y 与 SEO

```bash
cd web && pnpm exec playwright install chromium
# 回到仓库根，并保持上述 SLORAY_TEST_DATABASE_URL
python3 scripts/smoke-browser.py
```

临时同源代理连接真实 API、SSR 和本地对象模拟器，不访问线上账户。
Chromium 实际输出：

```text
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

检查包括 window 状态跨局部导航保持、历史前进后退、动态表单绑定、真实 Cookie/CSRF、直接 PUT、封面实际加载、连续保存版本 2、审核后公开、删除封面消失、无 pageerror。axe 标签 wcag2a/wcag2aa/wcag21aa：所测公开页面与登录/设置/编辑/媒体页未发现违规。首页还检查深色模式。测试检查唯一 h1、canonical 和 JSON-LD，RSS/sitemap 由 SSR 测试核对。自动检查不替代完整的键盘/读屏人工审计，也不替代全部页面、屏幕尺寸的验收。

## 4. 部署与 CI 设计

```bash
shellcheck deploy/scripts/*.sh scripts/*.sh
python3 deploy/scripts/test-release-package.py
deploy/scripts/test-activate-release.sh
deploy/scripts/test-rollout.sh
deploy/scripts/test-backup.sh
python3 scripts/test-nginx.py
python3 scripts/test-api-contract.py
python3 scripts/check-api.py --validate
actionlint .github/workflows/ci.yml
```

ShellCheck/actionlint 退出 0，无输出。Shell 全部通过 bash -n。发布切换/回滚 **23 个 PASS**，滚动流程 **4 个 PASS**，备份策略 **2 个 PASS**。真实 Nginx 使用临时 TLS 与隔离上游，输出：

```text
PASS 发布包正常路径可接受；拒绝绝对/穿越路径、符号/硬链接、设备与校验清单越界
PASS POST 失败仅投递一次，未重放到另一 API
PASS Nginx 配置、API/安装/登录/设置/SSR 分流、真实 IP 头覆盖
PASS GET 在一个 API 返回 503 时切到健康上游
PASS 全部上游不可用时正确返回失败
PASS OpenAPI 本地引用与唯一 operationId
Ran 6 tests
OK
```

修复/补充的 CI 设计包括：迁移调用统一根二进制。Postgres 16/17/18 使用匹配版本工具。迁移全量 down/up/fresh，避免残留函数导致 fresh 失败。独立 SSR 包与浏览器交互。OpenAPI 漂移、引用、operationId、路径参数/请求响应引用/认证兼容性。部署与 worker 单元回滚。POST 不重放。备份远端失败保留策略与逻辑/PITR 恢复。Rust MSRV。最小 contents:read 权限、超时及并发取消。锁文件构建。空站点地址首次构建。

没有远程 GitHub Actions 运行结果。本地仅执行相同验证及 actionlint。该轮验证时仓库尚无 Git 提交。兼容性检查的历史基线需在 PR 上执行。本地 6 个独立契约样例验证了兼容性检查器，而不是伪造一次历史 diff 通过。

## 5. 尚属外部环境的验证

真实 Debian 初始化、systemd 权限/沙箱和 TLS 续期尚未在目标 VPS 执行。
线上 R2 的签名/CORS/双 bucket 权限、Cloudflare purge 权限和原图异机备份仍需宿主验收。
Postgres 16/17 矩阵已纳入 CI，本次本地使用 18.6，不声称执行了另外两个服务器版本。
没有配置生产季度备份调度、告警、归档保留或测量 VPS 冷构建峰值。
历史 ADR 作为历史保留 Caddy 文字，当前部署文件和依赖仅使用 Nginx。

## 6. 开发启动问题修复复验（2026-10-09）

README 原先直接执行 createdb，但本机 5432 没有服务响应。新流程使用 `scripts/dev-db.sh` 初始化项目私有集群，实际在 127.0.0.1:55432 启动成功。默认数据目录 `.dev-cache/postgres` 已验证被 Git 忽略。测试不修改系统 PostgreSQL。

在临时 Astro 配置中恢复旧 `ssr.noExternal: true`，实际复现输出：

```text
{"message":"Failed to create the dev server app: require is not defined","label":null,"level":"error"}
```

修复将完整依赖打包限定到 Astro build。开发模式由 Node 加载 CommonJS。真实开发服务器 /about 实际返回 HTTP 200。开发代理跟随 SLORAY_API_INTERNAL_URLS 第一项，并新增 healthz/readyz 代理。复验命令：

```bash
python3 scripts/test-dev-db.py
cargo build --locked --bin sloray
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-dev.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-content.py
```

实际输出：

```text
PASS 开发数据库首次初始化、TCP 密码连接、私有权限、重复启动与重启保留数据
PASS Astro dev 实际页面、同源 API/登录/设置/探针代理、Markdown 清洗与内容即时更新
PASS 文章创建/发布/标签/修订，未登录和缺少 CSRF 拒绝写入，旧版本更新返回 409
PASS 会话与作者权限，公共详情支持 ETag/304
PASS 无 node_modules 的 SSR 发布包、内网 API 故障切换、Markdown 清洗、SEO、后台登录和 HTML ETag
PASS 撤回后旧 ETag 不会返回 304；软删除后后台和公开接口不可见
```

数据库测试还验证自定义端口在不再次指定变量时保持、密码不变、目录 0700 和密码 0600。Astro dev 测试加入 CI Postgres 矩阵。开发数据库测试加入有服务端工具的恢复 job。

再次执行 fmt、clippy、53 项 Rust 测试、架构/依赖门禁、Astro check/build、ShellCheck、actionlint 与 23 项发布切换/回滚检查，全部通过。clippy 实际最后输出 `Finished \`dev\` profile [unoptimized + debuginfo] target(s) in 1.36s`。Astro check 仍为 27 files / 0 errors / 0 warnings / 0 hints。build 输出 `Server built in 1.31s` 和 `Complete!`，保留前述 5 条上游警告。首次公告数据库更新遇到 TLS EOF，重试成功后实际输出仍为：

```text
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
```

新的 [开发指南](development.md) 与 [部署手册](deployment.md) 补充启动顺序、端口、配置路径、.env 优先级、具体 PG 集群状态与常见错误。根 CLI 的 dotenvy 自动加载当前目录/父目录 .env，已有进程环境变量优先。旧模板中的 5432 示例密码不能当作真实凭据。新测试自动停止临时 API/SSR 和隔离集群。本次启动的项目开发集群也在验证后停止，数据保留。

## 7. 首版原型的许可证与提交前检查（2026-10-09）

根目录添加 MIT LICENSE。Cargo workspace 已声明 MIT，根 npm 包和 web 包同步声明 MIT。发布组装脚本将 LICENSE 随 README 放入版本目录。统一使用 cargo-deny 0.20.2，检查全部 workspace、全部功能、开发/构建依赖及传递依赖。私有 crate 不再跳过。

```bash
cargo deny --workspace --all-features --locked check licenses
cargo deny --workspace --all-features --locked list --format json --layout crate
./scripts/check-architecture.sh
```

实际输出：

```text
licenses ok
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
```

当前依赖图共 **399 个 crate/version**：9 个 workspace 成员和 390 个外部版本节点。
不是将依赖重新授权为 MIT，而是依据它们的 SPDX 表达式执行许可证白名单检查。
表达式求值与检查边界见 [cargo-deny 官方说明](https://embarkstudios.github.io/cargo-deny/checks/licenses/index.html)。

r-efi 5.3.0 与 6.0.0 声明 `MIT OR Apache-2.0 OR LGPL-2.1-or-later`，本版按 MIT 使用。
额外将当前 deny.toml 复制到临时文件，仅去除 LGPL allow 项，再以同一个 Cargo 依赖图运行：

```bash
cargo deny --workspace --all-features --locked --config /tmp/sloray-mit-release-deny.toml check licenses
```

同样实际输出 `licenses ok`，确认本版无需依赖 LGPL 分支满足许可策略。项目原有 LGPL 政策仍保留。我们没有修改历史治理规则，也没有添加豁免来绕过检查。

首版提交前再次执行 fmt、clippy、cargo test（53 passed / 0 failed）、冻结前端锁文件安装、api:check、Astro check/build、ShellCheck、actionlint 和发布切换/回滚检查，均成功。check 输出 27 files / 0 errors / 0 warnings / 0 hints。build 成功，仍有 5 条已记录的上游警告。源文件列表未包含运行时配置、setup token、数据库目录、依赖缓存或编译产物。

## 8. dev CI 安装与 PITR 竞态修复（2026-10-09）

针对 dev 提交 `3a260b4` 的 CI：actionlint 不在 install-action 支持列表中。回退到 cargo-binstall 后，找不到同名 Rust crate。于是改为下载官方 1.7.12 Linux amd64 发行包，按官方校验清单固定 SHA-256，再安装到 runner 的 PATH。PITR 原脚本的 `00000000*` 不匹配 timeline 1 WAL。数据库接受只读连接时，恢复可能尚未完成。于是改为核对指定 WAL 的大小与 `.done` 标记，并有界等待自动提升。失败时保留命令 stderr、目标/WAL/恢复状态和两个集群日志，CI 上传诊断文件。

实际执行 CI 中的下载/校验/安装脚本与 actionlint，输出：

```text
actionlint.tar.gz: OK
1.7.12
installed by downloading from release page
built with go1.26.1 compiler for linux/amd64
PASS CI 官方 actionlint 下载、固定 SHA-256 校验、PATH 安装与流程检查
```

执行 `python3 scripts/test-pitr.py`，5 项回归覆盖只读阶段后的提升等待、等待超时、
错误 WAL/.backup/未完成或截断归档的拒绝、日志持久化及命令 stderr：

```text
Ran 5 tests in 0.002s
OK
```

PostgreSQL 18.6 隔离 PITR 连续执行三次，三次均实际输出：

```text
PASS 物理基础备份 + WAL 归档 + recovery_target_time 恢复并提升；保留目标前记录，排除目标后记录
```

另在真实隔离集群中注入 0.1 秒的归档等待超时，确认抛出 TimeoutError，
原始临时数据库清理后日志仍可读，且主库日志记录正常停止：

```text
PASS 真实 PG 归档超时注入：非零失败、日志保留、原始异常可见、隔离集群停止且数据清理
```

提交前执行 fmt、clippy（`--locked`）、workspace 测试（53 passed / 0 failed）、
`./scripts/check-architecture.sh`、前端 api:check/check/build、ShellCheck、actionlint，
以及发布切换/回滚、滚动发布、备份、发布包、Nginx 和开发数据库测试，均返回 0。
本地 Nginx 测试通过 `NGINX_BIN=/tmp/nginx-1.30.5/objs/nginx` 使用已准备的二进制。
实际门禁输出摘录：

```text
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.32s
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
Result (27 files):
- 0 errors
- 0 warnings
- 0 hints
Server built in 1.23s
Complete!
PASS GET 在一个 API 返回 503 时切到健康上游
PASS 开发数据库首次初始化、TCP 密码连接、私有权限、重复启动与重启保留数据
```

Astro build 仍有此前记录的 5 条上游 MODULE_LEVEL_DIRECTIVE 警告，构建返回 0。
本次只修复 CI/演练脚本和对应说明，未递增版本号。

## 9. 原图上传失败诊断（2026-10-09）

本地开发上传显示“上传连接失败”。运行中的 API/Web 将输出写到终端，未保存可回溯的服务日志文件。原图 PUT 从浏览器直达 R2，也不会经过 API 服务的请求日志。只读检查实际配置的两个 bucket，并发送不创建对象的 CORS 预检，实际结果：

```text
ListObjectsV2(max_keys=0) 原图桶 HTTP 200
ListObjectsV2(max_keys=0) 派生桶 HTTP 200
OPTIONS Origin=http://localhost:4321 HTTP 403，无 Access-Control-Allow-* 响应头
OPTIONS Origin=http://127.0.0.1:4321 HTTP 403，无 Access-Control-Allow-* 响应头
```

仅请求 content-type 的预检，以及加入 if-none-match/校验和头的预检，均被拒绝。维护者确认原图桶尚未配置 CORS，选择稍后配置，先完成报错改进。对象凭据可以读取两个桶，但不等于有修改或读取桶配置的权限。GetBucketCors 返回 403。这些只读检查未上传真实对象，也没有验证凭据的写入权限。

前端新增失败阶段、HTTP 状态、存储错误代码/请求编号（浏览器可读时）、上传编号、本站 Origin、仅保留 origin 的存储端点和请求头名称。状态 0 提示可能是 CORS/网络/TLS，不将隐藏的 HTTP 错误推断为已知状态。页面可展开详情，Console 记录相同的脱敏诊断。页面不打印预签名路径/查询参数、头值或存储返回的 Message/响应原文。

Chromium 与隔离数据库/模拟存储实测拒绝 PUT（HTTP 403 / AccessDenied）、网络失败、
申请许可 API 403、诊断脱敏和失败后重新上传成功，实际输出：

```text
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS 上传 HTTP/S3 错误与请求编号、网络/CORS 失败、API 失败阶段及诊断脱敏
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

提交前 fmt、clippy、workspace 测试（53 passed / 0 failed）、架构与依赖门禁、
前端 api:check/check/build 和上述真实浏览器检查通过，实际输出摘录：

```text
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.65s
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
Result (28 files):
- 0 errors
- 0 warnings
- 0 hints
Server built in 1.32s
Complete!
```

build 仍有此前记录的 5 条上游 MODULE_LEVEL_DIRECTIVE 警告，返回 0。
本次未修改 R2 CORS、运行配置、数据库 schema 或版本号。

## 10. 开发 worker 启动与 PostgreSQL 18 CI（2026-10-09）

维护者成功上传原图后，页面持续显示处理中，公开桶没有派生图。检查运行进程仅有 `sloray serve`，没有 worker。只读数据库查询显示：媒体未 verified、无宽高/派生时间，media.generate 任务 attempts=0、last_error 为空。由此确认任务已入队，但从未执行。使用运行中 API 的同一份 `web/.dev-cache/runtime/config.json` 执行一次 `worker --once`，返回 0。之后媒体 verified=true、width=884、height=1920、派生时间已写入。公开 CDN 的 640px WebP HEAD 返回 `HTTP/2 200`、`content-type: image/webp`。维护者刷新媒体管理页后确认已恢复显示。未修改桶权限、CORS、凭据或原图。

新增 `scripts/dev-start.sh` 管理独立 API/Astro/worker。它等待 API 就绪后启动 worker，并共用同一绝对配置路径。脚本复用先前在 web 下创建的配置。两份配置同时存在时，它要求明确选择。日志位于私有开发缓存目录。Ctrl+C 或子进程失败时清理本次进程组，但保留数据库。页面等待/超时提示明确原图已经上传，并提醒检查 worker。开发文档将 worker 从“可选”改为媒体、定时发布和 outbox 的必要进程，说明存储配置修改后的重启要求。

CI 迁移/集成作业只使用 PostgreSQL 18 与 18 客户端，移除 16/17 的重复作业。全部原有集成测试和隔离 PITR 保留，并加入开发启动器的进程回归与真实媒体联动测试。运行时 PostgreSQL ≥16 的兼容要求保持不变。

执行 `python3 scripts/test-dev-start.py`，临时目录中的真实 HTTP/进程组实测输出：

```text
PASS 旧 web 配置复用、API 就绪后启动 worker、Ctrl+C 清理进程及孙进程、日志私有权限
PASS 相对路径共用配置、worker 失败停止全部服务、未输出配置密钥
PASS 端口冲突及两份配置时明确拒绝启动，不接管既有进程
```

在 PostgreSQL 18.6 上使用隔离测试数据库、本地模拟对象存储执行
`python3 scripts/smoke-dev-start.py`，实际调用统一启动脚本：

```text
PASS 统一启动真实 API/Astro/worker、同源代理、自动消费媒体任务及公开 WebP 可访问
PASS 统一启动器 Ctrl+C 停止真实服务，API / Astro 端口均释放
```

执行 `python3 scripts/smoke-browser.py`，Chromium 上传与封面回归输出：

```text
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS 上传 HTTP/S3 错误与请求编号、网络/CORS 失败、API 失败阶段及诊断脱敏
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

提交前执行 fmt、clippy、workspace 测试（53 passed / 0 failed）、架构/依赖门禁、
前端 api:check/check/build、ShellCheck、actionlint、发布切换/回滚及 `git diff --check`，
均返回 0。输出摘录：

```text
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.23s
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
Result (28 files):
- 0 errors
- 0 warnings
- 0 hints
Server built in 877ms
Complete!
```

build 仍有已记录的 5 条上游 MODULE_LEVEL_DIRECTIVE 警告，返回 0。
本次未递增版本号，也未推进 main。

## 11. 后台页面管理、Markdown 预览与媒体选择器（2026-10-09）

普通页面改为 Postgres `pages` 内容，新增第五条 expand 迁移，默认 about 迁入数据库。管理员可创建/编辑/发布/撤回/改址/删除页面，设置导航显示和排序，sitemap 包含已发布页面。访客的两处写作入口均移除。直接访问 /login 登录后显示管理后台，后台按角色统一导航。文章与页面共用编辑器和服务端 Markdown 清洗。它们支持分栏预览、明确保存状态、快捷保存、未保存离开保护，并支持通过媒体选择器上传/复用/复制 Markdown。封面从图片库选择和移除。

执行 fmt、clippy（`--locked`）、workspace 测试、架构/依赖门禁、前端
api:check/check/build、OpenAPI 引用/兼容性与生成漂移、actionlint、发布切换/回滚、
`git diff --check`。workspace 共 54 项测试通过，实际门禁输出摘录：

```text
Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.87s
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
PASS OpenAPI 本地引用与唯一 operationId
PASS OpenAPI 向后兼容性检查
Result (38 files):
- 0 errors
- 0 warnings
- 0 hints
Server built in 1.13s
Complete!
```

在仅监听回环的临时 PostgreSQL 18.6 集群运行独立数据库测试：
`smoke-pages.py`、`smoke-migrations.py`、`smoke-content.py`、`smoke-backup.py`，
每项创建/删除隔离数据库。实际输出：

```text
PASS 页面管理员权限/CSRF、保留地址、版本冲突、游标、发布/改址/撤回/删除、导航和 sitemap
PASS 页面 SSR 与 Markdown 预览一致、脚本/危险链接清洗、预览认证与长度限制、purge outbox
PASS 五条迁移 Applied；down all → up、down 1 → up、fresh，18 张表重建成功
PASS 文章创建/发布/标签/修订，未登录和缺少 CSRF 拒绝写入，旧版本更新返回 409
PASS 会话与作者权限，公共详情支持 ETag/304
PASS 无 node_modules 的 SSR 发布包、内网 API 故障切换、Markdown 清洗、SEO、后台登录和 HTML ETag
PASS 撤回后旧 ETag 不会返回 304；软删除后后台和公开接口不可见
PASS 0600 逻辑备份、SHA-256 校验、空库完整恢复，18 张表内容与迁移记录逐表一致
```

执行 `smoke-browser.py`，Chromium 与真实 API/独立 SSR、本地模拟对象存储和 worker 完成端到端操作，移动宽度 390px 无横向溢出。公开页面、编辑器、媒体对话框与页面管理执行 axe，未发现所测 WCAG 标签范围的违规。浏览器返回与站内链接离开时，取消提示会保留正文。定时发布要求日期，切到立即发布会清除未来日期。实际输出：

```text
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS 上传 HTTP/S3 错误与请求编号、网络/CORS 失败、API 失败阶段及诊断脱敏
PASS Markdown 预览/分栏/清洗、未保存离开提示、移动布局、媒体复用与 Markdown 剪贴板及拒绝权限退路
PASS 后台创建页面、草稿/发布/改址/导航排序/撤回/删除、页面 axe 与退出后隐藏管理入口
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

build 仍有既有的 5 条上游 MODULE_LEVEL_DIRECTIVE 警告，返回 0。临时集群在验证后停止。我们没有对现有开发/线上数据库执行迁移，也没有使用真实对象存储。现有部署启用该功能需要先按正常发布流程执行 `sloray migrate up`。本次未递增版本号，也未发布。

## 12. Material 3、Astro 群岛与主题包（2026-10-09）

新增 JSON＋CSS 主题库与发布快照。第六条 expand 迁移只增加 themes / theme_settings。管理员可导入、导出、隔离预览、保存、启用、恢复和删除主题。启用时同时核对主题库版本和启用记录版本。公开站点采用可配置 Material 配色、字体、宽度、导航、列表和首页区块。后台、login、setup 复用内置 Material 样式与本地 SVG 图标。Astro 组件复用结构，原生自定义元素维护独立交互，server:defer 延迟读取主题工作台和可选页面目录。

以下命令实际执行：

```text
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.33s
cargo test --locked --workspace
    59 passed; 0 failed（汇总各 crate 的 test result）

target/debug/sloray openapi | cmp - docs/api/openapi.json
python3 scripts/check-api.py --validate
PASS OpenAPI 本地引用与唯一 operationId
python3 scripts/check-api.py --base-ref HEAD
PASS OpenAPI 向后兼容性检查
python3 scripts/test-api-contract.py
Ran 6 tests ... OK
pnpm --dir web run api:check
✨ openapi-typescript 7.13.0
pnpm --dir web run check
Result (51 files): 0 errors / 0 warnings / 0 hints
pnpm --dir web run test
tests 8 / pass 8 / fail 0
pnpm --dir web run build
[build] Complete!
```

构建仍有五个既有上游 MDX / hast-util-to-estree MODULE_LEVEL_DIRECTIVE 警告，构建退出 0。本次未添加任何 Rust/npm 依赖。Material SVG 路径与改编 symbol 附带 Apache-2.0 许可证及来源。

本轮 `./scripts/check-architecture.sh` 曾完整通过，实际输出为：

```text
== 单文件行数上限：500 行（*.rs 与 *.sh） ==
  ✓ 全部合规
advisories ok, bans ok, licenses ok, sources ok
  ✓ advisories / bans / licenses / sources 全部通过
  ✓ crate 依赖方向 / workspace 版本引用 / unsafe 禁令通过
结果：全部通过
```

最终重跑时，行数和 crate 门禁通过，但 GitHub RustSec 在线更新连续遇到 TLS connect error / unexpected eof while reading，脚本退出 1。我们没有改动依赖图，也没有放宽 deny 策略。使用本轮已更新的公告库再次执行四项完整检查（缓存提交 550efd3，2026-10-08T16:47:14+02:00）：

```text
cargo deny --offline --workspace --all-features --locked --log-level error check advisories bans licenses sources
advisories ok, bans ok, licenses ok, sources ok
```

网络失败不能视为最新在线公告检查成功。push CI 仍执行原样的在线门禁。

在 /tmp 独立 PostgreSQL 集群的 UUID 临时数据库上，实际运行 smoke-setup / dev / dev-start /
content / pages / themes / activity / search / media / migrations / backup，全部退出 0。
主题和备份在最终版本检查改动后再次执行，实际输出：

```text
PASS 主题包校验、鉴权/CSRF、并发启用冲突、发布快照、SSR 布局、样式注入隔离、群岛鉴权、恢复与删除
PASS 六条迁移 Applied；down all → up、down 1 → up、fresh，20 张表重建成功
PASS 0600 逻辑备份、SHA-256 校验、空库完整恢复，20 张表内容与迁移记录逐表一致
```

测试包括作者不能管理主题、过期库版本不能启用、保存已启用主题不会改动公开快照、启用使文章
旧 HTML ETag 返回 200，以及 Rust / Astro 默认主题契约一致。备份实际包含一个启用中的主题。
迁移、备份与 SSR 使用独立临时数据库和无 node_modules 的 dist 发布目录，不访问现有部署数据。

最终构建的真实 Chromium 浏览器回归输出：

```text
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS 上传 HTTP/S3 错误与请求编号、网络/CORS 失败、API 失败阶段及诊断脱敏
PASS Markdown 预览/分栏/清洗、未保存离开提示、移动布局、媒体复用与 Markdown 剪贴板及拒绝权限退路
PASS 主题群岛加载、CSS/布局预览、导入导出、启用快照、恢复删除、外观持久化及 360/768/1440px axe/布局审计
PASS 后台创建页面、草稿/发布/改址/导航排序/撤回/删除、页面 axe 与退出后隐藏管理入口
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

截图审阅发现主题变量曾被基础 CSS 覆盖。修复改为 cascade layer，并加入真实颜色/列数断言。桌面、移动端与深色界面经截图审阅。移动端 iframe 预览滚动到可见区域后，检查正文实际渲染。

另外实际执行 deploy/scripts/test-activate-release.sh，输出“结果：全部通过”。
使用此前编译的 /tmp/nginx-1.30.5/objs/nginx 运行 scripts/test-nginx.py，输出：

```text
nginx: configuration file ... test is successful
PASS POST 失败仅投递一次，未重放到另一 API
PASS Nginx 配置、API/安装/登录/设置/SSR 分流、真实 IP 头覆盖
PASS GET 在一个 API 返回 503 时切到健康上游
PASS 全部上游不可用时正确返回失败
```

新增 /admin/themes 与 /_server-islands/ThemeWorkbench 路径分流断言。actionlint 1.7.12、git diff --check 退出 0。新前端单元回归、主题 API 冒烟、主题浏览器流程及 20 表备份核对已接入 CI。这些改动尚未推送，以上结果不等于远程 CI 成功。

## 13. 开发启动器适配页面与主题（2026-10-09）

`dev-start.sh` 每次按冻结锁文件同步前端依赖，并检查 Node ≥22.12。API 数据库就绪后，它使用与 API / worker 相同的绝对配置路径执行 `migrate up`。迁移成功后启动 worker。迁移失败则停止本次 API / Astro。首次未配置或数据库不可达时，保留安装入口。迁移进程也纳入 Ctrl+C / SIGTERM 进程组清理，日志为私有 `migrate.log`。

实际执行 `python3 -u scripts/test-dev-start.py`，输出：

```text
PASS 首次依赖安装、旧 web 配置复用、等待数据库和迁移后启动 worker、私有日志及 Ctrl+C 清理
PASS 相对路径共用配置、worker 失败停止全部服务、未输出配置密钥
PASS 迁移失败阻止 worker，停止 API/Astro 并提示迁移日志
PASS Ctrl+C 中断迁移时清理迁移进程组及子进程
PASS 锁定依赖安装失败时不启动任何业务服务
PASS 无配置首次启动保留 /setup，SIGTERM 停止全部服务
PASS 端口冲突及两份配置时明确拒绝启动，不接管既有进程
```

在 `/tmp` 独立 PostgreSQL 集群的 UUID 临时库上执行 `scripts/smoke-dev-start.py`。
只将该一次性库降至四条迁移，保留既有文章，再调用真实启动器验证升级。
重复启动等待迁移完成和 worker 启动后，核对文章、默认页面与已启用主题未被覆盖。
实际输出：

```text
PASS 自动升级四迁移旧库到六迁移/20 表、保留原有文章、页面与主题 API/SSR/群岛可用
PASS 统一启动真实 API/Astro/worker、同源代理、自动消费媒体任务及公开 WebP 可访问
PASS 统一启动器 Ctrl+C 停止真实服务，API / Astro 端口均释放
PASS 已升级开发库重复启动幂等，不重建页面、不覆盖已启用主题或文章
```

其余实际门禁：`cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、`cargo test --locked --workspace` 均退出 0。Rust 各测试组实际为 9 / 10 / 7 / 4 / 11 / 7 / 11 项通过，合计 59 项。`pnpm --dir web run api:check`、`test`、`check`、`build` 均退出 0，实际输出摘录：

```text
ℹ tests 8
ℹ pass 8
ℹ fail 0
Result (51 files):
- 0 errors
- 0 warnings
- 0 hints
[build] Complete!
```

构建仍有前节记录的五条上游 MDX/HAST `MODULE_LEVEL_DIRECTIVE` 提示。
本次 `./scripts/check-architecture.sh` **在线执行成功**，实际输出：

```text
== 单文件行数上限：500 行（*.rs 与 *.sh） ==
  ✓ 全部合规
advisories ok, bans ok, licenses ok, sources ok
  ✓ advisories / bans / licenses / sources 全部通过
  ✓ crate 依赖方向 / workspace 版本引用 / unsafe 禁令通过
结果：全部通过
```

`deploy/scripts/test-activate-release.sh` 实际输出“结果：全部通过”。`bash -n`、Python 编译检查与 `git diff --check` 退出 0。测试完成后删除临时测试库，并停止专用测试集群。测试未访问现有开发或生产数据库。以上是本地验证，未推送，不能替代远程 CI。


## 响应式 Dock、首页编排与站点标识（2026-10-10）

本次新增第七条 expand 迁移，借用项目已有 PostgreSQL 18.6 服务，在 UUID 临时库上测试。测试没有对开发库执行迁移、清空或写入测试文章。启动阶段沙箱进程检查误判，导致开发数据库服务停止。随后已恢复原服务，并复用原数据目录。测试创建的数据库和 API/SSR/worker 进程均已清理。

实际执行 `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、
`cargo test --locked --workspace`，全部退出 0。Rust 各非空测试组为 9/10/9/4/11/7/11，合计 61 项。
`pnpm --dir web run api:check`、`test`、`check`、`build` 全部退出 0。实际输出摘录：

```text
ℹ tests 9
ℹ pass 9
ℹ fail 0
Result (61 files):
- 0 errors
- 0 warnings
- 0 hints
[build] Complete!
```

构建仍有五条既有上游 MDX/HAST MODULE_LEVEL_DIRECTIVE 提示。
`./scripts/check-architecture.sh` 在线执行成功，实际输出：

```text
advisories ok, bans ok, licenses ok, sources ok
  ✓ advisories / bans / licenses / sources 全部通过
  ✓ crate 依赖方向 / workspace 版本引用 / unsafe 禁令通过
结果：全部通过
```

`python3 scripts/check-api.py --validate` 和 `--base-ref HEAD`（相对本次开发前提交）均通过。
部署切换与回滚脚本实际输出“结果：全部通过”。
执行 smoke-migrations.py、smoke-backup.py、smoke-pages.py、smoke-themes.py、smoke-experience.py 和 smoke-dev-start.py，实际输出摘录：

```text
PASS 七条迁移 Applied；down all → up、down 1 → up、fresh，21 张表重建成功
PASS 0600 逻辑备份、SHA-256 校验、空库完整恢复，21 张表内容与迁移记录逐表一致
PASS 站点名称/Favicon 持久化、鉴权/CSRF、并发冲突、outbox、首页编排与 Astro 组件重载/文本转义
PASS 自动升级四迁移旧库到七迁移/21 表、保留原有文章、页面与主题 API/SSR/群岛可用
PASS 已升级开发库重复启动幂等，不重建页面、不覆盖已启用主题或文章
```

真实 Chromium `scripts/smoke-browser.py` 的实际输出：

```text
PASS Dock 展开/Escape、360/768/1440 布局/axe、减少动态效果、群岛独立刷新、字号持久化、专注阅读与目录
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS 设置页站点名称/Favicon 保存、页面标题/导航/RSS 同步与恢复默认
PASS 上传 HTTP/S3 错误与请求编号、网络/CORS 失败、API 失败阶段及诊断脱敏
PASS Markdown 预览/分栏/清洗、未保存离开提示、移动布局、媒体复用与 Markdown 剪贴板及拒绝权限退路
PASS 首页编排添加组件域、便笺/页面组件、保存启用、SSR 群岛加载及独立刷新
PASS 主题群岛加载、CSS/布局预览、导入导出、启用快照、恢复删除、外观持久化及 360/768/1440px axe/布局审计
PASS 后台创建页面、草稿/发布/改址/导航排序/撤回/删除、页面 axe 与退出后隐藏管理入口
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

审计覆盖 360/768/1440px、深浅模式、手机折叠及展开状态和减少动态效果。
截图使用隔离测试站点内容。以上为本地验收，未执行远程 push CI 或生产发布。


## 纯图标 Dock、随动目录与背景设置（2026-10-10）

使用已有 PostgreSQL 服务创建 UUID 临时库。测试没有对现有开发库执行迁移或写入测试内容。本次不增加数据库迁移或依赖。测试进程与临时库均由 smoke_support 清理。

实际执行 fmt、clippy（workspace/all-targets，-D warnings）、workspace test、架构门禁、
前端 api:check/test/check/build、OpenAPI validate/向后兼容检查、git diff --check，全部退出 0。
Rust 非空测试组为 9/10/10/4/11/7/11，合计 62 项。实际输出摘录：

```text
ℹ tests 11
ℹ pass 11
ℹ fail 0
Result (63 files):
- 0 errors
- 0 warnings
- 0 hints
[build] Complete!
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
PASS OpenAPI 本地引用与唯一 operationId
PASS OpenAPI 向后兼容性检查
```

构建仍有五条既有 MDX/HAST MODULE_LEVEL_DIRECTIVE 提示。
部署切换/回滚脚本退出 0，实际输出“结果：全部通过”。
smoke-themes.py 使用最新 Rust 二进制验证背景 URL/数值边界、鉴权/CSRF、并发版本、
保存与启用快照、SSR/CSS、ETag 和恢复删除，退出 0。

真实 Chromium smoke-browser.py 最终完整执行退出 0，实际输出摘录：

```text
PASS 文章/页面 SSR 目录、桌面随动/章节高亮、手机展开/锚点焦点/Escape、动态标题重载、3840px 宽度与无 JS 目录
PASS 纯图标 Dock 展开/Escape、360/768/1440/3840 布局/axe、减少动态效果、群岛独立刷新、字号持久化与专注阅读
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS 背景/遮罩/背景模糊/面板模糊预览与保存启用、导出导入、后台隔离及恢复纯色
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

浏览器回归也通过站点标识保存、Markdown/媒体/剪贴板、首页编排与主题导入导出、页面创建/发布/撤回/删除。深色、浅色、减少动态效果和宽主题 Dock 间距均覆盖。验证中修复了锚点小数像素高亮边界，以及 Astro 自定义元素 hidden=false 的 SSR 隐藏问题，并为可横向滚动的代码块增加键盘焦点。以上为本地验证，未执行远程 push CI 或生产发布。

## 页面上下文 Dock 与动作弹窗（2026-10-10）

本次按 ADR-0023 合并 Favicon 主页入口、内置页面图标、文章/后台编辑操作集、
搜索与评论 dialog、摘要和持久切页。第八条 expand 迁移只增加 pages.dock_icon，
旧页面及省略字段的旧客户端使用 article。测试使用现有 Postgres 的 UUID 临时库，
没有给开发库写入测试内容或应用迁移。

实际执行并退出 0：
`cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、
`cargo test --locked --workspace`（63 项，0 失败）、`./scripts/check-architecture.sh`、
`pnpm run api:check`、`test`、`check`、`build`（web 目录）、`git diff --check`。
OpenAPI 本地引用、与 HEAD 契约兼容检查及 6 项契约检查器测试均通过。实际输出：

```text
ℹ tests 11
ℹ pass 11
ℹ fail 0
Result (67 files):
- 0 errors
- 0 warnings
- 0 hints
[build] Complete!
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
```

构建仍显示既有上游 MDX/HAST MODULE_LEVEL_DIRECTIVE 提示。本次没有新增依赖。`deploy/scripts/test-activate-release.sh` 退出 0，输出“结果：全部通过”。先构建当前 Rust 二进制与 Astro SSR，再实际执行（统一设置 SLORAY_TEST_DATABASE_URL）：

```text
python3 scripts/smoke-migrations.py
PASS 八条迁移 Applied；down all → up、down 1 → up、fresh，21 张表重建成功
python3 scripts/smoke-pages.py
PASS 页面管理员权限/CSRF、保留地址、版本冲突、游标、发布/改址/撤回/删除、导航和 sitemap
PASS 页面 SSR 与 Markdown 预览一致、脚本/危险链接清洗、预览认证与长度限制、purge outbox、Dock 图标默认/持久化/白名单校验
python3 scripts/smoke-backup.py
PASS 0600 逻辑备份、SHA-256 校验、空库完整恢复，21 张表内容与迁移记录逐表一致
python3 scripts/smoke-dev-start.py
PASS 自动升级四迁移旧库到八迁移/21 表、保留原有文章、页面与主题 API/SSR/群岛可用
PASS 已升级开发库重复启动幂等，不重建页面、不覆盖已启用主题或文章
python3 scripts/smoke-browser.py
PASS Favicon 主页、按页面切换操作、评论取消/放弃草稿、黑色搜索弹窗、320px Dock、AJAX 节点与动画时间线连续
PASS 禁用 moveBefore 的旧浏览器路径保持 Dock 节点、CSS 动画时间及弹窗监听
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS 后台创建页面、草稿/发布/改址/导航排序/撤回/删除、页面 axe 与退出后隐藏管理入口
```

浏览器同时通过深浅主题、减少动态效果、320/360/768/1440/3840px 布局、随动目录、群岛刷新、Markdown/媒体/剪贴板、后台连续保存、点赞/审核及主题与背景配置。自定义页面选择 palette 后，公开 Dock 显示对应图标。评论取消历史返回时，URL、弹窗与输入均保留。确认放弃后，可以正常前进/后退。搜索打开 400ms 后仍停留原文章。对新旧动画移动路径都检查同一 Dock/主页节点，并校验原动画已播放时间没有归零。人工查看文章、搜索与评论截图，确认摘要、黑色遮罩和 Dock 布局符合当前要求。部署已有环境须先应用第八条迁移，或重新启动统一开发脚本完成自动迁移。本地通过不等于远程 CI。

## MD3 切页、Dock 新动作与图像聚焦（2026-10-10）

本次按 ADR-0024 移除正文缩放，采用 MD3 曲线的滑出淡出/滑入淡入。新增 Dock 操作仅在首次可见时缓动入场。Markdown 图片宽高作为正文属性保存，媒体库提供尺寸，编辑器在保存前读取外部图片缺失尺寸。文章和页面使用同一个清洗后加载控件。本次没有新增依赖或数据库迁移。真实数据库测试使用 UUID 临时库，不给开发库写入测试内容。

实际执行并退出 0：`cargo fmt --all -- --check`、
`cargo clippy --locked --workspace --all-targets -- -D warnings`、
`cargo test --locked --workspace`（63 项，0 失败）、`./scripts/check-architecture.sh`、
web 目录的 `pnpm run api:check`、`test`、`check`、`build`，以及 `git diff --check`。
实际输出摘录：

```text
ℹ tests 13
ℹ pass 13
ℹ fail 0
Result (72 files):
- 0 errors
- 0 warnings
- 0 hints
[build] Complete!
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
```

构建仍显示既有上游 MDX/HAST MODULE_LEVEL_DIRECTIVE 提示。
先构建当前 Rust 二进制和 Astro SSR，再设置 SLORAY_TEST_DATABASE_URL 实际执行：

```text
python3 scripts/smoke-pages.py
PASS 页面管理员权限/CSRF、保留地址、版本冲突、游标、发布/改址/撤回/删除、导航和 sitemap
PASS 页面 SSR 与 Markdown 预览一致、脚本/危险链接清洗、预览认证与长度限制、purge outbox、Dock 图标默认/持久化/白名单校验
python3 scripts/smoke-browser.py
PASS Favicon 主页、按页面切换操作、评论取消/放弃草稿、黑色搜索弹窗、320px Dock、AJAX 节点与动画时间线连续
PASS 禁用 moveBefore 的旧浏览器路径保持 Dock 节点、CSS 动画时间及弹窗监听
PASS MD3 前进/返回滑移淡入淡出、无缩放、Dock 新按钮缓动、图片原比例占位/聚焦/零漂移/失败、减少动态效果与无 JS
PASS Markdown 预览/分栏/清洗、未保存离开提示、移动布局、媒体复用与 Markdown 剪贴板及拒绝权限退路
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

完整浏览器回归还通过随动目录、320/360/768/1440/3840px 布局、深浅主题、主题与背景配置、首页编排/群岛刷新、搜索/评论弹窗、历史导航、自定义页面图标及无 JS 阅读。新增断言检查真实 CSS 关键帧的退出/进入曲线与方向，原有 Dock 操作不重新入场。延迟图片响应时，横图按 2:1 原始比例占位，加载完成前后容器高度及下方正文位置误差小于 0.1px。人工查看棋盘纹理的占位、聚焦中间帧和最终截图，模糊消失、色块淡出，最终透明度为 1。失败的竖图保留 1:2 比例，减少动态效果关闭模糊/渐变，无 JS 图片仍可见。媒体库复制携带 400×200 原图尺寸。手工去除属性后的外部链接在保存时恢复该派生图的真实解码宽高，并通过 API 验证正文和修订历史都保留属性。没有执行远程 push CI 或发布。

## 后台持久 Tab、Zen 过渡与统一 Toast（2026-10-10）

按 ADR-0025 将后台 Tab 放入 main 外的持久 chrome，取消 page-content 快照的默认尺寸插值，保持自动高度、contain 和顶部对齐。管理 Dock 使用服务器图标。独立页面不渲染阅读进度，文章进度轨道透明。Astro 与 Rust 登录/设置页共享彩色 Toast。弹窗开启时，通知进入弹窗的 DOM 子树并在顶层显示，保证关闭按钮可点击且不夺取输入焦点。本次没有新增依赖、数据库字段或迁移。

在上述 MD3 验证后追加并实际执行，命令均退出 0：
`cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、
`cargo test --locked --workspace`（63 项，0 失败）、`./scripts/check-architecture.sh`，
以及 web 的 `pnpm run api:check`、`test`、`check`、`build` 与 `git diff --check`。
实际输出摘录：

```text
ℹ tests 13
ℹ pass 13
ℹ fail 0
Result (76 files):
- 0 errors
- 0 warnings
- 0 hints
[build] Complete!
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
```

重新构建 Rust 二进制和 Astro SSR 后，使用 UUID 隔离数据库执行
`python3 scripts/smoke-pages.py` 与 `SLORAY_TEST_ZEN=1 python3 scripts/smoke-browser.py`，
每次只向临时库写入测试内容并自动清理。数据库连接通过 SLORAY_TEST_DATABASE_URL 提供。
完整 Chromium/axe、内容/API 与原生 Zen 输出包括：

```text
PASS 页面 SSR 与 Markdown 预览一致、脚本/危险链接清洗、预览认证与长度限制、purge outbox、Dock 图标默认/持久化/白名单校验
PASS 后台 Tab 持久且位于动效外、快照无尺寸插值、服务器图标、页面无进度/文章透明轨道、Toast 颜色/顶层、不可达图片不阻断保存
PASS 设置页站点名称/Favicon 保存、页面标题/导航/RSS 同步与恢复默认
PASS 主题群岛加载、CSS/布局预览、导入导出、启用快照、恢复删除、外观持久化及 360/768/1440px axe/布局审计
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
PASS Zen 1.23.1b 媒体/主题切页快照无拉伸、后台 Tab 保持节点、Toast 顶层显示/弹窗内可点击
```

媒体保存回归主动阻断派生图片的网络请求，缺失属性仍从媒体元数据补齐为原图 400×200，并经 API 检查正文及修订均保留尺寸。封面保存不依赖新的图片下载。另创建不可达的正文图片，验证保存成功、正文不丢失、完整导航后显示黄色警告 Toast。这取代上一节“重新测量派生图尺寸”的保存策略。文章及图片 MD3 动效、零布局漂移、无 JS 阅读、手机 Dock/目录、历史与评论草稿保护等回归继续通过。

Zen 使用本机安装的 1.23.1b、原生 WebDriver BiDi 和独立临时 profile，截取媒体/主题进入动画中的帧，人工确认字体、表单和预览比例正常。截图位于 `/tmp/sloray-zen-media-transition.png` 与 `/tmp/sloray-zen-themes-transition.png`。可用 `SLORAY_TEST_ZEN=only` 单独执行 Zen 回归。该脚本仅关闭自己启动的测试浏览器。构建仍有既有上游 MDX/HAST MODULE_LEVEL_DIRECTIVE 提示，未执行远程 push CI 或发布。

## 切页叠画与 Zen 压缩回归修复（2026-10-10）

上一节的 Zen 验证不足：没有断言截图时动画确实暂停在中间位置，BiDi 截图也不能证明浏览器快照层的实际绘制。先前“切页快照无拉伸”的结论不能覆盖维护者报告的故障。重查原生动画发现旧、新快照同时可见。未指定 both 填充，新内容在延迟期提前显示，旧内容退出后又恢复可见。延迟加载的主题群岛还使快照高度与实际正文不一致。

按 ADR-0026 改用真实 main 的串行动画：加载成功后 200ms 滑出淡出，替换后 350ms
滑入淡入，保持 MD3 曲线、前进/返回方向与无缩放。跳过原生快照层，Dock 与后台 Tab
继续持久化。退出和进入分别保持端点状态，中止导航恢复可见正文。

新的 Chromium 回归冻结真实 Web Animations API 动画，断言时间、playState、MD3 曲线、交接透明度及旧正文断开。Zen 1.23.1b 使用独立临时 profile，将退出和进入分别暂停于 120ms，并从 PNG 像素验证 240×64 标记保持原尺寸、未出现另一页的标记。标记的实际颜色也必须处于淡出或淡入状态，防止把最终页面误当中间帧。覆盖首页到文章、长文章返回首页、主题到账号、账号到主题、主题到媒体。主题群岛加载后仍保持预览高度。Dock 和后台 Tab 保持同一节点。人工查看主题退出及进入的原生截图，字体、表单和预览比例正常。

跳过快照会按规范拒绝 ready Promise。在跳过前注册拒绝处理，避免未处理的“Transition was skipped”。实际 updateCallbackDone 仍由 Astro 观察，未隐藏换页错误。连续导航回归另覆盖没有原生 View Transitions 的兼容路径、退出/进入期间取消、减少动态效果，以及网络失败转完整导航前恢复正文。保留原生 API 的独立验证也通过同样的取消与失败恢复断言，pageerror 为 0，没有用测试拦截器处理原生 ready Promise。

实际执行并退出 0：`cargo fmt --all -- --check`、
`cargo clippy --locked --workspace --all-targets -- -D warnings`、
`cargo test --locked --workspace`（各 crate 合计 63 项，0 失败）、
`./scripts/check-architecture.sh`、web 的 `pnpm run api:check`、`test`、`check`、`build`，
以及 `git diff --check`。本次没有 Rust、依赖或数据库迁移变更。
实际输出摘录：

```text
ℹ tests 13
ℹ pass 13
ℹ fail 0
Result (79 files):
- 0 errors
- 0 warnings
- 0 hints
[build] Complete!
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
```

在最终构建上使用 UUID 隔离数据库执行
`SLORAY_TEST_ZEN=1 python3 scripts/smoke-browser.py`，退出 0。
完整 Chromium/axe 与原生 Zen 回归实际输出包括：

```text
PASS 正文真实中间帧、串行退出/进入/交接无叠画、跳过快照、MD3 前进/返回无缩放、Dock 入场、图片聚焦/零漂移/减少动态效果/无 JS
PASS 无原生 View Transitions 的 AJAX 单一正文、连续导航取消退出/进入、Dock 节点/时间线、减少动态效果与失败完整导航前恢复正文
PASS 后台 Tab 持久且位于动效外、跳过快照、服务器图标、页面无进度/文章透明轨道、Toast 颜色/顶层、不可达图片不阻断保存
PASS 主题群岛加载、CSS/布局预览、导入导出、启用快照、恢复删除、外观持久化及 360/768/1440px axe/布局审计
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
PASS Zen serial home-post: departing 240×64, arriving 240×64, no stale pixels
PASS Zen serial long-post-home: departing 240×64, arriving 240×64, no stale pixels
PASS Zen serial themes-users: departing 240×64, arriving 240×64, no stale pixels
PASS Zen serial users-themes: departing 240×64, arriving 240×64, no stale pixels
PASS Zen serial themes-media: departing 240×64, arriving 240×64, no stale pixels
PASS Zen 1.23.1b 公众/后台切页真实中间帧无重叠/压缩、长短正文原尺寸、后台 Tab/Dock 保持节点、Toast 顶层显示/弹窗内可点击
```

Zen 截图为 `/tmp/sloray-zen-{home-post,long-post-home,themes-users,users-themes,themes-media}-{departing,arriving}.png`。标记和长正文填充仅由测试注入。构建仍有既有上游 MDX/HAST MODULE_LEVEL_DIRECTIVE 提示。未执行远程 push CI 或发布。

## 多图上传与 Material 控件整理（2026-10-11）

阅读项目架构、媒体、后台、主题与贡献文档，并核对 Material 官方按钮、图标按钮、卡片、连接式按钮组及无障碍指南。全站按操作强调程度显式使用填充、色调、描边、文字按钮。卡片使用填充、描边、抬升三种样式，取消重复的外框与悬浮缩放。编辑器切换使用连接式按钮组，保留 `aria-pressed`。操作目标至少 48px，保留键盘焦点与减少动态效果设置。规范来源列在 [主题文档](themes.md#控件与卡片)。

媒体上传支持一次选择多张，每张独立校验和报告状态，全部原图先完成直传、登记，再等待派生图。单张失败不阻断后续图片，重试只包含失败项。已登记但处理超时的图片保留在媒体库。缩略图只显示图片与浅蓝色正方形底色，移除外框及可见复制标签，保留复制操作的无障碍名称。更新列表复用图片节点，避免重复解码和丢失键盘焦点。删除后的迟到轮询响应不能恢复已删除项。

实际执行并退出 0：`cargo fmt --all -- --check`、
`cargo clippy --locked --workspace --all-targets -- -D warnings`、
`cargo test --locked --workspace`（合计 63 项，0 失败）、
`./scripts/check-architecture.sh`、`cargo build --locked --bin sloray`、web 的
`pnpm run api:check`、`test`、`check`、`build`，以及 `git diff --check`。
实际输出摘录：

```text
ℹ tests 17
ℹ pass 17
ℹ fail 0
Result (82 files):
- 0 errors
- 0 warnings
- 0 hints
[build] Complete!
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
```

最终构建使用 UUID 隔离数据库分别执行
`python3 scripts/smoke-browser.py` 和
`SLORAY_TEST_ZEN=only python3 scripts/smoke-browser.py`，均通过
`SLORAY_TEST_DATABASE_URL` 提供本机 PostgreSQL 连接并退出 0。
Chromium 回归覆盖三图上传中第二张失败、只重试失败项、图片节点及焦点保留、
迟到轮询与删除竞态、键盘复制、桌面/手机布局和浅深色 axe 检查。
另有单元测试覆盖处理轮询失败、轮询次数上限及离开页面后停止批次。
完整已有浏览器回归继续通过，实际输出包括：

```text
PASS 多图上传、单张失败不中断、仅重试失败项、焦点/解码节点保留、删除轮询竞态、图片方形无边框与浅深色/手机 axe 检查
PASS 主题群岛加载、CSS/布局预览、导入导出、启用快照、恢复删除、外观持久化及 360/768/1440px axe/布局审计
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
PASS Zen 1.23.1b 公众/后台切页真实中间帧无重叠/压缩、长短正文原尺寸、后台 Tab/Dock 保持节点、Toast 顶层显示/弹窗内可点击
```

人工检查 `/tmp/sloray-media-{desktop,dark,mobile}.png`、`/tmp/sloray-media-picker.png`、`/tmp/sloray-media-picker-mobile.png` 和首页截图，确认图片无外框、操作层级与响应布局。浏览器使用隔离测试对象服务，未验证真实 R2。本次没有依赖、数据库迁移或部署改动。构建仍有既有上游 MDX/HAST MODULE_LEVEL_DIRECTIVE 提示。未执行远程 push CI 或发布。

## Toast、登录与设置页设计统一（2026-10-11）

Toast 复用共享圆角、语义色填充表面与抬升阴影，去掉外框，关闭按钮使用本地 Material 图标与 48px 点击目标。保留 ADR-0025 的四类通知、最多四条、顶层显示、6/12 秒时长、悬停或聚焦暂停及关闭后焦点恢复。没有改成单条底部 Snackbar。浅深色均使用不透明表面，长通知在视口安全区内滚动。

登录与设置页复用 `forms.css`，默认配色对齐后台内置蓝色，读取同一浏览器浅深色偏好。登录使用窄幅填充卡片。设置按职责分组，桌面部分字段双列，手机单列。帮助文字关联字段，密码和已保存密钥不回显。站点标识的独立保存结果页与安装页也使用共享排版。手机设置导航在启用 JS 时默认折叠，键盘可展开，跨断点恢复桌面导航。无 JS 时保留展开导航。鉴权、配置校验、原子保存及秘密留空保持的业务逻辑未改动。

实际执行并退出 0：`cargo fmt --all -- --check`、
`cargo clippy --locked --workspace --all-targets -- -D warnings`、
`cargo test --locked --workspace`（合计 63 项，0 失败）、
`./scripts/check-architecture.sh`、`cargo build --locked --bin sloray`、web 的
`pnpm run api:check`、`test`、`check`、`build`，以及 `git diff --check`。
实际输出摘录：

```text
ℹ tests 17
ℹ pass 17
ℹ fail 0
Result (83 files):
- 0 errors
- 0 warnings
- 0 hints
[build] Complete!
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
```

真实 Chromium 使用最终构建和 UUID 隔离数据库执行 `python3 scripts/smoke-browser.py`，退出 0。覆盖浅深色与 320/390/1280px axe，错误登录保留邮箱且不回显密码、无 JS 登录错误文本、浏览器外观偏好、运行时设置原生保存、站点标识独立保存及后续媒体上传。Toast 检查四类表面、纯文本内容、48px 关闭和键盘焦点恢复。设置导航检查初始折叠、键盘展开、同断点保留手动选择、回桌面展开和无 JS 可用。完整已有媒体、主题、公开阅读和后台 CRUD 回归均继续通过。实际输出包括：

```text
PASS 登录页浅深色/320/390/1280px axe、错误保留邮箱不回显密码、无 JS 反馈、Toast 四类表面/48px关闭/纯文本与键盘焦点恢复
PASS 设置页浅深色/320/390/1280px axe、手机导航折叠/键盘展开/断点同步/无 JS 可用、运行时配置原生保存、密钥留空与保存反馈
PASS 设置页站点名称/Favicon 保存、页面标题/导航/RSS 同步与恢复默认
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

Toast 最终样式另经 `SLORAY_TEST_ZEN=only python3 scripts/smoke-browser.py` 验证，
退出 0，实际输出：

```text
PASS Zen 1.23.1b 公众/后台切页真实中间帧无重叠/压缩、长短正文原尺寸、后台 Tab/Dock 保持节点、Toast 顶层显示/弹窗内可点击
```

人工检查登录、设置的桌面/手机浅深色截图，以及四种 Toast 表面。截图位于 `/tmp/sloray-{login,settings}-{light,dark}-{1280,390}.png` 和 `/tmp/sloray-toasts-{light,dark}.png`。测试使用隔离 PostgreSQL 和对象服务，未验证真实 R2。本次没有依赖、数据库迁移或部署改动。构建仍有既有上游 MDX/HAST MODULE_LEVEL_DIRECTIVE 提示。未执行远程 push CI 或发布。

## 设置页浏览器 CI 断点竞态修复（2026-10-11）

`dev` 提交 `147d2c1baa5d2067655755220f6e1e20c74dc296` 的 [push CI #7](https://github.com/HelixCopex/sloray-blog/actions/runs/38102354503) 共八个作业，七个通过。失败发生在迁移作业的“浏览器交互与无障碍审计”步骤。迁移 up/down/up 和此前的真实数据库、SSR 验证均已通过。实际失败日志：

```text
AssertionError [ERR_ASSERTION]: settings navigation must collapse on mobile
false !== true
at responsive (.../web/scripts/forms-browser.mjs:9:16)
at async testSettingsDesign (.../web/scripts/forms-browser.mjs:99:3)
```

测试在 `setViewportSize()` 返回后立即读取 `details.open`，而设置页通过 `matchMedia('change')` 异步同步桌面/手机导航状态。完整本地回归也在同一断言失败，读取到手机切换前的 `true`。修复仅让测试通过 `waitForFunction` 等待目标展开状态，返回桌面后再等待导航链接可见。修复保留键盘、同一手机断点内用户选择、无 JS 和 axe 断言，不增加固定延时，不修改产品代码、Toast、依赖、数据库或部署。

实际执行并退出 0：`cargo fmt --all -- --check`、
`cargo clippy --locked --workspace --all-targets -- -D warnings`、
`cargo test --locked --workspace`、`./scripts/check-architecture.sh`，web 的
`pnpm run api:check`、`test`、`check`、`build`，以及
`node --check web/scripts/forms-browser.mjs` 和 `git diff --check`。
使用隔离 PostgreSQL 与对象服务执行 `python3 scripts/smoke-browser.py`，退出 0，
完整登录/设置/媒体/主题/公开阅读/后台 CRUD 回归通过。实际输出摘录：

```text
Rust tests: 63 passed; 0 failed
ℹ tests 17
ℹ pass 17
ℹ fail 0
Result (83 files):
- 0 errors
- 0 warnings
- 0 hints
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
PASS 设置页浅深色/320/390/1280px axe、手机导航折叠/键盘展开/断点同步/无 JS 可用、运行时配置原生保存、密钥留空与保存反馈
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

另用真实页面同步脚本与修复后的等待函数执行 100 次隔离断点切换。等待前有 99 次读取到旧状态，等待后全部通过，键盘切换、手机内保留手动状态和桌面可见性均正常。构建保留既有上游 MDX/HAST 提示。本节记录本地修复验证，远程修复 CI 结果以新提交的 GitHub Actions run 为准。

## 五版本修订历史与正文恢复（2026-10-11）

本地环境：Cargo 1.98.1、Node 26.11.1、pnpm 12.11.2、PostgreSQL 18.6。
实际执行并退出 0：`cargo fmt --all -- --check`、
`cargo clippy --locked --workspace --all-targets -- -D warnings`、
`cargo test --locked --workspace`（63 项）、`cargo build --locked --bin sloray`、
`./scripts/check-architecture.sh`、web 的 `pnpm run api:check`、`test`、`check`、`build`，
两个浏览器脚本的 `node --check` 和 `git diff --check`。
另比较 CLI OpenAPI 与已提交契约，执行 `scripts/check-api.py --validate`、
`--base-ref HEAD` 和 `scripts/test-api-contract.py`（6 项），全部通过且契约未变化。
实际输出摘录：

```text
ℹ tests 22
ℹ pass 22
ℹ fail 0
Result (88 files):
- 0 errors
- 0 warnings
- 0 hints
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
```

真实隔离数据库执行 `scripts/smoke-migrations.py`、`smoke-revisions.py`、
`smoke-content.py`、`smoke-dev-start.py`，全部退出 0。
`deploy/scripts/test-activate-release.sh` 退出 0，失败切换仍可回到前版。
实际输出摘录：

```text
PASS 九条迁移 Applied；旧修订裁剪/同时间排序/重放、down all → up、down 2 → up、fresh，21 张表重建成功
PASS 五版本裁剪、文章隔离、鉴权、并发 409、事务失败回滚、同时间排序与游标
PASS SSR 首次修订加载失败不阻断编辑器或改变文章正文
PASS 自动升级四迁移旧库到九迁移/21 表、保留原有文章、页面与主题 API/SSR/群岛可用
```

完整 `python3 scripts/smoke-browser.py` 回归及最终
`SLORAY_TEST_REVISIONS=only python3 scripts/smoke-browser.py` 专项验证均退出 0。
覆盖五卡片/相邻差异、SSR 与刷新后的纯文本 XSS 防护、仅正文重置及一次撤销、
预览/字数同步、未保存离开拦截、保存和删除期间禁用、成功刷新/裁剪、读取失败重试、
409 时保留正文与撤销，以及浅深色、390px/1280px、减少动态效果及 axe。
人工检查截图 `/tmp/sloray-revisions-desktop.png` 和
`/tmp/sloray-revisions-dark-mobile.png`。实际输出：

```text
PASS 修订五版本/相邻差异/XSS、仅正文重置/撤销/预览/字数/离开检查、保存禁用/自动刷新/失败重试/409、深色移动端 axe
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

首次沙箱内启动数据库时，因进程隔离未识别宿主机已有进程，启动尝试使开发库停止。已在宿主机恢复，后续数据库验证均使用自动清理的隔离库。依赖审计在宿主机执行，以允许更新 RustSec 缓存。构建保留既有 MDX/HAST MODULE_LEVEL_DIRECTIVE 提示。新数据迁移未对日常开发库或生产库执行，已裁剪修订不会由 down 或二进制回滚恢复。未执行推送、远程 CI 或发布。

## 后台导航、Markdown 与移动端 Lighthouse（2026-11-15）

在本机以 Astro 生产构建和更新依赖后重新编译的同源 API 运行 Lighthouse 13.6.0。Chromium 151 使用默认移动端模拟（412 × 823、4 倍 CPU 限速）。首页、原有文章和关于页使用开发库的当前公开主题及背景。[测试 Markdown](markdown-sample.md) 的发布和登录后台审计使用隔离 PostgreSQL 库。

| 页面 | 性能 | 无障碍 | 最佳实践 | SEO |
|---|---:|---:|---:|---:|
| 首页 | 100 | 100 | 100 | 100 |
| 原有文章 `/posts/hello` | 100 | 100 | 100 | 100 |
| 关于页 | 99 | 100 | 100 | 100 |
| GFM 测试文章 | 94 | 100 | 100 | 100 |
| 后台评论页 | 96 | 100 | 100 | 100 |
| 含样稿的文章编辑页 | 100 | 100 | 100 | 100 |

原有文章优化前性能 86、CLS 0.266。最终构建连续三次性能均为 100、CLS 0.006。
移动目录在首次绘制前收起，启用交互后复用服务端已经生成的目录链接。

Chromium 在 320px 暗色与 1280px 浅色下验证了样稿的表格、任务列表、长代码、脚注往返和
键盘展开详情，正文 axe 的 WCAG 2.0/2.1 A/AA 违规数均为 0。预览、公开文章和独立页面生成相同正文。
`SLORAY_TEST_ZEN=1 python3 scripts/smoke-browser.py` 退出 0，覆盖后台高亮的横移、窄屏换行、
减少动态效果，以及 Chromium 和 Zen 中的页面交接。

更新 Cargo.lock 后，架构门禁输出 `advisories ok, bans ok, licenses ok, sources ok`。
Rust 工作区 63 项测试通过，Clippy 与 Rust 1.94.1 全目标检查通过。新二进制在临时 PostgreSQL
库通过 setup、content、search 和 media 回归，覆盖多实例会话、中文索引重建、预签名上传和
WebP 派生。前端测试输出 `25 pass, 0 fail`，Astro 输出 `0 errors, 0 warnings, 0 hints`。

## 目录、引用、GitHub 提示块与 Mermaid（2026-11-15）

[测试 Markdown](markdown-sample.md) 包含一组嵌套引用、五类 GitHub 提示块，以及带中文标题和描述的
流程图、时序图。Chromium 在开发服务器上打开这篇文章，首屏未下载 Mermaid，滚动至图表后两幅图
共用一次本地引擎请求。390px 视口可完整显示流程图，320px 视口下宽图在组件内部滚动。

浏览器回归使用隔离 PostgreSQL 库，把同一份样稿发布到公开页，并在登录后的编辑器中修改预览。
检查涵盖目录链接、嵌套引用、五种提示、图表、深色、无 JavaScript 阅读及代码回退。
前端单测 `28 pass, 0 fail`，Astro `0 errors, 0 warnings, 0 hints`，Chromium 与 Zen 回归通过。

使用同源 API 和 Astro 生产构建运行 Lighthouse 13.6.0，沿用默认移动端模拟。
六个页面的无障碍、最佳实践、SEO 每轮均为 100。性能实测如下。

| 页面 | 性能（各轮） |
|---|---|
| 首页 | 98 |
| 开发库文章 `/posts/hello`，含站点背景与样稿 | 88、95、99（中位数 95） |
| 关于页 | 100 |
| 隔离库中的公开样稿 | 100 |
| 后台评论页 | 96 |
| 含完整样稿的编辑页 | 89、95、97（中位数 95） |

编辑页的屏外预览块延迟排版，进入预览前恢复完整布局。开发库文章和编辑页的首轮性能低于 90，
总阻塞时间分别为 480ms 和 430ms。两页均在滚动到图表附近时才下载图表引擎。

## LaTeX 公式与冷启动首屏（2026-11-16）

[测试文章](markdown-sample.md) 用同一组鸟类观测数据演示行内下标、分数、求和以及按数量加权。
服务器直接输出 5 个行内 MathML 和 2 个独立 MathML。移动端 412px 可完整看到两道公式，
320px 时长公式在公式栏内滚动，键盘可以聚焦该栏。关闭 JavaScript 后公式仍可阅读。
在同一移动视口下对比生产构建修改前后的截图，文章标题、摘要、目录、首段、引用，以及编辑页
顶栏和表单的位置、尺寸均一致。

Lighthouse 13.6.0 使用 Chromium 151 的默认移动端模拟，412 × 823、4 倍 CPU 限速。
每轮启动新的 Chromium 进程、临时浏览器配置和 Astro 生产服务，监听就绪后直接审计目标 URL。
公开页使用开发库文章 `/posts/hello` 及其站点背景。编辑页在隔离库中通过正常登录与写作 API
还原相同的标题、标签、正文和最近五份修订，确认每轮都到达真实编辑表单。

| 页面 | 第一次性能 | 第二次性能 | 第三次性能 | 各轮 LCP（秒） | 各轮总阻塞时间（毫秒） |
|---|---:|---:|---:|---|---|
| 公开测试文章 | 100 | 99 | 99 | 1.51 / 1.96 / 1.86 | 25 / 0 / 0 |
| 已登录的文章编辑页 | 98 | 98 | 98 | 1.82 / 1.82 / 1.82 | 0 / 0 / 99 |

六份报告的无障碍、最佳实践和 SEO 均为 100，最大 CLS 为 0.0061。

阅读页单独加载目录样式，媒体选择器只在使用它的页面加载样式。较大的样式表使用可缓存的独立资源。
同一篇文章的冷启动对照中，独立样式表将首份 HTML 从约 98 KB 降至 57 KB。长文按章节延迟屏外排版，
目录滚动时只测量当前及相邻标题。默认无衬线主题优先匹配本机已安装的简体中文字体，公式与正文均无须下载字体。
编辑页在每个请求中复用一次会话查询，并行读取文章与修订，只在恢复正文时解析修订原文。
在 320、412 和 1200px 视口对比了长文首屏。在开启和关闭 JavaScript 的 Chromium 中，
浏览器自带的查找均能定位到末尾脚注，脚注链接可以往返，打印时展开全文。移动端初次读取 Chromium
无障碍树时只枚举附近章节，键盘操作、焦点跳转或滚动会恢复全文布局。
编辑页修订区保留同样的 266 行差异，DOM 元素由 1,077 减至 811，412px 和 1200px 的差异区截图逐像素一致。

前端单测输出 `32 pass, 0 fail`，Astro 检查 `0 errors, 0 warnings, 0 hints`。OpenAPI 契约检查、
生产构建、Chromium 与 Zen 浏览器回归通过。Rust 工作区 63 项测试通过，格式、Clippy、架构门禁及发布回滚测试通过。
`cargo deny` 输出 `advisories ok, bans ok, licenses ok, sources ok`。对比更改前后的锁文件，
`pnpm audit --prod` 返回同样的 12 个既有公告编号，公式依赖采用已修复的 KaTeX 0.19.1。

## Mermaid 聚焦、展开动效与字体（2026-11-16）

Mermaid 使用无外描边的圆角填充表面，节点、文字、连线与当前主题的语义色一致。
延迟同源引擎响应时，图表由模糊占位转为清晰绘图，显示区域高度和后续正文位置均保持不变。
412 × 823px 视口的显示区域实测始终为 448px，包含源码摘要的组件始终为 512px。
宽图和高图在区域内滚动，读者主动展开源码时正文增加源码所需空间。加载中打开的源码在成图后保留展开状态。

浏览器回归验证手机目录和 Dock 的展开中间帧，展开时组件尺寸位于起始值与最终值之间。
关闭、快速反向点击、Escape、断点变化、减少动态效果与局部导航均清理动画。
目录链接立即收起目录并交接标题焦点，保留原生锚点定位。关闭 JavaScript 时保留原生目录和图表源码。

本机 Chromium 的字形检查确认普通公式变量使用 `TimesNewRomanPS-ItalicMT`，数字和运算符使用
`TimesNewRomanPSMT`。显式特殊数学字母继续保留其数学语义，缺少 Times New Roman 时使用衬线回退。
Google Fonts 的 CSS 与字体文件均实测返回 HTTP 200，代码和编辑器使用 JetBrains Mono 并保留默认连字。
在线字体在页面加载后请求，`font-display: optional` 避免较慢字体响应替换正在阅读的文字。

编辑预览中的 Mermaid 已有稳定显示区域，取消该组件重复的屏外尺寸估计。修订恢复按钮的读屏名称
包含完整的可见按钮文字和版本时间。

最终生产构建使用 Lighthouse 13.6.0 的默认移动端模拟（412 × 823px、4 倍 CPU 限速）。
每轮重新启动 Chromium、临时浏览器配置与 Astro 服务。公开页使用开发库的 `/posts/hello`，
编辑页在隔离库中还原同一份正文和最近五份修订。连续六份报告的性能如下。

| 页面 | 第一次性能 | 第二次性能 | 第三次性能 | 各轮 LCP（秒） | 各轮总阻塞时间（毫秒） |
|---|---:|---:|---:|---|---|
| 公开测试文章 | 99 | 97 | 98 | 1.96 / 1.97 / 1.97 | 43 / 142 / 122 |
| 已登录的文章编辑页 | 94 | 97 | 98 | 1.82 / 1.81 / 1.81 | 239 / 121 / 8 |

六轮 CLS 均为 0，无障碍与 SEO 均为 100。前两轮文章的最佳实践为 100，其余四份为 96。
后四轮出现 Google Fonts DNS 解析失败、网络变化或连接关闭，第三轮文章的外部站点背景也发生连接关闭。
这些网络错误按报告原样保留，字体不可达时使用系统等宽回退。

最终浏览器回归退出 0，覆盖 Chromium 和 Zen 1.24.2b。前端输出 `32 pass, 0 fail`，
Astro 检查 `0 errors, 0 warnings, 0 hints`，OpenAPI 检查与生产构建通过。
Rust 工作区输出 63 项测试通过，格式、Clippy 与架构门禁通过，
`cargo deny` 输出 `advisories ok, bans ok, licenses ok, sources ok`。

## 连续 Dock、手机侧边竖列与切页形变（2026-11-16）

生产构建在隔离 PostgreSQL 18 库与真实 Chromium 中验证。桌面导航、页面操作和工具等距单列排列。
手机收起时居中横排。展开后移至右侧 66px 宽的单列胶囊。320 × 320px 视口注入 16 个额外导航项后，
列表在栏内滚动，收起按钮仍留在视口中。Escape、外部点击、焦点恢复、断点切换和无脚本导航通过。

冻结真实动画时间线，确认文章切入时栏体高度位于起止值之间，新按钮透明度介于 0 与 1。
切出时原操作立即退出交互与无障碍树，保留带 SVG 图标、无重复 ID 的 inert 绘制副本渐隐。
原有节点不重复入场。同样的操作集切换文章，不产生布局动画。快速反向时从当前绘制几何继续。
滚动区外的选项不生成退出副本。减少动态效果时没有形变动画或残留副本。禁用 moveBefore 的旧浏览器路径保留节点及既有时间线。

执行 `SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-browser.py` 退出 0，
覆盖公开页、正文动效、目录、评论、后台编辑与修订、媒体、主题及 WCAG 2.0/2.1 A/AA 审计。专项实际输出：

```text
PASS Dock 连续单列、手机右侧展开、按钮进出/栏体中间帧、快速反向/切页、320px 长栏滚动/焦点、减少动态效果与旧浏览器持久化
```

格式与 Clippy 检查退出 0，Rust 工作区合计 63 项测试通过。OpenAPI 契约检查、前端 32 项测试、
Astro 检查、生产构建、架构门禁与 `git diff --check` 通过。实际输出摘录：

```text
ℹ pass 32
ℹ fail 0
Result (98 files):
- 0 errors
- 0 warnings
- 0 hints
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
```

生产打包仍有上游 MDX 模块的 `MODULE_LEVEL_DIRECTIVE` 警告，构建成功。本次未添加依赖。
以上为本地验证，没有执行远程 push CI 或发布。

## 固定手机底栏、分阶段侧栏与模糊溶解（2026-11-16）

在生产构建与隔离 PostgreSQL 18 库中运行 Chromium。390 × 844px 的主页和文章页均逐项比较底栏图标的
坐标与尺寸，展开全过程变化小于 0.1px。展开按钮先用 220ms 脱离底栏并移动到右侧，此阶段额外选项保持隐藏。
按钮到达后再用 350ms 展开侧栏。侧栏不包含主页、搜索或文章点赞/评论的副本，桌面保持原有导航顺序。

冻结两个阶段的真实时间线，检查按钮在途位置、侧栏高度中间值与底栏表面释放槽位的宽度。
操作退出在 160ms 内从清晰变为 24px 模糊并溶解至透明，中间帧同时具有模糊与部分透明，位置没有向上滑移。
退出副本保留 SVG 图标、inert 与 aria-hidden。滚动裁切仍有效，完整可见项保留模糊边缘。

快速反向、在途切页、Escape、外部点击、减少动态效果和断点变化均通过。旧阶段没有稍后重新展开侧栏。
320 × 320px 视口注入 16 个导航项，验证独立侧栏滚动、收起按钮可见、隐藏操作立即不可聚焦及焦点恢复。
完整整站回归覆盖原有公众/后台、编辑与修订、主题预览、媒体、无脚本与旧浏览器持久节点检查，最终退出 0。
专项实际输出：

```text
PASS Dock 快速模糊溶解、手机底栏图标原位、按钮先移动后展开额外侧栏、分阶段中间帧/反向/切页取消、长栏滚动/焦点及减少动态效果
```

格式、Clippy、63 项 Rust 测试、OpenAPI、32 项前端测试、Astro 检查、生产构建与架构门禁通过。
实际输出摘录：

```text
ℹ pass 32
ℹ fail 0
Result (99 files):
- 0 errors
- 0 warnings
- 0 hints
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
```

## 设置统一绑定与手机侧栏记忆（2026-11-16）

设置字段清单见 [settings.md](settings.md)。公网设置页已接入 Astro 公共后台布局，
浏览器实测从文章列表进入设置以及增强保存后，window 标记、Dock 与后台 Tab 均为原有实例。
手机侧栏在局部切页、刷新、手机宽度调整和桌面/手机断点往返时保留展开选择。
原有分阶段展开、底栏图标原位、快速模糊溶解、长栏滚动、焦点和减少动态效果回归通过。

隔离 PostgreSQL 18 库验证管理员/作者/访客权限、CSRF、读取脱敏、空密钥保留、CDN 显式移除、
非法配置和真实不可达的新数据库均不改动配置、站点标识并发提交一成功一冲突。
无 `node_modules` 的独立 SSR 包通过无脚本运行配置保存和旧 `/admin/settings/site` 表单路径，
并验证新发 CSRF Cookie 转交、原样校验提交值及已选健康上游的单次写入。

本机编译的 Nginx 1.30.5 加载仓库生产配置，在临时证书和随机本地 TLS 端口上连接真实 Astro/API。
公网 Host 带端口，客户端注入错误转发协议、Host 和 Port。Nginx 覆盖/清除后合法来源可保存，
恶意 Origin 与错误 CSRF 均返回 403 且配置不变，CSRF Cookie 带 Secure。
Origin 检查保持开启。升级需同步主机的 Nginx 配置。发布脚本不会代替此步骤。

实际执行以下命令（数据库连接串由项目开发库提供，测试各自创建并删除隔离库）：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
./scripts/check-architecture.sh
cd web && pnpm run api:check && pnpm run test && pnpm run check && pnpm run build
# 以下从仓库根目录执行；NGINX_BIN 指向本机临时构建的 Nginx。
python3 scripts/check-api.py --validate
python3 scripts/check-api.py --base-ref HEAD
python3 scripts/test-api-contract.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" NGINX_BIN="$NGINX_BIN" python3 scripts/smoke-settings.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-dev.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-browser.py
NGINX_BIN="$NGINX_BIN" python3 scripts/test-nginx.py
deploy/scripts/test-activate-release.sh
git diff --check
```

以上命令均退出 0。Rust 工作区合计 65 项测试通过，契约兼容性检查的 6 项样例通过。
重新运行 `sloray openapi` 的内容与登记契约逐字节一致。使用 CI 固定版本和校验和取得的
actionlint 1.7.12 检查工作流退出 0。实际输出摘录：

```text
ℹ tests 34
ℹ pass 34
ℹ fail 0
Result (106 files):
- 0 errors
- 0 warnings
- 0 hints
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
PASS 设置 JSON 管理员/CSRF、读取脱敏、空密钥保留、显式清除 CDN、非法配置不落盘与站点标识版本冲突
PASS Astro 设置公共布局、CSRF Cookie 交接、无 JS 原生保存/旧表单路径与已选健康上游单次写入
PASS 真实 Nginx HTTPS 设置原生提交、Secure CSRF Cookie、非标准公网端口、恶意 Origin/转发头拦截
PASS Astro dev 实际页面、同源 API/登录/探针代理、设置公共布局/原生提交、Markdown 清洗与内容即时更新
PASS Dock 模糊溶解/分阶段侧栏/图标原位、切页/刷新/跨断点展开记忆、长栏滚动/焦点及减少动态效果
PASS Astro 设置统一布局/Dock/Tab/切页绑定、浅深色与手机 axe、侧栏刷新记忆、运行配置 JSON/无 JS 原生保存及密钥留空
PASS Nginx 配置、API/安装/登录与 Astro 设置 GET/POST 分流、Host 保留及 IP/协议/转发来源头覆盖
```

完整 Chromium 回归还覆盖正文/历史导航、评论、Markdown/公式/图表、编辑与五版本修订、媒体直传与复用、
主题预览/启用、独立页面和 WCAG 2.0/2.1 A/AA 审计。人工检查手机浅色与桌面深色设置截图，
字段和帮助文字布局正常，保存的私密输入为空。构建仍有既有上游 MDX 的 `MODULE_LEVEL_DIRECTIVE` 警告，
生产打包成功。未新增依赖。此次为本地验证，未执行远程 push CI 或发布。

## 快速切页与整站 Lighthouse（2026-11-16）

依据 [ADR-0034](adr/0034-fast-standard-navigation-motion.md)，正文切页改用 Material 3
standard-accelerate / standard-decelerate，退出 100ms、进入 200ms，位移从 48px 缩短为 24px。
总时长由 550ms 降至 300ms，缩短约 45%。时间与曲线从 CSS token 读取，同时兼容生产压缩后的
`.1s` 与未压缩的 `100ms`。Chromium 与 Zen 在时长的一半冻结真实动画，验证部分透明、单一正文、
退出结束与进入开始均透明、前进/返回方向、取消/失败恢复、持久 Dock/Tab、减少动态效果与无脚本阅读。
人工检查了退出和进入的中间帧截图，正文没有重叠或缩放。

基线中主题工作台移动端性能为 86、CLS 为 0.2413，最大移动来自异步工作台推走首屏页脚。
现在加载区域预留一屏高度，保持延迟群岛，在重点复测中性能为 100、CLS 为 0.0248。
首页小组件按父区块是否有标题选择 h2/h3，独立刷新保持同样层级和字号。修复前无障碍为 98。
Rust 自包含登录/安装页增加描述与内嵌 favicon，避免浏览器请求不存在的 `/favicon.ico`。

Lighthouse 13.6.0 使用 Chromium 151，手机保留默认 412 × 823、4 倍 CPU 与移动网络模拟，
桌面使用原生 desktop preset。每份报告启动新的 Astro 生产进程、Chromium 和临时配置，不预热目标 URL，
不关闭审计、不复用缓存。公开页在隔离库启用从当前开发站点读取的主题包，包括外部背景、19px 背景模糊与
14px 面板模糊。正文使用完整 Markdown 样稿。隔离库通过正常 API 创建封面、五份修订、独立页面、待审评论、
作者、主题和三张真实上传并派生的图片，已登录审计通过同源代理携带临时会话，核对最终 URL 与实际表单内容。
不改动开发库文章、账号或主题。

登录和安装页原有 `noindex, nofollow` 保留，原始 SEO 分数单独披露，前三项仍按 90 分门槛。
Lighthouse 拒绝给真实 404 文档评分，因此单独检查其状态与正文。旧 `/admin/settings/site` GET
继续核验 303 到 `/admin/settings`，不将目的页当成新的审计成绩。RSS、sitemap、JSON API 和 HTML 片段
属于非完整页面，沿用功能回归，不列 Lighthouse 评分。

同一生产构建共取得 42 份有效报告，手机分批执行，桌面执行完整批次。
汇总逐份重新校验报告文件、四项原始分数、目标 URL、HTTP 200、设备类型、冷缓存及 noindex 例外，实际输出：

```text
PASS 42 份报告，38 份四项 >=90，4 份 noindex 页面前三项 >=90；6 项 HTTP 响应检查通过
```

| 页面 | 手机：性能 / 无障碍 / 最佳实践 / SEO | 桌面：性能 / 无障碍 / 最佳实践 / SEO |
|---|---|---|
| 首页 | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 公开文章 | 97 / 100 / 100 / 100 | 99 / 100 / 100 / 100 |
| 关于页 | 100 / 100 / 100 / 100 | 99 / 100 / 100 / 100 |
| 独立页面 | 99 / 100 / 100 / 100 | 99 / 100 / 100 / 100 |
| 标签页 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 搜索入口 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 搜索有结果 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 搜索无结果 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 登录（noindex） | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| 安装（noindex） | 99 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| 文章列表 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 新建文章 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 编辑文章 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 页面列表 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 新建页面 | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 编辑页面 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 评论审核 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 媒体库 | 100 / 98 / 100 / 100 | 91 / 98 / 100 / 100 |
| 主题工作台 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 账号管理 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 设置 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

手机最大 CLS 为 0.0579。桌面媒体库首次填入缩略图列表的 CLS 为 0.1566、性能为 91，
为本轮最低性能分，仍超过门槛。登录/安装页 SEO 为 60，唯一剩余 SEO 扣分项是有意的禁止收录。
汇总及逐页原始 HTML/JSON 报告保存在 `.dev-cache/lighthouse-20261116/final/summary.json` 和同目录。

复现完整矩阵可执行以下命令。不传 `--theme` 时使用内置默认主题。
此次主题包和原始报告保存在忽略目录 `.dev-cache/lighthouse-20261116/`。

```bash
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/lighthouse.py \
  --theme .dev-cache/lighthouse-20261116/current-theme.json \
  --output .dev-cache/lighthouse-20261116/final
```

实际执行的其它门禁：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
./scripts/check-architecture.sh
pnpm --dir web run api:check
pnpm --dir web run test
pnpm --dir web run check
pnpm --dir web run build
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" SLORAY_TEST_ZEN=1 python3 scripts/smoke-browser.py
git diff --check
```

Rust 合计 65 项测试通过。实际输出摘录：

```text
ℹ tests 34
ℹ pass 34
ℹ fail 0
Result (106 files):
- 0 errors
- 0 warnings
- 0 hints
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
PASS 正文真实中间帧、串行退出/进入/交接无叠画、跳过快照、MD3 前进/返回无缩放、Dock 入场、图片聚焦/零漂移/减少动态效果/无 JS
PASS 无原生 View Transitions 的 AJAX 单一正文、连续导航取消退出/进入、Dock 节点/时间线、减少动态效果与失败完整导航前恢复正文
PASS Zen 1.24.2b 公众/后台切页真实中间帧无重叠/压缩、长短正文原尺寸、后台 Tab/Dock 保持节点、Toast 顶层显示/弹窗内可点击
```

生产构建保留既有上游 MDX 的 `MODULE_LEVEL_DIRECTIVE` 警告，打包成功。
本次未新增依赖、数据库迁移、版本或标签，未推送、运行远程 CI 或发布。

## 原位聚焦与持久衬底形变（2026-11-16）

依据 [ADR-0035](adr/0035-smooth-page-focus-motion.md)，切页取消正文滑移与缩放，
改为原位 8px 失焦/聚焦和淡出/淡入，保留 100ms 退出加 200ms 进入。
入场使用起始斜率为零的 Material standard 曲线：前 10ms 不透明度为 0.0285，
首个 60Hz 帧为 0.0995，避免原 standard-decelerate 首帧约 41% 的阶跃观感。

`main` 保留自然布局、跳转焦点及阅读地标。`#page-content` 独立处理聚焦。
主题的正文背景由持久的空 `#page-surface` 承接，在交接时保持可见，用 200ms standard 曲线
从旧矩形变成新矩形，不缩放文字或参与内容排版。形变中的群岛尺寸变化及下一次导航从当前绘制尺寸衔接。
结束后恢复随正文自然铺满。两个背景层统一置于 body 的隔离层内，保持页脚、Dock 和后台 Tab 在前景。
主题工作台的无脚本预览使用相同结构和样式。减少动态效果、pagehide、取消导航和失败恢复均清理临时状态。

Chromium 覆盖原生与兼容路由，逐段采样透明度/模糊半径/正文坐标。新页首帧前再次导航不会启动过期动画。
衬底专项验证 640×754 → 900×8124 与 640×12732 → 900×727 的单调尺寸变化，
保持同一节点与不变的透明度/滤镜。群岛增高和连续切页无尺寸跳变，结束后无多余滚动条。
最终无暂停播放取得 14 帧，最大帧间隔 16.8ms，正文不移动、聚焦单调、衬底持续可见。
这是本机浏览器采样结果。逐帧暂停测试另行验证完整曲线的端点与单调性。
Zen 1.24.2b 在首页/文章、长文/首页、主题/账号、账号/主题、主题/媒体的真实中间帧中验证
原位聚焦、持久衬底形变、动态岛屿原尺寸、Dock/Tab 节点保留及结束清理。
人工检查浅色衬底收缩截图及 Zen 深色进入截图，确认页脚没有被衬底覆盖，文字无叠画或压缩。

实际执行：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
./scripts/check-architecture.sh
pnpm --dir web run api:check
pnpm --dir web run test
pnpm --dir web run check
pnpm --dir web run build
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" SLORAY_TEST_ZEN=1 python3 scripts/smoke-browser.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" SLORAY_TEST_MOTION=only SLORAY_TEST_ZEN=1 python3 scripts/smoke-browser.py
```

全站交互回归通过。最终背景层级调整后再次执行聚焦/衬底与 Zen 专项。
设置页的键盘回归先等待断点事件稳定两帧，消除初跑时媒体查询恢复 Dock 偏好与按键的竞态。
Rust 共 65 项、前端共 34 项测试通过。实际输出摘录：

```text
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.64s
ℹ tests 34
ℹ pass 34
ℹ fail 0
Result (108 files):
- 0 errors
- 0 warnings
- 0 hints
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
PASS persistent surface short-long: 640×754 → 900×8124, opaque, no text movement; island resize continuous
PASS persistent surface long-short: 640×12732 → 900×727, opaque, no text movement; island resize continuous
PASS persistent surface interruption continuity / reduced motion cleanup
PASS real focus playback: 14 frames, max interval 16.8ms, stationary text / visible surface / monotonic focus
PASS Zen stationary focus themes-media: blur 2.98px → 0.98px, persistent opaque surface morph, no movement or stale pixels
```

沿用上一节的 Lighthouse 13.6.0、隔离数据库、真实认证及当前主题包，最终生产构建重新取得完整的手机/桌面矩阵。
不预热、不禁用审计，404 与 303 保留真实响应，登录/安装页保留 noindex 并披露原始 SEO 分数。
实际输出：

```text
PASS 42 份报告，评分门槛 90，0 份未达标；登录/安装页保留 noindex，SEO 单列
PASS 42 份原始报告与汇总一致；38 份四项 >=90，4 份 noindex 页面前三项 >=90；6 项 HTTP 检查通过
```

| 页面 | 手机：性能 / 无障碍 / 最佳实践 / SEO | 桌面：性能 / 无障碍 / 最佳实践 / SEO |
|---|---|---|
| 首页 | 96 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 公开文章 | 98 / 100 / 100 / 100 | 95 / 100 / 100 / 100 |
| 关于页 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 独立页面 | 99 / 100 / 100 / 100 | 99 / 100 / 100 / 100 |
| 标签页 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 搜索入口 | 98 / 100 / 100 / 100 | 99 / 100 / 100 / 100 |
| 搜索有结果 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 搜索无结果 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 登录（noindex） | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| 安装（noindex） | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| 文章列表 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 新建文章 | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 编辑文章 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 页面列表 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 新建页面 | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 编辑页面 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 评论审核 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 媒体库 | 100 / 98 / 100 / 100 | 93 / 98 / 100 / 100 |
| 主题工作台 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 账号管理 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 设置 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

手机最低性能 96、桌面最低性能 93。无障碍最低 98、最佳实践均为 100、可收录页 SEO 均为 100。
登录和安装页 SEO 仍为 60，其余三项均达到门槛，未为评分改变收录策略。
手机最大 CLS 0.1212（首页）、桌面最大 CLS 0.1566（媒体库），分别对应性能 96 和 93。
原始 HTML/JSON 报告、逐页汇总与响应检查保存在 `.dev-cache/page-focus/lighthouse/`。
构建及浏览器日志保存在 `.dev-cache/page-focus/`。复现最终矩阵：

```bash
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/lighthouse.py \
  --theme .dev-cache/lighthouse-20261116/current-theme.json \
  --output .dev-cache/page-focus/lighthouse
git diff --check
```

构建成功，保留既有上游 MDX 的 `MODULE_LEVEL_DIRECTIVE` 警告。未新增依赖、数据库迁移或版本更改。
本轮为本地验证，未推送、执行远程 CI 或发布。

## 背景与聚焦同步、过大形变淡化（2026-11-16）

依据 [ADR-0036](adr/0036-synchronized-surface-and-focus.md)，after-swap 只准备背景旧状态，
下一绘制帧同时启动背景与内容聚焦，两者使用相同的 `startTime`、standard 曲线及 200ms 时长。
动态群岛在第 100ms、180ms 改变布局时，只花费剩余的 100ms、20ms，不重新开始完整时长。
背景与聚焦结束时清理临时层，恢复正文的自然背景。

宽度或高度的双向倍率大于 2 时改用交叉淡化，恰好 2 倍保留形变。
淡化中的旧、新背景各自保持原尺寸，仅改变空绘制层的透明度。正文仍原位聚焦，不缩放或挤压文字。
连续切页保留当前各层的绘制矩形和透明度，避免中断交叉淡化时跳到端点。
减少动态效果、进入等待帧取消及 pagehide 均清理临时状态。首次 SSR 的布局和主题预览结构没有变化。

实际执行以下门禁和全站浏览器回归。测试使用隔离库，不更改开发库内容：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
./scripts/check-architecture.sh
pnpm --dir web run api:check
pnpm --dir web run test
pnpm --dir web run check
pnpm --dir web run build
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" SLORAY_TEST_MOTION=only SLORAY_TEST_ZEN=1 python3 scripts/smoke-browser.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" SLORAY_TEST_ZEN=1 python3 scripts/smoke-browser.py
```

Rust 65 项、前端 34 项测试通过。Chromium 检查原生及兼容路由，逐段采样真实动画，
验证共同起点/终点、2 倍边界、宽度/高度大变化、正反长短页、剩余时间衔接和中断淡化。
无暂停播放中，普通形变与大比例淡化均取得 14 帧，最大帧间隔分别为 16.7ms、16.8ms。
每一帧的背景/聚焦阶段一致，正文坐标恒定。这是本机采样结果，曲线和时间戳另作精确断言。
Zen 1.24.2b 检查 5 组公开/后台切页的真实中间帧，并核对共同开始时间与 200ms 结束时间。
人工检查了大比例淡化中间帧截图，正文未拉伸，Dock 保持清晰。

实际输出摘录：

```text
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.83s
ℹ tests 34
ℹ pass 34
ℹ fail 0
Result (108 files):
- 0 errors
- 0 warnings
- 0 hints
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
PASS synchronized surface twofold: morph, common 200ms start/end; no text movement or background stretch
PASS synchronized surface over-twofold: fade, common 200ms start/end; no text movement or background stretch
PASS surface retarget at 100/180ms preserves deadline / interrupted crossfade continuity / reduced-motion cleanup
PASS real synchronized morph: 14 frames, max interval 16.7ms, shared start/end and monotonic focus
PASS real synchronized fade: 14 frames, max interval 16.8ms, shared start/end and monotonic focus
PASS Zen stationary focus themes-media: blur 2.98px → 0.98px, synchronized surface morph/fade, no movement or stale pixels
```

上一轮完整的 21 页手机/桌面矩阵见前节。本轮改动只在切页期间创建绘制层，重点复查首页、文章、媒体库与主题工作台，
使用相同当前主题、冷缓存和默认限速，取得 8 份 Lighthouse 13.6.0 报告，四项均达到 90 分门槛：

| 页面 | 手机：性能 / 无障碍 / 最佳实践 / SEO | 桌面：性能 / 无障碍 / 最佳实践 / SEO |
|---|---|---|
| 首页 | 96 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 公开文章 | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 媒体库 | 100 / 98 / 100 / 100 | 92 / 98 / 100 / 100 |
| 主题工作台 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

实际校验输出：

```text
PASS 8 份报告，四项评分全部 >=90；原始报告与汇总一致
```

本轮最低性能为桌面媒体库 92，最低无障碍 98，最佳实践及 SEO 均为 100。
原始 HTML/JSON 报告和汇总保存在 `.dev-cache/page-sync/lighthouse/`。其余检查输出保存在 `.dev-cache/page-sync/`。
复现重点审计：

```bash
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/lighthouse.py \
  --theme .dev-cache/lighthouse-20261116/current-theme.json \
  --pages home article media themes --output .dev-cache/page-sync/lighthouse
git diff --check
```

构建成功，保留既有上游 MDX 的 `MODULE_LEVEL_DIRECTIVE` 警告。未新增依赖、数据库迁移或版本更改。
本轮为本地验证，未推送、执行远程 CI 或发布。

## 正文导航样式、标题字重与展开栏（2026-11-16）

Mermaid 样式由 `MarkdownBody.astro` 随页面提供，避免局部导航移除仅由客户端模块注入的样式后，
已缓存的模块不再重新注入。图表宽度按正文可用空间等比缩小。原先至少保留原宽 85% 的规则，
在 412px 手机窗口中会让约 440px 的图表超出 348px 可用宽度。
现在首页进入、历史返回/前进及直接刷新均保留模糊聚焦、稳定占位和适合正文的图宽。

Markdown 一级、二级标题对应正文 `h2`、`h3`，字重从 400 调整为 500（Medium）。
普通展开栏、Mermaid 源码栏与目录共用展开高度和内容淡入动画。保留原生 `details`、
键盘操作、无脚本阅读及减少动态效果。收起动画期间内容不能接收焦点，结束后交由原生隐藏机制处理，
避免永久设置 `inert` 影响浏览器查找。

实际执行的门禁及隔离数据库浏览器回归：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
./scripts/check-architecture.sh
pnpm --dir web run api:check
pnpm --dir web run test
pnpm --dir web run check
pnpm --dir web run build
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" SLORAY_TEST_MARKDOWN=only python3 scripts/smoke-browser.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-dev.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-browser.py
git diff --check
```

Rust 65 项、前端 35 项测试通过。新增的浏览器回归从全新首页会话开始，延迟图表引擎下载，
检查模糊占位到清晰成图的真实 CSS 过渡、320/768/1280px 图宽、标题计算字重、局部导航及历史往返。
展开栏和目录均采样展开/收起的中间帧，检查键盘反向操作、减少动态效果、动态编辑预览及无 JS 阅读。
同一导航回归分别运行在生产 SSR 和 Astro dev，完整 Chromium/axe 回归覆盖站点其余交互。

实际输出摘录：

```text
ℹ tests 35
ℹ pass 35
ℹ fail 0
Result (111 files):
- 0 errors
- 0 warnings
- 0 hints
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
PASS 首页局部导航/历史往返/刷新后的 Mermaid 模糊聚焦、稳定占位、320/768/1280px 自适应图宽与前两级标题字重
PASS 样稿 GitHub 提示、嵌套引用、两种 Mermaid 图、LaTeX 行内及独立公式、移动深色布局、实时编辑预览、图表稳定占位、目录/正文/Dock 展开收起中间帧、键盘反向切换、减少动态效果及无 JS 阅读
PASS Astro dev 实际页面、同源 API/登录/探针代理、设置公共布局/原生提交、Markdown 清洗与内容即时更新
```

构建保留既有上游 MDX 的 `MODULE_LEVEL_DIRECTIVE` 警告。本轮未新增依赖、迁移或版本更改，
未推送、执行远程 CI 或发布。

## Bold 标题、细长标签与背景岛屿（2026-11-16）

正文前两级标题、文章标题及脚注标题采用 700 字重。标签改为无描边的圆角填色胶囊，
可见高度 32px，完整链接仍有 48px 点击高度，并支持长标签换行和键盘焦点。

正文使用浅层圆角背景，脚注、评论及评论条目使用不同深度的表面色，页脚成为独立背景岛屿。
删除这些区域之间的分割线，Markdown 水平分隔保留语义并以留白显示。
后台内容列表、编辑器、编排工具栏、上传条目、修订和设置页尾也改用填色分层。
表格通过表头和交替行背景区分，嵌套引文采用圆角底色。控件焦点及强制配色的可识别边界仍保留。
手机 Dock 的底部避让放在页脚外侧，避免页脚背景被拉成大块空白。

实际执行：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --bin sloray
./scripts/check-architecture.sh
pnpm --dir web run api:check
pnpm --dir web run test
pnpm --dir web run check
pnpm --dir web run build
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-browser.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-dev.py
git diff --check
```

Rust 65 项、前端 35 项测试及全站 Chromium/axe 回归通过。既有导航回归将标题字重断言提高到 700，
继续验证 Mermaid 聚焦/缩放、目录与正文展开栏动画、历史导航和无 JS 阅读。
另在隔离库创建带标签、嵌套引文、表格、脚注和已审核评论的文章，检查 1280px 浅色、412px 浅/深色和
320px 深色四种布局。全部无横向溢出、无 WCAG AA 违规，相关岛屿边框计算值均为 0。
人工查看桌面浅色全文和手机深色页尾截图，截图保存在 `.dev-cache/island-surfaces/`，
全站浏览器输出保存在 `.dev-cache/island-surfaces-browser.log`。

实际输出摘录：

```text
ℹ tests 35
ℹ pass 35
ℹ fail 0
Result (111 files):
- 0 errors
- 0 warnings
- 0 hints
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
PASS 首页局部导航/历史往返/刷新后的 Mermaid 模糊聚焦、稳定占位、320/768/1280px 自适应图宽与前两级标题字重
PASS island appearance {"width":320,"scheme":"dark","weights":["700","700","700","700"],"touch":48,"capsule":32,"radius":"999px","surfaces":[{"selector":".reading-content > .prose","fill":"color(srgb 0.0845098 0.0923529 0.111961)","borders":["0px","0px","0px","0px"]},{"selector":".prose .footnotes","fill":"rgb(30, 32, 37)","borders":["0px","0px","0px","0px"]},{"selector":".discussion","fill":"rgb(30, 32, 37)","borders":["0px","0px","0px","0px"]},{"selector":"footer.site","fill":"color(srgb 0.0845098 0.0923529 0.111961)","borders":["0px","0px","0px","0px"]}],"overflow":false}
```

构建保留既有上游 MDX 的 `MODULE_LEVEL_DIRECTIVE` 警告。本轮无依赖、迁移和版本变更，未推送或发布。

## Mermaid 显式拖拽与紧凑图框（2026-11-17）

图表区域默认不接收 iframe 指针输入，也不阻断页面滚动。仅当图形超出可视高度时，
左下角显示“拖动图表”手柄，支持鼠标、触摸拖拽、局部滚轮、方向键、Home/End 和翻页键。
松开、取消或窗口失焦会释放指针捕获，离开页面会清理监听和观察器。图形仍保留独立沙盒、源码回退、主题重绘及模糊聚焦。

图框按绘图比例计算高度，移除原先至少 18rem 的固定占位，长图仍限制可视高度。
412px 手机样稿的时序图实测绘图高约 221px、外框 253px，仅有上下各 16px 留白。
约 2087px 的长图显示在 448px 窗口内，手柄位于窗口外的左下角，拖动时保持可见。
截图已人工查看，保存在 `.dev-cache/mermaid-pan/`。

实际执行：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --bin sloray
./scripts/check-architecture.sh
pnpm --dir web run api:check
pnpm --dir web run test
pnpm --dir web run check
pnpm --dir web run build
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" SLORAY_TEST_MARKDOWN=only python3 scripts/smoke-browser.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-dev.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-browser.py
git diff --check
```

Rust 65 项、前端 35 项测试及架构/依赖门禁通过。浏览器回归验证普通滚轮、Chromium CDP 原生触摸事件
滚动页面而不移动图形，手柄拖动只移动图形，键盘/手柄滚轮、取消捕获、历史重连、主题重绘及可见手柄的 axe 审计。
既有阅读回归改为断言实际图形与高度上限，检查 320/768/1280px 无多余空白，继续覆盖预览、错误源码及无 JS 阅读。

并行运行构建/开发复核时，既有背景动画测试曾出现一次 `island resize extended the focus deadline` 断言失败。
随后同一代码串行完整重跑通过，未修改该动画实现或断言。最终完整输出位于 `.dev-cache/mermaid-pan-browser.log`。

实际输出摘录：

```text
ℹ tests 35
ℹ pass 35
ℹ fail 0
Result (113 files):
- 0 errors
- 0 warnings
- 0 hints
advisories ok, bans ok, licenses ok, sources ok
PASS 首页局部导航/历史往返/刷新后的 Mermaid 模糊聚焦、内容比例图框、320/768/1280px 自适应图宽与前两级标题字重
PASS Mermaid 桌面滚轮/手机真实触摸穿透页面、左下角鼠标/触摸拖拽、滚轮/方向键平移、取消捕获、历史重连、主题重绘与 axe
```

触摸回归在 Chromium 手机模拟环境运行，未在实体手机上测试。构建保留既有上游 MDX 警告。
本轮未新增依赖、迁移或版本更改，未推送或发布。

## 提交前整站 Lighthouse 门槛（2026-11-18）

`AGENTS.md` 与 `CONTRIBUTING.md` 新增每次提交前的整站手机/桌面审计要求，
Performance、Accessibility、Best Practices、SEO 各项须 ≥90。维护者确认保留原有例外：
仅登录/安装页经确认设置 `noindex` 时豁免 SEO 门槛，原始分数与原因仍须单列，其他三项不能豁免。
脚本同时拒绝缺失/无效评分、低于 90 的门槛参数，使用原始值比较以免低分被四舍五入为通过。

实际重新构建 Rust 二进制和 Astro 生产产物，使用 Lighthouse 13.6.0、Chromium 151、Node 26.13.1，
在隔离测试数据库中启用内置默认主题，生成完整 Markdown、封面、修订、独立页面、评论、媒体及后台账号。
手机保留默认模拟限速，桌面使用 desktop preset。每页使用冷 SSR 进程和冷浏览器，后台通过真实会话访问。
完整运行取得 21 个页面/状态 × 两种设备，共 42 份原始 HTML/JSON 报告和 6 项 HTTP 响应检查。

审计命令等价于以下参数（本轮通过本地包装脚本注入测试连接串）：

```bash
cargo build --locked --bin sloray
pnpm --dir web run build
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" \
  python3 scripts/lighthouse.py --profiles mobile desktop --minimum 90 \
  --lighthouse .dev-cache/lighthouse-20261115/tools/node_modules/.bin/lighthouse \
  --output .dev-cache/lighthouse-20261118
python3 .dev-cache/lighthouse-20261118/verify-policy.py
git diff --check
```

完整采集进程启动时尚未保留 SEO 豁免，实际以四份 SEO 低分退出 1。维护者确认保留豁免后，
使用最终脚本的评分函数逐份复核相同原始报告，退出 0。复核同时检查页面/设备矩阵完整性、
最终 URL、工具版本、冷缓存、报告文件、`noindex` 证据及六项响应记录，没有重写原始评分。
实际复核输出：

```text
PASS 42 份报告按最终规则复核：38 份四项 >=90，4 份登录/安装页 SEO 原始分数 60 单列、其余三项 >=90；6 项 HTTP 响应检查通过；0 份未达标
```

| 页面/状态（脚本名称） | 手机：性能 / 无障碍 / 最佳实践 / SEO | 桌面：性能 / 无障碍 / 最佳实践 / SEO |
|---|---|---|
| home | 92 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| article | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| about | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| page | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| tag | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search-results | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search-empty | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| login（SEO 豁免） | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| setup（SEO 豁免） | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| posts | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| post-new | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| post-edit | 97 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| pages | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| page-new | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| page-edit | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| comments | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| media | 100 / 98 / 100 / 100 | 93 / 98 / 100 / 100 |
| themes | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| users | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| settings | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

两种设备上的登录/安装页 SEO 扣分项均只有 `is-crawlable`（有意禁止收录）。
其余适用评分最低为手机首页性能 92。桌面媒体页性能 93、无障碍 98。
两类真实 404 与旧设置路径的 303 分别在两种设备下通过响应核验，不伪造 Lighthouse 成绩。

原始报告与采集汇总 `summary.json` 保留在 `.dev-cache/lighthouse-20261118/`。
最终规则的复核汇总为 `summary-current-policy.json`，复核程序与输出分别是
`verify-policy.py`、`policy-check.log`，响应检查为 `response-checks.json`。
评分函数的 136 个针对性校验通过，`git diff --check` 退出 0。构建成功且保留既有上游 MDX 警告。
Chrono 继续使用，停止维护及依赖门禁影响记录在 [已知问题](known-issues.md)，本轮未修改依赖或添加公告豁免。
本次是本地验证，没有远程 CI 或发布结果。


## 首页稳定占位与 Mermaid 引擎预热（2026-11-18）

首页继续使用 server:defer。占位与最终组件共用标题、图标和配置文字。便笺与 RSS 直接显示
已知内容，标签和页面目录预留一行 48px 操作区域及上下边距。动态列表超过一行时自然增长，
不裁切内容。禁用 JavaScript 时保留静态文字、订阅链接和动态目录说明。
在 320、412、1280px 下延迟真实岛响应，默认主题和含页面目录的自定义主题均验证了
便笺/订阅加载前后尺寸不变、动态列表不低于预留行、无横向溢出、请求失败及无脚本回退。

Mermaid 在图表进入视口外 1000px 后，等待页面 load 和空闲时间逐个建立 opaque-origin 沙盒，
执行图表引擎。进入原有 200px 范围才发送源码并绘图。下载字节共享，执行实例仍逐图隔离。
浏览器专项检查确认预热后 mermaid.render 已存在、引擎脚本仅执行一次，而 SVG 尚未生成。
远处图表没有创建 iframe，占位尺寸不变。主题重绘保留原 iframe 和执行引擎，绘图串行处理，
离页清理队列、实例和消息监听。隐藏页面暂停预热，引擎失败或超时释放队列。

本轮评估过通过有限 SVG filter 区域缩小长文模糊范围，但实验浏览器未成功运行，无法确认
连续插值与实际绘制收益。候选的自定义属性驱动方案也存在逐帧重绘风险，因此未纳入本版。
仍保留原位页面/章节模糊。Chromium 与 Zen 回归确认现有动画、持久 Dock/Tab、取消和减少动态效果正常。

按维护者明确授权，一并提交已有的章节树/编号/高亮与当前标题交互、手机目录覆盖布局、
Dock 按压与展开曲线、二级折叠动效，以及提交前整站 Lighthouse 门禁文档和检查逻辑。
Chrono 仅豁免 RUSTSEC-2026-0543，理由与复查/移除条件见 deny.toml 及已知问题 KI-0001。

实际执行并通过：

```text
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace                 # 65 passed, 0 failed
cargo build --locked --bin sloray
./scripts/check-architecture.sh                 # advisories ok, bans ok, licenses ok, sources ok
pnpm --dir web run api:check
pnpm --dir web run test                         # 37 pass, 0 fail
pnpm --dir web run check                        # 129 files; 0 errors, 0 warnings, 0 hints
pnpm --dir web run build
python3 scripts/smoke-dev.py                    # 隔离库、真实 Astro dev
python3 scripts/smoke-browser.py                # 完整 Chromium/axe
SLORAY_TEST_ZEN=only python3 scripts/smoke-browser.py
python3 scripts/lighthouse.py --profiles mobile desktop --minimum 90
```

本轮浏览器、开发服务和 Lighthouse 命令由忽略目录中的 run-validation.py 注入独立 PostgreSQL
测试实例连接串（55440），每次创建并删除隔离测试库。准备阶段沙盒进程隔离导致开发库脚本误判，
影响进程锁并使原实例短暂退出。已恢复原 55432 实例并确认 PostgreSQL 18.7 正常，后续验证使用独立实例。
验证使用 Rust 1.98.1、Node 26.13.1、pnpm 12.21.0、Lighthouse 13.6.0、Chromium 151 和 Zen 1.24.2b。
构建仍保留上游 MDX 的 MODULE_LEVEL_DIRECTIVE 警告，退出状态为 0。

最终生产构建共审计 21 个页面/状态 × 手机和桌面。每份报告使用冷 SSR 与冷浏览器，
保留默认手机网络/4 倍 CPU 模拟及 desktop preset，后台使用真实会话。
默认主题、完整 Markdown/封面/五份修订/媒体等 fixture 与本日稍早报告一致。
手机首页对比此前的单次原始报告：性能 92 → 100，CLS 0.1810 → 0.0216，
本轮 LCP 1060ms、TBT 0ms。此对比不代表真实用户统计或多轮平均。
手机性能最低 97，最大 LCP 1658ms、最大 TBT 25ms。桌面性能最低 93，最大 LCP 853ms、TBT 均为 0。
桌面媒体库 CLS 仍为 0.1553，是已有独立问题。分类分数达标不代表全部 Core Web Vitals 达标。

实际汇总输出：

```text
PASS 42 份报告，评分门槛 90，0 份未达标（含缺失或无效评分）；登录/安装页保留 noindex，SEO 单列
PASS 42 份原始报告：38 份四项 >=90，4 份 noindex 登录/安装页前三项 >=90、原始 SEO 60；6 项 HTTP 响应检查。
```

| 页面/状态 | 手机：性能 / 无障碍 / 最佳实践 / SEO | 桌面：性能 / 无障碍 / 最佳实践 / SEO |
|---|---|---|
| home | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| article | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| about | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| page | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| tag | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search-results | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search-empty | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| login | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| setup | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| posts | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| post-new | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| post-edit | 97 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| pages | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| page-new | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| page-edit | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| comments | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| media | 100 / 98 / 100 / 100 | 93 / 98 / 100 / 100 |
| themes | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| users | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| settings | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

登录/安装页的原始 SEO 60 仅因有意 noindex，其他三项均为 100。真实 404 与旧设置路径 303
单独检查状态、正文或目标，不使用目标页或伪造错误页评分。
原始 HTML/JSON、summary.json 与 response-checks.json 位于
`.dev-cache/performance-20261118/lighthouse/`，其余日志与逐份核对输出位于同级验证目录。
逐份核对了报告存在、原始四项评分、设备、冷缓存、默认模拟、noindex 例外及完整页面矩阵。
未递增版本，未推进 main、创建发布标签或执行远程 push CI。


## 正文源码复制与 Toast/评论动效（2026-11-18）

代码块、独立公式与 Mermaid 复用右上角 `code_xml` 源码复制按钮。默认弱化，悬停和键盘聚焦时
呈现按钮背景，触屏保持可见。行内公式不添加按钮。Mermaid 移除源码折叠区。无脚本时显示
源码，绘图失败时仍可复制。预览替换内容后，复制与图表事件自动重新绑定。

复制结果复用已有 Toast。成功/普通提示停留 2500ms，警告/错误停留 6000ms，悬停或聚焦暂停
自动关闭。Toast 和评论框使用 Material 3 emphasized-decelerate（350ms）进入、
emphasized-accelerate（200ms）退出，保留 reduced-motion 支持。交互决定见 ADR-0038。

实际执行通过：

```text
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
./scripts/check-architecture.sh
  advisories ok, bans ok, licenses ok, sources ok
  结果：全部通过
cargo build --locked --bin sloray
pnpm --dir web run api:check
pnpm --dir web run test
  ℹ tests 37
  ℹ pass 37
  ℹ fail 0
pnpm --dir web run check
  Result (130 files):
  - 0 errors
  - 0 warnings
  - 0 hints
pnpm --dir web run build
  [build] Complete!
SLORAY_TEST_MARKDOWN=only python3 scripts/smoke-browser.py
  PASS 代码/独立公式/Mermaid 源码复制、行内公式无按钮、成功 Toast 2.5s 自动关闭、Toast 与评论框 MD3 进入/退出曲线
```

浏览器回归使用隔离数据库和真实登录，另覆盖 Mermaid 沙盒、桌面/手机图表拖动、320/768/1280px
宽度、深色主题、预览、错误图表源码复制、无脚本阅读、目录/正文折叠区与 axe 审计。
日志保存在 `.dev-cache/source-copy-20261118/`。

开发服务验收也实际访问运行中的 4321 端口，确认：

```text
/posts/hello HTTP 200
/src/styles/source-copy.css HTTP 200
/src/lib/source-copy.ts HTTP 200
MarkdownBody script HTTP 200
```

本次写文件期间，组件曾先引用尚未创建的 CSS，现有 Astro/Vite 开发进程缓存了失败的 SSR
模块加载。文件补齐后，通过触发 MarkdownBody.astro 重新编译恢复文章页面，未重启用户的
开发进程。后续添加新模块时先创建依赖文件，再更新导入者，避免同类热更新窗口。

本轮工具版本为 Rust 1.98.1、Node 26.13.1、pnpm 12.21.0、Lighthouse 13.6.0、Chromium 151。
最终生产构建的全量手机/桌面审计保留冷缓存与默认网络/CPU 模拟。独立测试库通过真实会话
覆盖后台。登录/安装页继续保留 noindex，仅 SEO 评分按既定规则豁免。404 与 303 响应单列验证。

实际最终全量命令与输出：

```text
python3 scripts/lighthouse.py --profiles mobile desktop --minimum 90 --output .dev-cache/lighthouse-source-copy-final-20261118
PASS 42 份报告，评分门槛 90，0 份未达标（含缺失或无效评分）；登录/安装页保留 noindex，SEO 单列
PASS 42 份原始报告：38 份四项 >=90，4 份 noindex 登录/安装页前三项 >=90、原始 SEO 60；6 项 HTTP 响应检查。
```

| 页面/状态 | 手机：性能 / 无障碍 / 最佳实践 / SEO | 桌面：性能 / 无障碍 / 最佳实践 / SEO |
|---|---|---|
| home | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| article | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| about | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| page | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| tag | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search-results | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search-empty | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| login | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| setup | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| posts | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| post-new | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| post-edit | 97 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| pages | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| page-new | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| page-edit | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| comments | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| media | 100 / 98 / 100 / 100 | 93 / 98 / 100 / 100 |
| themes | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| users | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| settings | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

登录/安装页原始 SEO 均为 60，仅因有意 noindex 单列。其余适用项逐页、逐设备达标。
桌面媒体库 CLS 0.1553 是既有独立问题，本次评分通过不代表所有 Core Web Vitals 达标。
完整 HTML/JSON、summary.json 与 response-checks.json 保存在
`.dev-cache/lighthouse-source-copy-final-20261118/`，逐份核对了完整页面矩阵、报告存在、实际四项
分数、冷缓存及默认限速。未递增版本，未推进 main 或执行远程 push CI。


## Dock 轻量搜索与评论入口形变（2026-11-18）

桌面搜索从 Dock 按钮横向展开为胶囊输入框，手机搜索位于 Dock 主栏上方。搜索是非模态
表单，不改变正文位置或滚动、不遮暗或模糊阅读内容。回车/搜索按钮查询，Esc 或收起按钮
恢复入口焦点，点击外部或 Tab 离开关闭而不抢焦点。取消后保留查询。评论保留模态框，
入口图标/框体展开并反向收回，背景 40% 暗色与 8px 模糊，表单文字不缩放。

动效按官方 Token Spec 的 CSS 表格取值：桌面搜索 300ms/200ms standard，手机搜索
250ms standard.decelerate / 150ms standard，评论展开 400ms
emphasized.decelerate / 收回 200ms standard。都通过 motion token 读取，
支持 reduced-motion、resize/软键盘视口变化、导航清理和草稿保护。评论视觉代理使用
transform，避免逐帧改变宽高/定位造成布局位移。评论、搜索、目录/正文折叠、Dock 和 Toast 的关闭均使用 Standard `cubic-bezier(.2,0,0,1)`。Dock 收回阶段和操作溶解改用 short4 = 200ms。决定见 ADR-0039。

实际开发文章请求返回 `HTTP 200`。定向浏览器已验证 1280/412/320px 搜索和 1280/412px
评论，覆盖展开/收回首中末帧、正文零位移、模态/非模态状态、回车、Esc 中断、点击外部、
焦点恢复、保留草稿、resize、无 JS 搜索链接、历史往返及 axe。

实际执行通过的代码门禁：

```text
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace                       # 65 passed, 0 failed
./scripts/check-architecture.sh
  advisories ok, bans ok, licenses ok, sources ok
  结果：全部通过
cargo build --locked --bin sloray
pnpm --dir web run api:check
pnpm --dir web run test                              # 37 pass, 0 fail
pnpm --dir web run check
  Result (134 files):
  - 0 errors
  - 0 warnings
  - 0 hints
pnpm --dir web run build
  [build] Complete!
```

最终全量 Lighthouse 清单新增 `search-open`、`comment-open`，总计 23 个页面/状态 × 手机和桌面。
两种展开状态在冷加载时点击真实入口，由标准 Accessibility gatherer 的扩展验证打开状态，
额外保存 `.state.json`（搜索非模态、评论模态），其余标准审计与分类权重保持不变。
自定义 gatherer 继续使用 Lighthouse 默认手机参数或完整桌面 preset。逐份检查真实设备类型、
冷缓存与默认网络/CPU 模拟，不以普通文章页评分替代展开状态。

实际完整浏览器与最终定向回归均通过：

```text
python3 scripts/smoke-browser.py
  PASS 编辑器新建/编辑入口与退出聚焦动画、持久 Dock/Tab、未保存链接/搜索/历史取消、前进后退与减少动态效果
  PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
SLORAY_TEST_DIALOGS=only python3 scripts/smoke-browser.py
  PASS 1280px 桌面按钮横向胶囊/手机 Dock 上方输入、MD3 tokens、正文零位移/无模态遮罩、键盘回车/Esc、点击外部、resize、减少动态效果、历史往返和 axe
  PASS 412px 桌面按钮横向胶囊/手机 Dock 上方输入、MD3 tokens、正文零位移/无模态遮罩、键盘回车/Esc、点击外部、resize、减少动态效果、历史往返和 axe
  PASS 320px 桌面按钮横向胶囊/手机 Dock 上方输入、MD3 tokens、正文零位移/无模态遮罩、键盘回车/Esc、点击外部、resize、减少动态效果、历史往返和 axe
  PASS 1280px 评论 400ms/200ms MD3 曲线、图标与容器首/中/末帧、返回入口和焦点、背景模糊、草稿保留、Esc 中断、点击遮罩、resize、减少动态效果与 axe
  PASS 412px 评论 400ms/200ms MD3 曲线、图标与容器首/中/末帧、返回入口和焦点、背景模糊、草稿保留、Esc 中断、点击遮罩、resize、减少动态效果与 axe
```

定向回归还验证了缺失 Popover API 时的普通固定定位表单，以及禁用 JavaScript 的 `/search`
链接回退。拒绝编辑器离开确认后，搜索仍然展开且保留输入焦点。评论草稿的离开确认继续生效。
原始测试日志与截图保存在 `.dev-cache/dock-search-20261118/`。

工具版本：Rust 1.98.1、Node 26.13.1、pnpm 12.21.0、Lighthouse 13.6.0、Chromium 151。
展开状态审计配置不修改默认分类审计和权重，打开状态记录与原始报告一并保留。登录/安装页
有意 noindex 的原始 SEO 分数按既定规则单列，其余适用评分不降低门槛。

实际最终全量命令与输出：

```text
python3 scripts/lighthouse.py --profiles mobile desktop --minimum 90 --output .dev-cache/lighthouse-dock-search-standard-final-20261118
PASS 46 份报告，评分门槛 90，0 份未达标（含缺失或无效评分）；登录/安装页保留 noindex，SEO 单列
PASS 46 份原始报告：42 份四项 >=90，4 份 noindex 登录/安装页前三项 >=90、原始 SEO 60；4 份展开状态证明，6 项 HTTP 响应检查。
```

| 页面/状态 | 手机：性能 / 无障碍 / 最佳实践 / SEO | 桌面：性能 / 无障碍 / 最佳实践 / SEO |
|---|---|---|
| home | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| article | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search-open | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| comment-open | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| about | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| page | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| tag | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search-results | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search-empty | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| login | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| setup | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| posts | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| post-new | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| post-edit | 97 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| pages | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| page-new | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| page-edit | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| comments | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| media | 100 / 98 / 100 / 100 | 93 / 98 / 100 / 100 |
| themes | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| users | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| settings | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

登录/安装页原始 SEO 均为 60，仅因有意 noindex 单列。其余适用项逐页、逐设备达标。
桌面媒体库已有 CLS 0.1553，分类评分通过不代表所有 Core Web Vitals 达标。
完整 HTML/JSON、summary.json、4 份展开状态 `.state.json` 与 response-checks.json 保存在
`.dev-cache/lighthouse-dock-search-standard-final-20261118/`。
未递增版本，未推进 main 或执行远程 push CI。


## Markdown 编辑器分栏联动（2026-11-18）

编写区和预览共用一体式布局，按 Markdown 块双向滚动。预览高亮跟随正文光标，
16 个带名称的格式图标支持常用 Markdown 插入。宽度不超过 600px 时上下排列。
后台“文章”导航继续处理返回列表和未保存确认。

```text
ℹ pass 38
ℹ fail 0
advisories ok, bans ok, licenses ok, sources ok
[build] Complete!
PASS 文章编辑分栏无缝排列、双向按块滚动、键入后高亮、字数位置和字体、图标格式操作/撤销、320px 视图切换
PASS 编辑器新建/编辑入口与退出聚焦动画、持久 Dock/Tab、未保存链接/搜索/历史取消、前进后退与减少动态效果
```

Rust 65 项测试、格式检查、Clippy、架构门禁、生产构建、API 契约与完整 Chromium/axe 回归
通过。最终生产构建复测 Markdown 和编辑器交互通过。Astro check 为 0 errors、0 warnings，
有一条原生文本撤销 API 的弃用提示。日志与截图位于 `.dev-cache/editor-sync-20261118/`。

按维护者更新后的验证规则，中止全量 Lighthouse。已保存 42 份报告，适用评分均达标。
这些报告是部分结果，位于 `.dev-cache/lighthouse-editor-sync-20261118/`。

## 摄影相册与成品直传（2026-11-27）

本轮使用 Rust 1.98.1、Node 26.13.1、pnpm 12.21.0、PostgreSQL 18.7、
Playwright 1.62.1、Chromium 151 和 Lighthouse 13.6.0。
对象存储和 CDN 请求使用本地协议模拟器。浏览器使用独立生产构建和临时测试库。
另用 Nginx 1.30.5 验证 HTTPS 设置保存，并通过 22 张表的逻辑备份恢复与发布回滚测试。

```text
advisories ok, bans ok, licenses ok, sources ok
ℹ tests 41
ℹ pass 41
ℹ fail 0
PASS 单桶成品直传、到期续签仅补缺档、登记幂等、EXIF 建议、106 张媒体翻页、旧链接、清单 GC 与删除
PASS 并发 setup 只创建一位管理员，单桶配置落盘，两实例自动就绪
PASS 单档失败保留其它档、登记响应丢失后直接重试登记、等待中与传输中取消
PASS 选片重开保留、键盘调序、光标插入与单次撤销、混排、无脚本阅读及恢复相册修订
PASS 8 份报告，评分门槛 90，0 份未达标（含缺失或无效评分）；登录/安装页保留 noindex，SEO 单列
```

桌面 1280 px 与手机 390 px 的浏览器测试分别选中 `display-320.webp` 和 `display-640.webp`。
两种视口打开灯箱前的高清档请求数均为 0，打开后只请求当前照片。
带方向标记的 JPEG 生成 1600 × 2600 的竖幅，全部档位合计 309190 B。
带 Display P3 的渐变与细线样片生成全部档位合计 326932 B。
样片的肤色块转成 sRGB 后实测 RGB 为 149、78、54，并与源画布的 sRGB 读数比较。

以下是针对性 Lighthouse 结果，依次列出性能、无障碍、最佳实践与 SEO。

| 页面或状态 | 手机 | 桌面 |
|---|---|---|
| 相册正文 | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 相册灯箱展开 | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 文章编辑 | 96 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 媒体管理 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

相册正文冷启动 LCP 为手机 1659 ms、桌面 603 ms。原始 HTML/JSON、分数汇总和灯箱状态证明
保存在 `.dev-cache/gallery-lighthouse-final/`。在仓库根用以下参数复测。

```bash
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" \
  python3 scripts/lighthouse.py --pages gallery gallery-lightbox-open media post-edit \
  --profiles mobile desktop --minimum 90 --output .dev-cache/gallery-lighthouse-final
```

## 访客评论无感验证与复选框补验（2026-11-29）

固定 FCaptcha 提交 `a6f4ac33c4eb7f0b149810344d8cafa0455e3dd3`，对同一批记录分别运行原规则和新规则。
语料共 95 条，其中 47 条通过无感端点采集。测试逐条对照 Rust 与上游基础分，并核验完整语料指纹。
表中的「补验」表示服务端暂不签发评论票据，访客可以继续完成复选框。

| 无感采集场景 | 自动化样本 | 原规则直接拒绝 | 新规则要求补验 | 新规则直接拒绝 | 真人样本 | 真人补验 / 直接拒绝 |
|---|---:|---:|---:|---:|---:|---:|
| 表单 | 15 | 0 | 10 | 0 | 20 | 0 / 0 |
| 独立无感验证 | 6 | 0 | 1 | 0 | 6 | 0 / 0 |
| 合计 | 21 | 0 | 11（52.4%） | 0 | 26 | 0 / 0 |

旧规则的拒绝线为 0.5，这批自动化样本最高为 0.1456，其中 5 条与真人样本同分。旧门禁检查评分移植一致性和真人误拒，允许自动化检出数为零。新门禁增加了各组样本数、自动化补验数下限和真人补验数断言。
另有独立的复选框语料，原规则和新规则均直接拒绝 9/24 条自动化记录、0/24 条真人记录。
47 条无感记录没有逐条对应的第二轮作答，无法从中计算补验后的最终拦截率。这批数据用于制定并回归验证规则，线上误判率还需独立样本估计。

本地又为每条无感记录启动了独立测试库和 API，按官方协议获取新挑战并核对实际签票。47 次 HTTP 请求全部完成，自动化签票 10 条，真人签票 26 条，其余 11 条均返回补验且未签票。双实例回归验证了补验成功后的票据可以在另一实例提交评论。浏览器回归覆盖脚本和请求超时、迟到响应、键盘操作、返回编辑、票据到期，以及补验完成后手动提交一次。

在仓库根目录执行，`FCAPTCHA_CHECKOUT` 指向上述固定提交的本地检出目录。

```bash
node scripts/check-comment-scoring.mjs "$FCAPTCHA_CHECKOUT"
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" \
  python3 scripts/smoke-comment-captcha.py "$FCAPTCHA_CHECKOUT"
```

Lighthouse 13.6.0 在生产构建上检查新增的 `comment-step-up-open` 状态。隔离代理固定返回补验裁决，页面实际运行官方无感客户端，展示未勾选的官方复选框，并保留评论正文。手机性能低于 90 分门槛，阻塞时间为 786 ms。最终手机 trace 中耗时最长的主线程任务约 391 ms，发生在固定版本客户端同步采集浏览器环境时。

| 设备 | 性能 | 无障碍 | 最佳实践 | SEO | CLS |
|---|---:|---:|---:|---:|---:|
| 手机 | 77 | 100 | 100 | 100 | 0.0010 |
| 桌面 | 92 | 100 | 100 | 100 | 0.0002 |

真实接口的逐条结果位于 `.dev-cache/comment-invisible-http-20261129-194346/`。Lighthouse 的最终报告、状态记录和 trace 位于 `.dev-cache/lighthouse-comment-step-up-shadow-20261129/`。

## 评论者网站、评论帮助与颜文字（2026-11-29）

访客与 GitHub 验证读者可逐条选填个人网站。回归覆盖了旧客户端省略字段、空值、非法地址、带凭据地址、蜜罐、CSRF、网址计数恰好达限和超限、审核通过及撤审。新表单遇到旧 API 时可继续编辑并重试。第 17 条迁移保留原有行，旧二进制在迁移后的数据库读写正常。[接口与回滚回归](../scripts/smoke-comment-policy.py)

生产构建在 320、390 和 1280 px 的浅深两种主题通过 Chromium 和 axe 检查。测试从评论标题和编辑器分别打开帮助，检查回焦、选区和草稿，验证阅读帮助产生零验证码请求。首页与后台审核页省去评论编辑器，文章上首次打开选择器才下载 48 项目录。长度测试包括 4000 个汉字和 4000 个辅助平面字符。头像跳转、GitHub 授权往返、补验返回编辑和回滚重试均使用同一份草稿。GitHub 使用本地身份提供方夹具，软键盘空间使用缩小的可视区域测试。[交互回归](../web/scripts/discussion-browser.mjs) · [帮助与选择器](../web/scripts/comment-tools-browser.mjs)

```text
PASS 真实旧 API 拒绝网站外层（422，新增 0 行），裸请求 202 且网址为空
PASS 17 条迁移 Applied；旧修订裁剪、媒体清单与页面索引迁移、down all → up、回到第八版 → up、fresh，28 张表重建成功
PASS 真实 Nginx HTTPS 设置原生提交、Secure CSRF Cookie、非标准公网端口、恶意 Origin/转发头拦截
PASS 阅读与编辑帮助、焦点/草稿、48 项颜文字分类搜索、键盘选区插入、长度上限、320/390/1280px 明暗主题 axe
advisories ok, bans ok, licenses ok, sources ok
```

在基线提交 `688f890` 的源码归档和本轮评分代码上运行相同的固定 95 条输入，输出每条的 ID、基础分与裁决。两个 JSON 文件逐字节相同，SHA-256 均为 `1359f165571d4bf4985367c47a4f647b55b0f87b44f64ae8f45d487c04ef8a06`。无感阶段 11/21 条自动化要求补验（52.4%），10/21 条直接放行，26 条标记为真人的记录全部直接放行。独立复选框组直接拒绝 9/24 条自动化，真人 24/24 条通过。两组记录之间没有可配对的第二阶段作答，无法推算这 21 条自动化的最终拦截率。

原始采集记录使用整理提交标题前的本地编号 `1c6c913`。两者对应同一 Git tree `691372e58cf6eb9a8362883e097a09c17b1b8212`。

```bash
SLORAY_CAPTCHA_RESULTS=/tmp/comment-scores.json node scripts/check-comment-scoring.mjs "$FCAPTCHA_CHECKOUT"
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-comment-captcha.py "$FCAPTCHA_CHECKOUT"
```

同轮还跑了隔离 HTTP 验证。95 次 API 的评分与离线终版逐条相差小于 `1e-8`，95 次签票、补验或拒绝的裁决相同。HTTP 记录见 `.dev-cache/comment-performance-20261129/corpus.jsonl`。该轮仅在末尾记录了二进制摘要，版本间的逐条比较以上述两个独立源码构建的离线输出为准。

六次隔离分段计时前，用官方源码和 esbuild 0.28.2 重建 FCaptcha 1.53.0，确认与仓库内发布文件逐字节一致，再向诊断副本加入时钟读数。未限速 Chromium 上，同步环境采集耗时 127–136 ms。异步采集耗时 137–142 ms，与连续十帧的 125–222 ms 观察窗口重叠。表单和输入分析各低于 1 ms，序列化约 0.1 ms，摘要 0.2–0.3 ms，工作量证明 26–439 ms，验证 HTTP 12–15 ms。其中一次快速键盘提交还需等待 1879 ms 才满足最短采集时间。旧手机报告在默认移动端模拟下的最长任务约 391 ms，与未限速分段耗时不能直接相减。

同步采集中的主要慢项各执行一次，连续帧和工作量证明都产生验证证据。此次测量没有找到结果已得到后仍重复执行的昂贵操作，也没有验证拆开同步探针仍能得到等价的时序证据。生产构建沿用官方客户端，文件 SHA-256 为 `0ddd3ce8aaf4a035df589de8abf21f9ebe0d1dad1e12806682106bcde81f546f`。分段记录在 `.dev-cache/comment-performance-20261129/stage-profiles.jsonl`，固定语料的对照在 `.dev-cache/comment-features-20261129/scoring-{baseline,final}.json`。

### 实际提交与补验等待

同一台主机的 Chromium 151.0.7922.34 交替运行冻结的基线与终版。键盘、触屏、粘贴、浏览器原生自动填充和既有自动化表单五种方式，每种各测立即提交与停留 8 秒再提交。两版各 10 次均由实际 API 拒绝，数据库均未签票。输入方式由浏览器自动化驱动，真人误判率仍使用前述 26 条带真人标签的记录。复选框时延另用只指定补验裁决的隔离夹具测量，计时终点是官方控件可见且取得键盘焦点。以下均为未限速本机实测。

| 从点击提交开始计时 | 基线 | 终版 | 每版次数 |
|---|---:|---:|---:|
| 立即提交，到表单恢复操作 | 1943 ms | 2088 ms | 5，中位数 |
| 已填写 8 秒，到表单恢复操作 | 425 ms | 415 ms | 5，中位数 |
| 立即用键盘提交，到补验框可操作 | 2284 ms | 2528 ms | 1 |
| 已填写 8 秒，原生自动填充后提交，到补验框可操作 | 599 ms | 438 ms | 1 |

另测终版填写个人网站的两次提交，使用粘贴和原生自动填充的流程都保留了公开网址，隐藏蜜罐为空，实际 API 仍拒绝自动化。两种补验路径的耗时变化方向不同，样本不足以确认终版更快。26 次逐次浏览器记录、两版构建摘要见 `.dev-cache/comment-performance-20261129/paired.jsonl` 和 `versions.sha256`。可用[本地计时方法](development.md#5-本地验证)复测。

原始手机 77 分报告中，总阻塞时间为 785.6 ms，在满分 30 分的 TBT 项扣了 18.9 分。LCP、首次内容绘制和速度指数分别扣了 3.0、1.1 和 0.3 分，CLS 为 0.001，该项满分。终版普通评论三次手机 TBT 均为 0 ms，补验三次分别为 423、470 和 376 ms，CLS 三次均约为 0.001。三次分数高于原来的单次 77 分，但仍未满足逐次 90 分的门槛，且不同挑战的工作量证明耗时会波动。

### 最终构建的 Lighthouse 结果

Lighthouse 13.6.0、Chromium 151、冷缓存及默认网络和 CPU 模拟。每格依次列出性能、无障碍、最佳实践和 SEO。补验使用本地裁决夹具，检查真实官方复选框已显示且未勾选，评论正文仍在。三次手机补验是本轮登录前评论流程中未达标的状态。

| 状态 | 次数 | 手机 | 桌面 |
|---|---:|---|---|
| 访客评论框 | 1 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 访客评论框 | 2 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 访客评论框 | 3 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 复选框补验 | 1 | 87 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 复选框补验 | 2 | 86 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 复选框补验 | 3 | 89 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 阅读评论帮助 | 1 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 从访客编辑器打开帮助 | 1 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 从本站账号编辑器打开颜文字 | 1 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 从访客编辑器打开颜文字 | 1 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

终版共 20 份报告，其中 3 份手机补验性能低于 90，所有无障碍、最佳实践和 SEO 评分均为 100。原始 HTML、JSON 以及弹窗状态证明位于 `.dev-cache/comment-features-20261129/` 下的 `lighthouse-composer/`、`lighthouse-panels/`、`lighthouse-guest-faces/`。使用生产构建复测可执行以下命令。

```bash
export SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)"
python3 scripts/lighthouse.py --profiles mobile desktop --pages comment-open comment-step-up-open \
  --runs 3 --minimum 90 --output .dev-cache/comment-audit/composer
python3 scripts/lighthouse.py --profiles mobile desktop --pages comment-help-open comment-composer-help-open \
  comment-faces-open comment-guest-faces-open --minimum 90 --output .dev-cache/comment-audit/panels
```

## 2026-12-01 标签网络、链接名和搜索关联度

本地 PostgreSQL 18.7 的隔离测试库中有 4,096 个公开标签，组成 2,048 对互不相连的标签。
首页 API 在一次测量中用时 12.46 ms，返回的 18 个节点包含 9 条真实配对。
对一个选择性前缀运行 `EXPLAIN ANALYZE`，默认计划使用了名称和链接名的两个 SP-GiST 索引，耗时 1.40 ms。
同机连续 25 次 HTTP 搜索的中位数为 4.18 ms，P95 为 7.35 ms。[数据库用例](../scripts/smoke-tag-discovery.py)

Chromium 从首页普通链接开始遍历 241 个标签的 6 页目录，逐项核对链接，无重复或遗漏。
关闭 JavaScript 后，320、390、768 和 1440 px 四种宽度均能切换中心标签并访问归档。
另在真实 API 上修改链接名，用新名字搜索并进入归档，验证了标签命中、共现来源和草稿隔离。
浅色桌面与深色手机上的密集标签组件均通过 axe WCAG A/AA 检查。[布局用例](../web/scripts/tag-network-browser.mjs)，[搜索与改名用例](../web/scripts/search-tags-browser.mjs)。

Lighthouse 13.6.0 对首页、公开标签目录、标签搜索结果和已登录的标签管理页分别执行一次手机和桌面冷缓存审计。
8 份报告的 Performance、Accessibility、Best Practices、SEO 均为 100。原始报告保存于
`.dev-cache/tag-discovery/lighthouse/`，逐页数据见其中的 `summary.json`。

## 2026-12-01 首页主题分组和交互动效

密集首页夹具包含 3 个主题、18 个可访问的标签和一个共 241 项的目录。Chromium 在 1440 px 浅色桌面和 390 px 深色触屏仿真中逐帧检查了开合、反向操作、按下反馈和取消。按 Esc 收起后焦点回到组标题，连续两次局部刷新均保留已展开的分组。两种环境的标签区 axe WCAG A/AA 检查均为零发现。[交互用例](../web/scripts/tag-topic-motion.mjs)

在 320、390、768、1440 px 四种宽度关闭 JavaScript 后，所有主题仍可展开，18 个归档链接的触控目标均至少为 48 px，页面没有横向溢出。沿目录翻过 6 页，241 个标签地址均只出现一次。[首页与目录用例](../web/scripts/tag-network-browser.mjs)

真实 PostgreSQL 测试库中，4,096 个标签组成 2,048 对独立主题，首页选出了 9 组共 18 个标签，本机一次网络接口读取耗时 26.65 ms。选择性前缀查询命中名称和链接名的两个 SP-GiST 索引，25 次本地 HTTP 搜索的中位耗时为 3.22 ms、P95 为 7.72 ms。另用全部 18 篇文章都带有同一通用标签的样本验证，三个主题仍分别展示。[数据库用例](../scripts/smoke-tag-discovery.py)

在真实搜索页打开排序说明，1280 px 视口中的按钮横向与纵向位移均为 0 px。切换系统减少动态效果会立即结束展开动画，按压中的按钮也会清理水波纹。320 px 无脚本访问与按新链接名查找文章、共现标签和归档的流程均通过。[搜索回归](../web/scripts/search-tags-browser.mjs)

Lighthouse 13.6.0 对生产构建的首页、同时展开两个主题的首页、标签搜索结果页各做一次手机和桌面冷缓存审计。6 份报告的性能、无障碍、最佳实践和 SEO 均为 100。展开状态的两份报告同时核对了两组可见链接。原始结果保存在 `.dev-cache/tag-explore/lighthouse-final/`。

## 2026-12-01 独立页面、图标与友链申请

在隔离 PostgreSQL 和生产 SSR 构建中验证了旧 Markdown 页、六种区块、整页草稿预览和修订载入。Chromium 实际执行了沙箱内的 TypeScript。匿名访客填写友链表单，管理员在 360 px 宽的审核页选组收录，访客刷新后可见新卡片。审核期间分组改动会返回 409，待审申请仍可重试。测试覆盖手机编辑和审核的 axe WCAG A/AA 检查。[页面浏览器用例](../web/scripts/page-composer-browser.mjs) · [申请与审核用例](../scripts/smoke-friend-requests.py)

22 条迁移的 down、up 与 fresh 通过。已占用的 `/friends` 得以保留，新友链页使用 `/friends-2`。旧版 API 可以更新正文并保留编排及扩展图标。31 张表完成逻辑备份与恢复核对，发布切换和失败回滚脚本全部通过。

Lighthouse 13.6.0 对下列状态分别执行一次冷缓存定向审计。手机报告在 `.dev-cache/page-composer-lighthouse/`，桌面报告在 `.dev-cache/page-composer-desktop/`。

| 设备 | 页面状态 | Performance | Accessibility | Best Practices | SEO |
|---|---|---:|---:|---:|---:|
| 手机 | 友链 | 98 | 100 | 100 | 100 |
| 手机 | 展开访客申请表 | 98 | 100 | 100 | 100 |
| 手机 | 已登录管理员审核待处理申请 | 100 | 100 | 100 | 100 |
| 桌面 | 友链 | 100 | 100 | 100 | 100 |
| 桌面 | 展开页面修订历史 | 100 | 100 | 100 | 100 |

## 2026-12-01 页脚链接与站长账号

Chromium 验证了主题工作台的添加、排序、删除、预览和启用操作。1280px 下两个公开链接同在一行，320px 下自动换行，点击区域高 48px。账号页的桌面浅色和手机深色均通过 axe 检查。浏览器分别使用 JavaScript 和原生表单保存头像、修改密码并重新登录。

隔离 PostgreSQL 的账号测试记录如下。

```text
PASS 单站长登录、历史管理员及作者会话失效、保留原记录、拒绝增设账号
PASS 头像输入与 CSRF、站长评论实时切源、首字跳过下载、恢复自动来源重新排队
PASS 当前密码校验、并发改密只有一个成功、并发旧密码登录与原有会话失效、新密码可登录
```

GitHub 和 QQ 的公开测试账号均取回 WebP。Cravatar 已验证缺图时显示错误并保留原头像。有图的 Cravatar 邮箱未做实网验证。24 条迁移通过重建、回滚和再升级，逻辑备份恢复后逐表比对 32 张表。发布切换和回滚脚本输出 `结果：全部通过`。

Lighthouse 13.6.0 定向审计结果如下。账号页的两个设备均使用站长会话。改密后的登录页带有既定的 noindex，原始 SEO 分数单列。报告在 `.dev-cache/account-footer-final/` 和 `.dev-cache/account-footer-audit/`。

| 设备 | 页面状态 | 性能 | 无障碍 | 最佳实践 | SEO |
|---|---|---:|---:|---:|---:|
| 桌面 | 账号设置 | 100 | 100 | 100 | 100 |
| 手机 | 账号设置 | 100 | 100 | 100 | 100 |
| 手机 | GitHub 头像输入 | 97 | 100 | 100 | 100 |
| 手机 | Cravatar 头像输入 | 100 | 100 | 100 | 100 |
| 手机 | QQ 头像输入 | 100 | 100 | 100 | 100 |
| 手机 | 新增页脚链接 | 100 | 100 | 96 | 100 |
| 桌面 | 改密后的登录页 | 100 | 100 | 100 | 60（豁免） |
| 手机 | 改密后的登录页 | 99 | 100 | 100 | 60（豁免） |

## v0.2.0 Markdown 公开快照与生产 SSR（2026-12-01）

使用独立 PostgreSQL 数据库和 Astro standalone 运行 `scripts/smoke-render.py`。旧读路径与新读路径的文章、页面 HTML 相同。测试将正文及评论 Markdown 解析入口替换为抛错函数，冷读、并发访问、再次访问和 304 均成功。另用 `pnpm --dir web run test:render` 验证同一未命中键的并发请求共用一次加载、两次访问准入、按字节淘汰、媒体删除和分块复用。

`scripts/smoke-render-worker.py` 在真实数据库验证候选回填与切换、失败重试、旧任务晚到、worker 中止后的租约接管，以及等待公开源追平后回滚。迁移和备份冒烟分别验证 25 条迁移可重放，以及逻辑恢复后 39 张表逐表一致。可用 `scripts/measure-render.py --output /tmp/render.json` 在有测试库创建权限的目标机器上比较生产构建的两条读路径。

### 双核目标机器容量对照

2026-12-01 在 2 vCPU、1,973 MiB RAM 的 Debian 主机上运行 release Rust、生产 Astro standalone、Node 26.13.1、隔离 PostgreSQL 18.7、两个 API 和一个独立渲染 worker。测试使用 6,040 字节文章、8 并发、3 轮。每种模式每个场景 144 次。1,152 次回环 HTTP 请求全部返回 200。每轮切换读路径和重启 SSR，长尾场景内每个键只访问一次。下表的吞吐使用总成功数除以总时间，P95 对同一场景三轮的全部成功请求取最近秩。

| 场景 | 请求时渲染，req/s | 读取成品，req/s | 请求时渲染 P95 | 读取成品 P95 |
|---|---:|---:|---:|---:|
| 热门文章 | 31.8 | 83.9 | 321.0 ms | 138.0 ms |
| 长尾文章首次读取 | 38.7 | 73.6 | 254.6 ms | 145.2 ms |
| 首页、文章、页面和两个 API 混合 | 89.9 | 204.4 | 211.3 ms | 87.3 ms |
| 后台生成三篇约 72 KB 大稿期间阅读热门文章 | 33.2 | 78.7 | 309.3 ms | 130.8 ms |

混合流量的请求快慢差异很大。合并样本 P50 从 75.9 ms 降至 32.2 ms。若先计算每轮 P50 再取三轮中位数，则从 15.5 ms 升至 24.5 ms。小样本短测不足以推断该场景的典型请求延迟。成品模式混合轮次的连接池获取 P95 分别为 API 1 的 2.11–3.00 ms、API 2 的 1.24–3.75 ms。SSR 进程采样峰值为 154.1 MiB，独立 worker 加 Node 子进程为 165.8 MiB。128 MiB 是热点缓存预算，两组均保留 worker 以比较写入竞争。以上数据不包含 OpenResty、TLS 或公网延迟。

本机同样 1,152 次成功，热门文章从 66.5 提升到 164.6 请求/秒，P95 从 157.6 降至 57.4 ms。可在目标机器使用相同脚本复测。SV1 数据文件 SHA-256 为 `1134449889c337acc4948228fbcb671e5a09ec0008a95ab58663a02622486635`。

## v0.2.1 中英文 README、安全策略与 GitHub 安全功能（2026-12-03）

本次改动只涉及文档、社区文件与 GitHub Actions 配置。本地实际执行：

```bash
actionlint .github/workflows/*.yml
git diff --check
# 另用内联 Python 检查新增 YAML 解析、相对链接和标题锚点
```

`actionlint 1.7.12` 退出码为 0，仓库全部 6 个工作流通过检查。新增的 3 个工作流、`dependabot.yml` 和 3 个 issue 模板均能解析。README、SECURITY、CONTRIBUTING、AGENTS、部署与开发文档里的相对链接和标题锚点全部存在。`git diff --check` 无输出。

通过 GitHub API（管理员权限）核对仓库设置，下列值均来自 API 返回值：

```text
secret_scanning=enabled secret_scanning_push_protection=enabled
dependabot_alerts=enabled dependabot_security_updates=enabled
private_vulnerability_reporting=enabled code_scanning_default_setup=not-configured
allow_merge_commit=false allow_squash_merge=false allow_rebase_merge=true
delete_branch_on_merge=true
rulesets=linear-history(dev,main) / main-publishing-authority(main, 8 required checks)
          / immutable-release-tags(v*)
```

`secret_scanning_validity_checks` 与 `secret_scanning_non_provider_patterns` 属于 GitHub Secret Protection 的附加能力，当前仓库计划下不可用，保持禁用。

推送后远程执行结果：

| 工作流 | 提交 | 结果 | 运行 |
|---|---|---|---|
| CI | `949c246` | 八项检查全部 success，发布作业 skipped | [46938526600](https://github.com/HelixCopex/sloray-blog/actions/runs/46938526600) |
| CodeQL | `949c246` | Rust / JavaScript-TypeScript / Actions 三项 success | [46938526472](https://github.com/HelixCopex/sloray-blog/actions/runs/46938526472) |

Dependency Review 只在 pull request 上运行，本次直接推送 `dev` 未触发。OpenSSF Scorecard 在 `main` 推送和每周计划时运行。文档与配置改动没有执行 Lighthouse 全量审计或本地全量测试。

## v0.2.1 发布与按路径 CI（2026-12-03）

`4004f6a` 的 dev CI 与 CodeQL 成功后，维护者批准 v0.2.1。`main` 快进到该 SHA，创建注解标签 `v0.2.1` 并原子推送。远程结果：

| 工作流 | 提交 | 结果 | 运行 |
|---|---|---|---|
| CI（main） | `4004f6a` | success（八项检查 + 打包 + 签署） | [46947580871](https://github.com/HelixCopex/sloray-blog/actions/runs/46947580871) |
| Deploy SV1 | `4004f6a` | success | [46950403123](https://github.com/HelixCopex/sloray-blog/actions/runs/46950403123) |
| CodeQL（main） | `4004f6a` | success | [46947580684](https://github.com/HelixCopex/sloray-blog/actions/runs/46947580684) |
| OpenSSF Scorecard（main） | `4004f6a` | success | [46947580526](https://github.com/HelixCopex/sloray-blog/actions/runs/46947580526) |

生产检查：`https://blog.sloray.com/` 与 `/readyz` 返回 HTTP 200，`/healthz` 返回
`{"status":"ok","version":"0.2.1"}`。

随后推送按路径运行的 CI 优化提交 `b08abfa` 与 ADR 提交 `481f963`。`481f963` 包含
`scripts/check-docs.py` 修改，分类偏保守，实际运行完整矩阵并通过：
[CI 46949216220](https://github.com/HelixCopex/sloray-blog/actions/runs/46949216220)。
同一提交的 [Docs 46949216484](https://github.com/HelixCopex/sloray-blog/actions/runs/46949216484)
与 [CodeQL 46949216122](https://github.com/HelixCopex/sloray-blog/actions/runs/46949216122) 也成功。

本地实际执行：

```bash
actionlint .github/workflows/*.yml
python3 scripts/check-docs.py
(cd deploy/cd && python3 test_cd.py)
python3 -m py_compile scripts/classify-changes.py scripts/check-docs.py \
  deploy/cd/release_gate.py deploy/cd/send_release.py deploy/cd/test_cd.py
git diff --check
```

`actionlint 1.7.12` 通过全部 7 个工作流。`check-docs.py` 检查 90 个 Markdown 文件的相对链接、
图片路径与锚点。CD 门禁测试 4 项通过。YAML 解析与 `git diff --check` 通过。
发布后 `main` 的“必需检查”规则由 main CI 门禁取代，ruleset 只保留 update / creation
限制，管理员绕过仅用于恢复。
### 按改动范围选择作业的实测

纯文档提交 `16bc90a` 的 CI 只运行「改动范围」和「线性历史」，其余八项重作业全部
skipped：[CI 46952893092](https://github.com/HelixCopex/sloray-blog/actions/runs/46952893092)。
[Docs 46952892576](https://github.com/HelixCopex/sloray-blog/actions/runs/46952892576)
success。该提交推送时 CodeQL 还没有路径忽略，额外启动的分析被后续推送按
concurrency 取消。

CodeQL 路径忽略提交 `1a4d135` 只改工作流：CI 运行「改动范围」「线性历史」
「部署脚本」「物理备份」四项并通过（[46953193177](https://github.com/HelixCopex/sloray-blog/actions/runs/46953193177)），
CodeQL 自身分析 [46953193223](https://github.com/HelixCopex/sloray-blog/actions/runs/46953193223)
success。没有文档改动，Docs 工作流不触发。此后纯文档提交由 Docs 工作流检查，
CodeQL 不再为 Markdown 和 `docs/` 改动启动分析。

## 站内字体、标签回收、存储桶清理与 404 改造（2026-12-03）

本轮把代码字体改为随构建分发的 JetBrains Mono，删除文章时同事务回收无文章使用的标签，
在媒体管理页增加公开桶孤儿对象清理，并按深色居中样式重做公开 404 视图。README 只保留中文。

实际执行：

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p sloray-content -p sloray-media -p sloray-web
CARGO_HOME="$PWD/.dev-cache/cargo" ./scripts/check-architecture.sh
(cd web && pnpm run check && pnpm run test && pnpm run test:render)
(cd web && pnpm run api:check && pnpm run build)
python3 scripts/check-api.py --validate
python3 scripts/test-api-contract.py
python3 scripts/check-docs.py
git diff --check
```

结果：fmt 与 clippy 退出 0。改动范围的 38 个 Rust 测试全部通过。
架构门禁的单文件行数、advisories / bans / licenses / sources、依赖方向与版本检查全部通过。
Astro check 为 0 errors / 0 warnings / 5 个既有提示，前端 47 项测试、3 项渲染产物测试通过。
OpenAPI 一致性、7 项 API 契约测试、类型生成漂移检查和 91 个 Markdown 文件的链接/锚点检查通过。

真实数据库与本地 S3 协议模拟器上的实际输出：

```text
PASS 独立 404 视图保持错误状态，站点 HTML 不引用外部字体服务
PASS 撤回后旧 ETag 不会返回 304；软删除后后台和公开接口不可见，无文章使用的标签同步回收
PASS 删除文章后仅回收没有其他未删除文章使用的标签，共享标签保留
PASS 清理公开桶只删除超期且无记录引用的对象，保留在用成品、宽限期内上传和私有原图
PASS 媒体管理页预览并确认清理存储桶
PASS 浏览器只传 WebP，DISPLAY-P3 样块转 sRGB 149,78,54，EXIF 竖幅 1600×2600，样片合计 309190 / 326932 B
PASS 1280px 相册为 3 列瀑布流，选中 display-320.webp，灯箱按需载入，拍摄信息与 axe
```

404 另用生产构建在 1094×733 的 Chromium 中核验：HTTP 404、单一 `h1`、无外部字体资源、
无横向溢出。`/missing-page` 与 `/missing/path` 分别覆盖动态页面和静态 404 路由。
本轮没有执行全量 Lighthouse 审计。`404` 不属于 Lighthouse 分类评分页面，
按项目约定使用响应状态与渲染结果单独验证。

完整浏览器回归（主题、后台、媒体、账号及 axe）随后也通过。首次 `dev` CI 在主题页
的 axe 审计中命中一个正在淡出的 Toast：该元素已有退出动画，按设计不再满足对比度。
回归脚本改为在审计前移除正在退出的 Toast，并暂停仍在显示的 Toast 计时器，
避免把过渡帧当成稳定页面。修正后完整浏览器套件复跑通过。


## v0.2.2 首页默认小组件优化、倒计时日历、访客留言与友链申请动效（2026-12-03）

本轮移除首页与主题契约中的 `pages` 和 `subscribe` 小组件。本轮新增可配置日程的倒计时日历（`countdown`，留空默认按上海时区倒数下一公历新年）。本轮也新增基于 Postgres 的访客留言组件（`messages`，复用全站评论审核策略、人机验证及 `/admin/messages` 审核队列）。本轮优化默认首页组件布局。本轮还用 Material Design You 动效/形状/状态层 token 重做友链页申请区展开收起动效。

本地实际执行：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test -p sloray-content
CARGO_HOME="$PWD/.dev-cache/cargo" cargo deny --offline --workspace --all-features --locked --log-level error check advisories bans licenses sources
python3 scripts/check-crates.py
python3 scripts/check-docs.py
python3 scripts/check-api.py --validate
python3 scripts/check-api.py --base-ref main
(cd web && pnpm run api:check && pnpm run check && pnpm run test && pnpm run build)
node web/scripts/home-motion-browser.mjs
node web/scripts/tag-network-browser.mjs
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-migrations.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-themes.py
git diff --check
```

结果：fmt 与 clippy（含 `--locked`）通过。`sloray-content` 17 项单元测试通过。单文件 500 行上限、内部 crate 版本一致与离线 `cargo deny`（advisories / bans / licenses / sources）全部通过。90 个 Markdown 文档链接与锚点通过。OpenAPI 校验与对 `main` 的向后兼容检查通过。`astro check` 0 errors / 0 warnings，`web` 50 项前端单元测试与构建通过。真实数据库迁移（26 条迁移、40 张表、down all → up、fresh）、主题契约（含 `pages`/`subscribe` 拒绝）、首页动效与标签网络（含 320–1440px 无脚本和 axe A/AA 零发现）、访客留言端到端审核流以及友链页申请区 MD3 动效（350ms 展开 / 200ms 收起 / 中断反向 / 减少动效与光暗 axe A/AA 零发现）全部通过。本次未在本地执行全量 Lighthouse 审计，推送至 `dev` 后由远程 CI 继续验证。

## 原生 Web 和单桶收尾（2026-12-06）

生产核验为只读。北京时间 00:50–10:29 的 SV1 源站访问记录共 1,243 条，无 5xx。两个 Axum 实例的首页和就绪探针均返回 200，旧 4321 端口无监听。SV1 为 Debian 13 amd64，由 OpenResty 提供 HTTPS，服务使用环境文件固定的 Node 26.13.1，而非 `/usr/bin/node`。当前与上一代各抽查一个哈希资源，响应字节与对应发布包一致。生产有两个公开独立页，暂无公开文章，因此文章和编辑器的回归使用隔离数据。25 个在用 WebP 下载到内存逐档比较，字节数和 SHA-256 均与数据库清单相符。该核查不证明生产备份已做过恢复演练。[v1.0.0 main CI](https://github.com/HelixCopex/sloray-blog/actions/runs/47538041078) · [v1.0.0 生产 CD](https://github.com/HelixCopex/sloray-blog/actions/runs/47539171576)

本地候选验证使用隔离 PostgreSQL 18.7 和 Nginx 1.30.8。正式旧包和候选隔离签名包的格式、运行及往返切换得到以下输出：

```text
PASS 已验证 v1.0.0 正式回滚包的 SHA-256 和构建来源
PASS Chromium loads signed-package static assets and uses Axum live preview through HTTPS
PASS archive starts both Axum instances and private Markdown and embed workers without Astro HTTP
PASS v1.0.0 → rehearsal-candidate-fixture → v1.0.0, two real Axum instances and TLS proxy without Astro HTTP
PASS fresh Axum setup automatically publishes Markdown, without undoing operator disable
PASS 数据库与公开成品隔离恢复：原键/MIME，v1 独立摘要、v2 清单摘要，管理员与匿名读取
```

OpenAPI 对照 `v1.0.0` 核对获准退役的两个 POST 和两处设置字段，其他兼容检查保持通过。真实 Nginx 回归覆盖两代静态资源、OAuth 回调日志、转发头、无写入重放和双实例故障切换。ShellCheck 0.11.0、actionlint 与依赖门禁均通过。审计夹具核对了真实 404、旧设置路径的 303 与草稿预览，没有生成 Lighthouse 评分。没有部署候选到 SV1，也没有运行候选的远程正式发布 CI。

## v1.1.2 OAuth 返回地址与垃圾内容删除（2026-12-06）

线上实例 `sv1` 的 `sloray@8080` 日志复现了首页授权失败：

```text
{"level":"DEBUG","fields":{"message":"request rejected","error":"无法开始邮箱验证","code":"bad_request"},"target":"sloray_web::error","span":{"method":"GET","path":"/api/v1/comment-auth/github"}}
```

同期访问日志中 `GET /api/v1/comment-auth/github?return_to=%2F` 返回 400，而 `return_to=/posts/...` 返回 303。原因是授权起点只接受 `/posts/` 前缀。修复后首页留言、文章评论与独立页面都能发起授权，其他来源、`/api`、`/admin`、登录安装路径和带片段地址继续被拒绝。

本轮实际执行：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
CARGO_HOME=$PWD/.dev-cache/cargo cargo deny --workspace --all-features --locked check advisories bans licenses sources
./scripts/check-architecture.sh
cargo run --locked --bin sloray -- openapi
cd web && pnpm run api:check && pnpm run check && pnpm run build && pnpm run test
```

fmt 无差异，clippy 退出 0，`cargo deny` 输出 `advisories ok, bans ok, licenses ok, sources ok`。单文件行数、依赖方向与内部 crate 版本检查通过。`astro check` 为 0 errors / 0 warnings，前端 48 项单元测试通过，构建产出 39 个页面。`scripts/check-api.py --base-ref origin/dev` 通过。

真实数据库与 HTTP 回归使用隔离 PostgreSQL 18.7 和本地 `web/dist`：

```text
PASS native admin pages, guestbook and comment queues preserve visibility, preview, role checks and CSRF
PASS OAuth 回调地址与授权 URL 一致、双实例热加载、密钥保留/轮换/移除、表单错误不回显
PASS 站长直接发布、历史角色快照、账号昵称和邮箱、头像任务及失效会话
PASS 评论先审后发、访客单次核销、同邮箱绿勾隔离、引用撤审、CSRF 和共享限流
```

`smoke-native-admin-queues.py` 本轮新增：垃圾分页出现 `data-delete`，待审核与已通过分页没有；删除缺少 CSRF 返回 403；未标记垃圾时返回 409；删除成功后记录消失，再次删除返回 404。`smoke-settings.py` 新增：`return_to=/`、`/posts/test`、`/about` 均返回 303，`/admin/comments`、`/api/v1/admin/messages`、跨站与协议相对地址返回 400，授权回调只回到已保存的同源页面。

本轮未执行全量 Lighthouse 审计，也未部署候选到 SV1。

## v1.1.2 Mermaid 引擎预取、验证按钮与页脚社交图标（2026-12-06）

线上实例 `sv1` 的 `/posts/test` 复现了「图渲染过分慢」。用 Playwright 采样资源时序，问题不在绘制而在取字节：

```text
mermaid-engine.<hash>.js   start 589ms   dur 126ms
mermaid.tiny.<hash>.js     start 1887ms  dur 5665ms   transfer 760394   decoded 3067636
```

引擎只在图表进入 1000px 预加载范围时才开始下载，压缩后仍约 730 kB。模拟 3G（750 kbps、150ms 延迟）并降速 CPU 4 倍，从滚动到第一张图到 `data-state=ready` 需要 9719ms；不降速的桌面环境同样要等 2.9–5.7 秒传输。修复后引擎在页面加载阶段就开始取字节（`start` 由 3046ms 提前到 193ms），同一场景降到 1110ms，Slow 4G 由 4843ms 降到 809ms。首屏最大内容绘制在 prefetch 开/关下分别为 800ms 与 724ms，差异在测量噪声内。

本轮实际执行：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
CARGO_HOME=$PWD/.dev-cache/cargo ./scripts/check-architecture.sh
cargo run --locked --bin sloray -- openapi
cd web && pnpm run api:generate && pnpm run check && pnpm run build
```

fmt 无差异，clippy 退出 0，工作区单元测试全部通过（`sloray-web` 129 项、`sloray-content` 19 项），`cargo deny` 输出 `advisories ok, bans ok, licenses ok, sources ok`，行数与依赖方向检查通过，`astro check` 为 0 errors / 0 warnings，构建产出 39 个页面。

真实数据库与浏览器回归：

```text
PASS 首页局部导航/历史往返/刷新后的 Mermaid 模糊聚焦、旧图占位稳定、320/768/1280px 自适应图宽与前两级标题字重
PASS Mermaid 桌面滚轮/手机真实触摸穿透页面、左下角鼠标/触摸拖拽、滚轮/方向键平移、取消捕获、历史重连、主题重绘与 axe
PASS 主题页脚支持多个顺序链接，旧主题包更新保留链接，清空草稿与线上快照独立
PASS 主题包校验、鉴权/CSRF、并发启用冲突、发布快照、SSR 布局、样式注入隔离、片段鉴权、恢复与删除
PASS 主题群岛加载、CSS/布局预览、导入导出、启用快照、恢复删除、外观持久化及 360/768/1440px axe/布局审计
PASS 27 条迁移 Applied；旧修订裁剪、媒体清单与页面索引迁移、down all → up、回到第八版 → up、fresh，40 张表重建成功
```

本轮新增覆盖：`smoke-themes.py` 断言社交图标渲染在页脚文字与链接之前、图标顺序与 `rel="noopener noreferrer me"`、以及未知平台/重复平台/`javascript:`/协议相对地址/多余字段被拒绝；`theme_validate` 新增两条单元测试，逐一确认 14 个平台可用并拒绝未知、重复与不安全地址；`public_footer` 新增三条渲染测试；`smoke-migrations.py` 的迁移计数更新为 27。浏览器侧确认主题编辑器会禁用已用平台、预览实时出现图标，且 `.footer-social` 的跳转地址与图标引用正确。

同时修正了 `web/scripts/browser-test.mjs` 的一处审计假阳性：目录计数器的退场克隆 `.toc-current-ghost` 是 `aria-hidden` 的瞬时元素，只在约 200ms 的动画期间存在，axe 采样到淡出中的低对比帧会误报。现在与既有 Toast 处理方式一致，先等动画结束再移除该克隆后采样。该失败在改动前即可复现，与本次功能无关。

本轮未执行全量 Lighthouse 审计，也未部署候选到 SV1。

## v1.1.2 Lighthouse 复测与移动端首屏（2026-12-06）

按要求在最终生产构建上重跑整站 Lighthouse（13.6.0、隔离数据库、真实登录、冷缓存、默认限速），
并对上一轮的两处改动做 A/B 对照。

第一轮结果暴露了一个由上一轮引入的回归：把引擎预取放在页面加载阶段，会让 3 MB 的
Mermaid 引擎进入首屏带宽竞争。文章页 `total-byte-weight` 中 2996 KiB 全部是该引擎，
手机性能从 85 掉到 84。修复方式是把预取移到 `load` 之后的 `requestIdleCallback`，
预取不再与封面图和阻塞样式争抢带宽；同时把 14 个品牌标志从每页内联的 sprite 中拆出，
改为只内联页面实际用到的符号（无社交链接的页面 0 个，两个链接的页面 2 个而非 14 个，
省 10.8 KiB）。

同一台机器、同一时刻、同一 fixture 的对照（手机、文章页）：

| 构建 | performance | LCP | 阻塞 CSS |
|---|---|---|---|
| v1.1.1 基线（独立 worktree，`9473746`） | 85 | 4056ms | 117 KiB / 4 个请求 |
| 当前（含本轮改动） | 87 | 3832ms | 118 KiB / 4 个请求 |

8 份报告的最终结果：

| 页面 | 手机：性能 / 无障碍 / 最佳实践 / SEO | 桌面：性能 / 无障碍 / 最佳实践 / SEO |
|---|---|---|
| 首页 | 91 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 公开文章 | **87 / 100 / 100 / 100** | 99 / 100 / 100 / 100 |
| 媒体库 | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| 主题工作台 | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

手机文章页 87 分未达 90 门槛。该分数不是本轮引入：v1.1.1 基线在同一环境下同样只有 85 分，
`docs/verification.md` 记录的 99 分来自 2026-11-16 的另一环境。根因是 118 KiB 的渲染阻塞
CSS：Lighthouse 以 `throttlingMethod: simulate` 按 1.6 Mbps 重算每个请求，4 个 `VeryHigh`
优先级的样式请求被串行放大成约 2.4 秒，而实测 LCP 只有 221ms。可回收的未使用 CSS 仅 13.9 KiB，
不足以补上差距；真正有效的是按页面拆分首屏样式，属于架构改动，已单独立项，不在 v1.1.2 内。

本轮实际执行：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
CARGO_HOME=$PWD/.dev-cache/cargo ./scripts/check-architecture.sh
cargo run --locked --bin sloray -- openapi
cd web && pnpm run check && pnpm run build
SLORAY_TEST_DATABASE_URL="$(cat .dev-cache/test-db-url.txt)" \
  python3 scripts/lighthouse.py --profiles mobile desktop --pages home article media themes
```

fmt 无差异，clippy 退出 0，工作区测试全部通过（`sloray-web` 129、`sloray-content` 19），
`cargo deny` 全部通过，`openapi` 与已提交文件一致，`astro check` 为 0 errors / 0 warnings。
浏览器回归 90 项全部通过，主题与社交链接 smoke 通过。

同时确认服务端预渲染 Mermaid 在当前部署形态下不可行：生产发布包只包含 Node 与 pnpm
（`deploy/cd/package-release.sh`），而 Mermaid 的 Dagre 布局依赖真实 SVG 文字度量。
jsdom 直接运行报 `getBBox is not a function`；补齐 `getBBox`/`getComputedTextLength`
polyfill 后虽能出图，但纯 Node 没有字体度量，算出的 `viewBox` 宽度达到 37803 这类明显错误的值。
要采用该方案需先为服务器引入浏览器引擎，属于部署拓扑变更，须另写 ADR。

原始报告保存在 `.dev-cache/lh-cmp/`、`.dev-cache/lh-idle/` 与基线 worktree 的 `/tmp/lh-base2/`。

## v1.1.3 版本递增（2026-12-06）

`v1.1.2` 的注解标签在推送后被仓库的 “Sloray immutable release tags” 规则锁定（禁止 update
与 deletion），无法指向修复后的提交 `210f02c`。`deploy/cd/release_gate.py` 的
`verify_ref` 要求标签必须指向 `main` 的发布提交，因此 `main` 的完整 CI 在
“验证并签署发布包”作业失败并输出 `版本标签未指向发布提交`，`Deploy SV1` 被跳过。
按 [AGENTS.md](../AGENTS.md) 第 1.5 节，不得为发布关闭或降低该保护，因此本版以新版本号
发布修复，而不是改写已推送的标签。

版本变更范围：`Cargo.toml` 的 workspace 版本与九个内部 path 依赖、`Cargo.lock` 的
workspace 包版本、`docs/api/openapi.json` 的 `info.version`。`web/src/lib/schema.ts`
重新生成后无差异，接口契约与 v1.1.2 完全一致。不新增迁移。

实际执行：

```bash
cargo build --locked --bin sloray
cargo run --locked --bin sloray -- openapi
cd web && pnpm run api:generate && pnpm run check && pnpm run build
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
CARGO_HOME=$PWD/.dev-cache/cargo ./scripts/check-architecture.sh
```

`openapi.json` 仅 `info.version` 变化；`api:check` 通过；`astro check` 为 0 errors / 0 warnings。

## v1.1.4 内容纪元缓存、Rust 评论渲染与 CD 审计（2026-12-07）

版本变更范围与 v1.1.3 相同：`Cargo.toml` 的 workspace 版本与九个内部 path 依赖、
`Cargo.lock` 的 workspace 包版本、`docs/api/openapi.json` 的 `info.version`。
重新生成的 `openapi.json` 与提交内容逐字节一致，接口契约与 v1.1.3 相同。

新增一条 expand-only 迁移 `m20261207_000028_content_epoch`：建 `content_epoch` 表、
`sloray_content_epoch_bump()` 函数与 20 张表的语句级触发器，`down` 反向删除。
迁移在 Postgres 18 上通过 up / down / up 与 fresh 重建（41 张表）。

性能与可访问性实测（release 二进制、独立数据库、同一 fixture）：

| 场景 | 改动前 | 改动后 |
|---|---|---|
| 首页并发 1 冷启动 | 819 rps / p50 1.088 ms / 6 SQL | 3,985 rps / p50 0.198 ms |
| 首页并发 4 冷启动 | — | 10,727 rps |
| 首页并发 4 命中重验证 | — | 12,606 rps / 0 字节 |
| 文章页 | — | 9,528 rps / p50 0.094 ms |

Lighthouse 手机端（同 fixture，前 → 后）：文章 84→90、图库 85→89、图片灯箱 85→92、
评论步进 84→86、首页 91→94；桌面端四项满分。A/B 验证：把 `inlineStylesheets`
改回 `'never'` 后文章页从 93 掉到 85。

CI 在本版暴露出四个真实缺陷，均已修复并有回归测试：

1. `smoke-dev-start.py` 与 `smoke-migrations.py` 各自硬编码 public 表数量，
   新增迁移后前者失败。改为共享 `smoke_support.schema_table_count()`。
2. 内联样式后 `@layer material, layout, components;` 被构建设备丢弃，层序改为
   首次出现决定，`material.css` 的 `a { color: var(--accent) }` 盖掉标签配色，
   axe 报告 `color-contrast` 4.45 < 4.5。层序改由文档自身的 `<style>` 声明。
3. 降级渲染被按纪元缓存，瞬时数据库错误被固定到下次内容写入。渲染器改为报告
   结果完整性，残缺结果 `no-store` 并重试。
4. 全站壁纸规则随 `home.css` 迁入首页壳层后从其余页面丢失，文章页
   `#page-surface` 背景变透明。规则移回 `global.css`。

CD 审计（`deploy/cd/`）另修复四项：seal 模式改为自行校验 CI 作业而不依赖
`needs:`；`test_cd.py` 覆盖每个必需检查项与过期制品；`deploy.yml` 与
`cd-rehearsal.yml` 的上限提到 45 分钟以覆盖客户端约 31.6 分钟的等待上限；
`send_release.py` 不再把无法解析的响应和未识别的 SSH 传输错误当作 `unreachable` 重试。

实际执行：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
CARGO_HOME=$PWD/.dev-cache/cargo ./scripts/check-architecture.sh
cd web && pnpm run check && pnpm run build
python3 -m unittest discover -s deploy/cd -p 'test_*.py'
bash deploy/scripts/test-activate-release.sh
bash deploy/scripts/test-rollout.sh
bash deploy/scripts/test-backup.sh
```

完整浏览器回归 90 项通过；`tag-network-browser.mjs` 8 项通过（含 axe A/AA 零发现）；
`smoke-browser.py`、`smoke-native-*`、`smoke-migrations.py`、`smoke-dev-start.py` 均通过。
