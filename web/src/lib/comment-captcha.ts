export interface SilentCheck {
  execute(action: string): Promise<{ success: boolean; token?: string }>;
  destroy(): void;
}
interface Widget {
  invisible(options: { siteKey: string; serverUrl: string; autoScore: false }): SilentCheck;
}
declare global {
  interface Window {
    FCaptcha?: Widget;
  }
}
let loading: Promise<Widget> | undefined;
export function loadCaptcha(): Promise<Widget> {
  if (window.FCaptcha) return Promise.resolve(window.FCaptcha);
  if (!loading)
    loading = new Promise<Widget>((resolve, reject) => {
      const script = document.createElement('script');
      script.src = '/vendor/fcaptcha/fcaptcha-1.53.0.min.js';
      script.onload = () =>
        window.FCaptcha ? resolve(window.FCaptcha) : reject(new Error('验证码加载失败'));
      script.onerror = () => {
        script.remove();
        reject(new Error('验证码加载失败，请重新打开评论框'));
      };
      document.head.append(script);
    }).catch((error) => {
      loading = undefined;
      throw error;
    });
  return loading;
}
export async function guestTicket(check: SilentCheck, githubAvailable: boolean): Promise<string> {
  let result;
  try {
    result = await check.execute('comment_submit');
  } catch (error) {
    const message = String(error);
    if (message.includes('HTTP 403'))
      throw new Error('验证服务未接受当前访问地址，请使用本站配置的地址。');
    if (message.includes('HTTP 429'))
      throw new Error('验证请求过于频繁，请稍后重试。');
    throw new Error('无法连接验证服务或完成浏览器验证。草稿已保留，可重新提交。');
  }
  if (!result.success || !result.token) {
    const retry = githubAvailable ? '可重试或通过 GitHub 验证邮箱。' : '请稍后重新提交。';
    throw new Error('自动验证未通过。草稿已保留，' + retry);
  }
  return result.token;
}
