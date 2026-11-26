import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

/** A fresh homepage visit must load all reading styles through ClientRouter. */
export async function testMarkdownNavigation(browser, origin) {
  const context = await browser.newContext({viewport:{width:412,height:823},reducedMotion:'no-preference'});
  const page = await context.newPage();
  let release;
  const library = new Promise(resolve => { release = resolve; });
  await page.route(/mermaid\.tiny.*\.js/, async route => {
    // Dev also serves a JavaScript module exporting the asset URL. Only delay the engine fetch.
    if (route.request().resourceType() === 'fetch') await library;
    await route.continue();
  });
  const diagram = page.locator('.prose mermaid-diagram').last();
  const ready = async () => {
    await diagram.scrollIntoViewIfNeeded();
    await page.waitForFunction(node => node.dataset.state === 'ready', await diagram.elementHandle());
  };
  const checkFit = async () => {
    const size = await diagram.locator('.mermaid-viewport').evaluate(viewport => {
      const frame = viewport.querySelector('iframe'), style = getComputedStyle(viewport);
      return {
        display: style.display, reserved: viewport.clientHeight,
        width: frame.getBoundingClientRect().width,
        limit: parseFloat(style.maxBlockSize),
        available: viewport.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight),
        natural: Number(frame.width),
        overflow: document.documentElement.scrollWidth > innerWidth,
      };
    });
    assert.equal(size.display, 'grid');
    assert.ok(Math.abs(size.reserved - Math.min(size.available * .75, size.limit)) <= 1, 'legacy fallback resized: ' + JSON.stringify(size));
    assert.ok(Math.abs(size.width - Math.min(size.available, size.natural)) < 1, JSON.stringify(size));
    assert.equal(size.overflow, false, 'diagram overflowed the article');
  };
  try {
    await page.goto(origin);
    await page.evaluate(() => { window.markdownNavigationProof = true; });
    await page.getByRole('link', {name:'河岸观测手记',exact:true}).click();
    await page.waitForURL('**/posts/markdown-sample');
    assert.equal(await page.evaluate(() => window.markdownNavigationProof), true, 'navigation reloaded the page');
    await diagram.scrollIntoViewIfNeeded();
    await diagram.locator('iframe').waitFor({state:'attached'});
    const loading = await diagram.evaluate(host => {
      const viewport = host.querySelector('.mermaid-viewport'), frame = host.querySelector('iframe');
      return {
        state:host.dataset.state, display:getComputedStyle(viewport).display,
        height:viewport.clientHeight, blur:getComputedStyle(frame).filter,
        opacity:getComputedStyle(frame).opacity,
        placeholder:getComputedStyle(host.querySelector('.mermaid-placeholder')).filter,
      };
    });
    assert.equal(loading.state, 'loading');
    assert.equal(loading.display, 'grid');
    assert.equal(loading.blur, 'blur(24px)');
    assert.equal(loading.opacity, '0');
    assert.equal(loading.placeholder, 'blur(24px)');
    assert.ok(loading.height > 0, 'diagram lost its loading placeholder');
    release();
    await ready();
    assert.equal(await diagram.locator('.mermaid-viewport').evaluate(node => node.clientHeight), loading.height);
    assert.ok(await diagram.locator('iframe').evaluate(node => node.getAnimations().some(animation => animation instanceof CSSTransition && animation.transitionProperty === 'filter')), 'diagram did not focus after loading');
    const weights = await page.locator('.reading-header h1, .prose h2, .prose h3').evaluateAll(nodes => nodes.map(node => Number(getComputedStyle(node).fontWeight)));
    assert.ok(weights.length > 2 && weights.every(weight => weight >= 700), 'heading weights: ' + weights);
    for (const width of [320, 768, 1280]) {
      await page.setViewportSize({width,height:823});
      await checkFit();
      if (width === 320) assert.ok(await diagram.locator('.mermaid-viewport').evaluate(node => node.clientHeight < 288), 'mobile diagram kept the old minimum height');
    }
    await page.goBack();
    await page.waitForURL(origin + '/');
    await page.goForward();
    await page.waitForURL('**/posts/markdown-sample');
    await ready();
    await checkFit();
    assert.equal(await page.evaluate(() => window.markdownNavigationProof), true, 'history reloaded the page');
    await page.reload();
    await ready();
    await checkFit();
    console.log('PASS 首页局部导航/历史往返/刷新后的 Mermaid 模糊聚焦、旧图占位稳定、320/768/1280px 自适应图宽与前两级标题字重');
  } finally {
    release();
    await context.close();
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { chromium } = await import('playwright');
  const browser = await chromium.launch({headless:true});
  try { await testMarkdownNavigation(browser, process.env.SLORAY_BROWSER_URL); }
  finally { await browser.close(); }
}
