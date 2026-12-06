/** 同源浏览器客户端。类型由 OpenAPI 生成。 */
import type { components } from './schema';
export type Post = components['schemas']['Post'];
export type PostPage = components['schemas']['PostPage'];
export type PostSummary = components['schemas']['PostSummary'];
export type Tag = components['schemas']['Tag'];
export type WritePost = components['schemas']['WritePost'];
export type Revision = components['schemas']['Revision'];
export type RevisionPage = components['schemas']['RevisionPage'];
export type Session = components['schemas']['Session'];
export type Page = components['schemas']['Page'];
export type PageList = components['schemas']['PageList'];
export type PageSummary = components['schemas']['PageSummary'];
export type WritePage = components['schemas']['WritePage'];
export const API_PREFIX = '/api/v1';
export interface Pong { pong: boolean; version: string }
export interface ApiErrorBody { error: { code: string; message: string } }

export class ApiRequestError extends Error {
  readonly status: number;
  readonly code: string;
  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = 'ApiRequestError';
    this.status = status;
    this.code = code;
  }
}

async function parse<T>(response: Response): Promise<T> {
  const text = await response.text();
  if (!response.ok) {
    let code = 'unknown_error';
    let message = `请求失败（HTTP ${response.status}）`;
    try {
      const body = JSON.parse(text) as ApiErrorBody;
      if (body.error?.code) { code = body.error.code; message = body.error.message; }
    } catch { /* 代理可能返回 HTML 错误页。 */ }
    throw new ApiRequestError(response.status, code, message);
  }
  return text ? JSON.parse(text) as T : undefined as T;
}

export async function clientGet<T>(path: string, init?: RequestInit, onResponse?: (response: Response) => void): Promise<T> {
  const headers = new Headers(init?.headers);
  headers.set('accept', 'application/json');
  const response = await fetch(`${API_PREFIX}${path}`, { ...init, credentials: 'same-origin', headers });
  const value = await parse<T>(response);
  onResponse?.(response);
  return value;
}

export async function clientWrite<T>(path: string, method: 'POST' | 'PUT' | 'DELETE', body: unknown, signal?: AbortSignal, onResponse?: (response: Response) => void): Promise<T> {
  const session = await clientGet<Session>('/auth/session', { signal });
  return clientGet<T>(path, { method, headers: { 'content-type': 'application/json', 'x-csrf-token': session.csrf_token }, body: JSON.stringify(body), signal }, onResponse);
}
