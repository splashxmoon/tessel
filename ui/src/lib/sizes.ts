/** Threads by size, as src/kit.rs and src/holes.rs have them (the sources are named there): diameter, pitch and tap drill in mm. */
import { dot, type Spot, type V3 } from "./spots.ts";
import { lineOf } from "./measure.ts";

const inch = (d: number, tpi: number, tap: number): [number, number, number] => [d * 25.4, 25.4 / tpi, tap * 25.4];
export const SIZES: Record<string, [number, number, number]> = {
  "M1.6": [1.6, 0.35, 1.25], "M2": [2, 0.4, 1.6], "M2.5": [2.5, 0.45, 2.05], "M3": [3, 0.5, 2.5], "M4": [4, 0.7, 3.3], "M5": [5, 0.8, 4.2], "M6": [6, 1, 5], "M8": [8, 1.25, 6.8], "M10": [10, 1.5, 8.5], "M12": [12, 1.75, 10.2],
  "M14": [14, 2, 12], "M16": [16, 2, 14], "M20": [20, 2.5, 17.5], "M24": [24, 3, 21],
  "#4-40": inch(0.112, 40, 0.089), "#6-32": inch(0.138, 32, 0.1065), "#8-32": inch(0.164, 32, 0.136), "#10-24": inch(0.19, 24, 0.1495), "#10-32": inch(0.19, 32, 0.159),
  "1/4-20": inch(0.25, 20, 0.201), "1/4-28": inch(0.25, 28, 0.213), "5/16-18": inch(0.3125, 18, 0.257), "5/16-24": inch(0.3125, 24, 0.272), "3/8-16": inch(0.375, 16, 0.3125), "3/8-24": inch(0.375, 24, 0.332), "1/2-13": inch(0.5, 13, 0.4219), "1/2-20": inch(0.5, 20, 0.4531),
};
/** The sizes that go on a round face, the closest first. The core has the last word. */
export function fitting(s: Spot): { hole: boolean; r: number; list: string[] } | null {
  const l = s.kind === "face" ? lineOf(s) : null;
  if (!l || l.r === null) return null;
  const off = s.p.map((v, k) => v - l.p[k]) as V3, hole = dot(off, s.n) < 0, d = 2 * l.r;
  const by = ([o, p, tap]: [number, number, number]) => (hole ? (d >= tap - 0.15 * p - 0.02 && d <= tap + 0.35 * p ? Math.abs(d - tap) : Infinity) : Math.abs(d - o) <= 0.25 * p ? Math.abs(d - o) : Infinity);
  return { hole, r: l.r, list: Object.keys(SIZES).filter((k) => by(SIZES[k]) < Infinity).sort((a, b) => by(SIZES[a]) - by(SIZES[b])) };
}
export type Thread = { name: string; part: number; p: V3; n: V3; d: number; pitch: number; depth: number; hole: boolean; real: boolean };
/** Rings at the pitch where a thread is only marked, as pieces of line. A cut one shows itself. */
export function rings(list: Thread[]): Float32Array {
  const out: number[] = [];
  for (const t of list) {
    if (t.real) continue;
    const n = t.n, u0: V3 = Math.abs(n[2]) > 0.9 ? [1, 0, 0] : [0, 0, 1], k = dot(u0, n), u = u0.map((x, i) => x - k * n[i]) as V3, l = Math.hypot(...u);
    u.forEach((x, i) => (u[i] = x / l));
    const v: V3 = [n[1] * u[2] - n[2] * u[1], n[2] * u[0] - n[0] * u[2], n[0] * u[1] - n[1] * u[0]];
    // On a rod just outside it, in a hole just inside its wall, so that the lines show.
    const r = t.hole ? (t.d / 2 - 0.5413 * t.pitch) * 0.985 : (t.d / 2) * 1.004, turns = Math.min(200, Math.max(1, Math.floor(t.depth / t.pitch))), step = t.depth / turns, parts = 36;
    const at = (a: number, h: number) => t.p.map((x, i) => x + (u[i] * Math.cos(a) + v[i] * Math.sin(a)) * r - n[i] * h);
    for (let i = 0; i < turns; i++) for (let j = 0; j < parts; j++) out.push(...at((j / parts) * 2 * Math.PI, step * (i + j / parts)), ...at(((j + 1) / parts) * 2 * Math.PI, step * (i + (j + 1) / parts)));
  }
  return new Float32Array(out);
}
