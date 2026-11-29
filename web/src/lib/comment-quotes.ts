interface CommentReference {
  id: string;
  thread: string;
  author: string;
  excerpt: string;
}

export function commentQuotes(form: HTMLFormElement, section: HTMLElement | null, signal: AbortSignal) {
  const entries = new Map<string, CommentReference>();
  const selected = new Map<string, CommentReference>();
  const chips = form.querySelector<HTMLElement>('[data-selected-quotes]')!;
  const menu = form.querySelector<HTMLElement>('#comment-quote-menu')!;
  const trigger = form.querySelector<HTMLButtonElement>('#comment-quote-trigger')!;
  const optionTemplate = form.querySelector<HTMLTemplateElement>('[data-quote-option]')!;
  const chipTemplate = form.querySelector<HTMLTemplateElement>('[data-quote-chip]')!;
  let thread = '';

  // Read the rendered comment so previews match both Markdown and older plain-text comments.
  for (const row of section?.querySelectorAll<HTMLElement>('li[data-comment-id]') ?? []) {
    const id = row.dataset.commentId!;
    const author = row.querySelector('.comment-byline strong')!.textContent!;
    const content = row.querySelector<HTMLElement>('.comment-markdown, .comment-body')!;
    const chars = Array.from(content.innerText.trim().replace(/\s+/g, ' '));
    const excerpt = chars.slice(0, 80).join('') + (chars.length > 80 ? '…' : '');
    entries.set(id, { id, thread: row.dataset.threadId!, author, excerpt });
    const option = optionTemplate.content.firstElementChild!.cloneNode(true) as HTMLButtonElement;
    option.dataset.quoteId = id;
    option.querySelector('strong')!.textContent = author;
    option.querySelector('.quote-preview > span')!.textContent = excerpt;
    menu.append(option);
  }
  trigger.hidden = !entries.size;

  function render() {
    chips.replaceChildren();
    chips.hidden = !selected.size;
    for (const entry of selected.values()) {
      const chip = chipTemplate.content.firstElementChild!.cloneNode(true) as HTMLButtonElement;
      const label = entry.author + ' · ' + entry.excerpt;
      chip.dataset.removeQuote = entry.id;
      chip.querySelector('span')!.textContent = label;
      chip.ariaLabel = '移除引用：' + label;
      chip.title = chip.ariaLabel;
      chips.append(chip);
    }
    for (const option of menu.querySelectorAll<HTMLButtonElement>('button')) {
      option.ariaChecked = String(selected.has(option.dataset.quoteId!));
    }
  }
  function add(id: string) {
    const entry = entries.get(id);
    if (!entry) return;
    if (!thread) thread = entry.thread;
    selected.set(id, entry);
    render();
  }
  function remove(id: string) {
    selected.delete(id);
    if (!selected.size) thread = '';
    render();
  }
  menu.addEventListener('click', event => {
    const id = (event.target as Element).closest<HTMLButtonElement>('button')?.dataset.quoteId;
    if (!id) return;
    if (selected.has(id)) remove(id);
    else add(id);
    menu.hidePopover();
    trigger.focus();
  }, { signal });
  chips.addEventListener('click', event => {
    const chip = (event.target as Element).closest<HTMLButtonElement>('[data-remove-quote]');
    if (!chip) return;
    const index = Array.from(chips.children).indexOf(chip);
    remove(chip.dataset.removeQuote!);
    (chips.querySelectorAll('button')[Math.min(index, selected.size - 1)] ?? trigger).focus();
  }, { signal });
  return {
    add,
    ids: () => [...selected.keys()],
    thread: () => thread,
    restore(anchor: string, ids: string[]) {
      selected.clear();
      for (const id of ids) {
        const entry = entries.get(id);
        if (entry) selected.set(id, entry);
      }
      thread = selected.size ? anchor || selected.values().next().value!.thread : '';
      render();
    },
  };
}
