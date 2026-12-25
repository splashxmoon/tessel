/** Screw threads as a drawing names them, and the hole each needs before it is cut.
 *  Pitches: ISO 261 and ISO 262, coarse series first. Tapping drills: ISO 2306. Smallest and largest bore of a finished
 *  6H nut thread: ISO 724 (D1 = D - 1.082532 P) and the TD1 column of ISO 965-1. Inch sizes: ASME B1.1. */
export type Thread = { /** As written: "M8", "M8×1", "1/4-20 UNC". */ name: string; cls: string; major: number; pitch: number; drill: number; /** How deep the thread itself goes, in mm. */ depth?: number };
const COARSE: Record<string, [pitch: number, drill: number]> = { "1.6": [0.35, 1.25], "2": [0.4, 1.6], "2.5": [0.45, 2.05], "3": [0.5, 2.5], "3.5": [0.6, 2.9], "4": [0.7, 3.3], "5": [0.8, 4.2], "6": [1, 5], "8": [1.25, 6.8], "10": [1.5, 8.5], "12": [1.75, 10.2], "14": [2, 12], "16": [2, 14], "18": [2.5, 15.5], "20": [2.5, 17.5], "22": [2.5, 19.5], "24": [3, 21], "27": [3, 24], "30": [3.5, 26.5], "33": [3.5, 29.5], "36": [4, 32], "39": [4, 35], "42": [4.5, 37.5], "48": [5, 43] };
/** Room for the bore of a 6H thread above its smallest, in mm, by pitch. */
const TD1: Record<string, number> = { "0.35": 0.1, "0.4": 0.112, "0.45": 0.125, "0.5": 0.14, "0.6": 0.16, "0.7": 0.18, "0.75": 0.19, "0.8": 0.2, "1": 0.236, "1.25": 0.265, "1.5": 0.3, "1.75": 0.335, "2": 0.375, "2.5": 0.45, "3": 0.5, "3.5": 0.56, "4": 0.6, "4.5": 0.67, "5": 0.71 };
/** Inch sizes: major diameter in inches, threads to the inch, tapping drill in mm. */
const INCH: Record<string, [major: number, unc: [number, number], unf: [number, number]]> = { "#4": [0.112, [40, 2.26], [48, 2.37]], "#6": [0.138, [32, 2.71], [40, 2.87]], "#8": [0.164, [32, 3.45], [36, 3.45]], "#10": [0.19, [24, 3.8], [32, 4.04]], "1/4": [0.25, [20, 5.11], [28, 5.41]], "5/16": [0.3125, [18, 6.53], [24, 6.91]], "3/8": [0.375, [16, 7.94], [24, 8.43]], "7/16": [0.4375, [14, 9.35], [20, 9.92]], "1/2": [0.5, [13, 10.72], [20, 11.51]], "5/8": [0.625, [11, 13.49], [18, 14.68]], "3/4": [0.75, [10, 16.67], [16, 17.46]], "1": [1, [8, 22.23], [12, 23.42]] };
/** Reads "M8", "M8x1", "M8-6H 16" (16 deep) or "1/4-20 UNC". */
export function readThread(text: string): Thread {
  const t = text.trim().replace(/×|\*/g, "x"), m = t.match(/^M\s*(\d+(?:\.\d+)?)(?:\s*x\s*(\d*\.?\d+))?(?:\s*-\s*(\d[A-H]\w*))?(?:\s+(?:↧|deep\s*)?(\d*\.?\d+))?$/i);
  if (m) {
    const major = +m[1], known = COARSE[String(major)], pitch = m[2] ? +m[2] : known?.[0]; if (!pitch) throw new Error(`M${m[1]} is not a usual size. Give its pitch too, as in M${m[1]}x1.`); if (pitch >= major / 2) throw new Error(`A pitch of ${pitch} is too coarse for M${m[1]}.`);
    const coarse = known?.[0] === pitch; return { name: `M${m[1]}${coarse ? "" : `×${pitch}`}`, cls: m[3]?.toUpperCase() ?? "6H", major, pitch, drill: coarse ? known[1] : +(major - pitch).toFixed(2), ...(m[4] ? { depth: +m[4] } : {}) };
  }
  const q = t.match(/^(#\d+|\d+\/\d+|1)"?\s*(?:-\s*(\d+))?\s*(UNC|UNF)?(?:\s*-\s*(\d[AB]))?(?:\s+(?:↧|deep\s*)?(\d*\.?\d+))?$/i), size = q && INCH[q[1]];
  if (q && size && (q[2] || q[3])) { const kind = q[3]?.toUpperCase() ?? (size[1][0] === +q[2] ? "UNC" : "UNF"), [n, drill] = kind === "UNC" ? size[1] : size[2]; if (q[2] && +q[2] !== n) throw new Error(`${q[1]} ${kind} has ${n} threads to the inch, not ${q[2]}.`); return { name: `${q[1]}-${n} ${kind}`, cls: q[4]?.toUpperCase() ?? "2B", major: size[0] * 25.4, pitch: 25.4 / n, drill, ...(q[5] ? { depth: +q[5] } : {}) }; }
  throw new Error(`"${text}" is not a thread. Write M8, M8x1, M8 16 for 16 deep, or 1/4-20 UNC.`);
}
export const writeThread = (t: Thread) => `${t.name}-${t.cls}${t.depth ? ` ${t.depth}` : ""}`;
/** The bores a thread can be cut in: its smallest inside diameter up to the largest allowed. */
export function boreOf(t: Thread): [number, number] { const low = t.major - 1.082532 * t.pitch; return [low - 0.03, Math.max(low + (TD1[String(t.pitch)] ?? 0.2 * t.pitch), t.drill) + 0.03]; }
/** The coarse metric thread whose tapping drill this hole has, if there is one. */
export const tapFor = (d: number): string | null => { const k = Object.entries(COARSE).find(([, [, drill]]) => Math.abs(drill - d) < 0.02); return k ? `M${k[0]}` : null; };
