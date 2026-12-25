import assert from "node:assert/strict";
import { test } from "node:test";
import { PLAIN, sound } from "./printing.ts";
import { read, tests } from "./settings.ts";
import { HEAT, STRESS } from "./sim.ts";

const usual = { slice: { layer: 0.2, walls: 3, infill: 15, shells: 4, supports: false, brim: false, speed: 100 }, flow: { direction: "+x", speed: 20, fluid: "air", cells: 32, ground: false, passes: 2 } };

test("settings come back as they were kept", () => {
  const stress = tests({ setup: { ...STRESS, floor: true, moment: 0.5, holds: [{ id: 7, lo: [0, 0, 0], hi: [1, 1, 0] }], pushes: [{ id: 9, at: [1, 2, 3], n: [0, 0, 1], newtons: 80, way: "in", spread: 5 }] }, heat: { ...HEAT, watts: 20, minutes: 3 }, turns: { axis: "x", rpm: 900, nudges: 3 } });
  const kept = { plan: { pieces: { a: { copies: 2, turn: [[1, 0, 0], [0, 1, 0], [0, 0, 1]] } }, scale: 1.5, apart: true }, machine: "One", material: "PETG", slice: { ...usual.slice, walls: 5 }, flow: { ...usual.flow, speed: 40 }, stress };
  assert.deepEqual(read(JSON.parse(JSON.stringify(kept)), ["One"], usual), kept);
});
test("nonsense in a file falls back to the usual", () => {
  assert.deepEqual(read(null, [], usual), {});
  const r = read({ machine: "Unknown", material: 5, plan: { pieces: { a: { copies: "x" }, b: null }, scale: "big" }, slice: { layer: null, walls: "3" }, flow: 7, stress: { setup: { holds: [null, { lo: [1] }], pushes: 5, moment: "x" }, heat: [], turns: { axis: "q" } } }, ["One"], usual);
  assert.equal(r.machine, undefined);
  assert.equal(r.material, undefined);
  assert.deepEqual(r.plan, { pieces: {}, scale: 1, apart: false });
  assert.deepEqual([r.slice, r.flow], [usual.slice, usual.flow]);
  assert.deepEqual(r.stress, { setup: STRESS, heat: HEAT, turns: null });
});
test("a plan and what else the plate kept come back as they were", () => {
  const plan = { pieces: { a: { copies: 2, turn: [[1, 0, 0], [0, 1, 0], [0, 0, 1]] as [[number, number, number], [number, number, number], [number, number, number]] } }, scale: 2, apart: true };
  const extras = { pauses: [{ at: 3 }], other: "as it is" }, back = read(JSON.parse(JSON.stringify({ plan, extras })), [], usual);
  assert.deepEqual([back.plan, back.extras], [plan, extras]);
  assert.ok(!("extras" in read({ plan }, [], usual)));
});
test("damaged plate settings lose what is damaged and nothing else", () => {
  const up = [[1, 0, 0], [0, 1, 0], [0, 0, 1]], flat = [[0, 0, 0], [0, 0, 0], [0, 0, 0]], mirrored = [[-1, 0, 0], [0, 1, 0], [0, 0, 1]];
  const r = read({ plan: { pieces: { a: { copies: 3, turn: up }, b: { copies: -1, turn: up }, c: { copies: 1, turn: flat }, d: { copies: 1, turn: mirrored }, e: { copies: 1.5, turn: up } }, scale: -2 },
    slice: { walls: 2.5, shells: -1, infill: 40 }, flow: { cells: 40.5, speed: 7 } }, [], usual);
  assert.deepEqual([Object.keys(r.plan!.pieces), r.plan!.scale], [["a"], 1]);
  assert.deepEqual([r.slice!.walls, r.slice!.shells, r.slice!.infill, r.flow!.cells, r.flow!.speed], [3, 4, 40, 32, 7]);
});
test("painted places come back, and damaged ones do not stop the rest", () => {
  const dab = { body: "a", at: [1, 2, 3], r: 4, what: "prop" }, inside = { ...dab, what: "inside", infill: 80, walls: null, pattern: null };
  const good = { dabs: [dab, inside], pauses: [{ z: 4, what: "pause" }], tools: { a: 1 }, more: ["PETG"], purge: 90 };
  assert.deepEqual(sound(JSON.parse(JSON.stringify(good))), good);
  for (const bad of [null, 5, [], "x", { dabs: 5, pauses: {}, tools: [], more: [1], purge: "a" }]) assert.deepEqual(sound(bad), PLAIN);
  const r = sound({ ...good, dabs: [null, dab, { ...dab, at: [1, null, 3] }, { ...dab, r: 0 }, { ...inside, walls: 2.5 }], pauses: [{ at: 3 }, { z: 1, what: "x" }], tools: { a: 1, b: -1, c: "d" } });
  assert.deepEqual(r, { ...good, dabs: [dab, inside], pauses: [], tools: { a: 1 } });
});
