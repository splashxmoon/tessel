import assert from "node:assert/strict";
import { test } from "node:test";
import { layOut, read, tests } from "./settings.ts";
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
test("the plate gets its plan and what else it kept, unread", () => {
  const plan = { pieces: { a: { copies: 2, turn: [[1, 0, 0], [0, 1, 0], [0, 0, 1]] as [[number, number, number], [number, number, number], [number, number, number]] } }, scale: 2, apart: true };
  const extras = { pauses: [{ at: 3 }], other: "as it is" }, back = read(JSON.parse(JSON.stringify({ plan, extras })), [], usual);
  assert.deepEqual([back.plan, back.extras], [plan, extras]);
  assert.ok(!("extras" in read({ plan }, [], usual)));
  const did: unknown[] = [], old = { put: (...a: unknown[]) => did.push(a), setScale: (k: number) => did.push(k), setApart: (k: boolean) => did.push(k) };
  layOut(old, plan, extras);
  assert.deepEqual(did, [["a", plan.pieces.a], 2, true]);
  layOut({ ...old, take: (...a: unknown[]) => did.push(a) } as typeof old, plan, extras);
  assert.deepEqual(did.at(-1), [plan, extras]);
});
