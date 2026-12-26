import assert from "node:assert/strict";
import { test } from "node:test";
import { rectangle, same } from "./geom.ts";
import { clashes, crowded, links, padsOf, under, World, type Pour } from "./world.ts";
import { big, design, part, shapes, track } from "./sample.test-data.ts";

test("pads stand where the shared rule says, on the front and the back", () => {
  const at = (turn: number, back: boolean) => padsOf(part(1, "U1", "SOIC-8", [10, 5], turn, back), shapes, 2, () => "")[0];
  assert.ok(same(at(0, false).at, [7.3, 6.905])); assert.equal(at(0, false).layers, 1);
  assert.ok(same(at(0, true).at, [12.7, 6.905])); assert.equal(at(0, true).layers, 2);
  assert.ok(same(at(90, true).at, [8.095, 7.7]));
  assert.equal(padsOf(part(1, "U1", "DIP-8", [0, 0], 0, true), shapes, 4, () => "")[0].layers, 15);
});
test("what is not joined is drawn once, by the shortest way", () => {
  const parts = [part(1, "R1", "0603", [0, 0]), part(2, "R2", "0603", [5, 0]), part(3, "R3", "0603", [12, 0])], nets = { A: ["R1.2", "R2.1", "R3.1"] };
  let l = links(new World(design(parts, nets), shapes));
  assert.equal(l.length, 2); assert.ok(l.some((x) => same(x.a, [0.8, 0]) && same(x.b, [4.2, 0])));
  l = links(new World(design(parts, nets, [track("A", [[0.8, 0], [4.2, 0]])]), shapes)); assert.equal(l.length, 1);
  const count = { open: 0 }; links(new World(design(parts, nets, [track("A", [[0.8, 0], [4.2, 0]]), track("A", [[0, 8], [4, 8]])]), shapes), null, undefined, count); assert.equal(count.open, 1);
  // On the other side it does not touch the pads, until vias join it.
  const under = track("A", [[0.8, 0], [4.2, 0]], 1), via = (x: number) => ({ net: "A", at: [x, 0] as [number, number], drill: 0.3, size: 0.6, fixed: false });
  assert.equal(links(new World(design(parts, nets, [under]), shapes)).length, 3);
  assert.equal(links(new World(design(parts, nets, [under], [via(0.8), via(4.2)]), shapes)).length, 1);
});
test("a filled area joins what it reaches, not what stands in its gaps", () => {
  const parts = [part(1, "R1", "0603", [0, 0]), part(2, "R2", "0603", [5, 0]), part(3, "R3", "0603", [12, 0])], w = new World(design(parts, { A: ["R1.2", "R2.1", "R3.1"] }), shapes);
  const pour = (...holes: [number, number][][]): Pour => ({ zones: [{ zone: 0, net: "A", layer: 0, shapes: [[rectangle([-3, -3, 8, 3]), ...holes]] }] });
  assert.equal(links(w, pour()).length, 1);
  assert.equal(links(w, pour(rectangle([3.5, -1, 4.9, 1]))).length, 2);
});
test("clearance follows the rules and the class of either net", () => {
  const d = design([part(1, "R1", "0603", [0, 0])], { A: ["R1.1"], B: ["R1.2"] }), at = (y: number) => ({ pts: [[-5, y], [5, y]] as [number, number][], r: 0.1 });
  assert.equal(new World(d, shapes).clear(at(0.78), 1, "C"), true); assert.equal(new World(d, shapes).clear(at(0.77), 1, "C"), false);
  assert.equal(new World(d, shapes).clear(at(0.5), 2, "C"), true);
  const strict = { ...d, nets: [{ ...d.nets[0], class: "High" }, d.nets[1]], rules: { ...d.rules, classes: { High: { clearance: 1, track: null, amps: null, ohms: null } } } };
  assert.equal(new World(strict, shapes).clear(at(1.2), 1, "C"), false);
  assert.equal(new World(d, shapes).hits({ pts: [[19.8, 0]], r: 0.1 }, 1, "A")[0].kind, "edge");
});
test("a click takes the smallest thing, on the layer worked on first", () => {
  const front = track("A", [[-5, 3], [5, 3]]), rear = track("B", [[-5, 3], [5, 3]], 1), w = new World(design([part(1, "R1", "0603", [0, 0])], { A: ["R1.1"] }, [front, rear]), shapes), a = under(w, [1, 3], 0.1, 0, 3), b = under(w, [1, 3], 0.1, 1, 3);
  assert.ok(a?.kind === "track" && a.track === front); assert.ok(b?.kind === "track" && b.track === rear);
  assert.equal(under(w, [-0.8, 0], 0.1, 0, 3)?.kind, "pad"); assert.equal(under(w, [0, 0], 0.1, 0, 3)?.kind, "part"); assert.equal(under(w, [0, 0], 0.1, 0, 2), null);
  assert.equal(under(w, [0, 20], 0.1, 0, 3)?.kind, "ring");
});
test("moved copper that comes too close is found", () => {
  const w = new World(design([part(1, "R1", "0603", [0, 0]), part(2, "R2", "0603", [1.9, 0])], { A: ["R1.1"], B: ["R2.1"] }), shapes);
  assert.ok(clashes(w, (i) => i.kind === "pad" && (i.of as { part: number }).part === 1).length >= 2);
  assert.deepEqual(crowded(w.design, shapes, new Set([1])).sort(), [1, 2]);
  assert.deepEqual(crowded(design([part(1, "R1", "0603", [0, 0]), part(2, "R2", "0603", [3, 0])], {}), shapes, new Set([1])), []);
});
test("a big board is read quickly", () => {
  const d = big(); new World(d, shapes); const t = performance.now(), w = new World({ ...d }, shapes), a = performance.now(), l = links(w), b = performance.now();
  assert.ok(w.items.length > 4000 && l.length > 100);
  console.log(`# 300 parts, 3,000 pieces: read ${(a - t).toFixed(1)} ms, unjoined ${(b - a).toFixed(1)} ms`);
  assert.ok(b - t < 400);
});
