import { strict as assert } from "node:assert";
import { test } from "node:test";
import { lasted, STOPPED, waiting } from "./waiting.ts";

test("a build that was stopped is not told as a fault in the script", () => {
  waiting.begin(5);
  assert.equal(waiting.get(), 5);
  assert.equal(waiting.told("Syntax error"), "Syntax error");
  waiting.halt();
  assert.equal(waiting.told("Script terminated"), STOPPED);
  waiting.end();
  // The next one starts clean, and Stop with nothing running does nothing.
  waiting.halt();
  assert.equal(waiting.get(), null);
  waiting.begin();
  assert.equal(waiting.told("Syntax error"), "Syntax error");
  waiting.end();
});
test("how long it has been, in words", () => {
  assert.deepEqual([900, 12_400, 125_000].map(lasted), ["0 s", "12 s", "2 min 5 s"]);
});
