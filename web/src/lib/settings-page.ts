import type { APIContext } from 'astro';
import { ApiRequestError, serverGet, serverWrite } from './api';
import { serverSession } from './server-session';
import { runtimeDraft, settingsConflictMessage, settingsInput, settingsPath, savedMessage, type SettingsSection, type SettingsState } from './settings-model';

export interface SettingsPageModel {
  settings?: SettingsState;
  csrf: string;
  status: number;
  error?: string;
  notice?: string;
  clearCdn: boolean;
  clearGithub: boolean;
}

export async function settingsPage(context: Pick<APIContext, 'request' | 'url' | 'locals' | 'redirect'>, legacySite = false): Promise<SettingsPageModel | Response> {
  const { request, url, locals } = context;
  const model: SettingsPageModel = { csrf: '', status: 200, notice: savedMessage(url.searchParams.get('saved')), clearCdn: false, clearGithub: false };
  if (!['GET', 'HEAD', 'POST'].includes(request.method)) return new Response('Method not allowed', { status: 405, headers: { Allow: 'GET, HEAD, POST' } });
  if (legacySite && request.method !== 'POST') return context.redirect('/admin/settings', 303);
  const cookie = request.headers.get('cookie') ?? '';
  try {
    const session = await serverSession(context);
    if (!session.user) return context.redirect('/login');
    if (session.user.role !== 'admin') return new Response('权限不足', { status: 403 });
    model.csrf = session.csrf_token;
    model.settings = await serverGet<SettingsState>('/admin/settings', { headers: { cookie } });
    if (request.method !== 'POST') return model;
    const data = await request.formData();
    const section = legacySite ? 'site' : String(data.get('_section') ?? 'runtime');
    if (!['site', 'runtime'].includes(section)) throw new ApiRequestError(400, 'bad_request', '未知的设置表单。');
    const input = settingsInput(data, section as SettingsSection);
    if (section === 'site') model.settings.identity = input as SettingsState['identity'];
    else {
      model.settings.runtime = runtimeDraft(model.settings.runtime, data);
      model.clearCdn = data.get('clear_cdn') === 'true';
      model.clearGithub = data.get('clear_github_oauth') === 'true';
    }
    // Forward the submitted proof. Substituting the freshly fetched token would bypass CSRF.
    await serverWrite(locals.apiBase!, settingsPath(section as SettingsSection), 'PUT', input, { cookie, 'x-csrf-token': String(data.get('csrf_token') ?? '') });
    return context.redirect(`/admin/settings?saved=${section}`, 303);
  } catch (error) {
    if (error instanceof ApiRequestError && error.status === 401) return context.redirect('/login');
    model.status = error instanceof ApiRequestError ? error.status : 503;
    model.error = error instanceof ApiRequestError ? error.status === 409 ? settingsConflictMessage : error.message : '设置服务暂时不可用，请稍后重试。';
    model.notice = undefined;
    return model;
  }
}
