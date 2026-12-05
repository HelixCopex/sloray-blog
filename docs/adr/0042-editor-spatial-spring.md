# ADR-0042：编辑器采用 Material 3 空间弹簧

- 状态：已接受
- 日期：2026-11-18
- Supersedes ADR-0041 的桌面胶囊连线与编辑器尺寸过渡缓动系统。

后台编辑器采用 Material 3 Standard 方案，减少调整阅读区大小时的回弹。全屏沉浸编辑的位置、尺寸和圆角使用 `md.sys.motion.spring.slow.spatial`。分栏、编辑器内的格式栏和备注面板使用 `md.sys.motion.spring.default.spatial`。编辑器按实际布局变化尺寸，正文随可用宽度重新排版。

Web 先按官方弹簧的阻尼和刚度计算位置曲线，再交给 Web Animations API。用户在动作完成前反向操作时，Web 以当前尺寸重新计算，并沿新目标方向投影速度。分栏文字保留站内切页的失焦和聚焦过渡。系统开启减少动态效果时，编辑器直接到达目标布局。

桌面 Dock 的收起组使用完整胶囊。组本身的滚动范围包含上下留白，使首尾圆角在滚动边界处可见。

[Material 3 Motion 的 Token 与适用场景](https://m3.material.io/styles/motion/overview/how-it-works) ·
[Web 实现规范](https://m3.material.io/styles/motion/overview/specs) ·
[Standard 弹簧参数](https://android.googlesource.com/platform/frameworks/support/+/562af10d597c12bedfed92fa489ccaea56309999/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/tokens/StandardMotionTokens.kt)
