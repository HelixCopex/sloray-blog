import fs from 'node:fs';
import assert from 'node:assert/strict';

const permitPath = '**/api/v1/admin/media/uploads';
const completePath = /\/api\/v1\/admin\/media\/uploads\/[0-9a-f-]+$/;
const objectPath = /\/test-public\/media\/[\da-f-]+\/v2\/[^/]+\.webp/;
const waitFor = (page, selector, state) => page.locator(selector).waitFor({ state, timeout: 30_000 });

async function fixtures(page) {
  const png = fs.readFileSync(process.env.SLORAY_BROWSER_IMAGE);
  const photos = await page.evaluate(async () => {
    const canvas = document.createElement('canvas');
    canvas.width = 2600; canvas.height = 1600;
    const context = canvas.getContext('2d', { colorSpace: 'display-p3' });
    const gradient = context.createLinearGradient(0, 0, canvas.width, canvas.height);
    gradient.addColorStop(0, 'color(display-p3 .08 .10 .20)');
    gradient.addColorStop(1, 'color(display-p3 .68 .30 .19)');
    context.fillStyle = gradient;
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.fillStyle = 'color(display-p3 .55 .32 .23)';
    context.fillRect(0, 0, 700, 500);
    for (let x = 200; x < 2300; x += 46) {
      context.strokeStyle = x % 3 ? '#523929' : '#b4a99a';
      context.lineWidth = 1 + x % 8;
      context.beginPath(); context.moveTo(x, 700); context.lineTo(x + 130, 1560); context.stroke();
    }
    const bytes = type => new Promise(resolve => canvas.toBlob(async blob => resolve(Array.from(new Uint8Array(await blob.arrayBuffer()))), type, .94));
    return {
      jpeg: await bytes('image/jpeg'), p3: await bytes('image/png'),
      reference: [...context.getImageData(160, 160, 1, 1, { colorSpace: 'srgb' }).data.slice(0, 3)],
    };
  });
  // A camera model and Orientation=6 in a normal Exif APP1 of the JPEG.
  const camera = Buffer.from('Test Camera\0');
  const tiff = Buffer.alloc(38 + camera.length);
  tiff.write('II', 0); tiff.writeUInt16LE(42, 2); tiff.writeUInt32LE(8, 4); tiff.writeUInt16LE(2, 8);
  tiff.writeUInt16LE(0x0110, 10); tiff.writeUInt16LE(2, 12); tiff.writeUInt32LE(camera.length, 14); tiff.writeUInt32LE(38, 18);
  tiff.writeUInt16LE(0x0112, 22); tiff.writeUInt16LE(3, 24); tiff.writeUInt32LE(1, 26); tiff.writeUInt16LE(6, 30);
  camera.copy(tiff, 38);
  const exif = Buffer.concat([Buffer.from([0xff, 0xe1, 0, 0]), Buffer.from('Exif\0\0'), tiff]);
  exif.writeUInt16BE(exif.length - 2, 2);
  const jpeg = Buffer.from(photos.jpeg);
  return {
    small: { name: '小幅.png', mimeType: 'image/png', buffer: png },
    portrait: { name: '竖幅.jpg', mimeType: 'image/jpeg', buffer: Buffer.concat([jpeg.subarray(0, 2), exif, jpeg.subarray(2)]) },
    p3: { name: '广色域.png', mimeType: 'image/png', buffer: Buffer.from(photos.p3) },
    reference: photos.reference,
  };
}

async function requestPost(page, origin, edit, body, version) {
  const session = await (await page.request.get(origin + '/api/v1/auth/session')).json();
  const payload = { slug: 'album-browser', title: '摄影相册浏览器检查', status: 'published', body_md: body, version };
  const response = await page.request.fetch(origin + '/api/v1/admin/posts' + (edit ? '/' + edit : ''), {
    method: edit ? 'PUT' : 'POST', data: payload, headers: { 'x-csrf-token': session.csrf_token },
  });
  assert.ok(response.ok(), await response.text());
  return response.json();
}

async function checkGalleryTurnMotion(modal) {
  const samples = await modal.evaluate(async dialog => {
    const stage = dialog.querySelector('.article-lightbox-stage');
    function sample(animation) {
      const { duration, easing } = animation.effect.getTiming();
      animation.pause();
      animation.currentTime = duration / 2;
      const { opacity, filter, transform } = getComputedStyle(stage);
      return { duration, easing, opacity: Number(opacity), filter, transform,
        alt: stage.querySelector('img').alt, chrome: getComputedStyle(dialog.querySelector('[data-lightbox-gallery]')).opacity };
    }
    dialog.querySelector('[data-lightbox-next]').click();
    const leave = stage.getAnimations().find(animation => animation.id === 'article-lightbox-away');
    const departure = sample(leave);
    await new Promise(resolve => {
      leave.addEventListener('finish', resolve, { once: true });
      leave.finish();
    });
    const enter = stage.getAnimations().find(animation => animation.id === 'article-lightbox-arrive');
    const arrival = sample(enter);
    enter.finish();
    return [departure, arrival];
  });
  assert.deepEqual(samples.map(({ duration, easing, alt }) => [duration, easing, alt]), [
    [100, 'cubic-bezier(0.3, 0, 1, 1)', '天色渐暗与枝条'],
    [200, 'cubic-bezier(0.2, 0, 0, 1)', '竖幅照片'],
  ]);
  for (const { opacity, filter, transform, chrome } of samples) {
    const blur = Number(/^blur\(([^p]+)px\)$/.exec(filter)?.[1]);
    assert.ok(opacity > 0 && opacity < 1 && blur > 0 && blur < 8, 'photo fades and defocuses in place');
    assert.equal(transform, 'none');
    assert.equal(chrome, '1');
  }
}

async function checkGalleryReturn(modal, thumbnail) {
  const bounds = await thumbnail.boundingBox();
  const end = await modal.evaluate(dialog => {
    const stage = dialog.querySelector('.article-lightbox-stage');
    const image = stage.querySelector('img');
    dialog.querySelector('[data-lightbox-close]').click();
    const geometry = image.getAnimations().find(animation => animation.id === 'article-lightbox');
    const mask = stage.getAnimations().find(animation => animation.id === 'article-lightbox-clip');
    geometry.pause();
    mask.pause();
    const duration = geometry.effect.getTiming().duration;
    geometry.currentTime = mask.currentTime = duration;
    const { x, y, width, height } = image.getBoundingClientRect();
    const clip = getComputedStyle(stage).clipPath;
    geometry.finish();
    mask.finish();
    return { x, y, width, height, clip, duration };
  });
  assert.equal(end.duration, 400);
  assert.match(end.clip, /round 5px/);
  for (const key of ['x', 'y', 'width', 'height']) {
    assert.ok(Math.abs(end[key] - bounds[key]) < .1, 'exit missed the currently displayed thumbnail');
  }
  await modal.waitFor({ state: 'hidden' });
}

async function checkGalleryFade(modal) {
  const result = await modal.evaluate(dialog => {
    const stage = dialog.querySelector('.article-lightbox-stage');
    const opacity = getComputedStyle(stage).opacity;
    dialog.querySelector('[data-lightbox-close]').click();
    const exit = stage.getAnimations().find(animation => animation.id === 'article-lightbox-exit');
    const [start, end] = exit.effect.getKeyframes();
    exit.finish();
    return { opacity, start: start.opacity, end: end.opacity, blur: end.filter };
  });
  assert.equal(result.start, result.opacity);
  assert.equal(result.end, '0');
  assert.equal(result.blur, 'blur(8px)');
  await modal.waitFor({ state: 'hidden' });
}

async function testGallery(page, origin, audit, portrait, wide, other) {
  await page.goto(origin + '/admin/posts/new');
  const body = page.locator('#body');
  const text = '相册上方的文字。\n\n相册下方的文字。';
  await body.fill(text);
  await body.evaluate(node => node.setSelectionRange(9, 9));
  const open = page.getByRole('button', { name: '打开媒体选择器', exact: true });
  const dialog = page.locator('#media-picker');
  await open.click();
  const tile = id => dialog.locator(`li[data-id="${id}"] .media-image`);
  const selected = dialog.locator('[data-selected-photos] > li');
  await tile(portrait.id).click();
  await selected.first().locator('[data-photo-caption]').fill('光与「影」');
  await tile(wide.id).click();
  await dialog.getByRole('button', { name: '关闭', exact: true }).click();
  await dialog.waitFor({ state: 'hidden' });
  assert.equal(await body.inputValue(), text);
  await open.click();
  assert.equal(await selected.count(), 2);
  assert.equal(await selected.locator('[data-photo-caption]').filter({ visible: true }).count(), 0);
  const up = selected.nth(1).getByRole('button', { name: '上移', exact: true });
  await up.focus(); await up.press('Enter');
  assert.equal(await tile(wide.id).getAttribute('data-order'), '1');
  await selected.nth(0).locator('[data-photo-alt]').fill('天色渐暗与枝条');
  await selected.nth(1).locator('[data-photo-alt]').fill('竖幅照片');
  await selected.nth(1).locator('[data-photo-place]').fill('鸭川');
  await selected.nth(1).getByText('拍摄参数', { exact: true }).click();
  await selected.nth(1).locator('[data-publish-photo]').check();
  assert.equal(await selected.nth(1).locator('[data-photo-field=camera]').inputValue(), 'Test Camera');
  await selected.nth(1).locator('[data-photo-field=focal_length]').fill('35 mm');
  await dialog.locator('[data-gallery-title]').fill('雨后的京都');
  await dialog.locator('[data-gallery-place]').fill('京都');
  await audit();
  await page.setViewportSize({ width: 390, height: 844 });
  await audit();
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'picker overflows on mobile');
  await dialog.getByRole('button', { name: '插入相册', exact: true }).click();
  await dialog.waitFor({ state: 'hidden' });
  const inserted = await body.inputValue();
  assert.match(inserted, /^相册上方的文字。\n\n:::gallery\[雨后的京都\]\{place="京都"\}/);
  assert.ok(inserted.includes(`media:${portrait.id}){place="鸭川" camera="Test Camera" focal-length="35 mm"}`));
  assert.doesNotMatch(inserted, /光与「影」/);
  assert.ok(inserted.indexOf(wide.id) < inserted.indexOf(portrait.id));
  const previewPhoto = page.locator('[data-markdown-preview] .article-gallery .image-frame').first();
  await previewPhoto.waitFor();
  assert.match(await previewPhoto.evaluate(node => getComputedStyle(node).filter), /#gallery-photo-shadow/);
  assert.equal(await page.locator('[data-markdown-preview] .article-gallery-frame .article-gallery-label').textContent(), '雨后的京都');
  await body.press('Control+z');
  assert.equal(await body.inputValue(), text, 'insertion is a single undoable edit');

  const extraPhotos = [wide, other, portrait, wide].map((photo, index) => {
    const { url, width, height } = photo.variants[0];
    return `![外链照片 ${index + 1}](<${url}>){width=${width} height=${height}}`;
  });
  extraPhotos.push(`![窄幅](media:${other.id})`, '![已经移除](media:00000000-0000-0000-0000-000000000000)');
  const mixed = inserted.replace(`media:${portrait.id})`, `media:${portrait.id} "光与「影」")`)
    .replace(/\n:::\n/, `\n${extraPhotos.join('\n')}\n:::\n`);
  const post = await requestPost(page, origin, undefined, mixed);
  const path = origin + '/posts/album-browser';
  const requests = [];
  const record = request => { requests.push(request.url()); };
  const waitForPhoto = number => page.waitForFunction(number => {
    const position = document.querySelector('[data-lightbox-position]');
    const stage = document.querySelector('.article-lightbox-stage');
    return position?.textContent.startsWith('第 ' + number + ' 张') && stage.getAnimations().length === 0;
  }, number);
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  page.on('request', record);
  for (const width of [1280, 390, 300]) {
    await page.setViewportSize({ width, height: 844 });
    requests.length = 0;
    await page.goto(path);
    const photos = page.locator('.article-gallery-grid > li');
    assert.equal(await photos.count(), 8);
    assert.equal(await photos.locator('figcaption, details').count(), 0);
    assert.equal(await page.getByText('Test Camera', { exact: true }).count(), 0);
    const first = photos.first().locator('img');
    await first.scrollIntoViewIfNeeded();
    await first.evaluate(image => image.decode());
    const selectedUrl = await first.evaluate(image => image.currentSrc);
    assert.match(selectedUrl, /\/v2\/display-\d+\.webp$/);
    const layout = await photos.first().locator('..').evaluate(list => {
      const columns = new Map();
      for (const item of list.children) {
        const { x, y, bottom } = item.querySelector('figure').getBoundingClientRect();
        const column = columns.get(x) ?? [];
        column.push({ y, bottom });
        columns.set(x, column);
      }
      const frame = list.parentElement;
      const style = getComputedStyle(frame);
      const label = frame.querySelector('.article-gallery-label');
      return {
        columns: [...columns.values()], background: style.backgroundImage, padding: style.paddingInlineStart,
        waves: getComputedStyle(frame, '::before').maskImage,
        label: label.textContent,
        labelFont: getComputedStyle(label).fontFamily,
        labelBelowPhotos: label.getBoundingClientRect().top >= list.getBoundingClientRect().bottom,
      };
    });
    const { columns, background, padding, waves } = layout;
    assert.equal(columns.length, width === 1280 ? 3 : width === 390 ? 2 : 1);
    assert.match(background, /^linear-gradient\(/);
    assert.equal(padding, '8px');
    assert.notEqual(waves, 'none');
    assert.equal(layout.label, '雨后的京都');
    assert.equal(await page.locator('.article-gallery > :not(.article-gallery-frame)').count(), 0);
    assert.match(layout.labelFont, /Georgia/);
    assert.ok(layout.labelBelowPhotos);
    for (const column of columns) {
      assert.ok(column.slice(1).every(({ y }, i) => Math.abs(y - column[i].bottom - 6) < 1), 'photos have a consistent gutter');
    }
    if (width > 300) {
      assert.ok(new Set(columns.flatMap(column => column[1] ? [column[1].y] : [])).size > 1, 'columns do not share rigid rows');
    }
    const frame = await first.evaluate(image => ({
      radius: getComputedStyle(image).borderRadius,
      shadow: getComputedStyle(image.parentElement).filter,
    }));
    assert.equal(frame.radius, '5px');
    assert.match(frame.shadow, /#gallery-photo-shadow/);
    const blur = page.locator('#gallery-photo-shadow feGaussianBlur');
    assert.equal(await blur.getAttribute('in'), 'SourceGraphic');
    assert.equal(await blur.getAttribute('stdDeviation'), '3.5');
    assert.equal(await page.locator('#gallery-photo-shadow feOffset').getAttribute('dy'), '4');
    assert.ok(!requests.some(url => /\/detail-|webp_enc|media-encode\.worker/.test(url)), 'gallery loaded detail or codec before interaction');
    assert.match(await photos.last().textContent(), /已经移除/);
    const link = photos.first().getByRole('link');
    await link.focus(); await link.press('Enter');
    const modal = page.locator('.article-lightbox-dialog');
    await modal.waitFor();
    const infoButton = modal.getByRole('button', { name: '拍摄信息', exact: true });
    const info = modal.locator('[data-lightbox-info]');
    assert.equal(await infoButton.evaluate(node => node.previousElementSibling.hasAttribute('data-lightbox-capture')), true);
    assert.equal(await infoButton.getAttribute('aria-expanded'), 'false');
    assert.equal(await info.isVisible(), false);
    await page.waitForFunction(() => document.querySelector('.article-lightbox-stage img')?.currentSrc.includes('/detail-'));
    assert.ok(requests.some(url => url.includes(wide.id) && url.includes('/detail-')));
    assert.ok(!requests.some(url => url.includes(portrait.id) && url.includes('/detail-')));
    if (width === 1280) await checkGalleryTurnMotion(modal);
    else await page.keyboard.press('ArrowRight');
    await waitForPhoto(2);
    await infoButton.focus();
    await infoButton.press('Enter');
    assert.equal(await infoButton.getAttribute('aria-expanded'), 'true');
    assert.ok(await info.getByText('Test Camera', { exact: true }).isVisible());
    assert.ok(await info.getByText('鸭川', { exact: true }).isVisible());
    assert.equal(await modal.getByText('光与「影」').count(), 0);
    await audit();
    await page.keyboard.press('ArrowRight');
    await waitForPhoto(3);
    assert.ok(await info.getByText('京都', { exact: true }).isVisible());
    assert.equal(await info.getByText('Test Camera', { exact: true }).count(), 0);
    await page.keyboard.press('ArrowLeft');
    await waitForPhoto(2);
    await infoButton.click();
    assert.equal(await info.isVisible(), false);
    await modal.getByRole('button', { name: '缩放与拖拽' }).click();
    await page.keyboard.press('ArrowLeft');
    assert.match(await modal.locator('[data-lightbox-position]').textContent(), /第 2 张/);
    if (width === 1280) {
      await page.waitForFunction(id => document.querySelector('.article-lightbox-stage img')?.currentSrc.includes('/media/' + id + '/v2/detail-'), portrait.id);
      await checkGalleryReturn(modal, photos.nth(1).locator('.image-frame'));
      assert.equal(await link.evaluate(node => document.activeElement === node), true);
      await link.press('Enter');
      await waitForPhoto(1);
      await page.keyboard.press('ArrowRight');
      await waitForPhoto(2);
      const next = modal.locator('[data-lightbox-next]');
      await next.evaluate(button => {
        button.click(); button.click();
        button.closest('dialog').querySelector('.article-lightbox-stage').getAnimations()[0].pause();
      });
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await waitForPhoto(4);
      const reduced = await modal.evaluate(dialog => {
        dialog.querySelector('[data-lightbox-previous]').click();
        return { position: dialog.querySelector('[data-lightbox-position]').textContent,
          animations: dialog.querySelector('.article-lightbox-stage').getAnimations().length };
      });
      assert.match(reduced.position, /第 3 张/);
      assert.equal(reduced.animations, 0);
      await page.emulateMedia({ reducedMotion: 'no-preference' });
      await next.evaluate(button => {
        button.click();
        const move = button.closest('dialog').querySelector('.article-lightbox-stage').getAnimations()[0];
        move.pause();
        move.currentTime = 50;
      });
      await checkGalleryFade(modal);
    } else if (width === 300) {
      await modal.locator('[data-lightbox-next]').evaluate(button => {
        for (let i = 0; i < 5; i++) button.click();
      });
      await waitForPhoto(7);
      const outside = await photos.nth(6).locator('.image-frame').boundingBox();
      assert.ok(outside.y > page.viewportSize().height);
      const before = await page.evaluate(() => scrollY);
      await checkGalleryFade(modal);
      assert.equal(await page.evaluate(() => scrollY), before);
    } else {
      await page.keyboard.press('Escape');
      await modal.waitFor({ state: 'hidden' });
    }
    assert.equal(await modal.locator('.article-lightbox-stage img').count(), 0);
    assert.equal(await photos.locator('img').count(), 7);
    assert.equal(await link.evaluate(node => document.activeElement === node), true);
    await audit();
    console.log(`PASS ${width}px 相册为 ${columns.length} 列瀑布流，选中 ${selectedUrl.split('/').at(-1)}，灯箱按需载入，拍摄信息与 axe`);
  }
  page.off('request', record);
  const textOnly = await page.context().browser().newContext({ javaScriptEnabled: false, viewport: { width: 390, height: 844 } });
  try {
    const reader = await textOnly.newPage();
    await reader.goto(path);
    assert.match(await reader.locator('.gallery-photo-link').first().getAttribute('href'), /\/detail-/);
    await reader.locator('.gallery-photo-link img').first().waitFor();
    assert.ok(await reader.locator('.gallery-photo-link img').first().evaluate(image => image.decode().then(() => image.naturalWidth > 0)));
    assert.match(await reader.locator('.article-gallery .image-frame').first().evaluate(node => getComputedStyle(node).filter), /#gallery-photo-shadow/);
    assert.equal(await reader.getByText('Test Camera', { exact: true }).count(), 0);
  } finally { await textOnly.close(); }
  await requestPost(page, origin, post.id, '换一版正文', post.version);
  await page.goto(origin + '/admin/posts/' + post.id);
  await page.locator('[data-revision-restore]').last().click();
  await page.locator('[data-markdown-preview] .article-gallery').waitFor();
  assert.equal(await page.locator('#body').inputValue(), mixed);
  assert.ok(other.ready);
  console.log('PASS 相册圆角与图像阴影、原位失焦与聚焦、退出至当前照片和视口外淡出');
  console.log('PASS 选片重开保留、键盘调序、光标插入与单次撤销、混排、无脚本阅读及恢复相册修订');
}

export async function testMediaBatch(page, origin, audit) {
  const viewport = page.viewportSize();
  await page.goto(origin + '/admin/media');
  await waitFor(page, '[data-media-picker][data-bound=true]', 'visible');
  await waitFor(page, '#image-file:enabled', 'visible');
  assert.equal(await page.locator('[data-upload]').isEnabled(), false);
  const cleanupCalls = [];
  await page.route('**/api/v1/admin/media/cleanup', async route => {
    cleanupCalls.push(route.request().method());
    await route.fulfill({ status: 200, contentType: 'application/json',
      body: JSON.stringify({ scanned: 3, retained: 2, removed: 1 }) });
  });
  page.once('dialog', dialog => dialog.accept());
  await page.getByRole('button', { name: '清理存储桶', exact: true }).click();
  await page.getByText('已清理 1 个存储桶对象。', { exact: true }).waitFor();
  assert.deepEqual(cleanupCalls, ['GET', 'POST']);
  assert.equal(await page.getByRole('button', { name: '清理存储桶', exact: true }).isEnabled(), true);
  await page.unroute('**/api/v1/admin/media/cleanup');
  console.log('PASS 媒体管理页预览并确认清理存储桶');
  const { small, portrait: jpeg, p3, reference } = await fixtures(page);
  const tiles = page.locator('[data-media-list] li[data-id]');
  const initial = await tiles.count();
  const files = page.locator('#image-file'), rows = page.locator('[data-upload-list] > li');
  const byName = name => rows.filter({ hasText: name });
  const puts = [], permits = [], commits = [];
  const putTargets = [];
  const countPuts = request => { if (request.method() === 'PUT') putTargets.push(new URL(request.url()).pathname); };
  page.on('request', countPuts);
  let rejectPart = true, loseCommit = true;
  await page.route(permitPath, async route => {
    const response = await route.fetch();
    const permit = await response.json();
    permits.push({ input: route.request().postDataJSON(), names: permit.parts?.map(part => part.name) });
    await route.fulfill({ response });
  });
  await page.route(objectPath, route => {
    const { pathname } = new URL(route.request().url());
    if (route.request().method() !== 'PUT') return route.continue();
    const bytes = route.request().postDataBuffer();
    assert.equal(bytes.toString('ascii', 0, 4), 'RIFF');
    assert.equal(bytes.toString('ascii', 8, 12), 'WEBP');
    assert.ok(!bytes.includes(Buffer.from('Test Camera')));
    const [, id, name] = /\/media\/([^/]+)\/v2\/(.+)\.webp$/.exec(pathname);
    puts.push({ id, name, size: bytes.length });
    if (name === 'detail-2560' && rejectPart) {
      rejectPart = false;
      return route.fulfill({ status: 403, headers: { 'Access-Control-Allow-Origin': '*' }, contentType: 'application/xml',
        body: '<Error><Code>AccessDenied</Code><RequestId>quota-test</RequestId><Message>sensitive-message</Message></Error>' });
    }
    return route.continue();
  });
  await page.route(completePath, async route => {
    if (route.request().method() !== 'POST') return route.continue();
    const id = route.request().url().split('/').at(-1);
    const response = await route.fetch();
    const media = await response.json();
    commits.push({ id, media });
    if (loseCommit) { loseCommit = false; await route.abort('failed'); }
    else await route.fulfill({ response });
  });
  await files.setInputFiles([small, jpeg, p3]);
  await page.getByRole('button', { name: '上传 3 张图片', exact: true }).click();
  try { await byName(p3.name).and(page.locator('[data-state=ready]')).waitFor({ timeout: 40_000 }); }
  catch (error) {
    console.error(await rows.allTextContents(), await page.locator('[data-media-error-details]').textContent());
    throw error;
  }
  assert.equal(await tiles.count(), initial + 1);
  assert.equal(await rows.and(page.locator('[data-state=failed]')).count(), 2);
  assert.match(await page.locator('[data-media-error-details]').textContent(), /quota-test/);
  const before = puts.length, initialPermits = permits.length;
  await page.getByRole('button', { name: '重试失败的 2 张图片', exact: true }).click();
  await page.locator('[data-upload-status]').filter({ hasText: /^3 张已就绪$/ }).waitFor();
  assert.equal(puts.length, before + 1, 'retry transmitted a previously uploaded part');
  assert.equal(permits.length, initialPermits + 1, 'lost registration improperly requested a new permit');
  assert.deepEqual(permits.at(-1).names, ['detail-2560']);
  assert.ok(putTargets.length && putTargets.every(path => objectPath.test(path)), 'browser uploaded outside the public rendition prefix');
  page.off('request', countPuts);
  const portrait = commits.find(({ media }) => media.width === 1600).media;
  const wide = commits.find(({ media }) => media.width === 2600).media;
  const other = commits.find(({ media }) => media.width === 400).media;
  assert.equal(portrait.height, 2600);
  assert.equal(portrait.photo_info.camera, 'Test Camera');
  const actual = await page.evaluate(async url => {
    const image = await createImageBitmap(await (await fetch(url)).blob());
    const canvas = new OffscreenCanvas(image.width, image.height);
    const context = canvas.getContext('2d', { colorSpace: 'srgb' });
    context.drawImage(image, 0, 0);
    return [...context.getImageData(24, 24, 1, 1).data.slice(0, 3)];
  }, wide.variants[0].url);
  assert.ok(actual.every((channel, i) => Math.abs(channel - reference[i]) <= 12), `P3→sRGB patch: expected ${reference}, got ${actual}`);
  console.log(`PASS 浏览器只传 WebP，DISPLAY-P3 样块转 sRGB ${actual}，EXIF 竖幅 ${portrait.width}×${portrait.height}，样片合计 ${[portrait, wide].map(photo => photo.size_bytes).join(' / ')} B`);
  await page.unroute(permitPath);
  await page.unroute(completePath);
  await page.unroute(objectPath);

  const dropped = await page.evaluateHandle(() => {
    const data = new DataTransfer();
    data.items.add(new File(['cancelled'], '拖入后取消.png', { type: 'image/png' }));
    return data;
  });
  await page.locator('[data-media-drop]').dispatchEvent('drop', { dataTransfer: dropped });
  await byName('拖入后取消.png').getByRole('button', { name: '取消', exact: true }).click();
  assert.equal(await byName('拖入后取消.png').getAttribute('data-state'), 'cancelled');
  let unblock;
  const blocked = new Promise(resolve => { unblock = resolve; });
  let transferring;
  const uploadStarted = new Promise(resolve => { transferring = resolve; });
  await page.route(objectPath, async route => {
    if (route.request().method() !== 'PUT' || !route.request().url().includes('/detail-2560.webp')) return route.continue();
    transferring();
    await blocked;
    await route.abort().catch(() => {});
  });
  await page.locator('#media-profile').selectOption('standard');
  await files.setInputFiles({ ...small, name: '传输中取消.png' });
  await page.getByRole('button', { name: '上传 1 张图片', exact: true }).click();
  await Promise.race([uploadStarted, new Promise((_, reject) => setTimeout(() => reject(new Error('no PUT to cancel')), 15_000).unref())]);
  await byName('传输中取消.png').getByRole('button', { name: '取消', exact: true }).click();
  unblock();
  assert.equal(await byName('传输中取消.png').getAttribute('data-state'), 'cancelled');
  assert.equal(await tiles.count(), initial + 3);
  await page.unroute(objectPath);
  console.log('PASS 单档失败保留其它档、登记响应丢失后直接重试登记、等待中与传输中取消');
  await audit();
  try { await testGallery(page, origin, audit, portrait, wide, other); }
  finally { await page.setViewportSize(viewport); }
}
