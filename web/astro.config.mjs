// @ts-check
import { defineConfig } from 'astro/config';
import { nativeShell } from './integrations/native-shell.mjs';
import { serverArtifacts } from './integrations/server-artifacts.mjs';

export default defineConfig({
  output: 'static',
  // Every stylesheet a page needs is inlined into the document.
  //
  // Four separate `<link rel=stylesheet>` tags meant four render-blocking round
  // trips: on a slow link Lighthouse measured ~1.8 s of blocking before first
  // paint. Inlining removes all of them. It is nearly free to repeat visitors
  // because the HTML itself revalidates with a strong ETag (ADR-0075), so a
  // repeat visit costs one 304 and the browser reuses the stored document —
  // inline styles included — without transferring the CSS again.
  build: { inlineStylesheets: 'always' },
  integrations: [nativeShell(), serverArtifacts()],
  vite: { worker: { format: 'es' } },
  // Runtime canonical URLs are substituted by Axum.
  site: process.env.SLORAY_PUBLIC_SITE_URL || 'http://localhost:4321',
  session: false,
});
