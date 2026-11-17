import assert from 'node:assert/strict';

export async function testDockSearch(browser, origin, axeSource) {
  const errors=[];
  for (const viewport of [{width:1280,height:900},{width:412,height:823},{width:320,height:700}]) {
    const context=await browser.newContext({viewport,reducedMotion:'no-preference'}), page=await context.newPage();
    page.on('pageerror',error=>errors.push(error.message));
    try {
      await page.goto(origin+'/posts/browser-seed');
      await page.locator('.discussion[data-bound=true]').waitFor();
      const source=page.locator('[data-search-open]'), form=page.locator('#dock-search-form'), input=page.locator('#dock-search-q');
      const before=await page.evaluate(()=>({scroll:scrollY,top:document.querySelector('article').getBoundingClientRect().top}));
      const button=await source.boundingBox();
      await source.click();
      const timing=await form.evaluate(node=>{
        const animation=node.getAnimations().find(item=>item.id==='dock-search-enter');
        animation.pause(); animation.currentTime=0;
        const start=node.getBoundingClientRect().width;
        animation.currentTime=animation.effect.getTiming().duration/2;
        return {start,middle:node.getBoundingClientRect().width,...animation.effect.getTiming()};
      });
      assert.equal(timing.duration,viewport.width>=1000?300:250);
      assert.equal(timing.easing,viewport.width>=1000?'cubic-bezier(0.2, 0, 0, 1)':'cubic-bezier(0, 0, 0, 1)');
      if(viewport.width>=1000) { assert.ok(Math.abs(timing.start-button.width)<1); assert.ok(timing.middle>button.width&&timing.middle<384); }
      await form.evaluate(node=>node.getAnimations({subtree:true}).forEach(item=>item.finish()));
      await page.waitForFunction(()=>document.querySelector('#dock-search-form').dataset.searchPhase==='open');
      assert.equal(await page.locator('dialog[open]').count(),0);
      assert.equal(await input.evaluate(node=>document.activeElement===node),true);
      assert.deepEqual(await page.evaluate(()=>({scroll:scrollY,top:document.querySelector('article').getBoundingClientRect().top})),before);
      const box=await form.boundingBox(), dock=await page.locator('.dock-panel').boundingBox();
      if(viewport.width>=1000) { assert.ok(Math.abs(box.x-button.x)<1); assert.ok(Math.abs(box.y-button.y)<1); }
      else { assert.ok(box.y+box.height<=dock.y-10); assert.ok(box.x>=12&&box.x+box.width<=viewport.width-11); }
      await page.addScriptTag({content:axeSource});
      const audit=await page.evaluate(()=>window.axe.run(document,{runOnly:{type:'tag',values:['wcag2a','wcag2aa','wcag21aa']}}));
      assert.deepEqual(audit.violations.map(item=>({id:item.id,targets:item.nodes.map(node=>node.target)})),[]);
      await page.screenshot({path:`.dev-cache/search-${viewport.width}-open.png`});
      await input.fill('取消后保留的搜索'); await input.press('Escape');
      const returning=await form.evaluate(node=>node.getAnimations().find(item=>item.id==='dock-search-exit').effect.getTiming());
      assert.equal(returning.easing,'cubic-bezier(0.2, 0, 0, 1)');
      await form.waitFor({state:'hidden'});
      assert.equal(await source.evaluate(node=>node===document.activeElement),true);
      await source.click();
      assert.equal(await input.inputValue(),'取消后保留的搜索');
      await page.locator('article h1').click(); await form.waitFor({state:'hidden'});
      await source.click();
      await page.setViewportSize({width:viewport.width,height:viewport.height-150});
      await page.waitForFunction(()=>document.querySelector('#dock-search-form').dataset.searchPhase==='open');
      const resized=await form.boundingBox(); assert.ok(resized.y>=0&&resized.y+resized.height<=viewport.height-150);
      await input.press('Escape'); await form.waitFor({state:'hidden'});
      await page.emulateMedia({reducedMotion:'reduce'});
      await source.click(); assert.equal(await form.evaluate(node=>node.getAnimations({subtree:true}).length),0);
      await input.fill('浏览器'); await input.press('Enter');
      await page.waitForURL('**/search?q=*');
      assert.equal(await form.isVisible(),false); assert.equal(await page.locator('[data-search-origin-hidden]').count(),0);
      await page.goBack(); await page.locator('.discussion[data-bound=true]').waitFor();
      await page.locator('[data-search-open]').click(); await page.locator('#dock-search-q').press('Escape');
      console.log(`PASS ${viewport.width}px 桌面按钮横向胶囊/手机 Dock 上方输入、MD3 tokens、正文零位移/无模态遮罩、键盘回车/Esc、点击外部、resize、减少动态效果、历史往返和 axe`);
    } finally { await context.close(); }
  }
  const plain=await browser.newContext({reducedMotion:'reduce'});
  try {
    await plain.addInitScript(() => { HTMLElement.prototype.showPopover=undefined; HTMLElement.prototype.hidePopover=undefined; });
    const page=await plain.newPage(); await page.goto(origin);
    await page.locator('[data-search-open]').click(); await page.locator('#dock-search-q').fill('普通定位回退');
    assert.equal(await page.locator('#dock-search-form').getAttribute('popover'),null);
    await page.locator('#dock-search-q').press('Escape');
    assert.equal(await page.locator('#dock-search-form').isVisible(),false);
  } finally { await plain.close(); }
  const fallback=await browser.newContext({javaScriptEnabled:false});
  try { const page=await fallback.newPage(); await page.goto(origin); await page.locator('[data-search-open]').click(); await page.waitForURL('**/search'); }
  finally { await fallback.close(); }
  assert.deepEqual(errors,[]);
}
