/**
 * Shapes and distances on the board. Every piece of copper is a shape made of a point, a line or a
 * convex outline, thickened by a radius: a via, a track and a pad with round corners. That way one
 * distance answers every question. Millimetres, x right, y up, as seen from the front.
 */
import type { P } from "../types.ts";

export type { P };
export type Shape = { pts: P[]; r: number };
/** Left, bottom, right, top. */
export type Box = [number, number, number, number];

export const dist = (a: P, b: P) => Math.hypot(a[0] - b[0], a[1] - b[1]);
export const same = (a: P, b: P, e = 1e-4) => Math.abs(a[0] - b[0]) < e && Math.abs(a[1] - b[1]) < e;
export const add = (a: P, b: P): P => [a[0] + b[0], a[1] + b[1]];
export const sub = (a: P, b: P): P => [a[0] - b[0], a[1] - b[1]];
/** To a millionth of a millimetre, so sums do not leave dust in the saved file. */
export const tidy = (n: number) => { const v = Math.round(n * 1e6) / 1e6; return v === 0 ? 0 : v; };
export const clean = (p: P): P => [tidy(p[0]), tidy(p[1])];
export const spin = (p: P, deg: number): P => {
  const t = ((deg % 360) + 360) % 360;
  if (t === 0) return [p[0], p[1]];
  if (t === 90) return [-p[1], p[0]];
  if (t === 180) return [-p[0], -p[1]];
  if (t === 270) return [p[1], -p[0]];
  const a = (t * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a);
  return [p[0] * c - p[1] * s, p[0] * s + p[1] * c];
};
/** Between 0 and 360. */
export const angle = (deg: number) => tidy(((deg % 360) + 360) % 360);

export const boxOf = (pts: readonly P[], r = 0): Box => {
  let a = Infinity, b = Infinity, c = -Infinity, d = -Infinity;
  for (const [x, y] of pts) { if (x < a) a = x; if (y < b) b = y; if (x > c) c = x; if (y > d) d = y; }
  return [a - r, b - r, c + r, d + r];
};
export const join = (boxes: Box[]): Box | null => boxes.length ? [Math.min(...boxes.map((b) => b[0])), Math.min(...boxes.map((b) => b[1])), Math.max(...boxes.map((b) => b[2])), Math.max(...boxes.map((b) => b[3]))] : null;
export const meet = (a: Box, b: Box, by = 0) => a[0] <= b[2] + by && b[0] <= a[2] + by && a[1] <= b[3] + by && b[1] <= a[3] + by;
export const holds = (a: Box, b: Box) => a[0] <= b[0] && a[1] <= b[1] && a[2] >= b[2] && a[3] >= b[3];
export const mid = (b: Box): P => [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2];

/** The nearest spot on a line from a to b. */
export const nearest = (p: P, a: P, b: P): P => {
  const x = b[0] - a[0], y = b[1] - a[1], l = x * x + y * y;
  const t = l ? Math.max(0, Math.min(1, ((p[0] - a[0]) * x + (p[1] - a[1]) * y) / l)) : 0;
  return [a[0] + x * t, a[1] + y * t];
};
export const toLine = (p: P, a: P, b: P) => {
  const x = b[0] - a[0], y = b[1] - a[1], l = x * x + y * y;
  const t = l ? Math.max(0, Math.min(1, ((p[0] - a[0]) * x + (p[1] - a[1]) * y) / l)) : 0;
  return Math.hypot(p[0] - a[0] - x * t, p[1] - a[1] - y * t);
};
const side = (a: P, b: P, c: P) => (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
export const crosses = (a: P, b: P, c: P, d: P) => side(a, b, c) * side(a, b, d) < 0 && side(c, d, a) * side(c, d, b) < 0;
export const lines = (a: P, b: P, c: P, d: P) => crosses(a, b, c, d) ? 0 : Math.min(toLine(a, c, d), toLine(b, c, d), toLine(c, a, b), toLine(d, a, b));

/** Inside a closed outline of any form. */
export const inside = (p: P, ring: readonly P[]) => {
  let odd = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const a = ring[i], b = ring[j];
    if (a[1] > p[1] !== b[1] > p[1] && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0]) odd = !odd;
  }
  return odd;
};
/** How far apart two shapes are; 0 or less when they touch. */
export function gap(a: Shape, b: Shape): number {
  const A = a.pts, B = b.pts, n = A.length, m = B.length, r = a.r + b.r;
  if (n === 1 && m === 1) return dist(A[0], B[0]) - r;
  if ((n > 2 && inside(B[0], A)) || (m > 2 && inside(A[0], B))) return -r;
  let best = Infinity;
  for (let i = 0; i < (n > 2 ? n : 1); i++) for (let j = 0; j < (m > 2 ? m : 1); j++) {
    const d = n === 1 ? toLine(A[0], B[j], B[(j + 1) % m]) : m === 1 ? toLine(B[0], A[i], A[(i + 1) % n]) : lines(A[i], A[(i + 1) % n], B[j], B[(j + 1) % m]);
    if (d < best) best = d;
    if (!best) return -r;
  }
  return best - r;
}
export const reaches = (p: P, s: Shape) => gap({ pts: [p], r: 0 }, s);
export const area = (ring: readonly P[]) => { let s = 0; for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) s += ring[j][0] * ring[i][1] - ring[i][0] * ring[j][1]; return s / 2; };
export const length = (path: readonly P[]) => { let s = 0; for (let i = 1; i < path.length; i++) s += dist(path[i - 1], path[i]); return s; };

/** Without points that repeat or lie on the way between their neighbours. */
export function simple(path: readonly P[]): P[] {
  const out: P[] = [];
  for (const p of path) {
    if (out.length && same(out[out.length - 1], p)) continue;
    while (out.length > 1) {
      const a = out[out.length - 2], b = out[out.length - 1], l = dist(a, p);
      if (toLine(b, a, p) > 1e-5 || dist(a, b) > l + 1e-5) break;
      out.pop();
    }
    out.push(p);
  }
  return out;
}
/** Whether a line runs level, upright or at 45 degrees. */
export const straight = (a: P, b: P, e = 1e-4) => { const x = Math.abs(a[0] - b[0]), y = Math.abs(a[1] - b[1]); return x < e || y < e || Math.abs(x - y) < e; };
/** From a to b in level, upright and 45 degree lines: the slanted part first, or last. */
export function elbow(a: P, b: P, slant: boolean): P[] {
  if (same(a, b)) return [a];
  if (straight(a, b)) return [a, b];
  const x = b[0] - a[0], y = b[1] - a[1], d = Math.min(Math.abs(x), Math.abs(y)), s: P = [Math.sign(x) * d, Math.sign(y) * d];
  return [a, clean(slant ? add(a, s) : sub(b, s)), b];
}
/** Where two endless lines cross, each given by a point and a direction. */
export function cross(p: P, u: P, q: P, v: P): P | null {
  const d = u[0] * v[1] - u[1] * v[0];
  if (Math.abs(d) < 1e-9) return null;
  const t = ((q[0] - p[0]) * v[1] - (q[1] - p[1]) * v[0]) / d;
  return [p[0] + u[0] * t, p[1] + u[1] * t];
}
/** The spot on the eight directions from a that is nearest to p. */
export const held = (a: P, p: P): P => {
  const d = sub(p, a), t = Math.round(Math.atan2(d[1], d[0]) / (Math.PI / 4)) * 45, u = spin([1, 0], t), l = d[0] * u[0] + d[1] * u[1];
  return clean([a[0] + u[0] * l, a[1] + u[1] * l]);
};

export const rectangle = ([a, b, c, d]: Box, corner = 0): P[] => {
  const r = Math.max(0, Math.min(corner, (c - a) / 2, (d - b) / 2));
  if (r < 1e-6) return [[a, b], [c, b], [c, d], [a, d]].map((p) => clean(p as P));
  const n = 8, out: P[] = [];
  for (const [x, y, from] of [[c - r, b + r, 270], [c - r, d - r, 0], [a + r, d - r, 90], [a + r, b + r, 180]])
    for (let i = 0; i <= n; i++) { const p = clean(add([x, y], spin([r, 0], from + (90 * i) / n))); if (!out.length || !same(out[out.length - 1], p)) out.push(p); }
  if (same(out[0], out[out.length - 1])) out.pop();
  return out;
};
export const circle = (c: P, across: number, n = 48): P[] => Array.from({ length: n }, (_, i) => clean(add(c, spin([across / 2, 0], (360 * i) / n))));
/** The middle and width of a ring that is round, or null. */
export function round(ring: readonly P[]): { at: P; across: number } | null {
  if (ring.length < 24) return null;
  const at = mid(boxOf(ring)), r = dist(at, ring[0]);
  return ring.every((p) => Math.abs(dist(at, p) - r) < 1e-3 + r * 1e-3) ? { at: clean(at), across: tidy(r * 2) } : null;
}
/** The size and corner radius of a ring that is a level rectangle, or null. */
export function squared(ring: readonly P[]): { box: Box; corner: number } | null {
  if (ring.length < 4) return null;
  const b = boxOf(ring);
  let corner = 0;
  if (ring.length > 4) { const low = ring.filter((p) => Math.abs(p[1] - b[1]) < 1e-4); if (!low.length) return null; corner = tidy(Math.min(...low.map((p) => p[0])) - b[0]); }
  const like = rectangle(b, corner);
  return like.length === ring.length && ring.every((p) => like.some((q) => same(p, q, 2e-3))) ? { box: b, corner } : null;
}

export const MIL = 0.0254;
export type Unit = "mm" | "mil";
/** A length as people read it, without its unit. */
export const show = (mm: number, unit: Unit, places = unit === "mm" ? 3 : 1) => String(+(unit === "mm" ? mm : mm / MIL).toFixed(places) + 0);
/** What someone typed, in millimetres: "0.3", "12 mil", "0.1in". NaN when it is not a length. */
export function read(text: string, unit: Unit): number {
  const m = text.trim().replace(",", ".").match(/^([-+]?\d*\.?\d+)\s*(mm|mils?|th|in|"|um|µm)?$/i);
  if (!m) return NaN;
  const u = (m[2] ?? unit).toLowerCase(), by = u === "mm" ? 1 : u === "in" || u === '"' ? 25.4 : u === "um" || u === "µm" ? 0.001 : MIL;
  return tidy(+m[1] * by);
}
