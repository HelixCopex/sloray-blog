import { defaultCountdownItems } from './countdown.mjs';
import { homeRows, widgetLabels, defaultTheme } from './theme.mjs';
import type { components } from './schema';

type CountdownItem = components['schemas']['CountdownItem'];
type Widget = components['schemas']['HomeWidget'];
type Row = components['schemas']['HomeRow'] & { widgets: Widget[] };

const MAX_COUNTDOWN_ITEMS = 8;

/** Controlled rows and widgets; never accepts executable templates. */
export function homeComposer(form: HTMLFormElement) {
  const input = form.elements.namedItem('home_rows') as HTMLTextAreaElement;
  const blocks = form.elements.namedItem('home_blocks') as HTMLInputElement;
  const host = form.querySelector<HTMLElement>('[data-home-composer]')!;
  let rows: Row[] = [];

  const field = (
    value: string,
    label: string,
    name: string,
    row: number,
    widget?: number,
    options?: { placeholder?: string; type?: string; item?: number; maxLength?: number; required?: boolean },
  ) => {
    const wrapper = document.createElement('label');
    wrapper.textContent = label;
    const control = document.createElement(name === 'text' ? 'textarea' : 'input');
    if (control instanceof HTMLInputElement && options?.type) control.type = options.type;
    control.value = value;
    control.dataset.row = String(row);
    control.dataset.field = name;
    if (options?.maxLength !== undefined) control.maxLength = options.maxLength;
    else if (!(control instanceof HTMLInputElement && control.type === 'date')) {
      control.maxLength = name === 'text' ? 1000 : 100;
    }
    if (options?.placeholder) control.placeholder = options.placeholder;
    if (options?.required) control.required = true;
    if (widget !== undefined) control.dataset.widget = String(widget);
    if (options?.item !== undefined) control.dataset.item = String(options.item);
    wrapper.append(control);
    return wrapper;
  };

  const button = (title: string, action: string, row: number, widget?: number, item?: number) => {
    const el = document.createElement('button');
    el.type = 'button';
    el.textContent = title;
    el.className = action.includes('remove') ? 'text danger' : 'text';
    el.dataset.action = action;
    el.dataset.row = String(row);
    if (widget !== undefined) el.dataset.widget = String(widget);
    if (item !== undefined) el.dataset.item = String(item);
    return el;
  };

  const serialize = () => rows.map(row => ({
    ...row,
    widgets: row.widgets.map(widget => {
      const cleaned: Widget = { kind: widget.kind, title: widget.title ?? '', text: widget.text ?? '' };
      if (widget.kind === 'countdown' && widget.items?.length) {
        cleaned.items = widget.items.map(item => ({ title: item.title, date: item.date }));
      }
      return cleaned;
    }),
  }));

  const write = () => {
    input.value = JSON.stringify(serialize());
    input.dispatchEvent(new Event('input', { bubbles: true }));
  };

  const renderCountdownEditor = (widget: Widget, rowIndex: number, widgetIndex: number) => {
    const box = document.createElement('div');
    box.className = 'composer-countdown';
    const hint = document.createElement('p');
    hint.className = 'hint';
    hint.textContent = '留空时默认显示下一公历新年倒计时；最多添加 8 个日程。';
    box.append(hint);

    const items = widget.items ?? [];
    items.forEach((item, itemIndex) => {
      const card = document.createElement('fieldset');
      card.className = 'composer-countdown-item';
      const legend = document.createElement('legend');
      legend.textContent = `日程 ${itemIndex + 1}`;
      card.append(
        legend,
        field(item.title, '事件名称', 'item-title', rowIndex, widgetIndex, {
          item: itemIndex, maxLength: 60, required: true, placeholder: '例如：新年、发布日',
        }),
        field(item.date, '目标日期', 'item-date', rowIndex, widgetIndex, {
          item: itemIndex, type: 'date', required: true,
        }),
      );
      const actions = document.createElement('div');
      actions.className = 'actions';
      const moveUp = button('上移日程', 'countdown-up', rowIndex, widgetIndex, itemIndex);
      moveUp.disabled = itemIndex === 0;
      const moveDown = button('下移日程', 'countdown-down', rowIndex, widgetIndex, itemIndex);
      moveDown.disabled = itemIndex === items.length - 1;
      actions.append(moveUp, moveDown, button('移除日程', 'countdown-remove', rowIndex, widgetIndex, itemIndex));
      card.append(actions);
      box.append(card);
    });

    const add = button('添加日程', 'countdown-add', rowIndex, widgetIndex);
    add.className = 'tonal';
    add.disabled = items.length >= MAX_COUNTDOWN_ITEMS;
    box.append(add);
    return box;
  };

  const render = () => {
    host.replaceChildren();
    rows.forEach((row, i) => {
      const card = document.createElement('fieldset');
      card.className = 'composer-row';
      const legend = document.createElement('legend');
      legend.textContent = `${i + 1}. ${{ hero: '引言', posts: '文章列表', widgets: '小组件域' }[row.kind] ?? '区块'}`;
      card.append(legend);
      const actions = document.createElement('div');
      actions.className = 'actions';
      const up = button('上移', 'up', i); up.disabled = i === 0;
      const down = button('下移', 'down', i); down.disabled = i === rows.length - 1;
      actions.append(up, down);
      if (row.kind !== 'posts') actions.append(button('移除区块', 'remove', i));
      card.append(actions, field(row.title ?? '', '区块标题（可选）', 'title', i));

      row.widgets.forEach((widget, wi) => {
        const area = document.createElement('div');
        area.className = 'composer-widget';
        const label = document.createElement('label');
        label.textContent = '小组件类型';
        const select = document.createElement('select');
        select.dataset.row = String(i);
        select.dataset.widget = String(wi);
        select.dataset.field = 'kind';
        Object.entries(widgetLabels).forEach(([value, text]) => {
          const option = document.createElement('option');
          option.value = value;
          option.textContent = text;
          select.append(option);
        });
        select.value = Object.hasOwn(widgetLabels, widget.kind) ? widget.kind : 'note';
        label.append(select);
        area.append(label, field(widget.title ?? '', '小组件标题', 'title', i, wi));
        if (widget.kind === 'note') {
          area.append(field(widget.text ?? '', '文字内容', 'text', i, wi));
        } else if (widget.kind === 'messages') {
          area.append(field(widget.text ?? '', '引导文字（可选）', 'text', i, wi, {
            placeholder: '例如：欢迎留下你的足迹与想法。',
          }));
        } else if (widget.kind === 'countdown') {
          area.append(renderCountdownEditor(widget, i, wi));
        }
        const widgetActions = document.createElement('div');
        widgetActions.className = 'actions';
        const move = button('向前', 'widget-up', i, wi);
        move.disabled = wi === 0;
        widgetActions.append(move, button('移除组件', 'widget-remove', i, wi));
        area.append(widgetActions);
        card.append(area);
      });
      if (row.kind === 'widgets' && row.widgets.length < 4) card.append(button('添加小组件', 'widget-add', i));
      host.append(card);
    });
  };

  host.addEventListener('input', event => {
    const target = event.target as HTMLInputElement;
    const row = rows[Number(target.dataset.row)];
    if (!row || !target.dataset.field) return;
    if (target.dataset.widget === undefined) {
      row.title = target.value;
    } else {
      const widget = row.widgets[Number(target.dataset.widget)];
      if (!widget) return;
      const key = target.dataset.field;
      if (key === 'item-title' || key === 'item-date') {
        const item = widget.items?.[Number(target.dataset.item)];
        if (item) {
          if (key === 'item-title') item.title = target.value;
          else item.date = target.value;
        }
      } else if (key === 'kind' || key === 'title' || key === 'text') {
        widget[key] = target.value;
        if (key === 'kind') {
          if (widget.kind !== 'countdown') delete widget.items;
          if (!['note', 'messages'].includes(widget.kind)) widget.text = '';
          render();
        }
      }
    }
    write();
  });

  host.addEventListener('click', event => {
    const target = (event.target as Element).closest<HTMLButtonElement>('[data-action]');
    if (!target) return;
    const i = Number(target.dataset.row);
    const wi = Number(target.dataset.widget);
    const ii = Number(target.dataset.item);
    const row = rows[i];
    if (!row) return;
    const widget = row.widgets[wi];
    switch (target.dataset.action) {
      case 'up': if (i > 0) [rows[i - 1], rows[i]] = [row, rows[i - 1]]; break;
      case 'down': if (i < rows.length - 1) [rows[i], rows[i + 1]] = [rows[i + 1], row]; break;
      case 'remove': if (row.kind !== 'posts') rows.splice(i, 1); break;
      case 'widget-add': row.widgets.push({ kind: 'note', title: '', text: '' }); break;
      case 'widget-remove': row.widgets.splice(wi, 1); if (!row.widgets.length) rows.splice(i, 1); break;
      case 'widget-up': if (wi > 0) [row.widgets[wi - 1], row.widgets[wi]] = [row.widgets[wi], row.widgets[wi - 1]]; break;
      case 'countdown-add': {
        if (!widget) break;
        const list: CountdownItem[] = widget.items ?? (widget.items = []);
        if (list.length < MAX_COUNTDOWN_ITEMS) {
          const fallback = defaultCountdownItems()[0];
          list.push({ title: '', date: fallback.date });
        }
        break;
      }
      case 'countdown-remove': widget?.items?.splice(ii, 1); break;
      case 'countdown-up':
        if (widget?.items && ii > 0) [widget.items[ii - 1], widget.items[ii]] = [widget.items[ii], widget.items[ii - 1]];
        break;
      case 'countdown-down':
        if (widget?.items && ii < widget.items.length - 1) [widget.items[ii], widget.items[ii + 1]] = [widget.items[ii + 1], widget.items[ii]];
        break;
    }
    write();
    render();
    if (target.dataset.action === 'countdown-add') {
      const added = host.querySelector<HTMLInputElement>(
        `[data-row="${i}"][data-widget="${wi}"][data-field="item-title"][data-item="${(widget?.items?.length ?? 1) - 1}"]`,
      );
      added?.focus();
    }
  });

  form.querySelectorAll<HTMLButtonElement>('[data-add-row]').forEach(control => control.addEventListener('click', () => {
    if (rows.length >= 12) return;
    const kind = control.dataset.addRow!;
    if (kind === 'hero' && rows.some(row => row.kind === 'hero')) return;
    rows.push({ kind, title: '', widgets: kind === 'widgets' ? [{ kind: 'note', title: '', text: '' }] : [] });
    write();
    render();
  }));

  const load = () => {
    const stored = JSON.parse(input.value || '[]') as Row[];
    rows = stored.length
      ? homeRows({ ...defaultTheme, layout: { ...defaultTheme.layout, home_rows: stored } })
      : homeRows({ ...defaultTheme, layout: { ...defaultTheme.layout, home_blocks: blocks.value.split(',').map(v => v.trim()).filter(Boolean) } });
    render();
  };
  blocks.addEventListener('input', () => { input.value = '[]'; load(); });
  return load;
}
