// Contour lines over the density of connections: the terrain rises where files
// are more connected.

export interface Contour {
  /** 0 is the lowest line, 1 the highest. */
  level: number;
  /** Flat list of segments: x1, y1, x2, y2, ... */
  segments: number[];
}

const CELL = 14;

export function contours(points: { x: number; y: number; weight: number }[], sigma = 62, levels = 13): Contour[] {
  if (!points.length) return [];
  const pad = sigma * 3;
  let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
  for (const p of points) {
    x0 = Math.min(x0, p.x - pad);
    y0 = Math.min(y0, p.y - pad);
    x1 = Math.max(x1, p.x + pad);
    y1 = Math.max(y1, p.y + pad);
  }
  // Very spread-out graphs use larger cells so the work stays bounded.
  const cell = Math.max(CELL, Math.sqrt(((x1 - x0) * (y1 - y0)) / 60_000));
  const w = Math.ceil((x1 - x0) / cell) + 1;
  const h = Math.ceil((y1 - y0) / cell) + 1;
  const v = new Float32Array(w * h);
  const reach = Math.ceil(pad / cell);
  const k = 1 / (2 * sigma * sigma);
  for (const p of points) {
    const ci = Math.round((p.x - x0) / cell);
    const cj = Math.round((p.y - y0) / cell);
    for (let j = Math.max(0, cj - reach); j <= Math.min(h - 1, cj + reach); j++)
      for (let i = Math.max(0, ci - reach); i <= Math.min(w - 1, ci + reach); i++) {
        const dx = x0 + i * cell - p.x;
        const dy = y0 + j * cell - p.y;
        v[j * w + i]! += p.weight * Math.exp(-(dx * dx + dy * dy) * k);
      }
  }
  let max = 0;
  for (const z of v) max = Math.max(max, z);

  const out: Contour[] = [];
  for (let l = 1; l <= levels; l++) {
    // Lines are closer together near the ground, where most of the area is.
    const t = max * Math.pow(l / (levels + 1), 1.35);
    const s: number[] = [];
    for (let j = 0; j < h - 1; j++)
      for (let i = 0; i < w - 1; i++) {
        const a = v[j * w + i]!;
        const b = v[j * w + i + 1]!;
        const c = v[(j + 1) * w + i + 1]!;
        const d = v[(j + 1) * w + i]!;
        const m = (a > t ? 1 : 0) | (b > t ? 2 : 0) | (c > t ? 4 : 0) | (d > t ? 8 : 0);
        if (m === 0 || m === 15) continue;
        const x = x0 + i * cell;
        const y = y0 + j * cell;
        const mix = (p: number, q: number) => (t - p) / (q - p);
        const top = () => [x + cell * mix(a, b), y] as const;
        const right = () => [x + cell, y + cell * mix(b, c)] as const;
        const bottom = () => [x + cell * mix(d, c), y + cell] as const;
        const left = () => [x, y + cell * mix(a, d)] as const;
        const line = (p: readonly [number, number], q: readonly [number, number]) => s.push(p[0], p[1], q[0], q[1]);
        if (m === 1 || m === 14) line(left(), top());
        else if (m === 2 || m === 13) line(top(), right());
        else if (m === 3 || m === 12) line(left(), right());
        else if (m === 4 || m === 11) line(right(), bottom());
        else if (m === 6 || m === 9) line(top(), bottom());
        else if (m === 7 || m === 8) line(left(), bottom());
        else if (m === 5) {
          line(left(), top());
          line(right(), bottom());
        } else {
          line(top(), right());
          line(left(), bottom());
        }
      }
    if (s.length) out.push({ level: (l - 1) / (levels - 1), segments: s });
  }
  return out;
}
