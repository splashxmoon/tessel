/** How choosing and dragging on the canvas behave, in 3D and on the drawing: clicks that go through to what is behind, and drags that catch on what is near. */
import type { V3 } from "./camera.ts";

/** Clicks in one spot go on to the next thing behind, and round again to the first. */
export class Through {
  private last: { x: number; y: number; keys: string; n: number } | null = null;
  /** Which of the things under the pointer, the nearest first, this click means. `deep` skips the first one at once. */
  pick(x: number, y: number, keys: string[], deep = false): number {
    const l = this.last, all = keys.join("\n"), same = !!l && l.keys === all && Math.hypot(x - l.x, y - l.y) < 5;
    const n = keys.length ? (same ? l.n + 1 : deep ? 1 : 0) % keys.length : 0;
    // The place of the first click counts, so a hand that drifts does not carry the pile along.
    this.last = keys.length ? { x: same ? l.x : x, y: same ? l.y : y, keys: all, n } : null;
    return n;
  }
  /** What is chosen came from somewhere else: the next click starts at the front. */
  forget() { this.last = null; }
}

export type Box = { lo: V3; hi: V3; name: string };
/** Where a drag has caught, and why. `line` runs from the thing it lines up with to what is dragged. */
export type Catch = { by: number; why: string; line: [V3, V3] | null };
const LOW = ["left", "front", "bottom"], HIGH = ["right", "back", "top"];

/**
 * What a box dragged `by` along one axis catches on within `reach`: another part's side or
 * middle, the bed, else whole steps. Null when nothing is near.
 */
export function lineUp(own: { lo: V3; hi: V3 }, axis: 0 | 1 | 2, moved: V3, others: Box[], reach: number): Catch | null {
  const lo = own.lo[axis] + moved[axis], hi = own.hi[axis] + moved[axis], mid = (lo + hi) / 2;
  let best: { d: number; why: string; at: number; from: Box | null } | null = null;
  // A little is taken off for what says more: touching before level, level before centred.
  const put = (d: number, why: string, at: number, from: Box | null, less: number) => { if (Math.abs(d) <= reach && (!best || Math.abs(d) + less < Math.abs(best.d))) best = { d, why, at, from }; };
  const away = (b: Box) => [0, 1, 2].reduce((s, k) => (k === axis ? s : s + Math.max(0, b.lo[k] - own.hi[k] - moved[k], own.lo[k] + moved[k] - b.hi[k])), 0);
  if (axis === 2) put(-lo, "On the bed", 0, null, 0);
  // The nearest neighbours first, as the first of two equals stays.
  for (const b of [...others].sort((p, q) => away(p) - away(q))) {
    const l = b.lo[axis], h = b.hi[axis], m = (l + h) / 2, tiny = reach * 0.05;
    put(h - lo, `Against ${b.name}`, h, b, tiny);
    put(l - hi, `Against ${b.name}`, l, b, tiny);
    put(h - hi, `Level with the ${HIGH[axis]} of ${b.name}`, h, b, tiny * 2);
    put(l - lo, `Level with the ${LOW[axis]} of ${b.name}`, l, b, tiny * 2);
    put(m - mid, `Centred on ${b.name}`, m, b, tiny * 3);
  }
  const got = best as { d: number; why: string; at: number; from: Box | null } | null;
  if (!got) return null;
  const p = own.lo.map((v, k) => (v + own.hi[k]) / 2 + moved[k]) as V3, q = got.from ? (got.from.lo.map((v, k) => (v + got.from!.hi[k]) / 2) as V3) : null;
  p[axis] = got.at;
  if (q) q[axis] = got.at;
  return { by: moved[axis] + got.d, why: got.why, line: q && [q, p] };
}
/** To whole steps of the grid, counted from where the thing stands and not from where the drag began. */
export const toGrid = (from: number, by: number, step: number) => Math.round((from + by) / step) * step - from;
