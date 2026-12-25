import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { test } from "node:test";
import * as T from "./tools.ts";
import * as S from "./sheet.ts";
import type { Spot, V3 } from "./spots.ts";

const box = (lo: V3, hi: V3): T.Box => ({ lo, hi, mid: lo.map((v, k) => (v + hi[k]) / 2) as V3 });
const ctx = (src: string, names: string[], more: Partial<T.Ctx> = {}): T.Ctx => ({ src, names, sel: [], spots: [], at: null, piece: null, all: box([-40, -30, 0], [40, 30, 2]), boxOf: () => box([-40, -30, 0], [40, 30, 2]), ...more });
const spot = (kind: Spot["kind"], p: V3, n: V3 = [0, 0, 1], part = 0): Spot => ({ key: p.join(), kind, part, p, n, pts: new Float32Array([-40, -30, 2, 40, -30, 2, 40, 30, 2, -40, 30, 2, -40, -30, 2, 40, 30, 2]), flat: true });
const built: [string, string][] = [];
const run = (id: string, c: T.Ctx, v: T.Values = {}) => { const t = T.toolOf(id)!, r = t.run(c, { ...T.defaults(t), ...v }); built.push([`${id}-${built.length}`, r.src]); return r.src.trim(); };
const SHEET = `part("a", sheet_metal(rect(80, 60), 2), "#7aa2d6");\n`, FRAME = `part("f", frame("SHS 40x40x3", [[0, 0, 0], [0, 0, 700], [600, 0, 700], [600, 0, 0]]), "#7aa2d6");\n`;

test("a sheet starts in one step and takes bends where it is clicked", () => {
  const empty = ctx("", [], { all: null });
  assert.equal(run("SHEET", empty), `part("bracket", sheet_metal(rect(80, 60), 2).flange([40, 0, 0], 30), "#7aa2d6");`);
  assert.match(run("SHEET", empty, { form: "tray", r: 3 }), /sheet_metal\(rect\(80, 60\), 2, #\{ radius: 3 \}\)(\.flange\([^)]*\)){4}/);
  run("SHEET", empty, { form: "channel" }); run("SHEET", empty, { form: "flat" });
  run("SHEET", ctx(SHEET, ["a"], { at: { p: [40, 0, 1], n: [1, 0, 0], part: 0 } }));
  const e = (more: Partial<T.Ctx> = {}) => ctx(SHEET, ["a"], { spots: [spot("edge", [40, 3, 2])], ...more });
  assert.match(run("FLANGE", e()), /, 2\)\.flange\(\[40, 3, 2\], 20\), "#7aa2d6"\);$/);
  assert.match(run("FLANGE", e(), { a: 60, dir: "down" }), /\.flange\(\[40, 3, 2\], 20, -60\)/);
  assert.match(run("FLANGE", e(), { wide: "ends", at: "outside", r: 1, a: 45 }), /#\{ angle: 45, at: "outside", inset: \[5, 5\], radius: 1 \}/);
  assert.match(run("FLANGE", e({ spots: [spot("edge", [40, 3, 2]), spot("edge", [0, 30, 0])] }), { wide: "part" }), /(\.flange\([^)]*width: 20 \}\)){2}/);
  assert.match(run("HEM", e()), /\.hem\(\[40, 3, 2\], 8\)/);
  for (const kind of ["open", "teardrop", "rolled"]) run("HEM", e(), { kind });
  run("HEM", e(), { kind: "open", g: 3 });
  assert.match(run("TABS", e()), /\.tabs\(\[40, 3, 2\], 2, 10, 2\)/);
  assert.throws(() => run("FLANGE", e(), { h: 0 }), /Height must be above zero/);
  assert.throws(() => run("FLANGE", e({ spots: [spot("edge", [40, 0, 0]), spot("edge", [40, 0, 0], [0, 0, 1], 1)] })), /one part at a time/);
});

test("bend lines run across or along the face that was clicked", () => {
  const c = ctx(SHEET, ["a"], { spots: [spot("face", [10, 5, 2])] });
  assert.match(run("BEND", c), /\.fold\(\[0, 0, 2\], \[0, 10, 2\], 90\)/);
  assert.match(run("BEND", c, { run: "along", at: "click", off: 4, dir: "down", moves: "b" }), /\.fold\(\[10, 9, 2\], \[20, 9, 2\], #\{ angle: -90, moves: \[10, -1, 2\] \}\)/);
  assert.match(run("JOG", c, { moves: "a" }), /\.jog\(\[0, 0, 2\], \[0, 10, 2\], 5, #\{ moves: \[10, 0, 2\] \}\)/);
  run("JOG", c);
  const l = S.laid({ ...spot("face", [0, 0, 5], [0, -1, 0]), pts: new Float32Array([-5, 0, 0, 5, 0, 0, 5, 0, 30]) });
  assert.deepEqual([l.mid, l.long.map(Math.abs)], [[0, 0, 15], [0, 0, 1]]);
});

test("a solid becomes sheet metal, from its sketch when it has one", () => {
  const to = (e: string, v = {}) => run("TOSHEET", ctx(`part("a", ${e});\n`, ["a"]), v);
  assert.equal(to("rect(60, 40).extrude(3)"), `part("a", sheet_metal(rect(60, 40), 3));`);
  assert.equal(to("rect(60, 40).extrude(3) - cylinder(4, 9)", { r: 2 }), `part("a", as_sheet(rect(60, 40).extrude(3) - cylinder(4, 9), #{ radius: 2 }));`);
  to("box(60, 40, 30) - box(60, 36, 28).move(2, 0, 2)", { corner: "open" });
  assert.throws(() => to("sheet_metal(rect(9, 9), 1)"), /already/);
});

test("slots are cut at the end, where both parts are made", () => {
  const src = `${SHEET}part("b", box(20, 2, 30).move(0, 0, -10));\n`;
  assert.match(run("SLOTS", ctx(src, ["a", "b"], { sel: [0, 1] })), /redo\("a", made\("a"\)\.slots_for\(made\("b"\), 0\.1\)\);$/);
  assert.throws(() => run("SLOTS", ctx(src, ["a", "a"], { sel: [0, 1] })), /same name/);
});

test("frames start whole, at their outside sizes", () => {
  const empty = ctx("", [], { all: null });
  const t = run("FRAME", empty);
  assert.match(t, /^part\("table", frame\("SHS 40x40x3", \[\[-280, -180, 680\]/);
  assert.match(t, /\[\[-280, -180, 0\], \[-280, -180, 680\]\]/);
  for (const form of ["ring", "box", "bar"]) run("FRAME", empty, { form });
  run("FRAME", empty, { joint: "butt", caps: "yes" });
  run("FRAME", empty, { profile: "IPE 80", size: "mid" });
  run("FRAME", empty, { profile: "own", own: "SHS 2x2x0.12 in" });
  assert.throws(() => run("FRAME", empty, { profile: "IPE 80" }), /Between middles/);
  assert.throws(() => run("FRAME", empty, { x: 60 }), /too small/);
  assert.deepEqual(["SHS 40x40x3", "CHS 48.3x3.2", "SHS 2x2x0.12 in", "T-slot 80x40", "L 50x50x5"].map(S.across), [40, 48.3, 50.8, null, null]);
  assert.deepEqual(["SHS 40x40x3", "IPE 100", "rod 12"].map(S.plainly), ["Square tube 40x40x3", "I beam IPE 100", "rod 12"]);
});

test("bars, joints and plates go where they are clicked", () => {
  const c = (...p: V3[]) => ctx(FRAME, ["f"], { spots: p.map((x) => spot("face", x)) }), t = T.toolOf("BAR")!;
  assert.match(run("BAR", c([20, 0, 200], [580, 0, 210])), /\.bars\("SHS 40x40x3", \[\[20, 0, 200\], \[580, 0, 210\]\], #\{ between: "square" \}\)/);
  assert.equal(t.ask!(c([20, 0, 200]), {}), "Click the bar where it ends");
  assert.match(run("JOINT", c([30, 0, 720]), { kind: "butt" }), /\.joint\(\[30, 0, 720\], "butt", \[30, 0, 720\]\)/);
  run("JOINT", c([30, 0, 720]), { kind: "none" });
  run("GUSSET", c([30, 0, 680])); run("TURNBAR", c([300, 0, 720]));
  assert.match(run("CAPS", ctx(FRAME, ["f"])), /\.caps\(3\)/);
  const out = process.env.TOOLS;
  if (out) { mkdirSync(out, { recursive: true }); for (const [n, s] of built) writeFileSync(`${out}/sheet-${n}.rhai`, s); }
});

test("settings are read from the script and written back, and what is a formula stays", () => {
  const src = `// sheet_metal(not this)\nlet t = 2.0;\nlet s = sheet_metal(rect(80, 50), t, #{ radius: 2, k: 0.4 });\ns = s.flange([40, 0, 0], 40);\npart("a", s);\npart("b", as_sheet(box(9, 9, 1)));\n`, names = ["a", "b"];
  const a = S.root(src, names, 0)!, b = S.root(src, names, 1)!;
  assert.deepEqual([a.args[1], S.settings(a), S.number(a.args[1]), b.name], ["t", { radius: "2", k: "0.4" }, null, "as_sheet"]);
  assert.match(S.setTo(src, a, { k: null, rule: `"DIN 6935"` }), /sheet_metal\(rect\(80, 50\), t, #\{ radius: 2, rule: "DIN 6935" \}\)/);
  assert.match(S.setTo(src, a, { k: null, radius: null }), /sheet_metal\(rect\(80, 50\), t\)/);
  assert.match(S.setTo(src, b, { radius: "1" }), /as_sheet\(box\(9, 9, 1\), #\{ radius: 1 \}\)/);
  assert.match(S.setArg(src, a, 1, "3"), /sheet_metal\(rect\(80, 50\), 3, #/);
  assert.equal(S.root(`fn f() { sheet_metal(rect(9, 9), 1) }\npart("a", f());\npart("b", f());`, names, 0), null);
  assert.match(S.foldedTo(src, names, 0, 0.5)!, /redo\("a", made\("a"\)\.folded\(0\.5\)\);\s*$/);
  assert.equal(S.foldedTo("sheet_metal(rect(9, 9), 1)", ["Model"], 0, 0), "sheet_metal(rect(9, 9), 1).folded(0)");
  assert.equal(S.foldedTo(src, ["a", "a"], 0, 0.5), null);
});

test("another profile changes every bar of the old one", () => {
  const src = `part("f", frame("SHS 40x40x3", [[0, 0, 0], [9, 0, 0]]).bars("rod 8", [[0, 0, 0], [0, 9, 0]]).bars("SHS 40x40x3", [[0, 0, 0], [0, 0, 9]]));\npart("g", frame("SHS 40x40x3", [[0, 0, 0], [9, 0, 0]]));`;
  const f = S.frames(src, ["f", "g"], 0)!, to = S.reprofile(src, f.call, f.profile!, "RHS 60x40x3");
  assert.equal(to.match(/RHS 60x40x3/g)!.length, 2);
  assert.ok(to.includes(`rod 8`) && to.split("\n")[1].includes("SHS 40x40x3"));
});

test("a bend table is read a line at a time", () => {
  assert.deepEqual(S.readTable("2 90 3.6\n2, 45, 1.7\n\n"), { rows: [[2, 90, 3.6], [2, 45, 1.7]] });
  assert.deepEqual(S.readTable("2 90"), { why: "Line 1 needs three numbers: radius, angle and value." });
  assert.ok("why" in S.readTable(" "));
  assert.equal(S.tableText("[[2, 90, 3.6], [2, 45, 1.7]]"), "2  90  3.6\n2  45  1.7");
});
