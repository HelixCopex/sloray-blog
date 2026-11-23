const calendar = new Intl.DateTimeFormat('zh-CN', {
  timeZone: 'Asia/Shanghai', year: 'numeric', month: '2-digit', day: '2-digit',
});

/** @param {string | null | undefined} value */
export function postDate(value) {
  if (!value) return null;
  const instant = new Date(value);
  if (Number.isNaN(instant.getTime())) return null;
  const { year, month, day } = Object.fromEntries(
    calendar.formatToParts(instant).map(({ type, value }) => [type, value]),
  );
  const monthDay = `${month}/${day}`;
  return { year, monthDay, full: `${year}/${monthDay}` };
}

/**
 * @template {{ published_at?: string | null }} T
 * @param {T[]} posts
 * @param {string | null} [previousYear] Year of the preceding page's last article.
 */
export function timelineEntries(posts, previousYear = null) {
  let year = previousYear && /^\d{4}$/.test(previousYear) ? previousYear : null;
  return posts.map(post => {
    const date = postDate(post.published_at);
    const startsYear = !!(date && year && date.year !== year);
    if (date) year = date.year;
    return { post, date, startsYear };
  });
}
