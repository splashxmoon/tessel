/** What the board shop page works out by itself. The files, the figures and the findings come from src/board/fab.rs. */
import type { Design, Finding, P } from "../types.ts";

export type Limit = { two: number; more: number; from: string; date: string };
export type Shop = {
  id: string; name: string; about: string; mask: number;
  track: Limit; gap: Limit; drill: Limit; widest: Limit | null; bare: Limit | null; via_ring: Limit; pad_ring: Limit; via_apart: Limit; hole_apart: Limit;
  web: Limit; silk: Limit; letters: Limit | null; silk_gap: Limit | null; edge: Limit;
  smallest: number; largest: [P, P]; layers: number[]; thick: [number[], number[]]; from: string; date: string;
};
export type Kind = "copper" | "mask" | "paste" | "silk" | "edge" | "plated" | "bare" | "table";
export type File = { name: string; title: string; about: string; kind: Kind; /** On the back, on the front, or neither. */ back: boolean | null; layer: number | null; bytes: number; path: string; text: string };
export type Look = { files: File[]; findings: Finding[]; notes: string[]; box: [P, P]; edge: string };
export type Lost = { says: string; count: number }[];

export const mm = (x: number) => `${+x.toFixed(3)} mm`;

/** What the shop says it can make, for this many layers, each with where it says so. */
export function limits(s: Shop, layers: number): { label: string; value: string; from: string; date: string }[] {
  const many = layers > 2, big = s.largest[many ? 1 : 0], out: { label: string; value: string; from: string; date: string }[] = [];
  const put = (label: string, l: Limit | null) => { if (l) out.push({ label, value: mm(many ? l.more : l.two), from: l.from, date: l.date }); };
  const whole = (label: string, value: string) => out.push({ label, value, from: s.from, date: s.date });
  put("Thinnest track", s.track); put("Smallest gap", s.gap); put("Copper to the edge", s.edge);
  put("Smallest hole", s.drill); put("Largest hole", s.widest); put("Smallest hole without copper", s.bare);
  put("Copper round a via's hole", s.via_ring); put("Copper round a leg's hole", s.pad_ring); put("Between holes of vias", s.via_apart); put("Between other holes", s.hole_apart);
  put("Thinnest strip of solder mask", s.web); put("Thinnest printed line", s.silk); put("Smallest printed letters", s.letters); put("Printing to pads", s.silk_gap);
  whole("Largest board", `${+big[0].toFixed(1)} by ${mm(big[1])}`); whole("Smallest side", mm(s.smallest)); whole("Copper layers", s.layers.join(", ")); whole("Thickness", `${s.thick[many ? 1 : 0].join(", ")} mm`);
  return out;
}

const RULES: Record<string, string> = {
  size: "Board size", layers: "Copper layers", thickness: "Board thickness", track: "Thin track", gap: "Copper too close", edge: "Copper near the edge", drill: "Size of a hole", ring: "Copper round a hole",
  holes: "Holes too close", mask: "Thin solder mask", silk: "Printing on pads", letters: "Small letters",
};
export const ruleName = (rule: string) => RULES[rule] ?? rule;
export const refused = (l: Finding[]) => l.filter((f) => f.bad).length;

/** One line for the head of the findings. */
export function verdict(l: Finding[], shop: string): string {
  const bad = refused(l), rest = l.length - bad;
  if (bad) return `${shop} would refuse ${bad === 1 ? "1 thing" : `${bad} things`} here${rest ? `, and ${rest} more to look at` : ""}.`;
  return rest ? `Nothing ${shop} would refuse, and ${rest === 1 ? "1 thing" : `${rest} things`} to look at.` : `Nothing found that ${shop} would refuse.`;
}

export const size = (n: number) => (n < 1000 ? `${n} bytes` : n < 1e6 ? `${Math.round(n / 1000)} kB` : `${(n / 1e6).toFixed(1)} MB`);

/** Where the picture stands: pixels for a millimetre, and where 0, 0 of the board is in the window. */
export type View = { k: number; x: number; y: number };
/** The whole board in the free part of the window, under the strip of pages and this page's own bar. `flip`: seen from the back. */
export function fit([lo, hi]: [P, P], w: number, h: number, inset: { left: number; right: number }, flip: boolean): View {
  const pad = 48, top = 176, room = [Math.max(80, w - inset.left - inset.right - 2 * pad), Math.max(80, h - top - pad)];
  const wide = Math.max(hi[0] - lo[0], 0.1), high = Math.max(hi[1] - lo[1], 0.1), k = Math.min(room[0] / wide, room[1] / high);
  const mx = (lo[0] + hi[0]) / 2, my = (lo[1] + hi[1]) / 2, cx = inset.left + pad + room[0] / 2, cy = top + room[1] / 2;
  return { k, x: cx - (flip ? -mx : mx) * k, y: cy + my * k };
}
/** Closer or further, with the place under the pointer staying where it is. */
export function zoom(v: View, by: number, at: P): View {
  const k = Math.min(4000, Math.max(0.2, v.k * by)), f = k / v.k;
  return { k, x: at[0] - (at[0] - v.x) * f, y: at[1] - (at[1] - v.y) * f };
}
/** A place on the board brought to the middle of the free part. */
export function centre(v: View, p: P, w: number, h: number, inset: { left: number; right: number }, flip: boolean): View {
  const k = Math.max(v.k, 40);
  return { k, x: inset.left + (w - inset.left - inset.right) / 2 - (flip ? -p[0] : p[0]) * k, y: h / 2 + p[1] * k };
}

export const empty = (d: Design) => !d.parts.length && !d.board.outline.length && !d.nets.length;
/** The same thing lost many times is one line. */
export const lostLine = (l: Lost[number]) => (l.count > 1 ? `${l.says} (${l.count})` : l.says);
