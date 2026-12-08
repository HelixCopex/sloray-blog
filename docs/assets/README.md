# README artwork

[readme-hero.png](readme-hero.png) is the README's promotional first image. The
self-contained [SVG source](readme-hero.svg) embeds real Chromium screenshots of a local
SloRAY development instance: the desktop home page, dark mobile article, split-pane
Markdown editor, and gallery lightbox. The composition and PNG are 2400 × 1260 pixels.

There is no added title or logo inside the artwork; the README heading and original icon
provide the branding. The canvas has transparent 64-pixel rounded corners, and screenshot
cards have 30–32-pixel rounded corners. Screenshots retain the application's real interface,
with uniform scaling and rounded cropping for the composition. The local instance uses a
disposable PostgreSQL database, a local S3 simulator, and sample content prepared through
the application's APIs.

## Typography and sources

- The screenshots include the application's own typography. Neither artwork asset needs
  installed fonts or network access.
- The README's [SloRAY mark](../../web/public/still-ray.svg) comes from the project. Interface icons
  come from the project's [Material Symbols Rounded sprite](../../web/src/assets/material-icons.svg);
  its [notice](../../web/src/assets/NOTICE.material-icons) and
  [Apache 2.0 license](../../web/src/assets/LICENSE.material-icons) apply to those icons.
- Sample photographs are from Unsplash, under the [Unsplash License](https://unsplash.com/license):
  [lake](https://images.unsplash.com/photo-1470770841072-f978cf4d019e),
  [mountain](https://images.unsplash.com/photo-1464822759023-fed622ff2c3b), and
  [forest](https://images.unsplash.com/photo-1441974231531-c6227db76b6e).

## Render the PNG

From the repository root, with Inkscape installed:

```bash
inkscape docs/assets/readme-hero.svg --export-type=png \
  --export-filename=docs/assets/readme-hero.png --export-width=2400
```

## README badges

The README centers three 30-pixel-high badges: MIT License, live CI status for pushes to
`main`, and the current GitHub star count. The license and dynamic star badges use
[m3-Markdown-Badges](https://github.com/ziadOUA/m3-Markdown-Badges). The upstream collection
does not provide a dynamic workflow-status badge, so CI uses the project's
[Material renderer](../../.github/badges/README.md), deployed on Cloudflare Workers.
It reads the actual `main` push CI status from the Actions API, with GitHub's equally
scoped official badge as a fallback when the API is unavailable. Its SVG uses original
Material capsules and Google Sans outlines; no upstream badge artwork or generator
code is vendored. It caches for two minutes, with possible additional delay from
GitHub's status badge and image proxy. The MIT badge links to this project's
[license](../../LICENSE), and the original README [icon](../../web/public/still-ray.svg)
remains above the heading.
