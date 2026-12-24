import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { test } from "node:test";
import { insert } from "./insert.ts";

const ONE = `let w = param("width", 20.0, 5.0, 60.0);
fn peg(h) { cylinder(2, h) }
fn two(h) { peg(h) + peg(h).move(sin(PI) + 9, 0, 0) }
let body = box(w, 10, 5) + two(9);
body
`;
const MANY = `configurations("a", #{ "a": #{ "size": 12.0 } });
let s = param("size", 10.0, 5.0, 60.0);
part("base", box(s, s, 4), "#7aa2d6");
part("pin", cylinder(2, 9));
mate("coincident", "pin", [0, 0, 0], [0, 0, -1], "base", [0, 0, 4], [0, 0, 1]);
`;
const HERE = `let w = param("width", 60.0, 30.0, 120.0);\nlet body = box(w, 40, 6);\nbody\n`;
const ok = (r: ReturnType<typeof insert>) => { if ("why" in r) assert.fail(r.why); return r; };

test("another model comes in under names of its own", () => {
  const a = ok(insert(HERE, ["Model"], ONE, "Peg board", [50, 0, 0]));
  assert.deepEqual(a.parts, ["peg board"]);
  assert.match(a.src, /param\("peg board width", 20\.0/);
  assert.match(a.src, /fn peg_board_two\(h\) \{ peg_board_peg\(h\)/);
  assert.match(a.src, /part\("model", body\);\npart\("peg board", insert_peg_board\(PI\)\.move\(50, 0, 0\)/);
  // A second one does not meet the first.
  const b = ok(insert(a.src, ["model", "peg board"], ONE, "Peg board", [0, 90, 0]));
  assert.deepEqual(b.parts, ["peg board 2"]);
  assert.match(b.src, /insert_peg_board_2\(PI\)/);
  const c = ok(insert(b.src, ["model", "peg board", "peg board 2"], MANY, "stand", [0, 0, 0]));
  assert.deepEqual([c.parts, c.left], [["stand base", "stand pin"], ["its configurations"]]);
  assert.match(c.src, /mate\("coincident", "stand pin", .* "stand base"/);
  // Checked by the core too: `TOOLS=dir`, then `cargo test --test shaping`.
  const out = process.env.TOOLS;
  if (out) { mkdirSync(out, { recursive: true }); [a, b, c].forEach((x, i) => writeFileSync(`${out}/INSERT-${i}.rhai`, x.src)); }
});
