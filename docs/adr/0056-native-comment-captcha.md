# ADR-0056　Axum 内验证 FCaptcha 评论复选框

- 状态　已接受，发言入口部分由 [ADR-0057](0057-invisible-comments-and-site-accounts.md) 取代
- 日期　2026-11-29

博客已有两份无状态 API 和一份 Postgres。评论需要在任一实例签发、验证和核销。同一访客使用几份实例时仍应受同一配额约束。维护者选定 WebDecoy FCaptcha 官方复选框，并要求在既有 Rust 进程完成评论验证。

浏览器首次以访客身份打开评论框时才加载与站点同源的官方脚本。组件固定为 1.53.0，脚本 SHA-256 为 `0ddd3ce8aaf4a035df589de8abf21f9ebe0d1dad1e12806682106bcde81f546f`，MIT 许可随客户端和 Rust 移植分发。协议、浏览器评分与票据放在 `sloray-captcha`，HTTP 层只提供本站评论所需的挑战和验证接口。范围为复选框协议、工作量证明及浏览器证据评分。独立服务中的通用积分 API、TLS 指纹服务和第三方 IP 信誉查询不在部署范围。[固定上游源码](https://github.com/WebDecoy/FCaptcha/tree/a6f4ac33c4eb7f0b149810344d8cafa0455e3dd3)

挑战绑定站点 Origin、脱敏客户端地址、随机 nonce 和有效期。服务器验证等待时间、工作量证明和原始信号摘要。通过验证才签发五分钟随机票据，数据库只留摘要。发评论和消耗票据共用一个数据库事务。校验失败可重试，并发重复提交只能成功一次。可疑行为的短期评分和请求频率调整挑战成本。worker 定期清理过期数据。请求原始浏览器信号仅在验证时处理。

升级组件或更改评分时，在固定上游 checkout 上运行 `node scripts/check-comment-scoring.mjs <checkout>` 对照复选框采样，再以 `python3 scripts/smoke-comment-captcha.py <checkout>` 验证真实双实例流程。接口测试使用独立测试数据库，部署不需要额外的验证码进程或密钥。
