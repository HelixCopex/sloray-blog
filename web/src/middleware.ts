import { defineMiddleware } from 'astro:middleware';
import { defaultTheme } from './lib/theme.mjs';

// Build-time theme defaults seed the escaped Axum substitution markers.
export const onRequest = defineMiddleware((context, next) => {
  context.locals.theme = defaultTheme;
  return next();
});
