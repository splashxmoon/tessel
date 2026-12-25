import assert from "node:assert/strict";
import { test } from "node:test";
import { asked, back, given, line, say, shown, type Filled, type Sum } from "./calc.ts";
import { goalRows, rows, untested, type Column } from "./compare.ts";
import { askFor, exploreStore, good, lacks, standing, type Version } from "./explore.ts";
import { HEAT, STRESS } from "./sim.ts";
import { copyName, madeOf, spread } from "./materials.ts";

test("a material goes in the line that names the part, or in a new one before the model", () => {
  assert.equal(madeOf('part("a", box(1, 1, 1));\nmade_of("A", "PLA"); // for now\n', "a", "6061"), 'part("a", box(1, 1, 1));\nmade_of("a", "6061"); // for now\n');
  assert.equal(madeOf("let b = box(1, 1, 1);\nb", "Model", "6061"), 'let b = box(1, 1, 1);\nmade_of("Model", "6061");\nb');
  assert.equal(madeOf('part("a", box(1, 1, 1));', 'a', 'My "best"'), 'part("a", box(1, 1, 1));\nmade_of("a", "My best");\n');
  assert.equal(copyName("PLA", ["my pla", "My PLA 2"]), "My PLA 3");
});

test("a spread is said as far as it is known", () => {
  const f = (low: number | null, high: number | null) => spread({ value: 50, low, high, source: "" });
  assert.deepEqual([f(40, 60), f(40, null), f(null, 60), f(null, null), f(50, 50)], ["40.0 to 60.0", "40.0 or more", "up to 60.0", "Spread not known", "Spread not known"]);
});

const sum: Sum = {
  id: "beam", title: "", about: "", formulas: [], sources: [], fields: [
    { key: "how", label: "", unit: "", hint: "", when: null, kind: "choice", start: "round", of: [["round", "Round"], ["box", "Box"]] },
    { key: "round", label: "", unit: "mm", hint: "", when: ["how", ["round"]], kind: "number", start: 10, min: 0, max: 99 },
    { key: "wide", label: "", unit: "mm", hint: "", when: ["how", ["box"]], kind: "number", start: 12.5, min: 0, max: 99 },
    { key: "extra", label: "", unit: "N", hint: "", when: null, kind: "maybe", min: 0, max: 9 },
  ],
};
test("what is typed comes before the model, and that before the start", () => {
  const read: Filled = { values: { round: { value: 8, from: "hole" } }, notes: [] };
  assert.deepEqual(given(sum, {}, null), { how: "round", round: 10 });
  assert.deepEqual(given(sum, {}, read), { how: "round", round: 8 });
  assert.deepEqual(given(sum, { round: 9, extra: 2 }, read), { how: "round", round: 9, extra: 2 });
  assert.equal(asked(sum.fields[1], sum, { how: "box" }, read), false);
  assert.equal(line(sum, { how: "box" }, read), 'let beam = calc("beam", #{ how: "box", wide: 12.5 });');
});

test("inches are for lengths only, and come back whole", () => {
  assert.deepEqual([shown(25.4, "mm", true), shown(5, "N", true)], [{ value: 1, unit: "in" }, { value: 5, unit: "N" }]);
  assert.equal(back(shown(12, "mm", true).value, "mm", true), 12);
  assert.deepEqual([say(12345678), say(-0.5), say(1234.56), say(0)], ["1.23 × 10^7", "−0.5", "1,235", "0"]);
});

const column = (o: Partial<Column>): Column => ({ name: "", error: null, picture: "", parts: 1, size: [25.4, 10, 10], volume_cm3: 1, grams: 100, cost: null, materials: ["PLA"], sizes: [["wide", 10], ["high", 5]], goals: [], tested: false, gone: [], new: [], more: 0, eased: [], ...o });
test("versions are held against the first that builds, and only sizes that differ are listed", () => {
  const all = [column({ error: "no" }), column({}), column({ grams: 80, sizes: [["wide", 12], ["high", 5]] })], r = rows(all, true);
  const cell = (n: string) => r.find((x) => x.name === n)!.cells;
  assert.deepEqual(cell("Weight, solid").map((c) => [c.text, c.than, !!c.differs]), [["", undefined, false], ["100 g", undefined, false], ["80.0 g", "−20%", true]]);
  assert.equal(cell("Size")[1].text, "1 × 0.394 × 0.394 in");
  assert.ok(cell("wide") && !r.some((x) => x.name === "high"));
  const g = { n: 1, title: "Light", limit: "Weight under 9 g", part: "", test: null, state: "unchecked" as const, close: false, figure: "", why: "", notes: [] };
  assert.deepEqual(goalRows([column({}), column({ goals: [g] })]), [{ name: "Light (Weight under 9 g)", cells: [null, g] }]);
  assert.ok(untested([column({ goals: [g] })]) && !untested(all));
});

test("a goal that was not tested, or barely met, is not called met", () => {
  const v: Version = { sizes: [], figures: { weight: 1 }, withheld: [], error: null, seconds: 1, goals: [{ name: "drag", met: null, value: null, most: 1, least: null, skipped: true }] }, aims = [{ what: "weight" as const }];
  assert.ok(good(v, aims));
  assert.equal(standing(v, aims).text, "Meets all that was tested");
  assert.equal(standing({ ...v, checked: { figures: {}, withheld: [], goals: [{ ...v.goals[0], skipped: false, met: false }] } }, aims).text, "Misses a goal");
  assert.equal(standing({ ...v, goals: [{ ...v.goals[0], skipped: false, met: true, close: true }] }, aims).level, "warn");
});

test("the holds of the script's goals serve where the Stress tab has none", () => {
  const s = exploreStore.get();
  assert.equal(lacks(s, ["wide"], STRESS, HEAT)!.at, "stress");
  assert.equal(lacks(s, ["wide"], STRESS, HEAT, ["stress"]), null);
  assert.equal(askFor(s, ["wide"], STRESS, HEAT, ["stress"]).stress, undefined);
  assert.equal(lacks({ ...s, script: false }, ["wide"], STRESS, HEAT, ["stress"])!.at, "stress");
  // What is chosen by hand goes first.
  assert.ok(askFor(s, ["wide"], { ...STRESS, floor: true, weight: true }, HEAT, ["stress"]).stress);
});
