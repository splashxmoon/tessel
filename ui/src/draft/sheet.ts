/** Sheets of paper: a border, a title block and windows onto the drawing, each at its own scale. Paper is in millimetres. */
import { UNIT_MM, type Doc } from "./commands.ts";
import { readGeneral, sayGeneral } from "./fits.ts";
import * as G from "./geom.ts";
import type { P } from "./geom.ts";

/** A window onto the drawing: its lower left corner and size on paper, the point of the drawing at its middle, and paper mm for one drawing unit. */
export type Port = { x: number; y: number; w: number; h: number; at: P; k: number };
export type Sheet = { name: string; paper: string; portrait: boolean; block: boolean; title: Record<string, string>; ports: Port[]; revs?: { rev: string; text: string; by: string; date: string }[] };
export const PAPERS: Record<string, [number, number]> = { A4: [297, 210], A3: [420, 297], A2: [594, 420], A1: [841, 594], A0: [1189, 841], A5: [210, 148], Letter: [279.4, 215.9], Legal: [355.6, 215.9], Tabloid: [431.8, 279.4], "ANSI C": [558.8, 431.8], "ANSI D": [863.6, 558.8], "ARCH D": [914.4, 609.6] };
export const FIELDS = ["Title", "Company", "Drawn by", "Checked by", "Date", "Material", "Number", "Revision"];
/** Usual scales, as paper over real size. */
export const SCALES = [100, 50, 20, 10, 5, 2, 1, 1 / 2, 1 / 5, 1 / 10, 1 / 20, 1 / 25, 1 / 50, 1 / 75, 1 / 100, 1 / 200, 1 / 250, 1 / 500, 1 / 1000, 1 / 2000, 1 / 5000];
export const sayScale = (s: number) => (s >= 1 ? `${G.fmt(s, 3)}:1` : `1:${G.fmt(1 / s, 3)}`);
export const EDGE = 10;
export const size = (s: { paper: string; portrait: boolean }): P => { const [w, h] = PAPERS[s.paper] ?? PAPERS.A4; return s.portrait ? [h, w] : [w, h]; };
const BLOCK_H = 36, blockW = (s: Sheet) => Math.min(180, size(s)[0] - 2 * EDGE);
/** Where a view may go: inside the border, above the title block. */
export function room(s: Sheet): G.Box { const [W, H] = size(s); return [EDGE + 4, EDGE + 4 + (s.block ? BLOCK_H : 0), W - EDGE - 4, H - EDGE - 4]; }
/** A view showing all of a box of the drawing at the largest usual scale that fits. */
export function portFor(doc: Doc, on: G.Box, show: G.Box | null): Port {
  const w = on[2] - on[0], h = on[3] - on[1], mm = UNIT_MM[doc.units.unit], b = show ?? [0, 0, 100 / mm, 100 / mm], fit = Math.min((w * 0.94) / Math.max(1e-6, (b[2] - b[0]) * mm), (h * 0.94) / Math.max(1e-6, (b[3] - b[1]) * mm));
  return { x: on[0], y: on[1], w, h, at: [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2], k: (SCALES.find((s) => s <= fit + 1e-9) ?? fit) * mm };
}
export function newSheet(doc: Doc, show: G.Box | null): Sheet {
  let n = doc.sheets.length + 1; while (doc.sheets.some((s) => s.name === `Sheet ${n}`)) n++;
  const like = doc.sheets.at(-1), s: Sheet = { name: `Sheet ${n}`, paper: like?.paper ?? "A3", portrait: like?.portrait ?? false, block: like?.block ?? true, title: { ...(like?.title ?? { Title: "Drawing", Date: new Date().toISOString().slice(0, 10) }) }, ports: [] };
  s.ports = [portFor(doc, room(s), show)]; return s;
}
export const toPaper = (v: Port, p: P): P => [v.x + v.w / 2 + (p[0] - v.at[0]) * v.k, v.y + v.h / 2 + (p[1] - v.at[1]) * v.k];
export const toModel = (v: Port, p: P): P => [v.at[0] + (p[0] - v.x - v.w / 2) / v.k, v.at[1] + (p[1] - v.y - v.h / 2) / v.k];
export const portBox = (v: Port): G.Box => [v.x, v.y, v.x + v.w, v.y + v.h];
/** The views of the model a sheet shows, each with its real scale on the paper: the scale it is drawn at times that of the window. */
export function shownViews(s: Sheet, doc: Doc): { name: string; scale: number; detail: boolean }[] {
  return s.ports.flatMap((p) => doc.ents.flatMap((e) => {
    const b = e.t === "insert" ? doc.blocks[e.name] : undefined, v = b?.view; if (e.t !== "insert" || !b || !v) return [];
    const [x, y] = toPaper(p, G.go(G.placed(e, b.base), [(v.box[0] + v.box[2]) / 2, (v.box[1] + v.box[3]) / 2])), w = portBox(p); return x < w[0] || x > w[2] || y < w[1] || y > w[3] ? [] : [{ name: e.name, scale: +(v.k * e.scale * p.k).toPrecision(6), detail: v.kind === "detail" }];
  }));
}
/** The scale for the title block. Details say their own. */
export function sheetScale(s: Sheet, doc: Doc): string {
  const l = shownViews(s, doc), main = l.filter((v) => !v.detail), all = [...new Set(l.length ? (main.length ? main : l).map((v) => sayScale(v.scale)) : s.ports.map((p) => sayScale(p.k / UNIT_MM[doc.units.unit])))]; return all.length > 1 ? "As shown" : (all[0] ?? "");
}
/** The border and title block. Thick lines come first. */
export function frame(s: Sheet, doc: Doc): { thick: P[][]; thin: P[][]; words: G.Words[] } {
  const [W, H] = size(s), ring = (a: number, b: number, c: number, d: number): P[] => [[a, b], [c, b], [c, d], [a, d], [a, b]], out = { thick: [ring(EDGE, EDGE, W - EDGE, H - EDGE)], thin: [] as P[][], words: [] as G.Words[] };
  const say = (text: string, x: number, y: number, h: number, room = Infinity) => { if (text) out.words.push({ at: [x, y], h: Math.min(h, room / Math.max(1, text.length) / 0.78), rot: 0, text }); };
  // Revisions, top right, the oldest first.
  if (s.revs?.length) {
    const cols = [14, 78, 26, 22], x1 = W - EDGE, x0 = x1 - cols.reduce((a, b) => a + b, 0), top = H - EDGE, rows = [["Rev", "Change", "Approved", "Date"], ...s.revs.map((r) => [r.rev, r.text, r.by, r.date])]; out.thick.push(ring(x0, top - rows.length * 6, x1, top));
    rows.forEach((r, i) => { const y = top - (i + 1) * 6; if (i) out.thin.push([[x0, y + 6], [x1, y + 6]]); let x = x0; r.forEach((t, k) => { say(t, x + 1.5, y + 2, i ? 2.4 : 1.8, cols[k] - 3); x += cols[k]; if (k < 3 && !i) out.thin.push([[x, top], [x, top - rows.length * 6]]); }); });
  }
  if (doc.std) notes(s, doc, ring, out, say);
  if (!s.block) return out;
  const w = blockW(s), x0 = W - EDGE - w, y0 = EDGE, n = doc.sheets.indexOf(s) + 1;
  out.thick.push(ring(x0, y0, x0 + w, y0 + BLOCK_H));
  const rows: [number, [string, string, number][]][] = [
    [14, [["Title", s.title.Title ?? "", 0.6], ["Company", s.title.Company ?? "", 0.4]]],
    [11, [["Drawn by", s.title["Drawn by"] ?? "", 0.22], ["Checked by", s.title["Checked by"] ?? "", 0.22], ["Date", s.title.Date ?? "", 0.2], ["Material", s.title.Material ?? "", 0.36]]],
    [11, [["Number", s.title.Number ?? "", 0.34], ["Revision", s.title.Revision ?? "", 0.14], ["Scale", sheetScale(s, doc), 0.18], ["Size", s.paper, 0.14], ["Sheet", `${n || 1} of ${Math.max(1, doc.sheets.length)}`, 0.2]]],
  ];
  let y = y0 + BLOCK_H;
  for (const [h, cells] of rows) {
    y -= h; let x = x0; if (y > y0) out.thin.push([[x0, y], [x0 + w, y]]);
    for (const [name, value, part] of cells) {
      const cw = part * w; if (x > x0) out.thin.push([[x, y], [x, y + h]]);
      out.words.push({ at: [x + 1.5, y + h - 3.2], h: 1.8, rot: 0, text: name });
      const big = Math.min(name === "Title" ? 5 : 3.2, (cw - 3) / Math.max(1, value.length) / 0.78); if (value) out.words.push({ at: [x + 1.5, y + 2.4], h: big, rot: 0, text: value });
      x += cw;
    }
  }
  return out;
}
/** Which rules the drawing follows, how its views are laid out, and the tolerance for what has none: beside the title block, or over it on narrow paper. */
function notes(s: Sheet, doc: Doc, ring: (a: number, b: number, c: number, d: number) => P[], out: ReturnType<typeof frame>, say: (t: string, x: number, y: number, h: number, room?: number) => void) {
  const d = doc.std!, W = size(s)[0], w = s.block ? blockW(s) : 0, free = W - 2 * EDGE - w, beside = free >= 60, cw = beside ? Math.min(92, free) : Math.min(180, W - 2 * EDGE), x1 = beside ? W - EDGE - w : W - EDGE, x0 = x1 - cw, h = beside ? BLOCK_H : 22, y0 = beside || !s.block ? EDGE : EDGE + BLOCK_H, top = y0 + h, wide = cw - 32; out.thick.push(ring(x0, y0, x1, top));
  say("Unless otherwise stated", x0 + 1.5, top - 3.6, 1.8, wide); say(`Sizes in ${{ mm: "millimetres", cm: "centimetres", m: "metres", in: "inches", ft: "feet" }[doc.units.unit]}`, x0 + 1.5, top - 8, 2.2, wide);
  let general = d.general ? d.general : ""; try { if (general) general = sayGeneral(readGeneral(general), doc.units.unit); } catch { /* said as it is */ } say(general ? `Tolerances ${general}` : "No general tolerance", x0 + 1.5, top - 13, 2.2, wide); say(`Geometric tolerances to ${d.rules === "asme" ? "ASME Y14.5" : "ISO 1101"}`, x0 + 1.5, top - 18, 2.2, wide);
  // The truncated cone, narrow end left, and that end seen from the left: beside it in the third angle, beyond it in the first.
  const cx = x1 - 15, cy = y0 + h / 2 + 1.5, side = d.angle === 3 ? 1 : -1, round = (r: number): P[] => Array.from({ length: 49 }, (_, i) => G.polar([cx - side * 7, cy], (i * G.TAU) / 48, r)), [a, b] = side > 0 ? [cx + 1, cx + 11] : [cx - 11, cx - 1]; out.thin.push(round(2), round(4), [[a, cy - 2], [a, cy + 2], [b, cy + 4], [b, cy - 4], [a, cy - 2]], [[cx - 13, cy], [cx + 13, cy]], [[cx - side * 7, cy - 5.5], [cx - side * 7, cy + 5.5]]);
  say(d.angle === 3 ? "Third angle" : "First angle", cx - 7, y0 + 1.8, 1.8);
}
