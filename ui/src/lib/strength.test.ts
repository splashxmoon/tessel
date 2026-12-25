import assert from "node:assert/strict";
import { test } from "node:test";
import type { Vec3 } from "./api";
import * as T from "./strength.ts";
import { STRESS, missing, type HoldPick, type PushPick } from "./sim.ts";

/** The inside or outside of a round face along x, r mm, as triangles. */
function tube(r: number, x0: number, x1: number, hole: boolean, y = 0, n = 24): Float32Array {
  const p = (i: number, x: number) => { const a = (2 * Math.PI * i) / n; return [x, y + r * Math.cos(a), r * Math.sin(a)]; }, out: number[] = [];
  for (let i = 0; i < n; i++) {
    const [a, b, c, d] = [p(i, x0), p(i + 1, x0), p(i + 1, x1), p(i, x1)];
    out.push(...(hole ? [a, c, b, a, d, c] : [a, b, c, a, c, d]).flat());
  }
  return new Float32Array(out);
}
const near = (a: readonly number[], b: readonly number[], by = 1e-3) => a.forEach((v, k) => assert.ok(Math.abs(v - b[k]) < by, `${a} not ${b}`));

test("a round face is told from a flat one, and a hole from a peg", () => {
  assert.equal(T.roundOf(new Float32Array([0, 0, 0, 1, 0, 0, 0, 1, 0])), null);
  for (const hole of [true, false]) {
    const r = T.roundOf(tube(3, -5, 7, hole, 2))!;
    near([Math.abs(r.axis[0]), r.axis[1], r.axis[2], r.r], [1, 0, 0, 3]);
    near(r.mid, [1, 2, 0]);
    assert.equal(r.hole, hole);
  }
});

const hold: HoldPick = { id: 1, lo: [0, 0, 0], hi: [10, 10, 0], n: [0, 0, -1], flat: true };
const push: PushPick = { id: 2, at: [5, 5, 10], n: [0, 0, 1], newtons: 10, way: "in", spread: 2, lo: [0, 0, 10], hi: [10, 10, 10], flat: true };

test("each way to hold and push asks the core for what it says", () => {
  assert.deepEqual(T.holdAsk(hold), { Box: { lo: [0, 0, 0], hi: [10, 10, 0] } });
  const near = { lo: [-0.02, -0.02, -0.02], hi: [10.02, 10.02, 0.02], facing: [0, 0, -1] };
  assert.deepEqual(T.holdAsk({ ...hold, kind: "slide" }), { Slide: near });
  assert.deepEqual(T.holdAsk({ ...hold, kind: "moved", mm: [0, 0, 1] }), { Moved: { ...near, mm: [0, 0, 1] } });
  assert.deepEqual(T.holdAsk({ ...hold, kind: "spring", stiff: 5 }), { Spring: { ...near, n_per_mm: 5 } });
  // A slanted face shares its box with its neighbours, so it says which way it looks.
  assert.ok("Face" in (T.holdAsk({ ...hold, n: [0, 0.6, 0.8] }) as object));
  // Along a hole's axis the box ends just inside, so the flat faces at its ends stay out.
  const pin = T.holdAsk({ ...hold, flat: false, axis: [0, 0, 1], hi: [10, 10, 5] }) as { Box: { lo: Vec3; hi: Vec3 } };
  assert.deepEqual([pin.Box.lo[2], pin.Box.hi[2], pin.Box.lo[0]], [0.02, 4.98, -0.02]);

  const down: Vec3 = [0, 0, -1], kind = (p: Partial<PushPick>) => T.pushAsk({ ...push, ...p }, down) as Record<string, Record<string, unknown>>;
  assert.deepEqual(kind({}).Force, { at: [5, 5, 10], newtons: [0, 0, -10], spread_mm: 2 });
  assert.equal(kind({ kind: "pressure", bar: 2 }).Press.pascals, 2e5);
  assert.deepEqual(kind({ kind: "bearing" }).Bearing.newtons, [0, 0, -10]);
  assert.deepEqual(kind({ kind: "torque", nm: 3 }).Carry.newton_metres, [0, 0, -3]);
  assert.deepEqual(kind({ kind: "remote", from: [100, 0, 0] }).Carry.at, [100, 0, 0]);
});

test("a screw goes through two holes in line and takes the largest size that fits", () => {
  const head = T.roundOf(tube(3.3, 0, 5, true))!, thread = T.roundOf(tube(2.5, 5, 20, true))!;
  const s = T.screwOf(1, head, thread) as T.ScrewPick;
  assert.equal(s.size, "M6");
  near(s.from, [0, 0, 0]); near(s.to, [20, 0, 0]);
  assert.match(T.screwOf(1, head, T.roundOf(tube(2.5, 5, 20, true, 4))!) as string, /not in line/);
  assert.match(T.screwOf(1, T.roundOf(tube(0.5, 0, 5, true))!, thread) as string, /too small/);
  // Shigley's K = 0.2: M6 at 5 kN takes 6 N m.
  assert.ok(Math.abs(T.torque("M6", 5000) - 6) < 1e-9);
  // Tightened by hand it stays well below what the screw is tested to.
  for (const [size, area] of T.SIZES) for (const [grade, proof] of T.GRADES) assert.ok(T.usual(size, grade) < 0.4 * area * proof, `${size} ${grade}`);
});

test("only what was set is asked for", () => {
  assert.deepEqual(T.extraAsk(STRESS), {});
  const extra: T.Extra = { ...T.EXTRA, between: "touch", joints: [{ a: "a", b: "b", fit: "bonded", friction: 0 }], print: { ...T.PRINT, up: "x" }, repeat: T.REPEAT };
  const all = T.extraAsk({ part: "", extra });
  assert.deepEqual([all.between, all.friction, all.joints?.length, all.print?.up], ["touch", 0.2, 1, [1, 0, 0]]);
  assert.deepEqual(T.alsoAsked({ part: "", heat: true, screws: [], friction: null, ...all }), all);
  // One part alone meets no other.
  assert.deepEqual(Object.keys(T.extraAsk({ part: "a", extra })), ["print", "repeat"]);
  assert.deepEqual(T.spinAsk({ ...T.EXTRA, spin: { axis: "y", centre: [0, 0, 0], rpm: 100 } }), [{ Spin: { axis: [0, 1, 0], centre: [0, 0, 0], rpm: 100 } }]);
});

test("spinning, a tight screw or a set movement is load enough", () => {
  const held = { ...STRESS, holds: [hold] };
  assert.match(missing(held)!, /pushes/);
  assert.equal(missing({ ...held, extra: { ...T.EXTRA, spin: { axis: "z", centre: [0, 0, 0], rpm: 100 } } }), null);
  assert.equal(missing({ ...held, holds: [hold, { ...hold, id: 3, kind: "moved", mm: [0, 0, 1] }] }), null);
  assert.match(missing({ ...held, holds: [{ ...hold, kind: "moved", mm: [0, 0, 0] }] })!, /pushes/);
});
