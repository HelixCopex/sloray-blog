/** Plain-text, A-island-style kaomoji. This module loads on first use. */
const categories: Record<string, [string, string][]> = {
  开心: [
    ['高兴', '(ﾟ∀ﾟ)'], ['微笑', '( ´∀`)'], ['开心', '(*ﾟ∇ﾟ)'], ['期待', '(〃∀〃)'],
    ['大笑', '(*´∀`)'], ['得意', '(ゝ∀･)'], ['欢呼', '(＾o＾)ﾉ'], ['嗨呀', 'ᕕ( ᐛ )ᕗ'],
  ],
  围观: [
    ['围观', '|∀ﾟ)'], ['举手', '(・ω・)ノ'], ['探头', '|дﾟ )'], ['路过', '|ー` )'],
    ['偷看', '|д` )'], ['暗中观察', '┃電柱┃д⊂)'], ['吃瓜', '( ﾟωﾟ)'], ['招手', '(=ﾟωﾟ)='],
  ],
  惊讶: [
    ['震惊', 'Σ(ﾟдﾟ)'], ['呆滞', '( ﾟдﾟ)'], ['岛民', '(ﾟ∀。)'], ['吃惊', '(ﾟДﾟ)'],
    ['惊呆', '(|||ﾟДﾟ)'], ['吓一跳', 'Σ(っ °Д °;)っ'], ['愕然', '(´ﾟДﾟ`)'], ['大惊', 'Σ(ﾟДﾟ；)'],
  ],
  疑惑: [
    ['疑惑', '(ﾟДﾟ≡ﾟДﾟ)'], ['歪头', '(・ω・?)'], ['不解', '(´･ω･`)?'], ['思考', '( ˘•ω•˘ )'],
    ['迟疑', '( ･᷄ὢ･᷅ )'], ['问号', '(・・？)'], ['发愣', '(・_・)'], ['眯眼', '(눈_눈)'],
  ],
  无奈: [
    ['无奈', '( ´_ゝ`)'], ['摊手', '┐(´д`)┌'], ['叹气', '( ´Д`)'], ['喝茶', '( ´_ゝ`)旦'],
    ['撇嘴', '(　ﾟ 3ﾟ)'], ['无语', '( ￣ー￣)'], ['扶额', '(－‸ლ)'], ['躺平', '_(:3」∠)_'],
  ],
  难过: [
    ['哭泣', '(つд⊂)'], ['委屈', '(´；ω；`)'], ['落泪', '( ; _ ; )'], ['伤心', '( TДT)'],
    ['消沉', '(´・ω・`)'], ['大哭', '｡ﾟ(ﾟ´Д`ﾟ)ﾟ｡'], ['求抱抱', '(っ´ω`)っ'], ['流泪', '(╥﹏╥)'],
  ],
};

export function bindFaces(form: HTMLFormElement, panel: HTMLElement, signal: AbortSignal) {
  const search = panel.querySelector<HTMLInputElement>('[data-face-search]')!;
  const category = panel.querySelector<HTMLSelectElement>('[data-face-category]')!;
  const options = panel.querySelector<HTMLElement>('[data-face-options]')!;
  const status = panel.querySelector<HTMLElement>('[data-face-status]')!;
  const body = form.querySelector<HTMLTextAreaElement>('textarea')!;
  for (const group of Object.keys(categories)) category.add(new Option(group, group));
  search.disabled = false;
  category.disabled = false;

  function render() {
    const query = search.value.trim();
    const result = document.createDocumentFragment();
    for (const [group, faces] of Object.entries(categories)) {
      if (category.value && group !== category.value) continue;
      for (const [label, face] of faces) {
        if (query && ![group, label, face].some(value => value.includes(query))) continue;
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'text';
        button.dataset.face = face;
        button.tabIndex = result.childElementCount ? -1 : 0;
        button.setAttribute('aria-label', label + ' ' + face);
        const glyph = document.createElement('span');
        glyph.textContent = face;
        const name = document.createElement('small');
        name.textContent = label;
        button.append(glyph, name);
        result.append(button);
      }
    }
    status.textContent = result.childElementCount ? '' : '没有找到匹配的颜文字。';
    options.replaceChildren(result);
    options.scrollTop = 0;
  }

  search.addEventListener('input', render, { signal });
  category.addEventListener('change', render, { signal });
  options.addEventListener('focusin', event => {
    const target = (event.target as Element).closest<HTMLButtonElement>('button[data-face]');
    if (target) {
      const previous = options.querySelector<HTMLButtonElement>('button[tabindex="0"]');
      if (previous) previous.tabIndex = -1;
      target.tabIndex = 0;
    }
  }, { signal });
  panel.addEventListener('keydown', event => {
    if (event.isComposing) return;
    const buttons = [...options.querySelectorAll('button')];
    if (event.target === search) {
      if (event.key === 'ArrowDown' || event.key === 'Enter') {
        event.preventDefault();
        buttons[0]?.focus();
      }
      return;
    }
    const index = buttons.indexOf(event.target as HTMLButtonElement);
    if (index < 0 || !['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const columns = getComputedStyle(options).gridTemplateColumns.split(' ').length;
    const next = { ArrowLeft: index - 1, ArrowRight: index + 1, ArrowUp: index - columns,
      ArrowDown: index + columns, Home: 0, End: buttons.length - 1 }[event.key]!;
    buttons[Math.max(0, Math.min(buttons.length - 1, next))].focus();
  }, { signal });
  options.addEventListener('click', event => {
    const face = (event.target as Element).closest<HTMLButtonElement>('button[data-face]')?.dataset.face;
    if (!face) return;
    const { selectionStart: start, selectionEnd: end } = body;
    // DOM selections use UTF-16 offsets. The API counts Unicode code points.
    const limit = Number(body.dataset.maxChars);
    const retained = body.value.slice(0, start) + body.value.slice(end);
    const remaining = limit - Array.from(retained).length;
    if (Array.from(face).length > remaining) {
      status.textContent = '评论上限为 ' + limit + ' 字，当前还可插入 ' + Math.max(0, remaining) + ' 个字符。';
      return;
    }
    body.setRangeText(face, start, end, 'end');
    body.dispatchEvent(new Event('input', { bubbles: true }));
    status.textContent = '';
    panel.hidePopover();
    body.focus();
  }, { signal });
  render();
}
