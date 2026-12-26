import assert from "node:assert/strict";
import { test } from "node:test";
import * as G from "./geom.ts";
import type { P } from "./geom.ts";

const near = (a: number, b: number, e = 1e-6) => assert.ok(Math.abs(a - b) < e, `${a} is not ${b}`);

test("copper of any form is measured edge to edge", () => {
  near(G.gap({ pts: [[0, 0]], r: 0.3 }, { pts: [[1, 0]], r: 0.2 }), 0.5);
  near(G.gap({ pts: [[0, 0], [10, 0]], r: 0.1 }, { pts: [[5, 1]], r: 0.3 }), 0.6);
  near(G.gap({ pts: [[0, 0], [10, 0]], r: 0.1 }, { pts: [[5, -3], [5, 3]], r: 0.1 }), -0.2);
  const pad: G.Shape = { pts: [[-1, -1], [1, -1], [1, 1], [-1, 1]], r: 0.2 };
  near(G.gap(pad, { pts: [[2, 2]], r: 0 }), Math.SQRT2 - 0.2);
  near(G.gap(pad, { pts: [[0, 0]], r: 0.1 }), -0.3);
  near(G.gap({ pts: [[-0.1, 0], [0.1, 0]], r: 0 }, pad), -0.2);
});
test("an elbow keeps to 45 degrees whichever part comes first", () => {
  for (const slant of [true, false]) for (const b of [[7, 3], [-7, 3], [2, -9], [5, 5], [0, 4]] as P[]) {
    const p = G.elbow([0, 0], b, slant);
    assert.deepEqual(p[p.length - 1], b);
    for (let i = 1; i < p.length; i++) assert.ok(G.straight(p[i - 1], p[i]));
  }
  assert.deepEqual(G.elbow([0, 0], [7, 3], true)[1], [3, 3]);
  assert.deepEqual(G.elbow([0, 0], [7, 3], false)[1], [4, 0]);
});
test("needless points go, corners and turns back stay", () => {
  assert.deepEqual(G.simple([[0, 0], [1, 0], [1, 0], [4, 0], [4, 2]]), [[0, 0], [4, 0], [4, 2]]);
  assert.deepEqual(G.simple([[0, 0], [4, 0], [2, 0]]), [[0, 0], [4, 0], [2, 0]]);
});
test("a board's size and corners are read back from its edge", () => {
  assert.deepEqual(G.squared(G.rectangle([1, 2, 51, 32], 3)), { box: [1, 2, 51, 32], corner: 3 });
  assert.deepEqual(G.squared(G.rectangle([0, 0, 10, 10])), { box: [0, 0, 10, 10], corner: 0 });
  assert.equal(G.squared([[0, 0], [10, 0], [12, 10], [0, 10]]), null);
  assert.deepEqual(G.squared(G.rectangle([0, 0, 10, 20], 5)), { box: [0, 0, 10, 20], corner: 5 });
});
test("round holes are known by their form", () => {
  assert.deepEqual(G.round(G.circle([5, -2], 3.2)), { at: [5, -2], across: 3.2 });
  assert.equal(G.round(G.rectangle([0, 0, 10, 10], 3)), null);
});
test("lengths are read in either unit", () => {
  near(G.read("0.3", "mm"), 0.3); near(G.read("12", "mil"), 0.3048); near(G.read("12 mil", "mm"), 0.3048); near(G.read("0,5mm", "mil"), 0.5); near(G.read(".1in", "mm"), 2.54);
  assert.ok(Number.isNaN(G.read("wide", "mm")));
  assert.equal(G.show(0.2, "mil"), "7.9"); assert.equal(G.show(-0.00001, "mm"), "0");
});
