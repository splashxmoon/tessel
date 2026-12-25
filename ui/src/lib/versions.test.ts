import assert from "node:assert/strict";
import { test } from "node:test";
import { keysOf } from "./platform.ts";
import { add, back, change, type Compared, EMPTY, forward, goTo, line, lines, lose, now, params, rows, type Tree, volume, words } from "./versions.ts";

const put = (t: Tree, s: string, label = `Made ${s}`, at = t.list.length * 100_000 + 1) => add(t, s, label, null, at).tree;
const said = (l: { script: string }[]) => l.map((v) => v.script).join("");

test("going back and changing something starts a branch, and nothing is lost", () => {
  let t = ["a", "b", "c"].reduce((t, s) => put(t, s), EMPTY);
  const b = back(t)!;
  t = goTo(t, b.id);
  assert.equal(forward(t)!.script, "c");
  t = put(t, "d");
  assert.equal(said(t.list), "abcd");
  assert.equal(said(line(t, t.at)), "abd");
  t = goTo(t, b.id);
  assert.equal(forward(t)!.script, "d", "redo goes where undo came from");
  // To the end of the other branch by hand, and undo and redo follow that one.
  t = goTo(t, t.list.find((v) => v.script === "c")!.id);
  t = goTo(t, back(t)!.id);
  assert.equal(forward(t)!.script, "c");
  const r = rows(t);
  assert.equal(said(r), "dcba");
  assert.equal(r[0].from?.script, "b", "it did not come from the row below");
  assert.deepEqual(r.map((v) => v.on), [false, false, true, true]);
});
test("a minute of typing is one version, unless someone gave it a name", () => {
  let t = put(EMPTY, "a", "Opened", 1);
  t = put(t, "b", "Edited the script", 1000);
  t = put(t, "c", "Edited the script", 2000);
  assert.equal(said(t.list), "ac");
  t = change(t, t.at, { name: "Good one" });
  t = put(t, "d", "Edited the script", 3000);
  assert.equal(said(t.list), "acd");
  t = put(t, "e", "Edited the script", 90_000);
  assert.equal(said(t.list), "acde");
  assert.equal(add(t, "e", "Edited the script", null).made, null);
});
test("one that is taken out leaves no gap", () => {
  let t = ["a", "b", "c"].reduce((t, s) => put(t, s), EMPTY);
  t = lose(t, back(t)!.id);
  assert.equal(said(line(t, t.at)), "ac");
  assert.equal(lose(t, t.at), t, "never the one on show");
});
test("after a start redo finds the newest", () => {
  let t = ["a", "b"].reduce((t, s) => put(t, s), EMPTY);
  t = { ...goTo(t, back(t)!.id), next: {} };
  assert.equal(forward(t)!.script, "b");
  assert.equal(forward(EMPTY), null);
  assert.equal(now(EMPTY), undefined);
});
test("versions with a loop in them, from a damaged file, still end", () => {
  const t = put(put(EMPTY, "a"), "b");
  t.list[0].parent = t.list[1].id;
  assert.equal(line(t, t.at).length, 2);
});
test("two versions are told apart in words", () => {
  const a = `let w = param("width", 40.0, 1, 9); // param("no", 1)\nbox(w, 1, 1)`, b = a.replace("40.0", "45").replace("1, 1)", "1, 2)");
  assert.deepEqual([...params(a)], [["width", 40]]);
  const c: Compared = {
    a: { volume: 100, size: [40, 1, 1], parts: 2 }, b: { volume: 120, size: [45, 1, 1], parts: 2 },
    parts: [{ name: "Base", what: "changed", before: 100, after: 80 }, { name: "Pin", what: "gone", before: 1 }, { name: "Cap", what: "new", after: 2500 }, { name: "Lid", what: "same" }, { name: "Rim", what: "looks" }],
  };
  assert.deepEqual(words(c, a, b), ["Width 40 → 45", `Part "Base" changed, 20% less material`, `Part "Pin" is gone`, `New part "Cap", 2.5 cm³`, `Part "Rim" has another colour or material`, "Width overall 40 mm → 45 mm"]);
  assert.match(words(c, a, b, "in").at(-1)!, /1\.575 in → 1\.772 in/);
  const same: Compared = { a: c.a, b: c.a, parts: [] };
  assert.deepEqual(words(same, a, a), ["They are the same"]);
  assert.match(words(same, a, a + "\n//")[0], /Only the script/);
  assert.equal(volume(16387.064, "in"), "1 in³");
  assert.deepEqual(lines("a\nb\nc\nd", "a\nx\nc\nd"), { out: ["b"], put: ["x"] });
  assert.deepEqual(lines("a", "a"), { out: [], put: [] });
});
test("keys are named as the computer names them", () => {
  assert.equal(keysOf("⇧⌘S", true), "⇧⌘S");
  assert.equal(keysOf("⇧⌘S", false), "Ctrl+Shift+S");
  assert.equal(keysOf("⌥⌘B", false), "Ctrl+Alt+B");
  assert.equal(keysOf("⌘1 to ⌘4", false), "Ctrl+1 to Ctrl+4");
  assert.equal(keysOf("⇧-click", false), "Shift-click");
  assert.equal(keysOf("⇧ and drag", false), "Shift and drag");
  assert.equal(keysOf("⌫", false), "Backspace");
});
