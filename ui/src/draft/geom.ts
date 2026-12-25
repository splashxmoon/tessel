/** Exact 2D drafting geometry. Millimetres, radians, y up. Nothing here changes its input. */
import type { Rules } from "./gdt.ts";
import { hasGlyph, rich, richWidth } from "./glyphs.ts";
import { drawSym, drawTable } from "./symbols.ts";
import type { View } from "./views.ts";

export type P = [number, number];
type Base = { id: number; layer: string; /** null: the layer's */ color: string | null; ltype: string | null; lw: number | null; /** Dash size of this object alone. */ lts?: number; /** Objects with the same number are picked together. */ grp?: number };
/** A named point of another object, which this one follows. */
export type Tie = [id: number, at: string];
/** Where text sits on its point: top, middle or baseline, then left, centre or right. */
export type Just = "L" | "C" | "R" | "ML" | "MC" | "MR" | "TL" | "TC" | "TR";
export type Shape =
  | { t: "line"; a: P; b: P }
  | { t: "xline"; a: P; b: P; ray?: boolean }
  | { t: "circle"; c: P; r: number }
  | { t: "arc"; c: P; r: number; s: number; e: number }
  | { t: "ellipse"; c: P; major: P; ratio: number; s: number; e: number }
  | { t: "pline"; pts: P[]; bulge: number[]; closed: boolean; /** Drawn width in drawing units. */ w?: number }
  | { t: "spline"; pts: P[]; closed: boolean }
  | { t: "point"; at: P }
  | { t: "text"; at: P; h: number; rot: number; text: string; just?: Just; /** Wraps at this width. */ w?: number; /** A blank to fill in when its symbol is placed. */ tag?: string; prompt?: string }
  | { t: "leader"; pts: P[]; text: string; h?: number; style?: string; tie?: { a?: Tie }; /** The words are read off what it points at: a hole, or something round, slotted or bevelled. */ hole?: boolean | "arc" | "round" | "slot" | "chamfer"; /** The thread cut in that hole. */ thread?: string; /** And the tolerance on its size. */ tol?: DimTol }
  | { t: "dim"; kind: "linear" | "aligned" | "radius" | "diameter" | "angular" | "ordinate" | "arc"; a: P; b: P; c?: P; at: P; /** Own text height; else the style's. */ h?: number; text?: string; style?: string; /** Fixed direction of a linear one. */ rot?: number; /** Text moved here by hand. */ txt?: P; tie?: { a?: Tie; b?: Tie; c?: Tie }; /** A tolerance of its own. */ tol?: DimTol; /** In a view drawn larger or broken: the view, and where the two points truly lie. */ from?: number; real?: [P, P]; /** What it measured is gone from the model. */ lost?: boolean }
  | { t: "hatch"; loops: P[][]; pattern: string; scale: number; angle: number; tie?: { ids: number[]; seed?: P } }
  | { t: "insert"; name: string; at: P; scale: number; rot: number; flip: boolean; attrs?: Record<string, string> }
  /** Frames, datums, finish and weld marks, balloons: `text` says what, `pts` lead to it, the arrow first. */
  | { t: "sym"; kind: "frame" | "datum" | "target" | "finish" | "weld" | "balloon"; at: P; pts: P[]; text: string; h?: number; style?: string; rot?: number; /** The part a balloon names. */ of?: string; tie?: { a?: Tie } }
  /** `at` is the top left corner. With `of` it keeps itself up to date. */
  | { t: "table"; at: P; rows: string[][]; title?: string; h?: number; style?: string; of?: TableOf };
/** Signed deviations from the size, or how it is shown. */
export type DimTol = { k: "equal" | "apart" | "limits" | "basic" | "ref" | "fit"; up?: number; low?: number; fit?: string };
export type TableOf = { k: "holes"; view: number; /** Zero of the X and Y columns: a pin, or a place in true millimetres. */ pin?: string; /** Zero is the lower left of the view. */ low?: boolean; zero: P } | { k: "parts" } | { k: "stack"; dims: [id: number, way: 1 | -1][]; /** Bought-in or agreed sizes that no drawing has. */ typed?: { name: string; way: 1 | -1; size: number; up: number; low: number }[]; /** What the gap has to stay within. */ need?: [low: number | null, high: number | null] };
export type Ent = Base & Shape;
export type Seg = { k: "l"; a: P; b: P } | { k: "a"; c: P; r: number; s: number; sweep: number };
export type Box = [number, number, number, number];
export type Blocks = Record<string, { base: P; ents: Ent[]; /** Drawn from the 3D model. */ view?: View }>;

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
    case "xline": { const d = mul(unit(sub(e.b, e.a)), 1e6); return [{ k: "l", a: e.ray ? e.a : sub(e.a, d), b: add(e.a, d) }]; }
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
const CURVES = new Set(["line", "xline", "circle", "arc", "ellipse", "pline", "spline"]);
export const isCurve = (e: Shape) => CURVES.has(e.t);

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
  const out: P[] = [], S = segs(a);
  if (!S.length) return out;
  const near = segs(b), B = near.map((s) => [s, segBox(s)] as const);
  for (const x of S) { const bx = segBox(x); for (const [y, by] of B) if (boxHit(bx, by, 1e-6)) for (const p of meet(x, y)) if (!out.some((q) => same(p, q))) out.push(p); }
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
      case "pline": return { ...x, pts: x.pts.map(f), bulge: m.flip ? x.bulge.map((b) => -b) : x.bulge, ...(x.w ? { w: x.w * k } : {}) };
      case "spline": return { ...x, pts: x.pts.map(f) };
      case "leader": return { ...x, pts: x.pts.map(f), ...(x.h ? { h: x.h * k } : {}) };
      case "point": return { ...x, at: f(x.at) };
      // Mirrored text stays readable, as with MIRRTEXT 0.
      case "text": {
        const n = { ...x, at: f(x.at), h: x.h * k, ...(x.w ? { w: x.w * k } : {}) };
        if (!m.flip) return { ...n, rot: norm(x.rot + r) };
        const d = norm(r - x.rot), turned = d > Math.PI / 2 + 1e-9 && d <= 1.5 * Math.PI + 1e-9, j = x.just ?? "L";
        if (turned) return { ...n, rot: norm(d + Math.PI), just: (j.slice(0, -1) + ({ L: "R", C: "C", R: "L" } as Record<string, string>)[j.at(-1)!]) as Just };
        // Flipped top to bottom: the words keep their place, not their baseline.
        const up = j[0] === "M" && j.length > 1 ? 0 : j[0] === "T" && j.length > 1 ? 1 : -1;
        return { ...n, rot: d, at: add(n.at, mul(left([Math.cos(d), Math.sin(d)]), up * (textRows(n).length * 1.5 - 0.5) * n.h)) };
      }
      case "dim": return { ...x, a: f(x.a), b: f(x.b), ...(x.c ? { c: f(x.c) } : {}), at: f(x.at), ...(x.txt ? { txt: f(x.txt) } : {}), ...(x.real ? { real: x.real.map((p) => mul(sub(f(p), f([0, 0])), 1 / k)) as [P, P] } : {}), ...(x.rot !== undefined ? { rot: rot(x.rot) } : x.kind === "linear" ? { rot: rot(upright(x) ? Math.PI / 2 : 0) } : {}), ...((x.kind === "angular" || x.kind === "arc") && m.flip ? { a: f(x.b), b: f(x.a), ...(x.tie ? { tie: { ...x.tie, a: x.tie.b, b: x.tie.a } } : {}) } : {}) };
      case "hatch": return { ...x, loops: x.loops.map((l) => l.map(f)), scale: x.scale * k, angle: rot(x.angle), ...(x.tie ? { tie: { ...x.tie, ...(x.tie.seed ? { seed: f(x.tie.seed) } : {}) } } : {}) };
      case "sym": return { ...x, at: f(x.at), pts: x.pts.map(f), ...(x.h ? { h: x.h * k } : {}), ...(x.rot !== undefined ? { rot: norm(rot(x.rot)) } : {}) };
      case "table": return { ...x, at: f(x.at), ...(x.h ? { h: x.h * k } : {}) };
      case "insert": return { ...x, at: f(x.at), scale: x.scale * k, rot: norm(rot(x.rot)), flip: x.flip !== m.flip };
    }
  })();
  return n as T;
}
/** From inside a block to where it is placed. */
export function placed(e: Extract<Shape, { t: "insert" }>, base: P): Move { const a = Math.cos(e.rot) * e.scale, b = Math.sin(e.rot) * e.scale, o = go({ a, b, x: 0, y: 0, flip: e.flip }, base); return { a, b, x: e.at[0] - o[0], y: e.at[1] - o[1], flip: e.flip }; }
/** Back again. */
export function inverse(m: Move): (p: P) => P { const k = m.a * m.a + m.b * m.b; return (p) => { const x = p[0] - m.x, y = p[1] - m.y, q: P = [(m.a * x + m.b * y) / k, (m.a * y - m.b * x) / k]; return m.flip ? [q[0], -q[1]] : q; }; }
/** What a block reference shows, in place. */
export function unpack(e: Extract<Ent, { t: "insert" }>, blocks: Blocks): Ent[] {
  const b = blocks[e.name];
  if (!b) return [];
  const m = placed(e, b.base);
  return b.ents.map((x) => ({ ...move(x.t === "text" && x.tag ? { ...x, text: e.attrs?.[x.tag] ?? x.text } : x, m), color: x.color ?? e.color, layer: x.layer === "0" ? e.layer : x.layer }));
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
    case "point": case "text": case "insert": case "table": return [e.at];
    case "sym": return [e.at, ...e.pts];
    case "dim": return [e.a, e.b, e.at, e.c ?? e.at, dimText(e)];
    case "hatch": return e.loops.length ? [middle(e.loops[0])] : [];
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
      case "point": case "text": case "insert": case "table": return { ...x, at: to };
      case "sym": return i ? { ...x, pts: set(x.pts, i - 1) } : { ...x, at: to };
      case "dim": return i === 0 ? { ...x, a: to } : i === 1 ? { ...x, b: to } : i === 2 ? { ...x, at: to } : i === 3 ? { ...x, c: to } : { ...x, txt: to };
      case "hatch": { const { tie: _, ...free } = x; return move(free as Shape, shift(sub(to, middle(x.loops[0])))); }
    }
  })();
  return n as T;
}
const middle = (p: P[]): P => { const b = boxOf(p); return [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2]; };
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
  return pts.length > 1 ? { t: "pline", pts, bulge, closed: false, ...(e.t === "pline" && e.w ? { w: e.w } : {}) } : null;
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
/** The piece `trim` would take away. */
export function trimmed(e: Shape, pick: P, others: Shape[]): Shape | null {
  const n = segs(e).length, T = cuts(e, others), at = nearest(e, pick).t, shut = isClosed(e); if (T.length < (shut ? 2 : 1)) return null;
  const lo = [...T].reverse().find((t) => t <= at) ?? (shut ? T[T.length - 1] - n : 0), hi = T.find((t) => t > at) ?? (shut ? T[0] + n : n);
  return lo < 0 ? piece(e, lo + n, hi + n) : piece(e, lo, hi);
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
  return { t: "pline", pts, bulge, closed, ...(e.t === "pline" && e.w ? { w: e.w } : {}) };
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
  if (s.k === "l" && t.k === "l" && Math.abs(cross(unit(sub(s.b, s.a)), unit(sub(t.b, t.a)))) < 1e-9) {
    // Side by side: a half circle closes the ends nearest the first pick, whatever the radius.
    const p = dist(x.p, s.a) < dist(x.p, s.b) ? s.a : s.b, u = unit(sub(t.b, t.a)), q = add(t.a, mul(u, dot(sub(p, t.a), u))), d = dist(p, q);
    if (d < 1e-9) return null;
    const o = mid(p, q), out = sub(p, p === s.a ? s.b : s.a), a = angle(o, p), ccw = cross(sub(p, o), out) > 0;
    return { a: x.e, b: endAt(y.e, dist(y.p, q) < 1e-9 ? mid(t.a, t.b) : y.p, q), arc: { t: "arc", c: o, r: d / 2, s: norm(ccw ? a : a + Math.PI), e: norm(ccw ? a + Math.PI : a) } };
  }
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
  const fits = (e: Shape) => ["line", "arc", "pline"].includes(e.t) && !isClosed(e), open = list.filter(fits).map((e) => segs(e)).filter((r) => r.length), out: Shape[] = list.filter((e) => !fits(e));
  const back = (s: Seg[]): Seg[] => [...s].reverse().map((g) => (g.k === "l" ? { k: "l", a: g.b, b: g.a } : { ...g, s: g.s + g.sweep, sweep: -g.sweep }));
  const tol = 1e-4, cell = (p: P, i = 0, j = 0) => `${Math.floor(p[0] / 1e-3) + i},${Math.floor(p[1] / 1e-3) + j}`, ends = new Map<string, number[]>(), used = new Set<number>();
  const from = (r: Seg[]) => segAt(r[0], 0), to = (r: Seg[]) => segAt(r[r.length - 1], 1);
  open.forEach((r, i) => { for (const p of [from(r), to(r)]) { const k = cell(p), l = ends.get(k); if (l) l.push(i); else ends.set(k, [i]); } });
  const next = (p: P): Seg[] | null => {
    for (let i = -1; i <= 1; i++) for (let j = -1; j <= 1; j++) for (const n of ends.get(cell(p, i, j)) ?? []) {
      if (used.has(n)) continue;
      if (same(from(open[n]), p, tol)) { used.add(n); return open[n]; }
      if (same(to(open[n]), p, tol)) { used.add(n); return back(open[n]); }
    }
    return null;
  };
  open.forEach((first, i) => {
    if (used.has(i)) return;
    used.add(i);
    let run = first; const shut = () => run.length > 1 && same(from(run), to(run), tol);
    for (const way of [0, 1]) { const more: Seg[] = []; for (let tip = to(run), n; !shut() && (n = next(tip)); ) { more.push(...n); tip = to(n); if (same(tip, from(run), tol)) break; } run = [...run, ...more]; if (!way || !shut()) run = back(run); }
    const closed = shut(), pts = run.map((s) => segAt(s, 0));
    if (!closed) pts.push(to(run));
    out.push({ t: "pline", pts, bulge: run.map((s) => (s.k === "a" ? Math.tan(s.sweep / 4) : 0)), closed });
  });
  return out;
}
export const loose = (s: Seg): Shape => (s.k === "l" ? { t: "line", a: s.a, b: s.b } : { t: "arc", c: s.c, r: s.r, s: norm(s.sweep > 0 ? s.s : s.s + s.sweep), e: norm(s.sweep > 0 ? s.s + s.sweep : s.s) });

/** The smallest closed area around a point, with the islands inside it. */
export function boundary(at: P, ents: Shape[]): P[][] | null {
  // Cut every edge where another crosses it.
  const raw: [P, P][] = [];
  for (const e of ents) if (e.t !== "xline" && isCurve(e)) { const f = flatten(e, 0.01); for (let i = 1; i < f.length; i++) raw.push([f[i - 1], f[i]]); }
  if (raw.length > 200000) return null;
  const order = raw.map((s) => ({ s, b: boxOf(s) })).sort((x, y) => x.b[0] - y.b[0]), split = order.map(() => [0, 1]);
  for (let i = 0; i < order.length; i++) for (let j = i + 1; j < order.length && order[j].b[0] <= order[i].b[2] + 1e-6; j++) {
    if (!boxHit(order[i].b, order[j].b, 1e-6)) continue;
    const x: Seg = { k: "l", a: order[i].s[0], b: order[i].s[1] }, y: Seg = { k: "l", a: order[j].s[0], b: order[j].s[1] };
    for (const p of meet(x, y)) { split[i].push(nearSeg(x, p).t); split[j].push(nearSeg(y, p).t); }
  }
  const nodes: P[] = [], key = new Map<number, number>(), links: Set<number>[] = [];
  const node = (p: P) => {
    const [x, y] = [Math.round(p[0] * 1e3), Math.round(p[1] * 1e3)];
    const own = key.get(x * 0x4000000 + y); if (own !== undefined && dist(nodes[own], p) < 1.5e-3) return own;
    for (let i = -1; i <= 1; i++) for (let j = -1; j <= 1; j++) { const k = key.get((x + i) * 0x4000000 + y + j); if (k !== undefined && dist(nodes[k], p) < 1.5e-3) return k; }
    key.set(x * 0x4000000 + y, nodes.length); links.push(new Set()); return nodes.push(p) - 1;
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

// ---- Text ----

export const textWidth = (s: string, h: number) => Math.max(...s.split("\n").map((l) => l.length)) * h * 0.78;
/** The lines of a text, wrapped at its width. */
export function textRows(t: { text: string; h: number; w?: number }): string[] {
  const rows = t.text.split("\n");
  if (!t.w) return rows;
  const most = Math.max(1, Math.floor(t.w / (t.h * 0.78)));
  return rows.flatMap((r) => { const o = [""]; for (const w of r.split(" ")) { const l = o.at(-1)!; if (l && l.length + 1 + w.length > most) o.push(w); else o[o.length - 1] = l ? `${l} ${w}` : w; } return o; });
}
/** Words to draw: `at` is on the first baseline; align is 0 left, 0.5 centre, 1 right. */
export type Words = { at: P; h: number; rot: number; text: string; align?: number };
export function layText(t: Extract<Shape, { t: "text" }>): Words {
  const rows = textRows(t), j = t.just ?? "L", tall = t.h * (1 + (rows.length - 1) * 1.5), down = j.length < 2 ? 0 : j[0] === "T" ? t.h : t.h - tall / 2;
  return { at: add(t.at, polar([0, 0], t.rot - Math.PI / 2, down)), h: t.h, rot: t.rot, text: rows.join("\n"), align: { L: 0, C: 0.5, R: 1 }[j.at(-1) as "L"] };
}
/** The corners round some words; the width is an estimate. */
export function wordsBox(t: Words): P[] {
  const w = textWidth(t.text, t.h), x = -w * (t.align ?? 0), low = -(t.text.split("\n").length - 1) * t.h * 1.5, m = spin([0, 0], t.rot);
  return ([[x, low], [x + w, low], [x + w, t.h], [x, t.h]] as P[]).map((p) => add(t.at, go(m, p)));
}

// ---- Dimensions ----

export type Drawn = { lines: P[][]; fills: P[][]; text?: Words; /** More words, or the pieces `text` came apart into. */ texts?: Words[] };
/** All the words of something drawn. */
export const wordsOf = (d: Drawn): Words[] => (d.texts ? (d.text ? [d.text, ...d.texts] : d.texts) : d.text ? [d.text] : []);
/** Words with drafting symbols in them come apart into lines and plain words. */
function spell(d: Drawn): Drawn { if (!d.text || !hasGlyph(d.text.text)) return d; const m = rich(d.text); return { lines: [...d.lines, ...m.lines], fills: [...d.fills, ...m.fills], texts: [...m.texts, ...(d.texts ?? [])] }; }
export type LengthKind = "decimal" | "fraction" | "feet";
export type DimStyle = {
  /** Text height, arrow size, gap at the object and length past the line. */
  h: number; arrow: number; gap: number; past: number;
  head: "arrow" | "open" | "tick" | "dot" | "none"; over: boolean;
  prec: number; aprec: number; kind: LengthKind; zeros: boolean; pre: string; post: string;
  /** Measured sizes are multiplied by `times`; everything drawn, by `all`. */
  times: number; all: number;
  tol: "none" | "equal" | "apart" | "limits"; up: number; low: number;
  /** No nought before the point: .500, as inch drawings have it. */ bare?: boolean;
};
export const STANDARD: DimStyle = { h: 3.5, arrow: 3.5, gap: 1.4, past: 1.75, head: "arrow", over: true, prec: 2, aprec: 1, kind: "decimal", zeros: false, pre: "", post: "", times: 1, all: 1, tol: "none", up: 0.1, low: 0.1 };
/** What entities need to know about the drawing to be drawn. */
export type Look = { std?: { rules: Rules }; dims?: Record<string, DimStyle>; ptype?: number; psize?: number };
export const fmt = (n: number, d = 2) => (Math.round(n * 10 ** d) / 10 ** d).toString();
/** A length as people write it. Fractions are of an inch, to the nearest 1 / 2^prec. */
export function sayLength(n: number, prec = 2, kind: LengthKind = "decimal", zeros = false, bare = false): string {
  if (kind === "decimal") { const s = zeros ? n.toFixed(prec) : fmt(n, prec); return bare ? s.replace(/^(-?)0\./, "$1.") : s; }
  const part = 2 ** Math.min(8, Math.max(0, prec)), all = Math.round(Math.abs(n) * part), sign = n < 0 && all ? "-" : "";
  let feet = 0, whole = Math.floor(all / part), top = all % part, low = part;
  while (top && top % 2 === 0) { top /= 2; low /= 2; }
  if (kind === "feet") { feet = Math.floor(whole / 12); whole %= 12; }
  const inch = top ? `${whole ? `${whole} ` : ""}${top}/${low}` : `${whole}`;
  return kind === "feet" ? `${sign}${feet}'-${top && !whole ? "0 " : ""}${inch}"` : `${sign}${inch}`;
}
type Dim = Extract<Shape, { t: "dim" }>;
export function measure(e: Dim): number {
  if (e.real) {
    const [a, b] = e.real;
    if (e.kind === "aligned" || e.kind === "radius") return dist(a, b); if (e.kind === "diameter") return dist(a, b) * 2;
    if (e.kind === "arc") return (turn(angle(e.c!, e.a), angle(e.c!, e.b)) * dist(e.c!, e.a) * dist(a, b)) / Math.max(1e-12, dist(e.a, e.b));
    if (e.kind === "ordinate") return Math.abs(ordinateX(e) ? a[0] - b[0] : a[1] - b[1]);
    if (e.kind === "linear") { const w = e.rot ?? (upright(e) ? Math.PI / 2 : 0); return Math.abs(dot(sub(b, a), [Math.cos(w), Math.sin(w)])); }
  }
  if (e.kind === "aligned" || e.kind === "radius") return dist(e.a, e.b);
  if (e.kind === "diameter") return dist(e.a, e.b) * 2;
  if (e.kind === "arc") return turn(angle(e.c!, e.a), angle(e.c!, e.b)) * dist(e.c!, e.a);
  if (e.kind === "ordinate") { const o = e.c ?? [0, 0]; return Math.abs(ordinateX(e) ? e.a[0] - o[0] : e.a[1] - o[1]); }
  if (e.kind === "angular") { const s = angle(e.c!, e.a), w = norm(angle(e.c!, e.b) - s), on = norm(angle(e.c!, e.at) - s) <= w; return ((on ? w : TAU - w) * 180) / Math.PI; }
  if (e.rot !== undefined) return Math.abs(dot(sub(e.b, e.a), [Math.cos(e.rot), Math.sin(e.rot)]));
  return upright(e) ? Math.abs(e.a[1] - e.b[1]) : Math.abs(e.a[0] - e.b[0]);
}
/** An ordinate pulled up or down reads X; pulled sideways, Y. */
export const ordinateX = (e: Dim) => (e.rot !== undefined ? e.rot === 0 : Math.abs(e.at[1] - e.a[1]) >= Math.abs(e.at[0] - e.a[0]));
/** A linear dimension measures height when it is pulled out sideways. */
export function upright(e: { a: P; b: P; at: P }) {
  const b = boxOf([e.a, e.b]), dx = Math.max(b[0] - e.at[0], e.at[0] - b[2], 0), dy = Math.max(b[1] - e.at[1], e.at[1] - b[3], 0);
  return dx === dy ? b[3] - b[1] > b[2] - b[0] : dx > dy;
}
/** The words of a dimension: its size as its style writes it, inside any text of its own. */
export function dimLabel(e: Dim, st: DimStyle = STANDARD): string {
  const v = measure(e), turned = e.kind === "angular", len = (n: number) => (turned ? `${zero(n, st.aprec)}°` : sayLength(n * st.times, st.prec, st.kind, st.zeros, st.bare)), zero = (n: number, d: number) => (st.zeros ? n.toFixed(d) : fmt(n, d)), step = turned ? 1 : 1 / (st.times || 1);
  if (e.tol || e.lost) { const [a, up, low, z] = tolParts(e, st), all = up ? `${a}${a && " "}${up} / ${low}${z}` : `${a}${z}`; return (e.tol?.k === "basic" ? `[${all}]` : all) + (e.lost ? " (lost)" : ""); }
  const size = st.tol === "limits" ? `${len(v + st.up * step)} / ${len(v - st.low * step)}` : len(v) + (st.tol === "equal" ? ` ±${zero(st.up, Math.max(st.prec, 2))}` : st.tol === "apart" ? ` +${zero(st.up, Math.max(st.prec, 2))} / -${zero(st.low, Math.max(st.prec, 2))}` : "");
  return (e.text ?? "<>").replace("<>", `${e.kind === "radius" ? "R" : e.kind === "diameter" ? "⌀" : ""}${st.pre}${size}${turned ? "" : st.post}`);
}
/** The words of a dimension with a tolerance of its own: before, the two stacked numbers, after. */
function tolParts(e: Dim, st: DimStyle): [string, string, string, string] {
  const v = measure(e) * (e.kind === "angular" ? 1 : st.times), turned = e.kind === "angular", unit = turned ? "°" : "", t = e.tol, digits = (n: number) => { for (let d = 0; d < 5; d++) if (Math.abs(n - +n.toFixed(d)) < 1e-6) return d; return 5; };
  const len = (n: number, d = turned ? st.aprec : st.prec) => (turned ? `${st.zeros ? n.toFixed(d) : fmt(n, d)}°` : sayLength(n, d, st.kind, st.zeros, st.bare)), pre = `${e.kind === "radius" ? "R" : e.kind === "diameter" ? "⌀" : e.kind === "arc" ? "⌒" : ""}${st.pre}`, post = turned ? "" : st.post, [A, Z] = (() => { const s = e.text ?? "<>", i = s.indexOf("<>"); return i < 0 ? [s, ""] : [s.slice(0, i), s.slice(i + 2)]; })(), whole = (e.text ?? "<>").includes("<>");
  if (!t || !whole) return [whole ? `${A}${pre}${len(v)}` : A, "", "", whole ? `${post}${Z}` : Z];
  const up = t.up ?? 0, low = t.low ?? 0, d = Math.max(digits(up), digits(low)), sign = (n: number) => (Math.abs(n) < 1e-9 ? "0" : `${n > 0 ? "+" : "-"}${Math.abs(n).toFixed(d)}`);
  switch (t.k) {
    case "equal": return [`${A}${pre}${len(v)}`, "", "", ` ±${fmt(up, 5)}${unit}${post}${Z}`];
    case "limits": { const p = Math.max(turned ? st.aprec : st.prec, d), f = (n: number) => (st.kind === "decimal" || turned ? `${n.toFixed(p)}${unit}` : len(n)); return [`${A}${pre}`, f(v + up), f(v + low), `${post}${Z}`]; }
    case "fit": return [`${A}${pre}${len(v)} ${t.fit ?? ""}`, sign(up), sign(low), `${post}${Z}`];
    case "apart": return [`${A}${pre}${len(v)}`, sign(up) + (Math.abs(up) < 1e-9 ? "" : unit), sign(low) + (Math.abs(low) < 1e-9 ? "" : unit), `${post}${Z}`];
    case "ref": return [`${A}(${pre}${len(v)}${post})${Z}`, "", "", ""];
    default: return [`${A}${pre}${len(v)}${post}${Z}`, "", "", ""];
  }
}
const readable = (a: number) => { const n = norm(a); return n > Math.PI / 2 + 1e-6 && n <= 1.5 * Math.PI + 1e-6 ? n - Math.PI : n; };
/** An arrow head at `tip`, its body lying towards `dir`. */
export function head(tip: P, dir: P, st: { arrow: number; head: DimStyle["head"] }): { line?: P[]; fill?: P[] } {
  const h = st.arrow, u = unit(dir), b = add(tip, mul(u, h)), n = mul(left(u), h / 6);
  switch (st.head) {
    case "none": return {};
    case "open": return { line: [add(b, mul(n, 1.6)), tip, sub(b, mul(n, 1.6))] };
    case "tick": { const d = mul(add(u, left(u)), h * 0.35); return { line: [sub(tip, d), add(tip, d)] }; }
    case "dot": return { fill: Array.from({ length: 16 }, (_, i) => polar(tip, (i * TAU) / 16, h * 0.18)) };
    default: return { fill: [tip, add(b, n), sub(b, n)] };
  }
}
const dimText = (e: Dim): P => e.txt ?? dimWords(e).at;
/** The words of a dimension on one line, where they sit. */
export const dimWords = (e: Dim, style: DimStyle = STANDARD): Words => layDim(e, style).text!;
export function drawDim(e: Dim, style: DimStyle = STANDARD): Drawn {
  const d = layDim(e, style), t = d.text; if (!t || (!e.tol && !e.lost)) return spell(d);
  // Two numbers stand over each other, smaller; a basic size gets a box.
  const [a, up, low, z0] = tolParts(e, style), z = z0 + (e.lost ? " (lost)" : ""), s = t.h * 0.7, w = Math.max(richWidth(up || " ", s), richWidth(low || " ", s)), wa = richWidth(a || "", t.h), gap = up ? t.h * (a ? 0.35 : 0) : 0, W = wa + (up ? gap + w : 0) + (z ? richWidth(z, t.h) : 0), m = spin([0, 0], t.rot), at = (x: number, y: number): P => add(t.at, go(m, [x - W * (t.align ?? 0), y])), out: Drawn = { lines: [...d.lines], fills: [...d.fills], texts: [] };
  const say = (text: string, p: P, h: number) => { if (!text.trim()) return; const r = rich({ at: p, h, rot: t.rot, text, align: 0 }); out.lines.push(...r.lines); out.fills.push(...r.fills); out.texts!.push(...r.texts); };
  say(a, at(0, 0), t.h); if (up) { say(up, at(wa + gap, t.h * 0.62), s); say(low, at(wa + gap, -t.h * 0.42), s); } say(z, at(W - (z ? richWidth(z, t.h) : 0), 0), t.h);
  if (e.tol?.k === "basic") { const p = t.h * 0.35; out.lines.push([at(-p, -p), at(W + p, -p), at(W + p, t.h + p), at(-p, t.h + p), at(-p, -p)]); } return out;
}
function layDim(e: Dim, style: DimStyle): Drawn {
  const k = style.all * (e.h ? e.h / style.h : 1), h = style.h * k, st = { ...style, arrow: style.arrow * k }, gap = style.gap * k, past = style.past * k, text = dimLabel(e, style);
  const out: Drawn = { lines: [], fills: [] }, line = (...p: P[]) => { if (p.length > 1) out.lines.push(p); }, tip = (p: P, d: P) => { const x = head(p, d, st); if (x.line) out.lines.push(x.line); if (x.fill) out.fills.push(x.fill); };
  /** Words beside a point of the line, above it or in it. */
  const words = (p: P, rot: number, above = style.over) => { const q = e.txt ?? add(p, polar([0, 0], rot + Math.PI / 2, above ? h * 0.45 : -h / 2)); out.text = { at: q, h, rot, text, align: 0.5 }; };
  /** A line with a hole for words that sit in it. */
  const split = (a: P, b: P, rot: number) => { const w = textWidth(text, h) / 2 + h * 0.4, m = mid(a, b), u = unit(sub(b, a)); if (style.over || e.txt || dist(a, b) < 2 * w + h) line(a, b); else { line(a, sub(m, mul(u, w))); line(add(m, mul(u, w)), b); } words(m, rot, style.over || dist(a, b) < 2 * w + h); };
  if (e.kind === "radius" || e.kind === "diameter") {
    const u = unit(sub(e.at, e.a)), r = dist(e.a, e.b), rim = add(e.a, mul(u, r)), far = e.kind === "diameter" ? sub(e.a, mul(u, r)) : e.a, rot = readable(Math.atan2(u[1], u[0])), beyond = dist(e.at, e.a) > r;
    line(far, beyond ? e.at : rim); tip(rim, mul(u, -1)); if (e.kind === "diameter") tip(far, u);
    words(e.at, rot, true); return out;
  }
  if (e.kind === "ordinate") {
    const x = ordinateX(e), d = sub(e.at, e.a), s: P = x ? [0, Math.sign(d[1]) || 1] : [Math.sign(d[0]) || 1, 0], run = Math.abs(x ? d[1] : d[0]), bend = Math.abs(x ? d[0] : d[1]) > 1e-6 && run > h * 2;
    const from = add(e.a, mul(s, gap)), k1 = add(e.a, mul(s, run * 0.4)), k2: P = x ? [e.at[0], e.at[1] - s[1] * run * 0.25] : [e.at[0] - s[0] * run * 0.25, e.at[1]];
    line(...(bend ? [from, k1, k2, e.at] : [from, e.at])); const rot = x ? Math.PI / 2 : 0, on = (x ? s[1] : s[0]) > 0;
    out.text = { at: e.txt ?? add(add(e.at, mul(s, h * 0.5)), polar([0, 0], rot - Math.PI / 2, h / 2)), h, rot, text, align: e.txt ? 0.5 : on ? 0 : 1 }; return out;
  }
  if (e.kind === "angular" || e.kind === "arc") {
    const c = e.c!, r = dist(c, e.at), s0 = angle(c, e.a), w0 = turn(s0, angle(c, e.b)), on = e.kind === "arc" || norm(angle(c, e.at) - s0) <= w0;
    const s = on ? s0 : s0 + w0, w = on ? w0 : TAU - w0, p = flatSeg({ k: "a", c, r, s, sweep: w }, 0.05), m = s + w / 2, z = p.length - 1;
    line(...p); for (const q of [e.a, e.b]) { const d = dist(c, q), u = unit(sub(q, c)); if (d < r - gap) line(add(q, mul(u, gap)), add(c, mul(u, r + past))); }
    tip(p[0], left(unit(sub(p[0], c)))); tip(p[z], mul(left(unit(sub(p[z], c))), -1));
    const rot = readable(m - Math.PI / 2), low = Math.abs(norm(rot - (m - Math.PI / 2)) - Math.PI) < 1e-3;
    out.text = { at: e.txt ?? polar(c, m, r + h * (low ? 1.45 : 0.45)), h, rot, text: e.kind === "arc" ? `⌒${text}` : text, align: 0.5 }; return out;
  }
  const dir: P = e.kind === "aligned" ? unit(sub(e.b, e.a)) : e.rot !== undefined ? [Math.cos(e.rot), Math.sin(e.rot)] : upright(e) ? [0, 1] : [1, 0], n = left(dir);
  const on = (p: P) => add(p, mul(n, dot(sub(e.at, p), n))), p = on(e.a), q = on(e.b);
  const ext = (a: P, b: P) => { const u = unit(sub(b, a)); if (dist(a, b) >= gap) line(add(a, mul(u, gap)), add(b, mul(u, past))); };
  const u = same(p, q) ? dir : unit(sub(q, p)), tight = dist(p, q) < st.arrow * 3, rot = readable(Math.atan2(dir[1], dir[0]));
  split(p, q, rot); ext(e.a, p); ext(e.b, q);
  if (tight && st.head !== "tick" && st.head !== "none") { line(p, sub(p, mul(u, st.arrow * 2))); line(q, add(q, mul(u, st.arrow * 2))); }
  tip(p, tight ? mul(u, -1) : u); tip(q, tight ? u : mul(u, -1));
  return out;
}
/** Everything to draw for an entity, as plain lines, filled shapes and text. */
export function draw(e: Ent, blocks: Blocks, tol?: number, look?: Look): (Drawn & { ent: Ent })[] {
  switch (e.t) {
    case "insert": return unpack(e, blocks).flatMap((x) => (x.t === "insert" && x.name === e.name ? [] : draw(x, blocks, tol, look)));
    case "dim": return [{ ...drawDim(e, look?.dims?.[e.style ?? "Standard"]), ent: e }];
    case "text": return [{ ...spell({ lines: [], fills: [], text: layText(e) }), ent: e }];
    case "sym": return [{ ...drawSym(e, look?.dims?.[e.style ?? "Standard"] ?? STANDARD, look?.std?.rules), ent: e }];
    case "table": return [{ ...drawTable(e, look?.dims?.[e.style ?? "Standard"] ?? STANDARD), ent: e }];
    case "leader": {
      const st = look?.dims?.[e.style ?? "Standard"] ?? STANDARD, k = st.all * (e.h ? e.h / st.h : 1), h = st.h * k, n = e.pts.length, z = e.pts[n - 1], back = n > 1 && z[0] < e.pts[n - 2][0] - 1e-6;
      const a = n > 1 ? head(e.pts[0], sub(e.pts[1], e.pts[0]), { arrow: st.arrow * k, head: st.head === "tick" ? "arrow" : st.head }) : {}, rows = e.text.split("\n").length;
      return [{ ...spell({ lines: [e.pts, ...(a.line ? [a.line] : [])], fills: a.fill ? [a.fill] : [], ...(e.text ? { text: { at: add(z, [back ? -h * 0.4 : h * 0.4, -h / 2 + (rows - 1) * h * 0.75]), h, rot: 0, text: e.text, align: back ? 1 : 0 } } : {}) }), ent: e }];
    }
    case "hatch": return [{ lines: e.pattern === "SOLID" ? [] : hatchLines(e), fills: e.pattern === "SOLID" ? e.loops : [], ent: e }];
    case "point": return [{ lines: pointMark(e.at, look?.ptype ?? 2, (look?.psize ?? 2) / 2), fills: [], ent: e }];
    case "pline": if (e.w) return [{ lines: [], fills: thick(e, e.w, tol), ent: e }]; // falls through
    default: return [{ lines: [flatten(e, tol)], fills: [], ent: e }];
  }
}
/** Point marks, numbered as AutoCAD's PDMODE: 0 dot, 2 plus, 3 cross, 4 tick; plus 32 a circle, plus 64 a square. */
function pointMark(p: P, type: number, r: number): P[][] {
  const at = (x: number, y: number): P => [p[0] + x * r, p[1] + y * r], out: P[][] = [], k = type & 7;
  if (k === 0) out.push([at(-0.1, 0), at(0.1, 0)]); if (k === 2) out.push([at(-1, 0), at(1, 0)], [at(0, -1), at(0, 1)]); if (k === 3) out.push([at(-1, -1), at(1, 1)], [at(-1, 1), at(1, -1)]); if (k === 4) out.push([at(0, 0), at(0, 1)]);
  if (type & 32) out.push(flatten({ t: "circle", c: p, r: r * 0.7 }, r / 50)); if (type & 64) out.push([at(-0.7, -0.7), at(0.7, -0.7), at(0.7, 0.7), at(-0.7, 0.7), at(-0.7, -0.7)]);
  return out;
}
/** The filled shape of a wide polyline: a ring for a closed one. */
function thick(e: Extract<Shape, { t: "pline" }>, w: number, tol?: number): P[][] {
  const p = flatten(e, tol), closed = e.closed; if (closed && p.length > 1 && same(p[0], p[p.length - 1])) p.pop();
  const n = p.length; if (n < 2) return [];
  const side = (k: number): P[] => p.map((q, i) => {
    const a = i || closed ? unit(sub(q, p[(i - 1 + n) % n])) : null, b = i < n - 1 || closed ? unit(sub(p[(i + 1) % n], q)) : null, u = left(a ?? b!), v = left(b ?? a!), m = add(u, v), l = dot(m, m);
    return add(q, mul(l < 0.2 ? u : m, (k * w) / (l < 0.2 ? 1 : l)));
  });
  const L = side(1), R = side(-1); return closed ? [L, R] : [[...L, ...R.reverse()]];
}
export function bounds(e: Ent, blocks: Blocks, look?: Look): Box {
  if (e.t === "xline") return boxOf([e.a, e.b]);
  if (e.t === "line") return boxOf([e.a, e.b]);
  if (e.t === "circle") return [e.c[0] - e.r, e.c[1] - e.r, e.c[0] + e.r, e.c[1] + e.r];
  if (e.t === "hatch") return boxOf(e.loops.flat());
  const b = boxOf(draw(e, blocks, 0.05, look).flatMap((d) => [...d.lines.flat(), ...d.fills.flat(), ...wordsOf(d).flatMap(wordsBox)]));
  return b[0] <= b[2] ? b : e.t === "insert" ? boxOf([e.at]) : b;
}

// ---- Named points, which dimensions hold on to ----

export function anchors(e: Shape): [string, P][] {
  switch (e.t) {
    case "line": return [["a", e.a], ["b", e.b], ["m", mid(e.a, e.b)]];
    case "circle": return [["c", e.c], ...[0, 1, 2, 3].map((i): [string, P] => [`q${i}`, polar(e.c, (i * Math.PI) / 2, e.r)])];
    case "arc": { const w = turn(e.s, e.e); return [["a", polar(e.c, e.s, e.r)], ["b", polar(e.c, e.e, e.r)], ["m", polar(e.c, e.s + w / 2, e.r)], ["c", e.c]]; }
    case "ellipse": return [["c", e.c], ...[0, 1, 2, 3].map((i): [string, P] => [`q${i}`, ellipseAt(e, (i * Math.PI) / 2)])];
    case "pline": return [...e.pts.map((p, i): [string, P] => [`p${i}`, p]), ...segs(e).flatMap((s, i): [string, P][] => [[`m${i}`, segAt(s, 0.5)], ...(s.k === "a" ? [[`c${i}`, s.c] as [string, P]] : [])])];
    case "spline": return e.pts.map((p, i) => [`p${i}`, p]);
    case "point": case "text": case "insert": return [["at", e.at]];
    default: return [];
  }
}

// ---- Along a curve ----

/** The point and direction a distance along a curve. */
export function along(e: Shape, d: number): { p: P; dir: P } {
  const S = segs(e); let i = 0;
  for (; i < S.length - 1 && d > segLen(S[i]) + 1e-9; i++) d -= segLen(S[i]);
  const s = S[i], t = Math.min(1, Math.max(0, d / Math.max(1e-12, segLen(s)))), p = segAt(s, t);
  return { p, dir: s.k === "l" ? unit(sub(s.b, s.a)) : mul(left(unit(sub(p, s.c))), Math.sign(s.sweep)) };
}
/** A revision cloud round a closed outline. */
export function cloud(e: Shape, size: number): Shape {
  const n = Math.max(3, Math.min(5000, Math.round(length(e) / size))), l = length(e), way = ringArea(flatten(e, 0.05)) < 0 ? -1 : 1;
  return { t: "pline", closed: true, pts: Array.from({ length: n }, (_, i) => along(e, (l * i) / n).p), bulge: Array(n).fill(0.52 * way) };
}
/** The circle touching three lines or circles, nearest to where they were picked. */
export function touch3(picks: { e: Shape; p: P }[]): { c: P; r: number } | null {
  const S = picks.map(({ e, p }) => { const l = segs(e); return l[Math.min(l.length - 1, Math.floor(nearest(e, p).t))]; });
  if (S.length !== 3 || S.some((s) => !s)) return null;
  const forms = S.map((s): [number, number][] => (s.k === "l" ? [[1, 0], [-1, 0]] : [[1, s.r], [-1, s.r], [1, -s.r]]));
  let best: { c: P; r: number; d: number } | null = null; const mid3: P = [0, 1].map((i) => picks.reduce((n, q) => n + q.p[i] / 3, 0)) as P;
  for (const f of forms[0]) for (const g of forms[1]) for (const h of forms[2]) {
    let x = mid3[0], y = mid3[1], r = picks.reduce((n, q) => n + dist(q.p, mid3) / 3, 0) || 1, off = 1;
    for (let k = 0; k < 40 && off > 1e-11; k++) {
      const M = S.map((s, i) => {
        const [sg, R] = [f, g, h][i];
        if (s.k === "l") { const n = left(unit(sub(s.b, s.a))); return [n[0], n[1], -sg, -(dot(n, sub([x, y], s.a)) - sg * r)]; }
        const d = sub([x, y], s.c), l = Math.max(1e-9, len(d)); return [d[0] / l, d[1] / l, -sg, -(l - R - sg * r)];
      });
      const det = (a: number[], b: number[], c: number[]) => a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]), col = (q: number) => M.map((m) => [0, 1, 2].map((j) => m[j === q ? 3 : j])), D = det(M[0], M[1], M[2]);
      if (Math.abs(D) < 1e-12) { off = 1; break; }
      const [dx, dy, dr] = [0, 1, 2].map((q) => { const c = col(q); return det(c[0], c[1], c[2]) / D; }); x += dx; y += dy; r += dr; off = Math.abs(dx) + Math.abs(dy) + Math.abs(dr);
    }
    if (off > 1e-6 || !(r > 1e-6) || r > 1e7) continue;
    const c: P = [x, y], d = S.reduce((n, s, i) => { const q = s.k === "l" ? add(s.a, mul(unit(sub(s.b, s.a)), dot(sub(c, s.a), unit(sub(s.b, s.a))))) : [polar(s.c, angle(s.c, c), s.r), polar(s.c, angle(c, s.c), s.r)].sort((a, b) => Math.abs(dist(a, c) - r) - Math.abs(dist(b, c) - r))[0]; return n + dist(q, picks[i].p); }, 0);
    if (!best || d < best.d - 1e-9) best = { c, r, d };
  }
  return best;
}

// ---- Clearing up ----

/** Drops doubles and merges lines and arcs that lie on each other. Returns what each kept object becomes; the rest go. */
export function overkill(list: Ent[]): { keep: Map<number, Shape>; gone: number[] } {
  const keep = new Map<number, Shape>(), gone: number[] = [], r = (n: number) => Math.round(n * 1e4 + 0.31), style = (e: Ent) => [e.layer, e.color, e.ltype, e.lw].join("|"), rows = new Map<string, Ent[]>(), put = (k: string, e: Ent) => { const l = rows.get(k); if (l) l.push(e); else rows.set(k, [e]); };
  for (const e of list) {
    if (e.t === "line") { if (same(e.a, e.b, 1e-9)) { gone.push(e.id); continue; } let u = unit(sub(e.b, e.a)); if (u[0] < -1e-9 || (Math.abs(u[0]) <= 1e-9 && u[1] < 0)) u = mul(u, -1); put(`line ${r(u[0])} ${r(u[1])} ${r(cross(u, e.a))} ${style(e)}`, e); }
    else if (e.t === "arc" || e.t === "circle") put(`arc ${r(e.c[0])} ${r(e.c[1])} ${r(e.r)} ${style(e)}`, e);
    else { const { id: _, grp: _g, ...rest } = e; put(`same ${JSON.stringify(rest, (_k, v) => (typeof v === "number" ? Math.round(v * 1e5) / 1e5 : v))}`, e); }
  }
  for (const [k, l] of rows) {
    if (l.length < 2) continue;
    if (k.startsWith("same")) { gone.push(...l.slice(1).map((e) => e.id)); continue; }
    if (k.startsWith("line")) {
      const f = l[0] as Extract<Ent, { t: "line" }>, u = unit(sub(f.b, f.a)), at = (p: P) => dot(sub(p, f.a), u), spans = (l as (typeof f)[]).map((e) => ({ e, a: Math.min(at(e.a), at(e.b)), b: Math.max(at(e.a), at(e.b)) })).sort((x, y) => x.a - y.a);
      let run = spans[0], from = run.a, to = run.b, n = 1; const done = () => { if (n > 1) keep.set(run.e.id, { t: "line", a: add(f.a, mul(u, from)), b: add(f.a, mul(u, to)) }); };
      for (const s of spans.slice(1)) if (s.a <= to + 1e-4) { gone.push(s.e.id); to = Math.max(to, s.b); n++; } else { done(); run = s; from = s.a; to = s.b; n = 1; } done(); continue;
    }
    const whole = l.find((e) => e.t === "circle"); if (whole) { gone.push(...l.filter((e) => e !== whole).map((e) => e.id)); continue; }
    const m = joinArcs(l as Extract<Ent, { t: "arc" }>[], false); m.forEach((g) => { gone.push(...g.from.slice(1).map((e) => e.id)); if (g.from.length > 1) keep.set(g.from[0].id, g.to); });
  }
  return { keep, gone };
}
/** Arcs of one circle, merged where they meet; with `bridge`, across the gaps too, leaving the widest open. */
export function joinArcs<T extends Extract<Shape, { t: "arc" }>>(l: T[], bridge: boolean): { to: Shape; from: T[] }[] {
  const f = l[0], s = l.map((e) => ({ e, a: norm(e.s), w: turn(e.s, e.e) })).sort((x, y) => x.a - y.a), runs: { a: number; b: number; from: T[] }[] = [];
  for (const x of s) { const r = runs.at(-1); if (r && x.a <= r.b + 1e-6) { r.b = Math.max(r.b, x.a + x.w); r.from.push(x.e); } else runs.push({ a: x.a, b: x.a + x.w, from: [x.e] }); }
  while (runs.length > 1 && runs.at(-1)!.b >= runs[0].a + TAU - 1e-6) { const z = runs.pop()!; runs[0] = { a: z.a - TAU, b: Math.max(z.b - TAU, runs[0].b), from: [...z.from, ...runs[0].from] }; }
  if (bridge && runs.length > 1) { const gaps = runs.map((r, i) => (i + 1 < runs.length ? runs[i + 1].a : runs[0].a + TAU) - r.b), k = gaps.indexOf(Math.max(...gaps)), a = runs[(k + 1) % runs.length].a, b = runs[k].b; return [{ to: { t: "arc", c: f.c, r: f.r, s: norm(a), e: norm(b) }, from: l }]; }
  return runs.map((r) => ({ to: r.b - r.a >= TAU - 1e-6 ? { t: "circle", c: f.c, r: f.r } : { t: "arc", c: f.c, r: f.r, s: norm(r.a), e: norm(r.b) }, from: r.from }));
}
/** The pieces of a smooth curve as Bézier control points, end to end. */
export function beziers(pts: P[], closed: boolean): P[] {
  const n = pts.length, g = (i: number): P => closed ? pts[(i + n) % n] : i < 0 ? sub(mul(pts[0], 2), pts[1]) : i >= n ? sub(mul(pts[n - 1], 2), pts[n - 2]) : pts[i], out: P[] = [pts[0]];
  if (n < 3) return [pts[0], add(pts[0], mul(sub(pts[1], pts[0]), 1 / 3)), add(pts[0], mul(sub(pts[1], pts[0]), 2 / 3)), pts[1]];
  for (let i = 0; i < (closed ? n : n - 1); i++) out.push(add(g(i), mul(sub(g(i + 1), g(i - 1)), 1 / 6)), sub(g(i + 1), mul(sub(g(i + 2), g(i)), 1 / 6)), g(i + 1));
  return out;
}
/** The line touching two circles (or a circle and a point, radius 0), nearest to two picks. */
export function tangent(c1: P, r1: number, p1: P, c2: P, r2: number, p2: P): [P, P] | null {
  const D = sub(c2, c1), d = len(D); let best: [P, P] | null = null, least = Infinity; if (d < 1e-9) return null;
  for (const s1 of [1, -1]) for (const s2 of [1, -1]) for (const w of [1, -1]) {
    const k = (s2 * r2 - s1 * r1) / d; if (Math.abs(k) > 1) continue;
    const u = unit(D), n = add(mul(u, k), mul(left(u), w * Math.sqrt(1 - k * k))), a = sub(c1, mul(n, s1 * r1)), b = sub(c2, mul(n, s2 * r2)), m = dist(a, p1) + dist(b, p2);
    if (m < least) { least = m; best = [a, b]; }
  }
  return best;
}
