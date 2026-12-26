import assert from "node:assert/strict";
import { test } from "node:test";
import { lineUp, Through, toGrid } from "./canvas.ts";
import type { V3 } from "./camera.ts";

test("clicks in one spot go through what lies there and round again", () => {
  const t = new Through(), l = ["lid", "box", "screw"];
  assert.deepEqual([t.pick(10, 10, l), t.pick(11, 10, l), t.pick(10, 12, l), t.pick(10, 10, l)], [0, 1, 2, 0]);
  // Elsewhere, over other things, or after choosing in the list, it starts at the front.
  t.pick(10, 10, l);
  assert.equal(t.pick(40, 10, l), 0);
  assert.equal(t.pick(40, 10, ["lid"]), 0);
  assert.equal(t.pick(40, 10, l, true), 1);
  t.forget();
  assert.equal(t.pick(40, 10, l), 0);
  assert.equal(t.pick(40, 10, []), 0);
});
test("a drag catches on the parts beside it, and says on what", () => {
  const own = { lo: [0, 0, 0] as V3, hi: [10, 10, 10] as V3 }, wall = { lo: [30, 0, 0] as V3, hi: [40, 10, 24] as V3, name: "Wall" };
  const at = (axis: 0 | 1 | 2, v: V3) => { const c = lineUp(own, axis, v, [wall], 0.6); return c && [+c.by.toFixed(6), c.why]; };
  assert.deepEqual(at(0, [19.6, 0, 0]), [20, "Against Wall"]);
  assert.deepEqual(at(0, [30.3, 0, 0]), [30, "Level with the right of Wall"]);
  assert.deepEqual(at(2, [0, 0, 14.2]), [14, "Level with the top of Wall"]);
  assert.deepEqual(at(2, [0, 0, 7.3]), [7, "Centred on Wall"]);
  assert.deepEqual(at(2, [0, 0, -0.4]), [0, "On the bed"]);
  assert.equal(at(0, [12, 0, 0]), null);
  assert.deepEqual(lineUp(own, 0, [19.6, 0, 0], [wall], 0.6)!.line, [[30, 5, 12], [30, 5, 5]]);
});
test("whole steps are counted from where the part stands", () => {
  assert.ok(Math.abs(toGrid(0.3, 4.1, 1) - 3.7) < 1e-9);
  assert.equal(toGrid(5, 0.4, 1), 0);
});
