/** What a shop would say to a part, as the core sends it (src/making.rs). */
import type { Vec3 } from "./api.ts";
import type { Spot, V3 } from "./spots.ts";

export type Process = "mill" | "turn" | "sheet" | "plate" | "print" | "frame";
export type Finding = {
  level: "stop" | "cost" | "look"; kind: string; title: string; detail: string; fix: string;
  measured: number | null; limit: number | null; unit: string;
  /** The guide the limit is from; empty when it follows from the shape. */
  source: string; count: number; at: Vec3;
  /** Corners of the triangles to light up, three numbers each. */
  tris: number[];
};
export type Verdict = "suits" | "extra" | "changes" | "no" | "unknown";
export type Way = { process: Process; verdict: Verdict; why: string; facts: [string, string][]; findings: Finding[]; unknown: string[]; /** It unfolds, or is flat already. */ flat: boolean; /** What a cost follows from; none when it can't be made this way as drawn. */ basis?: Basis | null };
export type Piece = { part: number; name: string; size: Vec3; material: string; family: "" | "metal" | "plastic"; best: Process | null; ways: Way[] };
export type Making = { pieces: Piece[]; skipped: string[]; seconds: number };

export const NAMES: Record<Process, string> = { mill: "Milled", turn: "Turned", sheet: "Bent from sheet", plate: "Cut from plate", print: "3D printed", frame: "Built from bars" };
export const VERDICTS: Record<Verdict, string> = { suits: "Suits it", extra: "Costs more", changes: "Not as drawn", no: "Not that kind of part", unknown: "Can't tell" };
export const LEVELS: Record<Finding["level"], string> = { stop: "Can't be made", cost: "Costs more", look: "Worth a look" };

const RANK: Verdict[] = ["suits", "extra", "changes", "unknown", "no"];
/** The best first, then the rest from likely to out of the question. */
export const ordered = (p: Piece) => [...p.ways].sort((a, b) => Number(b.process === p.best) - Number(a.process === p.best) || RANK.indexOf(a.verdict) - RANK.indexOf(b.verdict));

/** The way to show: the one chosen, else the best, else the least hopeless. */
export const shown = (p: Piece, chosen: Process | null): Way => p.ways.find((w) => w.process === (chosen ?? p.best)) ?? ordered(p)[0];

const HOSTS: Record<string, string> = { "www.hubs.com": "Hubs", "www.protolabs.com": "Protolabs", "geomiq.com": "Geomiq", "www.sandvik.coromant.com": "Sandvik", "en.wikipedia.org": "Wikipedia", "jonilsson.github.io": "Lathe Mastery", "www.thepricer.org": "The Pricer" };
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
  `Change "${p.name}" so that a shop can make it ${{ mill: "on a three-axis mill", turn: "on a lathe", sheet: "from bent sheet", plate: "by cutting it from plate", print: "on a 3D printer", frame: "from standard bars" }[w.process]}. ${l.map((f) => `${f.title}${f.count > 1 ? ` (${f.count} places)` : ""}: ${f.detail} ${f.fix} It is at ${f.at.map((v) => +v.toFixed(1)).join(", ")}.`).join(" ")} Keep its size and purpose.`;

// ---- What it costs, as a range ----

/** Measured on the part; sent back as it came. */
export type Basis = { process: string; material: string; [k: string]: unknown };
export type Range = [number, number];
export type Assume = { key: string; label: string; unit: string; lo: number; hi: number; /** A page, or empty for a guess of ours. */ source: string; /** Somebody put it in. */ own: boolean };
export type Estimate = { quantity: number; each: Range; total: Range; hours: Range; lines: { label: string; minutes: Range | null; money: Range }[]; assumes: Assume[]; left_out: string[] };
/** Numbers of somebody's own shop. An hour costs the same whatever is done in it, and a price goes with a material. */
export type Own = Record<string, Range>;
const place = (b: Basis, key: string) => (key === "rate" ? "rate" : key === "price" ? `price.${b.material.toLowerCase() || "steel"}` : `${b.process}.${key}`);
export const setFor = (own: Own, b: Basis, keys: string[]): Own => Object.fromEntries(keys.flatMap((k) => { const v = own[place(b, k)]; return v ? [[k, v]] : []; }));
export function withOwn(own: Own, b: Basis, key: string, to: Range | null): Own {
  const { [place(b, key)]: _, ...rest } = own;
  return to ? { ...rest, [place(b, key)]: to } : rest;
}
/** All that is asked for any way of making it, so that nothing kept is lost when it is not known yet which apply. */
export const KEYS = ["rate", "price", "offcut", "speed", "pierce", "handle", "setup", "bend", "brake", "chips", "finish", "fine", "clamp", "program", "saw", "cope", "joint", "plate", "square"];
const plain = (v: number) => v.toLocaleString("en-US", { maximumFractionDigits: v < 10 ? 2 : 0 });
const span = (r: Range, say: (v: number) => string) => (r[0] === r[1] ? say(r[0]) : `${say(r[0])} to ${say(r[1])}`);
export const money = (r: Range) => span(r, (v) => `$${plain(v).replace(/\.\d$/, (c) => `${c}0`)}`);
/** "20 to 45 minutes", "3 to 8 hours": one unit for both ends. */
export function time(minutes: Range): string {
  return minutes[1] < 120 ? `${span(minutes, (v) => plain(v < 10 ? +v.toFixed(1) : Math.round(v)))} minutes` : `${span(minutes, (v) => plain(+(v / 60).toPrecision(2)))} hours`;
}
