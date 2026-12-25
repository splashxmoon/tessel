/** The stress check past one push on one part: the other ways to hold and to
 *  push, several parts and the screws between them, how a part is printed,
 *  and a load that comes and goes. What the core says of them is put into
 *  words in strengthsays.ts. */
import type { Vec3 } from "./api";
import type { HoldPick, PushPick, StressSetup } from "./sim";

// ---- What was picked ----

export type HoldKind = "fixed" | "slide" | "moved" | "spring";
export const HOLDS: { value: HoldKind; label: string; description: string }[] = [
  { value: "fixed", label: "Cannot move", description: "Bolted, glued or welded down" },
  { value: "slide", label: "Can only slide", description: "Lies on something smooth, or is cut there at a mirror plane" },
  { value: "spring", label: "Rests on something soft", description: "Rubber feet, or a part that gives" },
  { value: "moved", label: "Is moved by a set amount", description: "Pressed in, pulled or bent to a place" },
];
export type PushKind = "force" | "pressure" | "bearing" | "torque" | "remote";
export const PUSHES: { value: PushKind; label: string; description: string }[] = [
  { value: "force", label: "A push or a pull", description: "On a spot of this face" },
  { value: "pressure", label: "Pressure", description: "Air, water or a spread load on the whole face" },
  { value: "bearing", label: "A pin or shaft in this hole", description: "It presses on one side of the hole" },
  { value: "torque", label: "A turning push", description: "A motor or a wrench turns this face" },
  { value: "remote", label: "A push from further off", description: "Something stiff on this face carries it, such as a long arm" },
];

export const len = (a: Vec3) => Math.hypot(...a);
const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const cross = (a: Vec3, b: Vec3): Vec3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const along = (p: Vec3, d: Vec3, k: number): Vec3 => [p[0] + d[0] * k, p[1] + d[1] * k, p[2] + d[2] * k];
const point = (l: Float32Array, i: number): Vec3 => [l[i * 3], l[i * 3 + 1], l[i * 3 + 2]];

/** The line a round face goes round, or null when it goes round none. */
export function axisOf(pts: Float32Array): Vec3 | null {
  const ns: Vec3[] = [];
  for (let i = 0; i + 2 < pts.length / 3; i += 3) {
    const n = cross(sub(point(pts, i + 1), point(pts, i)), sub(point(pts, i + 2), point(pts, i))), l = len(n);
    if (l > 1e-9) ns.push([n[0] / l, n[1] / l, n[2] / l]);
  }
  if (!ns.length) return null;
  const far = ns.reduce((a, b) => (len(cross(ns[0], b)) > len(cross(ns[0], a)) ? b : a)), w = cross(ns[0], far), l = len(w);
  if (l < 0.1) return null;
  const axis: Vec3 = [w[0] / l, w[1] / l, w[2] / l];
  return ns.every((n) => Math.abs(dot(n, axis)) < 0.03) ? axis : null;
}

/** A round face that goes round a line: a hole, or the outside of a peg. */
export type Round = { axis: Vec3; mid: Vec3; r: number; /** The two ends of its axis. */ ends: [Vec3, Vec3]; hole: boolean };
export function roundOf(pts: Float32Array): Round | null {
  const axis = axisOf(pts);
  if (!axis) return null;
  const n = pts.length / 3, up = Array.from({ length: n }, (_, i) => dot(point(pts, i), axis)), lo = Math.min(...up), hi = Math.max(...up);
  const flat = Array.from({ length: n }, (_, i) => along(point(pts, i), axis, -up[i]));
  const a = flat[0], b = flat.reduce((x, y) => (len(sub(y, a)) > len(sub(x, a)) ? y : x)), c = flat.reduce((x, y) => (len(cross(sub(y, a), sub(b, a))) > len(cross(sub(x, a), sub(b, a))) ? y : x));
  const ab = sub(b, a), ac = sub(c, a), w = cross(ab, ac), ww = dot(w, w);
  if (ww < 1e-9) return null;
  const u = cross(w, ab), v = cross(ac, w), kc = dot(ac, ac), kb = dot(ab, ab), at = along(along(a, u, kc / (2 * ww)), v, kb / (2 * ww)), r = len(sub(a, at));
  if (!flat.every((p) => Math.abs(len(sub(p, at)) - r) < 0.01 * r + 0.005)) return null;
  const t = cross(sub(point(pts, 1), point(pts, 0)), sub(point(pts, 2), point(pts, 0)));
  return { axis, mid: along(at, axis, (lo + hi) / 2), r, ends: [along(at, axis, lo), along(at, axis, hi)], hole: dot(t, sub(flat[0], at)) < 0 };
}

/** What about a picked face the core needs to find it again. */
export type FaceBox = { lo: Vec3; hi: Vec3; /** Which way a flat face looks. */ n?: Vec3; flat?: boolean; /** What a round one goes round. */ axis?: Vec3 | null };
const straight = (n: Vec3) => n.some((v) => Math.abs(v) > 0.9999);
/** The box round a face, a hair over it; along the axis of a round face a hair under, so that the flat faces at its ends stay out of it. */
function box(f: FaceBox) {
  const pad = (k: number) => (!f.flat && f.axis && Math.abs(f.axis[k]) > 0.9999 ? -0.02 : 0.02);
  return { lo: f.lo.map((v, k) => +(v - pad(k)).toFixed(4)) as Vec3, hi: f.hi.map((v, k) => +(v + pad(k)).toFixed(4)) as Vec3, ...(f.flat && f.n ? { facing: f.n } : {}) };
}

export type Hold = "Floor" | { [kind: string]: object };
export type Load = { [kind: string]: object };
export function holdAsk(h: HoldPick): Hold {
  const kind = h.kind ?? "fixed", b = box(h);
  if (kind === "slide") return { Slide: b };
  if (kind === "moved") return { Moved: { ...b, mm: h.mm ?? [0, 0, 0] } };
  if (kind === "spring") return { Spring: { ...b, n_per_mm: h.stiff ?? 100 } };
  // A slanted face shares its box with others.
  if (h.flat && h.n && !straight(h.n)) return { Face: { lo: b.lo, hi: b.hi, facing: h.n } };
  if (!h.flat && h.axis) return { Box: { lo: b.lo, hi: b.hi } };
  return { Box: { lo: h.lo, hi: h.hi } };
}
export function pushAsk(p: PushPick, way: Vec3): Load {
  const kind = p.kind ?? "force", newtons = way.map((v) => +(v * p.newtons).toFixed(6) + 0) as Vec3;
  if (kind === "force" || !p.lo || !p.hi) return { Force: { at: p.at, newtons, spread_mm: p.spread } };
  const b = box(p as FaceBox);
  if (kind === "pressure") return { Press: { ...b, pascals: (p.bar ?? 1) * 1e5 } };
  if (kind === "bearing") return { Bearing: { lo: b.lo, hi: b.hi, newtons } };
  if (kind === "torque") return { Carry: { ...b, newton_metres: way.map((v) => +(v * (p.nm ?? 1)).toFixed(6) + 0) } };
  return { Carry: { ...b, at: p.from ?? p.at, newtons } };
}

// ---- Several parts, screws, print, repeats, spin ----

export type Fit = "bonded" | "touch" | "apart";
export type Joint = { a: string; b: string; fit: Fit; friction: number };
export type ScrewPick = { id: number; size: string; from: Vec3; to: Vec3; preload: number; grade: string };
export type PrintPick = { up: "x" | "y" | "z"; walls: number; line: number; infill: number };
export type RepeatPick = { low: number; times: number; finish: string };
export type SpinPick = { axis: "x" | "y" | "z"; centre: Vec3; rpm: number };
export type Extra = { /** "" takes all parts as one solid piece. */ between: "" | "bonded" | "touch"; friction: number; joints: Joint[]; screws: ScrewPick[]; print: PrintPick | null; repeat: RepeatPick | null; spin: SpinPick | null };
export const EXTRA: Extra = { between: "", friction: 0.2, joints: [], screws: [], print: null, repeat: null, spin: null };
export const PRINT: PrintPick = { up: "z", walls: 3, line: 0.42, infill: 0.2 };
export const REPEAT: RepeatPick = { low: 0, times: 1e6, finish: "machined" };
const unit = (a: "x" | "y" | "z"): Vec3 => [+(a === "x"), +(a === "y"), +(a === "z")];

/** What the core is asked beside holds and loads. Parts, joints and screws only when all the parts are looked at. */
export function extraAsk(s: Pick<StressSetup, "part" | "extra">) {
  const e = s.extra, apart = !s.part && e.between !== "";
  return {
    ...(apart ? { between: e.between, ...(e.between === "touch" && e.friction ? { friction: e.friction } : {}), ...(e.joints.length ? { joints: e.joints } : {}), ...(e.screws.length ? { screws: e.screws.map((w) => ({ size: w.size, from: w.from, to: w.to, preload_n: w.preload, class: w.grade })) } : {}) } : {}),
    ...(e.print ? { print: { up: unit(e.print.up), walls: e.print.walls, line_mm: e.print.line, infill: e.print.infill } } : {}),
    ...(e.repeat ? { repeat: { low: e.repeat.low, times: e.repeat.times, finish: e.repeat.finish } } : {}),
  };
}
/** The same out of a check that was made, to tell the agent. */
export const alsoAsked = (a: object) => Object.fromEntries(["between", "friction", "joints", "screws", "print", "repeat"].map((k) => [k, (a as Record<string, unknown>)[k]]).filter(([, v]) => v && !(Array.isArray(v) && !v.length)));
export const spinAsk = (e: Extra): Load[] => (e.spin ? [{ Spin: { axis: unit(e.spin.axis), centre: e.spin.centre, rpm: e.spin.rpm } }] : []);
/** Whether something here works the part even with no push on it. */
export const works = (s: Pick<StressSetup, "part" | "extra" | "holds">) => !!s.extra.spin || (!s.part && s.extra.between !== "" && s.extra.screws.some((w) => w.preload > 0)) || s.holds.some((h) => h.kind === "moved" && h.mm?.some((v) => v !== 0));

/** Size, the area that carries the pull (ISO 898-1), mm². The core has the same list. */
export const SIZES: [string, number][] = [["M2", 2.07], ["M2.5", 3.39], ["M3", 5.03], ["M4", 8.78], ["M5", 14.2], ["M6", 20.1], ["M8", 36.6], ["M10", 58], ["M12", 84.3], ["M16", 157], ["M20", 245], ["M24", 353]];
export const GRADES: [string, number][] = [["8.8", 580], ["10.9", 830], ["12.9", 970], ["A2-70", 450], ["A4-80", 600]];
export const across = (size: string) => +size.slice(1);
/** What tightening to a pull takes on a dry screw, N m: a fifth of its size times the pull (Shigley). Oil halves it. */
export const torque = (size: string, pull: number) => (0.2 * across(size) * pull) / 1000;
/** A third of what the screw can take: hand tight, and safe in soft parts. */
export const usual = (size: string, grade: string) => { const n = 0.33 * (SIZES.find((s) => s[0] === size)?.[1] ?? 5) * (GRADES.find((g) => g[0] === grade)?.[1] ?? 580), k = 10 ** Math.max(0, Math.floor(Math.log10(n)) - 1); return Math.round(n / k) * k; };

/** A screw through two holes: its head on the far side of the first, its tip at the far end of the second. Words when they do not line up. */
export function screwOf(id: number, head: Round, thread: Round): ScrewPick | string {
  const off = sub(thread.mid, head.mid), out = len(along(off, head.axis, -dot(off, head.axis)));
  if (Math.abs(dot(head.axis, thread.axis)) < 0.999 || out > 0.25 * head.r + 0.1) return "Those two holes are not in line. Click two holes that one screw goes through.";
  const [from] = [...head.ends].sort((a, b) => len(sub(b, thread.mid)) - len(sub(a, thread.mid))), [to] = [...thread.ends].sort((a, b) => len(sub(b, from)) - len(sub(a, from)));
  // It passes through the first hole; the second may be drawn at the drill's size, about a fifth smaller.
  const fits = SIZES.filter(([n]) => across(n) <= 2 * head.r + 0.05 && across(n) <= 2 * thread.r * 1.25 + 0.05), size = fits.at(-1)?.[0];
  if (!size) return "Those holes are too small for a screw of 2 mm.";
  return { id, size, from, to, preload: usual(size, "8.8"), grade: "8.8" };
}

// ---- What came out ----

export type More = {
  grids: { cell_mm: number; cells: number; max_move_mm: number; max_stress_mpa: number; clear_mpa: number | null }[];
  clear: { stress_mpa: number; at: Vec3; safety: number; off_mm: number; error: number | null } | null;
  corner: { at: Vec3; stress_mpa: number } | null;
  parts: { name: string; material: string; max_stress_mpa: number; max_stress_at: Vec3; safety: number; max_move_mm: number }[];
  joints: { a: string; b: string; fit: Fit; friction: number; area_mm2: number; closed: number; press_n: number; along_n: number; slip_mm: number; sliding: number }[];
  screws: { size: string; class: string; preload_n: number; pull_n: number; shear_n: number; stress_mpa: number; proof_mpa: number; safety: number }[];
  holds: Vec3[];
  print: { safety: [number, number]; across: [number, number]; layers_first: boolean; ways: { up: Vec3; safety: [number, number] }[]; source: string } | null;
  life: { times: [number | null, number | null]; enough: "yes" | "maybe" | "no"; wanted: number; amplitude_mpa: number; mean_mpa: number; at: Vec3; factors: [string, number][]; source: string } | null;
  past: { share: number; strain: number; says: string } | null;
};
