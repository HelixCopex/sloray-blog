import type { components } from './schema';

export type Profile = components['schemas']['Profile'];
export type PhotoInfo = components['schemas']['PhotoInfo'];
export type EncodedPart = components['schemas']['Rendition'] & { blob: Blob };
export interface EncodedPhoto {
  width: number;
  height: number;
  photoInfo: PhotoInfo;
  parts: EncodedPart[];
}

export type EncodeEvent =
  | { stage: 'encoding'; done: number; total: number; preview?: Blob }
  | { stage: 'encoded'; photo: EncodedPhoto }
  | { stage: 'error'; message: string };

export function encodePhoto(file: File, profile: Profile, signal: AbortSignal,
  progress: (event: Extract<EncodeEvent, { stage: 'encoding' }>) => void) {
  return new Promise<EncodedPhoto>((resolve, reject) => {
    signal.throwIfAborted();
    const worker = new Worker(new URL('./media-encode.worker.ts', import.meta.url), { type: 'module' });
    function stop() {
      signal.removeEventListener('abort', abort);
      worker.terminate(); // Release the codec heap and the decoded bitmap after each photo.
    }
    function abort() { stop(); reject(signal.reason); }
    signal.addEventListener('abort', abort, { once: true });
    worker.onmessage = ({ data }: MessageEvent<EncodeEvent>) => {
      if (data.stage === 'encoding') progress(data);
      else {
        stop();
        if (data.stage === 'encoded') resolve(data.photo);
        else reject(new Error(data.message));
      }
    };
    worker.onerror = () => { stop(); reject(new Error('无法启动浏览器图片处理，请刷新重试。')); };
    worker.postMessage({ file, profile });
  });
}
