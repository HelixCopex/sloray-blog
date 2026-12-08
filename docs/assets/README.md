# README artwork

[readme-hero.png](readme-hero.png) is the README's promotional first image. The
self-contained [SVG source](readme-hero.svg) has a 1800 × 1160 viewBox; the PNG is rendered
at 2400 pixels wide. The artwork uses sample content to illustrate the interface and
existing features.

The original composition uses the project's blue Material 3 palette, brand mark, rounded
post cards, desktop and mobile Dock, and dark appearance. The Markdown editor, media
library, gallery lightboxes, theme palettes, threaded comments, invisible CAPTCHA, search,
related tags, custom pages, and RSS describe implemented features. Roadmap items are not
shown as available.

## Typography and sources

- The large **SloRAY Blog** title and promotional copy use **Google Sans** from
  [Google Fonts](https://fonts.google.com/specimen/Google+Sans). The upstream font is
  distributed under the [SIL Open Font License 1.1](https://github.com/google/fonts/blob/main/ofl/googlesans/OFL.txt).
- Interface labels use the project's [Plus Jakarta Sans font](../../web/src/assets/plus-jakarta-sans-latin.woff2),
  and Markdown source uses [JetBrains Mono](../../web/src/assets/jetbrains-mono-latin.woff2).
- Every letter is converted to an SVG glyph path, with its original text and font family
  retained as accessible metadata. Neither asset needs installed fonts or network access.
  Font binaries are not included in this directory.
- The [SloRAY mark](../../web/public/still-ray.svg) comes from the project. Interface icons
  come from the project's [Material Symbols Rounded sprite](../../web/src/assets/material-icons.svg);
  its [notice](../../web/src/assets/NOTICE.material-icons) and
  [Apache 2.0 license](../../web/src/assets/LICENSE.material-icons) apply to those icons.
- All landscapes are original vector illustrations; no third-party photographs or
  production user content are included.

## Render the PNG

From the repository root, with Inkscape installed:

```bash
inkscape docs/assets/readme-hero.svg --export-type=png \
  --export-filename=docs/assets/readme-hero.png --export-width=2400
```

## README badges

The README references the original hosted assets from
[m3-Markdown-Badges](https://github.com/ziadOUA/m3-Markdown-Badges) at their recommended
30-pixel height. No badge artwork or generator code is vendored. The MIT badge links to
this project's [license](../../LICENSE). These are static badges; **Main CI results** and
**Live blog** link to the current workflow results and deployed site, respectively.
