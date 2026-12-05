import assert from 'node:assert/strict';
import { writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';

export async function assertScreenshotParity(page, { name, width, expected, actual }) {
  if (actual.equals(expected)) return;

  // Chromium can rasterize a few antialiased glyph pixels differently across
  // navigations. Compare decoded colors with a small absolute pixel budget.
  const difference = await page.evaluate(async ([a, b]) => {
    const load = async encoded => {
      const image = new Image();
      image.src = `data:image/png;base64,${encoded}`;
      await image.decode();
      const canvas = document.createElement('canvas');
      canvas.width = image.naturalWidth;
      canvas.height = image.naturalHeight;
      const context = canvas.getContext('2d');
      context.drawImage(image, 0, 0);
      return context.getImageData(0, 0, canvas.width, canvas.height);
    };
    const [x, y] = await Promise.all([load(a), load(b)]);
    if (x.width !== y.width || x.height !== y.height) return Infinity;
    let changed = 0;
    for (let i = 0; i < x.data.length; i += 4) {
      if ([0, 1, 2].some(o => Math.abs(x.data[i + o] - y.data[i + o]) > 8)) changed++;
    }
    return changed;
  }, [expected.toString('base64'), actual.toString('base64')]);

  const budget = 12;
  if (difference > budget && process.env.SLORAY_SCREENSHOT_DIR) {
    for (const [renderer, png] of [['astro', expected], ['axum', actual]]) {
      await writeFile(resolve(process.env.SLORAY_SCREENSHOT_DIR, `${name}-${width}-${renderer}.png`), png);
    }
  }
  assert.ok(difference <= budget, `${name} screenshot differs at ${width}px (${difference} pixels)`);
}
