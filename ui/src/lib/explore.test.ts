import assert from "node:assert/strict";
import { test } from "node:test";
import { askFor, dots, exploreStore, headline, lacks, needs, sized, standing, type Search, type Version } from "./explore.ts";
import { HEAT, STRESS } from "./sim.ts";

const v = (weight: number, stress: number | undefined, met: boolean | null = true): Version => ({ sizes: [weight], figures: { weight, ...(stress === undefined ? {} : { stress }) }, withheld: [], goals: [{ name: "safety at least 2", met, value: null, most: null, least: 2 }], error: null, seconds: 1 });
const search = (versions: Version[], best: number[]): Search => ({ id: "1", script: "", ask: { sizes: [{ name: "wide" }], aims: [{ what: "weight" }, { what: "stress" }], goals: [] }, sizes: [{ name: "wide", min: 0, max: 100, whole: false, now: 20 }], versions, best, seconds: 3, ended: null });
const setup = exploreStore.get(), held = { ...STRESS, floor: true, weight: true };

test("it asks for what the aims and goals need, and says what is missing", () => {
  assert.deepEqual(needs(setup), ["weight", "stress", "safety"]);
  assert.match(lacks(setup, [], held, HEAT)!.why, /at least one size/);
  assert.equal(lacks(setup, ["wide"], STRESS, HEAT)!.at, "stress");
  assert.equal(lacks(setup, ["wide"], held, HEAT), null);
  assert.match(lacks(setup, ["wide"], { ...held, wind: true }, HEAT)!.why, /change with the shape/);
  const only = { ...setup, second: "" as const, goals: { ...setup.goals, safety: { on: false, at: 2 } } };
  assert.equal(lacks(only, ["wide"], STRESS, HEAT), null, "weight alone needs no holds");
  assert.equal(askFor(only, ["wide"], STRESS, HEAT).stress, undefined);
  const a = askFor(setup, ["wide"], held, HEAT);
  assert.deepEqual([a.goals, a.runs, a.heat], [[{ what: "safety", least: 2 }], 40, undefined]);
  assert.equal((a.stress as { detail: string }).detail, "quick");
  const warm = { ...setup, goals: { ...setup.goals, temperature: { on: true, at: 60 } } };
  assert.equal(lacks(warm, ["wide"], held, HEAT)!.at, "stress");
  const spot = { id: 1, lo: [0, 0, 0] as [number, number, number], hi: [9, 9, 0] as [number, number, number], area: 81, kind: "watts" as const, value: 5 };
  const h = askFor(warm, ["wide"], held, { ...HEAT, spots: [spot] }).heat as { surfaces: { Flux?: { watts: number } }[] };
  assert.equal(h.surfaces[0].Flux!.watts, 5);
});

test("what is not known is never a pass, and never drawn at a made-up place", () => {
  const s = search([v(20, 9), v(12, 14), v(9, undefined, null), v(11, 5, false), { ...v(0, 0), figures: {}, goals: [], error: "no" }], [1, 0]);
  assert.deepEqual(s.versions.map((x) => standing(x, s.ask.aims).text), ["Meets every goal", "Meets every goal", "Not known", "Misses a goal", "Does not build"]);
  assert.equal(standing({ ...v(9, undefined), goals: [] }, s.ask.aims).text, "Not known");
  const d = dots(s, "stress")!;
  assert.deepEqual(d.dots.map((x) => [x.i, x.kind]), [[0, "best"], [1, "best"]]);
  assert.deepEqual([d.left, d.unknown], [1, 2]);
  assert.equal(headline(s), "2 best trade-offs");
  assert.equal(headline(search([v(9, 1, null)], [])), "None meets every goal yet");
});

test("sizes go into the script, and into the table where that holds them", async () => {
  const bake = async (src: string, p: { name: string; value: number }) => (src.includes(`"${p.name}"`) ? src.replace(/, \d+,/, `, ${p.value},`) : null);
  const one = { name: "wide", min: 0, max: 50, whole: false, now: 10 };
  assert.equal(await sized('param("wide", 10, 0, 50)', [one], [12], bake), 'param("wide", 12, 0, 50)');
  await assert.rejects(sized("box(1, 1, 1)", [one], [12], bake), /worked out in the script/);
});
