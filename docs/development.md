# 本地开发指南

本指南从“只安装了工具”开始，直到浏览器能登录和写文章。
以下命令使用 Bash。工作目录为仓库根目录。前端命令会明确标注 `cd web`。
生产主机使用[部署手册](deployment.md)。不要在开发机器上运行 Debian 初始化脚本。
开始开发前先切换到 `dev`。后续更改提交到 `dev`。所有分支保持线性历史。
提交与维护者批准发布的完整流程见[贡献指南](../CONTRIBUTING.md)。
安全漏洞请按[安全策略](../SECURITY.md)私有报告。不要在公开 issue、PR 或评论中披露细节。

## 1. 安装并确认工具

| 工具 | 要求 | 检查 |
|---|---|---|
| Rust | ≥ 1.94.1，含 rustfmt/clippy | `cargo --version` |
| Node | ≥ 22.23.4，推荐 Node 22/24 LTS | `node --version` |
| pnpm | 12.9.1 | `pnpm --version` |
| PostgreSQL | ≥ 16，**包含服务端** initdb/pg_ctl，不只是 psql | `pg_config --version` |
| 原生构建 | C 工具链、pkg-config、CMake | `cc --version`、`cmake --version` |
| 验证工具 | Python ≥ 3.11、ripgrep、cargo-deny。Linux util-linux | `python3 --version`、`rg --version` |

确认当前终端的 Node 版本，再安装 pnpm：`npm install --global pnpm@12.9.1`。
切换 Node 版本后，重新打开终端。在 `web` 目录运行 `pnpm exec node --version`，确认前端实际使用的版本。系统 Node 20 不满足本项目要求。

Arch / EndeavourOS 可安装：

```bash
sudo pacman -Syu --needed postgresql base-devel cmake pkgconf python ripgrep
```

Debian / Ubuntu 先安装构建工具。再安装版本 ≥ 16 的 PostgreSQL 服务端。
Debian 12 默认数据库大版本不满足要求。请使用 [PostgreSQL 官方 APT 源](https://www.postgresql.org/download/linux/debian/)。
按照官方步骤配置源后，例如：

```bash
sudo apt install build-essential pkg-config cmake python3 ripgrep postgresql-18 postgresql-client-18
```

本地无需中文扩展或对象存储即可写文章。缺少中文扩展时，使用应用分词。
本地不需要 Nginx，Astro 自带同源开发代理。通过 `pnpm dev` 启动时，开发模式还接受所选前端端口上的 HTTP 回环地址进行评论验证。可以保留用于生成 canonical 的对外站点地址。

## 2. 启动项目专用数据库

安装包不等于服务已启动。推荐使用项目脚本，避免依赖系统 socket、系统 postgres 账号或默认 5432 端口。以当前普通用户执行：

```bash
./scripts/dev-db.sh start
./scripts/dev-db.sh status
./scripts/dev-db.sh url
```

成功时显示 `本地数据库 sloray 就绪：127.0.0.1:55432`。
`status` 先检查项目集群进程。它再用开发角色通过 TCP 登录应用库 `sloray`，并执行查询。
就绪时退出码为 0，标准输出保留 PostgreSQL 版本。尚未初始化、已停止或应用库连接失败时，返回非零并在标准错误说明原因。`url` 的标准输出只有含随机密码的连接串。请将它粘贴到安装向导。不要提交或公开它。
脚本自动创建 UTF8 数据库。无需再执行 `createdb sloray`。

| 项目 | 默认值 |
|---|---|
| 地址 | `127.0.0.1:55432`，仅回环 TCP |
| 角色 / 库 | `sloray` / `sloray` |
| 数据目录 | `.dev-cache/postgres/data/` |
| 日志 | `.dev-cache/postgres/postgres.log` |
| 密码文件 | `.dev-cache/postgres/password`，0600 |
| 私有 socket | `.dev-cache/postgres/socket/`，父目录 0700 |

这是开发专用集群，角色具有初始化集群的管理权限。生产使用权限受限的应用角色。
TCP 使用随机密码和 scram-sha-256。本地 socket 位于开发用户独占目录。
重复 start 复用已有集群、端口和密码。stop 后数据保留。

```bash
./scripts/dev-db.sh stop
./scripts/dev-db.sh start
```

默认端口被占用时，首次启动或停止后指定其它端口：

```bash
SLORAY_DEV_DB_PORT=55433 ./scripts/dev-db.sh start
./scripts/dev-db.sh url
```

变更端口后，在 `/setup` 救急通道或已登录的设置页更新连接串。
`SLORAY_DEV_DB_DIR` 可选择另一私有目录，后续每次操作都要指定相同目录。
Debian 的服务端命令可能不在 PATH。脚本会查找 `/usr/lib/postgresql/{18,17,16}/bin`。
多版本机器可指定 `PG_BIN=/usr/lib/postgresql/17/bin`，后续继续用同一大版本。
升级 PostgreSQL 大版本需要迁移数据，不能把旧目录直接交给新 initdb/pg_ctl。

如果已有系统或远程数据库，可以跳过脚本。请确认连接串能实际连接，并且应用角色拥有目标库、有建表权限。这时不要把项目 55432 的连接串用于系统 5432。

## 3. 启动 API、前端并初始化

推荐从仓库根目录运行，`web/` 目录的 `pnpm dev` 也启动同一套环境：

```bash
pnpm dev
```

启动器会复用与锁文件一致的前端依赖，缺少依赖或锁文件变化时才运行 `pnpm install --frozen-lockfile`。它构建 Markdown worker 和 Rust 二进制，用 Astro 开发服务器保留前端热更新，不覆盖生产构建产物。

默认自动启动或复用项目自己的 PostgreSQL（`127.0.0.1:55432`，数据库 `sloray`）。配置已指向其他数据库，或通过进程环境、根目录 `.env` 显式指定非空 `SLORAY_DATABASE_URL` 时，继续使用原连接，不启动项目库。首次安装也可用 `SLORAY_DEV_DB_MODE=external pnpm dev` 跳过项目库，再在向导填写外部连接串。
API 的 `/readyz` 首次返回 HTTP 200 后，脚本用同一配置执行 `sloray migrate up`，应用全部待执行迁移。迁移成功后，脚本再启动持续运行的 worker。已有开发库因此会自动补上页面与主题所需的表，重复启动不重建表或覆盖文章、页面与已启用的主题。

首次访问 `http://127.0.0.1:4321/setup`，完成下面的初始化。未配置或数据库暂不可用时，前端和 API 保持可用，脚本等待数据库就绪。另开终端，用脚本显示的**同一份配置路径**读取 setup token：

```bash
SLORAY_CONFIG_FILE='<启动脚本显示的绝对配置路径>' cargo run --locked --bin sloray -- setup-token
pnpm dev:db url
```

默认使用根目录 `.dev-cache/runtime/config.json`。如果仅有之前在 `web` 下创建的 `web/.dev-cache/runtime/config.json`，直接复用它，不复制配置或创建新的站点。
两份配置同时存在时，必须用 `SLORAY_CONFIG_FILE` 明确选择。显式相对路径以调用脚本时的目录为准。API 和 worker 共用这个绝对路径，Rust 命令在仓库根目录运行，因此也共用根目录 `.env` 的覆盖规则。

启动器通过 `/readyz` 持续探测 API 实际使用的数据库，也适用于外部数据库。
启动阶段约每秒检查一次，首次就绪后约每五秒检查一次。终端只记录探测状态的变化。
HTTP 503 提示检查数据库或完成安装，连接超时和意外 HTTP 状态单独提示。
数据库恢复到 200 时，启动器会再次记录就绪。每次启动最多执行一次迁移，并启动一个 worker。

`dev-start.sh` 和 `dev-db.sh` 自身的日志写入标准错误，每行包含带时区的时间、级别（`INFO`、`WARN`、`ERROR`）、脚本名和消息。依赖安装和构建工具的原始输出也在终端显示。
API、前端、迁移和 worker 的原始输出分别追加到 `.dev-cache/dev/{api,web,migrate,worker}.log`，新日志权限为 0600。
锁定依赖安装或 Rust 构建失败时，不启动业务服务。迁移失败时，不启动 worker，并停止本次 API/前端。
Ctrl+C 停止本次启动的全部进程及子进程，包括正在执行的迁移。服务意外退出也会停止其余进程，并提示日志路径。
端口占用时拒绝启动，不终止旧开发终端。请先停止之前手动启动的 API / Astro，再执行脚本。
Ctrl+C 退出应用时保留项目数据库，方便重启和运行测试。用 `pnpm dev:db status` 查看状态，`pnpm dev:db url` 单独获取连接串，`pnpm dev:db stop` 停库。连接串含本地密码，不会随 `pnpm dev` 的普通启动日志打印。修改数据库、S3 或 CDN 设置后重新运行 `pnpm dev`，让 worker 重新读取配置。

也可以按以下方式用三个独立终端启动。
已有配置的环境更新代码后，先在根目录执行
`SLORAY_CONFIG_FILE="$PWD/.dev-cache/runtime/config.json" cargo run --locked --bin sloray -- migrate up`，
再启动 API / 前端 / worker。手动启动 `serve` 不自动迁移。

**终端 A，仓库根目录**：

```bash
SLORAY_CONFIG_FILE="$PWD/.dev-cache/runtime/config.json" cargo run --locked --bin sloray -- serve
```

API 默认监听 `127.0.0.1:8080`。首次 Rust 编译需要等待完成。看到服务监听日志后，另开终端确认 `curl -f http://127.0.0.1:8080/healthz` 成功。
未初始化时 `/readyz` 返回 503 是预期行为。

**终端 B，仓库根目录**：

```bash
SLORAY_CONFIG_FILE="$PWD/.dev-cache/runtime/config.json" cargo run --locked --bin sloray -- setup-token
./scripts/dev-db.sh url
cd web
pnpm install --frozen-lockfile
pnpm dev:frontend
```

保存 token 和连接串，在浏览器打开 **http://127.0.0.1:4321/setup**。
填入两者、管理员邮箱/密码和站点地址 `http://127.0.0.1:4321`，媒体字段可先留空。
提交时，程序测试连接、执行迁移、创建管理员、保存私有配置并登录。
之后首页和 `/admin/posts` 可用。`curl -f http://127.0.0.1:4321/readyz` 应返回 200。

前端和 API 必须同时保持运行。统一使用 `127.0.0.1:4321` 浏览和登录，不要在 localhost、127.0.0.1 或不同端口间混用登录 Cookie。
Astro dev 的 `/api`、`/login`、`/logout`、`/setup` 与探针请求代理到 API。包括 `/admin/settings` 在内的其它页面由 Astro SSR 渲染，设置原生 POST 也由同一页面处理。
不要把 API 8080 当作完整前端地址，直接访问它只提供原生安装/登录和救急设置表单。

**终端 C，仓库根目录（媒体、定时发布及 outbox 必需）**：

```bash
SLORAY_CONFIG_FILE="$PWD/.dev-cache/runtime/config.json" cargo run --locked --bin sloray -- worker
```

worker 负责定时发布、对象删除与 CDN 清理，以及升级期间的旧图片派生。完成初始化后启动，使用与 serve 完全相同的配置路径。浏览器直传的成品通过 API 登记后即可使用。
关闭开发环境时，在三个终端按 Ctrl+C，再执行 `./scripts/dev-db.sh stop`。
Astro 7 若被显式或代理工具以后台方式启动，在 web 使用 `pnpm exec astro dev status`、`pnpm exec astro dev logs` 和 `pnpm exec astro dev stop` 管理。

## 4. 自定义端口与配置

统一启动脚本的自定义端口示例（两个端口均只监听回环）：

```bash
SLORAY_DEV_API_PORT=18080 SLORAY_DEV_WEB_PORT=14321 pnpm dev
```

API 端口变化时，两侧使用一致地址：

```bash
# 终端 A：根目录
SLORAY_CONFIG_FILE="$PWD/.dev-cache/runtime/config.json" cargo run --locked --bin sloray -- serve --bind 127.0.0.1:18080
# 终端 B：web 目录
SLORAY_API_INTERNAL_URLS=http://127.0.0.1:18080 pnpm dev:frontend --port 14321
```

浏览器访问 `http://127.0.0.1:14321/setup`，站点地址也填相同 URL。
开发代理使用 SLORAY_API_INTERNAL_URLS 第一项，SSR 使用同一列表进行只读故障切换。
Nginx 生产 upstream、systemd 的 API 实例名与开发参数互不覆盖。

配置优先级为默认值 → JSON → 进程环境变量。`serve`、`setup-token`、worker 和迁移必须指向同一 config.json。从其它目录运行时，优先指定绝对路径。
本地默认私有目录位于被 Git 忽略的 `.dev-cache/`，避免默认 `/srv/sloray/shared/` 的权限问题。
不要删掉该目录来“修复启动”。里面包含已有文章、账号、连接串和 token。

根目录 `.env.example` 是可选模板。**sloray 根 CLI 会自动加载当前目录或父目录的 .env**，不覆盖进程里已有的环境变量。复制并编辑后即可使用：

```bash
cp .env.example .env
# 编辑 .env；如覆盖数据库地址，填写 dev-db.sh url 的实际输出
```

环境变量优先于向导设置。进程或旧 .env 中残留 SLORAY_DATABASE_URL 会让修改连接串看起来无效。
旧模板的 sloray:sloray@127.0.0.1:5432 示例不是自动创建的凭据。应删除该覆盖，或改为 dev-db.sh url 的真实值。修改后重启 API/worker。
Astro 的 web/.env 由开发工具加载。数据库密码和 S3 密钥不需要放进前端环境，更不能使用会注入浏览器的 PUBLIC_ 前缀。

## 5. 本地验证

贡献门禁见 [AGENTS.md](../AGENTS.md)。先按上文启动开发数据库，并运行 `pnpm --dir web exec playwright install chromium` 安装审计浏览器。Linux 缺少浏览器系统库时，使用 `install --with-deps chromium`。测试数据库角色须有创建数据库的权限。
按改动范围选择本地验证。完整浏览器回归等全量测试仅在仓库所有者明确要求时运行。
下列命令按需选用：

```bash
python3 scripts/test-dev-db.py
python3 scripts/test-dev-start.py
cargo build --locked --bin sloray
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-dev.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-dev-start.py
pnpm --dir web run build
node web/scripts/home-motion-browser.mjs
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-pages.py
```

涉及认证、会话、评论验证、上传、渲染或依赖的改动，推送后还要检查 CodeQL、Dependency Review 和 Dependabot 的结果。不能靠关闭告警或跳过检查来代替修复。
依赖变更先用 `cargo deny check`（或 `./scripts/check-architecture.sh`）确认公告、许可证和来源，再按 [AGENTS.md 第 4 节](../AGENTS.md#4-依赖管理)更新锁文件。
安全问题的报告与披露方式见 [SECURITY.md](../SECURITY.md)。

手动复测访客评论延迟时，在本机测试站用日常浏览器打开测试文章，在开发者工具的代码段中运行[评论计时脚本](../web/scripts/comment-timing-snippet.js)。用同一设备、浏览器和网络分别在开框后尽快提交、正常填写后提交，交替比较两个版本。每次记录实际输入方式、打开到提交和提交到表单恢复操作的时间。
出现补验框时，另记其可见且获得焦点的时间。脚本仅观察界面和耗时。分别记录真人复测、自动化浏览器流程与固定语料的评分。

仓库所有者明确要求完整浏览器回归或全量 Lighthouse 审计时，执行对应命令：

```bash
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-browser.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" \
  python3 scripts/lighthouse.py --profiles mobile desktop --minimum 90
```

`lighthouse.py` 使用 Lighthouse 13.6.0 和 Playwright Chromium，依次审计生产构建的手机、桌面页面。
每份报告使用新 SSR 进程和冷浏览器，保留默认网络/CPU 模拟。不要同时运行构建或其它浏览器测试。
审计清单包含搜索、文内查找、评论、单图灯箱、相册灯箱、相册拍摄信息、友链申请表、页面修订、站长头像来源和主题页脚链接编辑的展开状态。友链审核覆盖待审、已收录和已拒绝三个列表。整页草稿预览在隔离代理内使用编辑器的真实认证 POST 请求。脚本点击真实入口。它记录 `.state.json`，先验证展开状态，再检查无障碍。文内查找还会验证正文匹配数。它在隔离库创建带封面的 Markdown、相册、五份修订、页面、评论、站长账号、主题和媒体。它通过正常安装生成的会话审计真实后台，结束后删除测试库。开发库内容不会改动。
`--theme /绝对路径/主题包.json` 可在测试库启用导出的当前主题。`--pages article post-edit themes` 和 `--profiles mobile --runs 3` 可复测重点页面。
新增页面或独立状态时，同步维护脚本内的页面清单。首次通过 `pnpm dlx` 获取工具，也可用 `--lighthouse /绝对路径/lighthouse` 指向已安装版本。
原始 HTML/JSON 报告及 `summary.json` 默认写入忽略目录 `.dev-cache/lighthouse/`。
全量审计的 Performance、Accessibility、Best Practices、SEO 四项按逐页、逐设备、逐次 ≥90 检查，不取平均。仅保留登录/安装入口有意设置 `noindex` 的 SEO 豁免。保存原始分数，并在 `excluded_categories` 记录原因。其他三项仍须 ≥90。
该豁免不适用于其他页面。任一适用项低分、四项中缺分或审计失败均不通过。
真实 404 和旧设置路径的 303 单独核验状态、正文或目标，写入 `response-checks.json`。Lighthouse 成绩仅对应实际目标页面，不伪造错误页或旧路径的分类分数。
RSS、sitemap、API 和 HTML 片段属于非完整页面，继续使用功能测试。

test-dev-db 使用临时隔离集群并在结束停止，不修改当前开发库。
test-dev-start 使用临时目录、模拟业务进程及真实 HTTP/进程组，验证首次/已有依赖同步、共用配置、等待数据库/迁移、迁移失败与中断、无配置安装入口、Ctrl+C / 进程失败清理、端口冲突和配置歧义。它不连接开发数据库或对象存储。
smoke-dev 创建/删除独立测试库，检查真实 Astro dev 页面、Markdown、API/登录代理与设置公共布局/原生提交，而不是仅检查端口或生产 build。测试用户须能创建数据库。项目开发角色已具备权限。
smoke-dev-start 使用同样的隔离数据库及本地模拟对象存储，将一次性测试库降到四条迁移后，实际执行统一启动脚本，确认自动升级、保留文章、页面/主题 API 与 SSR、主题群岛、worker 自动生成 WebP、停止后释放端口及重复启动保留已启用的主题。
另外的独立 SSR、浏览器、恢复测试与实际结果见 [verification.md](verification.md)。
页面测试覆盖管理员权限、CSRF、版本、发布与撤回、导航、sitemap 和预览清洗。浏览器测试覆盖媒体选择器上传/复用/剪贴板、Markdown 预览和后台页面操作。使用说明见[管理后台](admin.md)。
仅复测媒体和相册时，可设置 `SLORAY_TEST_MEDIA=only` 运行 `scripts/smoke-browser.py`。

## 6. 常见错误

| 现象 | 原因与处理 |
|---|---|
| createdb 找不到 `/run/postgresql/.s.PGSQL.5432` | 默认 socket 上没有可用服务。createdb 不会启动 PostgreSQL。先执行 dev-db.sh start，使用 url 输出的 TCP 55432 地址。若使用既有服务，先验证其实际地址、端口和运行状态 |
| `initdb` 找不到 | 只安装了客户端，或服务端 bin 不在 PATH。安装 PostgreSQL 服务端，必要时指定 PG_BIN |
| `role "<当前用户名>" does not exist` | psql/createdb 未指定用户会使用当前系统用户名。使用完整连接串或明确 `-h/-p/-U` |
| `password authentication failed` | 用错端口/集群或密码。重新取 dev-db.sh url，检查环境变量覆盖。不要重初始化已有数据目录 |
| `address already in use` | 对应端口已被其它进程占用。检查现有服务，或按第 2/4 节更换端口，不终止未知进程 |
| API 健康但 readyz=503 | 未初始化、数据库未启动或连接串不对。打开 /setup 或检查日志。healthz 只证明进程存活 |
| 更新代码后页面/主题接口报缺表 | 旧开发终端未执行新增迁移。停止旧终端后重新运行 dev-start.sh，等待“数据库迁移完成”。手动启动时先用相同配置运行 migrate up |
| 启动时显示数据库迁移失败 | 查看 .dev-cache/dev/migrate.log，修复数据库权限、连接或迁移错误后重启。脚本不会在失败后启动 worker |
| 原图上传成功但一直未就绪，公开桶没有图片 | worker 未运行、用错配置或投递失败。使用 dev-start.sh 启动全部进程，检查 .dev-cache/dev/worker.log。修改存储设置后重启 worker |
| `Failed to create the dev server app: require is not defined` | 旧配置将全量 noExternal 用于开发模式，导致 CommonJS 被当作 ESM 执行。当前修复只在 build 启用全量打包。停止旧 dev 进程，拉取修复，确认 Node ≥22.23.4，然后重新安装锁定依赖并启动 |
| Astro 有端口但页面报错/无响应 | 查看 dev 终端或 astro dev logs。必须实际请求 /about 和 /setup，不能以启动提示代替验证 |
| 点击登录/保存时代理连接失败 | API 未启动或代理端口不一致。从 4321/readyz 验证，检查 SLORAY_API_INTERNAL_URLS |

开发模式必须让 Node 正常加载 CommonJS。发布模式仍打包依赖，以便只携带 dist 运行。
相关语义见 [Vite SSR 配置](https://vite.dev/config/ssr-options#ssr-noexternal)，CLI 管理见 [Astro 官方说明](https://docs.astro.build/en/reference/cli-reference/#astro-dev)。

前端业务单元回归：`cd web && pnpm run test`（Markdown 清洗/标题、媒体 Markdown、诊断脱敏、API/CSRF/重试、主题预览）。
真实数据库主题验证：`SLORAY_TEST_DATABASE_URL=... python3 scripts/smoke-themes.py`。
浏览器验证会审计公开页、后台与主题工作台在移动、平板和桌面宽度的布局和 WCAG AA。

Dock、站点标识与首页编排的隔离验收：`SLORAY_TEST_DATABASE_URL=... python3 scripts/smoke-experience.py`。
完整手机/桌面交互和无障碍审计继续使用 `scripts/smoke-browser.py`，生成深色桌面、手机折叠和展开截图。

页面 Dock、弹窗及图标迁移验收：先 `cargo build --locked` 和 `cd web && pnpm run build`，然后以 `SLORAY_TEST_DATABASE_URL` 指向测试服务运行 `scripts/smoke-pages.py`、`scripts/smoke-migrations.py` 和 `scripts/smoke-browser.py`。这些脚本使用独立临时数据库。
浏览器回归覆盖持久节点/动画时间线、320px Dock、搜索非模态展开后回车查询、评论草稿取消离开、后台保存/发布/删除。
