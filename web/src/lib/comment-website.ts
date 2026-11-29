/** Check the visitor's link both at entry and before making an avatar interactive. */
export function commentWebsite(value?: string | null): string | undefined {
  const raw = value?.trim();
  if (!raw || /[\s\\\p{Cc}]/u.test(raw)) return;
  const authority = /^https?:\/\/([^/?#]+)/i.exec(raw)?.[1];
  if (!authority || authority.includes('@')) return;
  if (new TextEncoder().encode(raw).length > 2048) return;
  try {
    const url = new URL(raw);
    if (url.hostname && !url.username && !url.password && url.href.length <= 2048) return url.href;
  } catch { /* An invalid or incomplete address has no link target. */ }
}
