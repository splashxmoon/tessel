/** The sums behind the drawings of a component: how much room it takes and what is written where. */
import type { Footprint, P, Symbol } from "../types";

/** Left, bottom, right, top, with y up as in the design. */
export type Box = [number, number, number, number];
const around = (points: P[], more: number): Box => points.length ? [
  Math.min(...points.map((p) => p[0])) - more, Math.min(...points.map((p) => p[1])) - more,
  Math.max(...points.map((p) => p[0])) + more, Math.max(...points.map((p) => p[1])) + more,
] : [-1, -1, 1, 1];

export const symbolBox = (s: Symbol): Box => around([
  ...s.lines.flat(), ...s.pins.map((p) => p.at),
  ...s.circles.flatMap(([c, r]): P[] => [[c[0] - r, c[1] - r], [c[0] + r, c[1] + r]]),
], 1.6);
export const footprintBox = (f: Footprint): Box => around([
  ...f.court, ...f.silk.flat(),
  ...f.pads.flatMap((p): P[] => { const r = Math.hypot(...p.size) / 2, s = p.turn % 90 ? [r, r] : p.turn % 180 ? [p.size[1] / 2, p.size[0] / 2] : [p.size[0] / 2, p.size[1] / 2]; return [[p.at[0] - s[0], p.at[1] - s[1]], [p.at[0] + s[0], p.at[1] + s[1]]]; }),
], 0.3);
/** An svg's viewBox, where y goes down. */
export const view = ([l, b, r, t]: Box) => [l, -t, r - l, t - b].map((v) => +v.toFixed(3)).join(" ");
export const path = (l: P[]) => l.map((p, i) => `${i ? "L" : "M"}${p[0]} ${-p[1]}`).join("");

/** Whether the names of the pins are written inside: on a box, not on a transistor. */
export const named = (s: Symbol) => {
  const box = s.lines.find((l) => l.length === 5 && l[0][0] === l[4][0] && l[0][1] === l[4][1]);
  return !!box && s.pins.length > 2 && s.pins.every((p) => p.turn === 0 || p.turn === 180) && s.pins.some((p) => p.name && p.name !== p.pin);
};
/** Where a pin's line meets the part, for its name: the end of the line that starts at the pin. */
export const inner = (s: Symbol, at: P): P => {
  const same = (a: P, b: P) => Math.hypot(a[0] - b[0], a[1] - b[1]) < 1e-6;
  const l = s.lines.find((l) => l.length === 2 && (same(l[0], at) || same(l[1], at)));
  return l ? (same(l[0], at) ? l[1] : l[0]) : at;
};
/** Height of a pad's number, or 0 when it would be too small to read beside the whole. */
export const lettering = (size: P, letters: number, box: Box) => {
  const h = Math.min(size[1] * 0.7, size[0] / Math.max(1, letters) * 1.3, 1.2);
  return h > Math.max(box[2] - box[0], box[3] - box[1]) / 45 ? +h.toFixed(3) : 0;
};
const mm = (v: number) => String(+v.toFixed(2));
export const told = (f: Footprint) => {
  const pads = f.pads.filter((p) => !p.bare).length, wide = f.court.length ? Math.max(...f.court.map((p) => p[0])) - Math.min(...f.court.map((p) => p[0])) : 0;
  const deep = f.court.length ? Math.max(...f.court.map((p) => p[1])) - Math.min(...f.court.map((p) => p[1])) : 0;
  return `${pads ? `${pads} ${pads === 1 ? "pad" : "pads"}` : "No pads"}, takes ${mm(wide)} x ${mm(deep)} mm`;
};
/** The person's own footprints a part can also stand on: they have a pad for each of its pins. */
export const alsoFits = (s: Symbol, own: Footprint[]) => own.filter((f) => s.pins.every((p) => f.pads.some((q) => q.pin === p.pin))).map((f) => f.name);
/** The name a rating is shown under. */
export const ratingName = (key: string) => ({
  voltage: "Voltage", current: "Current", power: "Power", supply: "Supply", supply_current: "Supply current", output: "Output", input: "Input",
  dropout: "Needs above its output", theta_ja: "Warms by", max_temp: "Chip at most", tolerance: "Tolerance", dielectric: "Dielectric",
} as Record<string, string>)[key] ?? key[0].toUpperCase() + key.slice(1).replace(/_/g, " ");
export const ratingValue = (key: string, v: string) => key === "theta_ja" ? `${v} °C a watt` : key === "max_temp" ? `${v} °C` : v;
/** The first few of a list that may be hundreds long. */
export const some = (l: string[], most: number, more: string) => l.length <= most ? l : [...l.slice(0, most), `and ${l.length - most} more${more}`];
