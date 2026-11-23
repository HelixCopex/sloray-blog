import { testImageMotion } from './image-motion-browser.mjs';
function check(value, message) { if (!value) throw new Error(message); }

async function verifyFocus(page, entering) {
  const samples = await page.evaluate(() => {
    const {animation,element} = window.__motionAnimations.at(-1);
    const time = animation.currentTime, duration = Number(animation.effect.getTiming().duration);
    try {
      return [0,.05,...Array.from({length:12}, (_, i) => (i + 1) / 12)].map(progress => {
        animation.currentTime = duration * progress;
        const style = getComputedStyle(element);
        const {x,y} = element.getBoundingClientRect();
        return {progress,opacity:Number(style.opacity),blur:Number(style.filter.match(/blur\(([\d.]+)px\)/)?.[1] ?? 0),x,y,transform:style.transform};
      });
    } finally { animation.currentTime = time; }
  });
  const first = samples[0], last = samples.at(-1);
  check(first.opacity === (entering ? 0 : 1) && last.opacity === (entering ? 1 : 0), 'focus fade endpoints are not exact');
  check(first.blur === (entering ? 8 : 0) && last.blur === (entering ? 0 : 8), 'focus blur endpoints are not exact');
  check(samples.every(sample => sample.transform === 'none' && Math.abs(sample.x-first.x) < .1 && Math.abs(sample.y-first.y) < .1), 'focus motion moved or scaled the content: ' + JSON.stringify(samples));
  for (let i=1;i<samples.length;i++) {
    const before=samples[i-1], after=samples[i];
    check(entering ? after.opacity > before.opacity && after.blur < before.blur : after.opacity < before.opacity && after.blur > before.blur, 'focus/fade stalled, reversed or jumped: ' + JSON.stringify(samples));
    check(Math.abs(after.opacity-before.opacity) < .32, 'single-frame fade jump: ' + JSON.stringify(samples));
  }
  if (entering) {
    check(samples[1].opacity > 0 && samples[1].opacity < .05 && samples[2].opacity < .15, 'content appeared too abruptly in its first frame: ' + JSON.stringify(samples));
    console.log('PASS page focus: 10ms opacity ' + samples[1].opacity.toFixed(4) + ', first 60Hz frame ' + samples[2].opacity.toFixed(4) + ', blur 8px → 0px monotonic, position unchanged');
  }
}

export async function testMotion(page, origin, audit) {
  await page.setViewportSize({width:1280,height:900});
  await page.emulateMedia({reducedMotion:'no-preference'});
  await page.goto(origin);
  await page.locator('site-dock[data-ready=true]').waitFor();
  await page.evaluate(() => {
    window.__motionAnimations = []; window.__oldMain = document.getElementById('page-content');
    window.__oldMain.style.filter = 'brightness(0.97)';
    const animate = Element.prototype.animate;
    Element.prototype.animate = function(frames, options) {
      const animation = animate.call(this, frames, options);
      if (/^page-(back-)?(away|arrive)$/.test(options?.id ?? '')) {
        queueMicrotask(() => { animation.pause(); animation.currentTime = Number(animation.effect.getTiming().duration) / 2; });
        window.__motionAnimations.push({animation,element:this,id:options.id});
      }
      return animation;
    };
    window.__skippedSnapshots = [];
    const start = document.startViewTransition.bind(document);
    document.startViewTransition = (...args) => {
      const transition = start(...args);
      transition.ready.then(() => window.__skippedSnapshots.push(false), () => window.__skippedSnapshots.push(true));
      return transition;
    };
    document.addEventListener('astro:after-swap', () => {
      window.__enteringDockActions = [...document.querySelectorAll('site-dock [data-dock-key]')].filter(el => el.getAnimations().some(a => a.id === 'dock-item-enter')).map(el => el.dataset.dockKey);
      requestAnimationFrame(() => {
        window.__dockEnter = document.querySelector('[data-like]')?.getAnimations().map(a => ({id:a.id,timing:a.effect.getTiming(),frames:a.effect.getKeyframes()}));
      });
    });
  });
  await page.getByRole('link',{name:'浏览器测试文章',exact:true}).click();
  await page.waitForFunction(() => document.getElementById('page-content').dataset.pageMotion === 'departing');
  const away = await page.evaluate(() => { const a=window.__motionAnimations.at(-1).animation; return {timing:a.effect.getTiming(),frames:a.effect.getKeyframes(),state:a.playState,time:a.currentTime}; });
  check(away.state === 'paused' && away.time === away.timing.duration / 2, 'departing middle frame was not frozen');
  check(away.timing.duration === 100 && away.timing.easing === 'cubic-bezier(0.3, 0, 1, 1)' && away.timing.fill === 'both', 'outgoing MD3 curve or fill missing: ' + JSON.stringify(away));
  check(await page.locator('#page-content').evaluate(el => { const opacity = Number(getComputedStyle(el).opacity); return opacity > 0 && opacity < 1; }), 'departure is not visibly between endpoints');
  await verifyFocus(page, false);
  check(await page.evaluate(() => window.__oldMain.isConnected && document.querySelectorAll('main').length === 1 && !document.querySelector('.discussion')), 'new page appeared before old page departed');
  await page.screenshot({path:'/tmp/sloray-page-departing.png'});
  await page.evaluate(() => { const a = window.__motionAnimations.at(-1).animation; a.currentTime = Number(a.effect.getTiming().duration); });
  check(await page.locator('#page-content').evaluate(el => getComputedStyle(el).opacity === '0'), 'old page became visible at the handoff');
  await page.evaluate(() => window.__motionAnimations.at(-1).animation.finish());
  await page.locator('.discussion[data-bound=true]').waitFor();
  await page.waitForFunction(() => document.getElementById('page-content').dataset.pageMotion === 'arriving');
  const arrive = await page.evaluate(() => { const a=window.__motionAnimations.at(-1).animation; return {timing:a.effect.getTiming(),frames:a.effect.getKeyframes(),state:a.playState,time:a.currentTime}; });
  check(arrive.state === 'paused' && arrive.time === arrive.timing.duration / 2, 'arriving middle frame was not frozen');
  check(arrive.timing.duration === 200 && arrive.timing.easing === 'cubic-bezier(0.2, 0, 0, 1)' && arrive.timing.fill === 'both', 'incoming MD3 curve or fill missing: ' + JSON.stringify(arrive));
  check(await page.locator('#page-content').evaluate(el => { const opacity = Number(getComputedStyle(el).opacity); return opacity > 0 && opacity < 1; }), 'arrival is not visibly between endpoints');
  await verifyFocus(page, true);
  check(away.frames.at(-1).opacity === '0' && arrive.frames[0].opacity === '0', 'page fade missing');
  check([...away.frames,...arrive.frames].every(f => !('transform' in f)), 'page still moves or scales');
  check(await page.evaluate(() => !window.__oldMain.isConnected && document.querySelectorAll('main').length === 1 && window.__oldMain.style.filter === 'brightness(0.97)' && !window.__oldMain.getAnimations().length && !window.__oldMain.style.opacity), 'old content remained during arrival or its original filter was changed');
  await page.waitForFunction(() => window.__skippedSnapshots.length > 0);
  check(await page.evaluate(() => window.__skippedSnapshots.every(Boolean)), 'native snapshot overlay was not skipped');
  await page.screenshot({path:'/tmp/sloray-page-arriving.png'});
  await page.evaluate(() => window.__motionAnimations.at(-1).animation.currentTime = 0);
  check(await page.locator('#page-content').evaluate(el => getComputedStyle(el).opacity === '0'), 'new page flashed before its entry');
  await page.evaluate(() => window.__motionAnimations.at(-1).animation.finish());
  await page.waitForFunction(() => !document.getElementById('page-content').dataset.pageMotion);
  check(await page.locator('#page-content').evaluate(el => getComputedStyle(el).opacity === '1' && getComputedStyle(el).filter === 'none' && getComputedStyle(el).willChange === 'auto' && !el.style.opacity && !el.getAnimations().length), 'motion left content hidden, blurred or animated');
  check(await page.evaluate(() => window.__enteringDockActions.includes('like') && !window.__enteringDockActions.includes('home')), 'retained Dock actions were reanimated');
  await page.waitForFunction(() => window.__dockEnter?.some(a => a.id === 'dock-item-enter'));
  check(await page.evaluate(() => window.__dockEnter.find(a => a.id === 'dock-item-enter').timing.easing === 'cubic-bezier(0.2, 0, 0, 1)'), 'new Dock actions do not use the shared standard easing');
  await page.waitForFunction(() => !document.querySelector('site-dock[data-moving]'));
  await page.evaluate(() => history.back());
  await page.waitForFunction(() => window.__motionAnimations.at(-1).id === 'page-back-away');
  check(await page.evaluate(() => window.__motionAnimations.at(-1).animation.effect.getKeyframes().every(frame => !('transform' in frame)) && getComputedStyle(document.getElementById('page-content')).transform === 'none'), 'history departure still moves the page');
  await page.evaluate(() => window.__motionAnimations.at(-1).animation.finish());
  await page.waitForFunction(() => window.__motionAnimations.at(-1).id === 'page-back-arrive');
  check(await page.evaluate(() => window.__motionAnimations.at(-1).animation.effect.getKeyframes().every(frame => !('transform' in frame)) && getComputedStyle(document.getElementById('page-content')).transform === 'none'), 'history entry still moves the page');
  await page.evaluate(() => window.__motionAnimations.at(-1).animation.finish());
  await page.getByRole('link',{name:'浏览器测试文章',exact:true}).waitFor();

  await testImageMotion(page, origin, audit);
  await page.goto(origin);
  console.log('PASS 正文缓起步/8px 聚焦逐帧单调/原有滤镜恢复、串行交接无叠画、跳过快照、MD3 前进/返回、Dock 入场');
}
