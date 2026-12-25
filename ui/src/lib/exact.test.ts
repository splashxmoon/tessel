import assert from "node:assert/strict";
import { test } from "node:test";
import type { ModelInfo } from "./api.ts";
import { ask, exported, source, type Exact } from "./exact.ts";
import { facts, type Truth } from "./measure.ts";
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
/** One flat four-sided face. */
function quad(n: V3, ...[a, b, c, d]: V3[]): Spot { return { key: `${a}`, kind: "face", part: 0, p: a, n, pts: new Float32Array([...a, ...b, ...c, ...a, ...c, ...d]), flat: true }; }
const gap = (l: Spot[], t: Truth[]) => facts(l, t).find((f) => f.label === "Closest")!;
test("the closest places settle on the true surfaces", () => {
  // A shaft of radius 5 on its side of a wall 12 from its axis, turned so that a facet faces the wall.
  const shaft = wall(0, 5), t = truth("cylinder", { r: 5 }), k = Math.PI / 12, c = Math.cos(k), s = Math.sin(k);
  for (let i = 0; i < shaft.pts.length; i += 3) { const [x, y] = [shaft.pts[i], shaft.pts[i + 1]]; shaft.pts[i] = x * c - y * s; shaft.pts[i + 1] = x * s + y * c; }
  const side = quad([-1, 0, 0], [12, -20, 0], [12, 20, 0], [12, 20, 10], [12, -20, 10]), flat = truth("flat", { at: [12, 0, 0], axis: [-1, 0, 0] });
  const f = gap([shaft, side], [t, flat]);
  assert.ok(Math.abs(f.value - 7) < 1e-6 && !f.about, `${f.value}`);
});
test("a distance never runs past the end of what was picked", () => {
  // The top and a side of a 20 mm cube with every edge bevelled by 0.2: they end 0.2 from the lost edge, both ways.
  const top = quad([0, 0, 1], [0.2, 0.2, 20], [19.8, 0.2, 20], [19.8, 19.8, 20], [0.2, 19.8, 20]), side = quad([1, 0, 0], [20, 0.2, 0.2], [20, 19.8, 0.2], [20, 19.8, 19.8], [20, 0.2, 19.8]);
  const f = gap([top, side], [truth("flat", { at: [0, 0, 20] }), truth("flat", { at: [20, 0, 0], axis: [1, 0, 0] })]);
  assert.ok(Math.abs(f.value - 0.2 * Math.SQRT2) < 1e-5, `${f.value}`);
  // A shaft beside a wall that ends 0.2 short of the place that faces it.
  const short = quad([-1, 0, 0], [6, 0.2, 0], [6, 9, 0], [6, 9, 10], [6, 0.2, 10]);
  const g = gap([wall(0, 5, 10, 96), short], [truth("cylinder", { r: 5 }), truth("flat", { at: [6, 0, 0], axis: [-1, 0, 0] })]);
  assert.ok(g.about && g.value > 1, "measured between the facets, and told so");
});
test("a total over several picks says when one of them is only that of its facets", () => {
  const t = truth("cylinder", { r: 5, size: 314 }), sum = (b: Truth) => facts([wall(0, 5), wall(20, 5), wall(40, 5)], [t, t, b])[0];
  assert.ok(!sum(t).about && sum(truth("cylinder", { r: 5 })).about);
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
