/** What the Simulate tab's panels share: which tests there are, figures that
 *  are held back, and how numbers are put into words. No drawing here, so all
 *  of it runs under the tests. */
import type { Vec3 } from "./api";
import { area, type Spot } from "./spots.ts";
import { axisOf, EXTRA, extraAsk, holdAsk, pushAsk, roundOf, spinAsk, works, type Extra, type Hold, type HoldKind, type Load, type More, type PushKind } from "./strength.ts";
export type { Hold, Load } from "./strength.ts";

/** The tests on show. A panel joins this list when its solver is in the core. */
export const TESTS = [
  { id: "goals", label: "Goals", about: "What the design must do, and whether it does" },
  { id: "motion", label: "Motion", about: "How its parts move, and what each motor must give" },
  { id: "flow", label: "Airflow", about: "How hard air or water pushes on it" },
  { id: "engine", label: "Engine", about: "What a jet engine or ducted fan gives, from the shape of its parts" },
  { id: "stress", label: "Stress", about: "Whether it holds, gets hot, rings or folds" },
  { id: "explore", label: "Explore", about: "Try many versions, and keep the best that meet your goals" },
] as const;
export type TestId = (typeof TESTS)[number]["id"];
export const isTest = (mode: string): mode is TestId => TESTS.some((t) => t.id === mode);

/** The tests the core runs one way: started, stopped and told of alike. Not all have a place of their own above. */
export type SimId = "motion" | "engine" | "heat" | "shake" | "buckle" | "gas";
/** What one is doing while it runs, and the tab it shows in. */
export const SIMS: Record<SimId, { what: string; tab: TestId }> = {
  motion: { what: "Working out the movement", tab: "motion" }, engine: { what: "Working out the engine", tab: "engine" },
  gas: { what: "Running the fast air", tab: "flow" },
  heat: { what: "Working out the heat", tab: "stress" }, shake: { what: "Finding how it shakes", tab: "stress" }, buckle: { what: "Checking if it folds", tab: "stress" },
};
/** The first one at work. */
export const atWork = (sims: Record<SimId, SimPoll>): SimId | undefined => (Object.keys(SIMS) as SimId[]).find((k) => sims[k]?.running);
/** How one stands. Its report is long, so it is fetched once for every `rev`. */
export type SimPoll = { running: boolean; progress: number; error: string | null; rev: number; done: boolean; /** Whether the answer is about the model on show. */ fits: boolean; ask: unknown };

/** Why a figure is held back, or null when it may be shown. The core sends "name: why" or "name, name: why"; "all" stands for every figure. */
export function heldBack(list: string[] | null | undefined, ...names: string[]): string | null {
  for (const w of list ?? []) {
    const at = w.indexOf(": ");
    if (at > 0 && w.slice(0, at).split(", ").some((n) => n === "all" || names.includes(n))) return w.slice(at + 2);
  }
  return null;
}

/** A number with about three figures, for any size of number, with a real minus sign. */
export function figure(n: number): string {
  const a = Math.abs(n);
  if (!Number.isFinite(n)) return "–";
  if (a === 0) return "0";
  if (a < 0.0005) return n.toExponential(1).replace("-", "−");
  const s = a >= 10000 ? Math.round(n).toLocaleString("en") : a >= 100 ? n.toFixed(0) : a >= 10 ? n.toFixed(1) : a >= 1 ? n.toFixed(2) : n.toFixed(a >= 0.1 ? 3 : 4);
  return s.replace("-", "−");
}
/** A movement in mm, or in thousandths of one when it is that small. */
export const moved = (mm: number) => (Math.abs(mm) < 0.01 && mm !== 0 ? `${figure(mm * 1000)} µm` : `${figure(mm)} mm`);

// ---- Stress ----

/** As the core reads it. The kinds of hold and load are in strength.ts. */
export type StressAsk = { part: string; material: string; holds: Hold[]; loads: Load[]; wind: boolean; /** Seconds into the movement: what the part bears then. */ moment?: number; /** Add what the last heat run does. */ heat?: boolean; detail: string };
export type StressReport = {
  max_move_mm: number; max_move_at: Vec3; max_stress_mpa: number; max_stress_at: Vec3; safety: number;
  load_n: Vec3; held_n: Vec3; grid: Vec3; cell_mm: number; steps: number; settled: boolean; seconds: number; notes: string[];
  /** Percent, by three finer and finer grids. */
  move_error?: number | null; stress_error?: number | null;
  more?: More;
};
export type StressState = {
  /** The number of the model on show in the core, and whether the check is about its shape. */
  model: number; fits: boolean;
  running: boolean; progress: number; field: number; report: StressReport | null; withheld: string[]; error: string | null;
  settings: StressAsk | null; what: string; parts: number[]; notes: string[]; /** What the answer leans on that is a guess. */ careful: string[];
  material: { name: string; strength_mpa: number; across_layers: number; stiffness_mpa: number } | null;
};

/** What is known of a picked face, beside the box round it. */
type Face = { n?: Vec3; flat?: boolean; /** What a round one goes round. */ axis?: Vec3 | null };
/** A face the part is held by, and how: firmly when nothing else is said. */
export type HoldPick = { id: number; lo: Vec3; hi: Vec3; kind?: HoldKind; /** Moved by, mm. */ mm?: Vec3; /** N for each mm. */ stiff?: number } & Face;
/** A push on a face: which way it goes is kept as a choice, so the face's own direction stays. */
export type Way = "in" | "out" | "+x" | "-x" | "+y" | "-y" | "+z" | "-z" | "own";
export type PushPick = { id: number; at: Vec3; n: Vec3; newtons: number; way: Way; spread: number; kind?: PushKind; lo?: Vec3; hi?: Vec3; /** The person's own direction, of any length. */ own?: Vec3; bar?: number; nm?: number; /** Where a push from further off acts. */ from?: Vec3 } & Omit<Face, "n">;
export type StressSetup = { part: string; material: string; floor: boolean; holds: HoldPick[]; pushes: PushPick[]; weight: boolean; wind: boolean; heat: boolean; /** Taken from the movement at this many seconds, or not. */ moment: number | null; detail: string; /** Parts, screws, print, repeats and spin. */ extra: Extra };
export const STRESS: StressSetup = { part: "", material: "", floor: false, holds: [], pushes: [], weight: false, wind: false, heat: false, moment: null, detail: "normal", extra: EXTRA };

/** The box round a face, which is what the solver holds. */
export function holdOf(id: number, s: Pick<Spot, "pts">): HoldPick {
  const lo: Vec3 = [Infinity, Infinity, Infinity], hi: Vec3 = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < s.pts.length; i++) { const k = i % 3; lo[k] = Math.min(lo[k], s.pts[i]); hi[k] = Math.max(hi[k], s.pts[i]); }
  return { id, lo, hi };
}
/** A push where the face was clicked, over a patch no larger than the face or a tenth of the model. */
export function pushOf(id: number, s: Pick<Spot, "pts" | "p" | "n">, size: number): PushPick {
  const r = Math.min(Math.sqrt(area(s.pts) / Math.PI), size / 10);
  return { id, at: s.p, n: s.n, newtons: 10, way: "in", spread: Math.max(0.5, Math.round(r * 2) / 2) };
}
/** The same with all that is known of the face, for the ways that go by the whole of it. A hole begins with a pin in it, pushed across. */
export function facePush(id: number, s: Pick<Spot, "pts" | "p" | "n" | "flat">, size: number): PushPick {
  const { lo, hi } = holdOf(id, s), round = s.flat ? null : roundOf(s.pts), axis = s.flat ? null : round?.axis ?? axisOf(s.pts);
  return { ...pushOf(id, s, size), lo, hi, flat: s.flat, axis, ...(round?.hole ? { kind: "bearing" as const, way: Math.abs(round.axis[2]) < 0.7 ? "-z" as const : "-y" as const } : {}) };
}
export const faceHold = (id: number, s: Pick<Spot, "pts" | "n" | "flat">): HoldPick => ({ ...holdOf(id, s), n: s.n, flat: s.flat, axis: s.flat ? null : axisOf(s.pts) });
export function direction(p: PushPick): Vec3 {
  if (p.way === "in") return p.n.map((v) => -v + 0) as Vec3;
  if (p.way === "out") return p.n;
  if (p.way === "own") { const l = Math.hypot(...(p.own ?? [0, 0, 0])); return l > 0 ? (p.own!.map((v) => v / l) as Vec3) : [0, 0, -1]; }
  const d: Vec3 = [0, 0, 0];
  d["xyz".indexOf(p.way[1])] = p.way[0] === "-" ? -1 : 1;
  return d;
}
/** What the core is asked, from what was picked. */
export function askOf(s: StressSetup): StressAsk {
  return {
    part: s.part, material: s.material, wind: s.wind, detail: s.detail, ...(s.moment === null ? {} : { moment: s.moment }), ...(s.heat ? { heat: true } : {}),
    holds: [...(s.floor ? ["Floor" as const] : []), ...s.holds.map(holdAsk)],
    loads: [...s.pushes.map((p) => pushAsk(p, direction(p))), ...(s.weight && s.moment === null ? [{ Weight: { g: 1 } }] : []), ...spinAsk(s.extra)],
    ...extraAsk(s),
  };
}
/** What is still missing before a check can run, or null. */
export const missing = (s: StressSetup) =>
  // A part of a machine is held by the parts round it, and what they do to it is in the loads.
  s.moment !== null ? (s.part ? null : "Choose which part to take out of the movement.") : !s.floor && !s.holds.length ? "Choose where the part is held first." : !s.pushes.length && !s.weight && !s.wind && !s.heat && !works(s) ? "Choose what pushes on it." : null;

/** What the Stress tab looks at: each has a sum of its own, on the same part. */
export type Look = "load" | "heat" | "shake" | "buckle";
export const LOOKS: { value: Look; label: string }[] = [{ value: "load", label: "Load" }, { value: "heat", label: "Heat" }, { value: "shake", label: "Vibration" }, { value: "buckle", label: "Folding" }];

/** Vibration: a part that turns, so that the speeds to avoid are found too. */
export type Turns = { axis: "x" | "y" | "z"; rpm: number; nudges: number };
const along = (a: Turns["axis"]): Vec3 => [+(a === "x"), +(a === "y"), +(a === "z")];
/** For vibration and folding, which take the parts as one solid piece. */
export const plainAsk = (s: StressSetup) => askOf({ ...s, wind: false, extra: { ...EXTRA, spin: s.extra.spin } });
/** Vibration has a turn of its own. */
export const shakeAsk = (s: StressSetup, turns: Turns | null, centre: Vec3) => ({ ...plainAsk({ ...s, extra: EXTRA }), ...(turns ? { turning: { axis: along(turns.axis), centre_mm: centre, rpm: turns.rpm, ...(turns.nudges > 2 ? { nudges: turns.nudges } : {}) } } : {}) });
/** What is still missing before one of them can run, or null. */
export const lacking = (look: Look, s: StressSetup, h: HeatSetup): string | null => {
  if (look === "load") return missing(s);
  if (look === "heat") return !h.watts && !h.spots.length ? "Choose what warms it first." : h.air === "none" && !h.dull && !h.spots.some((x) => x.kind === "kept") ? "Choose where the heat can leave." : null;
  if (look === "buckle") return !s.floor && !s.holds.length ? "Choose where the part is held first." : missing({ ...s, wind: false });
  return s.moment !== null && !s.part ? "Choose which part to take out of the movement." : null;
};

/** A face that heat goes in through, or that is kept at a temperature. */
export type HeatSpot = Pick<HoldPick, "id" | "lo" | "hi"> & { area: number; kind: "watts" | "kept"; value: number };
/** Heat made in the part, what cools it, and for how long. */
export type HeatSetup = { watts: number; spots: HeatSpot[]; air: "still" | "fan" | "water" | "none"; around: number; dull: boolean; minutes: number | null };
export const HEAT: HeatSetup = { watts: 0, spots: [], air: "still", around: 25, dull: false, minutes: null };
/** How much heat what runs along it takes away, W for each m² and degree. Middling figures: real ones are easily a third off. */
export const FILMS = { still: 8, fan: 50, water: 1000, none: 0 };
export function heatAsk(s: StressSetup, h: HeatSetup) {
  // Just over the face, so that rounding leaves none of it out.
  const on = (x: HeatSpot) => ({ Box: { lo: x.lo.map((v) => v - 0.02), hi: x.hi.map((v) => v + 0.02) } });
  return {
    part: s.part, material: s.material, detail: s.detail, watts: h.watts, start_c: h.around, ...(h.minutes === null ? {} : { seconds: h.minutes * 60 }),
    surfaces: [
      ...h.spots.map((x) => (x.kind === "kept" ? { Fixed: { on: on(x), celsius: x.value } } : { Flux: { on: on(x), w_m2: (x.value / x.area) * 1e6 } })),
      ...(h.air === "none" ? [] : [{ Film: { on: "All", w_m2k: FILMS[h.air], celsius: h.around } }]),
      ...(h.dull ? [{ Radiate: { on: "All", emissivity: 0.9, celsius: h.around } }] : []),
    ],
  };
}

/** The heat a run was meant to put in, W, while what is chosen is still what it was asked. */
export function heatMeant(ask: unknown, h: HeatSetup): number | undefined {
  const a = ask as { watts?: number; surfaces?: { Flux?: { w_m2: number } }[] } | null, warm = h.spots.filter((x) => x.kind === "watts");
  const was = (a?.surfaces ?? []).flatMap((x) => (x.Flux ? [x.Flux.w_m2] : []));
  const same = a?.watts === h.watts && was.length === warm.length && warm.every((x, i) => Math.abs((x.value / x.area) * 1e6 / was[i] - 1) < 1e-6);
  return same ? h.watts + warm.reduce((n, x) => n + x.value, 0) : undefined;
}

/** What the safety factor means. The same steps as the core tells an agent. */
export function safetyWords(safety: number): { level: "bad" | "warn" | "good"; title: string; about: string } {
  if (safety < 1) return { level: "bad", title: "It gives way", about: "The material is worked past its strength. Make it thicker, shorten the reach or use something stronger." };
  if (safety < 1.5) return { level: "warn", title: "Too close", about: "It holds on paper, with next to nothing to spare." };
  if (safety < 3) return { level: "good", title: "It holds", about: "With some to spare for a steady, well known load. Shocks and repeated loads need more." };
  return { level: "good", title: "It holds easily", about: "With plenty to spare. It could be thinner or lighter." };
}
export const safetyText = (s: number) => (s >= 100 ? "Over 100" : s >= 10 ? s.toFixed(0) : s.toFixed(s < 1 ? 2 : 1));

/** How many times larger than real a bend is drawn, so that it can be seen: a
 *  tenth of the part's size at `k` = 1, and never smaller than it is. */
export function exaggerate(size: number, most: number, k: number): number {
  if (!(most > 0) || k <= 0) return k <= 0 ? 0 : 1;
  const x = Math.max(1, (0.1 * size * k) / most);
  if (x < 1.5) return 1;
  const p = 10 ** Math.floor(Math.log10(x));
  return [5, 2, 1].map((m) => m * p).find((v) => v <= x * 1.0001)!;
}
