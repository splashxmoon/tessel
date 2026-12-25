/** Commands for a drawing that can be released: views of the model, tolerances, marks, tables and checks. */
import { box4, pl, UNIT_MM, type Ask, type Doc, type Engine, type Pick, type Run } from "./commands.ts";
import { readGeneral, sayGeneral, zone } from "./fits.ts";
import { check, readFinish, readFrame, readWeld, writeFinish, writeFrame } from "./gdt.ts";
import * as G from "./geom.ts";
import type { DimTol, Ent, P, Shape, Tie } from "./geom.ts";
import { tieAt } from "./links.ts";
import { sayScale, today } from "./sheet.ts";
import { boreOf, readThread, tapFor, writeThread } from "./threads.ts";
import { alike, callout } from "./notes.ts";
import { chain, fitted, holeRows, limitsOf, partRows, stackRows, stackSteps, stdOf } from "./tables.ts";
import { askFor, astray, beside, block, distorts, facing, FACES, freeLetter, freeName, held, heldAt, isView, local, loose, middle as middleOf, outward, partNames, pinAt, plain, renew, roundTie, steer, withLayers, type Answer, type Spec, type View } from "./views.ts";

type Insert = Extract<Ent, { t: "insert" }>;
type Dim = Extract<Ent, { t: "dim" }>;
type Go<T> = Generator<Ask, T, unknown>;
const said = (n: number, w: string, many = `${w}s`) => `${n} ${n === 1 ? w : many}`;

// ---- Views ----

function* views(E: Engine, specs: Spec[]): Go<Answer> { const a = (yield { k: "wait", msg: "Drawing the views", job: { do: "views", views: specs.map((spec) => ({ spec, pins: [] })) } }) as Answer, bad = a.views.find((v) => v.error); if (bad) throw new Error(bad.error); a.views.flatMap((v) => v.notes).filter((n, i, l) => l.indexOf(n) === i).forEach((n) => E.print(n)); return a; }
/** Click a view, or type its short name. */
function* pickView(E: Engine, msg: string, want: (v: View) => boolean = () => true): Go<Insert> {
  const list = E.shown.filter((e): e is Insert => isView(e, E.doc.blocks) && want(E.doc.blocks[e.name].view!)); if (!list.length) throw new Error("There is no such view on the drawing. VIEWBASE brings one in from the 3D model.");
  const x = (yield { k: "pick", msg, opts: list.map((e) => e.name.slice(1)), def: list.at(-1)!.name.slice(1), want: (e) => list.some((q) => q.id === e.id) }) as Pick | string | undefined; if (!x) throw new Error("Stopped: no view was chosen."); const e = typeof x === "string" ? list.find((q) => q.name === `*${x}`) : (x.e as Insert); return e!;
}
const viewOf = (E: Engine, e: Insert) => E.doc.blocks[e.name].view!, middle = (b: G.Box, k = 1): P => [((b[0] + b[2]) / 2) * k, ((b[1] + b[3]) / 2) * k], factor = (E: Engine, scale: number) => scale / UNIT_MM[E.doc.units.unit];
function place(E: Engine, got: Answer, i: number, made: Parameters<typeof block>[1], at: P): Ent { const name = freeName(E.doc.blocks), d = withLayers(E.doc); E.doc = { ...d, parts: got.parts, blocks: { ...d.blocks, [name]: block(got.views[i], made, d.units.unit, partNames(got.parts)) } }; return E.add({ t: "insert", name, at, scale: 1, rot: 0, flip: false }, { layer: "0", color: null, ltype: null, lw: null }); }
const outline = (b: G.Box, k: number, c: P): Shape => { const w = ((b[2] - b[0]) * k) / 2, h = ((b[3] - b[1]) * k) / 2; return box4([c[0] - w, c[1] - h], [c[0] + w, c[1] + h]); };
const upright = (e: Insert) => { if (e.rot || e.flip || e.scale !== 1) throw new Error("That view has been turned, scaled or mirrored. Undo that first, or start from another view."); };
/** New specs for views that are there already. */
function* again(E: Engine, list: string[], given: Record<string, Spec> = {}, more: Record<string, Partial<View>> = {}): Go<void> {
  const ask = (s: Record<string, Spec>): Ask => ({ k: "wait", msg: "Drawing the views", job: askFor(E.doc, list, s) }); let got = (yield ask(given)) as Answer; const s = steer(E.doc, list, got), specs = { ...s.specs, ...given }, change = { ...s.change, ...more }; if (Object.keys(s.specs).length) got = (yield ask(specs)) as Answer;
  const r = renew(E.doc, list, got, Object.fromEntries(list.map((n) => [n, { ...(specs[n] ? { spec: specs[n] } : {}), ...change[n] }]))); if (r.failed.length && Object.keys(given).length) throw new Error(r.failed.join("; ")); E.doc = r.doc; if (r.lost) E.print(`${said(r.lost, "size or note")} lost the edge it was on.`); r.failed.forEach((f) => E.print(`Not drawn: ${f}.`));
}

// ---- Marks ----

const near = (E: Engine, p: P, reach = 1e-3) => E.shown.filter((e) => e.t !== "dim" && e.t !== "sym" && e.t !== "leader" && G.boxHit(E.box(e), [p[0], p[1], p[0], p[1]], reach));
/** What an arrow's tip holds on to, if there is something to hold. */
const holdOn = (E: Engine, p: P): { p: P; tie?: { a: Tie } } => { const t = tieAt(p, near(E, p), E.doc.blocks), e = t && E.get(t[0]), on = e && isView(e, E.doc.blocks) ? held(e, t[1], E.doc.blocks) : null; return { p: on?.p ?? p, ...(t ? { tie: { a: t } } : {}) }; };
const mark = (E: Engine, s: Omit<Extract<Shape, { t: "sym" }>, "t">) => E.add({ t: "sym", ...s, style: E.doc.dim });
const letterSize = (E: Engine) => E.dimStyle.h * E.dimStyle.all;
/** Refuses a frame that makes no sense, saying why; remarks are only said. */
export function goodFrame(E: Engine, text: string): string { const rows = readFrame(text), f = check(rows, stdOf(E.doc).rules), wrong = f.filter((x) => x.level === "wrong"); if (wrong.length) throw new Error(wrong.map((x) => x.text).join(" ")); f.forEach((x) => E.print(x.text)); return writeFrame(rows); }
/** The words of a mark, checked and in their usual form. */
export const goodMark = (E: Engine, kind: Extract<Shape, { t: "sym" }>["kind"], text: string): string => { const t = text.replace(/\\n/g, "\n"); if (kind === "frame") return goodFrame(E, t); if (kind === "finish") return writeFinish(readFinish(t)); if (kind === "weld") readWeld(t); if (kind === "datum" && !/^[A-Z]{1,2}$/.test(t.trim().toUpperCase())) throw new Error("A datum has one or two letters."); return kind === "datum" ? t.trim().toUpperCase() : t; };
/** An arrow and where the mark sits. Enter at the first question leaves the arrow out. */
function* pointed(E: Engine, what: string, show: (at: P, pts: P[]) => Shape, needed = false): Go<{ at: P; pts: P[]; tie?: { a: Tie } }> {
  const a = needed ? yield* E.must("Points at") : yield* E.point("Points at (Enter for no arrow)"); if (!Array.isArray(a)) return { at: yield* E.must(`${what} goes here`, { show: (q) => [show(q, [])] }), pts: [] };
  const h = holdOn(E, a), at = yield* E.must(`${what} goes here`, { base: h.p, show: (q) => [show(q, [h.p])] }); if (G.same(at, h.p)) throw new Error("The mark needs some room from what it points at."); return { at, pts: [h.p], ...(h.tie ? { tie: h.tie } : {}) };
}

export const RELEASE: Record<string, (E: Engine) => Run> = {
  *VIEWBASE(E) {
    let hidden = true, scale = 1, side = ""; const std = stdOf(E.doc); if (E.doc.edit) throw new Error("Finish editing the symbol first: BCLOSE.");
    for (;;) { side = yield* E.key1("Which side of the model", ["Front", "Top", "Right", "Left", "Back", "BOttom", "Isometric", "SEt", "SCale", "Hidden"], "SEt"); if (side === "SCale") { scale = yield* E.num("Scale (as 2:1 or 1:5)", scale); if (!(scale > 0)) throw new Error("The scale must be above zero."); continue; } if (side === "Hidden") { hidden = (yield* E.key1("Show hidden lines?", ["Yes", "No"], "Yes")) === "Yes"; continue; } break; }
    const names = side === "SEt" ? ["Front", "Top", "Right", "Isometric"] : [side === "BOttom" ? "Bottom" : side], spec = (n: string): Spec => ({ ...plain(...FACES[n], hidden && n !== "Isometric"), centre: n !== "Isometric" }), got = yield* views(E, names.map(spec)), k = factor(E, scale), B = got.views.map((v) => v.box), gap = Math.max(letterSize(E) * 8, Math.max(...B.map((b) => Math.max(b[2] - b[0], b[3] - b[1]))) * k * 0.25);
    // Views share the model's origin, so edges line up across them.
    const f = std.angle === 3 ? 1 : -1, spots = (c: P): P[] => { const o = G.sub(c, middle(B[0], k)); return names.map((n, i): P => { const b = B[i].map((x) => x * k), a = B[0].map((x) => x * k); if (!i) return o; const up = f > 0 ? a[3] + gap - b[1] : a[1] - gap - b[3], on = f > 0 ? a[2] + gap - b[0] : a[0] - gap - b[2]; return n === "Top" ? G.add(o, [0, up]) : n === "Right" ? G.add(o, [on, 0]) : G.add(o, [a[2] + gap - b[0], up]); }); };
    const c = yield* E.must(names.length > 1 ? "Middle of the front view" : "Middle of the view", { show: (q) => spots(q).map((o, i) => outline(B[i], k, G.add(o, middle(B[i], k)))) });
    spots(c).forEach((at, i) => place(E, got, i, { spec: spec(names[i]), title: names[i], kind: names[i] === "Isometric" ? "iso" : "plain", scale }, at)); E.print(`${names.join(", ")} drawn, ${std.angle === 3 ? "third" : "first"} angle.`); if (names.length > 1) E.shell.zoom?.("extents");
  },
  *VIEWPROJ(E) {
    const from = yield* pickView(E, "Project from which view", (v) => v.kind === "plain"), v = viewOf(E, from), angle = stdOf(E.doc).angle; upright(from); const mid = G.add(from.at, middle(v.box));
    for (;;) {
      const p: P | string | number | undefined = yield* E.point("Put it beside the view (Enter when done)", { base: mid, show: (q) => [{ t: "line", a: mid, b: q }] }); if (!Array.isArray(p)) return; const way = G.sub(p, mid), n = beside(v.spec, way, angle), spec = n.iso ? n.spec : { ...n.spec, hidden: v.spec.hidden, ...(v.spec.without ? { without: v.spec.without } : {}) }, got = yield* views(E, [spec]), c = middle(got.views[0].box, v.k), at = G.sub(p, c), on: P = n.iso ? at : Math.abs(way[0]) > Math.abs(way[1]) ? [at[0], from.at[1]] : [from.at[0], at[1]];
      place(E, got, 0, { spec, title: n.name, kind: n.iso ? "iso" : "plain", scale: v.scale, parent: from.name }, on); E.print(`${n.name} view, ${angle === 3 ? "third" : "first"} angle.`);
    }
  },
  *VIEWSECTION(E) {
    const from = yield* pickView(E, "Cut which view", (v) => v.kind !== "iso" && v.kind !== "detail"), v = viewOf(E, from), B = E.doc.blocks; upright(from); const how = yield* E.key1("Kind of section", ["Full", "Half", "Offset"], "Full"), pts: P[] = [yield* E.must(how === "Half" ? "Where the cut stops (usually the centre)" : "Cut starts at")];
    for (;;) { const p: P | string | number | undefined = yield* E.point(how === "Offset" && pts.length > 1 ? "Next corner (Enter when done)" : "Cut runs to", { base: pts.at(-1), show: (q) => [pl([...pts, q])] }); if (!Array.isArray(p)) break; pts.push(p); if (how !== "Offset") break; } if (pts.length < 2 || G.same(pts[0], pts[1])) throw new Error("A cutting line needs two points.");
    // Along the line, and across it; nearly straight lines are made straight.
    let d = G.unit(G.sub(pts[1], pts[0])); if (Math.abs(d[0]) < 0.02) d = [0, 1]; else if (Math.abs(d[1]) < 0.02) d = [1, 0]; else if (d[0] < 0) d = G.mul(d, -1); const tall = Math.abs(d[1]) > Math.abs(d[0]); if (tall && d[1] < 0) d = G.mul(d, -1); const n: P = [d[1], -d[0]], true2 = pts.map((p) => local(from, B, p)), flat = true2.map((p): P => [G.dot(p, d), G.dot(p, n)]);
    for (let i = 1; i < flat.length; i++) { const [a, b] = [flat[i - 1], flat[i]]; if (Math.abs(b[0] - a[0]) >= Math.abs(b[1] - a[1])) b[1] = a[1]; else b[0] = a[0]; } if (flat[0][0] > flat.at(-1)![0]) flat.reverse(); if (flat.some((p, i) => i && p[0] < flat[i - 1][0] - 1e-6)) throw new Error("The cutting line doubles back on itself. Each step must carry on the same way.");
    const back = (p: P): P => G.add(G.mul(d, p[0]), G.mul(n, p[1])), mid = G.add(from.at, middle(v.box)), at = yield* E.must("Section goes here", { base: mid, show: (q) => [{ t: "line", a: mid, b: q }] }), side = Math.sign(G.dot(G.sub(at, mid), n)) || 1, third = stdOf(E.doc).angle === 3;
    // In the third angle a section lies on the side it is seen from; in the first, beyond.
    const s = third ? side : -side, { right, up, along: D, look } = facing(v.spec, d, s), depth = (p: P) => s * p[1], run = flat.map((p): [number, number | null] => [p[0], depth(p)]);
    let line = run; if (how === "Half") { const c = G.dot(true2[0], d), end = G.dot(true2[1], d), y = depth(flat[0]); line = end > c ? [[c, null], [c, y]] : [[c, y], [c, null]]; }
    const spec: Spec = { right, up, hidden: false, tangent: true, centre: true, cut: { along: D, line }, ...(v.spec.without ? { without: v.spec.without } : {}) }, got = yield* views(E, [spec]), c = middle(got.views[0].box, v.k), o = G.sub(at, c), letter = freeLetter(E.doc), long = v.box.map((x) => x / v.k), ends = [flat[0], ...flat.slice(1, -1), flat.at(-1)!];
    // The line on the parent runs past the part, except where a half section stops.
    const span = [[long[0], long[1]], [long[2], long[1]], [long[2], long[3]], [long[0], long[3]]].map((p) => G.dot([p[0], p[1]], d)), lo = Math.min(ends[0][0], ...span), hi = Math.max(ends.at(-1)![0], ...span), path = ends.map((p, i): P => (i === 0 && !(how === "Half" && line[0][1] === null) ? [lo, p[1]] : i === ends.length - 1 && !(how === "Half" && line[1][1] === null) ? [hi, p[1]] : p)).map(back);
    // Each run keeps to the hole or shaft it goes through; a half cut stops at its middle.
    const hold = flat.flatMap((a, i) => { const b = flat[i + 1]; if (!b || Math.abs(a[1] - b[1]) > 1e-9) return []; const [x0, x1] = [Math.min(a[0], b[0]), Math.max(a[0], b[0])], c = G.dot(true2[0], d), h = heldAt(v, how === "Half" ? (p) => Math.hypot(G.dot(p, d) - c, G.dot(p, n) - a[1]) : (p) => (G.dot(p, d) < x0 || G.dot(p, d) > x1 ? Infinity : Math.abs(G.dot(p, n) - a[1])), 0.01); return h.filter((q) => middleOf(q.pin)).map((q) => ({ ...q, v: [i, i + 1] })); });
    place(E, got, 0, { spec, ...(hold.length ? { hold } : {}), title: `Section ${letter}`, kind: "section", scale: v.scale, parent: from.name, letter, path, look }, tall && d[0] === 0 ? [o[0], from.at[1]] : !tall && d[1] === 0 ? [from.at[0], o[1]] : o); E.print(`Section ${letter}-${letter}, ${said(got.views[0].faces.length, "cut face")}.`);
  },
  *VIEWDETAIL(E) {
    const from = yield* pickView(E, "Enlarge part of which view", (v) => v.kind !== "iso"), v = viewOf(E, from), B = E.doc.blocks; upright(from); const c = yield* E.must("Middle of the detail"), r0 = yield* E.point("Edge of its circle, or the radius", { base: c, num: true, show: (q) => [{ t: "circle", c, r: Math.max(1e-6, G.dist(c, q)) }] }), r = Array.isArray(r0) ? G.dist(c, r0) : Number(r0); if (!(r > 0)) throw new Error("The circle needs some size.");
    const scale = yield* E.num("Scale of the detail (as 2:1)", v.scale * 2); if (!(scale > 0)) throw new Error("The scale must be above zero."); const m = local(from, B, c), spec: Spec = { ...v.spec, breaks: undefined, circle: [m[0], m[1], r / v.k] }; delete spec.breaks; const got = yield* views(E, [spec]), k = factor(E, scale), at = yield* E.must("Detail goes here", { show: (q) => [{ t: "circle", c: q, r: (r / v.k) * k }] }), letter = freeLetter(E.doc), hold = heldAt(v, (p) => G.dist(p, m), r / v.k);
    place(E, got, 0, { spec, ...(hold.length ? { hold: hold.map((q) => ({ ...q, v: [] })) } : {}), title: `Detail ${letter}`, kind: "detail", scale, parent: from.name, letter }, G.sub(at, G.mul(m, k))); E.print(`Detail ${letter} at ${sayScale(scale)}.`);
  },
  *VIEWBREAK(E) {
    const e = yield* pickView(E, "Shorten which view", (v) => v.kind !== "detail"), v = viewOf(E, e), B = E.doc.blocks, a = yield* E.point("Leave out from", { opts: v.spec.breaks ? ["Mend"] : [] }); if (a === "Mend") { const { breaks: _, ...spec } = v.spec; yield* again(E, [e.name], { [e.name]: spec }); return; } if (!Array.isArray(a)) return;
    const b = yield* E.must("To", { base: a, show: (q) => [{ t: "line", a, b: q }] }), p = local(e, B, a), q = local(e, B, b), up = Math.abs(q[1] - p[1]) > Math.abs(q[0] - p[0]), i = up ? 1 : 0, from = Math.min(p[i], q[i]), to = Math.max(p[i], q[i]), gap = (letterSize(E) * 1.2) / v.k; if (to - from <= gap) throw new Error("That leaves out nothing worth breaking. Pick two places further apart.");
    yield* again(E, [e.name], { [e.name]: { ...v.spec, breaks: [...(v.spec.breaks ?? []), { up, from, to, gap }] } }); E.print(`${E.len((to - from) / UNIT_MM[E.doc.units.unit])} left out. Sizes across it still say the true length.`);
  },
  *VIEWEDIT(E) {
    const e = yield* pickView(E, "Change which view");
    for (;;) {
      const v = viewOf(E, e), s = v.spec, k = yield { k: "key", msg: "Change", opts: ["Hidden", "Tangent", "CEntre", "Scale", "OMit", ...(s.cut ? ["UNcut"] : [])] }; if (typeof k !== "string") return;
      if (k === "Hidden" || k === "Tangent" || k === "CEntre") { const f = k === "Hidden" ? "hidden" : k === "Tangent" ? "tangent" : "centre", on = (yield* E.key1(`Show ${k === "CEntre" ? "centre" : k.toLowerCase()} lines?`, ["Yes", "No"], s[f] ? "No" : "Yes")) === "Yes"; yield* again(E, [e.name], { [e.name]: { ...s, [f]: on } }); }
      if (k === "Scale") { const n = yield* E.num("Scale (as 2:1 or 1:5)", v.scale); if (!(n > 0)) throw new Error("The scale must be above zero."); yield* again(E, [e.name], {}, { [e.name]: { scale: n } }); }
      if (k === "OMit" || k === "UNcut") { const key = k === "OMit" ? "without" : "whole", now = s[key] ?? [], t = (yield* E.text(`Part to ${k === "OMit" ? "leave out" : "go round, not through"} (${v.names.slice(0, 12).join(", ")}); a name already there comes back`)).trim(), part = v.names.find((x) => x.toLowerCase() === t.toLowerCase()); if (!part) throw new Error(`There is no part "${t}" in that view.`); const l = now.includes(part) ? now.filter((x) => x !== part) : [...now, part]; yield* again(E, [e.name], { [e.name]: { ...s, [key]: l } }); }
    }
  },
  *VIEWUPDATE(E) { const l = [...new Set(E.doc.ents.flatMap((e) => (isView(e, E.doc.blocks) ? [e.name] : [])))]; if (!l.length) throw new Error("There are no views of the model. VIEWBASE brings them in."); yield* again(E, l); E.print(`${said(l.length, "view")} drawn from the model as it is now.`); },
  *DRAFTSTD(E) {
    const s = stdOf(E.doc), rules = (yield* E.key1("Symbols after", ["ASME", "ISO"], s.rules === "asme" ? "ASME" : "ISO")) === "ASME" ? "asme" : "iso", angle = (yield* E.key1("Views laid out in", ["Third angle", "First angle"], s.angle === 3 ? "Third angle" : "First angle"))[0] === "T" ? 3 : 1; E.doc = { ...E.doc, std: { ...s, rules, angle } }; E.print(`${rules === "asme" ? "ASME Y14.5" : "ISO 1101"} symbols, ${angle === 3 ? "third" : "first"} angle. Views already drawn stay where they are.`);
  },

  // ---- Tolerances ----
  *GENTOL(E) { const s = stdOf(E.doc), t = (yield* E.text("General tolerance (ISO 2768-m, or .X 0.5, .XX 0.25, angles 1; none removes it)", s.general ?? "ISO 2768-m")).trim(); if (/^none$/i.test(t)) { const { general: _, ...rest } = s; E.doc = { ...E.doc, std: rest }; return; } const g = readGeneral(t); E.doc = { ...E.doc, std: { ...s, general: "iso" in g ? sayGeneral(g) : t } }; E.print(`Sizes without a tolerance follow ${sayGeneral(g)}. The title block says so.`); if ("iso" in g) E.print("ISO 2768-1 covers lengths, radii and angles. Form and position still need their own frames."); },
  *DIMTOL(E) {
    const all = yield* E.some("Select dimensions or hole notes", (e) => e.t === "dim" || (e.t === "leader" && e.hole === true)), s = all.filter((e): e is Dim => e.t === "dim"), notes = all.filter((e): e is Extract<Ent, { t: "leader" }> => e.t === "leader"), k = yield* E.key1("Tolerance", ["Equal", "Apart", "Limits", "Fit", "Basic", "Reference", "None"], "Equal"); let t: ((e: Dim) => DimTol) | null = null, plainTol: DimTol | undefined; if (notes.length && (k === "Basic" || k === "Reference")) throw new Error("A hole note takes a plus and minus, limits or a fit.");
    if (k === "Equal") { const n = yield* E.num("Plus and minus", 0.1); if (!(n > 0)) throw new Error("A tolerance must be above zero."); plainTol = { k: "equal", up: n }; t = () => ({ k: "equal", up: n }); }
    if (k === "Apart" || k === "Limits") { const up = yield* E.num("Upper deviation, with its sign", 0.1), low = yield* E.num("Lower deviation, with its sign", -0.1); if (up <= low) throw new Error(`The upper deviation (${up}) must be above the lower one (${low}). Below the size takes a minus.`); plainTol = { k: "apart", up, low }; t = () => ({ k: k === "Apart" ? "apart" : "limits", up, low }); }
    if (k === "Fit") { const z = (yield* E.text("Zone (H7 for a hole, g6 for a shaft)", "H7")).trim(); if (z.includes("/")) throw new Error(`${z} is a hole and a shaft together. Give each part its own zone: ${z.split("/")[0]} on the hole, ${z.split("/")[1]} on the shaft.`); zone(z, 10); if (notes.length && z[0] !== z[0].toUpperCase()) throw new Error(`${z} is a zone for a shaft. A hole takes one in capitals, such as H7.`); plainTol = { k: "fit", fit: z }; t = (e) => { if (e.kind === "angular") throw new Error("An angle has no ISO 286 fit."); if (e.kind === "radius") throw new Error("Fits are for widths and diameters, not radii."); return fitted(e, z, E.doc); }; }
    if (k === "Basic" || k === "Reference") t = () => ({ k: k === "Basic" ? "basic" : "ref" });
    for (const e of notes) { const { tol: _, thread: _t, ...rest } = e; E.put(e.id, { ...rest, ...(plainTol ? { tol: plainTol } : {}) }); }
    for (const e of s) { const { tol: _, ...rest } = e; E.put(e.id, t ? { ...rest, tol: t(e) } : rest); } if (!s.length) { E.print(`${said(notes.length, "hole note")} changed.`); return; } const one = E.get(s[0].id) as Dim; E.print(s.length === 1 ? G.dimLabel(one, E.doc.dims[one.style ?? "Standard"]) : `${said(s.length, "dimension")} changed.`);
  },
  *TOLERANCE(E) { const w = yield* pointed(E, "Frame", (at, pts) => ({ t: "sym", kind: "frame", at, pts, text: "position ⌀0.1 A" })), text = goodFrame(E, (yield* E.text("What it says, as: position ⌀0.1 (M) A B(M) C", undefined, true)).replace(/\\n/g, "\n")); mark(E, { kind: "frame", ...w, text }); },
  *DATUM(E) {
    const text = goodMark(E, "datum", yield* E.text("Letter of the datum", freeLetter(E.doc))); if (E.doc.ents.some((e) => e.t === "sym" && e.kind === "datum" && e.text === text)) throw new Error(`Datum ${text} is on the drawing already. A letter names one feature.`); mark(E, { kind: "datum", ...(yield* pointed(E, "Letter", (at, pts) => ({ t: "sym", kind: "datum", at, pts, text }), true)), text });
  },
  *DATUMTARGET(E) { const w = yield* pointed(E, "Circle", (at, pts) => ({ t: "sym", kind: "target", at, pts, text: "A1" }), true), name = (yield* E.text("Name of the target (A1)", "A1")).trim().toUpperCase(); if (!/^[A-Z]{1,2}\d+$/.test(name)) throw new Error("A datum target is a letter and a number, such as A1."); const size = (yield* E.text("Size of the area (⌀6 or 10×5), or Enter for a point", "")).trim(); mark(E, { kind: "target", ...w, text: size ? `${size.replace(/^dia\s*/i, "⌀")}|${name}` : name }); },
  *FINISH(E) {
    const p = yield* E.must("Point on the surface"), h = holdOn(E, p), q = yield* E.must("Which side the mark stands on", { base: h.p, show: (x) => [{ t: "sym", kind: "finish", at: h.p, pts: [], text: "Ra 1.6", rot: G.angle(h.p, x) - Math.PI / 2 }] }); let n = G.unit(G.sub(q, h.p));
    // Square to the edge it stands on.
    for (const e of near(E, h.p, 0.01).flatMap((x) => (x.t === "insert" ? G.unpack(x, E.doc.blocks) : [x]))) { if (!G.isCurve(e) || e.layer === "Center") continue; const at = G.nearest(e, h.p); if (at.d > 0.01) continue; const s = G.segs(e)[Math.min(G.segs(e).length - 1, Math.floor(at.t))], m = s.k === "l" ? G.left(G.unit(G.sub(s.b, s.a))) : G.unit(G.sub(h.p, s.c)); if (Math.abs(G.dot(m, n)) > 0.3) { n = G.mul(m, Math.sign(G.dot(m, n))); break; } }
    const rot = G.norm(Math.atan2(n[1], n[0]) - Math.PI / 2), over = rot > Math.PI / 2 + 1e-6 && rot < 1.5 * Math.PI - 1e-6, text = goodMark(E, "finish", yield* E.text("Roughness, then any of: how it is made, lay =, allow 0.5, removed, kept or any", "Ra 1.6|removed"));
    // Words must not stand on their head: from below the mark comes on an arrow.
    mark(E, over ? { kind: "finish", at: q, pts: [h.p], text, ...(h.tie ? { tie: h.tie } : {}) } : { kind: "finish", at: h.p, pts: [], text, ...(rot > 1e-9 && rot < G.TAU - 1e-9 ? { rot } : {}), ...(h.tie ? { tie: h.tie } : {}) });
  },
  *WELD(E) { const w = yield* pointed(E, "Weld mark", (at, pts) => ({ t: "sym", kind: "weld", at, pts, text: "fillet 5" }), true), text = goodMark(E, "weld", yield* E.text("Weld, as: fillet 6 50-100 | other fillet 6 | around | field | tail GTAW")); mark(E, { kind: "weld", ...w, text }); },
  *TOLCHECK(E) {
    const d = E.doc, rules = stdOf(d).rules, letters = d.ents.flatMap((e) => (e.t === "sym" && e.kind === "datum" ? [e.text] : e.t === "sym" && e.kind === "target" ? [e.text.split("|").at(-1)!.replace(/\d+$/, "")] : [])), out: string[] = [], dims = d.ents.filter((e): e is Dim => e.t === "dim");
    for (const e of d.ents) if (e.t === "sym" && e.kind === "frame") try { const rows = readFrame(e.text); out.push(...check(rows, rules, letters).map((f) => `${writeFrame(rows).replace(/\n/g, " / ")}: ${f.text}`)); } catch (x) { out.push(`"${e.text}": ${(x as Error).message}`); }
    const marked = d.ents.flatMap((e) => (e.t === "sym" && e.kind === "datum" ? [e.text] : [])), used = new Set(d.ents.flatMap((e) => { if (e.t !== "sym" || e.kind !== "frame") return []; try { return readFrame(e.text).flatMap((r) => r.datums.flatMap((x) => x.of.split("-"))); } catch { return []; } }));
    for (const l of new Set(marked.filter((x, i) => marked.indexOf(x) !== i))) out.push(`Datum ${l} marks more than one feature.`); for (const l of new Set(marked)) if (!used.has(l)) out.push(`Datum ${l} is marked but no frame refers to it.`);
    const lost = dims.filter((e) => e.lost).length, bare = dims.filter((e) => !e.lost && !e.tol && !limitsOf(e, d)).length, typed = dims.filter((e) => e.text !== undefined && !e.text.includes("<>")).length, late = Object.values(d.blocks).filter((b) => b.view?.late);
    const off = d.ents.filter((e) => (e.t === "leader" || e.t === "sym") && e.pts[0] && !e.tie?.a && E.viewAt([e.pts[0]])).length, slack = dims.filter((e) => !e.lost && loose(e)).length; if (slack) out.push(`${said(slack, "size")} on a view not held by a corner, edge or hole, so nothing moves with the model.`); if (off) out.push(`${said(off, "note or mark", "notes or marks")} pointing into a view but touching no edge, so nothing moves with the model.`);
    if (astray(d)) out.push(astray(d).trim()); if (lost) out.push(`${said(lost, "size")} lost the edge it was on when the model changed. Place it again.`); if (bare) out.push(`${said(bare, "size")} without a tolerance, and no general one to fall back on. DIMTOL gives one, GENTOL covers the rest.`); if (typed) out.push(`${said(typed, "size")} typed over by hand: it will not follow the part.`); if (late.length) out.push(`${said(late.length, "view")} out of date: ${late[0].view!.late}.`);
    out.forEach((t) => E.print(t)); E.print(out.length ? `${said(out.length, "thing")} to look at.` : "Nothing wrong found.");
  },
*STACKUP(E) {
    const dims: [number, 1 | -1][] = [], typed: NonNullable<Extract<G.TableOf, { k: "stack" }>["typed"]> = []; let way: 1 | -1 = 1, need: [number | null, number | null] | undefined; const n = () => dims.length + typed.length;
    for (;;) {
      const x = (yield { k: "pick", msg: `${n() ? "Next size" : "First size"} in the chain, ${way > 0 ? "added" : "taken away"}${n() ? " (Enter when done)" : ""}`, opts: [way > 0 ? "Subtract" : "Add", "Typed", "Needed"], want: (e: Ent) => e.t === "dim" && e.kind !== "angular" }) as Pick | string | undefined; if (x === "Subtract") { way = -1; continue; } if (x === "Add") { way = 1; continue; }
      if (x === "Typed") { const t = (yield* E.text("Name, size and tolerance, as: bearing 7 +0 -0.12")).trim(), m = t.match(/^(.*?)\s*(\d*\.?\d+)\s*(?:±|\+-|\+\/-)\s*(\d*\.?\d+)$/), q = t.match(/^(.*?)\s*(\d*\.?\d+)\s+([+-]?\d*\.?\d+)\s*\/?\s*([+-]?\d*\.?\d+)$/), [name, size, a, b] = m ? [m[1], +m[2], +m[3], -m[3]] : q ? [q[1], +q[2], +q[3], +q[4]] : []; if (size === undefined || a === undefined || b === undefined) throw new Error("Write a name, the size and its tolerance: bearing 7 +0 -0.12, or spacer 10 ±0.1."); typed.push({ name: name!.trim() || "typed", way, size, up: Math.max(a, b), low: Math.min(a, b) }); continue; }
      if (x === "Needed") { const t = (yield* E.text("What the gap has to be, as: 0.1 to 0.5, 0.1 or more, 0.5 or less")).trim(), m = t.match(/^(-?\d*\.?\d+)\s*(?:to|\.\.|,|\s)\s*(-?\d*\.?\d+)$/), one = t.match(/^(-?\d*\.?\d+)\s*(?:or)?\s*(more|less)$/i); if (m) need = [Math.min(+m[1], +m[2]), Math.max(+m[1], +m[2])]; else if (one) need = one[2].toLowerCase() === "more" ? [+one[1], null] : [null, +one[1]]; else throw new Error("Write it as 0.1 to 0.5, 0.1 or more, or 0.5 or less."); continue; }
      if (!x || typeof x === "string") break; if (dims.some(([i]) => i === x.e.id)) { E.print("That size is in the chain already."); continue; } dims.push([x.e.id, way]);
    }
    if (!n()) throw new Error("Stopped: no sizes were picked."); const of = { k: "stack" as const, dims, ...(typed.length ? { typed } : {}), ...(need ? { need } : {}) }, links = chain(of, E.doc, (i) => E.get(i)), rows = stackRows(links, need); E.print(`Nominal ${rows[links.length + 1][3]}.`); stackSteps(links, need).forEach((t) => E.print(t));
    const at = yield* E.point("Table goes here (Enter for none)", { show: (q) => [{ t: "table", at: q, rows, title: "Stack-up" }] }); if (Array.isArray(at)) E.add({ t: "table", at, rows, title: "Stack-up", style: E.doc.dim, of });
  },

  // ---- Sizes, holes and lists ----
  *DIMSET(E) {
    const kind = yield* E.key1("Sizes laid out as", ["Chain", "Baseline", "Ordinate"], "Chain"), pts: P[] = []; for (;;) { const p: P | string | number | undefined = yield* E.point(pts.length ? "Next point (Enter when done)" : kind === "Chain" ? "First point" : "Point they all start from", {}); if (!Array.isArray(p)) break; pts.push(p); } if (pts.length < 2) throw new Error("Pick two or more points."); const st = E.dimStyle, step = st.h * st.all * 2.4;
    const make = (q: P): Extract<Shape, { t: "dim" }>[] => {
      const b = G.boxOf(pts), up = G.upright({ a: [b[0], b[1]], b: [b[2], b[3]], at: q }), i = up ? 1 : 0, style = E.doc.dim, o = pts[0], order = [...pts].sort((x, y) => x[i] - y[i]).filter((p, k, a) => !k || p[i] - a[k - 1][i] > 1e-6);
      if (kind === "Ordinate") return [...pts].filter((p, k) => pts.findIndex((x) => Math.abs(x[i] - p[i]) < 1e-6) === k).map((a) => ({ t: "dim", kind: "ordinate", a, b: a, c: o, at: up ? [q[0], a[1]] : [a[0], q[1]], rot: i, style }));
      if (kind === "Chain") return order.slice(1).map((b2, k) => ({ t: "dim", kind: "linear", a: order[k], b: b2, at: q, rot: up ? Math.PI / 2 : 0, style }));
      const out = Math.sign(q[1 - i] - (b[1 - i] + b[3 - i]) / 2) || 1; return pts.slice(1).filter((p) => Math.abs(p[i] - o[i]) > 1e-6).sort((x, y) => Math.abs(x[i] - o[i]) - Math.abs(y[i] - o[i])).map((p, k) => ({ t: "dim", kind: "linear", a: o, b: p, at: i ? [q[0] + out * k * step, q[1]] : [q[0], q[1] + out * k * step], rot: up ? Math.PI / 2 : 0, style }));
    };
    const l = make(yield* E.must("Sizes go here", { show: (q) => make(q) })); l.forEach((s) => (E.lastDim = E.dim(s))); E.print(`${said(l.length, "dimension")} placed.`);
  },
  *DIMHOLE(E) {
    const x = yield* E.one("Select a hole", (e) => G.segs(e).some((s) => s.k === "a"), true), S = G.segs(x.e), s = S[Math.min(S.length - 1, Math.floor(G.nearest(x.e, x.p).t))]; if (s.k !== "a") throw new Error("Pick the round edge of a hole."); let text: string, tie: Tie | undefined, hole = false;
    if (x.view) { const B = E.doc.blocks, v = B[x.view.name].view!, m = local(x.view, B, s.c), h = v.holes.find((q) => q.pin && G.dist(q.at, m) < 0.01), ring = roundTie(x.view, B, s.c, s.r); if (!h) throw new Error("That round edge is not a hole that faces this view."); text = callout(h, alike(v, h).length, E.doc, { of: v }); tie = ring && [ring[0], `r|${h.pin}|${ring[1].split("|")[2]}`]; hole = true; }
    else { const n = E.shown.filter((e) => e.t === "circle" && Math.abs(e.r - s.r) < 1e-6 && e.layer === x.e.layer).length; text = `${n > 1 ? `${n}${stdOf(E.doc).rules === "asme" ? "X" : "×"} ` : ""}⌀${E.len(s.r * 2, E.dimStyle.prec)}`; }
    const rim = (q: P) => G.polar(s.c, G.angle(s.c, q), s.r), at = yield* E.must("Note goes here", { base: s.c, show: (q) => [{ t: "leader", pts: [rim(q), q], text }] }); let tip = rim(at); if (tie && x.view) { const m = G.inverse(G.placed(x.view, E.doc.blocks[x.view.name].base)); tie = [tie[0], `${tie[1]}|${G.angle(m(s.c), m(tip))}`]; const on = held(x.view, tie[1], E.doc.blocks); if (on) tip = on.p; else tie = undefined; }
    E.add({ t: "leader", pts: [tip, at], text, style: E.doc.dim, ...(tie ? { tie: { a: tie } } : {}), ...(hole ? { hole } : {}) }); E.print(text.replace(/\n/g, ", "));
  },
  *THREAD(E) {
    const l = (yield* E.some("Select hole notes", (e) => e.t === "leader" && e.hole === true)) as Extract<Ent, { t: "leader" }>[], of = (e: (typeof l)[number]) => { const v = e.tie?.a && E.get(e.tie.a[0]); return isView(v, E.doc.blocks) ? viewOf(E, v).holes.find((h) => h.pin === e.tie!.a![1].split("|")[1]) : undefined; }, first = of(l[0]), like = first && tapFor(first.d), t = (yield* E.text("Thread, as M8, M8x1, M8 16 for 16 deep, or 1/4-20 UNC (none takes it off)", l[0].thread ?? like ?? undefined)).trim();
    if (/^none$/i.test(t)) { for (const e of l) { const { thread: _, ...rest } = e; E.put(e.id, rest); } E.print("Thread taken off."); return; } const th = readThread(t), [lo, hi] = boreOf(th);
    for (const e of l) { const h = of(e); if (!h) throw new Error("That note is not on a hole of the model any more."); if (h.d < lo || h.d > hi) throw new Error(`${th.name} does not fit a ⌀${G.fmt(h.d, 2)} hole. It is drilled ⌀${G.fmt(th.drill, 2)}, and the hole may be ⌀${G.fmt(lo + 0.03, 2)} to ⌀${G.fmt(hi - 0.03, 2)}.${tapFor(h.d) ? ` ⌀${G.fmt(h.d, 2)} is the size for ${tapFor(h.d)}.` : ""}`); if (th.depth && h.depth !== null && th.depth > h.depth - th.pitch) throw new Error(`The hole is ${G.fmt(h.depth, 2)} deep. A thread ${G.fmt(th.depth, 2)} deep leaves the tap no room below it.`); }
    for (const e of l) { const { tol: _, ...rest } = e; E.put(e.id, { ...rest, thread: writeThread(th) }); } E.print(`${said(l.length, "note")}: ${th.name}, class ${th.cls}, drilled ⌀${G.fmt(th.drill, 2)}.`);
  },
  *HOLETABLE(E) {
    const e = yield* pickView(E, "Holes of which view", (v) => v.kind !== "iso"), v = viewOf(E, e), B = E.doc.blocks; if (!v.holes.length) throw new Error("No round holes face that view. Pick the view that looks straight into them."); const z = yield* E.point("X and Y are measured from (Enter for the lower left corner)"), low: P = [v.box[0] / v.k, v.box[1] / v.k];
    const pin = Array.isArray(z) ? pinAt(e, B, z) : null, zero = Array.isArray(z) ? local(e, B, pin?.at ?? z) : low, rows = holeRows(v, zero, E.doc), at = yield* E.must("Table goes here", { show: (q) => [{ t: "table", at: q, rows }] }); E.doc = { ...E.doc, blocks: { ...E.doc.blocks, [e.name]: { ...E.doc.blocks[e.name], view: { ...v, tags: true } } } };
    E.add({ t: "table", at, rows, title: "Holes", style: E.doc.dim, of: { k: "holes", view: e.id, zero, ...(pin ? { pin: pin.name } : Array.isArray(z) ? {} : { low: true }) } }); if (Array.isArray(z) && !pin) E.print("That point is not a corner of the model: the zero of the table stays there when the part changes."); E.print(`${said(v.holes.length, "hole")} listed.`);
  },
  *PARTSLIST(E) { const got = (yield { k: "wait", msg: "Weighing the parts", job: { do: "parts" } }) as Answer, rows = partRows(got.parts), at = yield* E.must("Table goes here", { show: (q) => [{ t: "table", at: q, rows }] }); E.doc = { ...E.doc, parts: got.parts }; E.add({ t: "table", at, rows, title: "Parts", style: E.doc.dim, of: { k: "parts" } }); E.print(`${said(got.parts.length, "kind")} of part.`); if (got.parts.some((p) => p.grams === null)) E.print("Parts without a material have no mass. Set one in the 3D design."); },
  *BALLOON(E) {
    for (let n = 0; ; n++) {
      const x: Pick | string | undefined = yield* E.pick(n ? "Next part (Enter when done)" : "Click a part in a view", { into: true, want: G.isCurve }); if (!x || typeof x === "string") return; if (!x.view) throw new Error("Balloons name parts of the 3D model: click a line inside one of its views.");
      const v = viewOf(E, x.view), name = v.names[v.parts[x.n!]], item = (E.doc.parts ?? []).findIndex((p) => p.name === name || p.names.includes(name)), S = G.segs(x.e), s = S[Math.min(S.length - 1, Math.floor(G.nearest(x.e, x.p).t))], ends = [G.segAt(s, 0), G.segAt(s, 1)].sort((a, b) => G.dist(a, x.p) - G.dist(b, x.p)), held = ends.map((p) => holdOn(E, p)).find((q) => q.tie), tip = held?.p ?? G.nearest(x.e, x.p).p, text = item < 0 ? "?" : `${item + 1}`;
      const at = yield* E.must("Balloon goes here", { base: tip, show: (q) => [{ t: "sym", kind: "balloon", at: q, pts: [tip], text }] }); mark(E, { kind: "balloon", at, pts: [tip], text, of: name, ...(held ? { tie: held.tie } : {}) }); E.print(`Item ${text}: ${name}.`);
    }
  },
  *REVISION(E) {
    const s = E.doc.sheets[E.tab]; if (!s) throw new Error("Revisions belong to a sheet. LAYOUT makes one."); const i = E.tab, last = s.revs?.at(-1)?.rev ?? "", next = /^\d+$/.test(last) ? `${+last + 1}` : !last ? "A" : freeAfter(last);
    const rev = (yield* E.text("Revision", next)).trim().toUpperCase(); if (!rev) return; if (s.revs?.some((r) => r.rev === rev)) throw new Error(`Revision ${rev} is in the table already.`); const text = (yield* E.text("What changed")).trim(); if (!text) throw new Error("Say what changed: that is what the table is for."); const by = (yield* E.text("Approved by", s.title["Checked by"] ?? "")).trim();
    E.doc = { ...E.doc, sheets: E.doc.sheets.map((x, j) => (j === i ? { ...x, title: { ...x.title, Revision: rev }, revs: [...(x.revs ?? []), { rev, text, by, date: today() }] } : x)) };
  },
};
/** The letter after another, without those easily misread. */
const freeAfter = (l: string) => { const A = "ABCDEFGHJKLMNPRTUVWY", i = A.indexOf(l.at(-1)!); return i < 0 ? "A" : i + 1 < A.length ? l.slice(0, -1) + A[i + 1] : `${l.slice(0, -1)}AA`; };

/** A view in words, for an agent: where it lies, and the holes that can be sized. */
export function viewWords(e: Insert, d: Doc): string {
  const v = d.blocks[e.name].view!, n = (p: P) => `${G.fmt(p[0], 3)},${G.fmt(p[1], 3)}`, m = G.placed(e, [0, 0]), b = v.box, holes = v.holes.slice(0, 20).map((h) => `${callout(h, 1, d).replace(/\n/g, " ")} at ${n(outward(e, d.blocks, h.at))}`);
  return `view ${e.name.slice(1)}: ${v.title} of the model, from ${n(G.go(m, [b[0], b[1]]))} to ${n(G.go(m, [b[2], b[3]]))}, scale ${sayScale(v.scale)}${distorts(e, d.blocks, d.units.unit) ? " (sizes on it still say the true length)" : ""}${v.late ? `, OUT OF DATE: ${v.late}` : ""}${v.kind === "detail" || v.kind === "section" ? `, taken from ${v.parent?.slice(1)}` : ""}${holes.length ? `. Holes: ${holes.join("; ")}` : ""}`;
}
/** How to use these commands from a script. */
export const GUIDE = `MAKEDRAWING ; makes the whole drawing from the 3D model: a sheet for each part with views, sections, sizes and title block. Choices before the ;: PA A3, SC 1:2, SI Baseline or Chain or Ordinate, ON and a part's name on the next line. AUTODIM ; places every size still missing (W C for a chain, D x,y for the corner or hole they start from). DIMCHECK lists what has no size and what is given twice. TITLEBLOCK, TEMPLATE.
Views and release commands. A line that ends a question about words must end there; the next answer goes on a new line; ; is Enter.
VIEWBASE SE 0,0 draws front, top, right and isometric views of the 3D model (or F, T, R, L, B, BO, I for one). VIEWPROJ V1 200,0 ; adds one beside view V1. VIEWSECTION V1 F x,y x,y x,y cuts between two points and puts the section at the third (H half: from the centre outwards; O offset: corners, then ;). VIEWDETAIL V1 centre radius 2 place. VIEWBREAK V1 from to. VIEWUPDATE. DRAFTSTD ASME T. Type END before a point near a corner to catch the corner, so sizes follow the model.
DIMTOL picks sizes: DIMTOL x,y ; E 0.1 or A 0.2 -0.1 or L 0.2 -0.1 or B, or F and H7 on the next line. GENTOL and ISO 2768-m on the next line. TOLERANCE tip place, next line: position ⌀0.1 (M) A B C. DATUM, next line A, next line: edge place. FINISH edge side, next line: Ra 1.6|milled. WELD tip place, next line: fillet 6 50-100|around. TOLCHECK says what makes no sense.
DIMSET C|B|O points ; place. DIMHOLE edge place. HOLETABLE V1 ; place. PARTSLIST place. BALLOON edge place ;. THREAD notes ; then M8 on the next line. STACKUP sizes S sizes ; place adds, then takes away; T then bearing 7 +0 -0.12 on the next line for a bought part, N then 0.1 to 0.5 for what the gap must be.  REVISION on a sheet.
Also: TABLE columns rows, then on new lines title, place and each row with | between cells; TABLEDIT; MLINE; BLEND; DIMSPACE base sizes ; A for even spacing; SCALETEXT; JUSTIFYTEXT; LAYERSTATE; UNDO 3.`;
