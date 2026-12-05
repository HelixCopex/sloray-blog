# ADR-0058　评论头像的国内回退顺序与昵称认证标记

- 状态　已接受
- 日期　2026-11-29
- 部分取代 ADR-0055 的头像来源和认证图标位置

境内无代理部署需要在 GitHub 或 Gravatar 不可达时取得邮箱头像。GitHub 认证评论先尝试 GitHub 用户头像，随后与其他评论共用邮箱来源。worker 先向 Cravatar 的国内接口请求 96 像素头像。请求时指定 `d=404`，以便识别缺图。请求失败时，数字 QQ 邮箱继续向 QQ 头像服务取图。可用来源耗尽时页面显示昵称首字。成功取到的 WebP 继续由本站提供。[Cravatar 官方 API](https://cravatar.com/developer/api)

Cravatar 使用去除首尾空白并转小写的邮箱 MD5。第十五条迁移为它增加单独的可空字段。原邮箱 SHA-256 和认证记录继续保留。MD5 仅用于请求图片。有些历史评论能够从原 QQ 号、本站账号或有效 GitHub 读者会话取得邮箱。这些评论只有与发表时的 SHA-256 一致才回填。已缓存头像继续使用。已公开且缺图的可回填评论进入现有头像任务队列。[Cravatar 的 SHA-256 支持说明](https://cravatar.com/document/cravatar-upgrade-sha256)

昵称旁使用随站点分发的 Material Symbols Rounded 对勾。邮箱所有者为绿色，本站身份为蓝色并标注角色。公开讨论与后台审核复用同一署名组件。
