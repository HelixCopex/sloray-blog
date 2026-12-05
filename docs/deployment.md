# 部署手册

目标：Debian 12/13，Nginx + 两个 Rust API 实例 + 一个 Astro SSR 进程，
Postgres 保存业务状态，R2 保存媒体。正式 SV1 发布由 Actions 构建并经 SSH 交付，
其它主机可运行本手册的目标机编译或离线安装步骤。
代理选型见 [ADR-0013](adr/0013-nginx-reverse-proxy.md)。

本地运行和排错使用 [开发指南](development.md)。本手册中的 sudo、系统服务、
防火墙和 `/srv/sloray` 操作只用于准备好的 Debian 目标主机。
首次部署按以下顺序完成，每一步确认后再进入下一步：

| 步骤 | 完成标志 |
|---|---|
| 主机初始化与数据库 | 工具版本符合要求；Postgres 的实际端口可连接，应用角色拥有数据库 |
| 构建并激活首个版本 | API 的 8080/8081 healthz 为 200，Web 4321 可响应 |
| SSH 隧道或已配置的 HTTPS 向导 | 创建管理员并保存配置，两个 API 的 readyz 均为 200 |
| Nginx 域名与 TLS | nginx -t 成功，HTTPS 下首页、登录与 API 均可用 |
| worker 与备份 | timer 正常，定时发布/媒体任务可完成；备份和恢复路径已验收 |

首次未初始化时 readyz=503 是正常状态，不能以 healthz=200 代替数据库已就绪。

## 1. 初始化主机

要求 Rust ≥ 1.94.1、Node ≥ 22.23.4、pnpm 12.9.1、Postgres ≥ 16。
2 vCPU / 2 GB 主机使用 `CARGO_JOBS=1` 并启用至少 2 GB swap。
构建包含对象存储 SDK 与图像库；旧骨架的内存/耗时不能代表当前版本。建议至少预留 10 GB 可用磁盘；源码、Cargo 缓存和前端依赖不进入版本目录。

```bash
scp -r deploy/scripts root@<vps>:/tmp/sloray-scripts
ssh root@<vps>
sudo /tmp/sloray-scripts/provision-debian.sh
swapon --show
ufw status
```

初始化脚本安装系统包、Postgres、Rust、Node、pnpm、Nginx，创建 `sloray`
系统用户与数据库。防火墙只开放 22/80/443，API 和 Astro 始终监听回环地址。
数据库连接串写入 `/etc/sloray/api.env`（0640 root:sloray），
其余配置通过浏览器向导完成。重跑不会改动已有密码或连接串；已有同名角色却没有 api.env 时拒绝自动接管，需先由运维配置凭据。服务单元固定使用 sloray 用户。部署脚本不会安装第二个反向代理。

脚本针对 Debian；本地隔离测试不等同于已经在真实 Debian VPS 执行过初始化。

初始化脚本校验 Rustup 安装器和 pnpm 归档的固定摘要。缺少符合要求的 `/usr/bin/node` 时，脚本在 amd64 和 arm64 上校验 NodeSource 签名密钥，再通过签名的 apt 仓库安装 Node 22。遇到旧版 `nodesource.list` 会保留原配置并停止该步骤，请先由运维核对并迁移配置。其他架构可提前安装符合要求的 `/usr/bin/node` 和 pnpm 12.9.1。如果上游轮换密钥，应先核实新指纹再更新脚本。

## 2. 数据库

数据库角色必须拥有应用数据库，认证使用 scram-sha-256。
安装数据库客户端或运行 createdb 都不会启动数据库服务。初始化后先确认实例：

```bash
pg_lsclusters
pg_isready -h 127.0.0.1 -p 5432
sudo -u postgres psql -p 5432 -d postgres -c 'SHOW server_version;'
sudo -u postgres psql -p 5432 -d postgres -c 'SHOW config_file;'
sudo -u postgres psql -p 5432 -d postgres -c "SELECT datname, pg_get_userbyid(datdba) AS owner FROM pg_database WHERE datname='sloray';"
```

表中应看到 online 的集群、实际版本 ≥16 和 sloray 数据库的 owner=sloray。
多集群机器以 pg_lsclusters 的实际大版本、集群名和端口为准；上述 5432 是默认值。
例如 17/main 状态为 down 时，可执行 `sudo pg_ctlcluster 17 main start`，再检查日志。
`systemctl status postgresql` 的汇总单元可能显示 active (exited)，仍需确认具体集群。
`/etc/sloray/api.env` 的连接串端口必须与目标实例一致；原有配置重跑时不会自动更改。
不要运行裸 createdb 来猜测默认角色或实例，更不要用开发脚本管理生产数据。

根据 SHOW config_file 的实际路径调整配置，不要把 17/main 路径套到其它大版本。
按主机内存调整参数，不要直接套用服务器参数。
2 GB 主机可从 `shared_buffers=384MB`、`work_mem=8MB`、
`max_connections=50` 起步；两个 API 连接池默认各最多 10 条连接。

```bash
sudo /tmp/sloray-scripts/install-pg-jieba.sh
sudo -u postgres psql -d sloray -tAc \
  "SELECT to_tsvector('jiebacfg','分布式博客的架构设计');"
```

扩展为可选步骤，安装时必须确认中文被分词。没有可用扩展时迁移自动使用应用分词，详见 [search.md](search.md)。不要改全局 `default_text_search_config`。
迁移不在普通 `serve` 启动时执行；向导或发布流程单独执行，并使用咨询锁。

## 3. 首次编译与发布

生产部署使用维护者批准并已从 `dev` 快进到 `main` 的版本标签。
版本递增、最新 `dev` 完整 CI 与一次快进的顺序见 [贡献指南](../CONTRIBUTING.md)。
SV1 已安装的站点使用[自动部署](#9-sv1-自动部署)。本节命令用于手工安装。
下例中的 `<批准的版本号>` 必须替换为实际已批准的版本，不带 `v`。

```bash
sudo git clone --branch main <repo> /srv/sloray/src
sudo CARGO_JOBS=1 /srv/sloray/src/deploy/scripts/deploy-on-vps.sh 'v<批准的版本号>'
```

部署前确认源码是已提交的版本，发布脚本拒绝脏目录。确认 `node --version` ≥22.23.4、
`pnpm --version` 为 12.9.1；sudo 的 PATH 可能与登录终端不同，初始化脚本准备的
Rust 位于 `/usr/local/cargo/bin`，发布脚本会显式使用它。
前端发布执行 build，systemd 运行 `dist/server/entry.mjs`；发布产物无需 node_modules。
Astro 开发模式由 Node 加载依赖，生产 build 才启用完整打包，两个路径均有 CI 冒烟测试。

构建使用 Rust 锁文件与 pnpm 冻结锁文件。`activate-release.sh` 校验产物，
拒绝覆盖已存在版本，原子切换 `current`，迁移后逐个重启 API，再重启 Web。
首次没有数据库配置时跳过迁移，仅检查 `/healthz`，让安装向导先启动。拒绝覆盖未提交源码，指定 ref 使用 detached checkout；staging 必须直接位于发布根目录，不能为保留目录或符号链接。

```
/srv/sloray/
├── current -> releases/<version>
├── previous -> releases/<被替换的一版>     # 首次安装时不存在
├── releases/<version>/{bin,web/dist,deploy,docs}
├── src/                  # 源码、target、node_modules
└── shared/               # 0700 sloray:sloray
    ├── config.json       # 0600；运行时配置
    └── setup-token       # 0600；部署凭据
/etc/sloray/api.env        # 可选的运维覆盖，0640 root:sloray
/etc/sloray/web.env        # 可选，0640 root:sloray
```

systemd 单元引用稳定的 `current` 路径。发布失败会恢复 symlink 和旧单元，
重新加载 systemd 并启动旧服务。首次发布失败则停止新服务。worker.service/timer 随版本安装；迁移前暂停 timer 与正在运行的 worker，成功或回滚后恢复。正常使用 activate-release.sh，不单独调用 rollout.sh。
数据库 schema 不回滚，因此所有发布迁移必须遵守 expand / contract。
第 17 条迁移为评论添加可空的个人网站字段。回滚后，旧 API 可继续读写旧格式评论。尚未关闭的新表单提交含网址的评论时会收到 422，草稿可在恢复新版本后重试。
第 18 条迁移登记所有已有标签地址。旧版应用仍可沿原地址读写标签，回滚期间保存的原始标签也会登记。重新启用新版后，自定义地址及历次改址会继续生效。

## 4. 安装向导

```bash
sudo -u sloray /srv/sloray/current/bin/sloray setup-token
```

本命令使用默认 `/srv/sloray/shared/config.json`。自定义根目录部署时显式使用
`--config <实际 shared/config.json 路径>`，与服务的 EnvironmentFile 和单元路径保持一致。
Rust CLI 会加载当前目录或父目录的 .env，但不会自动读取 `/etc/sloray/api.env`；
systemd 的 EnvironmentFile 为服务注入运维配置，已有环境变量优先。
生产发布目录不放开发 .env。复制连接串时从受限环境文件取得实际值，不能照抄示例密码。

主机只开放代理端口，不能直接访问 `http://<vps>:8080`。
TLS/域名尚未配置时，从本机建立 SSH 隧道：

```bash
ssh -L 18080:127.0.0.1:8080 <user>@<vps>
# 浏览器打开 http://127.0.0.1:18080/setup
```

填写 token、数据库连接串、管理员、站点地址。数据库/角色必须已经创建，
建表由向导完成。有数据库连接串但还没有管理员时，向导仍然可用。
S3 可先留空。启用媒体时在 `/admin/settings` 配置公开桶和域名，并在公开桶配置上传 CORS。
已有双桶的站点分阶段升级，参见 [配置与切换步骤](media.md#从双桶升级)。

配置与连接池在验证及成功落盘后一起切换，另一实例每两秒读取共享配置。
启动时数据库不可达会重试连接；未配置的 `/healthz` 为 200，`/readyz` 为 503。
正常初始化后向导关闭。保留的 token 只在未初始化或数据库不可达时接受；
运行 `setup-token --rotate` 可以轮换它，即使 config.json 已损坏也能执行。损坏 JSON 本身会阻止 serve 启动，需先保留副本并修复文件；数据库暂不可达可使用向导恢复。站点 canonical/RSS/sitemap 和 404 的 SSR 值从运行时设置读取，读取失败时使用构建地址；about 等普通页面由后台维护并在运行时渲染。

环境变量优先于配置文件，因此运维覆盖与页面设置应保持一致；
删除过时的 `api.env` 覆盖后重启服务。S3 的扁平变量映射到嵌套配置：
`SLORAY_S3_ENDPOINT`、`SLORAY_S3_REGION`、`SLORAY_S3_BUCKET`、
`SLORAY_S3_ACCESS_KEY_ID`、`SLORAY_S3_SECRET_ACCESS_KEY`。

## 5. Nginx 与 TLS

证书签发、续期使用目标主机现有的 ACME/TLS 流程。
仓库提供 `deploy/nginx/sloray.conf`，在 `http` 上下文加载。
替换其中域名和证书路径后：

```bash
sudo install -m 0644 /srv/sloray/src/deploy/nginx/sloray.conf /etc/nginx/sites-available/sloray
sudo ln -s /etc/nginx/sites-available/sloray /etc/nginx/sites-enabled/sloray
sudo nginx -t
sudo systemctl reload nginx
curl -f https://blog.example.com/healthz
curl -f https://blog.example.com/readyz
```

如果同名 sites-enabled 文件已存在，先确认它指向当前配置再重载，不重复创建链接。
从 http 跳转 HTTPS 应保留路径和查询串；完成 TLS 后，运行时站点地址应为实际
`https://<域名>`，并重新登录以使用 Secure Cookie。

API、探针、安装/登录/登出到 Rust；其余页面（包括 `/admin/settings` 及其原生 POST）到 Astro。
Nginx 覆盖 `X-Real-IP` 与转发协议，转交实际 `Host`（含端口），并清除客户端的
`X-Forwarded-Host`、`X-Forwarded-Port`。Astro 仅监听回环并接受受信协议，保留 Origin 检查，
确保 HTTPS 原生设置表单可保存，且客户端不能伪造转发源。
本次设置页分流升级须同步安装新版站点配置，执行 `nginx -t` 和重载；沿用旧配置会继续显示独立 Rust 设置页。
媒体域名直接指向 R2/CDN，媒体字节不经 Nginx 或 API。

开源 Nginx 使用被动故障检测。GET/HEAD 在连接失败和 502/503/504 时可以尝试
另一个 API。未开启 `non_idempotent`，已经发送的 POST/PATCH 不会自动重放。
因此逐个重启降低中断，但不保证所有写请求零失败。Web 是单实例，重启期间
存在短暂的请求失败窗口。SSR 直连 API 也必须验证故障切换。

动态页面默认不在 Nginx 层缓存。后台、探针和错误响应使用 `no-store`。更新代理配置后，Nginx 或 OpenResty 从 `current/web/dist/client/_astro` 直出哈希资源，仅在当前版本没有该文件时回退到 `previous` 的同一子树。成功和 `304` 响应设为 `immutable`，两代均不存在时返回真实 `404` 与 `no-store`。RSS 和 sitemap 由 Axum 提供，回滚到没有这些路由的版本时代理回退到 Astro。若启用 CDN 动态缓存，需要配套验证发布、修改、撤回和删除的 purge。应用发布不会覆盖主机上的代理配置和 TLS 证书，启用直出前先部署会维护 `previous` 的发布脚本。设置字段与绑定清单见 [settings.md](settings.md)。

### 评论认证与旧版本升级

1. 在后台「设置」填写浏览器实际使用的公开站点 URL。FCaptcha 由本站 API 验证这个 Origin，站点本地提供脚本，无需额外验证码服务或密钥。
2. 在后台「设置 → GitHub 评论认证」复制回调地址，打开「创建 GitHub OAuth App」。Homepage URL 填本站对外地址，Authorization callback URL 粘贴刚复制的完整地址。将 GitHub 提供的 Client ID 和 Client Secret 填回后台并保存，再打开文章评论框选择「通过 GitHub 验证邮箱」。后台保存的凭据随共享配置热加载。已有部署在 `/etc/sloray/api.env` 同时配置 `SLORAY_GITHUB_CLIENT_ID` 和 `SLORAY_GITHUB_CLIENT_SECRET` 时，环境变量中的整对凭据优先；切换到后台管理时移除这两项并重启 API。缺少 OAuth 凭据时访客仍可发言。授权只申请 `user:email`，读者会话持续 15 分钟，访问令牌只用于本次授权查询。[GitHub OAuth 流程](https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/authorizing-oauth-apps)
3. 现有部署先同步本仓库 Nginx 模板的评论提交和 OAuth 回调规则，测试并 reload。默认发布根为 `/srv/sloray`，自定义根目录须同步修改 Nginx 中的 `.comment-cutover` 路径。首次从旧评论升级时，发布脚本在迁移和服务切换期间生成此标记，Nginx 对评论提交返回 503，读取仍可用。两份 API 与 Web 切换完成或恢复旧版后，发布脚本清除标记。若旧版本或服务恢复失败，评论提交继续返回 503。修复服务后，使用本版发布脚本再次成功激活即可清除保留的标记。回调路径关闭访问日志。
4. 迁移追加列、引用表和旧写入兼容触发器。回滚应用使用旧发布目录，保留已迁移的数据库。升级前因祖先被隐藏的旧回复转入待审，可在审核页逐条处理。
5. 访客、GitHub 读者和使用自动匹配的站长评论头像由现有 worker 获取。邮箱头像依次使用 `cn.cravatar.com`、数字 QQ 邮箱的 `q1.qlogo.cn`（含跳转目标 `thirdqq.qlogo.cn`）。GitHub 认证评论首先尝试 `avatars.githubusercontent.com`，不可达时继续尝试邮箱头像。第三方请求失败时读者看到昵称首字。邮件地址、授权票据和 OAuth 密钥均不出现在公开评论接口中。 站长在账号页指定头像来源时，由 API 在保存前向所选源站取图。GitHub 用户名查询还需能访问 `github.com`。保存成功后，本站提供缓存的 WebP。

## 6. 后续发布、回滚与离线安装

```bash
sudo CARGO_JOBS=1 /srv/sloray/src/deploy/scripts/deploy-on-vps.sh v0.2.3
sudo /srv/sloray/src/deploy/scripts/install-release.sh /tmp/sloray-v0.2.3.tar.gz
```

`rollout.sh` 通过 transient systemd 服务读取与 API 相同的 EnvironmentFile，
执行一次带咨询锁的迁移，等待 8080 就绪后才重启 8081。
首次安装尚未配置时检查 API 的 `/healthz`，已配置发布检查 `/readyz`。Web 重启后等待 SSR 首页 `/` 响应成功，再启动 worker timer。

迁移纪律：只增加可空列/索引 → 新代码切换 → 下一个稳定版本移除旧结构。
不要在同一个发布里删旧列并依赖 `down` 救场。

`cargo install --path . --root /usr/local` 只安装 Rust 二进制；
要有完整站点仍需构建 Astro、安装 Nginx 配置并准备服务用户和共享目录。
`sloray systemd print` 可先检查嵌入模板；`install --no-enable --dir <path>`
可在隔离目录只渲染文件。使用正常 `systemd install` 前须完成主机初始化。

## 7. 备份与恢复

`pg_dump -Fc` 是逻辑全量备份，不能单独提供 PITR。
需要 PITR 时用 pgBackRest 或连续 WAL 归档，并记录恢复点验证。
`backup-postgres.sh` 负责逻辑转储、目录可读检查、SHA-256、上传及保留期清理；远端失败时保留旧备份。完整步骤与 PITR 演练见 [backup.md](backup.md)。
备份账号与对象存储凭据使用主机的受限环境文件，备份文件只对管理员开放。
公开媒体桶也属于站点恢复范围，按 [成品备份步骤](backup.md#公开媒体成品) 同步到受限的异机位置。

每季度在独立数据库执行恢复演练；不能对生产库运行 `migrate fresh`。
`pg_restore --list` 只证明目录可读，不能证明所有数据可恢复。

## 8. 验证与排错

```bash
systemctl status sloray@8080 sloray@8081 sloray-web sloray-worker.timer nginx
journalctl -u sloray@8080 -f
sudo nginx -t
curl -f http://127.0.0.1:8080/healthz
curl -f http://127.0.0.1:8080/readyz
```

数据库问题按“集群 → 地址/端口 → 角色/密码 → 应用环境覆盖”的顺序检查：

```bash
pg_lsclusters
pg_isready -h 127.0.0.1 -p 5432
systemctl status postgresql@17-main
journalctl -u postgresql@17-main -n 50
```

将示例 17-main 替换为实际集群。找不到 `/run/postgresql/.s.PGSQL.5432` 时，
先确认是否启动了正确集群或是否本来使用 TCP/其它端口，不重建已有数据库。
连接正常但应用仍未就绪，检查 API 日志以及 `/etc/sloray/api.env` 中旧的
SLORAY_DATABASE_URL 覆盖；环境变量比 config.json 优先。勿将含凭据的日志/配置公开粘贴。

完整本地门禁：

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./scripts/check-architecture.sh
cd web && pnpm run check && pnpm run build
```

部署与端到端测试：

```bash
deploy/scripts/test-activate-release.sh
deploy/scripts/test-rollout.sh
python3 deploy/scripts/test-release-package.py
deploy/scripts/test-backup.sh
python3 scripts/test-nginx.py
SLORAY_TEST_DATABASE_URL=postgres://... python3 scripts/smoke-setup.py
```

Nginx 测试使用临时 TLS 证书和回环端口，验证真实分流、头覆盖与失败切换。
setup 测试为每次运行创建并删除独立数据库，验证并发 token、并发初始化、
配置权限与两个 API 实例同步。CI 使用相同命令。

上线前还必须在目标 Debian 主机验证初始化、systemd 沙箱、证书续期、
中文扩展和实际对象存储权限。隔离测试不会替代这些外部环境验证。


其它真实数据库验证命令及实际输出集中在 [verification.md](verification.md)。
CI 运行 setup、内容/SSR、评论/计数、搜索、媒体、逻辑恢复与浏览器测试；数据库
使用 PostgreSQL 18，客户端与服务大版本匹配，PITR 另起隔离集群。
工作流通过 actionlint 静态检查。部署方式和故障处理见下节。

## 9. SV1 自动部署

维护者使用贡献指南里的原子推送命令。main CI 完成后，检查 GitHub 的 `Deploy SV1`
运行。它展示版本、完整 SHA、main CI 和本次主机任务号。成功时应同时满足
GitHub production 部署成功、SV1 的 `/srv/sloray/current/COMMIT` 记录该 SHA、HTTPS 首页
与 `/readyz` 均返回 200。

### 接入与密钥轮换

- `production` 环境只允许 `main`，`cd-rehearsal` 环境只允许 `dev`。两个环境
  各配置 `SV1_HOST`、独立的 `SV1_DEPLOY_KEY` 密钥和变量 `SV1_HOST_KEY`。
  当前 SV1 使用 P-384。通过已确认可信的管理 SSH 连接读取启用的主机公钥，
  将 `ecdsa-sha2-nistp384 <base64 公钥>`（不含注释）填入 `SV1_HOST_KEY`。
  Actions 严格核对公钥，不从网络扫描建立信任，并使用校验过的 OpenSSH 客户端执行后量子混合密钥交换。
- 用 root 通过现有管理通道上传审核后的部署脚本、两份专用公钥和官方
  `gh_2.92.0_linux_amd64.tar.gz`。在对应检出目录运行
  `deploy/cd/bootstrap-sv1.sh <deploy.pub> <rehearsal.pub> <gh.tar.gz>`。
  脚本校验 CLI 下载、固定强制命令、安装仅限该接收器的 sudo 规则，并读一次站点健康状态。
  它使用当前的 OpenResty、TLS 和 Node 配置。版本脚本或验证工具变更时通过管理通道更新接收器。
- 轮换时为对应环境生成新的专用 P-384 密钥（`ssh-keygen -t ecdsa -b 384`），先由 root 在相应的
  `/var/lib/sloray-cd-ssh/<账号>/.ssh/authorized_keys` 增加带相同 `restrict,command`
  的新公钥，再更新 GitHub 环境密钥。验证新身份的 `status <run-id>-<attempt>` 后撤掉旧公钥。
  管理 SSH、数据库、R2 和站长密钥留在原有位置。

### 状态、重试与回切

- main CI 某作业失败时，修复后续版本或重跑失败门禁。门禁全绿后自动触发部署。
  成品保留 30 天。若过期，重跑完整 main CI。若相同版本已安装而新构建的摘要不同，
  优先用原制品恢复或批准一个新版本。
- Actions 断开时，安装由 SV1 上的 systemd 继续执行。查看
  `journalctl -u sloray-cd-production-<run-id>-<attempt>`。主机中断后的重试会恢复
  持久化激活记录，再使用同一安装包继续。成功版本的重复请求只检查健康。
- 需要手工回切时，暂停新的发布并由 SV1 管理员执行
  `/usr/local/libexec/sloray-cd/server.py rollback v<已安装版本>`。
  回切使用事务日志、读端兼容检查和原有的双 API 滚动重启。成功后从公网检查首页与就绪状态。
  数据库保留向后兼容的新 schema。定时发布、渲染和 Web 任一健康检查失败时先查对应 journal。
- 渲染器指纹变化后，旧代继续提供公开视图。候选准备成功后每 10 秒进行一次数据库覆盖检查，
  最多等待约 10 分钟。待公开内容覆盖后执行原子切换。超时时恢复上一应用版本，
  已完成的候选结果可随同包重试复用。单实例 Astro 重启仍有短暂中断。

首次演练使用 GitHub 的 `Rehearse SV1 deployment` 检出和打包 `v0.2.0`，借专用身份上传。
它验证来源、摘要、版本及健康状态，并比较演练前后服务的 InvocationID 与 `current/COMMIT`。
当前版本推进后，若需要再次演练，应先同步更新演练工作流和接收端的基线。

## 10. 卸载与彻底清理

卸载会删除数据库、媒体对象和发布目录，**没有回滚**。先按[备份与恢复](backup.md)完成备份，
确认不再需要站内内容，并想清楚域名、对象存储和 GitHub 部署凭据的处置方式。

以下命令假设使用默认路径和 systemd 单元；自定义 `SLORAY_ROOT`、`SLORAY_ETC`、端口或
Nginx 文件名时按实际值替换。使用 SV1 自动部署的主机还要清理发布接收器，见第 7 步。

1. 停止并禁用服务。缺少某个单元时忽略对应错误：

   ```bash
   sudo systemctl disable --now \
     sloray@8080 sloray@8081 sloray-web sloray-worker.timer \
     sloray-worker.service sloray-render.service
   ```

2. 删除 systemd 单元并重载：

   ```bash
   sudo rm -f /etc/systemd/system/sloray@.service \
     /etc/systemd/system/sloray-web.service \
     /etc/systemd/system/sloray-worker.service \
     /etc/systemd/system/sloray-worker.timer \
     /etc/systemd/system/sloray-render.service
   sudo systemctl daemon-reload
   sudo systemctl reset-failed
   ```

3. 移除 Nginx 站点并重载。证书由目标主机自己的 ACME 流程签发，
   按该流程删除对应证书与续期任务；不要让 Nginx 继续代理已删除的上游。

   ```bash
   sudo rm -f /etc/nginx/sites-enabled/sloray /etc/nginx/sites-available/sloray
   sudo nginx -t && sudo systemctl reload nginx
   ```

4. 删除应用与配置。`/srv/sloray/shared/config.json` 与 `/etc/sloray/api.env`
   含密钥和连接串，删除前确认没有其它服务引用：

   ```bash
   sudo rm -rf /srv/sloray /etc/sloray
   ```

5. 删除数据库与角色（不可逆）。角色仍被其它数据库对象引用时先处理引用，不能强删。
   中文检索扩展和 `pg_jieba` 等系统包按主机策略决定是否卸载：

   ```bash
   sudo -u postgres dropdb sloray
   sudo -u postgres psql -v ON_ERROR_STOP=1 -c 'DROP ROLE sloray;'
   ```

6. 清理对象存储与 CDN：删除公开桶与私有桶中的对象，吊销应用使用的 S3 密钥、桶策略
   和 CDN token，并清理缓存规则。只删 CDN 缓存不会删除对象。

7. 清理 GitHub 与发布接收器：在仓库 Settings → Environments 删除 `production` 中
   不再使用的 `SV1_HOST`、`SV1_DEPLOY_KEY`、`SV1_HOST_KEY`；删除 SV1 上的接收账号、
   `authorized_keys` 与 sudoers 规则；吊销不再使用的 OAuth App、PAT 和部署密钥。

8. 删除系统用户。先确认没有进程和文件仍由该用户拥有；用户的 home 就是
   `/srv/sloray`，在第 4 步已经删除：

   ```bash
   sudo pkill -u sloray || true
   sudo userdel sloray
   ```

9. 处理 DNS 与防火墙：移除指向该服务器的域名记录。仅当这台主机专用且不再提供
   其它服务时，才关闭 80/443 并卸载 Nginx、PostgreSQL 等软件包；保留 SSH 管理通道。

10. 保留备份并轮换凭据：备份按保留策略存放，确认不再需要后再删除；
    轮换所有曾存放在该主机上的密钥，避免已经删除的副本仍可访问任何资源。

## Markdown 成品切换

首次安装完成数据库配置、升级全部 API 和 Astro 后，启动 `sloray-render.service`。渲染 worker 可独立重启。安装向导尚未完成时，常驻进程等待数据库配置。准备与切换命令由部署账号在主机上执行，使用与 API 相同的数据库配置。

```bash
render_admin() {
  sudo systemd-run --quiet --wait --pipe --collect \
    --property=User=sloray --property=Group=sloray \
    --property=EnvironmentFile=-/etc/sloray/api.env \
    --setenv=SLORAY_CONFIG_FILE=/srv/sloray/shared/config.json \
    /srv/sloray/current/bin/sloray render "$@" \
    --entry /srv/sloray/current/web/dist/server/render-worker.mjs
}
render_admin prepare
render_admin status
# 核对候选成品、任务完成情况与运行中的读端后执行
render_admin activate
```

启用前检查文章、独立页和评论的成品与原视图一致。候选集缺少公开内容的最新成品时，激活命令会拒绝切换。检查 `journalctl -u sloray-render` 与 `render status` 中的剩余/重试数量；恢复 worker 后继续处理已提交的任务。新旧版本短时共存时保留当前及上一次渲染器的发布目录。回退到尚未支持成品的读端前须让公开任务完成，再执行 `sloray render disable`。该命令会检查公开版本覆盖情况，避免读者提前看到已保存的新稿。

保存后的渲染状态由 API 响应头 `X-Sloray-Render-State` 给出。生成延迟的站点先查看后台 worker 和数据库；需要测连接池时可临时为两个 API 分别开启 `RUST_LOG=warn,sqlx::pool::acquire=trace` 和 JSON 日志，使用 `acquired_after_secs` 统计每次成功借用连接耗时。
