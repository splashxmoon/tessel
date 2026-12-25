/** Drawing the board on a canvas. Shapes are traced once for each zoom step and kept. */
import { LTYPES, UNIT_MM, type Engine } from "./commands.ts";
import * as G from "./geom.ts";
import type { Ent, P } from "./geom.ts";
import { frame, portBox, size, type Port } from "./sheet.ts";

/** What part of the plane shows where: the point x, y sits at ox, oy on screen, k pixels to a unit. */
export type Eye = { x: number; y: number; k: number; ox: number; oy: number };
export const toScreen = (v: Eye, p: P): P => [(p[0] - v.x) * v.k + v.ox, -(p[1] - v.y) * v.k + v.oy];
export const toWorld = (v: Eye, p: P): P => [(p[0] - v.ox) / v.k + v.x, -(p[1] - v.oy) / v.k + v.y];
/** `mm`: pixels to a millimetre of paper, for true line weights. */
export type Pen = { dark: boolean; color?: string; wide?: number; alpha?: number; mm?: number };
/** Notes and sizes have plain lines, whatever their layer. */
export const NO_DASH = new Set<Ent["t"]>(["hatch", "dim", "sym", "table"]);
type Part = { e: Ent; line: Path2D | null; fill: Path2D | null; words: G.Words[] };

const traced = new WeakMap<Ent, { k: number; from: readonly unknown[]; parts: Part[] }>();
function trace(list: P[][], close: boolean) { if (!list.length) return null; const p = new Path2D(); for (const l of list) { for (let i = 0; i < l.length; i++) if (i) p.lineTo(l[i][0], l[i][1]); else p.moveTo(l[i][0], l[i][1]); if (close) p.closePath(); } return p; }
function parts(E: Engine, e: Ent, zoom: number): Part[] {
  const d = E.doc, k = 2 ** Math.round(Math.log2(zoom)), old = traced.get(e), from = [d.blocks, d.dims, d.ptype, d.psize]; if (old && old.k === k && old.from.every((x, i) => x === from[i])) return old.parts;
  const made = G.draw(e, d.blocks, 0.06 / k, d).map((x) => ({ e: x.ent, line: trace(x.lines, false), fill: trace(x.fills, true), words: G.wordsOf(x) }));
  traced.set(e, { k, from, parts: made }); return made;
}
/** Black and white swap with the background; other colours are deepened on a light one. */
function tone(h: string, dark: boolean) { const v = [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)); return Math.min(...v) > 215 ? (dark ? "#eceef2" : "#1d1f26") : Math.max(...v) < 45 ? (dark ? "#eceef2" : h) : dark ? h : `rgb(${v.map((n, i) => Math.round(n * 0.78 + [16, 18, 24][i] * 0.22)).join(",")})`; }
const tones = new Map<string, string>();
const shade = (h: string, dark: boolean) => { const key = h + dark; let t = tones.get(key); if (!t) tones.set(key, (t = tone(h, dark))); return t; };

export function put(g: CanvasRenderingContext2D, E: Engine, e: Ent, v: Eye, o: Pen) {
  const D = E.doc, layer = E.layerOf(e), r = devicePixelRatio || 1; g.globalAlpha = o.alpha ?? 1;
  // Heavy lines get lighter from afar, so that small views stay open.
  const weight = (lw: number) => (o.mm ? Math.max(0.6, lw * o.mm) : Math.max(1, Math.round(lw * Math.min(5, Math.max(2.6, 1.6 * v.k * UNIT_MM[D.units.unit])) * r) / r)) + (o.wide ?? 0);
  if (e.t === "xline") {
    const u = G.unit(G.sub(e.b, e.a)), t = G.dot(G.sub([v.x, v.y], e.a), u), z = 5000 / v.k, a = toScreen(v, G.add(e.a, G.mul(u, e.ray ? Math.max(0, t - z) : t - z))), b = toScreen(v, G.add(e.a, G.mul(u, Math.max(e.ray ? 0 : -Infinity, t + z))));
    g.globalAlpha *= 0.6; g.strokeStyle = o.color ?? shade(e.color ?? layer.color, o.dark); g.lineWidth = o.wide ?? 1; g.beginPath(); g.moveTo(...a); g.lineTo(...b); g.stroke(); g.globalAlpha = 1; return;
  }
  for (const p of parts(E, e, v.k)) {
    const l = p.e.layer === e.layer ? layer : E.layerOf(p.e); if (!l.on || l.frozen) continue;
    const col = o.color ?? shade(p.e.color ?? l.color, o.dark), scale = D.ltscale * (p.e.lts ?? 1), dash = NO_DASH.has(p.e.t) ? [] : (LTYPES[p.e.ltype ?? l.ltype] ?? []), fine = dash.length > 0 && Math.max(...dash) * scale * v.k > 2.5;
    if (p.line || p.fill) {
      g.setTransform(r * v.k, 0, 0, -r * v.k, r * (v.ox - v.x * v.k), r * (v.oy + v.y * v.k));
      if (p.fill) { g.fillStyle = col; if (p.e.t === "hatch") g.globalAlpha *= 0.35; g.fill(p.fill, "evenodd"); g.globalAlpha = o.alpha ?? 1; }
      if (p.line) { g.strokeStyle = col; g.lineJoin = "round"; g.lineCap = fine ? "butt" : "round"; g.lineWidth = (p.e.t === "hatch" ? 0.8 + (o.wide ?? 0) : weight(p.e.lw ?? l.lw)) / v.k; if (fine) g.setLineDash(dash.map((n) => n * scale)); g.stroke(p.line); if (fine) g.setLineDash([]); }
      g.setTransform(r, 0, 0, r, 0, 0);
    }
    for (const t of p.words) if (t.h * v.k > 1.5) words(g, t, v, col);
  }
  g.globalAlpha = 1;
}
export function words(g: CanvasRenderingContext2D, t: G.Words, v: Eye, color: string) {
  const q = toScreen(v, t.at); g.save(); g.translate(q[0], q[1]); g.rotate(-t.rot); g.font = `${(t.h * v.k) / 0.72}px "Inter", -apple-system, sans-serif`; g.fillStyle = color; g.textAlign = t.align === 0.5 ? "center" : t.align === 1 ? "right" : "left";
  t.text.split("\n").forEach((row, i) => g.fillText(row, 0, i * t.h * 1.5 * v.k)); g.restore();
}
/** Everything in sight, what is selected in its own colour. */
export function scene(g: CanvasRenderingContext2D, E: Engine, v: Eye, see: G.Box, o: Pen & { chosen?: string }) {
  for (const e of E.doc.ents) if (E.visible(e) && (e.t === "xline" || G.boxHit(E.box(e), see))) { if (o.chosen && E.sel.has(e.id)) put(g, E, e, v, { ...o, color: o.chosen, ...(e.t === "hatch" ? { alpha: 0.6 } : { wide: 1 }) }); else put(g, E, e, v, o); }
}
const pictures = new Map<string, HTMLImageElement>();
/** A picture once it is read; until then nothing, and a call when it is. */
function picture(jpeg: string, ready: () => void): HTMLImageElement | null { let im = pictures.get(jpeg); if (!im) { im = new Image(); im.onload = ready; im.src = `data:image/jpeg;base64,${jpeg}`; pictures.set(jpeg, im); } return im.complete && im.naturalWidth ? im : null; }
/** A sheet of paper with its views. `held` stands in for the view being moved. */
export function paper(g: CanvasRenderingContext2D, E: Engine, v: Eye, held: Port | null) {
  const s = E.doc.sheets[E.tab]; if (!s) return; const [W, H] = size(s), at = (x: number, y: number) => toScreen(v, [x, y]), a = at(0, H);
  g.save(); g.shadowColor = "rgba(0,0,0,.28)"; g.shadowBlur = 24; g.shadowOffsetY = 6; g.fillStyle = "#fff"; g.fillRect(a[0], a[1], W * v.k, H * v.k); g.restore();
  s.ports.forEach((q, i) => {
    const p = i === E.port && held ? held : q, b = portBox(p), c = at(b[0], b[3]), m = at(p.x + p.w / 2, p.y + p.h / 2), hw = p.w / 2 / p.k, hh = p.h / 2 / p.k; g.save(); g.beginPath(); g.rect(c[0], c[1], p.w * v.k, p.h * v.k); g.clip();
    scene(g, E, { x: p.at[0], y: p.at[1], k: p.k * v.k, ox: m[0], oy: m[1] }, [p.at[0] - hw, p.at[1] - hh, p.at[0] + hw, p.at[1] + hh], { dark: false, mm: v.k }); g.restore();
  });
  const f = frame(s, E.doc), line = (l: P[], w: number) => { g.lineWidth = Math.max(0.7, w * v.k); g.beginPath(); l.forEach((p, i) => { const q = toScreen(v, p); if (i) g.lineTo(...q); else g.moveTo(...q); }); g.stroke(); }; g.strokeStyle = "#1d1f26"; g.lineJoin = "miter"; g.lineCap = "square"; f.thick.forEach((l) => line(l, 0.5)); f.thin.forEach((l) => line(l, 0.25)); f.images.forEach((q) => { const im = picture(q.logo.jpeg, () => E.changed()), c = at(q.at[0], q.at[1] + q.h); if (im) g.drawImage(im, c[0], c[1], q.w * v.k, q.h * v.k); }); f.words.forEach((t) => t.h * v.k > 1.5 && words(g, t, v, "#1d1f26"));
}
/** The sign for a snap. */
export function mark(g: CanvasRenderingContext2D, m: string, X: number, Y: number) {
  g.beginPath(); const z = 7, way = (...l: P[]) => l.forEach((p, i) => (i ? g.lineTo(X + p[0] * z, Y + p[1] * z) : g.moveTo(X + p[0] * z, Y + p[1] * z)));
  if (m === "Endpoint") g.rect(X - z, Y - z, 2 * z, 2 * z); else if (m === "Insert") way([-1, -1], [0.3, -1], [0.3, -0.3], [1, -0.3], [1, 1], [-0.3, 1], [-0.3, 0.3], [-1, 0.3], [-1, -1]); else if (m === "Midpoint") way([0, -1], [1, 1], [-1, 1], [0, -1]); else if (m === "Center") g.arc(X, Y, z, 0, 7); else if (m === "Node") { g.arc(X, Y, z, 0, 7); way([-0.7, -0.7], [0.7, 0.7]); way([0.7, -0.7], [-0.7, 0.7]); } else if (m === "Tangent") { g.arc(X, Y + 1.5, z - 1.5, 0, 7); way([-1, -1], [1, -1]); }
  else if (m === "Geometric center") for (let i = 0; i < 8; i++) { const c = Math.cos((i * Math.PI) / 4), s = Math.sin((i * Math.PI) / 4); way([c * 0.45, s * 0.45], [c * 1.15, s * 1.15]); }
  else if (m === "Quadrant") way([0, -1], [1, 0], [0, 1], [-1, 0], [0, -1]); else if (m === "Perpendicular") way([-1, -1], [-1, 1], [1, 1]); else if (m === "Nearest") way([-1, -1], [1, -1], [-1, 1], [1, 1], [-1, -1]); else if (m === "Parallel") { way([-1, 0.6], [0.4, -1]); way([-0.4, 1], [1, -0.6]); } else if (m === "Extension") { way([-1, 0], [-0.5, 0]); way([-0.2, 0], [0.2, 0]); way([0.5, 0], [1, 0]); } else { way([-1, -1], [1, 1]); way([1, -1], [-1, 1]); }
  // A dark edge keeps the sign clear on any line under it.
  g.lineCap = "round"; g.lineJoin = "miter"; g.strokeStyle = "rgba(10,14,20,.2)"; g.lineWidth = 3.5; g.stroke(); g.strokeStyle = "#35c06e"; g.lineWidth = 2; g.stroke();
}
