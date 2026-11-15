import { serverGet, type Session } from './api';

/** The page and its navigation share the authentication result for this SSR request. */
export function serverSession({ request, locals }: { request: Request; locals: App.Locals }) {
  return locals.sessionPromise ??= serverGet<Session>('/auth/session', {
    headers: { cookie: request.headers.get('cookie') ?? '' },
  });
}
