import assert from "node:assert/strict";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { test } from "node:test";
import * as P from "./pieces.ts";

const BOX = `// A box, with posts; "quoted; text"
let x = param("inner width", 80.0, 30.0, 160.0);
let shell = rounded_box(x + 2 * 3, 60, 28, 6) /* the outside */
    - rounded_box(x, 54, 30, 4).move(0, 0, 3);
let posts = [];
for sx in [-1, 1] {
    posts.push(cylinder(4, 20).move(sx * 30, 0, 1));
}
fn foot(h) { let f = cylinder(5, h); f - cylinder(2, h) }
let base = shell + union(posts) - union([sphere(3), cone(1, 2, 3).move(1, 2, 3)]);
if x > 0 { base -= box(2, 100, 10); }
base += foot(3).move(0, 0, -3);
part("base", (base & box(200, 200, 50)).move(1, 0, 0), "#7aa2d6");
`;
const of = (src: string) => P.marks(src).map((m) => [src.slice(m.start, m.end).replace(/\s+/g, " "), m.label, m.role, m.place]);

test("every piece is found, in loops, functions, lists and sums", () => {
  assert.deepEqual(of(BOX), [
    ["rounded_box(x + 2 * 3, 60, 28, 6) /* the outside */ - rounded_box(x, 54, 30, 4).move(0, 0, 3)", "shell", null, "value"],
    ["rounded_box(x + 2 * 3, 60, 28, 6)", "Rounded box", "add", "term"],
    ["rounded_box(x, 54, 30, 4).move(0, 0, 3)", "Rounded box", "cut", "term"],
    ["cylinder(4, 20).move(sx * 30, 0, 1)", "Cylinder", "add", "arg"],
    ["cylinder(5, h)", "f", null, "value"],
    ["f - cylinder(2, h)", "All of it", null, "whole"],
    ["cylinder(2, h)", "Cylinder", "cut", "term"],
    ["shell + union(posts) - union([sphere(3), cone(1, 2, 3).move(1, 2, 3)])", "base", null, "value"],
    ["union(posts)", "Group", "add", "term"],
    ["union([sphere(3), cone(1, 2, 3).move(1, 2, 3)])", "Group", "cut", "term"],
    ["sphere(3)", "Sphere", "add", "item"],
    ["cone(1, 2, 3).move(1, 2, 3)", "Cone", "add", "item"],
    ["box(2, 100, 10)", "Box", "cut", "value"],
    ["foot(3).move(0, 0, -3)", "foot", "add", "value"],
    ["(base & box(200, 200, 50)).move(1, 0, 0)", "base", null, "whole"],
    ["box(200, 200, 50)", "Box", "keep", "term"],
  ]);
  const m = P.marks(BOX);
  assert.equal(m[12].top, false);
  assert.equal(m[13].top, true);
});

test("the marks go around the pieces and nothing else changes", () => {
  const out = P.marked(BOX, P.marks(BOX));
  assert.match(out, /let shell = keep__\(1, keep__\(2, rounded_box\(x \+ 2 \* 3, 60, 28, 6\)\) \/\* the outside \*\//);
  assert.match(out, /posts\.push\(keep__\(4, cylinder\(4, 20\)\.move\(sx \* 30, 0, 1\)\)\);/);
  assert.match(out, /base -= keep__\(13, box\(2, 100, 10\)\);/);
  assert.equal(out.replace(/keep__\(\d+, /g, "").length, BOX.length + P.marks(BOX).length);
});

test("a chain comes apart into its base and its steps", () => {
  const c = P.chain("rounded_box(x, 5, 6, 1).move(0, -(n - 1) * 2, 3)\n  .round_edges([[1, 2, 3]], 2)")!;
  assert.deepEqual([c.base.fn, c.base.args.map((a) => a.text)], ["rounded_box", ["x", "5", "6", "1"]]);
  assert.deepEqual(c.steps.map((s) => [s.name, s.args.map((a) => a.text)]), [["move", ["0", "-(n - 1) * 2", "3"]], ["round_edges", ["[[1, 2, 3]]", "2"]]]);
  assert.equal(P.chain("a + b"), null);
  assert.equal(P.chain("if a { b } else { c }"), null);
});

const here: P.Placed = { id: 1, part: 0, within: null, cut: false, min: [0, 0, 0], max: [2, 2, 2], volume: 8, lin: [[1, 0, 0], [0, 1, 0], [0, 0, 1]], at: [0, 0, 0] };
test("a piece is moved where it is written, also inside something turned", () => {
  const src = `let a = box(9, 9, 9) - cylinder(1, 5).move(1, 0, 0);`, m = P.marks(src)[2];
  assert.equal(P.carried(src, m, here, { move: [2, 0, 1] }), `let a = box(9, 9, 9) - cylinder(1, 5).move(3, 0, 1);`);
  // Turned a quarter around z after that: along y in the model is along x here.
  const quarter: P.Placed = { ...here, lin: [[0, -1, 0], [1, 0, 0], [0, 0, 1]], at: [5, 0, 0] };
  assert.equal(P.carried(src, m, quarter, { move: [0, 2, 0] }), `let a = box(9, 9, 9) - cylinder(1, 5).move(3, 0, 0);`);
  assert.deepEqual(P.toScript(quarter, [5, 3, 0]), [3, 0, 0].map((v) => v + 0));
  assert.match(P.carried(src, m, quarter, { turn: [0, 0, 30] }), /\.rotate\(0, 0, 30\)/);
  assert.match(P.carried(src, m, quarter, { turn: [30, 0, 0] }), /\.rotate\(0, -30, 0\)/);
});

test("a piece is taken out, doubled, or cut instead of joined", () => {
  const src = `let a = box(9, 9, 9) - cylinder(1, 5) + sphere(2);\nlet l = [box(1, 1, 1), sphere(3)];\na -= sphere(1);\na`, m = P.marks(src);
  assert.match(P.without(src, m[2]), /box\(9, 9, 9\) \+ sphere\(2\);/);
  assert.match(P.without(src, m[4]), /\[sphere\(3\)\]/);
  assert.match(P.without(src, m[5]), /\[box\(1, 1, 1\)\]/);
  assert.equal(P.without(src, m[6]).split("\n").length, 3);
  assert.match(P.without(src, m[1]), /let a = nothing\(\) - cylinder/);
  assert.match(P.twin(src, m[2], "cylinder(2, 5)"), /- cylinder\(1, 5\) - cylinder\(2, 5\) \+ sphere/);
  assert.match(P.setRole(src, m[2], "add")!, /\+ cylinder\(1, 5\)/);
  assert.match(P.setRole(src, m[6], "add")!, /a \+= sphere\(1\);/);
  assert.match(P.stepped(src, m[0], ".shell(2)"), /let a = \(box.*sphere\(2\)\)\.shell\(2\);/);
});

test("the examples can be marked", () => {
  const dir = new URL("../../../examples/", import.meta.url), out = process.env.MARKED;
  for (const f of readdirSync(dir).filter((f) => f.endsWith(".rhai"))) {
    const src = readFileSync(new URL(f, dir), "utf8"), m = P.marks(src);
    if (out) writeFileSync(`${out}/${f}`, P.marked(src, m));
  }
});

test("the panel tells how a part is made", () => {
  const m = P.marks(BOX), at = BOX.indexOf("(base &");
  const tell = (l: P.Row[]) => l.map((r) => (r.kind === "piece" ? `${r.role} ${r.mark.label}` : r.kind === "shape" ? `${r.fn}(${r.args.map((a) => a.text)})` : r.kind === "step" ? `.${r.step.name}` : "code"));
  assert.deepEqual(tell(P.making(BOX, m, { start: at, end: BOX.indexOf(", \"#7aa2d6") })), ["add base", "keep Box", ".move"]);
  const base = { start: at + 1, end: at + 5 };
  assert.deepEqual(tell(P.making(BOX, m, base)), ["add shell", "add Group", "cut Group", "cut Box", "add foot"]);
  assert.deepEqual(tell(P.making(BOX, m, m[9])), ["add Sphere", "add Cone"]);
  assert.deepEqual(tell(P.making(BOX, m, m[11])), ["cone(1,2,3)", ".move"]);
});

test("a number becomes a slider next to the others", () => {
  const src = `// note\nlet a = param("a", 1.0, 0.0, 2.0);\nlet b = box(20, a, 3);\nb`, c = P.chain(src, src.indexOf("box"), src.indexOf(";\nb"))!;
  assert.equal(P.slider(src, c.base.args[0], "Width")!.src, `// note\nlet a = param("a", 1.0, 0.0, 2.0);\nlet width = param("width", 20.0, 5.0, 60.0);\nlet b = box(width, a, 3);\nb`);
  assert.equal(P.slider(src, c.base.args[1], "Depth"), null);
  assert.match(P.slider(`box(1, 2, 3)`, { start: 4, end: 5 }, "a")!.src, /^let a = param\("a", 1\.0, 0\.25, 3\.0\);\nbox\(a, 2, 3\)$/);
});
