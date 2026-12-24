/** Faces and edges a person can point at, and what can be said about them. */
export type V3 = [number, number, number];
export type Spot = {
  /** A plane or an axis of the script counts as a flat face or an edge of no part (-1). */
  key: string; kind: "face" | "edge" | "corner"; part: number;
  /** A point on it, and the way it looks (a face) or runs (an edge); up for a corner. */
  p: V3; n: V3;
  /** Triangle corners of a face, or the two ends of each piece of an edge. */
  pts: Float32Array;
  flat: boolean;
};
export type Circle = { mid: V3; r: number; axis: V3; whole: boolean };

export { facts } from "./measure.ts";

const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const dot = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const len = (a: V3) => Math.hypot(...a);
const get = (l: Float32Array, i: number): V3 => [l[i * 3], l[i * 3 + 1], l[i * 3 + 2]];

export function area(pts: Float32Array): number {
  let sum = 0;
  for (let i = 0; i < pts.length / 3; i += 3) sum += len(cross(sub(get(pts, i + 1), get(pts, i)), sub(get(pts, i + 2), get(pts, i)))) / 2;
  return sum;
}
export function run(pts: Float32Array): number {
  let sum = 0;
  for (let i = 0; i < pts.length / 3; i += 2) sum += len(sub(get(pts, i + 1), get(pts, i)));
  return sum;
}

/** The circle or arc that short straight pieces stand for, if they do. */
export function circle(pts: Float32Array): Circle | null {
  const n = pts.length / 3;
  if (n < 12) return null;
  const times = new Map<string, { p: V3; n: number }>();
  for (let i = 0; i < n; i++) { const p = get(pts, i), k = p.map((v) => Math.round(v * 1000) + 0).join(); const t = times.get(k); if (t) t.n++; else times.set(k, { p, n: 1 }); }
  const all = [...times.values()], ends = all.filter((t) => t.n === 1);
  const a = ends[0]?.p ?? all[0].p, l = all.map((t) => t.p);
  // Three points far apart settle the circle; the rest have to agree.
  const b = l.reduce((x, y) => (len(sub(y, a)) > len(sub(x, a)) ? y : x));
  const off = (p: V3) => len(cross(sub(p, a), sub(b, a)));
  const c = l.reduce((x, y) => (off(y) > off(x) ? y : x));
  const ab = sub(b, a), ac = sub(c, a), w = cross(ab, ac), ww = dot(w, w);
  if (ww < 1e-9) return null;
  const u = cross(w, ab), v = cross(ac, w), kc = dot(ac, ac), kb = dot(ab, ab);
  const mid = a.map((x, k) => x + (kc * u[k] + kb * v[k]) / (2 * ww)) as V3, r = len(sub(a, mid)), k = 1 / Math.sqrt(ww);
  if (!l.every((p) => Math.abs(len(sub(p, mid)) - r) < r * 0.01 + 0.005 && Math.abs(dot(sub(p, a), w)) * k < 0.01 + r * 0.002)) return null;
  return { mid, r, axis: w.map((x) => x * k) as V3, whole: !ends.length };
}

/** How many pieces of an edge meet at a point. */
function ends(pts: Float32Array, p: V3): number { let n = 0; for (let i = 0; i < pts.length; i += 3) if (Math.abs(pts[i] - p[0]) + Math.abs(pts[i + 1] - p[1]) + Math.abs(pts[i + 2] - p[2]) < 1e-3) n++; return n; }
/** Points worth catching when measuring. */
export function catches(edges: Float32Array, chains: Uint32Array): { p: V3; kind: "corner" | "middle" | "centre"; /** Only where a curve was cut into straight pieces. */ rim?: boolean }[] {
  const by = new Map<number, number[]>();
  chains.forEach((c, i) => { const l = by.get(c); if (l) l.push(i); else by.set(c, [i]); });
  const out: { p: V3; kind: "corner" | "middle" | "centre"; rim?: boolean }[] = [], seen = new Map<string, number>();
  const put = (p: V3, kind: "corner" | "middle" | "centre", rim = false) => { const k = kind + p.map((v) => Math.round(v * 100) + 0).join(), i = seen.get(k); if (i === undefined) { seen.set(k, out.length); out.push(rim ? { p, kind, rim } : { p, kind }); } else if (!rim) delete out[i].rim; };
  for (const l of by.values()) {
    const pts = new Float32Array(l.length * 6);
    l.forEach((i, j) => pts.set(edges.subarray(i * 6, i * 6 + 6), j * 6));
    const c = circle(pts);
    if (c) put(c.mid, "centre");
    for (let i = 0; i < pts.length / 3; i += 2) {
      const a = get(pts, i), b = get(pts, i + 1);
      if (c && c.whole) { put(a, "corner", true); continue; }
      // Along an arc only its two ends are corners.
      put(a, "corner", !!c && ends(pts, a) > 1); put(b, "corner", !!c && ends(pts, b) > 1);
      if (!c) put([(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2], "middle");
    }
  }
  return out;
}

/** The points of an edge in the order they follow each other, with those that lie on a line left out. From the end nearest `from`. */
export function strung(pts: Float32Array, from: V3, off = 0.03): V3[] {
  const at = new Map<string, { p: V3; to: string[] }>(), key = (p: V3) => p.map((v) => Math.round(v * 1000) + 0).join();
  const node = (p: V3) => { const k = key(p); if (!at.has(k)) at.set(k, { p, to: [] }); return k; };
  for (let i = 0; i + 1 < pts.length / 3; i += 2) { const a = node(get(pts, i)), b = node(get(pts, i + 1)); if (a !== b) { at.get(a)!.to.push(b); at.get(b)!.to.push(a); } }
  const ends = [...at].filter(([, n]) => n.to.length === 1), near = (l: [string, { p: V3 }][]) => l.reduce((x, y) => (len(sub(y[1].p, from)) < len(sub(x[1].p, from)) ? y : x))[0];
  if (!at.size) return [];
  let k: string | undefined = near(ends.length ? ends : [...at]);
  const out: V3[] = [], first = k, had = new Set<string>();
  while (k && !had.has(k)) { had.add(k); const n: { p: V3; to: string[] } = at.get(k)!; out.push(n.p); k = n.to.find((t) => !had.has(t)); }
  if (!ends.length && at.get(first)!.to.length > 1) out.push(at.get(first)!.p);
  return thinned(out, off);
}
function thinned(l: V3[], off: number): V3[] {
  if (l.length < 3) return l;
  const a = l[0], b = l.at(-1)!, ab = sub(b, a), ll = dot(ab, ab);
  let far = 0, at = 0;
  for (let i = 1; i < l.length - 1; i++) { const p = sub(l[i], a), t = ll ? Math.max(0, Math.min(1, dot(p, ab) / ll)) : 0, d = len(sub(p, [ab[0] * t, ab[1] * t, ab[2] * t])); if (d > far) { far = d; at = i; } }
  return far <= off ? [a, b] : [...thinned(l.slice(0, at + 1), off).slice(0, -1), ...thinned(l.slice(at), off)];
}
