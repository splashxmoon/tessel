/** What a shop would say to a part, as the core sends it (src/making.rs). */
import type { Vec3 } from "./api.ts";
import type { Spot, V3 } from "./spots.ts";

export type Process = "mill" | "turn" | "sheet" | "plate" | "print";
export type Finding = {
  level: "stop" | "cost" | "look"; kind: string; title: string; detail: string; fix: string;
  measured: number | null; limit: number | null; unit: string;
  /** The guide the limit is from; empty when it follows from the shape. */
  source: string; count: number; at: Vec3;
  /** Corners of the triangles to light up, three numbers each. */
  tris: number[];
};
export type Verdict = "suits" | "extra" | "changes" | "no" | "unknown";
export type Way = { process: Process; verdict: Verdict; why: string; facts: [string, string][]; findings: Finding[]; unknown: string[]; /** It unfolds, or is flat already. */ flat: boolean };
export type Piece = { part: number; name: string; size: Vec3; material: string; family: "" | "metal" | "plastic"; best: Process | null; ways: Way[] };
export type Making = { pieces: Piece[]; skipped: string[]; seconds: number };

export const NAMES: Record<Process, string> = { mill: "Milled", turn: "Turned", sheet: "Bent from sheet", plate: "Cut from plate", print: "3D printed" };
export const VERDICTS: Record<Verdict, string> = { suits: "Suits it", extra: "Costs more", changes: "Not as drawn", no: "Not that kind of part", unknown: "Can't tell" };
export const LEVELS: Record<Finding["level"], string> = { stop: "Can't be made", cost: "Costs more", look: "Worth a look" };

const RANK: Verdict[] = ["suits", "extra", "changes", "unknown", "no"];
/** The best first, then the rest from likely to out of the question. */
export const ordered = (p: Piece) => [...p.ways].sort((a, b) => Number(b.process === p.best) - Number(a.process === p.best) || RANK.indexOf(a.verdict) - RANK.indexOf(b.verdict));

/** The way to show: the one chosen, else the best, else the least hopeless. */
export const shown = (p: Piece, chosen: Process | null): Way => p.ways.find((w) => w.process === (chosen ?? p.best)) ?? ordered(p)[0];

const HOSTS: Record<string, string> = { "www.hubs.com": "Hubs", "www.protolabs.com": "Protolabs", "geomiq.com": "Geomiq", "www.sandvik.coromant.com": "Sandvik", "en.wikipedia.org": "Wikipedia", "jonilsson.github.io": "Lathe Mastery" };
export const sourceName = (url: string) => { const h = new URL(url).hostname; return HOSTS[h] ?? h; };

/** "2 mm, limit 8 mm": what was measured beside what it is held against. */
export function figures(f: Finding): string | null {
  if (f.measured === null || f.limit === null) return null;
  const say = (v: number) => (f.unit.startsWith("times") ? `${+v.toFixed(1)} ×` : `${+v.toFixed(2)} ${f.unit}`);
  return `${say(f.measured)}, limit ${say(f.limit)}`;
}

/** What lights up: its faces, and a dot on the place that shows through the part. */
export function lit(f: Finding, part: number, key: string): Spot[] {
  if (!f.tris.length && !f.at.some(Boolean)) return [];
  const at = f.at as V3, up: V3 = [0, 0, 1];
  const spots: Spot[] = [{ key: `${key}:at`, kind: "corner", part, p: at, n: up, pts: new Float32Array(at), flat: false }];
  if (f.tris.length) spots.unshift({ key, kind: "face", part, p: at, n: facing(f), pts: new Float32Array(f.tris), flat: false });
  return spots;
}

/** The way the lit faces look on the whole, or up when they look all ways. */
export function facing(f: Finding): V3 {
  const s: V3 = [0, 0, 0], t = f.tris;
  let all = 0;
  for (let i = 0; i + 8 < t.length; i += 9) {
    const a = [t[i + 3] - t[i], t[i + 4] - t[i + 1], t[i + 5] - t[i + 2]], b = [t[i + 6] - t[i], t[i + 7] - t[i + 1], t[i + 8] - t[i + 2]];
    const n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    n.forEach((v, k) => { s[k] += v; });
    all += Math.hypot(...n);
  }
  const l = Math.hypot(...s);
  return l > 0.2 * all && l > 0 ? (s.map((v) => v / l) as V3) : [0, 0, 1];
}

/** Where to stand to see faces that look this way: a little off to the side and above, unless they look down. */
export function stand(at: Vec3, to: Vec3, n: V3): Vec3 | null {
  const d = at.map((v, k) => v - to[k]), far = Math.hypot(...d) || 1;
  if (d.reduce((s, v, k) => s + (v / far) * n[k], 0) > 0.25) return null;
  const w = [n[0] + 0.45, n[1] - 0.6, n[2] + (n[2] < -0.5 ? 0 : 0.5)], l = Math.hypot(...w) || 1;
  return w.map((v, k) => to[k] + (v / l) * far) as Vec3;
}

/** A message for the agent that asks for one change. */
export const request = (p: Piece, w: Way, l: Finding[]) =>
  `Change "${p.name}" so that a shop can make it ${{ mill: "on a three-axis mill", turn: "on a lathe", sheet: "from bent sheet", plate: "by cutting it from plate", print: "on a 3D printer" }[w.process]}. ${l.map((f) => `${f.title}${f.count > 1 ? ` (${f.count} places)` : ""}: ${f.detail} ${f.fix} It is at ${f.at.map((v) => +v.toFixed(1)).join(", ")}.`).join(" ")} Keep its size and purpose.`;
