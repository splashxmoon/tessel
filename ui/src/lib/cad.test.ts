import assert from "node:assert/strict";
import { test } from "node:test";
import { type Cad, type CadPart, curves, isCad, script, size, told } from "./cad.ts";
import { insert } from "./insert.ts";

const part = (name: string, more: Partial<CadPart> = {}): CadPart => ({ name, within: [], color: null, min: [0, 0, 0], max: [1, 2, 3], usable: true, faults: [], exact: false, ...more });
const cad = (parts: CadPart[]): Cad => ({ name: "motor.step", format: "STEP", unit: "millimeter", stated: true, parts, notes: [] });

test("a file becomes a script with every closed part, by name and colour", () => {
  const s = script(cad([part("shaft", { color: [255, 0, 16] }), part("torn", { usable: false }), part("body")]), "motor 1f0a22c4.step", 1);
  assert.match(s, /part\("shaft", import_part\("motor 1f0a22c4\.step", "shaft"\), "#ff0010"\);\npart\("body", import_part\("motor 1f0a22c4\.step", "body"\)\);/);
  assert.ok(!s.includes("torn"));
  assert.match(script(cad([part("a")]), "a 1.stl", 25.4), /part\("a", import_part\("a 1\.stl"\)\.scale\(25\.4\)\);/);
});
test("it goes into another model, moved beside what is there", () => {
  const r = insert(`part("base", box(10, 10, 10));`, ["base"], script(cad([part("shaft"), part("body")]), "motor 1f0a22c4.step", 1), "motor", [0, -40, 0]);
  assert.ok("src" in r);
  assert.deepEqual(r.parts, ["motor shaft", "motor body"]);
  assert.match(r.src, /import_part\("motor 1f0a22c4\.step", "shaft"\)\.move\(0, -40, 0\)/);
});
test("sizes follow the unit chosen", () => {
  assert.equal(told(size([part("a")], 25.4)), "25.4 × 50.8 × 76.2 mm");
  assert.ok(isCad("A.STP") && !isCad("a.rhai"));
});
test("which parts of an export are exact is said by name", () => {
  const of = (...l: [string, boolean][]) => curves({ parts: l.map(([name, exact]) => ({ name, exact, color: [0, 0, 0] as [number, number, number], triangles: 1 })) });
  assert.match(of(["a", false]).short, /flat facets/);
  assert.match(of(["a", true]).full, /exact/);
  assert.equal(of(["a", true], ["b", false]).full, "Exact, with true curves: a. In flat facets: b.");
});
