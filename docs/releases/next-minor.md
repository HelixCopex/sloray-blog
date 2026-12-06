# 下一个 minor 的升级说明草案

待维护者确定版本号和发布时间。本说明不代表已经发布或部署。

## Axum 是唯一 Web 入口

发布包不再包含 Astro HTTP 入口、旧 Web systemd 单元或模式切换标记。Astro 继续构建页面壳与浏览器资源，私有 Node 进程继续执行 Markdown 和嵌入预览。现有页面地址、尾斜杠和浏览器资源 URL 保持可用。

仍用 Astro HTTP 的站点先升级至 `v1.0.0`，完成原生切换。SV1 在交付新包前，须先调整 OpenResty 的站点片段并升级接收器。正式回滚最低支持原生 `v1.0.0`，不再回到 `v0.2.x`。参见[升级与回滚手册](../native-web-cutover.md)。

## 旧原图上传接口退役

这是本次有意的不兼容变更。删除 `POST /api/v1/admin/media/presign` 和 `POST /api/v1/admin/media`，以及设置请求和响应中的 `s3_bucket`。同路径的 `GET /api/v1/admin/media` 不变。仍使用旧 POST 的客户端改用已有的清单接口：

1. 向 `POST /api/v1/admin/media/uploads` 提交各档 WebP 的清单。
2. 用返回的各档短期 PUT 许可上传字节。
3. 调用 `POST /api/v1/admin/media/uploads/{id}` 登记，或用 `DELETE /api/v1/admin/media/uploads/{id}` 取消。

使用清单上传的客户端不需要更改地址。升级前排空旧任务并运行 `sloray media-preflight`。已发布的 `v1` 图片仍按原 URL 访问，公开桶和数据库 schema 保持不变。具体步骤见[媒体升级指南](../media.md#从双桶升级)与[当前 API 契约](../api/openapi.json)。
