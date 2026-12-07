# Admin

On a single-author blog, sign in directly at `/login`. Guest navigation does not show writing or sign-in entries. After successful sign-in, you enter post management, and the **Admin** (管理后台) entry is shown. Visiting `/login` again returns you to Admin.
Admin navigation provides posts, tags, pages, media, comments, account, and settings in one place.
The top Tab is outside the body animation. Partial page switches preserve navigation nodes and update the current option. The Admin Dock uses a server icon.
Action feedback appears as Toasts: blue for information, green for success, yellow for reminders, and red for errors. Toasts can be closed manually.
Toasts use an opaque tinted fill surface and a 48px icon close button; both light and dark themes use shared semantic colors.
At most four are shown. Information and success toasts are shown for 6 seconds. Reminder and error toasts are shown for 12 seconds. They pause on hover or focus.
The sign-in and settings pages use the same built-in blue palette, filled cards, and outlined inputs as Admin. The pages follow the light or dark preference saved by the browser.
Settings are grouped by site identity, public address, storage, image cache, and database. Site identity is saved separately.
The mobile settings page uses the public Dock. Expanded selections persist across page switches, refreshes, and breakpoint round trips. Full navigation is retained without JavaScript.
Passwords and saved keys are not echoed back; leaving a key input blank still means keeping the original value.

## Posts and Markdown writing

Click **New post** (新建文章), and fill in the title, address, and body. Addresses use letters, numbers, hyphens, or underscores.
The public address is `/posts/<address>`. The editor supports edit-only, preview-only, and split views. Markdown syntax is highlighted in the body source. The preview updates automatically as you type.
When you switch views, content loses and regains focus in place. The edit and preview panes narrow or expand accordingly. Switching is instant when reduced motion is enabled on the system.
In split view, moving the cursor aligns the corresponding preview block to the cursor's height. When you scroll either pane, the other pane aligns to the Markdown block at the center of the viewport.
The highlight box around the current preview block moves and resizes smoothly. Expanding or collapsing Base64 preserves the current reading position.
The character count next to the body title counts body characters in the preview, excluding whitespace, Markdown formatting markers, image attributes, and generated navigation markers.
The round button next to **Split** (分栏) expands the Markdown formatting bar.
In the upper-right corner of the editor, you can record notes visible only to editors. Notes are saved with the post or page. The adjacent **Immersive editing** (沉浸编辑) fills the viewport with the body editor. Click it again or press Esc to return.
When switching immersive mode, the editor expands and contracts smoothly. The two panes use their own available scroll heights. The formatting bar and notes panel also have expand and collapse transitions.
Save and Publish are shown by default in the mobile bottom Dock and can be adjusted independently in the theme.
Preview, public posts, and pages share Markdown rendering and HTML sanitization. Body content supports GFM tables, task lists, strikethrough, and autolinks, as well as footnotes, collapsible details, and nested blockquotes.
Write `> [!WARNING]` alone on the first line of a blockquote, then write the warning body with `>`. The same syntax supports `NOTE`, `TIP`, `IMPORTANT`, and `CAUTION`; each alert type has a Chinese label and icon.
Put a flowchart or sequence diagram in a code fence marked `mermaid`; scroll near it to see the diagram.
On save, the editor writes the rendered diagram's width and height to the `placeholder` attribute on the first line of the fence. Public body content and preview use this attribute to reserve space in advance, and the rendered diagram keeps the same height. Save again after changing the diagram source to update the dimensions. Older diagrams without valid dimensions also get a fixed-ratio placeholder area.
Using the wheel or swiping directly on the diagram continues scrolling the page. When a tall diagram exceeds the visible range, a **Drag diagram** (拖动图表) handle appears in the lower-left corner.
You can drag while holding, use the wheel on the handle, or focus it and pan with the arrow keys and Page Up/Page Down keys.
Use the button in the upper-right corner of the diagram to copy the Mermaid source. When JavaScript is disabled, the page shows the source directly.
Use `$d_1$` to insert an inline formula in a paragraph. Display formulas can be written between two `$$` lines or in a `math` code fence.
Public pages and the writing preview share server-side math typesetting, and formulas prefer the local Times New Roman. Code uses JetBrains Mono distributed with the site build and does not request external font services. Chinese characters fall back to the site font. Long formulas with fractions or summations can scroll horizontally on narrow screens.
You can paste the [test Markdown](markdown-sample.md) into the body field to compare the table of contents, blockquotes, alerts, diagrams, and formulas in the preview and on the public page.

**State after save** (保存后状态) determines the action of the Dock Save button: save draft, save changes, or save scheduled release. The Publish button makes the post public immediately.
Drafts are visible only in Admin. Scheduled release requires a future Beijing time and a running worker.
Ctrl/Cmd+S saves. The browser prompts when you leave unsaved content. If a version conflict or duplicate address occurs, your input is preserved. Change the address or copy the body as prompted, then reload. After editing a post, you can view its revision history.

On the post edit page, **Source and license** (来源与许可) lets you set each post as original, reposted, or translated and choose a CC license and version.
Older posts and new original posts use CC BY-NC-SA 4.0 by default. When switching to reposted or translated, fill in the original author and original link, and you can also add the original title.
If the original work is marked with a CC license, choose the corresponding terms and version from the original. When you select **Not declared** (未声明), the card at the end of the post shows **No CC license specified** (未注明 CC 协议).
After release, readers can find the post permalink, attribution, date, and license description between the tags and comments. Translated posts list the original author and translator separately.

The post editor shows a **Thumbnail** (缩略图) button after large-image Markdown that lacks a thumbnail. The generated result is written to the current editor area. It takes effect only after you click Save or Publish.
Long Base64 thumbnails in the body are collapsed by default. You can select the thumbnail marker directly and replace it, or click **Expand Base64** (展开 Base64) to edit the full value.
**Batch-fill thumbnails** (批量补全缩略图) on the post management page checks all posts the current account can edit. It only fills in images whose long edge exceeds 3840px and that lack thumbnails.
Posts successfully filled in produce revisions; posts with version conflicts can be retried after this round ends.

Open the media picker to select or drag in multiple PNG, JPEG, or WebP files at once, or page through the media library to reuse finished images.
Choose photo or standard quality once per batch; the upload queue shows per-image and per-tier progress. You can cancel the current transfer or retry failed items.
Click a photo to add it to the selection. Use handles or the Move up and Move down buttons to reorder the gallery, then edit each image's alt text, location, and shooting parameters.
When inserting a single image, you can enter a caption. Public location and shooting parameters can be viewed with the **Shooting info** (拍摄信息) button in the lightbox.
After you click **Insert image** (插入图片) or **Insert gallery** (插入相册), the body updates at the last edit cursor and can be undone in one step.
**Copy Markdown** (复制 Markdown) provides a separate copy entry. If clipboard permission is denied, a selectable link appears below.
Set a cover with **Set as cover** (设为封面) in the media picker, or use **Remove cover** (移除封面). It takes effect after you save the post.
For upload error details and retries, see the [media documentation](media.md).
**Clean bucket** (清理存储桶) on the media management page first previews the number of objects in the public bucket that exceed the grace period and are not referenced by image records or upload permits. After confirmation, it deletes the objects and purges the CDN. For details, see the [media guide](media.md).

## Tag links

In **Tags** (标签), you can find existing tags by name or link name. Each row shows the current address; after changing the link name, click **Save** (保存).
For example, if you set the link name of **Photography** (摄影) to `photography`, readers can access that group of posts at `/tags/photography`.
You can still tag posts with Photography in the post editor. The original address and addresses used previously redirect directly to the current address and are retained for this tag.
Only tags with public posts appear on the tag page and sitemap that readers can access.
When you delete a post, if no other undeleted post continues to use a tag, that tag and all its historical links are reclaimed in the same transaction. Tags shared with other posts are unaffected.

## Pages

In **Pages** (页面) in Admin, create or edit a page. Choose a reading-width or wide layout and a simple or theme-color page header. In **Page blocks** (页面区块), move the main body or add Markdown, action buttons, friend-link groups, a friend-link application form, or a custom widget. Use the Move up and Move down buttons to arrange blocks and sites within a group.

**Preview full page** (预览整页) opens the current edited content in a new tab. Saving updates the appearance, blocks, and navigation together. Revision history retains the previous five versions; you can load one into the editor, then preview and save.

Custom widgets can have separate HTML, CSS, and TypeScript, and a display height from 120 to 1200 pixels. Write the widget's behavior in the TypeScript box; the page compiles it and runs it in an isolated sandbox iframe. Styles apply within the widget, and code can access the widget's own DOM. Compile syntax errors mark the line and column in the full-page preview. You can fill in only HTML or CSS.

Widgets can load HTTPS images, fonts, audio, and video. Script network requests, external scripts, and form submissions are restricted by the sandbox policy. Regular Markdown continues to use the existing safe rendering pipeline.

### Friend-link applications and review

After upgrading, you can enter **Friend links** (友链) from site navigation; the default address is `/friends`. If the address is already taken, the system tries `/friends-2` and then `/friends-3` in order. The site owner can rename it, adjust its navigation, or withdraw the page like any other page. The **About** (关于) page uses a circled information icon. Pages that previously used another icon continue to use the site owner's choice.

A guest clicks **Submit application** (填写申请) and fills in the site name and URL, with an optional one-sentence introduction and avatar URL. Applications are visible only in Admin before review. In **Pages → Friend-link applications** (页面 → 友链申请), view the full URL, select a group for inclusion, and click **Include** (收录), or click **Reject** (拒绝). Approved sites appear in that group immediately. Review records can be viewed by status. If someone adjusted the group at the same time, check the new group and try again. The site owner can also add, edit, move, or remove entries directly in a friend-link group.

Remove all application blocks and save to close new applications on that page. To open applications on another page, add an application block and at least one friend-link group for inclusion.

### Page addresses and navigation

Page addresses are at the root path; for example, `about` corresponds to `/about`. System paths such as `login`, `admin`, and `posts` are not available.
Saving a draft does not make the page public. Release takes effect immediately and does not require a frontend build.
When **Show in site navigation** (显示在站点导航中) is selected, released pages appear in navigation. A smaller sort number places the page earlier.
Released pages that are not shown in navigation remain directly accessible and are included in the sitemap. After withdrawing to draft or deleting, they return 404.
After you change a page address, the old address returns 404 and does not redirect automatically.

The fifth migration creates the default About page. The 21st and 22nd migrations add blocks, revisions, the default friend-link page, and the review queue.
When updating an existing deployment, run `sloray migrate up` first following the normal release process. Page updates and CDN purge tasks are committed in the same database statement. Run the worker to consume the outbox. `404` remains an application error page, uses a separate dark error view, and keeps the 404 status.

## Site owner account

Open **Account** (账号) in Admin to save an avatar or change your password separately. For the avatar, you can use the first character of your nickname, match automatically by email, or choose a source from GitHub, Cravatar, and QQ. Each source has a shortcut to the corresponding website next to it. To change your password, enter the current password and confirm the new password; after saving, all devices must sign in again.

After upgrading an old site, the earliest-created admin retains sign-in permission. Existing post, revision, and comment attribution for other accounts remains visible. GitHub readers continue to authenticate by email through the comment box.

All Admin pages provide sign-out. Axum serves the settings page and other Admin pages and supports partial page switches and native form saves. The backend validates permissions, CSRF, and configuration, then updates atomically on success. For field, setup wizard, and key semantics, see [settings bindings](settings.md).

## Themes and appearance

**Theme** (主题) in Admin can import/export JSON + CSS theme packages, preview colors, fonts, widths, navigation, and homepage blocks, and explicitly enable the theme after saving.
**Background and glass effects** (背景与玻璃效果) can set an image address, background blur, overlay, and panel blur. Leave it blank to restore a solid color; for details, see [theme plugins](themes.md#background-and-blur).
Error styles do not apply to Admin. You can restore defaults at any time. For details and examples, see the [theme guide](themes.md).
The entire site uses Material 3 icons and semantic styles, and the appearance button on public pages supports follow system, light, and dark.

**Theme → Homepage layout** (主题 → 首页编排) lets you adjust block order and configure the notes, tags, pages, and RSS widget areas.
**Settings → Site identity** (设置 → 站点标识) saves the site name and Favicon separately. For more information, see the [theme guide](themes.md#home-layout-and-independent-refresh).

## Page Dock and editing actions

In the post and custom page editor, Save, Publish, media selection, preview of released content, and delete entries are in the Dock. On mobile, expand the Dock first to view editing actions. The state selector retains Draft / Publish now / Scheduled post release. The Save icon saves according to the current state. The Publish icon publishes immediately, and Ctrl/⌘+S saves according to the current state. The corresponding actions are disabled during requests; version conflicts or save failures preserve the form.

A custom page's **Dock icon** (Dock 图标) is selected from the local Material icon set and saved with the page's version.

When you save body images, SloRAY fills in the original width and height attributes and retains them with the body and revision history. Markdown copied from the media library
already includes dimensions. When saving, SloRAY prefers to reuse original image metadata from the media library; covers reference stored media dimensions directly.

External body images whose dimensions cannot be read can still be saved, with a yellow toast reminder. After you fix the link and save again, or enter known width and height, the aspect ratio is filled in. If the save API fails, a red toast appears and form input is retained. Saving an old body again fills in the original aspect ratio; for detailed syntax, see the [media guide](media.md).
Only pages that are published and have navigation enabled appear in the public Dock; navigation sort rules remain unchanged.
Old clients that omit the icon field default to article. Invalid names are rejected by the business layer and database.
For existing deployments, run `sloray migrate up` first to complete the data upgrade for icon options and page layout.

An excerpt appears below the title of a public post. The moderated comment list remains below the article body.
Reading progress for posts shows only the theme's primary-color bar, with a transparent background. Pages do not show reading progress.
Like, comment, and edit entry points appear in the Dock based on the current resource and sign-in permissions; the Rust API continues to validate permissions and CSRF.
Click **Quote** (引用) below a comment to bring that comment into the editor, then select more quotes from the current page. **View this thread only** (只看此串) reads the same discussion in chronological order; click a quote card to locate the original text. If a quoted comment has its approval revoked, only a notice that it is not visible appears; other comments continue to be moderated independently.
Use the question mark next to the comment area and the **Write a comment** (写评论) title to view the supported Markdown formats, avatar sources, and personal website instructions. The kaomoji picker is grouped by mood and supports Chinese search. Selecting a kaomoji inserts it at the cursor or replaces the selected text. Closing the comment box keeps the draft for this page; before you switch pages, you are prompted whether to discard it.
Regular guests and GitHub readers can optionally enter a personal website for this comment. After the comment is public, click the avatar or the nickname's first-letter avatar to open the website in a new tab. The moderation card shows the full address.
Guests enter a nickname and email address; FCaptcha verification runs automatically on submission. If a checkbox appears, select it and click **Submit for review** (提交审核) again. The draft is retained during additional verification, timeouts, or retries.
Select **Verify email with GitHub** (通过 GitHub 验证邮箱) to choose a posting address from your verified email addresses. You can verify this way for both homepage messages and post comments; after authorization completes, you return to the page where you started verification. A green check mark next to the nickname indicates that the comment was posted by the owner of the selected email address after GitHub verification. Entering the same email address directly does not show the check mark. By default, all comments go to manual review.

The site owner can enable auto-approval in **Comment moderation → Automatic moderation rules** (评论审核 → 自动审核规则), separately selecting GitHub-authenticated readers and guests who pass human verification. Comments whose body length, URL count, and quote count are all within the limits and that do not match a review-hold term are published immediately. Each HTTP(S) prefix in the body counts as one URL; entering a personal website counts as one more. Review-hold terms are matched literally in nicknames and bodies, ignoring case. Rules apply only to new submissions; the moderation card retains the reason for the decision at submission time. Authors can moderate comments on their own posts; the site owner can moderate comments site-wide.

In the **Spam comments** (垃圾评论) tab and the homepage message **Spam messages** (垃圾留言) tab, each record has a **Delete** (删除) button. Deleting permanently removes this content and cannot be undone after confirmation; the pending review and approved tabs do not provide this button, and an accidental click only changes the status. **Approve** (通过) and **Move back to pending review** (移回待审核) remain reversible actions; to correct a mistaken decision, first revert it and then review again.

After you sign in to this site, the comment box shows your account nickname and email address, and you can post directly. A blue check mark next to the nickname, along with **Site owner** (站长) or **Site author** (本站作者), shows the role at the time of posting. Email is used only for the avatar and is not shown on public pages.
