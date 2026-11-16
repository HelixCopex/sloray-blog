# 主题插件

访问 /login 登录管理员账号，然后在后台进入“主题”（/admin/themes）。
主题为 JSON＋CSS 数据包；不加载第三方 JavaScript 或 Astro 模板。

## 操作

- 新建主题：填写名称、颜色、字体与布局；预览在独立 iframe 内实时更新。
- 导入主题包：选择 JSON 文件，校验并保存到主题库；不会自动启用。
- 保存主题：保存库记录。修改正在使用的主题时，公开站点仍保持已启用快照。
- 启用主题：保存后点击“启用主题”，复制当前包为线上快照；刷新公开页面即可看到。
- 导出主题包：下载当前编辑内容（包含尚未保存的修改），用于分享或备份。
- 恢复默认：切换到内置主题，保留主题库。启用中的主题须先切换才能删除。

版本冲突时输入保留；导出当前内容，再重新打开主题页读取最新记录。
离开未保存的编辑会提示。导入文件不超过 100 KB，自定义 CSS 不超过 65,536 字节。

## 页面布局与 CSS

颜色提供 violet / teal / blue / rose 四个 Material 配色，字体提供 sans / serif / mono 系统字体族。
内容宽度 640–1600px，文章卡片 1–3 列或单列列表。导航统一为桌面侧边栏与手机底部可展开 Dock；旧 navigation 选项兼容保留，均遵守该规则。
首页区块用逗号分隔：hero（引言）、posts（文章，必需）、pages（已发布独立页面目录）、widgets（默认小组件域）。
顺序可以调整，可移除引言或目录；区块不能重复。

CSS 可使用 `.hero`、`.post-list`、`.post-card`、`.prose`、`header.site`、`footer.site`，
或覆盖 `--reading-width`、`--surface`、`--radius` 等变量。
管理员需要自行保持自定义样式的对比度、响应式布局和可访问性。

## 控件与卡片

公共页面、后台以及 Rust 渲染的登录、安装和设置页共享 Material 3 基础样式。
控件显式声明操作层级，不能依赖 `submit` 或链接元素自动变成主按钮：

| 样式 | 使用场景 |
|---|---|
| `filled` | 保存、上传、创建等当前流程的主要完成操作 |
| `tonal` | 选择封面、启用主题等需要强调的次要操作，使用 secondary container 色彩角色 |
| `outlined` | 中等强调的替代操作，背景透明 |
| `text` | 刷新、关闭、卡片内操作等低强调动作 |
| `elevated` | 仅在复杂背景上确实需要视觉分离时使用 |

图标按钮使用 `icon-button` 与相应强调样式，提供描述动作的无障碍名称；Dock 将导航和操作连续排列，不显示分隔线或分栏。
普通控件至少保留 48px 点击目标，悬停/焦点/按下采用状态层，禁用态不触发悬停反馈。
编辑器的编辑、预览、分栏使用连接式单选按钮组，选中态同时改变形状和颜色，保留 `aria-pressed`。
按当前 M3 Expressive 规范替代旧分段按钮；手机保持单行，桌面限制最大宽度。

卡片只组织单一主题的信息。默认 `card card-filled` 使用填充表面与 12px 圆角；
需要边界时用 `card-outlined`，需要抬升时用 `card-elevated`，避免同时叠加边框和阴影。
文章与首页小组件使用填充卡片；媒体库通过间距组织图片与操作，不再嵌套多层卡片。
自定义主题仍可覆盖 `--radius`、`--secondary-container`、`--on-secondary-container` 和 elevation 变量。

依据 Google 官方 [按钮规范](https://m3.material.io/components/buttons/guidelines)、
[图标按钮规范](https://m3.material.io/components/icon-buttons/guidelines)、
[卡片规范](https://m3.material.io/components/cards/guidelines)与
[按钮组规范](https://m3.material.io/components/button-groups/guidelines)。
FAB 只适合屏幕最重要的正向操作，因此不为每张卡片或工具栏动作另加浮动主按钮。
主题只影响公开站点，登录、setup 与后台保持可访问的内置样式。
Dock 中的外观图标可依次选择跟随系统、浅色、深色，保存在当前浏览器中。Dock 为纯图标，悬停提示和无障碍名称说明用途。

登录、安装和设置页通过内联 `material.css`、`forms.css`、`toasts.css` 复用控件与表面，
内置配色与后台默认蓝色一致，并读取同一浅深色偏好。输入框使用持续可见的相邻标签，
帮助文字通过 `aria-describedby` 关联；桌面限定宽度，手机按单列排布。
参考 [文本框指南](https://m3.material.io/components/text-fields/guidelines)。
Toast 采用同一表面、圆角与低强调图标关闭按钮，同时保留 ADR-0025 的四类颜色、顶部堆叠和时长。
这些是项目 Toast 的既有行为，区别于 [Snackbar 指南](https://m3.material.io/components/snackbar/guidelines)中的单条底部通知。

预览禁用脚本、表单与外部 CSS/字体，仅允许设置的背景图片 URL；线上可按管理员 CSS 引用其他资源。
文本作为文本转义，CSS 的 HTML 闭合符号转义。主题不是执行不可信代码的插件沙箱。

## 格式与持久化

示例包见 [material-teal.json](themes/material-teal.json)。`schema_version` 固定为 1；未知字段拒绝。
接口见 [OpenAPI](api/openapi.json)：GET /api/v1/theme 提供公开快照；
/api/v1/admin/themes 提供库操作；PUT /api/v1/admin/themes/active 启用或恢复默认。
写操作需要管理员会话、CSRF 和更新版本。启用时同时提交 theme_version（已预览的库版本）与 version（启用状态版本），过期任一版本返回 409。

第六条 expand 迁移新增 themes 与 theme_settings，不修改旧表；现有部署先执行 `sloray migrate up`。
主题与启用快照在 Postgres，备份包含全部记录，不在磁盘写入主题文件或修改 config.json。
启用/恢复在同一事务内生成 CDN purge outbox，worker 消费；文章 HTML 的 ETag 包含最终主题样式。

## 背景与模糊度

在主题工作台的“背景与玻璃效果”填背景图片地址，留空使用纯色。
图片地址支持同源 `/` 路径和 HTTPS，可粘贴媒体库中的图片公开地址。
背景模糊和面板模糊分别为 0–40px；背景遮罩为 0–100%，数值越高背景越淡。
修改即时预览，保存后再启用才影响公开站点。背景随主题导入、导出与备份。
图片由读者浏览器直接加载，后台和登录页保持内置纯色。
主题包的可选字段示例：

```json
"background": {"image_url":"https://cdn.example/wallpaper.webp","blur":12,"overlay":70,"panel_blur":24}
```

旧主题省略 background 时默认纯色、背景模糊 0、遮罩 70%、面板模糊 24px。

## 首页编排与独立刷新

主题工作台的“首页编排”显示纵向区块，可上移、下移、移除引言，或添加组件域。
文章列表必须保留且只能出现一次；最多一个引言、12 个区块，每个组件域最多 4 个小组件。
便笺可写标题和纯文字，标签从当前公开数据读取，页面组件列出已发布页面，RSS 提供订阅入口。
组件可向前调整顺序。没有组件的域自动移除。修改后先保存主题，再启用到全站。

导出包的 layout.home_rows 为可选数组，结构如下；旧包不含该字段时继续按 home_blocks 排列。

```json
[
  {"kind":"hero","title":"","widgets":[]},
  {"kind":"widgets","title":"随手探索","widgets":[
    {"kind":"note","title":"一则便笺","text":"留一点时间给阅读。"},
    {"kind":"tags","title":"标签","text":""}
  ]},
  {"kind":"posts","title":"文字档案","widgets":[]}
]
```

首次小组件加载采用 Astro server:defer；卡片右上角刷新只重新读取和渲染该卡片。
正文与文章列表不等待组件，也不会随组件刷新重载。读取失败可单独重试。
想恢复旧 home_blocks 布局，可以编辑“首页区块顺序”，该操作会清空新编排设置。

## 站点名称、Favicon 与阅读体验

在 `/admin/settings` 的“站点标识”设置名称和 Favicon，使用独立保存按钮。
名称同步到浏览器标题和 RSS；Dock 内的主页按钮使用配置的 Favicon，并在悬停时显示站点名称。
Favicon 填同源绝对路径或 HTTPS 图片地址，可从媒体库复制公开图片 URL；留空使用内置图标。
设置保存到 Postgres，带版本冲突提示；更新不会改动数据库或对象存储部署配置。
已有部署须先应用第八条迁移 `sloray migrate up`。

手机 Dock 折叠时位于底部中央，展开后移至右侧，以单列显示所有导航和操作。长列表在栏内滚动，收起按钮始终可见；Escape、点击外部或切页收起。深浅外观偏好仅保存在读者浏览器。
文章和独立页面在标题下显示摘要并保留目录，文章显示无背景的主色阅读进度条；独立页面无进度条。
编辑器提供格式工具及实时字数，Ctrl/⌘+S 保存。
文章 Dock 提供点赞、评论及有权限时的编辑入口；评论输入与回复选择在弹窗中，已审核评论列表保留在正文下方。
搜索图标打开黑色遮罩弹窗，确认后进入 `/search`；未提交评论离开时提示放弃，取消后保留内容。
后台编辑页的保存、发布、媒体、预览、删除入口集中在 Dock。自定义页面编辑器可选择内置 Material 图标。
局部切页保留 Dock 节点及动效时间，正文按前进/返回方向滑出淡出、滑入淡入，使用 MD3 缓动且无缩放。
Dock 操作增减时分别滑移淡入、淡出，保留的按钮平滑让位，胶囊表面同步改变尺寸和位置；减少动态效果时立即切换布局。图片按正文中的宽高属性占位，解码后由模糊聚焦至清晰并淡出色块。
后台顶部 Tab 持久保留在正文动画之外；旧正文完全退出后新正文才入场。
正文直接参与动画并跳过浏览器快照，主题小组件与预览保持实际尺寸，避免过渡中叠画或压缩。
操作提醒与错误使用彩色 Toast；图片尺寸读取失败时允许保存正文，恢复连接后再补齐。
目录随滚动高亮当前章节，桌面显示为右侧随动列表，手机为可展开菜单；点击章节自动收起，Escape 返回菜单。
目录使用清洗后正文的同一组标题与锚点，关闭 JavaScript 也保留列表。
超宽屏文章区域最大 1120px，正文最大 760px；其他公开列表按主题内容宽度（最高 1600px）限制。
所有动效尊重系统“减少动态效果”偏好。浏览器不支持 backdrop-filter 时使用实色表面。
