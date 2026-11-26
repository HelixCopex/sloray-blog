# 媒体与对象存储

浏览器预签名直传，Rust 校验登记，worker 从 outbox 生成公开 WebP。
图片字节不经 API/Nginx 上传、不落 serve 本地盘。Postgres 保存权威元数据和任务，
原图私有对象是字节的权威副本，公开图可重建。见 ADR-0010、0017、0018。

## 必须分开的两个 bucket

R2 的自定义域名公开的是 bucket，`private/` 前缀不提供权限保护。
创建两个 bucket：

| 配置 | 用途 | 公开访问 |
|---|---|---|
| `s3.bucket` / SLORAY_S3_BUCKET | 原图，例如 sloray-originals | 禁止自定义公开域名和 r2.dev |
| `media_public_bucket` / SLORAY_MEDIA_PUBLIC_BUCKET | WebP，例如 sloray-public | 绑定媒体自定义域名 |
| `media_public_base_url` / SLORAY_MEDIA_PUBLIC_BASE_URL | 如 https://media.example.com | 只能指向派生图 bucket |

程序拒绝两个 bucket 相同，公开 bucket 与 URL 必须成对提供，S3 五项配置需完整。
应用凭据授权读写这两个 bucket；不在浏览器暴露 Secret Access Key。
公开派生 bucket 不收浏览器原图上传。
[Cloudflare 对公开 bucket 的说明](https://developers.cloudflare.com/r2/buckets/public-buckets/)
解释了该隔离的原因。历史已公开原图需关闭入口并清理旧缓存。

配置在 `/admin/settings` 的对象存储与图片区域填写；Secret/Token 留空保持原值。
CDN zone/token 成对可选；未配置时公开图使用 no-cache，避免无法撤回的长期缓存。
首次 setup 可跳过 S3，之后再启用媒体。

## 上传、重试与公开

1. 管理员可一次选择多张 PNG/JPEG/WebP，每张最多 10 MiB，前端分别计算 SHA-256。
2. POST `/api/v1/admin/media/presign`，声明类型、字节数与 hash。
   大小最大 10 MiB；已验证并处理完成的相同 hash 可直接返回媒体。
3. 新上传许可有效 10 分钟。签名 PUT 固定类型、SHA-256 校验、`If-None-Match: *`，
   对象 key 为私有 bucket 内 `private/YYYY/MM/<uuid>.<ext>`，禁止覆盖。
4. 浏览器直接 PUT 并显示进度；POST `/api/v1/admin/media` 登记 upload_id。
   服务端锁定许可，校验所有者、到期、HEAD 的大小/类型与实际 magic bytes，拒绝伪装 SVG。
   媒体行、完成状态与 media.generate outbox 在同一事务写入；重试登记返回同一媒体。
5. worker 读取完整私有原图，再验证真实 SHA-256 与大小，解码并重编码为无原图元数据的 WebP。
   生成 320/640/960/1280/1920 中不超过原宽度的尺寸；小于 320 的图片生成原宽度版本。
   限制边长 10000px、像素 3200 万、解码分配 128 MiB，CPU 工作使用阻塞线程。
6. 派生 key 为公开 bucket 内 `media/<id>/v1/<width>.webp`，条件创建且幂等重试。
   全部成功后标记 ready/verified，公共 `/api/v1/media/<id>` 才提供 URL。
   前端轮询至就绪，自动加入媒体选择器；可设封面或点击媒体复制 Markdown，再粘贴到正文。文章响应式封面带 srcset 和尺寸。

多图上传按选择顺序逐张申请许可、直传和登记，先完成全部原图登记，再一起等待后台处理，
避免一张图片的处理时间阻塞后续上传。选择器显示文件数量、总大小、批次进度与每张状态；
单张类型、大小或网络失败不阻断其它图片，结束后可只重试上传失败的文件。
已登记但仍在处理的图片会立即保留在媒体库；轮询失败或约一分钟后仍未就绪时，
显示“已上传，等待处理”，不重新上传原图，可稍后刷新媒体库查看。

“登记成功”不等于“处理完成”；转换失败的媒体不会公开，任务保留并退避。
文章和独立页面编辑器通过“打开媒体选择器”上传或复用最近 100 张图片；媒体管理页也可直接上传。
点击已就绪图片复制 `![图片说明](<公开图片地址>){width=400 height=200}`，宽高来自原图元数据，不会自动更改正文。图片说明可编辑；
浏览器拒绝剪贴板权限时显示可手动复制的 Markdown。未就绪图片不能复制或设为封面，可点击“刷新媒体”重试查看。

正文图片的宽高是内容属性，与文章/页面正文、修订和备份一起保存。编辑器保存时，
优先使用媒体库原图元数据和已解码的编辑器图片，再由浏览器为缺少属性的外部 Markdown
图片读取尺寸并补全；代码块不改写。单张地址无法加载时仍保存正文并显示警告 Toast，
可恢复连接后重新保存，也可手动填写已知宽高。尺寸由浏览器测量。
引用式图片也可以在引用后添加同样属性。既有无尺寸图片在重新保存前使用稳定的
16:9 容器完整显示；保存后按原始比例占位。API 写入者应一并传入这些内容属性。

编辑器保存时也会尝试提取图片上半部和下半部的平均色，作为可选的正文属性，
例如 `![说明](/photo.webp){width=400 height=200 placeholder=#206090,#102030}`。
渲染器只接受两个六位十六进制色值。跨域图片需要允许浏览器读取像素，取色失败或未在保存时限内完成时仍可保存，
图片位使用主题渐变。原有文章无需迁移，重新保存时可尝试补全。

公开正文、封面、编辑预览、媒体缩略图和 favicon 使用同一个加载控件。图片按预留尺寸
占位。加载期间不透明渐变遮住整个图框，宽幅光带从其上扫过。浏览器完整解码后，
渐变和光带淡出，图片同时按 MD3 曲线从模糊聚焦到清晰。Dock favicon 使用紧凑样式。
图片失败时在原位置显示警告图标和错误码，
`IMG_LOAD_FAILED` 表示浏览器报告加载失败，`IMG_DECODE_FAILED` 表示加载后解码失败。
这些是控件错误码，浏览器的图片事件不提供 HTTP 状态。Dock 的 favicon 失败时继续显示主页图标。
系统“减少动态效果”关闭光带、模糊和过渡，禁用 JavaScript 仍可使用浏览器原生图片显示。
在公开文章中，点击正文图片或封面可打开单图灯箱。自带链接的图片可用旁边的“放大图片”按钮。
Markdown 图片下方显示非空的替换描述作为图注，公开正文和写作预览使用同一规则。
灯箱使用 250ms 的 `md.sys.motion.easing.emphasized`，借用正文中的图片节点，以固定布局尺寸
和变换铺满视口可容纳的最大范围。独立裁剪层将圆角同步过渡为直角。
按 Esc 或点击关闭按钮，焦点回到原触发位置。浏览模式下点击图片或空白区域也可关闭。原图仍在加载时可立即关闭灯箱。
关闭按钮和旁边的“缩放与拖拽”按钮沿用 Dock 按钮的出入场动效。开启缩放与拖拽后可以用滚轮、
捏合或加减按钮缩放，拖动、点按或按方向键平移，按 `0` 复位。关闭该模式会恢复适应窗口的尺寸。
捕获只作用于灯箱图片区域，浏览器缩放快捷键和带修饰键的滚轮仍由浏览器处理。

公开文章的正文图片长边超过 3840px 时，正文只加载缩略图。作者可点击编辑器内对应 Markdown 后的“缩略图”按钮，
生成长边不超过 640px 的 WebP，编码前对原图进行高质量重采样。作者可先在编辑区预览或替换，再手动保存。
已有缩略图会保留。
跨域原图无法在浏览器读取像素时，显式生成和批量补全可通过
后台读取公网 HTTP(S) 原图，支持 JPEG、PNG、WebP、GIF 和 AVIF，单张最多 16 MiB。
旧文章可在文章管理页批量补全。例如可手动指定
`![说明](/photo.jpg){width=19200 height=10800 thumbnail=/photo-small.webp}`。
外部缩略图地址使用 `encodeURIComponent` 编码后填入 `thumbnail`。缩略图请求和解码期间显示扫光。
缩略图缺失或失效时，渐变上分别提示“缩略图未生成”或“缩略图加载失败”，仍可点击查看原图。
显式生成和批量补全会报告未能生成缩略图的大图数量。

灯箱用缩略图播放展开动画，结束后才请求 Markdown 中的原图地址。原图完整解码后替换缩略图。
加载失败时保留预览并显示错误码，再次打开可重试。禁用 JavaScript 时，正文由浏览器原生加载原图。
没有宽高属性的旧图片需要补全尺寸后才会进入此流程。

查看 worker journal 与 outbox 的任务 ID、次数、available_at 排查。
若原图已在私有桶、公开桶无 WebP 且任务 attempts=0，先检查 worker 是否运行：
`serve` 仅提供 API，不消费 outbox。本地推荐 `./scripts/dev-start.sh` 一起启动 API、
前端和 worker，共用同一配置；启动方式及日志路径见 [本地开发指南](development.md#3-启动-api前端并初始化)。
保存 S3/CDN 设置后须重启持续运行的开发 worker；生产的 `worker --once` 每次重新读取配置。
上传进度失败可重新选择文件重试，新许可不会覆盖原 key；未登记旧对象交 GC 处理。

上传失败时展开“上传错误详情”，可按文件名查看失败阶段（校验/许可/原图直传/登记/处理）、
HTTP 状态、存储错误代码与请求编号（服务可读时）、上传编号、本站 Origin、存储端点
和 PUT 所需请求头名称。相同诊断写入浏览器 Console 的 `[media-upload]` 日志，
不包含签名 URL 的路径/查询参数、请求头值或存储错误响应原文。
原图 PUT 从浏览器直接到存储服务，Rust 服务端日志不会记录这次请求。

浏览器网络错误的 HTTP 状态为 0，不能从前端断定是 CORS、TLS、DNS 还是网络失败；
即使存储服务实际返回 403，缺少 CORS 响应头时浏览器也会隐藏它。
此时检查 Network 中的 OPTIONS/PUT 和 Console；不要把完整预签名 URL 贴到公开日志。

## 原图 bucket 的 CORS

允许站点精确 origin、PUT 和签名使用的头。示例需替换域名：

```json
[{
  "AllowedOrigins": ["https://blog.example.com"],
  "AllowedMethods": ["PUT"],
  "AllowedHeaders": ["content-type", "if-none-match", "x-amz-checksum-sha256", "x-amz-*"],
  "ExposeHeaders": ["ETag", "x-amz-request-id"],
  "MaxAgeSeconds": 3600
}]
```

以真实浏览器和供应商 API 验收 CORS 与签名校验。
CORS 不是读取权限控制，私有 bucket 仍须关闭所有公开入口。
本地开发的来源应精确加入 `http://localhost:4321` 或 `http://127.0.0.1:4321`；
两者是不同 origin，端口和协议也必须匹配，不能只允许线上域名或在 origin 后添加 `/`。
在私有原图 bucket 的 Settings → CORS Policy 配置上述规则；公开派生 bucket 的规则
不会应用到原图上传。对象凭据能读取 bucket 不代表已配置 CORS，桶配置需要另有管理权限。
公开派生域使用正确 Content-Type=image/webp；只有 worker 凭据能写。

## 删除、缓存与重建

管理员在媒体管理页删除，API 立即软删除，清空引用该封面的文章并增加文章版本，
事务内写入 media.delete。worker 删除私有原图与所有公开尺寸，再清理 CDN；失败可重试。
正文里手写的旧 URL 无法自动恢复语义，需在编辑器删除；对象删除后旧地址不可再取回。
已经在浏览器或第三方缓存中的副本无法承诺瞬时撤回。

启用 Cloudflare purge 时填 zone/token（仅需目标 zone 的 Cache Purge 权限）。
投递按 URL 清理，失败指数退避至最多 900 秒，未成功不标记完成。
动态 HTML 始终重验证，CDN 必须尊重 no-store/no-cache；不启用 Cache Everything。
派生版本目录变更需保留旧对象直到新 URL 切换，不覆盖同一 immutable key。

```bash
sloray worker --once
sloray rebuild-media      # 重新投递所有未删除原图的派生任务
sloray media-gc           # 默认仅列候选
sloray media-gc --apply   # 删除 24h 前无登记/无活跃许可的私有孤儿
```

生产 worker timer 每约 5 秒触发；不要依赖手工执行才生成图片。
GC 只列本站私有前缀，保护已登记媒体与尚未过期的许可；默认不删除对象。
备份必须另覆盖私有原图，不能仅备份公开派生图或 Postgres。
本地协议模拟器测试与真实浏览器覆盖的边界见 [verification.md](verification.md)，
不等同于已连接线上 R2/Cloudflare。
