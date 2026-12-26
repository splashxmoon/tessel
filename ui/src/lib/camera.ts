/** Where the camera stands and how it moves, as plain sums: turning and zooming about a point, and gliding from one view to another. Z is up. */
export type V3 = [number, number, number];
/** Where the camera is and what it looks at. */
export type Eye = { at: V3; to: V3 };
/** A part of the window, in pixels. */
export type Room = { x0: number; y0: number; x1: number; y1: number };

const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const add = (a: V3, b: V3, k = 1): V3 => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
const size = (a: V3) => Math.hypot(a[0], a[1], a[2]);
export const far = (e: Eye) => size(sub(e.at, e.to));
/** Looking straight down still has a left and a right this close to the pole. */
const POLE = 1e-4;

/** Turns `v` about an axis of length 1. */
function spin(v: V3, k: V3, a: number): V3 {
  const c = Math.cos(a), s = Math.sin(a), d = (v[0] * k[0] + v[1] * k[1] + v[2] * k[2]) * (1 - c);
  return [
    v[0] * c + (k[1] * v[2] - k[2] * v[1]) * s + k[0] * d,
    v[1] * c + (k[2] * v[0] - k[0] * v[2]) * s + k[1] * d,
    v[2] * c + (k[0] * v[1] - k[1] * v[0]) * s + k[2] * d,
  ];
}

/** Goes round `about`, which stays where it is on the screen: `round` about the upright, `over` towards the pole below. */
export function turn(e: Eye, about: V3, round: number, over: number): Eye {
  const n = sub(e.at, e.to), r = size(n), flat = Math.hypot(n[0], n[1]);
  const lean = Math.acos(Math.max(-1, Math.min(1, n[2] / r))), by = Math.max(POLE, Math.min(Math.PI - POLE, lean + over)) - lean;
  // To the right on the screen.
  const right: V3 = flat > 0 ? [-n[1] / flat, n[0] / flat, 0] : [1, 0, 0];
  const go = (p: V3) => add(about, spin(spin(sub(p, about), right, by), [0, 0, 1], round));
  return { at: go(e.at), to: go(e.to) };
}

/** Comes `k` times as near to `about` (a half is twice as near), which stays where it is on the screen. */
export function zoom(e: Eye, about: V3, k: number, near = 0.05, most = 1e5): Eye {
  const d = far(e), f = Math.max(near, Math.min(most, d * k)) / d;
  return { at: add(about, sub(e.at, about), f), to: add(about, sub(e.to, about), f) };
}

/** Looks at the depth of `p` without anything moving on the screen, so that sliding keeps `p` under the hand. */
export function focus(e: Eye, p: V3): Eye {
  const n = sub(e.to, e.at), d = size(n), v = sub(p, e.at), depth = (v[0] * n[0] + v[1] * n[1] + v[2] * n[2]) / d;
  return depth > d * 1e-3 ? { at: e.at, to: add(e.at, n, depth / d) } : e;
}

/** Part of the way from one view to another, going round the model rather than through it. */
export function glide(a: Eye, b: Eye, k: number): Eye {
  if (k >= 1) return b;
  const m = sub(a.at, a.to), n = sub(b.at, b.to), p = size(m), q = size(n);
  const lean = (v: V3, r: number) => Math.acos(Math.max(-1, Math.min(1, v[2] / r))), way = (v: V3) => Math.atan2(v[1], v[0]);
  let round = way(n) - way(m);
  round -= Math.round(round / (2 * Math.PI)) * 2 * Math.PI;
  const r = p * (q / p) ** k, l = lean(m, p) + (lean(n, q) - lean(m, p)) * k, w = way(m) + round * k;
  const to = add(a.to, sub(b.to, a.to), k);
  return { at: add(to, [Math.sin(l) * Math.cos(w) * r, Math.sin(l) * Math.sin(w) * r, Math.cos(l) * r]), to };
}
/** A view of a drawing: its middle, and pixels to a unit. */
export type Flat = { x: number; y: number; k: number };
/** Part of the way between two views of a drawing. What both show stays in the picture all the way. */
export function glideFlat(a: Flat, b: Flat, k: number): Flat {
  if (k >= 1) return b;
  const z = a.k * (b.k / a.k) ** k, p = 1 / a.k, q = 1 / b.k, w = Math.abs(q / p - 1) < 1e-6 ? k : (1 / z - p) / (q - p);
  return { k: z, x: a.x + (b.x - a.x) * w, y: a.y + (b.y - a.y) * w };
}
/** Quick off, and coming softly to rest. */
export const ease = (k: number) => 1 - (1 - Math.max(0, Math.min(1, k))) ** 4;
/** How much of what is left to do is done in `ms`, whatever the screen's rate. */
export const soft = (ms: number, slow = 45) => 1 - Math.exp(-ms / slow);

/** Whether points on the screen are all in the room and not lost in it. */
export function framed(pts: [number, number][], r: Room, least = 0.15): boolean {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const [x, y] of pts) { x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y); }
  return x0 >= r.x0 && y0 >= r.y0 && x1 <= r.x1 && y1 <= r.y1 && Math.max((x1 - x0) / (r.x1 - r.x0), (y1 - y0) / (r.y1 - r.y0)) >= least;
}
/** The nearest place in the room, and whether the point was outside it. */
export function pin(p: [number, number], r: Room, pad = 0): { at: [number, number]; off: boolean } {
  const hold = (v: number, a: number, b: number) => (a > b ? (a + b) / 2 : Math.max(a, Math.min(b, v)));
  const at: [number, number] = [hold(p[0], r.x0 + pad, r.x1 - pad), hold(p[1], r.y0 + pad, r.y1 - pad)];
  return { at, off: Math.hypot(at[0] - p[0], at[1] - p[1]) > 0.5 };
}
