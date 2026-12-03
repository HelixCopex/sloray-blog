/** Pure Asia/Shanghai calendar countdown helpers shared by SSR, preview and tests. */
const shanghaiCalendar = new Intl.DateTimeFormat('en-US', {
  timeZone: 'Asia/Shanghai', year: 'numeric', month: '2-digit', day: '2-digit',
});
const weekdays = ['周日', '周一', '周二', '周三', '周四', '周五', '周六'];
const MS_PER_DAY = 86_400_000;

/** @param {Date} [now] */
export function shanghaiToday(now = new Date()) {
  const parts = Object.fromEntries(
    shanghaiCalendar.formatToParts(now).map(({ type, value }) => [type, value]),
  );
  const year = Number(parts.year);
  const month = Number(parts.month);
  const day = Number(parts.day);
  const dayNumber = Math.floor(Date.UTC(year, month - 1, day) / MS_PER_DAY);
  return { year, month, day, iso: `${parts.year}-${parts.month}-${parts.day}`, dayNumber };
}

/** @param {string | null | undefined} value */
export function parseCountdownDate(value) {
  if (typeof value !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(value)) return null;
  const year = Number(value.slice(0, 4));
  const month = Number(value.slice(5, 7));
  const day = Number(value.slice(8, 10));
  const instant = new Date(Date.UTC(year, month - 1, day));
  if (
    instant.getUTCFullYear() !== year
    || instant.getUTCMonth() !== month - 1
    || instant.getUTCDate() !== day
  ) return null;
  return {
    year,
    month,
    day,
    iso: value,
    formatted: value.replaceAll('-', '/'),
    weekday: weekdays[instant.getUTCDay()],
    dayNumber: Math.floor(instant.getTime() / MS_PER_DAY),
  };
}

/** @param {Date} [now] */
export function defaultCountdownItems(now = new Date()) {
  const today = shanghaiToday(now);
  const targetYear = today.month === 1 && today.day === 1 ? today.year : today.year + 1;
  return [{ title: `${targetYear} 年新年`, date: `${targetYear}-01-01` }];
}

/**
 * @param {{ title?: string; date?: string }[] | null | undefined} items
 * @param {Date} [now]
 */
export function countdownEntries(items, now = new Date()) {
  const today = shanghaiToday(now);
  const configured = (items ?? []).flatMap(item => {
    const title = String(item?.title ?? '').trim();
    const parsed = parseCountdownDate(item?.date);
    return title && parsed ? [{ title, parsed }] : [];
  });
  const source = configured.length
    ? configured
    : defaultCountdownItems(now).flatMap(item => {
      const parsed = parseCountdownDate(item.date);
      return parsed ? [{ title: item.title, parsed }] : [];
    });
  return source.map(({ title, parsed }) => {
    const diff = parsed.dayNumber - today.dayNumber;
    const status = diff > 0 ? 'upcoming' : diff === 0 ? 'today' : 'past';
    const days = Math.abs(diff);
    const label = status === 'upcoming' ? '还有' : status === 'today' ? '就是今天' : '已过';
    const accessible = status === 'today'
      ? `${title}，${parsed.formatted} ${parsed.weekday}，就是今天`
      : `${title}，${parsed.formatted} ${parsed.weekday}，${label} ${days} 天`;
    return {
      title,
      date: parsed.iso,
      formatted: parsed.formatted,
      weekday: parsed.weekday,
      status,
      days,
      label,
      accessible,
    };
  });
}
