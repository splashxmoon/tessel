/** Finding what is under the pointer, or inside a dragged box, quickly on models of any size. */
import type { V3 } from "./spots.ts";

const LEAF = 8;
/** A tree of boxes around the triangles of a mesh, so that a ray meets few of them. */
export class Tree {
  private order: Uint32Array;
  private box: Float32Array;
  /** For each node: its first triangle and how many, or minus the right child. The left child comes next. */
  private info: Int32Array;
  private pos: Float32Array;
  constructor(pos: Float32Array) {
    this.pos = pos;
    const n = pos.length / 9, mid = new Float32Array(n * 3), order = (this.order = new Uint32Array(n));
    for (let i = 0; i < n; i++) { order[i] = i; for (let k = 0; k < 3; k++) mid[i * 3 + k] = (pos[i * 9 + k] + pos[i * 9 + 3 + k] + pos[i * 9 + 6 + k]) / 3; }
    const most = Math.max(1, Math.ceil(n / (LEAF / 2)) * 2 + 1), box = (this.box = new Float32Array(most * 6)), info = (this.info = new Int32Array(most * 2));
    let used = 0;
    const build = (a: number, b: number): number => {
      const at = used++, w = at * 6;
      let x0 = Infinity, y0 = Infinity, z0 = Infinity, x1 = -Infinity, y1 = -Infinity, z1 = -Infinity;
      for (let i = a; i < b; i++) {
        const p = order[i] * 9;
        for (let q = p; q < p + 9; q += 3) {
          const x = pos[q], y = pos[q + 1], z = pos[q + 2];
          if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; if (z < z0) z0 = z; if (z > z1) z1 = z;
        }
      }
      box[w] = x0; box[w + 1] = y0; box[w + 2] = z0; box[w + 3] = x1; box[w + 4] = y1; box[w + 5] = z1;
      if (b - a <= LEAF) { info[at * 2] = a; info[at * 2 + 1] = b - a; return at; }
      const k = x1 - x0 >= y1 - y0 && x1 - x0 >= z1 - z0 ? 0 : y1 - y0 >= z1 - z0 ? 1 : 2, m = (a + b) >> 1;
      // The middle one in its place, the smaller to its left.
      let lo = a, hi = b - 1;
      while (lo < hi) {
        const pivot = mid[order[(lo + hi) >> 1] * 3 + k];
        let i = lo, j = hi;
        while (i <= j) {
          while (mid[order[i] * 3 + k] < pivot) i++;
          while (mid[order[j] * 3 + k] > pivot) j--;
          if (i <= j) { const t = order[i]; order[i] = order[j]; order[j] = t; i++; j--; }
        }
        if (m <= j) hi = j; else if (m >= i) lo = i; else break;
      }
      build(a, m);
      info[at * 2] = -build(m, b);
      return at;
    };
    if (n) build(0, n); else { box.fill(0); info.fill(0); }
  }
  /** Every triangle a ray meets, with how far; `far` can shorten the search as it goes. */
  private walk(o: V3, d: V3, far: () => number, hit: (t: number, far: number) => void) {
    const { box, info, order, pos } = this, inv = d.map((v) => 1 / (v || 1e-30)), stack = [0];
    if (!pos.length) return;
    while (stack.length) {
      const at = stack.pop()!, w = at * 6;
      let t0 = 0, t1 = far();
      for (let k = 0; k < 3; k++) {
        const a = (box[w + k] - o[k]) * inv[k], b = (box[w + 3 + k] - o[k]) * inv[k];
        t0 = Math.max(t0, Math.min(a, b)); t1 = Math.min(t1, Math.max(a, b));
      }
      if (t0 > t1 * (1 + 1e-6) + 1e-6) continue;
      const first = info[at * 2], count = info[at * 2 + 1];
      if (!count) {
        // The nearer side first, so that what is behind it is soon out of reach.
        const r = -first, l = at + 1, k = [0, 1, 2].reduce((m, i) => (Math.abs(box[l * 6 + i] - box[r * 6 + i]) > Math.abs(box[l * 6 + m] - box[r * 6 + m]) ? i : m), 0);
        if (box[l * 6 + k] < box[r * 6 + k] === d[k] > 0) stack.push(r, l); else stack.push(l, r);
        continue;
      }
      for (let i = first; i < first + count; i++) {
        const t = order[i], p = t * 9;
        const e1x = pos[p + 3] - pos[p], e1y = pos[p + 4] - pos[p + 1], e1z = pos[p + 5] - pos[p + 2], e2x = pos[p + 6] - pos[p], e2y = pos[p + 7] - pos[p + 1], e2z = pos[p + 8] - pos[p + 2];
        const px = d[1] * e2z - d[2] * e2y, py = d[2] * e2x - d[0] * e2z, pz = d[0] * e2y - d[1] * e2x, det = e1x * px + e1y * py + e1z * pz;
        if (Math.abs(det) < 1e-14) continue;
        const k = 1 / det, tx = o[0] - pos[p], ty = o[1] - pos[p + 1], tz = o[2] - pos[p + 2], u = (tx * px + ty * py + tz * pz) * k;
        if (u < -1e-7 || u > 1 + 1e-7) continue;
        const qx = ty * e1z - tz * e1y, qy = tz * e1x - tx * e1z, qz = tx * e1y - ty * e1x, v = (d[0] * qx + d[1] * qy + d[2] * qz) * k;
        if (v < -1e-7 || u + v > 1 + 1e-7) continue;
        const s = (e2x * qx + e2y * qy + e2z * qz) * k;
        if (s > 1e-6) hit(t, s);
      }
    }
  }
  /** The first triangle along a ray that `ok` lets count. */
  first(o: V3, d: V3, ok: (far: number) => boolean = () => true): { t: number; far: number } | null {
    let best: { t: number; far: number } | null = null, far = Infinity;
    this.walk(o, d, () => far, (t, s) => { if (s < far && ok(s)) { far = s; best = { t, far: s }; } });
    return best;
  }
  /** All of them, the nearest first. */
  all(o: V3, d: V3): { t: number; far: number }[] {
    const out: { t: number; far: number }[] = [];
    this.walk(o, d, () => Infinity, (t, far) => out.push({ t, far }));
    return out.sort((a, b) => a.far - b.far);
  }
}

export type Rect = { x0: number; y0: number; x1: number; y1: number };
/** Whether a line on the screen touches a box. */
export function crosses([ax, ay]: [number, number], [bx, by]: [number, number], r: Rect): boolean {
  let lo = 0, hi = 1;
  for (const [p, q] of [[ax - bx, ax - r.x0], [bx - ax, r.x1 - ax], [ay - by, ay - r.y0], [by - ay, r.y1 - ay]]) {
    if (Math.abs(p) < 1e-12) { if (q < 0) return false; continue; }
    const t = q / p;
    if (p < 0) lo = Math.max(lo, t); else hi = Math.min(hi, t);
  }
  return lo <= hi;
}
/**
 * Which groups of points lie in a box on the screen: all of a group when `whole`,
 * else any of it. `size` points make one line (2) or triangle (3), so that something larger
 * than the box counts as touched too.
 */
export function boxed(pts: Float32Array, size: 2 | 3, group: (i: number) => number, to: (x: number, y: number, z: number) => [number, number] | null, r: Rect, whole: boolean): Set<number> {
  const some = new Set<number>(), out = new Set<number>(), n = pts.length / 3 / size, q: ([number, number] | null)[] = [];
  const within = (p: [number, number]) => p[0] >= r.x0 && p[0] <= r.x1 && p[1] >= r.y0 && p[1] <= r.y1;
  for (let i = 0; i < n; i++) {
    const g = group(i);
    if (whole ? out.has(g) : some.has(g)) continue;
    let all = true, any = false;
    for (let k = 0; k < size; k++) { const at = (i * size + k) * 3, p = (q[k] = to(pts[at], pts[at + 1], pts[at + 2])), ok = !!p && within(p); all &&= ok; any ||= ok; }
    if (whole) { if (all) some.add(g); else { out.add(g); } continue; }
    if (!any) for (let k = 0; k < size && !any; k++) { const a = q[k], b = q[(k + 1) % size]; any = !!a && !!b && crosses(a, b, r); }
    if (any) some.add(g);
  }
  if (whole) for (const g of out) some.delete(g);
  return some;
}
