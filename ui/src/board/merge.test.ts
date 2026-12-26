import assert from "node:assert/strict";
import { test } from "node:test";
import { blank, fresh, read, whole } from "./design.ts";
import { changes, like, merge } from "./merge.ts";
import type { Design } from "./types.ts";

const part = (id: number, name: string, value = "1k", more: object = {}) => ({ id, name, kind: "resistor", value, footprint: "0805", fields: {}, skip: false, symbol: null, place: null, ...more });
const pins = (...l: string[]) => l.map((s) => ({ part: +s.split(".")[0], pin: s.split(".")[1] }));
const base = (): Design => whole({ name: "Lamp", parts: [part(1, "R1"), part(2, "R2")], nets: [{ name: "A", pins: pins("1.1", "2.1") }, { name: "B", pins: pins("1.2", "2.2") }], board: { tracks: [{ net: "A", layer: 0, width: 0.2, path: [[0, 0], [1, 0]], fixed: false }] } });
const edit = (d: Design, f: (d: Design) => void) => { const n = structuredClone(d); f(n); return n; };
const net = (d: Design, n: string) => d.nets.find((x) => x.name === n)?.pins.map((p) => `${p.part}.${p.pin}`).sort().join(" ");

test("a project without a circuit, a short one and a damaged one", () => {
  assert.ok(blank(read("").design!));
  const d = read('{"name":"x","parts":[{"id":3,"name":"R1","mine":7}],"later":{"a":1}}').design!;
  assert.equal((d.parts[0] as unknown as { mine: number }).mine, 7);
  assert.deepEqual((d as unknown as { later: object }).later, { a: 1 });
  assert.deepEqual(d.parts[0].fields, {});
  assert.equal(d.board.layers, 2);
  for (const bad of ['{"parts": [', '{"parts": 4}', "[]", '{"board": 1}', '{"parts":[1]}']) { const r = read(bad); assert.equal(r.design, null, bad); assert.ok(r.why); }
});

test("nothing changed is nothing to say", () => {
  assert.deepEqual(changes(base(), base()), []);
  assert.deepEqual(merge(base(), base(), base()).design, base());
  assert.ok(like({ a: 1 }, { a: 1, more: 2 }) && !like({ a: 1, b: 2 }, { a: 1 }));
});

test("both worked, and both keep what they did", () => {
  const mine = edit(base(), (d) => { d.parts[0].value = "2k"; d.parts.push(part(3, "R3", "mine")); d.nets[0].pins.push(...pins("3.1")); });
  const their = edit(base(), (d) => { d.parts[0].value = "9k"; d.parts[1].value = "470"; d.parts.push(part(3, "R3", "agent")); d.nets[0].pins.push(...pins("3.1")); d.nets.push({ name: "C", class: "", pins: pins("3.2") }); });
  const { design: d, kept } = merge(base(), mine, their);
  assert.equal(d.parts[0].value, "2k", "both changed it: the person's stays");
  assert.equal(kept, 1);
  assert.equal(d.parts[1].value, "470");
  // Two new parts with the same number and name are still two parts.
  assert.deepEqual(d.parts.slice(2).map((p) => [p.id, p.name, p.value]), [[3, "R3", "mine"], [4, "R4", "agent"]]);
  assert.equal(net(d, "A"), "1.1 2.1 3.1 4.1");
  assert.equal(net(d, "C"), "4.2");
});

test("some of it can be left out", () => {
  const their = edit(base(), (d) => { d.parts.push(part(3, "R3")); d.nets[0].pins.push(...pins("3.1")); d.parts = d.parts.filter((p) => p.id !== 2); d.nets.forEach((n) => (n.pins = n.pins.filter((p) => p.part !== 2))); });
  assert.deepEqual(changes(base(), their).map((c) => [c.id, c.how]), [["part:3", "add"], ["part:2", "remove"], ["net:A", "change"], ["net:B", "change"]].filter((c) => c[0] !== "net:B"));
  const all = merge(base(), base(), their).design;
  assert.deepEqual(all.parts.map((p) => p.name), ["R1", "R3"]);
  assert.equal(net(all, "A"), "1.1 3.1");
  const some = merge(base(), base(), their, ["part:3"]).design;
  assert.deepEqual(some.parts.map((p) => p.name), ["R1"]);
  assert.equal(net(some, "A"), "1.1", "no pin of a part that is not there");
});

test("a pin that moved is in one net", () => {
  const their = edit(base(), (d) => { d.nets[0].pins = pins("1.1"); d.nets[1].pins = pins("1.2", "2.2", "2.1"); });
  let d = merge(base(), base(), their).design;
  assert.deepEqual([net(d, "A"), net(d, "B")], ["1.1", "1.2 2.1 2.2"]);
  // The person moved it too, to another one.
  const mine = edit(base(), (d) => { d.nets[0].pins = pins("1.1"); d.nets.push({ name: "C", class: "", pins: pins("2.1") }); });
  const r = merge(base(), mine, their);
  d = r.design;
  assert.deepEqual([net(d, "A"), net(d, "B"), net(d, "C")], ["1.1", "1.2 2.2", "2.1"]);
  assert.equal(r.kept, 1);
});

test("tracks stay only while they lead somewhere, and what is held never moves", () => {
  const at = (x: number, fixed = false) => ({ at: [x, 0] as [number, number], turn: 0, back: false, fixed });
  const b = edit(base(), (d) => { d.parts[0].place = at(0); d.parts[1].place = at(5); });
  const their = edit(b, (d) => { d.parts[1].place = at(9); d.board.tracks = [{ net: "A", layer: 0, width: 0.2, path: [[0, 0], [9, 0]], fixed: false }]; });
  assert.equal(merge(b, b, their).design.board.tracks[0].path[1][0], 9);
  const held = edit(b, (d) => { d.parts[1].place = at(5, true); });
  const d = merge(b, held, their).design;
  assert.deepEqual(d.parts[1].place, at(5, true));
  assert.deepEqual(d.board.tracks, [], "a track to where the part would have been");
});

test("the second version of one answer goes on from the first", () => {
  const one = edit(base(), (d) => { d.parts[0].value = "2k"; }), two = edit(one, (d) => { d.parts[0].value = "3k"; });
  const first = merge(base(), base(), one).design;
  assert.equal(merge(one, first, two).design.parts[0].value, "3k");
});
