/**
 * Drawing and moving tracks. Everything runs level, upright or at 45 degrees and keeps its room to
 * other nets. A way that is blocked is walked round, or stops short of what is in the way.
 */
import type { Design, P, Track, Via } from "../types.ts";
import { add, clean, cross, dist, elbow, length, nearest, same, simple, spin, sub, toLine, type Shape } from "./geom.ts";
import { every, trackItems, World, type Item, type Pad } from "./world.ts";

export type Way = "round" | "stop";
type Run = { layer: number; width: number; path: P[] };
/** A track being drawn: what is settled, and where the next piece starts. */
export type Route = { net: string; layer: number; width: number; at: P; runs: Run[]; vias: Via[]; /** The slanted piece comes first. */ slant: boolean; /** The step before, for taking a corner back. */ before: Route | null };

const wire = (a: P, b: P, width: number): Shape => ({ pts: [a, b], r: width / 2 });
export const free = (w: World, path: readonly P[], width: number, layer: number, net: string, but?: (i: Item) => boolean) => { for (let i = 1; i < path.length; i++) if (w.hits(wire(path[i - 1], path[i], width), 1 << layer, net, true, but).length) return false; return true; };

/** What the net's class asks for, or the rules. */
export function sizes(d: Design, net: string) {
  const c = d.rules.classes[d.nets.find((n) => n.name === net)?.class ?? ""];
  return { track: Math.max(d.rules.track, c?.track ?? 0), drill: d.rules.drill, via: d.rules.via };
}
/** Start on copper that belongs to a net. Says why not otherwise. */
export function begin(d: Design, from: { at: P; item: Item } | null, layer: number, width: number | null): Route | string {
  if (!from) return "Start on a pad, a track or a via.";
  const { item, at } = from;
  if (item.kind === "pad" && (item.of as Pad).bare) return "This hole has no copper to start from.";
  if (!item.net) return "This pad is not joined to anything on the diagram yet.";
  const on = item.layers & (1 << layer) ? layer : 31 - Math.clz32(item.layers & -item.layers);
  return { net: item.net, layer: on, width: Math.max(width ?? 0, sizes(d, item.net).track), at, runs: [], vias: [], slant: true, before: null };
}

/** As far along a path as there is room. */
function short(w: World, path: P[], r: Route): P[] {
  const out: P[] = [path[0]];
  for (let i = 1; i < path.length; i++) {
    const a = path[i - 1], b = path[i];
    if (w.clear(wire(a, b, r.width), 1 << r.layer, r.net)) { out.push(b); continue; }
    let lo = 0, hi = 1;
    for (let n = 0; n < 12; n++) { const m = (lo + hi) / 2, c: P = [a[0] + (b[0] - a[0]) * m, a[1] + (b[1] - a[1]) * m]; if (w.clear(wire(a, c, r.width), 1 << r.layer, r.net)) lo = m; else hi = m; }
    if (lo > 0) out.push([a[0] + (b[0] - a[0]) * lo, a[1] + (b[1] - a[1]) * lo]);
    break;
  }
  return simple(out);
}
/** Fewer and shorter pieces wherever there is room for them. */
export function pull(w: World, path: P[], width: number, layer: number, net: string): P[] {
  let p = simple(path);
  for (let again = 0; again < 4; again++) {
    let better = false;
    for (let i = 0; i < p.length - 2; i++) for (let j = p.length - 1; j > i + 1; j--) {
      const was = p.slice(i, j + 1), l = length(was);
      const cut = [elbow(p[i], p[j], true), elbow(p[i], p[j], false)].filter((c) => { const m = length(c); return m <= l + 1e-6 && (c.length < was.length || m < l - 1e-6) && free(w, c, width, layer, net); }).sort((a, b) => a.length - b.length)[0];
      if (cut) { p = simple([...p.slice(0, i), ...cut, ...p.slice(j + 1)]); better = true; break; }
    }
    if (!better) break;
  }
  return p;
}

const EIGHT = Array.from({ length: 8 }, (_, i) => [Math.round(Math.cos((i * Math.PI) / 4)), Math.round(Math.sin((i * Math.PI) / 4))]);
/**
 * A way round what blocks the straight one: the shortest on a fine lattice laid from the start,
 * then pulled tight. Where the end cannot be reached it goes as near as it can. `ms` keeps it in step with the hand.
 */
export function walk(w: World, a: P, b: P, width: number, layer: number, net: string, most = 5000, ms = Infinity): { path: P[]; whole: boolean } {
  const far = dist(a, b), step = Math.max(0.1, Math.min(0.5, far / 80)), me = 1 << layer, r = width / 2;
  const at = (x: number, y: number): P => [a[0] + x * step, a[1] + y * step], tx = (b[0] - a[0]) / step, ty = (b[1] - a[1]) / step;
  const guess = (x: number, y: number) => { const u = Math.abs(x - tx), v = Math.abs(y - ty); return Math.max(u, v) + 0.4142 * Math.min(u, v); };
  type Node = { x: number; y: number; g: number; f: number; dir: number; from: Node | null; slack: number; shut: boolean };
  const all = new Map<number, Node>(), heap: Node[] = [];
  const push = (n: Node) => { let i = heap.push(n) - 1; while (i) { const u = (i - 1) >> 1; if (heap[u].f <= n.f) break; heap[i] = heap[u]; i = u; } heap[i] = n; };
  const pop = () => { const top = heap[0], n = heap.pop()!; if (heap.length) { let i = 0; for (;;) { let c = 2 * i + 1; if (c >= heap.length) break; if (c + 1 < heap.length && heap[c + 1].f < heap[c].f) c++; if (heap[c].f >= n.f) break; heap[i] = heap[c]; i = c; } heap[i] = n; } return top; };
  const room = step * 3, slack = (p: P) => w.slack(p, r, me, net, room), id = (x: number, y: number) => (x + 20000) * 40001 + y + 20000;
  // An end that is itself blocked is reached as soon as we stand beside it.
  const blocked = slack(b), near = blocked < 0 ? (-blocked + step) / step : 0;
  const start: Node = { x: 0, y: 0, g: 0, f: guess(0, 0), dir: -1, from: null, slack: slack(a), shut: false };
  all.set(id(0, 0), start); push(start);
  let best = start, close = guess(0, 0), tail: P[] | null = null, count = 0;
  const until = ms === Infinity ? ms : performance.now() + ms;
  while (heap.length && count < most) {
    if (!(count & 63) && until !== Infinity && performance.now() > until) break;
    const n = pop(); if (n.shut) continue; n.shut = true; count++;
    const h = guess(n.x, n.y); if (h < close) { close = h; best = n; }
    if (near && h <= near) break;
    if (!near && h < 6) { const p = at(n.x, n.y), t = [elbow(p, b, true), elbow(p, b, false)].find((c) => free(w, c, width, layer, net)); if (t) { best = n; tail = t; break; } }
    for (let d = 0; d < 8; d++) {
      const [dx, dy] = EIGHT[d], turn = n.dir < 0 ? 0 : Math.min((d - n.dir + 8) % 8, (n.dir - d + 8) % 8);
      if (turn > 2) continue;
      const x = n.x + dx, y = n.y + dy, l = dx && dy ? 1.4142 : 1, g = n.g + l + turn * 0.35, k = id(x, y); let m = all.get(k);
      if (m && (m.shut || m.g <= g)) continue;
      if (!m) { m = { x, y, g: Infinity, f: 0, dir: d, from: null, slack: slack(at(x, y)), shut: false }; all.set(k, m); }
      if (m.slack < -1e-4 || m.g <= g) continue;
      if (Math.max(m.slack, n.slack) < l * step && !w.clear(wire(at(n.x, n.y), at(x, y), width), me, net)) continue;
      const next = { ...m, g, f: g + guess(x, y) * 1.05, dir: d, from: n }; all.set(k, next); push(next);
    }
  }
  const back: P[] = []; for (let n: Node | null = best; n; n = n.from) back.unshift(clean(at(n.x, n.y)));
  back[0] = a;
  return { path: pull(w, [...back, ...(tail ?? []).slice(1)], width, layer, net), whole: !!tail };
}
/** The piece from where the route stands to the pointer. */
export function lead(w: World, r: Route, to: P, way: Way, ms = Infinity): P[] {
  if (same(r.at, to)) return [r.at];
  const two = [elbow(r.at, to, r.slant), elbow(r.at, to, !r.slant)];
  for (const p of two) if (free(w, p, r.width, r.layer, r.net)) return p;
  if (way === "round") { const p = walk(w, r.at, to, r.width, r.layer, r.net, 5000, ms).path; if (p.length > 1) return p; }
  return two.map((p) => short(w, p, r)).sort((a, b) => dist(a[a.length - 1], to) - dist(b[b.length - 1], to))[0];
}
/** Settle a piece. Pieces on the same layer and of the same width grow one track. */
export function fix(r: Route, path: P[]): Route {
  if (path.length < 2) return r;
  const last = r.runs[r.runs.length - 1], grows = last && last.layer === r.layer && last.width === r.width && same(last.path[last.path.length - 1], path[0]);
  const run = { layer: r.layer, width: r.width, path: simple(grows ? [...last.path, ...path.slice(1)] : path).map(clean) }, end = run.path[run.path.length - 1];
  return { ...r, at: end, runs: [...(grows ? r.runs.slice(0, -1) : r.runs), run], before: r };
}
/** Go on along another layer, through a via where the route stands. */
export function hop(w: World, r: Route, layer: number): Route | string {
  if (layer === r.layer) return r;
  const s = sizes(w.design, r.net), here = catches1(w, r) || r.vias.some((v) => same(v.at, r.at));
  if (here) return { ...r, layer, before: r };
  const shape: Shape = { pts: [r.at], r: s.via / 2 };
  if (!w.clear(shape, every(w.layers), r.net)) return "There is no room for a via here.";
  return { ...r, layer, vias: [...r.vias, { net: r.net, at: r.at, drill: s.drill, size: s.via, fixed: false }], before: r };
}
/** Whether the route stands on a hole that already goes through. */
const catches1 = (w: World, r: Route) => w.near([r.at[0] - 0.01, r.at[1] - 0.01, r.at[0] + 0.01, r.at[1] + 0.01]).some((i) => i.net === r.net && (i.kind === "via" || (i.kind === "pad" && (i.of as Pad).drill > 0)) && same(r.at, (i.of as Via | Pad).at, 0.01));
export const back = (r: Route): Route | null => r.before;
/** The design with the route in it, a via at its end too: it may reach copper on another layer. */
export function finish(d: Design, r: Route): { design: Design; tracks: Track[]; vias: Via[] } {
  const runs = r.runs.filter((x) => x.path.length > 1), tracks: Track[] = runs.map((x) => ({ net: r.net, layer: x.layer, width: x.width, path: x.path, fixed: false }));
  return { design: { ...d, board: { ...d.board, tracks: [...d.board.tracks, ...tracks], vias: [...d.board.vias, ...r.vias] } }, tracks, vias: r.vias };
}

// ---- Moving what is there ----

/** Spots of a track that must stay: where a pad, a via or another track of its net meets it. */
export function anchors(w: World, t: Track): P[] {
  const out: P[] = [];
  for (const s of trackItems(t)) for (const i of w.near(s.box)) {
    if (i.of === t || i.net !== t.net || !(i.layers & (1 << t.layer))) continue;
    const [a, b] = s.shape.pts;
    if (i.kind === "track") { const o = i.of as Track; for (const p of [o.path[0], o.path[o.path.length - 1]]) if (toLine(p, a, b) < Math.max(1e-3, t.width / 2) && !out.some((q) => same(p, q))) out.push(nearest(p, a, b)); }
    else if (i.kind !== "edge") { const p = (i.of as Pad | Via).at; if (toLine(p, a, b) < 1e-3 && !out.some((q) => same(p, q))) out.push(nearest(p, a, b)); }
  }
  return out;
}
/** Slide one piece of a track sideways so that it runs through p. Its neighbours grow or shrink; ends that hold something stay. */
export function slide(path: P[], seg: number, p: P, hold: readonly P[]): P[] {
  const a = path[seg], b = path[seg + 1], u = sub(b, a), l = Math.hypot(u[0], u[1]); if (!l) return path;
  const d: P = [u[0] / l, u[1] / l], off = (p[0] - a[0]) * -d[1] + (p[1] - a[1]) * d[0];
  if (Math.abs(off) < 1e-6) return path;
  const on = add(a, [-d[1] * off, d[0] * off]), stays = (i: number) => i === 0 || i === path.length - 1 || hold.some((q) => same(q, path[i], 1e-3));
  /** The new end on one side: `way` points from the piece's end back into it. */
  const end = (i: number, step: number, way: P): P[] => {
    const v = path[i];
    if (!stays(i)) {
      const n = path[i + step], dir = sub(n, v), x = cross(on, d, v, dir);
      if (x && (x[0] - n[0]) * -dir[0] + (x[1] - n[1]) * -dir[1] > 1e-9) return [x];
      // The neighbour is used up: leave its far end at 45 degrees instead.
      if (x || !stays(i + step)) { const y = slant(n, way); if (y) return [n, y]; }
    }
    const y = slant(v, way); return y ? [v, y] : [v];
  };
  const slant = (from: P, way: P): P | null => { const s = [45, -45].map((t) => spin(way, t)).find((q) => (q[0] * -d[1] + q[1] * d[0]) * ((on[0] - from[0]) * -d[1] + (on[1] - from[1]) * d[0]) > 0); return s ? cross(on, d, from, s) : null; };
  const left = end(seg, -1, d), right = end(seg + 1, 1, [-d[0], -d[1]]), x = left[left.length - 1], y = right[right.length - 1];
  // Both slants met before the piece did: there is nothing left to run along.
  if ((y[0] - x[0]) * d[0] + (y[1] - x[1]) * d[1] < -1e-6) return path;
  const from = (i: number, step: number, list: P[]) => (list.length > 1 && !same(list[0], path[i]) ? i + step : i);
  return simple([...path.slice(0, from(seg, -1, left)), ...left, ...right.toReversed(), ...path.slice(from(seg + 1, 1, right) + 1)]).map(clean);
}
/** Move one corner of a track; the pieces beside it bend to keep to 45 degrees. */
export function corner(path: P[], i: number, p: P): P[] {
  const a = path[i - 1], b = path[i + 1];
  const before = a ? [elbow(a, p, true), elbow(a, p, false)] : [[p]], after = b ? [elbow(p, b, true), elbow(p, b, false)] : [[p]];
  const all = before.flatMap((x) => after.map((y) => simple([...path.slice(0, Math.max(0, i - 1)), ...x, ...y.slice(1), ...path.slice(i + 2)])));
  return all.sort((x, y) => x.length - y.length || bends(x) - bends(y))[0].map(clean);
}
/** Sharp turns count more than gentle ones. */
const bends = (p: P[]) => { let s = 0; for (let i = 1; i < p.length - 1; i++) { const u = sub(p[i], p[i - 1]), v = sub(p[i + 1], p[i]), c = (u[0] * v[0] + u[1] * v[1]) / (Math.hypot(...u) * Math.hypot(...v) || 1); s += c < -0.01 ? 9 : c < 0.01 ? 3 : 1; } return s; };
/** Tracks whose ends stand on something that moves go with it. `to` gives a spot's new place, or null when it stays. */
export function follow(tracks: Track[], to: (p: P, t: Track) => P | null): Track[] {
  return tracks.map((t) => {
    let path = t.path; const n = path.length - 1, a = to(path[0], t), b = to(path[n], t);
    if (!a && !b) return t;
    if (a && b && same(sub(a, path[0]), sub(b, path[n]))) { const by = sub(a, path[0]); return { ...t, path: path.map((p) => clean(add(p, by))) }; }
    if (a) path = corner(path, 0, a);
    if (b) path = corner(path, path.length - 1, b);
    return path.length > 1 ? { ...t, path } : t;
  });
}
/** A path with these spots as corners of their own, so that nothing hung on it is pulled along. */
export function pinned(path: P[], spots: readonly P[]): P[] {
  const out: P[] = [path[0]];
  for (let i = 1; i < path.length; i++) {
    const a = path[i - 1], b = path[i];
    out.push(...spots.filter((p) => toLine(p, a, b) < 1e-3 && !same(p, a, 1e-3) && !same(p, b, 1e-3)).sort((p, q) => dist(a, p) - dist(a, q)), b);
  }
  return out;
}
