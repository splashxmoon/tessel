import assert from "node:assert/strict";
import { test } from "node:test";
import { facing, figures, lit, ordered, request, shown, sourceName, stand, type Finding, type Piece, type Way } from "./making.ts";

const finding: Finding = { level: "stop", kind: "corner", title: "Square inside corner", detail: "It is sharp.", fix: "Round it.", measured: 0, limit: 4, unit: "mm", source: "https://www.hubs.com/x/", count: 4, at: [20, 15, 6], tris: [0, 0, 5, 1, 0, 5, 0, 1, 5] };
const way = (process: Way["process"], verdict: Way["verdict"]): Way => ({ process, verdict, why: "", facts: [], findings: [], unknown: ["x"], flat: false });
const piece: Piece = { part: 2, name: "lid", size: [1, 1, 1], material: "", family: "", best: "sheet", ways: [way("mill", "changes"), way("turn", "no"), way("sheet", "suits"), way("print", "suits")] };

test("the best way comes first and is the one on show until another is chosen", () => {
  assert.deepEqual(ordered(piece).map((w) => w.process), ["sheet", "print", "mill", "turn"]);
  assert.equal(shown(piece, null).process, "sheet");
  assert.equal(shown(piece, "turn").process, "turn");
  assert.equal(shown({ ...piece, best: null }, null).process, "sheet");
});

test("a finding lights its faces and its place on the right part", () => {
  const l = lit(finding, 2, "k");
  assert.deepEqual(l.map((s) => [s.kind, s.part, s.pts.length]), [["face", 2, 9], ["corner", 2, 3]]);
  assert.deepEqual(facing(finding), [0, 0, 1]);
  assert.deepEqual(lit({ ...finding, tris: [], at: [0, 0, 0] }, 0, "k"), []);
});

test("the view only turns when the place faces away", () => {
  assert.equal(stand([0, 0, 100], [0, 0, 0], [0, 0, 1]), null);
  const s = stand([0, 0, 100], [0, 0, 0], [0, 0, -1])!;
  assert.ok(s[2] < 0 && Math.abs(Math.hypot(...s) - 100) < 1e-6);
});

test("figures and requests read plainly", () => {
  assert.equal(figures(finding), "0 mm, limit 4 mm");
  assert.equal(figures({ ...finding, measured: 12.46, limit: 10, unit: "times its width" }), "12.5 ×, limit 10 ×");
  assert.equal(figures({ ...finding, limit: null }), null);
  assert.equal(sourceName(finding.source), "Hubs");
  const t = request(piece, piece.ways[0], [finding]);
  assert.ok(t.includes("\"lid\"") && t.includes("4 places") && t.includes("20, 15, 6") && !t.includes("\u2014"));
});
