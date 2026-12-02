<img src="web/public/still-ray.svg" align="right" width="88" height="88" alt="">

# 静缐博客

[English Version](README.md)

[![main 分支推送的 CI 状态](https://github.com/HelixCopex/sloray-blog/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/HelixCopex/sloray-blog/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush)
[![站长博客首页的在线状态](https://img.shields.io/website?url=https%3A%2F%2Fblog.sloray.com%2F&label=blog.sloray.com&up_message=online&down_message=offline)](https://blog.sloray.com/)

SloRAY（中文名「静缐博客」）是一个**动态博客框架**，拥有专一、高度责任化的后端结构，结合了开箱即用、Material Design 风格的随附前端模块。

本项目目标是：尽可能使更多人享受不被平台约束的文字创作体验。在部署流程上设计为使各类文字创作者在大模型帮助下尽可能快地上手，兼顾高性能与维护便利性。

**它适合**：想要首次尝试自维护平台的文字/图片内容创作者，有轻量的主题自定义能力。

**它不太适合**：需要高度自定义功能的 CMS 内容管理者，或是需要在已有的生产环境中加入博客功能的系统维护人员。

在前端与后端的接入层功能中有大量与 LLM 合作诞生的产物，可能有测试未能覆盖的错误，欢迎各位审阅捉虫！

## 特色功能

- 开箱纵享 Lighthouse 跑分全绿
- Markdown 可预览随动编辑器
- S3 存储桶兼容的图片管理器
- 相册灯箱、提醒栏等特殊拓展渲染功能
- 有无感人机验证和 GitHub 邮箱鉴权的自带评论系统（讨论串风格！）
- 基于 Dock 栏的交互设计，在各类屏幕上表现良好
- 便于快速筛选信息的搜索功能

### 有计划加入的功能

以下内容按顺序排列

- [ ] **使用脚本拉取 TUI 一键配置的部署向导**
- [ ] 外部网页与 GitHub 项目卡片
- [ ] 按需显示的作者信息卡片
- [ ] 音乐播放器
- [ ] 更好的 CSS 样式注入方法
- [ ] 内置的图床支持
- [ ] 更多的主页和页面小组件（待定）
- [ ] MySQL 与内置 SQLite 兼容性检查

## 部署、更新与卸载

参考[部署指南](docs/deployment.md)试用一下！

## 安全检查

现在动态网络服务的安全问题随 LLM 发展愈发严重，请参考[安全指南](SECURITY.md)来了解本项目的漏洞检查方式，同时在部署时做好防御。

## 开发

限于本人精力，本项目的各类功能开发与测试优化按照以下目标完成：

- 数据库：PostgreSQL
- 中间件：Nginx
- 静态资源：S3 兼容存储桶

未来的目标是部署前通过 TUI 引导化配置所有内容，并按需启用模块。

请参阅[开发指南](docs/development.md)来尝试在本地开发与提交贡献。感谢你的支持！

## 许可证

采用 [MIT 许可证](LICENSE)。
