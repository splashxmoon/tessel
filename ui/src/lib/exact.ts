/** What picked faces, edges and corners truly are, from the exact shape beside the mesh. */
import type { ModelInfo } from "./api.ts";
import type { Spot, V3 } from "./spots.ts";
import { area, run } from "./spots.ts";
import type { Truth } from "./measure.ts";

/** Loaded when first used, so that the rest works without a window. */
const call = async <T>(name: string, a: Record<string, unknown>): Promise<T> => (await import("./api.ts")).call<T>(name, a);

export type Told = Truth | { why: string } | null;
/** How far the exact shapes of a model are, and what became of each part. */
export type Exact = { on: boolean; ready: boolean; done: number; of: number; parts: { name: string; exact?: boolean; why?: string | null; blends?: V3[]; pieces?: string[] }[] };

const at = (l: Float32Array, i: number): V3 => [l[i * 3], l[i * 3 + 1], l[i * 3 + 2]];
const mean = (l: V3[]): V3 => [0, 1, 2].map((k) => l.reduce((s, p) => s + p[k], 0) / l.length) as V3;
/** Places on a pick, spread over all of it, and its size on the mesh. */
export function ask(s: Spot) {
  if (s.kind === "corner") return { part: s.part, kind: s.kind, on: [s.p], size: 0 };
  const each = s.kind === "face" ? 3 : 2, n = s.pts.length / 3 / each, step = Math.max(1, Math.floor(n / 24)), on: V3[] = [s.p];
  for (let i = 0; i < n; i += step) on.push(mean(Array.from({ length: each }, (_, k) => at(s.pts, i * each + k))));
  return { part: s.part, kind: s.kind, on, size: s.kind === "face" ? area(s.pts) : run(s.pts) };
}

const MOST = 200;
/** What the core says of each pick; null for what it can't be asked. Waits for the exact shapes to be made. */
export async function truths(spots: Spot[], model: ModelInfo): Promise<Told[]> {
  const can = spots.map((s, i) => i < MOST && s.part >= 0 && !!model.parts[s.part]?.exact);
  const got = can.some(Boolean) ? await call<Told[]>("exact", { do: "spots", spots: spots.filter((_, i) => can[i]).map(ask) }) : [];
  let k = 0;
  return spots.map((s, i) => (can[i] ? got[k++] : s.part >= 0 && model.parts[s.part]?.lost ? { why: model.parts[s.part].lost! } : null));
}
export const known = (t: Told): Truth | null => (t && "kind" in t ? t : null);

/** Which shape the figures come from. Nothing where there are no exact shapes at all. */
export function source(told: Told[] | null, spots: Spot[], model: ModelInfo): string {
  const mine = spots.filter((s) => s.part >= 0);
  if (!mine.length || !mine.some((s) => model.parts[s.part]?.exact || model.parts[s.part]?.lost)) return "";
  if (!told) return "From the mesh while the exact shape is made.";
  const why = told.find((t): t is { why: string } => !!t && "why" in t)?.why, some = told.some(known);
  if (!why) return some ? "From the exact shape." : "";
  return `${some ? "Partly from" : "From"} the mesh: ${blame(why)}.`;
}
/** The reason a part has no exact shape, as the end of a sentence. */
export const blame = (why: string) => (/^(it |the |there |a wall|a part)/.test(why) ? why : `${why} has no exact shape`);

/** Saves something that needs the exact shapes, telling `tick` how far they are. Cut short by `stopMaking`. */
export async function making<T>(save: () => Promise<T>, tick: (x: { done: number; of: number } | null) => void): Promise<T> {
  let on = true;
  const look = async () => { const x = await call<Exact | null>("exact", { do: "peek" }).catch(() => null); if (on) tick(x && !x.ready ? x : null); };
  const t = setInterval(look, 300);
  try { return await save(); } finally { on = false; clearInterval(t); tick(null); }
}
export const stopMaking = () => call("exact", { do: "stop" });

/** How a STEP file came out, from what became of each part. */
export function exported(x: Exact): string {
  const yes = x.parts.filter((p) => p.exact), no = x.parts.filter((p) => !p.exact), few = (l: string[]) => (l.length > 3 ? `${l.slice(0, 3).join(", ")} and ${l.length - 3} more` : l.join(", "));
  if (!x.on || !yes.length) return `Curved surfaces are flat facets in it${x.on && no[0]?.why ? `: ${blame(no[0].why)}` : ""}.`;
  const drawn = [...new Set(yes.flatMap((p) => p.pieces ?? []))], pieces = drawn.length ? ` In short straight pieces: ${few(drawn)}.` : "";
  const blends = yes.some((p) => p.blends?.length) ? " Some corners where rounds meet are blended a little differently." : "";
  if (!no.length) return `It is exact, with true curves.${pieces}${blends}`;
  return `Exact: ${few(yes.map((p) => p.name))}. In flat facets: ${few(no.map((p) => `${p.name} (${blame(p.why ?? "it")})`))}.${pieces}${blends}`;
}
