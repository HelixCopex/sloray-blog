# 已知问题

本文件记录尚未解决的问题、当前处理决定和后续复查条件。记录问题不表示相关检查已通过；
提交与发布仍须披露实际门禁结果。

## KI-0001：Chrono 已停止维护

- **状态**：已知，暂时保留使用；2026-11-18 由项目维护者决定暂不替换，随后明确批准在
  `deny.toml` 中仅豁免 `RUSTSEC-2026-0543`。
- **公告**：[RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html)，
  类型为 `unmaintained`（停止维护），公告日期为 2026-09-14，没有列出已修复版本，建议替代库为 Jiff 或 time。
- **当前使用**：项目仍使用 Chrono 0.4.45，SeaORM / sea-orm-migration 2.0.4；
  继续保留现有时间类型、序列化格式和依赖配置。
- **影响**：豁免前本地依赖检查实际输出为
  `advisories FAILED, bans ok, licenses ok, sources ok`。此豁免接受当前停止维护风险，
  不表示 Chrono 恢复维护，也不豁免其它公告、许可证、来源或禁用依赖检查。
- **豁免后验证**：2026-11-18 实际执行完整 workspace / all-features / locked 依赖门禁，
  输出 `advisories ok, bans ok, licenses ok, sources ok`；详见 [验证记录](verification.md)。

截至 2026-11-18，SeaORM 上游的 [Jiff 支持 PR #3018](https://github.com/SeaQL/sea-orm/pull/3018)
已经合并，但最新正式版仍是 [2.0.4](https://github.com/SeaQL/sea-orm/releases/tag/2.0.4)，
尚未包含该支持。`sea-orm-migration` 启用 SeaORM 默认特性、间接带入 Chrono 的问题见
[Issue #3271](https://github.com/SeaQL/sea-orm/issues/3271)，当时仍开放且没有维护者回复。
应用侧单独改为 `with-time` 无法从完整依赖树中移除 Chrono。

**复查与移除条件**：在上游发布相关修复或维护者决定启动替换时重新评估。届时先验证完整 workspace
依赖树是否仍引入 Chrono，再验证 PostgreSQL 时间映射、RFC3339 JSON 与分页游标兼容性，
完整依赖树移除 Chrono 后删除此豁免，最后重跑 `cargo deny check` 和完整提交门禁，并更新本条状态。
