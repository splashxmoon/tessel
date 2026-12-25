/** Views drawn from the 3D model. Each is a block that remembers how it was made, so it can be drawn again when the model changes. */
import { layer, UNIT_MM, type Doc, type Engine, type Unit } from "./commands.ts";
import * as G from "./geom.ts";
import type { Blocks, Ent, P, Shape, Tie } from "./geom.ts";
import { sayScale, sheetScale, shownViews } from "./sheet.ts";
import { slotsOf, square } from "./needs.ts";
import { settle } from "./tables.ts";
import { readThread } from "./threads.ts";

export type V3 = [number, number, number];
/** What the Rust side is asked for. Millimetres, along the view's own axes. */
export type Spec = { right: V3; up: V3; hidden: boolean; tangent: boolean; centre: boolean; cut?: { along: V3; line: [number, number | null][] }; circle?: V3; breaks?: { up: boolean; from: number; to: number; gap: number }[]; without?: string[]; whole?: string[] };
export type Hole = { at: P; pin: string | null; part: number; d: number; depth: number | null; bore: P | null; sink: P | null; far: boolean };
export type PartRow = { name: string; names: string[]; quantity: number; material: string; grams: number | null; volume_mm3: number; aid?: boolean };
export type Raw = { stamp: string; lines: { c: string; p: number; k: string; d: number[] }[]; faces: { p: number; rings: P[][] }[]; pins: { n: string; p: P; m: P; part: number }[]; moved: Record<string, { n: string; m: P } | null>; holes: Hole[]; box: G.Box; notes: string[]; error?: string };
export type Answer = { stamp: string; min?: V3; max?: V3; parts: PartRow[]; views: Raw[] };
/** How a view was made, and what in it can be held on to. */
export type View = {
  spec: Spec; title: string; kind: "plain" | "iso" | "section" | "detail"; /** The view it was taken from, and its letter there. */ parent?: string; letter?: string;
  /** True millimetres to drawing units; and how much larger than life. */ k: number; scale: number;
  stamp: string; /** Why it no longer shows the model. */ late?: string;
  /** The first `n` objects of the block are the model's; `parts` says whose each is. */ n: number; parts: number[]; names: string[];
  pins: [name: string, at: P][]; holes: Hole[]; box: G.Box; /** Holes carry the letters of a hole table. */ tags?: boolean; /** How tall its own letters stand, and how much lower its label is than usual, to clear the sizes. */ letters?: number; drop?: number;
  /** The cutting line on the parent, in true millimetres, and the way its arrows look. */ path?: P[]; look?: P;
  /** Holes or corners of the parent that the cut or the detail was put on, where they were, and which points of the path go with each. */ hold?: { pin: string; at: P; v: number[] }[]; /** All of those are gone from the model. */ astray?: boolean;
};
type Insert = Extract<Ent, { t: "insert" }>;

// ---- Directions ----

export const cross3 = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]].map((n) => n + 0) as V3;
const sum = (...l: [V3, number][]): V3 => { const v = [0, 1, 2].map((i) => l.reduce((n, [a, k]) => n + a[i] * k, 0)), z = Math.hypot(...v); return v.map((n) => { const q = n / z; return Math.abs(q - Math.round(q)) < 1e-12 ? Math.round(q) + 0 : q; }) as V3; };
export const FACES: Record<string, [right: V3, up: V3]> = { Front: [[1, 0, 0], [0, 0, 1]], Top: [[1, 0, 0], [0, 1, 0]], Right: [[0, 1, 0], [0, 0, 1]], Left: [[0, -1, 0], [0, 0, 1]], Back: [[-1, 0, 0], [0, 0, 1]], Bottom: [[1, 0, 0], [0, -1, 0]], Isometric: [sum([[1, 1, 0], 1]), sum([[-1, 1, 2], 1])] };
export const plain = (right: V3, up: V3, hidden = true): Spec => ({ right, up, hidden, tangent: true, centre: true });
/** The view that belongs beside another: `way` is where it is put, in the third or the first angle. */
export function beside(s: Spec, way: P, angle: 1 | 3): { spec: Spec; name: string; iso: boolean } {
  const r = s.right, u = s.up, t = cross3(r, u), slope = Math.abs(way[0]) > 1e-9 && Math.abs(way[1]) > 1e-9 && Math.min(Math.abs(way[0]), Math.abs(way[1])) / Math.max(Math.abs(way[0]), Math.abs(way[1])) > 0.5, f = angle === 3 ? 1 : -1;
  if (slope) { const a = f * Math.sign(way[0]), b = f * Math.sign(way[1]), to = sum([r, a], [u, b], [t, 1]), right = sum([r, 1], [t, -a]); return { spec: { ...plain(right, cross3(to, right), false), centre: false }, name: "Isometric", iso: true }; }
  const [right, up] = Math.abs(way[0]) > Math.abs(way[1]) ? [sum([t, -f * Math.sign(way[0])]), u] : [r, sum([t, -f * Math.sign(way[1])])], same = (a: V3, b: V3) => a.every((n, i) => Math.abs(n - b[i]) < 1e-9), to = cross3(right, up);
  return { spec: plain(right, up), name: Object.keys(FACES).find((n) => same(cross3(...FACES[n]), to)) ?? "View", iso: false };
}
/** A direction of a view, in the model. */
export const along3 = (s: Spec, d: P): V3 => s.right.map((r, i) => { const n = r * d[0] + s.up[i] * d[1]; return Math.abs(n - Math.round(n)) < 1e-12 ? Math.round(n) + 0 : n; }) as V3;
/** How a cut along `d` is looked at: `s` is 1 when the reader stands on the side `d` turned right points to, -1 on the other. */
export function facing(from: Spec, d: P, s: number): { right: V3; up: V3; along: V3; look: P } { const n: P = [d[1], -d[0]], to = along3(from, G.mul(n, s)), D = along3(from, d), [right, up] = Math.abs(d[1]) > Math.abs(d[0]) ? [cross3(D, to), D] : [D, cross3(to, D)]; return { right, up, along: D, look: G.mul(n, -s).map((x) => x + 0) as P }; }

// ---- Where things truly are ----

const broken = (s: Spec) => [...(s.breaks ?? [])].sort((a, b) => a.from - b.from);
/** True place to drawn place on a broken view, in millimetres. */
export function drawnAt(s: Spec, p: P): P { const q: P = [...p]; for (const b of broken(s)) { const i = b.up ? 1 : 0; if (p[i] >= b.to) q[i] -= b.to - b.from - b.gap; else if (p[i] > b.from) q[i] -= ((p[i] - b.from) * (b.to - b.from - b.gap)) / (b.to - b.from); } return q; }
/** Drawn place to true place. */
export function trueAt(s: Spec, p: P): P { const q: P = [...p]; for (const b of broken(s)) { const i = b.up ? 1 : 0; if (q[i] >= b.from + b.gap) q[i] += b.to - b.from - b.gap; else if (q[i] > b.from) q[i] = b.from + ((q[i] - b.from) * (b.to - b.from)) / (b.gap || 1); } return q; }
export const isView = (e: Ent | undefined, blocks: Blocks): e is Insert => e?.t === "insert" && !!blocks[e.name]?.view;
/** A point of the drawing in the view's own true millimetres. */
export function local(e: Insert, blocks: Blocks, p: P): P { const b = blocks[e.name], v = b.view!; return trueAt(v.spec, G.mul(G.inverse(G.placed(e, b.base))(p), 1 / v.k)); }
/** And back. */
export function outward(e: Insert, blocks: Blocks, p: P): P { const b = blocks[e.name], v = b.view!; return G.go(G.placed(e, b.base), G.mul(drawnAt(v.spec, p), v.k)); }
/** Whether sizes read off the paper would be wrong. */
export const distorts = (e: Insert, blocks: Blocks, unit: Unit) => { const v = blocks[e.name].view!; return !!v.spec.breaks?.length || Math.abs(v.k * e.scale * UNIT_MM[unit] - 1) > 1e-9; };
/** Where a point truly lies, in drawing units, turned as the view is. */
export function truth(e: Insert, blocks: Blocks, p: P, unit: Unit): P { const q = G.mul(local(e, blocks, p), 1 / UNIT_MM[unit]); return G.go({ ...G.spin([0, 0], e.rot), flip: e.flip }, q); }
/** The pin at a point, within a hair. */
export function pinAt(e: Insert, blocks: Blocks, p: P): { name: string; at: P } | null {
  const b = blocks[e.name], m = G.placed(e, b.base), q = G.inverse(m)(p), near = 0.004 * b.view!.k; let best: { name: string; at: P } | null = null, d = near;
  for (const [name, at] of b.view!.pins) if (Math.abs(at[0] - q[0]) <= d) { const x = G.dist(at, q); if (x <= d) { d = x; best = { name, at: G.go(m, at) }; } } return best;
}
/** The radii of round lines about a pin, smallest first, in drawing units inside the block. */
function radii(b: Blocks[string], at: P): number[] { const v = b.view!, l: number[] = []; for (const e of b.ents.slice(0, v.n)) if ((e.t === "circle" || e.t === "arc") && e.layer !== "Center" && G.dist(e.c, at) < 0.004 * v.k && !l.some((r) => Math.abs(r - e.r) < 0.004 * v.k)) l.push(e.r); return l.sort((x, y) => x - y); }
/** What a dimension of a round line holds on to: the pin at its middle, and which of the rings round it. */
export function roundTie(e: Insert, blocks: Blocks, c: P, r: number): Tie | undefined { const p = pinAt(e, blocks, c); if (!p) return; const b = blocks[e.name], l = radii(b, b.view!.pins.find(([n]) => n === p.name)![1]), i = l.findIndex((x) => Math.abs(x * e.scale - r) < 0.005 * b.view!.k * e.scale); return i < 0 ? undefined : [e.id, `r|${p.name}|${i}`]; }
/** What a place on an edge holds on to: how far it is from one end to the other, or where on the ring. */
export function edgeTie(e: Insert, blocks: Blocks, p: P): Tie | undefined {
  const b = blocks[e.name], v = b.view!, m = G.placed(e, b.base), near = 0.004 * v.k, q = G.inverse(m)(p); if (!G.boxHit(v.box, [q[0], q[1], q[0], q[1]], near)) return;
  for (const x of b.ents.slice(0, v.n)) {
    if (x.layer === "Center" || (x.t !== "line" && x.t !== "circle" && x.t !== "arc") || G.nearest(x, q).d > near) continue;
    if (x.t === "line") { const [s, t] = [x.a, x.b].map((c) => pinAt(e, blocks, G.go(m, c))?.name), w = G.dist(x.a, q) / (G.dist(x.a, x.b) || 1); if (s && t && s !== t) return [e.id, `e|${s}|${t}|${w}`]; }
    else { const t = roundTie(e, blocks, G.go(m, x.c), x.r * e.scale); if (t) return [e.id, `${t[1]}|${G.angle(x.c, q)}`]; }
  }
}
/** The point or ring a tie names in a view. "e|pin|pin|share" is a place between two. "v|pin", or "r|pin|ring" with an angle after it for a place on the ring. */
export function held(e: Ent, at: string, blocks: Blocks): { p: P; r?: number } | null {
  if (!isView(e, blocks)) return null; const b = blocks[e.name], [k, name, i, w] = at.split("|"), find = (n: string) => b.view!.pins.find(([q]) => q === n)?.[1]; if (k === "e") { const s = find(name), t = find(i); return s && t ? { p: G.go(G.placed(e, b.base), G.add(s, G.mul(G.sub(t, s), +w))) } : null; } const pin = b.view!.pins.find(([n]) => n === name); if (!pin) return null; const m = G.placed(e, b.base), p = G.go(m, pin[1]); if (k === "v") return { p };
  const l = radii(b, pin[1]), r = l[Math.min(+i, l.length - 1)]; if (r === undefined) return null; return w === undefined ? { p, r: r * e.scale } : { p: G.go(m, G.polar(pin[1], +w, r)), r: r * e.scale };
}

// ---- From the model's answer to a block ----

const LAYERS: Record<string, [string, string, string, number]> = { Visible: ["Visible", "#ffffff", "Continuous", 0.5], Hidden: ["Hidden", "#f0a26b", "Hidden", 0.25], Center: ["Center", "#e8635a", "Center", 0.18], Tangent: ["Tangent", "#8b93a7", "Continuous", 0.13], Hatch: ["Hatch", "#8b93a7", "Continuous", 0.13], Section: ["Section", "#5b9cf5", "Center", 0.5], Dimensions: ["Dimensions", "#59c3b0", "Continuous", 0.18] };
const INK: Record<string, string> = { v: "Visible", h: "Hidden", c: "Center", t: "Tangent", b: "Tangent" };
export const withLayers = (d: Doc): Doc => { const more = Object.values(LAYERS).filter(([n]) => !d.layers.some((l) => l.name === n)); return more.length ? { ...d, layers: [...d.layers, ...more.map((l) => layer(...l))] } : d; };
/** The model's lines as objects, `k` drawing units to a millimetre. */
export function bake(raw: Raw, k: number, unit: Unit): { ents: Ent[]; parts: number[] } {
  let id = 1; const ents: Ent[] = [], parts: number[] = [], one = 1 / UNIT_MM[unit], put = (s: Shape, on: string, part: number) => { ents.push({ id: id++, layer: on, color: null, ltype: null, lw: null, ...(one !== 1 && (on === "Hidden" || on === "Center") ? { lts: one } : {}), ...s } as Ent); parts.push(part); };
  raw.faces.forEach((f) => put({ t: "hatch", loops: f.rings.map((r) => r.map((p) => G.mul(p, k))), pattern: "ANSI31", scale: one * (1 + 0.35 * (Math.floor(f.p / 2) % 3)), angle: f.p % 2 ? Math.PI / 2 : 0 }, "Hatch", f.p));
  for (const { c, p, k: s, d } of raw.lines) {
    const at = (i: number): P => [d[i] * k, d[i + 1] * k], on = INK[c] ?? "Visible", whole = (w: number) => Math.abs(w) > G.TAU - 1e-6;
    if (s === "l") put({ t: "line", a: at(0), b: at(2) }, on, p); if (s === "a") put(whole(d[4]) ? { t: "circle", c: at(0), r: d[2] * k } : { t: "arc", c: at(0), r: d[2] * k, s: G.norm(d[3]), e: G.norm(d[3] + d[4]) }, on, p);
    if (s === "e") put({ t: "ellipse", c: at(0), major: at(2), ratio: d[4], s: whole(d[6]) ? 0 : G.norm(d[5]), e: whole(d[6]) ? G.TAU : G.norm(d[5] + d[6]) }, on, p);
    if (s === "p") { const pts: P[] = []; for (let i = 0; i + 1 < d.length; i += 2) pts.push(at(i));
      // A curve seen edge on doubles back over itself: on paper it is a straight line.
      const b = G.boxOf(pts), [a, z] = b[2] - b[0] > b[3] - b[1] ? [pts.reduce((m, q) => (q[0] < m[0] ? q : m)), pts.reduce((m, q) => (q[0] > m[0] ? q : m))] : [pts.reduce((m, q) => (q[1] < m[1] ? q : m)), pts.reduce((m, q) => (q[1] > m[1] ? q : m))], u = G.unit(G.sub(z, a)); if (pts.every((q) => Math.abs(G.cross(u, G.sub(q, a))) < 2e-3 * k)) { put({ t: "line", a, b: z }, on, p); continue; }
      put({ t: "pline", pts, bulge: pts.map(() => 0), closed: false }, on, p); }
  }
  return { ents, parts };
}
/** A block for one view, still without its label. */
export function block(raw: Raw, made: Pick<View, "spec" | "title" | "kind" | "scale"> & Partial<View>, unit: Unit, names: string[]): Blocks[string] {
  const k = made.scale / UNIT_MM[unit], { ents, parts } = bake(raw, k, unit), { late: _, ...rest } = made;
  return { base: [0, 0], ents, view: { ...rest, k, stamp: raw.stamp, n: ents.length, parts, names, pins: raw.pins.map((p) => [p.n, G.mul(p.p, k)]), holes: raw.holes, box: raw.box.map((n) => n * k) as G.Box } };
}
export const partNames = (rows: PartRow[]): string[] => { const out: string[] = []; rows.forEach((r) => (r as PartRow & { parts?: number[] }).parts?.forEach((i, j) => (out[i] = r.names[j] ?? r.name))); return out; };
export const freeName = (blocks: Blocks) => { let n = 1; while (blocks[`*V${n}`]) n++; return `*V${n}`; };
const LETTERS = "ABCDEFGHJKLMNPRTUVWYZ";
export const freeLetter = (d: Doc) => { const used = new Set([...Object.values(d.blocks).map((b) => b.view?.letter), ...d.ents.map((e) => (e.t === "sym" && e.kind === "datum" ? e.text : undefined))]); return [...LETTERS, ...[...LETTERS].map((l) => l + l)].find((l) => !used.has(l)) ?? "?"; };

// ---- Labels, cutting lines and hole letters ----

/** What makes two holes the same: their sizes to a hundredth, and the side they start from. */
const kindOf = new WeakMap<Hole, string>();
export const holeKind = (h: Hole): string => { let k = kindOf.get(h); if (k === undefined) kindOf.set(h, (k = sayKind(h))); return k; };
const sayKind = (h: Hole) => JSON.stringify([h.d, h.depth, h.bore, h.sink].map((x) => (x === null ? null : [x].flat().map((n) => +n.toFixed(2)))).concat([[+h.far]]));
/** Holes alike share a letter: A1, A2, B1. */
export function holeTags(v: View): { tag: string; hole: Hole }[] { const kinds = new Map<string, Hole[]>(); for (const h of v.holes) { const k = holeKind(h); kinds.set(k, [...(kinds.get(k) ?? []), h]); } return [...kinds.values()].sort((a, b) => a[0].d - b[0].d).flatMap((l, i) => l.sort((a, b) => a.at[0] - b.at[0] || a.at[1] - b.at[1]).map((hole, j) => ({ tag: `${LETTERS[i % LETTERS.length]}${j + 1}`, hole }))); }
const slots = new WeakMap<Ent, { a: P; b: P; r: number }[]>();
/** The slots of a view, read once for as long as its lines stay the same. */
function square1(name: string, d: Doc): { a: P; b: P; r: number }[] | null { const b = d.blocks[name], first = b.ents[0]; if (!first || b.view!.kind === "iso") return null; let l = slots.get(first); if (!l) { const s = square({ t: "insert", name, at: [0, 0], scale: 1, rot: 0, flip: false, id: 0, layer: "0", color: null, ltype: null, lw: null }, b.view!); l = s ? slotsOf(d, s).filter((q) => !q.hidden) : []; slots.set(first, l); } return l; }
function trimmings(name: string, d: Doc, h0: number): Ent[] {
  const { view: v, ents: own } = d.blocks[name], w = v!, h = w.letters ?? h0, out: Ent[] = []; let id = w.n + 1; const put = (s: Shape, on: string, more: Partial<Ent> = {}) => out.push({ id: id++, layer: on, color: null, ltype: null, lw: null, ...more, ...s } as Ent), words = (text: string, at: P, more: Partial<Ent> = {}, k = 1) => put({ t: "text", at, h: h * k, rot: 0, text, just: "MC" }, "Dimensions", more); void own;
  const kids = Object.entries(d.blocks).filter(([n, b]) => b.view?.parent === name && d.ents.some((e) => e.t === "insert" && e.name === n)).map(([, b]) => b.view!), at = (p: P) => G.mul(drawnAt(w.spec, p), w.k); let low = w.box[1];
  for (const c of kids) {
    if (c.kind === "detail" && c.spec.circle) { const [x, y, r] = c.spec.circle, m = at([x, y]), R = r * w.k; put({ t: "circle", c: m, r: R }, "Section"); words(c.letter!, G.add(m, G.polar([0, 0], Math.PI / 4, R + h * 1.1)), {}, 1.3); }
    if (c.kind === "section" && c.path && c.look) {
      const p = c.path.map(at), n = p.length, far = h * 1.2, u = G.unit(G.sub(p[0], p[1])), z = G.unit(G.sub(p[n - 1], p[n - 2])), stop = c.spec.cut?.line.findIndex(([, y]) => y === null) ?? -1; const L = c.spec.cut!, ahead = G.dot(z, [0, 1].map((k) => L.along.reduce((s, x, i) => s + x * (k ? w.spec.up : w.spec.right)[i], 0)) as P) > 0;
      // The line reaches past the part, however large it is now; only the end of a half cut stops inside.
      const reach = (i: number, way: P) => { if (stop >= 0 && (stop === 0) === (ahead ? i === 0 : i !== 0)) return; p[i] = G.add(p[i], G.mul(way, Math.max(0, ...[[0, 1], [2, 1], [2, 3], [0, 3]].map(([a, b]) => G.dot(G.sub([w.box[a], w.box[b]], p[i]), way))))); }; reach(0, u); reach(n - 1, z); const line = [G.add(p[0], G.mul(u, far)), ...p.slice(1, -1), G.add(p[n - 1], G.mul(z, far))]; put({ t: "pline", pts: line, bulge: line.map(() => 0), closed: false }, "Section");
      for (const [e, way] of [[line[0], u], [line[n - 1], z]] as const) { const tip = G.add(e, G.mul(c.look, h * 2.6)), side = G.mul(G.left(c.look), h * 0.55), neck = G.add(e, G.mul(c.look, h * 1.3)); put({ t: "line", a: e, b: neck }, "Section", { ltype: "Continuous" }); put({ t: "hatch", loops: [[tip, G.add(neck, side), G.sub(neck, side)]], pattern: "SOLID", scale: 1, angle: 0 }, "Section"); words(c.letter!, G.add(G.add(e, G.mul(way, h * 1.1)), G.mul(c.look, h * 0.9)), {}, 1.3); low = Math.min(low, e[1] - h * 2); }
    }
  }
  if (w.tags) for (const { tag, hole } of holeTags(w)) { const r = Math.max(hole.d, hole.bore?.[0] ?? 0, hole.sink?.[0] ?? 0) / 2; words(tag, G.add(at(hole.at), G.polar([0, 0], Math.PI / 4, r * w.k + h * 0.9))); }
  // A thread seen face on is three quarters of a thin circle round its hole (ISO 6410-1).
  for (const e of d.ents) if (e.t === "leader" && e.thread && e.tie?.a && d.ents.some((x) => x.id === e.tie!.a![0] && x.t === "insert" && x.name === name)) { const pin = e.tie.a[1].split("|")[1], hole = w.holes.find((q) => q.pin === pin); let r = 0; try { r = readThread(e.thread).major / 2; } catch { /* says so in the note */ } if (hole && r) for (const q of w.holes) if (q.part === hole.part && holeKind(q) === holeKind(hole) && !q.far) put({ t: "arc", c: at(q.at), r: r * w.k, s: (100 * Math.PI) / 180, e: (10 * Math.PI) / 180 }, "Tangent"); }
  // Slots get centre lines as holes do.
  const line = square1(name, d); if (line && w.spec.centre) for (const q of line) { const a = at(q.a), b = at(q.b), u = G.unit(G.sub(b, a)), n = G.left(u), m = G.mid(a, b), r = q.r * w.k, past = Math.min(h, r * 0.8); for (const [p, z] of [[G.sub(a, G.mul(u, r + past)), G.add(b, G.mul(u, r + past))], [G.sub(m, G.mul(n, r + past)), G.add(m, G.mul(n, r + past))]] as [P, P][]) put({ t: "line", a: p, b: z }, "Center", { lts: Math.min(1, (r + past) / (w.letters ?? h) / 6) / (UNIT_MM[d.units.unit]) }); }
  const mid = (w.box[0] + w.box[2]) / 2, said = w.kind === "section" ? `SECTION ${w.letter}-${w.letter}` : w.kind === "detail" ? `DETAIL ${w.letter}` : "", 
    // On a sheet it is the scale on the paper that counts. A view says its own only where the title block says another.
on = d.sheets.map((s) => ({ s, l: shownViews(s, d) })).filter((q) => q.l.some((x) => x.name === name)), real = on.length ? [...new Set(on.flatMap((q) => q.l).filter((x) => x.name === name).map((x) => x.scale))] : [w.scale], more = (on.length ? on.some((q) => q.l.some((x) => x.name === name && sayScale(x.scale) !== sheetScale(q.s, d))) : w.scale !== 1) ? `SCALE ${real.map(sayScale).join(" AND ")}` : ""; let y = Math.min(low, w.box[1] - (w.drop ?? 0)) - h * 2.5;
  for (const s of [said, more]) if (s) { words(s, [mid, y]); y -= h * 1.7; } if (w.late) words(`OUT OF DATE: ${w.late}`, [mid, y], { color: "#e8635a" }); return out;
}
/** Labels and cutting lines follow what is drawn. Gives back the same drawing when nothing differs. */
export function dress(d: Doc): Doc {
  const names = Object.keys(d.blocks).filter((n) => d.blocks[n].view); if (!names.length) return d; const st = d.dims[d.dim] ?? G.STANDARD, h = st.h * st.all; let blocks = d.blocks;
  for (const n of names) { const b = d.blocks[n], was = b.ents.slice(b.view!.n), now = trimmings(n, d, h); if (JSON.stringify(was) !== JSON.stringify(now)) blocks = { ...blocks, [n]: { ...b, ents: [...b.ents.slice(0, b.view!.n), ...now] } }; }
  return blocks === d.blocks ? d : { ...d, blocks };
}

// ---- Drawing them again ----

/** Whether a size on a view has an end that holds on to nothing. */
export const loose = (e: Extract<Ent, { t: "dim" }>) => !!e.from && (e.kind === "radius" || e.kind === "diameter" || e.kind === "arc" ? !e.tie?.c && !(e.tie?.a && e.tie.b) : !e.tie?.a || (e.kind !== "ordinate" && !e.tie.b));

/** The pins of a view that something holds on to. */
const names = (d: Doc, block: string): string[] => { const ids = new Set(d.ents.filter((e) => e.t === "insert" && e.name === block).map((e) => e.id)), out = new Set<string>(); for (const e of d.ents) { if ("tie" in e && e.tie && e.t !== "hatch") for (const t of Object.values(e.tie) as (Tie | undefined)[]) if (t && ids.has(t[0]) && /^[vre]\|/.test(t[1])) { const [k, a, b] = t[1].split("|"); out.add(a); if (k === "e") out.add(b); } if (e.t === "table" && e.of?.k === "holes" && ids.has(e.of.view) && e.of.pin) out.add(e.of.pin); } for (const b of Object.values(d.blocks)) if (b.view?.parent === block) b.view.hold?.forEach((h) => out.add(h.pin)); return [...out]; };
export type Job = { do: "letters"; text: string } | { do: "stamp" } | { do: "parts" } | { do: "views"; views: { spec: Spec; pins: string[] }[] };
export const askFor = (d: Doc, list: string[], specs: Record<string, Spec> = {}): Job => ({ do: "views", views: list.map((n) => ({ spec: specs[n] ?? d.blocks[n].view!.spec, pins: names(d, n) })) });
/** The pins a cut or a detail was put on, best first: the middle of something round, then a corner, no further than `most` true millimetres. A few, since any one of them may go. */
export function heldAt(v: View, far: (p: P) => number, most: number): { pin: string; at: P }[] {
  return v.pins.flatMap(([pin, q]) => { const at = trueAt(v.spec, G.mul(q, 1 / v.k)), x = far(at); return x > most ? [] : [{ pin, at, cost: x + (middle(pin) ? 0 : 2 * most + 1) }]; }).sort((a, b) => a.cost - b.cost).slice(0, 4).map(({ pin, at }) => ({ pin, at }));
}
export const middle = (pin: string) => pin[0] === "m" && pin.endsWith(";");
/** Where cuts and details go now that the holes they were put on have moved. */
export function steer(d: Doc, list: string[], got: Answer): { specs: Record<string, Spec>; change: Record<string, Partial<View>> } {
  const specs: Record<string, Spec> = {}, change: Record<string, Partial<View>> = {};
  for (const n of list) {
    const v = d.blocks[n].view!, from = v.parent ? got.views[list.indexOf(v.parent)] : undefined; if (!v.hold || !from?.moved) continue;
    let spec = v.spec, path = v.path, moved = false; const led = new Set<string>(), hold = v.hold.flatMap((h): typeof v.hold & {} => {
      const to = from.moved[h.pin]; if (!to?.m) return []; if (led.has(h.v.join())) return [{ ...h, pin: to.n, at: to.m }]; led.add(h.v.join()); const by = G.sub(to.m, h.at); if (G.len(by) < 2e-3) return [{ ...h, pin: to.n }]; moved = true;
      if (spec.circle) spec = { ...spec, circle: [spec.circle[0] + by[0], spec.circle[1] + by[1], spec.circle[2]] };
      if (spec.cut && path && v.look) {
        const deep = G.dot(by, v.look), along = G.sub(by, G.mul(v.look, deep)), P0 = d.blocks[v.parent!].view!.spec, dir: P = [0, 1].map((k) => spec.cut!.along.reduce((s, x, i) => s + x * (k ? P0.up : P0.right)[i], 0)) as P, half = spec.cut.line.some(([, y]) => y === null), s = half ? G.dot(along, dir) : 0;
        path = path.map((p, i) => (h.v.includes(i) ? G.add(p, G.add(G.mul(v.look!, deep), half ? along : [0, 0])) : p));
        spec = { ...spec, cut: { ...spec.cut, line: spec.cut.line.map(([a, y], i): [number, number | null] => [a + s, y === null ? null : half || h.v.includes(i) ? y - deep : y]) } };
      }
      return [{ ...h, pin: to.n, at: to.m }];
    });
    change[n] = { spec, path, hold, astray: v.astray || v.hold.some((h) => !led.has(h.v.join())) || undefined }; if (moved) specs[n] = spec;
  }
  return { specs, change };
}
/** Puts new answers in place of old views. Dimensions move to where their edges went; those whose edge is gone say so. */
export function renew(d: Doc, list: string[], got: Answer, change: Record<string, Partial<View>> = {}): { doc: Doc; lost: number; failed: string[] } {
  const unit = d.units.unit, blocks = { ...d.blocks }, failed: string[] = [], moved = new Map<number, Record<string, { n: string } | null>>(), all = partNames(got.parts); let lost = 0;
  list.forEach((n, i) => {
    const raw = got.views[i], old = blocks[n].view!; if (!raw || raw.error) { failed.push(`${old.title}: ${raw?.error ?? "no answer"}`); blocks[n] = { ...blocks[n], view: { ...old, late: raw?.error ?? "it could not be drawn" } }; return; }
    blocks[n] = block(raw, { ...old, ...change[n] }, unit, all); for (const e of d.ents) if (e.t === "insert" && e.name === n) moved.set(e.id, raw.moved);
  });
  const follow = (t: Tie | undefined): Tie | null | undefined => { const m = t && moved.get(t[0]); if (!t || !m || !/^[vre]\|/.test(t[1])) return t; const [k, n, ...rest] = t[1].split("|"), is = (x: string) => (x in m ? m[x] : { n: x }), to = is(n), two = k === "e" ? is(rest[0]) : null; if (!to || (k === "e" && !two)) return null; return [t[0], [k, to.n, ...(two ? [two.n, ...rest.slice(1)] : rest)].join("|")]; };
  const other = new Set(list.filter((n, i) => !got.views[i]?.error && got.views[i]?.stamp !== d.blocks[n].view!.stamp)), changed = (id: number) => { const v = d.ents.find((x) => x.id === id); return v?.t === "insert" && other.has(v.name); };
  const ents = d.ents.map((e0): Ent => {
    // A size that holds on to nothing cannot follow, so it is not to be trusted any more.
    const e = e0.t === "dim" && !e0.lost && loose(e0) && changed(e0.from!) ? (lost++, { ...e0, lost: true }) : e0;
    // A detail stays where it was put on the paper, though what it shows has moved on the part.
    if (moved.has(e.id) && e.t === "insert") { const was = d.blocks[e.name], a = was.view!.spec.circle, b = blocks[e.name].view!.spec.circle; if (!a || !b || (a[0] === b[0] && a[1] === b[1])) return { ...e }; const m = G.placed(e, was.base), go = (c: number[]) => G.go(m, G.mul([c[0], c[1]], was.view!.k)); return { ...e, at: G.add(e.at, G.sub(go(a), go(b))) }; }
    if (e.t === "table" && e.of?.k === "holes" && e.of.pin) { const t = follow([e.of.view, `v|${e.of.pin}`]); return { ...e, of: { ...e.of, pin: t ? t[1].slice(2) : undefined } }; }
    if (!("tie" in e) || !e.tie || e.t === "hatch") return e; let gone = false, same = true; const tie: Record<string, Tie> = {};
    for (const [k, t] of Object.entries(e.tie) as [string, Tie | undefined][]) { if (!t) continue; const n = follow(t); if (n) tie[k] = n; else gone = true; if (n !== t && (!n || n[1] !== t[1])) same = false; }
    if (gone) lost++; return same ? e : ({ ...e, tie: Object.keys(tie).length ? tie : undefined, ...(gone && e.t === "dim" ? { lost: true } : {}) } as Ent);
  });
  return { doc: settle({ ...withLayers(d), blocks, ents, parts: got.parts }), lost, failed };
}
const said = (n: number, w: string) => `${n} ${w}${n === 1 ? "" : "s"}`;
/** Draws every view again, or says why the model no longer fits them. Waits for a command that is under way, and starts over when the drawing changed meanwhile. */
export async function refresh(E: Engine): Promise<string | null> {
  for (let i = 0; i < 5; i++) {
    if (E.ask) await new Promise<void>((ok) => { const off = E.listen(() => { if (!E.ask) { off(); ok(); } }); });
    const r = await once(E); if (r !== undefined) return r;
  }
  return null;
}
/** One try; nothing when the drawing changed under it. */
async function once(E: Engine): Promise<string | null | undefined> {
  const list = Object.keys(E.doc.blocks).filter((n) => E.doc.blocks[n].view && E.doc.ents.some((e) => e.t === "insert" && e.name === n)); if (!list.length || !E.model) return null;
  const now = E.doc, busy = () => E.doc !== now || !!E.ask, old = list.every((n) => now.blocks[n].view!.late);
  const late = (why: string) => { if (old) return null; E.change(() => { const blocks = { ...E.doc.blocks }; for (const n of list) blocks[n] = { ...blocks[n], view: { ...blocks[n].view!, late: why } }; E.doc = dress({ ...E.doc, blocks }); }); return `The views are out of date: ${why}. VIEWUPDATE draws them again.`; };
  let stamp = ""; try { stamp = ((await E.model({ do: "stamp" })) as { stamp: string }).stamp; } catch { /* no model */ } if (busy()) return; if (!stamp) return late("there is no 3D model to draw");
  if (list.every((n) => now.blocks[n].view!.stamp === stamp && !now.blocks[n].view!.late)) return null;
  let got = (await E.model(askFor(now, list))) as Answer; if (busy()) return; const s = steer(now, list, got); if (Object.keys(s.specs).length) { got = (await E.model(askFor(now, list, s.specs))) as Answer; if (busy()) return; }
  // Another model altogether is not drawn over this one's views.
  const parts = new Set(partNames(got.parts)), known = new Set(list.flatMap((n) => now.blocks[n].view!.names)), pins = got.views.flatMap((v) => Object.values(v.moved ?? {})); if (![...known].some((n) => parts.has(n)) || (pins.length > 1 && pins.every((p) => !p))) return late("the 3D model is now a different one");
  const r = renew(now, list, got, s.change); E.change(() => { E.doc = r.doc; }); return `${said(list.length, "view")} drawn again from the changed model.${r.lost ? ` ${said(r.lost, "size or note")} lost the edge it was on.` : ""}${r.failed.length ? ` Not drawn: ${r.failed.join("; ")}.` : ""}${astray(r.doc)}${E.unsized()}`;
}
/** Cuts and details whose hole is gone. */
export const astray = (d: Doc) => Object.values(d.blocks).filter((b) => b.view?.astray).map((b) => ` ${b.view!.title} was put on a hole or corner that is gone: check where it is.`).join("");
