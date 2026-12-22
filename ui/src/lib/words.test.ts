import assert from "node:assert/strict";
import { test } from "node:test";
import { bits, blocks } from "./words.ts";

test("code keeps its lines and its marks, even when it is not finished", () => {
  assert.deepEqual(blocks("So:\n```rhai\nlet a = 1; // **no**\n\n- b\n```\nDone"), [
    { kind: "p", text: "So:" }, { kind: "code", lang: "rhai", text: "let a = 1; // **no**\n\n- b" }, { kind: "p", text: "Done" },
  ]);
  assert.deepEqual(blocks("```\nbox("), [{ kind: "code", lang: "", text: "box(" }]);
});
test("lists keep their numbers, and points under a step stay with it", () => {
  assert.deepEqual(blocks("3. one\n   - deep\n4. two\n\n- point"), [
    { kind: "list", start: 3, items: [{ text: "one", deep: 0 }, { text: "deep", deep: 1 }, { text: "two", deep: 0 }] },
    { kind: "list", start: null, items: [{ text: "point", deep: 0 }] },
  ]);
  assert.deepEqual(blocks("5.5 mm wide\n-3 mm"), [{ kind: "p", text: "5.5 mm wide" }, { kind: "p", text: "-3 mm" }]);
});
test("tables have as many cells as their head", () => {
  assert.deepEqual(blocks("| A | B |\n|---|:-:|\n| 1 |\n| 1 | 2 | 3 |\nafter"), [
    { kind: "table", head: ["A", "B"], rows: [["1", ""], ["1", "2"]] }, { kind: "p", text: "after" },
  ]);
  assert.deepEqual(blocks("a | b"), [{ kind: "p", text: "a | b" }]);
});
test("words, links and sums", () => {
  assert.deepEqual(bits("**80 mm** and `4 mm`, *about*"), [{ kind: "b", text: "80 mm" }, { kind: "text", text: " and " }, { kind: "code", text: "4 mm" }, { kind: "text", text: ", " }, { kind: "i", text: "about" }]);
  assert.deepEqual(bits("2*3*4 and 5 * 6 * 7"), [{ kind: "text", text: "2*3*4 and 5 * 6 * 7" }]);
  assert.deepEqual(bits("See https://www.a.com/b."), [{ kind: "text", text: "See " }, { kind: "link", text: "a.com/b", url: "https://www.a.com/b" }, { kind: "text", text: "." }]);
  assert.deepEqual(bits("[x](javascript:alert(1))"), [{ kind: "text", text: "[x](javascript:alert(1))" }]);
});
