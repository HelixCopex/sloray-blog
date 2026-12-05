# ADR-0039：Dock 轻量搜索、评论形变与 Standard 收回动效

- 状态：已接受
- Superseded by ADR-0046：评论框的入口形变及其展开、收回曲线。
- 日期：2026-11-18
- 取代：ADR-0038 的评论框实现与 Toast 退出曲线，ADR-0030/0031 的收回曲线及 ADR-0032 的收回阶段/操作退出时长。其余源码复制与 Toast 决定继续适用

搜索是阅读中的轻量工具，打开时应保留正文、滚动位置与其它入口，不能通过全屏模态遮罩
打断阅读。评论需要较多输入和草稿保护，继续使用原生模态对话框。两者均使用维护者指定的
[Material 3 Token Spec](https://m3.material.io/styles/motion/easing-and-duration/tokens-specs) 的 CSS easing/duration 值。
原收回动作在末段加速显得生硬，维护者同时要求试用 Standard easing set，让返回入口的尾段减速落稳。

1. 搜索归属持久 Dock，桌面从搜索按钮向右展开横向胶囊，手机在 Dock 主栏上方居中显示。
   使用无模态、无遮罩的 manual popover。无支持的浏览器使用同一固定定位表单。
   原始搜索链接保留 `/search`，禁用脚本时仍能进入完整搜索页。输入后回车查询，按钮也可提交。
2. 桌面展开使用 medium2 = 300ms / standard `cubic-bezier(.2,0,0,1)`，收回使用
   short4 = 200ms / standard。手机进入使用 medium1 = 250ms / standard.decelerate
   `cubic-bezier(0,0,0,1)`，退出使用 short3 = 150ms / standard
   `cubic-bezier(.2,0,0,1)`。文字不随胶囊缩放。Esc、收起按钮恢复入口焦点。点击外部或
   Tab 离开收起，但不抢回焦点。resize/软键盘视口变化重新定位，不关闭搜索。
3. 评论使用 `DialogMotion` 控制原生 dialog。框体几何与图标共用时间线，从实际入口的
   位置、尺寸、圆角和颜色，变为对话框与标题图标的最终状态。只对视觉代理做 transform，
   避免逐帧改变定位/宽高引起 CLS。表单内容单独淡入/淡出，不缩放。
   展开使用 medium4 = 400ms / emphasized.decelerate `cubic-bezier(.05,.7,.1,1)`。
   收回使用 short4 = 200ms / standard `cubic-bezier(.2,0,0,1)`。
   表单展开淡入的延迟/时长均为 short4。退出淡出使用 short2 = 100ms / standard。
4. 评论的黑色 40% 遮罩与 8px backdrop blur 同步过渡。模态期间保持 Dock 状态，避免
   表单操作让入口移动。关闭按钮、Esc、原生 cancel 与遮罩点击共用返回动画，结束后才调用
   原生 close，以保留焦点约束，再恢复入口与焦点。取消不清空草稿，提交中禁止关闭。
5. 查询前继续检查评论和编辑器的离开保护，通过后收起并由 Astro 导航。拒绝离开时保留
   草稿和页面。搜索/评论代理均在导航和断开时清理。中断从当前状态继续，不跳回第一帧。
   缺失评论入口时直接显示原生框体，resize 或 reduced-motion 切换时收敛到目标状态。
   减少动态效果偏好跳过形变与过渡。评论仍保留静态模糊/暗色遮罩。

6. 搜索、评论、目录/正文折叠区、Dock 与 Toast 的收回/关闭统一使用 Standard
   `cubic-bezier(.2,0,0,1)`，以减速落稳代替末段加速消失。Dock 各收回阶段及移除动作的
   模糊退出均使用 short4 = 200ms，移除原来的 160ms 特例。保留现有展开方向的曲线，
   已使用 Standard easing set 的页面导航不变。

通过既有 `--md-*` 别名读取上述 token，不改写数值，不引入弹簧或过冲近似曲线。规范依据
是官方 CSS 与 duration 表格，不混用当前 Android motion physics 的值。无新依赖、数据或部署变更。
