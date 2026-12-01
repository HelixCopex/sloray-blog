/** Online code fonts enhance the loaded page without blocking its first render. */
function loadCodeFont() {
  if (!document.querySelector('pre, code, textarea, .toc-number, .post-timeline time, .article-license') || document.querySelector('[data-code-font]')) return;
  const link = document.createElement('link');
  link.rel = 'stylesheet';
  link.href = 'https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@400;500;700&display=optional';
  link.dataset.codeFont = 'true';
  document.head.append(link);
}
document.addEventListener('astro:page-load', loadCodeFont);
if (document.readyState === 'complete') loadCodeFont();
