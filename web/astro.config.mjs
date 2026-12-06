// @ts-check
import { defineConfig } from 'astro/config';
import { nativeShell } from './integrations/native-shell.mjs';
import { serverArtifacts } from './integrations/server-artifacts.mjs';

export default defineConfig({
  output: 'static',
  integrations: [nativeShell(), serverArtifacts()],
  vite: { worker: { format: 'es' } },
  // Runtime canonical URLs are substituted by Axum.
  site: process.env.SLORAY_PUBLIC_SITE_URL || 'http://localhost:4321',
  session: false,
});
