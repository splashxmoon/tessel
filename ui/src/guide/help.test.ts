import { strict as assert } from "node:assert";
import { test } from "node:test";
import { TOOLS } from "../lib/tools.ts";
import { helpFor } from "./help.ts";

const on = { role: "button", said: "", off: false };
test("every tool has help, with how to use it", () => {
  for (const t of TOOLS) { const h = helpFor({ ...on, name: t.label })!; assert.equal(h.name, t.label); assert.ok(h.about.length > 6 && h.how, t.id); }
});
test("a control is known by its name alone, and by its name with more after it", () => {
  assert.equal(helpFor({ ...on, name: "Undo" })?.keys, "⌘Z");
  assert.equal(helpFor({ ...on, name: "Hole: drill where you click" })?.tool, "HOLE");
  assert.match(helpFor({ ...on, name: "Hole", off: true })!.about, /right now/);
});
test("one without a line of its own still says how it works", () => {
  assert.match(helpFor({ name: "Width", role: "slider", said: "", off: false })!.about, /arrow keys/);
  assert.equal(helpFor({ name: "Walls", role: "button", said: "More walls add strength", off: false })!.about, "More walls add strength.");
  assert.equal(helpFor({ ...on, name: " " }), null);
});
test("plain text: no dashes", () => { for (const t of ["Undo", "Script", "Hole"]) assert.ok(!/[—–]/.test(helpFor({ ...on, name: t })!.about)); });
