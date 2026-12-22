import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { test } from "node:test";
import type { Spot, V3 } from "./spots.ts";
import { circle, facts } from "./spots.ts";
import * as T from "./tools.ts";

const SRC = `part("a", box(20, 30, 10), "#7aa2d6");\npart("b", cylinder(5, 10).move(40, 0, 0));\n`;
const box = (lo: V3, hi: V3) => ({ lo, hi, mid: lo.map((v, k) => (v + hi[k]) / 2) as V3 });
const BOXES = [box([-10, -15, 0], [10, 15, 10]), box([35, -5, 0], [45, 5, 10])];
const ctx = (more: Partial<T.Ctx> = {}): T.Ctx => ({ src: SRC, names: ["a", "b"], sel: [0], spots: [], at: null, piece: null, all: box([-10, -15, 0], [45, 15, 10]), boxOf: (i) => BOXES[i], ...more });
const face = (p: V3, n: V3, part = 0): Spot => ({ key: "f", kind: "face", part, p, n, pts: new Float32Array([-10, -15, 10, 10, -15, 10, 10, 15, 10]), flat: true });
const edge = (p: V3): Spot => ({ key: "e", kind: "edge", part: 0, p, n: [1, 0, 0], pts: new Float32Array(6), flat: false });
const built: [string, string][] = [];
const run = (id: string, c: T.Ctx, v: T.Values = {}) => { const t = T.toolOf(id)!, r = t.run(c, { ...T.defaults(t), ...v }); built.push([`${id}-${built.length}`, r.src]); return r; };
const line = (r: T.Did, i = 0) => r.src.trim().split("\n").at(i)!;

test("every tool writes a script edit", () => {
  assert.equal(line(run("BOX", ctx(), { x: 40, r: 3 }), -1), `part("box", rounded_box(40, 20, 20, 3).move(18, -33, 0), "#8fc79a");`);
  assert.equal(line(run("CYLINDER", ctx({ at: { p: [0, 0, 10], n: [0, 0, 1], part: 0 } }), { how: "add", d: 8, h: 5 })), `part("a", box(20, 30, 10) + cylinder(4, 5).move(0, 0, 10), "#7aa2d6");`);
  assert.equal(line(run("CYLINDER", ctx({ at: { p: [10, 2, 5], n: [1, 0, 0], part: 0 } }), { how: "cut", d: 8, h: 5 })), `part("a", box(20, 30, 10) - cylinder(4, 5).move(0, 0, -5).rotate(0, 90, 0).move(10, 2, 5), "#7aa2d6");`);
  assert.match(line(run("SPHERE", ctx()), -1), /sphere\(10\)\.move\(0, 0, 10\)\.move\(18, -33, 0\)/);
  for (const t of T.TOOLS.filter((t) => t.group === "Create")) run(t.id, ctx());
  assert.equal(line(run("PRESSPULL", ctx({ spots: [face([1, 2, 10], [0, 0, 1])] }), { d: -2 })), `part("a", box(20, 30, 10).push_face([1, 2, 10], [0, 0, 1], -2), "#7aa2d6");`);
  assert.match(line(run("FILLET", ctx({ spots: [edge([0, -15, 10]), edge([10, 0, 10])] }))), /box\(20, 30, 10\)\.round_edges\(\[\[0, -15, 10\], \[10, 0, 10\]\], 2\)/);
  assert.match(line(run("CHAMFER", ctx({ spots: [edge([0, -15, 10])] }))), /bevel_edges\(\[\[0, -15, 10\]\], 1\)/);
  assert.match(line(run("HOLE", ctx({ spots: [face([1.2, 2.3, 10], [0, 0, 1])] }), { screw: "M3", kind: "bore" })), /\.counterbore\(\[1, 2\.5, 10\], \[0, 0, 1\], 3\.4, 0, 6, 3\.2\)/);
  assert.match(line(run("HOLE", ctx({ spots: [face([1.2, 2.3, 10], [0, 0, 1])] }), { at: "mid", depth: 4 })), /\.hole\(\[0, 0, 10\], \[0, 0, 1\], 5, 4\)/);
  assert.match(line(run("SHELL", ctx({ spots: [face([0, 0, 10], [0, 0, 1])] }))), /\.shell\(2, \[0, 0, 10\], \[0, 0, 1\]\)/);
  const two = run("SLICE", ctx());
  assert.deepEqual([line(two), line(two, 1), two.pick], [`part("a", box(20, 30, 10).keep_side([0, 0, 5], [0, 0, -1]), "#7aa2d6");`, `part("a top", box(20, 30, 10).keep_side([0, 0, 5], [0, 0, 1]), "#7aa2d6");`, ["a", "a top"]]);
  assert.equal(line(run("UNION", ctx({ sel: [0, 1] }))), `part("a", box(20, 30, 10) + cylinder(5, 10).move(40, 0, 0), "#7aa2d6");`);
  assert.match(line(run("MOVE", ctx({ sel: [1] }), { x: 1 }), 1), /move\(41, 0, 0\)/);
  assert.match(line(run("ROTATE", ctx())), /rotate\(0, 0, 90\)/);
  assert.match(line(run("SCALE", ctx(), { by: "0", s: 30 })), /scale\(1\.5\)/);
  assert.match(line(run("COPY", ctx()), 1), /"a copy", box\(20, 30, 10\)\.move\(30, 0, 0\)/);
  assert.match(line(run("MIRROR", ctx({ sel: [1] })), 2), /"b mirrored", cylinder\(5, 10\)\.mirror_x\(\)\.move\(-40, 0, 0\)/);
  assert.match(line(run("MIRROR", ctx({ sel: [1] }), { about: "self", keep: "one" }), 1), /mirror_x\(\)\.move\(40, 0, 0\)/);
  assert.match(line(run("ARRAY", ctx(), { ny: 2 })), /repeat\(3, 25, 0, 0\)\.repeat\(2, 0, 25, 0\)/);
  assert.match(line(run("ARRAYPOLAR", ctx({ sel: [1] })), 1), /around\(6\)/);
  assert.match(line(run("ALIGN", ctx({ sel: [0, 1] }), { side: "on" }), 1), /move\(15, 0, 0\)/);
  assert.match(line(run("ALIGN", ctx({ sel: [1] }), { to: "bed" }), 1), /cylinder\(5, 10\)\);/);
  assert.match(line(run("DISTRIBUTE", ctx({ sel: [1, 0] })), 1), /move\(20, 0, 0\)/);
  run("DROP", ctx());
  // Checked by the core too: `TOOLS=dir`, then `cargo test --test shaping`.
  const out = process.env.TOOLS;
  if (out) { mkdirSync(out, { recursive: true }); for (const [n, s] of built) writeFileSync(`${out}/${n}.rhai`, s); }
});

test("what is missing is said", () => {
  assert.throws(() => run("FILLET", ctx()), /Click an edge/);
  assert.throws(() => run("BOX", ctx(), { x: 0 }), /Width must be above zero/);
  assert.throws(() => run("ALIGN", ctx()), /two or more/);
  assert.throws(() => run("UNION", ctx()), /two or more/);
});

test("the command line understands names, short names, sizes and words", () => {
  assert.deepEqual(T.parse("box 40,30,10"), { id: "BOX", values: { x: 40, y: 30, z: 10 }, given: true });
  assert.deepEqual(T.parse("CYL 1in 20 cut", 1), { id: "CYLINDER", values: { d: 25.4, h: 20, how: "cut" }, given: true });
  assert.deepEqual(T.parse("m 1,0,0", 25.4)!.values, { x: 25.4, y: 0, z: 0 });
  assert.deepEqual(T.parse('text "Hi there" 8')!.values, { t: "Hi there", s: 8 });
  assert.deepEqual(T.parse("sc width 50")!.values, { by: "0", s: 50 });
  assert.deepEqual(T.parse("ro x 45")!.values, { axis: "x", a: 45 });
  assert.equal(T.parse("f")!.id, "FILLET");
  assert.equal(T.parse("u")!.id, "UNDO");
  assert.equal(T.parse("nonsense"), null);
  assert.equal(T.parse("box 1 2 3 4 5 6"), null);
  assert.equal(T.suggest("cha")[0].id, "CHAMFER");
  assert.equal(T.suggest("bevel")[0].id, "CHAMFER");
  const all = [...T.TOOLS, ...T.LOOKS].flatMap((t) => [t.id, ...t.short]);
  assert.equal(new Set(all).size, all.length, "a name is used twice");
});

test("an edge made of short pieces is known as a circle", () => {
  const pts: number[] = [];
  for (let i = 0; i < 32; i++) for (const j of [i, i + 1]) { const a = (j * Math.PI) / 16; pts.push(5 + 3 * Math.cos(a), 3 * Math.sin(a), 7); }
  const c = circle(new Float32Array(pts))!;
  assert.ok(Math.abs(c.r - 3) < 1e-3 && c.whole && Math.abs(c.mid[0] - 5) < 1e-3);
  assert.equal(circle(new Float32Array(pts.slice(0, 48)))!.whole, false);
  assert.equal(circle(new Float32Array([0, 0, 0, 1, 0, 0, 1, 0, 0, 1, 1, 0])), null);
  const f = (n: V3, p: V3) => ({ ...face(p, n) });
  assert.equal(facts([f([0, 0, 1], [0, 0, 10]), f([0, 0, -1], [5, 5, 0])]).at(-1)!.value, 10);
  assert.equal(facts([f([0, 0, 1], [0, 0, 10]), f([1, 0, 0], [5, 5, 0])]).at(-1)!.value, 90);
});
