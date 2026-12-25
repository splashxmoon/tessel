/** What a project keeps of how it is printed and tested, and how that is read back from a file nobody has checked. */
import type { Prefs } from "./api.ts";
import type { Bed, Plan } from "./plate.ts";
import { HEAT, STRESS, type HeatSetup, type StressSetup, type Turns } from "./sim.ts";

type Tests = { setup: StressSetup; heat: HeatSetup; turns: Turns | null };
export type Settings = { plan: Plan; /** What else belongs to the plate, such as painted supports. Kept as it is: only the plate knows what is in it. */ extras?: unknown; machine: string; material: string; slice: Prefs["slice"]; flow: Prefs["flow"]; stress: Tests };

const isObject = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);
/** The values of `v` that are of the kind they should be, over the usual ones. */
function like<T extends object>(usual: T, v: unknown): T {
  const out = { ...usual } as Record<string, unknown>;
  if (isObject(v)) for (const [k, u] of Object.entries(usual)) {
    const x = v[k];
    // Nothing or a number, such as a time that may be left open.
    if (u === null) { if (x === null || Number.isFinite(x)) out[k] = x; continue; }
    if (Array.isArray(u) ? Array.isArray(x) : typeof x === typeof u && x !== null && !Array.isArray(x)) if (typeof x !== "number" || Number.isFinite(x)) out[k] = x;
  }
  return out as T;
}
const three = (v: unknown) => Array.isArray(v) && v.length === 3 && v.every(Number.isFinite);
const spots = <T>(l: T[], ...need: string[]): T[] => l.filter((h) => isObject(h) && need.every((k) => three(h[k]))).map((h, i) => ({ ...h, id: -1 - i }));

/** Numbers of picked faces count from anywhere, so they are put in one way: the same settings always read the same. */
export const tests = (t: Tests): Tests => ({ setup: { ...t.setup, holds: spots(t.setup.holds, "lo", "hi"), pushes: spots(t.setup.pushes, "at", "n") }, heat: { ...t.heat, spots: spots(t.heat.spots, "lo", "hi") }, turns: t.turns });

export function read(v: unknown, machines: string[], usual: Pick<Prefs, "slice" | "flow">): Partial<Settings> {
  if (!isObject(v)) return {};
  const p = v.plan, s = isObject(v.stress) ? v.stress : null, known = (x: unknown): x is string => typeof x === "string";
  const pieces = isObject(p) && isObject(p.pieces) ? Object.fromEntries(Object.entries(p.pieces).filter(([, c]) => isObject(c) && Number.isInteger(c.copies) && Array.isArray(c.turn) && c.turn.length === 3 && c.turn.every(three))) : {};
  return {
    plan: { ...like({ pieces: {}, scale: 1, apart: false }, p), pieces: pieces as Plan["pieces"] },
    ...(v.extras !== undefined && { extras: v.extras }),
    ...(known(v.machine) && machines.includes(v.machine) && { machine: v.machine }),
    ...(known(v.material) && v.material && { material: v.material }),
    slice: like(usual.slice, v.slice), flow: like(usual.flow, v.flow),
    ...(s && { stress: tests({ setup: like(STRESS, s.setup), heat: like(HEAT, s.heat), turns: isObject(s.turns) && ["x", "y", "z"].includes(s.turns.axis as string) ? like<Turns>({ axis: "z", rpm: 1000, nudges: 0 }, s.turns) : null }) }),
  };
}

type Whole = { extras?: unknown; take?: (plan: Plan, extras?: unknown) => void };
export const extras = (bed: Bed) => (bed as Whole).extras;
/** Puts the plate back the way it was, just after it was cleared. */
export function layOut(bed: Pick<Bed, "put" | "setScale" | "setApart">, plan: Plan, more?: unknown) {
  const whole = bed as Whole;
  if (whole.take) return whole.take(plan, more);
  // Until the plate can take all of it at once.
  for (const [key, c] of Object.entries(plan.pieces)) bed.put(key, c);
  bed.setScale(plan.scale);
  bed.setApart(plan.apart);
}
