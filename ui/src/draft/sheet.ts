/** Sheets of paper: a border, a title block and windows onto the drawing, each at its own scale. Paper is in millimetres. */
import { UNIT_MM, type Doc } from "./commands.ts";
import { readGeneral, sayGeneral } from "./fits.ts";
import * as G from "./geom.ts";
import type { P } from "./geom.ts";
import { mass, stdOf } from "./tables.ts";
import type { Logo } from "./template.ts";

/** A window onto the drawing: its lower left corner and size on paper, the point of the drawing at its middle, and paper mm for one drawing unit. */
export type Port = { x: number; y: number; w: number; h: number; at: P; k: number };
export type Sheet = { name: string; paper: string; portrait: boolean; block: boolean; title: Record<string, string>; ports: Port[]; /** A symbol of the drawing in place of the usual title block. */ own?: string; /** The part of the model it shows, and what MAKEDRAWING put on it. */ part?: string; made?: number[]; revs?: { rev: string; text: string; by: string; date: string }[] };
export const PAPERS: Record<string, [number, number]> = { A4: [297, 210], A3: [420, 297], A2: [594, 420], A1: [841, 594], A0: [1189, 841], A5: [210, 148], Letter: [279.4, 215.9], Legal: [355.6, 215.9], Tabloid: [431.8, 279.4], "ANSI C": [558.8, 431.8], "ANSI D": [863.6, 558.8], "ARCH D": [914.4, 609.6] };
/** Today where the person is, not in Greenwich. */
export const today = (d = new Date()) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
export const FIELDS = ["Title", "Company", "Drawn by", "Checked by", "Date", "Material", "Weight", "Finish", "Number", "Revision"];
/** Usual scales, as paper over real size. */
export const SCALES = [100, 50, 20, 10, 5, 2, 1, 1 / 2, 1 / 5, 1 / 10, 1 / 20, 1 / 25, 1 / 50, 1 / 75, 1 / 100, 1 / 200, 1 / 250, 1 / 500, 1 / 1000, 1 / 2000, 1 / 5000];
export const sayScale = (s: number) => (s >= 1 ? `${G.fmt(s, 3)}:1` : `1:${G.fmt(1 / s, 3)}`);
export const EDGE = 10;
export const size = (s: { paper: string; portrait: boolean }): P => { const [w, h] = PAPERS[s.paper] ?? PAPERS.A4; return s.portrait ? [h, w] : [w, h]; };
/** What a sheet can fill in by itself, or has a field for. */
export function valueOf(s: Sheet, doc: Doc, name: string): string | undefined {
  const k = name.trim().toLowerCase().replace(/[_-]/g, " "), n = doc.sheets.indexOf(s) + 1, typed = Object.entries(s.title).find(([f]) => f.toLowerCase() === k)?.[1], row = s.part !== undefined ? doc.parts?.find((p) => p.name === s.part) : undefined; if (typed) return typed;
  if (k === "scale") return sheetScale(s, doc); if (k === "size" || k === "paper") return s.paper; if (k === "sheet") return `${n || 1} of ${Math.max(1, doc.sheets.length)}`; if (k === "units") return doc.units.unit; if (k === "general tolerance" || k === "tolerances") { const g = stdOf(doc).general; try { return g ? sayGeneral(readGeneral(g), doc.units.unit) : ""; } catch { return g; } }
  // Read off the model, so that they change with it.
  if (k === "material" && row) return row.material || "not set"; if ((k === "weight" || k === "mass") && (row || (s.made && s.part === undefined && doc.parts?.length))) { const l = row ? [{ ...row, quantity: 1 }] : doc.parts!, all = l.reduce((a, p) => a + (p.grams ?? 0) * p.quantity, 0); return l.some((p) => p.grams === null) ? "not known" : doc.units.unit === "in" || doc.units.unit === "ft" ? `${G.fmt(all / 453.59237, 3)} lb` : mass(all); }
  return FIELDS.some((f) => f.toLowerCase() === k) || k === "mass" ? "" : undefined;
}
/** The blanks of a symbol that a sheet knows how to fill. */
export const tagsOf = (doc: Doc, name: string): string[] => { const s: Sheet = { name: "", paper: "A4", portrait: false, block: true, title: {}, ports: [] }; return (doc.blocks[name]?.ents ?? []).flatMap((e) => (e.t === "text" && e.tag && (e.tag.toLowerCase() === "logo" || valueOf(s, doc, e.tag) !== undefined) ? [e.tag] : [])); };
/** The size of a sheet's own title block on paper; it is drawn full size, as it should print. */
function ownBox(s: Sheet, doc?: Doc): G.Box | null { const b = s.own ? doc?.blocks[s.own] : undefined; if (!b) return null; const u = UNIT_MM[doc!.units.unit], l = b.ents.map((e) => G.bounds(e.t === "text" ? { ...e, text: "" } : e, doc!.blocks, doc)).filter((x) => x[0] <= x[2]); return l.length ? (l.reduce((a, x): G.Box => [Math.min(a[0], x[0]), Math.min(a[1], x[1]), Math.max(a[2], x[2]), Math.max(a[3], x[3])]).map((n) => n * u) as G.Box) : null; }
const BLOCK_H = 36, blockW = (s: Sheet) => Math.min(180, size(s)[0] - 2 * EDGE);
/** Where a view may go: inside the border, above the title block. */
export function room(s: Sheet, doc?: Doc): G.Box { const [W, H] = size(s), own = ownBox(s, doc); return [EDGE + 4, EDGE + 4 + (s.block ? (own ? Math.max(own[3] - own[1], doc?.std ? BLOCK_H : 0) : BLOCK_H) : 0), W - EDGE - 4, H - EDGE - 4]; }
/** A view showing all of a box of the drawing at the largest usual scale that fits. */
export function portFor(doc: Doc, on: G.Box, show: G.Box | null): Port {
  const w = on[2] - on[0], h = on[3] - on[1], mm = UNIT_MM[doc.units.unit], b = show ?? [0, 0, 100 / mm, 100 / mm], fit = Math.min((w * 0.94) / Math.max(1e-6, (b[2] - b[0]) * mm), (h * 0.94) / Math.max(1e-6, (b[3] - b[1]) * mm));
  return { x: on[0], y: on[1], w, h, at: [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2], k: (SCALES.find((s) => s <= fit + 1e-9) ?? fit) * mm };
}
export function newSheet(doc: Doc, show: G.Box | null): Sheet {
  let n = doc.sheets.length + 1; while (doc.sheets.some((s) => s.name === `Sheet ${n}`)) n++;
  const like = doc.sheets.at(-1), s: Sheet = { name: `Sheet ${n}`, paper: like?.paper ?? "A3", portrait: like?.portrait ?? false, block: like?.block ?? true, title: { ...(like?.title ?? { Title: "Drawing", Date: today() }) }, ports: [] };
  if (!like && doc.firm) { s.title = { ...s.title, ...doc.firm.title }; s.block = doc.firm.block; s.paper = doc.firm.paper; } const own = like ? like.own : doc.firm?.own; if (own) s.own = own; s.ports = [portFor(doc, room(s, doc), show)]; return s;
}
export const toPaper = (v: Port, p: P): P => [v.x + v.w / 2 + (p[0] - v.at[0]) * v.k, v.y + v.h / 2 + (p[1] - v.at[1]) * v.k];
export const toModel = (v: Port, p: P): P => [v.at[0] + (p[0] - v.x - v.w / 2) / v.k, v.at[1] + (p[1] - v.y - v.h / 2) / v.k];
export const portBox = (v: Port): G.Box => [v.x, v.y, v.x + v.w, v.y + v.h];
/** The views of the model a sheet shows, each with its real scale on the paper: the scale it is drawn at times that of the window. */
export function shownViews(s: Sheet, doc: Doc): { name: string; scale: number; detail: boolean; iso: boolean }[] {
  return s.ports.flatMap((p) => doc.ents.flatMap((e) => {
    const b = e.t === "insert" ? doc.blocks[e.name] : undefined, v = b?.view; if (e.t !== "insert" || !b || !v) return [];
    const [x, y] = toPaper(p, G.go(G.placed(e, b.base), [(v.box[0] + v.box[2]) / 2, (v.box[1] + v.box[3]) / 2])), w = portBox(p); return x < w[0] || x > w[2] || y < w[1] || y > w[3] ? [] : [{ name: e.name, scale: +(v.k * e.scale * p.k).toPrecision(6), detail: v.kind === "detail", iso: v.kind === "iso" }];
  }));
}
/** The scale for the title block. Details and views of the whole say their own. */
export function sheetScale(s: Sheet, doc: Doc): string {
  const l = shownViews(s, doc), flat = l.filter((v) => !v.detail), main = flat.some((v) => !v.iso) ? flat.filter((v) => !v.iso) : flat, all = [...new Set(l.length ? (main.length ? main : l).map((v) => sayScale(v.scale)) : s.ports.map((p) => sayScale(p.k / UNIT_MM[doc.units.unit])))]; return all.length > 1 ? "As shown" : (all[0] ?? "");
}
/** The border and title block. Thick lines come first. */
export function frame(s: Sheet, doc: Doc): { thick: P[][]; thin: P[][]; words: G.Words[]; /** Pictures, by their lower left corner and size. */ images: { at: P; w: number; h: number; logo: Logo }[] } {
  const [W, H] = size(s), ring = (a: number, b: number, c: number, d: number): P[] => [[a, b], [c, b], [c, d], [a, d], [a, b]], out = { thick: [ring(EDGE, EDGE, W - EDGE, H - EDGE)], thin: [] as P[][], words: [] as G.Words[], images: [] as ReturnType<typeof frame>["images"] };
  const say = (text: string, x: number, y: number, h: number, room = Infinity) => { if (text) out.words.push({ at: [x, y], h: Math.min(h, room / Math.max(1, text.length) / 0.78), rot: 0, text }); };
  // Revisions, top right, the oldest first.
  if (s.revs?.length) {
    const cols = [14, 78, 26, 22], x1 = W - EDGE, x0 = x1 - cols.reduce((a, b) => a + b, 0), top = H - EDGE, rows = [["Rev", "Change", "Approved", "Date"], ...s.revs.map((r) => [r.rev, r.text, r.by, r.date])]; out.thick.push(ring(x0, top - rows.length * 6, x1, top));
    rows.forEach((r, i) => { const y = top - (i + 1) * 6; if (i) out.thin.push([[x0, y + 6], [x1, y + 6]]); let x = x0; r.forEach((t, k) => { say(t, x + 1.5, y + 2, i ? 2.4 : 1.8, cols[k] - 3); x += cols[k]; if (k < 3 && !i) out.thin.push([[x, top], [x, top - rows.length * 6]]); }); });
  }
  if (doc.std) notes(s, doc, ring, out, say);
  if (!s.block) return out;
  const mine = ownBox(s, doc), into = (x: number, y: number, w: number, h: number) => { const l = doc.logo; if (!l) return; const k = Math.min(w / l.w, h / l.h); out.images.push({ at: [x + (w - l.w * k) / 2, y + (h - l.h * k) / 2], w: l.w * k, h: l.h * k, logo: l }); };
  if (mine) {
    const u = UNIT_MM[doc.units.unit], b = doc.blocks[s.own!], attrs: Record<string, string> = {}, move: P = [W - EDGE - mine[2], EDGE - mine[1]], at = (p: P) => G.add(G.mul(p, u), move); for (const e of b.ents) if (e.t === "text" && e.tag) attrs[e.tag] = e.tag.toLowerCase() === "logo" ? "" : (valueOf(s, doc, e.tag) ?? e.text);
    for (const e of b.ents) if (e.t === "text" && e.tag?.toLowerCase() === "logo") { const [x, y] = at(e.at); into(x, y, (e.w ?? e.h * 6) * u, e.h * u); }
    for (const d of G.draw({ t: "insert", name: s.own!, at: b.base, scale: 1, rot: 0, flip: false, attrs, id: 0, layer: "0", color: null, ltype: null, lw: null }, doc.blocks, 0.02, doc)) { const wide = (d.ent.lw ?? doc.layers.find((l) => l.name === d.ent.layer)?.lw ?? 0.25) >= 0.35; for (const l of [...d.lines, ...d.fills.map((f) => [...f, f[0]])]) if (l.length > 1) (wide ? out.thick : out.thin).push(l.map(at)); for (const t of G.wordsOf(d)) out.words.push({ ...t, at: at(t.at), h: t.h * u }); }
    return out;
  }
  const w = blockW(s), x0 = W - EDGE - w, y0 = EDGE, n = doc.sheets.indexOf(s) + 1;
  out.thick.push(ring(x0, y0, x0 + w, y0 + BLOCK_H));
  const v = (n: string) => valueOf(s, doc, n) ?? "";
  const rows: [number, [string, string, number][]][] = [
    [12, [["Title", v("Title"), 0.6], ["Company", v("Company"), 0.4]]],
    [8, [["Drawn by", v("Drawn by"), 0.3], ["Checked by", v("Checked by"), 0.3], ["Date", v("Date"), 0.2], ["Weight", v("Weight"), 0.2]]],
    [8, [["Material", v("Material"), 0.6], ["Finish", v("Finish"), 0.4]]],
    [8, [["Number", v("Number"), 0.36], ["Revision", v("Revision"), 0.14], ["Scale", v("Scale"), 0.18], ["Size", s.paper, 0.14], ["Sheet", v("Sheet"), 0.18]]],
  ];
  let y = y0 + BLOCK_H;
  for (const [h, cells] of rows) {
    y -= h; let x = x0; if (y > y0) out.thin.push([[x0, y], [x0 + w, y]]);
    for (const [name, value, part] of cells) {
      const full = part * w, pic = name === "Company" && doc.logo ? Math.min(full * 0.45, ((h - 2) * doc.logo.w) / doc.logo.h) : 0, cw = full - pic - (pic ? 1.5 : 0); if (pic) into(x + full - pic - 1.5, y + 1, pic, h - 2); if (x > x0) out.thin.push([[x, y], [x, y + h]]);
      out.words.push({ at: [x + 1.5, y + h - 2.6], h: 1.6, rot: 0, text: name });
      const big = Math.min(name === "Title" ? 5 : 2.6, (cw - 3) / Math.max(1, value.length) / 0.78); if (value) out.words.push({ at: [x + 1.5, y + (h > 10 ? 2.4 : 1.5)], h: big, rot: 0, text: value });
      x += full;
    }
  }
  return out;
}
/** Which rules the drawing follows, how its views are laid out, and the tolerance for what has none: beside the title block, or over it on narrow paper. */
function notes(s: Sheet, doc: Doc, ring: (a: number, b: number, c: number, d: number) => P[], out: ReturnType<typeof frame>, say: (t: string, x: number, y: number, h: number, room?: number) => void) {
  const d = doc.std!, W = size(s)[0], own = ownBox(s, doc), w = s.block ? (own ? own[2] - own[0] : blockW(s)) : 0, free = W - 2 * EDGE - w, beside = free >= 60, cw = beside ? (free < 110 ? free : 92) : Math.min(180, W - 2 * EDGE), x1 = beside ? W - EDGE - w : W - EDGE, x0 = x1 - cw, h = beside ? BLOCK_H : 22, y0 = beside || !s.block ? EDGE : EDGE + (own ? own[3] - own[1] : BLOCK_H), top = y0 + h, wide = cw - 32; out.thick.push(ring(x0, y0, x1, top));
  say("Unless otherwise stated", x0 + 1.5, top - 3.6, 1.8, wide); say(`Sizes in ${{ mm: "millimetres", cm: "centimetres", m: "metres", in: "inches", ft: "feet" }[doc.units.unit]}`, x0 + 1.5, top - 8, 2.2, wide);
  let general = d.general ? d.general : ""; try { if (general) general = sayGeneral(readGeneral(general), doc.units.unit); } catch { /* said as it is */ } say(general ? `Tolerances ${general}` : "No general tolerance", x0 + 1.5, top - 13, 2.2, wide); say(`Geometric tolerances to ${d.rules === "asme" ? "ASME Y14.5" : "ISO 1101"}`, x0 + 1.5, top - 18, 2.2, wide);
  // The truncated cone, narrow end left, and that end seen from the left: beside it in the third angle, beyond it in the first.
  const cx = x1 - 15, cy = y0 + h / 2 + 1.5, side = d.angle === 3 ? 1 : -1, round = (r: number): P[] => Array.from({ length: 49 }, (_, i) => G.polar([cx - side * 7, cy], (i * G.TAU) / 48, r)), [a, b] = side > 0 ? [cx + 1, cx + 11] : [cx - 11, cx - 1]; out.thin.push(round(2), round(4), [[a, cy - 2], [a, cy + 2], [b, cy + 4], [b, cy - 4], [a, cy - 2]], [[cx - 13, cy], [cx + 13, cy]], [[cx - side * 7, cy - 5.5], [cx - side * 7, cy + 5.5]]);
  say(d.angle === 3 ? "Third angle" : "First angle", cx - 7, y0 + 1.8, 1.8);
}
