/** Limits and fits to ISO 286, and general tolerances to ISO 2768-1. Millimetres; the tables are in micrometres. */

/** Upper ends of the size ranges. */
export const SIZES = [3, 6, 10, 18, 30, 50, 80, 120, 180, 250, 315, 400, 500];
/** Tolerance grades IT4 to IT13. */
export const IT: Record<number, number[]> = {
  4: [3, 4, 4, 5, 6, 7, 8, 10, 12, 14, 16, 18, 20],
  5: [4, 5, 6, 8, 9, 11, 13, 15, 18, 20, 23, 25, 27],
  6: [6, 8, 9, 11, 13, 16, 19, 22, 25, 29, 32, 36, 40],
  7: [10, 12, 15, 18, 21, 25, 30, 35, 40, 46, 52, 57, 63],
  8: [14, 18, 22, 27, 33, 39, 46, 54, 63, 72, 81, 89, 97],
  9: [25, 30, 36, 43, 52, 62, 74, 87, 100, 115, 130, 140, 155],
  10: [40, 48, 58, 70, 84, 100, 120, 140, 160, 185, 210, 230, 250],
  11: [60, 75, 90, 110, 130, 160, 190, 220, 250, 290, 320, 360, 400],
  12: [100, 120, 150, 180, 210, 250, 300, 350, 400, 460, 520, 570, 630],
  13: [140, 180, 220, 270, 330, 390, 460, 540, 630, 720, 810, 890, 970],
};
/** Fundamental deviations of shafts: the upper one for d to h, the lower one from k on. */
export const SHAFT: Record<string, number[]> = {
  d: [-20, -30, -40, -50, -65, -80, -100, -120, -145, -170, -190, -210, -230],
  e: [-14, -20, -25, -32, -40, -50, -60, -72, -85, -100, -110, -125, -135],
  f: [-6, -10, -13, -16, -20, -25, -30, -36, -43, -50, -56, -62, -68],
  g: [-2, -4, -5, -6, -7, -9, -10, -12, -14, -15, -17, -18, -20],
  h: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  k: [0, 1, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4, 5],
  m: [2, 4, 6, 7, 8, 9, 11, 13, 15, 17, 20, 21, 23],
  n: [4, 8, 10, 12, 15, 17, 20, 23, 27, 31, 34, 37, 40],
  p: [6, 12, 15, 18, 22, 26, 32, 37, 43, 50, 56, 62, 68],
};
/** Letters whose size ranges are finer. */
const FINE = [3, 6, 10, 14, 18, 24, 30, 40, 50, 65, 80, 100, 120, 140, 160, 180, 200, 225, 250, 280, 315, 355, 400, 450, 500];
const FINER: Record<string, number[]> = {
  c: [-60, -70, -80, -95, -95, -110, -110, -120, -130, -140, -150, -170, -180, -200, -210, -230, -240, -260, -280, -300, -330, -360, -400, -440, -480],
  r: [10, 15, 19, 23, 23, 28, 28, 34, 34, 41, 43, 51, 54, 63, 65, 68, 77, 80, 84, 94, 98, 108, 114, 126, 132],
  s: [14, 19, 23, 28, 28, 35, 35, 43, 43, 53, 59, 71, 79, 92, 100, 108, 122, 130, 140, 158, 170, 190, 208, 232, 252],
  u: [18, 23, 28, 33, 33, 41, 48, 60, 70, 87, 102, 124, 144, 170, 190, 210, 236, 258, 284, 315, 350, 390, 435, 490, 540],
};
const LETTERS = [...Object.keys(FINER).slice(0, 1), ...Object.keys(SHAFT), ...Object.keys(FINER).slice(1), "js"];
/** The lowest and highest deviation, mm, of a zone such as H7 (a hole) or g6 (a shaft) on a size in mm. */
export function zone(z: string, size: number): [number, number] {
  const m = z.trim().match(/^([A-Za-z]{1,2})(\d{1,2})$/), l = m?.[1].toLowerCase() ?? "", g = +(m?.[2] ?? 0), hole = !!m && m[1] === m[1].toUpperCase();
  if (!m || !LETTERS.includes(l) || (m[1] !== l && !hole) || g < 5 || g > 13) throw new Error(`"${z}" is not a tolerance zone Tessel knows. Holes are capitals (H7), shafts small letters (g6): ${LETTERS.join(" ")}, grades 5 to 13.`);
  if (!(size > 0 && size <= 500)) throw new Error("ISO 286 fits here cover sizes above 0 and up to 500 mm.");
  const i = SIZES.findIndex((s) => size <= s), it = IT[g][i], um = (a: number, b: number): [number, number] => [a / 1000 || 0, b / 1000 || 0];
  if (l === "js") return um(-it / 2, it / 2);
  const dev = FINER[l] ? FINER[l][FINE.findIndex((s) => size <= s)] : SHAFT[l][i], low = "cdefgh".includes(l);
  if (!hole) return low ? um(dev - it, dev) : l === "k" && (g < 4 || g > 7) ? um(0, it) : um(dev, dev + it);
  if (low) return um(-dev, -dev + it);
  // Tight holes sit a little higher than the mirror of the shaft, so that a hole one grade coarser gives the same fit.
  const near = l === "k" || l === "m" || l === "n" ? 8 : 7, lift = size > 3 && g <= near ? it - IT[g - 1][i] : 0;
  let top = -dev + lift;
  if (l === "k" && g > 8) { if (size > 3) throw new Error(`${z} is not in the ISO tables above 3 mm. Use K8 or finer, or JS${g}.`); top = 0; }
  if (l === "n" && g > 8 && size > 3) top = 0;
  if (l === "m" && g === 6 && size > 250 && size <= 315) top = -9;
  return um(top - it, top);
}
export type Fit = { hole: [number, number]; shaft: [number, number]; least: number; most: number; kind: "clearance" | "transition" | "interference" };
/** Both limits of a fit such as H7/g6, and the clearance between them; below zero it presses. */
export function fit(spec: string, size: number): Fit {
  const [h, s, more] = spec.split("/").map((x) => x.trim()); if (!s || more || !/^[A-Z]/.test(h) || !/^[a-z]/.test(s)) throw new Error(`A fit is written hole/shaft with the hole in capitals, such as H7/g6, not "${spec}".`);
  const a = zone(h, size), b = zone(s, size), r = (n: number) => Math.round(n * 1e6) / 1e6, least = r(a[0] - b[1]), most = r(a[1] - b[0]);
  return { hole: [r(size + a[0]), r(size + a[1])], shaft: [r(size + b[0]), r(size + b[1])], least, most, kind: least >= 0 ? "clearance" : most <= 0 ? "interference" : "transition" };
}

// ---- General tolerances ----

const LINEAR: [number, ...(number | null)[]][] = [[3, 0.05, 0.1, 0.2, null], [6, 0.05, 0.1, 0.3, 0.5], [30, 0.1, 0.2, 0.5, 1], [120, 0.15, 0.3, 0.8, 1.5], [400, 0.2, 0.5, 1.2, 2.5], [1000, 0.3, 0.8, 2, 4], [2000, 0.5, 1.2, 3, 6], [4000, null, 2, 4, 8]];
const ROUND: [number, ...number[]][] = [[3, 0.2, 0.2, 0.4, 0.4], [6, 0.5, 0.5, 1, 1], [Infinity, 1, 1, 2, 2]];
export const CLASSES = { f: "fine", m: "medium", c: "coarse", v: "very coarse" } as const;
/** General tolerances of a drawing: an ISO 2768-1 class such as "ISO 2768-m", or plus-minus by decimals as ".X 0.5, .XX 0.25, .XXX 0.1, angles 1". */
export type General = { iso: keyof typeof CLASSES } | { by: Record<number, number>; angle?: number };
export function readGeneral(s: string): General {
  const iso = s.trim().match(/^(?:ISO\s*)?(?:2768)?-?\s*([fmcv])[HKL]?$/i); if (iso) return { iso: iso[1].toLowerCase() as "m" };
  const by: Record<number, number> = {}; let angle: number | undefined;
  for (const p of s.split(/[,;\n]/)) {
    const t = p.trim(); if (!t) continue; const m = t.match(/^(?:\.?(X+|0)|angles?|ang)\s*(?:±|\+\/-)?\s*(\d*\.?\d+)\s*°?$/i); if (!m) throw new Error(`"${t}" is not a general tolerance. Write a class such as ISO 2768-m, or .X 0.5, .XX 0.25, angles 1.`);
    if (/^ang/i.test(t)) angle = +m[2]; else by[m[1] === "0" ? 0 : m[1].length] = +m[2];
  }
  if (!Object.keys(by).length && angle === undefined) throw new Error("Write a class such as ISO 2768-m, or .X 0.5, .XX 0.25, angles 1.");
  return { by, ...(angle === undefined ? {} : { angle }) };
}
/** Plus and minus this much on a size without a tolerance of its own, or null when the table has none. Sizes in mm for ISO classes. */
export function general(g: General, size: number, decimals: number, kind: "length" | "radius" | "angle" = "length"): number | null {
  if ("by" in g) return kind === "angle" ? (g.angle ?? null) : (g.by[decimals] ?? null);
  const col = "fmcv".indexOf(g.iso) + 1, v = Math.abs(size);
  if (kind === "angle") return null; // depends on the shorter side: see angleTolerance
  if (v < 0.5) return null; return (kind === "radius" ? ROUND : LINEAR).find((r) => v <= r[0])?.[col] ?? null;
}
/** The angular part of ISO 2768-1, in degrees, by the length of the shorter side in mm. */
export function angleTolerance(g: keyof typeof CLASSES, side: number): number { const row = [[10, 60, 60, 90, 180], [50, 30, 30, 60, 120], [120, 20, 20, 30, 60], [400, 10, 10, 15, 30], [Infinity, 5, 5, 10, 20]].find((r) => side <= r[0])!; return row["fmcv".indexOf(g) + 1] / 60; }
/** The note a drawing carries for them. */
export const sayGeneral = (g: General, unit = "mm") => ("iso" in g ? `ISO 2768-${g.iso}` : [...Object.entries(g.by).map(([k, v]) => `${+k ? `.${"X".repeat(+k)}` : "0"} ±${v}`), ...(g.angle ? [`angles ±${g.angle}°`] : [])].join("  ") + ` ${unit}`);
