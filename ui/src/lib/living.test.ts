import assert from "node:assert/strict";
import { test } from "node:test";
import { meet, printOf, since, stepWords, waited } from "./living.ts";
import type { Offer } from "./suggest.ts";

test("new, changed, untouched and gone parts are told apart", () => {
  const a = { name: "a", print: "1" }, b = { name: "b", print: "2" };
  assert.deepEqual(since([a, b], [a, { name: "b", print: "3" }, { name: "c", print: "4" }]), { how: ["same", "changed", "new"], gone: [] });
  assert.deepEqual(since([a, b], [b]), { how: ["same"], gone: [0] });
  // Another name for the same shape is no new part, and two of one name are held one against one.
  assert.deepEqual(since([a, b], [{ name: "z", print: "1" }, b]), { how: ["same", "same"], gone: [] });
  assert.deepEqual(since([a, a], [a, { name: "a", print: "9" }, a]), { how: ["same", "changed", "new"], gone: [] });
  assert.deepEqual(since([], []), { how: [], gone: [] });
});
test("a print tells shapes apart by any corner, not only the first and last", () => {
  const l = new Float32Array(300).map((_, i) => i * 0.37), of = (f: Float32Array) => printOf(new Uint32Array(f.buffer));
  const p = of(l), seen = new Set([p]);
  assert.equal(of(l.slice()), p);
  for (let i = 0; i < l.length; i++) { const m = l.slice(); m[i] += 1e-4; seen.add(of(m)); }
  assert.equal(seen.size, 301);
});
test("a line of the script in plain words", () => {
  for (const [line, words] of [
    [`part("Lid", box(5, 5, 1));`, "Adding Lid"], ["let wall_hook = box(1, 2, 3);", "Making wall hook"], [`let w = param("width", 1.0, 0.0, 2.0);`, "Setting w"],
    ["body -= hole;", "Cutting body"], ["body += peg;", "Adding to body"], ["body = body.move(1, 0, 0);", "Changing body"], ["fn peg(h) { h }", "Working out peg"],
    ["for i in 0..3 {", "Repeating a step"], ["body", "Putting it together"], ["", "Building"],
  ]) assert.equal(stepWords(line), words);
});
test("a wait is only told once it is one", () => {
  assert.equal(waited(900), null);
  assert.equal(waited(6400), "6 s");
  assert.equal(waited(125_000), "2 min 5 s");
});
test("how the person's changes and the agent's come together", () => {
  const base = `let width = param("width", 40.0, 10.0, 120.0);\nlet height = param("height", 10.0, 2.0, 80.0);\npart("plate", box(width, 30, height));\n`;
  const began = { doc: "d", script: base }, mine = { doc: "d", script: base.replace("40.0", "50.0") };
  assert.equal(meet(null, mine, "do", "Claude"), null);
  assert.equal(meet(began, began, "do", "Claude"), null);
  assert.equal(meet(began, mine, "advise", "Claude"), null);
  assert.match(meet(began, mine, "do", "Claude")!, /goes in around them/);
  assert.match(meet(began, mine, "suggest", "Claude")!, /until you keep it/);
  assert.match(meet(began, { ...mine, doc: "e" }, "do", "Claude")!, /another file/);
  const offer: Offer = { rev: 1, base, script: base.replace("40.0", "60.0"), doc: "d", name: "", level: "do", state: "open", skip: [], asked: "", whole: true };
  assert.match(meet(began, mine, "do", "Claude", offer)!, /^You both changed .*width.*Yours stays/i);
  assert.match(meet(began, mine, "do", "Claude", { ...offer, script: base.replace("10.0,", "20.0,") })!, /goes in around them/);
});
