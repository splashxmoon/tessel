import assert from "node:assert/strict";
import { test } from "node:test";
import type { ModelInfo } from "./api.ts";
import { ask, exported, source, type Exact } from "./exact.ts";
import { facts, settle, type Truth } from "./measure.ts";
import type { Spot, V3 } from "./spots.ts";

/** The wall of an upright cylinder in 12 flat strips, which lie inside the true one. */
function wall(x: number, r: number, h = 10, n = 12): Spot {
  const pts: number[] = [], at = (i: number, z: number): V3 => [x + r * Math.cos((i * 2 * Math.PI) / n), r * Math.sin((i * 2 * Math.PI) / n), z];
  for (let i = 0; i < n; i++) pts.push(...at(i, 0), ...at(i + 1, 0), ...at(i + 1, h), ...at(i, 0), ...at(i + 1, h), ...at(i, h));
  return { key: `w${x}`, kind: "face", part: 0, p: at(0, h / 2), n: [1, 0, 0], pts: new Float32Array(pts), flat: false };
}
const truth = (kind: Truth["kind"], more: Partial<Truth>): Truth => ({ kind, at: [0, 0, 0], axis: [0, 0, 1], r: null, other: null, size: null, ...more });
const told = (l: Spot[], t: (Truth | null)[]) => Object.fromEntries(facts(l, t).map((f) => [f.label, +f.value.toFixed(6)]));

test("a round face says its true radius and area, not those of its strips", () => {
  const f = told([wall(0, 5)], [truth("cylinder", { r: 5, size: 100 * Math.PI })]);
  assert.deepEqual(f, { Area: +(100 * Math.PI).toFixed(6), Radius: 5, Diameter: 10 });
  assert.ok(told([wall(0, 5)], [null]).Area < 100 * Math.PI - 1);
  const about = facts([wall(0, 5)], [truth("cylinder", { r: 5 })])[0];
  assert.ok(about.about, "an area that is only that of the strips says so");
  assert.deepEqual(told([wall(0, 5)], [truth("cylinder", { r: 5, size: 400, among: true })]), { Area: 400, "Radius here": 5, Diameter: 10 });
  assert.deepEqual(told([wall(0, 5)], [truth("cone", { other: 30, size: 7 })]), { Area: 7, "Cone angle": 60 });
});
test("between two shafts the distances are the true ones", () => {
  const a = truth("cylinder", { r: 3 }), b = truth("cylinder", { r: 4, at: [20, 0, 5] }), f = told([wall(0, 3), wall(20.013, 4)], [a, b]);
  assert.equal(f["Centre to centre"], 20);
  assert.equal(f.Closest, 13);
  const far = facts([wall(0, 3), wall(20, 4)], [a, truth("free", {})]).find((x) => x.label === "Closest")!;
  assert.ok(far.about, "between facets only, and told so");
});
test("the closest places settle on the true surfaces, or not at all", () => {
  const ball = truth("sphere", { r: 5, at: [0, 0, 20] }), floor = truth("flat", {});
  assert.ok(Math.abs(settle([0, 0.1, 14.9], [0, 0.1, 0], ball, floor)!.d - 15) < 1e-9);
  const ring = truth("torus", { r: 1, other: 10, at: [0, 0, 5] });
  assert.ok(Math.abs(settle([10, 0, 4.01], [10, 0, 0], ring, floor)!.d - 4) < 1e-9);
  assert.equal(settle([3, 0, 16], [3, 0, 0], ball, floor), null, "the true closest place is not on what was picked");
  assert.equal(settle([0, 0, 1], [0, 0, 0], truth("free", {}), floor), null);
});
test("what a pick sends is small, and says its size", () => {
  const a = ask(wall(0, 5, 10, 400));
  assert.ok(a.on.length <= 26 && Math.abs(a.size - 100 * Math.PI) < 0.1);
});
test("which shape the figures come from is said, with the reason", () => {
  const m = (...p: object[]) => ({ parts: p.map((x) => ({ name: "a", ...x })) }) as unknown as ModelInfo, s = [wall(0, 5)];
  assert.equal(source([null], s, m({ exact: false })), "", "a copy without exact shapes says nothing");
  assert.match(source(null, s, m({ exact: true })), /while the exact shape is made/);
  assert.equal(source([truth("flat", {})], s, m({ exact: true })), "From the exact shape.");
  assert.equal(source([{ why: "hull()" }], s, m({ lost: "hull()" })), "From the mesh: hull() has no exact shape.");
  assert.equal(source([{ why: "it came out 0.4 mm off the mesh" }], s, m({ exact: true })), "From the mesh: it came out 0.4 mm off the mesh.");
});
test("an export says which parts have true curves", () => {
  const x = (...parts: Exact["parts"]): Exact => ({ on: true, ready: true, done: 1, of: 1, parts });
  assert.equal(exported(x({ name: "a", exact: true })), "It is exact, with true curves.");
  assert.equal(exported(x({ name: "a", exact: true }, { name: "b", why: "hull()" })), "Exact: a. In flat facets: b (hull() has no exact shape).");
  assert.equal(exported({ ...x({ name: "a", why: "none" }), on: false }), "Curved surfaces are flat facets in it.");
  assert.match(exported(x({ name: "a", exact: true, pieces: ["letters"] })), /straight pieces: letters/);
});
