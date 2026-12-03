// Loaded by the pinned Lighthouse CLI; reuse its own gatherer without adding a dependency.
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs/promises';
const {default: Accessibility} = await import(pathToFileURL(path.resolve(path.dirname(process.argv[1]), '../core/gather/gatherers/accessibility.js')).href);

class UiAccessibility extends Accessibility {
  async startInstrumentation({driver}) {
    await driver.executionContext.evaluateOnNewDocument(kind => {
      document.addEventListener('DOMContentLoaded', async () => {
        if (kind.startsWith('avatar-') || kind === 'footer-link') {
          const selector = kind === 'footer-link' ? 'theme-workbench[data-bound] [data-footer-add]' :
            `#account-avatar[data-bound] input[value="${kind.slice('avatar-'.length)}"]`;
          for (let attempt = 0; attempt < 100; attempt++) {
            const control = document.querySelector(selector);
            if (control?.checkVisibility()) { control.click(); break; }
            await new Promise(resolve => setTimeout(resolve, 50));
          }
          return;
        }
        if (kind === 'friend-application' || kind === 'page-history') {
          const selector = kind === 'friend-application' ? '.friend-apply summary' : '[data-page-history] summary';
          if (kind === 'friend-application') {
            await Promise.all([customElements.whenDefined('friend-application'), customElements.whenDefined('animated-disclosure')]);
          }
          document.querySelector(selector)?.click();
          return;
        }
        if (kind === 'home-topics') {
          await customElements.whenDefined('animated-disclosure');
          const [first, second] = document.querySelectorAll('.tag-topics > details');
          const summary = second?.querySelector(':scope > summary');
          if (first?.open && second && !second.open && summary) {
            summary.scrollIntoView({behavior:'instant', block:'center'});
            summary.addEventListener('click', () => summary.dataset.auditTopicClick = '2', {once:true});
            summary.click();
          }
          return;
        }
        if (kind === 'cover-summary') {
          await customElements.whenDefined('cover-summary');
          document.querySelector('cover-summary button:not([hidden])')?.click();
          return;
        }
        if (kind.endsWith('lightbox')) {
          await customElements.whenDefined('article-lightbox');
          if (kind === 'image-lightbox') {
            document.querySelector('.prose focus-image')?.scrollIntoView({behavior:'instant', block:'center'});
          }
          for (let attempt = 0; attempt < 100; attempt++) {
            const button = document.querySelector(kind.startsWith('gallery-') ? '[data-gallery] [data-gallery-open]' :
              '.prose [data-lightbox-trigger]:not([hidden])');
            if (button?.checkVisibility()) {
              button.click();
              if (kind === 'gallery-info-lightbox') document.querySelector('[data-lightbox-info-toggle]:not([hidden])')?.click();
              return;
            }
            await new Promise(resolve => setTimeout(resolve, 50));
          }
          return;
        }
        const search = !kind.startsWith('comment');
        await Promise.all([customElements.whenDefined('site-dock'), customElements.whenDefined(search ? 'dock-search' : 'action-dialogs')]);
        if (kind === 'comment-help') {
          await customElements.whenDefined('comment-help');
          document.querySelector('.discussion [data-comment-help-open]')?.click();
          return;
        }
        document.querySelector(search ? '[data-search-open]' : '[data-comment-open]')?.click();
        if (kind === 'comment-step-up') {
          for (let attempt = 0; attempt < 160; attempt++) {
            const form = document.querySelector('[data-dialog-phase=open] form[data-identity=guest]');
            if (form?.checkVisibility()) {
              form.elements.guest_name.value = '测试访客';
              form.elements.guest_email.value = 'reader@example.com';
              form.querySelector('textarea').value = '河岸观测记录';
              form.querySelector('button[type=submit]').click();
              break;
            }
            await new Promise(resolve => setTimeout(resolve, 50));
          }
        }
        if (['comment-quotes', 'comment-faces', 'comment-guest-faces', 'comment-composer-help'].includes(kind)) {
          const selector = kind === 'comment-quotes' ? '#comment-quote-trigger' :
            kind.endsWith('faces') ? '#comment-face-trigger' : '[data-comment-help-open]';
          for (let attempt = 0; attempt < 100; attempt++) {
            const trigger = document.querySelector('[data-dialog-phase=open] ' + selector);
            if (trigger?.checkVisibility()) { trigger.click(); break; }
            await new Promise(resolve => setTimeout(resolve, 50));
          }
        }
        if (kind === 'find') {
          document.querySelector('#dock-search-form [data-search-scope] input[value="page"]')?.click();
          const input = document.querySelector('#dock-search-q');
          input.value = '观测';
          input.dispatchEvent(new Event('input', { bubbles: true }));
        }
      }, {once:true});
    }, {args:[process.env.SLORAY_LIGHTHOUSE_UI_STATE]});
  }
  async getArtifact(context) {
    const state = await context.driver.executionContext.evaluate(async kind => {
      const attempts = kind === 'comment-step-up' ? 600 : 100;
      for (let attempt=0;attempt<attempts;attempt++) {
        if (kind.startsWith('avatar-') || kind === 'footer-link') {
          const selector = kind === 'footer-link' ? '[data-footer-links] [data-footer-url]' : `#${kind}:enabled`;
          if (document.querySelector(selector)?.checkVisibility()) return {kind, phase:'open', visible:true, modal:false};
          await new Promise(resolve => setTimeout(resolve, 50));
          continue;
        }
        if (kind === 'friend-application' || kind === 'page-history') {
          const details = document.querySelector(kind === 'friend-application' ? '.friend-apply details' : '[data-page-history]');
          const selector = kind === 'friend-application' ? '.friend-apply details[open] input:enabled' : '[data-page-history][open] ol button';
          if (details && !details.classList.contains('disclosure-moving')
            && document.querySelector(selector)?.checkVisibility({ opacityProperty: true, visibilityProperty: true })) {
            return {kind, phase:'open', visible:true, modal:false};
          }
          await new Promise(resolve => setTimeout(resolve, 50));
          continue;
        }
        if (kind === 'home-topics') {
          const topics = [...document.querySelectorAll('.tag-topics > details')];
          const links = topics.slice(0, 2).map(topic => [...topic.querySelectorAll('.topic-tags a[href]')]);
          const clicked = topics[1]?.querySelector('summary')?.dataset.auditTopicClick === '2';
          const ready = topics.length >= 2 && topics.slice(0, 2).every(topic =>
            topic.open && !topic.classList.contains('disclosure-moving')) && links.every(group =>
            group.length > 0 && group.every(link => link.checkVisibility({opacityProperty:true, visibilityProperty:true})));
          if (clicked && ready) return {kind,phase:'open',visible:true,modal:false,clickedTopic:2,
            openedTopics:topics.filter(topic => topic.open).length,
            visibleGroups:links.map(group => group.map(link => link.textContent.trim()))};
          await new Promise(resolve => setTimeout(resolve, 50));
          continue;
        }
        if (kind === 'cover-summary') {
          const open = document.querySelector('cover-summary button[aria-expanded="true"]');
          const summary = document.querySelector('cover-summary .reading-summary');
          if (open?.checkVisibility() && summary?.checkVisibility() && summary.scrollHeight <= summary.clientHeight + 1)
            return {kind,phase:'open',visible:true,modal:false};
          await new Promise(resolve => setTimeout(resolve, 50));
          continue;
        }
        if (kind === 'comment-help' || kind === 'comment-composer-help') {
          const help = document.querySelector('dialog[data-comment-help]:modal');
          const composerOpen = !!document.querySelector('[data-comment-dialog]:modal');
          if (help?.checkVisibility() && help.textContent.includes('Cravatar') &&
              composerOpen === (kind === 'comment-composer-help')) return {kind,phase:'open',visible:true,modal:true};
          await new Promise(resolve=>setTimeout(resolve,50));
          continue;
        }
        if (kind.endsWith('lightbox')) {
          const modal = document.querySelector('.article-lightbox-dialog:modal');
          const picture = modal?.querySelector('img');
          const infoReady = kind !== 'gallery-info-lightbox' ||
            modal?.querySelector('[data-lightbox-info] dd')?.checkVisibility();
          if (picture?.complete && picture.naturalWidth && !picture.getAnimations().length
            && infoReady && (!kind.startsWith('gallery-') || modal.querySelector('[data-lightbox-gallery]:not([hidden])'))) return {kind,phase:'open',visible:true,modal:true};
          await new Promise(resolve => setTimeout(resolve, 50));
          continue;
        }
        const comment = kind.startsWith('comment');
        const node=document.querySelector(comment ? '[data-comment-dialog]' : '#dock-search-form');
        const phase=comment ? node?.dataset.dialogPhase : node?.dataset.searchPhase;
        const matches = kind === 'find' ? CSS.highlights?.get('dock-search-match')?.size : undefined;
        const ready = kind !== 'find' || (node?.dataset.scope === 'page' && Number(matches) > 0);
        const composerReady = kind === 'comment' ? node?.querySelector('form[data-identity=guest] #guest-email')?.checkVisibility() :
          kind === 'comment-quotes' ? node?.querySelector('#comment-quote-menu:popover-open button')?.checkVisibility() :
          kind === 'comment-guest-faces' ? node?.querySelector('form[data-identity=guest] #comment-faces:popover-open [data-face]')?.checkVisibility() :
          kind === 'comment-faces' ? node?.querySelector('form[data-identity=site] #comment-faces:popover-open [data-face]')?.checkVisibility() :
          kind === 'comment-site' ? node?.querySelector('[data-site-name]')?.checkVisibility() :
          kind === 'comment-reader' ? node?.querySelector('#verified-email:enabled')?.checkVisibility() : true;
        const stepUp = kind === 'comment-step-up';
        const host = stepUp && node?.querySelector('[data-guest-verification]:not([hidden]) [data-checkbox-host]');
        const checkbox = host && host.shadowRoot?.querySelector('[role=checkbox]');
        if (node?.checkVisibility() && phase === 'open' && ready && composerReady &&
            (!stepUp || (checkbox?.checkVisibility() && checkbox.getAttribute('aria-checked') === 'false' &&
              node.querySelector('textarea')?.value === '河岸观测记录'))) {
          return {kind,phase,visible:true,modal:!!document.querySelector('dialog:modal'),matches,
            ...(stepUp ? {checkbox:'unchecked', fixture:'step-up-required'} : {})};
        }
        await new Promise(resolve=>setTimeout(resolve,50));
      }
      throw new Error(`Lighthouse 未能打开 ${kind}，不得使用普通正文评分替代展开状态`);
    }, {args:[process.env.SLORAY_LIGHTHOUSE_UI_STATE],useIsolation:false});
    if (state.modal !== (state.kind.startsWith('comment') || state.kind.endsWith('lightbox'))) throw new Error('UI 模态状态与预期不符');
    await fs.writeFile(process.env.SLORAY_LIGHTHOUSE_UI_STATE_OUTPUT, JSON.stringify(state,null,2)+'\n');
    return super.getArtifact(context);
  }
}
const {default: desktop} = await import(pathToFileURL(path.resolve(path.dirname(process.argv[1]), '../core/config/desktop-config.js')).href);
export default {extends:'lighthouse:default', settings:process.env.SLORAY_LIGHTHOUSE_PROFILE === 'desktop' ? desktop.settings : {}, artifacts:[{id:'Accessibility',gatherer:UiAccessibility}]};
