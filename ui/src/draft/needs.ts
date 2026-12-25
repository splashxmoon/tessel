/** What a part needs sizes for, read from its views, and which of those the drawing gives already.
 *
 *  Along each axis of the model every flat face, step and centre is a place. A size joins two places. The part is
 *  fully given when all places of an axis hang together, and given twice when a size joins two that already did.
 *  Round things need their diameter or radius once for all that are alike. */
import type { Doc } from "./commands.ts";
import * as G from "./geom.ts";
import type { Ent, P } from "./geom.ts";
import { cross3, drawnAt, holeKind, isView, local, trueAt, type Hole, type V3, type View } from "./views.ts";

type Insert = Extract<Ent, { t: "insert" }>;
type Dim = Extract<Ent, { t: "dim" }>;
export type Axis = 0 | 1 | 2;
export const AXES = ["X", "Y", "Z"] as const;
/** Two places closer than this are one, in millimetres. */
export const NEAR = 0.012;

/** What a pin's own name tells: whose it is, where it truly lies, and for the middle of a round rim its axis and radius. */
export type Mark = { name: string; round: boolean; part: string; at: V3; r: number; axis: V3; /** Which end of the rim it is, or "" for the middle. */ way: string; /** The name without that. */ rim: string };
const read = new Map<string, Mark | null>();
export function markOf(name: string): Mark | null {
  let m = read.get(name); if (m !== undefined) return m;
  const f = name.split(";"), i = f[0].indexOf(":"), was = (f[6] ?? "").split(",").map(Number); m = null;
  if (f.length === 8 && i > 0 && was.length === 4 && !was.some(Number.isNaN)) { const round = name[0] === "m", axis = round ? (f[0].slice(i + 1).split(" ").map(Number) as V3) : ([0, 0, 0] as V3); m = { name, round, part: f[0].slice(1, i), at: [was[0], was[1], was[2]], r: was[3], axis, way: f[7], rim: f.slice(0, 7).join(";") }; }
  if (read.size > 60000) read.clear(); read.set(name, m); return m;
}

/** A view that faces the model squarely: which axis runs along the paper, up it and towards the reader, and which way. */
export type Square = { e: Insert; v: View; name: string; x: Axis; xs: 1 | -1; y: Axis; ys: 1 | -1; z: Axis; zs: 1 | -1 };
const single = (a: V3): [Axis, 1 | -1] | null => { const i = a.findIndex((n) => Math.abs(Math.abs(n) - 1) < 1e-9); return i < 0 ? null : [i as Axis, a[i] > 0 ? 1 : -1]; };
export function square(e: Insert, v: View): Square | null {
  if (v.kind === "iso" || e.rot || e.flip || e.scale !== 1) return null; const x = single(v.spec.right), y = single(v.spec.up), z = single(cross3(v.spec.right, v.spec.up)); return x && y && z ? { e, v, name: e.name, x: x[0], xs: x[1], y: y[0], ys: y[1], z: z[0], zs: z[1] } : null;
}
/** The place on an axis of the model that a point of the view stands for. */
const placeOf = (s: Square, p: P, up: boolean) => (up ? p[1] * s.ys : p[0] * s.xs);

/** Where a place can be held: in which view, and by which pins (two when it lies half way between them). */
export type Spot = { view: Square; tie: string; /** In the view's own true millimetres. */ at: P; /** Length of the edge seen there. */ long: number; hidden: boolean };
export type Place = { axis: Axis; at: number; /** A flat face or step, or a centre. */ kind: "face" | "centre"; /** Seen only as hidden lines. */ hidden: boolean; what: string; spots: Spot[] };
/** Something round, bevelled or slotted that wants one note for all that are alike. */
export type Note = { kind: "hole" | "arc" | "round" | "slot" | "chamfer"; key: string; what: string; many: number; spots: { view: Square; pin: string; ring: number; at: P; r: number; tie?: string; hidden?: boolean }[] };
export type Needs = { places: Place[][]; notes: Note[]; /** Curved shapes that no plain size describes. */ free: boolean; views: Square[] };

type Bit = { a: P; b: P; hidden: boolean; part: string };
type Turn = { c: P; r: number; sweep: number; hidden: boolean; part: string; ends: P[] };
/** The straight and round lines of a view, in true millimetres. */
export function bitsOf(d: Doc, s: Square): { lines: Bit[]; turns: Turn[]; curved: number } {
  const b = d.blocks[s.name], v = s.v, lines: Bit[] = [], turns: Turn[] = [], back = (p: P) => trueAt(v.spec, G.mul(p, 1 / v.k)); let curved = 0;
  b.ents.slice(0, v.n).forEach((e, i) => {
    if (e.layer !== "Visible" && e.layer !== "Hidden") return; const hidden = e.layer === "Hidden", part = v.names[v.parts[i]] ?? "";
    if (e.t === "line") lines.push({ a: back(e.a), b: back(e.b), hidden, part });
    else if (e.t === "circle") turns.push({ c: back(e.c), r: e.r / v.k, sweep: G.TAU, hidden, part, ends: [] });
    else if (e.t === "arc") turns.push({ c: back(e.c), r: e.r / v.k, sweep: G.turn(e.s, e.e), hidden, part, ends: [e.s, e.e].map((w) => back(G.polar(e.c, w, e.r))) });
    else if (e.t === "pline" || e.t === "ellipse") curved++;
  });
  return { lines, turns, curved };
}
const close = (a: number, b: number, e = NEAR) => Math.abs(a - b) < e;
const along = (a: V3, b: V3) => Math.abs(Math.abs(a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) - 1) < 1e-3;
/** How far a point is from the axis of a rim. */
const offAxis = (m: Mark, p: V3) => Math.hypot(...cross3([p[0] - m.at[0], p[1] - m.at[1], p[2] - m.at[2]], m.axis));

/** Holes alike in threes and more, evenly round one middle that is itself marked. */
export function ringOf(v: View, h: Hole): { d: number; first: number; n: number; c: P } | null {
  const l = v.holes.filter((x) => x.part === h.part && holeKind(x) === holeKind(h)), n = l.length; if (n < 3) return null;
  const c: P = [l.reduce((s, x) => s + x.at[0], 0) / n, l.reduce((s, x) => s + x.at[1], 0) / n], r = G.dist(c, h.at); if (r < 0.1 || l.some((x) => !close(G.dist(c, x.at), r, 0.02))) return null;
  const w = l.map((x) => G.norm(G.angle(c, x.at))).sort((a, b) => a - b); if (w.some((a, i) => !close(i + 1 < n ? w[i + 1] - a : w[0] + G.TAU - a, G.TAU / n, 2e-3))) return null;
  // Four in a square are given by their places, unless something round shares their middle.
  if (!v.pins.some(([p, q]) => p[0] === "m" && p.endsWith(";") && G.dist(G.mul(q, 1 / v.k), drawnAt(v.spec, c)) < 0.02)) return null;
  const first = w.map((a) => (a > G.TAU - 1e-3 ? 0 : a))[0] ?? 0; return { d: 2 * r, first: (Math.min(first, ...w) * 180) / Math.PI, n, c };
}
/** Slots of a view: two half rounds with straight sides between them. */
export function slotsOf(d: Doc, s: Square): { a: P; b: P; r: number; part: string; hidden: boolean }[] {
  const { lines, turns } = bitsOf(d, s), half = turns.filter((t) => close(t.sweep, Math.PI, 0.12)), out: { a: P; b: P; r: number; part: string; hidden: boolean }[] = [], used = new Set<Turn>();
  for (const t of half) for (const u of half) {
    if (t === u || used.has(t) || used.has(u) || !close(t.r, u.r) || t.hidden !== u.hidden || t.part !== u.part || G.dist(t.c, u.c) < NEAR) continue; const w = G.unit(G.sub(u.c, t.c)), n = G.mul(G.left(w), t.r);
    if ([1, -1].every((k) => { const p = G.add(t.c, G.mul(n, k)), q = G.add(u.c, G.mul(n, k)); return lines.some((l) => (G.same(l.a, p, 0.02 + t.r * 0.06) && G.same(l.b, q, 0.02 + t.r * 0.06)) || (G.same(l.a, q, 0.02 + t.r * 0.06) && G.same(l.b, p, 0.02 + t.r * 0.06))); }) && t.ends.every((p) => G.dot(G.sub(p, t.c), w) < 0.02 + t.r * 0.08)) { used.add(t); used.add(u); out.push({ a: t.c, b: u.c, r: t.r, part: t.part, hidden: t.hidden }); }
  }
  return out;
}
/** Short slanted edges that cut a corner off, by the pins at their ends. */
export function chamfersOf(d: Doc, s: Square): { a: P; b: P; pins: [string, string]; part: string; /** Where the bevel starts, along the paper and up it. */ inner: P }[] {
  const { lines } = bitsOf(d, s), v = s.v, b = v.box.map((x) => x / v.k), most = Math.max(b[2] - b[0], b[3] - b[1]) * 0.12, seen = lines.filter((l) => !l.hidden), straight = seen.filter((l) => close(l.a[0], l.b[0]) || close(l.a[1], l.b[1]));
  const at = pinsAt(s);
  return seen.flatMap((l) => {
    const dx = Math.abs(l.a[0] - l.b[0]), dy = Math.abs(l.a[1] - l.b[1]); if (dx < NEAR || dy < NEAR || Math.min(dx, dy) < 0.05 * Math.max(dx, dy) || Math.hypot(dx, dy) > most || Math.max(dx, dy) / Math.min(dx, dy) > 4) return [];
    const ends = [l.a, l.b].map((p) => straight.filter((q) => G.same(q.a, p, 0.02) || G.same(q.b, p, 0.02))), flat = (q: Bit) => close(q.a[1], q.b[1]); const upright = (q: Bit) => !flat(q), sure = (i: number) => (ends[1 - i].some(upright) ? 2 : 0) + (ends[i].some(flat) ? 1 : 0) - (ends[i].some(upright) ? 2 : 0); if (Math.max(sure(0), sure(1)) < 1) return [];
    const p = at(l.a), q = at(l.b), [f, u] = sure(0) > sure(1) ? [l.a, l.b] : [l.b, l.a]; return p && q ? [{ a: l.a, b: l.b, pins: [p, q] as [string, string], part: l.part, inner: [f[0], u[1]] as P }] : [];
  });
}
/** Finds the pin at a place of a view, a corner before the end of a rim. */
export function pinsAt(s: Square): (p: P, middle?: boolean) => string | undefined {
  const m = new Map<string, string[]>(), key = (x: number, y: number) => `${x},${y}`, v = s.v; for (const [n, q] of v.pins) { const p = trueAt(v.spec, G.mul(q, 1 / v.k)), k = key(Math.round(p[0] * 50), Math.round(p[1] * 50)); m.set(k, [...(m.get(k) ?? []), n]); }
  return (p, middle = false) => { const x = Math.round(p[0] * 50), y = Math.round(p[1] * 50); let best: string | undefined; for (const i of [0, -1, 1]) for (const j of [0, -1, 1]) for (const n of m.get(key(x + i, y + j)) ?? []) { if (middle && !(n[0] === "m" && n.endsWith(";"))) continue; if (!best || (n[0] === "c" && best[0] !== "c")) best = n; } return best; };
}
/** The pin and the ring round it that name a round line. Two rims can share a middle to within a hair, each with its own pin. */
export function ringAt(d: Doc, s: Square, c: P, r: number): { pin: string; ring: number } | null {
  const v = s.v, b = d.blocks[s.name].ents.slice(0, v.n), q = G.mul(drawnAt(v.spec, c), v.k), near = 0.004 * v.k; let best: { pin: string; ring: number } | null = null, off = 0.02;
  for (const [pin, at] of v.pins) { if (pin[0] !== "m" || !pin.endsWith(";") || G.dist(at, q) > 0.03 * v.k) continue; const l: number[] = []; for (const e of b) if ((e.t === "circle" || e.t === "arc") && e.layer !== "Center" && G.dist(e.c, at) < near && !l.some((x) => Math.abs(x - e.r) < near)) l.push(e.r); l.sort((x, y) => x - y); l.forEach((x, ring) => { const w = Math.abs(x / v.k - r); if (w < off) { off = w; best = { pin, ring }; } }); } return best;
}
const FACE: Record<Axis, [string, string]> = { 0: ["left", "right"], 1: ["front", "back"], 2: ["bottom", "top"] };

/** Everything these views show that needs a size. */
export function needs(d: Doc, list: Insert[]): Needs {
  const views = list.flatMap((e) => { const v = d.blocks[e.name]?.view, s = v && square(e, v); return s ? [s] : []; }), notes = new Map<string, Note>(), got: { axis: Axis; at: number; kind: Place["kind"]; hidden: boolean; what: string; long: number }[] = [], inner: [Axis, number][] = []; let free = 0;
  const note = (kind: Note["kind"], key: string, what: string, spot: Note["spots"][number], many: number) => { const k = `${kind}|${key}`, n = notes.get(k); if (!n) notes.set(k, { kind, key: k, what, many, spots: [spot] }); else { n.many = Math.max(n.many, many); n.spots.push(spot); } };
  const add = (axis: Axis, at: number, kind: Place["kind"], hidden: boolean, what: string, long = 0) => got.push({ axis, at, kind, hidden, what, long });
  // Rims of holes, by their axis: what happens along them is said in the hole's note.
  const bores = views.flatMap((s) => s.v.holes.flatMap((h) => { const m = h.pin ? markOf(h.pin) : null; return m ? [{ m, r: [h.d, h.bore?.[0], h.sink?.[0]].filter((x) => x !== undefined).map((x) => x / 2) }] : []; }));
  const bored = (m: Mark) => bores.some((b) => b.m.part === m.part && along(b.m.axis, m.axis) && offAxis(b.m, m.at) < 0.02 && b.r.some((r) => close(r, m.r, 0.02)));
  const all = views.map((s) => ({ s, bits: bitsOf(d, s), at: pinsAt(s), marks: s.v.pins.map(([n]) => markOf(n)).filter((m): m is Mark => !!m) })), rims = [...new Map(all.flatMap((q) => q.marks.filter((m) => m.round)).map((m) => [m.rim, m])).values()];
  // A rounded corner ends where the flat faces beside it lie, so it says nothing about them.
  const corner = new Set(all.flatMap(({ s, bits }) => rims.filter((m) => Math.abs(m.axis[s.z]) > 0.999).flatMap((m) => { const c: P = [m.at[s.x] * s.xs, m.at[s.y] * s.ys], l = bits.turns.filter((t) => close(t.r, m.r, 0.03) && G.same(t.c, c, 0.03)); return l.length && [true, false].every((h) => l.reduce((n, t) => n + (t.hidden === h ? t.sweep : 0), 0) < 1.8) ? [m.rim] : []; })));
  for (const { s, bits, at, marks } of all) {
    const v = s.v, facing = marks.filter((m) => m.round && !m.way && Math.abs(m.axis[s.z]) > 0.999), slots = slotsOf(d, s), bevels = chamfersOf(d, s), detail = v.kind === "detail"; if (bits.curved > 2 && !detail) free += bits.curved;
    // ---- Round things seen face on ----
    const holes = new Set<string>();
    for (const h of v.holes) {
      if (!h.pin) continue; const l = v.holes.filter((x) => x.part === h.part && holeKind(x) === holeKind(h)), k = `${h.part}|${s.z}|${holeKind({ ...h, far: false })}`; note("hole", k, `the hole${l.length > 1 ? "s" : ""} ⌀${G.fmt(h.d, 2)}`, { view: s, pin: h.pin, ring: 0, at: h.at, r: Math.max(h.d, h.bore?.[0] ?? 0, h.sink?.[0] ?? 0) / 2 }, l.length);
      holes.add(h.at.map((x) => Math.round(x * 50)).join()); const ring = ringOf(v, h), c = ring?.c ?? h.at, what = ring ? "the middle of the ring of holes" : `the hole ⌀${G.fmt(h.d, 2)}`; add(s.x, placeOf(s, c, false), "centre", false, what); add(s.y, placeOf(s, c, true), "centre", false, what);
    }
    const isHole = (c: P, r: number) => v.holes.some((h) => G.same(h.at, c, 0.03) && [h.d, h.bore?.[0], h.sink?.[0]].some((x) => x !== undefined && close(x / 2, r, 0.03))) || facing.some((m) => bored(m) && close(m.r, r, 0.03) && G.same([m.at[s.x] * s.xs, m.at[s.y] * s.ys], c, 0.03))
      || bores.some((b) => Math.abs(b.m.axis[s.z]) > 0.999 && G.same([b.m.at[s.x] * s.xs, b.m.at[s.y] * s.ys], c, 0.03) && b.r.some((x) => close(x, r, 0.03)));
    for (const w of slots) { if (w.hidden) continue; const m = G.mid(w.a, w.b), p = at(w.a, true), q = at(w.b, true); if (!p || !q) continue; const long = G.dist(w.a, w.b) + 2 * w.r, k = `${w.part}|${s.z}|${G.fmt(w.r * 2, 2)}|${G.fmt(long, 2)}`; note("slot", k, `the slot ${G.fmt(w.r * 2, 2)} × ${G.fmt(long, 2)}`, { view: s, pin: p, ring: 0, at: w.a, r: w.r, tie: `e|${p}|${q}|0.5` }, slots.filter((x) => !x.hidden && close(x.r, w.r) && close(G.dist(x.a, x.b), G.dist(w.a, w.b)) && x.part === w.part).length); for (const up of [false, true]) add(up ? s.y : s.x, placeOf(s, m, up), "centre", false, "the slot"); }
    for (const c of detail ? [] : bevels) inner.push([s.x, placeOf(s, c.inner, false)], [s.y, placeOf(s, c.inner, true)]);
    const inSlot = (t: Turn) => slots.some((w) => close(w.r, t.r) && (G.same(w.a, t.c, 0.02) || G.same(w.b, t.c, 0.02))), // A step behind a larger one is round all the same, though only its hidden circle shows from here.
      loose = bits.turns.filter((t) => (!t.hidden || t.sweep > G.TAU - 1e-3) && !isHole(t.c, t.r) && !inSlot(t));
    for (const t of loose) {
      const own = ringAt(d, s, t.c, t.r); if (!own) continue; if (loose.some((x) => x !== t && G.same(x.c, t.c, 0.06) && x.r > t.r && all.some((q) => chamfersOf(d, q.s).some((c) => close(Math.abs(c.a[0] - c.b[0]), x.r - t.r, 0.05) || close(Math.abs(c.a[1] - c.b[1]), x.r - t.r, 0.05))))) continue; const whole = t.sweep > G.TAU - 1e-3, same = loose.filter((x) => close(x.r, t.r) && x.part === t.part && x.sweep > G.TAU - 1e-3 === whole), many = new Set(same.map((x) => x.c.map((n) => Math.round(n * 20)).join())).size;
      note(whole ? "round" : "arc", `${t.part}|${s.z}|${G.fmt(t.r, 2)}`, whole ? `the round ⌀${G.fmt(t.r * 2, 2)}` : `the radius ${G.fmt(t.r, 2)}`, { view: s, ...own, at: t.c, r: t.r, ...(t.hidden ? { hidden: true } : {}) }, many);
      // A corner's radius is placed by the edges it runs into. Anything rounder needs its centre.
      if (whole || (t.sweep > 3 && !detail)) for (const up of [false, true]) add(up ? s.y : s.x, placeOf(s, t.c, up), "centre", false, whole ? `the round ⌀${G.fmt(t.r * 2, 2)}` : `the middle of R${G.fmt(t.r, 2)}`);
    }
    if (!detail) for (const c of bevels) note("chamfer", `${c.part}|${s.z}|${[Math.abs(c.a[0] - c.b[0]), Math.abs(c.a[1] - c.b[1])].sort((a, b) => a - b).map((n) => G.fmt(n, 2)).join("x")}`, "the chamfer", { view: s, pin: c.pins[0], ring: 0, at: G.mid(c.a, c.b), r: 0, tie: `e|${c.pins[0]}|${c.pins[1]}|0.5` }, bevels.length);
    // ---- Flat faces seen edge on ----
    const cut = (p: P) => bevels.some((c) => G.same(c.a, p, 0.02) || G.same(c.b, p, 0.02));
    for (const l of bits.lines) {
      const w = [Math.abs(l.a[0] - l.b[0]), Math.abs(l.a[1] - l.b[1])], up = w[1] < 2e-3, right = w[0] < 2e-3; if (up === right) { if (!up && Math.min(...w) > 0.05 * Math.max(...w) && !l.hidden && !bevels.some((c) => G.same(c.a, l.a) && G.same(c.b, l.b))) for (const p of [l.a, l.b]) { add(s.x, placeOf(s, p, false), "face", false, "the end of a slope"); add(s.y, placeOf(s, p, true), "face", false, "the end of a slope"); } continue; }
      const axis = up ? s.y : s.x, value = placeOf(s, l.a, up), mid = G.mid(l.a, l.b); if (slots.some((q) => { const u = G.unit(G.sub(q.b, q.a)); return close(Math.abs(G.cross(u, G.sub(mid, q.a))), q.r, 0.02) && Math.abs(G.cross(u, G.sub(l.b, l.a))) < 0.02 && G.dist(mid, G.mid(q.a, q.b)) < q.r * 1.02; })) continue;
      // The side of a cylinder is where its middle and radius put it, and the floor of a hole is in the hole's note.
      const edge = rims.filter((m) => !corner.has(m.rim) && Math.abs(m.axis[axis]) < 0.01 && (close(m.at[axis] + m.r, value) || close(m.at[axis] - m.r, value)) && (() => { const o = ([s.x, s.y] as Axis[]).find((k) => k !== axis)!; return Math.abs(m.axis[o]) > 0.99 ? close(m.at[o], placeOf(s, l.a, !up)) || close(m.at[o], placeOf(s, l.b, !up)) : l.hidden; })());
      const floor = rims.filter((m) => Math.abs(m.axis[axis]) > 0.99 && close(m.at[axis], value) && bored(m)), o = up ? s.x : s.y; if (floor.some((m) => { const c = m.at[o] * (up ? s.xs : s.ys), i = up ? 0 : 1; return [l.a, l.b].every((p) => Math.abs(p[i] - c) < m.r + 0.03) && bores.some((b) => b.m.part === m.part && offAxis(b.m, m.at) < 0.02); })) continue;
      const slotted = l.hidden && slots.length === 0 && edge.length > 0; if (edge.length || slotted) continue; if (!l.hidden && G.dist(l.a, l.b) < 0.05) continue; if (cut(l.a) && cut(l.b) && bevels.length > 1 && G.dist(mid, l.a) < 0.05) continue;
      add(axis, value, "face", l.hidden, l.hidden ? "a face seen only as a hidden line" : "a face", G.dist(l.a, l.b));
    }
  }
  // ---- Places that are the same are one ----
  const places = ([0, 1, 2] as Axis[]).map((axis) => {
    const l = got.filter((g) => g.axis === axis && !(g.kind === "face" && inner.some(([a, v]) => a === axis && close(v, g.at)))).sort((a, b) => a.at - b.at), all: (Place & { long: number })[] = []; for (const g of l) { const p = all.at(-1); if (p && g.at - p.at < NEAR) { p.long = Math.max(p.long, g.long); if (g.kind === "face") p.kind = "face"; else if (!/hole|ring/.test(p.what)) p.what = g.what; if (!g.hidden && p.hidden) { p.hidden = false; p.what = g.what; } } else all.push({ axis, at: g.at, kind: g.kind, hidden: g.hidden, what: g.what, spots: [], long: g.long }); }
    // Steps nobody could make or measure are one face: the longest edge says where. A hair beside a centre goes too.
    const out: Place[] = all.filter((p) => !all.some((q) => q !== p && Math.abs(q.at - p.at) < 0.05 && (q.long > p.long || (q.long === p.long && q.at < p.at)))).map(({ long: _, ...p }) => p);
    // The bevel at an edge moves the last face in; the size over all goes to the edge itself, which has its own face.
    const faces = out.filter((p) => p.kind === "face"); if (faces.length) { const [a, b] = [faces[0], faces.at(-1)!]; if (a.what === "a face") a.what = `the ${FACE[axis][0]} face`; if (b.what === "a face") b.what = `the ${FACE[axis][1]} face`; }
    return out;
  });
  for (const { s, bits, at } of all) for (const up of [false, true]) {
    const axis = up ? s.y : s.x, i = up ? 1 : 0, l = places[axis]; if (!l.length) continue; const find = (v: number) => { let lo = 0, hi = l.length - 1; while (lo < hi) { const m = (lo + hi) >> 1; if (l[m].at < v - NEAR) lo = m + 1; else hi = m; } return close(l[lo].at, v, NEAR * 1.5) ? l[lo] : undefined; };
    for (const [n, q] of s.v.pins) { const p = trueAt(s.v.spec, G.mul(q, 1 / s.v.k)), w = find(placeOf(s, p, up)); if (w) w.spots.push({ view: s, tie: `v|${n}`, at: p, long: 0, hidden: false }); }
    for (const b of bits.lines) if (close(b.a[i], b.b[i], 2e-3)) { const w = find(placeOf(s, b.a, up)); if (w) for (const x of w.spots) if (x.view === s && (G.same(x.at, b.a, 0.02) || G.same(x.at, b.b, 0.02))) { if (!b.hidden) { x.long = Math.max(x.long, G.dist(b.a, b.b)); x.hidden = false; } else if (!x.long) x.hidden = true; } }
    for (const w of slotsOf(d, s)) { const m = G.mid(w.a, w.b), p = at(w.a, true), q = at(w.b, true), x = find(placeOf(s, m, up)); if (x && p && q && !w.hidden) x.spots.push({ view: s, tie: `e|${p}|${q}|0.5`, at: m, long: 0, hidden: false }); }
    // The middle of a ring of holes is held by whatever round thing shares it.
  }
  for (const l of places) for (const p of l) for (const s of p.spots) { const m = s.tie[0] === "v" ? markOf(s.tie.slice(2)) : null; if (p.kind === "centre" && m && m.way) s.long = -1; }
  // Where a freeform skin was cut into straight pieces is no place to measure.
  return { places: places.map((l) => l.filter((p) => p.spots.length && !(free > 6 && p.what === "the end of a slope"))), notes: [...notes.values()], free: free > 6, views };
}

// ---- What the drawing says already ----

export type Join = { axis: Axis; a: number; b: number; e: Ent; ref: boolean };
export type Given = { joins: Join[]; /** Radii said, with the axis they turn about, and whether for all alike. */ rounds: { z: Axis; r: number; all: boolean; e: Ent }[]; holes: { view: Square; kind: string; e: Ent; part: number }[]; others: { kind: string; view: Square; e: Ent; tie: string }[] };
export function given(d: Doc, views: Square[]): Given {
  const out: Given = { joins: [], rounds: [], holes: [], others: [] }, by = new Map(views.map((s) => [s.e.id, s])), inside = (p: P) => views.find((s) => { const q = local(s.e, d.blocks, p), b = s.v.box.map((x) => x / s.v.k); return q[0] >= b[0] - 0.02 && q[0] <= b[2] + 0.02 && q[1] >= b[1] - 0.02 && q[1] <= b[3] + 0.02; });
  for (const e of d.ents) {
    if (e.t === "table" && e.of?.k === "holes") { const s = by.get(e.of.view); if (!s) continue; for (const h of s.v.holes) { out.holes.push({ view: s, kind: holeKind(h), e, part: h.part }); for (const up of [false, true]) out.joins.push({ axis: up ? s.y : s.x, a: placeOf(s, e.of.zero, up), b: placeOf(s, h.at, up), e, ref: false }); } continue; }
    if (e.t === "leader" && e.hole && e.tie?.a) {
      const s = by.get(e.tie.a[0]); if (!s) continue; const [, pin, ring] = e.tie.a[1].split("|");
      if (e.hole === true) { const h = s.v.holes.find((x) => x.pin === pin); if (h) out.holes.push({ view: s, kind: holeKind(h), e, part: h.part }); }
      else if (e.hole === "arc" || e.hole === "round") { const r = radiusAt(d, s, pin, +ring); if (r) out.rounds.push({ z: s.z, r, all: true, e }); } else out.others.push({ kind: e.hole, view: s, e, tie: e.tie.a[1] }); continue;
    }
    if (e.t !== "dim" || e.lost) continue; const tied = Object.values(e.tie ?? {}).find((t) => t && by.has(t[0])), s = tied ? by.get(tied[0]) : inside(e.a); if (!s) continue; const ref = e.tol?.k === "ref";
    if (e.kind === "radius" || e.kind === "diameter") { const r = G.dist(e.a, e.b) / s.v.k; out.rounds.push({ z: s.z, r, all: /^\s*\d+\s*[x×]/i.test(e.text ?? ""), e }); continue; }
    if (e.kind !== "linear" && e.kind !== "aligned" && e.kind !== "ordinate") continue; const a = local(s.e, d.blocks, e.a), b = local(s.e, d.blocks, e.kind === "ordinate" ? (e.c ?? [0, 0]) : e.b);
    const up = e.kind === "ordinate" ? !G.ordinateX(e) : e.kind === "aligned" ? close(a[0], b[0], 2e-3) : Math.abs(Math.sin(e.rot ?? (G.upright(e) ? Math.PI / 2 : 0))) > 0.999, flat = e.kind === "ordinate" ? !up : e.kind === "aligned" ? close(a[1], b[1], 2e-3) : !up && Math.abs(Math.cos(e.rot ?? 0)) > 0.999; if (!up && !flat) continue;
    // Across a cylinder from side to side it is a diameter, whatever it was drawn as.
    const [p, q] = [e.tie?.a, e.tie?.b].map((t) => (t && t[1][0] === "v" ? markOf(t[1].slice(2)) : null)); if (p && q && p.way && q.way && p.rim === q.rim && p.way !== q.way) { const z = p.axis.findIndex((n) => Math.abs(n) > 0.999); if (z >= 0) out.rounds.push({ z: z as Axis, r: p.r, all: false, e }); continue; }
    out.joins.push({ axis: up ? s.y : s.x, a: placeOf(s, a, up), b: placeOf(s, b, up), e, ref });
  }
  return out;
}
/** The radius of the n-th ring round a pin, in true millimetres. */
export function radiusAt(d: Doc, s: { name: string; v: View }, pin: string, n: number): number | null {
  const at = s.v.pins.find(([p]) => p === pin)?.[1]; if (!at) return null; const l: number[] = []; for (const e of d.blocks[s.name].ents.slice(0, s.v.n)) if ((e.t === "circle" || e.t === "arc") && e.layer !== "Center" && G.dist(e.c, at) < 0.004 * s.v.k && !l.some((r) => Math.abs(r - e.r) < 0.004 * s.v.k)) l.push(e.r); l.sort((a, b) => a - b); const r = l[Math.min(n, l.length - 1)]; return r === undefined ? null : r / s.v.k;
}

// ---- The two side by side ----

export type Lack = { places: Place[]; notes: Note[]; twice: { e: Ent; axis: Axis; with: Ent[] }[]; /** A radius said once though several have it. */ few: { e: Ent; r: number; many: number }[]; /** The places joined to each other, by axis, as numbers of a group. */ group: number[][] };
/** What is not given yet, and what is given more than once. `zero` is the place everything is measured from, by axis. */
export function compare(n: Needs, g: Given, zero?: (number | undefined)[]): Lack {
  const twice: Lack["twice"] = [], lack: Place[] = [], group: number[][] = [];
  for (const axis of [0, 1, 2] as Axis[]) {
    // A place can also be one that only a size speaks of.
    const at = n.places[axis].map((p) => p.at), idx = (v: number) => { let i = at.findIndex((x) => close(x, v, NEAR * 1.5)); if (i < 0) { at.push(v); i = at.length - 1; } return i; }, up: number[] = [], root = (i: number): number => { while ((up[i] ?? i) !== i) i = up[i]; return i; }, links: { i: number; j: number; e: Ent }[] = [];
    for (const j of g.joins.filter((x) => x.axis === axis && !x.ref)) {
      const i = idx(j.a), k = idx(j.b); if (i === k) continue;
      if (root(i) === root(k)) twice.push({ e: j.e, axis, with: way(links, i, k) }); else { up[Math.max(root(i), root(k))] = Math.min(root(i), root(k)); links.push({ i, j: k, e: j.e }); }
    }
    const own = n.places[axis], from = zero?.[axis] !== undefined ? at.findIndex((x) => close(x, zero[axis]!, NEAR * 1.5)) : datumOf(own); group.push(own.map((_, i) => root(i))); if (from >= 0) own.forEach((p, i) => { if (root(i) !== root(from)) lack.push(p); });
  }
  const said = (z: Axis, r: number) => g.rounds.filter((x) => x.z === z && close(x.r, r, 0.02)), axisOf = (x: Note) => x.spots[0].view.z;
  const notes = n.notes.filter((x) => {
    if (x.kind === "hole") return !x.spots.some((s) => { const h = s.view.v.holes.find((q) => q.pin === s.pin)!, plain = !h.bore && !h.sink; return g.holes.some((q) => q.part === h.part && JSON.stringify(JSON.parse(q.kind).slice(0, 4)) === JSON.stringify(JSON.parse(holeKind(h)).slice(0, 4))) || (plain && h.depth === null && said(s.view.z, h.d / 2).length > 0); });
    if (x.kind === "arc" || x.kind === "round") return !said(axisOf(x), x.spots[0].r).length; return !g.others.some((o) => o.kind === x.kind && x.spots.some((s) => (x.kind === "slot" ? s.view === o.view && !!s.tie?.includes(`|${o.tie.split("|")[1]}|`) : sameTie(s.tie, o.tie))));
  });
  const few = n.notes.filter((x) => x.kind === "arc" && x.many > 1).flatMap((x) => { const l = said(axisOf(x), x.spots[0].r); return l.length && !l.some((q) => q.all) && l.length < x.many ? [{ e: l[0].e, r: x.spots[0].r, many: x.many }] : []; });
  // The same radius in two views of one direction is one radius.
  return { places: lack, notes, twice, few, group };
}
const sameTie = (a?: string, b?: string) => { if (!a || !b) return false; const [p, q] = [a, b].map((x) => x.split("|").slice(1, 3).sort().join("|")); return p === q; };
/** The sizes that already led from one place to the other. */
function way(links: { i: number; j: number; e: Ent }[], from: number, to: number): Ent[] {
  const back = new Map<number, { i: number; e: Ent }>(), todo = [from], seen = new Set([from]); for (let n = 0; n < todo.length; n++) for (const l of links) for (const [a, b] of [[l.i, l.j], [l.j, l.i]]) if (a === todo[n] && !seen.has(b)) { seen.add(b); back.set(b, { i: a, e: l.e }); todo.push(b); }
  const out: Ent[] = []; for (let i = to; i !== from; ) { const b = back.get(i); if (!b) break; out.push(b.e); i = b.i; } return out;
}
/** Where sizes start when nobody says: the first flat face, or else the centre most things share. */
export function datumOf(l: Place[]): number { const f = l.findIndex((p) => p.kind === "face" && !p.hidden); if (f >= 0) return f; let best = l.length ? 0 : -1; l.forEach((p, i) => { if (p.spots.length > l[best].spots.length) best = i; }); return best; }
export const isDim = (e: Ent): e is Dim => e.t === "dim";
export const viewsOf = (d: Doc): Insert[] => d.ents.filter((e): e is Insert => isView(e, d.blocks));
