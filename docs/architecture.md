# 架构与实现

Rust（Axum + SeaORM）负责动态页面、API、鉴权和业务。Astro 在构建时生成页面壳和浏览器资产。
目标是在单台 Debian VPS 上原生部署，同时保留横向增加 Axum 实例的能力。
硬性约定见 [AGENTS.md](../AGENTS.md)。历史决策见 [ADR](adr/README.md)。

## 1. 拓扑与权威数据

```text
浏览器 ── HTTPS ── Nginx / OpenResty ── 动态页面与 API ── sloray serve × 2
                         └── 公开静态资源 ── current / previous     │
                                                              Postgres
                                                                  │
                                           sloray worker --once ── 公开媒体桶 / CDN
                                           sloray render-worker ── 私有 Node 渲染器
```

两个 Axum 实例共用 Postgres 会话、限流和配置，无需粘性会话。后台任务由同一个 `sloray` 二进制运行。systemd timer 每次执行 `worker --once`，并重新加载配置。常驻 `render-worker` 驱动随发布包提供的 Node Markdown 渲染器。Axum 使用私有 Node 子进程处理嵌入代码和编辑预览。这些 Node 进程均不运行 HTTP 服务。部署边界见 [ADR-0074](adr/0074-axum-only-and-single-media-bucket.md)。

Postgres 保存文章、修订、评论、用户、会话、上传意图、计数权威记录和 outbox。
浏览器把已处理的 WebP 写入公开桶。API 验证后登记权威清单。公开桶保存权威成品字节，需要单独备份。
搜索向量、聚合计数和缓存可重建。对象删除和 CDN 清理走 outbox。
不要把数据库提交和外部写入当成无法回滚的同步双写。

`serve` 不把文件、会话或队列存到本地盘。唯一可写的部署目录是 `shared/`，存放 `config.json` 和 setup token。新图片在上传者浏览器的内存中处理。发布包自带私有页面壳和渲染入口，不依赖构建机的 node_modules。

## 2. 职责与依赖

| crate | 职责 | 内部依赖 |
|---|---|---|
| config | 分层配置、校验、原子落盘 | 无 |
| store | SeaORM 实体、连接池 | config |
| auth | 密码、数据库会话、Cookie、用户与共享限流 | store |
| setup | token、部署配置合并校验、数据库探测、迁移调用、嵌入的 systemd 单元 | config、auth、migration |
| content | 文章、标签、修订、评论、搜索、计数与到期发布 | store |
| captcha | 评论挑战、评分与共享票据 | 无 |
| media | 上传许可、对象校验、派生、评论头像、清理与 CDN 投递 | config、store |
| web | HTTP 编排、DTO 响应、安装 HTML、日志与服务启动 | 以上各层 |
| migration | PostgreSQL DDL | 无 |
| sloray 根二进制 | CLI 分发 | 各层 |

`routes → 业务 crate → store → Postgres`。store 只描述表。HTTP handler 解析请求、鉴权、调用业务函数并构造响应。所有公开契约使用 DTO，不暴露实体 Model。crate 依赖方向、版本引用和 unsafe 禁令由 `check-crates.py` 强制。Rust 与 Shell 文件每个不超过 500 行。依赖统一由 workspace 管理。

Rust edition 2024，MSRV **1.94.1**（对象存储 SDK 的最低版本）。Node ≥ 22.23.4，pnpm 12.9.1，Postgres ≥ 16。锁文件记录实际构建版本。Rust 网络依赖统一走 rustls。不用 OpenSSL/native-tls，也没有 git 或 `*` 依赖。宿主 Nginx 的 TLS 实现不受 Rust crate 禁用策略约束。

## 3. 数据模型与一致性

原始 12 张业务表不改历史迁移。新增 expand 迁移增加 `privacy_secrets`、`request_limits`、`search_settings`、`media_uploads`。另一条 expand 迁移增加独立 `pages` 表。第六条 expand 迁移增加主题库与启用快照。第七条 expand 迁移增加站点标识。第八条 expand 迁移为 pages 增加受控 dock_icon 列。至此合计 20 张业务表，加 `seaql_migrations` 为 21 张表。
第九条为数据保留迁移，仅裁剪各文章第五版之后的修订，不改变表结构。
第十条 expand 迁移为文章和页面增加私有编辑备注，并在主题库与启用快照中增加手机 Dock 分组。
第十一条 expand 迁移为独立页面增加可重建的全文检索字段和 GIN 索引。
第十二条 expand 迁移增加浏览器成品清单和媒体库索引。第十三条追加评论讨论串、引用关系和 OAuth 与验证码状态。第十四条为评论增加发表时的本站账号角色。第十五条增加仅用于 Cravatar 的邮箱摘要。第十六条增加站点审核规则和评论提交时的判定记录。第十七条增加评论个人网站字段。
第十八条为标签增加可选链接名，并登记原地址和历次改址。第十九条为标签检索建立前缀索引，统一公开文章标签视图与共现分值计算。
第二十条为文章增加来源、原作署名、许可条款和版本，详见 [ADR-0065](adr/0065-post-attribution-and-licenses.md)。第二十一条增加页面设计与页面修订。第二十二条增加友链申请。第二十三条为主题及启用快照增加页脚链接。第二十四条登记唯一站长与头像设置。含迁移记录共 32 张表。

| 数据 | 实现 |
|---|---|
| users / sessions / site_account | 站长绑定唯一可登录的管理员，历史账号保留署名。密码使用 Argon2id，会话只存 token 哈希，改密撤销全部会话。见 [ADR-0067](adr/0067-single-site-account.md) |
| posts / post_revisions | UUIDv7。版本条件更新。无变更提交保持版本与更新时间。保存与修订裁剪在同一事务。每篇保留最近五版（含当前保存版本）。文章删除为软删除 |
| themes / theme_settings | 管理员主题库与独立发布快照、乐观版本、恢复默认和 outbox purge（ADR-0020） |
| site_identity | 站点名称/Favicon、独立内容设置、乐观版本与 outbox purge（ADR-0021） |
| pages / page_revisions | 管理员维护正文、区块编排、样式与导航。使用乐观版本、前五个历史快照及软删除 |
| friend_requests | 访客按公开页面提交友链，管理员核对版本后在同一事务内收录到指定分组并记录审核结果 |
| tags / tag_links / post_tags | 标签保留原始标识和展示名。链接登记表保存每个地址的唯一归属。标签网络和搜索关联度由公开文章的标签关系计算 |
| comments / comment_quotes | 每条评论独立审核，稳定讨论串与有序引用，逐条保存邮箱认证快照 |
| comment_moderation_policy | 站点自动放行规则与乐观版本，仅站长可编辑 |
| comment_oauth_flows / comment_readers | 一次性 OAuth state 与短期读者会话 |
| comment_challenges / comment_tickets | 两个实例共享的短期验证状态，票据与评论在同一事务核销 |
| post_view_daily / likes | 复合唯一键作为去重权威。相应聚合计数与记录在同一事务更新 |
| post_stats | 派生聚合，`rebuild-stats` 可从明细重建 |
| media / media_upload_manifests | 到期上传许可、成品档位及 SHA-256、登记幂等 |
| media_uploads | 旧原图上传许可，供双桶部署升级时使用 |
| outbox | 投递状态、尝试次数、下次可执行时间。处理成功记录保留 30 天 |
| search_settings / posts.search_* | 已安装中文扩展或应用分词，权威文本变更会使旧应用分词失效 |
| request_limits / privacy_secrets | 数据库固定窗口原子限流。随机盐脱敏，多个 API 共享配额 |

所有时间存 `timestamptz`。数据库和服务器用 UTC，后台定时输入与页面展示使用北京时间。公开文章必须是 published、未删除且发布时间已到。查询和 ETag 判断都先重新验证可见性。文章撤回后，不能靠旧 ETag 取得 304。

定时发布每批最多 100 条，使用 `FOR UPDATE SKIP LOCKED`，版本只增加一次。媒体和 outbox 每次最多 20 条任务，同样用行锁避开其他 worker。失败时指数退避，上限 900 秒。外部操作要求幂等。数据库提交失败时可以重做，但不承诺跨存储 exactly-once。

## 4. 功能与公开契约

文章列表、标签、修订、评论和搜索采用 keyset 游标。默认 20 条，最多 50 条，游标绑定筛选范围。全站搜索合并文章和独立页面，按匹配层级和相关分值排序，再以时间、ID 和类型确定同分顺序。搜索还返回可访问的关联标签。游标绑定查询、检索引擎和配置，详见[检索设计](search.md)。更新排序键时，不能承诺跨多次查询的快照一致性。旧版用户列表接口只返回站长本人。媒体选择器每页 48 张，使用创建时间和 ID 排序。修订面板固定显示最近五版相对上一版的差异。最早保留版本没有更早的比较基线。正文重置只作用于当前编辑区，并提供一次撤销。保存成功后刷新历史，参见 ADR-0027。

后台提供登录、文章草稿/发布/定时发布、Markdown 分栏预览、修订查看、站长头像与密码设置、独立页面管理、评论审核、成品上传、媒体库复用、摄影相册、封面选择、媒体删除和运行时设置。访客导航不显示写作入口。直接访问 `/login` 登录后显示管理后台，后台向站长提供管理导航。普通页面从 Postgres 读取。管理员可以发布到根路径，并选择导航显示与顺序。系统路径保留。独立页面的编排、整页预览、小组件的执行环境和友链审核事务见 [ADR-0066](adr/0066-composable-pages-and-friend-requests.md)。默认 `/about` 在迁移时从静态内容转为可编辑页面。发布、撤回和改址无需重新构建。管理员可以继续编辑历史作者的文章，并审核文章下的评论。并发编辑提交旧版本时返回 409，前端提示保留当前内容再重新加载。

公开文章使用平铺评论列表和可单独访问的讨论串。新评论使用独立 Markdown 白名单，图片只展示替代文本，旧评论沿用纯文本。访客验证和 GitHub 邮箱认证的边界见 [ADR-0055](adr/0055-comment-threads-and-email-proof.md)、[ADR-0056](adr/0056-native-comment-captcha.md) 与 [ADR-0057](adr/0057-invisible-comments-and-site-accounts.md)。文章 Markdown 正文经 `rehype-sanitize` 清洗。内部标题从 h2 起，文章页只有一个 h1。文章、独立页面与需登录/CSRF 的 `/admin/preview` 使用同一服务端渲染流程。预览不存正文。浏览按 UTC 日、文章与脱敏 IP + 有界 User-Agent 去重，避免长期访客 Cookie。这不是精确的独立访客统计：相同 NAT 与浏览器可能合并。点赞需要登录。用户/文章唯一键保证重复添加和取消幂等。

`sloray openapi` 与 `/api/v1/openapi.json` 生成相同契约，保存于 `docs/api/openapi.json`。`openapi-typescript` 生成 `web/src/lib/schema.ts`，客户端封装放在 `api.ts`。CI 检查生成漂移、引用、operationId 唯一性和相对 PR 基线的兼容性。这些检查包括路径参数、请求/响应引用与认证要求的变化。错误信封固定为 `{"error":{"code":"...","message":"..."}}`。解析拒绝也遵守它。内部错误不对客户端泄漏 SQL、连接串或凭据。

## 5. SSR、导航与缓存

浏览器使用同源 `/api/v1/*`。Nginx 把动态页面和 API 转发到回环地址。连接失败或返回 502/503/504 时，只读请求可切换到其他上游，不重放已发送的写请求。设置页由 Axum 处理。本地开发无需额外 Nginx。

ClientRouter 管理局部导航、历史与焦点。交互绑定到 `astro:page-load`，并用 DOM 标志防止重复监听。后台链接关闭预取，安装和登录等独立页面使用完整导航。文章和页面编辑器在进入及离开时使用局部导航和正文聚焦动画。点击链接、提交搜索及历史前进后退前确认未保存内容。取消保留正文、预览和当前历史位置。刷新和关闭标签继续使用浏览器的未保存检查。后台设置与其他后台页共用会话、持久 Dock/Tab、表单增强和 Toast。JSON 与 HTML 表单共用配置保存逻辑。安装和救急 HTML 保持独立，见[设置绑定](settings.md)。

公开文章、页面和评论从 Postgres 的当前公开快照读取，Axum 加载已生成的片段和目录，并对媒体占位解析当前可用变体。后台编辑器可读取最新保存的原文。成品切换与公开快照见[持久化 Markdown 渲染](adr/0068-persisted-markdown.md)。

文章 JSON 与 HTML 是不同表示，分别计算 ETag。HTML ETag 包含最终渲染结果。因此评论、作者名、封面、模板和静态资源变化后，不会继续命中旧 HTML。正文页使用 `public, no-cache` 与 `Vary: Cookie`，必须重新验证。

公开读取型页面（首页、文章、独立页面、标签目录与详情、搜索）对**匿名请求**返回 `public, no-cache`、覆盖最终字节的强 `ETag` 与 `Vary: Cookie, Accept-Encoding`，`If-None-Match` 命中返回 `304`。它们由进程内缓存直接供给，缓存键是 `content_epoch`（见 [ADR-0075](adr/0075-content-epoch-page-cache.md)）：任何影响公开 HTML 的写入都会让纪元加一，各实例经 `LISTEN/NOTIFY` 立刻作废全部条目。带会话 Cookie 的请求不入共享缓存，返回 `private, no-store`，因此管理员导航与编辑入口不会发给别人。后台、探针、错误与降级状态使用 `no-store`。Nginx 不配置动态代理缓存；共享缓存若启用，靠 `no-cache` 强制回源验证，不需要 purge 也不会发过期页面。只有真实 `_astro` 静态资源长期缓存。

文章发布/编辑/撤回/删除和评论审核写入 `cdn.purge` outbox。当前动态页面仍要求 CDN 尊重 no-store/no-cache，不能自行设置“Cache Everything”。设置 Cloudflare zone/token 后，worker 按 URL 清理，失败时保留任务并退避。公开 WebP 启用清理时可以用 immutable，未启用清理时用 no-cache。媒体删除先在 API 立即隐藏并移除封面，再异步删除对象和清理 CDN，失败可以重试。

Axum 从运行时配置读取站点地址，用于 canonical、RSS、sitemap 与 JSON-LD。404 使用独立错误视图，也动态读取站点地址和站点标识。

## 6. 安全与配置

Cookie 为 HttpOnly、SameSite=Lax，站点使用 HTTPS 时加 Secure。JSON 写请求与 HTML 管理表单都校验 double-submit CSRF，安装依赖一次性 token。登录、评论、浏览、点赞、修改密码和媒体写入分别限流。数据库不可达时失败关闭。Axum 只从回环代理连接信任代理提供的客户端 IP 与协议。Nginx 必须覆盖客户端同名头，保留实际 Host 并清除客户端转发的 Host/Port。域名可以在运行时修改，无需重建前端域名白名单。

密码计算和成品验证使用阻塞线程。后台浏览器接受 PNG、JPEG 和 WebP 输入，限制为 10 MiB、10000 px 边长和 3200 万像素。服务器登记前验证公开桶中 WebP 的字节、尺寸和校验和。旧私有桶只在兼容期配置。成品公开时机和升级步骤见 [媒体手册](media.md)。

配置顺序为默认值 → JSON → 环境变量。验证和磁盘原子写入成功后，才切换配置与连接池。JSON 和 token 文件为 0600，共享目录为 0700。秘密不回显，也不入库。另一个实例每 2 秒读取配置，自己的监听端口不会被共享配置覆盖。未配置或暂时无法连接数据库时，serve 可以启动。损坏的 JSON 是启动错误，需要先保留副本，再修复文件。token CLI 可以独立于损坏的配置执行。

## 7. 部署、回滚与恢复

[部署手册](deployment.md) 描述 Debian 初始化、Nginx TLS、版本目录与 systemd。构建使用锁文件。原子切换 current 之前，校验版本与 SHA-256，拒绝覆盖现有版本。构建和激活分别有锁，拒绝路径穿越、保留目录删除及覆盖未提交源码。激活时先保存旧单元，然后停止 worker、迁移、逐个重启 API、重启 Web，最后恢复 timer。失败时恢复旧 symlink 与服务单元。首次无配置时检查 healthz，已配置时检查 readyz。

迁移使用事务级咨询锁，serve 不在每次启动时执行迁移。回滚二进制不回滚 schema。必须按 expand → 切换 → 下一版本 contract 的顺序进行。生产不能用 fresh 或 down 做发布回滚。Web 单实例重启有短暂的失败窗口。Nginx 被动切换也不保证所有写请求零失败。

逻辑备份带 SHA-256。配置远端时，只有上传成功才清理旧备份。`pg_restore --list` 只检查目录，恢复演练比较全部业务表。PITR 另需物理基础备份和完整连续的 WAL。隔离演练验证恢复目标前保留、目标后丢弃。操作边界与季度演练见 [backup.md](backup.md)。

## 8. 里程碑与验证

| 阶段 | 内容 | 状态 |
|---|---|---|
| M0 | 分层、配置、日志、错误、探针、迁移、Astro、Nginx/systemd/CI | 已实现 |
| M1 | 内容读路径、契约、SSR、SEO、缓存重验证与 purge 投递 | 已实现 |
| M2 | 登录、后台写作、修订、乐观锁、直传与派生图 | 已实现 |
| M3 | 评论审核、引用讨论串、访客验证、邮箱认证与限流 | 已实现 |
| M4 | 中文 FTS、触发器、GIN、SearchIndex 接缝与重建 | 已实现 |
| M5 | 浏览去重、幂等点赞与聚合重建 | 已实现 |
| M6 | 备份/PITR 演练、搜索压测、浏览器 a11y/SEO 与 purge 重试检查 | 已实现并完成本地验证，记录见 verification.md |

测试分为 Rust 单元/HTTP 测试、真实 PG 集成、真实 Chromium 交互与 axe、真实 Nginx 路径分流，以及隔离的发布/回滚与备份恢复。CI 使用 PostgreSQL 18 与匹配版本的客户端，另有隔离的 PITR job。实际本地执行的版本、输出与外部环境限制见 [验证记录](verification.md)。

明确不做微服务、消息中间件、K8s、Redis、独立搜索引擎或 API 本地文件存储。没有在真实 Debian VPS、线上 R2/Cloudflare 或远程 GitHub Actions 上执行的验证，不能由本地通过来推断。原生扩展兼容性依赖宿主。应用分词是可用的无扩展退路。

主题包、原生交互组件与服务端群岛的边界见 [ADR-0020](adr/0020-data-themes-and-astro-islands.md) 和 [主题手册](themes.md)。

响应式 Dock、首页线性区块与可刷新组件域见 [ADR-0021](adr/0021-responsive-dock-and-home-composition.md)。
纯图标 Dock、SSR 随动目录与主题背景参数见 [ADR-0022](adr/0022-icon-dock-following-toc-and-background.md)。

页面上下文 Dock 与弹窗架构见 [ADR-0023](adr/0023-contextual-dock-and-action-dialogs.md)。
SSR 负责提供资源身份与可见操作。持久 Dock 以稳定动作键同步新页面，并保留原有按钮节点与动画。
搜索在 Dock 展开非模态输入框。桌面为横向胶囊，手机位于主栏上方。桌面图标以 Dock 按钮未缩放的中心对齐。
文内查找显示匹配数并高亮正文。上一处与下一处沿用目录跳转的失焦、定位与聚焦。全站搜索的行为见 [检索设计](search.md)。
评论使用原生 dialog，与媒体选择器共用上移、聚焦和遮罩淡入动效，见 [ADR-0046](adr/0046-shared-modal-motion.md)。文章主要操作与后台编辑主要操作集中于 Dock。
异步统计/点赞通过页面代次隔离。旧文章结果不能覆盖新文章状态。业务权限、审核、CSRF 与版本锁继续由 Rust 执行。
Dock 连续排列与操作集增减形变见 [ADR-0031](adr/0031-continuous-dock-and-mobile-side-rail.md)。
手机固定底栏、分阶段额外侧栏及快速模糊退出见 [ADR-0032](adr/0032-anchored-mobile-dock-and-blur-dissolve.md)。
手机展开偏好在切页、刷新和断点往返时恢复。设置页的统一前端模型见 [ADR-0033](adr/0033-shared-settings-frontend-and-dock-preference.md)。
背景表面与按钮分别过渡，退出副本只参与绘制。手机常用图标原位保留，额外选项在右侧滚动时仍可直接收起。

MD3 切页和图片内容属性见 [ADR-0024](adr/0024-material-motion-and-content-image-dimensions.md)。
图片宽高在 body_md 中保存，并随修订保留。两者共用 Markdown AST 解析属性。清洗后，控件按原始比例预留空间。
浏览器在保存前读取外部图片缺失的尺寸，SSR 不访问任意图片 URL。图片解码只改变绘制状态。切页内容使用原位模糊与透明度。

后台持久导航与统一操作通知见 [ADR-0025](adr/0025-persistent-admin-chrome-and-operation-toasts.md)。
Tab 位于正文动效之外。文章进度轨道透明，独立页面不渲染进度。
各页面共享原生 Toast。完整导航后的反馈只使用一次性浏览器消息。
图片保存优先读取媒体元数据。单张远端图片尺寸失败不阻断保存，并以警告 Toast 提醒补全。

切页绘制按 [ADR-0026](adr/0026-sequential-live-content-motion.md) 使用真实正文。加载成功后先淡出，再由 ClientRouter 替换正文并淡入，使用 MD3 曲线且无缩放。
节奏按 [ADR-0034](adr/0034-fast-standard-navigation-motion.md) 保留 100ms 退出加 200ms 进入。
按 [ADR-0035](adr/0035-smooth-page-focus-motion.md) 使用原位失焦/聚焦，前进与返回均无位移。入场以缓起步与 8px 模糊聚焦连续交接，进入动画从绘制帧开始。
`main` 维持自然布局。`#page-content` 单独聚焦，持久 `#page-surface` 承载空背景绘制层。
按 [ADR-0036](adr/0036-synchronized-surface-and-focus.md)，背景与新内容聚焦共用起始时间和 200ms 结束时间。宽度或高度的双向倍率超过 2 时，背景在固定的旧、新尺寸之间交叉淡化。其余变化保持可见并形变。
动态群岛从当前绘制状态衔接，只使用剩余时间。连续导航保留当前各层的透明度，不挤压、不缩放文字。
时长读取 CSS token，并兼容秒与毫秒单位。取消导航时同时清理等待帧及动画，并恢复正文原有滤镜。
before-swap 跳过浏览器快照，动态群岛按实际布局绘制。动画以 both 保持交接端点。
中止导航和减少动态效果会恢复可见样式。旧导航回调不能取消新导航的动画。
按 [ADR-0040](adr/0040-scroll-and-editor-controls.md)，滚轮步进、正文锚点、返回顶部与编辑器高亮使用共享 Material 3 Motion Token。
按 [ADR-0044](adr/0044-instant-chapter-navigation.md)，点击目录后，在正文失焦与聚焦之间直接定位标题。
