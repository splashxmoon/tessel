import assert from "node:assert/strict";
import { test } from "node:test";
import { bare, choices, named, pointed } from "./pointing.ts";
import { bits } from "./words.ts";

test("a link points at a part, a place on it, or a size", () => {
  assert.deepEqual(pointed("place:left_boss@20,0,-5.5"), { kind: "part", name: "left boss", at: [20, 0, -5.5] });
  assert.deepEqual(pointed("place:lid"), { kind: "part", name: "lid", at: null });
  assert.deepEqual(pointed("size:wall_thickness"), { kind: "size", name: "wall thickness" });
});
test("a place that cannot be read points nowhere", () => {
  for (const u of ["place:lid@1,2", "place:lid@a,b,c", "place:lid@1,,3", "place:", "size:", "https://x.org", "place:lid@"]) assert.equal(pointed(u), null, u);
  assert.deepEqual(pointed("place:50%"), { kind: "part", name: "50%", at: null });
});
test("names are found with or without underscores and capitals, an exact one first", () => {
  assert.equal(named(["Left_boss", "left boss"], "left boss"), 1);
  assert.equal(named(["Left_boss"], "left boss"), 0);
  assert.equal(named(["lid"], "base"), -1);
});
test("only such links become places, in the middle of a sentence too", () => {
  assert.deepEqual(bits("See [the boss](place:a@1,2,3), and [this](javascript:alert)."), [
    { kind: "text", text: "See " }, { kind: "place", text: "the boss", url: "place:a@1,2,3" }, { kind: "text", text: ", and [this](javascript:alert)." },
  ]);
  assert.equal(bare("See [the boss](place:a@1,2,3) and [docs](https://x.org)"), "See the boss and [docs](https://x.org)");
});
test("a question with a short list gives its answers", () => {
  assert.deepEqual(choices("Which hole do you mean?\n- The **left** one\n- [The right one](place:a@1,2,3)"), ["The left one", "The right one"]);
  assert.deepEqual(choices("Which?\n- A\n- B\n\n0 of 1 goals met, 1 not met:\n\n1. FAIL: Weighs under 20 g."), ["A", "B"]);
  assert.deepEqual(choices("Which?\n1. A\n2. B\n3. C"), ["A", "B", "C"]);
});
test("a list after a statement, a long one or a lone question gives none", () => {
  for (const t of ["I changed:\n- a\n- b", "Which?", "Which?\n- one", "Which?\n- a\n- b\n- c\n- d\n- e", "Which?\n- a\n- b\nTell me.", `Which?\n- a\n- ${"b".repeat(90)}`, ""]) assert.deepEqual(choices(t), [], t);
});
