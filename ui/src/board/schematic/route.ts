/** Finds the way for a wire: right angles, round the parts, and never touching a net it does not belong to. */
import type { Design, P, Part } from "../types";
import { type Book, body, type Box, type End, ends, GRID, key, same, way } from "./symbols.ts";
import { netOf, pinKey, pinsOn, Segments, straighten } from "./wiring.ts";

type Cell = { net: string; p: P };
const near = (a: number, b: number) => Math.abs(a - b) < 0.006;

/** What stands on a sheet, asked by place. */
export class Field {
  private points = new Map<string, Cell[]>(); private rows = new Map<number, Cell[]>(); private cols = new Map<number, Cell[]>();
  private segs = new Segments<string>(); private flat = new Map<number, [number, number, string][]>(); private tall = new Map<number, [number, number, string][]>();
  private boxes: Box[] = []; private room = new Map<string, number>();

  static of(d: Design, book: Book, sheet: number, skip: { parts?: Set<number>; wires?: Set<number>; labels?: Set<number> } = {}): Field {
    const f = new Field(), of = netOf(d), s = d.sheets[sheet];
    for (const e of pinsOn(d, book, sheet)) if (!skip.parts?.has(e.part)) f.pin(e, of.get(pinKey(e)));
    for (const p of d.parts) if (p.symbol?.sheet === sheet && !skip.parts?.has(p.id)) f.part(book, p);
    s.wires.forEach((w, i) => skip.wires?.has(i) || f.wire(w.path, w.net)); s.labels.forEach((l, i) => skip.labels?.has(i) || f.point(l.at, l.text));
    return f;
  }
  /** A pin of no net counts as a net of its own, so that nothing runs over it. */
  pin(e: End, net?: string) { this.point(e.at, net ?? `?${pinKey(e)}`); }
  point(p: P, net: string) {
    const c = { net, p }, file = <K,>(m: Map<K, Cell[]>, k: K) => { const l = m.get(k); if (l) l.push(c); else m.set(k, [c]); };
    file(this.points, key(p)); file(this.rows, Math.round(p[1] * 100)); file(this.cols, Math.round(p[0] * 100));
  }
  wire(path: P[], net: string) {
    for (const p of path) this.point(p, net);
    for (let i = 1; i < path.length; i++) { const a = path[i - 1], b = path[i]; this.segs.add(a, b, net); const h = near(a[1], b[1]); if (!h && !near(a[0], b[0])) continue; const m = h ? this.flat : this.tall, k = Math.round((h ? a[1] : a[0]) * 100), u = h ? 0 : 1, x: [number, number, string] = [Math.min(a[u], b[u]), Math.max(a[u], b[u]), net]; const l = m.get(k); if (l) l.push(x); else m.set(k, [x]); }
  }
  /** A part's drawing and the legs to its pins. */
  part(book: Book, p: Part) {
    const b = body(book, p); this.box(b);
    for (const e of ends(book, p)) { const w = way(e.turn), q: P = w[0] ? [w[0] > 0 ? b[2] : b[0], e.at[1]] : [e.at[0], w[1] > 0 ? b[3] : b[1]], l = (e.at[0] - q[0]) * w[0] + (e.at[1] - q[1]) * w[1]; if (l > 1) { const z: P = [e.at[0] - w[0] * 0.5, e.at[1] - w[1] * 0.5]; this.box([Math.min(q[0], z[0]), Math.min(q[1], z[1]), Math.max(q[0], z[0]), Math.max(q[1], z[1])]); } }
  }
  box(b: Box) {
    this.boxes.push(b); for (let x = Math.ceil((b[0] - 0.1) / GRID); x * GRID < b[2] + 0.1; x++) for (let y = Math.ceil((b[1] - 0.1) / GRID); y * GRID < b[3] + 0.1; y++) { const k = `${x},${y}`; this.room.set(k, (this.room.get(k) ?? 0) + 1); }
  }
  /** Whether another net has a pin, an end, a corner or a label here. */
  taken(p: P, net: string) { return !!this.points.get(key(p))?.some((c) => c.net !== net); }
  /** Whether a wire of another net passes here, so that a corner would join it. */
  crossed(p: P, net: string) { let hit = false; this.segs.at(p, (n) => { hit ||= n !== net; }); return hit; }
  inside(x: number, y: number) { return this.room.has(`${x},${y}`); }

  /** What a path costs, or Infinity when it would join another net. Its own two ends are let through where `ends` says so. */
  cost(path: P[], net: string, ends = [true, true]): number {
    let c = 0; const first = path[0], last = path.at(-1)!, free = (p: P) => (ends[0] && same(p, first)) || (ends[1] && same(p, last));
    for (const p of path) if (!free(p) && (this.taken(p, net) || this.crossed(p, net))) return Infinity;
    for (let i = 1; i < path.length; i++) {
      const a = path[i - 1], b = path[i], h = near(a[1], b[1]), u = h ? 0 : 1, lo = Math.min(a[u], b[u]), hi = Math.max(a[u], b[u]); if (!h && !near(a[0], b[0])) return Infinity;
      for (const n of (h ? this.rows.get(Math.round(a[1] * 100)) : this.cols.get(Math.round(a[0] * 100))) ?? []) if (n.net !== net && n.p[u] > lo - 0.006 && n.p[u] < hi + 0.006 && !free(n.p)) return Infinity;
      for (const [s, t, n] of (h ? this.flat.get(Math.round(a[1] * 100)) : this.tall.get(Math.round(a[0] * 100))) ?? []) { const over = Math.min(t, hi) - Math.max(s, lo); if (over > 0.01) { if (n !== net) return Infinity; c += over * 2; } }
      const v = h ? 1 : 0; for (const r of this.boxes) { if (a[v] < r[v] - 0.1 || a[v] > r[v + 2] + 0.1) continue; const o = Math.min(hi, r[u + 2]) - Math.max(lo, r[u]), thin = r[u + 2] - r[u] < 0.1; if (thin ? o > -0.1 : o > 0.3) c += 60 + 10 * o; }
      const m = h ? this.tall : this.flat; if (m.size < 400 || (hi - lo) / GRID < m.size) for (let k = Math.ceil((lo + 0.01) / GRID); k * GRID < hi - 0.01; k++) for (const [s, t, n] of m.get(Math.round(k * GRID * 100)) ?? []) if (n !== net && a[v] > s && a[v] < t) c += 1.5;
      c += hi - lo;
    }
    return c + Math.max(0, path.length - 2) * 3;
  }

  /** The way from a point to the nearest of `to`, by looking at every grid point between. `out` is the way the wire wants to leave, in degrees. Null when there is none. */
  search(from: P, to: P[], net: string, out?: number, into?: number, margin = 10): P[] | null {
    const g = (n: number) => Math.round(n / GRID), grid = (p: P) => near(g(p[0]) * GRID, p[0]) && near(g(p[1]) * GRID, p[1]); if (!grid(from) || !to.length || !to.every(grid)) return null;
    const goals = new Set(to.map((p) => `${g(p[0])},${g(p[1])}`)), s = [g(from[0]), g(from[1])], X = [s[0], ...to.map((p) => g(p[0]))], Y = [s[1], ...to.map((p) => g(p[1]))];
    const x0 = Math.min(...X) - margin, y0 = Math.min(...Y) - margin, w = Math.max(...X) + margin - x0 + 1, h = Math.max(...Y) + margin - y0 + 1; if (w * h > 60000) return null;
    const tx0 = Math.min(...X.slice(1)), tx1 = Math.max(...X.slice(1)), ty0 = Math.min(...Y.slice(1)), ty1 = Math.max(...Y.slice(1)), left = (x: number, y: number) => Math.max(0, tx0 - x, x - tx1) + Math.max(0, ty0 - y, y - ty1);
    const D = [[1, 0], [0, 1], [-1, 0], [0, -1]], best = new Float64Array(w * h * 4).fill(Infinity), prev = new Int32Array(w * h * 4).fill(-1), heap: [number, number, number][] = [];
    const push = (f: number, i: number, c: number) => { let k = heap.push([f, i, c]) - 1; while (k) { const p = (k - 1) >> 1; if (heap[p][0] <= heap[k][0]) break; [heap[p], heap[k]] = [heap[k], heap[p]]; k = p; } };
    const pop = () => { const t = heap[0], e = heap.pop()!; if (heap.length) { heap[0] = e; let k = 0; for (;;) { let m = k; for (const c of [2 * k + 1, 2 * k + 2]) if (c < heap.length && heap[c][0] < heap[m][0]) m = c; if (m === k) break; [heap[m], heap[k]] = [heap[k], heap[m]]; k = m; } } return t; };
    const memo = new Int8Array(w * h), look = (x: number, y: number) => { const i = (y - y0) * w + x - x0; if (!memo[i]) { const p: P = [x * GRID, y * GRID]; memo[i] = 1 | (this.taken(p, net) ? 2 : 0) | (this.crossed(p, net) ? 4 : 0) | (this.inside(x, y) ? 8 : 0); } return memo[i]; };
    const along = (x: number, y: number, flat: boolean, lo: number) => { for (const [a, b, n] of (flat ? this.flat.get(Math.round(y * GRID * 100)) : this.tall.get(Math.round(x * GRID * 100))) ?? []) if (n !== net && a < (lo + 1) * GRID - 0.01 && b > lo * GRID + 0.01) return true; return false; };
    const start = (s[1] - y0) * w + s[0] - x0; for (let d = 0; d < 4; d++) { const c = out === undefined || way(out)[0] === D[d][0] && way(out)[1] === D[d][1] ? 0 : 5; best[start * 4 + d] = c; push(c + left(s[0], s[1]), start * 4 + d, c); }
    while (heap.length) {
      const [, i, c] = pop(); if (c > best[i]) continue; const cell = i >> 2, d = i & 3, x = x0 + (cell % w), y = y0 + Math.floor(cell / w);
      if (cell !== start && goals.has(`${x},${y}`)) { const path: P[] = []; for (let k = i; k >= 0; k = prev[k]) { const q = k >> 2; path.push([snap4((x0 + (q % w)) * GRID), snap4((y0 + Math.floor(q / w)) * GRID)]); } return straighten(path.reverse()); }
      for (let t = 0; t < 4; t++) {
        if (t === (d + 2) % 4) continue; const turned = t !== d; if (turned && cell !== start && look(x, y) & 4) continue; if (turned && cell === start) continue;
        const nx = x + D[t][0], ny = y + D[t][1]; if (nx < x0 || ny < y0 || nx >= x0 + w || ny >= y0 + h) continue;
        const goal = goals.has(`${nx},${ny}`), see = look(nx, ny); if (!goal && see & 2) continue; if (goal && (see & 2 || see & 4)) continue;
        const flat = t % 2 === 0; if (along(nx, ny, flat, flat ? Math.min(x, nx) : Math.min(y, ny))) continue;
        const cost = c + 1 + (turned ? 1.6 : 0) + (see & 4 ? 0.8 : 0) + (see & 8 ? 30 : 0) + (goal && into !== undefined && !(way(into)[0] === -D[t][0] && way(into)[1] === -D[t][1]) ? 5 : 0), n = (((ny - y0) * w + nx - x0) << 2) | t;
        if (cost < best[n] - 1e-9) { best[n] = cost; prev[n] = i; push(cost + left(nx, ny), n, cost); }
      }
    }
    return null;
  }
}
const snap4 = (n: number) => Math.round(n * 1e4) / 1e4 + 0;

/** The ways with one or two corners. */
export function elbows(a: P, b: P): P[][] {
  if (near(a[0], b[0]) || near(a[1], b[1])) return [[a, b]];
  const mx = snap4(Math.round((a[0] + b[0]) / 2 / GRID) * GRID), my = snap4(Math.round((a[1] + b[1]) / 2 / GRID) * GRID);
  return [[a, [b[0], a[1]], b], [a, [a[0], b[1]], b], [a, [mx, a[1]], [mx, b[1]], b], [a, [a[0], my], [b[0], my], b]].map((l) => straighten(l as P[]));
}
/** A wire that leaves a pin backwards, over its own part, counts as a poor way. */
function against(path: P[], out?: number, into?: number): number {
  let c = 0; const bad = (p: P, q: P, t?: number) => { if (t === undefined || same(p, q)) return; const w = way(t), dot = (q[0] - p[0]) * w[0] + (q[1] - p[1]) * w[1]; if (dot < -0.01) c += 40; else if (dot < 0.01) c += 4; };
  bad(path[0], path[1], out); bad(path.at(-1)!, path.at(-2)!, into); return c;
}
/** The best way between two points, or null when each would join another net. */
export function connect(f: Field, a: P, b: P, net: string, out?: number, into?: number, extra: P[][] = []): P[] | null {
  if (same(a, b)) return null; let best: P[] | null = null, low = Infinity;
  extra.forEach((p) => { const c = f.cost(p, net) + against(p, out, into) - 4; if (c < low) { low = c; best = p; } });
  for (const p of elbows(a, b)) { const c = f.cost(p, net) + against(p, out, into); if (c < low) { low = c; best = p; } }
  if (low < Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + 24) return best;
  const found = f.search(a, [b], net, out, into); if (found && f.cost(found, net) + against(found, out, into) < low) return found;
  return low < Infinity ? best : found;
}
/** The same wire after one or both of its ends went elsewhere, keeping its bends where it can. */
export function stretched(path: P[], a: P, b: P): P[] {
  const pull = (l: P[], to: P): P[] => {
    if (same(l[0], to)) return l; if (l.length < 3) return l; const [p, q] = l, r = [...l]; r[0] = to; r[1] = near(p[1], q[1]) ? [q[0], to[1]] : [to[0], q[1]]; return r;
  };
  let l = pull(path, a); l = pull([...l].reverse(), b).reverse();
  if (!same(l[0], a) || !same(l.at(-1)!, b)) return [a, b];
  return straighten(l);
}
