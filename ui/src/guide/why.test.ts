import { strict as assert } from "node:assert";
import { test } from "node:test";
import { held, why, type State } from "./why.ts";

const FINE: State = { locked: false, model: true, broken: false, parts: 1, joints: false, goals: 0, draft: false };
const act = (label: string, group = "Do") => ({ label, group });

test("the nearest cause is named, with the step that changes it", () => {
  assert.equal(why(act("Slice for printing"), { ...FINE, locked: true, model: false }).fix, "stop");
  assert.equal(why(act("Slice for printing"), { ...FINE, model: false, broken: true }).fix, "script");
  assert.equal(why(act("Slice for printing"), { ...FINE, model: false }).fix, "part");
  assert.equal(why(act("Measure"), { ...FINE, draft: true }).fix, "design");
  assert.deepEqual(why(act("Run the movement"), FINE).fix, { example: "Crank press" });
  assert.deepEqual(why(act("Check all goals"), FINE).fix, { example: "Shelf bracket" });
  assert.equal(why(act("Check clearance", "Design tools"), FINE).fix, "insert");
  assert.equal(why(act("Rename", "Chosen part"), { ...FINE, locked: true }).fix, "choose");
});
test("a panel says what holds it up, and nothing when it is ready", () => {
  const all = { ...FINE, cut: false, explore: false };
  assert.equal(held(all), null);
  assert.equal(held({ ...all, cut: true }), null);
  assert.equal(held({ ...all, cut: true, explore: true })?.fix, "roll");
  assert.match(held({ ...all, broken: true })!.why, /from before/);
  assert.match(held({ ...all, broken: true, model: false })!.why, /nothing to check/);
  assert.equal(held({ ...all, model: false })?.does, "");
});
