import type { components } from './schema';

export type SettingsState = components['schemas']['SettingsState'];
export type RuntimeSettings = components['schemas']['RuntimeSettings'];
export type SettingsUpdate = components['schemas']['SettingsUpdate'];
export type SiteIdentity = components['schemas']['SiteIdentity'];
export type SettingsSection = 'runtime' | 'site';
export const settingsConflictMessage = '设置保存冲突。请记下需要保留的更改，稍后刷新页面，核对最新设置后再保存。';

const publicFields = ['site_url', 's3_endpoint', 's3_region', 's3_bucket', 's3_access_key_id', 'media_public_base_url', 'media_public_bucket', 'cloudflare_zone_id'] as const;
const secretFields = ['db_url', 's3_secret_access_key', 'cloudflare_api_token', 'github_client_secret'] as const;
const value = (data: FormData, name: string) => String(data.get(name) ?? '');

/** One form contract is used by native SSR submissions and the enhanced client. */
export function settingsInput(data: FormData, section: SettingsSection): SettingsUpdate | SiteIdentity {
  if (section === 'site') return { site_name: value(data, 'site_name'), favicon_url: value(data, 'favicon_url') || null, version: Number(value(data, 'version')) };
  return {
    ...Object.fromEntries([...publicFields, ...secretFields].map(name => [name, value(data, name)])),
    github_client_id: data.get('github_client_id')?.toString(),
    clear_github_oauth: data.get('clear_github_oauth') === 'true',
    clear_cdn: data.get('clear_cdn') === 'true',
  };
}

export function runtimeDraft(saved: RuntimeSettings, data: FormData): RuntimeSettings {
  return {
    ...saved,
    ...Object.fromEntries(publicFields.map(name => [name, value(data, name)])),
    github_client_id: data.get('github_client_id')?.toString() ?? saved.github_client_id,
  };
}

export const settingsPath = (section: SettingsSection) => section === 'site' ? '/admin/settings/site' : '/admin/settings';
export const savedMessage = (section: string | null) => section === 'site' ? '站点标识已保存，公开页面刷新后生效。' : section === 'runtime' ? '已保存。' : undefined;
