# Theme plugins

Go to `/login` to sign in with an administrator account, then in Admin go to **Themes** (主题) at `/admin/themes`.
A theme is a JSON + CSS data package. It does not load third-party JavaScript or Astro templates.

## Actions

- Create theme: Enter a name, colors, fonts, and layout. The preview updates in real time in a separate iframe.
- Import theme package: Select a JSON file. The file is validated and saved to the theme library. Importing does not enable the theme automatically.
- Save theme: Save the library record. When you modify the theme in use, the public site keeps the enabled snapshot.
- Enable theme: After saving, click **Enable theme** (启用主题) to copy the current package as the live snapshot. Refresh the public site to see it.
- Export theme package: Download the current edit (including unsaved changes) to share or back up.
- Restore defaults: Switch to the built-in theme and keep the theme library. You must switch away from an enabled theme before you can delete it.

If a version conflict occurs, your input is preserved. Export the current content, then reopen the Themes view to load the latest record.
Leaving unsaved edits prompts a warning. Imported files must not exceed 100 KB, and custom CSS must not exceed 65,536 bytes.

## Layout and CSS

The color options provide four Material color schemes: violet / teal / blue / rose. Font options are sans, serif, or mono. For sans and serif, English letters and numbers use the site-hosted Plus Jakarta Sans (variable weights 200–800). The home page timeline year, date pills, and countdown days use the site-hosted numeric subset of Google Sans Flex (SIL OFL 1.1). Chinese text uses the selected font family. mono uses the system monospace font, and code and math formulas each use a dedicated font.
Content width is 640–1600px. The top of the home page shows the author avatar and tagline (slogan) above the body container. When a background image is configured, the top displays the wallpaper as a cropped, sharp hero image, and the lower edge fades into the fixed blurred background; as you scroll down, the hero image scrolls out naturally with the page and a slight parallax. It remains a static hero image when reduced motion is enabled. Home page posts appear as single-column, full-width cards in reverse chronological order. The posts section does not show a heading by default; the cards themselves make the content identifiable. The heading appears only when you enter a section heading in the home page composition. The timeline vertical line is hidden behind the cards and aligned with the center of the date pills on the right. The month and day (Shanghai time zone, `MM/DD`) appear in a pill embedded in the card. When there is a hero image, the pill floats above the cover and does not obscure the body. When adjacent posts cross a year boundary, an enlarged year number serves as the backdrop between the upper and lower cards. When you paginate, the year of the last post on the previous page carries over. The tags view can use 1–3 columns of cards or a single-column list. Navigation is unified as a desktop sidebar and an expandable Dock at the bottom on mobile. The old navigation options are kept for compatibility and all follow this rule.
Home page sections are separated by commas: hero (intro), posts (posts, required), widgets (default widget area).
You can adjust the order and remove the intro or widget area. Sections cannot repeat.

In **Footer** (页脚), enter text, then click **Add footer link** (添加页脚链接) and enter a name and URL. You can add up to 16 links, and each name is limited to 80 characters. URLs support site paths such as `/about` and full HTTP(S) addresses. Use **Move forward** (前移) and **Move back** (后移) to change the display order. Text and links are centered on the same line and wrap automatically on narrow screens. When only links are filled in, the footer shows only the links. When everything is left blank, the site name is shown.

The footer is included when you preview, save, enable, and export a theme. The `layout.footer` text in older themes continues to display. The optional `footer_links` field in a theme package stores an ordered array, for example `[{"label":"About","url":"/about"},{"label":"RSS","url":"/rss.xml"}]`. When updating an existing theme, omitting this field keeps existing links, and passing an empty array clears the links.

In the **Social media icons** (社交媒体图标) area, enter a profile URL. The icons appear on the far left of the footer and link directly when clicked. The available platforms are GitHub, X, Mastodon, Bluesky, Bilibili, Zhihu, Juejin, Douban, YouTube, Telegram, Instagram, Facebook, TikTok, and RSS; each platform can be used at most once, and duplicate platforms are disabled in the drop-down. The icons use brand marks; link targets open in a new tab with `rel="noopener noreferrer me"`, and the accessible name comes from the platform name. The optional `social_links` field in a theme package stores an array, for example `[{"platform":"github","url":"https://github.com/you"},{"platform":"rss","url":"/rss.xml"}]`. When updating an existing theme, omitting this field keeps existing icons, and passing an empty array clears them.

**Mobile Dock** (手机 Dock) lets you choose which buttons appear directly for Home, article body, pages, search, Admin, and the two editor views.
Home, published page links, save, and publish can each be checked separately. When there are many pinned items on mobile, you can swipe horizontally,
and the remaining buttons are available from the expanded menu. On desktop, all buttons appear in a connected pill below the main Dock.
The rules are saved with the theme and are included when the theme is enabled, imported, and exported; they are represented by the optional `mobile_dock` field in the theme package.
View types that are not configured use the default group; custom groups follow the checked results; page links use `page:<slug>`.

CSS can use `.hero`, `.post-list`, `.post-card`, `.prose`, `header.site`, and `footer.site`,
or override variables such as `--reading-width`, `--surface`, and `--radius`.
Administrators must maintain contrast, responsive layout, and accessibility in their custom styles.

## Interface separators

The author and date below a post title, a set of links in the footer, and each level in a breadcrumb can all be separated by spacing first. When you genuinely need a visible dot, line, or arrow to separate adjacent content, draw it with SVG geometric elements or a Canvas path. The public site, Admin, the setup screen, and theme preview share this rule.

Do not use Unicode or ASCII characters as structural separators, for example by inserting `・` between the author and date or `|` between two links. This also applies to HTML entities, the CSS pseudo-element `content`, SVG `<text>`, and the Canvas text API. Punctuation, date formats, and code syntax in the body are still written with their own meanings.

Set purely decorative graphics to `aria-hidden="true"` and keep them out of the keyboard focus order. Express breadcrumb levels with a navigation region and an ordered list, and mark the current location with `aria-current="page"`. Even if readers cannot see the separator graphics, they can still tell which level they are on and where they are.

## Controls and cards

Public-facing views, Admin (including settings), and the Rust-rendered login and setup screens share the Material 3 base styles.
Controls declare their action hierarchy explicitly; do not rely on `submit` or link elements to become primary buttons automatically:

| Style | Usage |
|---|---|
| `filled` | Primary completion actions in the current flow, such as save, upload, and create |
| `tonal` | Secondary actions that need emphasis, such as choosing a cover or enabling a theme; uses the secondary container color role |
| `outlined` | Alternative actions with medium emphasis; transparent background |
| `text` | Low-emphasis actions such as refresh, close, and in-card actions |
| `elevated` | Use only when visual separation from a complex background is genuinely needed |

Icon buttons use `icon-button` and the corresponding emphasis style, and provide an accessible name that describes the action. The Dock arranges navigation and actions continuously, with no separators or columns.
Regular controls keep a click target of at least 48px, use state layers for hover/focus/pressed, and do not trigger hover feedback when disabled.
The editor's edit, preview, and split views use a connected radio button group; the selected state changes both shape and color, and `aria-pressed` is kept.
Replace old segmented buttons according to the current M3 Expressive specification. On mobile, keep a single line; on desktop, limit the maximum width.

Cards organize information for a single topic only. The default `card card-filled` uses a filled surface and a 12px corner radius.
Use `card-outlined` when you need a boundary, and `card-elevated` when you need elevation; avoid combining a border and a shadow.
The home page intro, posts, and widgets share `--shape-extra-large` (28px by default). The home page body container and top profile bar use Material 3 Expressive corner radius and motion tokens. Post titles wrap in full, and summaries show at most three lines. Covers lazy-load as needed. When the screen is narrower than 48rem, the cover fills the bottom of the card and fades in downward from below the text. Wider screens use the right half of the cover. The gradient curve of adjacent covers on the timeline refits based on the visible text and card spacing; a single cover and no-script browsing use a linear gradient.
Each post card on the home page is a link named after its title. On hover, keyboard focus, or touch press, the card surface, title, date pill, and the timeline behind the card highlight together. In pressed and focused states, the pill runs the M3 Expressive shape transition in sync.
The media library organizes images and actions through spacing.
Custom themes can still override `--radius`, `--secondary-container`, `--on-secondary-container`, and elevation variables.

Based on Google's official [button guidelines](https://m3.material.io/components/buttons/guidelines),
[icon button guidelines](https://m3.material.io/components/icon-buttons/guidelines),
[card guidelines](https://m3.material.io/components/cards/guidelines), and
[button group guidelines](https://m3.material.io/components/button-groups/guidelines).
A FAB is suitable only for the most important positive action on the screen, so do not add a separate floating primary button for each card or toolbar action.
Theme colors and custom CSS apply to the public site. Login, setup, and Admin use built-in styles. The Admin Dock can use the grouping configuration of the enabled theme.
The appearance icon in the Dock cycles through follow system, light, and dark and is saved in the current browser. The Dock is icon-only; hover tooltips and accessible names explain its purpose.

The emergency settings screen for login, setup, and the API loopback port reuses controls and surfaces by inlining `material.css`, `forms.css`, and `toasts.css`,
matches the built-in color scheme to Admin's default blue, and reads the same light/dark preference. Input fields use persistently visible adjacent labels,
and help text is associated through `aria-describedby`. Width is constrained on desktop, and mobile uses a single-column layout.
See the [text field guidelines](https://m3.material.io/components/text-fields/guidelines).
Toasts use the same surface, corner radius, and low-emphasis icon close button while retaining the four color types, top stacking, and durations from ADR-0025.
These are existing behaviors of the project's toasts, unlike the single bottom notification in the [Snackbar guidelines](https://m3.material.io/components/snackbar/guidelines).

The preview disables scripts, forms, and external CSS/fonts, and allows only the configured background image URL. In production, administrator CSS can reference other resources.
Text is escaped as text, and HTML closing sequences in CSS are escaped. A theme is not a plugin sandbox for executing untrusted code.

## Format and persistence

See [material-teal.json](themes/material-teal.json) for an example package. `schema_version` is fixed at 1, and unknown fields are rejected.
See [OpenAPI](api/openapi.json) for the API: GET /api/v1/theme provides the public snapshot,
/api/v1/admin/themes provides library operations, and PUT /api/v1/admin/themes/active enables a theme or restores defaults.
Write operations require an administrator session, CSRF, and an up-to-date version. When enabling, submit both theme_version (the previewed library version) and version (the enabled-state version). If either version is stale, the API returns 409.

The sixth expand migration adds themes and theme_settings without modifying old tables. Existing deployments run `sloray migrate up` first.
Themes and activation snapshots are in Postgres; backups include all records, no theme files are written to disk, and config.json is not modified.
Enabling/restoring generates a CDN purge outbox in the same transaction, which a worker consumes. The ETag of post HTML includes the final theme styles.

## Background and blur

In the theme workbench’s **Background and glass effects** (背景与玻璃效果), enter the background image URL. Leave it blank to use a solid color.
Image URLs support same-origin `/` paths and HTTPS; you can paste the public image URL from the media library.
Background blur and panel blur each range from 0–40px. The background overlay ranges from 0–100%; higher values make the background lighter.
Changes preview immediately; they affect the public site only after you save and then enable them. Backgrounds are included with theme import, export, and backups.
Readers’ browsers load images directly; the Admin and login page keep the built-in solid color.
On first open, full-page refresh, or wallpaper change, the image fades in place over 500ms after decoding. In-site page switches and back/forward reuse the same image background, so posts are immediately readable.
Reduce motion (减少动态效果), disabled JavaScript, and theme preview all use a static background. If image loading fails, the theme’s base color is shown.
Example optional field in a theme package:

```json
"background": {"image_url":"https://cdn.example/wallpaper.webp","blur":12,"overlay":70,"panel_blur":24}
```

When an old theme omits background, the defaults are a solid color, background blur 0, overlay 70%, and panel blur 24px.

## Home layout and independent refresh

The **Home layout** (首页编排) in the theme workbench displays vertical blocks. You can move them up or down, remove the hero, or add a widget area.
The post list must be retained and can appear only once. There can be at most one hero and 12 blocks, with at most 4 widgets per widget area.
The default widget area provides Explore tags, countdown calendar, and guest messages. Cards in the same row align at equal height; components with less content center within the extra space and do not leave a blank gap below. Custom layout supports Explore tags (`tags`), countdown calendar (`countdown`), guest messages (`messages`), and static note (`note`). The old page directory (`pages`) and subscription (`subscribe`) widgets have been removed. The countdown calendar can be configured with up to 8 Gregorian calendar events (leave blank to count down to the next Gregorian New Year by default). Guest messages let readers submit messages on the home page and reuse the site-wide comment auto-moderation and human verification mechanisms. In the Admin, you can manage them in the review queue at `/admin/messages`; spam messages can be permanently deleted from the same queue.
Components can be moved earlier in the order. Areas without components are removed automatically. After changes, save the theme first, then enable it site-wide.

`layout.home_rows` in an export package is an optional array with the following structure. If an old package does not contain this field, it continues to use the `home_blocks` arrangement.

```json
[
  {"kind":"hero","title":"","widgets":[]},
  {"kind":"widgets","title":"Explore","widgets":[
    {"kind":"tags","title":"Explore tags","text":""},
    {"kind":"countdown","title":"Countdown calendar","text":"","items":[{"title":"New Year","date":"2027-01-01"}]},
    {"kind":"messages","title":"Messages","text":"Leave a trace of your visit."}
  ]},
  {"kind":"posts","title":"Archive","widgets":[]}
]
```

The home page groups and displays tags by co-occurrence in public posts. Each group title comes from a pair of tags in the group that often appear together,
tag links in the group use the same appearance and each points to its corresponding archive. Readers can expand multiple topics at once, and expanded groups are retained when the widget refreshes.
The complete tag directory is at `/tags`, with up to 48 tags per page. Expanding topics, visiting archives, and paging through the directory all support script-free browsing.

Explore tags and the countdown calendar render synchronously with the first screen. Guest messages and notes use Astro server islands on first load. The note displays its configured text directly in the placeholder,
guest messages reserve list space in the placeholder and support expanding a write-message form. The refresh control in the upper-right only rereads this card, and focus remains on the button.
If reading fails, the existing content is retained. When motion is enabled, new content fades in over 150ms.
To restore the old home_blocks layout, edit **Home block order** (首页区块顺序); this clears the new layout settings.

When a Mermaid diagram comes within 1000px of the viewport, prepare sandboxes one by one and run the engine during idle time after the page finishes loading.
Only when it comes within 200px is the source sent and drawn. Prewarming does not change the diagram frame size; distant diagrams are not loaded early, and hidden tabs pause the prewarming queue.
Theme changes reuse the original sandbox and engine. Leaving the page or replacing the preview releases the instance. The diagram source continues to serve as the error and script-free fallback.

## Site name, favicon, and reading experience

In **Site identity** (站点标识) at `/admin/settings`, set the name and favicon using a separate save button.
The name syncs to the browser title and RSS. The home button in the Dock uses the configured favicon and shows the site name on hover.
For the favicon, enter a same-origin absolute path or HTTPS image URL; you can copy a public image URL from the media library. Leave it blank to use the built-in icon.
Settings are saved to Postgres with version conflict prompts. Updates do not change the database or object storage deployment configuration.
Existing deployments must first apply the eighth migration, `sloray migrate up`.

The home, search, and post like/comment controls in the mobile Dock always stay in their original positions in the bottom bar. The expand button first leaves the bottom bar and moves to the right, then expands the previously hidden navigation and actions in a single column. These extra entries do not duplicate common icons. Long lists scroll within the sidebar, and the collapse button remains visible. Press Escape or click a non-link area outside to collapse. Page switches, refreshes, and breakpoint round-trips preserve the expanded selection. The expanded state and light/dark appearance preferences are stored only in the reader’s browser.
Posts and pages show the summary below the title and retain the table of contents. Posts show a backgroundless primary-color reading progress bar; pages have no progress bar.
The editor provides formatting tools and a live word count; press Ctrl/⌘+S to save.
The post Dock provides like, comment, and edit entry points when you have permission. Approved comments appear below the article body. When writing a comment, the quote menu in the toolbar lists the nicknames and article body summaries of comments on this page; a selected quote appears as a removable chip. Click the smiley face to open the emoticon panel; the selected emoticon is inserted at the cursor. [Material menu](https://material-web.dev/components/menu/), [input chip](https://material-web.dev/components/chip/).
The search icon opens a black overlay dialog; after you confirm, you go to `/search`. If you leave without submitting a comment, a discard prompt appears; canceling keeps the content.
The save, publish, media, preview, and delete entry points on the Admin edit page are grouped in the Dock. The custom page editor can select built-in Material icons.
Partial page switches preserve the Dock nodes and animation timing; the article body fades out in place while losing focus and fades in while gaining focus, using MD3 easing with no translation or scaling.
New Dock actions slide and fade in; disappearing actions quickly blur and dissolve within 160ms, and the pill surface morphs in sync. Expanding the mobile sidebar does not move existing bottom bar icons. When Reduce motion is enabled, the layout switches immediately. Images reserve space according to the width and height attributes in the article body; after decoding, they go from blurred to focused and clear, fading out the color block.

Dock links and buttons share a hover state layer: `--dock-hover-opacity` defaults to `.08`, and for press/keyboard focus
`--dock-pressed-opacity` defaults to `.12`. Selected items also retain the same feedback. Hover colors and state layers use
`--dock-hover-duration` (200ms) and `--dock-hover-easing` (MD3 standard), and icons no longer rotate individually.
While holding, buttons shrink to `--dock-press-scale` (`.9`); press/release durations are controlled respectively by
`--dock-press-duration` (100ms) and `--dock-release-duration` (200ms). The Dock does not stack expanding ripples.
Pill and button positions on page switch uniformly use a slow-start MD3 standard curve, retaining real surface width/height morphing to maintain rounded corners and shadows.
Layout measurement occurs before batch insertion of exiting copies, avoiding one-by-one reflows when there are many buttons. When Reduce motion is enabled, scaling and transitions are disabled.
The top tabs in the Admin remain persistent outside the article body animation. The new article body enters only after the old one has fully exited.
The article body participates directly in the animation and skips browser snapshots; theme widgets and previews retain their actual size to avoid overlapping or compression during the transition.
Operation notices and errors use colored toasts. If reading image dimensions fails, you can still save the article body and fill them in after the connection recovers.
**Chapters** (章节) highlight the current position as you scroll. On desktop, they appear as a follow-along list on the right; on mobile, as an expandable menu overlaying the article body. Clicking a chapter collapses the menu automatically; press Escape to return to the menu.
The current title always remains after **Chapters** in the mobile menu and does not move when expanded or collapsed. When you read into the previous or next chapter, the current title switches in place like a scrolling counter.
Numbering is calculated from rendered heading levels: H1 is not numbered, H2 starts at `1`, and H3/H4 use `1.1`/`1.1.1`. When a parent level is missing, retain `0`, for example `0.1` and `2.0.1`.
The expanded list keeps the heading and hierarchy indentation on the left. Parent and child headings are connected by slightly thicker, lower-contrast comment-tree-style rounded lines. Smaller, dimmed JetBrains Mono numbers follow the heading and wrap naturally with the text.
When the mobile chapter container is no wider than 300px, numbering is hidden to prioritize space for headings. The desktop sidebar is 256px wide and uses tighter tree indentation to retain numbering after headings.
Each heading has a hollow circle before it, with its center aligned to the center of the highlighted pill’s left end, and the heading follows immediately. Circles and connecting lines share a 2px line width; the current chapter’s circle brightens moderately with the highlight.
Lines extend from the lower edge of the parent circle to the bottom of the row and connect continuously to the left edge of child circles, supporting multi-line headings. The last branch keeps only the rounded bend to avoid overlapping straight lines forming a protruding end.
The top and bottom edges of the current title scroll area and the expanded list use gradient masks; masks are disabled in forced high-contrast mode.
Chapters, Markdown collapses, revision diffs, upload details, and Dock secondary lists share the MD3 enter decelerate/exit accelerate curve. Expand and collapse read 350ms/200ms duration tokens respectively.
The table of contents uses the same set of headings and anchors from the sanitized article body, and the list remains even with JavaScript disabled.
On ultra-wide screens, the post area is at most 1120px and the article body is at most 760px. Other public lists are limited by the theme content width (up to 1600px).
All animations respect the system Reduce motion preference. When the browser does not support `backdrop-filter`, solid surfaces are used.
