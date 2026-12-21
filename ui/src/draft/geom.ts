/** Exact 2D drafting geometry. Millimetres, radians, y up. Nothing here changes its input. */
export type P = [number, number];
type Base = { id: number; layer: string; /** null: the layer's */ color: string | null; ltype: string | null; lw: number | null };
export type Shape =
  | { t: "line"; a: P; b: P }
  | { t: "xline"; a: P; b: P }
  | { t: "circle"; c: P; r: number }
  | { t: "arc"; c: P; r: number; s: number; e: number }
  | { t: "ellipse"; c: P; major: P; ratio: number; s: number; e: number }
  | { t: "pline"; pts: P[]; bulge: number[]; closed: boolean }
  | { t: "spline"; pts: P[]; closed: boolean }
  | { t: "point"; at: P }
  | { t: "text"; at: P; h: number; rot: number; text: string }
  | { t: "leader"; pts: P[]; text: string; h: number }
  | { t: "dim"; kind: "linear" | "aligned" | "radius" | "diameter" | "angular"; a: P; b: P; c?: P; at: P; h: number; text?: string }
  | { t: "hatch"; loops: P[][]; pattern: string; scale: number; angle: number }
  | { t: "insert"; name: string; at: P; scale: number; rot: number; flip: boolean };
export type Ent = Base & Shape;
export type Seg = { k: "l"; a: P; b: P } | { k: "a"; c: P; r: number; s: number; sweep: number };
export type Box = [number, number, number, number];
export type Blocks = Record<string, { base: P; ents: Ent[] }>;

export const EPS = 1e-7;
export const TAU = Math.PI * 2;
export const add = (a: P, b: P): P => [a[0] + b[0], a[1] + b[1]];
export const sub = (a: P, b: P): P => [a[0] - b[0], a[1] - b[1]];
export const mul = (a: P, k: number): P => [a[0] * k, a[1] * k];
export const dot = (a: P, b: P) => a[0] * b[0] + a[1] * b[1];
export const cross = (a: P, b: P) => a[0] * b[1] - a[1] * b[0];
export const len = (a: P) => Math.hypot(a[0], a[1]);
export const dist = (a: P, b: P) => Math.hypot(a[0] - b[0], a[1] - b[1]);
export const unit = (a: P): P => { const l = len(a); return l > 1e-12 ? [a[0] / l, a[1] / l] : [1, 0]; };
export const left = (a: P): P => [-a[1], a[0]];
export const mid = (a: P, b: P): P => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
export const angle = (a: P, b: P) => Math.atan2(b[1] - a[1], b[0] - a[0]);
export const polar = (c: P, a: number, r: number): P => [c[0] + r * Math.cos(a), c[1] + r * Math.sin(a)];
export const norm = (a: number) => ((a % TAU) + TAU) % TAU;
export const same = (a: P, b: P, e = 1e-6) => Math.abs(a[0] - b[0]) < e && Math.abs(a[1] - b[1]) < e;
/** Angle from s to e, going counter-clockwise, in (0, 2π]. */
export const turn = (s: number, e: number) => { const d = norm(e - s); return d < 1e-9 ? TAU : d; };

// ---- Curves as runs of lines and arcs ----

function bulgeSeg(a: P, b: P, g: number): Seg {
  if (Math.abs(g) < 1e-9) return { k: "l", a, b };
  const sweep = 4 * Math.atan(g), d = dist(a, b);
  const r = d / 2 / Math.sin(Math.abs(sweep) / 2);
  const h = d / 2 / Math.tan(sweep / 2);
  const c = add(mid(a, b), mul(left(unit(sub(b, a))), h));
  return { k: "a", c, r, s: angle(c, a), sweep };
}
export const segAt = (s: Seg, t: number): P => (s.k === "l" ? [s.a[0] + (s.b[0] - s.a[0]) * t, s.a[1] + (s.b[1] - s.a[1]) * t] : polar(s.c, s.s + s.sweep * t, s.r));
export const segLen = (s: Seg) => (s.k === "l" ? dist(s.a, s.b) : Math.abs(s.sweep) * s.r);
const ELL = 96;
export function ellipseAt(e: Extract<Shape, { t: "ellipse" }>, a: number): P {
  const m = e.major, n: P = [-m[1] * e.ratio, m[0] * e.ratio];
  return [e.c[0] + m[0] * Math.cos(a) + n[0] * Math.sin(a), e.c[1] + m[1] * Math.cos(a) + n[1] * Math.sin(a)];
}
/** A smooth curve through its points (centripetal-free Catmull-Rom). */
function splinePts(pts: P[], closed: boolean): P[] {
  if (pts.length < 3) return pts;
  const n = pts.length, out: P[] = [], g = (i: number): P => closed ? pts[(i + n) % n] : i < 0 ? sub(mul(pts[0], 2), pts[1]) : i >= n ? sub(mul(pts[n - 1], 2), pts[n - 2]) : pts[i];
  for (let i = 0; i < (closed ? n : n - 1); i++) {
    const [a, b, c, d] = [g(i - 1), g(i), g(i + 1), g(i + 2)];
    for (let k = 0; k < 16; k++) {
      const t = k / 16, f = (j: 0 | 1) => 0.5 * (2 * b[j] + (c[j] - a[j]) * t + (2 * a[j] - 5 * b[j] + 4 * c[j] - d[j]) * t * t + (3 * b[j] - a[j] - 3 * c[j] + d[j]) * t ** 3);
      out.push([f(0), f(1)]);
    }
  }
  out.push(closed ? pts[0] : pts[n - 1]);
  return out;
}
const lines = (p: P[]): Seg[] => p.slice(1).map((b, i) => ({ k: "l", a: p[i], b }));

/** The curve of an entity, start to end. Empty for things that are not curves. */
export function segs(e: Shape): Seg[] {
  switch (e.t) {
    case "line": return [{ k: "l", a: e.a, b: e.b }];
    case "xline": { const d = mul(unit(sub(e.b, e.a)), 1e6); return [{ k: "l", a: sub(e.a, d), b: add(e.a, d) }]; }
    case "circle": return [{ k: "a", c: e.c, r: e.r, s: 0, sweep: TAU }];
    case "arc": return [{ k: "a", c: e.c, r: e.r, s: e.s, sweep: turn(e.s, e.e) }];
    case "ellipse": { const w = turn(e.s, e.e); return lines(Array.from({ length: ELL + 1 }, (_, i) => ellipseAt(e, e.s + (w * i) / ELL))); }
    case "pline": { const n = e.pts.length; return Array.from({ length: e.closed ? n : n - 1 }, (_, i) => bulgeSeg(e.pts[i], e.pts[(i + 1) % n], e.bulge[i] ?? 0)).filter((s) => segLen(s) > 1e-9); }
    case "spline": return lines(splinePts(e.pts, e.closed));
    case "leader": return lines(e.pts);
    default: return [];
  }
}
export const isClosed = (e: Shape) => e.t === "circle" || (e.t === "ellipse" && turn(e.s, e.e) > TAU - 1e-6) || ((e.t === "pline" || e.t === "spline") && e.closed);
export const isCurve = (e: Shape) => segs(e).length > 0 && e.t !== "leader";

/** Points along a segment, close enough to look and cut round. */
export function flatSeg(s: Seg, tol = 0.02): P[] {
  if (s.k === "l") return [s.a, s.b];
  const step = 2 * Math.acos(Math.max(0.5, 1 - tol / Math.max(s.r, tol * 2)));
  const n = Math.min(720, Math.max(2, Math.ceil(Math.abs(s.sweep) / step)));
  return Array.from({ length: n + 1 }, (_, i) => segAt(s, i / n));
}
export function flatten(e: Shape, tol?: number): P[] {
  const out: P[] = [];
  for (const s of segs(e)) for (const p of flatSeg(s, tol)) if (!out.length || !same(out[out.length - 1], p, 1e-9)) out.push(p);
  return out;
}
export const length = (e: Shape) => segs(e).reduce((n, s) => n + segLen(s), 0);
export const ringArea = (p: P[]) => p.reduce((n, a, i) => n + cross(a, p[(i + 1) % p.length]), 0) / 2;
export function area(e: Shape): number {
  if (e.t === "circle") return Math.PI * e.r * e.r;
  if (e.t === "ellipse" && isClosed(e)) return Math.PI * dot(e.major, e.major) * e.ratio;
  if (e.t === "hatch") return Math.abs(e.loops.reduce((n, l, i) => n + (i ? -1 : 1) * Math.abs(ringArea(l)), 0));
  // Straight part plus the circular caps on its arcs.
  const s = segs(e);
  if (s.length < 1) return 0;
  const caps = s.reduce((n, g) => n + (g.k === "a" ? (g.r * g.r * (g.sweep - Math.sin(g.sweep))) / 2 : 0), 0);
  return Math.abs(ringArea(s.map((g) => segAt(g, 0)).concat(isClosed(e) ? [] : [segAt(s[s.length - 1], 1)])) + caps);
}

// ---- Meeting and nearest points ----

/** Where a segment passes through p: 0 to 1, or null. */
function where(s: Seg, p: P, tol: number, whole: boolean): number | null {
  if (s.k === "l") {
    const d = sub(s.b, s.a), l = dot(d, d);
    if (l < 1e-18) return null;
    const t = dot(sub(p, s.a), d) / l, m = tol / Math.sqrt(l);
    return whole || (t > -m && t < 1 + m) ? t : null;
  }
  const a = angle(s.c, p), d = s.sweep > 0 ? norm(a - s.s) : norm(s.s - a), w = Math.abs(s.sweep), m = tol / s.r;
  if (d <= w + m) return Math.min(1, d / w);
  return TAU - d < m ? 0 : whole ? d / w : null;
}
/** Where two segments meet. `wx`, `wy` treat them as endless line or full circle. */
export function meet(x: Seg, y: Seg, wx = false, wy = false): P[] {
  let out: P[] = [];
  if (x.k === "l" && y.k === "l") {
    const r = sub(x.b, x.a), s = sub(y.b, y.a), d = cross(r, s);
    if (Math.abs(d) > 1e-12 * Math.max(1, len(r) * len(s))) out = [add(x.a, mul(r, cross(sub(y.a, x.a), s) / d))];
  } else if (x.k === "a" && y.k === "a") {
    const d = dist(x.c, y.c);
    if (d > 1e-9 && d <= x.r + y.r + 1e-7 && d >= Math.abs(x.r - y.r) - 1e-7) {
      const a = (x.r ** 2 - y.r ** 2 + d * d) / (2 * d), h = Math.sqrt(Math.max(0, x.r ** 2 - a * a)), u = unit(sub(y.c, x.c)), m = add(x.c, mul(u, a));
      out = h < 1e-6 ? [m] : [add(m, mul(left(u), h)), sub(m, mul(left(u), h))];
    }
  } else {
    const [l, c] = (x.k === "l" ? [x, y] : [y, x]) as [Extract<Seg, { k: "l" }>, Extract<Seg, { k: "a" }>];
    const u = unit(sub(l.b, l.a)), t = dot(sub(c.c, l.a), u), f = add(l.a, mul(u, t)), g = dist(f, c.c);
    if (g <= c.r + 1e-7) { const h = Math.sqrt(Math.max(0, c.r ** 2 - g * g)); out = h < 1e-5 ? [f] : [add(f, mul(u, h)), sub(f, mul(u, h))]; }
  }
  return out.filter((p) => where(x, p, 1e-6, wx) !== null && where(y, p, 1e-6, wy) !== null);
}
export function boxOf(p: P[]): Box {
  const b: Box = [Infinity, Infinity, -Infinity, -Infinity];
  for (const q of p) { b[0] = Math.min(b[0], q[0]); b[1] = Math.min(b[1], q[1]); b[2] = Math.max(b[2], q[0]); b[3] = Math.max(b[3], q[1]); }
  return b;
}
export const boxHit = (a: Box, b: Box, m = 0) => a[0] <= b[2] + m && b[0] <= a[2] + m && a[1] <= b[3] + m && b[1] <= a[3] + m;
export function intersect(a: Shape, b: Shape): P[] {
  const out: P[] = [], B = segs(b).map((s) => [s, segBox(s)] as const);
  for (const x of segs(a)) { const bx = segBox(x); for (const [y, by] of B) if (boxHit(bx, by, 1e-6)) for (const p of meet(x, y)) if (!out.some((q) => same(p, q))) out.push(p); }
  return out;
}
const segBox = (s: Seg): Box => (s.k === "l" ? boxOf([s.a, s.b]) : [s.c[0] - s.r, s.c[1] - s.r, s.c[0] + s.r, s.c[1] + s.r]);
export function nearSeg(s: Seg, p: P): { p: P; t: number; d: number } {
  let t: number;
  if (s.k === "l") { const d = sub(s.b, s.a); t = Math.max(0, Math.min(1, dot(sub(p, s.a), d) / Math.max(dot(d, d), 1e-18))); }
  else { t = where(s, p, 1e-9, false) ?? (dist(p, segAt(s, 0)) < dist(p, segAt(s, 1)) ? 0 : 1); }
  const q = segAt(s, t);
  return { p: q, t, d: dist(p, q) };
}
/** The nearest point on an entity, and how far along it is (segment number plus fraction). */
export function nearest(e: Shape, p: P): { p: P; t: number; d: number } {
  let best = { p, t: 0, d: Infinity };
  segs(e).forEach((s, i) => { const n = nearSeg(s, p); if (n.d < best.d) best = { p: n.p, t: i + n.t, d: n.d }; });
  return best;
}
export const inside = (p: P, ring: P[]) => {
  let c = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const [a, b] = [ring[i], ring[j]];
    if (a[1] > p[1] !== b[1] > p[1] && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0]) c = !c;
  }
  return c;
};

// ---- Moving things ----

/** Turn, scale and maybe flip about the origin, then shift. */
export type Move = { a: number; b: number; x: number; y: number; flip: boolean };
export const shift = (d: P): Move => ({ a: 1, b: 0, x: d[0], y: d[1], flip: false });
export const spin = (c: P, r: number, k = 1): Move => { const a = Math.cos(r) * k, b = Math.sin(r) * k; return { a, b, x: c[0] - a * c[0] + b * c[1], y: c[1] - b * c[0] - a * c[1], flip: false }; };
export const mirror = (p: P, q: P): Move => { const r = 2 * angle(p, q), a = Math.cos(r), b = Math.sin(r); return { a, b, x: p[0] - (a * p[0] + b * p[1]), y: p[1] - (b * p[0] - a * p[1]), flip: true }; };
export const go = (m: Move, p: P): P => { const y = m.flip ? -p[1] : p[1]; return [m.a * p[0] - m.b * y + m.x, m.b * p[0] + m.a * y + m.y]; };
export function move<T extends Shape>(e: T, m: Move): T {
  const k = Math.hypot(m.a, m.b), r = Math.atan2(m.b, m.a), f = (p: P) => go(m, p), rot = (a: number) => (m.flip ? r - a : r + a);
  const x = e as Shape;
  const n = ((): Shape => {
    switch (x.t) {
      case "line": case "xline": return { ...x, a: f(x.a), b: f(x.b) };
      case "circle": return { ...x, c: f(x.c), r: x.r * k };
      case "arc": return { ...x, c: f(x.c), r: x.r * k, s: norm(rot(m.flip ? x.e : x.s)), e: norm(rot(m.flip ? x.s : x.e)) };
      case "ellipse": return { ...x, c: f(x.c), major: sub(f(add(x.c, x.major)), f(x.c)), s: m.flip ? norm(-x.e) : x.s, e: m.flip ? norm(-x.s) || TAU : x.e };
      case "pline": return { ...x, pts: x.pts.map(f), bulge: m.flip ? x.bulge.map((b) => -b) : x.bulge };
      case "spline": return { ...x, pts: x.pts.map(f) };
      case "leader": return { ...x, pts: x.pts.map(f), h: x.h * k };
      case "point": return { ...x, at: f(x.at) };
      // Mirrored text stays readable, as with MIRRTEXT 0.
      case "text": return { ...x, at: f(x.at), h: x.h * k, rot: m.flip ? x.rot : norm(x.rot + r) };
      case "dim": return { ...x, a: f(x.a), b: f(x.b), c: x.c && f(x.c), at: f(x.at) };
      case "hatch": return { ...x, loops: x.loops.map((l) => l.map(f)), scale: x.scale * k, angle: rot(x.angle) };
      case "insert": return { ...x, at: f(x.at), scale: x.scale * k, rot: norm(rot(x.rot)), flip: x.flip !== m.flip };
    }
  })();
  return n as T;
}
/** What a block reference shows, in place. */
export function unpack(e: Extract<Ent, { t: "insert" }>, blocks: Blocks): Ent[] {
  const b = blocks[e.name];
  if (!b) return [];
  const a = Math.cos(e.rot) * e.scale, s = Math.sin(e.rot) * e.scale, o = go({ a, b: s, x: 0, y: 0, flip: e.flip }, b.base);
  const m: Move = { a, b: s, x: e.at[0] - o[0], y: e.at[1] - o[1], flip: e.flip };
  return b.ents.map((x) => ({ ...move(x, m), color: x.color ?? e.color, layer: x.layer === "0" ? e.layer : x.layer }));
}

/** Points that can be dragged to change an entity. */
export function grips(e: Shape): P[] {
  switch (e.t) {
    case "line": return [e.a, mid(e.a, e.b), e.b];
    case "xline": return [e.a, e.b];
    case "circle": return [e.c, ...[0, 1, 2, 3].map((i) => polar(e.c, (i * Math.PI) / 2, e.r))];
    case "arc": return [polar(e.c, e.s, e.r), polar(e.c, e.s + turn(e.s, e.e) / 2, e.r), polar(e.c, e.e, e.r), e.c];
    case "ellipse": return [e.c, ellipseAt(e, 0), ellipseAt(e, Math.PI / 2), ellipseAt(e, Math.PI), ellipseAt(e, 1.5 * Math.PI)];
    case "pline": return [...e.pts, ...segs(e).map((s) => segAt(s, 0.5))];
    case "spline": case "leader": return e.pts;
    case "point": case "text": case "insert": return [e.at];
    case "dim": return [e.a, e.b, e.at, ...(e.c ? [e.c] : [])];
    case "hatch": return [];
  }
}
export function dragGrip<T extends Shape>(e: T, i: number, to: P): T {
  const x = e as Shape;
  const set = (pts: P[], k: number) => pts.map((p, j) => (j === k ? to : p));
  const n = ((): Shape => {
    switch (x.t) {
      case "line": return i === 1 ? move(x, shift(sub(to, mid(x.a, x.b)))) : i === 0 ? { ...x, a: to } : { ...x, b: to };
      case "xline": return i ? { ...x, b: to } : { ...x, a: to, b: add(to, sub(x.b, x.a)) };
      case "circle": return i ? { ...x, r: Math.max(1e-6, dist(x.c, to)) } : { ...x, c: to };
      case "arc": {
        if (i === 3) return { ...x, c: to };
        const p = grips(x).slice(0, 3); p[i] = to;
        return arc3(p[0], p[1], p[2]) ?? x;
      }
      case "ellipse": return i === 0 ? { ...x, c: to } : i % 2 ? { ...x, major: mul(sub(to, x.c), i === 1 ? 1 : -1), ratio: Math.min(1e3, (x.ratio * len(x.major)) / Math.max(1e-6, dist(to, x.c))) } : { ...x, ratio: dist(to, x.c) / len(x.major) };
      case "pline": {
        if (i < x.pts.length) return { ...x, pts: set(x.pts, i) };
        const k = i - x.pts.length, j = (k + 1) % x.pts.length, d = sub(to, segAt(segs(x)[k], 0.5));
        return { ...x, pts: x.pts.map((p, q) => (q === k || q === j ? add(p, d) : p)) };
      }
      case "spline": case "leader": return { ...x, pts: set(x.pts, i) };
      case "point": case "text": case "insert": return { ...x, at: to };
      case "dim": return i === 0 ? { ...x, a: to } : i === 1 ? { ...x, b: to } : i === 2 ? { ...x, at: to } : { ...x, c: to };
      case "hatch": return x;
    }
  })();
  return n as T;
}
export function arc3(a: P, b: P, c: P): Extract<Shape, { t: "arc" }> | null {
  const d = 2 * cross(sub(b, a), sub(c, a));
  if (Math.abs(d) < 1e-9) return null;
  const B = sub(b, a), C = sub(c, a), bb = dot(B, B), cc = dot(C, C);
  const o: P = [a[0] + (C[1] * bb - B[1] * cc) / d, a[1] + (B[0] * cc - C[0] * bb) / d];
  const [s, e] = d > 0 ? [angle(o, a), angle(o, c)] : [angle(o, c), angle(o, a)];
  return { t: "arc", c: o, r: dist(o, a), s: norm(s), e: norm(e) };
}

// ---- Cutting ----

/** The piece of a curve between two positions, as the simplest entity. Positions may pass the end of a closed curve. */
export function piece(e: Shape, from: number, to: number): Shape | null {
  const S = segs(e), n = S.length;
  if (to - from < 1e-9) return null;
  if (e.t === "line") return { t: "line", a: segAt(S[0], from), b: segAt(S[0], to) };
  if (S.length === 1 && S[0].k === "a" && e.t !== "pline") { const a = S[0]; return { t: "arc", c: a.c, r: a.r, s: norm(a.s + a.sweep * from), e: norm(a.s + a.sweep * to) }; }
  if (e.t === "ellipse") { const w = turn(e.s, e.e) / n; return { ...e, s: norm(e.s + from * w), e: norm(e.s + to * w) }; }
  const pts: P[] = [], bulge: number[] = [];
  for (let i = Math.floor(from + 1e-9); i < to - 1e-9; i++) {
    const s = S[((i % n) + n) % n], a = Math.max(0, from - i), b = Math.min(1, to - i);
    if (b - a < 1e-9) continue;
    pts.push(segAt(s, a));
    bulge.push(s.k === "a" ? Math.tan((s.sweep * (b - a)) / 4) : 0);
    if (i + 1 >= to - 1e-9) pts.push(segAt(s, b));
  }
  return pts.length > 1 ? { t: "pline", pts, bulge, closed: false } : null;
}
function cuts(e: Shape, others: Shape[]): number[] {
  const n = segs(e).length, closed = isClosed(e), out: number[] = [];
  for (const o of others) for (const p of intersect(e, o)) {
    const t = nearest(e, p).t;
    if (!closed && (t < 1e-7 || t > n - 1e-7)) continue;
    if (!out.some((x) => Math.abs(x - t) < 1e-7)) out.push(t);
  }
  return out.sort((a, b) => a - b);
}
/** Remove the piece under the pick, between the edges either side. Null when nothing crosses it. */
export function trim(e: Shape, pick: P, others: Shape[]): Shape[] | null {
  const n = segs(e).length, T = cuts(e, others), at = nearest(e, pick).t;
  if (isClosed(e)) {
    if (T.length < 2) return null;
    const lo = [...T].reverse().find((t) => t <= at) ?? T[T.length - 1] - n, hi = T.find((t) => t > at) ?? T[0] + n;
    const k = piece(e, hi, lo + n);
    return k ? [k] : [];
  }
  if (!T.length) return null;
  const lo = [...T].reverse().find((t) => t <= at), hi = T.find((t) => t > at);
  return [lo === undefined ? null : piece(e, 0, lo), hi === undefined ? null : piece(e, hi, n)].filter((x): x is Shape => !!x);
}
export function breakAt(e: Shape, p: P, q: P): Shape[] {
  const n = segs(e).length;
  let a = nearest(e, p).t, b = nearest(e, q).t;
  if (isClosed(e)) { if (Math.abs(a - b) < 1e-9) return [e]; const k = piece(e, b, a > b ? a : a + n); return k ? [k] : []; }
  if (a > b) [a, b] = [b, a];
  return [piece(e, 0, a), piece(e, b, n)].filter((x): x is Shape => !!x);
}
/** Lengthen the end nearest the pick until it meets something. */
export function extend(e: Shape, pick: P, others: Shape[]): Shape | null {
  if (isClosed(e) || !["line", "arc", "pline"].includes(e.t)) return null;
  const S = segs(e), n = S.length, end = nearest(e, pick).t > n / 2, s = end ? S[n - 1] : S[0], tip = segAt(s, end ? 1 : 0);
  let best: { p: P; d: number } | null = null;
  for (const o of others) for (const y of segs(o)) for (const p of meet(s, y, true)) {
    const d = s.k === "l" ? dot(sub(p, tip), mul(unit(sub(s.b, s.a)), end ? 1 : -1))
      : (end === s.sweep > 0 ? norm(angle(s.c, p) - angle(s.c, tip)) : norm(angle(s.c, tip) - angle(s.c, p))) * s.r;
    if (d > 1e-6 && (!best || d < best.d)) best = { p, d };
  }
  if (!best) return null;
  if (s.k === "a" && best.d / s.r + Math.abs(s.sweep) >= TAU - 1e-6) return null;
  if (e.t === "line") return end ? { ...e, b: best.p } : { ...e, a: best.p };
  if (e.t === "arc") { const a = norm(angle(e.c, best.p)); return end ? { ...e, e: a } : { ...e, s: a }; }
  if (e.t !== "pline") return null;
  const k = end ? e.pts.length - 1 : 0, bulge = [...e.bulge];
  if (s.k === "a") bulge[end ? k - 1 : 0] = Math.tan(((Math.abs(s.sweep) + best.d / s.r) * Math.sign(s.sweep)) / 4);
  return { ...e, bulge, pts: e.pts.map((p, i) => (i === k ? best!.p : p)) };
}

// ---- Offset, fillet, chamfer ----

function shiftSeg(s: Seg, d: number): Seg | null {
  if (s.k === "l") { const n = mul(left(unit(sub(s.b, s.a))), d); return { k: "l", a: add(s.a, n), b: add(s.b, n) }; }
  const r = s.r - d * Math.sign(s.sweep);
  return r > 1e-6 ? { ...s, r } : null;
}
/** A parallel copy at distance d, on the side of `side`. */
export function offset(e: Shape, d: number, side: P): Shape | null {
  if (e.t === "circle") { const r = e.r + (dist(side, e.c) > e.r ? d : -d); return r > 1e-6 ? { ...e, r } : null; }
  if (e.t === "arc") { const r = e.r + (dist(side, e.c) > e.r ? d : -d); return r > 1e-6 ? { ...e, r } : null; }
  const S = segs(e);
  if (!S.length || e.t === "xline" && !S[0]) return null;
  const near = nearest(e, side), i = Math.min(S.length - 1, Math.floor(near.t)), s = S[i];
  // Left of the direction of travel at the nearest point.
  const dir: P = s.k === "l" ? sub(s.b, s.a) : mul(left(sub(near.p, s.c)), Math.sign(s.sweep));
  let k = cross(dir, sub(side, near.p)) > 0 ? d : -d;
  const closed = isClosed(e);
  if (closed) { const ring = flatten(e); k = inside(side, ring) === ringArea(ring) > 0 ? d : -d; }
  if (e.t === "line" || e.t === "xline") { const q = shiftSeg({ k: "l", a: e.a, b: e.b }, k) as Extract<Seg, { k: "l" }>; return { ...e, a: q.a, b: q.b }; }
  // Arcs that vanish are dropped; their neighbours then meet directly.
  const kept = S.map((x) => ({ from: x, to: shiftSeg(x, k) })).filter((x): x is { from: Seg; to: Seg } => !!x.to), n = kept.length;
  if (!n) return null;
  const corner = (x: { from: Seg; to: Seg }, y: { from: Seg; to: Seg }): P => {
    const old = segAt(y.from, 0), a = segAt(x.to, 1), b = segAt(y.to, 0);
    if (same(a, b, 1e-6)) return a;
    const hit = meet(x.to, y.to, true, true).sort((p, q) => dist(p, old) - dist(q, old))[0];
    return hit && dist(hit, old) < Math.abs(k) * 12 ? hit : mid(a, b);
  };
  const pts: P[] = [];
  for (let j = 0; j < n; j++) pts.push(j || closed ? corner(kept[(j - 1 + n) % n], kept[j]) : segAt(kept[0].to, 0));
  if (!closed) pts.push(segAt(kept[n - 1].to, 1));
  const bulge = kept.map(({ to }, j) => {
    if (to.k === "l") return 0;
    const a = angle(to.c, pts[j]), b = angle(to.c, pts[(j + 1) % pts.length]), w = to.sweep > 0 ? norm(b - a) : -norm(a - b);
    return Math.tan(w / 4);
  });
  // A side that came out backwards means the shape has closed up.
  if (kept.every(({ from, to }, j) => to.k === "l" && from.k === "l" && dot(sub(pts[(j + 1) % pts.length], pts[j]), sub(from.b, from.a)) <= 0)) return null;
  return { t: "pline", pts, bulge, closed };
}

type Pick = { e: Shape; p: P };
const single = (e: Shape) => { const s = segs(e); return s.length === 1 ? s[0] : null; };
/** Keep the picked side of a line or arc, ending at q. */
function endAt(e: Shape, pick: P, q: P): Shape {
  if (e.t === "line") { const u = sub(e.b, e.a); return dot(sub(pick, q), u) >= 0 ? { ...e, a: q } : { ...e, b: q }; }
  if (e.t === "arc") { const a = norm(angle(e.c, q)), w = norm(angle(e.c, pick) - e.s) < norm(a - e.s); return w ? { ...e, e: a } : { ...e, s: a }; }
  return e;
}
export function fillet(x: Pick, y: Pick, r: number): { a: Shape; b: Shape; arc: Shape | null } | null {
  const s = single(x.e), t = single(y.e);
  if (!s || !t) return null;
  if (r < 1e-9) {
    const q = meet(s, t, true, true).sort((a, b) => dist(a, x.p) + dist(a, y.p) - dist(b, x.p) - dist(b, y.p))[0];
    return q ? { a: endAt(x.e, x.p, q), b: endAt(y.e, y.p, q), arc: null } : null;
  }
  const both = (g: Seg) => [shiftSeg(g, r), shiftSeg(g, -r)].filter((q): q is Seg => !!q);
  const foot = (g: Seg, c: P): P => (g.k === "l" ? add(g.a, mul(unit(sub(g.b, g.a)), dot(sub(c, g.a), unit(sub(g.b, g.a))))) : polar(g.c, angle(g.c, c), g.r));
  let best: { c: P; p: P; q: P; d: number } | null = null;
  for (const u of both(s)) for (const v of both(t)) for (const c of meet(u, v, true, true)) {
    const p = foot(s, c), q = foot(t, c), d = dist(p, x.p) + dist(q, y.p);
    if (!best || d < best.d) best = { c, p, q, d };
  }
  if (!best || same(best.p, best.q)) return null;
  const a = angle(best.c, best.p), b = angle(best.c, best.q), ccw = norm(b - a) < Math.PI;
  return { a: endAt(x.e, x.p, best.p), b: endAt(y.e, y.p, best.q), arc: { t: "arc", c: best.c, r, s: norm(ccw ? a : b), e: norm(ccw ? b : a) } };
}
export function chamfer(x: Pick, y: Pick, d1: number, d2: number): { a: Shape; b: Shape; line: Shape } | null {
  if (x.e.t !== "line" || y.e.t !== "line") return null;
  const q = meet(segs(x.e)[0], segs(y.e)[0], true, true)[0];
  if (!q) return null;
  const to = (l: { a: P; b: P }, pick: P, d: number) => { const u = unit(sub(l.b, l.a)); return add(q, mul(u, dot(sub(pick, q), u) >= 0 ? d : -d)); };
  const p1 = to(x.e, x.p, d1), p2 = to(y.e, y.p, d2);
  return { a: endAt(x.e, x.p, p1), b: endAt(y.e, y.p, p2), line: { t: "line", a: p1, b: p2 } };
}
/** Round or bevel every straight corner of a polyline. */
export function cornersOf(e: Extract<Shape, { t: "pline" }>, size: number, round: boolean): Shape {
  const n = e.pts.length, pts: P[] = [], bulge: number[] = [];
  for (let i = 0; i < n; i++) {
    const p = e.pts[i], h = (i - 1 + n) % n, j = (i + 1) % n;
    const ends = !e.closed && (i === 0 || i === n - 1), flat = !e.bulge[h] && !e.bulge[i];
    const u = unit(sub(e.pts[h], p)), v = unit(sub(e.pts[j], p)), w = Math.acos(Math.max(-1, Math.min(1, dot(u, v))));
    const d = round ? size / Math.tan(w / 2) : size;
    if (ends || !flat || w > Math.PI - 1e-6 || w < 1e-6 || d > dist(p, e.pts[h]) / (e.closed || h ? 2 : 1) + 1e-9 || d > dist(p, e.pts[j]) / 2 + 1e-9 && (e.closed || j < n - 1) || d > dist(p, e.pts[j])) { pts.push(p); bulge.push(e.bulge[i] ?? 0); continue; }
    pts.push(add(p, mul(u, d)), add(p, mul(v, d)));
    bulge.push(round ? Math.tan((Math.PI - w) / 4) * (cross(u, v) < 0 ? 1 : -1) : 0, 0);
  }
  return { ...e, pts, bulge };
}

// ---- Joining, exploding, boundaries ----

export function join(list: Shape[]): Shape[] {
  const open = list.filter((e) => ["line", "arc", "pline"].includes(e.t) && !isClosed(e)).map((e) => segs(e)), out: Shape[] = list.filter((e) => !["line", "arc", "pline"].includes(e.t) || isClosed(e));
  const back = (s: Seg[]): Seg[] => [...s].reverse().map((g) => (g.k === "l" ? { k: "l", a: g.b, b: g.a } : { ...g, s: g.s + g.sweep, sweep: -g.sweep }));
  while (open.length) {
    let run = open.shift()!;
    for (let more = true; more; ) {
      more = false;
      const tip = segAt(run[run.length - 1], 1), root = segAt(run[0], 0);
      for (let i = 0; i < open.length; i++) {
        const o = open[i], a = segAt(o[0], 0), b = segAt(o[o.length - 1], 1);
        const next = same(a, tip, 1e-4) ? [...run, ...o] : same(b, tip, 1e-4) ? [...run, ...back(o)] : same(b, root, 1e-4) ? [...o, ...run] : same(a, root, 1e-4) ? [...back(o), ...run] : null;
        if (next) { run = next; open.splice(i, 1); more = true; break; }
      }
    }
    const closed = run.length > 1 && same(segAt(run[0], 0), segAt(run[run.length - 1], 1), 1e-4);
    const pts = run.map((s) => segAt(s, 0));
    if (!closed) pts.push(segAt(run[run.length - 1], 1));
    out.push({ t: "pline", pts, bulge: run.map((s) => (s.k === "a" ? Math.tan(s.sweep / 4) : 0)), closed });
  }
  return out;
}
export const loose = (s: Seg): Shape => (s.k === "l" ? { t: "line", a: s.a, b: s.b } : { t: "arc", c: s.c, r: s.r, s: norm(s.sweep > 0 ? s.s : s.s + s.sweep), e: norm(s.sweep > 0 ? s.s + s.sweep : s.s) });

/** The smallest closed area around a point, with the islands inside it. */
export function boundary(at: P, ents: Shape[]): P[][] | null {
  // Cut every edge where another crosses it.
  const raw: [P, P][] = [];
  for (const e of ents) if (e.t !== "xline" && isCurve(e)) { const f = flatten(e, 0.01); for (let i = 1; i < f.length; i++) raw.push([f[i - 1], f[i]]); }
  if (raw.length > 20000) return null;
  const order = raw.map((s) => ({ s, b: boxOf(s) })).sort((x, y) => x.b[0] - y.b[0]), split = order.map(() => [0, 1]);
  for (let i = 0; i < order.length; i++) for (let j = i + 1; j < order.length && order[j].b[0] <= order[i].b[2] + 1e-6; j++) {
    if (!boxHit(order[i].b, order[j].b, 1e-6)) continue;
    const x: Seg = { k: "l", a: order[i].s[0], b: order[i].s[1] }, y: Seg = { k: "l", a: order[j].s[0], b: order[j].s[1] };
    for (const p of meet(x, y)) { split[i].push(nearSeg(x, p).t); split[j].push(nearSeg(y, p).t); }
  }
  const nodes: P[] = [], key = new Map<string, number>(), links: Set<number>[] = [];
  const node = (p: P) => {
    const [x, y] = [Math.round(p[0] * 1e3), Math.round(p[1] * 1e3)];
    for (let i = -1; i <= 1; i++) for (let j = -1; j <= 1; j++) { const k = key.get(`${x + i},${y + j}`); if (k !== undefined && dist(nodes[k], p) < 1.5e-3) return k; }
    key.set(`${x},${y}`, nodes.length); links.push(new Set()); return nodes.push(p) - 1;
  };
  order.forEach(({ s }, i) => {
    const ids = split[i].sort((a, b) => a - b).map((t) => node([s[0][0] + (s[1][0] - s[0][0]) * t, s[0][1] + (s[1][1] - s[0][1]) * t]));
    for (let k = 1; k < ids.length; k++) if (ids[k] !== ids[k - 1]) { links[ids[k]].add(ids[k - 1]); links[ids[k - 1]].add(ids[k]); }
  });
  // Dead ends cannot bound anything.
  const ends = links.map((l, i) => (l.size === 1 ? i : -1)).filter((i) => i >= 0);
  while (ends.length) { const i = ends.pop()!; for (const j of links[i]) { links[j].delete(i); if (links[j].size === 1) ends.push(j); } links[i].clear(); }
  // Walk every face, keeping the face on the left.
  const sorted = links.map((l, i) => [...l].sort((a, b) => angle(nodes[i], nodes[a]) - angle(nodes[i], nodes[b])));
  const done = new Set<string>(), rings: P[][] = [];
  sorted.forEach((l, i) => l.forEach((j) => {
    if (done.has(`${i}>${j}`)) return;
    const ring: P[] = [];
    for (let a = i, b = j; !done.has(`${a}>${b}`); ) { done.add(`${a}>${b}`); ring.push(nodes[a]); const o = sorted[b], k = o[(o.indexOf(a) - 1 + o.length) % o.length]; [a, b] = [b, k]; }
    if (ring.length > 2) rings.push(ring);
  }));
  const face = rings.filter((r) => ringArea(r) > 1e-6 && inside(at, r)).sort((a, b) => ringArea(a) - ringArea(b))[0];
  if (!face) return null;
  // The outsides of separate shapes run clockwise: those within are islands.
  const holes = rings.filter((r) => ringArea(r) < -1e-6 && r.every((p) => inside(p, face)) && !inside(at, r)).map((r) => [...r].reverse());
  return [face, ...holes.filter((h) => !holes.some((g) => g !== h && inside(h[0], g)))];
}
/** Lines (and dots) of a hatch pattern inside its loops. */
export const PATTERNS: Record<string, { a: number; gap: number; dash?: [number, number] }[]> = {
  SOLID: [], ANSI31: [{ a: 45, gap: 3.175 }], ANSI32: [{ a: 45, gap: 9.525 }, { a: 45, gap: 9.525 }], ANSI37: [{ a: 45, gap: 3.175 }, { a: 135, gap: 3.175 }],
  LINE: [{ a: 0, gap: 3.175 }], NET: [{ a: 0, gap: 3.175 }, { a: 90, gap: 3.175 }], HONEY: [{ a: 0, gap: 5.5, dash: [3.2, 6.4] }, { a: 120, gap: 5.5, dash: [3.2, 6.4] }, { a: 60, gap: 5.5, dash: [3.2, 6.4] }],
  DASH: [{ a: 0, gap: 3.175, dash: [3.175, 3.175] }], DOTS: [{ a: 0, gap: 2.2, dash: [0.15, 2.05] }],
};
export function hatchLines(h: Extract<Shape, { t: "hatch" }>): [P, P][] {
  const out: [P, P][] = [];
  (PATTERNS[h.pattern] ?? PATTERNS.ANSI31).forEach((l, n) => {
    const m = spin([0, 0], -((l.a * Math.PI) / 180 + h.angle)), back = spin([0, 0], (l.a * Math.PI) / 180 + h.angle), gap = l.gap * h.scale;
    const loops = h.loops.map((r) => r.map((p) => go(m, p))), b = boxOf(loops.flat());
    if ((b[3] - b[1]) / gap > 4000) return;
    const shiftY = h.pattern === "ANSI32" && n ? gap / 3 : 0;
    for (let i = Math.ceil((b[1] - shiftY) / gap); i * gap + shiftY <= b[3]; i++) {
      const y = i * gap + shiftY + 1e-6, xs: number[] = [];
      for (const r of loops) for (let k = 0; k < r.length; k++) { const [p, q] = [r[k], r[(k + 1) % r.length]]; if (p[1] > y !== q[1] > y) xs.push(p[0] + ((y - p[1]) / (q[1] - p[1])) * (q[0] - p[0])); }
      xs.sort((p, q) => p - q);
      for (let k = 0; k + 1 < xs.length; k += 2) {
        if (!l.dash) { out.push([go(back, [xs[k], y]), go(back, [xs[k + 1], y])]); continue; }
        const on = l.dash[0] * h.scale, all = on + l.dash[1] * h.scale, o = i % 2 ? all / 2 : 0;
        for (let x = Math.floor((xs[k] - o) / all) * all + o; x < xs[k + 1] && out.length < 60000; x += all) { const s = Math.max(x, xs[k]), e = Math.min(x + on, xs[k + 1]); if (e > s) out.push([go(back, [s, y]), go(back, [e, y])]); }
      }
    }
  });
  return out;
}

// ---- Dimensions ----

export type Drawn = { lines: P[][]; fills: P[][]; text?: { at: P; h: number; rot: number; text: string } };
export const fmt = (n: number, d = 2) => (Math.round(n * 10 ** d) / 10 ** d).toString();
export function measure(e: Extract<Shape, { t: "dim" }>): number {
  if (e.kind === "aligned") return dist(e.a, e.b);
  if (e.kind === "radius") return dist(e.a, e.b);
  if (e.kind === "diameter") return dist(e.a, e.b) * 2;
  if (e.kind === "angular") { const s = angle(e.c!, e.a), w = norm(angle(e.c!, e.b) - s), on = norm(angle(e.c!, e.at) - s) <= w; return ((on ? w : TAU - w) * 180) / Math.PI; }
  return upright(e) ? Math.abs(e.a[1] - e.b[1]) : Math.abs(e.a[0] - e.b[0]);
}
/** A linear dimension measures height when it is pulled out sideways. */
function upright(e: { a: P; b: P; at: P }) {
  const b = boxOf([e.a, e.b]), dx = Math.max(b[0] - e.at[0], e.at[0] - b[2], 0), dy = Math.max(b[1] - e.at[1], e.at[1] - b[3], 0);
  return dx === dy ? b[3] - b[1] > b[2] - b[0] : dx > dy;
}
const arrow = (tip: P, dir: P, h: number): P[] => { const u = unit(dir), b = add(tip, mul(u, h)), n = mul(left(u), h / 6); return [tip, add(b, n), sub(b, n)]; };
const readable = (a: number) => { const n = norm(a); return n > Math.PI / 2 + 1e-6 && n <= 1.5 * Math.PI + 1e-6 ? n - Math.PI : n; };
export function drawDim(e: Extract<Shape, { t: "dim" }>): Drawn {
  const h = e.h, v = measure(e);
  const label = (e.text ?? "<>").replace("<>", e.kind === "radius" ? `R${fmt(v)}` : e.kind === "diameter" ? `⌀${fmt(v)}` : e.kind === "angular" ? `${fmt(v, 1)}°` : fmt(v));
  if (e.kind === "radius" || e.kind === "diameter") {
    const u = unit(sub(e.at, e.a)), r = dist(e.a, e.b), rim = add(e.a, mul(u, r)), out = dist(e.at, e.a) > r, far = e.kind === "diameter" ? sub(e.a, mul(u, r)) : e.a;
    const rot = readable(Math.atan2(u[1], u[0]));
    return { lines: [[far, out ? e.at : rim]], fills: [arrow(rim, mul(u, -1), h), ...(e.kind === "diameter" ? [arrow(far, u, h)] : [])], text: { at: add(e.at, mul(left([Math.cos(rot), Math.sin(rot)]), h * 0.9)), h, rot, text: label } };
  }
  if (e.kind === "angular") {
    const c = e.c!, r = dist(c, e.at), s0 = angle(c, e.a), w0 = norm(angle(c, e.b) - s0), on = norm(angle(c, e.at) - s0) <= w0;
    const s = on ? s0 : s0 + w0, w = on ? w0 : TAU - w0, p = flatSeg({ k: "a", c, r, s, sweep: w }, 0.05), m = s + w / 2;
    const arm = (q: P) => { const d = dist(c, q), u = unit(sub(q, c)); return d < r ? [add(q, mul(u, h * 0.3)), add(c, mul(u, r + h * 0.5))] : []; };
    return { lines: [p, arm(e.a), arm(e.b)].filter((x) => x.length) as P[][], fills: [arrow(p[0], left(unit(sub(p[0], c))), h), arrow(p[p.length - 1], mul(left(unit(sub(p[p.length - 1], c))), -1), h)], text: { at: polar(c, m, r + h), h, rot: readable(m - Math.PI / 2), text: label } };
  }
  const dir: P = e.kind === "aligned" ? unit(sub(e.b, e.a)) : upright(e) ? [0, 1] : [1, 0], n = left(dir);
  const on = (p: P) => add(p, mul(n, dot(sub(e.at, p), n))), p = on(e.a), q = on(e.b), gap = h * 0.4;
  const ext = (a: P, b: P) => { const u = unit(sub(b, a)); return dist(a, b) < gap ? [] : [add(a, mul(u, gap)), add(b, mul(u, h * 0.5))]; };
  const u = unit(sub(q, p)), tight = dist(p, q) < h * 3, rot = readable(Math.atan2(dir[1], dir[0]));
  return {
    lines: [[p, q], ext(e.a, p), ext(e.b, q), ...(tight ? [[p, sub(p, mul(u, h * 2))], [q, add(q, mul(u, h * 2))]] : [])].filter((l) => l.length) as P[][],
    fills: [arrow(p, tight ? mul(u, -1) : u, h), arrow(q, tight ? u : mul(u, -1), h)],
    text: { at: add(mid(p, q), mul(left([Math.cos(rot), Math.sin(rot)]), h * 0.95)), h, rot, text: label },
  };
}
/** Everything to draw for an entity, as plain lines, filled shapes and text. */
export function draw(e: Ent, blocks: Blocks, tol?: number): (Drawn & { ent: Ent })[] {
  switch (e.t) {
    case "insert": return unpack(e, blocks).flatMap((x) => (x.t === "insert" && x.name === e.name ? [] : draw(x, blocks, tol)));
    case "dim": return [{ ...drawDim(e), ent: e }];
    case "text": return [{ lines: [], fills: [], text: { at: e.at, h: e.h, rot: e.rot, text: e.text }, ent: e }];
    case "leader": return [{ lines: [e.pts], fills: e.pts.length > 1 ? [arrow(e.pts[0], sub(e.pts[1], e.pts[0]), e.h)] : [], text: { at: add(e.pts[e.pts.length - 1], [e.pts.length > 1 && e.pts[e.pts.length - 1][0] < e.pts[e.pts.length - 2][0] - 1e-6 ? -textWidth(e.text, e.h) - e.h * 0.4 : e.h * 0.4, -e.h / 2]), h: e.h, rot: 0, text: e.text }, ent: e }];
    case "hatch": return [{ lines: e.pattern === "SOLID" ? [] : hatchLines(e), fills: e.pattern === "SOLID" ? e.loops : [], ent: e }];
    case "point": return [{ lines: [[add(e.at, [-1, 0]), add(e.at, [1, 0])], [add(e.at, [0, -1]), add(e.at, [0, 1])]], fills: [], ent: e }];
    default: return [{ lines: [flatten(e, tol)], fills: [], ent: e }];
  }
}
/** Centred for dimensions, from the left for plain text; width is an estimate. */
export const textWidth = (s: string, h: number) => Math.max(...s.split("\n").map((l) => l.length)) * h * 0.78;
export function bounds(e: Ent, blocks: Blocks): Box {
  if (e.t === "xline") return boxOf([e.a, e.b]);
  const p = draw(e, blocks, 0.5).flatMap((d) => [...d.lines.flat(), ...d.fills.flat(), ...(d.text ? [d.text.at, add(d.text.at, go(spin([0, 0], d.text.rot), [d.ent.t === "dim" ? 0 : textWidth(d.text.text, d.text.h), d.text.h]))] : [])]);
  return boxOf(p);
}
