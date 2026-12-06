# ADR-0074　只部署 Axum Web，退役私有原图桶

- 状态　已接受。原生 Web 不再处于试运行阶段，本决定取代 [ADR-0072](0072-axum-pages-and-direct-static-assets.md) 的双模式部署和 [ADR-0073](0073-embed-compiler-without-astro-http.md) 的旧读端回退。
- 日期　2026-12-06

## 背景

`v1.0.0` 的签名包同时包含原生页面和 Astro HTTP 入口。2026-12-06，SV1 切换到原生模式后，两个 Axum 实例承担页面和 API，OpenResty 从发布目录直出静态资源，4321 不再监听。签名包的旧 HTTP 入口、手工启用标记和按路由试运行开关已不再服务生产流量。

媒体方面，[ADR-0054](0054-browser-rendered-media-and-galleries.md) 已将权威图像字节迁到公开成品桶。不应因为已有 `v1` 公开 WebP 地址就继续保留私有相机原图的签发、读写和重建能力。SV1 已无活动旧上传许可、未处理的旧媒体任务或旧私有桶配置，所有在用成品的长度和 SHA-256 均能与数据库清单对齐。

## 决定

1. Axum 接管动态 HTTP。Astro 继续构建私有页面壳与公开浏览器资源，Node 继续通过私有进程执行 Markdown 渲染和嵌入预览。运行时没有 Astro HTTP 服务。缺少必需制品时拒绝激活，单次请求临时无法取得成品时返回不可缓存的 503。生产代理只将公开白名单映射到 `current` 和 `previous`，不回退到 Astro。已有页面 URL、尾斜杠、会话、表单和缓存语义继续支持。
2. 最低回滚基线是以原生方式运行的签名 `v1.0.0`。接收器和代理先在隔离环境以及现有基线验证，再安装新签名包。回切仍使用发布锁、恢复日志、渲染读端覆盖检查和两代资源。仍使用 Astro 的部署先运行 `v1.0.0` 的原生切换流程。
3. 应用只管理公开成品桶。退出旧私有桶前必须清点在途旧许可、未生成的有效媒体、历史引用和待处理任务。既有 `v1` 成品沿用原域名和对象键，保留读、删除和公开桶清理保护。保留能让 `v1.0.0` 回切的数据库结构，不在本次发布中删旧表或列。数据库和权威媒体继续分别备份、配套恢复。物理私有桶的归档或销毁不由程序执行。
4. 本次明确退役 `/api/v1/admin/media/presign` 的 POST、`/api/v1/admin/media` 的 POST，以及设置契约中的 `s3_bucket` 字段。`GET /api/v1/admin/media` 和已有的 `/api/v1/admin/media/uploads` 清单上传契约保留。发布说明列明这次不兼容变更和迁移方法。兼容性检查继续比较其它 `/api/v1` 契约。

本决定也取代 [ADR-0001](0001-two-deployables.md)、[ADR-0003](0003-ssr-with-http-caching.md) 和 [ADR-0013](0013-nginx-reverse-proxy.md) 中关于独立 Astro HTTP 进程的约定。不改变 [ADR-0068](0068-persisted-markdown.md) 的公开快照和渲染器边界。
