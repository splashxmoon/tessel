import assert from "node:assert/strict";
import { test } from "node:test";
import * as S from "./sim.ts";

const face = { p: [3, 0, 10] as S.HoldPick["lo"], n: [0, 0, 1] as S.HoldPick["lo"], pts: new Float32Array([-10, -5, 10, 10, -5, 10, 10, 5, 10, -10, -5, 10, 10, 5, 10, -10, 5, 10]) };

test("a withheld figure gives its reason, whichever name it goes by", () => {
  const l = ["cd: shock waves: none are modelled", "cl: too thin"];
  assert.equal(S.heldBack(l, "cd"), "shock waves: none are modelled");
  assert.equal(S.heldBack(l, "ld", "cl"), "too thin");
  assert.equal(S.heldBack(l, "c"), null);
  assert.equal(S.heldBack(undefined, "cd"), null);
});

test("numbers read well at any size", () => {
  assert.deepEqual([0, 0.00001, 0.0123, 0.456, 1.234, 45.67, -456.7, 12345].map(S.figure), ["0", "1.0e−5", "0.0123", "0.456", "1.23", "45.7", "−457", "12,345"]);
  assert.deepEqual([S.moved(0.0042), S.moved(1.5)], ["4.20 µm", "1.50 mm"]);
});

test("picked faces become the holds and pushes the core reads", () => {
  const hold = S.holdOf(1, face), push = S.pushOf(2, face, 100);
  assert.deepEqual([hold.lo, hold.hi], [[-10, -5, 10], [10, 5, 10]]);
  // The patch is no larger than the face: a circle of 200 mm² is 8 mm across its half.
  assert.equal(push.spread, 8);
  assert.equal(S.pushOf(2, face, 20).spread, 2);
  const ask = S.askOf({ ...S.STRESS, floor: true, holds: [hold], pushes: [{ ...push, newtons: 25 }], weight: true });
  assert.deepEqual(ask.holds, ["Floor", { Box: { lo: [-10, -5, 10], hi: [10, 5, 10] } }]);
  assert.deepEqual(ask.loads, [{ Force: { at: [3, 0, 10], newtons: [0, 0, -25], spread_mm: 8 } }, { Weight: { g: 1 } }]);
  assert.deepEqual([S.direction({ ...push, way: "out" }), S.direction({ ...push, way: "-x" })], [[0, 0, 1], [-1, 0, 0]]);
});

test("a check waits until it is held and pushed", () => {
  assert.match(S.missing(S.STRESS)!, /held/);
  assert.match(S.missing({ ...S.STRESS, floor: true })!, /pushes/);
  assert.equal(S.missing({ ...S.STRESS, floor: true, weight: true }), null);
});

test("the bend is drawn at a round scale, and never smaller than it is", () => {
  assert.equal(S.exaggerate(100, 0.01, 1), 1000);
  assert.equal(S.exaggerate(100, 0.03, 1), 200);
  assert.equal(S.exaggerate(100, 50, 1), 1);
  assert.equal(S.exaggerate(100, 0.01, 0), 0);
  assert.equal(S.exaggerate(100, 0, 1), 1);
});

test("the verdict turns where the core's does", () => {
  assert.deepEqual([0.9, 1.2, 2, 5].map((s) => S.safetyWords(s).level), ["bad", "warn", "good", "good"]);
  assert.deepEqual([0.456, 1.26, 14.2, 400].map(S.safetyText), ["0.46", "1.3", "14", "Over 100"]);
});

test("a reason covers every figure it names, and all stands for any", () => {
  assert.equal(S.heldBack(["force_n, torque_nm: shared"], "torque_nm"), "shared");
  assert.equal(S.heldBack(["force_n, torque_nm: shared"], "torque"), null);
  assert.equal(S.heldBack(["all: it flew apart"], "hz"), "it flew apart");
});

test("a part taken out of the movement needs no holds and brings its weight along", () => {
  const s = { ...S.STRESS, weight: true, moment: 0.25 };
  assert.match(S.missing(s)!, /which part/);
  assert.equal(S.missing({ ...s, part: "rod" }), null);
  assert.deepEqual(S.askOf({ ...s, part: "rod" }).loads, []);
  assert.equal(S.askOf({ ...s, part: "rod" }).moment, 0.25);
  assert.ok(!("moment" in S.askOf(S.STRESS)));
});
