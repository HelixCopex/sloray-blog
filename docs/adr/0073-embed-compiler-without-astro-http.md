# ADR-0073 — 嵌入代码不依赖 Astro HTTP 服务

状态：提议，已通过本地隔离流程验证。作为 [ADR-0072](0072-axum-pages-and-direct-static-assets.md) 的独立页迁移子项。
其中「保留私有 Node 转译子进程」的部分由 [ADR-0076](0076-rust-renderer-to-remove-node.md) 取代（迁移完成后移除）。

旧读端回退已由 [ADR-0074](0074-axum-only-and-single-media-bucket.md) 取代，沙箱与私有子进程边界不变。

## 背景

独立页面支持在隔离 iframe 中展示 HTML、CSS 和 TypeScript（[ADR-0066](0066-composable-pages-and-friend-requests.md)）。现有页面和编辑预览使用同一套 TS 转译和沙箱文档拼装。移除 Astro HTTP 服务不应改变 iframe 的权限、页面发布语义或现有 Markdown 成品格式。

## 拟议决定

- 把原有嵌入渲染函数另打包成发布制品内的 `embed-worker.mjs`。Axum 在需要时启动私有 Node 子进程，通过限制帧大小和调用时间的标准输入输出协议传入源代码。子进程不继承应用凭据，只执行转译和文档拼装，不执行所写的 TypeScript，也不监听网络。每个 API 进程最多保留一个子进程，不增加 systemd Web 单元。
- 用与 Astro 预览相同的函数生成 `srcdoc`。每次请求生成新的 nonce。浏览器仍在仅允许脚本的 opaque-origin iframe 中执行，保留原 CSP、无引荐来源、禁止表单和不允许同源的边界。Axum 将整个 `srcdoc` 作为一个 HTML 属性值转义。转译失败向访客显示固定文案，不返回诊断细节。
- PostgreSQL 不保存转译结果，不改 Markdown 成品格式与渲染器指纹。不增加数据库迁移。发布包缺少兼容子进程、子进程失败或请求超时时，试运行阶段按现有页面交接协议回到 Astro，不显示裸源代码或拼接部分页面。启用原生页时默认查找外壳所在发布包的兄弟入口，也可用 `SLORAY_EMBED_ENTRY` 指定受信入口。

## 取舍与验证

每次请求有一次额外的本机 IPC。保持现有转译器和预览行为，比引入第二套语言工具链更好验证。相邻版本仍使用原发布制品和原 Node 渲染器回退。停用 Astro HTTP 服务前，要用同一签名包验证可用入口和部署中的 Node 路径，并决定运行时不可用时应采用的最终错误页。

本地用真实公开快照验证了原生页面、nonce 逐次变化、同一份 TypeScript 在原沙箱内运行、缺少子进程时完整交接与文章撤回后的 `404`。协议测试覆盖输入大小、错误分类和握手。编辑预览入口暂时未迁移。

后续整站候选已将编辑预览也接入同一私有协议。一个 API 实例内，使用同一发布入口的独立页、评论审核和编辑预览共享一个按需启动的子进程，不为每条路由常驻一份 Node 运行时。持久化 Markdown worker 仍单独运行。
