# 原生 Web 升级与回滚

本文对应 [ADR-0074](adr/0074-axum-only-and-single-media-bucket.md)。新版发布不需要 Astro HTTP 服务、4321 端口或模式标记。最低回滚版本是以原生方式运行的正式签名 `v1.0.0`。仍使用 Astro HTTP 的站点先在 `v1.0.0` 完成原生切换，再升级。旧切换步骤以该标签保留的手册为准。[v1.0.0 切换手册](https://github.com/HelixCopex/sloray-blog/blob/v1.0.0/docs/native-web-cutover.md)

## 先验证回滚包

使用受控存储中保留的 `v1.0.0` 正式签名归档与来源证明。校验脚本核对归档 SHA-256、GitHub 仓库、构建及签署提交和 `main` CI 身份。不要用相同标签重编译的文件代替正式包。首次下载入口见 [原包](https://github.com/HelixCopex/sloray-blog/actions/runs/47538041078/artifacts/15940955675) 和 [来源证明](https://github.com/HelixCopex/sloray-blog/actions/runs/47538041078/artifacts/15940188250)。Actions 归档于 2027-01-04 UTC 到期。长期保留时应同时保存归档和证明，不应将它们提交到 Git。

```bash
bash scripts/verify-native-rollback-baseline.sh "$archive" "$proof"
SLORAY_ROLLBACK_ARCHIVE="$archive" \
  SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" \
  python3 scripts/smoke-native-cutover.py
```

先构建候选 Rust 二进制和前端产物。演练使用隔离数据库、双 Axum、真实 TLS 代理与浏览器。测试向前升级、切回原生 `v1.0.0` 及两代哈希资源可用性。若不指定正式包，本地演练用临时密钥和夹具覆盖相同机制，不能替代真实旧版本的验证。也可手动运行 GitHub `CI` 并启用 `verify_v1_rollback`，该选项只使用仍未过期的固定 GitHub 制品。发布脚本的启停顺序和中断恢复另由 `deploy/scripts/test-activate-release.sh` 检查。

## SV1 变更顺序

1. 先确认 `v1.0.0` 的两台 Axum 均就绪，当前 Markdown 指纹和覆盖检查通过，并确认回滚包、本机前后两版目录和可恢复的配置备份。在相同拓扑的隔离环境验证候选接收器、代理和签名包。另按[媒体升级](media.md#从双桶升级)完成只读预检和对象备份检查。
2. 保持正在运行的原生 `v1.0.0` 不变，采用新版 `deploy/nginx/sloray.conf` 的应用分流。SV1 的 OpenResty 由面板管理。只更新站点的应用和 upstream 片段，保留已有 TLS、ACME、HTTP/3、日志和错误页。先运行 `nginx -t`，再 reload。用回环 HTTPS 确认管理探针 `/__sloray_native` 返回 `native`，公网不能使用此探针。验证首页、就绪、登录跳转、两代哈希资源和缺失文件 404。
3. 在 SV1 上，通过现有 root 管理通道上传已审核检出中的 `deploy/cd` 和 `deploy/scripts`。运行 `python3 -I deploy/cd/prepare-sv1.py --check` 核对当前基线、部署锁和面板片段，再用 `--apply` 备份配置并更新代理和现有接收器。该脚本只替换面板应用分流及接收器代码，不换 SSH 登录密钥、sudo 规则或 GitHub CLI。失败时恢复原文件并按需重新加载代理。脚本输出 root 专用备份目录。先确认 GitHub `cd-rehearsal` 使用与生产相同的已验证 P-384 主机公钥，再通过专用演练身份运行 verify-only，确认 `current/COMMIT` 和服务 InvocationID 均不改变。过渡标记和禁用的旧 Web 单元可保留到正式升级。真正激活纯原生包必须等维护者发布、同一提交的完整 `main` CI 成功，再由正式 CD 交付。

## 故障处理

验收失败或主机任务中断时，通过接收器的恢复流程读取激活日志。正常回切使用主机管理员的 `server.py rollback v1.0.0` 或更新的已验证版本。不要手工改 `current`。恢复时保留两代哈希资源与向后兼容的数据库 schema，先确认 Markdown 读端覆盖，再验两台 Axum、生产 HTTPS 与后台读写。旧 Astro 版本已不在自动回切范围之内。
