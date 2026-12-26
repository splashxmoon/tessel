/**
 * The board as copper: every pad, track, via and edge as a shape, found fast by where it is.
 * It answers what is in the way, what lies under the pointer and what is not joined yet.
 */
import type { Board, Design, Footprint, Net, P, Part, Track, Via, Zone } from "../types.ts";
import { add, area, boxOf, clean, dist, gap, inside, meet, reaches, spin, type Box, type Shape } from "./geom.ts";

export type Shapes = Map<string, Footprint>;
export type Text = Board["texts"][number];
export type Pad = { part: number; pin: string; net: string; at: P; drill: number; bare: boolean; layers: number; shape: Shape; /** What is drilled or milled out of it. */ hole: Shape | null };
export type Item = { kind: "pad" | "track" | "via" | "edge"; net: string; /** One bit for each layer. */ layers: number; shape: Shape; box: Box; of: Pad | Track | Via | P[]; /** Which piece of the track or edge. */ seg: number; seen: number };
/** What ask("check", "pour") gives: each area's fill, as outlines with holes. */
export type Pour = { zones: { zone: number; net: string; layer: number; shapes: P[][][] }[] };
export type Link = { net: string; a: P; b: P };
export type Place = NonNullable<Part["place"]>;

export const onBoard = (s: Place, p: P): P => add(spin(s.back ? [-p[0], p[1]] : p, s.turn), s.at);
export const every = (layers: number) => (1 << layers) - 1;
export const layerOf = (back: boolean, layers: number) => (back ? layers - 1 : 0);
export const key = (part: number, pin: string) => `${part}/${pin}`;

/** The copper of one part, or nothing when it is not on the board or its shape is not known. */
export function padsOf(part: Part, shapes: Shapes, layers: number, netOf: (key: string) => string): Pad[] {
  const s = part.place, f = shapes.get(part.footprint);
  if (!s || !f) return [];
  return f.pads.map((q: Footprint["pads"][number] & { slot?: P | null }) => {
    const [w, h] = q.size, r = Math.max(0, Math.min(q.round, w / 2, h / 2)), x = w / 2 - r, y = h / 2 - r;
    const core: P[] = x < 1e-6 && y < 1e-6 ? [[0, 0]] : x < 1e-6 ? [[0, -y], [0, y]] : y < 1e-6 ? [[-x, 0], [x, 0]] : [[-x, -y], [x, -y], [x, y], [-x, y]];
    const o = q.slot, or = o ? Math.min(...o) / 2 : q.drill / 2, long: P[] = o && Math.abs(o[0] - o[1]) > 1e-6 ? (o[0] > o[1] ? [[or - o[0] / 2, 0], [o[0] / 2 - or, 0]] : [[0, or - o[1] / 2], [0, o[1] / 2 - or]]) : [[0, 0]];
    return {
      hole: q.drill > 0 ? { pts: long.map((c) => onBoard(s, add(spin(c, q.turn), q.at))), r: or } : null,
      part: part.id, pin: q.pin, net: q.bare ? "" : netOf(key(part.id, q.pin)), at: onBoard(s, q.at), drill: q.drill, bare: q.bare,
      layers: q.drill > 0 ? every(layers) : 1 << layerOf(s.back, layers),
      shape: { pts: core.map((c) => onBoard(s, add(spin(c, q.turn), q.at))), r },
    };
  });
}
export const courtOf = (part: Part, shapes: Shapes): P[] => {
  const s = part.place, f = shapes.get(part.footprint);
  if (!s) return [];
  if (!f) return ([[-1, -1], [1, -1], [1, 1], [-1, 1]] as P[]).map((p) => onBoard(s, p));
  let ring = f.court;
  if (ring.length < 3) { const b = boxOf([...f.silk.flat(), ...f.pads.flatMap((q) => { const r = Math.hypot(...q.size) / 2; return [[q.at[0] - r, q.at[1] - r], [q.at[0] + r, q.at[1] + r]] as P[]; })]); ring = Number.isFinite(b[0]) ? [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]] : [[-1, -1], [1, -1], [1, 1], [-1, 1]]; }
  return ring.map((p) => onBoard(s, p));
};

const item = (kind: Item["kind"], net: string, layers: number, shape: Shape, of: Item["of"], seg = 0): Item => ({ kind, net, layers, shape, box: boxOf(shape.pts, shape.r), of, seg, seen: 0 });
/** What was worked out for a thing stays with it: an edit makes new objects only for what it changed. */
const padsKept = new WeakMap<Part, { shape: Footprint | undefined; nets: Net[]; layers: number; items: Item[] }>();
const tracksKept = new WeakMap<Track, Item[]>(), viasKept = new WeakMap<Via, { layers: number; items: Item[] }>(), netsKept = new WeakMap<Net[], Map<string, string>>();
export const netMap = (nets: Net[]) => { let m = netsKept.get(nets); if (!m) { m = new Map(); for (const n of nets) for (const q of n.pins) m.set(key(q.part, q.pin), n.name); netsKept.set(nets, m); } return m; };
const partItems = (p: Part, d: Design, shapes: Shapes) => {
  const shape = shapes.get(p.footprint), was = padsKept.get(p);
  if (was && was.shape === shape && was.nets === d.nets && was.layers === d.board.layers) return was.items;
  const map = netMap(d.nets), items = padsOf(p, shapes, d.board.layers, (k) => map.get(k) ?? "").map((q) => item("pad", q.net, q.layers, q.shape, q));
  padsKept.set(p, { shape, nets: d.nets, layers: d.board.layers, items });
  return items;
};
export const trackItems = (t: Track) => { let l = tracksKept.get(t); if (!l) { l = t.path.slice(1).map((b, i) => item("track", t.net, 1 << t.layer, { pts: [t.path[i], b], r: t.width / 2 }, t, i)); tracksKept.set(t, l); } return l; };
const viaItems = (v: Via, layers: number) => { const was = viasKept.get(v); if (was?.layers === layers) return was.items; const items = [item("via", v.net, every(layers), { pts: [v.at], r: v.size / 2 }, v)]; viasKept.set(v, { layers, items }); return items; };

const CELL = 2;
let stamp = 0;

export class World {
  design: Design; shapes: Shapes; layers: number;
  items: Item[] = [];
  private cells = new Map<number, Item[]>();
  private own = new Map<string, number>();
  constructor(design: Design, shapes: Shapes) {
    this.design = design; this.shapes = shapes;
    const b = design.board; this.layers = b.layers;
    for (const p of design.parts) if (p.place) for (const i of partItems(p, design, shapes)) this.put(i);
    for (const t of b.tracks) for (const i of trackItems(t)) this.put(i);
    for (const v of b.vias) for (const i of viaItems(v, b.layers)) this.put(i);
    for (const ring of b.outline) ring.forEach((p, i) => this.put(item("edge", "", every(b.layers), { pts: [p, ring[(i + 1) % ring.length]], r: 0 }, ring, i)));
    for (const n of design.nets) this.own.set(n.name, (n.class && design.rules.classes[n.class]?.clearance) || 0);
  }
  private put(i: Item) {
    this.items.push(i);
    const [a, b, c, d] = i.box;
    if (!Number.isFinite(a + b + c + d)) return;
    for (let x = Math.floor(a / CELL); x <= c / CELL; x++) for (let y = Math.floor(b / CELL); y <= d / CELL; y++) { const k = (x + 32768) * 65536 + y + 32768, l = this.cells.get(k); if (l) l.push(i); else this.cells.set(k, [i]); }
  }
  /** Everything whose box comes near this one. */
  near(box: Box): Item[] {
    const out: Item[] = [], me = ++stamp, [a, b, c, d] = box;
    for (let x = Math.floor(a / CELL); x <= c / CELL; x++) for (let y = Math.floor(b / CELL); y <= d / CELL; y++) for (const i of this.cells.get((x + 32768) * 65536 + y + 32768) ?? []) if (i.seen !== me) { i.seen = me; if (meet(i.box, box)) out.push(i); }
    return out;
  }
  /** The room a net must keep to something. */
  need(net: string, i: Item) { const r = this.design.rules; return i.kind === "edge" ? r.edge : Math.max(r.clearance, this.own.get(net) ?? 0, this.own.get(i.net) ?? 0); }
  private widest = -1;
  /** The most room anything on this board asks for. */
  get most() { if (this.widest < 0) this.widest = Math.max(this.design.rules.clearance, this.design.rules.edge, ...this.own.values()); return this.widest; }
  static friends(net: string, i: Item) { return !!net && i.net === net; }
  /** What this copper would come too close to. With `one` it stops at the first. */
  hits(shape: Shape, layers: number, net: string, one = false, but?: (i: Item) => boolean): Item[] {
    const out: Item[] = [];
    for (const i of this.near(boxOf(shape.pts, shape.r + this.most))) {
      if (!(i.layers & layers) || World.friends(net, i) || but?.(i)) continue;
      if (gap(shape, i.shape) < this.need(net, i) - 1e-4) { out.push(i); if (one) break; }
    }
    return out;
  }
  clear(shape: Shape, layers: number, net: string) { return !this.hits(shape, layers, net, true).length; }
  /** How much room is left round a spot before something is too close, looking no further than `far`. */
  slack(at: P, r: number, layers: number, net: string, far: number) {
    let best = far;
    const s = { pts: [at], r };
    for (const i of this.near(boxOf([at], r + this.most + far))) if (i.layers & layers && !World.friends(net, i)) { const d = gap(s, i.shape) - this.need(net, i); if (d < best) best = d; }
    return best;
  }
  get pads() { return this.items.filter((i) => i.kind === "pad"); }
}

/** Copper that belongs to something moved and now stands too close to its neighbours. */
export function clashes(w: World, moved: (i: Item) => boolean): Item[] {
  const out = new Set<Item>();
  for (const i of w.items) if (i.kind !== "edge" && moved(i)) for (const h of w.hits(i.shape, i.layers, i.net, false, (o) => moved(o) || o.of === i.of)) { out.add(i); if (h.kind !== "edge") out.add(h); }
  return [...out];
}
/** Parts whose room overlaps on the same side. */
export function crowded(d: Design, shapes: Shapes, ids: Set<number>): number[] {
  const all = d.parts.filter((p) => p.place).map((p) => { const ring = courtOf(p, shapes); return { p, ring, box: boxOf(ring) }; }), out = new Set<number>();
  for (const a of all) if (ids.has(a.p.id)) for (const b of all) if (a !== b && a.p.place!.back === b.p.place!.back && meet(a.box, b.box) && gap({ pts: a.ring, r: 0 }, { pts: b.ring, r: 0 }) <= -1e-3 + 1e-3 && overlap(a.ring, b.ring)) { out.add(a.p.id); out.add(b.p.id); }
  return [...out];
}
/** Touching edges are fine; sharing room is not. */
const overlap = (a: P[], b: P[]) => { const m = (r: P[]) => { const c = r.reduce((s, p) => add(s, p), [0, 0] as P); return r.map((p): P => [p[0] + (c[0] / r.length - p[0]) * 0.004, p[1] + (c[1] / r.length - p[1]) * 0.004]); }; return gap({ pts: m(a), r: 0 }, { pts: m(b), r: 0 }) <= 0; };

// ---- What is not joined yet ----

const filled = new WeakMap<Item, { shape: P[][]; on: boolean }[]>();
/** Whether copper touches one piece of a fill. */
function touches(i: Item, rings: P[][]): boolean {
  const kept = filled.get(i) ?? [], was = kept.find((k) => k.shape === rings);
  if (was) return was.on;
  let on = i.shape.pts.some((p) => inside(p, rings[0]) && !rings.slice(1).some((h) => inside(p, h)));
  const [a, b, c, d] = i.box;
  if (!on) look: for (const ring of rings) for (let n = 0, m = ring.length - 1; n < ring.length; m = n++) {
    const p = ring[m], q = ring[n];
    if (Math.max(p[0], q[0]) < a || Math.min(p[0], q[0]) > c || Math.max(p[1], q[1]) < b || Math.min(p[1], q[1]) > d) continue;
    if (gap(i.shape, { pts: [p, q], r: 0 }) <= 1e-3) { on = true; break look; }
  }
  filled.set(i, [...kept.slice(-3), { shape: rings, on }]);
  return on;
}
/** Which pieces of one net are joined to each other: the same number for each group. */
function groups(w: World, net: string, items: Item[], pour: Pour | null): (n: number) => number {
  const at = new Map(items.map((i, n) => [i, n])), up = items.map((_, n) => n), root = (n: number): number => { while (up[n] !== n) n = up[n] = up[up[n]]; return n; };
  const track = new Map<unknown, number>();
  items.forEach((i, n) => { if (i.kind === "track") { const f = track.get(i.of); if (f === undefined) track.set(i.of, n); else up[root(n)] = root(f); } });
  items.forEach((i, n) => { for (const o of w.near(i.box)) if (o !== i && o.net === net && o.layers & i.layers && o.kind !== "edge") { const m = at.get(o); if (m !== undefined && m < n && root(m) !== root(n) && gap(i.shape, o.shape) <= 1e-4) up[root(m)] = root(n); } });
  for (const z of pour?.zones ?? []) if (z.net === net) for (const rings of z.shapes) { let first = -1; items.forEach((i, n) => { if (i.layers & (1 << z.layer) && touches(i, rings)) { if (first < 0) first = n; else up[root(n)] = root(first); } }); }
  return root;
}
/** The nearest spot of this net on these layers that nothing at `from` is joined to yet. */
export function apart(w: World, pour: Pour | null, net: string, from: readonly P[], to: P, layers: number): P | null {
  const items = w.items.filter((i) => i.net === net && i.kind !== "edge"), root = groups(w, net, items, pour), mine = new Set<number>();
  items.forEach((i, n) => { if (from.some((p) => reaches(p, i.shape) <= 1e-3)) mine.add(root(n)); });
  let best: P | null = null, d = Infinity;
  items.forEach((i, n) => { if (!(i.layers & layers) || mine.has(root(n))) return; for (const p of i.kind === "track" ? i.shape.pts : [(i.of as Pad | Via).at]) { const l = dist(p, to); if (l < d) { d = l; best = p; } } });
  return best;
}
/** The shortest lines that would join what is left of these nets (all of them when none are named).
 * `count` gets how many joins the pads still lack; loose copper has a line too, but is not a join. */
export function links(w: World, pour: Pour | null = null, only?: ReadonlySet<string>, count?: { open: number }): Link[] {
  const by = new Map<string, Item[]>();
  for (const i of w.items) if (i.net && i.kind !== "edge" && (!only || only.has(i.net))) { const l = by.get(i.net); if (l) l.push(i); else by.set(i.net, [i]); }
  const out: Link[] = [];
  for (const [net, items] of by) {
    if (items.length < 2) continue;
    const root = groups(w, net, items, pour);
    if (count) count.open += Math.max(0, new Set(items.flatMap((i, n) => (i.kind === "pad" ? [root(n)] : []))).size - 1);
    let spots: { p: P; c: number }[] = [];
    const whole = root(0); if (items.every((_, n) => root(n) === whole)) continue;
    items.forEach((i, n) => { const c = root(n); if (i.kind === "track") { if (!i.seg) spots.push({ p: i.shape.pts[0], c }); spots.push({ p: i.shape.pts[1], c }); } else spots.push({ p: i.kind === "pad" ? (i.of as Pad).at : (i.of as Via).at, c }); });
    // A net with very many corners is measured from its ends alone.
    if (spots.length > 1500) spots = spots.filter((_, n) => n % Math.ceil(spots.length / 1500) === 0 || n < 2);
    const far = spots.map(() => Infinity), from = spots.map(() => 0), done = new Set<number>();
    const take = (c: number) => { done.add(c); spots.forEach((s, n) => { if (s.c === c) spots.forEach((o, m) => { if (!done.has(o.c)) { const d = dist(s.p, o.p); if (d < far[m]) { far[m] = d; from[m] = n; } } }); }); };
    take(spots[0].c);
    for (;;) { let n = -1; spots.forEach((s, m) => { if (!done.has(s.c) && (n < 0 || far[m] < far[n])) n = m; }); if (n < 0) break; out.push({ net, a: spots[from[n]].p, b: spots[n].p }); take(spots[n].c); }
  }
  return out;
}

// ---- What is under the pointer ----

export type Found = { kind: "pad"; pad: Pad; part: Part } | { kind: "part"; part: Part } | { kind: "track"; track: Track; seg: number } | { kind: "via"; via: Via } | { kind: "zone"; zone: Zone; edge: boolean } | { kind: "text"; text: Text } | { kind: "ring"; ring: P[] };
/** Roughly the room a text takes, as its four corners. */
export const textBox = (t: Text): P[] => { const w = Math.max(1, t.text.length) * t.height * 0.42, h = t.height * 0.75; return ([[-w, -h], [w, -h], [w, h], [-w, h]] as P[]).map((p) => add(spin(p, t.turn), t.at)); };
/** What a click at p takes. The layer worked on goes first; hidden layers are passed over. */
export function under(w: World, p: P, reach: number, active: number, visible: number): Found | null {
  const d = w.design, me = 1 << active, shown = w.near([p[0] - reach, p[1] - reach, p[0] + reach, p[1] + reach]).filter((i) => i.kind !== "edge" && i.layers & visible).map((i) => ({ i, d: reaches(p, i.shape) })).filter((x) => x.d <= reach);
  const rank = (x: { i: Item; d: number }) => (x.d <= 0 ? 0 : 10) + (x.i.layers & me ? 0 : 5) + (x.i.kind === "via" ? 0 : x.i.kind === "pad" ? 1 : 2);
  const best = shown.sort((a, b) => rank(a) - rank(b) || a.d - b.d)[0]?.i;
  if (best) {
    if (best.kind === "via") return { kind: "via", via: best.of as Via };
    if (best.kind === "track") return { kind: "track", track: best.of as Track, seg: best.seg };
    const pad = best.of as Pad, part = d.parts.find((x) => x.id === pad.part);
    if (part) return { kind: "pad", pad, part };
  }
  for (const t of d.board.texts) if (inside(p, textBox(t))) return { kind: "text", text: t };
  const parts = d.parts.filter((x) => x.place && (1 << layerOf(x.place.back, w.layers)) & visible).map((part) => ({ part, ring: courtOf(part, w.shapes) })).filter((x) => inside(p, x.ring)).map((x) => ({ ...x, size: Math.abs(area(x.ring)) + ((1 << layerOf(x.part.place!.back, w.layers)) & me ? 0 : 1e6) }));
  if (parts.length) return { kind: "part", part: parts.sort((a, b) => a.size - b.size)[0].part };
  const edge = (ring: P[]) => ring.some((q, i) => reaches(p, { pts: [q, ring[(i + 1) % ring.length]], r: 0 }) <= reach);
  const zones = d.board.zones.filter((z) => (1 << z.layer) & visible).sort((a, b) => +(b.layer === active) - +(a.layer === active));
  for (const zone of zones) if (edge(zone.outline)) return { kind: "zone", zone, edge: true };
  for (const ring of [...d.board.outline.slice(1), ...d.board.outline.slice(0, 1)]) if (edge(ring)) return { kind: "ring", ring };
  for (const ring of d.board.outline.slice(1)) if (inside(p, ring)) return { kind: "ring", ring };
  for (const zone of zones) if (inside(p, zone.outline)) return { kind: "zone", zone, edge: false };
  return null;
}
/** The pad, via or track of this net nearest to p, and the exact spot to join it at. */
export function catches(w: World, p: P, reach: number, net: string | null, layers: number): { at: P; item: Item } | null {
  let best: { at: P; item: Item; d: number } | null = null;
  for (const i of w.near([p[0] - reach, p[1] - reach, p[0] + reach, p[1] + reach])) {
    if (i.kind === "edge" || !(i.layers & layers) || (net !== null && i.net !== net)) continue;
    const d0 = reaches(p, i.shape); if (d0 > reach) continue;
    let at: P, d = Math.max(0, d0);
    if (i.kind === "pad") at = (i.of as Pad).at;
    else if (i.kind === "via") { at = (i.of as Via).at; d -= 0.001; }
    else { const [a, b] = i.shape.pts, near = dist(p, a) < dist(p, b) ? a : b, l = dist(a, b), t = l ? ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / l / l : 0; at = dist(p, near) < Math.max(reach, i.shape.r) ? near : clean([a[0] + (b[0] - a[0]) * Math.max(0, Math.min(1, t)), a[1] + (b[1] - a[1]) * Math.max(0, Math.min(1, t))]); d += 0.01; }
    if (!best || d < best.d) best = { at: clean(at), item: i, d };
  }
  return best;
}
