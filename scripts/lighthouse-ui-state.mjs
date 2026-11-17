// Loaded by the pinned Lighthouse CLI; reuse its own gatherer without adding a dependency.
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs/promises';
const {default: Accessibility} = await import(pathToFileURL(path.resolve(path.dirname(process.argv[1]), '../core/gather/gatherers/accessibility.js')).href);

class UiAccessibility extends Accessibility {
  async startInstrumentation({driver}) {
    await driver.executionContext.evaluateOnNewDocument(kind => {
      document.addEventListener('DOMContentLoaded', async () => {
        await Promise.all([customElements.whenDefined('site-dock'), customElements.whenDefined(kind === 'search' ? 'dock-search' : 'action-dialogs')]);
        document.querySelector(`[data-${kind}-open]`)?.click();
      }, {once:true});
    }, {args:[process.env.SLORAY_LIGHTHOUSE_UI_STATE]});
  }
  async getArtifact(context) {
    const state = await context.driver.executionContext.evaluate(async kind => {
      for (let attempt=0;attempt<100;attempt++) {
        const node=document.querySelector(kind === 'search' ? '#dock-search-form' : '[data-comment-dialog]');
        const phase=kind === 'search' ? node?.dataset.searchPhase : node?.dataset.dialogPhase;
        if (node?.checkVisibility() && phase === 'open') return {kind,phase,visible:true,modal:!!document.querySelector('dialog:modal')};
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
