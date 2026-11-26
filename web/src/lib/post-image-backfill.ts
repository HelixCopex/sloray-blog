import { ApiRequestError, clientGet, clientWrite, type Post, type PostPage, type WritePost } from './api';
import { prepareImageMetadata } from './editor-images';

function countSummary(scanned: number, updated: number, palettes: number, thumbnails: number, thumbnailFailures: number, fallback: number, failed: number) {
  return `已检查 ${scanned} 篇，更新 ${updated} 篇，补全 ${palettes} 张渐变和 ${thumbnails} 张缩略图。另有 ${fallback} 张继续使用主题渐变。`
    + (thumbnailFailures ? ` ${thumbnailFailures} 张大图未能生成缩略图，可重新补全或手动指定缩略图。` : '')
    + (failed ? ` ${failed} 篇处理失败，可再次运行。` : '');
}

class PostImageBackfill extends HTMLElement {
  private controller?: AbortController;

  connectedCallback() {
    const start = this.querySelector('button')!;
    const stop = this.querySelector<HTMLButtonElement>('[data-stop]')!;
    const status = this.querySelector<HTMLElement>('[role=status]')!;
    this.hidden = false;
    let run: AbortController | undefined;
    stop.onclick = () => {
      run?.abort();
      stop.disabled = true;
      status.textContent = '正在停止补全…';
    };
    start.onclick = async () => {
      if (run) return;
      run = this.controller = new AbortController();
      const { signal } = run;
      start.disabled = true;
      stop.hidden = false;
      stop.disabled = false;
      let scanned = 0, updated = 0, palettes = 0, thumbnails = 0, thumbnailFailures = 0, fallback = 0, failed = 0;
      const summary = () => countSummary(scanned, updated, palettes, thumbnails, thumbnailFailures, fallback, failed);
      try {
        // Writes move articles to the beginning of the list. Collect IDs before writing any.
        status.textContent = '正在读取文章列表…';
        const ids = new Set<string>();
        let cursor: string | null = null;
        do {
          const page: PostPage = await clientGet(`/admin/posts?limit=50${cursor ? `&cursor=${encodeURIComponent(cursor)}` : ''}`, { signal });
          for (const post of page.items) ids.add(post.id);
          cursor = page.next_cursor ?? null;
        } while (cursor);
        for (const id of ids) {
          signal.throwIfAborted();
          scanned++;
          status.textContent = `正在处理第 ${scanned} / ${ids.size} 篇文章，已更新 ${updated} 篇…`;
          try {
            const path = `/admin/posts/${encodeURIComponent(id)}`;
            const post = await clientGet<Post>(path, { signal });
            const prepared = await prepareImageMetadata(post.body_md, { backfill: true, thumbnails: true, signal });
            signal.throwIfAborted();
            fallback += prepared.fallback;
            thumbnailFailures += prepared.thumbnailsFailed;
            if (prepared.markdown === post.body_md) continue;
            const { slug, title, summary, status, published_at, cover_media_id, lang, version } = post;
            const body: WritePost = {
              slug, title, summary, status, published_at, cover_media_id, lang, version,
              body_md: prepared.markdown, tags: post.tags.map(tag => tag.slug),
            };
            await clientWrite<Post>(path, 'PUT', body);
            updated++;
            palettes += prepared.added;
            thumbnails += prepared.thumbnailsAdded;
          } catch (error) {
            if (signal.aborted || error instanceof ApiRequestError && error.status === 401) throw error;
            failed++;
          }
        }
        status.textContent = summary();
      } catch (error) {
        status.textContent = `${signal.aborted ? '已停止。' : error instanceof Error ? error.message : '补全中断。'} ${summary()}`;
      } finally {
        run = undefined;
        start.disabled = false;
        stop.hidden = true;
      }
    };
  }

  disconnectedCallback() {
    this.controller?.abort();
  }
}

if (!customElements.get('post-image-backfill')) customElements.define('post-image-backfill', PostImageBackfill);
