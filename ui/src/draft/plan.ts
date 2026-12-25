/** Which views a part needs, how large they are drawn, on what paper, and where each goes. */
import { blank, Engine, type Doc } from "./commands.ts";
import * as G from "./geom.ts";
import type { Ent, P } from "./geom.ts";
import { margins, share, type Steer } from "./auto.ts";
import { compare, given, needs, viewsOf, type Needs } from "./needs.ts";
import { room, SCALES, type Sheet } from "./sheet.ts";
import { stdOf } from "./tables.ts";
import { beside, block, cross3, dress, facing, FACES, freeLetter, freeName, heldAt, middle, partNames, plain, withLayers, type Answer, type Raw, type Spec, type V3, type View } from "./views.ts";

type Insert = Extract<Ent, { t: "insert" }>;
/** One view to come. `col` and `row` are where it stands from the main view; without them it may go anywhere. */
export type Cell = { spec: Spec; title: string; kind: View["kind"]; raw: Raw; col?: number; row?: number; /** The number of the view it is taken from. */ parent?: number; path?: P[]; look?: P; hold?: View["hold"]; /** Its own scale, for a view of the whole or a detail. */ scale?: number };
export type Ask6 = (specs: Spec[]) => Generator<import("./commands.ts").Ask, Answer, unknown>;
type Go<T> = Generator<import("./commands.ts").Ask, T, unknown>;

/** Puts views on a drawing. */
export function put(E: Engine, got: Answer, cells: Cell[], scale: number, at: (i: number) => P): Insert[] {
  const names: string[] = [], out: Insert[] = [];
  cells.forEach((c, i) => {
    const name = freeName(E.doc.blocks), d = withLayers(E.doc), { raw, col: _, row: _r, parent, scale: own, ...made } = c, letter = c.kind === "section" || c.kind === "detail" ? freeLetter(E.doc) : undefined, title = letter ? `${c.kind === "section" ? "Section" : "Detail"} ${letter}` : c.title; names.push(name);
    E.doc = { ...d, parts: got.parts, blocks: { ...d.blocks, [name]: block(raw, { ...made, title, scale: own ?? scale, letters: E.dimStyle.h * E.dimStyle.all, ...(letter ? { letter } : {}), ...(parent !== undefined ? { parent: names[parent] } : {}) }, d.units.unit, partNames(got.parts)) } };
    out.push(E.add({ t: "insert", name, at: at(i), scale: 1, rot: 0, flip: false }, { layer: "0", color: null, ltype: null, lw: null }) as Insert);
  });
  E.doc = dress(E.doc); return out;
}
/** The views at full size on a scrap of paper, to see what they would need. */
export function trial(doc: Doc, got: Answer, cells: Cell[], scale = 1): { E: Engine; views: Insert[]; needs: Needs } { const E = new Engine({ ...blank(), units: doc.units, std: doc.std, dims: doc.dims, dim: doc.dim }), views = put(E, got, cells, scale, (i) => [i * 1e5, 0]); return { E, views, needs: needs(E.doc, viewsOf(E.doc)) }; }

// ---- Which views ----

const unhid = (s: Spec): Spec => ({ ...s, hidden: true });
const names3 = (s: Spec) => { const to = cross3(s.right, s.up); return Object.keys(FACES).find((n) => cross3(...FACES[n]).every((x, i) => Math.abs(x - to[i]) < 1e-9)) ?? "View"; };
/** Nothing but the outline of a box: it says only how wide and how high the part is. */
const dull = (raw: Raw) => !raw.holes.length && raw.lines.every((l) => { if (l.c !== "v") return true; if (l.k !== "l") return false; const [a, b, c, d] = l.d, x = raw.box, on = (p: number, q: number, lo: number, hi: number) => Math.abs(p - q) < 0.01 && (Math.abs(p - lo) < 0.01 || Math.abs(p - hi) < 0.01); return on(a, c, x[0], x[2]) || on(b, d, x[1], x[3]); });
/** A part turned on a lathe: seen along one axis its outline is one circle, with nothing outside it. */
export function turned(got: Answer): 0 | 1 | 2 | null {
  // Front looks along Y, Top along Z, the side along X.
  for (const [i, axis] of [[1, 2], [2, 0], [0, 1]] as const) { const r = got.views[i], b = r.box, w = b[2] - b[0], h = b[3] - b[1], c: P = [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2]; if (Math.abs(w - h) > 0.01 * w || w < 0.1) continue; let round = 0; for (const l of r.lines) if (l.c === "v" && l.k === "a" && Math.abs(l.d[2] - w / 2) < 0.005 * w && Math.hypot(l.d[0] - c[0], l.d[1] - c[1]) < 0.005 * w) round += Math.abs(l.d[4]); if (round > G.TAU * 0.98) return axis; }
  return null;
}
const hidden = (n: Needs) => n.places.flat().filter((p) => p.hidden);
const about = (v: Raw, spec: Spec): View => ({ spec, k: 1, scale: 1, box: v.box, pins: v.pins.map((p) => [p.n, p.p]), holes: v.holes }) as unknown as View;
/** A cut straight through a view at one place. `tall` cuts from bottom to top. */
export function through(cell: Cell, parent: number, tall: boolean, at: number, s: 1 | -1): Omit<Cell, "raw"> {
  const d: P = tall ? [0, 1] : [1, 0], f = facing(cell.spec, d, s), n: P = [d[1], -d[0]], v = about(cell.raw, cell.spec), b = cell.raw.box, i = tall ? 1 : 0, lo = b[i], hi = b[i + 2], off = tall ? at : -at, y = s * off, point = (x: number): P => (tall ? [at, x] : [x, at]);
  const hold = heldAt(v, (p) => Math.abs(G.dot(p, n) - off), 0.01).filter((q) => middle(q.pin)).map((q) => ({ ...q, v: [0, 1] }));
  return { spec: { right: f.right, up: f.up, hidden: false, tangent: true, centre: true, cut: { along: f.along, line: [[lo, y], [hi, y]] }, ...(cell.spec.without ? { without: cell.spec.without } : {}) }, title: "Section", kind: "section", parent, path: [point(lo), point(hi)], look: f.look, ...(hold.length ? { hold } : {}) };
}

export type Choice = { cells: Cell[]; got: Answer; turned: boolean };
/** Chooses the views of one part. */
export function* choose(doc: Doc, ask: Ask6, without: string[]): Go<Choice> {
  const third = stdOf(doc).angle === 3, omit = without.length ? { without } : {}, W: P[] = third ? [[1, 0], [0, 1]] : [[1, 0], [0, -1]], face = (n: string): Spec => ({ ...plain(...FACES[n]), ...omit }), front = face("Front"), iso: Spec = { ...plain(...FACES.Isometric, false), centre: false, ...omit };
  // Always the same three first, so that a turned part is known by its circle.
  const look = yield* ask([front, face("Top"), face(third ? "Right" : "Left"), iso]), axis = turned(look), three = look.views, isoCell: Cell = { spec: iso, title: "Isometric", kind: "iso", raw: three[3] };
  if (axis !== null) {
    const a = [0, 0, 0] as V3, u = [0, 0, 0] as V3; a[axis] = 1; u[axis === 2 ? 1 : 2] = 1; const both = (): [Spec, Spec] => { const m: Spec = { ...plain(a, u), ...omit }; return [m, { ...beside(m, [1, 0], third ? 3 : 1).spec, ...omit }]; }; let [main, end] = both(), m2 = yield* ask([main, end]);
    // Turned so that the cut goes through a hole of the ring, if there is one.
    const on = (i: 0 | 1) => { const r = m2.views[1], c = (r.box[i] + r.box[i + 2]) / 2; return r.holes.some((h) => Math.abs(h.at[i] - c) < 0.02 && Math.abs(h.at[1 - i] - (r.box[1 - i] + r.box[3 - i]) / 2) > 0.02); }; if (!on(0) && on(1)) { const k = u.indexOf(1), o = 3 - k - axis; u[k] = 0; u[o] = 1; [main, end] = both(); m2 = yield* ask([main, end]); } const [rm, re] = m2.views;
    const E: Cell = { spec: end, title: names3(end), kind: "plain", raw: re, col: 1, row: 0 }, M: Cell = { spec: main, title: names3(main), kind: "plain", raw: rm, col: 0, row: 0 }, b = re.box, mid: P = [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2], bored = rm.lines.some((l) => l.c === "h" && l.k === "l" && Math.abs(l.d[1] - l.d[3]) < 1e-3);
    let cells = [M, E]; if (bored) { const cut = through(E, 0, true, mid[0], third ? -1 : 1), g = yield* ask([cut.spec]), S: Cell = { ...cut, raw: g.views[0], col: 0, row: 0 }; cells = [E, S]; const whole = trial(doc, m2, [M, E]).needs, cutOne = trial(doc, m2, cells).needs; if (whole.places.flat().filter((p) => !p.hidden && !cutOne.places[p.axis].some((q) => !q.hidden && Math.abs(q.at - p.at) < 0.02)).length) cells = [E, S, { ...M, col: undefined, row: undefined }]; }
    else cells = yield* more(doc, ask, m2, cells, third, omit); if (dull(re) && !bored) cells = [M]; return { cells: [...cells, isoCell], got: m2, turned: true };
  }
  const F: Cell = { spec: front, title: "Front", kind: "plain", raw: three[0], col: 0, row: 0 }, T: Cell = { spec: face("Top"), title: "Top", kind: "plain", raw: three[1], col: W[1][0], row: W[1][1] }, S: Cell = { spec: face(third ? "Right" : "Left"), title: third ? "Right" : "Left", kind: "plain", raw: three[2], col: 1, row: 0 };
  let cells = yield* more(doc, ask, look, [F, T, S], third, omit);
  // A cut that looks the same way as the front and shows as much of it takes its place.
  const same = (a: V3, b: V3) => a.every((x, i) => Math.abs(x - b[i]) < 1e-9), cut = cells.find((c) => c.kind === "section" && c.parent === 1 && same(c.spec.right, F.spec.right) && same(c.spec.up, F.spec.up)); if (cut && !F.raw.holes.length && !cells.some((c) => c.parent === 0)) { const old = cells, rest = [T, { ...cut, col: 0, row: 0, parent: 0 }, ...old.filter((c) => c !== F && c !== T && c !== cut).map((c) => (c.parent === undefined ? c : { ...c, parent: -1 - c.parent }))]; const next = rest.map((c) => (c.parent !== undefined && c.parent < 0 ? { ...c, parent: rest.indexOf(old[-1 - c.parent]) } : c)), was = trial(doc, look, old).needs, is = trial(doc, look, next).needs; if (is.notes.length >= was.notes.length && is.places.every((l, i) => l.filter((p) => !p.hidden).length >= was.places[i].filter((p) => !p.hidden).length) && next.every((c, i) => c.parent === undefined || c.parent < i)) cells = next; }
  // A view that is only a rectangle is left out, as long as two are left and nothing is lost with it.
  for (const c of [S, T, F]) { if (!cells.includes(c) || !dull(c.raw) || cells.filter((x) => x.col !== undefined).length < 3 || cells.some((x) => x.parent === cells.indexOf(c))) continue; const rest = cells.filter((x) => x !== c), was = trial(doc, look, cells).needs, is = trial(doc, look, rest).needs; if (c === F || hidden(is).length > hidden(was).length || is.places.some((l, i) => l.length < was.places[i].length) || is.notes.length < was.notes.length) continue; const at = (i?: number) => (i === undefined ? undefined : rest.indexOf(cells[i])); cells = rest.map((x) => (x.parent === undefined ? x : { ...x, parent: at(x.parent) })); }
  return { cells: [...cells, isoCell], got: look, turned: false };
}
/** Adds the far side or a cut where something would otherwise only be seen as hidden lines. */
function* more(doc: Doc, ask: Ask6, got: Answer, start: Cell[], third: boolean, omit: Partial<Spec>): Go<Cell[]> {
  let cells = start; const base = cells.length, n0 = trial(doc, got, cells).needs, opposite = (c: Cell): Omit<Cell, "raw"> => { const spec: Spec = c.col === 0 && c.row === 0 ? { ...unhid({ ...c.spec, right: c.spec.right.map((x) => -x + 0) as V3 }), ...omit } : { ...beside(cells[0].spec, [-c.col!, -c.row!], third ? 3 : 1).spec, ...omit }; return { spec, title: names3(spec), kind: "plain", col: c.col === 0 && c.row === 0 ? 2 : -c.col!, row: -c.row! + 0 }; };
  // Holes that open only on the far side want that side shown.
  const far = cells.filter((c) => c.raw.holes.some((h) => h.far)).map(opposite), special = cells.some((c) => c.raw.holes.some((h) => h.bore || h.sink)); if (far.length) { const g = yield* ask(far.map((f) => f.spec)); cells = [...cells, ...far.map((f, i): Cell => ({ ...f, raw: g.views[i] }))]; }
  if (!hidden(n0).length && !special) return cells;
  const cuts: Omit<Cell, "raw">[] = []; for (let i = 0; i < base; i++) {
    const c = cells[i], b = c.raw.box, holes = [...c.raw.holes].sort((p, q) => Number(!!q.bore || !!q.sink) - Number(!!p.bore || !!p.sink) || q.d - p.d), h = holes[0]?.at;
    const below = c.title === "Bottom" ? -1 : 1; if (c.title === "Top" || c.title === "Bottom") cuts.push(through(c, i, false, h?.[1] ?? (b[1] + b[3]) / 2, below)); else cuts.push(through(c, i, true, h?.[0] ?? (b[0] + b[2]) / 2, third ? 1 : -1));
    if (h) { const w = (b[0] + b[2]) / 2, z = (b[1] + b[3]) / 2; if (c.title === "Top" && Math.abs(h[1] - z) > 0.5) cuts.push(through(c, i, false, z, below)); if (c.title !== "Top" && Math.abs(h[0] - w) > 0.5) cuts.push(through(c, i, true, w, third ? 1 : -1)); }
  }
  const tries = [...cuts, ...cells.slice(0, base).map(opposite).filter((o) => !cells.some((c) => c.title === o.title))], g = yield* ask(tries.map((t) => t.spec));
  // Each in turn for what it brings to light, until it brings nothing.
  const left = tries.map((t, i): Cell => ({ ...t, raw: g.views[i] })).filter((c) => !c.raw.error); let now = hidden(trial(doc, got, cells).needs).length, cutThrough = !special;
  for (let k = 0; k < 3 && (now || !cutThrough); k++) {
    let best: Cell | null = null, most = 0; for (const c of left) { const l = hidden(trial(doc, got, [...cells, c]).needs).length, p = c.parent !== undefined ? cells[c.parent] : null, hits = p && !cutThrough ? new Set(p.raw.holes.filter((h) => (h.bore || h.sink) && Math.abs(c.path![0][0] === c.path![1][0] ? h.at[0] - c.path![0][0] : h.at[1] - c.path![0][1]) < 0.02).map((h) => `${h.d}`)).size : 0, x = now - l + hits * 1.5 + (c.kind === "section" ? 0.5 : 0); if ((now - l > 0 || hits) && x > most) { most = x; best = c; } }
    if (!best) break; cells = [...cells, best]; left.splice(left.indexOf(best), 1); if (best.kind === "section") cutThrough = true; now = hidden(trial(doc, got, cells).needs).length;
  }
  return cells;
}

// ---- Paper, scale and places ----

const USUAL_IN = [10, 5, 4, 2, 1, 1 / 2, 1 / 4, 1 / 8, 1 / 16, 1 / 32, 1 / 64, 1 / 128];
export const usual = (inch: boolean) => (inch ? USUAL_IN : SCALES.filter((s) => s <= 20));
export type Fit = { paper: string; scale: number; iso: number; /** Where the model's origin of each view goes on the paper, in millimetres. */ at: P[]; cells: Cell[] };
/** How tall letters stand on a paper, in millimetres: ISO 3098 sizes, or an eighth of an inch. */
export const lettering = (paper: string, inch: boolean) => (inch ? 3.175 : paper === "A4" || paper === "A5" ? 2.5 : 3.5);
const roomOf = (paper: string, doc: Doc) => room({ paper, portrait: false, block: true, title: {}, ports: [], own: doc.sheets.at(-1)?.own ?? doc.firm?.own } as unknown as Sheet, doc);
/** The first paper on which everything has room at a scale that can be read. */
export function fit(doc: Doc, got: Answer, cells: Cell[], want: { paper?: string; scale?: number; steer: Steer; /** Other things that need room, in millimetres. */ also?: P[]; /** Room for item numbers round each view, in letter heights. */ round?: number }): Fit {
  const inch = doc.units.unit === "in" || doc.units.unit === "ft", papers = want.paper ? [want.paper] : inch ? ["Letter", "Tabloid", "ANSI C", "ANSI D"] : ["A4", "A3", "A2", "A1", "A0"], t = trial(doc, got, cells), lack = compare(t.needs, given(t.E.doc, t.needs.views)), load = share(t.needs, lack, want.steer);
  const M = t.views.map((e) => { const s = t.needs.views.find((v) => v.e.id === e.id); const m: number[] = s ? margins(t.E, load, s) : [1.5, 5.5, 1.5, 1.5]; return m.map((x) => x + (want.round ?? 0)); }), big = Math.max(...cells.filter((c) => c.kind !== "iso").flatMap((c) => [c.raw.box[2] - c.raw.box[0], c.raw.box[3] - c.raw.box[1]]));
  const boxes = (want.also ?? []).map((q): Cell => ({ spec: cells[0].spec, title: "", kind: "detail", raw: { box: [0, 0, q[0], q[1]] } as Raw, scale: 1 })), put2 = [...cells, ...boxes], M2 = [...M, ...boxes.map(() => [0, 0, 0, 0])]; let last: Fit | null = null;
  for (const paper of papers) {
    const h = lettering(paper, inch), R = roomOf(paper, doc), W = R[2] - R[0], H = R[3] - R[1], scales = want.scale ? [want.scale] : usual(inch).filter((s) => s <= 1 || big * s <= W * 0.42);
    for (const s of scales) {
      const down = usual(inch).filter((x) => x <= s), isos = down.slice(0, 3); let ok: Fit | null = null; for (const iso of isos) { const at = lay(put2, M2, s, iso, h, W, H); if (at) { ok = { paper, scale: s, iso, at: at.map((p) => G.add(p, [R[0], R[1]])), cells: cells.map((c) => (c.kind === "iso" ? { ...c, scale: iso } : c)) }; break; } }
      if (!ok) continue; if (!last || ok.scale > last.scale) last = ok; if (want.scale || want.paper || big * s >= Math.min(52, W * 0.18) || s >= 5) return ok; break;
    }
  }
  if (last) return last; throw new Error(`The views do not fit on ${want.paper ?? papers.at(-1)}${want.scale ? " at that scale" : ""}. Choose ${want.scale ? "a smaller scale" : "larger paper"}.`);
}
/** Lines the views up and packs the loose ones beside or below them. Nothing when they do not fit. */
function lay(cells: Cell[], M: readonly (readonly number[])[], s: number, iso: number, h: number, W: number, H: number): P[] | null {
  const GAP = 6, box = cells.map((c, i) => { const k = c.kind === "iso" ? iso : (c.scale ?? s), b = c.raw.box; return [b[0] * k - M[i][0] * h, b[1] * k - M[i][1] * h, b[2] * k + M[i][2] * h, b[3] * k + M[i][3] * h]; }), fixed = cells.map((_, i) => i).filter((i) => cells[i].col !== undefined);
  const cols = [...new Set(fixed.map((i) => cells[i].col!))].sort((a, b) => a - b), rows = [...new Set(fixed.map((i) => cells[i].row!))].sort((a, b) => a - b), I = cells.findIndex((c) => c.kind === "iso"), corner = I >= 0 && rows.length > 1 ? rows.find((r) => r !== 0) : undefined, all = corner !== undefined && !cols.includes(1) ? [...cols, 1].sort((a, b) => a - b) : cols;
  const tryIt = (inCorner: boolean, right: boolean): P[] | null => {
    const C = inCorner ? all : cols, wide = C.map((c) => { const l = fixed.filter((i) => cells[i].col === c).map((i) => box[i]); return [Math.min(0, ...l.map((b) => b[0])), Math.max(...(l.length ? l.map((b) => b[2]) : [0]))].map((x, k) => (l.length ? (k ? Math.max(...l.map((b) => b[2])) : Math.min(...l.map((b) => b[0]))) : x)); }), tall = rows.map((r) => { const l = fixed.filter((i) => cells[i].row === r).map((i) => box[i]); return [Math.min(...l.map((b) => b[1])), Math.max(...l.map((b) => b[3]))]; });
    const cw = wide.map((w) => w[1] - w[0]), rh = tall.map((w) => w[1] - w[0]); let k = -1, q = -1; if (inCorner) { if (cells.some((c) => c.col === 1 && c.row === corner)) return null; k = C.indexOf(1); q = rows.indexOf(corner!); const b = box[I]; cw[k] = Math.max(cw[k], b[2] - b[0]); rh[q] = Math.max(rh[q], b[3] - b[1]); }
    const sum = (l: number[]) => l.reduce((a, b) => a + b, 0) + GAP * (l.length - 1), gw = sum(cw), gh = sum(rh), rest = cells.map((_, i) => i).filter((i) => cells[i].col === undefined && !(inCorner && i === I)), size = rest.map((i) => [box[i][2] - box[i][0], box[i][3] - box[i][1]]);
    // The loose ones in lines beside the others, or under them.
    const long = right ? H : W, lines: { list: number[]; run: number; deep: number }[] = []; rest.forEach((_, j) => { const run = size[j][right ? 1 : 0], deep = size[j][right ? 0 : 1]; if (run > long) { lines.push({ list: [j], run: Infinity, deep }); return; } const l = lines.at(-1); if (l && l.run + GAP + run <= long) { l.list.push(j); l.run += GAP + run; l.deep = Math.max(l.deep, deep); } else lines.push({ list: [j], run, deep }); });
    if (lines.some((l) => l.run === Infinity)) return null; const extra = lines.reduce((n, l) => n + l.deep + GAP, 0), tw = right ? gw + extra : Math.max(gw, ...lines.map((l) => l.run)), th = right ? Math.max(gh, ...lines.map((l) => l.run)) : gh + extra; if (tw > W + 1e-6 || th > H + 1e-6) return null;
    // What room is left goes between them, though not so much that they drift apart.
    const gx = Math.min(22, (W - tw) / (C.length + (right ? lines.length : 0) + 1)), gy = Math.min(22, (H - th) / (rows.length + (right ? 0 : lines.length) + 1)), out: P[] = cells.map(() => [0, 0]), fullW = tw + gx * (C.length - 1 + (right ? lines.length : 0)), fullH = th + gy * (rows.length - 1 + (right ? 0 : lines.length)), x0 = (W - fullW) / 2, y0 = (H - fullH) / 2, under = right ? 0 : extra + gy * lines.length;
    const X: number[] = [], Y: number[] = []; let x = x0 + (right ? 0 : (tw - gw) / 2), y = y0 + under + (right ? (th - gh) / 2 : 0); cw.forEach((w) => { X.push(x); x += w + GAP + gx; }); rh.forEach((w) => { Y.push(y); y += w + GAP + gy; });
    for (const i of fixed) { const a = C.indexOf(cells[i].col!), b = rows.indexOf(cells[i].row!); out[i] = [X[a] + (cw[a] - (wide[a][1] - wide[a][0])) / 2 - wide[a][0], Y[b] + (rh[b] - (tall[b][1] - tall[b][0])) / 2 - tall[b][0]]; }
    if (inCorner) out[I] = [X[k] + (cw[k] - box[I][2] + box[I][0]) / 2 - box[I][0], Y[q] + (rh[q] - box[I][3] + box[I][1]) / 2 - box[I][1]];
    let off = right ? x - gx * 0 : y0 + under; for (const l of lines) { const slack = ((right ? fullH : fullW) - l.run) / (l.list.length + 1); let p = (right ? y0 + fullH : x0) + (right ? -slack : slack); if (!right) off -= l.deep + GAP + gy; for (const j of l.list) { const i = rest[j], b = box[i], [w, t] = size[j]; if (right) { out[i] = [off + (l.deep - w) / 2 - b[0], p - t - b[1]]; p -= t + GAP + slack; } else { out[i] = [p - b[0], off + (l.deep - t) / 2 + GAP / 2 - b[1]]; p += w + GAP + slack; } } if (right) off += l.deep + GAP + gx; }
    return out;
  };
  return (corner !== undefined ? tryIt(true, true) ?? tryIt(true, false) : null) ?? tryIt(false, true) ?? tryIt(false, false);
}
