# ADR-0069：main 通过 CI 后自动部署到 SV1

状态为已接受。取代 [ADR-0011](0011-build-on-vps.md) 的正式构建位置决策。
第 1 条的 dev 完整 CI 前提由 [ADR-0070](0070-ci-scoped-checks-and-main-release-gate.md) 部分修订。

SV1 同时运行两份 API、PostgreSQL、Astro 和渲染进程。主机有两核、约 2 GiB 内存，接入时未启用 swap。发布构建可能与正在服务的进程竞争 CPU 和内存。独立编译产物还能在 install 前验证实际分发的二进制、SSR 入口和渲染器。维护者选择让 Actions 经 SSH 交付并显示最终上线结果。

1. 维护者仍按 [ADR-0019](0019-linear-history-and-dev-releases.md) 批准版本、记录同 SHA 的完整 dev push CI 并快进 main，同时推送注解版本标签。
2. main 的 CI 用固定的 Debian 12 amd64 构建镜像、Rust 和 Node 版本出包，以 Debian 12 的 glibc 2.36 为上限。八项现有检查和安装包冒烟都通过后才签署来源证明。CD 核对同一 SHA、标签、CI 运行和安装包。
3. SV1 通过只允许发布协议的独立 SSH 身份接收有来源证明的安装包。接收端有单机部署锁并重新校验公开 Git 引用。使用 systemd 运行安装，避免上传连接控制服务切换的生命周期。
4. 继续逐个切换 API，接受单实例 SSR 的短暂重启。失败恢复已有应用、systemd 单元和可兼容的成品读取。部署过程须记录旧版本和已激活的渲染器，以便主机任务中断后恢复。

引入 GitHub 制品、受限 SSH 密钥和主机端来源验证。运维须监控制品保留期、密钥轮换、旧读端兼容性和配置可用性。手动的源码与离线安装路径仍可用于其它部署。
