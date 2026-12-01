import type { RenderArtifact } from './artifact-types';

type Loader = (keys: string[]) => Promise<Record<string, RenderArtifact>>;
interface Entry { data?: Buffer; bytes: number }
// Reserve room for the UUID, map entry and Buffer header as well as the retained JSON bytes.
const entryOverhead = 256;
export class ArtifactCache {
  private readonly entries = new Map<string, Entry>();
  private readonly probation = new Map<string, Entry>();
  private readonly pending = new Map<string, Promise<RenderArtifact | undefined>>();
  private dataBytes = 0;
  private historyBytes = 0;
  private readonly historyLimit: number;
  private readonly limit: number;
  constructor(limit = 128 * 1024 * 1024) {
    this.limit = limit;
    this.historyLimit = Math.min(2 * 1024 * 1024, Math.floor(limit / 8));
  }

  private remember(key: string, artifact: RenderArtifact) {
    const overhead = entryOverhead + 2 * key.length;
    if (!this.probation.has(key)) {
      if (overhead > this.historyLimit) return;
      // History has its own reservation so a scan cannot evict hot objects or prevent admission.
      while (this.historyBytes + overhead > this.historyLimit) {
        const oldest = this.probation.keys().next().value!;
        this.historyBytes -= this.probation.get(oldest)!.bytes;
        this.probation.delete(oldest);
      }
      this.probation.set(key, { bytes: overhead }); this.historyBytes += overhead;
      return;
    }
    this.historyBytes -= this.probation.get(key)!.bytes;
    this.probation.delete(key);
    const encoded = JSON.stringify(artifact);
    const payloadSize = Buffer.byteLength(encoded);
    const bytes = overhead + payloadSize;
    const dataLimit = this.limit - this.historyLimit;
    if (bytes > dataLimit) return;
    while (this.dataBytes + bytes > dataLimit) {
      const oldest = this.entries.keys().next().value!;
      this.dataBytes -= this.entries.get(oldest)!.bytes;
      this.entries.delete(oldest);
    }
    // Independently owned buffers release their storage on eviction, including small entries.
    const data = Buffer.allocUnsafeSlow(payloadSize);
    data.write(encoded);
    this.entries.set(key, { data, bytes }); this.dataBytes += bytes;
  }

  async read(keys: string[], load: Loader) {
    const result = new Map<string, RenderArtifact>();
    const waiting = new Map<string, Promise<RenderArtifact | undefined>>();
    const fresh: string[] = [];
    for (const key of new Set(keys)) {
      const entry = this.entries.get(key);
      if (entry?.data) {
        this.entries.delete(key); this.entries.set(key, entry);
        result.set(key, JSON.parse(entry.data.toString()));
      } else {
        const existing = this.pending.get(key);
        if (existing) waiting.set(key, existing);
        else fresh.push(key);
      }
    }
    if (fresh.length) {
      const batch = load(fresh);
      for (const key of fresh) {
        const value = batch.then(items => items[key]).finally(() => this.pending.delete(key));
        this.pending.set(key, value); waiting.set(key, value);
      }
    }
    await Promise.all([...waiting].map(async ([key, value]) => {
      const artifact = await value;
      if (artifact) {
        if (!this.entries.has(key)) this.remember(key, artifact);
        result.set(key, artifact);
      }
    }));
    return result;
  }
}
