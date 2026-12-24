import assert from "node:assert/strict";
import { test } from "node:test";
import { bendOf, closest, draftOf, facts, lineOf, roundOf } from "./measure.ts";
import { boxed, crosses, Tree } from "./pick.ts";
import { strung, type Spot, type V3 } from "./spots.ts";

const spot = (kind: Spot["kind"], pts: number[], p: V3, n: V3, flat = kind === "face"): Spot => ({ key: `${kind}${pts[0]}${p}`, kind, part: 0, p, n, pts: new Float32Array(pts), flat });
/** A flat square at height `z`, 10 across. */
const square = (z: number, n: V3 = [0, 0, 1]) => spot("face", [0, 0, z, 10, 0, z, 10, 10, z, 0, 0, z, 10, 10, z, 0, 10, z], [5, 5, z], n);
/** The wall of an upright cylinder. */
function wall(x: number, y: number, r: number, h = 10, n = 48): Spot {
  const pts: number[] = [], at = (i: number, z: number): V3 => [x + r * Math.cos((i * 2 * Math.PI) / n), y + r * Math.sin((i * 2 * Math.PI) / n), z];
  for (let i = 0; i < n; i++) pts.push(...at(i, 0), ...at(i + 1, 0), ...at(i + 1, h), ...at(i, 0), ...at(i + 1, h), ...at(i, h));
  return spot("face", pts, at(0, h / 2), [1, 0, 0], false);
}
const told = (...l: Spot[]) => Object.fromEntries(facts(l).map((f) => [f.label, +f.value.toFixed(2)]));

test("a round face gives its axis and radius", () => {
  const l = roundOf(wall(3, 4, 5).pts)!;
  assert.ok(Math.abs(l.r! - 5) < 0.01 && Math.abs(l.p[0] - 3) < 0.02 && Math.abs(l.p[1] - 4) < 0.02 && Math.abs(Math.abs(l.n[2]) - 1) < 1e-6);
  assert.equal(roundOf(square(0).pts), null);
  assert.deepEqual([told(wall(0, 0, 5)).Radius, told(wall(0, 0, 5)).Diameter], [5, 10]);
});

test("between two things: apart, axes, angles and corners", () => {
  assert.equal(told(square(0), square(7)).Apart, 7);
  assert.equal(told(wall(0, 0, 3), wall(20, 0, 4))["Centre to centre"], 20);
  assert.ok(Math.abs(told(wall(0, 0, 3), wall(20, 0, 4)).Closest - 13) < 0.05);
  const edge = spot("edge", [30, 0, 0, 30, 0, 10], [30, 0, 5], [0, 0, 1]);
  assert.equal(told(edge, wall(0, 0, 3))["Edge to axis"], 30);
  assert.equal(told(spot("edge", [0, 0, 0, 10, 0, 0], [5, 0, 0], [1, 0, 0]), spot("edge", [0, 0, 0, 10, 10, 0], [5, 5, 0], [0.70710678, 0.70710678, 0]))["Angle"], 45);
  const c = (p: V3) => spot("corner", p, p, [0, 0, 1], false);
  assert.deepEqual(told(c([0, 0, 0]), c([3, 4, 0])), { Closest: 5, X: 3, Y: 4, Z: 0 });
  assert.equal(told(c([5, 5, 9]), square(2))["Corner to face"], 7);
  assert.equal(lineOf(c([0, 0, 0])), null);
});

test("the closest points of two faces, where they are", () => {
  const r = closest(square(0), spot("face", [20, 0, 5, 30, 0, 5, 30, 10, 5], [25, 3, 5], [0, 0, 1]));
  assert.ok(Math.abs(r.d - Math.hypot(10, 5)) < 1e-4 && r.from[0] === 10 && r.to[0] === 20 && !r.about);
});

test("draft and bend at every corner of a surface", () => {
  assert.deepEqual([...draftOf(new Float32Array([0, 0, 1, 1, 0, 0, 0, 0, -1]), [0, 0, 1])].map(Math.round), [90, 0, -90]);
  const n = new Float32Array([1, 0, 0, 0, 1, 0, 1, 0, 0]);
  assert.ok(bendOf(new Float32Array([5, 0, 0, 0, 5, 0, 5, 0, 5]), n)[0] > 0.15);
  assert.equal(bendOf(square(0).pts, new Float32Array(18).fill(0).map((_, i) => +(i % 3 === 2)))[0], 0);
});

test("the tree finds what a plain search finds", () => {
  let seed = 7; const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647, pts = new Float32Array(3000 * 9);
  for (let t = 0; t < 3000; t++) { const c = [rnd() * 100, rnd() * 100, rnd() * 100]; for (let i = 0; i < 9; i++) pts[t * 9 + i] = c[i % 3] + rnd() * 6; }
  const tree = new Tree(pts), slow = (o: V3, d: V3) => {
    const out: number[] = [];
    for (let t = 0; t < 3000; t++) {
      const [a, b, c] = [0, 3, 6].map((k) => [pts[t * 9 + k], pts[t * 9 + k + 1], pts[t * 9 + k + 2]] as V3), sub = (x: V3, y: V3): V3 => [x[0] - y[0], x[1] - y[1], x[2] - y[2]], X = (x: V3, y: V3): V3 => [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]], D = (x: V3, y: V3) => x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
      const e = sub(b, a), f = sub(c, a), h = X(d, f), k = D(e, h);
      if (Math.abs(k) < 1e-12) continue;
      const s = sub(o, a), u = D(s, h) / k, q = X(s, e), v = D(d, q) / k, far = D(f, q) / k;
      if (u >= 0 && v >= 0 && u + v <= 1 && far > 0) out.push(far);
    }
    return out.sort((x, y) => x - y);
  };
  let met = 0;
  for (let i = 0; i < 60; i++) {
    const o: V3 = [-20, rnd() * 100, rnd() * 100], to: V3 = [120, rnd() * 100 - o[1], rnd() * 100 - o[2]], l = Math.hypot(...to), d = to.map((v) => v / l) as V3, all = slow(o, d), first = tree.first(o, d);
    assert.equal(tree.all(o, d).length, all.length);
    if (all.length) { met++; assert.ok(Math.abs(first!.far - all[0]) < 1e-3); } else assert.equal(first, null);
  }
  assert.ok(met > 20);
});

test("a box holds what is all inside, or what it touches", () => {
  const pts = new Float32Array([1, 1, 0, 2, 2, 0, 8, 8, 0, 20, 20, 0, 30, 30, 0, 31, 31, 0]), r = { x0: 0, y0: 0, x1: 10, y1: 10 }, to = (x: number, y: number): [number, number] => [x, y];
  assert.deepEqual([...boxed(pts, 2, (i) => i, to, r, true)], [0]);
  assert.deepEqual([...boxed(pts, 2, (i) => i, to, r, false)].sort(), [0, 1]);
  assert.ok(crosses([-5, 5], [15, 5], r) && !crosses([-5, 5], [-1, 20], r));
});

test("an edge is followed from the end nearest the part", () => {
  const e = new Float32Array([10, 0, 0, 20, 0, 0, 10, 0, 0, 0, 0, 0, 20, 0, 0, 20, 10, 0]);
  assert.deepEqual(strung(e, [0, 1, 0]), [[0, 0, 0], [20, 0, 0], [20, 10, 0]]);
  assert.deepEqual(strung(e, [20, 12, 0])[0], [20, 10, 0]);
  const loop = new Float32Array([0, 0, 0, 9, 0, 0, 9, 0, 0, 9, 9, 0, 9, 9, 0, 0, 0, 0]), l = strung(loop, [0, 0, 0]);
  assert.deepEqual([l.length, l[0], l.at(-1)], [4, [0, 0, 0], [0, 0, 0]]);
});
