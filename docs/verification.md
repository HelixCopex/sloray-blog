# Local verification record

Date: 2026-10-09 (Asia/Shanghai). The following are the actual execution results from this run. These results do not mean that remote CI is deployed, nor that the target VPS is deployed. Environment: Rust stable 1.98.1 and MSRV 1.94.1, verified by actual installation. Node 24.19.0, pnpm 12.9.1, PostgreSQL 18.6. Nginx 1.30.5, ShellCheck 0.11.0, actionlint 1.7.12. Playwright 1.62.1 corresponds to Chromium 151.0.7922.34, axe-core 4.11.1. System Node 20 does not meet the requirements, so this frontend run used a separate Node 24.

## 1. Contribution guide gates

Executed:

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

fmt exited 0 with no output. clippy exited 0. Final output:

```text
Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.20s
```

Rust unit/HTTP tests total **53 passed / 0 failed**. Actual output excerpt for each non-empty test group:

```text
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Architecture and dependency gate output:

```text
== 单文件行数上限：500 行（*.rs 与 *.sh） ==
  ✓ 全部合规
advisories ok, bans ok, licenses ok, sources ok
  ✓ advisories / bans / licenses / sources 全部通过
  ✓ crate 依赖方向 / workspace 版本引用 / unsafe 禁令通过
结果：全部通过
```

Also, we actually verified the minimum Rust version with a separate target directory:

```bash
CARGO_TARGET_DIR=target/msrv cargo +1.94.1 check --locked --offline --workspace --all-targets
```

```text
Checking sloray v0.1.0
Finished `dev` profile [unoptimized + debuginfo] target(s) in 39.11s
```

The OpenAPI-generated file is byte-for-byte identical to the Rust output. TS api:check exited 0. astro check:

```text
Result (27 files):
- 0 errors
- 0 warnings
- 0 hints
```

The production build succeeded. In addition, a build with the empty SLORAY_PUBLIC_SITE_URL from the first release also succeeded:

```text
[build] Server built in 1.01s
[build] Complete!
```

The build still has **5 third-party empty-string MODULE_LEVEL_DIRECTIVE warnings** from MDX/hast bundling. These are actual build warnings. We did not suppress them. Do not report the build as “zero warnings.” After moving the release package to a directory without node_modules, the SSR/Markdown/SEO and browser flows passed.

## 2. Real Postgres integration and recovery

Use a temporary Postgres instance on loopback. Each test creates a UTF8 database named with a UUID and deletes it when the test ends. These tests don't use a production database. Run this command (the connection string is a local example only):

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

Actual output excerpt:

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

The media tests connect only to a local S3/CDN protocol simulator. The tests verify that a private bucket has no anonymous reads, a public bucket has no original image, and a URL becomes public only after full SHA-256 verification. The test intentionally causes a CDN 500. One expected WARN appears in the log. The retry then succeeds. The retrieval stress test uses a small local dataset and the application tokenization mode, for a total of 100 requests. These results don't represent target VPS capacity or a production SLO. The pg_jieba upstream recursive submodule + CMake compiled successfully with PG 18 development headers. The extension wasn't installed on the host, and the extension wasn't verified online.

## 3. Browsers, a11y, and SEO

```bash
cd web && pnpm exec playwright install chromium
# 回到仓库根，并保持上述 SLORAY_TEST_DATABASE_URL
python3 scripts/smoke-browser.py
```

A temporary same-origin proxy connects to the real API, SSR, and the local object emulator. It does not access online accounts.
Actual Chromium output:

```text
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

The checks cover window state persistence across partial navigation, history back and forward, dynamic form binding, real cookie/CSRF, and direct PUT. They also cover actual cover loading, consecutive saving of version 2, public visibility after review, cover disappearance after deletion, and no pageerror.
The axe checks with tags wcag2a/wcag2aa/wcag21aa found no violations on the tested public pages or on the login, settings, edit, and media pages. The home page also checks dark mode. The tests check for a unique h1, canonical, and JSON-LD. The SSR tests verify RSS/sitemap. Automated checks do not replace a full manual keyboard and screen reader audit. They also do not replace acceptance across all pages and screen sizes.

## 4. Deployment and CI design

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

ShellCheck/actionlint exited 0 with no output. All shell scripts passed bash -n. Release switchover/rollback **23 PASS**, rolling process **4 PASS**, and backup policy **2 PASS**. The real Nginx run used temporary TLS and an isolated upstream. It produced this output:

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

The CI design fixes and additions include:
- Migration calls use the unified root binary.
- Postgres 16/17/18 use matching-version tools.
- Migrations run full down/up/fresh to prevent residual functions from causing a fresh failure.
- Independent SSR package and browser interaction.
- OpenAPI drift, references, operationId, path parameters, request-response references, and authentication compatibility.
- Deployment and worker unit rollback.
- Do not replay POST.
- Backup retention policy for remote failures and logical/PITR recovery.
- Rust MSRV.
- Minimum contents:read permissions, timeouts, and concurrency cancellation.
- Lockfile builds.
- First build with an empty site address.

No remote GitHub Actions run results exist. Locally, only the same validations and actionlint ran. At the time of this validation round, the repository had no Git commits. The historical baseline for the compatibility check must run on a PR. Locally, 6 independent contract samples validated the compatibility checker. This was not a fabricated historical diff pass.

## 5. Verification that remains external

We have not run real Debian initialization, systemd permission and sandbox checks, or TLS renewal on the target VPS.

The host must still complete acceptance for online R2 signature, CORS, and dual-bucket permissions, Cloudflare purge permissions, and off-machine backups of original images.

CI includes the Postgres 16/17 matrix. This local run used 18.6. We do not claim that we executed the other two server versions.

We did not configure production quarterly backup scheduling, alerts, or archive retention. We did not measure the VPS cold-build peak.

The historical ADR retains Caddy text as history. Current deployment files and dependencies use only Nginx.

## 6. Development startup issue fix re-verification (2026-10-09)

The README previously ran createdb directly, but no service responded on local port 5432. The new flow uses `scripts/dev-db.sh` to initialize the project-private cluster. The cluster started successfully on 127.0.0.1:55432. The default data directory `.dev-cache/postgres` is verified as ignored by Git. The tests do not modify the system PostgreSQL.

The old `ssr.noExternal: true` was restored in a temporary Astro configuration. The actual reproduction output was:

```text
{"message":"Failed to create the dev server app: require is not defined","label":null,"level":"error"}
```

The fix limits full dependency bundling to Astro build. Development mode loads CommonJS through Node. The real development server returned HTTP 200 for /about. The development proxy follows the first entry in SLORAY_API_INTERNAL_URLS. It adds healthz/readyz proxies. Re-verification command:

```bash
python3 scripts/test-dev-db.py
cargo build --locked --bin sloray
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-dev.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-content.py
```

Actual output:

```text
PASS 开发数据库首次初始化、TCP 密码连接、私有权限、重复启动与重启保留数据
PASS Astro dev 实际页面、同源 API/登录/设置/探针代理、Markdown 清洗与内容即时更新
PASS 文章创建/发布/标签/修订，未登录和缺少 CSRF 拒绝写入，旧版本更新返回 409
PASS 会话与作者权限，公共详情支持 ETag/304
PASS 无 node_modules 的 SSR 发布包、内网 API 故障切换、Markdown 清洗、SEO、后台登录和 HTML ETag
PASS 撤回后旧 ETag 不会返回 304；软删除后后台和公开接口不可见
```

Database tests also verify that the custom port remains when the variable is not specified again, the password does not change, the directory permissions are 0700, and the password is 0600. Astro dev tests were added to the CI Postgres matrix. The development database tests include a recovery job with server-side tools.

We ran fmt, clippy, 53 Rust tests, architecture/dependency gates, Astro check/build, ShellCheck, actionlint, and 23 release switch/rollback checks again. All passed. The actual final clippy output was `Finished \`dev\` profile [unoptimized + debuginfo] target(s) in 1.36s`. Astro check remains at 27 files / 0 errors / 0 warnings / 0 hints. The build output was `Server built in 1.31s` and `Complete!`. The build keeps the previous 5 upstream warnings. The first announcement database update encountered TLS EOF. After the retry succeeded, the actual output was still:

```text
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
```

The new [development guide](development.md) and [deployment manual](deployment.md) add the startup order, ports, configuration paths, .env precedence, specific PG cluster states, and common errors. The root CLI's dotenvy automatically loads .env from the current directory and parent directories. Existing process environment variables take precedence. Do not use the 5432 example password in the old template as a real credential. New tests automatically stop the temporary API/SSR and isolated clusters. The project development cluster started in this verification was also stopped after verification. The data remains.

## 7. License and pre-submission checks for the first prototype (2026-10-09)

We add an MIT LICENSE to the root directory. The Cargo workspace already declares MIT. The root npm package and the web package also declare MIT. The release assembly script places LICENSE with README in the version directory. We use cargo-deny 0.20.2 consistently to check all workspaces, all features, development/build dependencies, and transitive dependencies. Private crates are no longer skipped.

```bash
cargo deny --workspace --all-features --locked check licenses
cargo deny --workspace --all-features --locked list --format json --layout crate
./scripts/check-architecture.sh
```

Actual output:

```text
licenses ok
advisories ok, bans ok, licenses ok, sources ok
结果：全部通过
```

The current dependency graph has **399 crate/version entries**: 9 workspace members and 390 external version nodes.
We do not relicense dependencies as MIT. Instead, we run a license allowlist check based on their SPDX expressions.
For expression evaluation and check boundaries, see [the official cargo-deny documentation](https://embarkstudios.github.io/cargo-deny/checks/licenses/index.html).

r-efi 5.3.0 and 6.0.0 declare `MIT OR Apache-2.0 OR LGPL-2.1-or-later`. This version uses them under MIT.
Additionally, we copy the current deny.toml to a temporary file, remove only the LGPL allow entry, and run it with the same Cargo dependency graph:

```bash
cargo deny --workspace --all-features --locked --config /tmp/sloray-mit-release-deny.toml check licenses
```

The actual output is also `licenses ok`, which confirms that this version does not need the LGPL branch to meet the license policy. The project's existing LGPL policy remains in place. We did not modify historical governance rules and did not add exemptions to bypass the check.

Before the first submission, we reran fmt, clippy, cargo test (53 passed / 0 failed), frozen frontend lockfile install, api:check, Astro check/build, ShellCheck, actionlint, and release switchover/rollback checks. All succeeded. The check output is 27 files / 0 errors / 0 warnings / 0 hints. The build succeeds and still has 5 recorded upstream warnings. The source file list does not include runtime configuration, setup token, database directory, dependency cache, or build artifacts.

## 8. Dev CI installation and PITR race condition fix (2026-10-09)

For CI on dev commit `3a260b4`, actionlint was not in the install-action supported list. After the fallback to cargo-binstall, we could not find the Rust crate with that name. We therefore downloaded the official 1.7.12 Linux amd64 release package, pinned its SHA-256 from the official checksum list, and installed it on the runner's PATH. The original PITR script's `00000000*` did not match the timeline 1 WAL. When the database accepts read-only connections, recovery may not yet be complete. We therefore checked the size of the specified WAL and the `.done` marker, and performed a bounded wait for automatic promotion. On failure, we retained the command stderr, target/WAL/recovery status, and both cluster logs. CI uploaded the diagnostic files.

The actual execution of the download/checksum/install script and actionlint in CI produced this output:

```text
actionlint.tar.gz: OK
1.7.12
installed by downloading from release page
built with go1.26.1 compiler for linux/amd64
PASS CI 官方 actionlint 下载、固定 SHA-256 校验、PATH 安装与流程检查
```

We ran `python3 scripts/test-pitr.py`. The 5 regression tests cover promotion wait after the read-only phase, wait timeout, rejection of a wrong WAL or .backup and of an incomplete or truncated archive, log persistence, and command stderr:

```text
Ran 5 tests in 0.002s
OK
```

We ran isolated PITR on PostgreSQL 18.6 three times in succession. All three runs produced this actual output:

```text
PASS 物理基础备份 + WAL 归档 + recovery_target_time 恢复并提升；保留目标前记录，排除目标后记录
```

We also injected a 0.1-second archive wait timeout in a real isolated cluster and confirmed that it throws TimeoutError. After the original temporary database was cleaned up, the logs remained readable, and the primary database log recorded a normal stop:

```text
PASS 真实 PG 归档超时注入：非零失败、日志保留、原始异常可见、隔离集群停止且数据清理
```

Before the commit, we ran fmt, clippy (`--locked`), workspace tests (53 passed / 0 failed), `./scripts/check-architecture.sh`, frontend api:check/check/build, ShellCheck, and actionlint. We also ran release switchover/rollback, rolling release, backup, release package, Nginx, and development database tests. All returned 0. The local Nginx test passed with `NGINX_BIN=/tmp/nginx-1.30.5/objs/nginx` using the prepared binary. Actual gate output excerpt:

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

The Astro build still has the 5 previously recorded upstream MODULE_LEVEL_DIRECTIVE warnings. The build returned 0. This change fixes only the CI/drill scripts and corresponding documentation. It does not increment the version number.

## 9. Diagnose original image upload failures (2026-10-09)

Local development uploads show “Upload connection failed.” The running API/Web writes output to the terminal. It does not save a service log file that you can review later. The original image PUT goes directly from the browser to R2. It does not pass through API service request logs. The read-only checks inspected the two buckets in the actual configuration and sent CORS preflight requests that do not create objects. The actual results follow:

```text
ListObjectsV2(max_keys=0) 原图桶 HTTP 200
ListObjectsV2(max_keys=0) 派生桶 HTTP 200
OPTIONS Origin=http://localhost:4321 HTTP 403，无 Access-Control-Allow-* 响应头
OPTIONS Origin=http://127.0.0.1:4321 HTTP 403，无 Access-Control-Allow-* 响应头
```

The server rejected both the preflight that requested only content-type and the preflight that added if-none-match/checksum headers. The maintainer confirmed that the original image bucket does not have CORS configured yet. The maintainer chose to configure CORS later and to complete the error-reporting improvements first. Object credentials can read both buckets, but that does not mean they have permission to modify or read bucket configuration. GetBucketCors returns 403. These read-only checks did not upload a real object and did not validate write permission for the credentials.

The frontend now reports the failure stage, HTTP status, storage error code/request ID (when the browser can read it), upload ID, site origin, storage endpoint with only the origin retained, and header names. Status 0 indicates that CORS, network, or TLS may be the cause. The page does not infer a hidden HTTP error as a known status. The page can expand details. The Console records the same redacted diagnostics. The page does not print presigned paths/query parameters, header values, or the Message/response body returned by storage.

Tests in Chromium with an isolated database/mock storage verified rejection of a PUT (HTTP 403 / AccessDenied), network failure, permission request API 403, redaction of diagnostics, and successful re-upload after failure. The actual output is:

```text
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS 上传 HTTP/S3 错误与请求编号、网络/CORS 失败、API 失败阶段及诊断脱敏
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

Before submission, fmt, clippy, workspace tests (53 passed / 0 failed), architecture and dependency gates, frontend api:check/check/build, and the real browser checks above passed. The actual output excerpt is:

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

The build still has the 5 previously recorded upstream MODULE_LEVEL_DIRECTIVE warnings and returns 0. This change did not modify R2 CORS, runtime configuration, database schema, or version numbers.

## 10. Development worker startup and PostgreSQL 18 CI (2026-10-09)

After the maintainer successfully uploaded the original image, the page continued to show processing, and the public bucket had no derived images. A check of running processes found only `sloray serve` and no worker. A read-only database query showed that the media was not verified and had no width, height, or derived time; the media.generate task had attempts=0 and an empty last_error. This confirmed that the task was enqueued but never ran. Using the same `web/.dev-cache/runtime/config.json` as the running API, the maintainer ran `worker --once` once, which returned 0. After that, the media had verified=true, width=884, height=1920, and the derived time was written. A HEAD request to the public CDN for the 640px WebP returned `HTTP/2 200` and `content-type: image/webp`. After the maintainer refreshed the media admin page, they confirmed that the display had recovered. The maintainer did not change bucket permissions, CORS, credentials, or the original image.

A new `scripts/dev-start.sh` manages the standalone API/Astro/worker. It waits for the API to be ready, then starts the worker, and uses the same absolute configuration path. The script reuses the configuration previously created under web. When both configurations exist at the same time, it requires an explicit choice. Logs are in the private development cache directory. On Ctrl+C or a subprocess failure, it cleans up this process group but preserves the database. The page wait/timeout prompt states that the original image has already been uploaded and reminds the user to check the worker. The development documentation changes the worker from "optional" to a required process for media, scheduled publishing, and the outbox. It also explains the restart requirement after storage configuration changes.

The CI migration/integration job uses only PostgreSQL 18 and the 18 client, and removes the duplicate 16/17 jobs. All original integration tests and isolated PITR remain, and the job adds development launcher process regression tests and real media linkage tests. The runtime PostgreSQL ≥16 compatibility requirement remains unchanged.

Run `python3 scripts/test-dev-start.py`. The measured output for the real HTTP/process group in the temporary directory is:

```text
PASS 旧 web 配置复用、API 就绪后启动 worker、Ctrl+C 清理进程及孙进程、日志私有权限
PASS 相对路径共用配置、worker 失败停止全部服务、未输出配置密钥
PASS 端口冲突及两份配置时明确拒绝启动，不接管既有进程
```

On PostgreSQL 18.6, using an isolated test database and local mock object storage, run
`python3 scripts/smoke-dev-start.py`, and actually call the unified startup script:

```text
PASS 统一启动真实 API/Astro/worker、同源代理、自动消费媒体任务及公开 WebP 可访问
PASS 统一启动器 Ctrl+C 停止真实服务，API / Astro 端口均释放
```

Run `python3 scripts/smoke-browser.py`. The Chromium upload and cover regression output is:

```text
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS 上传 HTTP/S3 错误与请求编号、网络/CORS 失败、API 失败阶段及诊断脱敏
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

Before committing, run fmt, clippy, workspace tests (53 passed / 0 failed), architecture/dependency gates, frontend api:check/check/build, ShellCheck, actionlint, release switch/rollback, and `git diff --check`. All returned 0. Output excerpt:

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

The build still has the 5 documented upstream MODULE_LEVEL_DIRECTIVE warnings and returned 0. This work did not increment the version number or advance main.

## 11. Admin page management, Markdown preview, and media picker (2026-10-09)

Regular pages now use Postgres `pages` content. Added a fifth expand migration. The default about page moves into the database. Admins can create, edit, publish, unpublish, change the URL of, and delete pages. They can set navigation visibility and order. The sitemap includes published pages. Removed both visitor writing entry points. Signing in after direct access to /login shows the admin console. The admin console uses unified navigation by role. Articles and pages share the editor and server-side Markdown sanitization. They support split preview, explicit save status, quick save, and unsaved-leave protection. They also support uploading, reusing, and copying Markdown through the media picker. You can select and remove the cover from the image library.

Ran fmt, clippy (`--locked`), workspace tests, architecture/dependency gates, frontend api:check/check/build, OpenAPI reference/compatibility and generation drift, actionlint, release switch/rollback,
`git diff --check`. In total, 54 workspace tests passed. Excerpt of actual gate output:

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

Ran independent database tests on a temporary PostgreSQL 18.6 cluster listening only on loopback:
`smoke-pages.py`, `smoke-migrations.py`, `smoke-content.py`, `smoke-backup.py`.
Each test creates and deletes an isolated database. Actual output:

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

Ran `smoke-browser.py`. Chromium completed end-to-end operations with the real API/standalone SSR, local mock object storage, and worker. Mobile width 390px has no horizontal overflow. Ran axe on public pages, the editor, the media dialog, and page management. It found no violations in the tested WCAG tag scope. When you leave via browser back or an in-site link, canceling the prompt retains the body. Scheduled publishing requires a date. Switching to publish now clears the future date. Actual output:

```text
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS 上传 HTTP/S3 错误与请求编号、网络/CORS 失败、API 失败阶段及诊断脱敏
PASS Markdown 预览/分栏/清洗、未保存离开提示、移动布局、媒体复用与 Markdown 剪贴板及拒绝权限退路
PASS 后台创建页面、草稿/发布/改址/导航排序/撤回/删除、页面 axe 与退出后隐藏管理入口
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

The build still has 5 existing upstream MODULE_LEVEL_DIRECTIVE warnings and returns 0. The temporary cluster stopped after verification. We did not run migrations against existing development/production databases or use real object storage. To enable this feature in an existing deployment, first run `sloray migrate up` through the normal release process. This work did not increment the version number or publish a release.

## 12. Material 3, Astro islands, and theme packages (2026-10-09)

Added a JSON and CSS theme library and a release snapshot. The sixth expand migration adds only themes / theme_settings. Admins can import, export, preview in isolation, save, enable, restore, and delete themes. When enabling, the system checks both the theme library version and the enabled record version. The public site uses a configurable Material color scheme, fonts, width, navigation, lists, and homepage sections. The admin area, login, and setup reuse built-in Material styles and local SVG icons. Astro components reuse structure. Native custom elements maintain independent interactions. server:defer lazily reads the theme workbench and an optional page directory.

We actually ran the following commands:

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

The build still has five existing upstream MDX / hast-util-to-estree MODULE_LEVEL_DIRECTIVE warnings. The build exits 0. This change adds no Rust/npm dependencies. Material SVG paths and adapted symbols include the Apache-2.0 license and source.

This round, `./scripts/check-architecture.sh` previously passed completely. The actual output was:

```text
== 单文件行数上限：500 行（*.rs 与 *.sh） ==
  ✓ 全部合规
advisories ok, bans ok, licenses ok, sources ok
  ✓ advisories / bans / licenses / sources 全部通过
  ✓ crate 依赖方向 / workspace 版本引用 / unsafe 禁令通过
结果：全部通过
```

On the final rerun, the line count and crate gate passed. However, the GitHub RustSec online update repeatedly encountered TLS connect error / unexpected eof while reading. The script exits 1. We did not change the dependency graph or relax the deny policy. We ran the four complete checks again with the advisory database updated in this round (cache commit 550efd3, 2026-10-08T16:47:14+02:00):

```text
cargo deny --offline --workspace --all-features --locked --log-level error check advisories bans licenses sources
advisories ok, bans ok, licenses ok, sources ok
```

A network failure is not a successful check against the latest online advisory database. Push CI still runs the online gate unchanged.

On a temporary database with a UUID in an independent PostgreSQL cluster under /tmp, we actually ran smoke-setup / dev / dev-start / content / pages / themes / activity / search / media / migrations / backup. All exit 0. We ran the theme and backup checks again after the final version-check change. The actual output was:

```text
PASS 主题包校验、鉴权/CSRF、并发启用冲突、发布快照、SSR 布局、样式注入隔离、群岛鉴权、恢复与删除
PASS 六条迁移 Applied；down all → up、down 1 → up、fresh，20 张表重建成功
PASS 0600 逻辑备份、SHA-256 校验、空库完整恢复，20 张表内容与迁移记录逐表一致
```

The tests include the following: An author cannot manage themes. An expired library version cannot be enabled. Saving an enabled theme does not change the public snapshot. Enabling makes the old article HTML ETag return 200. The Rust / Astro default theme contracts match. The backup actually contains one enabled theme. Migration, backup, and SSR use an independent temporary database and a dist release directory without node_modules. They do not access existing deployment data.

The real Chromium browser regression output from the final build was:

```text
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS 上传 HTTP/S3 错误与请求编号、网络/CORS 失败、API 失败阶段及诊断脱敏
PASS Markdown 预览/分栏/清洗、未保存离开提示、移动布局、媒体复用与 Markdown 剪贴板及拒绝权限退路
PASS 主题群岛加载、CSS/布局预览、导入导出、启用快照、恢复删除、外观持久化及 360/768/1440px axe/布局审计
PASS 后台创建页面、草稿/发布/改址/导航排序/撤回/删除、页面 axe 与退出后隐藏管理入口
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

Screenshot review found that base CSS previously overrode theme variables. The fix uses a cascade layer and adds real color and column-count assertions. We reviewed the desktop, mobile, and dark interfaces with screenshots. After the mobile iframe preview scrolled into the visible area, we checked that the body content actually rendered.

We also actually ran deploy/scripts/test-activate-release.sh. It output “Result: all passed.” We used the previously compiled /tmp/nginx-1.30.5/objs/nginx to run scripts/test-nginx.py. It output:

```text
nginx: configuration file ... test is successful
PASS POST 失败仅投递一次，未重放到另一 API
PASS Nginx 配置、API/安装/登录/设置/SSR 分流、真实 IP 头覆盖
PASS GET 在一个 API 返回 503 时切到健康上游
PASS 全部上游不可用时正确返回失败
```

We added path-routing assertions for /admin/themes and /_server-islands/ThemeWorkbench. actionlint 1.7.12 and git diff --check exit 0. The new frontend unit regression, theme API smoke test, theme browser flow, and 20-table backup check are integrated into CI. These changes are not pushed yet. The results above do not equal remote CI success.

## 13. Development launcher adapts pages and themes (2026-10-09)

`dev-start.sh` syncs frontend dependencies from the frozen lockfile every time and checks for Node ≥22.12. After the API database is ready, it uses the same absolute configuration path as the API / worker to execute `migrate up`. If the migration succeeds, it starts the worker. If the migration fails, it stops this API / Astro. If no configuration exists on first run or the database is unreachable, it keeps the install entry point. The migration process is also included in Ctrl+C / SIGTERM process group cleanup, and logs are private `migrate.log`.

Actual execution of `python3 -u scripts/test-dev-start.py`. Output:

```text
PASS 首次依赖安装、旧 web 配置复用、等待数据库和迁移后启动 worker、私有日志及 Ctrl+C 清理
PASS 相对路径共用配置、worker 失败停止全部服务、未输出配置密钥
PASS 迁移失败阻止 worker，停止 API/Astro 并提示迁移日志
PASS Ctrl+C 中断迁移时清理迁移进程组及子进程
PASS 锁定依赖安装失败时不启动任何业务服务
PASS 无配置首次启动保留 /setup，SIGTERM 停止全部服务
PASS 端口冲突及两份配置时明确拒绝启动，不接管既有进程
```

On the UUID temporary database of the independent PostgreSQL cluster at `/tmp`, execute `scripts/smoke-dev-start.py`.
Downgrade only that disposable database to four migrations and keep existing articles. Then call the real launcher to verify the upgrade.
Repeat startup. Wait for migration completion and worker startup. Then verify that articles, default pages, and enabled themes are not overwritten.
Actual output:

```text
PASS 自动升级四迁移旧库到六迁移/20 表、保留原有文章、页面与主题 API/SSR/群岛可用
PASS 统一启动真实 API/Astro/worker、同源代理、自动消费媒体任务及公开 WebP 可访问
PASS 统一启动器 Ctrl+C 停止真实服务，API / Astro 端口均释放
PASS 已升级开发库重复启动幂等，不重建页面、不覆盖已启用主题或文章
```

The remaining actual gates: `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, and `cargo test --locked --workspace` all exit 0. The Rust test groups actually pass 9 / 10 / 7 / 4 / 11 / 7 / 11 items, 59 items total. `pnpm --dir web run api:check`, `test`, `check`, and `build` all exit 0. Actual output excerpt:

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

The build still has the five upstream MDX/HAST `MODULE_LEVEL_DIRECTIVE` messages recorded in the previous section.
This time, `./scripts/check-architecture.sh` **executed successfully online**. Actual output:

```text
== 单文件行数上限：500 行（*.rs 与 *.sh） ==
  ✓ 全部合规
advisories ok, bans ok, licenses ok, sources ok
  ✓ advisories / bans / licenses / sources 全部通过
  ✓ crate 依赖方向 / workspace 版本引用 / unsafe 禁令通过
结果：全部通过
```

`deploy/scripts/test-activate-release.sh` actually outputs “Result: all passed”. `bash -n`, the Python compile check, and `git diff --check` exit 0. After testing, delete the temporary test database and stop the dedicated test cluster. The tests did not access any existing development or production database. The above is local verification, was not pushed, and cannot replace remote CI.

## Responsive dock, homepage orchestration, and site identity (2026-10-10)

This change adds the seventh expand migration. It uses the project's existing PostgreSQL 18.6 service and tests against a temporary UUID database. The test did not run migrations, clear data, or write test articles to the development database. A sandbox process check during startup returned a false positive, which stopped the development database service. The original service was then restored, and the original data directory was reused. The test-created database and API/SSR/worker processes were cleaned up.

Ran `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, and `cargo test --locked --workspace`. All exited with status 0. The non-empty Rust test groups had 9/10/9/4/11/7/11 tests, for 61 tests total.
`pnpm --dir web run api:check`, `test`, `check`, and `build` all exited with status 0. Actual output excerpt:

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

The build still has five existing upstream MDX/HAST MODULE_LEVEL_DIRECTIVE warnings.
`./scripts/check-architecture.sh` executed online successfully. Actual output:

```text
advisories ok, bans ok, licenses ok, sources ok
  ✓ advisories / bans / licenses / sources 全部通过
  ✓ crate 依赖方向 / workspace 版本引用 / unsafe 禁令通过
结果：全部通过
```

`python3 scripts/check-api.py --validate` and `--base-ref HEAD` (relative to the commit before this development) both passed.
The actual output from the deployment switch and rollback scripts was “Result: all passed.”
Ran smoke-migrations.py, smoke-backup.py, smoke-pages.py, smoke-themes.py, smoke-experience.py, and smoke-dev-start.py. Actual output excerpt:

```text
PASS 七条迁移 Applied；down all → up、down 1 → up、fresh，21 张表重建成功
PASS 0600 逻辑备份、SHA-256 校验、空库完整恢复，21 张表内容与迁移记录逐表一致
PASS 站点名称/Favicon 持久化、鉴权/CSRF、并发冲突、outbox、首页编排与 Astro 组件重载/文本转义
PASS 自动升级四迁移旧库到七迁移/21 表、保留原有文章、页面与主题 API/SSR/群岛可用
PASS 已升级开发库重复启动幂等，不重建页面、不覆盖已启用主题或文章
```

The actual output from real Chromium `scripts/smoke-browser.py`:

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

The audit covered 360/768/1440px, light and dark modes, collapsed and expanded states on mobile, and reduced motion.
The screenshots used isolated test site content. The results above are from local acceptance testing. No remote push CI or production release was run.

## Icon-only Dock, follow-along table of contents, and background settings (2026-10-10)

Created a temporary UUID database using the existing PostgreSQL service. The tests did not run migrations against or write test content to the existing development database. This change adds no database migrations or dependencies. smoke_support cleaned up both the test processes and the temporary database.

The actual run executed fmt, clippy (workspace/all-targets, -D warnings), workspace test, architecture gates, frontend api:check/test/check/build, OpenAPI validate/backward compatibility check, and git diff --check. All commands exited 0.

Rust non-empty test groups were 9/10/10/4/11/7/11, for a total of 62 tests. Excerpt from the actual output:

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

The build still reports five existing MDX/HAST MODULE_LEVEL_DIRECTIVE warnings.
The deployment switch/rollback script exited 0 and printed “Result: all passed”.
smoke-themes.py used the latest Rust binary to verify background URL and numeric boundaries, authentication/CSRF, concurrent versions, save and enable snapshots, SSR/CSS, ETag, and deletion restoration. It exited 0.

The real Chromium smoke-browser.py completed a full run and exited 0. Excerpt from the actual output:

```text
PASS 文章/页面 SSR 目录、桌面随动/章节高亮、手机展开/锚点焦点/Escape、动态标题重载、3840px 宽度与无 JS 目录
PASS 纯图标 Dock 展开/Escape、360/768/1440/3840 布局/axe、减少动态效果、群岛独立刷新、字号持久化与专注阅读
PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查
PASS 背景/遮罩/背景模糊/面板模糊预览与保存启用、导出导入、后台隔离及恢复纯色
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

The browser regression suite also passed checks for site identity save, Markdown/media/clipboard, homepage composition and theme import/export, and page create/publish/unpublish/delete. Coverage included dark mode, light mode, reduced motion, and wide theme Dock spacing. During verification, fixes addressed the fractional-pixel anchor highlight boundary and the Astro custom element SSR hidden issue when hidden=false. The update also added keyboard focus to horizontally scrollable code blocks. The preceding results are from local verification. No remote push CI or production release ran.

## Page-context Dock and action dialog (2026-10-10)

Following ADR-0023, this change consolidates the Favicon homepage entry, built-in page icons, article/admin edit action set, search and comment dialog, summary, and persistent page switching. The eighth expand migration adds only pages.dock_icon. Old pages and old clients that omit the field use article. The tests used a temporary UUID database on the existing Postgres instance. The tests did not write test content to the development database or apply migrations to it.

The following ran with exit code 0:
`cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`,
`cargo test --locked --workspace` (63 items, 0 failures), `./scripts/check-architecture.sh`,
`pnpm run api:check`, `test`, `check`, `build` (web directory), `git diff --check`.
OpenAPI local references, the HEAD contract compatibility check, and the 6 contract-checker tests all passed. Actual output:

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

The build still shows the existing upstream MDX/HAST MODULE_LEVEL_DIRECTIVE warning. This change added no new dependencies. `deploy/scripts/test-activate-release.sh` exited 0 and output “结果：全部通过” (Result: all passed). First build the current Rust binary and Astro SSR, then run the following (with SLORAY_TEST_DATABASE_URL set consistently):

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

The browser passed the following at the same time: light and dark themes, reduced motion, 320/360/768/1440/3840px layouts, scroll-following table of contents, island refresh, Markdown/media/clipboard, consecutive admin saves, likes/moderation, and theme and background configuration. After a custom page selects a palette, the public Dock shows the corresponding icon. When you cancel back navigation in comments, the URL, dialog, and input are all preserved. After you confirm discard, forward/back navigation works normally. After search opens for 400 ms, the page remains on the original article. For both the old and new animation movement paths, check the same Dock/homepage node, and verify that the original animation's elapsed playback time does not reset to zero. Manually review article, search, and comment screenshots to confirm that the summary, black overlay, and Dock layout meet current requirements. To deploy an existing environment, apply the eighth migration first, or restart the unified development script to complete automatic migration. Passing locally does not mean passing in remote CI.

## MD3 page transitions, new Dock actions, and image focus (2026-10-10)

This change follows ADR-0024 to remove body zoom. It uses MD3 curves for slide-out/fade-out and slide-in/fade-in. New Dock actions ease in only when first visible. Markdown image width and height are saved as body attributes. The media library provides dimensions. The editor reads missing dimensions for external images before saving. Articles and pages use the same sanitized loading control. This change adds no dependencies or database migrations. Real database tests use a temporary UUID database and do not write test content to the development database.

The following commands ran and exited with code 0: `cargo fmt --all -- --check`,
`cargo clippy --locked --workspace --all-targets -- -D warnings`,
`cargo test --locked --workspace` (63 items, 0 failures), and `./scripts/check-architecture.sh`. The commands `pnpm run api:check`, `test`, `check`, and `build` in the web directory also ran, as did `git diff --check`.

Actual output excerpt:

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

The build still reports the existing upstream MDX/HAST MODULE_LEVEL_DIRECTIVE warning.
The run first built the current Rust binary and Astro SSR. It then set SLORAY_TEST_DATABASE_URL and ran:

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

The full browser regression also passed checks for scroll-following table of contents, 320/360/768/1440/3840px layouts, light and dark themes, theme and background configuration, home page composition and island refresh, search and comment modals, history navigation, custom page icons, and no-JS reading. New assertions check the exit and enter curves and direction of real CSS keyframes. Existing Dock actions do not re-enter. When image responses are delayed, landscape images reserve space at the original 2:1 ratio. The container height and the position of the body text below it have an error of less than 0.1px before and after loading completes. Manual review covered the checkerboard-texture placeholder, the focused intermediate frame, and the final screenshot. The blur disappears, the color blocks fade out, and the final opacity is 1. Failed portrait images keep the 1:2 ratio. Reduced motion turns off blur and gradient. Images remain visible without JS. Copying in the media library carries the 400×200 original image dimensions. An external link with manually removed attributes restores the actual decoded width and height of that derived image on save. API verification confirms that both the body and revision history retain the attributes. The run did not perform a remote push, run CI, or create a release.

## Persistent background tabs, Zen transitions, and unified toast (2026-10-10)

Following ADR-0025, this change places background tabs in persistent chrome outside main. It removes the default size interpolation for page-content snapshots. It keeps automatic height, contain, and top alignment. The Admin Dock uses the server icon. Standalone pages do not render reading progress. The article progress track is transparent. Astro and Rust login/settings pages share colored toasts. When a dialog opens, notifications enter the dialog's DOM subtree and display in the top layer. This keeps the close button clickable and does not steal input focus. This change added no dependencies, database fields, or migrations.

We appended and ran the following commands after the MD3 verification above. All commands exited 0:
`cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`,
`cargo test --locked --workspace` (63 items, 0 failures), `./scripts/check-architecture.sh`,
and the web commands `pnpm run api:check`, `test`, `check`, `build`, and `git diff --check`.
Actual output excerpt:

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

After we rebuilt the Rust binary and Astro SSR, we ran
`python3 scripts/smoke-pages.py` and `SLORAY_TEST_ZEN=1 python3 scripts/smoke-browser.py`
against a UUID-isolated database. Each run wrote test content only to the temporary database and cleaned up automatically. The database connection came from SLORAY_TEST_DATABASE_URL.
The full Chromium/axe, content/API, and native Zen output includes:

```text
PASS 页面 SSR 与 Markdown 预览一致、脚本/危险链接清洗、预览认证与长度限制、purge outbox、Dock 图标默认/持久化/白名单校验
PASS 后台 Tab 持久且位于动效外、快照无尺寸插值、服务器图标、页面无进度/文章透明轨道、Toast 颜色/顶层、不可达图片不阻断保存
PASS 设置页站点名称/Favicon 保存、页面标题/导航/RSS 同步与恢复默认
PASS 主题群岛加载、CSS/布局预览、导入导出、启用快照、恢复删除、外观持久化及 360/768/1440px axe/布局审计
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
PASS Zen 1.23.1b 媒体/主题切页快照无拉伸、后台 Tab 保持节点、Toast 顶层显示/弹窗内可点击
```

The media save regression actively blocks network requests for derived images. The save still fills missing attributes from media metadata to the original 400×200 image. An API check confirms that the body and revision both keep the dimensions. Cover saves do not depend on new image downloads. We also created an unreachable body image. We verified that the save succeeded, the body was not lost, and a yellow warning toast appeared after a full navigation. This replaces the "remeasure derived image dimensions" save strategy in the previous section. Article and image MD3 animations, zero layout shift, no-JS reading, mobile Dock/table of contents, history and comment draft protection, and other regressions continued to pass.

Zen used the locally installed 1.23.1b, native WebDriver BiDi, and a separate temporary profile. It captured frames during media/theme entrance animations. Manual review confirmed that fonts, forms, and preview proportions were correct. Screenshots are at `/tmp/sloray-zen-media-transition.png` and `/tmp/sloray-zen-themes-transition.png`. You can use `SLORAY_TEST_ZEN=only` to run the Zen regression separately. The script closes only the test browser it starts. The build still has the existing upstream MDX/HAST MODULE_LEVEL_DIRECTIVE warning. We did not run remote push CI or a release.

## Page transition overlay and Zen compression regression fix (2026-10-10)

The previous section's Zen verification was insufficient: it did not assert that the animation was actually paused at an intermediate position when the screenshot was taken, and BiDi screenshots cannot prove what the browser snapshot layer actually paints. The earlier conclusion that "page transition snapshots have no stretching" cannot cover the failures reported by maintainers. Rechecking native animations found that old and new snapshots were visible at the same time. Because both fill was not specified, new content appeared early during the delay period, and old content became visible again after exiting. The lazy-loaded theme islands also made the snapshot height inconsistent with the actual body text.

Per ADR-0026, use serial animations on the real main element: after successful loading, slide out and fade out over 200 ms; after replacement, slide in and fade in over 350 ms. Keep the MD3 curve, forward/back direction, and no scaling. Skip the native snapshot layer; Dock and background Tab continue to persist. Exit and enter each hold their endpoint states, and aborting navigation restores the visible body text.

The new Chromium regression freezes real Web Animations API animations and asserts timing, playState, MD3 curve, handoff opacity, and disconnection of the old body text. Zen 1.23.1b uses a separate temporary profile, pauses exit and enter at 120 ms each, and verifies from PNG pixels that the 240×64 marker keeps its original size and that no marker from the other page appears. The marker's actual color must also be in the fade-out or fade-in state, to prevent mistaking the final page for an intermediate frame. Coverage includes home to article, long article back to home, theme to account, account to theme, and theme to media. Theme islands still keep the preview height after loading. Dock and background Tab keep the same node. Manual review of native screenshots for theme exit and enter showed normal fonts, forms, and preview proportions.

Skipping the snapshot rejects the ready Promise per the specification. Register a rejection handler before skipping to avoid an unhandled "Transition was skipped". Astro still observes the actual updateCallbackDone, so page transition errors are not hidden. The consecutive navigation regression also covers the compatibility path without native View Transitions, cancellation during exit/enter, reduced motion, and restoring the visible body text before a network failure turns into a full navigation. Independent verification that keeps the native API also passes the same cancellation and failure recovery assertions, with pageerror at 0, without using a test interceptor to handle the native ready Promise.

Actual execution and exit 0: `cargo fmt --all -- --check`,
`cargo clippy --locked --workspace --all-targets -- -D warnings`,
`cargo test --locked --workspace` (63 items combined across the crates, 0 failures),
`./scripts/check-architecture.sh`, web's `pnpm run api:check`, `test`, `check`, `build`,
and `git diff --check`. This change has no Rust, dependency, or database migration changes.
Actual output excerpt:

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

Executed on the final build using a UUID-isolated database
`SLORAY_TEST_ZEN=1 python3 scripts/smoke-browser.py`, exit 0.
Actual output from the full Chromium/axe and native Zen regressions includes:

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

The Zen screenshot is `/tmp/sloray-zen-{home-post,long-post-home,themes-users,users-themes,themes-media}-{departing,arriving}.png`. The marker and long body text fill are injected only by tests. The build still has the existing upstream MDX/HAST MODULE_LEVEL_DIRECTIVE warning. Remote push CI and release were not run.

## Multiple-image uploads and Material control cleanup (2026-10-11)

Reviewed the project architecture, media, backend, theme, and contributing documentation. Checked the official Material buttons, icon buttons, cards, connected button groups, and accessibility guidelines. The site explicitly uses filled, tonal, outlined, and text buttons according to action emphasis. Cards use three styles: filled, outlined, and elevated. Removed duplicate outer borders and hover scaling. The editor switch uses a connected button group. Preserved `aria-pressed`. Interactive targets are at least 48px. Preserved keyboard focus and reduced-motion settings. The sources for the specifications are listed in [theme documentation](themes.md#controls-and-cards).

Media upload supports selecting multiple images at once. It validates each image independently and reports its status. All original images complete direct upload and registration first, then wait for derived images. A single failure does not block later images. Retry includes only the failed items. Registered images that time out during processing remain in the media library. Thumbnails show only the image and a light blue square background. Removed the outer border and visible copy label. Preserved the accessible name for the copy action. The updated list reuses image nodes to avoid duplicate decoding and loss of keyboard focus. A late polling response after deletion must not restore deleted items.

The following commands ran and exited 0: `cargo fmt --all -- --check`,
`cargo clippy --locked --workspace --all-targets -- -D warnings`,
`cargo test --locked --workspace` (63 items total, 0 failures),
`./scripts/check-architecture.sh`, `cargo build --locked --bin sloray`, the web project's
`pnpm run api:check`, `test`, `check`, `build`, and `git diff --check`.
Actual output excerpt:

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

The final build uses UUID-isolated databases to run
`python3 scripts/smoke-browser.py` and
`SLORAY_TEST_ZEN=only python3 scripts/smoke-browser.py` separately. Both use
`SLORAY_TEST_DATABASE_URL` to provide a local PostgreSQL connection and exit 0.
Chromium regression covers the second-image failure in a three-image upload, retrying only the failed item, image nodes and focus retention, late polling and the deletion race, keyboard copy, desktop and mobile layouts, and light and dark axe checks.
Additional unit tests cover processing polling failure, the polling attempt limit, and stopping the batch after leaving the page.
The full existing browser regression continues to pass. Actual output includes:

```text
PASS 多图上传、单张失败不中断、仅重试失败项、焦点/解码节点保留、删除轮询竞态、图片方形无边框与浅深色/手机 axe 检查
PASS 主题群岛加载、CSS/布局预览、导入导出、启用快照、恢复删除、外观持久化及 360/768/1440px axe/布局审计
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
PASS Zen 1.23.1b 公众/后台切页真实中间帧无重叠/压缩、长短正文原尺寸、后台 Tab/Dock 保持节点、Toast 顶层显示/弹窗内可点击
```

Manual inspection of `/tmp/sloray-media-{desktop,dark,mobile}.png`, `/tmp/sloray-media-picker.png`, `/tmp/sloray-media-picker-mobile.png`, and homepage screenshots confirmed that images have no outer border and verified the action hierarchy and responsive layout. The browser used an isolated test object service. Real R2 was not verified. This update made no dependency, database migration, or deployment changes. The build still has the existing upstream MDX/HAST MODULE_LEVEL_DIRECTIVE warning. No remote push CI or release ran.

## Unify Toast, sign-in, and settings page design (2026-10-11)

Toast reuses the shared rounded corners, semantic-color-filled surface, and elevation shadow. It removes the outer border. The close button uses a local Material icon and a 48px tap target. It keeps the ADR-0025 four notification types, maximum of four, top-layer display, 6/12-second durations, pause on hover or focus, and focus restoration after close. It does not change to a single bottom Snackbar. Both light and dark modes use opaque surfaces. Long notifications scroll within the viewport safe area.

The sign-in and settings pages reuse `forms.css`. The default color scheme aligns with the built-in admin blue and reads the same browser light/dark preference. Sign-in uses a narrow filled card. Settings are grouped by responsibility. Some desktop fields use two columns; mobile uses one column. Help text is associated with fields. Passwords and saved keys are not echoed. The standalone save result page and install page for site identity also use shared typography. The mobile settings navigation collapses by default when JS is enabled, expands with the keyboard, and restores desktop navigation across breakpoints. Without JS, it keeps expanded navigation. The business logic for authentication, configuration validation, atomic save, and leaving secrets blank is unchanged.

Actual execution exited 0:
`cargo fmt --all -- --check`,
`cargo clippy --locked --workspace --all-targets -- -D warnings`,
`cargo test --locked --workspace` (63 total, 0 failed),
`./scripts/check-architecture.sh`, `cargo build --locked --bin sloray`, web
`pnpm run api:check`, `test`, `check`, `build`, and `git diff --check`.

Actual output excerpt:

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

A real Chromium run used the final build and a UUID-isolated database to execute `python3 scripts/smoke-browser.py`. It exited 0. It covered light and dark modes and axe at 320/390/1280px. It covered failed sign-in retaining the email and not echoing the password, no-JS sign-in error text, browser appearance preference, native save of runtime settings, standalone save of site identity, and subsequent media upload. Toast checks covered four surface types, plain-text content, the 48px close control, and keyboard focus restoration. Settings navigation checks covered initial collapse, keyboard expansion, retaining the manual selection at the same breakpoint, desktop expansion on return, and availability without JS. The full existing media, theme, public reading, and admin CRUD regressions continued to pass. Actual output includes:

```text
PASS 登录页浅深色/320/390/1280px axe、错误保留邮箱不回显密码、无 JS 反馈、Toast 四类表面/48px关闭/纯文本与键盘焦点恢复
PASS 设置页浅深色/320/390/1280px axe、手机导航折叠/键盘展开/断点同步/无 JS 可用、运行时配置原生保存、密钥留空与保存反馈
PASS 设置页站点名称/Favicon 保存、页面标题/导航/RSS 同步与恢复默认
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

The final Toast styles also passed verification with `SLORAY_TEST_ZEN=only python3 scripts/smoke-browser.py` and exited 0. Actual output:

```text
PASS Zen 1.23.1b 公众/后台切页真实中间帧无重叠/压缩、长短正文原尺寸、后台 Tab/Dock 保持节点、Toast 顶层显示/弹窗内可点击
```

Manual review covered desktop and mobile light and dark screenshots of sign-in and settings, and the four Toast surfaces. Screenshots are at `/tmp/sloray-{login,settings}-{light,dark}-{1280,390}.png` and `/tmp/sloray-toasts-{light,dark}.png`. Tests used isolated PostgreSQL and an object service. They did not verify real R2. This work has no dependency, database migration, or deployment changes. The build still has existing upstream MDX/HAST MODULE_LEVEL_DIRECTIVE warnings. The work did not run remote push CI or release.

## Settings page browser CI breakpoint race fix (2026-10-11)

`dev` commit `147d2c1baa5d2067655755220f6e1e20c74dc296`: [push CI #7](https://github.com/HelixCopex/sloray-blog/actions/runs/38102354503) had eight jobs. Seven passed. The failure occurred in the "Browser interaction and accessibility audit" step of the migration job. The migration up/down/up and the earlier real database and SSR verification passed. Actual failure log:

```text
AssertionError [ERR_ASSERTION]: settings navigation must collapse on mobile
false !== true
at responsive (.../web/scripts/forms-browser.mjs:9:16)
at async testSettingsDesign (.../web/scripts/forms-browser.mjs:99:3)
```

The test read `details.open` immediately after `setViewportSize()` returned. The settings page asynchronously synchronized the desktop/mobile navigation state through `matchMedia('change')`. The full local regression also failed at the same assertion and read `true` before the mobile toggle. The fix only makes the test use `waitForFunction` to wait for the target expanded state. After returning to desktop, the test waits for the navigation link to be visible. The fix preserves keyboard, user selection within the same mobile breakpoint, no-JS, and axe assertions. It does not add fixed delays or change product code, Toast, dependencies, the database, or deployment.

The following commands ran and exited 0: `cargo fmt --all -- --check`,
`cargo clippy --locked --workspace --all-targets -- -D warnings`,
`cargo test --locked --workspace`, `./scripts/check-architecture.sh`, and the web's
`pnpm run api:check`, `test`, `check`, `build`, as well as
`node --check web/scripts/forms-browser.mjs` and `git diff --check`.
The verification ran `python3 scripts/smoke-browser.py` with isolated PostgreSQL and object service. It exited 0, and the full login/settings/media/theme/public reading/admin CRUD regression passed. Actual output excerpt:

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

Separately, the verification ran 100 isolated breakpoint switches with the real page synchronization script and the fixed wait function. Before waiting, 99 reads returned the old state. After waiting, all passed. Keyboard switching, manual state retention within mobile, and desktop visibility all worked correctly. The build retained existing upstream MDX/HAST warnings. This section records local fix verification. The CI result for the remote fix depends on the GitHub Actions run for the new commit.

## Five-version revision history and body recovery (2026-10-11)

Local environment: Cargo 1.98.1, Node 26.11.1, pnpm 12.11.2, PostgreSQL 18.6.
The following ran and exited 0: `cargo fmt --all -- --check`,
`cargo clippy --locked --workspace --all-targets -- -D warnings`,
`cargo test --locked --workspace` (63 items), `cargo build --locked --bin sloray`,
`./scripts/check-architecture.sh`, the web commands `pnpm run api:check`, `test`, `check`, `build`,
and the two browser scripts `node --check` and `git diff --check`.
We also compared the CLI OpenAPI with the committed contract and ran `scripts/check-api.py --validate`,
`--base-ref HEAD`, and `scripts/test-api-contract.py` (6 items). All passed, and the contract did not change.
Actual output excerpt:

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

We ran `scripts/smoke-migrations.py`, `smoke-revisions.py`,
`smoke-content.py`, and `smoke-dev-start.py` against a real isolated database. All exited 0.
`deploy/scripts/test-activate-release.sh` exited 0, and a failed switchover can still return to the previous version.
Actual output excerpt:

```text
PASS 九条迁移 Applied；旧修订裁剪/同时间排序/重放、down all → up、down 2 → up、fresh，21 张表重建成功
PASS 五版本裁剪、文章隔离、鉴权、并发 409、事务失败回滚、同时间排序与游标
PASS SSR 首次修订加载失败不阻断编辑器或改变文章正文
PASS 自动升级四迁移旧库到九迁移/21 表、保留原有文章、页面与主题 API/SSR/群岛可用
```

The full `python3 scripts/smoke-browser.py` regression and the final
`SLORAY_TEST_REVISIONS=only python3 scripts/smoke-browser.py` targeted verification both exited 0.
Coverage includes five-card/adjacent diff, plain-text XSS protection after SSR and refresh, body-only reset and one undo,
preview/word-count sync, unsaved-leave interception, disabling during save and delete, successful refresh/trim, retry on read failure,
retain body and undo on 409, and light and dark themes, 390px/1280px, reduced motion, and axe.
We manually checked screenshots `/tmp/sloray-revisions-desktop.png` and
`/tmp/sloray-revisions-dark-mobile.png`. Actual output:

```text
PASS 修订五版本/相邻差异/XSS、仅正文重置/撤销/预览/字数/离开检查、保存禁用/自动刷新/失败重试/409、深色移动端 axe
PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查
```

The first database start attempt in the sandbox stopped the development database because process isolation did not recognize an existing host process. We recovered it on the host. Subsequent database verification used isolated databases that clean up automatically. We ran the dependency audit on the host to allow updating the RustSec cache. The build retains the existing MDX/HAST MODULE_LEVEL_DIRECTIVE warning. We did not run the new data migration against the regular development database or the production database. A down migration or binary rollback will not restore trimmed revisions. We did not push, run remote CI, or release.

## Admin navigation, Markdown, and mobile Lighthouse (2026-11-15)

I ran Lighthouse 13.6.0 on the local machine against a same-origin API recompiled after an Astro production build and dependency update. Chromium 151 used default mobile emulation (412 × 823, 4× CPU throttling). The home page, existing article, and About page used the current public theme and background from the development library. I used an isolated PostgreSQL database to publish [Test Markdown](markdown-sample.md) and to run the admin login audit.

| Page | Performance | Accessibility | Best practices | SEO |
|---|---:|---:|---:|---:|
| Home page | 100 | 100 | 100 | 100 |
| Existing article `/posts/hello` | 100 | 100 | 100 | 100 |
| About page | 99 | 100 | 100 | 100 |
| GFM test article | 94 | 100 | 100 | 100 |
| Admin comments page | 96 | 100 | 100 | 100 |
| Article edit page with sample draft | 100 | 100 | 100 | 100 |

Before optimization, the existing article had a performance score of 86 and a CLS of 0.266. The final build had a performance score of 100 and a CLS of 0.006 in three consecutive runs.
The mobile table of contents collapses before first paint. After interaction is enabled, it reuses the table of contents links that the server already generated.

Chromium verified the sample draft's tables, task lists, long code, footnote round trips, and keyboard-expanded details at 320px in dark mode and 1280px in light mode. Axe reported 0 WCAG 2.0/2.1 A/AA violations in the body. Preview, public article, and standalone page generated the same body.
`SLORAY_TEST_ZEN=1 python3 scripts/smoke-browser.py` exited 0 and covered horizontal scrolling of admin highlights, line wrapping on narrow screens, reduced motion, and page handoff in Chromium and Zen.

After updating Cargo.lock, the architecture gate output `advisories ok, bans ok, licenses ok, sources ok`.
The Rust workspace passed 63 tests. Clippy and the Rust 1.94.1 all-target check passed. The new binary passed setup, content, search, and media regressions in a temporary PostgreSQL database. These regressions covered multi-instance sessions, Chinese index rebuild, presigned uploads, and WebP derivation. Frontend tests output `25 pass, 0 fail`, and Astro output `0 errors, 0 warnings, 0 hints`.

## Table of contents, blockquotes, GitHub alerts, and Mermaid (2026-11-15)

[Test Markdown](markdown-sample.md) includes a set of nested blockquotes, five GitHub alert types, and a flowchart and sequence diagram with Chinese titles and descriptions. Chromium opened this article on the development server. The initial viewport did not download Mermaid. After scrolling to the charts, the two charts shared one local engine request. At a 390px viewport, the flowchart displays in full. At a 320px viewport, wide charts scroll inside the component.

The browser regression used an isolated PostgreSQL database. It published the same sample document to a public page and modified the preview in the editor after sign-in. Checks covered table of contents links, nested blockquotes, five alert types, charts, dark mode, reading without JavaScript, and code fallback. The following checks passed: frontend unit tests `28 pass, 0 fail`, Astro `0 errors, 0 warnings, 0 hints`, and Chromium and Zen regressions.

Lighthouse 13.6.0 ran with the same-origin API and the Astro production build, using default mobile emulation. Accessibility, best practices, and SEO scored 100 in every round on all six pages. The following table lists measured performance.

| Page | Performance (each round) |
|---|---|
| Home page | 98 |
| Development database article `/posts/hello`, with site background and sample document | 88, 95, 99 (median 95) |
| About page | 100 |
| Public sample document in the isolated database | 100 |
| Admin comments page | 96 |
| Editor page with the full sample document | 89, 95, 97 (median 95) |

The editor page's off-screen preview block defers layout. It restores the full layout before preview. The development database article and editor page scored below 90 in the first round. Their total blocking times were 480ms and 430ms, respectively. Both pages downloaded the chart engine only after scrolling near the charts.

## LaTeX formulas and cold-start first screen (2026-11-16)

The [Test article](markdown-sample.md) uses the same set of bird observation data to demonstrate inline subscripts, fractions, summation, and weighting by quantity. The server directly outputs 5 inline MathML instances and 2 standalone MathML instances. At 412px on mobile, both formulas are fully visible. At 320px, long formulas scroll within the formula bar, and the keyboard can focus that bar. With JavaScript disabled, formulas remain readable. We compared screenshots before and after the production build changes in the same mobile viewport. The article title, summary, TOC, first paragraph, quote, and edit page top bar and form positions and sizes all match.

Lighthouse 13.6.0 uses Chromium 151's default mobile emulation, 412 × 823, and 4× CPU throttling. Each round starts a new Chromium process, a temporary browser profile, and an Astro production service. After the service is ready and listening, it audits the target URL directly. The public page uses development-library article `/posts/hello` and its site background. The edit page in an isolated library restores the same title, tags, body, and five most recent revisions through normal login and the writing API. Confirm that each run reaches the real edit form.

| Page | First performance | Second performance | Third performance | LCP per run (s) | Total blocking time per run (ms) |
|---|---:|---:|---:|---|---|
| Public test article | 100 | 99 | 99 | 1.51 / 1.96 / 1.86 | 25 / 0 / 0 |
| Signed-in article edit page | 98 | 98 | 98 | 1.82 / 1.82 / 1.82 | 0 / 0 / 99 |

All six reports score 100 for accessibility, best practices, and SEO. The maximum CLS is 0.0061.

The reading page loads TOC styles separately. Media selectors load styles only on pages that use them. Larger stylesheets use separate cacheable resources. In a cold-start comparison of the same article, the separate stylesheet reduces the first HTML from about 98 KB to 57 KB. For long articles, off-screen layout is deferred by section. When the TOC scrolls, it measures only the current and adjacent headings. The default sans-serif theme prefers locally installed Simplified Chinese fonts. Formulas and body text do not download fonts. The edit page reuses one session query per request, reads the article and revisions in parallel, and parses the original revision text only when restoring the body. We compared the long-article first screen at 320, 412, and 1200px viewports. In Chromium with JavaScript enabled and disabled, the browser's built-in find locates the footnote at the end. Footnote links work in both directions, and printing expands the full text. On mobile, the first read of the Chromium accessibility tree enumerates only nearby sections. Keyboard operation, focus jumps, or scrolling restore the full-text layout. The edit page revision area keeps the same 266-line diff. DOM elements drop from 1,077 to 811. Screenshots of the diff area at 412px and 1200px are pixel-identical.

Front-end unit tests output `32 pass, 0 fail`. Astro check `0 errors, 0 warnings, 0 hints`. OpenAPI contract check, production build, and Chromium and Zen browser regressions pass. The Rust workspace passes 63 tests. Formatting, Clippy, architecture gates, and release rollback tests pass. `cargo deny` outputs `advisories ok, bans ok, licenses ok, sources ok`. Comparing lockfiles before and after the change, `pnpm audit --prod` returns the same 12 existing announcement numbers. The formula dependency uses fixed KaTeX 0.19.1.

## Mermaid focus, expansion animations, and fonts (2026-11-16)

Mermaid uses rounded, filled surfaces with no outer stroke. Nodes, text, and connectors match the semantic colors of the current theme.
When a same-origin engine response is delayed, the chart transitions from a blurred placeholder to a clear drawing. The display area height and the position of the following body text stay unchanged.
In a 412 × 823px viewport, the display area always measures 448px, and the component containing the source summary always measures 512px.
Wide and tall charts scroll within the area. When the reader expands the source, the body text gains the space that the source needs. Source opened during loading stays expanded after the chart renders.

Browser regression verifies intermediate expansion frames for the mobile table of contents and Dock. During expansion, the component size is between the start value and the end value.
Close, rapid reverse click, Escape, breakpoint change, reduced motion, and local navigation all clear animations.
A table of contents link collapses the table of contents immediately and hands off heading focus while preserving native anchor positioning. With JavaScript disabled, the native table of contents and chart source remain available.

Glyph checks in local Chromium confirm that regular formula variables use `TimesNewRomanPS-ItalicMT` and numbers and operators use `TimesNewRomanPSMT`. Explicit special math letters retain their math semantics. When Times New Roman is missing, use the serif fallback.
The Google Fonts CSS and font files both measured HTTP 200. Code and the editor use JetBrains Mono and keep default ligatures.
Online fonts are requested after page load. `font-display: optional` prevents slower font responses from replacing text that the reader is reading.

Edit preview Mermaid has a stable display area. Remove the component's duplicate offscreen size estimate. The screen reader name of the revision restore button includes the full visible button text and the version time.

The final production build uses Lighthouse 13.6.0 default mobile emulation (412 × 823px, 4× CPU throttling).
Each round restarts Chromium, a temporary browser profile, and the Astro server. The public page uses `/posts/hello` from the development library. The edit page restores the same body text and the five most recent revisions in an isolated library. The performance of six consecutive reports follows.

| Page | First performance | Second performance | Third performance | LCP per round (s) | Total blocking time per round (ms) |
|---|---:|---:|---:|---|---|
| Public test article | 99 | 97 | 98 | 1.96 / 1.97 / 1.97 | 43 / 142 / 122 |
| Signed-in article edit page | 94 | 97 | 98 | 1.82 / 1.81 / 1.81 | 239 / 121 / 8 |

All six rounds had CLS 0. Accessibility and SEO were both 100. The article had Best Practices 100 in the first two rounds. The other four reports had 96.
The last four rounds had Google Fonts DNS resolution failures, network changes, or connection closures. The external site background in the third article round also had a connection closure.
These network errors remain as reported. When fonts are unreachable, use the system monospace fallback.

The final browser regression exited 0 and covered Chromium and Zen 1.24.2b. The frontend output `32 pass, 0 fail`. The Astro check `0 errors, 0 warnings, 0 hints`. The OpenAPI check and production build passed.
The Rust workspace output 63 passing tests. The format, Clippy, and architecture gates passed. `cargo deny` output `advisories ok, bans ok, licenses ok, sources ok`.

## Continuous Dock, mobile side column, and page-transition morph (2026-11-16)

We verified the production build in an isolated PostgreSQL 18 database and real Chromium. Desktop navigation, page actions, and tools use an evenly spaced single-column layout.

When collapsed on mobile, they form a centered horizontal row. When expanded, they move to a 66px-wide single-column capsule on the right. After you inject 16 additional navigation items in a 320 × 320px viewport, the list scrolls within the column, and the collapse button remains in the viewport. Escape, outside click, focus restoration, breakpoint switching, and no-script navigation pass.

We froze the real animation timeline and confirmed that when an article enters, the column body height is between the start and end values, and the new button opacity is between 0 and 1. When it exits, the original action immediately leaves the interaction and accessibility trees, and an inert painted copy with SVG icons and no duplicate IDs fades out. Existing nodes do not re-enter. Switching articles with the same action set does not produce a layout animation. On a rapid reversal, it continues from the current painted geometry. Options outside the scroll area do not generate exit copies. With reduced motion, there is no morph animation or residual copy. The legacy browser path with moveBefore disabled keeps the node and the existing timeline.

Running `SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-browser.py` exits 0 and covers public pages, article animations, the table of contents, comments, admin editing and revisions, media, themes, and the WCAG 2.0/2.1 A/AA audit. Actual output for the focused tests:

```text
PASS Dock 连续单列、手机右侧展开、按钮进出/栏体中间帧、快速反向/切页、320px 长栏滚动/焦点、减少动态效果与旧浏览器持久化
```

Formatting and Clippy checks exit 0, and the Rust workspace passes 63 tests in total. The OpenAPI contract check, the 32 frontend tests, Astro check, production build, architecture gate, and `git diff --check` pass. Actual output excerpt:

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

The production bundle still has an upstream MDX module `MODULE_LEVEL_DIRECTIVE` warning, and the build succeeds. This change adds no dependencies. The above is local validation; we did not run remote push CI or publish.

## Fixed mobile bottom bar, staged sidebar, and blur dissolve (2026-11-16)

We run Chromium against the production build and an isolated PostgreSQL 18 database. For the home page and article page at 390 × 844px, we compare the coordinates and size of each bottom-bar icon item by item. The change during the entire expansion is less than 0.1px. The expand button first detaches from the bottom bar and moves to the right in 220ms. During this stage, extra options stay hidden. After the button arrives, the sidebar expands in 350ms. The sidebar does not contain copies of the home page, search, or article like/comment controls. Desktop keeps the original navigation order.

We freeze the actual timelines of both stages and check the button's in-transit position, the intermediate sidebar height value, and the width of the released slot on the bottom-bar surface. The exit operation changes from clear to a 24px blur and dissolves to transparent within 160ms. Intermediate frames are both blurred and partially transparent, and the position does not slide upward. The exit copy retains the SVG icon, inert, and aria-hidden. Scroll clipping still works, and fully visible items keep blurred edges.

Rapid reversal, page switching in transit, Escape, outside click, reduced motion, and breakpoint changes all pass. The old stage did not re-expand the sidebar later. A 320 × 320px viewport injects 16 navigation items and verifies independent sidebar scrolling, that the collapse button is visible, that hidden actions are immediately unfocusable, and focus restoration. The full site-wide regression covers existing public/admin, editing and revision, theme preview, media, no-script, and legacy-browser persistent node checks, and exits 0 at the end. Targeted actual output:

```text
PASS Dock 快速模糊溶解、手机底栏图标原位、按钮先移动后展开额外侧栏、分阶段中间帧/反向/切页取消、长栏滚动/焦点及减少动态效果
```

Formatting, Clippy, 63 Rust tests, OpenAPI, 32 frontend tests, Astro check, production build, and architecture gates pass. Actual output excerpt:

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

## Unified settings binding and mobile sidebar memory (2026-11-16)

See [settings.md](settings.md) for the settings field list. The public settings page now uses the Astro public admin layout. In browser tests, after entering settings from the article list and after an enhanced save, the window marker, Dock, and admin Tab remained the original instances. The mobile sidebar retains the expanded selection during partial page navigation, refreshes, mobile width adjustments, and round trips across the desktop/mobile breakpoint. The existing regression tests pass for staged expansion, bottom bar icons staying in place, fast blur dissolve, long column scrolling, focus, and reduced motion.

An isolated PostgreSQL 18 database validates administrator, author, and visitor permissions, CSRF, read redaction, empty key retention, and explicit CDN removal. Invalid configuration and a real unreachable new database both leave the configuration unchanged. Concurrent submissions of the site identifier produce one success and one conflict. An independent SSR bundle without `node_modules` passes scriptless configuration saving and the legacy `/admin/settings/site` form path. It also verifies handoff of a newly issued CSRF Cookie, validation of the submitted value as-is, and a single write to the selected healthy upstream.

A locally compiled Nginx 1.30.5 loads the repository production configuration and connects to the real Astro/API using a temporary certificate and a random local TLS port. The public Host includes a port. The client injects an incorrect forwarded protocol, Host, and Port. After Nginx overrides or clears them, a legitimate origin can save. A malicious Origin and an incorrect CSRF both return 403, and the configuration remains unchanged. The CSRF Cookie has the Secure flag set. Origin checks remain enabled. Upgrades require synchronizing the host's Nginx configuration. The release script does not replace this step.

The following commands were run (the project development database provides the database connection string; each test creates and deletes its own isolated database):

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

All commands above exited 0. The Rust workspace passed 65 tests in total. The 6 samples in the contract compatibility check passed. Re-running `sloray openapi` produced content byte-for-byte identical to the registered contract. actionlint 1.7.12, obtained using the CI-pinned version and checksum, checked the workflows and exited 0. Actual output excerpt:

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

The full Chromium regression also covers content/history navigation, comments, Markdown/formulas/charts, editing and five-version revisions, direct media upload and reuse, theme preview/enable, standalone pages, and WCAG 2.0/2.1 A/AA audits. Manual inspection of mobile light and desktop dark settings screenshots showed normal field and help text layout and an empty saved private input. The build still has the existing upstream MDX `MODULE_LEVEL_DIRECTIVE` warning, and the production package succeeded. No dependencies were added. This was local verification. No remote push CI or release ran.

## Fast page transitions and sitewide Lighthouse (2026-11-16)

Based on [ADR-0034](adr/0034-fast-standard-navigation-motion.md), content page transitions now use Material 3 standard-accelerate / standard-decelerate. Exit is 100ms, enter is 200ms, and distance is reduced from 48px to 24px. Total duration drops from 550ms to 300ms, about 45% shorter. Timing and curves are read from CSS tokens and are compatible with both production-minified `.1s` and unminified `100ms`. Chromium and Zen freeze the real animation at half the duration. This verifies partial transparency, a single content body, transparency at both the end of exit and the start of enter, forward/back direction, cancel/failure recovery, persistent Dock/Tab, reduced motion, and no-script reading. I manually checked mid-frame screenshots of exit and enter. The content body had no overlap or scaling.

In the baseline, theme workbench mobile performance was 86 and CLS was 0.2413. The largest shift came from the asynchronous workbench pushing the first-screen footer. The loading area now reserves one screen height and keeps deferred islands. In the focused retest, performance was 100 and CLS was 0.0248. Home page widgets select h2/h3 based on whether the parent section has a heading. Standalone refresh keeps the same hierarchy and font size. Accessibility was 98 before the fix. The Rust self-contained login/install pages add a description and an inline favicon to prevent the browser from requesting a nonexistent `/favicon.ico`.

Lighthouse 13.6.0 uses Chromium 151. Mobile keeps the default 412 × 823, 4x CPU throttling, and mobile network emulation. Desktop uses the native desktop preset. Each report starts a new Astro production process, Chromium instance, and temporary configuration. It does not warm target URLs, disable audits, or reuse cache. For public pages, the isolated database enables a theme package read from the current development site. This package includes an external background, 19px background blur, and 14px panel blur. The content body uses a full Markdown sample. Through the normal API, the isolated database creates a cover, five revisions, a standalone page, a pending comment, an author, a theme, and three real uploaded and derived images. Logged-in audits carry a temporary session through a same-origin proxy and verify the final URL and actual form content. This does not change development database articles, accounts, or themes.

The login and install pages keep the existing `noindex, nofollow`. Raw SEO scores are disclosed separately. The first three categories still use the 90-point threshold. Lighthouse refuses to score real 404 documents, so check their status and body separately. The old `/admin/settings/site` GET continues to verify the 303 redirect to `/admin/settings`. Do not treat the destination page as a new audit result. RSS, sitemap, JSON API, and HTML fragments are not full pages. They remain covered by functional regression and are excluded from Lighthouse scores.

The same production build produced 42 valid reports. Mobile ran in batches. Desktop ran the full batch. The summary revalidated each report file, the four raw scores, target URL, HTTP 200, device type, cold cache, and noindex exception. Actual output:

```text
PASS 42 份报告，38 份四项 >=90，4 份 noindex 页面前三项 >=90；6 项 HTTP 响应检查通过
```

| Page | Mobile: Performance / Accessibility / Best practices / SEO | Desktop: Performance / Accessibility / Best practices / SEO |
|---|---|---|
| Home | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Public article | 97 / 100 / 100 / 100 | 99 / 100 / 100 / 100 |
| About page | 100 / 100 / 100 / 100 | 99 / 100 / 100 / 100 |
| Standalone page | 99 / 100 / 100 / 100 | 99 / 100 / 100 / 100 |
| Tag page | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Search entry | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Search with results | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Search without results | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Login (noindex) | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| Install (noindex) | 99 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| Post list | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| New post | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Edit post | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Page list | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| New page | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Edit page | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Comment moderation | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Media library | 100 / 98 / 100 / 100 | 91 / 98 / 100 / 100 |
| Theme workbench | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Account management | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Settings | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

The maximum mobile CLS was 0.0579. On desktop, the media library had a CLS of 0.1566 when the thumbnail list first populated and a performance score of 91. This is the lowest performance score in this round, and it still exceeds the threshold. Login/install pages have an SEO score of 60. The only remaining SEO deduction is intentional noindex. The summary and per-page raw HTML/JSON reports are saved in `.dev-cache/lighthouse-20261116/final/summary.json` and the same directory.

To reproduce the full matrix, run the following command. If you do not pass `--theme`, the built-in default theme is used. The theme package and raw reports from this run are saved in ignored directory `.dev-cache/lighthouse-20261116/`.

```bash
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/lighthouse.py \
  --theme .dev-cache/lighthouse-20261116/current-theme.json \
  --output .dev-cache/lighthouse-20261116/final
```

Other gates actually run:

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

Rust: 65 tests passed in total. Actual output excerpt:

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

The production build retains the existing upstream MDX `MODULE_LEVEL_DIRECTIVE` warning and the build succeeds. This run added no dependencies, database migrations, versions, or tags. It did not push, run remote CI, or publish.

## In-place focus and persistent backdrop deformation (2026-11-16)

Based on [ADR-0035](adr/0035-smooth-page-focus-motion.md), page transitions no longer slide or scale body text. They use an in-place 8 px defocus/focus and fade-out/fade-in, keeping 100 ms exit plus 200 ms enter. Entry uses the Material standard curve with zero starting slope: opacity is 0.0285 for the first 10 ms and 0.0995 on the first 60 Hz frame. This avoids the roughly 41% step at the first frame of the original standard-decelerate curve.

`main` preserves the natural layout, jump focus, and reading landmarks. `#page-content` handles focus independently. A persistent empty `#page-surface` carries the theme's body background. It stays visible during the handoff and changes from the old rectangle to the new rectangle with the 200 ms standard curve. It does not scale text or participate in content layout. Island size changes during deformation and the next navigation continue from the current painted size. After completion, it returns to filling naturally with the body content. Both background layers sit together in the isolated layer on body, keeping the footer, Dock, and background tabs in the foreground. The theme workbench's no-script preview uses the same structure and styles. Reduced motion, pagehide, canceled navigation, and failure recovery all clear temporary state.

Chromium covers native and compatibility routing and samples opacity, blur radius, and body coordinates segment by segment. Navigating again before the first frame of a new page does not start a stale animation. The backdrop-specific verification checks monotonic size changes for 640×754 → 900×8124 and 640×12732 → 900×727. It keeps the same node and unchanged opacity/filter. Island height increases and consecutive page changes have no size jumps, and no extra scrollbar remains after completion. Final unpaused playback captures 14 frames with a maximum frame interval of 16.8 ms. Body text does not move, focus is monotonic, and the backdrop remains visible. These are local browser sampling results. Separate frame-by-frame pause tests verify the endpoints and monotonicity of the full curve. Zen 1.24.2b verifies in-place focus, persistent backdrop deformation, original dynamic island size, Dock/Tab node retention, and end cleanup in real intermediate frames for Home/Article, Long article/Home, Theme/Account, Account/Theme, and Theme/Media. Manual checks of the light backdrop shrink screenshot and the Zen dark entry screenshot confirm that the backdrop does not cover the footer and that text has no overdraw or compression.

Actual execution:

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

The site-wide interaction regression passes. After the final background-layer adjustment, the focus/backdrop and Zen checks ran again. The settings-page keyboard regression first waits for the breakpoint event to stabilize for two frames. This removes the race in the initial run between the media query restoring the Dock preference and the keypress. Rust passes 65 tests in total, and the frontend passes 34 tests in total. Actual output excerpt:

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

Using Lighthouse 13.6.0, an isolated database, real authentication, and the current theme package from the previous section, the final production build again produced the full mobile/desktop matrix. The run does not warm up or disable audits. The 404 and 303 responses remain real, and the login/install pages keep noindex and disclose the original SEO scores. Actual output:

```text
PASS 42 份报告，评分门槛 90，0 份未达标；登录/安装页保留 noindex，SEO 单列
PASS 42 份原始报告与汇总一致；38 份四项 >=90，4 份 noindex 页面前三项 >=90；6 项 HTTP 检查通过
```

| Page | Mobile: Performance / Accessibility / Best Practices / SEO | Desktop: Performance / Accessibility / Best Practices / SEO |
|---|---|---|
| Home | 96 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Public article | 98 / 100 / 100 / 100 | 95 / 100 / 100 / 100 |
| About page | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Standalone page | 99 / 100 / 100 / 100 | 99 / 100 / 100 / 100 |
| Tag page | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Search entry | 98 / 100 / 100 / 100 | 99 / 100 / 100 / 100 |
| Search with results | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Search with no results | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Login (noindex) | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| Install (noindex) | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| Article list | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| New article | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Edit article | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Page list | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| New page | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Edit page | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Comment moderation | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Media library | 100 / 98 / 100 / 100 | 93 / 98 / 100 / 100 |
| Theme workbench | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Account management | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Settings | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

Mobile minimum performance is 96, and desktop minimum performance is 93. Minimum accessibility is 98, all Best Practices scores are 100, and SEO for indexable pages is 100. Login and install pages still have an SEO score of 60. Their other three categories meet the threshold. No indexing policy changed for scores. Mobile maximum CLS is 0.1212 (Home), and desktop maximum CLS is 0.1566 (Media library). These correspond to performance 96 and 93, respectively. Original HTML/JSON reports, per-page summaries, and response checks are saved in `.dev-cache/page-focus/lighthouse/`. Build and browser logs are saved in `.dev-cache/page-focus/`. To reproduce the final matrix:

```bash
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/lighthouse.py \
  --theme .dev-cache/lighthouse-20261116/current-theme.json \
  --output .dev-cache/page-focus/lighthouse
git diff --check
```

The build succeeds and keeps the existing upstream MDX `MODULE_LEVEL_DIRECTIVE` warning. No new dependencies, database migrations, or version changes were added. This round is local verification. No push, remote CI run, or release occurred.

## Synchronized background and focus, oversized morph fade (2026-11-16)

Based on [ADR-0036](adr/0036-synchronized-surface-and-focus.md), after-swap prepares only the old background state. The next paint frame starts both background and content focus. Both use the same `startTime`, standard curve, and 200ms duration. When the dynamic islands change layout at 100ms and 180ms, they use only the remaining 100ms and 20ms. They do not restart the full duration. At the end of background and focus, clean up temporary layers and restore the natural background of the body content.

When the bidirectional scale for width or height is greater than 2, switch to a cross-fade. A scale of exactly 2 keeps the morph. During the fade, the old and new backgrounds each keep their original size. Only the opacity of the empty paint layer changes. Body content still focuses in place. Text does not scale or squeeze. Continuous page changes preserve the current paint rectangles and opacity of each layer. This avoids jumping to an endpoint when a cross-fade is interrupted. Reduced motion, cancellation on entering a wait frame, and pagehide all clear temporary state. The first SSR layout and theme preview structure do not change.

The actual run covers the following gates and the site-wide browser regression. Tests use an isolated database and do not change development database content:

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

65 Rust tests and 34 frontend tests pass. Chromium checks native and compatibility routes. It samples real animations segment by segment. It verifies the common start/end, the 2× boundary, large width/height changes, long and short pages in forward and reverse directions, remaining-time continuity, and interrupted fades. With no playback pauses, normal morphs and large-scale fades each reach 14 frames. The maximum frame intervals are 16.7ms and 16.8ms, respectively. The background/focus phase is consistent in every frame. Body coordinates stay constant. These are local sampling results. Curves and timestamps have separate precise assertions. Zen 1.24.2b checks real intermediate frames for 5 groups of public/background page changes. It verifies the common start time and the 200ms end time. Manual checks of intermediate-frame screenshots for large-scale fades show body content is not stretched. The Dock stays sharp.

Actual output excerpt:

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

The previous section contains the full 21-page mobile/desktop matrix from the prior round. This round's changes create paint layers only during page changes. The recheck focuses on the home page, articles, media library, and theme workbench. Using the same current theme, cold cache, and default throttling, the recheck obtains 8 Lighthouse 13.6.0 reports. All four scores meet the 90-point threshold:

| Page | Mobile: Performance / Accessibility / Best Practices / SEO | Desktop: Performance / Accessibility / Best Practices / SEO |
|---|---|---|
| Home page | 96 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Public article | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Media library | 100 / 98 / 100 / 100 | 92 / 98 / 100 / 100 |
| Theme workbench | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

Actual verification output:

```text
PASS 8 份报告，四项评分全部 >=90；原始报告与汇总一致
```

This round's lowest performance score is 92 for the desktop media library. The lowest accessibility score is 98. Best practices and SEO are both 100. The raw HTML/JSON reports and summary are in `.dev-cache/page-sync/lighthouse/`. The remaining check output is in `.dev-cache/page-sync/`. Key audit for reproduction:

```bash
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/lighthouse.py \
  --theme .dev-cache/lighthouse-20261116/current-theme.json \
  --pages home article media themes --output .dev-cache/page-sync/lighthouse
git diff --check
```

The build succeeds. It keeps the existing upstream MDX `MODULE_LEVEL_DIRECTIVE` warning. No new dependencies, database migrations, or version changes. This round is local verification only. No push, remote CI run, or publication occurred.

## Body navigation styles, heading weight, and disclosure panels (2026-11-16)

Mermaid styles ship with the page via `MarkdownBody.astro`. This avoids a situation where local navigation removes styles injected only by a client-side module, and the cached module does not inject them again. Chart width scales proportionally to the available body width. The previous rule to keep at least 85% of the original width made a chart about 440px wide overflow the 348px available width in a 412px phone window. Homepage entry, history back/forward, and direct refresh now retain blurred focus, a stable placeholder, and a body-appropriate chart width.

Markdown H1 and H2 headings correspond to body `h2` and `h3`. Their font weight changes from 400 to 500 (Medium). Regular disclosure panels, the Mermaid source panel, and the table of contents share the expanded height and content fade-in animation. The implementation preserves native `details`, keyboard operation, no-script reading, and reduced motion. During the collapse animation, content cannot receive focus. After the animation ends, the native hidden mechanism handles it. This avoids permanently setting `inert` and affecting browser find.

Gates actually run and isolated-database browser regression:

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

65 Rust tests and 35 frontend tests pass. The new browser regression starts from a fresh homepage session and delays chart engine download. It checks the actual CSS transition from a blurred placeholder to a clear chart, 320/768/1280px chart widths, computed heading font weight, local navigation, and history back/forward. It samples intermediate frames as both disclosure panels and the table of contents expand and collapse. It checks reverse keyboard operation, reduced motion, dynamic edit preview, and no-JS reading. The same navigation regression runs in production SSR and Astro dev separately. The full Chromium/axe regression covers the remaining site interactions.

Actual output excerpt:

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

The build retains the existing upstream MDX `MODULE_LEVEL_DIRECTIVE` warning. This round adds no dependencies, migrations, or version changes. It does not push, run remote CI, or publish.

## Bold headings, slim labels, and background islands (2026-11-16)

Use font weight 700 for the first two heading levels in body text, article titles, and footnote headings. Labels use borderless, rounded, filled pills with a visible height of 32px. The full link still has a 48px click height. Long labels wrap, and labels support keyboard focus.

Body text uses a shallow, rounded background. Footnotes, comments, and comment entries use surface colors at different depths. The footer becomes an independent background island. Remove dividers between these areas. Markdown horizontal rules keep their semantics and display as whitespace. The admin content list, editor, orchestration toolbar, upload items, revisions, and settings page footer also use filled layers. Tables use header and alternating row backgrounds for distinction. Nested quotes use a rounded background color. Identifiable boundaries remain for control focus and forced colors. The mobile Dock bottom inset sits outside the footer. This prevents the footer background from stretching into a large blank area.

Implementation:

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

All 65 Rust tests, 35 frontend tests, and the full-site Chromium/axe regression pass. The existing navigation regression raises the heading font-weight assertion to 700. It continues to verify Mermaid focus/zoom, table of contents and body expand bar animations, history navigation, and no-JS reading.
We also created an article in an isolated database with labels, nested quotes, a table, footnotes, and an approved comment. We checked four layouts: 1280px light, 412px light/dark, and 320px dark. All layouts have no horizontal overflow and no WCAG AA violations. The computed border values for the related islands are all 0.
We manually reviewed the desktop light full-text screenshot and the mobile dark footer screenshot. The screenshots are saved at `.dev-cache/island-surfaces/`. The full-site browser output is saved at `.dev-cache/island-surfaces-browser.log`.

Actual output excerpt:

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

The build retains the existing upstream MDX `MODULE_LEVEL_DIRECTIVE` warning. This round has no dependency, migration, or version changes. We did not push or publish.

## Mermaid explicit drag and compact diagram frame (2026-11-17)

The diagram area does not receive iframe pointer input by default. It does not block page scrolling. The lower-left corner shows a “Drag diagram” handle only when the graphic exceeds the visible height. The handle supports mouse, touch drag, local wheel, arrow keys, Home/End, and Page Up/Page Down. The pointer capture releases when the pointer is released, the drag is canceled, or the window loses focus. Leaving the page cleans up listeners and observers. The graphic still retains an independent sandbox, source fallback, theme redraw, and blurred focus.

The frame height uses the drawing ratio. It removes the previous fixed placeholder of at least 18rem. Long diagrams still limit the visible height. On the 412px phone mockup, the sequence diagram measured a drawing height of about 221px and an outer frame of 253px. It has only 16px of whitespace at the top and bottom. A long diagram of about 2087px displays in a 448px window. The handle is outside the window at the lower-left corner and remains visible while dragging. Screenshots were manually reviewed and saved in `.dev-cache/mermaid-pan/`.

Actual execution:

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

65 Rust tests, 35 frontend tests, and architecture/dependency gates passed. Browser regression testing verified that a standard wheel and Chromium CDP native touch events scroll the page without moving the diagram. It verified that handle dragging moves only the diagram. It also covered keyboard and handle-wheel input, pointer capture cancellation, history reconnection, theme redraw, and an axe audit of the visible handle. The existing reading regression now asserts the actual diagram and height cap. It checks 320/768/1280px for no extra whitespace. It continues to cover preview, error source, and no-JS reading.

When build/development checks ran in parallel, the existing background animation test had one `island resize extended the focus deadline` assertion failure. A full serial rerun of the same code then passed. We did not modify the animation implementation or assertion. The final full output is in `.dev-cache/mermaid-pan-browser.log`.

Actual output excerpt:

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

Touch regression ran in a Chromium mobile emulation environment. It was not tested on a physical phone. The build retains existing upstream MDX warnings. This round added no new dependencies, migrations, or version changes. We did not push or publish.

## Pre-commit site-wide Lighthouse thresholds (2026-11-18)

`AGENTS.md` and `CONTRIBUTING.md` add a site-wide mobile and desktop audit requirement before each commit. Performance, Accessibility, Best Practices, and SEO must each be ≥90. Maintainers confirmed that they kept the existing exception: only the login and setup pages are exempt from the SEO threshold when `noindex` is confirmed set. The original score and reason must still appear separately. The other three categories cannot be exempted. The script also rejects missing or invalid scores and threshold parameters below 90. It compares raw values so a low score cannot be rounded up to a pass.

We rebuilt the Rust binary and Astro production artifacts. We used Lighthouse 13.6.0, Chromium 151, and Node 26.13.1. We enabled the built-in default theme in an isolated test database. We generated complete Markdown, covers, revisions, standalone pages, comments, media, and admin accounts. Mobile kept the default simulated throttling, and desktop used the desktop preset. Each page used a cold SSR process and a cold browser. We accessed the admin pages through a real session. The full run produced 21 pages/states × two devices, for 42 raw HTML/JSON reports and 6 HTTP response checks.

The audit command is equivalent to the following parameters (this round injected the test connection string through a local wrapper script):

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

The full collection process did not yet retain the SEO exemption when it started. It actually exited 1 with four low SEO scores. After maintainers confirmed the exemption, we rechecked the same raw reports one by one with the final script's scoring function, and it exited 0. The recheck also checked the completeness of the page/device matrix, final URLs, tool versions, cold cache, report files, `noindex` evidence, and the six response records. It did not rewrite the raw scores. The actual recheck output was:

```text
PASS 42 份报告按最终规则复核：38 份四项 >=90，4 份登录/安装页 SEO 原始分数 60 单列、其余三项 >=90；6 项 HTTP 响应检查通过；0 份未达标
```

| Page/state (script name) | Mobile: Performance / Accessibility / Best Practices / SEO | Desktop: Performance / Accessibility / Best Practices / SEO |
|---|---|---|
| home | 92 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| article | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| about | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| page | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| tag | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search-results | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| search-empty | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| login (SEO exempt) | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
| setup (SEO exempt) | 100 / 100 / 100 / 60 | 100 / 100 / 100 / 60 |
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

The SEO deductions for the login and setup pages on both devices are only `is-crawlable` (intentional noindex). The lowest other applicable score is mobile home Performance 92. Desktop media Performance is 93, and Accessibility is 98. The two types of real 404 and the 303 for the old settings path passed response verification on both devices. We did not fabricate Lighthouse scores.

Raw reports and collection summaries `summary.json` are kept in `.dev-cache/lighthouse-20261118/`. The recheck summary for the final rule is `summary-current-policy.json`. The recheck program and output are `verify-policy.py` and `policy-check.log`, respectively. The response check is `response-checks.json`. The scoring function's 136 targeted validations passed, and `git diff --check` exited 0. The build succeeded and retained the existing upstream MDX warnings. We continue to use Chrono. The impact of maintenance stopping and the dependency gate is recorded in [Known issues](known-issues.md). This round did not modify dependencies or add announcement exemptions. This was local verification; there were no remote CI or release results.

## Home page stable placeholders and Mermaid engine warm-up (2026-11-18)

The home page continues to use server:defer. The placeholder and final component share the title, icon, and configuration text. Notes and RSS show known content directly. Tags and the page table of contents reserve a one-row 48px action area and vertical margins. Dynamic lists grow naturally when they exceed one row and do not clip content. When JavaScript is disabled, static text, subscription links, and the dynamic table of contents description remain. At 320, 412, and 1280px, real island responses were delayed. Both the default theme and a custom theme with a page table of contents verified that notes/subscription dimensions were unchanged before and after loading, dynamic lists did not fall below the reserved row, there was no horizontal overflow, and request failure and no-script fallback worked.

After a chart enters the 1000px range outside the viewport, Mermaid waits for page load and idle time, creates opaque-origin sandboxes one by one, and runs the chart engine. It sends source and draws only after the chart enters the original 200px range. Downloaded bytes are shared, and execution instances remain isolated per chart. A browser-specific check confirmed that after warm-up, mermaid.render exists and the engine script runs only once, while SVG has not yet been generated. No iframe was created for distant charts, and placeholder dimensions remained unchanged. Theme redraws preserve the original iframe and execution engine, drawing is handled serially, and leaving the page clears queues, instances, and message listeners. Hidden pages pause warm-up. Engine failure or timeout releases the queue.

This round evaluated using a limited SVG filter area to reduce the blur range for long articles, but the experimental browser did not run successfully, so the benefits of continuous interpolation and actual drawing could not be confirmed. A candidate custom property-driven approach also had a risk of per-frame redraws, so it was not included in this version. In-place page/section blur remains. Chromium and Zen regressions confirmed that existing animations, persistent Dock/Tab, cancellation, and reduced motion work correctly.

Under explicit maintainer authorization, the existing section tree/numbering/highlighting and current heading interaction, mobile table of contents overlay layout, Dock press and expand curves, secondary collapse animation, and the pre-commit site-wide Lighthouse gate documentation and check logic were committed together. Chrono is exempt only from RUSTSEC-2026-0543. See deny.toml and known issue KI-0001 for the reason and the review/removal conditions.

The following ran and passed:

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

This round, run-validation.py in an ignored directory injected an independent PostgreSQL test instance connection string (55440) for the browser, development server, and Lighthouse commands, creating and deleting an isolated test database each time. During preparation, sandbox process isolation caused the development database script to misjudge, which affected the process lock and briefly stopped the original instance. The original 55432 instance was restored, PostgreSQL 18.7 was confirmed normal, and later validation used the independent instance. Validation used Rust 1.98.1, Node 26.13.1, pnpm 12.21.0, Lighthouse 13.6.0, Chromium 151, and Zen 1.24.2b. The build still includes the upstream MDX MODULE_LEVEL_DIRECTIVE warning, and the exit status was 0.

The final production build audited 21 page/state combinations × mobile and desktop. Each report used cold SSR and a cold browser, retained the default mobile network/4× CPU emulation and desktop preset, and used a real session in the background. The default theme and fixtures such as full Markdown, cover, five revisions, and media match the report from earlier today. Mobile home compared with the previous single raw report: Performance 92 → 100, CLS 0.1810 → 0.0216; this round LCP is 1060ms and TBT is 0ms. This comparison does not represent real-user statistics or a multi-run average. Mobile performance was at least 97, with a maximum LCP of 1658ms and a maximum TBT of 25ms. Desktop performance was at least 93, with a maximum LCP of 853ms and TBT of 0 in all cases. Desktop media library CLS remains 0.1553, which is an existing separate issue. Meeting category scores does not mean that all Core Web Vitals pass.

Actual summary output:

```text
PASS 42 份报告，评分门槛 90，0 份未达标（含缺失或无效评分）；登录/安装页保留 noindex，SEO 单列
PASS 42 份原始报告：38 份四项 >=90，4 份 noindex 登录/安装页前三项 >=90、原始 SEO 60；6 项 HTTP 响应检查。
```

| Page/state | Mobile: Performance / Accessibility / Best Practices / SEO | Desktop: Performance / Accessibility / Best Practices / SEO |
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

The raw SEO score of 60 for the login/setup pages is only because of intentional noindex; the other three categories are 100. The real 404 and the old settings path 303 were checked separately for status, body, or target; the target page or a forged error page was not used for scoring. Raw HTML/JSON, summary.json, and response-checks.json are in `.dev-cache/performance-20261118/lighthouse/`. The remaining logs and per-report verification output are in the sibling validation directory. Each report was checked for existence, the four raw scores, device, cold cache, default emulation, the noindex exception, and the full page matrix. No version was incremented; main was not advanced; no release tag was created; and no remote push CI was run.

## Body source copying and toast/comment animations (2026-11-18)

Code blocks, display math, and Mermaid diagrams reuse the upper-right `code_xml` source copy button. The button is muted by default. It shows a button background on hover and keyboard focus, and stays visible on touch screens. Inline math does not get a button. Mermaid removes the source collapse area. Without scripts, the source is shown. If diagram rendering fails, copying still works. After preview replaces content, copy and diagram events rebind automatically.

Copy results reuse the existing toast. Success and general notices stay for 2500ms. Warnings and errors stay for 6000ms. Hover or focus pauses automatic dismissal. Toasts and comment boxes enter with Material 3 emphasized-decelerate (350ms) and exit with emphasized-accelerate (200ms). Reduced-motion support remains. See ADR-0038 for the interaction decision.

The following actual execution passed:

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

Browser regression testing uses an isolated database and real login. It also covers the Mermaid sandbox, desktop/mobile diagram dragging, 320/768/1280px widths, dark theme, preview, source copying for failed diagrams, no-script reading, table of contents/body collapse areas, and axe audits. Logs are saved in `.dev-cache/source-copy-20261118/`.

Development server acceptance also accessed the running port 4321 and confirmed:

```text
/posts/hello HTTP 200
/src/styles/source-copy.css HTTP 200
/src/lib/source-copy.ts HTTP 200
MarkdownBody script HTTP 200
```

During this file write, a component first referenced CSS that had not yet been created. The existing Astro/Vite development process cached the failed SSR module load. After the files were complete, triggering a recompile of MarkdownBody.astro restored the article page. The user's development process was not restarted. When adding new modules later, create dependency files first, then update importers to avoid the same type of hot-update window.

The tool versions for this round are Rust 1.98.1, Node 26.13.1, pnpm 12.21.0, Lighthouse 13.6.0, and Chromium 151. The full mobile and desktop audit of the final production build retains a cold cache and default network/CPU emulation. The separate test database covers the admin area through real sessions. Login and setup pages continue to keep noindex. Only the SEO score is exempt under the established rule. The 404 and 303 responses are verified as separate line items.

Actual final full command and output:

```text
python3 scripts/lighthouse.py --profiles mobile desktop --minimum 90 --output .dev-cache/lighthouse-source-copy-final-20261118
PASS 42 份报告，评分门槛 90，0 份未达标（含缺失或无效评分）；登录/安装页保留 noindex，SEO 单列
PASS 42 份原始报告：38 份四项 >=90，4 份 noindex 登录/安装页前三项 >=90、原始 SEO 60；6 项 HTTP 响应检查。
```

| Page/state | Mobile: Performance / Accessibility / Best Practices / SEO | Desktop: Performance / Accessibility / Best Practices / SEO |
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

Login and setup pages have raw SEO scores of 60. They are listed separately only because of intentional noindex. The other applicable items meet the target page by page and device by device. The desktop media library CLS of 0.1553 is a separate existing issue. Passing this score does not mean all Core Web Vitals pass. Complete HTML/JSON, summary.json, and response-checks.json are saved in `.dev-cache/lighthouse-source-copy-final-20261118/`. Each file was checked for the full page matrix, report existence, the actual four scores, cold cache, and default throttling. The version was not incremented. Main was not advanced, and remote push CI was not run.

## Dock lightweight search and comment entry transitions (2026-11-18)

Desktop search expands horizontally from the Dock button into a capsule input field. Mobile search sits above the Dock main bar. Search is a nonmodal form. It does not change body position or scrolling and does not dim or blur reading content. Press Enter or the Search button to run the query. Press Esc or the Collapse button to restore focus to the entry point. Click outside or press Tab to leave and close without stealing focus. Canceling keeps the query. Comments remain modal. The entry icon or frame expands and reverses on collapse. The background uses 40% dark and 8px blur. Form text does not scale.

Motion values follow the CSS table in the official Token Spec: desktop search 300ms/200ms standard; mobile search 250ms standard.decelerate / 150ms standard; comment expand 400ms emphasized.decelerate / collapse 200ms standard. All values read from motion tokens. They support reduced motion, resize and soft keyboard viewport changes, navigation cleanup, and draft protection. The comment visual proxy uses transform. This avoids layout shift from per-frame width, height, or position changes. Closing comments, search, table of contents/body collapse, Dock, and Toast all use Standard `cubic-bezier(.2,0,0,1)`. The Dock collapse phase and action dissolve use short4 = 200ms. See ADR-0039 for the decision.

The actual development article request returned `HTTP 200`. Targeted browsers verified search at 1280/412/320px and comments at 1280/412px. Coverage included first, middle, and last frames of expand/collapse; zero body displacement; modal/nonmodal states; Enter; Esc interruption; click outside; focus restoration; draft retention; resize; the no-JS search link; history traversal; and axe.

The following code gates passed execution:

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

The final full Lighthouse list adds `search-open` and `comment-open`, for a total of 23 pages/states × mobile and desktop. For both expanded states, the test clicks the real entry point on cold load. The standard Accessibility gatherer extension verifies the open state and additionally saves `.state.json` (search nonmodal, comment modal). Other standard audits and category weights remain unchanged. The custom gatherer continues to use Lighthouse default mobile parameters or the full desktop preset. Each report is checked for real device type, cold cache, and default network/CPU throttling. Expanded-state scores are not replaced with regular article page scores.

The actual full browser run and the final targeted regression both passed:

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

The targeted regression also verified the plain fixed-position form when the Popover API is missing and the `/search` link fallback when JavaScript is disabled. After declining the editor leave confirmation, search stays expanded and retains input focus. The comment draft leave confirmation remains in effect. Original test logs and screenshots are in `.dev-cache/dock-search-20261118/`.

Tool versions: Rust 1.98.1, Node 26.13.1, pnpm 12.21.0, Lighthouse 13.6.0, Chromium 151. The expanded-state audit configuration does not modify default category audits and weights. Open-state records are retained with the original reports. The original SEO scores for login/setup pages with intentional noindex are listed separately under the established rule. The remaining applicable scores do not lower the threshold.

The actual final full command and output:

```text
python3 scripts/lighthouse.py --profiles mobile desktop --minimum 90 --output .dev-cache/lighthouse-dock-search-standard-final-20261118
PASS 46 份报告，评分门槛 90，0 份未达标（含缺失或无效评分）；登录/安装页保留 noindex，SEO 单列
PASS 46 份原始报告：42 份四项 >=90，4 份 noindex 登录/安装页前三项 >=90、原始 SEO 60；4 份展开状态证明，6 项 HTTP 响应检查。
```

| Page/state | Mobile: Performance / Accessibility / Best practices / SEO | Desktop: Performance / Accessibility / Best practices / SEO |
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

Login/setup pages have an original SEO score of 60. They are listed separately only because of intentional noindex. All other applicable items meet the target for each page and device. The desktop media library already has CLS 0.1553. Passing category scores does not mean all Core Web Vitals pass. Full HTML/JSON, summary.json, four expanded-state `.state.json`, and response-checks.json are stored in
`.dev-cache/lighthouse-dock-search-standard-final-20261118/`.
No version was incremented. Main was not advanced, and no remote push CI was run.

## Markdown editor split-pane synchronization (2026-11-18)

The writing area and preview share a unified layout. They scroll in sync in both directions by Markdown block. Preview highlighting follows the body cursor. 16 named formatting icons support common Markdown insertion. At widths of 600px or less, they stack vertically. The backend "Articles" navigation continues to handle return-to-list and unsaved-changes confirmation.

```text
ℹ pass 38
ℹ fail 0
advisories ok, bans ok, licenses ok, sources ok
[build] Complete!
PASS 文章编辑分栏无缝排列、双向按块滚动、键入后高亮、字数位置和字体、图标格式操作/撤销、320px 视图切换
PASS 编辑器新建/编辑入口与退出聚焦动画、持久 Dock/Tab、未保存链接/搜索/历史取消、前进后退与减少动态效果
```

Rust 65 tests, format checks, Clippy, architecture gates, the production build, API contracts, and the full Chromium/axe regression pass. The final production build retest passes Markdown and editor interactions. Astro check reports 0 errors and 0 warnings, with one deprecation notice for the native text undo API. Logs and screenshots are at `.dev-cache/editor-sync-20261118/`.

Under the maintainer's updated verification rules, stop the full Lighthouse run. 42 reports were saved, and all applicable scores meet the threshold. These reports are partial results and are at `.dev-cache/lighthouse-editor-sync-20261118/`.

## Photo albums and direct upload of final files (2026-11-27)

This round used Rust 1.98.1, Node 26.13.1, pnpm 12.21.0, PostgreSQL 18.7, Playwright 1.62.1, Chromium 151, and Lighthouse 13.6.0. Object storage and CDN requests used a local protocol simulator. The browser used a separate production build and a temporary test database. We also used Nginx 1.30.5 to verify that HTTPS settings save. We passed restore and release rollback tests with a logical backup of 22 tables.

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

Browser tests at desktop 1280 px and mobile 390 px selected `display-320.webp` and `display-640.webp`, respectively. The high-resolution file request count was 0 in both viewports before the lightbox opened. After the lightbox opened, the page requested only the current photo. The orientation-tagged JPEG produced a 1600 × 2600 portrait. The total across all tiers was 309190 B. The Display P3 gradient and thin-line sample had a total of 326932 B across all tiers. After conversion of the sample's skin-tone block to sRGB, the measured RGB values were 149, 78, and 54. We compared these values with the sRGB readings from the source canvas.

The following targeted Lighthouse results list performance, accessibility, best practices, and SEO in that order.

| Page or state | Mobile | Desktop |
|---|---|---|
| Album page | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Album lightbox open | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Article edit | 96 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Media management | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

The album page cold-start LCP was 1659 ms on mobile and 603 ms on desktop. The raw HTML/JSON, score summary, and lightbox state evidence are saved in `.dev-cache/gallery-lighthouse-final/`. Retest at the repository root with the following parameters.

```bash
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" \
  python3 scripts/lighthouse.py --pages gallery gallery-lightbox-open media post-edit \
  --profiles mobile desktop --minimum 90 --output .dev-cache/gallery-lighthouse-final
```

## Visitor comment invisible verification and checkbox fallback verification (2026-11-29)

Use the fixed FCaptcha commit `a6f4ac33c4eb7f0b149810344d8cafa0455e3dd3`. Run the original rule and the new rule separately on the same record set.
The corpus has 95 entries, and the invisible endpoint collected 47 of them. The test compares the Rust results with the upstream base scores entry by entry and verifies the full corpus fingerprint.
In the table, “fallback verification” means that the server does not yet issue a comment ticket, and the visitor can continue to complete the checkbox.

| Invisible collection scenario | Automated samples | Original rule direct rejections | New rule fallback verification required | New rule direct rejections | Human samples | Human fallback verification / direct rejections |
|---|---:|---:|---:|---:|---:|---:|
| Form | 15 | 0 | 10 | 0 | 20 | 0 / 0 |
| Standalone invisible verification | 6 | 0 | 1 | 0 | 6 | 0 / 0 |
| Total | 21 | 0 | 11 (52.4%) | 0 | 26 | 0 / 0 |

The old rule rejection threshold is 0.5. The highest score in this automated sample set is 0.1456. Five of these entries have the same score as human samples. The old gate checks score port consistency and human false rejections. It allows an automated detection count of zero. The new gate adds assertions for the sample count in each group, the lower bound of the automated fallback verification count, and the human fallback verification count.
A separate checkbox corpus exists. Both the original rule and the new rule directly reject 9/24 automated records and 0/24 human records.
The 47 invisible records do not have a corresponding second-round response for each entry, so the final block rate after fallback verification cannot be calculated from them. This data set is used to define and regression-test the rules. The online false positive rate still requires an independent sample estimate.

The local test also started an independent test database and API for each invisible record. It obtains a new challenge according to the official protocol and checks actual ticket issuance. All 47 HTTP requests completed. Ten automated entries received tickets, 26 human entries received tickets, and the remaining 11 returned fallback verification and received no ticket. A two-instance regression verified that a ticket issued after successful fallback verification can be used to submit a comment in another instance. Browser regression covers script and request timeouts, late responses, keyboard operation, returning to edit, ticket expiration, and one manual submission after fallback verification completes.

Run this from the repository root. `FCAPTCHA_CHECKOUT` points to the local checkout directory for the fixed commit above.

```bash
node scripts/check-comment-scoring.mjs "$FCAPTCHA_CHECKOUT"
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" \
  python3 scripts/smoke-comment-captcha.py "$FCAPTCHA_CHECKOUT"
```

Lighthouse 13.6.0 checks the newly added `comment-step-up-open` state on the production build. The isolated proxy always returns a fallback verification verdict. The page runs the real official invisible client, displays the official checkbox in an unchecked state, and preserves the comment body. Mobile performance is below the 90-point threshold, and blocking time is 786 ms. In the final mobile trace, the longest main-thread task takes about 391 ms. It occurs when the fixed-version client synchronously collects the browser environment.

| Device | Performance | Accessibility | Best practices | SEO | CLS |
|---|---:|---:|---:|---:|---:|
| Mobile | 77 | 100 | 100 | 100 | 0.0010 |
| Desktop | 92 | 100 | 100 | 100 | 0.0002 |

The per-entry results for the live API are in `.dev-cache/comment-invisible-http-20261129-194346/`. The final Lighthouse report, state record, and trace are in `.dev-cache/lighthouse-comment-step-up-shadow-20261129/`.

## Commenter website, comment help, and kaomoji (2026-11-29)

Visitors and GitHub-verified readers can optionally enter a personal website for each item. Regression covered old clients that omit the field, empty values, invalid addresses, addresses with credentials, the honeypot, CSRF, URL counts exactly at the limit and over the limit, approval, and withdrawal of approval. When the new form encounters the old API, it can continue editing and retry. Migration 17 preserves existing rows. The old binary reads and writes normally after migration. [API and rollback regression](../scripts/smoke-comment-policy.py)

The production build passed Chromium and axe checks at 320, 390, and 1280 px in both light and dark themes. Tests opened help from the comment title and from the editor. They checked focus return, selection, and draft. They verified that reading help generated zero CAPTCHA requests. The home page and admin moderation page omit the comment editor. On articles, the selector downloads the 48-item catalog only on first open. Length tests include 4000 Han characters and 4000 supplementary-plane characters. Avatar redirect, GitHub authorization round trip, supplemental-verification return to editing, and rollback retry all use the same draft. GitHub uses a local identity-provider fixture. The soft-keyboard space test uses a reduced viewport. [Interactive regression](../web/scripts/discussion-browser.mjs) · [Help and selector](../web/scripts/comment-tools-browser.mjs)

```text
PASS 真实旧 API 拒绝网站外层（422，新增 0 行），裸请求 202 且网址为空
PASS 17 条迁移 Applied；旧修订裁剪、媒体清单与页面索引迁移、down all → up、回到第八版 → up、fresh，28 张表重建成功
PASS 真实 Nginx HTTPS 设置原生提交、Secure CSRF Cookie、非标准公网端口、恶意 Origin/转发头拦截
PASS 阅读与编辑帮助、焦点/草稿、48 项颜文字分类搜索、键盘选区插入、长度上限、320/390/1280px 明暗主题 axe
advisories ok, bans ok, licenses ok, sources ok
```

The same fixed 95 inputs ran on the source archive for baseline commit `688f890` and on this round's scoring code. The output lists each input's ID, base score, and verdict. The two JSON files are byte-identical. Both have SHA-256 `1359f165571d4bf4985367c47a4f647b55b0f87b44f64ae8f45d487c04ef8a06`. In the no-friction stage, 11/21 automated records required supplemental verification (52.4%). 10/21 automated records were directly allowed. All 26 records labeled human were directly allowed. An independent checkbox group directly rejected 9/24 automated records. 24/24 human records passed. No pairable stage-2 answers exist between the two groups. The final block rate for these 21 automated records cannot be calculated.

The original collection record uses local number `1c6c913` from before the commit titles were cleaned up. Both correspond to the same Git tree `691372e58cf6eb9a8362883e097a09c17b1b8212`.

```bash
SLORAY_CAPTCHA_RESULTS=/tmp/comment-scores.json node scripts/check-comment-scoring.mjs "$FCAPTCHA_CHECKOUT"
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-comment-captcha.py "$FCAPTCHA_CHECKOUT"
```

The same round also ran isolated HTTP verification. For the 95 API calls, scores differ from the offline final version by less than `1e-8` per record. The 95 verdicts for token issuance, supplemental verification, or rejection are the same. HTTP records are in `.dev-cache/comment-performance-20261129/corpus.jsonl`. That round recorded binary digests only at the end. Per-record comparison between versions uses the offline outputs from the two independent source builds above as the source of truth.

Before the six isolated segment timings, we rebuilt FCaptcha 1.53.0 from the official source and esbuild 0.28.2. We confirmed it was byte-identical to the published files in the repository. We then added clock readings to a diagnostic copy. On unthrottled Chromium, synchronous environment collection took 127–136 ms. Asynchronous collection took 137–142 ms, overlapping the 125–222 ms observation window for ten consecutive frames. Form analysis and input analysis each took less than 1 ms. Serialization took about 0.1 ms. Digest took 0.2–0.3 ms. Proof of work took 26–439 ms. Verification HTTP took 12–15 ms. One fast keyboard submission still had to wait 1879 ms to meet the minimum collection time. An old phone report under default mobile emulation showed a longest task of about 391 ms. This value cannot be directly subtracted from the unthrottled segment timings.

Each major slow item in synchronous collection ran once. Both consecutive frames and proof of work produced verification evidence. This measurement found no expensive operation that repeated after its result was available. It also did not verify that splitting the synchronous probe still yields equivalent timing evidence. The production build uses the official client. The file SHA-256 is `0ddd3ce8aaf4a035df589de8abf21f9ebe0d1dad1e12806682106bcde81f546f`. Segment records are in `.dev-cache/comment-performance-20261129/stage-profiles.jsonl`. Fixed-corpus comparison is in `.dev-cache/comment-features-20261129/scoring-{baseline,final}.json`.

### Actual submissions and supplemental verification wait

Chromium 151.0.7922.34 on the same host alternately ran the frozen baseline and the final version. We tested five input methods: keyboard, touch, paste, browser-native autofill, and the existing automated form. For each method, we tested immediate submission and submission after waiting 8 seconds. Each version ran 10 times. The actual API rejected all runs. The database issued no token in any run. Browser automation drove the input methods. The human false-positive rate still uses the 26 records with human labels described above. We measured checkbox latency separately with an isolated fixture that specified only the supplemental-verification verdict. Timing ended when the official control was visible and had keyboard focus. All values below are unthrottled local measurements.

| Timing starts at submit click | Baseline | Final version | Runs per version |
|---|---:|---:|---:|
| Immediate submission to form operable again | 1943 ms | 2088 ms | 5, median |
| Filled for 8 s to form operable again | 425 ms | 415 ms | 5, median |
| Immediate keyboard submission to supplemental-verification box operable | 2284 ms | 2528 ms | 1 |
| Filled for 8 s, submitted after native autofill, to supplemental-verification box operable | 599 ms | 438 ms | 1 |

We also tested two final-version submissions with a personal website filled in. The paste flow and the native-autofill flow both kept the public URL. The hidden honeypot was empty. The actual API still rejected the automation. The two supplemental-verification paths changed timing in different directions. The sample is insufficient to confirm that the final version is faster. See `.dev-cache/comment-performance-20261129/paired.jsonl` and `versions.sha256` for the 26 per-run browser records and the build digests for both versions. You can retest with the [local timing method](development.md#5-local-verification).

In the original mobile 77-point report, total blocking time was 785.6 ms. This deducted 18.9 points from the TBT item, which has a maximum of 30 points. LCP, First Contentful Paint, and Speed Index deducted 3.0, 1.1, and 0.3 points, respectively. CLS was 0.001 and received full points for that item. For the final version, three mobile TBT runs for normal comments were all 0 ms. Three supplemental-verification runs were 423, 470, and 376 ms. CLS was about 0.001 for all three runs. The three scores were higher than the original single 77-point score. They still did not meet the per-run 90-point threshold. Proof-of-work time varies across challenges.

### Lighthouse results for final build

Lighthouse 13.6.0, Chromium 151, cold cache, and default network and CPU emulation. Each cell lists performance, accessibility, best practices, and SEO in that order. Supplemental verification used a local verdict fixture. The check confirmed that the real official checkbox was visible and unchecked and that the comment body was still present. The three mobile supplemental-verification runs are the below-threshold states in this round's logged-out comment flow.

| State | Runs | Mobile | Desktop |
|---|---:|---|---|
| Visitor comment box | 1 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Visitor comment box | 2 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Visitor comment box | 3 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Checkbox supplemental verification | 1 | 87 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Checkbox supplemental verification | 2 | 86 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Checkbox supplemental verification | 3 | 89 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Read comment help | 1 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Open help from visitor editor | 1 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Open kaomoji from site-account editor | 1 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Open kaomoji from visitor editor | 1 | 98 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

The final version has 20 reports in total. Three mobile supplemental-verification reports have performance below 90. All accessibility, best practices, and SEO scores are 100. Raw HTML, JSON, and popup-state proof are in `lighthouse-composer/`, `lighthouse-panels/`, and `lighthouse-guest-faces/` under `.dev-cache/comment-features-20261129/`. To retest with the production build, run the following command.

```bash
export SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)"
python3 scripts/lighthouse.py --profiles mobile desktop --pages comment-open comment-step-up-open \
  --runs 3 --minimum 90 --output .dev-cache/comment-audit/composer
python3 scripts/lighthouse.py --profiles mobile desktop --pages comment-help-open comment-composer-help-open \
  comment-faces-open comment-guest-faces-open --minimum 90 --output .dev-cache/comment-audit/panels
```

## 2026-12-01 Tag network, link names, and search relevance

The isolated test database in local PostgreSQL 18.7 has 4,096 public tags, forming 2,048 pairs of disconnected tags.
The homepage API took 12.46 ms in one measurement. It returned 18 nodes that contained 9 true pairs.
For a selective prefix, `EXPLAIN ANALYZE` ran with the default plan, which used two SP-GiST indexes on names and link names. It took 1.40 ms.
On the same machine, 25 consecutive HTTP searches had a median of 4.18 ms and a P95 of 7.35 ms. [Database use case](../scripts/smoke-tag-discovery.py)

Chromium started from ordinary links on the homepage. It traversed the 6-page directory of 241 tags, checked each link, and found no duplicates or omissions.
With JavaScript disabled, all four widths (320, 390, 768, and 1440 px) could switch the center tag and access the archive.
On the real API, changing a link name, searching with the new name, and entering the archive verified tag hits, co-occurrence sources, and draft isolation.
The dense tag component passed axe WCAG A/AA checks on light desktop and dark mobile. [Layout use case](../web/scripts/tag-network-browser.mjs), [Search and rename use case](../web/scripts/search-tags-browser.mjs).

Lighthouse 13.6.0 ran one mobile cold-cache audit and one desktop cold-cache audit for each of these pages: the homepage, public tag directory, tag search results, and logged-in tag management page.
All 8 reports scored 100 for Performance, Accessibility, Best Practices, and SEO. The raw reports are stored in
`.dev-cache/tag-discovery/lighthouse/`. See `summary.json` for per-page data.

## 2026-12-01 Home page topic grouping and interaction motion

The dense home page fixture contains 3 topics, 18 accessible tags, and one catalog with 241 items. Chromium checked opening and closing, reverse operations, press feedback, and cancellation frame by frame in 1440 px light desktop and 390 px dark touchscreen emulation. After collapsing with Esc, focus returned to the group heading. Two consecutive partial refreshes both retained the expanded groups. The tag area had zero axe WCAG A/AA findings in both environments. [Interaction test case](../web/scripts/tag-topic-motion.mjs)

With JavaScript disabled at the four widths 320, 390, 768, and 1440 px, all topics remained expandable. The touch targets of all 18 archive links were at least 48 px. The page had no horizontal overflow. After paging through 6 pages of the catalog, each of the 241 tag addresses appeared only once. [Home page and catalog test case](../web/scripts/tag-network-browser.mjs)

In a real PostgreSQL test database, 4,096 tags formed 2,048 pairs of independent topics. The home page selected 9 groups with 18 tags total. One local network interface read took 26.65 ms. The selective prefix query hit the two SP-GiST indexes for name and link name. The median time for 25 local HTTP searches was 3.22 ms, and the P95 was 7.72 ms. We also verified with a sample in which all 18 articles had the same generic tag; the three topics still appeared separately. [Database test case](../scripts/smoke-tag-discovery.py)

Opening the sorting explanation on the real search page produced 0 px for both the button's horizontal and vertical displacement in the 1280 px viewport. Switching the system to reduced motion immediately ended the expansion animation. A button being pressed also cleared its ripple. The 320 px no-script visit and the flow for finding an article, co-occurring tags, and archives by the new link name both passed. [Search regression](../web/scripts/search-tags-browser.mjs)

Lighthouse 13.6.0 ran one mobile and one desktop cold-cache audit each for the production build's home page, the home page with two topics expanded at the same time, and the tag search results page. All 6 reports scored 100 for performance, accessibility, best practices, and SEO. The two expanded-state reports also checked the two groups of visible links. The raw results are stored in `.dev-cache/tag-explore/lighthouse-final/`.

## 2026-12-01 Standalone pages, icons, and friend-link requests

We verified legacy Markdown pages, six block types, full-page draft previews, and revision loading in an isolated PostgreSQL and production SSR build. Chromium executed the TypeScript in the sandbox. Anonymous visitors fill out the friend-link form. Administrators select a group and include the request on a 360 px wide review page. Visitors see the new card after they refresh. Changing the group during review returns 409. Pending requests can still be retried. Tests cover axe WCAG A/AA checks for mobile editing and review. [Page browser tests](../web/scripts/page-composer-browser.mjs) · [Friend request and review tests](../scripts/smoke-friend-requests.py)

The 22 migrations passed down, up, and fresh. The in-use `/friends` is preserved, and the new friend-link page uses `/friends-2`. The legacy API can update the body and preserve layout and extension icons. We completed logical backup and restore verification for 31 tables. The release switch and failure rollback scripts all passed.

Lighthouse 13.6.0 ran one targeted cold-cache audit for each state below. The mobile report is in `.dev-cache/page-composer-lighthouse/`. The desktop report is in `.dev-cache/page-composer-desktop/`.

| Device | Page state | Performance | Accessibility | Best Practices | SEO |
|---|---|---:|---:|---:|---:|
| Mobile | Friend links | 98 | 100 | 100 | 100 |
| Mobile | Expanded visitor request form | 98 | 100 | 100 | 100 |
| Mobile | Signed-in administrator reviewing pending requests | 100 | 100 | 100 | 100 |
| Desktop | Friend links | 100 | 100 | 100 | 100 |
| Desktop | Expanded page revision history | 100 | 100 | 100 | 100 |

## 2026-12-01 Footer links and site administrator account

Chromium verified add, sort, delete, preview, and enable operations in the theme workbench. At 1280px, the two public links are on one line. At 320px, they wrap automatically. The click target is 48px high. The account page passed axe checks on desktop in light mode and on mobile in dark mode. The browser used JavaScript and the native form to save the avatar, change the password, and sign in again.

The account test records for isolated PostgreSQL follow.

```text
PASS 单站长登录、历史管理员及作者会话失效、保留原记录、拒绝增设账号
PASS 头像输入与 CSRF、站长评论实时切源、首字跳过下载、恢复自动来源重新排队
PASS 当前密码校验、并发改密只有一个成功、并发旧密码登录与原有会话失效、新密码可登录
```

The test retrieved WebP for both the public GitHub and QQ accounts. Cravatar passed verification for the missing-image case: it shows an error and keeps the original avatar. We did not run live-network verification for a Cravatar email address with an image. The 24 migrations passed rebuild, rollback, and re-upgrade. A table-by-table comparison covered 32 tables after the logical backup restore. The release switch and rollback scripts output `结果：全部通过`.

Targeted Lighthouse 13.6.0 audit results follow. Both devices for the account page used the site administrator session. The login page after a password change has the established noindex. The original SEO score is listed separately. The reports are at `.dev-cache/account-footer-final/` and `.dev-cache/account-footer-audit/`.

| Device | Page status | Performance | Accessibility | Best practices | SEO |
|---|---|---:|---:|---:|---:|
| Desktop | Account settings | 100 | 100 | 100 | 100 |
| Mobile | Account settings | 100 | 100 | 100 | 100 |
| Mobile | GitHub avatar input | 97 | 100 | 100 | 100 |
| Mobile | Cravatar avatar input | 100 | 100 | 100 | 100 |
| Mobile | QQ avatar input | 100 | 100 | 100 | 100 |
| Mobile | Add footer link | 100 | 100 | 96 | 100 |
| Desktop | Login page after password change | 100 | 100 | 100 | 60 (exempt) |
| Mobile | Login page after password change | 99 | 100 | 100 | 60 (exempt) |

## v0.2.0 Markdown public snapshot and production SSR (2026-12-01)

The test ran `scripts/smoke-render.py` with a separate PostgreSQL database and Astro standalone. The old and new read paths produced identical article and page HTML. The test replaced the Markdown parsing entry points for body and comments with functions that throw errors. Cold reads, concurrent access, repeat access, and 304 responses all succeeded. The test also used `pnpm --dir web run test:render` to verify that concurrent requests for the same missed key share one load, two-access admission, byte-based eviction, media deletion, and chunk reuse.

`scripts/smoke-render-worker.py` verified, against a real database, candidate backfill and switchover, retry after failure, late-arriving old jobs, lease takeover after worker abort, and rollback after waiting for the public source to catch up. The migration and backup smoke tests verified, respectively, that 25 migrations can be replayed and that 39 tables are consistent table by table after logical recovery. You can use `scripts/measure-render.py --output /tmp/render.json` on a target machine with permission to create a test database to compare the two read paths of the production build.

### Dual-core target machine capacity comparison

On 2026-12-01, the test ran release-build Rust, production Astro standalone, Node 26.13.1, isolated PostgreSQL 18.7, two APIs, and one dedicated rendering worker on a Debian host with 2 vCPU and 1,973 MiB RAM. The test used a 6,040-byte article, 8-way concurrency, and 3 rounds. Each mode had 144 requests per scenario. All 1,152 loopback HTTP requests returned 200. Each round switched the read path and restarted SSR. In the long-tail scenario, each key was accessed only once. Throughput in the table below uses total successful requests divided by total time. P95 uses the nearest-rank method over all successful requests in the three rounds of the same scenario.

| Scenario | Render on request, req/s | Read finished output, req/s | Render on request P95 | Read finished output P95 |
|---|---:|---:|---:|---:|
| Popular article | 31.8 | 83.9 | 321.0 ms | 138.0 ms |
| First read of a long-tail article | 38.7 | 73.6 | 254.6 ms | 145.2 ms |
| Mixed home page, articles, pages, and two APIs | 89.9 | 204.4 | 211.3 ms | 87.3 ms |
| Popular article read during background generation of three large drafts of about 72 KB | 33.2 | 78.7 | 309.3 ms | 130.8 ms |

Request latency for mixed traffic varies widely. The combined sample P50 fell from 75.9 ms to 32.2 ms. If you calculate P50 for each round first and then take the median of the three rounds, it rose from 15.5 ms to 24.5 ms. A short test with a small sample is insufficient to infer typical request latency for this scenario. Connection pool checkout P95 for mixed rounds in finished-output mode was 2.11–3.00 ms for API 1 and 1.24–3.75 ms for API 2, respectively. The sampled peak for the SSR process was 154.1 MiB. The dedicated worker plus Node child process was 165.8 MiB. The hot cache budget is 128 MiB. Both groups kept the worker to compare write contention. The preceding data does not include OpenResty, TLS, or public network latency.

The local machine also had 1,152 successful requests. Popular article throughput increased from 66.5 to 164.6 requests/s, and P95 dropped from 157.6 to 57.4 ms. You can rerun the test on the target machine with the same script. The SHA-256 of the SV1 data file is `1134449889c337acc4948228fbcb671e5a09ec0008a95ab58663a02622486635`.

## v0.2.1 Chinese and English README, security policy, and GitHub security features (2026-12-03)

This change affects only documentation, community files, and GitHub Actions configuration. Local execution:

```bash
actionlint .github/workflows/*.yml
git diff --check
# 另用内联 Python 检查新增 YAML 解析、相对链接和标题锚点
```

`actionlint 1.7.12` returned exit code 0, and all 6 workflows in the repository passed checks. The 3 new workflows, `dependabot.yml`, and the 3 issue templates all parse. All relative links and heading anchors exist in README, SECURITY, CONTRIBUTING, AGENTS, and the deployment and development docs. `git diff --check` produced no output.

We checked the repository settings through the GitHub API with administrator permissions. All the following values come from API return values:

```text
secret_scanning=enabled secret_scanning_push_protection=enabled
dependabot_alerts=enabled dependabot_security_updates=enabled
private_vulnerability_reporting=enabled code_scanning_default_setup=not-configured
allow_merge_commit=false allow_squash_merge=false allow_rebase_merge=true
delete_branch_on_merge=true
rulesets=linear-history(dev,main) / main-publishing-authority(main, 8 required checks)
          / immutable-release-tags(v*)
```

`secret_scanning_validity_checks` and `secret_scanning_non_provider_patterns` are additional capabilities of GitHub Secret Protection. They are unavailable under the current repository plan and remain disabled.

Remote execution results after the push:

| Workflow | Commit | Result | Run |
|---|---|---|---|
| CI | `949c246` | All eight checks: success; release job: skipped | [46938526600](https://github.com/HelixCopex/sloray-blog/actions/runs/46938526600) |
| CodeQL | `949c246` | Rust / JavaScript-TypeScript / Actions: all three success | [46938526472](https://github.com/HelixCopex/sloray-blog/actions/runs/46938526472) |

Dependency Review runs only on pull requests. This direct push to `dev` did not trigger it. OpenSSF Scorecard runs on push to `main` and on the weekly schedule. We did not run a full Lighthouse audit or full local tests for the documentation and configuration changes.

## v0.2.1 release and path-based CI (2026-12-03)

After dev CI and CodeQL for `4004f6a` succeeded, maintainers approved v0.2.1. `main` fast-forwarded to that SHA, created annotated tag `v0.2.1`, and pushed atomically. Remote results:

| Workflow | Commit | Result | Run |
|---|---|---|---|
| CI (main) | `4004f6a` | success (eight checks + packaging + signing) | [46947580871](https://github.com/HelixCopex/sloray-blog/actions/runs/46947580871) |
| Deploy SV1 | `4004f6a` | success | [46950403123](https://github.com/HelixCopex/sloray-blog/actions/runs/46950403123) |
| CodeQL (main) | `4004f6a` | success | [46947580684](https://github.com/HelixCopex/sloray-blog/actions/runs/46947580684) |
| OpenSSF Scorecard (main) | `4004f6a` | success | [46947580526](https://github.com/HelixCopex/sloray-blog/actions/runs/46947580526) |

Production checks: `https://blog.sloray.com/` and `/readyz` returned HTTP 200. `/healthz` returned
`{"status":"ok","version":"0.2.1"}`.

Maintainers then pushed the path-based CI optimization commit `b08abfa` and the ADR commit `481f963`. `481f963` included `scripts/check-docs.py` changes. The classification was conservative; it actually ran the full matrix and passed: [CI 46949216220](https://github.com/HelixCopex/sloray-blog/actions/runs/46949216220). The same commit's [Docs 46949216484](https://github.com/HelixCopex/sloray-blog/actions/runs/46949216484) and [CodeQL 46949216122](https://github.com/HelixCopex/sloray-blog/actions/runs/46949216122) also succeeded.

Local execution:

```bash
actionlint .github/workflows/*.yml
python3 scripts/check-docs.py
(cd deploy/cd && python3 test_cd.py)
python3 -m py_compile scripts/classify-changes.py scripts/check-docs.py \
  deploy/cd/release_gate.py deploy/cd/send_release.py deploy/cd/test_cd.py
git diff --check
```

`actionlint 1.7.12` passed all 7 workflows. `check-docs.py` checked relative links, image paths, and anchors in 90 Markdown files. The 4 CD gate tests passed. YAML parsing and `git diff --check` passed.
After the release, the main CI gate replaced the "required checks" rule for `main`. The ruleset retains only update / creation restrictions. Administrator bypass is only for recovery.
### Measured job selection by change scope

For the documentation-only commit `16bc90a`, CI ran only "change scope" and "linear history". The other eight heavy jobs were all skipped: [CI 46952893092](https://github.com/HelixCopex/sloray-blog/actions/runs/46952893092). The Docs workflow [Docs 46952892576](https://github.com/HelixCopex/sloray-blog/actions/runs/46952892576) succeeded. When this commit was pushed, CodeQL did not yet have path ignores. A subsequent push canceled the additional analysis through concurrency.

The CodeQL path-ignore commit `1a4d135` changed only workflows: CI ran four jobs—"change scope", "linear history", "deploy scripts", and "physical backup"—and passed ([46953193177](https://github.com/HelixCopex/sloray-blog/actions/runs/46953193177)). CodeQL's own analysis [46953193223](https://github.com/HelixCopex/sloray-blog/actions/runs/46953193223) succeeded. No documentation changed, so the Docs workflow did not trigger. After this, the Docs workflow checks documentation-only commits, and CodeQL no longer starts analysis for Markdown and `docs/` changes.

## Site fonts, tag reclamation, bucket cleanup, and 404 redesign (2026-12-03)

This update changes the code font to JetBrains Mono, which ships with the build. Deleting an article now reclaims unused tags in the same transaction. The media management page now cleans up orphan objects in the public bucket. The public 404 view now uses a dark, centered layout. The README now contains Chinese only.

Commands run:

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

Result: fmt and clippy exited with code 0. All 38 Rust tests in the changed scope passed. All architecture gates passed: single-file line count, advisories / bans / licenses / sources, dependency direction, and version checks. Astro check reported 0 errors, 0 warnings, and 5 existing hints. The frontend's 47 tests and 3 rendered-output tests passed. OpenAPI consistency, 7 API contract tests, the type-generation drift check, and link/anchor checks for 91 Markdown files passed.

Actual output on the real database and local S3 protocol emulator:

```text
PASS 独立 404 视图保持错误状态，站点 HTML 不引用外部字体服务
PASS 撤回后旧 ETag 不会返回 304；软删除后后台和公开接口不可见，无文章使用的标签同步回收
PASS 删除文章后仅回收没有其他未删除文章使用的标签，共享标签保留
PASS 清理公开桶只删除超期且无记录引用的对象，保留在用成品、宽限期内上传和私有原图
PASS 媒体管理页预览并确认清理存储桶
PASS 浏览器只传 WebP，DISPLAY-P3 样块转 sRGB 149,78,54，EXIF 竖幅 1600×2600，样片合计 309190 / 326932 B
PASS 1280px 相册为 3 列瀑布流，选中 display-320.webp，灯箱按需载入，拍摄信息与 axe
```

A separate check verified the 404 page with a production build in Chromium at 1094×733: HTTP 404, a single `h1`, no external font resources, and no horizontal overflow. `/missing-page` and `/missing/path` cover the dynamic page and the static 404 route, respectively. This update did not run a full Lighthouse audit. `404` is not a Lighthouse category-scored page. By project convention, verify it separately using the response status and rendering result.

The full browser regression suite (themes, admin, media, accounts, and axe) also passed afterward. The first `dev` CI run encountered a Toast that was fading out during the axe audit on the theme page: the element already had an exit animation and, by design, no longer met contrast. The regression script now removes exiting Toasts before the audit and pauses timers for Toasts that are still displayed, so it does not treat a transition frame as a stable page. After the fix, the full browser suite passed on a rerun.

## v0.2.2 home page default widget optimization, countdown calendar, guestbook, and friend-link application animation (2026-12-03)

This release removes the `pages` and `subscribe` widgets from the home page and the theme contract. This release adds a countdown calendar with a configurable schedule (`countdown`; if left empty, it defaults to counting down to the next Gregorian New Year in the Shanghai time zone). This release also adds a Postgres-based guestbook component (`messages`) that reuses the site-wide comment moderation policy, human verification, and the `/admin/messages` moderation queue. This release optimizes the default home page component layout. This release also reworks the expand/collapse animation of the friend-link page application area using Material Design You motion, shape, and state layer tokens.

Actual local execution:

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

Results: fmt and clippy (including `--locked`) passed. `sloray-content` 17 unit tests passed. The 500-line-per-file limit, internal crate version consistency, and offline `cargo deny` (advisories / bans / licenses / sources) all passed. 90 Markdown documentation links and anchors passed. OpenAPI validation and backward compatibility checks for `main` passed. `astro check` 0 errors / 0 warnings, and `web` 50 frontend unit tests and the build passed. Real database migration (26 migrations, 40 tables, down all → up, fresh), theme contract (including `pages`/`subscribe` rejection), home page animations and tag network (including 320–1440px no-script and axe A/AA zero findings), guestbook end-to-end moderation flow, and friend-link page application area MD3 animation (350ms expand / 200ms collapse / interrupt reversal / reduced motion and light/dark axe A/AA zero findings) all passed. We did not run a full Lighthouse audit locally this time. After we push to `dev`, remote CI will continue verification.

## Native web and single-bucket closeout (2026-12-06)

Production verification is read-only. SV1 origin access logs recorded 1,243 entries from 00:50–10:29 Beijing time, with no 5xx. The home page and readiness probe returned 200 for both Axum instances. Nothing listens on old port 4321. SV1 runs Debian 13 amd64. OpenResty provides HTTPS. The service uses Node 26.13.1 pinned by the environment file, not `/usr/bin/node`. We spot-checked one hashed asset from each of the current and previous generations. The response bytes match the corresponding release packages. Production has two public standalone pages and currently has no public articles. Therefore, article and editor regression tests use isolated data. We downloaded 25 in-use WebP files into memory and compared each file. The byte counts and SHA-256 hashes match the database manifest. This verification does not prove that production backups have undergone a restore drill. [v1.0.0 main CI](https://github.com/HelixCopex/sloray-blog/actions/runs/47538041078) · [v1.0.0 production CD](https://github.com/HelixCopex/sloray-blog/actions/runs/47539171576)

Local candidate verification uses isolated PostgreSQL 18.7 and Nginx 1.30.8. The format, execution, and round-trip switching of the old production package and the candidate isolated signed package produced the following output:

```text
PASS 已验证 v1.0.0 正式回滚包的 SHA-256 和构建来源
PASS Chromium loads signed-package static assets and uses Axum live preview through HTTPS
PASS archive starts both Axum instances and private Markdown and embed workers without Astro HTTP
PASS v1.0.0 → rehearsal-candidate-fixture → v1.0.0, two real Axum instances and TLS proxy without Astro HTTP
PASS fresh Axum setup automatically publishes Markdown, without undoing operator disable
PASS 数据库与公开成品隔离恢复：原键/MIME，v1 独立摘要、v2 清单摘要，管理员与匿名读取
```

An OpenAPI comparison against `v1.0.0` checked the two POSTs and two settings fields approved for retirement. Other compatibility checks continue to pass. The real Nginx regression covered static assets from both generations, OAuth callback logs, forwarded headers, no-write replay, and dual-instance failover. ShellCheck 0.11.0, actionlint, and dependency gates all pass. Audit fixtures checked an actual 404, the 303 on the old settings path, and a draft preview. No Lighthouse score was generated. We did not deploy the candidate to SV1 or run the candidate's remote production release CI.

## v1.1.2 OAuth return address and spam content deletion (2026-12-06)

On production instance `sv1`, the `sloray@8080` logs reproduced the homepage authorization failure:

```text
{"level":"DEBUG","fields":{"message":"request rejected","error":"无法开始邮箱验证","code":"bad_request"},"target":"sloray_web::error","span":{"method":"GET","path":"/api/v1/comment-auth/github"}}
```

In the access logs for the same period, `GET /api/v1/comment-auth/github?return_to=%2F` returned 400, and `return_to=/posts/...` returned 303. The cause was that the authorization starting point accepted only the `/posts/` prefix. After the fix, homepage messages, article comments, and standalone pages can start authorization. Other sources, `/api`, `/admin`, the login installation path, and addresses with fragments remain rejected.

This round ran the following:

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
CARGO_HOME=$PWD/.dev-cache/cargo cargo deny --workspace --all-features --locked check advisories bans licenses sources
./scripts/check-architecture.sh
cargo run --locked --bin sloray -- openapi
cd web && pnpm run api:check && pnpm run check && pnpm run build && pnpm run test
```

fmt produced no diff. clippy exited 0. The `cargo deny` output was `advisories ok, bans ok, licenses ok, sources ok`. The single-file line count, dependency direction, and internal crate version checks passed. `astro check` had 0 errors / 0 warnings. The 48 frontend unit tests passed. The build produced 39 pages. `scripts/check-api.py --base-ref origin/dev` passed.

The real database and HTTP regression used isolated PostgreSQL 18.7 and local `web/dist`:

```text
PASS native admin pages, guestbook and comment queues preserve visibility, preview, role checks and CSRF
PASS OAuth 回调地址与授权 URL 一致、双实例热加载、密钥保留/轮换/移除、表单错误不回显
PASS 站长直接发布、历史角色快照、账号昵称和邮箱、头像任务及失效会话
PASS 评论先审后发、访客单次核销、同邮箱绿勾隔离、引用撤审、CSRF 和共享限流
```

`smoke-native-admin-queues.py` added the following this round: The spam pagination showed `data-delete`. The pending-review and approved pagination pages did not show it. Deleting without CSRF returned 403. Deleting when not marked as spam returned 409. After a successful deletion, the record disappeared. Deleting again returned 404. `smoke-settings.py` added: `return_to=/`, `/posts/test`, and `/about` all returned 303. `/admin/comments`, `/api/v1/admin/messages`, cross-site and protocol-relative addresses returned 400. The authorization callback went only to the saved same-origin page.

We did not run a full Lighthouse audit this round. We did not deploy the candidate to SV1.

## v1.1.2 Mermaid engine prefetch, validation button, and footer social icons (2026-12-06)

On production instance `sv1`, `/posts/test` reproduced “chart rendering is excessively slow.” Playwright resource timing sampling showed that the problem was not rendering but fetching bytes:

```text
mermaid-engine.<hash>.js   start 589ms   dur 126ms
mermaid.tiny.<hash>.js     start 1887ms  dur 5665ms   transfer 760394   decoded 3067636
```

The engine started downloading only when a chart entered the 1000px prefetch range. The compressed size was still about 730 kB. With simulated 3G (750 kbps, 150 ms latency) and a 4x CPU slowdown, the time from scrolling to the first chart to `data-state=ready` was 9719 ms. A desktop environment without CPU slowdown also waited 2.9–5.7 seconds for transfer. After the fix, the engine starts fetching bytes during page load (`start` moved from 3046 ms to 193 ms). The same scenario dropped to 1110 ms. Slow 4G dropped from 4843 ms to 809 ms. Largest Contentful Paint (LCP) for the first screen was 800 ms with prefetch on and 724 ms with prefetch off. The difference was within measurement noise.

This round ran the following checks:

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
CARGO_HOME=$PWD/.dev-cache/cargo ./scripts/check-architecture.sh
cargo run --locked --bin sloray -- openapi
cd web && pnpm run api:generate && pnpm run check && pnpm run build
```

fmt reported no diffs. clippy exited 0. All workspace unit tests passed (`sloray-web`: 129; `sloray-content`: 19). `cargo deny` output `advisories ok, bans ok, licenses ok, sources ok`. The line count and dependency direction checks passed. `astro check` reported 0 errors / 0 warnings. The build produced 39 pages.

Real database and browser regression:

```text
PASS 首页局部导航/历史往返/刷新后的 Mermaid 模糊聚焦、旧图占位稳定、320/768/1280px 自适应图宽与前两级标题字重
PASS Mermaid 桌面滚轮/手机真实触摸穿透页面、左下角鼠标/触摸拖拽、滚轮/方向键平移、取消捕获、历史重连、主题重绘与 axe
PASS 主题页脚支持多个顺序链接，旧主题包更新保留链接，清空草稿与线上快照独立
PASS 主题包校验、鉴权/CSRF、并发启用冲突、发布快照、SSR 布局、样式注入隔离、片段鉴权、恢复与删除
PASS 主题群岛加载、CSS/布局预览、导入导出、启用快照、恢复删除、外观持久化及 360/768/1440px axe/布局审计
PASS 27 条迁移 Applied；旧修订裁剪、媒体清单与页面索引迁移、down all → up、回到第八版 → up、fresh，40 张表重建成功
```

New coverage this round: `smoke-themes.py` asserts that social icons render before footer text and links. It also asserts that icon order matches `rel="noopener noreferrer me"` and that an unknown platform, a duplicate platform, `javascript:`, a protocol-relative address, and extra fields are rejected. `theme_validate` adds two unit tests. These tests confirm one by one that 14 platforms are available and reject unknown, duplicate, and unsafe addresses. `public_footer` adds three rendering tests. The migration count for `smoke-migrations.py` is updated to 27. Browser testing confirmed that the theme editor disables used platforms, the preview shows icons in real time, and `.footer-social` has the correct redirect address and icon reference.

This change also fixed one audit false positive in `web/scripts/browser-test.mjs`. The exit clone `.toc-current-ghost` for the table of contents counter is a transient element of `aria-hidden`. It exists only during an animation of about 200 ms. When axe samples a low-contrast frame during the fade-out, it reports a false positive. The handling now matches the existing Toast approach: wait for the animation to end, remove the clone, and then sample. The failure was reproducible before this change and is unrelated to this feature.

This round did not run a full Lighthouse audit or deploy the candidate to SV1.

## v1.1.2 Lighthouse retest and mobile first screen (2026-12-06)

As required, I reran full-site Lighthouse on the final production build (13.6.0, isolated database, real login, cold cache, default throttling). I also ran an A/B comparison of the two changes from the previous round.

The first round of results exposed a regression introduced in the previous round: placing the engine prefetch during page load caused the 3 MB Mermaid engine to compete for first-screen bandwidth. On article page `total-byte-weight`, the engine accounted for all 2996 KiB. Mobile performance dropped from 85 to 84. The fix moves the prefetch to run after `load`, within `requestIdleCallback`. The prefetch no longer competes with the cover image and blocking styles for bandwidth. The fix also splits the 14 brand icons out of the per-page inline sprite and inlines only the symbols that the page actually uses (0 on pages with no social links; 2 instead of 14 on pages with two links, saving 10.8 KiB).

Comparison on the same machine, at the same time, with the same fixture (mobile, article page):

| Build | performance | LCP | Blocking CSS |
|---|---|---|---|
| v1.1.1 baseline (separate worktree, `9473746`) | 85 | 4056ms | 117 KiB / 4 requests |
| Current (includes this round's changes) | 87 | 3832ms | 118 KiB / 4 requests |

Final results from the 8 reports:

| Page | Mobile: performance / accessibility / best practices / SEO | Desktop: performance / accessibility / best practices / SEO |
|---|---|---|
| Home | 91 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Public article | **87 / 100 / 100 / 100** | 99 / 100 / 100 / 100 |
| Media library | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |
| Theme workbench | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 |

The mobile article page scored 87 and did not meet the 90 threshold. This score was not introduced in this round: the v1.1.1 baseline in the same environment also scored only 85. The 99 recorded in `docs/verification.md` came from another environment on 2026-11-16. The root cause is 118 KiB of render-blocking CSS: Lighthouse uses `throttlingMethod: simulate` to recalculate each request at 1.6 Mbps. Four style requests with `VeryHigh` priority are serially amplified to about 2.4 seconds, while measured LCP is only 221ms. Reclaimable unused CSS is only 13.9 KiB, which is not enough to close the gap. The effective fix is to split first-screen styles by page. That change is architectural, is tracked separately, and is not part of v1.1.2.

This round ran:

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

fmt reported no differences, clippy exited 0, and all workspace tests passed (`sloray-web` 129, `sloray-content` 19). All `cargo deny` passed. The `openapi` matched the committed files. The `astro check` reported 0 errors / 0 warnings. All 90 browser regression items passed, and the theme and social-link smoke tests passed.

I also confirmed that server-side prerendering of Mermaid is not feasible in the current deployment model: the production release package includes only Node and pnpm (`deploy/cd/package-release.sh`), and Mermaid's Dagre layout depends on real SVG text metrics. Running directly in jsdom reports `getBBox is not a function`. After adding `getBBox`/`getComputedTextLength` polyfills, it can produce a diagram, but pure Node has no font metrics. The calculated `viewBox` width reaches clearly incorrect values such as 37803. Adopting this approach requires first adding a browser engine to the server. That is a deployment topology change and requires a separate ADR.

The original reports are stored in `.dev-cache/lh-cmp/`, `.dev-cache/lh-idle/`, and the baseline worktree's `/tmp/lh-base2/`.

## v1.1.3 version increment (2026-12-06)

The repository's “Sloray immutable release tags” rule locks the annotated tag for `v1.1.2` after the push (it prohibits updates and deletions). The tag cannot point to the fixed commit `210f02c`. In `deploy/cd/release_gate.py`, `verify_ref` requires the tag to point to the release commit for `main`. Therefore, the full CI for `main` fails in the “Verify and sign release package” job and outputs `版本标签未指向发布提交`. `Deploy SV1` is skipped. Section 1.5 of [AGENTS.md](../AGENTS.md) states that you must not disable or reduce this protection for a release. Therefore, this version publishes the fix under a new version number instead of rewriting the pushed tag.

Version change scope: for `Cargo.toml`, the workspace version and nine internal path dependencies; for `Cargo.lock`, the workspace package version; and for `docs/api/openapi.json`, `info.version`. `web/src/lib/schema.ts` has no diff after regeneration. The interface contract is identical to v1.1.2. No migrations are added.

Actual execution:

```bash
cargo build --locked --bin sloray
cargo run --locked --bin sloray -- openapi
cd web && pnpm run api:generate && pnpm run check && pnpm run build
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
CARGO_HOME=$PWD/.dev-cache/cargo ./scripts/check-architecture.sh
```

`openapi.json` has changes only in `info.version`; `api:check` passes; `astro check` has 0 errors / 0 warnings.

## v1.1.4 Content epoch cache, Rust comment rendering, and CD audit (2026-12-07)

The version change scope matches v1.1.3: the workspace version and nine internal path dependencies in `Cargo.toml`, the workspace package version in `Cargo.lock`, and `info.version` in `docs/api/openapi.json`. The regenerated `openapi.json` is byte-for-byte identical to the committed content. The interface contract matches v1.1.3.

The release adds one expand-only migration, `m20261207_000028_content_epoch`. It creates the `content_epoch` table, the `sloray_content_epoch_bump()` function, and statement-level triggers for 20 tables; `down` removes them in reverse. The migration passes up/down/up and a fresh rebuild on Postgres 18 (41 tables).

Performance and accessibility measurements (release binary, separate database, same fixture):

| Scenario | Before | After |
|---|---|---|
| Home page concurrency 1 cold start | 819 rps / p50 1.088 ms / 6 SQL | 3,985 rps / p50 0.198 ms |
| Home page concurrency 4 cold start | — | 10,727 rps |
| Home page concurrency 4 hit revalidation | — | 12,606 rps / 0 bytes |
| Article page | — | 9,528 rps / p50 0.094 ms |

Lighthouse mobile (same fixture, before → after): article 84→90, gallery 85→89, image lightbox 85→92, comment stepper 84→86, and home page 91→94. The desktop run scored full marks on four items. A/B validation: after changing `inlineStylesheets` back to `'never'`, the article page dropped from 93 to 85.

CI exposed four real defects in this release. All four are fixed and have regression tests:

1. `smoke-dev-start.py` and `smoke-migrations.py` each hard-coded the public table count, and the new migration made the former fail. We changed them to share `smoke_support.schema_table_count()`.
2. After inline styles, the build tooling dropped `@layer material, layout, components;`, we changed layer order to use first appearance, `a { color: var(--accent) }` in `material.css` overrode the label color scheme, and axe reported `color-contrast` 4.45 < 4.5. Layer order now comes from the document's own `<style>` declaration.
3. The degraded render was cached by epoch, so transient database errors persisted until the next content write. The renderer now reports result completeness. Incomplete results `no-store` and retry.
4. The site-wide wallpaper rule moved with `home.css` into the home page shell and then disappeared from the other pages. The `#page-surface` background on the article page became transparent. We moved the rule back to `global.css`.

The CD audit (`deploy/cd/`) fixed four more items: seal mode now verifies CI jobs itself instead of relying on `needs:`; `test_cd.py` covers every required check and stale artifact; we raised the limits for `deploy.yml` and `cd-rehearsal.yml` to 45 minutes to cover the client-side wait limit of about 31.6 minutes; and `send_release.py` no longer treats unparseable responses and unrecognized SSH transport errors as `unreachable` retries.

Actual execution:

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

The full browser regression passed 90 items. `tag-network-browser.mjs` passed 8 items (including zero axe A/AA findings). `smoke-browser.py`, `smoke-native-*`, `smoke-migrations.py`, and `smoke-dev-start.py` all passed.

## Native renderer, cached HTML, and guestbook avatars (2026-12-07)

This pass replaced the runtime Node renderers with in-process Rust, expanded anonymous HTML caching, repaired guestbook avatars, and made the signed release node-free. No production deployment, remote CI run, or version bump was performed. All measurements below come from the local checkout, a disposable PostgreSQL database, and read-only probes against the production loopback.

### Commands and gates

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
CARGO_HOME=$PWD/.dev-cache/cargo ./scripts/check-architecture.sh
python3 scripts/check-docs.py
python3 scripts/test-render-parity.py
python3 scripts/smoke-render.py
python3 scripts/smoke-native-home.py
python3 scripts/smoke-native-preview.py
python3 scripts/smoke-native-page.py
bash deploy/scripts/test-finalize-release.sh
bash deploy/scripts/test-activate-release.sh
bash deploy/scripts/test-rollout.sh
bash deploy/scripts/test-backup.sh
python3 -m unittest discover -s deploy/cd -p 'test_*.py'
```

Actual results:

- `cargo fmt` and Clippy passed with warnings denied.
- Workspace tests: **289 passed, 0 failed** across 21 result groups, including 160 web library tests, 59 content tests plus 7 artifact integration tests, and 12 setup tests.
- Architecture gate: every `*.rs` and `*.sh` file is at most 500 lines; `cargo deny` reported `advisories ok, bans ok, licenses ok, sources ok`; crate direction, workspace versions, and the unsafe ban passed.
- Documentation gate: `PASS` for relative links, image paths, and heading anchors across 114 Markdown files.
- Frontend: `astro check` reported 0 errors and 0 warnings (6 hints); the build produced 39 pages; `pnpm test` passed 48 checks; `test:render` and `test:embed` passed; `api:check` matched the generated schema.
- Deployment and CD tests listed above passed, including a node-free activation fixture and legacy rollback fixtures.

### Rendering parity

`scripts/test-render-parity.py` drives the real `sloray render-worker --worker` and the build-time Node oracle over the same frame protocol. Final output:

```text
PASS native renderer matches Node oracle: 20 jobs, 1 known-gap skips, 9 approved DOM-normalized diffs, reuse, error frames, 5 preview frames (embed/comment/page), 2 editor goldens
```

The only skip is malformed raw HTML, where the old parse5 pipeline emitted an empty paragraph and `[object Object]`; the native sanitizer emits clean markup. Nine jobs differ only in MathML attribute order. A separate 43-job corpus produced zero visible text differences. MathML values, headings, reading sections, media slots, `eager` flags, gallery indexes, source offsets, and `character_count` are compared exactly and are never normalized.

### Visual equivalence

A local A/B harness served the signed v1.1.4 baseline and the native build against identical fixture databases. It captured full-page screenshots at 390 px and 1280 px for `/`, one article, one standalone page, `/tags`, and `/search?q=visual`. All ten screenshots had **0 changed pixels**. The HTML differed only in generated UUIDs, timestamps, and the documented MathML attribute order.

### Cached HTML

The cache now stores the compressed body, precomputed strong validator, and response metadata once per epoch. Hits take a shared lock; the epoch listener seeds from its own connection instead of waiting on a one-connection pool; a render that straddles a write is not stored. Anonymous home, article, standalone, tag, search, and eligible widget responses revalidate with `304`.

| Shape (disposable DB, debug binary) | v1.1.4 baseline | Native + cache |
|---|---|---|
| `/` 200 median | 5.012 ms | 0.256 ms |
| `/` 304 median | 4.913 ms | 0.225 ms |
| Article 200 median | 6.563 ms | 0.266 ms |
| Article 304 median | 6.613 ms | 0.217 ms |
| `/` concurrency 4, 200 median | 5.254 ms | 0.335 ms |
| `/` concurrency 4, 304 median | 4.973 ms | 0.324 ms |

Five conditional requests returned `304` while `content_epoch`, `posts`, `tags`, `themes`, and `guestbook_messages` were held under `ACCESS EXCLUSIVE` locks. Production v1.1.4 loopback medians on SV1, before this change, were 0.839 ms for `/` 200, 0.430 ms for `/` 304, 2.758 ms for `/tags` 200, and 1.685 ms for `/tags` 304.

Native artifact rendering on the real production article sample, measured through the worker protocol:

| Renderer | Startup | First artifact | Warm median | Resident memory after warm renders |
|---|---|---|---|
| Node reference | 257.4 ms | 141.1 ms | 17.0 ms | 136.8 MiB |
| Native (debug) | 18.2 ms | 37.4 ms | 5.1 ms | not measured |
| Native (release) | 2.3 ms | not measured | 0.9 ms | 15.4 MiB |

### Node-free package and runtime

A release-style stage was built with `SLORAY_REFERENCE_ARTIFACTS=0` and passed through `deploy/scripts/finalize-release.sh`. The server payload changed from 26 MB to 4.9 MB and contained only `native-shell/`, `render-reader.format`, and `render-worker.version`; no `.mjs` worker or `chunks/` remain. The stage passed `release_layout` and `release_node_free`.

A serve smoke against that stage ran with a fake `node` executable that exits 97. Home, `/about`, `/tags`, and search returned 200 with persisted artifacts, and a conditional home request returned 304. This proves the public and render paths need no Node executable. When upgrading from v1.1.x, the resident worker drives the retained release's own worker to keep that rollback target covered; a fresh node-free install has no such predecessor. See [ADR-0076](adr/0076-rust-renderer-to-remove-node.md) and [KI-0007](known-issues.md#ki-0007-native-renderer-differences-from-the-retired-node-oracle).

### Guestbook avatars

The production v1.1.4 public fragment had two approved messages and zero avatar images. One message belongs to the site account and one is GitHub-verified, so both can resolve after the migration.

Verified on disposable databases and a real browser:

- Migration `m20261207_000029_guestbook_avatar` passed up, down, and up again. Backfill recovered the site account, queued the GitHub-verified row, and left a digest-only guest untouched.
- The public endpoint returned WebP bytes for a resolvable message, 404 for an unresolvable one, and a strong ETag with a 304 response.
- The rendered fragment emitted no image for digest-only rows. Site-account rows resolved without an email hash; the owner image decoded with `naturalWidth=1`.
- Both visible avatars measured 32×32, stayed `aria-hidden`, and added no focus stop.
- Loading seven more messages kept all rendered images, and a manual refresh retained the same composer node, draft text, open state, and focus.

### Known limitations

MathML attribute order and token boundaries for a few code samples differ from the retired oracle, and malformed raw HTML is cleaned rather than reproducing parse5 artifacts ([KI-0007](known-issues.md#ki-0007-native-renderer-differences-from-the-retired-node-oracle)). Guestbook messages that kept only a SHA-256 email digest remain initials unless an account or live reader session can prove the address ([KI-0008](known-issues.md#ki-0008-historical-guestbook-messages-can-keep-only-initials)). No full Lighthouse audit was run in this pass.
