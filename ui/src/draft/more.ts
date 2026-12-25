/** Commands beyond the first set, one generator each. They work through the engine's asks, as the others do. */
import { colour, deg, box4, holds, JUST, layer, LTYPES, NAMED, pl, rad, SNAPS, UNIT_MM, type Ask, type Doc, type Engine, type Layer, type Run, type Unit } from "./commands.ts";
import * as G from "./geom.ts";
import type { Ent, P, Shape } from "./geom.ts";
import { allProps, setProp, STYLE_FIELDS, styleValue } from "./props.ts";
import { FIELDS, newSheet, PAPERS, portFor, room, sayScale, tagsOf, type Sheet } from "./sheet.ts";
import { greet, titleSymbols } from "./template.ts";

type Of<T extends Shape["t"]> = Extract<Ent, { t: T }>;
const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const copiesFit = (n: number, size: number) => { if (!(n >= 1) || n * size > 20000) throw new Error("That many copies is not possible."); };
/** The current sheet, made if there is none. */
function sheetOn(E: Engine): Sheet { if (!E.doc.sheets.length) E.doc = { ...E.doc, sheets: [newSheet(E.doc, E.span(E.shown))] }; if (E.tab < 0) E.tab = 0; return E.doc.sheets[E.tab]; }
export function setSheet(E: Engine, p: Partial<Sheet>, i = E.tab) { E.doc = { ...E.doc, sheets: E.doc.sheets.map((s, k) => (k === i ? { ...s, ...p } : s)) }; }
const setLayers = (E: Engine, f: (l: Layer) => Layer) => { E.doc = { ...E.doc, layers: E.doc.layers.map(f) }; };

function* rows(E: Engine, s: Ent[], first?: number): Generator<Ask, void, unknown> {
  const nx = first ?? Math.round(yield* E.num("Columns", 4)), ny = Math.round(yield* E.num("Rows", 3)); if (nx < 1 || ny < 1) throw new Error("That many copies is not possible."); copiesFit(nx * ny, s.length);
  const b = E.span(s) ?? [0, 0, 10, 10], dx = nx > 1 ? yield* E.num("Space between columns", +G.fmt((b[2] - b[0]) * 1.5 || 10)) : 0, dy = ny > 1 ? yield* E.num("Space between rows", +G.fmt((b[3] - b[1]) * 1.5 || 10)) : 0;
  for (let i = 0; i < nx; i++) for (let j = 0; j < ny; j++) if (i || j) E.copies(s, (e) => G.move(e, G.shift([i * dx, j * dy])));
}
function* around(E: Engine, s: Ent[]): Generator<Ask, void, unknown> {
  const c = yield* E.must("Centre of the array"), n = Math.round(yield* E.num("How many in all", 6)), w = yield* E.num("Angle to fill", 360); if (n < 2) throw new Error("That many copies is not possible."); copiesFit(n, s.length);
  const step = rad(w) / (Math.abs(w) >= 360 ? n : n - 1); for (let i = 1; i < n; i++) E.copies(s, (e) => G.move(e, G.spin(c, step * i)));
}
function* path(E: Engine, s: Ent[]): Generator<Ask, void, unknown> {
  const ids = new Set(s.map((e) => e.id)), x = yield* E.one("Select the path", (e) => G.isCurve(e) && e.t !== "xline" && !ids.has(e.id)), b = E.span(s)!, l = G.length(x.e), closed = G.isClosed(x.e);
  const base = yield* E.point("Base point of the objects", { opts: ["Middle"], def: "Middle" }), from: P = Array.isArray(base) ? base : [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2];
  const how = yield* E.key1("Spread them by", ["Divide evenly", "Measured distance"], "Divide evenly"), gap = how[0] === "M" ? yield* E.num("Distance between them", +G.fmt(l / 5)) : 0; if (how[0] === "M" && !(gap > 0)) throw new Error("The distance must be above zero.");
  const n = gap ? Math.floor(l / gap + 1e-9) + (closed && Math.abs((l / gap) % 1) < 1e-9 ? 0 : 1) : Math.round(yield* E.num("How many in all", 6)); if (n < 2) throw new Error("That many copies is not possible."); copiesFit(n, s.length);
  const turn = (yield* E.key1("Turn them along the path?", ["Yes", "No"], "Yes")) === "Yes", step = gap || l / (closed ? n : n - 1), end = !closed && G.dist(from, G.along(x.e, l).p) < G.dist(from, G.along(x.e, 0).p);
  const at = (i: number) => { const q = G.along(x.e, end ? l - i * step : i * step); return end ? { p: q.p, dir: G.mul(q.dir, -1) } : q; }, a0 = at(0), put = (i: number) => (e: Ent): Shape => { const q = at(i), m = G.move(e as Shape, G.shift(G.sub(q.p, from))); return turn ? G.move(m, G.spin(q.p, G.angle([0, 0], q.dir) - G.angle([0, 0], a0.dir))) : m; };
  for (let i = 1; i < n; i++) E.copies(s, put(i)); s.forEach((e) => E.put(e.id, put(0)(e)));
}
/** Points, or symbols, along an object. */
function* marks(E: Engine, how: "parts" | "steps"): Generator<Ask, void, unknown> {
  const x = yield* E.one("Select an object", (e) => G.isCurve(e) && e.t !== "xline"), l = G.length(x.e), closed = G.isClosed(x.e); let symbol = "", turn = false, n: unknown;
  for (;;) { n = yield { k: "num", msg: how === "parts" ? "How many parts" : "Distance between points", def: how === "parts" ? 4 : 10, opts: ["Block"] }; if (n !== "Block") break; const names = Object.keys(E.doc.blocks); if (!names.length) throw new Error("There are no symbols yet. Make one with BLOCK."); symbol = yield* E.key1("Symbol", names, names[0]); turn = (yield* E.key1("Turn it along the object?", ["Yes", "No"], "Yes")) === "Yes"; }
  const v = Number(n), step = how === "parts" ? l / Math.round(v) : v, end = how === "steps" && !closed && G.nearest(x.e, x.p).t > G.segs(x.e).length / 2; if (!(step > 0) || l / step > 20000 || (how === "parts" && v < 2)) throw new Error("That is not possible here.");
  const at: number[] = []; for (let d = closed && how === "parts" ? 0 : step; d < l - 1e-6 && at.length < 20000; d += step) at.push(end ? l - d : d); if (how === "steps" && !closed && Math.abs(at.length * step + step - l) < 1e-6) at.push(end ? 0 : l);
  for (const d of at) { const q = G.along(x.e, d); if (symbol) E.add({ t: "insert", name: symbol, at: q.p, scale: 1, rot: turn ? G.norm(G.angle([0, 0], q.dir)) : 0, flip: false }); else E.add({ t: "point", at: q.p }); } E.print(`${count(at.length, symbol ? "symbol" : "point")} placed.`);
}
/** Turn a layer setting on by picking an object on it. */
const byPick = (msg: string, p: Partial<Layer>, done: string) => function* (E: Engine): Run { const x = yield { k: "pick", msg }; if (!x || typeof x === "string") return; const n = (x as { e: Ent }).e.layer; if (p.frozen && n === E.doc.layer) throw new Error("The layer you draw on cannot be frozen."); E.setLayer(n, p); E.print(`${done} ${n}.`); };

export const MORE: Record<string, (E: Engine) => Run> = {
  // ---- Draw ----
  *REVCLOUD(E) {
    const v = E.vars; let a: P | string | number | undefined;
    for (;;) { a = yield* E.point("First corner", { opts: ["Arc length", "Object", "Polygonal"] }); if (a !== "Arc length") break; v.cloud = Math.max(1e-3, yield* E.num("Length of an arc", v.cloud)); }
    if (a === "Object") { const x = yield* E.one("Select a closed object", G.isClosed); E.swap(x.e, [G.cloud(x.e, v.cloud)]); return; }
    if (a === "Polygonal") { const pts: P[] = [yield* E.must("First point")]; for (;;) { const p: P | string | number | undefined = yield* E.point("Next point", { base: pts.at(-1), show: (q) => [pl([...pts, q], true)] }); if (!Array.isArray(p)) break; pts.push(p); } if (pts.length < 3) throw new Error("A cloud needs three points."); E.add(G.cloud(pl(pts, true), v.cloud)); return; }
    if (!Array.isArray(a)) return; const o = a, at = (q: P) => G.cloud(box4(o, q), v.cloud); const b = yield* E.must("Other corner", { show: (q) => (G.same(o, q, 1) ? [] : [at(q)]) }); if (Math.abs(b[0] - o[0]) < 1e-6 || Math.abs(b[1] - o[1]) < 1e-6) throw new Error("A cloud needs width and height."); E.add(at(b));
  },
  DIVIDE: (E) => marks(E, "parts"), MEASURE: (E) => marks(E, "steps"),

  // ---- Modify ----
  *ARRAY(E) { const s = yield* E.some(), k = yield { k: "key", msg: "Kind of array, or the number of columns", opts: ["Rectangular", "PAth", "POlar"], def: "Rectangular", num: true }; if (k === "PAth") yield* path(E, s); else if (k === "POlar") yield* around(E, s); else yield* rows(E, s, typeof k === "number" ? Math.round(k) : undefined); },
  *ARRAYRECT(E) { yield* rows(E, yield* E.some()); }, *ARRAYPOLAR(E) { yield* around(E, yield* E.some()); }, *ARRAYPATH(E) { yield* path(E, yield* E.some()); },
  *PEDIT(E) {
    const x = yield* E.one("Select a polyline, line or arc", (e) => e.t === "pline" || e.t === "line" || e.t === "arc"), id = x.e.id; if (x.e.t !== "pline") E.put(id, G.join([x.e as Shape])[0]);
    for (const back: Doc[] = []; ; ) {
      const e = E.get(id) as Of<"pline">, k = yield { k: "key", msg: "Edit", opts: [e.closed ? "Open" : "Close", "Join", "Width", "Decurve", "Spline", "Reverse", ...(back.length ? ["Undo"] : [])] }; if (typeof k !== "string") return; if (k === "Undo") { E.doc = back.pop()!; continue; }
      const was = E.mark();
      if (k === "Close" || k === "Open") E.put(id, { ...e, closed: k === "Close" }); if (k === "Width") E.put(id, { ...e, w: Math.max(0, yield* E.num("Width of the line", e.w ?? 0)) || undefined }); if (k === "Decurve") E.put(id, { ...e, bulge: e.bulge.map(() => 0) }); if (k === "Spline") { E.put(id, { t: "spline", pts: e.pts, closed: e.closed }); return; }
      if (k === "Reverse") { const b = [...e.bulge], n = e.pts.length, tail = b.length < n ? [] : [b.pop()!]; E.put(id, { ...e, pts: [...e.pts].reverse(), bulge: [...b.reverse(), ...tail].map((q) => -q) }); }
      if (k === "Join") { E.sel.clear(); const s = (yield* E.some("Select what to join to it")).filter((q) => q.id !== id && ["line", "arc", "pline"].includes(q.t)), r = G.join([e, ...s]); E.sel.clear(); if (r.length > s.length) { E.print("None of those meet its ends.", "bad"); continue; } const on = r.findIndex((q) => G.nearest(q, e.pts[0]).d < 1e-3); E.put(id, { ...r[on], ...(e.w ? { w: e.w } : {}) } as Shape); E.drop(s.map((q) => q.id)); r.filter((_, i) => i !== on).forEach((q) => E.add(q, e)); E.print(`${count(s.length + 1 - r.length, "object")} joined.`); }
      back.push(was);
    }
  },
  *OVERKILL(E) { const { keep, gone } = G.overkill(yield* E.some()); keep.forEach((s, id) => E.put(id, s)); E.drop(gone); E.print(gone.length ? `${count(gone.length, "double")} removed.` : "There are no doubles."); },
  *CHPROP(E) {
    const s = yield* E.some(), names = [...new Set(s.slice(0, 500).flatMap((e) => allProps(e, E.doc).filter((p) => p.set).map((p) => p.n)))], n = yield* E.key1("Property", names, "Layer"), list = s.map((e) => allProps(e, E.doc).find((p) => p.n === n)?.list).find(Boolean);
    const v = yield* E.text(`${n}${list ? ` (${list.slice(0, 12).join(", ")})` : ""}`), c = setProp(E, new Set(s.map((e) => e.id)), n, v.trim()); if (!c) throw new Error(`"${v}" does not fit ${n.toLowerCase()}.`); E.print(`${count(c, "object")} changed.`);
  },
  *HATCHEDIT(E) {
    const x = yield* E.one("Select a hatch", (e) => e.t === "hatch"), id = x.e.id;
    for (;;) { const e = E.get(id) as Of<"hatch">, k = yield { k: "key", msg: "Change", opts: ["Pattern", "sCale", "Angle"] }; if (k === "Pattern") E.put(id, { ...e, pattern: yield* E.key1("Pattern", Object.keys(G.PATTERNS), e.pattern) }); else if (k === "sCale") E.put(id, { ...e, scale: Math.max(0.01, yield* E.num("Pattern scale", e.scale)) }); else if (k === "Angle") E.put(id, { ...e, angle: rad(yield* E.num("Pattern angle", deg(e.angle))) }); else return; }
  },
  *DRAWORDER(E) {
    const s = yield* E.some(), k = yield* E.key1("Put them", ["Front", "Back", "Above object", "Under object"], "Front"), i = new Set(s.map((e) => e.id)), rest = E.doc.ents.filter((e) => !i.has(e.id)), mine = E.doc.ents.filter((e) => i.has(e.id)); let at = k === "Back" ? 0 : rest.length;
    if (k.endsWith("object")) { const x = yield* E.one("Which object", (e) => !i.has(e.id)); at = rest.findIndex((e) => e.id === x.e.id) + (k[0] === "A" ? 1 : 0); } E.doc = { ...E.doc, ents: [...rest.slice(0, at), ...mine, ...rest.slice(at)] };
  },
  *GROUP(E) { const s = yield* E.some(), g = E.newGroup(), i = new Set(s.map((e) => e.id)); if (s.length < 2) throw new Error("A group needs two or more objects."); E.revise((e) => (i.has(e.id) ? { ...e, grp: g } : e)); E.print(`${s.length} objects grouped.`); },
  *UNGROUP(E) { const g = new Set((yield* E.some()).flatMap((e) => (e.grp ? [e.grp] : []))); if (!g.size) throw new Error("Those are not in a group."); E.revise((e) => (e.grp && g.has(e.grp) ? { ...e, grp: undefined } : e)); E.print(`${count(g.size, "group")} undone.`); },

  // ---- Annotate ----
  *MTEXT(E) {
    const v = E.vars, a = yield* E.must("First corner of the text box"); let just: G.Just = "TL";
    for (;;) {
      const b = yield* E.point("Other corner, or a text height", { num: true, opts: ["Height", "Justify"], show: (q) => [box4(a, q)] });
      if (b === "Height") { v.text = Math.max(1e-6, yield* E.num("Height", v.text)); continue; } if (b === "Justify") { just = (yield* E.key1("Which corner of the box the text starts from", JUST.slice(3), just)) as G.Just; continue; }
      // A number instead of a corner: words on one line, from this point.
      if (typeof b === "number") { if (b <= 0) throw new Error("The height must be above zero."); v.text = b; const r = yield* E.num("Angle", 0, { ang: true, base: a }), s = yield* E.text("Text", undefined, true); if (s) E.add({ t: "text", at: a, h: b, rot: rad(r), text: s.replace(/\\n/g, "\n") }); return; }
      if (!Array.isArray(b)) return; const x = G.boxOf([a, b]), s = yield* E.text("Text", undefined, true); if (!s.trim()) return;
      const at: P = [just[1] === "L" ? x[0] : just[1] === "R" ? x[2] : (x[0] + x[2]) / 2, just[0] === "T" ? x[3] : (x[1] + x[3]) / 2]; E.add({ t: "text", at, h: v.text, rot: 0, text: s.replace(/\\n/g, "\n"), just, ...(x[2] - x[0] > v.text ? { w: x[2] - x[0] } : {}) }); return;
    }
  },
  *FIND(E) {
    const a = yield* E.text("Find"), b = yield* E.text("Replace with (Enter only counts them)"); if (!a) return; let n = 0; const fix = (s: string) => { const k = s.split(a).length - 1; n += k; return b && k ? s.split(a).join(b) : s; };
    const out = E.doc.ents.map((e): Ent => { if ((e.t === "text" || e.t === "leader" || e.t === "dim") && e.text) { const t = fix(e.text); return t === e.text ? e : { ...e, text: t }; } if (e.t === "insert" && e.attrs) { const l = Object.entries(e.attrs).map(([k, v]) => [k, fix(v)]); return b ? { ...e, attrs: Object.fromEntries(l) } : e; } return e; }); if (b && n) E.doc = { ...E.doc, ents: out }; E.print(`${count(n, "place")}${b ? " changed" : " found"}.`);
  },
  *DIM(E) {
    const x = yield* E.pick("Click a line, arc or circle, or Enter for two points", { want: (e) => G.isCurve(e) && e.t !== "xline", into: true }), style = E.doc.dim; let a: P, b: P;
    if (x && typeof x !== "string") {
      const S = G.segs(x.e), i = Math.min(S.length - 1, Math.floor(G.nearest(x.e, x.p).t)), s = S[i];
      if (s.k === "a") { const kind = Math.abs(s.sweep) > Math.PI + 1e-6 ? "diameter" : "radius", at = (q: P): Extract<Shape, { t: "dim" }> => ({ t: "dim", kind, a: s.c, b: G.polar(s.c, G.angle(s.c, q), s.r), at: q, style }); E.dim({ ...at(yield* E.must("Text goes here", { show: (q) => [at(q)] })), tie: { c: E.arcTie(x, i, s) } }, false); return; } a = s.a; b = s.b;
    } else { a = yield* E.must("First point"); b = yield* E.must("Second point", { base: a }); }
    // Level and upright lines read straight; a slope reads along itself unless the line is pulled well to one side.
    const flat = Math.abs(a[0] - b[0]) < 1e-6 || Math.abs(a[1] - b[1]) < 1e-6, at = (q: P): Extract<Shape, { t: "dim" }> => { const w = G.boxOf([a, b]), off = Number(q[0] < w[0] || q[0] > w[2]) + Number(q[1] < w[1] || q[1] > w[3]); return { t: "dim", kind: flat || off === 1 ? "linear" : "aligned", a, b, at: q, style }; }; E.lastDim = E.dim(at(yield* E.must("Dimension line goes here", { show: (q) => [at(q)] })));
  },
  *DIMARC(E) {
    const x = yield* E.one("Select an arc", (e) => G.segs(e).some((s) => s.k === "a"), true), S = G.segs(x.e), i = Math.min(S.length - 1, Math.floor(G.nearest(x.e, x.p).t)), s = S[i]; if (s.k !== "a") throw new Error("That is not an arc."); const [a, b] = s.sweep > 0 ? [G.segAt(s, 0), G.segAt(s, 1)] : [G.segAt(s, 1), G.segAt(s, 0)];
    const at = (q: P): Extract<Shape, { t: "dim" }> => ({ t: "dim", kind: "arc", a, b, c: s.c, at: q, style: E.doc.dim }); E.dim({ ...at(yield* E.must("Dimension goes here", { show: (q) => [at(q)] })), ...(x.view ? {} : { tie: { c: [x.e.id, `s${i}`] } }) }, !!x.view);
  },
  *DIMORDINATE(E) {
    let a = yield* E.point("Point to measure", { opts: ["Origin"] }); if (a === "Origin") { E.vars.datum = yield* E.must("Zero is at"); a = yield* E.must("Point to measure"); } if (!Array.isArray(a)) return; const o = a; let rot: number | undefined;
    for (;;) { const at = (q: P): Extract<Shape, { t: "dim" }> => ({ t: "dim", kind: "ordinate", a: o, b: o, c: E.vars.datum, at: q, style: E.doc.dim, ...(rot === undefined ? {} : { rot }) }), p = yield* E.point("End of the line", { base: o, opts: ["Xdatum", "Ydatum"], show: (q) => [at(q)] }); if (p === "Xdatum" || p === "Ydatum") { rot = p === "Xdatum" ? 0 : 1; continue; } if (Array.isArray(p)) E.lastDim = E.dim(at(p)); return; }
  },
  *QDIM(E) {
    const s = yield* E.some("Select what to size"), pts = s.flatMap((e): P[] => (e.t === "line" ? [e.a, e.b] : e.t === "pline" ? e.pts : e.t === "circle" || e.t === "arc" ? [e.c] : e.t === "insert" || e.t === "point" ? [e.at] : [])); if (pts.length < 2) throw new Error("There is nothing there to size."); const b = G.boxOf(pts);
    const make = (q: P): Extract<Shape, { t: "dim" }>[] => { const up = G.upright({ a: [b[0], b[1]], b: [b[2], b[3]], at: q }), i = up ? 1 : 0, l = [...pts].sort((x, y) => x[i] - y[i] || Math.abs(x[1 - i] - q[1 - i]) - Math.abs(y[1 - i] - q[1 - i])).filter((p, k, a) => !k || p[i] - a[k - 1][i] > 1e-6); return l.slice(1).map((p, k) => ({ t: "dim", kind: "linear", a: l[k], b: p, at: q, rot: up ? Math.PI / 2 : 0, style: E.doc.dim })); };
    const p = yield* E.must("Dimension line goes here", { show: (q) => make(q).slice(0, 200) }), l = make(p); l.forEach((d) => (E.lastDim = E.dim(d))); E.print(`${count(l.length, "dimension")} placed.`);
  },
  *CENTERMARK(E) {
    const on = E.doc.layers.some((l) => l.name === "Center") ? "Center" : E.doc.layer; let x: unknown;
    while ((x = yield { k: "pick", msg: "Select a circle or arc", want: (e: Ent) => G.segs(e).some((s) => s.k === "a") }) && typeof x === "object") { const { e, p } = x as { e: Ent; p: P }, S = G.segs(e), s = S[Math.min(S.length - 1, Math.floor(G.nearest(e, p).t))]; if (s.k !== "a") continue; const r = s.r * 1.2, g = E.newGroup(); for (const d of [[r, 0], [0, r]] as P[]) E.add({ t: "line", a: G.sub(s.c, d), b: G.add(s.c, d) }, { layer: on, color: null, ltype: null, lw: null, grp: g, lts: Math.min(1, s.r / 25) }); }
  },
  *CENTERLINE(E) {
    const line = (e: Ent) => G.segs(e).some((s) => s.k === "l"), side = (x: { e: Ent; p: P }) => { const S = G.segs(x.e), s = S[Math.min(S.length - 1, Math.floor(G.nearest(x.e, x.p).t))]; if (s.k !== "l") throw new Error("Pick two straight lines."); return s; }, s = side(yield* E.one("First line", line)), t = side(yield* E.one("Second line", line));
    const [c, d] = G.dot(G.sub(s.b, s.a), G.sub(t.b, t.a)) < 0 ? [t.b, t.a] : [t.a, t.b], a = G.mid(s.a, c), b = G.mid(s.b, d), u = G.mul(G.unit(G.sub(b, a)), G.dist(a, b) * 0.06), on = E.doc.layers.some((l) => l.name === "Center") ? "Center" : E.doc.layer; if (G.same(a, b)) throw new Error("There is no line between those."); E.add({ t: "line", a: G.sub(a, u), b: G.add(b, u) }, { layer: on, color: null, ltype: null, lw: null });
  },
  *DIMSTYLE(E) {
    const window = !!E.shell.action, k = yield { k: "key", msg: `Dimension style (now ${E.doc.dim})`, opts: [...(window ? ["Window"] : []), "Set", "New", "Change", "Delete"], def: window ? "Window" : undefined }; if (k === "Window") { E.shell.action?.("DIMSTYLE"); return; }
    const has = (n: string) => { const m = Object.keys(E.doc.dims).find((x) => x.toLowerCase() === n.trim().toLowerCase()); if (!m) throw new Error(`There is no style "${n}".`); return m; };
    if (k === "Set") E.doc = { ...E.doc, dim: has(yield* E.text("Style to use", E.doc.dim)) };
    if (k === "New") { const n = (yield* E.text("Name of the new style")).trim(); if (!n) return; if (E.doc.dims[n]) throw new Error(`"${n}" exists already.`); E.doc = { ...E.doc, dims: { ...E.doc.dims, [n]: { ...E.dimStyle } }, dim: n }; }
    if (k === "Delete") { const n = has(yield* E.text("Style to delete")); if (n === "Standard" || n === E.doc.dim || E.doc.ents.some((e) => (e.t === "dim" || e.t === "leader" || e.t === "sym" || e.t === "table") && e.style === n)) throw new Error("That style is in use."); const { [n]: _, ...rest } = E.doc.dims; E.doc = { ...E.doc, dims: rest }; }
    if (k === "Change") for (;;) { const f = yield { k: "key", msg: "Setting", opts: STYLE_FIELDS.map((x) => x.n) }; if (typeof f !== "string") return; const { k: key, list } = STYLE_FIELDS.find((x) => x.n === f)!, v = styleValue(key, yield* E.text(`${f}${list ? ` (${list.map((x) => x[1]).join(", ")})` : ""}`, String(E.dimStyle[key]))); if (v === undefined) throw new Error(`That does not fit "${f}".`); E.doc = { ...E.doc, dims: { ...E.doc.dims, [E.doc.dim]: { ...E.dimStyle, [key]: v } } }; }
  },
  *DIMUPDATE(E) { const s = (yield* E.some("Select dimensions")).filter((e) => e.t === "dim" || e.t === "leader" || e.t === "sym" || e.t === "table"), i = new Set(s.map((e) => e.id)); if (!s.length) throw new Error("There are no dimensions there."); E.revise((e) => (i.has(e.id) ? ({ ...e, style: E.doc.dim, h: undefined } as Ent) : e)); E.print(`${count(s.length, "dimension")} now ${E.doc.dim}.`); },

  // ---- Symbols ----
  *BEDIT(E) {
    if (E.doc.edit) throw new Error(`You are already editing "${E.doc.edit.name}". BCLOSE finishes it.`); const names = Object.keys(E.doc.blocks).filter((n) => !E.doc.blocks[n].view); if (!names.length) throw new Error("There are no symbols yet. Make one with BLOCK.");
    const x = yield* E.pick("Select a symbol to edit", { opts: ["Name"], want: (e) => e.t === "insert" }); if (x && typeof x !== "string" && E.doc.blocks[(x.e as Of<"insert">).name]?.view) throw new Error("That is a view of the 3D model. Change it with VIEWEDIT, or the model itself."); if (!x) return; const n = x === "Name" ? (yield* E.text("Name of the symbol")).trim() : typeof x === "string" ? "" : (x.e as Of<"insert">).name, b = E.doc.blocks[n]; if (!b) throw new Error(`There is no symbol "${n}".`);
    const ents = E.mark().ents; E.doc = { ...E.doc, ents: [], edit: { name: n, ents } }; E.copies(b.ents, (e) => e); E.sel.clear(); E.shell.zoom?.("extents"); E.print(`Editing "${n}". BCLOSE when done.`);
  },
  *BCLOSE(E) {
    const d = E.doc.edit; if (!d) throw new Error("No symbol is being edited."); const k = yield* E.key1(`Changes to "${d.name}"`, ["Save", "Discard"], "Save"), ents = E.mark().ents, { edit: _, ...rest } = E.doc; if (k === "Save" && ents.some((e) => e.t === "insert" && holds(E.doc.blocks, e.name, d.name))) throw new Error("A symbol cannot contain itself.");
    E.doc = { ...rest, ents: d.ents, ...(k === "Save" ? { blocks: { ...E.doc.blocks, [d.name]: { base: E.doc.blocks[d.name].base, ents } } } : {}) }; E.sel.clear(); E.shell.zoom?.("extents");
  },
  *ATTDEF(E) {
    const tag = (yield* E.text("Name of the blank (as NUMBER)")).trim(); if (!tag) return; const prompt = (yield* E.text("What to ask when it is placed", tag)).trim(), text = yield* E.text("Usual text", tag), at = yield* E.must("Text starts at"), h = yield* E.num("Height", E.vars.text, { base: at }); if (h <= 0) throw new Error("The height must be above zero."); E.add({ t: "text", at, h, rot: 0, text, tag, prompt });
  },
  *ATTEDIT(E) {
    const x = yield* E.one("Select a symbol with text to fill in", (e) => e.t === "insert" && !!(e.attrs || E.doc.blocks[e.name]?.ents.some((q) => q.t === "text" && q.tag))), e = x.e as Of<"insert">, attrs = { ...e.attrs }; for (const q of E.doc.blocks[e.name]?.ents ?? []) if (q.t === "text" && q.tag) attrs[q.tag] = yield* E.text(q.prompt || q.tag, attrs[q.tag] ?? q.text); E.put(e.id, { ...e, attrs });
  },
  *RENAME(E) {
    const k = yield* E.key1("Rename a", ["Layer", "Symbol", "Dimension style"], "Layer"), d = E.doc, names = k === "Layer" ? d.layers.map((l) => l.name) : k === "Symbol" ? Object.keys(d.blocks).filter((n) => !d.blocks[n].view) : Object.keys(d.dims), a = (yield* E.text("Name now")).trim(), old = names.find((n) => n.toLowerCase() === a.toLowerCase()), n = (yield* E.text("New name")).trim(); if (!old) throw new Error(`There is no "${a}".`); if (!n) return; if (names.includes(n)) throw new Error(`"${n}" exists already.`); if (old === "0" || old === "Standard") throw new Error(`"${old}" keeps its name.`); rename(E, k, old, n);
  },

  // ---- Layers ----
  *LAYMCUR(E) { const x = yield* E.one("Select an object on the layer"); E.doc = { ...E.doc, layer: x.e.layer }; E.print(`Drawing on ${x.e.layer}.`); },
  *LAYMCH(E) { const s = yield* E.some("Select objects to move"), x = yield* E.one("Select an object on the right layer"), i = new Set(s.map((e) => e.id)); E.revise((e) => (i.has(e.id) ? { ...e, layer: x.e.layer } : e)); E.print(`${count(s.length, "object")} now on ${x.e.layer}.`); },
  LAYOFF: byPick("Click something on the layer to hide", { on: false }, "Hid"), LAYFRZ: byPick("Click something on the layer to freeze", { frozen: true }, "Froze"), LAYLCK: byPick("Click something on the layer to lock", { locked: true }, "Locked"),
  *LAYULK(E) { const l = E.doc.layers.filter((x) => x.locked); if (!l.length) throw new Error("No layer is locked."); const n = l.length === 1 ? l[0].name : yield* E.key1("Unlock", [...l.map((x) => x.name), "All"], "All"); setLayers(E, (x) => (n === "All" || x.name === n ? { ...x, locked: false } : x)); },
  *LAYON(E) { setLayers(E, (l) => ({ ...l, on: true })); }, *LAYTHW(E) { setLayers(E, (l) => ({ ...l, frozen: false })); },
  *LAYMRG(E) { const a = (yield* E.one("Click something on the layer to merge away")).e.layer, b = (yield* E.one("Click something on the layer to keep")).e.layer; if (a === b) throw new Error("Those are on one layer already."); if (a === "0") throw new Error("Layer 0 always stays."); mergeLayer(E, a, b); E.print(`${a} is now part of ${b}.`); },
  *LAYDEL(E) { const n = (yield* E.one("Click something on the layer to delete")).e.layer; if (n === "0") throw new Error("Layer 0 always stays."); if ((yield* E.key1(`Delete ${n} and everything on it?`, ["Yes", "No"], "No")) !== "Yes") return; E.drop(E.doc.ents.filter((e) => e.layer === n).map((e) => e.id)); mergeLayer(E, n, "0"); },
  *COLOR(E) { const s = yield* E.text(`Colour for new objects (${["ByLayer", ...Object.keys(NAMED)].join(", ")}, or #rrggbb)`, "ByLayer"), c = colour(s); if (c === undefined) throw new Error(`"${s}" is not a colour.`); E.now = { ...E.now, color: c }; },
  *LINETYPE(E) { const k = yield* E.key1("Line type for new objects", ["ByLayer", ...Object.keys(LTYPES)], "ByLayer"); E.now = { ...E.now, ltype: k === "ByLayer" ? null : k }; },
  *LWEIGHT(E) { const s = yield { k: "num", msg: "Line weight in mm for new objects", opts: ["ByLayer"], def: E.now.lw ?? "ByLayer" }; E.now = { ...E.now, lw: typeof s === "number" && s >= 0 && s <= 2.11 ? s : null }; },

  // ---- Edit ----
  *SELECTSIMILAR(E) { const s = yield* E.some("Select an object of each kind"), key = (e: Ent) => `${e.t}|${e.layer}|${e.t === "insert" ? e.name : e.t === "dim" ? e.kind : ""}`, k = new Set(s.map(key)); E.free.forEach((e) => k.has(key(e)) && E.sel.add(e.id)); E.print(`${E.sel.size} selected.`); },
  *QSELECT(E) {
    const names: Record<string, Shape["t"]> = { Line: "line", Circle: "circle", Arc: "arc", Polyline: "pline", Ellipse: "ellipse", Spline: "spline", Text: "text", Dimension: "dim", Leader: "leader", Hatch: "hatch", Symbol: "insert", Point: "point", "Construction line": "xline", Mark: "sym", Table: "table" }, there = new Set(E.free.map((e) => e.t));
    const kind = yield* E.key1("Kind of object", ["Any", ...Object.keys(names).filter((n) => there.has(names[n]))], "Any"), pool = E.free.filter((e) => kind === "Any" || e.t === names[kind]), props = [...new Set(pool.slice(0, 2000).flatMap((e) => allProps(e, E.doc).map((p) => p.n)))]; if (!pool.length) throw new Error("There is nothing to select.");
    const prop = yield* E.key1("Property", ["All of them", ...props], "All of them"); let hits = pool;
    if (prop !== "All of them") { const how = yield* E.key1("Is it", ["Equal", "Not", "Above", "Below", "Contains"], "Equal"), v = (yield* E.text(prop)).trim(), n = Number(v); hits = pool.filter((e) => { const p = allProps(e, E.doc).find((x) => x.n === prop); if (!p) return false; const same = typeof p.v === "number" ? Math.abs(p.v - n) < 1e-4 : p.v.toLowerCase() === v.toLowerCase() || (prop === "Colour" && colour(v) !== undefined && colour(v) === e.color); return how === "Equal" ? same : how === "Not" ? !same : how === "Above" ? +p.v > n : how === "Below" ? +p.v < n : String(p.v).toLowerCase().includes(v.toLowerCase()); }); }
    E.sel = new Set(hits.map((e) => e.id)); E.print(`${hits.length} selected.`);
  },
  *ISOLATE(E) { const i = new Set((yield* E.some("Select what to keep on show")).map((e) => e.id)); E.veiled = new Set(E.doc.ents.filter((e) => !i.has(e.id)).map((e) => e.id)); E.sel.clear(); E.print("The rest is hidden. UNISOLATE brings it back."); },
  *HIDEOBJECTS(E) { const s = yield* E.some("Select what to hide"); E.veiled = new Set([...E.veiled, ...s.map((e) => e.id)]); E.sel.clear(); E.print(`${s.length} hidden. UNISOLATE brings them back.`); },
  *UNISOLATE(E) { E.veiled = new Set(); },

  // ---- Settings ----
  *DSETTINGS(E) { for (;;) { const on = SNAPS.filter(([n]) => E.snaps[n]).map(([n]) => n), k = yield { k: "key", msg: E.shell.action ? "Click a snap to turn it on or off" : `Snaps on: ${on.length ? on.join(", ") : "none"}. Click one to switch it`, opts: [...SNAPS.map(([n]) => n), "All", "Clear"] }; if (typeof k !== "string") return; E.snaps = k === "All" || k === "Clear" ? Object.fromEntries(SNAPS.map(([n]) => [n, k === "All"])) : { ...E.snaps, [k]: !E.snaps[k] }; } },
  *POLARANG(E) { const n = yield* E.num("Hold to every (degrees)", E.polarStep); if (!(n > 0 && n <= 180)) throw new Error("Between 0 and 180 degrees."); E.polarStep = n; E.modes = { ...E.modes, polar: true, ortho: false }; },
  *PICKSTYLE(E) { E.groups = !E.groups; E.print(E.groups ? "Clicking picks whole groups." : "Clicking picks single objects."); },
  *PTYPE(E) { const n = Math.round(yield* E.num("Point style: 0 dot, 2 plus, 3 cross, 4 tick (+32 circle, +64 square)", E.doc.ptype)), s = yield* E.num("Size", E.doc.psize); if (n < 0 || n > 100 || !(s > 0)) throw new Error("That is not a point style."); E.doc = { ...E.doc, ptype: n, psize: s }; },
  *UNITS(E) {
    const u = E.doc.units, names: Record<string, Unit> = { MM: "mm", CM: "cm", Metres: "m", Inches: "in", Feet: "ft" }, unit = names[yield* E.key1("One unit is", Object.keys(names), Object.keys(names).find((n) => names[n] === u.unit)!)], kinds = { Decimals: "decimal", Fractions: "fraction", "Feet and inches": "feet" } as const;
    const kind = unit === "in" ? kinds[(yield* E.key1("Write lengths as", Object.keys(kinds), Object.keys(kinds).find((k) => kinds[k as "Decimals"] === u.kind)!)) as "Decimals"] : "decimal", prec = Math.round(yield* E.num(kind === "decimal" ? "Decimals" : "Finest fraction (4 is 1/16)", u.prec)), aprec = Math.round(yield* E.num("Angle decimals", u.aprec)); if (prec < 0 || prec > 8 || aprec < 0 || aprec > 8) throw new Error("Between 0 and 8.");
    const f = UNIT_MM[u.unit] / UNIT_MM[unit], all = f !== 1 && E.doc.ents.length > 0 && (yield* E.key1("Scale what is drawn, so it stays the same real size?", ["Yes", "No"], "Yes")) === "Yes"; if (f !== 1) rescale(E, f, all); E.doc = { ...E.doc, units: { unit, kind, prec, aprec } };
  },

  // ---- Sheets ----
  *LAYOUT(E) {
    const d = E.doc, k = yield* E.key1("Sheet", ["New", ...(d.sheets.length ? ["Set", "Rename", "Delete", "Model"] : [])], "New"), named = function* (msg: string) { const n = (yield* E.text(msg, d.sheets[Math.max(0, E.tab)].name)).trim(), i = d.sheets.findIndex((s) => s.name.toLowerCase() === n.toLowerCase()); if (i < 0) throw new Error(`There is no sheet "${n}".`); return i; };
    if (k === "New") { greet(E); E.doc = { ...E.doc, sheets: [...E.doc.sheets, newSheet(E.doc, E.span(E.shown))] }; E.tab = E.doc.sheets.length - 1; E.port = -1; E.shell.zoom?.("extents"); } if (k === "Set") { E.tab = yield* named("Go to sheet"); E.port = -1; E.shell.zoom?.("extents"); } if (k === "Model") { E.tab = E.port = -1; E.shell.zoom?.("extents"); }
    if (k === "Rename") { const i = yield* named("Rename sheet"), n = (yield* E.text("New name")).trim(); if (n) setSheet(E, { name: n }, i); } if (k === "Delete") { const i = yield* named("Delete sheet"); E.doc = { ...d, sheets: d.sheets.filter((_, j) => j !== i) }; E.tab = E.port = -1; E.shell.zoom?.("extents"); }
  },
  *PAGESETUP(E) {
    const s = sheetOn(E), paper = yield* E.key1("Paper", Object.keys(PAPERS), s.paper), portrait = (yield* E.key1("Direction", ["Landscape", "Portrait"], s.portrait ? "Portrait" : "Landscape")) === "Portrait", block = (yield* E.key1("Title block?", ["Yes", "No"], s.block ? "Yes" : "No")) === "Yes"; resize(E, { paper, portrait, block });
  },
*TITLEBLOCK(E) {
    sheetOn(E); for (;;) {
      const k = yield { k: "key", msg: "Fill in", opts: [...FIELDS, "OWn", "STandard"] }; if (typeof k !== "string") return;
      if (k === "STandard") { const { own: _, ...s } = E.doc.sheets[E.tab]; E.doc = { ...E.doc, sheets: E.doc.sheets.map((x, i) => (i === E.tab ? { ...s, block: true } : x)) }; continue; }
      if (k === "OWn") { const l = titleSymbols(E.doc); if (!l.length) throw new Error("Draw the title block full size first, with ATTDEF for the blanks (TITLE, MATERIAL, SCALE, LOGO and so on), then make it a symbol with BLOCK."); const n = l.length === 1 ? l[0] : yield* E.key1("Symbol", l, l[0]); resize(E, { own: n, block: true }); E.print(`${n} is the title block. It fills in ${tagsOf(E.doc, n).join(", ")}.`); continue; }
      const v = yield* E.text(k, E.doc.sheets[E.tab].title[k] ?? ""); setSheet(E, { block: true, title: { ...E.doc.sheets[E.tab].title, [k]: v } });
    }
  },
  *MVIEW(E) { const s = sheetOn(E), a = yield* E.point("First corner on the paper", { opts: ["Fit"] }); const r = room(s, E.doc), box = Array.isArray(a) ? G.boxOf([a, yield* E.must("Other corner", { show: (q) => [box4(a, q)] })]) : a === "Fit" ? r : null; if (!box) return; if (box[2] - box[0] < 5 || box[3] - box[1] < 5) throw new Error("That view is too small."); setSheet(E, { ports: [...E.doc.sheets[E.tab].ports, portFor(E.doc, box, E.span(E.shown))] }); E.port = E.doc.sheets[E.tab].ports.length - 1; },
  *VPSCALE(E) {
    const s = sheetOn(E); if (!s.ports.length) throw new Error("This sheet has no views. MVIEW adds one."); const i = E.port >= 0 ? E.port : s.ports.length === 1 ? 0 : Math.round(yield* E.num(`Which view (1 to ${s.ports.length})`, 1)) - 1, v = s.ports[i]; if (!v) throw new Error("There is no such view."); const mm = UNIT_MM[E.doc.units.unit], n = yield* E.num("Scale (as 1:50 or 2:1)", v.k / mm, { opts: ["Fit"] } as Partial<Ask>); if (!(n > 0)) throw new Error("The scale must be above zero.");
    setSheet(E, { ports: s.ports.map((p, k) => (k === i ? { ...p, k: n * mm } : p)) }); E.print(`View ${i + 1} is ${sayScale(n)}.`);
  },
};
/** New paper: one view grows or shrinks with it, and several keep their places. */
export function resize(E: Engine, p: Partial<Sheet>) { const s = { ...E.doc.sheets[E.tab], ...p }, was = E.doc.sheets[E.tab], r = room(s, E.doc), o = room(was, E.doc); setSheet(E, { ...p, ports: was.ports.map((v) => { const kx = (r[2] - r[0]) / (o[2] - o[0]), ky = (r[3] - r[1]) / (o[3] - o[1]); return { ...v, x: r[0] + (v.x - o[0]) * kx, y: r[1] + (v.y - o[1]) * ky, w: v.w * kx, h: v.h * ky }; }) }); }
/** Everything on layer a moves to b, in symbols too, and a is gone. */
export function mergeLayer(E: Engine, a: string, b: string) { const f = (e: Ent) => (e.layer === a ? { ...e, layer: b } : e), d = E.doc; E.doc = { ...d, ents: d.ents.map(f), blocks: Object.fromEntries(Object.entries(d.blocks).map(([n, k]) => [n, { ...k, ents: k.ents.map(f) }])), layers: d.layers.filter((l) => l.name !== a), layer: d.layer === a ? b : d.layer, ...(d.edit ? { edit: { ...d.edit, ents: d.edit.ents.map(f) } } : {}) }; if (!E.doc.layers.some((l) => l.name === b)) E.doc = { ...E.doc, layers: [...E.doc.layers, layer(b)] }; }
export function rename(E: Engine, kind: string, old: string, n: string) {
  const d = E.doc, f = (e: Ent): Ent => (kind === "Layer" ? (e.layer === old ? { ...e, layer: n } : e) : kind === "Symbol" ? (e.t === "insert" && e.name === old ? { ...e, name: n } : e) : (e.t === "dim" || e.t === "leader" || e.t === "sym" || e.t === "table") && e.style === old ? { ...e, style: n } : e), key = <T,>(r: Record<string, T>) => Object.fromEntries(Object.entries(r).map(([k, v]) => [k === old ? n : k, v]));
  const blocks = Object.fromEntries(Object.entries(d.blocks).map(([k, b]) => [k, { ...b, ents: b.ents.map(f) }]));
  E.doc = { ...d, ents: d.ents.map(f), blocks: kind === "Symbol" ? key(blocks) : blocks, ...(d.edit ? { edit: { name: kind === "Symbol" && d.edit.name === old ? n : d.edit.name, ents: d.edit.ents.map(f) } } : {}), ...(kind === "Layer" ? { layers: d.layers.map((l) => (l.name === old ? { ...l, name: n } : l)), layer: d.layer === old ? n : d.layer } : {}), ...(kind === "Dimension style" ? { dims: key(d.dims), dim: d.dim === old ? n : d.dim } : {}) };
}
/** Another unit: sizes on paper stay the same, and with `all` the objects are redrawn at the same real size. */
export function rescale(E: Engine, f: number, all: boolean) {
  const d = E.doc, r = (n: number) => +(n * f).toPrecision(6), m = G.spin([0, 0], 0, f), one = (e: Ent): Ent => { const x = G.move(e, m); return (x.t === "dim" ? { ...x, ...(x.h ? { h: x.h * f } : {}), ...(x.real ? { real: x.real.map((p) => G.mul(p, f)) } : {}), ...(x.tol ? { tol: { ...x.tol, ...(x.tol.up !== undefined ? { up: r(x.tol.up) } : {}), ...(x.tol.low !== undefined ? { low: r(x.tol.low) } : {}) } } : {}) } : x.t === "insert" ? { ...x, scale: (e as typeof x).scale } : x) as Ent; }, big = (l: Ent[]) => (all ? l.map(one) : l);
  E.doc = { ...d, ents: big(d.ents), ...(d.edit ? { edit: { ...d.edit, ents: big(d.edit.ents) } } : {}), blocks: all ? Object.fromEntries(Object.entries(d.blocks).map(([n, b]) => [n, { base: G.mul(b.base, f), ents: big(b.ents), ...(b.view ? { view: { ...b.view, k: b.view.k * f, box: b.view.box.map((x) => x * f) as G.Box, pins: b.view.pins.map(([n, p]): [string, P] => [n, G.mul(p, f)]) } } : {}) }])) : d.blocks, ltscale: r(d.ltscale), psize: r(d.psize), dims: Object.fromEntries(Object.entries(d.dims).map(([n, s]) => [n, { ...s, h: r(s.h), arrow: r(s.arrow), gap: r(s.gap), past: r(s.past) }])), sheets: d.sheets.map((s) => ({ ...s, ports: s.ports.map((p) => ({ ...p, k: p.k / f, at: all ? G.mul(p.at, f) : p.at })) })) };
  const v = E.vars; for (const k of ["fillet", "d1", "d2", "offset", "text", "hscale", "height", "radius", "cloud"] as const) v[k] = r(v[k]);
}
