/** The everyday commands somebody coming from AutoCAD reaches for next: double lines, blends, tables, tidying words and sizes, layer states. */
import { type Doc, type Engine, type Layer, type Run } from "./commands.ts";
import * as G from "./geom.ts";
import type { Ent, P, Shape } from "./geom.ts";

type Of<T extends Shape["t"]> = Extract<Ent, { t: T }>;
type Dim = Of<"dim">;
const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const isText = (e: Ent): e is Of<"text"> => e.t === "text";
const isRow = (e: Ent): e is Dim => e.t === "dim" && !e.lost && (e.kind === "linear" || e.kind === "aligned");
/** Which way a straight size runs. */
const run = (e: Dim): P => (e.kind === "aligned" ? G.unit(G.sub(e.b, e.a)) : G.polar([0, 0], e.rot ?? (G.upright(e) ? Math.PI / 2 : 0), 1));

/** Two arcs that leave `a` along `u` and arrive at `b` along `v`, meeting without a corner. The two are as alike as they can be. */
export function biarc(a: P, u: P, b: P, v: P): Extract<Shape, { t: "pline" }> {
  const w = G.sub(b, a), s = G.add(u, v), A = 2 * (1 - G.dot(u, v)), B = 2 * G.dot(w, s), C = -G.dot(w, w);
  // The length of the handles d with |b - d v - a - d u| = 2 d.
  const d = Math.abs(A) < 1e-9 ? (Math.abs(B) < 1e-9 ? NaN : -C / B) : (-B + Math.sqrt(B * B - 4 * A * C)) / (2 * A), bend = (p: P, t: P, q: P) => { const c = G.sub(q, p); return Math.tan(Math.atan2(G.cross(t, c), G.dot(t, c)) / 2); };
  // Straight across, both the same way: two half turns.
  const m = Number.isFinite(d) && d > 0 ? G.mid(G.add(a, G.mul(u, d)), G.sub(b, G.mul(v, d))) : G.mid(a, b); return { t: "pline", pts: [a, m, b], bulge: [bend(a, u, m), -bend(b, G.mul(v, -1), m), 0], closed: false };
}
/** The end of an open curve nearest a click, and the way on from there. */
function endOf(e: Ent, p: P): { p: P; out: P } { const l = G.length(e), a = G.along(e, 0), b = G.along(e, l), first = G.dist(a.p, p) < G.dist(b.p, p); return first ? { p: a.p, out: G.unit(G.mul(a.dir, -1)) } : { p: b.p, out: G.unit(b.dir) }; }
/** Two lines beside a path, `w` apart. */
export function double(pts: P[], closed: boolean, w: number, just: string): Shape[] {
  const e: Shape = { t: "pline", pts, bulge: pts.map(() => 0), closed }, u = G.unit(G.sub(pts[1], pts[0])), n = G.left(u), m = G.mid(pts[0], pts[1]), side = (d: number): Shape | null => { if (!d) return e; const s: P = G.add(m, G.mul(n, Math.sign(d) * Math.min(1e-3, Math.abs(d) / 10))); return G.offset(e, Math.abs(d), s); };
  // Top: the upper line of a wall drawn from left to right runs through the points.
  const l = (just === "Top" ? [0, -w] : just === "Bottom" ? [0, w] : [w / 2, -w / 2]).map(side); if (l.some((x) => !x)) throw new Error("The lines are too far apart for those corners."); return l as Shape[];
}
const cellOf = (s: string): [number, number] | null => { const m = s.trim().match(/^([A-Za-z])(\d{1,3})$/); return m ? [+m[2] - 1, m[1].toUpperCase().charCodeAt(0) - 65] : null; };
const cells = (s: string, n: number) => { const l = s.split("|").map((x) => x.trim()); return Array.from({ length: n }, (_, i) => l[i] ?? ""); };
function* textsIn(E: Engine, msg = "Select text"): Generator<import("./commands.ts").Ask, Of<"text">[], unknown> { const l = (yield* E.some(msg, isText)).filter(isText); if (!l.length) throw new Error("There is no text in that."); return l; }
const layersOf = (E: Engine, n: string) => { if (!E.doc.layers.some((l) => l.name === n)) throw new Error(`There is no layer "${n}".`); return n; };

export const EVERYDAY: Record<string, (E: Engine) => Run> = {
  // ---- Draw ----
  *MLINE(E) {
    let w = 20 / ({ mm: 1, cm: 10, m: 1000, in: 25.4, ft: 304.8 }[E.doc.units.unit]), just = "Top"; const pts: P[] = [];
    for (;;) {
      const show = (q: P) => (pts.length && !G.same(q, pts.at(-1)!) ? (() => { try { return double([...pts, q], false, w, just); } catch { return []; } })() : []), p = yield* E.point(pts.length ? "Next point" : `Start point (${E.len(w)} apart)`, { ...(pts.length ? { base: pts.at(-1) } : {}), opts: pts.length ? [...(pts.length > 2 ? ["Close"] : []), "Undo"] : ["Justification", "Scale"], show });
      if (p === "Justification") { just = yield* E.key1("The points lie on which line", ["Top", "Zero", "Bottom"], just); continue; } if (p === "Scale") { const n = yield* E.num("How far apart the lines are", w); if (!(n > 0)) throw new Error("The distance must be above zero."); w = n; continue; }
      if (p === "Undo") { pts.pop(); continue; } if (p === "Close") { const g = E.newGroup(); for (const s of double(pts, true, w, just)) E.add(s, { grp: g }); return; }
      if (Array.isArray(p)) { if (!pts.length || !G.same(p, pts.at(-1)!)) pts.push(p); continue; } if (pts.length < 2) return; const g = E.newGroup(); for (const s of double(pts, false, w, just)) E.add(s, { grp: g }); return;
    }
  },
  *BLEND(E) {
    const open = (e: Ent) => G.isCurve(e) && e.t !== "xline" && !G.isClosed(e), x = yield* E.one("Select the first line or curve, near the end to go on from", open), y = yield* E.one("Select the second, near its end", open), a = endOf(x.e, x.p), b = endOf(y.e, y.p); if (G.dist(a.p, b.p) < 1e-9) throw new Error("Those ends meet already.");
    E.add(biarc(a.p, a.out, b.p, G.mul(b.out, -1)));
  },
  *SOLID(E) {
    const a = yield* E.must("First corner"), b = yield* E.must("Second corner", { base: a }), c = yield* E.must("Corner across from the first", { base: b, show: (q) => [{ t: "pline", pts: [a, b, q], bulge: [0, 0, 0], closed: true }] }), d = yield* E.point("Last corner (Enter for a triangle)", { base: c, show: (q) => [{ t: "pline", pts: [a, b, q, c], bulge: [0, 0, 0, 0], closed: true }] });
    // The third corner lies over the first, as it always has in SOLID: 1 2 / 3 4.
    const l = Array.isArray(d) ? [a, b, d, c] : [a, b, c]; if (Math.abs(G.ringArea(l)) < 1e-9) throw new Error("Those corners enclose nothing. The third lies over the first, the fourth over the second."); E.add({ t: "hatch", loops: [l], pattern: "SOLID", scale: 1, angle: 0 });
  },
  *TABLE(E) {
    const k = yield { k: "num", msg: "Columns", def: 4, opts: ["Edit"] }; if (k === "Edit") { yield* EVERYDAY.TABLEDIT(E); return; } const nx = Math.round(Number(k)), ny = Math.round(yield* E.num("Rows", 4)); if (!(nx >= 1 && nx <= 26 && ny >= 1 && ny <= 500)) throw new Error("A table has 1 to 26 columns and 1 to 500 rows.");
    const rows = Array.from({ length: ny }, () => Array.from({ length: nx }, () => "")), title = (yield* E.text("Title (Enter for none)")).trim(), at = yield* E.must("Top left corner goes here", { show: (q) => [{ t: "table", at: q, rows, ...(title ? { title } : {}), style: E.doc.dim }] });
    for (let i = 0; i < ny; i++) { const s = yield* E.text(`Row ${i + 1}, with | between the cells (Enter leaves the rest empty)`); if (!s) break; rows[i] = cells(s, nx); } E.add({ t: "table", at, rows, ...(title ? { title } : {}), style: E.doc.dim }); E.print("TABLEDIT changes a cell.");
  },
  *TABLEDIT(E) {
    const x = yield* E.one("Select a table", (e) => e.t === "table"), id = x.e.id, first = x.e as Of<"table">; if (first.of) throw new Error("That table fills itself from the drawing, so it cannot be typed in. EXPLODE makes it plain lines and words.");
    for (;;) {
      const e = E.get(id) as Of<"table">, k = yield { k: "text", msg: `Cell to change (A1 to ${String.fromCharCode(64 + e.rows[0].length)}${e.rows.length}), +ROW, +COLUMN, -ROW, -COLUMN or TITLE` }; const s = String(k ?? "").trim(); if (!s) return; const m = s.match(/^([+-])\s*(R|ROW|C|COL|COLUMN)$/i);
      if (/^title$/i.test(s)) { const t = (yield* E.text("Title (a dot for none)", e.title)).trim(), { title: _, ...rest } = e; E.put(id, { ...rest, ...(t && t !== "." ? { title: t } : {}) }); continue; }
      if (m) { const row = /^r/i.test(m[2]), n = row ? e.rows.length : e.rows[0].length; if (m[1] === "-" && n < 2) { E.print("One has to stay.", "bad"); continue; } if (m[1] === "+" && !row && n >= 26) { E.print("A table has at most 26 columns.", "bad"); continue; } E.put(id, { ...e, rows: row ? (m[1] === "+" ? [...e.rows, e.rows[0].map(() => "")] : e.rows.slice(0, -1)) : e.rows.map((r) => (m[1] === "+" ? [...r, ""] : r.slice(0, -1))) }); continue; }
      const c = cellOf(s); if (!c || !e.rows[c[0]] || c[1] >= e.rows[0].length || c[0] < 0) { E.print(`There is no cell "${s}".`, "bad"); continue; } const t = yield* E.text(s.toUpperCase(), e.rows[c[0]][c[1]] || undefined); E.put(id, { ...e, rows: e.rows.map((r, i) => (i === c[0] ? r.map((q, j) => (j === c[1] ? (t === "." ? "" : t) : q)) : r)) });
    }
  },

  // ---- Modify ----
  *NCOPY(E) {
    const x = yield* E.one("Select a line inside a symbol or a view", (e) => e.t === "insert"); const deep = (e: Ent): Ent[] => (e.t === "insert" ? G.unpack(e, E.doc.blocks).flatMap(deep) : [e]), l = deep(x.e).filter((e) => G.isCurve(e)).map((e) => ({ e, d: G.nearest(e, x.p).d })).sort((a, b) => a.d - b.d); if (!l.length) throw new Error("There is no line in that symbol.");
    const e = l[0].e, base = yield* E.point("Base point, or", { opts: ["In place"], def: "In place" }), go = Array.isArray(base) ? G.shift(G.sub(yield* E.must("Copy goes to", { base, show: (q) => [G.move(e as Shape, G.shift(G.sub(q, base)))] }), base)) : G.shift([0, 0]); const { id: _, grp: __, ...rest } = e; E.add(G.move(rest as Shape, go), e); E.print(`Copied a ${e.t === "pline" ? "polyline" : e.t} out of the symbol.`);
  },
  *SETBYLAYER(E) { const s = yield* E.some(), i = new Set(s.map((e) => e.id)); E.revise((e) => (i.has(e.id) ? { ...e, color: null, ltype: null, lw: null } : e)); E.print(`${count(s.length, "object")} now ${s.length === 1 ? "follows its" : "follow their"} layer.`); },

  // ---- Words ----
  *SCALETEXT(E) {
    const l = yield* textsIn(E), k = yield { k: "key", msg: "New height, or", opts: ["Match text", "Scale factor"], num: true, def: undefined }; let h = 0, f = 0; if (typeof k === "number") h = k; else if (k === "Match text") h = ((yield* E.one("Select text of the right height", isText)).e as Of<"text">).h; else if (k === "Scale factor") f = yield* E.num("Scale factor", 2); else return;
    if (!(h > 0) && !(f > 0)) throw new Error("The height must be above zero."); for (const e of l) { const n = f ? e.h * f : h; E.put(e.id, { ...e, h: n, ...(e.w ? { w: (e.w * n) / e.h } : {}) }); } E.print(`${count(l.length, "text")} changed.`);
  },
  *JUSTIFYTEXT(E) {
    const l = yield* textsIn(E), just = (yield* E.key1("Held at", ["Left", "Center", "Right", "TL", "TC", "TR", "ML", "MC", "MR"], "Left")).replace(/^(L|C|R)[a-z]+$/, "$1") as G.Just;
    // The words stay where they are; only the point that holds them moves.
    for (const e of l) { const was = G.layText(e), now = G.layText({ ...e, just }), w = G.textWidth(was.text, e.h) * ((now.align ?? 0) - (was.align ?? 0)); E.put(e.id, { ...e, just, at: G.add(e.at, G.add(G.sub(was.at, now.at), G.polar([0, 0], e.rot, w))) }); }
  },
  *TEXTALIGN(E) {
    const l = yield* textsIn(E, "Select the text to line up"), way = yield* E.key1("Line them up", ["Under each other", "Beside each other"], "Under each other"), to = (yield* E.one("Select the text that stays", isText)).e as Of<"text">, under = way[0] === "U", d = G.polar([0, 0], to.rot + (under ? Math.PI / 2 : 0), 1); let list = l.filter((e) => e.id !== to.id); if (!list.length) throw new Error("Select at least one text besides the one that stays.");
    const step = yield* E.num("Space from one to the next (0 keeps their places)", 0), rank = (e: Of<"text">) => G.dot(G.sub(e.at, to.at), d); list = [...list].sort((a, b) => rank(a) - rank(b)); const below = list.filter((e) => rank(e) < 0).length;
    list.forEach((e, i) => { const n = i < below ? i - below : i - below + 1; E.put(e.id, { ...e, rot: to.rot, just: to.just, at: G.add(to.at, G.mul(d, step ? n * Math.abs(step) : rank(e))) }); });
  },
  *TXT2MTXT(E) { const l = (yield* textsIn(E)).filter((e) => !e.tag).sort((a, b) => b.at[1] - a.at[1] || a.at[0] - b.at[0]); if (!l.length) throw new Error("Blanks of a symbol cannot be joined."); const a = l[0], top = G.layText(a), w = Math.max(...l.map((e) => G.textWidth(e.text, e.h))); E.put(a.id, { t: "text", at: G.add(top.at, G.polar([0, 0], a.rot + Math.PI / 2, a.h)), h: a.h, rot: a.rot, text: l.map((e) => e.text).join("\n"), just: "TL", w: w * 1.05 } as Shape); E.drop(l.slice(1).map((e) => e.id)); E.print(`${count(l.length, "text")} joined into one box.`); },
  *TCASE(E) { const l = yield* textsIn(E), k = yield* E.key1("Write them", ["Sentence", "Lower", "Upper", "Title", "tOggle"], "Upper"), f = { Sentence: (s: string) => s.toLowerCase().replace(/(^|[.!?]\s+|\n)(\p{L})/gu, (m) => m.toUpperCase()), Lower: (s: string) => s.toLowerCase(), Upper: (s: string) => s.toUpperCase(), Title: (s: string) => s.toLowerCase().replace(/(^|\s)(\p{L})/gu, (m) => m.toUpperCase()), tOggle: (s: string) => [...s].map((c) => (c === c.toUpperCase() ? c.toLowerCase() : c.toUpperCase())).join("") }[k]!; for (const e of l) E.put(e.id, { ...e, text: f(e.text) }); },

  // ---- Sizes ----
  *DIMSPACE(E) {
    const base = (yield* E.one("Select the size that stays", isRow)).e as Dim, u = run(base), n = G.left(u), at = (e: Dim) => G.dot(e.at, n), l = (yield* E.some("Select the sizes to space out", isRow)).filter(isRow).filter((e) => e.id !== base.id && Math.abs(G.cross(run(e), u)) < 1e-6); if (!l.length) throw new Error("None of those runs the same way as the one that stays.");
    const st = E.doc.dims[base.style ?? "Standard"] ?? G.STANDARD, k = yield { k: "key", msg: "Space between them (0 puts them in one line), or", opts: ["Auto"], def: "Auto", num: true }, gap = typeof k === "number" ? k : (base.h ?? st.h) * st.all * 2; if (!(gap >= 0)) throw new Error("The space cannot be below zero.");
    for (const side of [1, -1]) l.filter((e) => (at(e) >= at(base) ? 1 : -1) === side).sort((a, b) => side * (at(a) - at(b))).forEach((e, i) => { const by = G.mul(n, at(base) + side * gap * (i + 1) - at(e)); E.put(e.id, { ...e, at: G.add(e.at, by), ...(e.txt ? { txt: G.add(e.txt, by) } : {}) }); }); E.print(`${count(l.length, "size")} placed ${gap ? `${E.len(gap)} apart` : "in one line"}.`);
  },
  *DIMTEDIT(E) { const x = yield* E.one("Select a size", (e) => e.t === "dim"), e = x.e as Dim, on = (q: P): Dim => ({ ...e, at: q, txt: q }), p = yield* E.point("The words go here", { opts: ["Home"], show: (q) => [on(q)] }); if (p === "Home") { const { txt: _, ...rest } = e; E.put(e.id, rest); } else if (Array.isArray(p)) E.put(e.id, on(p)); },
  *DIMEDIT(E) {
    const k = yield* E.key1("Change", ["Home", "New text"], "Home"), t = k === "Home" ? "" : yield* E.text("Text (<> is the measured size)", "<>"), l = (yield* E.some("Select sizes", (e) => e.t === "dim")).filter((e): e is Dim => e.t === "dim"); if (!l.length) throw new Error("There is no size in that.");
    for (const e of l) { const { txt, text, ...rest } = e; E.put(e.id, k === "Home" ? { ...rest, ...(text ? { text } : {}) } : { ...rest, ...(txt ? { txt } : {}), ...(t && t !== "<>" ? { text: t } : {}) }); } E.print(`${count(l.length, "size")} changed.`);
  },

  // ---- Layers ----
  *COPYTOLAYER(E) { const s = yield* E.some("Select objects to copy"), n = layersOf(E, (yield* E.one("Select an object on the layer they go to")).e.layer), out = E.copies(s, (e) => e as Shape); const i = new Set(out.map((e) => e.id)); E.revise((e) => (i.has(e.id) ? { ...e, layer: n } : e)); E.print(`${count(out.length, "copy", "copies")} on ${n}.`); },
  *LAYCUR(E) { const s = yield* E.some("Select objects to move to the current layer"), i = new Set(s.map((e) => e.id)); E.revise((e) => (i.has(e.id) ? { ...e, layer: E.doc.layer } : e)); E.print(`${count(s.length, "object")} now on ${E.doc.layer}.`); },
  *LAYERSTATE(E) {
    const all = E.doc.states ?? {}, names = Object.keys(all), k = yield* E.key1("Layer settings", ["Save", ...(names.length ? ["Restore", "Delete"] : [])], names.length ? "Restore" : "Save"); if (k === "Save") { const n = (yield* E.text("Name", "My layers")).trim(); if (!n) throw new Error("It needs a name."); E.doc = { ...E.doc, states: { ...all, [n]: E.doc.layers } }; E.print(`Kept how ${count(E.doc.layers.length, "layer")} ${E.doc.layers.length === 1 ? "is" : "are"} now, as ${n}.`); return; }
    const n = yield* E.key1("Which", names, names[0]); if (!all[n]) throw new Error(`There is no "${n}".`); if (k === "Delete") { const { [n]: _, ...rest } = all, { states: __, ...d } = E.doc; E.doc = { ...d, ...(Object.keys(rest).length ? { states: rest } : {}) } as Doc; return; }
    const by = new Map(all[n].map((l): [string, Layer] => [l.name, l])); E.doc = { ...E.doc, layers: E.doc.layers.map((l) => { const s = by.get(l.name); return s ? (l.name === E.doc.layer ? { ...s, frozen: false } : s) : l; }) }; const fresh = E.doc.layers.filter((l) => !by.has(l.name)).length; E.print(`Layers are as they were in ${n}.${fresh ? ` ${count(fresh, "layer")} made since ${fresh === 1 ? "stays as it is" : "stay as they are"}.` : ""}`);
  },

  // ---- Undo, redraw ----
  *UNDO(E) { const k = yield { k: "key", msg: "How many steps to undo, or", opts: ["1", "Mark", "Back"], num: true, def: "1" }; if (k === "Mark") { E.marked = E.mark(); E.print("Marked. UNDO Back comes back to here."); } else if (k === "Back") { if (!E.marked) throw new Error("Nothing is marked. UNDO Mark does that."); E.goBack = E.marked; } else E.goBack = typeof k === "number" ? Math.max(0, Math.min(1000, Math.round(k))) : 1; },
  *REGEN(E) { E.changed(); yield* []; },
};

/** Commands of AutoCAD that are not here under that name: what to use instead, or that there is nothing yet. */
const ELSEWHERE: [names: string, say: string][] = [
  ["UCS UCSICON PLAN", "The drawing has one set of axes here. ROTATE or ALIGN turns the objects instead, and DIMORDINATE takes its own origin."],
  ["XREF XR XATTACH EXTERNALREFERENCES", "Drawings cannot be linked into each other here. Copy from the other drawing and paste, or make a symbol with BLOCK."],
  ["IMAGE IM IMAGEATTACH PDFATTACH PDFIMPORT", "Pictures and PDFs cannot be placed in the drawing. The title block can carry a logo: TITLEBLOCK."],
  ["WBLOCK W", "Symbols are kept inside a drawing here. To take one along, copy it and paste it in the other drawing."],
  ["WIPEOUT", "There is no cover for what lies behind yet. TRIM the lines, or cut the hatch around it."],
  ["REGION REG UNION UNI SUBTRACT SU INTERSECT IN", "Outlines are joined and cut in 3D: EXTRUDE them, then use the Design tab. BOUNDARY draws one outline round an area."],
  ["DIMJOGGED DJO JOG DIMBREAK DIMJOGLINE", "That way of drawing a size is not here yet. DIMTEDIT moves the words of one that is in the way."],
  ["CHSPACE", "Objects stay on the drawing; a sheet only shows them. Text for one sheet goes in its title block."],
  ["CAL QUICKCALC QC", "There is no calculator here."],
  ["VIEW V", "ZOOM Previous goes back to where you were. A sheet keeps a view for good: LAYOUT."],
  ["CLOSE QUIT EXIT", "NEW starts another drawing. The window closes as any other."],
  ["ADDSELECTED", "LAYMCUR sets the layer of an object as the current one, then draw as usual."],
  ["OPTIONS OP", "Settings are under the button at the top. DSETTINGS sets the snaps and DIMSTYLE the sizes."],
  ["PROPERTIESCLOSE TOOLPALETTES TP DESIGNCENTER DC ADCENTER", "Everything about what is selected is in the panel on the right."],
];
export const instead = (s: string): string | undefined => { const n = s.trim().toUpperCase().replace(/^['_-]+/, ""); return ELSEWHERE.find(([l]) => l.split(" ").includes(n))?.[1]; };
