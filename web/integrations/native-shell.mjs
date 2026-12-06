import { mkdir, readdir, readFile, rename, rm, stat, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

// Build-only routes emit private HTML from the real Astro layout. Axum fills
// the checked slots and owns the response status.
const PAGES = {
  '404': html => ({ '404.html': toSlots(html) }),
  tags: tagsArtifacts,
  'tag-detail': html => ({ 'tag-detail.html': publicDocument(html, tagDetailSlots) }),
  'tag-detail-404': html => ({ 'tag-detail-404.html': toSlots(html) }),
  search: html => ({ 'search.html': publicDocument(html, searchSlots) }),
  article: articleArtifacts,
  'article-404': html => ({ 'article-404.html': toSlots(html) }),
  'article-unavailable': html => ({ 'article-unavailable.html': publicDocument(html, publicSlots) }),
  page: pageArtifacts,
  'page-unavailable': html => ({ 'page-unavailable.html': publicDocument(html, publicSlots) }),
  'page-preview': pagePreviewArtifacts,
  'page-preview-unavailable': html => ({ 'page-preview-unavailable.html': publicDocument(html, pagePreviewSlots) }),
  home: homeArtifacts,
  'admin-posts': adminPostsArtifacts,
  'admin-themes': html => ({ 'admin-themes.html': publicDocument(html, adminSlots) }),
  'admin-themes-forbidden': html => ({ 'admin-themes-forbidden.html': publicDocument(html, adminGuestSlots) }),
  'admin-media': html => ({ 'admin-media.html': publicDocument(html, adminSlots) }),
  'admin-media-forbidden': html => ({ 'admin-media-forbidden.html': publicDocument(html, adminSlots) }),
  'admin-media-unavailable': html => ({ 'admin-media-unavailable.html': publicDocument(html, adminGuestSlots) }),
  'admin-pages': html => ({ 'admin-pages.html': publicDocument(html, adminPagesSlots) }),
  'admin-pages-forbidden': html => ({ 'admin-pages-forbidden.html': publicDocument(html, adminSlots) }),
  'admin-pages-unavailable': html => ({ 'admin-pages-unavailable.html': publicDocument(html, adminGuestSlots) }),
  'admin-messages': html => ({ 'admin-messages.html': publicDocument(html, adminMessagesSlots) }),
  'admin-messages-unavailable': html => ({ 'admin-messages-unavailable.html': publicDocument(html, adminMessagesGuestSlots) }),
  'admin-comments': adminCommentsArtifacts,
  'admin-comments-unavailable': html => ({ 'admin-comments-unavailable.html': publicDocument(html, adminCommentsGuestSlots) }),
  'admin-tags': adminTagsArtifacts,
  'admin-tags-unavailable': html => ({ 'admin-tags-unavailable.html': publicDocument(html, adminTagsGuestSlots) }),
  'admin-friend-requests': html => ({ 'admin-friend-requests.html': publicDocument(html, adminFriendRequestsSlots) }),
  'admin-friend-requests-unavailable': html => ({ 'admin-friend-requests-unavailable.html': publicDocument(html, adminFriendRequestsGuestSlots) }),
  'admin-users': html => ({ 'admin-users.html': publicDocument(html, adminUsersSlots) }),
  'admin-users-unavailable': html => ({ 'admin-users-unavailable.html': publicDocument(html, adminUsersGuestSlots) }),
  'admin-settings': adminSettingsArtifacts,
  'admin-settings-unavailable': html => ({ 'admin-settings-unavailable.html': publicDocument(html, adminSettingsGuestSlots) }),
  'admin-post-editor': adminPostEditorArtifacts,
  'admin-post-editor-unavailable': html => ({ 'admin-post-editor-unavailable.html': publicDocument(html, adminPostEditorGuestSlots) }),
  'admin-page-editor': adminPageEditorArtifacts,
  'admin-page-editor-unavailable': html => ({ 'admin-page-editor-unavailable.html': publicDocument(html, adminPageEditorGuestSlots) }),
  'theme-workbench': themeWorkbenchArtifact,
};
const CLIENT_TREE = './__sloray-native-shell/';

export const SLOTS = Object.freeze({
  title: '__SLORAY_404_TITLE__',
  description: '__SLORAY_404_DESCRIPTION__',
  canonical: '__SLORAY_404_CANONICAL__',
  favicon: '__SLORAY_404_FAVICON__',
  rssTitle: '__SLORAY_404_RSS_TITLE__',
  baseCss: '__SLORAY_404_BASE_CSS__',
  customCss: '__SLORAY_404_CUSTOM_CSS__',
  postStyle: '__SLORAY_404_POST_STYLE__',
});

async function exists(url) {
  try {
    await stat(url);
    return true;
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
    return false;
  }
}

function replaceExactlyOnce(input, pattern, replacement, label) {
  const global = new RegExp(pattern.source, pattern.flags.includes('g') ? pattern.flags : `${pattern.flags}g`);
  const count = [...input.matchAll(global)].length;
  if (count !== 1) {
    throw new Error(`native-shell: expected exactly one ${label}, found ${count}`);
  }
  return input.replace(pattern, replacement);
}

/** Swap runtime values in the rendered shell for their slots. Fails loud. */
export function toSlots(html) {
  let out = html;

  // Whole document title (title slot means the complete <title> content).
  out = replaceExactlyOnce(out, /<title>[\s\S]*?<\/title>/, `<title>${SLOTS.title}</title>`, '<title> content');
  out = replaceExactlyOnce(
    out,
    /<meta name="description" content="[^"]*">/,
    `<meta name="description" content="${SLOTS.description}">`,
    'description meta',
  );
  out = replaceExactlyOnce(
    out,
    /<link rel="canonical" href="[^"]*">/,
    `<link rel="canonical" href="${SLOTS.canonical}">`,
    'canonical link',
  );
  out = replaceExactlyOnce(
    out,
    /<link rel="icon" href="[^"]*">/,
    `<link rel="icon" href="${SLOTS.favicon}">`,
    'favicon link',
  );
  out = replaceExactlyOnce(
    out,
    /(<link rel="alternate"[^>]*\stitle=")[^"]*(")/,
    `$1${SLOTS.rssTitle}$2`,
    'RSS alternate title',
  );
  out = replaceExactlyOnce(
    out,
    /data-post-style="[^"]*"/,
    `data-post-style="${SLOTS.postStyle}"`,
    'body data-post-style',
  );

  // BaseLayout marks its two runtime-filled <style> blocks with data-sloray.
  // Content sniffing is not usable any more: when stylesheets are inlined the
  // page CSS also declares the theme tokens, so more than one block matches.
  let base = 0;
  let custom = 0;
  out = out.replace(/<style data-sloray="(base|custom)">([\s\S]*?)<\/style>/g, (match, kind) => {
    if (kind === 'base') {
      base += 1;
      return `<style>${SLOTS.baseCss}</style>`;
    }
    custom += 1;
    return `<style>${SLOTS.customCss}</style>`;
  });
  if (base !== 1) throw new Error(`native-shell: expected one base theme <style>, found ${base}`);
  if (custom !== 1) throw new Error(`native-shell: expected one custom <style>, found ${custom}`);

  checkSlots(out, Object.values(SLOTS).map(slot => [slot, '', 1]));
  return out;
}

const publicSlots = [
  ['__SLORAY_TAGS_TITLE__', 'html-text', 1],
  ['__SLORAY_TAGS_DESCRIPTION__', 'html-attribute', 1],
  ['__SLORAY_TAGS_CANONICAL__', 'url-attribute', 1],
  ['__SLORAY_SITE_FAVICON__', 'url-attribute', 1],
  ['__SLORAY_DOCK_FAVICON__', 'url-attribute', 1],
  ['__SLORAY_SITE_NAME__', 'html-text-and-attribute', 3],
  ['__SLORAY_STYLE_BASE__', 'style-content', 1],
  ['__SLORAY_STYLE_CUSTOM__', 'style-content', 1],
  ['__SLORAY_BODY_POST_STYLE__', 'html-attribute', 1],
  ['__SLORAY_WALLPAPER_SRC_ATTR__', 'optional-attribute', 1],
  ['__SLORAY_WALLPAPER_BACKGROUND_ATTR__', 'optional-attribute', 1],
  ['__SLORAY_WALLPAPER_KEY__', 'html-attribute', 1],
  ['__SLORAY_NAV_CONTEXT__', 'json-attribute', 1],
  ['__SLORAY_NAV_PINNED__', 'json-attribute', 1],
  ['<!--sl:slot:nav-links-->', 'html-fragment', 1],
  ['<!--sl:slot:footer-content-->', 'html-fragment', 1],
];
const tagsSlots = [...publicSlots, ['<!--sl:slot:tags-body-->', 'html-fragment', 1]];
const tagDetailSlots = [...publicSlots, ['<!--sl:slot:tag-detail-body-->', 'html-fragment', 1]];
const searchSlots = [...publicSlots, ['<!--sl:slot:search-body-->', 'html-fragment', 1]];
const articleSlots = [
  ...publicSlots,
  ['<!--sl:slot:article-body-->', 'html-fragment', 1],
  ['<!--sl:slot:post-edit-action-->', 'html-fragment', 1],
];
const pageSlots = [
  ...publicSlots,
  ['<!--sl:slot:page-body-->', 'html-fragment', 1],
  ['<!--sl:slot:page-edit-action-->', 'html-fragment', 1],
];
const pagePreviewSlots = [...publicSlots, ['<!--sl:slot:page-preview-body-->', 'html-fragment', 1]];
const homeSlots = [
  ...publicSlots,
  ['<!--sl:slot:home-body-->', 'html-fragment', 1],
  ['<!--sl:slot:home-masthead-->', 'html-fragment', 1],
];
const adminGuestSlots = publicSlots.filter(([token]) => token !== '<!--sl:slot:footer-content-->');
const adminSlots = [...adminGuestSlots, ['__SLORAY_ADMIN_ACCOUNT_NAME__', 'html-text', 1]];
const adminPostsSlots = [
  ...adminSlots,
  ['<!--sl:slot:admin-posts-body-->', 'html-fragment', 1],
];
const adminPagesSlots = [
  ...adminSlots,
  ['<!--sl:slot:admin-pages-body-->', 'html-fragment', 1],
];
const adminMessagesSlots = [
  ...adminSlots,
  ['<!--sl:slot:admin-messages-body-->', 'html-fragment', 1],
];
const adminMessagesGuestSlots = [
  ...adminGuestSlots,
  ['<!--sl:slot:admin-messages-body-->', 'html-fragment', 1],
];
const commentsBodySlot = ['<!--sl:slot:admin-comments-body-->', 'html-fragment', 1];
const adminCommentsSlots = [...adminSlots, commentsBodySlot];
const adminCommentsGuestSlots = [...adminGuestSlots, commentsBodySlot];
const adminTagsBodySlot = ['<!--sl:slot:admin-tags-body-->', 'html-fragment', 1];
const adminTagsSlots = [...adminSlots, adminTagsBodySlot];
const adminTagsGuestSlots = [...adminGuestSlots, adminTagsBodySlot];
const adminFriendRequestsBodySlot = ['<!--sl:slot:admin-friend-requests-body-->', 'html-fragment', 1];
const adminFriendRequestsSlots = [...adminSlots, adminFriendRequestsBodySlot];
const adminFriendRequestsGuestSlots = [...adminGuestSlots, adminFriendRequestsBodySlot];
const adminUsersBodySlot = ['<!--sl:slot:admin-users-body-->', 'html-fragment', 1];
const adminUsersSlots = [...adminSlots, adminUsersBodySlot];
const adminUsersGuestSlots = [...adminGuestSlots, adminUsersBodySlot];
const adminSettingsBodySlot = ['<!--sl:slot:admin-settings-body-->', 'html-fragment', 1];
const adminSettingsSlots = [...adminSlots, adminSettingsBodySlot];
const adminSettingsGuestSlots = [...adminGuestSlots, adminSettingsBodySlot];
const postEditorBodySlot = ['<!--sl:slot:admin-post-editor-body-->', 'html-fragment', 1];
const adminPostEditorSlots = [...adminSlots, postEditorBodySlot, ['<!--sl:slot:post-editor-dock-delete-->', 'html-fragment', 1]];
const adminPostEditorGuestSlots = [...adminGuestSlots, postEditorBodySlot];
const pageEditorBodySlot = ['<!--sl:slot:admin-page-editor-body-->', 'html-fragment', 1];
const adminPageEditorSlots = [...adminSlots, pageEditorBodySlot, ['<!--sl:slot:page-editor-dock-delete-->', 'html-fragment', 1]];
const adminPageEditorGuestSlots = [...adminGuestSlots, pageEditorBodySlot];
const navLinkSlots = [
  ['__SLORAY_NAV_HREF__', 'url-attribute', 2],
  ['__SLORAY_NAV_LABEL__', 'html-attribute', 2],
  ['__SLORAY_NAV_ICON__', 'icon-attribute', 2],
  ['__SLORAY_NAV_CHOICE__', 'html-attribute', 1],
];

// Private admin theme workbench fragment. The library/state snapshots become
// JSON attribute holes; the optional page links that decorate each of the eight
// dock rule groups become one identical HTML-fragment hole per group.
const themeWorkbenchSlots = [
  ['__SLORAY_THEME_LIBRARY_JSON__', 'json-attribute', 1],
  ['__SLORAY_THEME_STATE_JSON__', 'json-attribute', 1],
  ['<!--sl:slot:theme-dock-pages-->', 'html-fragment', 8],
];

function count(input, token) { return input.split(token).length - 1; }

function checkSlots(html, slots) {
  const known = new Set(slots.map(([token]) => token.trimStart()));
  for (const token of html.match(/__SLORAY_[A-Z0-9_]+__|<!--sl:[^>]*-->/g) ?? []) {
    if (!known.has(token)) throw new Error(`native-shell: unexpected marker ${token}`);
  }
  for (const [token, , expected] of slots) {
    if (count(html, token) !== expected) throw new Error(`native-shell: expected ${expected} of ${token}`);
  }
}

function publicDocument(html, slots) {
  // Astro emits attributes, not raw attribute holes. Rewrite only the two
  // known sentinels, keeping their preceding spaces as part of the contract.
  let shell = replaceExactlyOnce(html, / data-src="__SLORAY_WALLPAPER_SRC_ATTR__"/, ' __SLORAY_WALLPAPER_SRC_ATTR__', 'wallpaper src attribute');
  shell = replaceExactlyOnce(shell, / data-background="__SLORAY_WALLPAPER_BACKGROUND_ATTR__"/, ' __SLORAY_WALLPAPER_BACKGROUND_ATTR__', 'wallpaper background attribute');
  if (shell.includes('data-astro-cid-') || shell.includes('__sloray-native-shell')) {
    throw new Error('native-shell: public template contains scoped CSS or compiler route references');
  }
  checkSlots(shell, slots);
  return shell;
}

function tagsArtifacts(html) {
  const markers = ['nav-link', 'nav-admin-link', 'end'].map(id => `<!--sl:partial:${id}-->`);
  const indexes = markers.map(marker => {
    if (count(html, marker) !== 1) throw new Error(`native-shell: invalid partial marker ${marker}`);
    return html.indexOf(marker);
  });
  const [start, admin, end] = indexes;
  if (!(start < admin && admin < end)) throw new Error('native-shell: partial markers out of order');

  const publicLink = html.slice(start + markers[0].length, admin).trim();
  const adminLink = html.slice(admin + markers[1].length, end).trim();
  const shell = publicDocument(html.slice(0, start) + html.slice(end + markers[2].length), tagsSlots);
  checkSlots(publicLink, navLinkSlots);
  checkSlots(adminLink, []);
  const schemas = { 'tags.html': tagsSlots, 'partials/nav-link.html': navLinkSlots, 'partials/nav-admin-link.html': [] };
  const schema = Object.fromEntries(Object.entries(schemas).map(([file, slots]) => [file,
    slots.map(([token, kind, count]) => ({ token, kind, count })),
  ]));
  return {
    'tags.html': shell,
    'partials/nav-link.html': publicLink,
    'partials/nav-admin-link.html': adminLink,
    'tags.slots.json': JSON.stringify(schema, null, 2) + '\n',
  };
}

const articleParts = new Map([
  ['article-progress', []],
  ['article-toc', [
    ['__SLORAY_ARTICLE_TOC_HIDDEN_ATTR__', 'optional-attribute', 1],
    ['__SLORAY_ARTICLE_TOC_CURRENT_LABEL__', 'html-text', 1],
    ['<!--sl:slot:article-toc-branches-->', 'html-fragment', 1],
  ]],
  ['article-markdown', [
    ['<!--sl:slot:article-gallery-shadow-->', 'html-fragment', 1],
    ['<!--sl:slot:article-markdown-html-->', 'sanitized-html-fragment', 1],
  ]],
  ['article-gallery-shadow', []],
  ['comment-help', []],
  ['post-edit-link', [['__SLORAY_POST_EDIT_HREF__', 'url-attribute', 1]]],
  ['article-cc-marks-url', []],
]);

function extractParts(html, names) {
  const markers = [...names, 'end'].map(name => `<!--sl:part:${name}-->`);
  const offsets = markers.map((marker, index) => {
    const offset = html.indexOf(marker);
    if (count(html, marker) !== 1 || (index > 0 && offset <= html.indexOf(markers[index - 1]))) {
      throw new Error(`native-shell: missing or unordered part ${marker}`);
    }
    return offset;
  });
  const shell = html.slice(0, offsets[0]) + html.slice(offsets.at(-1) + markers.at(-1).length);
  return { shell, parts: names.map((name, i) =>
    [name, html.slice(offsets[i] + markers[i].length, offsets[i + 1]).trim()],
  ) };
}

function checkPart(name, html, slots) {
  checkSlots(html, slots);
  if (!html || html.includes('data-astro-cid-') || html.includes('__sloray-native-shell')) {
    throw new Error(`native-shell: invalid HTML part ${name}`);
  }
}

function articleArtifacts(html) {
  const { shell, parts } = extractParts(html, [...articleParts.keys()]);
  const artifacts = { 'article.html': publicDocument(shell, articleSlots) };
  for (let [name, part] of parts) {
    if (name === 'article-toc') {
      part = replaceExactlyOnce(part, / data-native-toc-hidden="__SLORAY_ARTICLE_TOC_HIDDEN_ATTR__"/, ' __SLORAY_ARTICLE_TOC_HIDDEN_ATTR__', 'article TOC hidden attribute');
    }
    if (name === 'article-cc-marks-url') {
      if (!/^\/_astro\/cc-marks\.[\w-]+\.svg$/.test(part)) throw new Error('native-shell: expected hashed CC marks asset URL');
      artifacts[`partials/${name}.txt`] = part + '\n';
    } else {
      checkPart(name, part, articleParts.get(name));
      artifacts[`partials/${name}.html`] = part;
    }
  }
  return artifacts;
}

const friendApplicationSlots = [
  ['__SLORAY_FRIEND_APPLICATION_ID__', 'html-attribute', 2],
  ['__SLORAY_FRIEND_APPLICATION_SLUG__', 'html-attribute', 1],
];
const pageParts = new Map([
  ['page-edit-link', [['__SLORAY_PAGE_EDIT_HREF__', 'url-attribute', 1]]],
  ['page-current-nav-link', navLinkSlots],
  ['friend-application', friendApplicationSlots],
  ['page-lightbox', []],
]);

function pageArtifacts(html) {
  const { shell, parts } = extractParts(html, [...pageParts.keys()]);
  const artifacts = { 'page.html': publicDocument(shell, pageSlots) };
  for (const [name, part] of parts) {
    checkPart(name, part, pageParts.get(name));
    if (name === 'page-current-nav-link' && count(part, ' aria-current="page"') !== 1) {
      throw new Error('native-shell: expected an active standalone page navigation link');
    }
    artifacts[`partials/${name}.html`] = part;
  }
  return artifacts;
}

function pagePreviewArtifacts(html) {
  const name = 'page-preview-friend-application';
  const { shell, parts: [[, application]] } = extractParts(html, [name]);
  checkPart(name, application, friendApplicationSlots);
  if (count(application, ' data-preview="true"') !== 1 || count(application, '<fieldset disabled') !== 1) {
    throw new Error('native-shell: expected a disabled preview application form');
  }
  return {
    'page-preview.html': publicDocument(shell, pagePreviewSlots),
    [`partials/${name}.html`]: application,
  };
}

function homeArtifacts(html) {
  const name = 'home-guestbook-loading';
  const { shell, parts: [[, guestbook]] } = extractParts(html, [name]);
  checkPart(name, guestbook, [
    ['<!--sl:slot:home-guestbook-intro-->', 'html-fragment', 1],
    ['<!--sl:slot:home-guestbook-list-->', 'html-fragment', 1],
  ]);
  return {
    'home.html': publicDocument(shell, homeSlots),
    [`partials/${name}.html`]: guestbook,
  };
}

const adminPostsParts = new Map([
  ['admin-posts-actions', [['<!--sl:slot:admin-posts-backfill-->', 'html-fragment', 1]]],
  ['admin-posts-backfill', []],
  ['admin-current-nav-link', []],
]);

function adminPostsArtifacts(html) {
  const { shell, parts } = extractParts(html, [...adminPostsParts.keys()]);
  const artifacts = { 'admin-posts.html': publicDocument(shell, adminPostsSlots) };
  for (const [name, part] of parts) {
    checkPart(name, part, adminPostsParts.get(name));
    if (name === 'admin-current-nav-link' && count(part, ' aria-current="page"') !== 1) {
      throw new Error('native-shell: expected an active admin navigation link');
    }
    artifacts[`partials/${name}.html`] = part;
  }
  return artifacts;
}

const policySwitches = ['ENABLED', 'ALLOW_READERS', 'ALLOW_GUESTS'].map(name => `__SLORAY_POLICY_${name}_ATTR__`);
const policySlots = [
  ...policySwitches.map(token => [` ${token}`, 'optional-attribute', 1]),
  ...['VERSION', 'MAX_CHARS', 'MAX_URLS', 'MAX_QUOTES'].map(name => [`__SLORAY_POLICY_${name}__`, 'numeric-attribute', 1]),
  ['__SLORAY_POLICY_HOLD_TERMS__', 'html-text', 1],
];
const commentQueueSlots = [['__SLORAY_COMMENT_QUEUE_STATUS__', 'query-component', 1]];
const adminCommentsParts = new Map([
  ['admin-comments-queue-header', commentQueueSlots],
  ['admin-comments-rules-header', commentQueueSlots],
  ['admin-comments-guest-header', []],
  ['comment-moderation-policy', policySlots],
]);

function adminCommentsArtifacts(html) {
  const { shell, parts } = extractParts(html, [...adminCommentsParts.keys()]);
  const artifacts = { 'admin-comments.html': publicDocument(shell, adminCommentsSlots) };
  for (let [name, part] of parts) {
    if (name === 'comment-moderation-policy') {
      for (const token of policySwitches) {
        part = replaceExactlyOnce(part, new RegExp(` data-native-checked="${token}"`), ` ${token}`, token);
      }
    }
    checkPart(name, part, adminCommentsParts.get(name));
    artifacts[`partials/${name}.html`] = part;
  }
  return artifacts;
}

function adminTagsArtifacts(html) {
  const name = 'admin-tags-filter';
  const { shell, parts: [[, filter]] } = extractParts(html, [name]);
  checkPart(name, filter, [['__SLORAY_ADMIN_TAGS_QUERY__', 'html-attribute', 1]]);
  return {
    'admin-tags.html': publicDocument(shell, adminTagsSlots),
    [`partials/${name}.html`]: filter,
  };
}

const settingsFields = (names, kind) => names.split(' ').map(name => [`__SLORAY_SETTINGS_${name}__`, kind, 1]);
const clearCdnSlot = '__SLORAY_SETTINGS_CLEAR_CDN_ATTR__';
const clearGithubSlot = '__SLORAY_SETTINGS_CLEAR_GITHUB_ATTR__';
const adminSettingsParts = new Map([
  ['settings-identity', settingsFields('CSRF IDENTITY_VERSION SITE_NAME FAVICON_URL', 'html-attribute')],
  ['settings-identity-unavailable', []],
  ['settings-help', []],
  ['settings-recovery', []],
  ['settings-runtime', [
    ...settingsFields('CSRF SITE_URL GITHUB_CALLBACK_URL GITHUB_CLIENT_ID S3_ENDPOINT S3_REGION S3_ACCESS_KEY_ID MEDIA_PUBLIC_BUCKET MEDIA_PUBLIC_BASE_URL CLOUDFLARE_ZONE_ID', 'html-attribute'),
    ...settingsFields('DATABASE_URL_MASKED GITHUB_SECRET_HELP S3_SECRET_HELP CDN_TOKEN_HELP', 'html-text'),
    [` ${clearCdnSlot}`, 'optional-attribute', 1],
    ...['settings-copy-callback', 'settings-github-override', 'settings-github-clear'].map(name => [`<!--sl:slot:${name}-->`, 'html-fragment', 1]),
  ]],
  ['settings-copy-callback', []],
  ['settings-github-override', []],
  ['settings-github-clear', [[` ${clearGithubSlot}`, 'optional-attribute', 1]]],
]);

function adminSettingsArtifacts(html) {
  const { shell, parts } = extractParts(html, [...adminSettingsParts.keys()]);
  const artifacts = { 'admin-settings.html': publicDocument(shell, adminSettingsSlots) };
  for (let [name, part] of parts) {
    const checkbox = name === 'settings-runtime' ? clearCdnSlot : name === 'settings-github-clear' ? clearGithubSlot : undefined;
    if (checkbox) {
      part = replaceExactlyOnce(part, new RegExp(` data-native-checked="${checkbox}"`), ` ${checkbox}`, checkbox);
    }
    if (name === 'settings-runtime') {
      const secrets = (part.match(/<input\b[^>]*>/g) ?? []).filter(input => input.includes(' data-secret'));
      if (secrets.length !== 4 || secrets.some(input => /\svalue\s*=/i.test(input))) {
        throw new Error('native-shell: settings credentials must render without any value');
      }
    }
    checkPart(name, part, adminSettingsParts.get(name));
    artifacts[`partials/${name}.html`] = part;
  }
  return artifacts;
}

const editorTokens = (names, kind, prefix = '') => names.split(' ').map(name => [`${prefix}__SLORAY_POST_EDITOR_${name}__`, kind, 1]);
const editorFragments = names => names.split(' ').map(name => [`<!--sl:slot:post-editor-${name}-->`, 'html-fragment', 1]);
const postEditorParts = new Map([
  ['post-editor-new-heading', []], ['post-editor-edit-heading', []], ['post-editor-error-heading', []],
  ['post-editor-form', [
    ...editorTokens('ID VERSION TITLE SLUG TAGS PUBLISHED_LOCAL PUBLIC_HREF COVER_ID SOURCE_AUTHOR SOURCE_TITLE SOURCE_URL', 'html-attribute'),
    ...editorTokens('SUMMARY MARKDOWN NOTE CHARACTER_COUNT COVER_STATUS LICENSE_LABEL LICENSE_NC_ND_LABEL', 'html-text'),
    ...editorTokens('IMAGE_CANDIDATES', 'json-attribute'),
    ...editorTokens('PUBLISHED_AT_ATTR LANG_ATTR TAG_DESCRIBEDBY_ATTR PUBLIC_HIDDEN_ATTR STATUS_DRAFT_ATTR STATUS_PUBLISHED_ATTR STATUS_SCHEDULED_ATTR NOTE_HIDDEN_ATTR COVER_FRAME_STYLE_ATTR COVER_FRAME_HIDDEN_ATTR COVER_SRC_ATTR COVER_WIDTH_ATTR COVER_HEIGHT_ATTR COVER_CLEAR_HIDDEN_ATTR SOURCE_FIELDS_HIDDEN_ATTR LICENSE_VERSION_HIDDEN_ATTR LICENSE_VERSION_DISABLED_ATTR SOURCE_ORIGINAL_ATTR SOURCE_REPRINT_ATTR SOURCE_TRANSLATION_ATTR LICENSE_UNSPECIFIED_ATTR LICENSE_BY_ATTR LICENSE_BY_SA_ATTR LICENSE_BY_ND_ATTR LICENSE_BY_NC_ATTR LICENSE_BY_NC_SA_ATTR LICENSE_BY_NC_ND_ATTR LICENSE_4_0_ATTR LICENSE_3_0_ATTR LICENSE_2_5_ATTR LICENSE_2_0_ATTR LICENSE_1_0_ATTR', 'optional-attribute', ' '),
    [' __SLORAY_POST_EDITOR_SOURCE_INPUT_DISABLED_ATTR__', 'optional-attribute', 3],
    ...editorFragments('tag-labels delete preview-html'),
  ]],
  ['post-editor-media', []],
  ['post-editor-revisions', [
    ...editorFragments('revision-rows'),
    ...editorTokens('REVISION_SEED', 'script-safe-json'),
    ...editorTokens('REVISION_TABLE_HIDDEN_ATTR REVISION_EMPTY_HIDDEN_ATTR', 'optional-attribute', ' '),
    [' __SLORAY_POST_EDITOR_REVISION_FAILED_HIDDEN_ATTR__', 'optional-attribute', 2],
  ]],
  ['post-editor-delete', []], ['post-editor-dock-delete', []],
]);

function adminPostEditorArtifacts(html) {
  const { shell, parts } = extractParts(html, [...postEditorParts.keys()]);
  const artifacts = { 'admin-post-editor.html': publicDocument(shell, adminPostEditorSlots) };
  for (let [name, part] of parts) {
    part = part.replace(/ data-native-editor-[a-z]+="(__SLORAY_POST_EDITOR_[A-Z0-9_]+_ATTR__)"/g, ' $1');
    if (part.includes('data-native-editor-')) throw new Error(`native-shell: invalid editor attribute marker in ${name}`);
    checkPart(name, part, postEditorParts.get(name));
    artifacts[`partials/${name}.html`] = part;
  }
  return artifacts;
}

const pageEditorTokens = (names, kind, prefix = '') => names.split(' ').map(name => [`${prefix}__SLORAY_PAGE_EDITOR_${name}__`, kind, 1]);
const pageEditorFragments = names => names.split(' ').map(name => [`<!--sl:slot:page-editor-${name}-->`, 'html-fragment', 1]);
const pageIcons = 'ARTICLE HOME PERSON IMAGE READING COMMENT TAG RSS PREVIEW PALETTE SETTINGS EDIT INFO GROUPS LINK MAIL LANGUAGE FOLDER STAR CODE CALENDAR EXPLORE SCHOOL WORK'.split(' ');
const pageEditorParts = new Map([
  ['page-editor-new-heading', []], ['page-editor-edit-heading', []], ['page-editor-error-heading', []], ['page-editor-forbidden-heading', []],
  ['page-editor-form', [
    ...pageEditorTokens('ID VERSION PREVIEW_CSRF TITLE SLUG NAV_ORDER PUBLIC_HREF', 'html-attribute'),
    ...pageEditorTokens('SUMMARY', 'html-text'),
    ...pageEditorTokens('STATUS_DRAFT_ATTR STATUS_PUBLISHED_ATTR SHOW_IN_NAV_ATTR PUBLIC_HIDDEN_ATTR WIDTH_READING_ATTR WIDTH_WIDE_ATTR HEADER_PLAIN_ATTR HEADER_TONAL_ATTR', 'optional-attribute', ' '),
    ...pageEditorTokens(pageIcons.map(icon => `ICON_${icon}_ATTR`).join(' '), 'optional-attribute', ' '),
    ...pageEditorFragments('blocks history delete'),
  ]],
  ['page-editor-block-body', [
    ...pageEditorTokens('MARKDOWN NOTE CHARACTER_COUNT', 'html-text'),
    ...pageEditorTokens('NOTE_HIDDEN_ATTR', 'optional-attribute', ' '),
    ...pageEditorFragments('preview-html'),
  ]],
  ['page-editor-block-markdown', pageEditorTokens('BLOCK_TEXT', 'html-text')],
  ['page-editor-block-links', [...pageEditorTokens('BLOCK_TITLE', 'html-attribute'), ...pageEditorFragments('friends')]],
  ['page-editor-block-action', pageEditorTokens('BLOCK_LABEL BLOCK_URL', 'html-attribute')],
  ['page-editor-block-embed', [...pageEditorTokens('BLOCK_TITLE BLOCK_HEIGHT', 'html-attribute'), ...pageEditorTokens('BLOCK_HTML BLOCK_CSS BLOCK_TS', 'html-text')]],
  ['page-editor-block-applications', []],
  ['page-editor-friend', pageEditorTokens('FRIEND_NAME FRIEND_URL FRIEND_DESCRIPTION FRIEND_AVATAR_URL', 'html-attribute')],
  ['page-editor-media', []], ['page-editor-history', []], ['page-editor-delete', []], ['page-editor-dock-delete', []],
]);

function adminPageEditorArtifacts(html) {
  const { shell, parts } = extractParts(html, [...pageEditorParts.keys()]);
  const artifacts = { 'admin-page-editor.html': publicDocument(shell, adminPageEditorSlots) };
  for (let [name, part] of parts) {
    part = part.replace(/ data-native-editor-attr="(__SLORAY_PAGE_EDITOR_[A-Z0-9_]+_ATTR__)"/g, ' $1');
    if (part.includes('data-native-editor-')) throw new Error(`native-shell: invalid page editor attribute marker in ${name}`);
    checkPart(name, part, pageEditorParts.get(name));
    artifacts[`partials/${name}.html`] = part;
  }
  return artifacts;
}

function themeWorkbenchArtifact(html) {
  // The fixture renders a bare element; tolerate a serializer-added doctype.
  let fragment = html.trim().replace(/^<!doctype html>/i, '').trimStart();
  if (fragment.includes('data-astro-cid-') || fragment.includes('__sloray-native-shell')) {
    throw new Error('native-shell: theme workbench template contains scoped CSS or compiler route references');
  }
  checkSlots(fragment, themeWorkbenchSlots);
  return {
    'partials/theme-workbench.html': fragment + '\n',
    'theme-workbench.slots.json': JSON.stringify({
      'partials/theme-workbench.html': themeWorkbenchSlots.map(([token, kind, count]) => ({ token, kind, count })),
    }, null, 2) + '\n',
  };
}

async function readPrerendered(dir, page) {
  for (const path of [`${page}/index.html`, `${page}.html`]) {
    const source = new URL(CLIENT_TREE + path, dir);
    if (await exists(source)) return readFile(source, 'utf8');
  }
  throw new Error(`native-shell: prerendered ${page} shell missing from client output`);
}

export function nativeShell() {
  let injected = false;
  return {
    name: 'sloray:native-shell',
    hooks: {
      'astro:config:setup': ({ command, injectRoute }) => {
        // Build only: never expose the compiler route in dev or preview.
        if (command !== 'build') return;
        for (const page of Object.keys(PAGES)) {
          injectRoute({ pattern: `/__sloray-native-shell/${page}`, entrypoint: `./src/native-shell/${page}.astro`, prerender: true });
        }
        injected = true;
      },
      'astro:build:done': async ({ dir, logger }) => {
        if (!injected) return;
        const clientTree = new URL(CLIENT_TREE, dir);
        let pages;
        try {
          pages = await Promise.all(Object.entries(PAGES).map(async ([page, render]) =>
            [render, await readPrerendered(dir, page)],
          ));
        } finally {
          // Neither template nor its compiler route may be served publicly.
          await rm(clientTree, { recursive: true, force: true });
        }
        if (await exists(clientTree)) {
          throw new Error('native-shell: compiler route still present under dist/client');
        }
        const artifacts = pages.flatMap(([render, html]) => Object.entries(render(html)));
        for (const [path, content] of artifacts) {
          const target = new URL(`server/native-shell/${path}`, dir);
          await mkdir(new URL('.', target), { recursive: true });
          await writeFile(target, content, 'utf8');
          logger.info(`wrote ${fileURLToPath(target)}`);
        }
        const names = await readdir(dir);
        await mkdir(new URL('client/', dir));
        for (const name of names) {
          if (name !== 'server') await rename(new URL(name, dir), new URL(`client/${name}`, dir));
        }
      },
    },
  };
}
