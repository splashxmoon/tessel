import { strict as assert } from "node:assert";
import { test } from "node:test";
import { describe, nearest } from "./describe.ts";

const made = (t: string) => { const d = describe(t); assert.ok(d, t); return d; };
const value = (s: string, name: string) => Number(s.match(new RegExp(`param\\("${name}", ([\\d.]+)`))?.[1]);

test("a plate with holes, as a person writes it", () => {
  const d = made("A plate 60 x 40 x 5 mm with four 4 mm holes");
  assert.deepEqual([value(d.script, "width"), value(d.script, "depth"), value(d.script, "height"), value(d.script, "hole")], [60, 40, 5, 4]);
  assert.match(d.script, /grid\(2, 2/);
  assert.deepEqual([d.assumed, d.missed], [[], []]);
});
test("other units, each number by its own or the common one", () => {
  assert.equal(value(made("box 2 x 1 x 0.5 in").script, "width"), 50.8);
  assert.equal(value(made("cylinder 3 cm diameter 10 cm tall").script, "height"), 100);
  assert.equal(value(made('a rod 1/2').script, "diameter") > 0, true);
});
test("sizes in words", () => {
  const d = made("I want a tube 20 mm outside, 12 mm inside, 30 mm long");
  assert.deepEqual([value(d.script, "outside diameter"), value(d.script, "inside diameter"), value(d.script, "height")], [20, 12, 30]);
  const c = made("disc radius 15, 3 mm thick");
  assert.deepEqual([value(c.script, "diameter"), value(c.script, "height")], [30, 3]);
  assert.equal(value(made("washer 10 mm diameter with a 5 mm hole 1 mm thick").script, "inside diameter"), 5);
  const w = made("a tube 20 mm outside with a wall of 2 mm, 40 mm tall");
  assert.equal(value(w.script, "inside diameter"), 16);
});
test("what is missing is said, not hidden", () => {
  const d = made("a box with a hole");
  assert.equal(d.assumed.length, 4);
  assert.match(d.assumed.join(), /width 40 mm/);
  const m = made("a cube 25 mm with a dragon engraved");
  assert.deepEqual(m.missed, ["dragon", "engraved"]);
  assert.equal(value(m.script, "height"), 25);
});
test("rounded corners never outgrow the box", () => {
  const d = made("box 50 x 30 x 10 rounded corners 4 mm");
  assert.match(d.script, /min\(4\.0/);
  assert.equal(value(d.script, "height"), 10);
});
test("anything else is left to an agent or an example", () => {
  assert.equal(describe("a phone stand for my desk"), null);
  assert.equal(describe(""), null);
  assert.equal(describe("a tube 10 mm outside 12 mm inside"), null);
  const l = nearest("something for my bicycle", [{ name: "Shelf bracket", words: "wall shelf holds books" }, { name: "Gears", words: "teeth" }]);
  assert.deepEqual(l.map((x) => x.name), []);
  assert.deepEqual(nearest("a shelf for books", [{ name: "Shelf bracket", words: "wall shelf holds books" }, { name: "Gears", words: "teeth" }]).map((x) => x.name), ["Shelf bracket"]);
});
