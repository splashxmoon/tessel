/** Trying many versions: what is asked, what came back, and how it is said and
 *  drawn. No drawing here, so all of it runs under the tests. */
import * as C from "./configs.ts";
import { askOf, figure, heatAsk, lacking, missing, type HeatSetup, type StressSetup } from "./sim.ts";

export type What = "weight" | "stress" | "bend" | "safety" | "temperature" | "cost";
export const WHAT: Record<What, { name: string; unit: string; in: string }> = {
  weight: { name: "Weight", unit: "g", in: "weight" }, stress: { name: "Highest stress", unit: "MPa", in: "stress" }, bend: { name: "Bend", unit: "mm", in: "bend" },
  safety: { name: "Safety factor", unit: "", in: "safety factor" }, temperature: { name: "Hottest spot", unit: "°C", in: "temperature" },
  cost: { name: "Material price", unit: "USD", in: "price" },
};
export const told = (what: What, v: number) => `${what === "safety" && v >= 100 ? "Over 100" : figure(v)}${WHAT[what].unit && ` ${WHAT[what].unit}`}`;

export type Span = { name: string; min: number; max: number; whole: boolean; now: number };
export type Met = { name: string; met: boolean | null; value: number | null; most: number | null; least: number | null; /** From a goal() line of the script. */ script?: boolean; close?: boolean; /** Its test is too slow to run for every version. */ skipped?: boolean; why?: string };
export type Judged = { figures: Partial<Record<What, number>>; withheld: string[]; goals: Met[] };
export type Version = { sizes: number[]; figures: Partial<Record<What, number>>; withheld: string[]; goals: Met[]; error: string | null; seconds: number; /** Every test again in full, once it was chosen. */ checked?: Judged | null };
export type Aim = { what: What; large?: boolean };
export type Ask = { sizes: { name: string }[]; aims: Aim[]; goals: { what: What; most?: number; least?: number }[]; stress?: unknown; heat?: unknown; runs?: number | null; minutes?: number | null; script_goals?: boolean | null };
export type Search = { id: string; script: string; ask: Ask; sizes: Span[]; versions: Version[]; /** Places in `versions`, by the first aim. */ best: number[]; seconds: number; ended: string | null };
/** How the search stands. The versions are fetched once for every `rev`. */
export type ExplorePoll = { running: boolean; waiting: boolean; /** The version that is being tested in full. */ checking?: number | null; /** How far the version at work is. */ part: number; error: string | null; rev: number; tested: number; progress: number };
export type Past = { id: string; aims: Aim[]; sizes: string[]; tested: number; best: number };

/** What is chosen in the panel. A goal that is off keeps its number. */
export type Setup = { off: string[]; first: What; second: What | ""; goals: Record<"safety" | "bend" | "temperature", { on: boolean; at: number }>; by: "runs" | "minutes"; runs: number; minutes: number; detail: string; /** The goals written in the script count too. */ script: boolean };
let setup: Setup = { off: [], first: "weight", second: "stress", goals: { safety: { on: true, at: 2 }, bend: { on: false, at: 0.5 }, temperature: { on: false, at: 60 } }, by: "runs", runs: 40, minutes: 30, detail: "quick", script: true };
const heard = new Set<() => void>();
/** Kept while the panel is away. */
export const exploreStore = {
  get: () => setup,
  set: (v: Partial<Setup>) => { setup = { ...setup, ...v }; heard.forEach((f) => f()); },
  subscribe: (f: () => void) => { heard.add(f); return () => { heard.delete(f); }; },
};

const STRESSED: What[] = ["stress", "bend", "safety"];
/** The figures a search needs, from its aims and the goals that are on. */
export const needs = (s: Setup): What[] => [...new Set([s.first, ...(s.second ? [s.second] : []), ...(["safety", "bend", "temperature"] as const).filter((g) => s.goals[g].on)])];
/** The goals in the script have holds and pushes, or heat, of their own. They serve where the Stress tab has none. */
const brings = (s: Setup, stress: StressSetup, heat: HeatSetup, brought: string[], test: "stress" | "heat") =>
  s.script && brought.includes(test) && !!(test === "heat" ? lacking("heat", stress, heat) : stress.wind || stress.moment !== null || missing({ ...stress, wind: false }));
/** Which test the script's own goals run in place of the Stress tab's, for a word about it. */
export const own = (s: Setup, stress: StressSetup, heat: HeatSetup, brought: string[]) => needs(s).some((w) => (STRESSED.includes(w) && brings(s, stress, heat, brought, "stress")) || (w === "temperature" && brings(s, stress, heat, brought, "heat")));
/** What is still missing before it can start, and where to put it right. */
export function lacks(s: Setup, names: string[], stress: StressSetup, heat: HeatSetup, brought: string[] = []): { why: string; at: "here" | "stress" } | null {
  const n = needs(s);
  if (!names.length) return { why: "Choose at least one size that may change.", at: "here" };
  if (names.length > 12) return { why: "Choose twelve sizes at most. Fewer give an answer sooner.", at: "here" };
  if (n.some((w) => STRESSED.includes(w)) && !brings(s, stress, heat, brought, "stress")) {
    if (stress.wind || stress.moment !== null) return { why: "The wind and the loads of a movement change with the shape, so a search cannot use them. Put a push there instead.", at: "stress" };
    const m = missing({ ...stress, wind: false });
    if (m) return { why: `${m} The search takes the holds and pushes from the Stress tab.`, at: "stress" };
  }
  if ((n.includes("temperature") && !brings(s, stress, heat, brought, "heat")) || (stress.heat && n.some((w) => STRESSED.includes(w)) && !brings(s, stress, heat, brought, "stress"))) {
    const m = lacking("heat", stress, heat);
    if (m) return { why: `${m} The search takes the heat from the Stress tab.`, at: "stress" };
  }
  return null;
}
export function askFor(s: Setup, names: string[], stress: StressSetup, heat: HeatSetup, brought: string[] = []): Ask {
  const n = needs(s), loads = n.some((w) => STRESSED.includes(w)) && !brings(s, stress, heat, brought, "stress"), warm = (n.includes("temperature") && !brings(s, stress, heat, brought, "heat")) || (loads && stress.heat);
  // Heat that goes in through a face is chosen in watts, and stays that much on a larger face.
  const h = heatAsk({ ...stress, detail: s.detail }, heat), watts = heat.spots.filter((x) => x.kind === "watts").map((x) => x.value);
  const surfaces = h.surfaces.map((x) => ("Flux" in x && x.Flux ? { Flux: { ...x.Flux, watts: watts.shift() } } : x));
  return {
    sizes: names.map((name) => ({ name })), aims: [s.first, s.second].flatMap((what) => (what ? [{ what }] : [])),
    goals: [
      ...(s.goals.safety.on ? [{ what: "safety" as const, least: s.goals.safety.at }] : []), ...(s.goals.bend.on ? [{ what: "bend" as const, most: s.goals.bend.at }] : []),
      ...(s.goals.temperature.on ? [{ what: "temperature" as const, most: s.goals.temperature.at }] : []),
    ],
    ...(loads ? { stress: askOf({ ...stress, detail: s.detail }) } : {}), ...(warm ? { heat: { ...h, surfaces } } : {}),
    ...(s.by === "runs" ? { runs: s.runs } : { minutes: s.minutes }), script_goals: s.script,
  };
}

/** Its goals, from the check in full where there was one. */
export const goalsOf = (v: Version): Met[] => (v.checked ?? v).goals;
/** It was built, every aim is known, and every goal is known to be met. */
export const good = (v: Version, aims: Aim[]) => !v.error && aims.every((a) => v.figures[a.what] !== undefined) && goalsOf(v).every((g) => g.met === true || g.skipped);
/** How one came out, in a word or two. Unknown is never a pass. */
export function standing(v: Version, aims: Aim[]): { level: "good" | "warn" | "bad"; text: string } {
  if (v.error) return { level: "bad", text: "Does not build" };
  const goals = goalsOf(v);
  if (goals.some((g) => g.met === false)) return { level: "bad", text: "Misses a goal" };
  if (!good(v, aims)) return { level: "warn", text: "Not known" };
  if (goals.some((g) => g.skipped)) return { level: "warn", text: "Meets all that was tested" };
  return goals.some((g) => g.close) ? { level: "warn", text: "Meets every goal, one too close to be sure" } : { level: "good", text: "Meets every goal" };
}

/** What stands up the chart: the second aim, or else the first other figure there is. */
export const against = (s: Search): What | null => s.ask.aims[1]?.what ?? (["stress", "bend", "temperature", "weight", "safety"] as const).find((w) => w !== s.ask.aims[0].what && s.versions.some((v) => v.figures[w] !== undefined)) ?? null;
export type Dot = { i: number; x: number; y: number; kind: "best" | "good" | "other" };
/** The versions as dots, round those that matter: far-off ones would squeeze the rest into a corner, so they are counted instead. */
export function dots(s: Search, up: What): { dots: Dot[]; left: number; unknown: number; x: [number, number]; y: [number, number] } | null {
  const over = s.ask.aims[0].what, all = s.versions.flatMap((v, i): Dot[] => {
    const x = v.figures[over], y = v.figures[up];
    return x === undefined || y === undefined ? [] : [{ i, x, y, kind: s.best.includes(i) ? "best" : good(v, s.ask.aims) ? "good" : "other" }];
  });
  if (!all.length) return null;
  const main = all.filter((d) => d.kind !== "other" || d.i === 0), of = main.length > 1 ? main : all;
  const range = (k: "x" | "y"): [number, number] => {
    const l = of.map((d) => d[k]), lo = Math.min(...l), hi = Math.max(...l), pad = (hi - lo || Math.abs(hi) || 1) * 0.12;
    return [lo >= 0 ? Math.max(0, lo - pad) : lo - pad, hi + pad];
  };
  const x = range("x"), y = range("y"), shown = all.filter((d) => d.x >= x[0] && d.x <= x[1] && d.y >= y[0] && d.y <= y[1]);
  return { dots: shown, left: all.length - shown.length, unknown: s.versions.length - all.length, x, y };
}

type Bake = (src: string, size: { name: string; value: number; whole: boolean }) => Promise<string | null>;
/** The script with these sizes in it, in the table when the configuration in use sets them there. Throws for one it works out itself. */
export async function sized(src: string, sizes: Span[], values: number[], bake: Bake): Promise<string> {
  const t = C.read(src);
  let table = t.ok ? t.table : null;
  for (const [k, s] of sizes.entries()) {
    const own = table && C.valueOf(table, table.active, s.name);
    if (table && typeof own === "number") { table = C.set(table, table.active, s.name, values[k]); continue; }
    const made = typeof own === "string" ? null : await bake(src, { name: s.name, value: values[k], whole: s.whole });
    if (made === null) throw new Error(`"${s.name}" is worked out in the script, so change it there.`);
    src = made;
  }
  return table ? C.write(src, table) : src;
}

/** What the best one is, said once at the top. */
export function headline(s: Search): string {
  const [a, b] = s.ask.aims, n = s.best.length;
  if (!n) return s.versions.length ? "None meets every goal yet" : "Nothing tested yet";
  const v = (i: number, w: What) => told(w, s.versions[i].figures[w]!);
  return b ? (n === 1 ? "One is best at both" : `${n} best trade-offs`) : `${v(s.best[0], a.what)} at best`;
}
