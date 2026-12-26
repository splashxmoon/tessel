/** Every change the board page makes, as a new design from the old one. What did not change keeps its identity. */
import type { Board, Class, Design, P, Part, Rules, Track } from "../types.ts";
import { add, angle, boxOf, circle, clean, inside, join, meet, mid, rectangle, same, simple, spin, squared, sub, type Box } from "./geom.ts";
import { follow } from "./route.ts";
import { courtOf, layerOf, padsOf, type Place, type Shapes } from "./world.ts";

/** Chosen tracks, vias, areas, texts and rings of the edge, as the objects themselves. */
export type Chosen = ReadonlySet<object>;
export type Ids = ReadonlySet<number>;

export const withBoard = (d: Design, b: Partial<Board>): Design => ({ ...d, board: { ...d.board, ...b } });
export const withPlace = (d: Design, change: (s: Place, p: Part) => Place | null, ids: Ids): Design => !d.parts.some((p) => p.place && ids.has(p.id)) ? d : ({ ...d, parts: d.parts.map((p) => (p.place && ids.has(p.id) ? { ...p, place: change(p.place, p) } : p)) });
/** Put new things where old ones were; null takes one away. */
export function swap(d: Design, by: Map<object, object | null>): Design {
  const go = <T extends object>(l: T[]) => l.some((x) => by.has(x)) ? l.flatMap((x) => { const y = by.has(x) ? by.get(x) : x; return y ? [y as T] : []; }) : l;
  const b = d.board; if (![b.outline, b.tracks, b.vias, b.zones, b.texts].some((l) => (l as object[]).some((x) => by.has(x)))) return d;
  return withBoard(d, { outline: go(b.outline), tracks: go(b.tracks), vias: go(b.vias), zones: go(b.zones), texts: go(b.texts) });
}
export const names = (d: Design, ids: Ids) => { const l = d.parts.filter((p) => ids.has(p.id)).map((p) => p.name); return l.length > 2 ? `${l.length} parts` : l.join(" and "); };

type Move = { a: P; b: P; layers: number };
/** Tracks that end on the pads of parts that moved, or on vias that did, come along. */
function along(before: Design, after: Design, shapes: Shapes, ids: Ids, but: Chosen = new Set(), vias: Move[] = []): Design {
  const was = before.parts.filter((p) => ids.has(p.id) && p.place), now = new Map(after.parts.map((p) => [p.id, p])), n = before.board.layers, moves: Move[] = [...vias];
  for (const p of was) { const a = padsOf(p, shapes, n, () => ""), b = padsOf(now.get(p.id)!, shapes, n, () => ""); a.forEach((q, i) => { if (b[i] && !q.bare && !same(q.at, b[i].at, 1e-7)) moves.push({ a: q.at, b: b[i].at, layers: q.layers & b[i].layers }); }); }
  if (!moves.length) return after;
  const cell = (p: P) => `${Math.round(p[0] * 100)},${Math.round(p[1] * 100)}`, map = new Map<string, Move[]>();
  for (const m of moves) for (const x of [-0.005, 0.005]) for (const y of [-0.005, 0.005]) { const k = cell([m.a[0] + x, m.a[1] + y]), l = map.get(k) ?? []; if (!l.includes(m)) map.set(k, [...l, m]); }
  const tracks = follow(after.board.tracks, (p, t) => (but.has(t) ? null : (map.get(cell(p))?.find((m) => m.layers & (1 << t.layer) && same(m.a, p, 0.01))?.b ?? null)));
  return tracks.some((t, i) => t !== after.board.tracks[i]) ? withBoard(after, { tracks }) : after;
}
/** Move what is chosen. Gives the new design and what the chosen things became. */
export function carry(d: Design, shapes: Shapes, ids: Ids, chosen: Chosen, by: P, trail = true): { design: Design; chosen: Set<object> } {
  if (!by[0] && !by[1]) return { design: d, chosen: new Set(chosen) };
  const go = (p: P) => clean(add(p, by)), b = d.board, map = new Map<object, object>();
  for (const t of b.tracks) if (chosen.has(t)) map.set(t, { ...t, path: t.path.map(go) });
  for (const v of b.vias) if (chosen.has(v)) map.set(v, { ...v, at: go(v.at) });
  for (const z of b.zones) if (chosen.has(z)) map.set(z, { ...z, outline: z.outline.map(go) });
  for (const t of b.texts) if (chosen.has(t)) map.set(t, { ...t, at: go(t.at) });
  for (const r of b.outline) if (chosen.has(r)) map.set(r, r.map(go));
  let next = swap(withPlace(d, (s) => ({ ...s, at: go(s.at) }), ids), map);
  if (trail) {
    const kept = new Set([...map.values()]);
    next = along(d, next, shapes, ids, kept, b.vias.filter((v) => chosen.has(v)).map((v) => ({ a: v.at, b: go(v.at), layers: 255 })));
  }
  return { design: next, chosen: new Set(map.values()) };
}
const spanOf = (d: Design, shapes: Shapes, ids: Ids) => join(d.parts.filter((p) => ids.has(p.id) && p.place).map((p) => boxOf(courtOf(p, shapes))));
/** Turn parts left about their common middle; one part turns about its own. */
export function turn(d: Design, shapes: Shapes, ids: Ids, deg: number, trail = true): Design {
  const l = d.parts.filter((p) => ids.has(p.id) && p.place), box = spanOf(d, shapes, ids); if (!box) return d;
  const c = l.length === 1 ? l[0].place!.at : mid(box);
  const next = withPlace(d, (s) => ({ ...s, at: clean(add(c, spin(sub(s.at, c), deg))), turn: angle(s.turn + deg) }), ids);
  return trail ? along(d, next, shapes, ids) : next;
}
/** Over to the other side, as a hand turns them over: left becomes right. */
export function flip(d: Design, shapes: Shapes, ids: Ids): Design {
  const l = d.parts.filter((p) => ids.has(p.id) && p.place), box = spanOf(d, shapes, ids); if (!box) return d;
  const x = l.length === 1 ? l[0].place!.at[0] : mid(box)[0];
  return withPlace(d, (s) => ({ ...s, at: clean([2 * x - s.at[0], s.at[1]]), turn: angle(-s.turn), back: !s.back }), ids);
}
export type Side = "left" | "right" | "top" | "bottom" | "middle" | "centre";
/** Line parts up by the edges or middles of their room. Held ones stay. */
export function align(d: Design, shapes: Shapes, ids: Ids, how: Side): Design {
  const box = spanOf(d, shapes, ids); if (!box) return d;
  const free = new Set(d.parts.filter((p) => ids.has(p.id) && p.place && !p.place.fixed).map((p) => p.id));
  const next = withPlace(d, (s, p) => {
    const b = boxOf(courtOf(p, shapes)), by: P = how === "left" ? [box[0] - b[0], 0] : how === "right" ? [box[2] - b[2], 0] : how === "bottom" ? [0, box[1] - b[1]] : how === "top" ? [0, box[3] - b[3]] : how === "centre" ? [mid(box)[0] - mid(b)[0], 0] : [0, mid(box)[1] - mid(b)[1]];
    return { ...s, at: clean(add(s.at, by)) };
  }, free);
  return along(d, next, shapes, free);
}
/** The same room between each, along x or y. The outer two stay. */
export function spread(d: Design, shapes: Shapes, ids: Ids, axis: 0 | 1): Design {
  const l = d.parts.filter((p) => ids.has(p.id) && p.place).map((p) => ({ id: p.id, b: boxOf(courtOf(p, shapes)), fixed: p.place!.fixed })).sort((a, b) => mid(a.b)[axis] - mid(b.b)[axis]);
  if (l.length < 3) return d;
  const wide = l.map((x) => x.b[axis + 2] - x.b[axis]), all = l[l.length - 1].b[axis + 2] - l[0].b[axis], room = (all - wide.reduce((a, b) => a + b, 0)) / (l.length - 1), by = new Map<number, number>();
  let at = l[0].b[axis]; l.forEach((x, i) => { if (!x.fixed) by.set(x.id, at - x.b[axis]); at += wide[i] + room; });
  const free = new Set(by.keys());
  return along(d, withPlace(d, (s, p) => ({ ...s, at: clean(axis ? [s.at[0], s.at[1] + by.get(p.id)!] : [s.at[0] + by.get(p.id)!, s.at[1]]) }), free), shapes, free);
}
export const hold = (d: Design, ids: Ids, chosen: Chosen, on: boolean): Design => { const b = d.board; return swap(withPlace(d, (s) => ({ ...s, fixed: on }), ids), new Map([...b.tracks, ...b.vias].filter((x) => chosen.has(x)).map((x) => [x, { ...x, fixed: on }]))); };

/** Take away what is chosen. Parts leave the board and stay in the circuit. */
export const remove = (d: Design, ids: Ids, chosen: Chosen): Design => {
  const edge = d.board.outline[0], gone = [...chosen].filter((x) => x !== edge || d.board.outline.length === 1);
  return swap(withPlace(d, () => null, ids), new Map(gone.map((x) => [x, null])));
};
export const waiting = (d: Design) => d.parts.filter((p) => !p.place && p.footprint);
/** Stand every part that has no place yet in rows to the right of the board, big ones first. */
export function lay(d: Design, shapes: Shapes, only?: Ids): Design {
  const l = waiting(d).filter((p) => (!only || only.has(p.id)) && shapes.has(p.footprint)); if (!l.length) return d;
  const size = l.map((p) => ({ p, b: boxOf(courtOf({ ...p, place: { at: [0, 0], turn: 0, back: false, fixed: false } }, shapes)) })).sort((a, b) => (b.b[3] - b.b[1]) - (a.b[3] - a.b[1]) || a.p.id - b.p.id);
  const all = [...d.board.outline.map((r) => boxOf(r)), ...d.parts.filter((p) => p.place).map((p) => boxOf(courtOf(p, shapes)))], box = join(all) ?? [0, 0, 0, 0], left = all.length ? box[2] + 5 : 0, top = box[3];
  const wide = Math.max(30, Math.sqrt(size.reduce((s, x) => s + (x.b[2] - x.b[0] + 1) * (x.b[3] - x.b[1] + 1), 0)) * 1.3), at = new Map<number, P>();
  let x = left, y = top, row = 0;
  for (const { p, b } of size) { const w = b[2] - b[0], h = b[3] - b[1]; if (x > left && x + w > left + wide) { x = left; y -= row + 1; row = 0; } at.set(p.id, clean([Math.round((x - b[0]) * 20) / 20, Math.round((y - b[3]) * 20) / 20])); x += w + 1; row = Math.max(row, h); }
  return { ...d, parts: d.parts.map((p) => (at.has(p.id) ? { ...p, place: { at: at.get(p.id)!, turn: 0, back: false, fixed: false } } : p)) };
}
export const put = (d: Design, id: number, place: Place): Design => ({ ...d, parts: d.parts.map((p) => (p.id === id ? { ...p, place } : p)) });

// ---- The board itself ----

/** The edge as a rectangle. Its lower left corner stays where it is. */
export function resize(d: Design, wide: number, high: number, corner: number, near?: P): Design {
  const old = d.board.outline[0], b = old && boxOf(old), from: P = near ?? (b ? [b[0], b[1]] : [0, 0]);
  return withBoard(d, { outline: [rectangle([from[0], from[1], from[0] + wide, from[1] + high], corner), ...d.board.outline.slice(1)] });
}
/** A rectangle round every part on the board, with this much room. */
export function wrap(d: Design, shapes: Shapes, room: number, corner: number): Design {
  const b = join(d.parts.filter((p) => p.place).map((p) => boxOf(courtOf(p, shapes)))); if (!b) return d;
  const up = (n: number) => Math.ceil(n * 2) / 2, down = (n: number) => Math.floor(n * 2) / 2;
  return withBoard(d, { outline: [rectangle([down(b[0] - room), down(b[1] - room), up(b[2] + room), up(b[3] + room)], corner), ...d.board.outline.slice(1)] });
}
/** A closed line as drawn: as the edge when there is none, or a hole in it. */
export const cut = (d: Design, ring: P[]): Design => withBoard(d, { outline: [...d.board.outline, ring] });
export const edge = (d: Design, ring: P[]): Design => withBoard(d, { outline: [ring, ...d.board.outline.slice(1)] });
/** Four screw holes, this far in from the corners. */
export function corners(d: Design, across: number, room: number): Design {
  const ring = d.board.outline[0]; if (!ring) return d;
  const [a, b, c, e] = boxOf(ring), at = ([[a + room, b + room], [c - room, b + room], [c - room, e - room], [a + room, e - room]] as P[]).filter((p) => !d.board.outline.slice(1).some((r) => meet(boxOf(r), boxOf([p], across / 2))));
  return withBoard(d, { outline: [...d.board.outline, ...at.map((p) => circle(p, across))] });
}
/** Another number of copper layers. The back stays the back; copper on layers that go is lost, and counted. */
export function layers(d: Design, n: number): { design: Design; lost: number } {
  const was = d.board.layers, to = (l: number) => (l === 0 ? 0 : l === was - 1 ? n - 1 : l < n - 1 ? l : -1), b = d.board;
  // One copper layer is the back of a board whose parts stand on the front.
  const go = <T extends { layer: number }>(l: T[]) => l.flatMap((x) => { const m = n === 1 ? (x.layer === 0 ? 0 : -1) : was === 1 ? 0 : to(x.layer); return m < 0 ? [] : m === x.layer ? [x] : [{ ...x, layer: m }]; });
  const tracks = go(b.tracks), zones = go(b.zones);
  return { design: withBoard(d, { layers: n, tracks, zones }), lost: b.tracks.length - tracks.length + b.zones.length - zones.length };
}
export const rule = (d: Design, r: Partial<Rules>): Design => ({ ...d, rules: { ...d.rules, ...r } });
export const classed = (d: Design, name: string, c: Partial<Class>): Design => rule(d, { classes: { ...d.rules.classes, [name]: { ...(d.rules.classes[name] ?? { clearance: null, track: null, amps: null, ohms: null }), ...c } } });
export function unclass(d: Design, name: string): Design { const { [name]: _, ...classes } = d.rules.classes; return { ...rule(d, { classes }), nets: d.nets.map((n) => (n.class === name ? { ...n, class: "" } : n)) }; }
export const ofClass = (d: Design, nets: readonly string[], name: string): Design => ({ ...d, nets: d.nets.map((n) => (nets.includes(n.name) ? { ...n, class: name } : n)) });

/** Everything wholly in a box, or everything it touches. */
export function within(d: Design, shapes: Shapes, box: Box, touch: boolean, visible: number): { parts: number[]; chosen: Set<object> } {
  const [a, b, c, e] = box, n = d.board.layers, corner: P[] = [[a, b], [c, b], [c, e], [a, e]], on = (p: P) => p[0] >= a && p[0] <= c && p[1] >= b && p[1] <= e;
  const cuts = (p: P, q: P) => on(p) || on(q) || corner.some((u, i) => { const v = corner[(i + 1) % 4], s = (x: P, y: P, z: P) => (y[0] - x[0]) * (z[1] - x[1]) - (y[1] - x[1]) * (z[0] - x[0]); return s(u, v, p) * s(u, v, q) <= 0 && s(p, q, u) * s(p, q, v) <= 0; });
  const take = (pts: P[], closed: boolean) => touch ? pts.some((p, i) => (i < pts.length - 1 || closed) && cuts(p, pts[(i + 1) % pts.length])) || (closed && inside([a, b], pts)) : pts.every(on);
  const chosen = new Set<object>();
  for (const t of d.board.tracks) if ((1 << t.layer) & visible && take(t.path, false)) chosen.add(t);
  for (const v of d.board.vias) if (touch ? meet(boxOf([v.at], v.size / 2), box) : on(v.at)) chosen.add(v);
  for (const t of d.board.texts) if (on(t.at)) chosen.add(t);
  if (!touch) { for (const z of d.board.zones) if ((1 << z.layer) & visible && take(z.outline, true)) chosen.add(z); for (const r of d.board.outline.slice(1)) if (take(r, true)) chosen.add(r); }
  return { parts: d.parts.filter((p) => p.place && (1 << layerOf(p.place.back, n)) & visible && take(courtOf(p, shapes), true)).map((p) => p.id), chosen };
}
/** All the copper that runs on from a track without a break: the rest of the way between two pads, whose middles are `stops`. */
export function whole(d: Design, start: Track, stops: readonly P[]): Set<object> {
  const out = new Set<object>([start]), todo: Track[] = [start], tracks = d.board.tracks.filter((t) => t.net === start.net), vias = d.board.vias.filter((v) => v.net === start.net);
  while (todo.length) { const t = todo.pop()!; for (const p of [t.path[0], t.path[t.path.length - 1]]) {
    if (stops.some((q) => same(q, p, 0.01))) continue;
    const via = vias.find((v) => same(v.at, p, 0.01)), next = tracks.filter((o) => o !== t && (via || o.layer === t.layer) && [o.path[0], o.path[o.path.length - 1]].some((q) => same(q, p, 0.01)));
    if (next.length !== 1) continue;
    if (via) out.add(via);
    if (!out.has(next[0])) { out.add(next[0]); todo.push(next[0]); }
  } }
  return out;
}
/** Tracks drawn end to end on one layer become one, but not across a pad or a via (`stops`). */
export function mend(tracks: Track[], fresh: ReadonlySet<Track>, stops: P[]): Track[] {
  let list = tracks;
  for (const f of fresh) { let t = f; for (;;) {
    const ends = [t.path[0], t.path[t.path.length - 1]];
    const o = list.find((x) => x !== t && x.net === t.net && x.layer === t.layer && x.width === t.width && x.fixed === t.fixed && ends.some((p) => [x.path[0], x.path[x.path.length - 1]].some((q) => same(p, q)) && !stops.some((v) => same(v, p)) && list.filter((y) => y.net === t.net && y.layer === t.layer && y.path.some((q) => same(p, q))).length === 2));
    if (!o) break;
    const a = same(o.path[0], ends[0]) || same(o.path[o.path.length - 1], ends[0]) ? [...t.path].reverse() : t.path, b = same(o.path[0], a[a.length - 1]) ? o.path : [...o.path].reverse();
    const one = { ...o, ...t, path: simple([...a, ...b.slice(1)]) }; if (one.path.length < 2) break;
    list = list.flatMap((x) => (x === o ? [] : x === t ? [one] : [x])); t = one;
  } }
  return list;
}
export const cornerOf = (d: Design) => { const r = d.board.outline[0]; return r ? squared(r) : null; };
