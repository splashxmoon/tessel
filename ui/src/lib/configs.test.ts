import assert from "node:assert/strict";
import { test } from "node:test";
import * as C from "./configs.ts";
import * as K from "./keys.ts";

const SRC = `// Block
configurations("small", #{ "small": #{ "width": 40.0, "height": "width / 2" }, large: #{ "width": 90.0 } });
let w = param("width", 60.0, 10.0, 100.0);
box(w, w, w)
`;
test("the table is read and written in its order", () => {
  const r = C.read(SRC);
  assert.ok(r.ok && r.table);
  assert.deepEqual(r.table, { active: "small", sets: [{ name: "small", values: [["width", 40], ["height", "width / 2"]] }, { name: "large", values: [["width", 90]] }] });
  const next = C.write(SRC, C.set({ ...r.table, active: "large" }, "large", "height", 12.5)), again = C.read(next);
  assert.ok(again.ok && again.table);
  assert.equal(again.table.active, "large");
  assert.equal(C.valueOf(again.table, "large", "height"), 12.5);
  assert.match(next, /^\/\/ Block\nconfigurations\("large", #\{\n {2}"small": #\{ "width": 40\.0, "height": "width \/ 2" \},\n/);
  assert.equal(C.write(next, null), SRC.replace(/^configurations.*\n/m, ""));
});
test("a new table goes above the first size, and one that is worked out is left alone", () => {
  assert.match(C.write("// A\nlet w = param(\"w\", 1.0, 0.0, 2.0);\n", { active: "a", sets: [{ name: "a", values: [["w", 2]] }] }), /^\/\/ A\nconfigurations\("a", #\{\n[^\n]*\n\}\);\nlet w/);
  assert.ok(!C.read('configurations(name, #{ "a": #{} });').ok);
  assert.ok(!C.read('configurations("a", #{ "a": #{ "w": 2 * k } });').ok);
});
test("a cell holds a number, a sum or nothing", () => {
  assert.deepEqual(["12,5", " = width / 2", "", "-3"].map(C.typed), [12.5, "width / 2", null, -3]);
});

test("a key can be changed, and never does two things", () => {
  const r = K.change("measure", "Q", {});
  assert.ok("own" in r);
  assert.equal(K.heard("q", r.own), "m");
  assert.equal(K.heard("m", r.own), "");
  assert.equal(K.heard("z", r.own), "z");
  assert.match((K.change("fit", "q", r.own) as { why: string }).why, /Measure/);
  assert.deepEqual((K.change("measure", "m", r.own) as { own: K.Changed }).own, {});
  assert.ok("why" in K.change("fit", "Enter", {}));
  assert.equal(new Set(K.KEYS.map((k) => k.key)).size, K.KEYS.length);
});
