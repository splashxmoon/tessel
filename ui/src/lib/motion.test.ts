import assert from "node:assert/strict";
import { test } from "node:test";
import * as M from "./motion.ts";

const near = (a: ArrayLike<number>, b: number[], by = 1e-5) => b.forEach((v, i) => assert.ok(Math.abs(a[i] - v) < by, `${Array.from(a)} is not ${b}`));
/** Where a pose puts a point. */
const put = (p: ArrayLike<number>, v: number[]) => {
  const [x, y, z, w] = [p[3], p[4], p[5], p[6]], t = [2 * (y * v[2] - z * v[1]), 2 * (z * v[0] - x * v[2]), 2 * (x * v[1] - y * v[0])];
  return [v[0] + w * t[0] + y * t[2] - z * t[1] + p[0], v[1] + w * t[1] + z * t[0] - x * t[2] + p[1], v[2] + w * t[2] + x * t[1] - y * t[0] + p[2]];
};
const S = Math.SQRT1_2;
const track: M.Track = { times: [0, 1, 3], parts: ["base", "arm"], poses: [[[0, 0, 0, 0, 0, 0, 1], [0, 0, 0, 0, 0, 0, 1]], [[0, 0, 0, 0, 0, 0, 1], [10, 0, 0, 0, 0, S, S]], [[0, 0, 0, 0, 0, 0, 1], [10, 0, 0, 0, 0, 1, 0]]] };

test("a part is found between two samples, turning evenly", () => {
  near(M.posesAt(track, 0.5).subarray(7), [5, 0, 0, 0, 0, Math.sin(Math.PI / 8), Math.cos(Math.PI / 8)]);
  near(M.posesAt(track, 2).subarray(7), [10, 0, 0, 0, 0, Math.sin(Math.PI * 0.375), Math.cos(Math.PI * 0.375)]);
  near(M.posesAt(track, 99).subarray(7), [10, 0, 0, 0, 0, 1, 0]);
  near(M.posesAt(track, -1).subarray(7), [0, 0, 0, 0, 0, 0, 1]);
  // The same turn written with the other sign is no turn at all.
  near(M.between([0, 0, 0, 0, 0, S, S], [0, 0, 0, 0, 0, -S, -S], 0.5) as number[], [0, 0, 0, 0, 0, S, S]);
});

test("the player keeps time by the clock, stops at the end and starts over", () => {
  const p = new M.Player(track, ["arm", "screw", "base"]);
  assert.equal(p.tick(0), true, "drawn once as it is");
  assert.equal(p.tick(16), false, "and not again while nothing moves");
  p.speed = 2; p.play(); p.tick(1000); p.tick(1050);
  assert.ok(Math.abs(p.at - 0.1) < 1e-9);
  p.tick(99_000);
  assert.ok(Math.abs(p.at - 0.3) < 1e-9, "a sleeping tab does not jump");
  assert.equal(p.poses()[1], null, "a part the track does not know stands still");
  p.seek(3); assert.equal(p.at, 3);
  p.play(); assert.equal(p.at, 0);
  p.seek(2.99); p.tick(1); p.tick(90);
  assert.ok(!p.playing && p.at === 3);
});

test("a spinning part turns about its own centre, right-handed, at a pace to follow", () => {
  near(put(M.turned([0, 0, 2], [10, 0, 0], Math.PI / 2), [11, 0, 5]), [10, 1, 5]);
  near(put(M.turned([1, 0, 0], [0, 3, 4], 1.234), [7, 3, 4]), [7, 3, 4]);
  assert.deepEqual([M.drawnTurns(12000), M.drawnTurns(-12000), M.drawnTurns(6)], [0.5, -0.5, 0.1]);
  const t = new M.Turning([{ name: "fan", axis: [0, 0, 1], centre_mm: [0, 0, 0], rpm: 9000, inertia_kg_m2: null }], ["duct", "fan"]);
  t.tick(1); t.tick(501);
  assert.equal(t.poses()[0], null);
  near(put(t.poses()[1]!, [1, 0, 0]), [0, 1, 0]);
});

test("long charts keep their peaks, and one long touch is one mark", () => {
  const times = Array.from({ length: 5000 }, (_, i) => i / 1000), values = times.map((_, i) => (i === 3333 ? -9 : 0));
  const o = M.outline(times, values);
  assert.ok(o.length <= 260 && o.some((p) => p[1] === -9));
  assert.equal(M.peak(values), -9);
  const hit = (time: number, depth_mm: number, b = "arm") => ({ a: "stop", b, time, depth_mm });
  assert.deepEqual(M.touches([hit(1, 0.1), hit(1.01, 0.3), hit(1.02, 0.2), hit(1.015, 0.1, "rod"), hit(2, 0.1)], 0.02).map((t) => [t.b, t.time, t.until, t.depth_mm]), [["arm", 1, 1.02, 0.3], ["rod", 1.015, 1.015, 0.1], ["arm", 2, 2, 0.1]]);
});

test("a track is read as the core packs it", () => {
  const nums = [0, 0.5, ...Array.from({ length: 28 }, (_, i) => i)], data = new ArrayBuffer(8 + nums.length * 4);
  new Uint32Array(data, 0, 2).set([2, 2]);
  new Float32Array(data, 8).set(nums);
  const t = M.readTrack(data, ["a", "b"]);
  assert.deepEqual(t.times, [0, 0.5]);
  assert.deepEqual(t.poses[1][0], [14, 15, 16, 17, 18, 19, 20]);
  assert.throws(() => M.readTrack(data, ["a"]));
});
