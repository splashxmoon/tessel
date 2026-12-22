import assert from "node:assert/strict";
import { test } from "node:test";
import * as F from "./flowmath.ts";

/** A flow made from a rule, with the cells where `solid` holds standing still. */
function grid(dims: F.V3, cell: number, origin: F.V3, v: (x: number, y: number, z: number) => number[], solid = (_x: number, _y: number, _z: number) => false): F.Grid {
  const data = new Float32Array(dims[0] * dims[1] * dims[2] * 4);
  for (let k = 0; k < dims[2]; k++) for (let j = 0; j < dims[1]; j++) for (let i = 0; i < dims[0]; i++) {
    const [x, y, z] = [origin[0] + i * cell, origin[1] + j * cell, origin[2] + k * cell];
    data.set(solid(x, y, z) ? [0, 0, 0, 0] : [...v(x, y, z), 0], ((k * dims[1] + j) * dims[0] + i) * 4);
  }
  return { dims, origin, cell, data };
}
const near = (a: number, b: number, by: number) => assert.ok(Math.abs(a - b) <= by, `${a} is not ${b} within ${by}`);

test("the field arrives as the core packs it", () => {
  const buf = new ArrayBuffer(28 + 2 * 4 * 4);
  new Uint32Array(buf, 0, 3).set([2, 1, 1]);
  new Float32Array(buf, 12).set([-5, 0, 3, 2.5, 1, 0, 0, 0.25, 0.5, 0, 0, -1]);
  const g = F.parseField(buf);
  assert.deepEqual([g.dims, g.origin, g.cell], [[2, 1, 1], [-5, 0, 3], 2.5]);
  assert.deepEqual([...g.data], [1, 0, 0, 0.25, 0.5, 0, 0, -1]);
});

test("an even stream is traced as a straight line, both ways from the seed", () => {
  const g = grid([40, 10, 10], 2, [-20, -9, -9], () => [1, 0, 0]);
  const l = F.trace(g, [0, 0.5, -0.5]);
  const n = l.length / 4;
  near(l[0], -20, 1.01); near(l[(n - 1) * 4], 58, 1.01);
  for (let i = 0; i < n; i++) { near(l[i * 4 + 1], 0.5, 1e-5); near(l[i * 4 + 2], -0.5, 1e-5); near(l[i * 4 + 3], 1, 1e-5); }
  for (let i = 1; i < n; i++) near(l[i * 4] - l[i * 4 - 4], 1, 1e-4);
  assert.equal(F.trace(g, [500, 0, 0]).length, 0);
});

test("air going round keeps its distance from the middle", () => {
  const g = grid([41, 41, 5], 1, [-20, -20, -2], (x, y) => [-y / 20, x / 20, 0]);
  const l = F.trace(g, [10, 0, 0], 200);
  assert.ok(l.length / 4 > 150);
  for (let i = 0; i < l.length; i += 4) near(Math.hypot(l[i], l[i + 1]), 10, 0.02);
});

test("a line ends at the body", () => {
  const g = grid([40, 10, 10], 1, [0, 0, 0], () => [1, 0, 0], (x) => x >= 20 && x < 24);
  const l = F.trace(g, [5, 4.5, 4.5]);
  assert.ok(l[l.length - 4] < 20 && l[l.length - 4] > 17, `ended at ${l[l.length - 4]}`);
  assert.deepEqual(F.bodyBox(g), { lo: [19.5, -0.5, -0.5], hi: [23.5, 9.5, 9.5] });
  assert.equal(F.bodyBox(grid([4, 4, 4], 1, [0, 0, 0], () => [1, 0, 0])), null);
});

test("the rake stands ahead of the nose, whichever way the wind blows", () => {
  const box = { lo: [-80, -33, 0] as F.V3, hi: [80, 33, 54] as F.V3 };
  const [a, b] = F.rakeEnds(box, "+x", F.RAKE);
  near(a[0], -80 - 0.35 * 160, 1e-9); near(b[0], a[0], 1e-9);
  assert.deepEqual([a[1], b[1]], [0, 0]);
  near(b[2] - a[2], 1.5 * 54, 1e-9); near((a[2] + b[2]) / 2, 27, 1e-9);
  const [c] = F.rakeEnds(box, "-x", F.RAKE);
  near(c[0], 80 + 0.35 * 160, 1e-9);
  // Laid flat it runs across; moved, its middle goes by shares of the body's size.
  const [d, e] = F.rakeEnds(box, "+y", { along: 1.5, across: 0.5, up: -0.5, turn: 90, length: 1 });
  near(d[1], -33 + 1.5 * 66, 1e-9); near(e[0] - d[0], 54, 1e-9); near((d[0] + e[0]) / 2, 80, 1e-9); near(d[2], 0, 1e-9); near(e[2], 0, 1e-6);
  assert.deepEqual(F.windAxes("-z"), { along: 2, sign: -1, up: 1, across: 0 });
  const g = grid([40, 10, 10], 2, [-20, -9, -9], () => [1, 0, 0]);
  const lines = F.rakeLines(g, [0, 0, -8], [0, 0, 8], 9);
  assert.equal(lines.length, 9);
  near(lines[8][2], 8, 1e-5);
});

test("lines from the core are read without copying", () => {
  const buf = new ArrayBuffer(4 + 4 + 8 * 4 + 4 + 4 * 4), u = new Uint32Array(buf), f = new Float32Array(buf);
  u[0] = 2; u[1] = 2; f.set([1, 2, 3, 0.5, 4, 5, 6, 0.7], 2); u[10] = 1; f.set([7, 8, 9, 1], 11);
  const l = F.parseLines(buf);
  assert.deepEqual(l.map((x) => [...x].map((v) => +v.toFixed(2))), [[1, 2, 3, 0.5, 4, 5, 6, 0.7], [7, 8, 9, 1]]);
});

test("Q is positive where the air spins and nothing where it only shears", () => {
  const spin = F.qCriterion(grid([12, 12, 12], 2, [-11, -11, -11], (x, y) => [-0.1 * y, 0.1 * x, 0]));
  near(spin.values[(6 * 12 + 6) * 12 + 6], 0.01, 1e-6);
  const shear = F.qCriterion(grid([12, 12, 12], 2, [-11, -11, -11], (_x, y) => [0.1 * y, 0, 0]));
  near(shear.values[(6 * 12 + 6) * 12 + 6], 0, 1e-7);
  const strain = F.qCriterion(grid([12, 12, 12], 2, [-11, -11, -11], (x, y) => [0.1 * x, -0.1 * y, 0]));
  near(strain.values[(6 * 12 + 6) * 12 + 6], -0.01, 1e-6);
  // Next to the body and at the edge it is left at nothing.
  const wall = F.qCriterion(grid([12, 12, 12], 2, [-11, -11, -11], (x, y) => [-0.1 * y, 0.1 * x, 0], (x) => x > 4));
  assert.equal(wall.values[(6 * 12 + 6) * 12 + 7], 0);
  assert.equal(spin.values[0], 0);
  // A large flow is thinned, and the answer stays the same.
  const big = grid([24, 24, 24], 1, [-11.5, -11.5, -11.5], (x, y) => [-0.1 * y, 0.1 * x, 0]);
  const thin = F.qCriterion(big, 2000);
  assert.deepEqual([thin.dims, thin.cell], [[12, 12, 12], 2]);
  near(thin.values[(6 * 12 + 6) * 12 + 6], 0.01, 1e-6);
  near(F.vorticityTop(big), 0.2, 1e-5);
  const order = F.positives(spin);
  assert.ok(order.length > 100);
  near(F.quantile(order, 0.5), 0.01, 1e-6);
  assert.equal(F.quantile(new Float32Array(), 0.5), 0);
});

test("a level surface of a ball is a ball", () => {
  const n = 28, values = new Float32Array(n * n * n);
  for (let k = 0; k < n; k++) for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) values[(k * n + j) * n + i] = 10 - Math.hypot(i - 13.5, j - 13.5, k - 13.5);
  const s = F.isosurface({ dims: [n, n, n], origin: [0, 0, 0], cell: 0.5, values }, 0);
  let area = 0;
  for (let t = 0; t < s.positions.length; t += 9) {
    const p = [0, 3, 6].map((o) => [s.positions[t + o], s.positions[t + o + 1], s.positions[t + o + 2]]);
    const u = p[1].map((v, m) => v - p[0][m]), w = p[2].map((v, m) => v - p[0][m]);
    const c = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
    area += Math.hypot(c[0], c[1], c[2]) / 2;
    for (const o of [0, 3, 6]) {
      const out = [s.positions[t + o] - 6.75, s.positions[t + o + 1] - 6.75, s.positions[t + o + 2] - 6.75], r = Math.hypot(out[0], out[1], out[2]);
      near(r, 5, 0.05);
      // The normal points out of the ball, towards the lower values, and the triangle faces that way too.
      near((out[0] * s.normals[t + o] + out[1] * s.normals[t + o + 1] + out[2] * s.normals[t + o + 2]) / r, 1, 0.02);
      assert.ok(c[0] * out[0] + c[1] * out[1] + c[2] * out[2] >= -1e-9);
    }
  }
  near(area, 4 * Math.PI * 25, 4 * Math.PI * 25 * 0.02);
  assert.equal(F.isosurface({ dims: [n, n, n], origin: [0, 0, 0], cell: 0.5, values }, 99).positions.length, 0);
  assert.ok(F.isosurface({ dims: [n, n, n], origin: [0, 0, 0], cell: 0.5, values }, 0, 50).positions.length <= 9 * 50 + 9 * 12 * n * n);
});

test("colours and scales", () => {
  assert.deepEqual(F.colourAt(F.SPEED, 0), F.SPEED[0][1]);
  assert.deepEqual(F.colourAt(F.SPEED, 7), F.SPEED[4][1]);
  near(F.colourAt(F.PRESSURE, 0.25)[0], (0.17 + 0.9) / 2, 1e-9);
  assert.match(F.cssRamp(F.PRESSURE), /^linear-gradient\(90deg, rgb\(43 92 230\) 0%, .* 100%\)$/);
  assert.match(F.glslRamp("ramp", F.SPEED), /^vec3 ramp\(float t\) \{ t = clamp\(t, 0\.0, 1\.0\); if \(t <= 0\.250\) return mix\(/);
  assert.deepEqual(F.ticks(0, 28), [0, 5, 10, 15, 20, 25]);
  assert.deepEqual(F.ticks(-4, 12, 4), [0, 5, 10]);
  assert.deepEqual(F.ticks(0.02, 0.11), [0.02, 0.04, 0.06, 0.08, 0.1]);
  assert.deepEqual(F.ticks(3, 3), [3]);
  assert.deepEqual([F.short(-0.5), F.short(12.345), F.short(1234.5), F.short(0.01234), F.short(0)], ["−0.5", "12.3", "1235", "0.0123", "0"]);
});

/** A box from -5 to 5 on every axis, as triangles turned outwards. */
function box(): Float32Array {
  const c = (i: number): F.V3 => [i & 1 ? 5 : -5, i & 2 ? 5 : -5, i & 4 ? 5 : -5];
  const quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
  return new Float32Array(quads.flatMap(([a, b, c2, d]) => [a, b, c2, a, c2, d].flatMap(c)));
}

test("the wall knows inside from outside and which way is out", () => {
  const w = new F.Wall(box(), 4);
  const top = w.near([1, 1, 7])!;
  near(top.dist, 2, 1e-5); near(top.out[2], 1, 1e-5);
  const inside = w.near([0, 4, 0])!;
  near(inside.dist, -1, 1e-5); near(inside.out[1], 1, 1e-5);
  assert.equal(w.near([0, 0, 30]), null);
});

test("with the wall a line slides round the real body, which the grid missed", () => {
  // Air slanting into a box the coarse grid never saw.
  const g = grid([30, 30, 12], 2, [-30, -30, -11], () => [0.95, 0.31, 0]);
  const inside = (l: Float32Array) => { for (let i = 0; i < l.length; i += 4) if (Math.max(Math.abs(l[i]), Math.abs(l[i + 1]), Math.abs(l[i + 2])) < 5 - 1e-4) return true; return false; };
  const seed: F.V3 = [-14, -4, 0];
  assert.ok(inside(F.trace(g, seed)), "without the wall the line should cross the box");
  const l = F.trace(g, seed, undefined, new F.Wall(box(), 4));
  assert.ok(!inside(l), "with the wall the line stays outside");
  // And it gets past: it ends beyond the box, not stuck on its face.
  assert.ok(l[l.length - 4] > 5 || l[l.length - 3] > 5, `ends at ${l[l.length - 4]}, ${l[l.length - 3]}`);
});

test("the height slice runs from the bottom of the build to its top", () => {
  // A car 160 x 66 x 54 mm on the floor, in 5 mm cells, as Normal detail gives it.
  const g = grid([48, 24, 18], 5, [-117.5, -57.5, -2.5], () => [1, 0, 0], (x, y, z) => Math.abs(x) < 80 && Math.abs(y) < 33 && z > 0 && z < 54);
  const box = F.bodyBox(g)!;
  const up = F.sliceRange(g, box, 2, "+x");
  assert.equal(up.way, "up");
  assert.ok(up.from <= 0 && up.to >= 54, `height ${up.from} to ${up.to} mm should cover 0 to 54`);
  // A little air past the body, never the whole empty tunnel above it.
  assert.ok(up.from >= -5 && up.to <= 54 + 10, `height ${up.from} to ${up.to} mm`);
  const across = F.sliceRange(g, box, 1, "+x");
  assert.ok(across.way === "across" && across.from <= -33 && across.to >= 33, `across ${across.from} to ${across.to}`);
  const along = F.sliceRange(g, box, 0, "+x");
  assert.ok(along.way === "along" && along.from <= -80 && along.to >= 80, `along ${along.from} to ${along.to}`);
});
