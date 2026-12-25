/** MAKEDRAWING, AUTODIM and DIMCHECK: a whole drawing from the model, sizes placed by themselves, and what is still missing. */
import { fill, lay, WAYS, type Load, type Steer, type Way } from "./auto.ts";
import { UNIT_MM, type Doc, type Engine, type Pick, type Run } from "./commands.ts";
import { readGeneral, sayGeneral } from "./fits.ts";
import * as G from "./geom.ts";
import type { Ent, P } from "./geom.ts";
import { AXES, compare, given, isDim, markOf, needs, viewsOf, type Axis, type Lack, type Needs, type Place } from "./needs.ts";
import { choose, fit, lettering, put, trial, usual, type Ask6, type Cell, type Fit } from "./plan.ts";
import { PAPERS, room, sayScale, today, toModel, type Sheet } from "./sheet.ts";
import { greet } from "./template.ts";
import { tapFor } from "./threads.ts";
import { partRows, sizeWords, stdOf } from "./tables.ts";
import { FACES, isView, local, outward, pinAt, plain, type Answer, type PartRow, type Spec } from "./views.ts";

type Insert = Extract<Ent, { t: "insert" }>;
type Go<T> = Generator<import("./commands.ts").Ask, T, unknown>;
const said = (n: number, w: string, many = `${w}s`) => `${n} ${n === 1 ? w : many}`;
export type Wish = { paper?: string; scale?: number; steer: Steer; part?: string };

// ---- What is missing or said twice ----

const where = (s: Place, d: Doc) => `${AXES[s.axis]} ${sizeWords(s.at, d)}`;
/** The drawing against the part, in words, with the objects each line is about. Nothing when no view faces the part squarely. */
export function review(d: Doc, only?: Set<number>): { lines: { text: string; ids: number[]; at?: P }[]; needs: Needs; lack: Lack } | null {
  const n = needs(d, viewsOf(d).filter((e) => !only || only.has(e.id))); if (!n.views.length) return null; const g = given(d, n.views), lack = compare(n, g), lines: { text: string; ids: number[]; at?: P }[] = [], at = (p: Place) => { const s = p.spots.find((q) => q.long > 0) ?? p.spots[0]; return outward(s.view.e, d.blocks, s.at); };
  for (const p of lack.places) lines.push({ text: `No size says where ${p.what} is (${where(p, d)}).`, ids: [], at: at(p) });
  for (const x of lack.notes) lines.push({ text: `No size for ${x.what}${x.many > 1 ? ` (${x.many} alike)` : ""}.`, ids: [], at: outward(x.spots[0].view.e, d.blocks, x.spots[0].at) });
  for (const t of lack.twice) lines.push({ text: `${label(d, t.e)} is given twice along ${AXES[t.axis]}: ${t.with.length === 1 ? `${label(d, t.with[0])} says it already` : `${t.with.slice(0, 5).map((e) => label(d, e)).join(", ")} add up to it`}. Take one away, or make one a reference size.`, ids: [t.e.id, ...t.with.map((e) => e.id)] });
  for (const f of lack.few) lines.push({ text: `R${sizeWords(f.r, d)} is on ${f.many} corners but the size speaks of one. Write ${f.many}× before it.`, ids: [f.e.id] });
  return { lines, needs: n, lack };
}
const label = (d: Doc, e: Ent) => (e.t === "dim" ? `Size ${G.dimLabel({ ...e, tol: undefined }, { ...(d.dims[e.style ?? "Standard"] ?? G.STANDARD), tol: "none" })}` : "The hole table");

/** What the sheets made here have no size for, now that the model is another. */
export function unsized(E: Engine): string {
  let n = 0; const names: string[] = [], where = new Set<string>(); for (const s of E.doc.sheets) { if (!s.made || s.part === undefined) continue; const r = review(E.doc, new Set(s.made)); if (!r) continue; const l = [...r.lack.places, ...r.lack.notes]; n += l.length; names.push(...l.map((x) => x.what)); if (l.length) where.add(s.name); }
  return n ? ` ${said(n, "feature")} on ${[...where].slice(0, 3).join(", ")}${where.size > 3 ? " and more" : ""} ${n === 1 ? "has" : "have"} no size now: ${[...new Set(names)].slice(0, 3).join(", ")}${new Set(names).size > 3 ? " and more" : ""}. AUTODIM gives what is missing.` : "";
}

// ---- Making one sheet ----

const styleFor = (E: Engine, paper: string) => {
  const u = E.doc.units.unit, inch = u === "in" || u === "ft", h = lettering(paper, inch), name = `Drawing ${inch ? "1/8" : h}`, mm = UNIT_MM[u], n = h / mm; if (!E.doc.dims[name]) E.doc = { ...E.doc, dims: { ...E.doc.dims, [name]: { ...G.STANDARD, h: n, arrow: n, gap: n * 0.4, past: n * 0.5, prec: inch ? 3 : u === "mm" ? 2 : u === "cm" ? 3 : 5, zeros: inch, bare: inch, kind: "decimal" } } }; E.doc = { ...E.doc, dim: name };
};
const views6 = (E: Engine): Ask6 => function* (specs) { const a = (yield { k: "wait", msg: "Drawing the views", job: { do: "views", views: specs.map((spec) => ({ spec, pins: [] })) } }) as Answer, bad = a.views.find((v) => v.error); if (bad) throw new Error(bad.error); void E; return a; };
/** The first free place to the right of everything drawn. */
const freeSpot = (E: Engine): P => { const b = E.span(E.doc.ents), u = UNIT_MM[E.doc.units.unit]; return b ? [b[2] + 60 / u, 0] : [0, 0]; };
/** A new sheet whose one window shows its own stretch of the drawing at full size. */
function open(E: Engine, f: Fit, name: string, part: PartRow | null, O: P): number {
  const u = UNIT_MM[E.doc.units.unit], like = E.doc.sheets.at(-1)?.title ?? E.doc.firm?.title ?? {}, s: Sheet = { name, paper: f.paper, portrait: false, block: true, title: { ...like, Title: name, Date: today() }, ports: [], ...(part ? { part: part.name } : {}), ...(E.doc.sheets.at(-1)?.own ?? E.doc.firm?.own ? { own: E.doc.sheets.at(-1)?.own ?? E.doc.firm?.own } : {}) }, R = room(s, E.doc); for (const k of ["Material", "Weight", "Finish", "Number", "Revision"]) delete s.title[k];
  let n = 2; while (E.doc.sheets.some((x) => x.name === s.name)) s.name = `${name} ${n++}`; s.ports = [{ x: R[0], y: R[1], w: R[2] - R[0], h: R[3] - R[1], at: G.add(O, [(R[0] + R[2]) / 2 / u, (R[1] + R[3]) / 2 / u]), k: u }]; E.doc = { ...E.doc, sheets: [...E.doc.sheets, s] }; return E.doc.sheets.length - 1;
}
/** Steps too small to tell apart at this scale, gathered into places to enlarge. */
function tiny(n: Needs, cells: Cell[], views: Insert[], scale: number, inch: boolean): { cell: number; c: P; r: number; scale: number; pairs: [Place, Place][] }[] {
  const out: { cell: number; pts: P[]; gap: number; pairs: [Place, Place][] }[] = [], done = new Set<string>();
  for (const s of n.views) for (const axis of [s.x, s.y]) {
    const l = n.places[axis].filter((p) => p.kind === "face" && !p.hidden); for (let i = 1; i < l.length; i++) {
      const [p, q] = [l[i - 1], l[i]], gap = q.at - p.at; if (gap * scale >= 1.2 || gap < 0.05 || done.has(`${axis}|${i}`)) continue; let best: [P, P] | null = null, far = 9 / scale;
      for (const a of p.spots) if (a.view === s && a.long > 0) for (const b of q.spots) if (b.view === s && b.long > 0) { const x = G.dist(a.at, b.at); if (x < far) { far = x; best = [a.at, b.at]; } }
      if (!best) continue; done.add(`${axis}|${i}`); const cell = views.findIndex((e) => e.id === s.e.id), old = out.find((o) => o.cell === cell && o.pts.some((x) => G.dist(x, best![0]) * scale < 8)); if (old) { old.pts.push(...best); old.pairs.push([p, q]); old.gap = Math.min(old.gap, gap); } else out.push({ cell, pts: [...best], gap, pairs: [[p, q]] });
    }
  }
  return out.filter((o) => cells[o.cell] && cells[o.cell].kind !== "iso").sort((a, b) => b.pairs.length - a.pairs.length).slice(0, 2).flatMap((o) => { const b = G.boxOf(o.pts), c: P = [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2], r = Math.hypot(b[2] - b[0], b[3] - b[1]) / 2 + 3 / scale, k = [...usual(inch)].reverse().find((x) => x > scale && x * o.gap >= 4) ?? 0, most = [...usual(inch)].find((x) => x * 2 * r <= 60) ?? 0, use = Math.min(k || most, most); return use > scale * 1.5 ? [{ cell: o.cell, c, r: +r.toFixed(3), scale: use, pairs: o.pairs }] : []; });
}
/** A sheet with every view and size of one part. */
function* partSheet(E: Engine, row: PartRow, without: string[], w: Wish): Go<{ sheet: number; lines: string[] }> {
  const ask = views6(E), ch = yield* choose(E.doc, ask, without), inch = ["in", "ft"].includes(E.doc.units.unit); styleFor(E, "A3"); let cells = ch.cells, f = fit(E.doc, ch.got, cells, w); const look = trial(E.doc, ch.got, f.cells, f.scale), small = tiny(look.needs, f.cells, look.views, f.scale, inch);
  if (small.length) {
    const specs = small.map((t): Spec => ({ ...f.cells[t.cell].spec, circle: [t.c[0], t.c[1], t.r] })), g = yield* ask(specs), iso = cells.at(-1)!, more = small.map((t, i): Cell => ({ spec: specs[i], title: "Detail", kind: "detail", raw: g.views[i], parent: t.cell, scale: t.scale }));
    try { const next = [...cells.slice(0, -1), ...more, iso], f2 = fit(E.doc, ch.got, next, w); if (f2.scale >= f.scale || !w.paper) { f = f2; cells = next; } } catch { E.print("There was no room on the paper for an enlarged detail."); }
  }
  styleFor(E, f.paper); const O = freeSpot(E), u = UNIT_MM[E.doc.units.unit], before = new Set(E.doc.ents.map((e) => e.id)), sheet = open(E, f, row.name, row, O); f.cells.forEach((c) => { if (c.kind === "detail" && c.scale && c.scale <= f.scale) c.scale = undefined; });
  const ins = put(E, ch.got, f.cells, f.scale, (i) => G.add(O, G.mul(f.at[i], 1 / u))), mine = new Set(ins.map((e) => e.id)), details = needs(E.doc, ins);
  // What was too small to tell apart gets its size in the detail.
  const load: Load = { rows: [], notes: [], rounds: [], left: [] }; for (const s of details.views.filter((v) => v.v.kind === "detail")) for (const axis of [s.x, s.y]) { const l = details.places[axis].filter((p) => p.spots.some((q) => q.view === s && q.long > 0)); for (let i = 1; i < l.length; i++) if ((l[i].at - l[i - 1].at) * f.scale < 1.2) load.rows.push({ view: s, up: s.y === axis, side: s.y === axis ? 1 : -1, way: "baseline", zero: l[i - 1], list: [l[i]] }); } if (load.rows.length) lay(E, load);
  const r = fill(E, w.steer, mine), rev = review(E.doc, mine), kinds = f.cells.map((c) => (c.kind === "iso" ? "isometric" : c.kind === "section" ? "section" : c.kind === "detail" ? "detail" : c.title.toLowerCase())), lines = [`${row.name}: ${f.paper} at ${sayScale(f.scale)}, ${kinds.join(", ")}.`];
  const lacks = rev ? rev.lack.places.length + rev.lack.notes.length : 0; lines.push(lacks ? `${said(lacks, "size")} could not be placed. DIMCHECK lists ${lacks === 1 ? "it" : "them"}.` : r.needs.free ? "Every flat face, hole and radius seen has its size. Sloping and freeform faces were not checked." : "Every face, hole and radius seen has its size."); if (r.needs.free) lines.push("Part of the shape is freeform. Sizes do not describe that: send the 3D file with the drawing."); if (!row.material) lines.push("No material is set, so the weight is not known.");
  const taps = [...new Set(r.added.flatMap((e) => (e.t === "leader" && e.hole === true ? [E.doc.blocks[ins.find((x) => x.id === e.tie!.a![0])!.name].view!.holes.find((h) => h.pin === e.tie!.a![1].split("|")[1])?.d ?? 0] : [])).filter((x) => tapFor(x)))]; if (taps.length) lines.push(`${taps.map((x) => `⌀${sizeWords(x, E.doc)} is the size drilled for ${tapFor(x)}`).join(", ")}. If ${taps.length > 1 ? "those are" : "it is"} tapped, THREAD puts that in the note.`);
  E.doc = { ...E.doc, sheets: E.doc.sheets.map((s, i) => (i === sheet ? { ...s, made: E.doc.ents.filter((e) => !before.has(e.id)).map((e) => e.id) } : s)) }; return { sheet, lines };
}

// ---- Several parts together ----

/** Item numbers in two columns beside a view, each pointing at a line of its part. */
function balloons(E: Engine, ins: Insert[], rows: PartRow[]): string[] {
  const h = E.dimStyle.h * E.dimStyle.all, B = E.doc.blocks, left = new Map(rows.map((r, i) => [i, r]));
  for (const e of ins) {
    const v = B[e.name].view!, m = G.placed(e, [0, 0]), b = v.box, mid = (b[0] + b[2]) / 2, seen = new Map<number, { p: P; pin: string }>(), tips = new Map<string, number>(); B[e.name].ents.slice(0, v.n).forEach((x, i) => { if (x.layer !== "Visible") return; const l = x.t === "line" ? [x.a, x.b] : x.t === "arc" || x.t === "circle" ? [x.c] : []; if (l.length) for (const p of l) tips.set(`${p[0].toFixed(2)},${p[1].toFixed(2)}`, v.parts[i]); });
    for (const [pin, p] of v.pins) { if (pin[0] === "m" && pin.endsWith(";")) continue; const who = tips.get(`${p[0].toFixed(2)},${p[1].toFixed(2)}`); if (who === undefined) continue; const name = v.names[who], i = rows.findIndex((r) => r.name === name || r.names.includes(name)); if (!left.has(i)) continue; const old = seen.get(i); if (!old || Math.abs(p[0] - mid) > Math.abs(old.p[0] - mid)) seen.set(i, { p, pin }); }
    for (const side of [-1, 1]) {
      const l = [...seen].filter(([, s]) => (s.p[0] < mid ? -1 : 1) === side).sort((a, c) => a[1].p[1] - c[1].p[1]); if (!l.length) continue; let y = -Infinity; const lay2 = l.map(([, s]) => (y = Math.max(y + h * 3.4, s.p[1] + h))), over = Math.max(0, lay2.at(-1)! - b[3] - h * 2);
      l.forEach(([i, s], k) => { const tip = G.go(m, s.p); E.add({ t: "sym", kind: "balloon", at: G.go(m, [side < 0 ? b[0] - h * 4 : b[2] + h * 4, lay2[k] - over]), pts: [tip], text: `${i + 1}`, of: rows[i].name, style: E.doc.dim, tie: { a: [e.id, `v|${s.pin}`] } }); left.delete(i); });
    }
    if (!left.size) break;
  }
  return [...left.values()].map((r) => r.name);
}
function* wholeSheet(E: Engine, parts: PartRow[], w: Wish): Go<{ sheet: number; lines: string[] }> {
  const third = stdOf(E.doc).angle === 3, side = third ? "Right" : "Left", spec = (n: string): Spec => ({ ...plain(...FACES[n], false), centre: n !== "Isometric" }), names = ["Front", "Top", side, "Isometric"], got = yield* views6(E)(names.map(spec)), spots: ([number, number] | undefined)[] = [[0, 0], [0, third ? 1 : -1], [1, 0], undefined], cells = names.map((n, i): Cell => ({ spec: spec(n), title: n, kind: n === "Isometric" ? "iso" : "plain", raw: got.views[i], ...(spots[i] ? { col: spots[i]![0], row: spots[i]![1] } : {}) }));
  styleFor(E, "A3"); const rows = partRows(parts), u = UNIT_MM[E.doc.units.unit], tableOf = () => ({ t: "table" as const, at: [0, 0] as P, rows, title: "Parts", style: E.doc.dim, of: { k: "parts" as const } }), size = (): P => { const b = G.bounds(tableOf() as unknown as Ent, {}, E.doc); return [(b[2] - b[0]) * u, (b[3] - b[1]) * u]; };
  const f = fit(E.doc, got, cells, { ...w, also: [size()], round: 3 }); styleFor(E, f.paper); const O = freeSpot(E), before = new Set(E.doc.ents.map((e) => e.id)), sheet = open(E, f, "Assembly", null, O), ins = put(E, got, f.cells, f.scale, (i) => G.add(O, G.mul(f.at[i], 1 / u))); E.doc = { ...E.doc, parts };
  const n = needs(E.doc, ins), load: Load = { rows: [], notes: [], rounds: [], left: [] }, used = new Set<Axis>(); for (const s of n.views) for (const axis of [s.x, s.y]) { const l = n.places[axis].filter((p) => p.spots.some((q) => q.view === s && q.long >= 0) && p.kind === "face"); if (used.has(axis) || l.length < 2) continue; used.add(axis); load.rows.push({ view: s, up: s.y === axis, side: -1, way: "baseline", zero: l[0], list: [l.at(-1)!] }); }
  lay(E, load); const missed = balloons(E, [ins[3], ins[0], ins[1], ins[2]], parts), t = E.add(tableOf()), b = E.box(t), to = G.add(O, G.mul(f.at[4], 1 / u)); E.put(t.id, { ...(t as Extract<Ent, { t: "table" }>), at: [to[0] - b[0], to[1] - b[1]] });
  E.doc = { ...E.doc, sheets: E.doc.sheets.map((s, i) => (i === sheet ? { ...s, made: E.doc.ents.filter((e) => !before.has(e.id)).map((e) => e.id) } : s)) };
  return { sheet, lines: [`Assembly: ${f.paper} at ${sayScale(f.scale)}, with a parts list and sizes over all.${missed.length ? ` No item number for ${missed.slice(0, 6).join(", ")}: no view shows ${missed.length === 1 ? "it" : "them"}.` : ""}`] };
}

// ---- Making it again ----

/** Whether somebody has worked on a sheet that was made: then it is left alone. */
const worked = (E: Engine, s: Sheet) => { const own = new Set(s.made), p = s.ports[0], b = p && G.boxOf([toModel(p, [p.x, p.y]), toModel(p, [p.x + p.w, p.y + p.h])]); return E.doc.ents.some((e) => (own.has(e.id) ? (e.t === "dim" && ((e.tol && e.tol.k !== "ref") || (e.text !== undefined && e.text !== "⌀<>"))) || (e.t === "leader" && (e.tol || e.thread)) : b && e.t !== "xline" && G.boxHit(E.box(e), b))); };
function clear(E: Engine, parts: Set<string | undefined>): { gone: number; kept: number } {
  let gone = 0, kept = 0; const sheets = E.doc.sheets.filter((s) => { if (!s.made || !parts.has(s.part)) return true; if (worked(E, s)) { kept++; return true; } gone++; E.drop(s.made); return false; }); if (gone) { const used = new Set(E.doc.ents.flatMap((e) => (e.t === "insert" ? [e.name] : []))); E.doc = { ...E.doc, sheets, blocks: Object.fromEntries(Object.entries(E.doc.blocks).filter(([n, b]) => !b.view || used.has(n))) }; } return { gone, kept };
}

const MOST_SHEETS = 40;
export function* makeDrawing(E: Engine, w: Wish): Go<void> {
  if (E.doc.edit) throw new Error("Finish editing the symbol first: BCLOSE."); greet(E); const got = (yield { k: "wait", msg: "Looking at the parts", job: { do: "parts" } }) as Answer, all = got.parts, real = all.filter((p) => !p.aid), names = all.flatMap((p) => p.names); if (!real.length) throw new Error("There is no 3D model yet. Build a part first, then make its drawing.");
  const one = w.part ? real.find((p) => p.name.toLowerCase() === w.part!.toLowerCase() || p.names.some((n) => n.toLowerCase() === w.part!.toLowerCase())) : undefined; if (w.part && !one) throw new Error(`There is no part "${w.part}". There is ${real.slice(0, 12).map((p) => p.name).join(", ")}.`);
  const inch = ["in", "ft"].includes(E.doc.units.unit), std = stdOf(E.doc), fresh = !std.general; if (fresh) { const t = inch ? ".XX 0.01, .XXX 0.005, angles 1" : "ISO 2768-m", g = readGeneral(t); E.doc = { ...E.doc, std: { ...std, general: "iso" in g ? sayGeneral(g) : t } }; } E.doc = { ...E.doc, std: { ...stdOf(E.doc) }, parts: all };
  const list = one ? [one] : real, whole = !one && real.reduce((n, p) => n + p.quantity, 0) > 1, was = clear(E, new Set([...list.map((p) => p.name), ...(whole ? [undefined] : [])])), first: number[] = [], alone = (p: PartRow) => { const keep = p.names[0]; return names.filter((n) => n !== keep); };
  if (whole) { const r = yield* wholeSheet(E, all, w); first.push(r.sheet); r.lines.forEach((l) => E.print(l)); }
  for (const p of list.slice(0, MOST_SHEETS)) { try { const r = yield* partSheet(E, p, alone(p), w); first.push(r.sheet); r.lines.forEach((l) => E.print(l)); } catch (x) { if (list.length === 1) throw x; E.print(`${p.name}: no sheet. ${x instanceof Error ? x.message : String(x)}`, "bad"); } } if (list.length > MOST_SHEETS) E.print(`Only the first ${MOST_SHEETS} parts have a sheet. MAKEDRAWING with Part makes one for another.`);
  if (was.gone) E.print(`${said(was.gone, "sheet")} made before replaced. Undo brings ${was.gone === 1 ? "it" : "them"} back.`); if (was.kept) E.print(`${said(was.kept, "sheet")} made before ${was.kept === 1 ? "has" : "have"} your own work on ${was.kept === 1 ? "it" : "them"}, so ${was.kept === 1 ? "it was" : "they were"} left alone.`);
  if (fresh) E.print(`Sizes without a tolerance follow ${sayGeneral(readGeneral(stdOf(E.doc).general!))}, which is a guess at what you want. GENTOL changes it.`); // Both the drawing and the sheet are framed, whichever is looked at next.
  E.tab = -1; E.shell.zoom?.("extents"); E.tab = first[0] ?? -1; E.port = -1; E.shell.zoom?.("extents");
}

const wayOf = (s: string): Way => WAYS.find((w) => w[0] === s[0].toLowerCase()) ?? "auto";
export const MAKE: Record<string, (E: Engine) => Run> = {
  *MAKEDRAWING(E) {
    const w: Wish = { steer: { way: "auto" } }; for (;;) {
      const k = yield* E.key1("Make the drawing (Enter), or choose first", ["Make", "PAper", "Scale", "SIzes", "ONe part"], "Make"); if (k === "Make") break;
      if (k === "PAper") { const t = yield* E.key1("Paper", ["AUTO", ...Object.keys(PAPERS)], "AUTO"); w.paper = t === "AUTO" ? undefined : t; } if (k === "Scale") { const n = yield* E.num("Scale (as 2:1 or 1:5, 0 for automatic)", 0); if (n < 0) throw new Error("The scale must be above zero."); w.scale = n || undefined; }
      if (k === "SIzes") w.steer.way = wayOf(yield* E.key1("Sizes laid out as", ["Auto", "Baseline", "Chain", "Ordinate"], "Auto")); if (k === "ONe part") w.part = (yield* E.text("Name of the part (Enter for all)", "")).trim() || undefined;
    }
    yield* makeDrawing(E, w);
  },
  *AUTODIM(E) {
    const all = E.shown.filter((e): e is Insert => isView(e, E.doc.blocks)); if (!all.length) throw new Error("There is no view of the model to size. MAKEDRAWING or VIEWBASE brings them in."); const steer: Steer = { way: "auto" }; let only = E.chosen.filter((e): e is Insert => isView(e, E.doc.blocks)), again = false; if (!only.length && all.length > 1) { const s = E.doc.sheets[E.tab]; if (s?.made) only = all.filter((e) => s.made!.includes(e.id)); }
    for (;;) {
      const k = yield* E.key1("Place the missing sizes (Enter), or choose first", ["Place", "Way", "Datum", "Views"], "Place"); if (k === "Place") break;
      if (k === "Way") { steer.way = wayOf(yield* E.key1("Sizes laid out as", ["Auto", "Baseline", "Chain", "Ordinate"], "Auto")); again = true; }
      if (k === "Views") { const x = (yield { k: "pick", msg: "Which view", opts: all.map((e) => e.name.slice(1)), want: (e: Ent) => all.some((q) => q.id === e.id) }) as Pick | string | undefined, e = typeof x === "string" ? all.find((q) => q.name === `*${x}`) : (x?.e as Insert | undefined); if (e) only = only.length === all.length ? [e] : [...only.filter((q) => q.id !== e.id), e]; }
      if (k === "Datum") {
        const p = yield* E.must("Corner, edge or centre the sizes start from"), n = needs(E.doc, viewsOf(E.doc)), s = n.views.find((v) => { const q = local(v.e, E.doc.blocks, p), b = v.v.box.map((x) => x / v.v.k); return q[0] >= b[0] - 0.05 && q[0] <= b[2] + 0.05 && q[1] >= b[1] - 0.05 && q[1] <= b[3] + 0.05; }); if (!s) throw new Error("Pick a point on a view that faces the part squarely."); const pin = pinAt(s.e, E.doc.blocks, p), m = pin && markOf(pin.name), q = local(s.e, E.doc.blocks, pin?.at ?? p), zero = steer.zero ?? [undefined, undefined, undefined], near = (axis: Axis, v: number) => n.places[axis].reduce<Place | null>((a, b) => (Math.abs(b.at - v) < Math.abs((a?.at ?? Infinity) - v) ? b : a), null);
        const told: string[] = []; for (const [axis, v] of [[s.x, m ? m.at[s.x] : q[0] * s.xs], [s.y, m ? m.at[s.y] : q[1] * s.ys]] as [Axis, number][]) { const f = near(axis, v); if (f && Math.abs(f.at - v) < 0.05) { zero[axis] = f.at; told.push(`${f.what} (${where(f, E.doc)})`); } } if (!told.length) throw new Error("No face or centre passes through that point. Pick a corner, an edge or the middle of a hole."); steer.zero = zero; again = true; E.print(`Sizes start from ${told.join(" and ")}.`);
      }
    }
    const use = new Set((only.length ? only : all).map((e) => e.id));
    // Asking for another way or start lays the plain sizes out anew. Those somebody has worked on stay.
    if (again) { const g = given(E.doc, needs(E.doc, viewsOf(E.doc).filter((e) => use.has(e.id))).views), old = [...new Set(g.joins.filter((j) => j.e.t === "dim" && (!j.e.tol || j.e.tol.k === "ref") && j.e.text === undefined).map((j) => j.e.id))]; E.drop(old); if (old.length) E.print(`${said(old.length, "size")} laid out again. Those with a tolerance or words of their own stay.`); }
    const r = fill(E, steer, use), dims = r.added.filter(isDim).length, notes = r.added.length - dims; E.sel.clear(); if (!r.needs.views.length) throw new Error("None of these views faces the part squarely, so nothing can be sized on them."); E.print(r.added.length ? `${said(dims, "size")} and ${said(notes, "note")} placed.` : "Nothing was missing."); const rev = review(E.doc, use), n = rev ? rev.lack.places.length + rev.lack.notes.length : 0; if (n) E.print(`${said(n, "thing")} still without a size. DIMCHECK lists ${n === 1 ? "it" : "them"}.`); if (r.needs.free) E.print("Part of the shape is freeform. Sizes do not describe that: send the 3D file with the drawing.");
  },
  *DIMCHECK(E) {
    const groups = E.doc.sheets.filter((s) => s.made).map((s) => ({ name: s.name, ids: new Set(s.made) })), loose = viewsOf(E.doc).filter((e) => !groups.some((g) => g.ids.has(e.id))); if (loose.length) groups.push({ name: "", ids: new Set(loose.map((e) => e.id)) }); if (!groups.length) throw new Error("There is no view of the model to check. MAKEDRAWING or VIEWBASE brings them in."); const now = E.doc.sheets[E.tab], one = now?.made ? groups.filter((g) => g.name === now.name) : groups; let total = 0, free = false; E.sel.clear();
    for (const g of one.length ? one : groups) { const sheet = E.doc.sheets.find((s) => s.name === g.name && s.made); if (sheet && sheet.part === undefined) continue; const r = review(E.doc, g.ids); if (!r) { E.print(`${g.name ? `${g.name}: n` : "N"}o view faces the part squarely, so the sizes cannot be checked.`); continue; } r.lines.slice(0, 40).forEach((l) => { E.print(`${g.name && groups.length > 1 ? `${g.name}: ` : ""}${l.text}`); l.ids.forEach((i) => E.sel.add(i)); }); if (r.lines.length > 40) E.print(`And ${r.lines.length - 40} more.`); total += r.lines.length; if (r.needs.free) free = true, E.print("Part of the shape is freeform. Sizes do not describe that: send the 3D file with the drawing."); }
    const lost = E.doc.ents.filter((e) => e.t === "dim" && e.lost); if (lost.length) { E.print(`${said(lost.length, "size")} lost the edge it was on when the model changed.`); lost.forEach((e) => E.sel.add(e.id)); } E.print(total + lost.length ? `${said(total, "thing")} to look at.` : free ? "Every flat face, hole and radius seen has one size, and none has two. Sloping and freeform faces were not checked." : "Every face, hole and radius seen has one size, and none has two."); yield* [];
  },
};
