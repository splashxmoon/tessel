import { strict as assert } from "node:assert";
import { test } from "node:test";
import { TOOLS } from "../lib/tools.ts";
import { known, search, used, type Findable, type Used } from "./search.ts";

const ALL: Findable[] = [
  { label: "Sketch", group: "Do", about: "SKETCH", words: "draw plane face" }, { label: "Measure", group: "Do", words: "distance" }, { label: "Look inside", group: "Do", words: "section cut" },
  { label: "Check the stress", group: "Do", words: "strength fea load", off: true }, { label: "Configurations", group: "Design tools", words: "table variants" }, { label: "Check clearance", group: "Design tools", words: "gap" },
  ...TOOLS.map((t) => ({ group: "Design tools", label: t.label, about: t.id, words: `${t.about} ${t.short.join(" ")} shape part` })),
  { label: "Export STEP", group: "File" }, { label: "Export STL", group: "File" },
];
const first = (q: string, use: Used = {}) => search(q, ALL, use, 1e12)[0]?.a.label;

test("names from other programs find the same thing here", () => {
  for (const [q, label] of [["extrude", "Sketch"], ["fillet", "Round edges"], ["chamfer", "Bevel edges"], ["hole wizard", "Hole"], ["extruded cut", "Sketch"], ["circular pattern", "Around"], ["linear pattern", "Rows"], ["rectangular pattern", "Rows"],
    ["section view", "Look inside"], ["section analysis", "Look inside"], ["interference detection", "Check clearance"], ["press pull", "Press or pull"], ["joint", "Mate"], ["split body", "Slice"], ["boss-extrude", "Sketch"], ["design table", "Configurations"], ["move/copy", "Move"], ["3drotate", "Turn"], ["coil", "Spring"], ["static stress", "Check the stress"]]) assert.equal(first(q), label, q);
});
test("the name it was found by is told, with its programs", () => {
  assert.equal(search("hole wizard", ALL)[0].as, "hole wizard in SolidWorks");
  assert.equal(search("circular pattern", ALL)[0].as, "circular pattern in Fusion, SolidWorks and Onshape");
  assert.equal(search("hole", ALL)[0].as, null);
});
test("plain words, whole questions and slips of the finger", () => {
  assert.equal(first("how do i measure"), "Measure");
  assert.equal(first("hollow"), "Shell");
  assert.equal(first("drill"), "Hole");
  assert.equal(first("mesure"), "Measure");
  assert.equal(first("filet"), "Round edges");
  assert.equal(first("xyzzy"), undefined);
});
test("what is off is found, below what is on", () => {
  assert.equal(search("stress", ALL)[0].a.off, true);
  assert.ok(!search("", ALL).some((h) => h.a.off));
});
test("used lately comes first, and fades", () => {
  const now = 1e12;
  assert.equal(first("export"), "Export STEP");
  let u: Used = {};
  for (let i = 0; i < 3; i++) u = used(u, "Export STL", now);
  assert.equal(first("export", u), "Export STL");
  assert.equal(search("", ALL, u, now)[0].a.label, "Export STL");
  assert.equal(search("exact", ALL, u, now)[0]?.a.label === "Export STL", false);
  for (let i = 0; i < 90; i++) u = used(u, `thing ${i}`, now + i);
  assert.equal(Object.keys(u).length, 60);
});
test("every tool named in the table is there", () => {
  for (const id of known) if (/^[A-Z0-9]+$/.test(id) && id !== "SKETCH") assert.ok(TOOLS.some((t) => t.id === id), id);
});
