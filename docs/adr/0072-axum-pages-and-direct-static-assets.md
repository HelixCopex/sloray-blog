# ADR-0072 — Axum 页面与 OpenResty 静态直出

状态：提议，分阶段验证。迁移完成前，现有 Astro SSR 路径继续受支持。

双模式部署已由 [ADR-0074](0074-axum-only-and-single-media-bucket.md) 取代。
运行时保留私有 Node 渲染与转译子进程的部分由 [ADR-0076](0076-rust-renderer-to-remove-node.md) 取代（迁移完成后移除）。

## 背景

SV1 原来把页面和编译后的 `/_astro/` 资源都转发给 Astro 的常驻 Node 服务。静态资源已经在签名发布包中，无需 Node 读取并转发。动态页面仍需要完整首屏 HTML、真实状态码和运行时站点设置。单纯导出静态站点无法保留这些语义。

维护者希望不再运行独立的 Astro HTTP 服务，同时保留当前界面、编辑流程和 Markdown 生成能力。这不是将页面业务迁入 OpenResty，也不要求本阶段改写现有 Markdown 渲染器。

## 拟议决定

1. OpenResty 直接提供经过签名发布流程交付的公开构建资源。不把整个发布目录设成站点根目录。内容哈希 URL 继续长缓存，缺失文件返回真实 404。验证前滚和回滚时旧页面引用的资源仍可获取。
2. Axum 接管动态 HTTP 表示，业务规则继续位于相应 crate。先迁 RSS 和 sitemap，用相同的公开投影验证新旧输出，再验证一个完整公开页面。之后覆盖其余公开页和后台，保留 URL、会话、原生表单、CSRF、主题、导航及缓存语义。
3. Postgres 仍是权威源。Rust 页面复用现有公开快照及 Markdown 成品，不新增持久化静态 HTML 数据源。Astro 可继续在构建期间提供前端产物，现有 Markdown worker 仍可执行发布包中的 Node 渲染器。
4. 按路由切换并保留旧签名包、系统服务和代理配置作为回滚点。直到有完整的无 Astro HTTP 服务升级、浏览器回归和回滚记录，才移除 `sloray-web.service`。保持版本与签名发布流程不变，版本号由维护者决定。

## 验收

- 静态资源字节与发布包一致，存在资源与缺失资源的缓存规则不同，源代码和非公开文件不可从静态路径读取。
- RSS、sitemap、canonical、真实 404、重定向、发布/撤回、304 和管理员页面的私有响应符合现有契约。
- 同一数据下对比桌面与手机上的页面、键盘操作、前进后退、主题与编辑器，包含有脚本和无脚本的适用路径。
- 在隔离环境移除端口 4321 的依赖后验证 API 探针、页面、渲染 worker 和使用旧发布包的回滚。

若以上验证完成，本决定将部分取代 ADR-0001、ADR-0003 和 ADR-0013 中有关独立 Astro Web 服务的约定，不改变 ADR-0068 的公开快照和渲染 worker 边界。

## 过渡期验证入口

Astro 在构建时生成页面外壳和客户端资源。外壳从静态目录移到 `web/dist/server/native-shell`，不经静态路由公开。Rust 在启动时验证占位符集合，按 HTML、URL、CSS 或已校验成品的上下文填充。

隔离验证时，可在 API 环境按路由设置 `SLORAY_NATIVE_404_TEMPLATE`（指向 `404.html`）、`SLORAY_NATIVE_TAGS_TEMPLATE_DIR`、`SLORAY_NATIVE_TAG_DETAIL_TEMPLATE_DIR`、`SLORAY_NATIVE_SEARCH_TEMPLATE_DIR`、`SLORAY_NATIVE_ARTICLE_TEMPLATE_DIR` 及 `SLORAY_NATIVE_STANDALONE_TEMPLATE_DIR`（目录值都指向 `native-shell`）。不设置则维持原应用路由。代理模板尚不将这些 HTML 路由切到 Axum。缺少持久化成品或嵌入式区块无法交给受信转译子进程时，原生候选返回无缓存的明确交接状态，不将 Markdown 原稿直接发送到页面，也不复用过期成品。嵌入式代码继续在 iframe 中执行，见 [ADR-0073](0073-embed-compiler-without-astro-http.md)。正式切换前必须验证代理交接与回滚。

同一目录也可配置 `SLORAY_NATIVE_HOME_TEMPLATE_DIR`（首页及 `/fragments/widgets`）和 `SLORAY_NATIVE_THEME_TEMPLATE_DIR`（仅 `/admin/themes/workbench` 片段，不接管后台外页）。标签和倒计时继续随首页 HTML 返回。便笺和留言的加载请求走既有同源片段地址。主题工作台每次读取片段都独立校验管理员会话，片段不进入共享缓存。

后台文章列表和主题外页分别通过 `SLORAY_NATIVE_ADMIN_POSTS_TEMPLATE_DIR` 和 `SLORAY_NATIVE_ADMIN_THEMES_TEMPLATE_DIR` 试运行。文章列表只接管读取，不改变新建、编辑或发布路由。主题外页与工作台片段各自鉴权，不把主题库数据写进外页。后台外壳保留内置配色、已启用主题的 Dock 分组和跨页保留的标签栏。

媒体管理外页使用 `SLORAY_NATIVE_ADMIN_MEDIA_TEMPLATE_DIR`。它仅提供通过会话检查的 HTML 外壳，浏览器仍使用原同源媒体 API 读取列表、请求上传许可和提交删除。上传和删除的授权边界没有迁到页面模板。

站点设置使用 `SLORAY_NATIVE_ADMIN_SETTINGS_TEMPLATE_DIR`，同时接管旧的 `/admin/settings/site` 地址。原生表单继续使用同源 CSRF 校验，站点标识继续按版本检查，运行配置仍先探测再原子切换。模板只接收公开字段、数据库脱敏地址和密钥配置状态，提交失败也不回填密钥。未启用时保留 API 回环端口的救急表单。

`SLORAY_NATIVE_POST_EDITOR_TEMPLATE_DIR` 接管文章新建、已有文章的编辑文档和编辑过程中的 `/admin/preview`。确认会话后才读取草稿和最近的修订。首次与实时预览均通过发布包里的私有子进程复用原 Markdown 渲染流程，保留分栏联动所需的源位置、图片信息和 Mermaid 测量请求。实时预览在读取有大小上限的请求体前校验会话与 CSRF，不持久化正文或缓存响应。未启用时保留旧 Astro 路径，保存和发布继续走原版 JSON API。

`SLORAY_NATIVE_PAGE_EDITOR_TEMPLATE_DIR` 接管独立页面新建与已有页面编辑。管理员鉴权前不读取草稿。使用与旧编辑器相同的区块模板、导航图标与编辑脚本，保存和修订仍走原 JSON API。嵌入区块的源代码在编辑器里只作为转义后的表单文本。

`SLORAY_NATIVE_PAGE_PREVIEW_TEMPLATE_DIR` 接管 `/admin/pages/preview`。沿用浏览器的 multipart 表单、管理员会话和 CSRF 校验。预览只读取本次提交，复用公开独立页的区块结构，不保存草稿或生成持久化成品，并始终返回 `private, no-store` 与 `X-Robots-Tag: noindex`。预览的友链申请不可提交，嵌入代码仍只在原有 iframe 沙箱内执行。

`SLORAY_NATIVE_IMAGE_SOURCE=1` 接管 `/admin/image-source`。沿用 [ADR-0049](0049-cross-origin-article-thumbnails.md) 的同源读取边界。每一跳只连接校验过的公网地址，不使用环境代理、不转发凭据，并保留单进程最多四个并发、总超时 20 秒、最多四次重定向和 16 MiB 流式上限。返回格式按位图签名确定，响应不缓存。

整站演练使用 `SLORAY_NATIVE_WEB_DIR` 指定同一发布包内的 `web/dist/server/native-shell`。设置后一次加载全部已迁路由，同名路由的独立环境变量不再参与选择。缺少壳或私有预览编译器入口时启动失败。保留单路由环境变量以支持逐路由对照。候选代理 `deploy/nginx/sloray-native.conf` 不连 Astro HTTP，动态请求都转给 API。除了 `_astro`，它只直出站点图标、固定的验证码脚本和许可文本。

切换期由主机预装 `deploy/nginx/sloray-transition.conf`。签名包提供 `native-v1` 配置，主机显式启用后，CD 才允许在 API 和公开成品就绪时切换代理，并停用常驻 Astro。激活记录包含旧代理模式和 Web 单元状态，失败或中断可按同一事务回退。操作见[原生 Web 发布切换与回滚](../native-web-cutover.md)。生产代理和主机配置没有随源码改动自动改变。

整站原生模式保留原 Astro 页面 URL 的单个尾斜杠兼容，页面仍输出无尾斜杠的规范地址。兼容处理发生在 Axum 路由匹配前，保留方法、请求体和查询参数，不重放表单，也不改变 `/api`、探针或原生登录路由。接到过流量的候选版本即使验收失败，其哈希资源也作为 `previous` 保留；切换前失败仍恢复此前的 `previous`。
