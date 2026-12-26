/** Draws the diagram on a canvas. */
import type { Design, Label, P, Part, Symbol } from "../types";
import { type Book, type Box, body, boxOf, drawn, type End, ends, GRID, grow, labelBox, meets, put, room, signOf, type Spot, TEXT, way, wide, words } from "./symbols.ts";
import { type Island, islands, joints, loose, netOf, pinKey, pinsOn, tags, type Tag } from "./wiring.ts";

/** The middle of the view and how many pixels a millimetre takes. */
export type Eye = { x: number; y: number; k: number; W: number; H: number };
export const toScreen = (e: Eye, p: P): P => [e.W / 2 + (p[0] - e.x) * e.k, e.H / 2 - (p[1] - e.y) * e.k];
export const toWorld = (e: Eye, p: P): P => [e.x + (p[0] - e.W / 2) / e.k, e.y - (p[1] - e.H / 2) / e.k];

/** One sheet with all that follows from it, worked out once for each design. */
export type Scene = { d: Design; sheet: number; parts: { p: Part; box: Box }[]; pins: End[]; groups: Island[]; tags: Tag[]; joints: P[]; loose: P[]; free: End[]; netOf: Map<string, string> };
export function sceneOf(d: Design, book: Book, sheet: number): Scene {
  const pins = pinsOn(d, book, sheet), groups = islands(d, book, sheet, pins), s = d.sheets[sheet], of = netOf(d);
  return { d, sheet, pins, groups, netOf: of, parts: d.parts.filter((p) => p.symbol?.sheet === sheet && drawn(p)).map((p) => ({ p, box: room(book, p) })), tags: tags(d, book, sheet, groups), joints: joints(s, pins), loose: loose(s, pins), free: groups.filter((g) => g.pins.length === 1 && !g.wires.length && !g.labels.length && !of.has(pinKey(g.pins[0]))).map((g) => g.pins[0]).filter((e) => e.does !== "unused") };
}
export function span(sc: Scene): Box | null {
  const s = sc.d.sheets[sc.sheet], l = [...sc.parts.map((x) => x.box), ...s.wires.map((w) => boxOf(w.path)), ...s.labels.map(labelBox), ...s.notes.map(noteBox), ...sc.tags.filter((t) => !t.along).map(labelBox)];
  return l.length ? boxOf(l.flatMap((b): P[] => [[b[0], b[1]], [b[2], b[3]]])) : null;
}
export const NOTE = 2;
export function noteBox(n: Label): Box { const l = n.text.split("\n"); return [n.at[0], n.at[1] - (l.length - 1) * NOTE * 1.35 - NOTE * 0.5, n.at[0] + Math.max(2, ...l.map((t) => wide(t, NOTE))), n.at[1] + NOTE * 0.8]; }

export type Tones = { ink: string; soft: string; body: string; wire: string; label: string; ground: string; supply: string; note: string; chosen: string; glow: string; paper: string; bad: string; warn: string; accent: string };
export const tones = (dark: boolean): Tones => dark
  ? { ink: "#e6e6ea", soft: "#9a9aa6", body: "rgba(255,255,255,.045)", wire: "#63c98a", label: "#7fb0ff", ground: "#b9b9c4", supply: "#ff9a7a", note: "#a6a6b0", chosen: "#7ab0ff", glow: "rgba(122,176,255,.28)", paper: "#17181b", bad: "#ff6b61", warn: "#f0b45a", accent: "#ff855f" }
  : { ink: "#26262b", soft: "#74747f", body: "rgba(255,255,255,.8)", wire: "#1c7a4e", label: "#2765c4", ground: "#4a4a55", supply: "#b03312", note: "#65656e", chosen: "#2468d8", glow: "rgba(36,104,216,.2)", paper: "#eef0f4", bad: "#d8342a", warn: "#b97406", accent: "#e4572e" };

const shapes = new WeakMap<Symbol, { path: Path2D; boxes: Path2D; named: boolean }>();
/** The symbol's lines, kept for the next time. Shapes that close are filled. */
function shape(s: Symbol) {
  let x = shapes.get(s); if (x) return x; const path = new Path2D(), boxes = new Path2D(); let named = false;
  for (const l of s.lines) { const shut = l.length > 3 && Math.abs(l[0][0] - l.at(-1)![0]) < 1e-3 && Math.abs(l[0][1] - l.at(-1)![1]) < 1e-3; if (shut && l.length === 5 && l.every((p, i) => !i || p[0] === l[i - 1][0] || p[1] === l[i - 1][1])) named = true; for (const q of shut ? [path, boxes] : [path]) { l.forEach((p, i) => (i ? q.lineTo(...p) : q.moveTo(...p))); if (shut) q.closePath(); } }
  for (const [c, r] of s.circles) { path.moveTo(c[0] + r, c[1]); path.arc(c[0], c[1], r, 0, Math.PI * 2); }
  shapes.set(s, (x = { path, boxes, named: named && s.pins.length > 2 })); return x;
}
const at = (g: CanvasRenderingContext2D, e: Eye, s: Spot, f: () => void) => { g.save(); const p = toScreen(e, s.at); g.translate(...p); g.scale(e.k, -e.k); g.rotate((s.turn * Math.PI) / 180); if (s.mirror) g.scale(-1, 1); f(); g.restore(); };
const font = (px: number, bold = false) => `${bold ? 600 : 450} ${px.toFixed(1)}px Inter, -apple-system, "SF Pro Text", system-ui, sans-serif`;

export type How = { t: Tones; parts: Set<number>; wires?: Set<number>; labels?: Set<number>; notes?: Set<number>; nets: Set<string>; /** Hidden while it is being typed over. */ hide?: string; ghost?: boolean };

function text(g: CanvasRenderingContext2D, e: Eye, t: string, p: P, h: number, color: string, align: CanvasTextAlign = "left", turn = 0, bold = false) {
  const px = h * e.k; if (px < 3.2) return; const q = toScreen(e, p); g.font = font(px, bold); g.fillStyle = color; g.textAlign = align; g.textBaseline = "middle"; if (!turn) { g.fillText(t, q[0], q[1]); return; } g.save(); g.translate(...q); g.rotate((-turn * Math.PI) / 180); g.fillText(t, 0, 0); g.restore();
}
/** A supply, a ground or a name in a flag, at the end of a wire. */
export function drawLabel(g: CanvasRenderingContext2D, e: Eye, l: Label, t: Tones, color?: string, faint = false) {
  const k = signOf(l.text), c = color ?? (k === "flag" ? t.label : k === "ground" ? t.ground : t.supply), s: Spot = { sheet: 0, at: l.at, turn: l.turn, mirror: false }, q = Math.round(l.turn / 90) & 3; g.strokeStyle = c; g.lineWidth = Math.max(1, e.k * 0.16);
  if (k === "flag") {
    const w = wide(l.text) + 2.4, h = 1.1; at(g, e, s, () => { g.lineWidth = Math.max(1 / e.k, 0.13); g.beginPath(); g.moveTo(0, 0); g.lineTo(1, h); g.lineTo(w, h); g.lineTo(w, -h); g.lineTo(1, -h); g.closePath(); g.fillStyle = faint ? "transparent" : t.body; g.fill(); if (faint) g.setLineDash([0.6, 0.5]); g.stroke(); });
    const mid = put(s, [w / 2 + 0.35, 0]); text(g, e, l.text, mid, TEXT * 0.92, c, "center", q % 2 ? 90 : 0); return;
  }
  const G = GRID; at(g, e, s, () => {
    g.lineWidth = Math.max(1 / e.k, 0.18); g.beginPath();
    if (k === "ground") { g.moveTo(0, 0); g.lineTo(0, -G * 0.55); for (const [y, w] of [[-G * 0.55, 1.35], [-G * 0.75, 0.85], [-G * 0.95, 0.35]]) { g.moveTo(-w, y); g.lineTo(w, y); } } else { g.moveTo(0, 0); g.lineTo(0, G * 0.8); g.moveTo(-1.2, G * 0.8); g.lineTo(1.2, G * 0.8); }
    g.stroke();
  });
  // The plain ground sign says enough by itself.
  if (k === "ground" && /^gnd$/i.test(l.text)) return;
  const off = k === "ground" ? -G * 0.95 - 1.1 : G * 0.8 + 1.1, p = put(s, [0, off]); if (q % 2 === 0) text(g, e, l.text, p, TEXT * 0.92, c, "center"); else { const v = put({ ...s, at: [0, 0] }, [0, off]); text(g, e, l.text, [l.at[0] + v[0] - Math.sign(v[0]) * 0.8, l.at[1]], TEXT * 0.92, c, v[0] > 0 ? "left" : "right"); }
}

export function drawPart(g: CanvasRenderingContext2D, e: Eye, book: Book, p: Part, h: How) {
  const s = book.of(p), x = shape(s), spot = p.symbol!, on = h.parts.has(p.id), t = h.t, ink = on ? t.chosen : h.ghost ? t.accent : p.skip ? t.soft : t.ink;
  if (on) { const b = grow(body(book, p), 1), a = toScreen(e, [b[0], b[3]]), c = toScreen(e, [b[2], b[1]]); g.fillStyle = t.glow; g.beginPath(); g.roundRect(a[0], a[1], c[0] - a[0], c[1] - a[1], Math.min(8, e.k)); g.fill(); }
  at(g, e, spot, () => { g.fillStyle = t.body; g.fill(x.boxes); g.strokeStyle = ink; g.lineWidth = Math.max(1 / e.k, 0.2); g.lineJoin = "round"; g.lineCap = "round"; if (p.skip) g.setLineDash([0.8, 0.6]); g.stroke(x.path); });
  const w = words(book, p); if (h.hide !== `name${p.id}`) text(g, e, p.name, w.name.at, TEXT, on ? t.chosen : t.ink, w.name.align, 0, true); if (p.value && h.hide !== `value${p.id}`) text(g, e, p.value, w.value.at, TEXT, on ? t.chosen : t.soft, w.value.align);
  if (!x.named || e.k * 1.2 < 3.2) return;
  const b = body(book, p); for (const q of ends(book, p)) {
    const v = way(q.turn), edge: P = v[0] ? [v[0] > 0 ? b[2] : b[0], q.at[1]] : [q.at[0], v[1] > 0 ? b[3] : b[1]], flat = v[0] !== 0;
    if (q.name && q.name !== q.pin) text(g, e, q.name, [edge[0] - v[0] * 0.7, edge[1] - v[1] * 0.7], 1.25, on ? t.chosen : t.ink, v[0] ? (v[0] > 0 ? "right" : "left") : v[1] > 0 ? "right" : "left", flat ? 0 : 90);
    text(g, e, q.pin, flat ? [edge[0] + v[0] * 0.3, q.at[1] + 0.75] : [q.at[0] - 0.75, edge[1] + v[1] * 0.3], 0.95, t.soft, v[0] ? (v[0] > 0 ? "left" : "right") : v[1] > 0 ? "left" : "right", flat ? 0 : 90);
  }
}

/** Lines through a set of paths, in one stroke. */
export function lines(g: CanvasRenderingContext2D, e: Eye, l: P[][], color: string, wide_: number) {
  if (!l.length) return; g.strokeStyle = color; g.lineWidth = wide_; g.lineJoin = "round"; g.lineCap = "round"; g.beginPath(); for (const path of l) path.forEach((p, i) => { const q = toScreen(e, p); if (i) g.lineTo(...q); else g.moveTo(...q); }); g.stroke();
}
export function dots(g: CanvasRenderingContext2D, e: Eye, l: P[], color: string, r: number) { if (!l.length) return; g.fillStyle = color; g.beginPath(); for (const p of l) { const q = toScreen(e, p); g.moveTo(q[0] + r, q[1]); g.arc(q[0], q[1], r, 0, Math.PI * 2); } g.fill(); }

export function grid(g: CanvasRenderingContext2D, e: Eye, dark: boolean) {
  let q = GRID; while (q * e.k < 9) q *= 5; const a = toWorld(e, [0, e.H]), b = toWorld(e, [e.W, 0]); g.fillStyle = dark ? "rgba(255,255,255,.13)" : "rgba(20,25,45,.17)"; const r = Math.min(1.1, Math.max(0.6, q * e.k * 0.05));
  for (let x = Math.ceil(a[0] / q); x * q < b[0]; x++) for (let y = Math.ceil(a[1] / q); y * q < b[1]; y++) { const p = toScreen(e, [x * q, y * q]), z = x % 5 === 0 && y % 5 === 0 ? r * 1.5 : r; g.fillRect(p[0] - z, p[1] - z, z * 2, z * 2); }
}

/** The whole sheet. */
export function drawScene(g: CanvasRenderingContext2D, e: Eye, book: Book, sc: Scene, h: How) {
  const s = sc.d.sheets[sc.sheet], t = h.t, lo = toWorld(e, [0, e.H]), hi = toWorld(e, [e.W, 0]), seen: Box = [lo[0], lo[1], hi[0], hi[1]], w = Math.max(1.2, e.k * 0.2), plain: P[][] = [], picked: P[][] = [], chosen: P[][] = [];
  s.wires.forEach((x, i) => { if (!meets(boxOf(x.path), seen, 1)) return; (h.wires?.has(i) ? chosen : h.nets.has(x.net) ? picked : plain).push(x.path); });
  lines(g, e, [...picked, ...chosen], t.glow, w + Math.max(5, e.k * 0.9)); lines(g, e, plain, t.wire, w); lines(g, e, [...picked, ...chosen], t.chosen, w * 1.25);
  for (const { p, box } of sc.parts) if (meets(box, seen, 1)) drawPart(g, e, book, p, h);
  const lit = (n: string) => (h.nets.has(n) ? t.chosen : undefined);
  s.labels.forEach((l, i) => { if (h.hide !== `label${i}` && meets(labelBox(l), seen, 2)) drawLabel(g, e, l, t, h.labels?.has(i) ? t.chosen : lit(l.text)); });
  for (const l of sc.tags) { if (!meets([l.at[0] - 1, l.at[1] - 1, l.at[0] + 1, l.at[1] + 1], seen, 20)) continue; if (l.along) { const flat = l.turn === 0; text(g, e, l.text, flat ? [l.at[0], l.at[1] + 1] : [l.at[0] - 1, l.at[1]], TEXT * 0.85, lit(l.text) ?? t.label, "center", flat ? 0 : 90); } else drawLabel(g, e, l, t, lit(l.text), true); }
  const free = sc.free.map((x) => x.at), r = Math.max(2, e.k * 0.38);
  if (e.k > 1.6 && free.length) { g.strokeStyle = t.soft; g.lineWidth = 1; g.beginPath(); for (const p of free) { const q = toScreen(e, p); g.moveTo(q[0] + r, q[1]); g.arc(q[0], q[1], r, 0, Math.PI * 2); } g.stroke(); }
  if (sc.loose.length) { g.strokeStyle = t.warn; g.lineWidth = 1.3; g.beginPath(); for (const p of sc.loose) { const q = toScreen(e, p); g.rect(q[0] - r, q[1] - r, r * 2, r * 2); } g.stroke(); }
  dots(g, e, sc.joints, t.wire, Math.max(2, e.k * 0.45));
  s.notes.forEach((n, i) => { if (h.hide === `note${i}` || !meets(noteBox(n), seen, 1)) return; const on = h.notes?.has(i); n.text.split("\n").forEach((l, k) => text(g, e, l, [n.at[0], n.at[1] - k * NOTE * 1.35], NOTE, on ? t.chosen : t.note)); });
}
