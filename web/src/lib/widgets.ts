import { notify } from './toast';

function retainOpenTopics(current: HTMLElement, replacement: Element) {
  const states = new Map([...current.querySelectorAll<HTMLDetailsElement>('details[data-topic]')].map(topic =>
    [topic.dataset.topic, topic.dataset.expanded === undefined ? topic.open : topic.dataset.expanded === 'true']));
  for (const topic of replacement.querySelectorAll<HTMLDetailsElement>('details[data-topic]')) {
    topic.open = states.get(topic.dataset.topic) ?? topic.open;
  }
}

function fillGuestbookPlaceholder(content: HTMLElement, replacement: Element) {
  const placeholder = content.querySelector('[data-widget-placeholder][data-kind="messages"]');
  if (!placeholder || replacement.getAttribute('data-kind') !== 'messages') return false;
  const oldForm = placeholder.querySelector('.guestbook > details.guestbook-compose');
  const newForm = replacement.querySelector('.guestbook > details.guestbook-compose');
  if (!oldForm || !newForm) return false;
  // The composer is usable while the list loads. Keep its node connected so
  // focus, entered text, and verification state survive the initial response.
  for (const node of [...oldForm.parentElement!.childNodes]) {
    if (node !== oldForm) node.remove();
  }
  const incoming = [...newForm.parentElement!.childNodes];
  const divider = incoming.indexOf(newForm);
  oldForm.before(...incoming.slice(0, divider));
  oldForm.after(...incoming.slice(divider + 1));
  placeholder.removeAttribute('data-widget-placeholder');
  placeholder.setAttribute('data-widget-loaded', 'true');
  return true;
}

class WidgetCard extends HTMLElement {
  private controller?: AbortController;

  connectedCallback() {
    const button = this.querySelector<HTMLButtonElement>('[data-widget-refresh]')!;
    const content = this.querySelector<HTMLElement>('[data-widget-content]')!;
    this.controller?.abort();
    this.controller = new AbortController();
    const { signal } = this.controller;
    button.disabled = false;
    button.removeAttribute('aria-disabled');
    this.removeAttribute('aria-busy');

    const refresh = async (silent = false) => {
      if (this.hasAttribute('aria-busy')) return;
      this.setAttribute('aria-busy', 'true');
      button.setAttribute('aria-disabled', 'true');
      try {
        const response = await fetch(this.dataset.source!, { credentials: 'same-origin', signal });
        if (!response.ok) throw new Error('小组件配置可能已改变，请刷新页面后重试。');
        const fragment = document.createElement('template');
        fragment.innerHTML = await response.text();
        if (signal.aborted) return;
        const body = fragment.content.querySelector('[data-widget-loaded]');
        const heading = fragment.content.querySelector('.widget-heading');
        if (!heading || !body || body.hasAttribute('data-widget-error')) throw new Error('暂时无法读取，点击刷新重试。');
        const previous = this.querySelector('.widget-heading')!;
        if (!previous.isEqualNode(heading)) {
          previous.replaceWith(heading);
          button.setAttribute('aria-label', `刷新${heading.textContent.trim()}`);
        }
        if (body.getAttribute('data-kind') === 'tags') retainOpenTopics(content, body);
        if (!fillGuestbookPlaceholder(content, body)) content.replaceChildren(body);
        if (!silent) notify('已更新', 'success');
      } catch (error) {
        if (!signal.aborted && !silent) notify(error instanceof Error ? error.message : '刷新失败，点击重试。', 'error');
      } finally {
        if (!signal.aborted) {
          button.removeAttribute('aria-disabled');
          this.removeAttribute('aria-busy');
        }
      }
    };

    button.addEventListener('click', () => void refresh(false), { signal });
    this.addEventListener('sloray:widget-refresh', event => {
      const detail = (event as CustomEvent<{ silent?: boolean }>).detail;
      void refresh(Boolean(detail?.silent));
    }, { signal });
    if (this.hasAttribute('data-widget-deferred') && content.querySelector('[data-widget-placeholder]')) {
      void refresh(true);
    }
  }

  disconnectedCallback() { this.controller?.abort(); }
}
if (!customElements.get('widget-card')) customElements.define('widget-card', WidgetCard);
