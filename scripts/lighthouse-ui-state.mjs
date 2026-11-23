// Loaded by the pinned Lighthouse CLI; reuse its own gatherer without adding a dependency.
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs/promises';
const {default: Accessibility} = await import(pathToFileURL(path.resolve(path.dirname(process.argv[1]), '../core/gather/gatherers/accessibility.js')).href);

class UiAccessibility extends Accessibility {
  async startInstrumentation({driver}) {
    await driver.executionContext.evaluateOnNewDocument(kind => {
      document.addEventListener('DOMContentLoaded', async () => {
        const search = kind !== 'comment';
        await Promise.all([customElements.whenDefined('site-dock'), customElements.whenDefined(search ? 'dock-search' : 'action-dialogs')]);
        document.querySelector(search ? '[data-search-open]' : '[data-comment-open]')?.click();
        if (kind === 'find') {
          const scope = document.querySelector('#dock-search-form select');
          scope.value = 'page';
          scope.dispatchEvent(new Event('change', { bubbles: true }));
          const input = document.querySelector('#dock-search-q');
          input.value = '观测';
          input.dispatchEvent(new Event('input', { bubbles: true }));
        }
      }, {once:true});
    }, {args:[process.env.SLORAY_LIGHTHOUSE_UI_STATE]});
  }
  async getArtifact(context) {
    const state = await context.driver.executionContext.evaluate(async kind => {
      for (let attempt=0;attempt<100;attempt++) {
        const node=document.querySelector(kind !== 'comment' ? '#dock-search-form' : '[data-comment-dialog]');
        const phase=kind !== 'comment' ? node?.dataset.searchPhase : node?.dataset.dialogPhase;
        const matches = kind === 'find' ? CSS.highlights?.get('dock-search-match')?.size : undefined;
        const ready = kind !== 'find' || (node?.dataset.scope === 'page' && Number(matches) > 0);
        if (node?.checkVisibility() && phase === 'open' && ready) return {kind,phase,visible:true,modal:!!document.querySelector('dialog:modal'),matches};
        await new Promise(resolve=>setTimeout(resolve,50));
      }
      throw new Error(`Lighthouse 未能打开 ${kind}，不得使用普通正文评分替代展开状态`);
    }, {args:[process.env.SLORAY_LIGHTHOUSE_UI_STATE],useIsolation:false});
    if (state.modal !== (state.kind === 'comment')) throw new Error('UI 模态状态与预期不符');
    await fs.writeFile(process.env.SLORAY_LIGHTHOUSE_UI_STATE_OUTPUT, JSON.stringify(state,null,2)+'\n');
    return super.getArtifact(context);
  }
}
const {default: desktop} = await import(pathToFileURL(path.resolve(path.dirname(process.argv[1]), '../core/config/desktop-config.js')).href);
export default {extends:'lighthouse:default', settings:process.env.SLORAY_LIGHTHOUSE_PROFILE === 'desktop' ? desktop.settings : {}, artifacts:[{id:'Accessibility',gatherer:UiAccessibility}]};
