/** What a sketch is made of, as the core reads and writes it. */
import * as G from "../draft/geom.ts";
import type { P, Shape } from "../draft/geom.ts";

export type Kind = "point" | "line" | "circle" | "arc" | "ellipse" | "spline";
/** The words a thing had in the script, so what did not change is not written again. */
type Kept = { nth: number; raw: string; was: string } | null;
/** Points in order: ends of a line; middle of a circle; middle, start, end of an arc (anticlockwise); middle and tip of an ellipse. */
export type Geo = { id: string; kind: Kind; pts: P[]; r: number; guide: boolean; closed: boolean; kept?: Kept };
export type Size = { v: number; text: string };
export type Rule = {
  ask: string; on: string[]; sizes: Size[]; at: P | null; kept?: Kept;
  /** Suggested while drawing: it goes again without a word when it says nothing new. */
  soft?: boolean;
};
export type Doc = { geos: Geo[]; rules: Rule[]; /** New sizes of the part, as lines of the script. */ params: string[] };
export type State = "settled" | "free" | "clash";
export type Open = { at: P; what: string; near: [string, number] | null };
export type Areas = { shape: P[][]; area: number; open: Open[] };
export type Solved = { geos: Geo[]; ok: boolean; free: number; states: State[]; points: boolean[][]; repeats: { rule: number; with: number[] }[]; clashes: number[][]; sizes: (number | null)[]; areas: Areas };
export type Pull = { what: string; to: P };
export type Solver = {
  solve(d: Doc): Promise<Solved>;
  drag(d: Doc, pulls: Pull[]): Promise<{ geos: Geo[]; areas: Areas } | null>;
  /** What a formula comes to, with the sizes the script and `params` have. */
  value(text: string, params: string[]): Promise<number>;
};
/** Where the sketch lies in space. */
export type Plane = { at: G3; x: G3; y: G3; n: G3 };
export type G3 = [number, number, number];

export const SIZED = new Set(["length", "distance", "distance_x", "distance_y", "angle", "radius", "diameter"]);
export const isSize = (r: Rule) => SIZED.has(r.ask);
export const measures = (r: Rule) => isSize(r) && !r.sizes.length;
export const rule = (ask: string, on: string[], more: Partial<Rule> = {}): Rule => ({ ask, on, sizes: [], at: null, ...more });
export const soft = (ask: string, ...on: string[]): Rule => rule(ask, on, { soft: true });
export const size = (v: number, text = ""): Size => ({ v, text });
export const geo = (id: string, kind: Kind, pts: P[], r = 0): Geo => ({ id, kind, pts, r, guide: false, closed: false });
/** The middle and the axes of the plane, which rules and sizes can hold on to. */
export const FRAME: Geo[] = [geo("origin", "point", [[0, 0]]), geo("x_axis", "line", [[-1e4, 0], [1e4, 0]]), geo("y_axis", "line", [[0, -1e4], [0, 1e4]])];
export const find = (d: Doc, name: string): Geo | undefined => { const id = owner(name); return d.geos.find((g) => g.id === id) ?? FRAME.find((g) => g.id === id); };

/** The names of its points, in the order of `pts`. */
export function names(g: Geo): string[] {
  const n = { point: [""], line: ["start", "end"], circle: ["centre"], arc: ["centre", "start", "end"], ellipse: ["centre", "tip"], spline: g.pts.map((_, i) => `p${i + 1}`) }[g.kind];
  return n.map((x) => (x ? `${g.id}.${x}` : g.id));
}
export const owner = (name: string) => name.split(".")[0];
/** The two loose ends of a curve that has them. */
export function tips(g: Geo): string[] {
  const n = names(g);
  return g.kind === "line" ? n : g.kind === "arc" ? n.slice(1) : g.kind === "spline" && !g.closed ? [n[0], n[n.length - 1]] : [];
}
export function where(d: Doc, name: string): P | null {
  if (name === "origin") return [0, 0];
  const g = d.geos.find((x) => x.id === owner(name));
  if (!g) return null;
  const [, part] = name.split(".");
  if (!part || part === "centre" || part === "center") return g.kind === "line" || g.kind === "spline" ? null : g.pts[0];
  if (g.kind === "spline" && part === "start") return g.pts[0];
  if (g.kind === "spline" && part === "end") return g.pts[g.pts.length - 1];
  return g.pts[names(g).indexOf(name)] ?? null;
}
/** The same thing as the drawing board knows it, to cut, offset and measure with. */
export function shape(g: Geo): Shape {
  const [a, b, c] = g.pts;
  switch (g.kind) {
    case "point": return { t: "point", at: a };
    case "line": return { t: "line", a, b };
    case "circle": return { t: "circle", c: a, r: g.r };
    case "arc": return { t: "arc", c: a, r: G.dist(a, b), s: G.norm(G.angle(a, b)), e: G.norm(G.angle(a, c)) };
    case "ellipse": { const m = G.sub(b, a); return { t: "ellipse", c: a, major: m, ratio: g.r / Math.max(1e-9, G.len(m)), s: 0, e: G.TAU }; }
    case "spline": return { t: "spline", pts: g.pts, closed: g.closed };
  }
}
/** Back again, for the shapes a sketch has. */
export function unshape(id: string, s: Shape): Geo | null {
  if (s.t === "line") return geo(id, "line", [s.a, s.b]);
  if (s.t === "circle") return geo(id, "circle", [s.c], s.r);
  if (s.t === "arc") return geo(id, "arc", [s.c, G.polar(s.c, s.s, s.r), G.polar(s.c, s.e, s.r)], s.r);
  if (s.t === "point") return geo(id, "point", [s.at]);
  return null;
}
export const round = (g: Geo) => g.kind === "circle" || g.kind === "arc";
const FLAT = new WeakMap<Geo, P[]>();
export function flat(g: Geo): P[] {
  let l = FLAT.get(g);
  if (!l) FLAT.set(g, (l = g.kind === "point" ? [] : G.flatten(shape(g), 0.004 * Math.max(1, G.dist(g.pts[0], g.pts.at(-1)!), g.r))));
  return l;
}
/** The middle of a curve, and the way square to it there. */
export function middle(g: Geo): { p: P; n: P } {
  if (g.kind === "point") return { p: g.pts[0], n: [0, 1] };
  if (g.kind === "circle") return { p: G.polar(g.pts[0], Math.PI / 4, g.r), n: [Math.SQRT1_2, Math.SQRT1_2] };
  const l = flat(g), i = Math.max(1, Math.floor(l.length / 2)), a = l[i - 1], b = l[i] ?? a;
  return { p: l.length === 2 ? G.mid(a, b) : a, n: G.left(G.unit(G.sub(b, a))) };
}

/** What each rule does, and the letters that start it. */
export const RULES: Record<string, { ask: string; label: string; short: string; about: string }> = {
  COINCIDENT: { ask: "coincident", label: "Join", short: "COI", about: "Two points in one place, or a point on a curve" },
  HORIZONTAL: { ask: "horizontal", label: "Horizontal", short: "HOR", about: "A line, or two points, level" },
  VERTICAL: { ask: "vertical", label: "Vertical", short: "VER", about: "A line, or two points, upright" },
  PARALLEL: { ask: "parallel", label: "Parallel", short: "PAR", about: "Two lines the same way" },
  PERPENDICULAR: { ask: "perpendicular", label: "Perpendicular", short: "PER", about: "Two lines at a right angle" },
  TANGENT: { ask: "tangent", label: "Tangent", short: "TAN", about: "Two curves that touch smoothly" },
  EQUAL: { ask: "equal", label: "Equal", short: "EQ", about: "Two lines as long, or two rounds as large" },
  CONCENTRIC: { ask: "concentric", label: "Same centre", short: "CON", about: "Two rounds about one centre" },
  MIDPOINT: { ask: "midpoint", label: "Midpoint", short: "MID", about: "A point in the middle of a line" },
  SYMMETRIC: { ask: "symmetric", label: "Symmetric", short: "SYM", about: "Two things mirrored across a line" },
  COLLINEAR: { ask: "collinear", label: "In line", short: "COL", about: "Two lines along one line" },
  FIXED: { ask: "fixed", label: "Fix in place", short: "FIX", about: "It stays where it is" },
};
const LABEL: Record<string, string> = { on: "On a curve", offset: "Offset", shifted: "Copy in a row", turned: "Copy around", length: "Length", distance: "Distance", distance_x: "Distance across", distance_y: "Distance up", angle: "Angle", radius: "Radius", diameter: "Diameter", ...Object.fromEntries(Object.values(RULES).map((r) => [r.ask, r.label])) };
export const label = (r: Rule) => LABEL[r.ask] ?? r.ask;
export const says = (n: string) => n.replace("x_axis", "x axis").replace("y_axis", "y axis").replace(/\.p(\d+)$/, " point $1").replace(".", " ");
