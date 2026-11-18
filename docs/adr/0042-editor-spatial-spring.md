# ADR-0042：编辑器采用 Material 3 空间弹簧

- 状态：已接受
- 日期：2026-11-18
- Supersedes ADR-0041 的桌面胶囊连线与编辑器尺寸过渡缓动系统。

后台编辑器采用 Material 3 Standard 方案，减少调整阅读区大小时的回弹。全屏沉浸编辑的位置、尺寸和圆角使用 `md.sys.motion.spring.slow.spatial`。分栏和编辑器内的格式栏及备注面板使用 `md.sys.motion.spring.default.spatial`。尺寸按实际布局变化，正文随可用宽度重新排版。

Web 按官方弹簧的阻尼和刚度计算位置曲线，再交给 Web Animations API。用户在动作完成前反向操作时，以当前尺寸和沿新目标方向投影的速度重新计算。分栏文字保留站内切页的失焦和聚焦过渡。系统开启减少动态效果时，编辑器直接到达目标布局。

桌面 Dock 的收起组使用完整胶囊。上下留白位于组本身的滚动范围内，使首尾圆角在滚动边界处可见。

[Material 3 Motion 的 Token 与适用场景](https://m3.material.io/styles/motion/overview/how-it-works) ·
[Web 实现规范](https://m3.material.io/styles/motion/overview/specs) ·
[Standard 弹簧参数](https://android.googlesource.com/platform/frameworks/support/+/562af10d597c12bedfed92fa489ccaea56309999/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/tokens/StandardMotionTokens.kt)
