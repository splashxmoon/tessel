import assert from "node:assert/strict";
import { test } from "node:test";
import type { P } from "../types.ts";
import { boxOf, circle, same, squared } from "./geom.ts";
import * as E from "./edits.ts";
import { courtOf, links, World } from "./world.ts";
import { design, part, shapes, track } from "./sample.test-data.ts";

const parts = [part(1, "R1", "0603", [0, 0]), part(2, "R2", "0603", [6, 1]), part(3, "R3", "0603", [9, 5], 90)], t = track("A", [[0.8, 0], [4.2, 0], [5.2, 1]]), d = design(parts, { A: ["R1.2", "R2.1"] }, [t]);

test("tracks come along when a part moves or turns", () => {
  assert.equal(links(new World(d, shapes)).length, 0);
  const a = E.carry(d, shapes, new Set([2]), new Set(), [2, -3]).design; assert.deepEqual(a.parts[1].place!.at, [8, -2]); assert.equal(links(new World(a, shapes)).length, 0);
  const b = E.turn(d, shapes, new Set([2]), 90); assert.equal(b.parts[1].place!.turn, 90); assert.equal(links(new World(b, shapes)).length, 0);
  assert.equal(E.carry(d, shapes, new Set([2]), new Set(), [2, -3], false).design.board.tracks[0], t);
  const both = E.carry(d, shapes, new Set([1, 2]), new Set(), [1, 1]).design; assert.deepEqual(both.board.tracks[0].path, [[1.8, 1], [5.2, 1], [6.2, 2]]);
});
test("moving a via takes its tracks, and what did not change is the same object", () => {
  const via = { net: "A", at: [5.2, 1] as P, drill: 0.3, size: 0.6, fixed: false }, x = { ...d, board: { ...d.board, vias: [via] } }, r = E.carry(x, shapes, new Set(), new Set([via]), [0, 1]);
  assert.deepEqual(r.design.board.vias[0].at, [5.2, 2]); assert.ok(same(r.design.board.tracks[0].path.at(-1)!, [5.2, 2])); assert.equal(r.design.parts[0], d.parts[0]); assert.equal(r.chosen.size, 1);
});
test("a part and a via that move together keep their track's form", () => {
  const via = { net: "A", at: [5.8, 5] as P, drill: 0.3, size: 0.6, fixed: false }, x = design([part(1, "R1", "0603", [0, 0])], { A: ["R1.2"] }, [track("A", [[0.8, 0], [5.8, 5]])], [via]);
  assert.deepEqual(E.carry(x, shapes, new Set([1]), new Set([via]), [5, 5]).design.board.tracks[0].path, [[5.8, 5], [10.8, 10]]);
});
test("a change of nothing is no change", () => {
  assert.equal(E.carry(d, shapes, new Set([1]), new Set([t]), [0, 0]).design, d); const off = E.remove(d, new Set([1]), new Set()); assert.equal(E.remove(off, new Set([1]), new Set()), off); assert.equal(E.carry(off, shapes, new Set([1]), new Set(), [1, 0]).design, off);
});
test("turning over twice changes nothing", () => {
  const ids = new Set([1, 3]), once = E.flip(d, shapes, ids), twice = E.flip(once, shapes, ids);
  assert.equal(once.parts[2].place!.back, true); assert.equal(once.parts[2].place!.turn, 270);
  for (const i of [0, 2]) { assert.ok(same(twice.parts[i].place!.at, d.parts[i].place!.at)); assert.equal(twice.parts[i].place!.turn, d.parts[i].place!.turn); }
});
test("parts line up and spread, held ones stay", () => {
  const left = E.align(d, shapes, new Set([1, 2, 3]), "left"), x = left.parts.map((p) => boxOf(courtOf(p, shapes))[0]); assert.ok(x.every((v) => Math.abs(v - x[0]) < 1e-6));
  const gaps = E.spread(d, shapes, new Set([1, 2, 3]), 0).parts.map((p) => boxOf(courtOf(p, shapes))); assert.ok(Math.abs(gaps[1][0] - gaps[0][2] - (gaps[2][0] - gaps[1][2])) < 1e-5);
  const held = E.hold(d, new Set([2]), new Set(), true); assert.deepEqual(E.align(held, shapes, new Set([1, 2, 3]), "left").parts[1].place!.at, [6, 1]);
});
test("taking a part off leaves it in the circuit, and it can be laid out again", () => {
  const off = E.remove(d, new Set([1]), new Set([t])); assert.equal(off.parts.length, 3); assert.equal(off.parts[0].place, null); assert.equal(off.board.tracks.length, 0); assert.equal(E.waiting(off).length, 1);
  const on = E.lay(off, shapes); assert.ok(on.parts[0].place!.at[0] > 20); assert.equal(E.waiting(on).length, 0);
});
test("the board takes a size, holes and more layers", () => {
  let x = E.resize(d, 50, 30, 2); assert.deepEqual(squared(x.board.outline[0]), { box: [-20, -20, 30, 10], corner: 2 });
  x = E.corners(x, 3.2, 4); assert.equal(x.board.outline.length, 5); assert.equal(E.corners(x, 3.2, 4).board.outline.length, 5);
  x = E.cut(x, circle([0, 0], 3)); assert.equal(E.remove(x, new Set(), new Set([x.board.outline[0], x.board.outline[5]])).board.outline.length, 5);
  const back = { ...d, board: { ...d.board, tracks: [track("A", [[0, 0], [1, 0]], 1)] } }, four = E.layers(back, 4); assert.equal(four.design.board.tracks[0].layer, 3); assert.equal(four.lost, 0);
  const inner = { ...four.design, board: { ...four.design.board, tracks: [track("A", [[0, 0], [1, 0]], 1), ...four.design.board.tracks] } }, two = E.layers(inner, 2); assert.equal(two.lost, 1); assert.equal(two.design.board.tracks[0].layer, 1);
});
test("a box takes what is inside it, or what it touches", () => {
  assert.deepEqual(E.within(d, shapes, [-3, -3, 4, 3], false, 3).parts, [1]); assert.equal(E.within(d, shapes, [-3, -3, 4, 3], false, 3).chosen.size, 0);
  const touch = E.within(d, shapes, [2, -1, 4.6, 1], true, 3); assert.deepEqual(touch.parts, [2]); assert.ok(touch.chosen.has(t));
});
test("tracks drawn on from one another become one, but not across a via", () => {
  const a = track("A", [[0, 0], [2, 0]]), b = track("A", [[2, 0], [4, 0], [5, 1]]);
  assert.deepEqual(E.mend([a, b], new Set([b]), []).map((x) => x.path.length), [3]); assert.equal(E.mend([a, b], new Set([b]), [[2, 0]]).length, 2);
  assert.equal(E.whole(design([], {}, [a, b]), a, []).size, 2); assert.equal(E.whole(design([], {}, [a, b]), a, [[2, 0]]).size, 1);
  assert.equal((E.mend([{ ...a, note: "mine" } as typeof a, b], new Set([b]), [])[0] as { note?: string }).note, "mine");
});
test("classes come, go and take their nets with them", () => {
  let x = E.ofClass(E.classed(d, "Power", { track: 0.5 }), ["A"], "Power"); assert.equal(x.rules.classes.Power.track, 0.5); assert.equal(x.nets[0].class, "Power");
  x = E.unclass(x, "Power"); assert.equal(x.nets[0].class, ""); assert.deepEqual(x.rules.classes, {});
});
