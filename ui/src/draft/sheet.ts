/** Sheets of paper: a border, a title block and windows onto the drawing, each at its own scale. Paper is in millimetres. */
import { UNIT_MM, type Doc } from "./commands.ts";
import * as G from "./geom.ts";
import type { P } from "./geom.ts";

/** A window onto the drawing: its lower left corner and size on paper, the point of the drawing at its middle, and paper mm for one drawing unit. */
export type Port = { x: number; y: number; w: number; h: number; at: P; k: number };
export type Sheet = { name: string; paper: string; portrait: boolean; block: boolean; title: Record<string, string>; ports: Port[] };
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
/** The border and title block. Thick lines come first. */
export function frame(s: Sheet, doc: Doc): { thick: P[][]; thin: P[][]; words: G.Words[] } {
  const [W, H] = size(s), ring = (a: number, b: number, c: number, d: number): P[] => [[a, b], [c, b], [c, d], [a, d], [a, b]], out = { thick: [ring(EDGE, EDGE, W - EDGE, H - EDGE)], thin: [] as P[][], words: [] as G.Words[] };
  if (!s.block) return out;
  const w = blockW(s), x0 = W - EDGE - w, y0 = EDGE, n = doc.sheets.indexOf(s) + 1, scale = [...new Set(s.ports.map((p) => sayScale(p.k / UNIT_MM[doc.units.unit])))];
  out.thick.push(ring(x0, y0, x0 + w, y0 + BLOCK_H));
  const rows: [number, [string, string, number][]][] = [
    [14, [["Title", s.title.Title ?? "", 0.6], ["Company", s.title.Company ?? "", 0.4]]],
    [11, [["Drawn by", s.title["Drawn by"] ?? "", 0.22], ["Checked by", s.title["Checked by"] ?? "", 0.22], ["Date", s.title.Date ?? "", 0.2], ["Material", s.title.Material ?? "", 0.36]]],
    [11, [["Number", s.title.Number ?? "", 0.34], ["Revision", s.title.Revision ?? "", 0.14], ["Scale", scale.length > 1 ? "As shown" : (scale[0] ?? ""), 0.18], ["Size", s.paper, 0.14], ["Sheet", `${n || 1} of ${Math.max(1, doc.sheets.length)}`, 0.2]]],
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
