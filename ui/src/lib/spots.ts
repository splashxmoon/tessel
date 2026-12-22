/** Faces and edges a person can point at, and what can be said about them. */
export type V3 = [number, number, number];
export type Spot = {
  key: string; kind: "face" | "edge"; part: number;
  /** A point on it, and the way it looks (a face) or runs (an edge). */
  p: V3; n: V3;
  /** Triangle corners of a face, or the two ends of each piece of an edge. */
  pts: Float32Array;
  flat: boolean;
};
export type Circle = { mid: V3; r: number; axis: V3; whole: boolean };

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

/** Points worth catching when measuring. */
export function catches(edges: Float32Array, chains: Uint32Array): { p: V3; kind: "corner" | "middle" | "centre" }[] {
  const by = new Map<number, number[]>();
  chains.forEach((c, i) => { const l = by.get(c); if (l) l.push(i); else by.set(c, [i]); });
  const out: { p: V3; kind: "corner" | "middle" | "centre" }[] = [], seen = new Set<string>();
  const put = (p: V3, kind: "corner" | "middle" | "centre") => { const k = kind + p.map((v) => Math.round(v * 100) + 0).join(); if (!seen.has(k)) { seen.add(k); out.push({ p, kind }); } };
  for (const l of by.values()) {
    const pts = new Float32Array(l.length * 6);
    l.forEach((i, j) => pts.set(edges.subarray(i * 6, i * 6 + 6), j * 6));
    const c = circle(pts);
    if (c) put(c.mid, "centre");
    for (let i = 0; i < pts.length / 3; i += 2) {
      const a = get(pts, i), b = get(pts, i + 1);
      if (c && c.whole) { put(a, "corner"); continue; }
      put(a, "corner"); put(b, "corner");
      if (!c) put([(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2], "middle");
    }
  }
  return out;
}

/** What to say about the chosen faces and edges. */
export function facts(l: Spot[]): { label: string; value: number; unit: "mm" | "mm²" | "°" }[] {
  const out: { label: string; value: number; unit: "mm" | "mm²" | "°" }[] = [];
  if (l.length === 1) {
    const s = l[0];
    if (s.kind === "face") return [{ label: "Area", value: area(s.pts), unit: "mm²" }];
    const c = circle(s.pts);
    return [{ label: "Length", value: run(s.pts), unit: "mm" }, ...(c ? [{ label: "Diameter", value: c.r * 2, unit: "mm" as const }] : [])];
  }
  if (l.every((s) => s.kind === "edge")) out.push({ label: "Length", value: l.reduce((n, s) => n + run(s.pts), 0), unit: "mm" });
  else if (l.every((s) => s.kind === "face")) out.push({ label: "Area", value: l.reduce((n, s) => n + area(s.pts), 0), unit: "mm²" });
  if (l.length === 2 && l.every((s) => s.kind === "face" && s.flat)) {
    const [a, b] = l, c = Math.max(-1, Math.min(1, dot(a.n, b.n)));
    if (Math.abs(c) > 0.9999) out.push({ label: "Apart", value: Math.abs(dot(sub(b.p, a.p), a.n)), unit: "mm" });
    else out.push({ label: "Angle", value: 180 - (Math.acos(c) * 180) / Math.PI, unit: "°" });
  }
  return out;
}
