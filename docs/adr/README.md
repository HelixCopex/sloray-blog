# 架构决策记录（ADR）

每一条都记录**当时为什么这么选**。改了主意就新写一条 ADR，并在旧的上标
`Superseded by ADR-XXXX`。不要直接改历史。

| 编号 | 决策 | 状态 |
|---|---|---|
| [0001](0001-two-deployables.md) | 只保留两个可部署单元，不拆微服务 | 已接受 |
| [0002](0002-same-origin-routing.md) | 单域名 + 反向代理路径分流，而不是跨域 CORS | 已接受 |
| [0003](0003-ssr-with-http-caching.md) | 文章页走 SSR + HTTP 缓存，而不是发布即重建 | 已接受 |
| [0004](0004-clientrouter-over-pjax.md) | 局部导航用 Astro ClientRouter，不手写 pjax | 已接受 |
| [0005](0005-postgres-single-source-of-truth.md) | Postgres 唯一权威源，派生数据必须可重建 | 已接受 |
| [0006](0006-raw-pg-ddl-migrations.md) | 迁移用原生 Postgres DDL，且与 API 启动解耦 | 已接受 |
| [0007](0007-database-sessions.md) | 会话存数据库表，而不是 JWT | 已接受 |
| [0008](0008-no-redis-yet.md) | 暂不引入 Redis，并写明触发条件 | 已接受 |
| [0009](0009-postgres-fts-over-meilisearch.md) | 中文检索用 Postgres FTS + pg_jieba，不上 Meilisearch | 已接受 |
| [0010](0010-object-storage-presigned-upload.md) | 媒体用对象存储 + 浏览器预签名直传 | 已接受 |
| [0011](0011-build-on-vps.md) | 在 VPS 上编译部署，CI 只做质量门 | 已接受 |
| [0012](0012-setup-wizard-and-single-binary.md) | Web 安装向导 + 单一二进制 + 内置 systemd 单元 | 已接受 |
| [0013](0013-nginx-reverse-proxy.md) | 目标部署使用 Nginx，同源分流与被动故障切换 | 已接受 |
| [0014](0014-content-contract-and-ssr-build.md) | 内容业务边界、接口契约、SSR 依赖打包与缓存重验证 | 已接受 |
| [0015](0015-background-work-and-shared-limits.md) | 数据库共享限流与单二进制后台任务 | 评论展示由 ADR-0055 取代 |
| [0016](0016-search-extension-fallback.md) | 中文扩展探测与应用分词兜底 | 已接受 |
| [0017](0017-media-pipeline.md) | 媒体流水线与可恢复对象操作 | 已接受 |
| [0018](0018-private-and-public-media-buckets.md) | 原图与公开派生图使用不同 bucket | 已接受 |
| [0019](0019-linear-history-and-dev-releases.md) | 全部分支线性历史，dev 开发与维护者批准后的 main 快进发布 | 已接受 |

| [0020](0020-data-themes-and-astro-islands.md) | JSON＋CSS 数据主题、Material 3 与 Astro 原生群岛 | 已接受 |
| [0021](0021-responsive-dock-and-home-composition.md) | 响应式 Dock、可编排首页群岛与数据库站点标识 | 已接受 |
| [0022](0022-icon-dock-following-toc-and-background.md) | 纯图标 Dock、响应式随动目录与可配置背景 | 已接受 |

| [0023](0023-contextual-dock-and-action-dialogs.md) | 页面上下文 Dock、动作弹窗与持久切页 | 评论引用交互由 ADR-0055 取代 |
| [0024](0024-material-motion-and-content-image-dimensions.md) | MD3 滑移淡入淡出、Dock 新动作与正文图片尺寸/聚焦加载 | 已接受 |
| [0025](0025-persistent-admin-chrome-and-operation-toasts.md) | 后台持久 Tab、固定快照比例、图片保存退路与统一 Toast | 已接受 |
| [0026](0026-sequential-live-content-motion.md) | 正文串行退出/进入、跳过快照与过渡中间帧验证 | 已接受 |
| [0027](0027-five-revision-retention-and-editor-restore.md) | 五版本修订保留、相邻差异与编辑区正文恢复 | 已接受 |
| [0028](0028-browser-mermaid-diagrams.md) | Mermaid 源码回退、按需加载与浏览器沙盒内绘图 | 已接受 |
| [0029](0029-server-rendered-mathml.md) | 正文公式的服务端 MathML 渲染与移动端排版 | 已接受 |
| [0030](0030-diagram-frames-and-online-code-font.md) | 图表稳定占位、展开动效与在线代码字体 | 第 3 项由 ADR-0071 取代 |
| [0031](0031-continuous-dock-and-mobile-side-rail.md) | 连续 Dock、手机侧边竖列与操作集形变 | 已接受 |
| [0032](0032-anchored-mobile-dock-and-blur-dissolve.md) | 固定手机底栏入口、独立侧栏与快速模糊溶解 | 已接受 |
| [0033](0033-shared-settings-frontend-and-dock-preference.md) | 设置页统一前端绑定与手机侧栏展开偏好 | 已接受 |
| [0034](0034-fast-standard-navigation-motion.md) | 工具型切页标准曲线、300ms 串行交接与 24px 位移 | 已接受 |
| [0035](0035-smooth-page-focus-motion.md) | 正文原位 8px 聚焦、缓起步与持久衬底尺寸形变 | 已接受 |
| [0036](0036-synchronized-surface-and-focus.md) | 衬底/聚焦共用时间线、剩余时长衔接与大尺寸交叉淡化 | 已接受 |
| [0037](0037-unchanged-post-saves.md) | 无变更文章保存保持当前版本 | 已接受 |
| [0038](0038-article-source-copy.md) | 正文源码复制按钮替代 Mermaid 源码折叠区 | 已接受 |
| [0039](0039-dock-search-and-comment-transform.md) | Dock 轻量搜索、评论形变与 Standard 收回动效 | 评论动效由 ADR-0046 取代 |
| [0040](0040-scroll-and-editor-controls.md) | 平滑滚动、编辑区沉浸模式与手机 Dock 分组 | 已接受 |
| [0041](0041-configurable-dock-and-immersive-motion.md) | 每个 Dock 按钮可配置、桌面胶囊分组与沉浸编辑过渡 | 已接受 |
| [0042](0042-editor-spatial-spring.md) | 编辑器采用 Material 3 空间弹簧 | 已接受 |
| [0043](0043-immersive-rail-and-overlay-scrollbars.md) | 沉浸侧栏、媒体弹窗和覆盖式滚动条 | 已接受 |
| [0044](0044-instant-chapter-navigation.md) | 目录在失焦与聚焦之间直接定位 | 已接受 |
| [0045](0045-overlay-scrollbars-through-navigation.md) | 切页期间保持覆盖式滚动条 | 已接受 |
| [0046](0046-shared-modal-motion.md) | 评论框和媒体选择器共用模态动效 | 已接受 |
| [0047](0047-content-image-placeholder-colors.md) | 正文图片占位色随 Markdown 保存 | 已接受 |
| [0048](0048-deferred-article-image-originals.md) | 超大正文图片在灯箱展开后加载原图 | 已接受，入场曲线见 0062 |
| [0049](0049-cross-origin-article-thumbnails.md) | 保存正文时读取跨域原图生成缩略图 | 已接受 |
| [0050](0050-explicit-article-thumbnails.md) | 在编辑器中显式生成正文图片缩略图 | 已接受 |
| [0051](0051-inline-article-thumbnails.md) | 在图片 Markdown 后提供单图缩略图操作 | 已接受 |
| [0052](0052-explicit-lightbox-gestures.md) | 灯箱的缩放与平移由访客显式开启 | 已接受 |
| [0053](0053-mermaid-placeholder-dimensions.md) | 从 Mermaid 成图计算占位尺寸 | 已接受 |
| [0054](0054-browser-rendered-media-and-galleries.md) | 摄影成品直传与 Markdown 相册 | 已接受 |
| [0055](0055-comment-threads-and-email-proof.md) | 引用讨论串、受限 Markdown 与邮箱所有权标记 | 已接受 |
| [0056](0056-native-comment-captcha.md) | Axum 内验证 FCaptcha 评论复选框 | 已接受 |
| [0057](0057-invisible-comments-and-site-accounts.md) | 访客无感验证与本站账号直接发布 | 已接受 |
| [0058](0058-domestic-comment-avatars.md) | 评论头像的国内回退顺序与昵称认证标记 | 已接受 |
| [0059](0059-comment-moderation-policy.md) | 可调的新评论自动放行规则及提交时判定记录 | 已接受 |
| [0060](0060-guest-comment-step-up.md) | 访客无感验证按需补验 | 已接受 |
| [0061](0061-comment-personal-websites.md) | 评论头像上的个人网站与审核计数 | 已接受 |
| [0062](0062-lightbox-spring-motion.md) | 图片灯箱使用临界阻尼曲线 | 已接受 |
| [0063](0063-server-rendered-tag-network.md) | 首页同步渲染标签关联网络并提供分页目录 | 已接受 |
| [0064](0064-cooccurrence-topic-groups.md) | 按共现主题分组浏览同级标签 | 已接受 |
| [0065](0065-post-attribution-and-licenses.md) | 按文章保存作品来源、署名与 CC 协议版本 | 已接受 |
| [0066](0066-composable-pages-and-friend-requests.md) | 独立页面区块、隔离小组件与友链审核 | 已接受 |
| [0067](0067-single-site-account.md) | 唯一可登录的站长账号与历史署名保留 | 已接受 |
| [0068](0068-persisted-markdown.md) | 保存时生成 Markdown，按公开版本读取成品 | 已接受 |
| [0069](0069-ci-built-releases-for-sv1.md) | main 通过 CI 后自动部署到 SV1 | 取代 ADR-0011 的正式构建位置 |
| [0070](0070-ci-scoped-checks-and-main-release-gate.md) | CI 按改动范围运行，完整门禁只在 main | 部分修订 ADR-0019 / ADR-0069 |
| [0071](0071-self-hosted-code-font.md) | 代码字体改为站内自托管，移除 Google Fonts 运行时依赖 | 已接受，取代 ADR-0030 第 3 项 |
| [0072](0072-axum-pages-and-direct-static-assets.md) | Axum 接管动态页面，OpenResty 直出静态资源 | 双模式部署由 ADR-0074 取代 |
| [0073](0073-embed-compiler-without-astro-http.md) | 嵌入代码使用私有 TypeScript 转译子进程 | 旧读端回退由 ADR-0074 取代 |
| [0074](0074-axum-only-and-single-media-bucket.md) | 只部署 Axum Web，退役私有原图桶 | 已接受 |
| [0075](0075-content-epoch-page-cache.md) | 公开页面按内容纪元缓存，重复访问走条件请求 | 部分取代 ADR-0014 / ADR-0003 的动态页缓存策略 |
| [0076](0076-rust-renderer-to-remove-node.md) | 用 Rust 渲染器替换 Node 运行时 | 取代 ADR-0072 / ADR-0073 的私有 Node 子进程部分 |

配套文档：[deployment.md](../deployment.md)（部署手册）、
[search.md](../search.md)（检索设计）、[media.md](../media.md)（媒体设计）。
