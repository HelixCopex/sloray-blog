import { ApiRequestError } from './api';
import type { components } from './schema';

export type AccountAvatar = components['schemas']['AccountAvatar'];
type AvatarSource = components['schemas']['AvatarSource'];

interface AvatarOption {
  source: AvatarSource;
  name: string;
  hint?: string;
  link?: string;
  field?: string;
  mode?: 'email' | 'text' | 'numeric';
}

export const avatarOptions: AvatarOption[] = [
  { source: 'auto', name: '自动匹配', hint: '使用登录邮箱匹配评论头像' },
  { source: 'initials', name: '昵称首字' },
  { source: 'cravatar', name: 'Cravatar', link: 'https://cravatar.com/', field: 'Cravatar 邮箱', mode: 'email' },
  { source: 'github', name: 'GitHub', link: 'https://github.com/settings/profile', field: 'GitHub 用户名', mode: 'text' },
  { source: 'qq', name: 'QQ', link: 'https://im.qq.com/', field: 'QQ 号', mode: 'numeric' },
];

export function avatarInput(data: FormData): components['schemas']['AvatarChoice'] {
  const option = avatarOptions.find(option => option.source === data.get('source'));
  if (!option) throw new ApiRequestError(400, 'invalid_source', '请选择头像来源。');
  const identifier = option.field ? String(data.get(option.source) ?? '').trim() : '';
  if (option.field && !identifier) throw new ApiRequestError(400, 'missing_identifier', `请填写${option.field}。`);
  return { source: option.source, identifier };
}

export const passwordMismatch = '两次输入的新密码不一致。';
export function passwordInput(data: FormData): components['schemas']['ChangePassword'] {
  const new_password = String(data.get('new_password') ?? '');
  if (new_password !== data.get('confirm_password')) throw new ApiRequestError(400, 'password_mismatch', passwordMismatch);
  return { current_password: String(data.get('current_password') ?? ''), new_password };
}

export const accountPath = '/admin/account';
export const passwordUpdatedLogin = '/login?password=updated';
export const avatarImage = '/api/v1/admin/account/avatar/image';
