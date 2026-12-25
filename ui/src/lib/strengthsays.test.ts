import assert from "node:assert/strict";
import { test } from "node:test";
import { STRESS, type StressSetup, type StressState } from "./sim.ts";
import { PRINT, type More } from "./strength.ts";
import * as W from "./strengthsays.ts";

const more: More = { grids: [], clear: null, corner: null, parts: [], joints: [], screws: [], holds: [], print: null, life: null, past: null };
const state = (safety: number, m: Partial<More> = {}, withheld: string[] = [], r = {}) =>
  ({ report: { safety, settled: true, max_stress_at: [1, 2, 3], stress_error: 1, more: { ...more, ...m }, ...r }, withheld, settings: { detail: "normal" } }) as unknown as StressState;
const life = (enough: "yes" | "maybe" | "no") => ({ times: [50, 600], enough, wanted: 1e5, amplitude_mpa: 1, mean_mpa: 1, at: [0, 0, 0], factors: [], source: "" }) as More["life"];
const screw = (safety: number) => ({ size: "M4", class: "8.8", safety }) as More["screws"][0];
const clear = { stress_mpa: 5, at: [4, 5, 6], safety: 1.2, off_mm: 2, error: 3 } as More["clear"];

test("how often is said the way people say it", () => {
  assert.deepEqual([null, 617.06, 12345, 123456, 1.23e6, 2e9].map(W.often), ["without end", "617 times", "12,000 times", "123,000 times", "1.2 million times", "over a billion times"]);
  assert.equal(W.band([52, 617]), "between 52 and 617 times");
  assert.equal(W.band([1e6, null]), "at least 1 million times, and maybe without end");
  assert.match(W.band([null, null]), /figures/);
});

test("lengths follow the person's unit", () => {
  assert.deepEqual([W.long(25.4, true), W.long(2.21, false), W.long(0.123, false)], ["1.000 in", "2.2 mm", "0.12 mm"]);
  assert.equal(W.place([-25.4, 0, 12.7], true), "−1, 0, 0.5 in");
  assert.deepEqual([W.within(null), W.within(0.02), W.within(9.59), W.within(14.2)], [null, "1%", "9.6%", "14%"]);
});

test("the headline never says it holds when something gives", () => {
  const says = (m: Partial<More>, s = 2) => W.verdict(state(s, m), s, false);
  assert.deepEqual(says({}), { level: "good", title: "It holds" });
  assert.deepEqual(says({ life: life("no") }), { level: "bad", title: "It holds once, not 100,000 times" });
  assert.equal(says({ life: life("maybe") }).level, "warn");
  assert.deepEqual(says({ screws: [screw(2), screw(0.8)] }), { level: "bad", title: "The parts hold, screw 2 does not" });
  assert.equal(says({ life: life("no") }, 0.5).title, "It gives way");
  assert.match(W.verdict(state(2), 2, true).title, /away from sharp spots/);
});

test("tips follow the answer and stay silent without one", () => {
  const all = ["all: the solver did not get there"], sharp = ["safety: it keeps climbing"];
  assert.deepEqual(W.tips(state(0.5, {}, all)), []);
  assert.deepEqual(W.tips(state(0.5, {}, [], { settled: false })), []);
  assert.equal(W.tips(state(5))[0].level, "good");
  assert.match(W.tips(state(0.8))[0].text, /1, 2, 3 mm/);
  // The withheld figure is not used: the one a little way off it is.
  const off = W.tips(state(0.1, { clear, corner: { at: [7, 8, 9], stress_mpa: 1 } }, sharp));
  assert.match(off[0].text, /Round off.*7, 8, 9/);
  assert.match(off[1].text, /4, 5, 6 mm/);
  assert.deepEqual(W.tips(state(0.1, {}, sharp)), []);
  assert.match(W.tips(state(2, { screws: [screw(0.5)] }))[0].text, /200% of what/);
  assert.deepEqual(W.tips(state(2, {}, [], { stress_error: 12 }))[0].act, { detail: "fine" });
  const ways = [{ up: [0, 1, 0], safety: [3, 3] }, { up: [1, 0, 0], safety: [1.6, 2] }] as NonNullable<More["print"]>["ways"];
  const print = { safety: [1.6, 2], across: [0.5, 0.7], layers_first: true, ways, source: "" } as More["print"];
  assert.deepEqual(W.tips(state(1.6, { print }))[0].act, { up: "y" });
});

test("values are read between cells, and not in the open", () => {
  // Two cells along x with 10 and 20 MPa, and an empty third.
  const g = { origin: [0, 0, 0], cell: 2, dims: [3, 1, 1], data: new Float32Array([1, 0, 0, 10, 3, 0, 0, 20, 0, 0, 0, 0]) } as unknown as Parameters<typeof W.readAt>[0];
  assert.deepEqual(W.readAt(g, [1, 0, 0]), { stress: 15, move: 2 });
  assert.equal(W.readAt(g, [4, 0, 0]), null);
  assert.equal(W.readAt(g, [-9, 0, 0]), null);
  const l = W.readLine(g, [0, 0, 0], [4, 0, 0], 4);
  assert.deepEqual(l.map((p) => p.mm), [0, 1, 2, 3, 4]);
  assert.deepEqual([l[0].at?.stress, l[4].at], [10, null]);
});

test("a kept case says what pushes and how it is printed", () => {
  const s = { ...STRESS, pushes: [{ id: 1, at: [0, 0, 0], n: [0, 0, 1], newtons: 40, way: "in", spread: 1 }] } as StressSetup;
  assert.equal(W.caseName(s), "40.0 N");
  assert.equal(W.caseName({ ...s, extra: { ...s.extra, print: { ...PRINT, up: "y" } } }), "40.0 N, printed y up");
});

test("load cases are only ranked when each has a figure", () => {
  const c = (id: number, s: StressState) => ({ id, state: s });
  assert.equal(W.hardest([c(1, state(3)), c(2, state(2))]), 2);
  assert.equal(W.hardest([c(1, state(3))]), null);
  assert.equal(W.hardest([c(1, state(3)), c(2, state(2, {}, ["safety: x"]))]), null);
  assert.deepEqual(W.caseSafety(state(9, { clear }, ["safety: x"])), { value: 1.2, off: true });
});

test("a withheld stress is still told where it is sound", () => {
  const g = { origin: [0, 0, 0], cell: 1, dims: [1, 1, 1], data: new Float32Array([1, 0, 0, 1]) } as unknown as Parameters<typeof W.trusted>[1], v = { stress: 4, move: 0 };
  const st = { ...state(1, { clear }, ["max_stress_mpa: it climbs"]), settings: { holds: ["Floor", { Box: { lo: [50, -5, 0], hi: [60, 5, 40] } }], loads: [{ Force: { at: [20, 0, 40], spread_mm: 4 } }] } } as unknown as StressState;
  const ok = W.trusted(st, g);
  assert.equal(ok([30, 0, 20], v), true);
  assert.equal(ok([30, 0, 20], { stress: 6, move: 0 }), false, "above the clear figure");
  assert.equal(ok([49, 0, 20], v), false, "beside a hold");
  assert.equal(ok([25, 0, 40], v), false, "beside a push");
  assert.equal(ok([30, 0, 1], v), false, "on the floor");
  assert.equal(W.trusted({ ...st, withheld: [] }, g)([49, 0, 20], v), true);
  assert.equal(W.trusted(state(1, {}, ["max_stress_mpa: x"]), g)([30, 0, 20], v), false);
});
