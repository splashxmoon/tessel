import { strict as assert } from "node:assert";
import { test } from "node:test";
import { heard, KEYS, keyOf } from "../lib/keys.ts";
import { LOOKS, toolOf } from "../lib/tools.ts";
import { drag, presetOf, PRESETS, quick } from "./presets.ts";

const press = (key: string, more = {}) => ({ key, code: /\d/.test(key) ? `Digit${key}` : `Key${key.toUpperCase()}`, shiftKey: false, altKey: false, metaKey: false, ctrlKey: false, ...more });

test("no key does two things under any preset", () => {
  for (const p of PRESETS) {
    const mine = KEYS.map((k) => keyOf(k.id, p.own)).filter(Boolean), more = Object.keys(p.quick);
    assert.equal(new Set(mine).size, mine.length, `${p.name}: ${mine}`);
    for (const k of more) assert.ok(!mine.includes(k), `${p.name}: ${k} is taken twice`);
    for (const id of Object.keys(p.own)) assert.ok(KEYS.some((k) => k.id === id), `${p.name}: ${id}`);
  }
});
test("every extra key starts something that exists", () => {
  for (const p of PRESETS) for (const c of Object.values(p.quick)) assert.ok(c === "SEARCH" || toolOf(c) || LOOKS.some((l) => l.id === c), `${p.name}: ${c}`);
});
test("a key given up does nothing by itself", () => {
  const f = presetOf("fusion");
  assert.equal(quick(f, press("f")), "FILLET");
  assert.equal(heard("f", f.own), "");
  assert.equal(heard("q", f.own), "p");
  assert.equal(quick(f, press("f", { metaKey: true })), null);
});
test("shifted digits go by the key, whatever it types", () => {
  const o = presetOf("onshape");
  assert.equal(quick(o, { ...press("1"), key: "!", shiftKey: true }), "FRONT");
  assert.equal(quick(o, press("1")), null);
});
test("the mouse of each program", () => {
  const plain = { shiftKey: false, metaKey: false, ctrlKey: false };
  assert.equal(drag(presetOf("solidworks").mouse, 1, plain), "turn");
  assert.equal(drag(presetOf("solidworks").mouse, 1, { ...plain, ctrlKey: true }), "slide");
  assert.equal(drag(presetOf("solidworks").mouse, 1, { ...plain, shiftKey: true }), "zoom");
  assert.equal(drag(presetOf("fusion").mouse, 1, { ...plain, shiftKey: true }), "turn");
  assert.equal(drag(presetOf("onshape").mouse, 2, plain), "turn");
  assert.equal(drag(presetOf("tessel").mouse, 0, plain), null);
  assert.equal(presetOf("nothing").id, "tessel");
});
