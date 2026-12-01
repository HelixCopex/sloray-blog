function check(value, message) { if (!value) throw new Error(message); }
async function navigate(page, href) {
  await page.evaluate(href => { const a=document.createElement('a'); a.href=href; document.body.append(a); a.click(); a.remove(); }, href);
}
async function phase(page, id) {
  await page.waitForFunction(id => window.__surfaceFocusAnimations.at(-1)?.animation.id === id && window.__surfaceFocusAnimations.at(-1).animation.playState === 'paused', id);
}
async function finishFocus(page) { await page.evaluate(() => window.__surfaceFocusAnimations.at(-1).animation.finish()); }
async function clean(page) {
  await page.waitForFunction(() => !document.querySelector('[data-page-motion], [data-surface-motion], .page-surface-layer'));
  check(await page.evaluate(() => {
    const surface=document.getElementById('page-surface'), s=getComputedStyle(surface);
    return !surface.style.background && s.backgroundColor!=='rgba(0, 0, 0, 0)' && !surface.getAnimations({subtree:true}).length && document.documentElement.scrollWidth===innerWidth;
  }), 'surface did not restore its natural paint or left layers/animations/overflow');
}
function samePaint(a,b) {
  return a.length===b.length && a.every((paint,i) => Math.abs(paint.opacity-b[i].opacity)<.0001 && ['x','y','width','height'].every(key => Math.abs(paint[key]-b[i][key])<.2));
}

/** Shared-clock geometry/fade, twofold boundary, late island resize and interrupted crossfade. */
export async function testSurface(browser, origin) {
  const context = await browser.newContext({viewport:{width:1280,height:900},reducedMotion:'no-preference'});
  await context.addInitScript(() => {
    document.startViewTransition = undefined;
    window.__surfaceAnimations=[]; window.__surfaceFocusAnimations=[];
    const animate = Element.prototype.animate;
    Element.prototype.animate = function(frames, options) {
      const animation=animate.call(this, frames, options);
      const surface=options?.id?.startsWith('surface-'), focus=/^page-(back-)?(away|arrive)$/.test(options?.id ?? '');
      if (surface || focus) {
        const sample={animation,startedAt:null,duration:Number(options.duration)};
        (surface ? window.__surfaceAnimations : window.__surfaceFocusAnimations).push(sample);
        // Observe the assigned common start time before pausing the real animations.
        queueMicrotask(() => { sample.startedAt=animation.startTime; animation.pause(); animation.currentTime=surface ? 0 : sample.duration/2; });
      }
      return animation;
    };
    window.__surfacePaints = () => [...document.querySelectorAll('.page-surface-layer')].map(layer => {
      const r=layer.getBoundingClientRect(); return {x:r.x,y:r.y,width:r.width,height:r.height,opacity:Number(getComputedStyle(layer).opacity)};
    });
    window.__seekSurface = time => {
      const focus=window.__surfaceFocusAnimations.at(-1); focus.animation.currentTime=time;
      window.__surfaceAnimations.filter(s => s.animation.playState!=='idle').forEach(s => { s.animation.currentTime=Math.max(0,time-(s.startedAt-focus.startedAt)); });
    };
    document.addEventListener('astro:before-swap', event => { event.newDocument.body.dataset.background='image'; });
  });
  try {
    const page=await context.newPage();
    const cases=[
      ['moderate',900,1200,'morph',640,900],
      ['twofold',1000,2000,'morph',640,900],
      ['over-twofold',1000,2001,'fade',640,900],
      ['reverse-over-twofold',2001,1000,'fade',640,900],
      ['wide-change',1000,1000,'fade',400,820],
      ['short-long',null,null,'fade',640,900],
      ['long-short',null,null,'fade',640,900],
    ];
    for (const [name,oldHeight,newHeight,mode,oldWidth,newWidth] of cases) {
      const from=name==='long-short' ? '/toc-page' : '/posts/browser-seed';
      const to=name==='short-long' ? '/toc-page' : '/posts/browser-seed?surface='+name;
      await page.goto(origin+from);
      await page.waitForFunction(() => !!customElements.get('focus-image'));
      await page.evaluate(({oldHeight,newHeight,oldWidth,newWidth}) => {
        document.body.dataset.background='image';
        const main=document.getElementById('content'); main.style.width=oldWidth+'px';
        if (oldHeight) main.style.height=oldHeight+'px';
        window.__surfaceNode=document.getElementById('page-surface');
        window.__oldSurface=window.__surfaceNode.getBoundingClientRect().toJSON();
        document.addEventListener('astro:before-swap', event => {
          const main=event.newDocument.getElementById('content'); main.style.width=newWidth+'px';
          if (newHeight) main.style.height=newHeight+'px';
        }, {once:true});
        document.addEventListener('astro:after-swap', () => {
          window.__preparedSurface={phase:document.getElementById('page-surface').dataset.surfaceMotion,animations:window.__surfaceAnimations.length,paint:window.__surfacePaints(),opacity:getComputedStyle(document.getElementById('page-content')).opacity};
        }, {once:true});
      }, {oldHeight,newHeight,oldWidth,newWidth});
      await navigate(page,to); await phase(page,'page-away');
      check(await page.evaluate(() => getComputedStyle(window.__surfaceNode).opacity==='1' && getComputedStyle(window.__surfaceNode).filter==='none' && !window.__surfaceNode.children.length), 'background faded with departing content');
      await finishFocus(page); await phase(page,'page-arrive');
      const samples=await page.evaluate(() => {
        const surface=document.getElementById('page-surface'), content=document.getElementById('page-content'), rect=content.getBoundingClientRect();
        const clock=window.__surfaceFocusAnimations.at(-1);
        const animations=window.__surfaceAnimations.filter(a => a.animation.playState!=='idle');
        const frames=[0,.1,.25,.5,.75,1].map(progress => {
          window.__seekSurface(progress*200);
          const c=content.getBoundingClientRect();
          return {progress,opacity:Number(getComputedStyle(content).opacity),paint:window.__surfacePaints(),stationary:Math.abs(c.x-rect.x)<.1&&Math.abs(c.y-rect.y)<.1&&c.width===rect.width&&c.height===rect.height};
        });
        window.__seekSurface(100);
        return {frames,mode:surface.dataset.surfaceMotion,prepared:window.__preparedSurface,old:window.__oldSurface,target:surface.parentElement.getBoundingClientRect().toJSON(),same:surface===window.__surfaceNode,clock:{start:clock.startedAt,duration:clock.duration},timings:animations.map(s => ({start:s.startedAt,duration:s.duration,id:s.animation.id}))};
      });
      check(samples.prepared.phase==='preparing' && samples.prepared.opacity==='0' && samples.prepared.animations===0, 'background started before the focus frame: '+JSON.stringify(samples));
      check(samples.same && samples.mode===mode && samples.frames.every(f => f.stationary), 'wrong surface mode, replaced root or moved text: '+JSON.stringify(samples));
      check(samples.timings.every(t => t.start===samples.clock.start && t.duration===samples.clock.duration && t.duration===200), 'surface and focus do not share exact start/end: '+JSON.stringify(samples));
      if (mode==='morph') {
        for (const key of ['x','y','width','height']) {
          const values=samples.frames.map(f => f.paint[0][key]), sign=Math.sign(samples.target[key]-samples.old[key]);
          check(Math.abs(values[0]-samples.old[key])<.2 && Math.abs(values.at(-1)-samples.target[key])<.2 && values.every((v,i) => i===0 || (v-values[i-1])*sign>=-.1), 'morph jumped, reversed, or overshot: '+key);
        }
        check(samples.frames.every(f => f.paint.length===1 && f.paint[0].opacity===1), 'normal morph faded the background');
      } else {
        check(samples.frames.every(f => f.paint.length===2 && Math.abs(f.paint[1].opacity-f.opacity)<.0001 && Math.abs(f.paint[0].opacity+f.paint[1].opacity-1)<.0001), 'large-change crossfade does not follow focus: '+JSON.stringify(samples));
        for (const key of ['x','y','width','height']) check(samples.frames.every(f => Math.abs(f.paint[0][key]-samples.old[key])<.2 && Math.abs(f.paint[1][key]-samples.target[key])<.2), 'large-change fallback still stretched the background');
      }
      await page.screenshot({path:`/tmp/sloray-sync-${name}.png`});

      if (name==='moderate') {
        // Changes at 100ms and 180ms must spend 100ms and 20ms, never restart 200ms.
        for (const [time,height,expectedMode] of [[100,1350,'morph'],[180,4000,'fade']]) {
          await page.evaluate(time => window.__seekSurface(time),time);
          const before=await page.evaluate(() => window.__surfacePaints().filter(p => p.opacity>.005));
          const count=await page.evaluate(() => window.__surfaceAnimations.length);
          await page.evaluate(height => { document.getElementById('content').style.height=height+'px'; },height);
          await page.waitForFunction(count => window.__surfaceAnimations.length>count,count);
          const retarget=await page.evaluate(() => ({paint:window.__surfacePaints().filter(p => p.opacity>.005),mode:document.getElementById('page-surface').dataset.surfaceMotion,clock:window.__surfaceFocusAnimations.at(-1).startedAt,timings:window.__surfaceAnimations.filter(s => s.animation.playState!=='idle').map(s => ({start:s.startedAt,duration:s.duration}))}));
          check(samePaint(before,retarget.paint) && retarget.mode===expectedMode, 'island resize jumped its displayed background');
          // Equivalent WAAPI timestamps can differ in the last binary digit when read back in milliseconds.
          const deadlineUs = Math.round(retarget.clock * 1000) + 200_000;
          check(retarget.timings.length > 0 && retarget.timings.every(t =>
            t.duration === 200 - time && Math.round((t.start + t.duration) * 1000) === deadlineUs
          ), 'island resize missed the 200ms focus deadline: ' + JSON.stringify({time, deadlineUs, timings:retarget.timings}));
        }
      }
      await finishFocus(page); await clean(page);
      console.log(`PASS synchronized surface ${name}: ${mode}, common 200ms start/end; no text movement or background stretch`);
    }

    // A partially faded scene must survive another navigation without flashing to either endpoint.
    await navigate(page,'/toc-page'); await phase(page,'page-away'); await finishFocus(page); await phase(page,'page-arrive');
    await page.evaluate(() => window.__seekSurface(100));
    const before=await page.evaluate(() => window.__surfacePaints().filter(p => p.opacity>.005));
    await navigate(page,'/posts/browser-seed'); await phase(page,'page-away'); await finishFocus(page); await phase(page,'page-arrive');
    const after=await page.evaluate(() => window.__surfacePaints().filter(p => p.opacity>.005));
    check(samePaint(before,after), 'interrupted crossfade lost its currently displayed paint');
    await page.emulateMedia({reducedMotion:'reduce'}); await clean(page);
    const count=await page.evaluate(() => window.__surfaceAnimations.length);
    await navigate(page,'/toc-page'); await page.waitForURL(origin+'/toc-page');
    check(await page.evaluate(count => window.__surfaceAnimations.length===count && getComputedStyle(document.getElementById('page-content')).filter==='none',count), 'reduced motion still animates the background');
    console.log('PASS surface retarget at 100/180ms preserves deadline / interrupted crossfade continuity / reduced-motion cleanup');
  } finally { await context.close(); }

  // Unpaused native playback must expose matching motion phases on every rendering frame.
  const live=await browser.newContext({viewport:{width:1280,height:900},reducedMotion:'no-preference'});
  try {
    const page=await live.newPage();
    for (const [mode,to] of [['morph','/posts/browser-seed?live-morph=1'],['fade','/toc-page']]) {
      await page.goto(origin+'/posts/browser-seed');
      await page.waitForFunction(() => !!customElements.get('focus-image'));
      await page.evaluate(mode => {
        document.body.dataset.background='image';
        if (mode==='morph') document.getElementById('content').style.height='1000px';
        document.addEventListener('astro:before-swap', event => {
          event.newDocument.body.dataset.background='image';
          if (mode==='morph') event.newDocument.getElementById('content').style.height='1400px';
        },{once:true});
        window.__liveFocusFrames=[];
        document.addEventListener('astro:after-swap', () => {
          const element=document.getElementById('page-content'), surface=document.getElementById('page-surface');
          const sample=time => {
            const s=getComputedStyle(element), r=element.getBoundingClientRect(), focus=element.getAnimations()[0];
            window.__liveFocusFrames.push({time,opacity:Number(s.opacity),blur:Number(s.filter.match(/blur\(([\d.]+)px\)/)?.[1] ?? 0),x:r.x,y:r.y,focus:element.dataset.pageMotion,mode:surface.dataset.surfaceMotion,clock:focus?.startTime,timings:surface.getAnimations({subtree:true}).map(a => ({start:a.startTime,duration:a.effect.getTiming().duration}))});
            if (element.dataset.pageMotion || window.__liveFocusFrames.length===1) requestAnimationFrame(sample); else window.__liveFocusDone=true;
          };
          requestAnimationFrame(sample);
        },{once:true});
      },mode);
      await navigate(page,to); await page.waitForFunction(() => window.__liveFocusDone);
      const frames=await page.evaluate(() => window.__liveFocusFrames);
      check(frames.length>=4 && frames[0].opacity<.2 && frames.at(-1).opacity===1 && frames.some(f => f.mode===mode), 'real playback skipped focus or chose wrong background mode');
      check(frames.every((f,i) => Boolean(f.focus)===Boolean(f.mode) && Math.abs(f.x-frames[0].x)<.1 && Math.abs(f.y-frames[0].y)<.1 && (!i || f.opacity>=frames[i-1].opacity && f.blur<=frames[i-1].blur)), 'real frames finished asynchronously, moved text or reversed focus: '+JSON.stringify(frames));
      const first=frames.find(f => f.timings.length);
      check(first.timings.every(t => t.start===first.clock && t.duration===200), 'real background/content start times differ');
      const gap=Math.max(...frames.slice(1).map((f,i) => f.time-frames[i].time));
      console.log(`PASS real synchronized ${mode}: ${frames.length} frames, max interval ${gap.toFixed(1)}ms, shared start/end and monotonic focus`);
    }
  } finally { await live.close(); }
}
