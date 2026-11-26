import assert from 'node:assert/strict';
import { once } from 'node:events';
import fs from 'node:fs';
import { createServer } from 'node:http';

async function streamingImage(page) {
  // A large JPEG with enough scan data to paint before the response completes.
  const base64 = await page.evaluate(() => {
    const canvas = document.createElement('canvas');
    canvas.width = 1200;
    canvas.height = 600;
    const context = canvas.getContext('2d');
    for (let y = 0; y < canvas.height; y += 8) {
      for (let x = 0; x < canvas.width; x += 8) {
        const shade = (x * y / 64) % 96;
        context.fillStyle = `rgb(${160 + shade} 20 20)`;
        context.fillRect(x, y, 8, 8);
      }
    }
    return canvas.toDataURL('image/jpeg', .95).split(',')[1];
  });
  const bytes = Buffer.from(base64, 'base64');
  const split = Math.floor(bytes.length * .65);
  const start = Promise.withResolvers();
  const finish = Promise.withResolvers();
  const server = createServer(async (_request, response) => {
    await start.promise;
    response.writeHead(200, { 'Content-Type': 'image/jpeg', 'Content-Length': bytes.length, 'Cache-Control': 'no-store' });
    response.write(bytes.subarray(0, split));
    await finish.promise;
    response.end(bytes.subarray(split));
  }).listen(0, '127.0.0.1');
  await once(server, 'listening');
  return {
    url: `http://127.0.0.1:${server.address().port}/stream.jpg`,
    start: start.resolve,
    finish: finish.resolve,
    close() { start.resolve(); finish.resolve(); server.close(); server.closeAllConnections(); },
  };
}

async function testDeferredOriginal(page, origin, png) {
  const response = Promise.withResolvers();
  const interrupted = Promise.withResolvers();
  const thumbnail = Promise.withResolvers();
  let originalRequests = 0, failedRequests = 0;
  await page.route('**/lightbox-preview.png', async route => {
    await thumbnail.promise;
    await route.fulfill({ contentType: 'image/png', body: png });
  });
  await page.route('**/lightbox-broken.png', route => route.fulfill({ status: 404 }));
  await page.route('**/lightbox-original.svg', async route => {
    originalRequests++;
    if (originalRequests === 1) {
      await interrupted.promise;
      await route.abort().catch(() => {});
      return;
    }
    await response.promise;
    await route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="19200" height="10800"><rect width="100%" height="100%" fill="royalblue"/></svg>' });
  });
  await page.route('**/lightbox-failed.svg', route => { failedRequests++; return route.fulfill({ status: 404 }); });
  const dialog = page.getByRole('dialog', { name: '图片灯箱' });
  const stage = dialog.locator('.article-lightbox-stage');
  const zoom = page.getByRole('button', { name: '放大图片：超大图' });
  const preview = '.prose img[alt="超大图"]';
  const holdOpening = () => zoom.evaluate(button => {
    button.click();
    const animation = document.querySelector('dialog:modal img').getAnimations().find(item => item.id === 'article-lightbox');
    animation.pause();
    animation.currentTime = 100;
  });

  try {
    await page.goto(origin + '/posts/image-deferred', { waitUntil: 'domcontentloaded' });
    const frame = page.locator(preview).locator('..');
    await frame.scrollIntoViewIfNeeded();
    assert.equal(await frame.evaluate(node => getComputedStyle(node, '::after').animationName), 'image-loading-wave');
    assert.equal(await frame.evaluate(node => getComputedStyle(node, '::after').animationPlayState), 'running');
    thumbnail.resolve();
    await zoom.waitFor();
    assert.equal(await frame.evaluate(node => getComputedStyle(node, '::after').animationPlayState), 'paused');
    assert.equal(await page.locator(preview).getAttribute('src'), '/lightbox-preview.png');
    assert.deepEqual([originalRequests, failedRequests], [0, 0]);
    await holdOpening();
    assert.equal(await dialog.locator('img').getAttribute('src'), '/lightbox-preview.png');
    // Hold the animation beyond its usual duration to catch a time-based request.
    await page.waitForTimeout(300);
    assert.equal(originalRequests, 0);
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'hidden' });
    assert.equal(originalRequests, 0, 'closing during the entrance loaded the original');

    await holdOpening();
    const request = page.waitForRequest('**/lightbox-original.svg');
    await dialog.locator('img').evaluate(node => node.getAnimations().find(item => item.id === 'article-lightbox').finish());
    await request;
    assert.equal(await stage.getAttribute('aria-busy'), 'true');
    await dialog.locator('[data-lightbox-tools]').evaluate(node => node.getAnimations().find(item => item.id === 'dock-item-enter')?.finish());
    await page.keyboard.press('Escape');
    assert.equal(await page.locator('dialog.article-lightbox-dialog').evaluate(node => node.open), false);
    assert.equal(await zoom.evaluate(node => node === document.activeElement), true);
    assert.equal(await page.locator('[data-lightbox-tools-exit]').evaluate(node => node.inert && node.getAnimations().some(animation => animation.id === 'dock-item-exit')), true);
    interrupted.resolve();

    await holdOpening();
    const retry = page.waitForRequest('**/lightbox-original.svg');
    await dialog.locator('img').evaluate(node => node.getAnimations().find(item => item.id === 'article-lightbox').finish());
    await retry;
    assert.equal(await dialog.locator('img').getAttribute('src'), '/lightbox-preview.png');
    response.resolve();
    await dialog.locator('img[src$="/lightbox-original.svg"]').waitFor();
    assert.equal(await dialog.locator('img').evaluate(node => node.complete && node.naturalWidth === 19200), true);
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'hidden' });
    assert.equal(await page.locator(preview).getAttribute('src'), '/lightbox-preview.png');
    assert.equal(originalRequests, 2);

    await page.getByRole('img', { name: '缩略图未生成，可点开查看原图：没有缩略图（IMG_THUMBNAIL_MISSING）' }).waitFor();
    const broken = page.getByRole('img', { name: '缩略图加载失败，可点开查看原图：缩略图损坏（IMG_THUMBNAIL_LOAD_FAILED）' });
    await broken.waitFor();
    assert.equal(await broken.evaluate(node => getComputedStyle(node.parentElement, '::after').animationName), 'none');
    await page.emulateMedia({ reducedMotion: 'reduce' });
    const failure = page.waitForResponse('**/lightbox-failed.svg');
    await page.getByRole('button', { name: '放大图片：没有缩略图' }).click();
    await failure;
    await stage.getByRole('img', { name: '图片加载失败：没有缩略图（IMG_LOAD_FAILED）' }).waitFor();
    assert.equal(await dialog.locator('img[data-image-preview]').count(), 1);
    assert.equal(await stage.getAttribute('aria-busy'), null);
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'hidden' });
    console.log('PASS oversized image: thumbnail-only reading, deferred original request, decoded swap, early close, and gradient fallback with error code');
  } finally {
    response.resolve();
    interrupted.resolve();
    thumbnail.resolve();
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    await page.unroute('**/lightbox-preview.png');
    await page.unroute('**/lightbox-broken.png');
    await page.unroute('**/lightbox-original.svg');
    await page.unroute('**/lightbox-failed.svg');
  }
}

async function testLightboxCapture(page, zoom, lightbox, enlarged) {
  await zoom.click();
  const tools = lightbox.getByRole('group', { name: '灯箱操作' });
  const toggle = tools.getByRole('button', { name: '缩放与拖拽' });
  const close = tools.getByRole('button', { name: '关闭图片' });
  const stage = lightbox.locator('.article-lightbox-stage');
  const transition = await tools.evaluate(node => {
    const entry = node.getAnimations().find(animation => animation.id === 'dock-item-enter');
    const [from, to] = entry.effect.getKeyframes();
    return { duration: entry.effect.getTiming().duration, opacity: [from.opacity, to.opacity], transform: from.transform };
  });
  assert.deepEqual(transition, { duration: 350, opacity: ['0', '1'], transform: 'translate(0px, 12px)' });
  assert.equal(await toggle.getAttribute('aria-pressed'), 'false');
  assert.equal(await stage.evaluate(node => getComputedStyle(node).touchAction), 'auto');
  const wheel = (modifiers = {}) => stage.evaluate((node, options) => node.dispatchEvent(new WheelEvent('wheel', {
    deltaY: -350, bubbles: true, cancelable: true, clientX: innerWidth / 2, clientY: innerHeight / 2, ...options,
  })), modifiers);
  assert.equal(await wheel(), true, 'uncaptured wheel was consumed');
  await toggle.click();
  assert.equal(await toggle.getAttribute('aria-pressed'), 'true');
  assert.equal(await stage.evaluate(node => getComputedStyle(node).touchAction), 'none');
  assert.equal(await wheel({ ctrlKey: true }), true, 'browser zoom gesture was consumed');
  assert.equal(await stage.evaluate(node => node.dispatchEvent(new KeyboardEvent('keydown', { key: '+', ctrlKey: true, cancelable: true }))), true);
  assert.equal(await wheel(), false, 'captured wheel did not zoom');
  const zoomed = await enlarged.boundingBox();
  assert.ok(zoomed.width > page.viewportSize().width);
  const { width, height } = page.viewportSize();
  await page.mouse.move(width / 2, height / 2);
  await page.mouse.down();
  await page.mouse.move(width / 2 + 80, height / 2 + 30);
  await page.mouse.up();
  const moved = await enlarged.boundingBox();
  assert.ok(moved.x > zoomed.x + 70 && moved.y > zoomed.y + 20);
  await toggle.click();
  assert.equal(await stage.evaluate(node => getComputedStyle(node).touchAction), 'auto');
  assert.equal((await enlarged.boundingBox()).width, width);
  await close.click();
  const exit = await lightbox.locator('[data-lightbox-tools]').evaluate(node => {
    const animation = node.getAnimations().find(item => item.id === 'dock-item-exit');
    return { duration: animation.effect.getTiming().duration, filter: animation.effect.getKeyframes().at(-1).filter };
  });
  assert.deepEqual(exit, { duration: 200, filter: 'blur(24px)' });
  await lightbox.waitFor({ state: 'hidden' });
}

async function testTouchCapture(browser, origin, png) {
  const context = await browser.newContext({ isMobile: true, hasTouch: true, viewport: { width: 390, height: 750 }, reducedMotion: 'reduce' });
  try {
    const page = await context.newPage();
    await page.route('**/test-focus.png', route => route.fulfill({ contentType: 'image/png', body: png }));
    await page.goto(origin + '/posts/image-focus');
    await page.getByRole('button', { name: '放大图片：横图' }).tap();
    const dialog = page.getByRole('dialog', { name: '图片灯箱' });
    const stage = dialog.locator('.article-lightbox-stage');
    const picture = dialog.getByRole('img', { name: '横图' });
    const pageScale = () => page.evaluate(() => visualViewport.scale);
    const nativeScale = await pageScale();
    const initialWidth = (await picture.boundingBox()).width;
    const cdp = await context.newCDPSession(page);
    async function pinch() {
      const points = span => [{ x: 195 - span, y: 375, id: 1 }, { x: 195 + span, y: 375, id: 2 }];
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: points(40) });
      for (const span of [48, 60, 74, 88, 100]) {
        await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: points(span) });
      }
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    }
    await pinch();
    await page.waitForFunction(scale => visualViewport.scale > scale, nativeScale);
    assert.equal((await picture.boundingBox()).width, initialWidth, 'uncaptured touch pinch zoomed the image');
    await cdp.send('Emulation.setPageScaleFactor', { pageScaleFactor: nativeScale });
    await page.waitForFunction(scale => visualViewport.scale === scale, nativeScale);
    await dialog.getByRole('button', { name: '缩放与拖拽' }).tap();
    await pinch();
    assert.ok((await picture.boundingBox()).width > initialWidth * 2, 'touch pinch did not zoom the image');
    assert.equal(await pageScale(), nativeScale, 'captured touch pinch zoomed the page');
    assert.equal(await stage.getAttribute('data-dragging'), null);
    await dialog.getByRole('button', { name: '关闭图片' }).tap();
    await dialog.waitFor({ state: 'hidden' });
  } finally { await context.close(); }
}

export async function testImageMotion(page, origin, audit) {
  await page.goto(origin);
  const stream = await streamingImage(page);
  const png = fs.readFileSync(process.env.SLORAY_BROWSER_IMAGE);
  await page.route('**/test-focus.png', route => route.fulfill({ status: 302, headers: { location: stream.url } }));
  await page.route('**/test-portrait.png', route => route.fulfill({ status: 404 }));
  const frame = page.locator('.prose focus-image').first();
  const img = frame.locator('img');
  const portrait = page.locator('.prose focus-image').nth(1);
  const paragraph = page.getByText('占位之后的正文。', { exact: true });

  try {
    await page.emulateMedia({ colorScheme: 'dark' });
    await page.evaluate(() => { window.__imageNavigation = true; });
    await page.getByRole('link', { name: '图像加载指南', exact: true }).click();
    await page.waitForURL('**/posts/image-focus');
    assert.equal(await page.evaluate(() => window.__imageNavigation), true, 'image test reloaded the page');
    await frame.scrollIntoViewIfNeeded();
    await page.waitForFunction(() => !document.querySelector('#page-content[data-page-motion]'));
    const before = await frame.boundingBox();
    const paragraphBefore = await paragraph.boundingBox();
    const caption = page.locator('.markdown-image-caption').filter({ hasText: /^横图$/ });
    await caption.waitFor();
    assert.ok((await caption.boundingBox()).y >= before.y + before.height);
    assert.ok(Math.abs(before.width / before.height - 2) < .01, 'loading box lost its stored ratio');
    assert.deepEqual(await img.evaluate(node => [node.loading, node.naturalWidth, getComputedStyle(node).filter]), ['lazy', 0, 'blur(24px)']);

    await page.emulateMedia({ reducedMotion: 'reduce' });
    assert.equal(await frame.evaluate(node => getComputedStyle(node, '::after').animationName), 'none');
    assert.equal(await frame.evaluate(node => getComputedStyle(node, '::before').opacity), '1');
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    const sweep = await frame.evaluate(node => {
      const wave = node.getAnimations({ subtree: true }).find(animation => animation.animationName === 'image-loading-wave');
      const { duration, delay } = wave.effect.getTiming();
      wave.pause();
      const offsets = [0, .5, 1].map(progress => {
        wave.currentTime = delay + duration * progress;
        return getComputedStyle(node, '::after').backgroundPositionX;
      });
      wave.currentTime = 0;
      return offsets;
    });
    assert.deepEqual(sweep, ['100%', '50%', '100%'], 'loading wave did not sweep across the dark image frame and restart');
    assert.equal(await frame.evaluate(node => getComputedStyle(node, '::after').backgroundSize), '320% 100%');
    assert.deepEqual(await frame.evaluate(node => {
      const style = getComputedStyle(node);
      return ['--image-placeholder-top', '--image-placeholder-bottom'].map(name => style.getPropertyValue(name));
    }), ['#206090', '#102030']);
    const clip = { x: before.x + before.width / 2, y: before.y + before.height / 4, width: 1, height: 1 };
    const placeholder = await page.screenshot({ clip });

    stream.start();
    await page.waitForFunction(() => {
      const node = document.querySelector('.prose focus-image img');
      return node.naturalWidth === 1200 && !node.complete;
    });
    assert.deepEqual(await page.screenshot({ clip }), placeholder, 'received JPEG pixels leaked through the placeholder');
    assert.deepEqual(await img.evaluate(node => [node.complete, getComputedStyle(node).filter]), [false, 'blur(24px)']);
    await frame.evaluate(node => node.getAnimations({ subtree: true }).find(animation => animation.animationName === 'image-loading-wave').play());

    stream.finish();
    await frame.and(page.locator('[data-state=ready]')).waitFor();
    assert.equal(await frame.evaluate(node => getComputedStyle(node, '::after').animationPlayState), 'paused');
    const focus = await frame.evaluate(node => {
      const transitions = node.getAnimations({ subtree: true }).filter(animation => animation instanceof CSSTransition);
      for (const transition of transitions) {
        transition.pause();
        transition.currentTime = 100;
      }
      const style = getComputedStyle(node.querySelector('img'));
      return [Number.parseFloat(style.filter.slice(5)), style.transitionTimingFunction, Number(getComputedStyle(node, '::before').opacity)];
    });
    assert.ok(focus[0] > 0 && focus[0] < 24, 'image did not progressively focus');
    assert.equal(focus[1], 'cubic-bezier(0.05, 0.7, 0.1, 1)');
    assert.ok(focus[2] > 0 && focus[2] < 1, 'placeholder did not fade during focus');
    await frame.evaluate(node => node.getAnimations({ subtree: true }).filter(animation => animation instanceof CSSTransition).forEach(animation => animation.finish()));
    assert.equal(await img.evaluate(node => getComputedStyle(node).filter), 'none');
    assert.equal(await frame.evaluate(node => getComputedStyle(node, '::before').visibility), 'hidden');
    const after = await frame.boundingBox();
    const paragraphAfter = await paragraph.boundingBox();
    assert.ok(Math.abs(after.height - before.height) < .1 && Math.abs(paragraphAfter.y - paragraphBefore.y) < .1, 'image loading shifted content');

    const zoom = frame.getByRole('button', { name: '放大图片：横图' });
    const lightbox = page.getByRole('dialog', { name: '图片灯箱' });
    const original = await img.elementHandle();
    await zoom.focus();
    const thumbnail = await img.evaluate(node => {
      const { x, y, width, height } = node.getBoundingClientRect();
      return { x, y, width, height, radius: parseFloat(getComputedStyle(node).borderRadius) };
    });
    await zoom.press('Enter');
    await lightbox.waitFor();
    const enlarged = lightbox.getByRole('img', { name: '横图' });
    assert.ok(await enlarged.evaluate((node, original) => node === original, original), 'lightbox created another image');
    const motion = await enlarged.evaluate(node => {
      const animation = node.getAnimations().find(item => item.id === 'article-lightbox');
      const stage = node.parentElement;
      const clip = stage.getAnimations().find(item => item.id === 'article-lightbox-clip');
      const { duration, easing } = animation.effect.getTiming();
      animation.pause();
      clip.pause();
      function sample(time) {
        animation.currentTime = clip.currentTime = time;
        const { x, y, width, height } = node.getBoundingClientRect();
        const radius = Number(getComputedStyle(stage).clipPath.match(/round ([\d.]+)px/)?.[1] ?? 0);
        return { x, y, width, height, radius, rasterWidth: node.offsetWidth };
      }
      const frames = Array.from({ length: 6 }, (_, index) => sample(duration * index / 5));
      const segmentJoin = sample(duration * .166666);
      const joinProgress = animation.effect.getComputedTiming().progress;
      animation.finish();
      clip.finish();
      return { duration, easing, frames, segmentJoin, joinProgress };
    });
    assert.equal(motion.duration, 250);
    assert.match(motion.easing, /^linear\(/);
    assert.ok(Math.abs(motion.joinProgress - .4) < .001, 'lightbox did not follow the emphasized path');
    assert.ok(motion.segmentJoin.width > thumbnail.width);
    const [start, expanding] = motion.frames;
    assert.ok(Object.keys(thumbnail).every(key => Math.abs(start[key] - thumbnail[key]) < .1), 'lightbox did not start at the actual thumbnail geometry');
    assert.ok(expanding.width > thumbnail.width && expanding.radius > 0 && expanding.radius < thumbnail.radius, 'picture corners did not square off as the image expanded');
    assert.ok(motion.frames.every(frame => frame.rasterWidth === page.viewportSize().width), 'image layout resized during animation');
    assert.ok(motion.frames.slice(1).every((frame, index) => frame.width >= motion.frames[index].width
      && frame.radius <= motion.frames[index].radius), 'lightbox overshot its final shape');
    const view = page.viewportSize();
    assert.deepEqual(await lightbox.boundingBox(), { x: 0, y: 0, width: view.width, height: view.height });
    const fullscreen = await enlarged.boundingBox();
    assert.equal(fullscreen.width, view.width);
    assert.equal(fullscreen.height, fullscreen.width / 2);
    assert.equal(fullscreen.y, (view.height - fullscreen.height) / 2);
    assert.equal(await enlarged.evaluate(node => getComputedStyle(node).borderRadius), '0px');
    assert.equal(await lightbox.locator('img').count(), 1);
    const closeImage = lightbox.getByRole('button', { name: '关闭图片' });
    assert.ok(await closeImage.evaluate(node => node === document.activeElement), 'lightbox close button did not take keyboard focus');
    await audit();
    await page.keyboard.press('Escape');
    const returning = await enlarged.evaluate(node => node.parentElement.getAnimations().find(item => item.id === 'article-lightbox-clip').effect.getKeyframes());
    assert.doesNotMatch(returning[0].clipPath, /round [1-9]/);
    assert.ok(returning.at(-1).clipPath.includes(`round ${thumbnail.radius}px`));
    await lightbox.waitFor({ state: 'hidden' });
    assert.ok(await img.evaluate((node, original) => node === original, original), 'lightbox did not return the original image');
    await original.dispose();
    assert.ok(await zoom.evaluate(node => node === document.activeElement), 'lightbox did not return keyboard focus');
    await testLightboxCapture(page, zoom, lightbox, enlarged);

    const linkedZoom = page.getByRole('button', { name: '放大图片：带链接的图' });
    await page.getByRole('link', { name: '带链接的图', exact: true }).scrollIntoViewIfNeeded();
    assert.equal(await linkedZoom.evaluate(node => node.previousElementSibling.getAttribute('href')), '/about');
    await linkedZoom.click();
    await lightbox.getByRole('img', { name: '带链接的图' }).click();
    await lightbox.waitFor({ state: 'hidden' });

    await portrait.scrollIntoViewIfNeeded();
    await portrait.getByRole('img', { name: '图片加载失败：竖图（IMG_LOAD_FAILED）' }).waitFor();
    assert.equal(await portrait.evaluate(node => getComputedStyle(node, '::after').animationName), 'none');
    assert.equal(await portrait.evaluate(node => getComputedStyle(node, '::before').content), 'none');
    assert.equal(await portrait.locator('.image-error').textContent(), 'IMG_LOAD_FAILED');
    assert.equal(await portrait.locator('.image-error use').getAttribute('href'), '#mi-warning');
    const portraitBox = await portrait.boundingBox();
    assert.ok(Math.abs(portraitBox.width / portraitBox.height - .5) < .01, 'failed image lost its reserved ratio');
    await audit();

    await page.route('**/test-recovery.png*', route => route.fulfill({ contentType: 'image/png', body: png }));
    await portrait.locator('img').evaluate(node => {
      node.decode = () => Promise.reject(new DOMException('test decode failure', 'EncodingError'));
      node.src = '/test-recovery.png';
    });
    await portrait.getByRole('img', { name: '图片加载失败：竖图（IMG_DECODE_FAILED）' }).waitFor();
    await portrait.locator('img').evaluate(node => {
      node.decode = HTMLImageElement.prototype.decode;
      node.removeAttribute('src');
      node.srcset = '/test-recovery.png?srcset 1x';
    });
    await portrait.and(page.locator('[data-state=ready]')).waitFor();
    assert.equal(await portrait.locator('.image-error').count(), 0, 'recovered image kept its error');

    await page.emulateMedia({ reducedMotion: 'reduce' });
    await page.reload();
    await frame.and(page.locator('[data-state=ready]')).waitFor();
    assert.deepEqual(await img.evaluate(node => {
      const style = getComputedStyle(node);
      return [style.filter, style.transitionDuration];
    }), ['none', '0s']);
    await page.setViewportSize({ width: 844, height: 390 });
    await zoom.click();
    await lightbox.waitFor();
    assert.equal(await lightbox.locator('img').evaluate(node => node.getAnimations().length), 0);
    assert.deepEqual(await enlarged.boundingBox(), { x: 32, y: 0, width: 780, height: 390 });
    await page.mouse.click(2, 2);
    await lightbox.waitFor({ state: 'hidden' });
    await page.setViewportSize(view);

    await page.goto(origin);
    const card = page.locator('.post-card').filter({
      has: page.getByRole('link', { name: '图像加载指南', exact: true }),
    });
    await card.evaluate(async node => {
      const image = new Image();
      const failed = new Promise(resolve => image.addEventListener('error', resolve, { once: true }));
      image.srcset = '/test-portrait.png 1x';
      await failed;
      const cover = document.createElement('div');
      cover.className = 'post-card-cover';
      const thumbnail = document.createElement('focus-image');
      thumbnail.className = 'image-frame post-thumbnail';
      thumbnail.append(image);
      cover.append(thumbnail);
      node.querySelector('.post-card-inner').append(cover);
    });
    const cover = card.locator('.post-card-cover');
    const notice = cover.getByRole('img', { name: '图片加载失败（IMG_LOAD_FAILED）' });
    const viewport = page.viewportSize();
    try {
      for (const width of [390, 1280]) {
        await page.setViewportSize({ width, height: viewport.height });
        await notice.waitFor();
        assert.equal(await cover.evaluate(node => getComputedStyle(node).maskImage), 'none', 'cover mask obscured the error');
        const text = await card.locator('.post-card-text').boundingBox();
        const error = await notice.boundingBox();
        assert.ok(error.y >= text.y + text.height - 1 || error.x >= text.x + text.width - 1, 'cover error overlapped article text');
      }
    } finally {
      await page.setViewportSize(viewport);
    }
  } finally {
    stream.close();
    await page.emulateMedia({ colorScheme: null, reducedMotion: 'no-preference' });
    await page.unroute('**/test-focus.png');
    await page.unroute('**/test-portrait.png');
    await page.unroute('**/test-recovery.png*');
  }

  const fallbackContext = await page.context().browser().newContext({ javaScriptEnabled: false });
  try {
    const fallback = await fallbackContext.newPage();
    await fallback.route('**/test-focus.png', route => route.fulfill({ contentType: 'image/png', body: png }));
    await fallback.goto(origin + '/posts/image-focus');
    const nativeImg = fallback.locator('.prose focus-image img').first();
    await nativeImg.scrollIntoViewIfNeeded();
    await nativeImg.evaluate(node => node.decode());
    assert.deepEqual(await nativeImg.evaluate(node => [node.naturalWidth, getComputedStyle(node).filter]), [400, 'none']);
    await fallback.locator('.markdown-image-caption').filter({ hasText: /^横图$/ }).waitFor();
    assert.equal(await nativeImg.evaluate(node => getComputedStyle(node.parentElement, '::before').content), 'none');

    await fallback.route('**/lightbox-original.svg', route => route.fulfill({ contentType: 'image/png', body: png }));
    await fallback.goto(origin + '/posts/image-deferred');
    const nativeOriginal = fallback.locator('noscript img[src="/lightbox-original.svg"]');
    await nativeOriginal.scrollIntoViewIfNeeded();
    await nativeOriginal.evaluate(node => node.decode());
    assert.equal(await nativeOriginal.evaluate(node => node.naturalWidth), 400);
    assert.equal(await fallback.locator('img[data-full-image-src="/lightbox-original.svg"]').isVisible(), false);
  } finally {
    await fallbackContext.close();
  }
  console.log('PASS image loading and lightbox: opaque palette before EOF, original image reused, fixed layout size, emphasized geometry and corner morph, keyboard focus, reduced motion and no JS');
  await testDeferredOriginal(page, origin, png);
  await testTouchCapture(page.context().browser(), origin, png);
  console.log('PASS photo captions and explicit lightbox capture: Dock motion, mouse zoom and drag, and isolated touch pinch');
}
