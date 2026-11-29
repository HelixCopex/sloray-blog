# 设置页与安装向导的绑定

正常后台设置位于 `/admin/settings`，使用 Astro `AdminLayout`。它和文章、页面、媒体等后台
共用请求内会话、持久 Dock/Tab、ClientRouter、外观偏好、Material 控件和 Toast。
`/setup` 继续由 Rust 独立渲染，供首次安装和数据库连接恢复使用；直接访问 API 回环端口时
保留原生设置表单作为救急退路。决策见 [ADR-0033](adr/0033-shared-settings-frontend-and-dock-preference.md)。

## 字段与保存边界

| 分组 | 前端字段 | 安装向导中是否存在 | 保存与影响 |
|---|---|---|---|
| 站点标识 | `site_name`、`favicon_url`、隐藏 `version` | 否 | 独立保存到 Postgres；版本过期返回 409；通过 outbox 清理页面缓存 |
| 公开地址 | `site_url` | 是 | 保存 `public_site_url`；后续 SSR 的 canonical、RSS、sitemap 和 JSON-LD 读取运行时值 |
| GitHub 评论认证 | `github_client_id`、`github_client_secret`、`clear_github_oauth` | 否 | 展示由已保存对外地址生成的回调 URL，保存 OAuth App 后即可测试认证评论 |
| 对象存储 | `s3_endpoint`、`s3_region`、`s3_access_key_id`、`s3_secret_access_key`，以及可选的旧 `s3_bucket` | 安装页可更新部署配置 | 用于签发和验证成品上传，旧桶字段供升级使用 |
| 公开媒体 | `media_public_base_url`、`media_public_bucket` | 是 | 公开媒体域名与上传成品的桶 |
| CDN 清理 | `cloudflare_zone_id`、`cloudflare_api_token`、`clear_cdn` | 否 | 保存清理配置；勾选移除同时清空 zone/token |
| 数据库 | `db_url` | 是 | 留空保留；新值先校验、探测和迁移，通过后原子落盘并切换连接 |

除站点标识外，其余分组使用同一个运行配置保存按钮，权威源仍为部署期的 `config.json`。
站点标识保存不触碰连接串或存储凭据。安装向导另有 `token`、`admin_email`、`admin_name`、
`password`、`password2`，用于部署授权与创建首个管理员；这些字段不进入已登录设置模型。
需要协作时可在“账号”中创建账号。设置不增加新的数据库迁移或前端依赖。

GitHub Client Secret、S3 密钥、CDN Token 和数据库连接串输入框始终为空，留空表示保留原值。更换 GitHub Client ID 时需同时填写新 App 的密钥。勾选移除并保存可清除后台保存的 GitHub 凭据。
读取只显示脱敏连接串与密钥是否已配置；SSR 错误草稿只保留公开字段，私密输入需要重新填写。
首次安装或恢复数据库时，如果向导提示提交失败，请重新填写 setup token、数据库连接串、密码和本次需要配置的对象存储密钥。
环境变量继续高于配置文件，运维覆盖应和页面设置一致；worker 下次运行时重新读取配置，
常驻的本地开发 worker 在存储配置变动后按开发指南重启。

## 统一模型与生命周期

后端 JSON 契约登记在 [OpenAPI](api/openapi.json)，通过 `api:generate` 生成 `schema.ts`：

| 接口 | 响应或输入 | 绑定 |
|---|---|---|
| `GET /api/v1/admin/settings` | `SettingsState`：`RuntimeSettings` 与可用时的 `SiteIdentity` | 读取安全配置与站点标识 |
| `PUT /api/v1/admin/settings` | `SettingsUpdate` → `SettingsState` | 运行配置保存 |
| `PUT /api/v1/admin/settings/site` | `SiteIdentity` → `SiteIdentity` | 站点标识独立保存 |

三个接口均要求管理员。JSON 写入校验既有 double-submit CSRF。读取 DTO 不包含完整连接串、
GitHub Client Secret、S3 密钥或 CDN Token。GitHub 分组返回后台保存的 Client ID、密钥配置状态、环境变量覆盖状态和实际回调地址。
`sloray-setup::settings` 负责合并、校验和数据库准备，HTTP handler 负责鉴权与调用原有原子配置切换。
直接访问 Rust 的救急设置表单也调用同一业务函数。两个 API 保存运行配置时锁定共享配置目录并核对磁盘内容。已有写入进行中，或当前实例尚未载入其他实例的新配置时，保存返回 409，请稍后刷新再提交。

前端 `settings-model.ts` 从生成类型派生模型，`settingsInput` 统一解析表单。
启用 JavaScript 时，`astro:page-load` 按表单实例绑定一次，复用 `clientWrite` 和统一 Toast；
保存成功通过 ClientRouter 刷新模型、清空私密输入，并保留 Dock 与后台导航节点。
失败保留当前页面的输入。没有 JavaScript 时，同一表单 POST 到 `/admin/settings`，SSR 使用相同输入模型，
把用户实际提交的 CSRF 值传给已选择的健康 API 上游，写请求只投递一次，成功后 303 回设置页。
`/admin/settings/site` 保留旧站点标识 POST 路径，GET 则回设置页。
页面与导航通过 `serverSession` 共享本次请求的会话读取；SSR 将 API 新发的 CSRF Cookie 转交浏览器。

公网设置 GET/POST 均经 Nginx 转到 Astro，只有 `/api/*`、探针、安装和登录/登出直接转到 Rust。
Astro 保留 Origin 检查，通过回环代理提供的可信协议识别 HTTPS；Nginx 清除客户端转发 Host/Port，
并保留实际 Host 的端口。升级时须同步安装新版 Nginx 配置并验证重载，步骤见[部署手册](deployment.md#5-nginx-与-tls)。

## 手机 Dock 的偏好

展开状态与其他页面共用 `sloray-dock-expanded` 布尔偏好，保存在当前浏览器的 `localStorage`。
切页、刷新、同一手机宽度范围内缩放和桌面/手机断点往返均恢复选择；跨窗口修改会同步。
显式展开、收起、Escape 或点击非链接的外部区域更新偏好，导航链接保留选择。
浏览器禁止存储时，当前持久 Dock 实例仍在局部切页期间记忆。无脚本时导航完整可用。
设置或密钥不写入此存储。

## 验证

`scripts/smoke-settings.py` 使用隔离数据库和独立 SSR 包，验证权限、CSRF、脱敏、空密钥保留、
非法配置不落盘、站点标识版本冲突、无脚本原生保存与旧路径。
提供 `nginx` 或 `NGINX_BIN` 时还用真实 TLS 反代验证 Secure Cookie、带端口的公网来源和恶意转发头；
CI 安装 Nginx 后运行这一项。`smoke-dev.py` 验证开发模式的相同绑定，浏览器回归覆盖浅深色、
320/390/1280px 无障碍、局部导航节点保留、手机状态恢复与两种提交路径。
