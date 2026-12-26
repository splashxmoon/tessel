/** Boards to test and to measure with. */
import type { Design, Footprint, P, Part, Track, Via } from "../types.ts";
import type { Shapes } from "./world.ts";

const box = (w: number, h: number): P[] => [[-w, -h], [w, -h], [w, h], [-w, h]];
const pad = (pin: string, x: number, y: number, w: number, h: number, drill = 0, round = 0.1) => ({ pin, at: [x, y] as P, size: [w, h] as P, turn: 0, round, drill, bare: false });
const two = (name: string, x: number, w: number, h: number): Footprint => ({ name, pads: [pad("1", -x, 0, w, h), pad("2", x, 0, w, h)], silk: [[[-0.2, h / 2 + 0.1], [0.2, h / 2 + 0.1]], [[-0.2, -h / 2 - 0.1], [0.2, -h / 2 - 0.1]]], court: box(x + w / 2 + 0.25, h / 2 + 0.25), body: [2 * x, h, 0.5] });
const row = (name: string, side: number, x: number, w: number, h: number, step: number, drill = 0): Footprint => {
  const y = (i: number) => ((side - 1) / 2 - i) * step, top = ((side - 1) / 2) * step + h / 2;
  return { name, pads: [...Array.from({ length: side }, (_, i) => pad(String(i + 1), -x, y(i), w, h, drill, drill ? h / 2 : 0.05)), ...Array.from({ length: side }, (_, i) => pad(String(side + i + 1), x, y(side - 1 - i), w, h, drill, drill ? h / 2 : 0.05))], silk: [box(x - w / 2 - 0.2, top), [[-0.5, top], [0, top - 0.5], [0.5, top]]], court: box(x + w / 2 + 0.25, top + 0.25), body: [2 * x - w, 2 * top, 1.5] };
};
export const shapes: Shapes = new Map([two("0603", 0.8, 0.9, 0.95), two("0805", 0.95, 1, 1.4), row("SOIC-8", 4, 2.7, 1.5, 0.6, 1.27), row("DIP-8", 4, 3.81, 1.6, 1.6, 2.54, 0.8), row("TSSOP-20", 10, 2.8, 1.4, 0.4, 0.65)].map((f) => [f.name, f]));
export const part = (id: number, name: string, footprint: string, at: P | null, turn = 0, back = false): Part => ({ id, name, kind: "", value: "", footprint, fields: {}, skip: false, symbol: null, place: at && { at, turn, back, fixed: false } });
export const design = (parts: Part[], nets: Record<string, string[]>, tracks: Track[] = [], vias: Via[] = []): Design => ({
  name: "Test", parts, nets: Object.entries(nets).map(([name, pins]) => ({ name, class: "", pins: pins.map((p) => { const [a, b] = p.split("."); return { part: parts.find((x) => x.name === a)!.id, pin: b }; }) })), sheets: [],
  board: { outline: [[[-20, -20], [20, -20], [20, 20], [-20, 20]]], thickness: 1.6, layers: 2, copper: 0.035, tracks, vias, zones: [], texts: [] },
  rules: { clearance: 0.2, track: 0.2, drill: 0.3, via: 0.6, edge: 0.3, classes: {} },
});
export const track = (net: string, path: P[], layer = 0, width = 0.2): Track => ({ net, layer, width, path, fixed: false });

/** A made up board of a set size: rows of parts, most of them joined by tracks. */
export function big(parts = 300, pieces = 3000): Design {
  let seed = 7; const any = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const kinds = ["0603", "0603", "0805", "0603", "SOIC-8", "0603", "TSSOP-20", "0805"], wide = Math.ceil(Math.sqrt(parts * 1.5)), list: Part[] = [];
  for (let i = 0; i < parts; i++) list.push(part(i + 1, (kinds[i % 8].startsWith("0") ? (i % 2 ? "C" : "R") : "U") + (i + 1), kinds[i % 8], [4 + (i % wide) * 8, 5 + Math.floor(i / wide) * 9], [0, 90, 180, 270][Math.floor(any() * 4)], any() < 0.15));
  const pins = list.flatMap((p) => shapes.get(p.footprint)!.pads.map((q) => ({ part: p.id, pin: q.pin }))), nets: Design["nets"] = [{ name: "GND", class: "", pins: [] }, { name: "3V3", class: "Power", pins: [] }];
  let left = 0; for (const q of pins) { const r = any(); if (r < 0.18) nets[0].pins.push(q); else if (r < 0.28) nets[1].pins.push(q); else { if (!left) { nets.push({ name: `N${nets.length - 1}`, class: "", pins: [] }); left = 2 + Math.floor(any() * 2); } nets[nets.length - 1].pins.push(q); left--; } }
  const tracks: Track[] = [], vias: Via[] = [], W = wide * 8, H = Math.ceil(parts / wide) * 9; let n = 0;
  while (n < pieces) { const net = nets[Math.floor(any() * nets.length)].name; let p: P = [Math.round(any() * W * 2) / 2, Math.round(any() * H * 2) / 2]; const path = [p], layer = any() < 0.5 ? 0 : 1, many = 2 + Math.floor(any() * 5); for (let i = 0; i < many; i++) { const l = 1 + Math.floor(any() * 4), t = Math.floor(any() * 8) * 45, u: P = [Math.round(Math.cos((t * Math.PI) / 180)) * l, Math.round(Math.sin((t * Math.PI) / 180)) * l]; p = [Math.max(0, Math.min(W, p[0] + u[0])), Math.max(0, Math.min(H, p[1] + u[1]))]; path.push(p); } n += many; tracks.push(track(net, path, layer)); if (any() < 0.4) vias.push({ net, at: p, drill: 0.3, size: 0.6, fixed: false }); }
  const d = design(list, {}, tracks, vias);
  return { ...d, nets, board: { ...d.board, outline: [[[-3, -3], [W + 3, -3], [W + 3, H + 3], [-3, H + 3]]] }, rules: { ...d.rules, classes: { Power: { clearance: null, track: 0.4, amps: 1, ohms: null } } } };
}
