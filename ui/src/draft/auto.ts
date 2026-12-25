/** Placing sizes and notes by themselves: which view says what, on which side, and where the words go so that none overlap. */
import type { Engine } from "./commands.ts";
import * as G from "./geom.ts";
import type { Ent, P, Shape } from "./geom.ts";
import { richWidth } from "./glyphs.ts";
import { bitsOf, compare, datumOf, given, markOf, needs, ringAt, slotsOf, viewsOf, type Axis, type Lack, type Needs, type Note, type Place, type Spot, type Square } from "./needs.ts";
import { callout, alike, wordsFor } from "./notes.ts";
import { held, outward } from "./views.ts";

export const WAYS = ["auto", "baseline", "chain", "ordinate"] as const;
export type Way = (typeof WAYS)[number];
/** What a person can ask for: how sizes run, and where they start on each axis of the model, in millimetres. */
export type Steer = { way: Way; zero?: (number | undefined)[] };
/** One run of sizes along one side of a view. */
export type Row = { view: Square; up: boolean; /** -1: under the view or left of it. 1: over it or right of it. */ side: 1 | -1; way: "baseline" | "chain" | "ordinate"; zero: Place; list: Place[] };
export type Load = { rows: Row[]; notes: { view: Square; note: Note; spot: Note["spots"][number] }[]; rounds: { view: Square; r: number; pins: [string, string]; side: 1 | -1 }[]; /** Places no view shows well enough to size. */ left: Place[] };
const MOST = 40;

/** Shares out what is missing over the views. */
export function share(n: Needs, lack: Lack, steer: Steer, only?: Set<number>): Load {
  const rows: Row[] = [], left: Place[] = [], views = n.views.filter((s) => s.v.kind !== "detail" && (!only || only.has(s.e.id)));
  for (const axis of [0, 1, 2] as Axis[]) {
    const all = n.places[axis], z = steer.zero?.[axis], zero = z !== undefined ? all.find((p) => Math.abs(p.at - z) < 0.02) : all[datumOf(all)]; if (!zero) continue;
    // Of places that hang together already, one is enough: the end of the part, so that its size over all is there to read.
    const one = new Map<number, Place>(); for (const p of lack.places) { if (p.axis !== axis || p === zero) continue; const g = lack.group[axis][all.indexOf(p)]; if (!one.has(g) || p === all.at(-1) || p === all[0]) one.set(g, p); } let todo = [...one.values()].sort((a, b) => a.at - b.at); if (!todo.length) continue;
    const sees = (p: Place, s: Square) => p.spots.filter((q) => q.view === s && q.long >= 0), on = views.filter((s) => (s.x === axis || s.y === axis) && sees(zero, s).length);
    // A centre belongs to the view that looks along its axis; a face to one that shows its edge in full lines.
    const good = (p: Place, s: Square) => { const l = sees(p, s); if (!l.length) return 0; if (p.kind === "centre") return l.some((q) => { const m = markOf(q.tie.split("|")[1]); return m?.round && Math.abs(m.axis[s.z]) > 0.99; }) ? 3 : 0.5; const long = Math.max(...l.map((q) => q.long)); return long > 0 ? 2 + Math.min(0.9, long / 1e4) : l.every((q) => q.hidden) ? 0.3 : 0.6; };
    const total = new Map(on.map((s) => [s, todo.reduce((t, p) => t + (good(p, s) >= 2 ? 1 : 0), 0)])), best = [...on].sort((a, b) => total.get(b)! - total.get(a)! || Number(a.v.kind === "section") - Number(b.v.kind === "section")), got = new Map<Square, Place[]>();
    for (const p of todo) { const s = best.find((q) => good(p, q) >= 2) ?? [...best].sort((a, b) => good(p, b) - good(p, a))[0]; if (!s || !good(p, s)) { left.push(p); continue; } got.set(s, [...(got.get(s) ?? []), p]); }
    todo = [];
    for (const [s, l0] of got) {
      const up = s.y === axis; let l = l0; if (l.length > MOST) { left.push(...l.slice(MOST)); l = l.slice(0, MOST); }
      const put = (list: Place[], side: 1 | -1) => { if (list.length) rows.push({ view: s, up, side, zero, list, way: steer.way === "auto" ? (list.length > 4 ? "ordinate" : "baseline") : steer.way }); };
      const faces = l.filter((p) => p.kind === "face"), middles = l.filter((p) => p.kind !== "face"); if (up || steer.way === "chain" || l.length <= 3 || !faces.length || !middles.length) put(l, -1); else { put(faces, -1); put(middles, 1); }
    }
  }
  const notes: Load["notes"] = [], rounds: Load["rounds"] = [];
  for (const x of lack.notes) {
    // Steps of a turned part read best from the side, where each shows its own length too.
    if (x.kind === "round") { const side = roundFrom(x, n, views); if (side) { rounds.push(side); continue; } }
    const spots = x.spots.filter((q) => views.includes(q.view)); if (!spots.length) continue; const plain = spots.filter((q) => !q.hidden), near = (plain.length ? plain : spots).filter((q) => q.view.v.kind !== "section" && !(x.kind === "hole" && q.view.v.holes.find((h) => h.pin === q.pin)?.far)), l = near.length ? near : spots, view = l[0].view, right = Math.max(...l.filter((q) => q.view === view).map((q) => q.at[0]));
    notes.push({ view, note: x, spot: l.filter((q) => q.view === view && q.at[0] > right - 0.05).sort((a, b) => b.at[1] - a.at[1])[0] });
  }
  return { rows, notes, rounds, left };
}
/** Three or more round steps about one axis: turned, so sized from the side. */
function roundFrom(x: Note, n: Needs, views: Square[]): Load["rounds"][number] | null {
  const own = x.spots[0], alikes = n.notes.filter((q) => q.kind === "round" && q.spots.some((s) => s.view === own.view && G.same(s.at, own.at, 0.05))); if (alikes.length < 2 || x.many > 1) return null; const mine = markOf(own.pin); if (!mine) return null;
  for (const s of views) {
    if (s === own.view || s.z === own.view.z) continue; const ends = s.v.pins.map(([p]) => markOf(p)).filter((m) => m && m.way && m.part === mine.part && Math.abs(m.r - own.r) < 0.02 && Math.abs(m.axis[own.view.z]) > 0.99);
    for (const a of ends) { const b = ends.find((m) => m!.rim === a!.rim && m!.way !== a!.way); if (!b || !a) continue; const at = s.x === own.view.z ? a.at[s.x] * s.xs : a.at[s.y] * s.ys, box = s.v.box.map((q) => q / s.v.k), i = s.x === own.view.z ? 0 : 1; return { view: s, r: own.r, pins: [a.name, b.name], side: at < (box[i] + box[i + 2]) / 2 ? -1 : 1 }; }
  }
  return null;
}

// ---- Room beside the views ----

const FIRST = 3.2, STEP = 2.5;
const lanes = (r: Row) => { if (r.way !== "baseline") return r.way === "chain" ? 1 + Number(r.list.length > 1) : 1; const a = r.list.filter((p) => p.at < r.zero.at).length; return Math.max(a, r.list.length - a); };
const label = (E: Engine, mm: number) => G.sayLength(mm / unitOf(E), E.dimStyle.prec, E.dimStyle.kind, E.dimStyle.zeros, E.dimStyle.bare);
const unitOf = (E: Engine) => ({ mm: 1, cm: 10, m: 1000, in: 25.4, ft: 304.8 })[E.doc.units.unit];
/** The words of a note as they will stand. */
export function sayNote(E: Engine, x: Load["notes"][number]): string { const { note: n, spot: s, view: v } = x; if (n.kind === "hole") { const h = v.v.holes.find((q) => q.pin === s.pin)!; return callout(h, alike(v.v, h).length, E.doc, { of: v.v }); } const [, p, q] = (s.tie ?? `r|${s.pin}|${s.ring}`).split("|"); return wordsFor(n.kind, E.doc, v, p, q) ?? ""; }
/** How much paper the sizes and notes of a view take on each side, in text heights: left, below, right, above. */
export function margins(E: Engine, l: Load, view: Square): [number, number, number, number] {
  const h = E.dimStyle.h * E.dimStyle.all, m = skirts(E, view).map((x) => x / h + 1.5) as [number, number, number, number]; if (view.v.kind === "section" || view.v.kind === "detail") m[1] += 4;
  for (const r of l.rows.filter((x) => x.view === view)) { const i = r.up ? (r.side < 0 ? 0 : 2) : r.side < 0 ? 1 : 3, wide = Math.max(...r.list.map((p) => richWidth(label(E, p.at - r.zero.at), 1))); m[i] += r.way === "ordinate" ? FIRST + wide + 1 : FIRST + (lanes(r) - 1) * STEP + 1.6; }
  for (const side of [-1, 1] as const) { const n = l.rounds.filter((r) => r.view === view && r.side === side).length; if (n) m[view.x === roundAxis(l, view) ? (side < 0 ? 0 : 2) : side < 0 ? 1 : 3] += FIRST + (n - 1) * STEP + 1.6; }
  const w = l.notes.filter((x) => x.view === view).map((x) => richWidth(sayNote(E, x), 1)); if (w.length) m[2] += 4 + Math.max(...w); return m;
}
/** How far the cutting lines and marks of a view reach past it, left, below, right, above. */
export function skirts(E: Engine, view: Square): G.Box { const b = E.doc.blocks[view.name], x = view.v.box, out: G.Box = [0, 0, 0, 0]; for (const e of b.ents.slice(view.v.n)) { if (e.t === "text" && /^(SECTION|DETAIL|SCALE|OUT OF DATE)/.test(e.text)) continue; const q = G.bounds(e, E.doc.blocks, E.doc); out[0] = Math.max(out[0], x[0] - q[0]); out[1] = Math.max(out[1], x[1] - q[1]); out[2] = Math.max(out[2], q[2] - x[2]); out[3] = Math.max(out[3], q[3] - x[3]); } return out; }
const roundAxis = (l: Load, view: Square): Axis => { const r = l.rounds.find((q) => q.view === view), m = r && markOf(r.pins[0]); return m ? (m.axis.findIndex((n) => Math.abs(n) > 0.99) as Axis) : view.x; };

// ---- Laying them down ----

/** What already stands on the paper round the views. */
class Paper {
  words: G.Box[] = []; lines: [P, P][] = []; /** Centre lines: words may cross them, though they rather would not. */ thin: [P, P][] = []; E: Engine;
  constructor(E: Engine, near: G.Box) { this.E = E; for (const e of E.doc.ents) if (e.t !== "xline" && G.boxHit(E.box(e), near)) this.take(e); }
  take(e: Ent) { for (const d of G.draw(e, this.E.doc.blocks, 0.5, this.E.doc)) { for (const w of G.wordsOf(d)) this.words.push(G.boxOf(G.wordsBox(w))); if (d.ent.t !== "hatch" && d.ent.layer !== "Hidden") for (const l of d.lines) for (let i = 1; i < l.length; i++) (d.ent.layer === "Center" ? this.thin : this.lines).push([l[i - 1], l[i]]); } }
  /** How badly these words would sit: over other words is worst, over a line bad. */
  cost(b: G.Box): number { const x: G.Box = [b[0], b[1], b[2], b[3]]; let n = 0; for (const w of this.words) if (G.boxHit(w, x, 1e-6)) n += 10; for (const [p, q] of this.lines) if (crosses(p, q, x)) n++; for (const [p, q] of this.thin) if (crosses(p, q, x)) n += 0.6; return n; }
}
/** Whether a line passes through a box. */
export function crosses(p: P, q: P, b: G.Box): boolean { let t0 = 0, t1 = 1; for (const i of [0, 1]) { const d = q[i] - p[i], lo = b[i] - p[i], hi = b[i + 2] - p[i]; if (Math.abs(d) < 1e-12) { if (lo > 0 || hi < 0) return false; continue; } const a = lo / d, z = hi / d; t0 = Math.max(t0, Math.min(a, z)); t1 = Math.min(t1, Math.max(a, z)); } return t0 <= t1; }
type Dim = Extract<Shape, { t: "dim" }>;
/** Keeps things in a row at least so far apart, moving each as little as it can. */
export function spread(at: number[], gap: number[]): number[] {
  // Runs that touch become one, centred on where its members want to be.
  type Run = { from: number; n: number; mid: number; long: number }; const runs: Run[] = [];
  at.forEach((x, i) => { let r: Run = { from: i, n: 1, mid: x, long: gap[i] }; for (let l = runs.at(-1); l && l.mid + l.long / 2 > r.mid - r.long / 2 + 1e-9; l = runs.at(-1)) { runs.pop(); const n = l.n + r.n; let run = 0, want = 0; const long = l.long + r.long; for (let k = l.from; k < l.from + n; k++) { want += at[k] - (run + gap[k] / 2); run += gap[k]; } r = { from: l.from, n, mid: want / n + long / 2, long }; } runs.push(r); });
  return runs.flatMap((r) => { let x = r.mid - r.long / 2; return at.slice(r.from, r.from + r.n).map((_, k) => { const c = x + gap[r.from + k] / 2; x += gap[r.from + k]; return c; }); });
}
/** Puts the sizes and notes on the drawing. Returns what was added. */
export function lay(E: Engine, l: Load): Ent[] {
  const st = E.dimStyle, h = st.h * st.all, out: Ent[] = [], blocks = () => E.doc.blocks, at = (s: Spot) => outward(s.view.e, blocks(), s.at), style = E.doc.dim;
  for (const view of new Set([...l.rows, ...l.notes, ...l.rounds].map((r) => r.view))) {
    const m = G.placed(view.e, [0, 0]), b = view.v.box, box = G.boxOf([G.go(m, [b[0], b[1]]), G.go(m, [b[2], b[3]])]), far = Math.max(box[2] - box[0], box[3] - box[1]) + h * 60, sheet = new Paper(E, [box[0] - far, box[1] - far, box[2] + far, box[3] + far]), used: number[] = skirts(E, view), start = [...used], at2 = (p: P) => outward(view.e, blocks(), p);
    const add = (s: Dim, tie: Dim["tie"]) => {
      let e = E.dim({ ...s, tie, style }) as Extract<Ent, { t: "dim" }>; const words = (x: typeof e) => { const w = G.wordsOf(G.drawDim(x, st)).map((q) => G.boxOf(G.wordsBox(q))); return G.boxOf(w.flatMap((q): P[] => [[q[0], q[1]], [q[2], q[3]]])); };
      // Words too wide for their size, or over something else, step out to one side.
      if (e.kind === "linear") {
        const up = Math.abs(Math.sin(e.rot ?? 0)) > 0.5, i = up ? 1 : 0, lo = Math.min(e.a[i], e.b[i]), hi = Math.max(e.a[i], e.b[i]), w = richWidth(G.dimLabel(e, st), h), tight = hi - lo < w + h * 0.6 || hi - lo < st.arrow * st.all * 3, line = up ? e.at[0] - h * 0.45 : e.at[1] + h * 0.45, spot = (c: number): P => (up ? [line, c] : [c, line]), first = sheet.cost(words(e)) + (tight ? 6 : 0);
        if (first) { let best = first, to: P | undefined; const step = st.arrow * st.all * 2 + w / 2 + h * 0.3; for (const c of [lo - step, hi + step, lo + (hi - lo) * 0.3, lo + (hi - lo) * 0.7, lo - step - w, hi + step + w]) { if (c > lo && c < hi && (c - w / 2 < lo || c + w / 2 > hi)) continue; const n = sheet.cost(words({ ...e, txt: spot(c) })) + (c > lo && c < hi ? 0.5 : 1); if (n < best - 1e-9) { best = n; to = spot(c); } } if (to) { e = { ...e, txt: to }; E.put(e.id, e); } }
      }
      sheet.take(e); out.push(e);
    };
    for (const r of l.rows.filter((x) => x.view === view)) {
      const i = r.up ? 1 : 0, j = 1 - i, side = r.up ? (r.side < 0 ? 0 : 2) : r.side < 0 ? 1 : 3, edge = r.side < 0 ? box[j] : box[j + 2];
      /** Held as near to the sizes as can be, so its line crosses little of the part. */
      const pick = (p: Place) => { const s = p.spots.filter((q) => q.view === view && q.long >= 0).sort((a, c) => Number(a.hidden) - Number(c.hidden) || r.side * (at(c)[j] - at(a)[j]) || Number(c.long > 0) - Number(a.long > 0))[0]; return { p: at(s), tie: [view.e.id, s.tie] as G.Tie, value: p.at }; }, line = (n: number): P => (r.up ? [edge + r.side * n, 0] : [0, edge + r.side * n]), z = pick(r.zero), l0 = r.list.map(pick), rot = r.up ? Math.PI / 2 : 0;
      if (r.way === "ordinate") {
        const all = [z, ...l0].sort((a, c) => a.p[i] - c.p[i]), to = spread(all.map((q) => q.p[i]), all.map(() => h * 1.55)), off = used[side] + h * FIRST; let wide = 0;
        all.forEach((q, k) => { const a = line(off); a[i] = to[k]; const e = E.dim({ t: "dim", kind: "ordinate", a: q.p, b: q.p, c: z.p, at: a, rot: r.up ? 1 : 0, style, tie: { a: q.tie, b: q.tie, c: z.tie } }); wide = Math.max(wide, richWidth(G.dimLabel(e, st), h)); sheet.take(e); out.push(e); }); used[side] = off + wide + h; continue;
      }
      if (r.way === "chain") {
        const all = [z, ...l0].sort((a, c) => a.p[i] - c.p[i]), a0 = line(used[side] + h * FIRST); for (let k = 1; k < all.length; k++) add({ t: "dim", kind: "linear", a: all[k - 1].p, b: all[k].p, at: a0, rot }, { a: all[k - 1].tie, b: all[k].tie });
        // The size over all is only for reading: the links give it already.
        if (all.length > 2) add({ t: "dim", kind: "linear", a: all[0].p, b: all.at(-1)!.p, at: line(used[side] + h * (FIRST + STEP)), rot, tol: { k: "ref" } }, { a: all[0].tie, b: all.at(-1)!.tie }); used[side] += h * (FIRST + (all.length > 2 ? STEP : 0) + 1); continue;
      }
      let most = 0; for (const dir of [-1, 1]) { const run = l0.filter((q) => Math.sign(q.p[i] - z.p[i]) === dir).sort((a, c) => Math.abs(a.p[i] - z.p[i]) - Math.abs(c.p[i] - z.p[i])); run.forEach((q, k) => add({ t: "dim", kind: "linear", a: z.p, b: q.p, at: line(used[side] + h * (FIRST + k * STEP)), rot }, { a: z.tie, b: q.tie })); most = Math.max(most, run.length); }
      used[side] += h * (FIRST + (most - 1) * STEP + 1);
    }
    // Diameters across a turned part, the smaller ones nearer.
    for (const dir of [-1, 1] as const) {
      const list = l.rounds.filter((r) => r.view === view && r.side === dir).sort((a, c) => a.r - c.r); if (!list.length) continue; const flat = view.x === roundAxis(l, view), side = flat ? (dir < 0 ? 0 : 2) : dir < 0 ? 1 : 3, edge = flat ? (dir < 0 ? box[0] : box[2]) : dir < 0 ? box[1] : box[3];
      list.forEach((r, k) => { const [a, c] = r.pins.map((p) => held(view.e, `v|${p}`, blocks())!.p), n = edge + dir * (used[side] + h * (FIRST + k * STEP)); add({ t: "dim", kind: "linear", a, b: c, at: flat ? [n, 0] : [0, n], rot: flat ? Math.PI / 2 : 0, text: "⌀<>" }, { a: [view.e.id, `v|${r.pins[0]}`], b: [view.e.id, `v|${r.pins[1]}`] }); }); used[side] += h * (FIRST + (list.length - 1) * STEP + 1);
    }
    // The label stands under the sizes, not among them.
    if (used[1] > start[1] + 1e-9) { const k = E.doc.blocks[view.name]; E.doc = { ...E.doc, blocks: { ...E.doc.blocks, [view.name]: { ...k, view: { ...k.view!, drop: used[1] } } } }; }
    // Notes stand in a column on the right, in the order of what they point at, so their lines do not cross.
    const col = l.notes.filter((x) => x.view === view).map((x) => ({ x, text: sayNote(E, x), c: outward(view.e, blocks(), x.spot.at) })).filter((q) => q.text).sort((a, c) => a.c[1] - c.c[1]); if (!col.length) continue;
    const X = box[2] + used[2] + h * 4, y = spread(col.map((q) => q.c[1] + h), col.map((q) => q.text.split("\n").length * h * 1.5 + h * 0.8));
    col.forEach((q, i) => {
      const s = q.x.spot, n = q.x.note, knee: P = [X - h * 1.2, y[i]]; let tie: G.Tie, tip: P;
      if (s.tie) { tie = [view.e.id, s.tie]; tip = held(view.e, s.tie, blocks())!.p; 
        // At the rounded end nearest the words, where that can be held on to.
        if (n.kind === "slot") { const w = slotsOf(E.doc, view).find((q) => G.same(q.a, s.at, 0.02) || G.same(q.b, s.at, 0.02)), ends = w ? [[w.a, w.b], [w.b, w.a]].sort((a, c) => G.dist(at2(a[0]), knee) - G.dist(at2(c[0]), knee)) : []; for (const [c, o] of ends) { const own = ringAt(E.doc, view, c, s.r); if (!own) continue; const out2 = G.angle(o, c), off = ((G.angle(at2(c), knee) - out2 + 3 * Math.PI) % G.TAU) - Math.PI, t = `r|${own.pin}|${own.ring}|${G.norm(out2 + Math.max(-1.4, Math.min(1.4, off)))}`, on = held(view.e, t, blocks()); if (on) { tie = [view.e.id, t]; tip = on.p; break; } } }
      } else {
        let w = G.angle(q.c, knee); if (n.kind === "arc") { const t = bitsOf(E.doc, view).turns.filter((t) => !t.hidden && G.same(t.c, s.at, 0.02) && Math.abs(t.r - s.r) < 0.02).sort((a, c) => c.sweep - a.sweep)[0]; if (t?.ends.length) { const from = G.angle(t.c, t.ends[0]); if (G.norm(w - from) > t.sweep) w = from + t.sweep / 2; } }
        const own = n.kind === "hole" ? ringAt(E.doc, view, s.at, s.r) : null, ring = own?.ring ?? s.ring; tie = [view.e.id, `r|${own?.pin ?? s.pin}|${ring}|${G.norm(w)}`]; const on = held(view.e, tie[1], blocks()); if (!on) return; tip = on.p;
      }
      const e = E.add({ t: "leader", pts: [tip, knee, [X, y[i]]], text: q.text, style, tie: { a: tie }, hole: n.kind === "hole" ? true : n.kind }); sheet.take(e); out.push(e);
    });
  }
  return out;
}

/** Sizes everything these views lack. */
export function fill(E: Engine, steer: Steer, only?: Set<number>): { added: Ent[]; left: Place[]; needs: Needs } {
  const n = needs(E.doc, viewsOf(E.doc).filter((e) => !only || only.has(e.id))), lack = compare(n, given(E.doc, n.views), steer.zero), l = share(n, lack, steer, only); return { added: lay(E, l), left: l.left, needs: n };
}
