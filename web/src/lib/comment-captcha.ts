export interface SilentCheck {
  execute(action: string): Promise<{ success: boolean; token?: string; reason?: string }>;
  destroy(): void;
}
export interface Widget {
  invisible(options: { siteKey: string; serverUrl: string; autoScore: false }): SilentCheck;
  configure(options: { serverUrl: string }): void;
  render(host: HTMLElement, options: { siteKey: string; lang: string; theme: 'dark' | 'light'; responseField: false }): string;
  getResponse(id: string): string | null;
  destroy(id: string): void;
}
declare global {
  interface Window {
    FCaptcha?: Widget;
  }
}
let loading: Promise<Widget> | undefined;
export class GuestCheckTimeout extends Error {}

export function loadCaptcha(): Promise<Widget> {
  if (window.FCaptcha) return Promise.resolve(window.FCaptcha);
  if (!loading)
    loading = new Promise<Widget>((resolve, reject) => {
      const script = document.createElement('script');
      script.src = '/vendor/fcaptcha/fcaptcha-1.53.0.min.js';
      const failed = () => {
        clearTimeout(timer);
        script.remove();
        reject(new Error('无法加载自动验证。草稿已保留，请重试。'));
      };
      const timer = setTimeout(failed, 8000);
      script.onerror = failed;
      script.onload = () => {
        clearTimeout(timer);
        if (window.FCaptcha) resolve(window.FCaptcha);
        else failed();
      };
      document.head.append(script);
    }).catch((error) => {
      loading = undefined;
      throw error;
    });
  return loading;
}
export async function guestTicket(check: SilentCheck, githubAvailable: boolean): Promise<string | undefined> {
  let result;
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    const deadline = new Promise<never>((_, reject) => {
      timer = setTimeout(() => reject(new GuestCheckTimeout('自动验证超时。草稿已保留，请重新提交。')), 30000);
    });
    result = await Promise.race([check.execute('comment_submit'), deadline]);
  } catch (error) {
    if (error instanceof GuestCheckTimeout) throw error;
    const message = String(error);
    if (message.includes('HTTP 403'))
      throw new Error('验证服务未接受当前访问地址，请使用本站配置的地址。');
    if (message.includes('HTTP 429'))
      throw new Error('验证请求过于频繁，请稍后重试。');
    throw new Error('无法连接验证服务或完成浏览器验证。草稿已保留，可重新提交。');
  } finally {
    clearTimeout(timer);
  }
  if (!result.success && result.reason === 'additional_verification_required') return undefined;
  if (!result.success || !result.token) {
    const retry = githubAvailable ? '可重试或通过 GitHub 验证邮箱。' : '请稍后重新提交。';
    throw new Error('自动验证未通过。草稿已保留，' + retry);
  }
  return result.token;
}
