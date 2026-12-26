/**
 * Draws the board. All copper of a layer is gathered into a few paths once for each change, so a
 * pan or a zoom only strokes and fills those again. The canvas works in millimetres with y up.
 */
import type { Design, Finding, P, Part, Track, Via, Zone } from "../types.ts";
import { boxOf, meet, type Box, type Shape } from "./geom.ts";
import { courtOf, layerOf, onBoard, padsOf, netMap, key, type Link, type Pad, type Pour, type Shapes, type Text } from "./world.ts";

/** The middle of the canvas on the board, pixels to a millimetre, and the canvas's size. */
export type Eye = { x: number; y: number; k: number; W: number; H: number };
export const toScreen = (e: Eye, p: P): P => [e.W / 2 + (p[0] - e.x) * e.k, e.H / 2 - (p[1] - e.y) * e.k];
export const toBoard = (e: Eye, p: P): P => [e.x + (p[0] - e.W / 2) / e.k, e.y - (p[1] - e.H / 2) / e.k];

const LIGHT = ["#c4372b", "#2a66c8", "#a87400", "#1f8a58", "#8a45c2", "#0f8596", "#b8478f", "#6d7a1c"], DARK = ["#f0675a", "#5c96f2", "#e0ad42", "#4fc98d", "#b784ee", "#45bdce", "#e87fc2", "#b5c44f"];
export const colorOf = (layer: number, layers: number, dark: boolean) => { const l = dark ? DARK : LIGHT; return layer === 0 ? l[0] : layer === layers - 1 ? l[1] : l[(layer - 1) % 6 + 2]; };
export const layerName = (layer: number, layers: number) => (layer === 0 ? "Front" : layer === layers - 1 ? "Back" : `Inner ${layer}`);
export type Look = { dark: boolean; active: number; visible: number; parts: boolean; names: boolean; rats: boolean; fill: boolean; grid: number };
export const tones = (dark: boolean) => dark
  ? { board: "#17191c", edge: "#d9b45c", ink: "#ededf0", silk: "#c9ccd4", mute: "#83858f", hole: "#0c0d0f", ring: "#b9a06a", rat: "rgba(230,232,240,.62)", lit: "#ffffff", accent: "#ff855f", blue: "#7ab0ff", bad: "#ff6b61", warn: "#f0b45a", on: "#111214" }
  : { board: "#ffffff", edge: "#8a6414", ink: "#1a1a1d", silk: "#4a4d57", mute: "#8b8d97", hole: "#f3f3f6", ring: "#b09046", rat: "rgba(40,44,60,.62)", lit: "#000000", accent: "#e4572e", blue: "#2468d8", bad: "#d8342a", warn: "#a86a00", on: "#ffffff" };

const blend = (a: string, b: string, t: number) => { const n = (s: string, i: number) => parseInt(s.slice(1 + i * 2, 3 + i * 2), 16); return `#${[0, 1, 2].map((i) => Math.round(n(a, i) + (n(b, i) - n(a, i)) * t).toString(16).padStart(2, "0")).join("")}`; };

/** Adds a thickened point, line or outline to a path. */
export function trace(to: Path2D, s: Shape) {
  const p = s.pts, n = p.length;
  if (n === 1) { to.moveTo(p[0][0] + s.r, p[0][1]); to.arc(p[0][0], p[0][1], s.r, 0, 2 * Math.PI); return; }
  let turn = 0; for (let i = 0, j = n - 1; i < n; j = i++) turn += p[j][0] * p[i][1] - p[i][0] * p[j][1];
  const q = turn < 0 ? [...p].reverse() : p, out = (a: P, b: P) => Math.atan2(a[0] - b[0], b[1] - a[1]);
  for (let i = 0; i < n; i++) {
    const a = out(q[(i + n - 1) % n], q[i]), b = out(q[i], q[(i + 1) % n]);
    if (!i) to.moveTo(q[0][0] + s.r * Math.cos(a), q[0][1] + s.r * Math.sin(a));
    if (s.r > 0) to.arc(q[i][0], q[i][1], s.r, a, b); else to.lineTo(q[i][0], q[i][1]);
  }
  to.closePath();
}
const poly = (to: Path2D, pts: readonly P[], closed: boolean) => { pts.forEach((p, i) => (i ? to.lineTo(p[0], p[1]) : to.moveTo(p[0], p[1]))); if (closed) to.closePath(); };

type Layer = { tracks: Map<number, Path2D>; pads: Path2D; fill: Path2D; outline: Path2D };
export type Scene = { layers: Layer[]; edge: Path2D; vias: Path2D; holes: Path2D; bare: Path2D; silk: [Path2D, Path2D]; court: [Path2D, Path2D]; held: Path2D; texts: Text[]; labels: { part: Part; box: Box; back: boolean }[]; pads: Pad[] };
/** What to leave out: things in the hand are drawn on their own, over the rest. */
export type Without = { parts: ReadonlySet<number>; things: ReadonlySet<object> };
const NONE: Without = { parts: new Set(), things: new Set() };

export function scene(d: Design, shapes: Shapes, pour: Pour | null, without: Without = NONE, only?: { parts: ReadonlySet<number>; things: ReadonlySet<object>; nets?: ReadonlySet<string> }): Scene {
  const b = d.board, n = b.layers, layers = Array.from({ length: n }, (): Layer => ({ tracks: new Map(), pads: new Path2D(), fill: new Path2D(), outline: new Path2D() }));
  const s: Scene = { layers, edge: new Path2D(), vias: new Path2D(), holes: new Path2D(), bare: new Path2D(), silk: [new Path2D(), new Path2D()], court: [new Path2D(), new Path2D()], held: new Path2D(), texts: [], labels: [], pads: [] };
  const map = netMap(d.nets), netOf = (k: string) => map.get(k) ?? "", takes = (x: object, net?: string) => !without.things.has(x) && (!only || only.things.has(x) || (net !== undefined && !!only.nets?.has(net)));
  for (const ring of b.outline) if (takes(ring)) poly(s.edge, ring, true);
  for (const t of b.tracks) if (takes(t, t.net) && layers[t.layer]) { const m = layers[t.layer].tracks; let p = m.get(t.width); if (!p) m.set(t.width, (p = new Path2D())); poly(p, t.path, false); }
  for (const v of b.vias) if (takes(v, v.net)) { trace(s.vias, { pts: [v.at], r: v.size / 2 }); trace(s.holes, { pts: [v.at], r: v.drill / 2 }); }
  b.zones.forEach((z, i) => { if (!layers[z.layer] || !takes(z, z.net)) return; poly(layers[z.layer].outline, z.outline, true); for (const f of pour?.zones ?? []) if (f.zone === i && f.layer === z.layer) for (const rings of f.shapes) for (const r of rings) poly(layers[z.layer].fill, r, true); });
  for (const t of b.texts) if (takes(t)) s.texts.push(t);
  for (const p of d.parts) {
    if (!p.place || without.parts.has(p.id)) continue;
    const whole = !only || only.parts.has(p.id); if (!whole && !only!.nets?.size) continue;
    const back = p.place.back ? 1 : 0;
    for (const q of padsOf(p, shapes, n, netOf)) {
      if (!whole && !only!.nets!.has(q.net)) continue;
      if (!q.bare) for (let l = 0; l < n; l++) if (q.layers & (1 << l)) trace(layers[l].pads, q.shape);
      if (q.hole) trace(q.bare ? s.bare : s.holes, q.hole);
      s.pads.push(q);
    }
    if (!whole) continue;
    const f = shapes.get(p.footprint), court = courtOf(p, shapes);
    for (const line of f?.silk ?? []) poly(s.silk[back], line.map((q) => onBoard(p.place!, q)), false);
    poly(s.court[back], court, true); if (p.place.fixed) poly(s.held, court, true);
    s.labels.push({ part: p, box: boxOf(court), back: !!back });
  }
  return s;
}

const flat = (g: CanvasRenderingContext2D, r: number) => g.setTransform(r, 0, 0, r, 0, 0);
/** From here on the canvas is in millimetres with y up. */
export const lens = (g: CanvasRenderingContext2D, e: Eye, r: number) => g.setTransform(r * e.k, 0, 0, -r * e.k, r * (e.W / 2 - e.x * e.k), r * (e.H / 2 + e.y * e.k));

/** Lines or dots a readable distance apart: every step of the grid, or every few. */
export function grid(g: CanvasRenderingContext2D, e: Eye, step: number, dark: boolean) {
  let q = step, i = 0; while (q * e.k < 9) q *= [2, 2.5, 2][i++ % 3];
  const a = toBoard(e, [0, e.H]), b = toBoard(e, [e.W, 0]);
  for (const [m, s] of [[1, 0.045], [5, 0.07]]) { const w = q * m; g.strokeStyle = dark ? `rgba(255,255,255,${s})` : `rgba(20,25,45,${s})`; g.lineWidth = 1; g.beginPath(); for (let x = Math.ceil(a[0] / w) * w; x < b[0]; x += w) { const p = Math.round(toScreen(e, [x, 0])[0]) + 0.5; g.moveTo(p, 0); g.lineTo(p, e.H); } for (let y = Math.ceil(a[1] / w) * w; y < b[1]; y += w) { const p = Math.round(toScreen(e, [0, y])[1]) + 0.5; g.moveTo(0, p); g.lineTo(e.W, p); } g.stroke(); }
}
function words(g: CanvasRenderingContext2D, t: Text, color: string) {
  g.save(); g.translate(t.at[0], t.at[1]); g.rotate((t.turn * Math.PI) / 180); g.scale(t.back ? -1 : 1, -1);
  g.font = `500 ${t.height * 1.38}px Inter, system-ui, sans-serif`; g.textAlign = "center"; g.textBaseline = "alphabetic"; g.fillStyle = color; g.fillText(t.text, 0, t.height / 2); g.restore();
}
/** Layers from the far one to the one worked on, which goes on top. */
export const order = (layers: number, active: number) => [...Array.from({ length: layers }, (_, i) => layers - 1 - i).filter((l) => l !== active), active];

/** The whole still board. `alone` paints a few things over it at full strength. */
export function board(g: CanvasRenderingContext2D, s: Scene, e: Eye, look: Look, layers: number, r: number, alone = false) {
  const t = tones(look.dark), px = 1 / e.k, on = (l: number) => !!(look.visible & (1 << l)), view: Box = [...toBoard(e, [0, e.H]), ...toBoard(e, [e.W, 0])];
  lens(g, e, r); g.lineCap = "round"; g.lineJoin = "round";
  if (!alone) { g.fillStyle = t.board; g.fill(s.edge, "evenodd"); }
  for (const l of order(layers, look.active)) {
    if (!on(l)) continue;
    const full = colorOf(l, layers, look.dark), c = l === look.active || alone ? full : blend(full, t.board, 0.5), L = s.layers[l];
    if (look.fill) { g.globalAlpha = l === look.active ? 0.3 : 0.16; g.fillStyle = full; g.fill(L.fill, "evenodd"); }
    g.globalAlpha = l === look.active ? 0.9 : 0.5; g.strokeStyle = full; g.lineWidth = 1.25 * px; g.setLineDash([5 * px, 4 * px]); g.stroke(L.outline); g.setLineDash([]); g.globalAlpha = 1;
    g.strokeStyle = c; for (const [w, p] of L.tracks) { g.lineWidth = Math.max(w, px); g.stroke(p); }
    g.fillStyle = l === look.active || alone ? blend(full, look.dark ? "#ffffff" : "#000000", 0.12) : c; g.fill(L.pads);
  }
  g.fillStyle = t.ring; g.fill(s.vias); g.fillStyle = t.hole; g.fill(s.holes); g.fill(s.bare); g.strokeStyle = t.edge; g.lineWidth = px; g.stroke(s.bare);
  for (const side of [1, 0]) { const l = layerOf(!!side, layers), mine = look.active === l || (look.active !== layerOf(!side, layers) && !side); if (!look.parts || !on(l)) continue; g.globalAlpha = mine ? 1 : 0.4; g.strokeStyle = t.silk; g.lineWidth = Math.max(0.12, px); g.stroke(s.silk[side]); g.globalAlpha = mine ? 0.4 : 0.2; g.lineWidth = px; g.stroke(s.court[side]); g.globalAlpha = 1; }
  if (look.parts) { g.strokeStyle = t.warn; g.lineWidth = px; g.setLineDash([2 * px, 3 * px]); g.stroke(s.held); g.setLineDash([]); }
  for (const x of s.texts) if (on(layerOf(x.back, layers))) words(g, x, x.back ? t.mute : t.silk);
  g.strokeStyle = t.edge; g.lineWidth = Math.max(1.75 * px, 0.1); g.stroke(s.edge);
  flat(g, r);
  if (look.names) labels(g, s, e, look, layers, view);
}
/** Numbers and nets on pads, once they are big enough to read. */
export function numbers(g: CanvasRenderingContext2D, s: Scene, e: Eye, look: Look) {
  const t = tones(look.dark), view: Box = [...toBoard(e, [0, e.H]), ...toBoard(e, [e.W, 0])]; g.textAlign = "center"; g.textBaseline = "middle";
  if (e.k > 9) for (const q of s.pads) {
    const b = boxOf(q.shape.pts, q.shape.r), h = Math.min(b[2] - b[0], b[3] - b[1]) * e.k; if (h < 11 || !meet(b, view) || !(q.layers & look.visible)) continue;
    const p = toScreen(e, q.at), wide = (b[2] - b[0]) * e.k, size = Math.min(h * 0.42, 14, (wide / Math.max(1, q.pin.length)) * 1.4, q.drill ? q.drill * e.k * 0.7 : 99); g.fillStyle = q.drill ? t.ink : t.on;
    const named = !!q.net && h > 26 && !q.drill; g.font = `600 ${size}px Inter, system-ui, sans-serif`; g.fillText(q.pin, p[0], p[1] - (named ? size * 0.55 : 0));
    if (named) { const n = q.net, f = Math.min(size * 0.8, (wide / n.length) * 1.5); if (f > 5) { g.font = `500 ${f}px Inter, system-ui, sans-serif`; g.fillText(n, p[0], p[1] + size * 0.6); } }
  }
}
/** Names of parts over them. */
function labels(g: CanvasRenderingContext2D, s: Scene, e: Eye, look: Look, layers: number, view: Box) {
  const t = tones(look.dark), on = (l: number) => !!(look.visible & (1 << l)); numbers(g, s, e, look); g.textAlign = "center"; g.textBaseline = "middle"; g.lineJoin = "round";
  if (look.parts) for (const x of s.labels) {
    if (!on(layerOf(x.back, layers)) || !meet(x.box, view)) continue;
    const w = (x.box[2] - x.box[0]) * e.k, h = (x.box[3] - x.box[1]) * e.k, size = Math.min(13, Math.max(w, h) * 0.24); if (size < 6) continue;
    const c = toScreen(e, [(x.box[0] + x.box[2]) / 2, x.box[3]]), y = c[1] - size * 0.55; g.font = `600 ${size}px Inter, system-ui, sans-serif`;
    g.lineWidth = 3; g.strokeStyle = t.board; g.strokeText(x.part.name, c[0], y); g.fillStyle = x.back ? t.mute : t.silk; g.fillText(x.part.name, c[0], y);
  }
}
export function rats(g: CanvasRenderingContext2D, list: readonly Link[], e: Eye, r: number, dark: boolean, strong: (net: string) => boolean) {
  const t = tones(dark); lens(g, e, r); for (const s of [false, true]) { const p = new Path2D(); let any = false; for (const l of list) if (strong(l.net) === s) { p.moveTo(l.a[0], l.a[1]); p.lineTo(l.b[0], l.b[1]); any = true; } if (!any) continue; g.strokeStyle = s ? t.accent : t.rat; g.lineWidth = (s ? 1.6 : 0.9) / e.k; g.stroke(p); } flat(g, r);
}
/** Nets and parts in their own colours made stronger. What is chosen itself, and Delete would take, has a line round it. */
export function lit(g: CanvasRenderingContext2D, s: Scene, e: Eye, look: Look, layers: number, r: number, ring: boolean) {
  const t = tones(look.dark), px = 1 / e.k; lens(g, e, r); g.lineCap = "round"; g.lineJoin = "round";
  for (const pass of ring ? [0, 1] : [1]) for (const l of order(layers, look.active)) {
    if (!(look.visible & (1 << l))) continue; const c = pass ? blend(colorOf(l, layers, look.dark), t.lit, look.dark ? 0.35 : 0.1) : t.accent, L = s.layers[l];
    g.strokeStyle = c; for (const [w, p] of L.tracks) { g.lineWidth = Math.max(w, px) + (pass ? 0 : 4 * px); g.stroke(p); }
    g.fillStyle = c; if (!pass) { g.lineWidth = 4 * px; g.stroke(L.pads); g.lineWidth = 2.5 * px; g.stroke(L.outline); } else g.fill(L.pads);
  }
  g.strokeStyle = t.accent; g.lineWidth = 2 * px; if (ring) g.stroke(s.vias); g.fillStyle = t.ring; g.fill(s.vias); g.fillStyle = t.hole; g.fill(s.holes);
  for (const c of s.court) { g.strokeStyle = t.accent; g.lineWidth = 1.6 * px; g.stroke(c); } g.lineWidth = 2.5 * px; g.stroke(s.edge);
  for (const x of s.texts) words(g, x, t.accent);
  flat(g, r);
}
/** A thin line round what the pointer is over. */
export function outlineOf(g: CanvasRenderingContext2D, s: Scene, e: Eye, r: number, color: string) {
  lens(g, e, r); g.strokeStyle = color; g.lineCap = "round"; g.lineJoin = "round"; const px = 1 / e.k;
  for (const L of s.layers) for (const [w, p] of L.tracks) { g.globalAlpha = 0.5; g.lineWidth = w + 3 * px; g.stroke(p); g.globalAlpha = 1; } g.lineWidth = 1.75 * px; for (const p of [...s.court, s.vias, s.edge, ...s.layers.map((l) => l.outline)]) g.stroke(p); flat(g, r);
}
export function outline(g: CanvasRenderingContext2D, e: Eye, r: number, pts: readonly P[], how: { color: string; width?: number; dash?: boolean; closed?: boolean; fill?: string; mm?: number }) {
  const p = new Path2D(); poly(p, pts, !!how.closed); lens(g, e, r); g.lineCap = "round"; g.lineJoin = "round"; if (how.fill) { g.fillStyle = how.fill; g.fill(p); } g.strokeStyle = how.color; g.lineWidth = how.mm ? Math.max(how.mm, 1 / e.k) : (how.width ?? 1.5) / e.k; if (how.dash) g.setLineDash([5 / e.k, 4 / e.k]); g.stroke(p); g.setLineDash([]); flat(g, r);
}
export function fill(g: CanvasRenderingContext2D, e: Eye, r: number, shapes: Shape[], color: string, alpha = 1) { const p = new Path2D(); for (const s of shapes) trace(p, s); lens(g, e, r); g.globalAlpha = alpha; g.fillStyle = color; g.fill(p); g.globalAlpha = 1; flat(g, r); }
export function handles(g: CanvasRenderingContext2D, e: Eye, pts: readonly P[], dark: boolean, small: readonly P[] = []) {
  const t = tones(dark); g.lineWidth = 1.25; g.strokeStyle = t.accent; g.fillStyle = t.board;
  for (const p of small) { const [x, y] = toScreen(e, p); g.beginPath(); g.arc(x, y, 3, 0, 7); g.fill(); g.stroke(); }
  for (const p of pts) { const [x, y] = toScreen(e, p); g.beginPath(); g.rect(Math.round(x) - 3.5, Math.round(y) - 3.5, 7, 7); g.fill(); g.stroke(); }
}
export function marks(g: CanvasRenderingContext2D, e: Eye, list: readonly Finding[], chosen: Finding | null, dark: boolean) {
  const t = tones(dark); for (const f of list) if (f.at) { const [x, y] = toScreen(e, f.at), c = f.bad ? t.bad : t.warn, big = f === chosen; g.strokeStyle = c; g.lineWidth = big ? 2.5 : 1.75; g.globalAlpha = 1; g.beginPath(); g.arc(x, y, big ? 13 : 8, 0, 7); g.stroke(); g.globalAlpha = big ? 0.28 : 0.16; g.fillStyle = c; g.fill(); g.globalAlpha = 1; }
}
export type { Track, Via, Zone };
