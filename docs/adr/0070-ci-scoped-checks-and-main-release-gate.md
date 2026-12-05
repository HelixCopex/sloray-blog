# ADR-0070　CI 按改动范围运行，完整门禁只在 main

- 状态　已接受。部分修订 [ADR-0019](0019-linear-history-and-dev-releases.md) 的发布 CI 前提和 [ADR-0069](0069-ci-built-releases-for-sv1.md) 第 1 条。
- 日期　2026-12-03

只改 README 或文档时，完整 CI 仍会编译 Rust、启动 PostgreSQL、安装浏览器并跑完发布脚本。这既浪费维护者时间，也让真正的代码检查被文档提交淹没。同时，同一份代码在 `dev` 已跑过八项检查，`main` 推送后又要再跑一遍完整矩阵和打包。发布门禁实际由 `main` 的完整 CI 决定。

## 决策

1. `CI` 工作流先运行 `changes` 作业，用 `scripts/classify-changes.py` 把改动分为后端、前端、部署三类。`dev` 推送和 PR 只运行相关作业。遇到未知路径、`scripts/` 或工作流改动时，保守地运行完整矩阵。
2. 纯文档改动不运行重作业，由独立的 `Docs` 工作流检查所有 Markdown 的相对链接、图片路径和标题锚点。
3. 完整八项检查只在 `main` 推送和手动 `workflow_dispatch` 时运行。`main` 的完整 CI（八项检查、打包、签署）是唯一的发布门禁。`release_gate.py` 不再要求同一 SHA 上存在 `dev` 完整 CI。部署摘要改为链接 `main` CI。
4. 发布流程保持不变。版本提交到 `dev`，维护者批准后快进 `main`，同时推送注解版本标签。`main` CI 失败或取消时停止发布。修复后重跑，或发布新版本。
5. `main` 的 ruleset 继续只允许维护者更新，并要求线性历史。移除仅用于 `dev` 完整 CI 前提的必需检查规则，由 `main` CI 本身承担门禁。

## 后果

- 文档改动只需几分钟。代码改动的 `dev` 检查按影响范围运行，主要保障转移到 `main` 的完整 CI。
- `dev` 的部分检查不再覆盖所有路径。发布前若需要额外确认，可以手动触发完整 `CI` 工作流。
- `main` CI 失败会阻塞自动部署，维护者必须修复或重跑。不能通过关闭检查或绕过规则来发布。
- 分类规则和发布门禁都与工作流一起版本控制。后续调整须同步修改 `scripts/classify-changes.py`、`release_gate.py`、贡献指南和本 ADR。
