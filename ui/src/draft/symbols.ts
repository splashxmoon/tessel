/** Drawing the things a released drawing carries: feature control frames, datums, finish and weld symbols, balloons and tables. */
import { cells, readFinish, readFrame, readWeld, type Rules, type WeldSide } from "./gdt.ts";
import * as G from "./geom.ts";
import type { P, Shape } from "./geom.ts";
import { rich, richWidth, type Marks } from "./glyphs.ts";

type Sym = Extract<Shape, { t: "sym" }>;
type Table = Extract<Shape, { t: "table" }>;
const both = <T,>(f: () => T, or: T): T => { try { return f(); } catch { return or; } };
/** The compartments of a frame: their left edges and widths, row by row. A sign shared by two rows is written once. */
export function frameGrid(text: string, h: number): { x: number; y: number; w: number; tall: number; text: string }[] {
  const rows = both(() => readFrame(text), []), H = 2 * h, all = rows.map(cells), out: { x: number; y: number; w: number; tall: number; text: string }[] = []; if (!rows.length) return [{ x: 0, y: -h, w: richWidth(text, h) + h, tall: H, text }];
  const wide = (s: string) => Math.max(H, richWidth(s, h) + h), first = Math.max(...all.map((r) => wide(r[0])));
  all.forEach((r, i) => {
    let x = first; if (!i || rows[i].kind !== rows[i - 1].kind) { let n = 1; while (rows[i + n]?.kind === rows[i].kind) n++; out.push({ x: 0, y: -h - (i + n - 1) * H, w: first, tall: n * H, text: r[0] }); }
    r.slice(1).forEach((s, k) => { const w = Math.max(wide(s), ...(k ? [] : all.filter((_, j) => rows[j].kind === rows[i].kind).map((q) => wide(q[1])))); out.push({ x, y: -h - i * H, w, tall: H, text: s }); x += w; });
  });
  return out;
}
export function drawSym(e: Sym, st: G.DimStyle, rules: Rules = "iso"): Marks {
  const k = st.all * (e.h ? e.h / st.h : 1), h = st.h * k, out: Marks = { lines: [], fills: [], texts: [] }, tip = e.pts[0], arrow = { arrow: st.arrow * k, head: st.head === "tick" || st.head === "none" ? ("arrow" as const) : st.head };
  const line = (...p: P[]) => { out.lines.push(p); }, say = (text: string, at: P, align = 0.5, size = h) => { if (!text) return; const r = rich({ at, h: size, rot: 0, text, align }); out.lines.push(...r.lines); out.fills.push(...r.fills); out.texts.push(...r.texts); };
  const box = (x: number, y: number, w: number, t: number) => line([x, y], [x + w, y], [x + w, y + t], [x, y + t], [x, y]), circle = (c: P, r: number) => line(...G.flatten({ t: "circle", c, r }, r / 100));
  /** The line from what it points at to the symbol. */
  const lead = (to: P, head = true) => { if (!tip) return; const way = [...e.pts, to]; line(...way); if (head) { const a = G.head(tip, G.sub(way[1], tip), arrow); if (a.fill) out.fills.push(a.fill); if (a.line) out.lines.push(a.line); } }, from = e.pts.at(-1);
  switch (e.kind) {
    case "frame": {
      const grid = frameGrid(e.text, h), w = Math.max(...grid.map((c) => c.x + c.w)); for (const c of grid) { box(e.at[0] + c.x, e.at[1] + c.y, c.w, c.tall); say(c.text, [e.at[0] + c.x + c.w / 2, e.at[1] + c.y + c.tall / 2 - h / 2]); }
      if (from) lead(from[0] > e.at[0] + w / 2 ? [e.at[0] + w, e.at[1]] : e.at); break;
    }
    case "datum": {
      const w = Math.max(h, richWidth(e.text, h) / 2 + h * 0.4), [x, y] = e.at; box(x - w, y - h, 2 * w, 2 * h); say(e.text, [x, y - h / 2]);
      if (tip) { const d = G.sub(e.at, tip), u = G.unit(d), n = G.mul(G.left(u), h * 0.7), top = G.add(tip, G.mul(u, h * 1.2)), stop = Math.min(Math.abs(u[0]) > 1e-9 ? w / Math.abs(u[0]) : Infinity, Math.abs(u[1]) > 1e-9 ? h / Math.abs(u[1]) : Infinity); out.fills.push([G.add(tip, n), G.sub(tip, n), top]); if (G.len(d) > stop + h * 1.2) line(top, G.sub(e.at, G.mul(u, stop))); } break;
    }
    case "target": {
      const [size, name] = e.text.includes("|") ? e.text.split("|") : ["", e.text], r = Math.max(h * 1.9, richWidth(size, h * 0.8) / 2 + h * 0.4), [x, y] = e.at; circle(e.at, r); line([x - r, y], [x + r, y]); say(size, [x, y + h * 0.45], 0.5, h * 0.8); say(name, [x, y - h * 1.3]);
      if (tip && from) { lead(G.add(e.at, G.mul(G.unit(G.sub(from, e.at)), r)), false); const s = h * 0.5; line(G.add(tip, [-s, -s]), G.add(tip, [s, s])); line(G.add(tip, [-s, s]), G.add(tip, [s, -s])); } break;
    }
    case "balloon": { const r = Math.max(h * 1.35, richWidth(e.text, h) / 2 + h * 0.5); circle(e.at, r); say(e.text, [e.at[0], e.at[1] - h / 2]); if (from) lead(G.add(e.at, G.mul(G.unit(G.sub(from, e.at)), r))); break; }
    case "finish": {
      const f = both(() => readFinish(e.text), { value: e.text, process: "", lay: "", allowance: "", how: "any" as const }), low = 1.4 * h, high = 3 * h, s = 1 / Math.sqrt(3), m = G.spin([0, 0], e.rot ?? 0), at = (x: number, y: number): P => G.add(e.at, G.go(m, [x, y])), x0 = high * s, wide = Math.max(richWidth(f.value, h), richWidth(f.process, h)) + h * 0.6;
      const put = (text: string, p: P, align = 0) => { if (!text) return; const r = rich({ at: p, h, rot: e.rot ?? 0, text, align }); out.lines.push(...r.lines); out.fills.push(...r.fills); out.texts.push(...r.texts); };
      line(at(-low * s, low), at(0, 0), at(x0, high), ...(f.value || f.process ? [at(x0 + wide, high)] : [])); if (f.how === "removed") line(at(-low * s, low), at(low * s, low)); if (f.how === "kept") line(...G.flatten({ t: "circle", c: at(0, low * 0.66), r: low / 3 }, h / 60));
      put(f.value, at(x0 + h * 0.3, high - h * 1.4)); put(f.process, at(x0 + h * 0.3, high + h * 0.4)); put(f.lay, at(h * 1.3, 0)); put(f.allowance, at(-low * s - h * 0.3, h * 0.2), 1); lead(e.at); break;
    }
    case "weld": {
      const w = both(() => readWeld(e.text), null), way = tip && from && from[0] > e.at[0] ? -1 : 1, sides = [w?.near, w?.far], s = 1.3 * h, before = Math.max(0, ...sides.map((x) => (x?.size ? richWidth(x.size, h) + h * 0.4 : 0))), after = Math.max(0, ...sides.map((x) => (x?.long ? richWidth(x.long, h) + h * 0.4 : 0))), L = before + after + s + 3 * h, x0 = way > 0 ? e.at[0] : e.at[0] - L, y0 = e.at[1];
      // AWS puts the arrow side under the line; ISO keeps it on the full line and marks the other side with a dashed one.
      const iso = rules === "iso", dashed = iso && !!w && !(w.near && w.far), gap = dashed ? h * 0.5 : 0; line([x0, y0], [x0 + L, y0]); if (dashed) for (let x = 0; x < L; x += h) line([x0 + x, y0 - gap], [x0 + Math.min(L, x + h * 0.6), y0 - gap]);
      const draw = (q: WeldSide | undefined, up: boolean) => {
        if (!q) return; const dir = up ? 1 : -1, b = y0 - (up ? 0 : gap), x = x0 + 1.2 * h + before, at = (a: number, c: number): P => [x + a * s, b + dir * c * s];
        const S: Record<string, P[][]> = { fillet: [[at(0, 0), at(0, 1), at(1, 0)]], square: [[at(0.3, 0), at(0.3, 1)], [at(0.7, 0), at(0.7, 1)]], v: [[at(0, 0.9), at(0.5, 0), at(1, 0.9)]], bevel: [[at(0.2, 0), at(0.2, 1)], [at(0.2, 0), at(1, 1)]], u: [[at(0.5, 0), at(0.5, 0.35)], Array.from({ length: 13 }, (_, i) => at(0.5 - 0.45 * Math.cos((i * Math.PI) / 12), 0.85 - 0.5 * Math.sin((i * Math.PI) / 12)))], j: [[at(0.3, 0), at(0.3, 1)], Array.from({ length: 7 }, (_, i) => at(0.3 + 0.5 * Math.sin((i * Math.PI) / 12), 0.85 - 0.5 * Math.cos((i * Math.PI) / 12)))], plug: [[at(0, 0), at(0, 0.7), at(1, 0.7), at(1, 0)]] };
        if (q.kind === "spot" || q.kind === "seam") { circle(at(0.5, 0.5), s / 2); if (q.kind === "seam") for (const y of [0.35, 0.65]) line(at(-0.15, y), at(1.15, y)); } else S[q.kind].forEach((l) => line(...l));
        const y = b + (up ? h * 0.3 : -h * 1.3); say(q.size, [x - h * 0.3, y], 1); say(q.long, [x + s + h * 0.3, y], 0);
      };
      draw(w?.near, iso); draw(w?.far, !iso); if (w?.around) circle(e.at, h * 0.6); if (w?.field) { const [x, y] = e.at; line([x, y], [x, y + 3 * h]); out.fills.push([[x, y + 3 * h], [x + h * 1.4, y + 2.5 * h], [x, y + 2 * h]]); }
      if (w?.tail) { const x = way > 0 ? x0 + L : x0; line([x + way * h, y0 + h], [x, y0], [x + way * h, y0 - h]); say(w.tail, [x + way * h * 1.3, y0 - h / 2], way > 0 ? 0 : 1); } lead(e.at); break;
    }
  }
  return out;
}
/** Widths of the columns and the height of a row. */
export function tableGrid(e: Table, st: G.DimStyle) { const h = st.h * st.all * (e.h ? e.h / st.h : 1), n = Math.max(1, ...e.rows.map((r) => r.length)), cols = Array.from({ length: n }, (_, i) => Math.max(h * 2.5, ...e.rows.map((r) => richWidth(r[i] ?? "", h) + h * 1.4))), least = e.title ? richWidth(e.title, h) + h * 1.4 : 0, w = cols.reduce((a, b) => a + b, 0); if (least > w) cols[n - 1] += least - w; return { h, cols, row: h * 2 }; }
export function drawTable(e: Table, st: G.DimStyle): Marks {
  const { h, cols, row } = tableGrid(e, st), out: Marks = { lines: [], fills: [], texts: [] }, w = cols.reduce((a, b) => a + b, 0), [x0, y0] = e.at, top = e.title ? row : 0, H = e.rows.length * row, add = (m: Marks) => { out.lines.push(...m.lines); out.fills.push(...m.fills); out.texts.push(...m.texts); };
  out.lines.push([[x0, y0], [x0 + w, y0], [x0 + w, y0 - top - H], [x0, y0 - top - H], [x0, y0]]); if (e.title) add(rich({ at: [x0 + w / 2, y0 - row / 2 - h / 2], h, rot: 0, text: e.title, align: 0.5 }));
  e.rows.forEach((r, i) => { const y = y0 - top - i * row; if (i || top) out.lines.push([[x0, y], [x0 + w, y]]); let x = x0; r.forEach((s, k) => { if (s) add(rich({ at: [x + h * 0.7, y - row / 2 - h / 2], h, rot: 0, text: s, align: 0 })); x += cols[k]; }); });
  let x = x0; for (const c of cols.slice(0, -1)) { x += c; out.lines.push([[x, y0 - top], [x, y0 - top - H]]); } return out;
}
