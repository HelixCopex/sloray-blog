/** Continue the rest of this photo if one rendition fails. The caller can renew
 * the permit and transfer only the parts the server still reports as missing. */
export async function transferRenditions<T>(
  parts: readonly T[],
  signal: AbortSignal,
  transfer: (part: T) => Promise<void>,
) {
  let cursor = 0;
  const failures: { index: number; error: unknown }[] = [];
  async function lane() {
    while (cursor < parts.length && !signal.aborted) {
      const index = cursor++;
      try { await transfer(parts[index]); }
      catch (error) { failures.push({ index, error }); }
    }
  }
  await Promise.all([lane(), lane()]);
  signal.throwIfAborted();
  failures.sort((a, b) => a.index - b.index);
  return failures;
}
