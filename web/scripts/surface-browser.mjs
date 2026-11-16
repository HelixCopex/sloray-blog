function check(value, message) { if (!value) throw new Error(message); }
async function navigate(page, href) {
  await page.evaluate(href => { const a=document.createElement('a'); a.href=href; document.body.append(a); a.click(); a.remove(); }, href);
}
async function phase(page, id) {
  await page.waitForFunction(id => window.__surfaceFocusAnimations.at(-1)?.id === id, id);
}
async function finishFocus(page) { await page.evaluate(() => window.__surfaceFocusAnimations.at(-1).finish()); }
async function finishSurface(page) {
  await page.evaluate(() => window.__surfaces.at(-1).finish());
  await page.waitForFunction(() => !document.getElementById('page-surface').hasAttribute('data-morphing'));
}

/** Real router, persistent background paint, long/short geometry, interruption and island resize. */
export async function testSurface(browser, origin) {
  const context = await browser.newContext({viewport:{width:1280,height:900},reducedMotion:'no-preference'});
  await context.addInitScript(() => {
    document.startViewTransition = undefined;
    window.__surfaces = []; window.__surfaceFocusAnimations = [];
    const animate = Element.prototype.animate;
    Element.prototype.animate = function(frames, options) {
      const a = animate.call(this, frames, options);
      if (options?.id === 'surface-morph') { a.pause(); a.currentTime=0; window.__surfaces.push(a); }
      if (/^page-(back-)?(away|arrive)$/.test(options?.id ?? '')) { a.pause(); a.currentTime=Number(options.duration)/2; window.__surfaceFocusAnimations.push(a); }
      return a;
    };
    // Use the real image-theme surface without any external image/network dependency.
    document.addEventListener('astro:before-swap', event => { event.newDocument.body.dataset.background='image'; });
  });
  try {
    const page = await context.newPage();
    for (const [from,to,name] of [['/posts/browser-seed','/toc-page','short-long'],['/toc-page','/posts/browser-seed','long-short']]) {
      await page.goto(origin + from);
      await page.waitForFunction(() => !!customElements.get('focus-image'));
      await page.evaluate(() => {
        document.body.dataset.background='image';
        const main=document.getElementById('content'); main.style.width='640px';
        window.__surfaceNode=document.getElementById('page-surface');
        window.__oldSurface=window.__surfaceNode.getBoundingClientRect().toJSON();
        document.addEventListener('astro:before-swap', event => { event.newDocument.getElementById('content').style.width='900px'; }, {once:true});
      });
      await navigate(page, to); await phase(page, 'page-away');
      check(await page.evaluate(() => {
        const surface=document.getElementById('page-surface'), s=getComputedStyle(surface), main=getComputedStyle(document.getElementById('content'));
        return surface===window.__surfaceNode && s.opacity==='1' && s.filter==='none' && s.backgroundColor!=='rgba(0, 0, 0, 0)' && main.opacity==='1' && main.filter==='none';
      }), 'surface faded/blurred with departing content');
      await finishFocus(page); await phase(page, 'page-arrive');
      const samples = await page.evaluate(() => {
        const surface=document.getElementById('page-surface'), main=document.getElementById('content'), content=document.getElementById('page-content');
        const animation=window.__surfaces.at(-1), contentRect=content.getBoundingClientRect();
        const frames=[0,.1,.25,.5,.75,1].map(progress => {
          animation.currentTime=200*progress;
          const r=surface.getBoundingClientRect(), c=content.getBoundingClientRect(), s=getComputedStyle(surface);
          return {progress,x:r.x,y:r.y,width:r.width,height:r.height,opacity:s.opacity,filter:s.filter,stationary:Math.abs(c.x-contentRect.x)<.1&&Math.abs(c.y-contentRect.y)<.1&&c.width===contentRect.width&&c.height===contentRect.height};
        });
        animation.currentTime=100;
        return {frames,old:window.__oldSurface,target:main.getBoundingClientRect().toJSON(),same:surface===window.__surfaceNode,timing:animation.effect.getTiming()};
      });
      check(samples.same && samples.frames.every(s => s.opacity==='1' && s.filter==='none' && s.stationary), 'morph replaced/faded/blurred the surface or resized text: ' + JSON.stringify(samples));
      check(samples.timing.duration===200 && samples.timing.easing==='cubic-bezier(0.2, 0, 0, 1)', 'surface MD3 timing changed');
      for (const key of ['x','y','width','height']) {
        check(Math.abs(samples.frames[0][key]-samples.old[key])<.2 && Math.abs(samples.frames.at(-1)[key]-samples.target[key])<.2, 'surface endpoint jumped: ' + JSON.stringify(samples));
        const values=samples.frames.map(s => s[key]), sign=Math.sign(samples.target[key]-samples.old[key]);
        check(values.every((v,i) => i===0 || (v-values[i-1])*sign>=-.1), 'surface reversed or overshot: ' + key);
      }
      check(Math.abs(samples.old.height-samples.target.height)>100 && samples.frames[3].width>640 && samples.frames[3].width<900, 'long/short geometry case did not exercise real morphing');
      await page.screenshot({path:`/tmp/sloray-surface-${name}.png`});

      // An island changes height while the morph is paused halfway. It must rebase continuously.
      const beforeResize = await page.evaluate(() => document.getElementById('page-surface').getBoundingClientRect().toJSON());
      const count = await page.evaluate(() => window.__surfaces.length);
      await page.evaluate(() => { const island=document.createElement('div'); island.style.height='600px'; document.getElementById('page-content').append(island); });
      await page.waitForFunction(count => window.__surfaces.length>count, count);
      check(await page.evaluate(before => {
        const r=document.getElementById('page-surface').getBoundingClientRect();
        return ['x','y','width','height'].every(key => Math.abs(r[key]-before[key])<.2);
      }, beforeResize), 'island resize jumped the currently displayed surface');
      await finishSurface(page); await finishFocus(page);
      check(await page.evaluate(() => {
        const surface=document.getElementById('page-surface'), a=surface.getBoundingClientRect(), b=surface.parentElement.getBoundingClientRect();
        return ['x','y','width','height'].every(key => Math.abs(a[key]-b[key])<.2) && !surface.getAnimations().length && getComputedStyle(surface).position==='absolute' && document.documentElement.scrollWidth===innerWidth;
      }), 'completed surface has wrong size, scrollbar, or leftover animation');
      console.log(`PASS persistent surface ${name}: ${Math.round(samples.old.width)}×${Math.round(samples.old.height)} → ${Math.round(samples.target.width)}×${Math.round(samples.target.height)}, opaque, no text movement; island resize continuous`);
    }

    // Preserve a running morph during the next fetch, then rebase at the next swap.
    await navigate(page, '/toc-page'); await phase(page, 'page-away'); await finishFocus(page); await phase(page, 'page-arrive');
    await page.evaluate(() => { window.__surfaces.at(-1).currentTime=100; window.__interruptedSurface=document.getElementById('page-surface').getBoundingClientRect().toJSON(); });
    await navigate(page, '/posts/browser-seed'); await phase(page, 'page-away'); await finishFocus(page); await phase(page, 'page-arrive');
    check(await page.evaluate(() => {
      const r=document.getElementById('page-surface').getBoundingClientRect();
      return ['x','y','width','height'].every(key => Math.abs(r[key]-window.__interruptedSurface[key])<.2);
    }), 'superseding navigation snapped to the unfinished surface target');
    await page.emulateMedia({reducedMotion:'reduce'});
    await page.waitForFunction(() => !document.querySelector('[data-page-motion], [data-morphing]'));
    const count = await page.evaluate(() => window.__surfaces.length);
    await navigate(page, '/toc-page'); await page.waitForURL(origin+'/toc-page');
    check(await page.evaluate(count => window.__surfaces.length===count && getComputedStyle(document.getElementById('page-content')).filter==='none', count), 'reduced motion still morphs or blurs content');
    console.log('PASS persistent surface interruption continuity / reduced motion cleanup');
  } finally { await context.close(); }

  // Also observe uninterrupted playback, rather than only inspecting paused keyframes.
  const live = await browser.newContext({viewport:{width:1280,height:900},reducedMotion:'no-preference'});
  try {
    const page = await live.newPage();
    await page.goto(origin + '/posts/browser-seed');
    await page.waitForFunction(() => !!customElements.get('focus-image'));
    await page.evaluate(() => {
      document.body.dataset.background='image';
      document.addEventListener('astro:before-swap', event => { event.newDocument.body.dataset.background='image'; }, {once:true});
      window.__liveFocusFrames=[];
      document.addEventListener('astro:after-swap', () => {
        const element=document.getElementById('page-content'), surface=document.getElementById('page-surface');
        const sample = time => {
          const s=getComputedStyle(element), r=element.getBoundingClientRect();
          window.__liveFocusFrames.push({time,opacity:Number(s.opacity),blur:Number(s.filter.match(/blur\(([\d.]+)px\)/)?.[1] ?? 0),x:r.x,y:r.y,surface:getComputedStyle(surface).opacity,transform:s.transform});
          if (element.dataset.pageMotion || window.__liveFocusFrames.length===1) requestAnimationFrame(sample);
          else window.__liveFocusDone=true;
        };
        requestAnimationFrame(sample);
      }, {once:true});
    });
    await navigate(page, '/toc-page');
    await page.waitForFunction(() => window.__liveFocusDone);
    const frames = await page.evaluate(() => window.__liveFocusFrames);
    check(frames.length>=4 && frames.some(f => f.opacity>0 && f.opacity<1) && frames[0].opacity<.2 && frames.at(-1).opacity===1, 'real playback skipped the focus transition: ' + JSON.stringify(frames));
    check(frames.every((f,i) => f.surface==='1' && f.transform==='none' && Math.abs(f.x-frames[0].x)<.1 && Math.abs(f.y-frames[0].y)<.1 && (!i || f.opacity>=frames[i-1].opacity && f.blur<=frames[i-1].blur)), 'real frames moved content, blinked the surface, or reversed focus: ' + JSON.stringify(frames));
    const gap=Math.max(...frames.slice(1).map((f,i) => f.time-frames[i].time));
    console.log(`PASS real focus playback: ${frames.length} frames, max interval ${gap.toFixed(1)}ms, stationary text / visible surface / monotonic focus`);
  } finally { await live.close(); }
}
