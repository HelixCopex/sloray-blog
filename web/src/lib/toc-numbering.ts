/** H1 is unnumbered; missing H2–H5 ancestors keep their zero placeholder. */
export function chapterNumbers(headings: readonly { depth: number }[]) {
  const counters = [0, 0, 0, 0, 0];
  return headings.map(({ depth }) => {
    if (depth < 2) return '';
    const level = Math.min(depth, 6) - 2;
    counters[level]++;
    counters.fill(0, level + 1);
    return counters.slice(0, level + 1).join('.');
  });
}
