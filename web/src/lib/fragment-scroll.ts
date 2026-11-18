import { navigate } from 'astro:transitions/client';
import { scrollFragment } from './scroll-motion.js';

export function navigateFragment(href: string, link: HTMLAnchorElement) {
  return navigate(href, {
    sourceElement: link.isConnected ? link : undefined,
    history: link.dataset.astroHistory === 'replace' ? 'replace' : 'auto',
  });
}

document.addEventListener('click', event => {
  if (event.defaultPrevented || event.button !== 0 || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
  const link = (event.target as Element).closest<HTMLAnchorElement>('a[href]');
  if (!link || link.closest('reading-toc') || link.target && link.target !== '_self'
    || link.hasAttribute('download') || link.hasAttribute('data-astro-reload')) return;
  const url = new URL(link.href);
  if (!url.hash || url.origin !== location.origin || url.pathname !== location.pathname || url.search !== location.search) return;
  let id: string;
  try { id = decodeURIComponent(url.hash.slice(1)); } catch { return; }
  const target = document.getElementById(id);
  if (!target) return;
  event.preventDefault();
  void scrollFragment(target, () => navigateFragment(url.href, link));
}, { capture: true });
