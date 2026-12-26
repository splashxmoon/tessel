import assert from "node:assert/strict";
import { test } from "node:test";
import { centre, fit, limits, lostLine, refused, size, verdict, zoom, type Limit, type Shop } from "./shop.ts";
import type { Finding, P } from "../types.ts";

const l = (two: number, more = two): Limit => ({ two, more, from: "https://shop.example", date: "2026" });
const shop: Shop = { id: "x", name: "Shop", about: "", mask: 0, track: l(0.1, 0.09), gap: l(0.1), drill: l(0.15), widest: null, bare: l(0.5), via_ring: l(0.05), pad_ring: l(0.18), via_apart: l(0.2), hole_apart: l(0.45), web: l(0.1), silk: l(0.15), letters: null, silk_gap: null, edge: l(0.2), smallest: 3, largest: [[670, 600], [663, 593]], layers: [2, 4], thick: [[1.6], [0.8, 1.6]], from: "https://shop.example", date: "2026" };
const found = (bad: boolean): Finding => ({ bad, rule: "gap", says: "", parts: [], nets: [], at: null, layer: null });

test("limits follow the number of layers and leave out what a shop does not say", () => {
  const two = limits(shop, 2), four = limits(shop, 4), of = (r: typeof two, s: string) => r.find((x) => x.label === s)?.value;
  assert.equal(of(two, "Thinnest track"), "0.1 mm");
  assert.equal(of(four, "Thinnest track"), "0.09 mm");
  assert.equal(of(two, "Largest hole"), undefined);
  assert.equal(of(four, "Largest board"), "663 by 593 mm");
  assert.equal(of(four, "Thickness"), "0.8, 1.6 mm");
  assert.ok(two.every((r) => r.from && r.date));
});

test("the head line counts what would be refused apart from the rest", () => {
  assert.equal(refused([found(true), found(false)]), 1);
  assert.equal(verdict([found(true), found(true), found(false)], "Shop"), "Shop would refuse 2 things here, and 1 more to look at.");
  assert.equal(verdict([found(false)], "Shop"), "Nothing Shop would refuse, and 1 thing to look at.");
  assert.equal(verdict([], "Shop"), "Nothing found that Shop would refuse.");
});

test("the board fits the free room and zooming holds the place under the pointer", () => {
  const box: [P, P] = [[0, 0], [40, 30]], inset = { left: 300, right: 340 };
  for (const flip of [false, true]) {
    const v = fit(box, 1440, 900, inset, flip), sx = (x: number) => v.x + (flip ? -x : x) * v.k, sy = (y: number) => v.y - y * v.k;
    const xs = [sx(0), sx(40)].sort((a, b) => a - b);
    assert.ok(xs[0] >= 300 && xs[1] <= 1440 - 340, `${xs}`);
    assert.ok(sy(30) >= 160 && sy(0) <= 900);
    const at: P = [700, 400], before = (at[0] - v.x) / v.k, z = zoom(v, 2, at);
    assert.ok(Math.abs((at[0] - z.x) / z.k - before) < 1e-9);
    const c = centre(v, [10, 5], 1440, 900, inset, flip);
    assert.ok(Math.abs(c.x + (flip ? -10 : 10) * c.k - (300 + (1440 - 640) / 2)) < 1e-9 && Math.abs(c.y - 5 * c.k - 450) < 1e-9);
  }
});

test("sizes and lists of what was lost read plainly", () => {
  assert.deepEqual([size(12), size(23_400), size(2_340_000)], ["12 bytes", "23 kB", "2.3 MB"]);
  assert.equal(lostLine({ says: "Teardrops", count: 3 }), "Teardrops (3)");
  assert.equal(lostLine({ says: "Pictures", count: 1 }), "Pictures");
});
