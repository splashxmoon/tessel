import assert from "node:assert/strict";
import { test } from "node:test";
import * as E from "./edits.ts";

const GEARS = `// Two gears
let m = param("module", 1.5, 0.5, 3.0);
fn wheel(m, n, t, b) { gear(m, n).extrude(t) - cylinder(b / 2, t + 2).move(0, 0, -1) }
let lighten = cylinder(3, 20);
part("driven", wheel(m, 30, 6, 5) - lighten, "#6f9ceb");
part("pinion", wheel(m, 12, 6, 5).rotate(0, 0, 7.5).move(30, 0, 0), "#f0a26b");
`;
const BARE = `let body = rounded_box(40, 30, 12, 4);
if hole > 0.0 { body -= cylinder(3, 14).move(0, 0, -1); }
body
`;
const target = (src: string, names: string[], i: number) => {
  const f = E.locate(src, names, i);
  assert.ok(f.ok, f.ok ? "" : f.why);
  return f.target;
};

test("statements split at semicolons and at blocks, not inside strings or comments", () => {
  const s = E.statements(`let a = "x; y"; // c; d\nif a { b(); } else { c(); }\nfor i in 0..2 { p(i); }\nlet q = if a { 1 } else { 2 };\nq`);
  assert.deepEqual(s.map((x) => x.text.split("\n")[0]), [`let a = "x; y";`, "if a { b(); } else { c(); }", "for i in 0..2 { p(i); }", "let q = if a { 1 } else { 2 };", "q"]);
  assert.equal(s.at(-1)!.semi, false);
});

test("a part is found by its name, and its pieces are taken apart", () => {
  const t = target(GEARS, ["driven", "pinion"], 1);
  assert.equal(t.kind, "part");
  if (t.kind !== "part") return;
  assert.equal(t.name, "pinion");
  assert.equal(t.expr, "wheel(m, 12, 6, 5).rotate(0, 0, 7.5).move(30, 0, 0)");
  assert.equal(t.color, "#f0a26b");
});

test("the bare last expression is the model", () => {
  const t = target(BARE, ["Model"], 0);
  assert.equal(t.kind, "final");
  assert.equal(t.expr, "body");
});

test("a move adds to the last move, and a move back to zero disappears", () => {
  assert.equal(E.moved("wheel(m, 12).move(30, 0, 0)", [5, -2, 0]), "wheel(m, 12).move(35, -2, 0)");
  assert.equal(E.moved("box(1, 1, 1).move(3, 0, 0)", [-3, 0, 0]), "box(1, 1, 1)");
  assert.equal(E.moved("body", [1.23456, 0, 0]), "body.move(1.235, 0, 0)");
  // The move at the end of `a - b.move()` belongs to b only.
  assert.equal(E.moved("a - b.move(1, 2, 3)", [1, 0, 0]), "(a - b.move(1, 2, 3)).move(1, 0, 0)");
});

test("a turn goes before the last move, so the part turns where it stands", () => {
  assert.equal(E.turned("g.move(30, 0, 0)", [0, 0, 90], [0, 0, 0]), "g.rotate(0, 0, 90).move(30, 0, 0)");
  assert.equal(E.turned("g.rotate(0, 0, 90).move(30, 0, 0)", [0, 0, 45], [0, 0, 0]), "g.rotate(0, 0, 135).move(30, 0, 0)");
  assert.equal(E.turned("g.rotate(0, 0, 90).move(30, 0, 0)", [0, 0, -90], [0, 0, 0]), "g.move(30, 0, 0)");
  // With no move, it turns around the middle of its box.
  assert.equal(E.turned("a + b", [90, 0, 0], [0, 0, 5]), "(a + b).move(0, 0, -5).rotate(90, 0, 0).move(0, 0, 5)");
});

test("a scale multiplies the last scale", () => {
  assert.equal(E.scaled("b.scale(2).move(1, 1, 0)", 1.5, [0, 0, 0]), "b.scale(3).move(1, 1, 0)");
  assert.equal(E.scaled("b.scale(2).move(1, 1, 0)", 0.5, [0, 0, 0]), "b.move(1, 1, 0)");
  assert.equal(E.scaled("b.move(1, 1, 0)", [1, 2, 1], [0, 0, 0]), "b.scale(1, 2, 1).move(1, 1, 0)");
});

test("a mirror flips the last move too, so the copy lands on the other side", () => {
  assert.equal(E.mirrored("g.move(30, 4, 0)", 0), "g.mirror_x().move(-30, 4, 0)");
  assert.equal(E.mirrored("a - b", 1), "(a - b).mirror_y()");
});

test("patterns in a row and around", () => {
  assert.equal(E.patterned("peg.move(5, 0, 0)", { row: [10, 0, 0] }, 4), "peg.repeat(4, 10, 0, 0).move(5, 0, 0)");
  assert.equal(E.patterned("peg.move(5, 0, 0)", { around: true }, 6), "peg.move(5, 0, 0).around(6)");
});

test("rename and recolour rewrite the call; a bare model becomes a named part", () => {
  const t = target(GEARS, ["driven", "pinion"], 0);
  const out = E.rewrite(GEARS, t, { name: "big gear", color: "#112233" });
  assert.match(out, /part\("big gear", wheel\(m, 30, 6, 5\) - lighten, "#112233"\);/);
  const b = E.rewrite(BARE, target(BARE, ["Model"], 0), { color: "#ff0000" });
  assert.match(b, /part\("model", body, "#ff0000"\);\n$/);
});

test("delete takes the whole line", () => {
  const out = E.remove(GEARS, target(GEARS, ["driven", "pinion"], 0));
  assert.ok(!out.includes("driven"));
  assert.ok(out.includes(`let lighten = cylinder(3, 20);\npart("pinion"`));
});

test("duplicate goes right after, with a fresh name", () => {
  const out = E.duplicate(GEARS, ["driven", "pinion"], 1, (e) => E.moved(e, [0, 40, 0]))!;
  assert.match(out, /part\("pinion copy", wheel\(m, 12, 6, 5\)\.rotate\(0, 0, 7\.5\)\.move\(30, 40, 0\), "#f0a26b"\);\n$/);
  const b = E.duplicate(BARE, ["Model"], 0, (e) => E.moved(e, [50, 0, 0]))!;
  assert.match(b, /part\("model", body\);\npart\("model copy", body\.move\(50, 0, 0\)\);\n$/);
});

test("a new part goes last, and the bare model keeps its name", () => {
  const r = E.addPart(BARE, ["Model"], "cylinder", E.placedAt("cylinder(10, 20)", E.beside([-20, -15, 0], [20, 15, 12], 20)));
  assert.equal(r.name, "cylinder");
  assert.match(r.src, /part\("model", body\);\npart\("cylinder", cylinder\(10, 20\)\.move\(0, -33, 0\), "#[0-9a-f]{6}"\);\n$/);
  assert.equal(E.addPart(GEARS, ["driven", "pinion", "sphere"], "sphere", "sphere(10)").name, "sphere 2");
});

const LOOP = `for i in 0..3 { part("leg", box(4, 4, 10).move(i * 10, 0, 0)); }\npart("top", box(40, 10, 2));\n`;
test("a part made in a loop is changed after it, and changed further in the same place", () => {
  const names = ["leg", "leg", "leg", "top"], t = target(LOOP, names, 1);
  assert.deepEqual([t.kind, t.expr], ["late", `made("leg", 2)`]);
  const once = E.rewrite(LOOP, t, { expr: E.moved(t.expr, [0, 5, 0]) });
  assert.ok(once.endsWith(`redo("leg", 2, made("leg", 2).move(0, 5, 0));\n`), once);
  const again = target(once, names, 1), twice = E.rewrite(once, again, { expr: E.moved(again.expr, [0, 5, 0]), color: "#112233" });
  assert.ok(twice.endsWith(`redo("leg", 2, made("leg", 2).move(0, 10, 0), "#112233");\n`), twice);
  // Once a part has gone, the numbers shift and older changes are left alone.
  const less = E.remove(twice, target(twice, names, 0));
  assert.ok(less.endsWith(`drop_part("leg", 1);\n`));
  assert.equal(target(less, ["leg", "leg", "top"], 0).expr, `made("leg", 1)`);
  assert.match(E.rewrite(LOOP, t, { name: "back leg" }), /rename_part\("leg", 2, "back leg"\);\n$/);
  const r = E.combine(LOOP, names, [3, 0, 2], "join");
  assert.ok("src" in r && r.src.endsWith(`redo("top", 1, made("top", 1) + made("leg", 1) + made("leg", 3));\ndrop_part("leg", 3);\ndrop_part("leg", 1);\n`), JSON.stringify(r));
});

test("combine puts the result where the last part was made", () => {
  const r = E.combine(GEARS, ["driven", "pinion"], [0, 1], "cut");
  assert.ok("src" in r);
  if (!("src" in r)) return;
  assert.ok(!r.src.includes(`part("pinion"`));
  assert.match(r.src, /part\("driven", \(wheel\(m, 30, 6, 5\) - lighten\) - wheel\(m, 12, 6, 5\)\.rotate\(0, 0, 7\.5\)\.move\(30, 0, 0\), "#6f9ceb"\);\n$/);
  assert.deepEqual(E.combine(GEARS, ["driven", "pinion"], [0], "join"), { why: "Choose two or more parts first." });
});

test("every edit of the examples' parts still splits into the same statements", () => {
  const src = `let a = box(1, 2, 3);\npart("a", a);\npart("b", sphere(2).move(4, 0, 0), "#aabbcc");\n`;
  const names = ["a", "b"];
  for (let i = 0; i < 2; i++) {
    const t = target(src, names, i);
    for (const expr of [E.moved(t.expr, [1, 2, 3]), E.turned(t.expr, [0, 0, 30], [0, 0, 0]), E.scaled(t.expr, 2, [0, 0, 0]), E.mirrored(t.expr, 2)]) {
      const out = E.rewrite(src, t, { expr });
      assert.equal(E.statements(out).length, 3, out);
      assert.equal(E.partCall(E.statements(out)[i + 1])!.expr, expr);
    }
  }
});

test("a body still being made in a rolled-back model is changed by a step", () => {
  const src = "let body = box(9, 9, 9);\nbody -= sphere(2);\n", names = ["body…"], t = E.locate(src, names, 0);
  assert.ok(t.ok);
  assert.equal(E.rewrite(src, t.target, { expr: `${t.target.expr}.round_edges("top", 1)` }), 'let body = box(9, 9, 9);\nbody -= sphere(2);\nbody = body.round_edges("top", 1);\n');
  const s2 = "let body = box(9, 9, 9) - sphere(2);\n", u = E.locate(s2, names, 0);
  assert.ok(u.ok);
  assert.equal(E.rewrite(s2, u.target, { expr: E.moved(u.target.expr, [1, 0, 0]) }), "let body = (box(9, 9, 9) - sphere(2)).move(1, 0, 0);\n");
  const two = E.locate("let l = [box(1,1,1), box(2,2,2)];\n", ["l…", "l…"], 1);
  assert.ok(!two.ok && /one of several/.test(two.why));
});

test("lines with their own parts go after a model that ends in a bare shape", () => {
  const end = 'let base = box(9, 9, 9);\npart("case", base);';
  const bare = E.addLines(BARE, ["Model"], end);
  assert.match(bare, /part\("model", [^\n]*\);\n\nlet base = box\(9, 9, 9\);\npart\("case", base\);\n$/);
  assert.equal(E.addLines(GEARS, ["driven", "pinion"], end), `${GEARS}\n${end}\n`);
  assert.equal(E.addLines("", [], end).trim(), end);
});
