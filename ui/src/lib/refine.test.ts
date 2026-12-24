import assert from "node:assert/strict";
import { test } from "node:test";
import { refine, refineLines } from "./refine.ts";

/** A 100 x 10 flat strip in two triangles. */
const pos = new Float32Array([0, 0, 0, 100, 0, 0, 100, 10, 0, 0, 0, 0, 100, 10, 0, 0, 10, 0]);
const up = new Float32Array(Array.from({ length: 18 }, (_, i) => +(i % 3 === 2)));
const area = (p: Float32Array) => { let s = 0; for (let t = 0; t < p.length; t += 9) s += Math.abs((p[t + 3] - p[t]) * (p[t + 7] - p[t + 1]) - (p[t + 6] - p[t]) * (p[t + 4] - p[t + 1])) / 2; return s; };

test("a large triangle is cut finely enough to bend, without gaps", () => {
  const r = refine(pos, up, 5), edges = new Map<string, number>();
  assert.ok(Math.abs(area(r.pos) - 1000) < 0.01);
  for (let t = 0; t < r.pos.length; t += 9) for (let i = 0; i < 3; i++) {
    const a = [...r.pos.subarray(t + i * 3, t + i * 3 + 3)], j = t + ((i + 1) % 3) * 3, b = [...r.pos.subarray(j, j + 3)];
    assert.ok(Math.hypot(a[0] - b[0], a[1] - b[1]) <= 5);
    const k = [a.join(), b.join()].sort().join("|");
    edges.set(k, (edges.get(k) ?? 0) + 1);
  }
  // Inside the strip every edge has a triangle on both sides, or it would tear when bent.
  for (const [k, n] of edges) {
    const [a, b] = k.split("|").map((p) => p.split(",").map(Number)), rim = [0, 1].some((c) => a[c] === b[c] && (a[c] === 0 || a[c] === [100, 10][c]));
    assert.equal(n, rim ? 1 : 2, k);
  }
  assert.ok(r.normal.every((v, i) => v === +(i % 3 === 2)));
});

test("it stops at the most it may make, and leaves a mesh that is finer alone", () => {
  assert.ok(refine(pos, up, 0.5, 300).pos.length / 9 <= 300);
  const same = refine(pos, up, 5, 1);
  assert.deepEqual([...same.pos], [...pos]);
});

test("edges are cut the same way as the faces beside them", () => {
  const l = refineLines(new Float32Array([0, 0, 0, 100, 0, 0]), 30);
  assert.deepEqual([...l].filter((_, i) => i % 3 === 0), [0, 25, 25, 50, 50, 75, 75, 100]);
});
