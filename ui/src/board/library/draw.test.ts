import assert from "node:assert/strict";
import { test } from "node:test";
import type { Footprint, Symbol } from "../types.ts";
import { alsoFits, footprintBox, inner, lettering, named, path, ratingName, ratingValue, some, symbolBox, told, view } from "./draw.ts";

const pin = (pin: string, name: string, at: [number, number], turn: number) => ({ pin, name, at, turn, does: "passive" as const });
const chip: Symbol = {
  kind: "x", label: "", prefix: "U", footprints: [], circles: [],
  pins: [pin("1", "IN", [-7.62, 0], 180), pin("2", "GND", [-7.62, -2.54], 180), pin("3", "OUT", [7.62, 0], 0)],
  lines: [[[-5.08, -5.08], [5.08, -5.08], [5.08, 2.54], [-5.08, 2.54], [-5.08, -5.08]], [[-7.62, 0], [-5.08, 0]], [[5.08, 0], [7.62, 0]]],
};
const land: Footprint = {
  name: "two", silk: [], court: [[-2, -1], [2, -1], [2, 1], [-2, 1]], body: [2, 1, 1],
  pads: [
    { pin: "1", at: [-1, 0], size: [1, 1.5], turn: 0, round: 0, drill: 0, bare: false },
    { pin: "2", at: [1, 0], size: [3, 1], turn: 90, round: 0, drill: 0, bare: false },
    { pin: "", at: [0, 0], size: [0.5, 0.5], turn: 0, round: 0.25, drill: 0.5, bare: true },
  ],
};

test("the picture takes in everything, y turned round for the screen", () => {
  assert.deepEqual(symbolBox(chip).map((v) => +v.toFixed(2)), [-9.22, -6.68, 9.22, 4.14]);
  assert.equal(view([-1, -2, 3, 5]), "-1 -5 4 7");
  // The turned pad is 1 wide and 3 high.
  assert.deepEqual(footprintBox(land), [-2.3, -1.8, 2.3, 1.8]);
  assert.equal(path([[0, 1], [2, -3]]), "M0 -1L2 3");
  assert.equal(view(symbolBox({ ...chip, pins: [], lines: [] })), "-1 -1 2 2");
});
test("names are written in boxes, from where the pin's line ends", () => {
  assert.equal(named(chip), true);
  assert.equal(named({ ...chip, lines: chip.lines.slice(1) }), false);
  assert.deepEqual(inner(chip, [-7.62, 0]), [-5.08, 0]);
  assert.deepEqual(inner(chip, [-7.62, -2.54]), [-7.62, -2.54]);
});
test("a pad's number is left out when nobody could read it", () => {
  assert.ok(lettering([1, 1], 1, [0, 0, 5, 5]) > 0.5);
  assert.equal(lettering([0.2, 0.9], 2, [0, 0, 22, 22]), 0);
});
test("what is said about a footprint and what a part stands", () => {
  assert.equal(told(land), "2 pads, takes 4 x 2 mm");
  assert.deepEqual(alsoFits({ ...chip, pins: chip.pins.slice(0, 2) }, [land]), ["two"]);
  assert.deepEqual(alsoFits(chip, [land]), []);
  assert.equal(`${ratingName("theta_ja")} ${ratingValue("theta_ja", "90")}`, "Warms by 90 °C a watt");
  assert.equal(ratingName("supply_current"), "Supply current");
});
test("a big file does not bury the list under its notes", () => {
  assert.deepEqual(some(["a", "b"], 2, ""), ["a", "b"]);
  assert.deepEqual(some(["a", "b", "c", "d"], 2, " notes"), ["a", "b", "and 2 more notes"]);
});
