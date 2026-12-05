import { defaultTheme } from '../lib/theme.mjs';

/** Build-time markers shared by public and admin shells. */
export function shellChrome(locals: App.Locals, currentPath?: string, resource?: 'post' | 'page') {
  locals.siteIdentity = { site_name: '__SLORAY_SITE_NAME__', favicon_url: '__SLORAY_SITE_FAVICON__', version: 0 };
  locals.theme = {
    ...defaultTheme,
    css: '__SLORAY_STYLE_CUSTOM__',
    layout: { ...defaultTheme.layout, posts: '__SLORAY_BODY_POST_STYLE__' },
  };
  return {
    title: '__SLORAY_TAGS_TITLE__',
    description: '__SLORAY_TAGS_DESCRIPTION__',
    template: {
      title: '__SLORAY_TAGS_TITLE__',
      canonical: '__SLORAY_TAGS_CANONICAL__',
      baseCss: '__SLORAY_STYLE_BASE__',
      wallpaper: '__SLORAY_WALLPAPER_SRC_ATTR__',
      wallpaperKey: '__SLORAY_WALLPAPER_KEY__',
      background: '__SLORAY_WALLPAPER_BACKGROUND_ATTR__',
      footer: '<!--sl:slot:footer-content-->',
      nav: {
        currentPath,
        editAction: resource ? `<!--sl:slot:${resource}-edit-action-->` : undefined,
        dockFavicon: '__SLORAY_DOCK_FAVICON__',
        contextJson: '__SLORAY_NAV_CONTEXT__',
        pinnedJson: '__SLORAY_NAV_PINNED__',
        links: '<!--sl:slot:nav-links-->',
      },
    },
  };
}
