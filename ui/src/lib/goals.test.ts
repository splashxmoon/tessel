import assert from "node:assert/strict";
import { test } from "node:test";
import { mark, repair, summary, type Goal } from "./goals.ts";

const goal = (o: Partial<Goal>): Goal => ({ n: 1, title: "Bends under 1 mm", limit: "Bends under 1 mm", part: "", test: "stress", state: "pass", close: false, figure: "0.58 mm", why: "", notes: [], ...o });

test("only a clear pass counts as met", () => {
  const all = [goal({}), goal({ close: true }), goal({ state: "fail" }), goal({ state: "unknown", figure: "" }), goal({ state: "stale" }), goal({ state: "unchecked" })];
  assert.deepEqual(all.map((g) => mark(g).word), ["Pass", "Too close", "Fail", "Unknown", "Out of date", "Not checked"]);
  assert.deepEqual(summary(all), { level: "bad", word: "1 of 6 met", about: "1 not met, 1 too close to be sure, 1 unknown, 1 out of date, 1 not checked." });
  assert.deepEqual(summary([goal({}), goal({})]), { level: "good", word: "All 2 goals are met", about: "" });
  assert.equal(summary([goal({}), goal({ state: "unchecked" })]).level, "none");
});

test("the agent is asked to change the design, not the goals", () => {
  assert.equal(repair([goal({}), goal({ state: "stale" })]), null);
  const s = repair([goal({ state: "fail" }), goal({ title: "Stays cool", state: "unknown", figure: "" })])!;
  assert.ok(s.includes('"Bends under 1 mm" (fail, 0.58 mm); "Stays cool" (unknown)') && s.includes("leave the goals as they are"), s);
});
