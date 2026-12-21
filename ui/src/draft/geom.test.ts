import assert from "node:assert/strict";
import { test } from "node:test";
import * as G from "./geom.ts";
import type { P, Shape } from "./geom.ts";

const near = (a: number, b: number, e = 1e-6) => assert.ok(Math.abs(a - b) < e, `${a} is not ${b}`);
const line = (a: P, b: P): Shape => ({ t: "line", a, b });
const rect = (w: number, h: number): Extract<Shape, { t: "pline" }> => ({ t: "pline", pts: [[0, 0], [w, 0], [w, h], [0, h]], bulge: [0, 0, 0, 0], closed: true });

test("curves meet where they should", () => {
  assert.deepEqual(G.intersect(line([0, 0], [10, 10]), line([0, 10], [10, 0])), [[5, 5]]);
  assert.equal(G.intersect(line([-20, 0], [20, 0]), { t: "circle", c: [0, 0], r: 5 }).length, 2);
  assert.equal(G.intersect(line([0, 0], [4, 4]), line([0, 10], [10, 0])).length, 0);
  // Tangent once, not twice.
  assert.equal(G.intersect(line([-9, 5], [9, 5]), { t: "circle", c: [0, 0], r: 5 }).length, 1);
});

test("areas and lengths count the arcs", () => {
  const slot: Shape = { t: "pline", pts: [[0, 0], [10, 0], [10, 4], [0, 4]], bulge: [0, 1, 0, 1], closed: true };
  near(G.area(slot), 40 + Math.PI * 4);
  near(G.length(slot), 20 + Math.PI * 4);
  near(G.area(rect(10, 5)), 50);
});

test("trim removes the picked piece only", () => {
  const cutters = [line([3, -5], [3, 5]), line([7, -5], [7, 5])];
  const r = G.trim(line([0, 0], [10, 0]), [5, 0], cutters)!;
  assert.deepEqual(r, [line([0, 0], [3, 0]), line([7, 0], [10, 0])]);
  const c = G.trim({ t: "circle", c: [0, 0], r: 5 }, [0, 5], [line([-9, 0], [9, 0])])!;
  assert.equal(c.length, 1);
  near(G.length(c[0]), Math.PI * 5);
  near(G.nearest(c[0], [0, -5]).d, 0);
  const p = G.trim(rect(10, 10), [5, 0], [line([2, -5], [2, 5]), line([8, -5], [8, 5])])!;
  near(G.length(p[0]), 34);
  assert.equal(G.trim(line([0, 0], [10, 0]), [5, 0], []), null);
});

test("extend reaches the next edge", () => {
  assert.deepEqual(G.extend(line([0, 0], [5, 0]), [4, 0], [line([9, -5], [9, 5]), line([20, -5], [20, 5])]), line([0, 0], [9, 0]));
  assert.deepEqual(G.extend(line([0, 0], [5, 0]), [1, 0], [line([-3, -5], [-3, 5])]), line([-3, 0], [5, 0]));
  const a = G.extend({ t: "arc", c: [0, 0], r: 5, s: 0, e: 1 }, [2.7, 4.2], [line([-9, 0], [0, 0])])!;
  near(G.length(a), Math.PI * 5);
});

test("offset keeps corners sharp and arcs round", () => {
  near(G.area(G.offset(rect(10, 10), 1, [5, 5])!), 64);
  near(G.area(G.offset(rect(10, 10), 1, [50, 5])!), 144);
  const slot: Shape = { t: "pline", pts: [[0, 0], [10, 0], [10, 4], [0, 4]], bulge: [0, 1, 0, 1], closed: true };
  near(G.area(G.offset(slot, 1, [5, 9])!), 60 + Math.PI * 9);
  near(G.area(G.offset(slot, 1, [5, 2])!), 20 + Math.PI);
  assert.equal(G.offset({ t: "circle", c: [0, 0], r: 2 }, 3, [0, 0]), null);
  assert.equal(G.offset(rect(10, 10), 6, [5, 5]), null);
});

test("fillet and chamfer", () => {
  const f = G.fillet({ e: line([0, 0], [10, 0]), p: [8, 0] }, { e: line([0, 0], [0, 10]), p: [0, 8] }, 2)!;
  assert.deepEqual(f.a, line([2, 0], [10, 0]));
  near(G.length(f.arc!), Math.PI);
  // Radius 0 makes a corner of two lines that do not touch.
  const z = G.fillet({ e: line([2, 0], [10, 0]), p: [8, 0] }, { e: line([0, 3], [0, 10]), p: [0, 8] }, 0)!;
  assert.deepEqual([z.a, z.b], [line([0, 0], [10, 0]), line([0, 0], [0, 10])]);
  const c = G.chamfer({ e: line([0, 0], [10, 0]), p: [8, 0] }, { e: line([0, 0], [0, 10]), p: [0, 8] }, 2, 3)!;
  assert.deepEqual(c.line, line([2, 0], [0, 3]));
  near(G.area(G.cornersOf(rect(10, 10), 2, true)), 100 - (4 - Math.PI) * 4);
  near(G.area(G.cornersOf(rect(10, 10), 2, false)), 92);
});

test("moving, turning and mirroring keep the shape", () => {
  const a: Shape = { t: "arc", c: [3, 1], r: 2, s: 0.3, e: 2.1 };
  for (const m of [G.shift([5, -2]), G.spin([1, 1], 0.7), G.mirror([0, 0], [1, 2])]) {
    const b = G.move(a, m);
    near(G.length(b), G.length(a));
    const [p, q] = [G.go(m, G.segAt(G.segs(a)[0], 0)), G.segAt(G.segs(b)[0], m.flip ? 1 : 0)];
    near(G.dist(p, q), 0);
  }
  assert.ok(G.same(G.go(G.mirror([0, 0], [0, 5]), [3, 4]), [-3, 4]));
  near(G.area(G.move(rect(2, 3), G.spin([9, 9], 1, 2))), 24);
});

test("join makes one closed outline from loose pieces", () => {
  const j = G.join([line([0, 0], [10, 0]), line([10, 10], [10, 0]), line([0, 10], [0, 0]), { t: "arc", c: [5, 10], r: 5, s: 0, e: Math.PI }]);
  assert.equal(j.length, 1);
  assert.ok(G.isClosed(j[0]));
  near(G.area(j[0]), 100 + (Math.PI * 25) / 2);
});

test("a hatch finds its boundary and its islands", () => {
  // Four crossing lines, no shared corners, and a hole in the middle.
  const l = [line([-2, 0], [12, 0]), line([10, -2], [10, 12]), line([12, 10], [-2, 10]), line([0, 12], [0, -2])];
  const b = G.boundary([1, 1], [...l, { t: "circle", c: [5, 5], r: 2 }])!;
  assert.equal(b.length, 2);
  near(Math.abs(G.ringArea(b[0])), 100, 1e-3);
  near(Math.abs(G.ringArea(b[1])), Math.PI * 4, 0.1);
  assert.equal(G.boundary([50, 50], l), null);
  near(G.area({ t: "hatch", loops: b, pattern: "ANSI31", scale: 1, angle: 0 }), 100 - Math.PI * 4, 0.1);
});

test("dimensions read the true size", () => {
  const d = (kind: "linear" | "aligned" | "angular", a: P, b: P, at: P, c?: P) => G.measure({ t: "dim", kind, a, b, c, at, h: 2.5 });
  near(d("linear", [0, 0], [30, 40], [15, 60]), 30);
  near(d("linear", [0, 0], [30, 40], [60, 20]), 40);
  near(d("aligned", [0, 0], [30, 40], [0, 40]), 50);
  near(d("angular", [10, 0], [0, 10], [5, 5], [0, 0]), 90);
  near(d("angular", [10, 0], [0, 10], [-5, -5], [0, 0]), 270);
});
