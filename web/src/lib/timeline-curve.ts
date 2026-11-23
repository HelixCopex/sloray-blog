// Coordinates are shared across each uninterrupted run, including the gaps between cards.
interface Point { x: number; y: number }
export interface CoverGeometry {
  bounds: DOMRect;
  inkRight: number;
  inkTop: number;
  inkBottom: number;
}

function edgeAt(a: Point, b: Point, y: number): number {
  const t = (y - a.y) / (b.y - a.y);
  return a.x + (b.x - a.x) * t * t * (3 - 2 * t);
}

function fitEdge(run: CoverGeometry[], blur: number): Point[] {
  const knots: Point[] = [];
  const bend = Math.min(24, run[0].bounds.width * .18);
  // Keep the feather nearly transparent at the rightmost visible glyph.
  const clearance = 2.5 * blur;
  const peaks = run.map(({ bounds, inkRight }, i) => ({
    x: inkRight + clearance + (i % 2 ? bend : 0),
    y: bounds.top + bounds.height * (i % 2 ? .7 : .42),
  }));
  const first = run[0], last = run[run.length - 1];
  const start = { x: peaks[0].x + bend, y: first.bounds.top };
  const exitX = peaks[peaks.length - 1].x + (run.length % 2 ? bend : -2 * bend);
  const end = {
    x: Math.max(last.bounds.left + clearance, exitX),
    y: last.bounds.bottom,
  };
  knots.push(start);
  for (const [i, peak] of peaks.entries()) {
    const { inkRight, inkTop, inkBottom } = run[i];
    const safe = inkRight + clearance;
    const before = peaks[i - 1] ?? start, after = peaks[i + 1] ?? end;
    // Add a shoulder only on an approach that could cross visible text.
    if (inkTop < inkBottom && inkTop < peak.y && edgeAt(before, peak, inkTop) < safe) {
      knots.push({ x: safe, y: inkTop });
    }
    knots.push(peak);
    if (inkTop < inkBottom && inkBottom > peak.y && edgeAt(peak, after, inkBottom) < safe) {
      knots.push({ x: safe, y: inkBottom });
    }
  }
  knots.push(end);
  return knots;
}

function maskFor(bounds: DOMRect, knots: Point[], blur: number): string {
  const x = (point: Point) => (point.x - bounds.left).toFixed(2);
  const y = (value: number) => (value - bounds.top).toFixed(2);
  let path = '', startY = '';
  for (let i = 1; i < knots.length; i++) {
    const a = knots[i - 1], b = knots[i];
    if (a.y >= bounds.bottom || b.y <= bounds.top || b.y <= a.y) continue;
    if (!path) {
      startY = y(a.y);
      path = `M${x(a)} ${startY}`;
    }
    // Horizontal displacement eases to a vertical tangent at each knot.
    const third = (b.y - a.y) / 3;
    path += `C${x(a)} ${y(a.y + third)} ${x(b)} ${y(b.y - third)} ${x(b)} ${y(b.y)}`;
  }
  path += `H${Math.ceil(bounds.width + 4 * blur)}V${startY}Z`;
  const w = bounds.width.toFixed(2), h = bounds.height.toFixed(2);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none"><filter id="f" filterUnits="userSpaceOnUse" x="0" y="0" width="${w}" height="${h}"><feGaussianBlur stdDeviation="${blur.toFixed(2)} 0"/></filter><path d="${path}" filter="url(#f)"/></svg>`;
  return `url("data:image/svg+xml,${encodeURIComponent(svg)}")`;
}

export function timelineMasks(run: CoverGeometry[]): string[] {
  if (run.length < 2) return [];
  const blur = Math.min(32, run[0].bounds.width * .055);
  const knots = fitEdge(run, blur);
  return run.map(({ bounds }) => maskFor(bounds, knots, blur));
}
