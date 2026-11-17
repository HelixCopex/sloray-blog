import type { DockMotion } from './dock-motion';
import { disclosureTiming } from './motion-tokens';

const preferenceKey = 'sloray-dock-expanded';
function stored(fallback = false) {
  try { return localStorage.getItem(preferenceKey) === 'true'; } catch { return fallback; }
}

/** Travel to the side before revealing extras; reverse the sequence when closing. */
export class DockDisclosure {
  private revision = 0;
  private preferred = stored();

  constructor(private dock: HTMLElement, private motion: DockMotion, private sync: () => void) {}

  cancel() { this.revision++; this.motion.clear(); }

  restore() { this.settle(matchMedia('(max-width: 999px)').matches && this.preferred); }

  storageChanged(key: string | null) {
    if (key !== null && key !== preferenceKey) return;
    this.preferred = stored(this.preferred); this.restore();
  }

  settle(open: boolean) {
    this.cancel();
    this.dock.dataset.expanded = String(open);
    this.dock.dataset.disclosure = open ? 'open' : 'closed';
    this.sync();
  }

  async set(open: boolean, animate = true) {
    this.preferred = open;
    try { localStorage.setItem(preferenceKey, String(open)); } catch { /* The persisted Dock retains the choice when storage is unavailable. */ }
    const mobile = matchMedia('(max-width: 999px)').matches;
    if (!animate || !mobile || matchMedia('(prefers-reduced-motion: reduce)').matches) { this.settle(open && mobile); return; }
    if (open === (this.dock.dataset.expanded === 'true')) return;
    const revision = ++this.revision, before = this.motion.capture();
    const curve = open ? '--md-easing-emphasized-decelerate' : '--md-easing-standard';
    const hadExtras = this.dock.dataset.disclosure === 'open';
    this.dock.dataset.expanded = String(open);
    this.dock.dataset.disclosure = !open && !hadExtras ? 'closed' : 'moving';
    this.sync();
    const finished = await this.motion.play(before, disclosureTiming(this.dock, false).duration, true, curve);
    if (!finished || revision !== this.revision || !this.dock.isConnected || !open && !hadExtras) return;
    const next = this.motion.capture();
    this.dock.dataset.disclosure = open ? 'open' : 'closed';
    this.sync();
    this.dock.querySelector<HTMLElement>('.dock-overflow-items')!.scrollTop = 0;
    await this.motion.play(next, disclosureTiming(this.dock, open).duration, true, curve);
  }
}
