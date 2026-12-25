import assert from "node:assert/strict";
import { test } from "node:test";
import { partRows } from "../draft/tables.ts";
import * as A from "./assemble.ts";
import { found, type Family } from "./finding.ts";
import { rowsOf } from "./partrows.ts";
import { insert } from "./insert.ts";
import type { Spot, V3 } from "./spots.ts";

const face = (p: V3, n: V3, flat = true, part = 0): Spot => ({ key: "f", kind: "face", part, p, n, pts: new Float32Array(9), flat });
const edge = (pts: number[], n: V3 = [0, 0, 1]): Spot => ({ key: "e", kind: "edge", part: 0, p: pts.slice(0, 3) as V3, n, pts: new Float32Array(pts), flat: false });
const ring = (r: number, z: number, n: V3 = [0, 0, 1]) => edge(Array.from({ length: 24 }, (_, i) => [[i, i + 1]].flatMap(([a, b]) => [a, b].flatMap((k) => [r * Math.cos((k * Math.PI) / 12), r * Math.sin((k * Math.PI) / 12), z]))).flat(), n);
const SRC = `part("a", box(20, 20, 10));\npart("b", box(9, 9, 9).move(40, 0, 0));\n`;
const good = <T extends object>(r: T | { why: string }): T => { if ("why" in r) assert.fail(r.why as string); return r as T; };

test("two places offer the likely mate first, and only ones that can hold", () => {
  const ids = (a: Spot, b: Spot, set = false) => A.offers(a, b, set).map((o) => o.id);
  const top = face([0, 0, 5], [0, 0, 1]), pin = face([5, 0, 0], [1, 0, 0], false), line = edge([0, 0, 0, 10, 0, 0]);
  assert.equal(ids(top, top)[0], "coincident");
  assert.equal(ids(top, top, true)[0], "flush");
  assert.equal(ids(pin, pin)[0], "concentric");
  assert.equal(ids(top, pin)[0], "tangent");
  assert.deepEqual(ids(ring(3, 0), ring(4, 5)), ["seated"]);
  assert.deepEqual(ids(ring(3, 0), top), ["seated"]);
  assert.deepEqual(ids(line, line), ["inline"]);
  assert.deepEqual(ids(line, pin), ["inline"]);
  assert.deepEqual(ids(line, top), []);
});

test("a rim is taken at its middle, looking the way it was seen", () => {
  const [m, n] = A.place(ring(4, 5, [0, 0, -1]));
  m.forEach((v, i) => assert.ok(Math.abs(v - [0, 0, 5][i]) < 1e-4));
  assert.ok(n[2] < -0.99);
});

const FIT: A.Fit = {
  put: [
    { family: "ISO 7089", size: "M4", name: "washer M4", on: 0, on_item: null, q: [1, 2, 10], m: [0, 0, 1], flipped: false, rest: null },
    { family: "ISO 4762", size: "M4x12", name: "screw M4x12", on: null, on_item: 0, q: [0, 0, 0.8], m: [0, 0, 1], flipped: false, rest: null },
  ],
  cut: [{ part: 0, p: [1, 2, 10], n: [0, 0, 1], d: 4.5, depth: 0, inner: 0 }], found: "", hows: [], washer: true, can_washer: true, notes: [], alike: [],
};
test("a screw comes with its washer, its mates and its hole", () => {
  const r = good(A.put(SRC, ["a", "b"], [FIT], true));
  assert.deepEqual(r.parts, ["washer M4", "screw M4x12"]);
  assert.match(r.src, /part\("a", box\(20, 20, 10\)\.hole\(\[1, 2, 10\], \[0, 0, 1\], 4\.5\)\);/);
  assert.match(r.src, /part\("screw M4x12", stock\("ISO 4762", "M4x12"\), "#b9bdc6"\);\nmate\("seated", "screw M4x12", \[0, 0, 0\], \[0, 0, 1\], "washer M4", \[0, 0, 0\.8\], \[0, 0, 1\]\);/);
  const twice = good(A.put(r.src, ["a", "b", ...r.parts], [FIT, FIT], false));
  assert.equal(new Set(twice.parts).size, 4);
  assert.ok("why" in A.put(SRC, ["a", "a"], [FIT], false));
  const bare = good(A.put("box(9, 9, 9)\n", ["Model"], [FIT], false));
  assert.match(bare.src, /mate\("seated", "washer M4", .*"model"/);
  assert.match(A.resize(r.src, ["a", "b", ...r.parts], 3, "M4x16")!, /stock\("ISO 4762", "M4x16"\)/);
});

test("what is said about a part is said once", () => {
  let s = A.rested(SRC, [{ part: "b", at: [1, 2, 3], turn: [0, 0, 0] }]);
  s = A.rested(s, [{ part: "b", at: [4, 5, 6], turn: [0, 0, 90] }]);
  assert.equal(s.match(/rests_at/g)!.length, 1);
  assert.match(s, /rests_at\("b", \[4, 5, 6\], \[0, 0, 90\]\);/);
  s = A.remark(s, "b", 'say "hi"'); assert.match(s, /remark\("b", "say \\"hi\\""\);/);
  assert.doesNotMatch(A.remark(s, "b", " "), /remark/);
});

test("groups hold groups, and come apart without losing a part", () => {
  const groups = [{ name: "x", parts: ["a", "y"] }, { name: "y", parts: ["b", "c"] }];
  assert.deepEqual(A.members(groups, "x"), ["a", "b", "c"]);
  assert.deepEqual(A.members([{ name: "x", parts: ["x"] }], "x"), []);
  const s = A.group(A.group(SRC, "y", ["b", "c"]), "x", ["a", "y"]);
  assert.match(A.ungroup(s, "y"), /assembly\("x", \["a", "b", "c"\]\);\n$/);
});

test("a part used again follows the first", () => {
  const r = good(A.again(SRC, ["a", "b"], 1, [0, 20, 0], 2));
  assert.match(r.src, /part\("b 2", made\("b"\)\.move\(0, 20, 0\)\);\npart\("b 3", made\("b"\)\.move\(0, 40, 0\)\);/);
  assert.match(good(A.again(SRC, ["a", "b", "b"], 2, [1, 0, 0])).src, /made\("b", 2\)|made\("b"\)/);
});

test("a model from another file takes in what changed there", () => {
  const V1 = `let w = param("width", 20.0, 5.0, 60.0);\nfn rib(h) { box(1, 1, h) }\npart("lid", box(w, 10, 2));\npart("rib", rib(4));\n`, path = "/models/Big box.rhai";
  const a = good(insert(SRC, ["a", "b"], V1, "Big box", [50, 0, 0], A.from(path, V1, [50, 0, 0])));
  const [l] = A.links(a.src);
  assert.equal(l.path, path); assert.equal(l.mark, A.markOf(V1)); assert.deepEqual(l.at, [50, 0, 0]);
  const mated = `${a.src}mate("coincident", "a", [0, 0, 0], [0, 0, -1], "big box lid", [0, 0, 2], [0, 0, 1]);\n`, names = ["a", "b", ...a.parts];
  assert.equal(good(A.relink(mated, names, l, V1)).src, mated);
  const r = good(A.relink(mated, names, l, V1.replace("box(w, 10, 2)", "box(w, 12, 3)").replace(`part("rib", rib(4));\n`, "")));
  assert.match(r.src, /part\("big box lid", box\(w, 12, 3\)\.move\(50, 0, 0\)\)/);
  assert.match(r.src, /mate\("coincident", "a"/);
  assert.deepEqual(r.gone, ["big box rib"]);
  assert.equal(A.links(r.src).length, 1);
  assert.ok("why" in A.relink(mated, names, l, "box(1, 2, 3)\n"));
  // One part, moved since.
  const b = good(insert(SRC, ["a", "b"], "box(1, 2, 3)\n", "peg", [5, 0, 0], A.from("/p.rhai", "box(1, 2, 3)\n", [5, 0, 0])));
  const c = good(A.relink(b.src, ["a", "b", "peg"], A.links(b.src)[0], "box(1, 2, 4)\n"));
  assert.equal(c.src, b.src.replace("box(1, 2, 3)", "box(1, 2, 4)").replace(A.markOf("box(1, 2, 3)\n"), A.markOf("box(1, 2, 4)\n")));
});

test("the parts list opens in a spreadsheet as it reads", () => {
  const row: A.Row = { name: 'say "hi", twice', code: "=1+1", kind: "bought", count: 4, material: "Steel", grams: 1.5, note: "", rough: "", parts: [] };
  const s = A.csv([row, { ...row, grams: null, name: "x", code: "" }]);
  assert.match(s, /\r\n1,4,"say ""hi"", twice",'=1\+1,Bought,Steel,1\.5,6,\r\n/);
  assert.deepEqual(A.weight([row, { ...row, grams: null }]), { grams: 6, whole: false });
  assert.deepEqual([A.mass(1234), A.mass(150.4), A.mass(12.34), A.mass(0.5)], ["1.23 kg", "150 g", "12.3 g", "0.50 g"]);
});

test("mates go along when the part they speak of is moved or turned", () => {
  const src = `part("a", box(1, 1, 1));\nmate("flush", "b", [0, 0, 0], [0, 0, -1], "a", [1, 2, 3], [1, 0, 0], 4);\nmate("flush", "a", [w, 0, 0], [0, 0, 1], "b", [0, 0, 0], [0, 0, 1]);\n`;
  const r = A.carried(src, "a", (p) => A.spun(p, [0, 0, 90]).map((v, i) => v + [10, 0, 0][i]) as V3, (n) => A.spun(n, [0, 0, 90]));
  assert.match(r, /"b", \[0, 0, 0\], \[0, 0, -1\], "a", \[8, 1, 3\], \[0, 1, 0\], 4\);/);
  assert.match(r, /"a", \[w, 0, 0\], \[0, 0, 1\]/);
  // rotate() turns about x first: y goes to z, which the turn about y takes to x.
  assert.deepEqual(A.spun([0, 1, 0], [90, 90, 0]).map((v) => Math.round(v)), [1, 0, 0]);
});

test("the catalogue is found by the words people use", () => {
  const f = (id: string, name: string, group: string, words: string, sizes: string[]): Family => ({ id, name, group, words, source: "", cols: [], rough: "", inch: false, screw: false, sawn: false, fits: "", rows: sizes.map((size) => ({ size, dims: [], lengths: [] })) });
  const all = [f("ISO 4762", "Socket head screw", "Screws", "allen cap bolt din 912", ["M3", "M4"]), f("ISO 4032", "Hex nut", "Nuts", "din 934", ["M3", "M4"]), f("ISO 15", "Ball bearing", "Bearings", "", ["608", "6001"]), f("NEMA", "Stepper motor", "Motors", "", ["NEMA 14", "NEMA 17"])];
  const ids = (t: string, g = "") => found(all, t, g).map((x) => `${x.f.id}/${x.size}`);
  assert.deepEqual(ids("M4 allen bolts"), ["ISO 4762/M4"]);
  assert.deepEqual(ids("din 934"), ["ISO 4032/"]);
  assert.deepEqual(ids("DIN912 m3x12"), ["ISO 4762/M3"]);
  assert.deepEqual(ids("608"), ["ISO 15/608"]);
  assert.deepEqual(ids("nema 17"), ["NEMA/NEMA 17"]);
  assert.deepEqual(ids("warp drive"), []);
  assert.equal(ids("").length, 4);
  assert.deepEqual(ids("", "Nuts"), ["ISO 4032/"]);
});

test("the parts list folds what is alike, and finds it by its code", () => {
  const parts = ["base", "screw", "screw 2", "screw 3", "motor", "shaft"].map((name) => ({ name })), code = { code: "ISO 4762 M4x16" };
  const stock: [number, { code: string }][] = [[1, code], [2, code], [3, code]], groups = [{ name: "drive", parts: ["motor", "shaft"] }];
  const l = rowsOf(parts, groups, stock);
  assert.deepEqual(l.map((x) => [x.name, x.parts, x.inner?.length ?? 0]), [["drive", [4, 5], 2], ["base", [0], 0], ["screw", [1, 2, 3], 3]]);
  assert.deepEqual(rowsOf(parts, groups, stock, "4762").map((x) => x.parts), [[1, 2, 3]]);
  assert.deepEqual(rowsOf(parts, groups, stock, "motor").map((x) => x.parts), [[4]]);
  // Every part is there once.
  const every = Array.from({ length: 520 }, (_, i) => ({ name: `p ${i}` }));
  assert.equal(new Set(rowsOf(every, [], []).flatMap((x) => x.parts)).size, 520);
});

test("a drawing lists bought parts with the made ones, under their own numbers", () => {
  const row = (name: string, quantity: number, aid: boolean) => ({ name, names: [name], quantity, material: "Steel", grams: 2, volume_mm3: 1, aid });
  assert.deepEqual(partRows([row("base", 1, false), row("M4x16 screw, ISO 4762 M4x16", 4, true)]).slice(1, 3).map((r) => r.slice(0, 3)), [["1", "1", "base"], ["2", "4", "M4x16 screw, ISO 4762 M4x16"]]);
});
