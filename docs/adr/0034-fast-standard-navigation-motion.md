# ADR-0034：快速标准曲线切页

- 状态：已接受
- 入场曲线与位移：Superseded by ADR-0035。
- 日期：2026-11-16
- Supersedes ADR-0026 第 1 项的切页曲线与时长；串行正文交接及其余约束继续适用。

维护者要求按 Material 规范优化曲线并加快切页。原先每次导航串行执行 200ms 退出和
350ms 进入，合计 550ms；48px 位移与 emphasized 的长减速尾段使频繁切页显得拖沓。
此次只调整导航节奏，不更换 Astro ClientRouter，也不恢复曾导致正文重叠的截图过渡。

1. 导航属于频繁的工具型操作，使用 Material 3 standard-accelerate
   `cubic-bezier(.3,0,1,1)` 退出、standard-decelerate `cubic-bezier(0,0,0,1)` 进入。
   按官方 duration token 分别使用 short2（100ms）与 short4（200ms），总计 300ms。
   时间和曲线都从共用 CSS token 读取，避免 JavaScript 与样式各自维护一套时长。
2. 位移缩短为 24px，与较短时长匹配。前进与返回方向继续相反，不缩放；旧正文退出
   后才替换，新正文进入前保持透明。取消、请求失败、持久 Dock 和减少动态效果保持原约定。
3. 图片聚焦、对话框和 Dock 的强调曲线继续适用。浏览器回归按真实时长的一半冻结
   中间帧，同时验证部分透明与单一正文，避免缩短后把结束帧误认为过渡中间帧。

不新增运行时依赖或数据库迁移。曲线的适用范围和 duration token 依据 Google 官方
[Material Components Motion](https://github.com/material-components/material-components-android/blob/master/docs/theming/Motion.md#curves-easing--duration)。
