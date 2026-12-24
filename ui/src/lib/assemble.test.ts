import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { test } from "node:test";
import { within, type Stood } from "./pieces.ts";
import type { Spot, V3 } from "./spots.ts";
import * as T from "./tools.ts";

const SRC = `let y = param("deep", 30.0, 10.0, 60.0);\npart("a", box(20, y, 10));\npart("b", cylinder(5, 10).move(40, 0, 0));\n`;
const box = (lo: V3, hi: V3) => ({ lo, hi, mid: lo.map((v, k) => (v + hi[k]) / 2) as V3 });
const BOXES = [box([-10, -15, 0], [10, 15, 10]), box([35, -5, 0], [45, 5, 10])];
const ctx = (more: Partial<T.Ctx> = {}): T.Ctx => ({ src: SRC, names: ["a", "b"], sel: [0], spots: [], at: null, piece: null, all: box([-10, -15, 0], [45, 15, 10]), boxOf: (i) => BOXES[i], ...more });
const face = (p: V3, n: V3, part = 0, flat = true): Spot => ({ key: `f${part}${p}`, kind: "face", part, p, n, pts: new Float32Array([-10, -15, 10, 10, -15, 10, 10, 15, 10]), flat });
const corner = (p: V3, part = 0): Spot => ({ key: `c${p}`, kind: "corner", part, p, n: [0, 0, 1], pts: new Float32Array(p), flat: false });
const built: [string, string][] = [];
const run = (id: string, c: T.Ctx, v: T.Values = {}) => { const t = T.toolOf(id)!, r = t.run(c, { ...T.defaults(t), ...v }); built.push([`NEW-${id}-${built.length}`, r.src]); return r; };
const line = (r: T.Did, i: number) => r.src.trim().split("\n").at(i)!;
const TOP = face([1.2, 2.3, 10], [0, 0, 1]);

test("mates name both parts, the faces picked and what fits them", () => {
  const under = face([40, 0, 0], [0, 0, -1], 1), pin = face([45, 0, 5], [1, 0, 0], 1, false);
  assert.equal(line(run("MATE", ctx({ spots: [under, TOP] })), -1), `mate("coincident", "b", [40, 0, 0], [0, 0, -1], "a", [1.2, 2.3, 10], [0, 0, 1]);`);
  assert.match(line(run("MATE", ctx({ spots: [pin, TOP] })), -1), /^mate\("tangent"/);
  assert.match(line(run("MATE", ctx({ spots: [under, TOP] }), { kind: "distance", d: 4 }), -1), /\[0, 0, 1\], 4\);$/);
  const plane = { ...face([0, 0, 20], [0, 0, 1], -1), key: "rMiddle" };
  assert.match(line(run("MATE", ctx({ spots: [under, plane] })), -1), /"ground", \[0, 0, 20\]/);
  const held = `${SRC}mate("concentric", "b", [45, 0, 5], [1, 0, 0], "a", [0, 0, 5], [1, 0, 0]);\n`, low = face([0, 0, 0], [0, 0, -1]);
  assert.match(line(run("MATE", ctx({ spots: [under, low], looks: [under.n, low.n] })), -1), /^mate\("coincident"/);
  assert.match(T.toolOf("MATE")!.run(ctx({ src: held, spots: [under, low], looks: [under.n, low.n] }), { kind: "auto" }).src.trim().split("\n").at(-1)!, /^mate\("flush"/);
  const ask = T.toolOf("MATE")!.ask!;
  assert.match(ask(ctx({ spots: [TOP, face([10, 0, 5], [1, 0, 0])] }), {})!, /another part/);
  assert.match(ask(ctx({ names: ["a"] }), {})!, /two parts/);
  assert.throws(() => run("MATE", ctx({ names: ["a", "a"], spots: [under, TOP] })), /Rename one/);
});

test("faces are moved and leaned, ribs stand between corners", () => {
  assert.match(line(run("MOVEFACE", ctx({ spots: [face([10, 0, 5], [1, 0, 0])] }), { x: 4, z: 1 }), 1), /box\(20, y, 10\)\.move_face\(\[10, 0, 5\], \[1, 0, 0\], \[4, 0, 1\]\)/);
  assert.match(line(run("DRAFT", ctx({ spots: [face([10, 0, 5], [1, 0, 0]), face([-10, 0, 5], [-1, 0, 0])] }), { a: 3 }), 1), /\.draft\(\[\[\[10, 0, 5\], \[1, 0, 0\]\], \[\[-10, 0, 5\], \[-1, 0, 0\]\]\], \[0, 0, 0\], \[0, 0, 1\], 3\)/);
  const L = `part("a", box(40, 20, 4) + box(4, 20, 30).move(-18, 0, 0));\n`, one = ctx({ src: L, names: ["a"], spots: [corner([-16, 0, 25]), corner([15, 0, 4])] });
  assert.match(line(run("RIB", one), 0), /\.rib\(\[\[-16, 0, 25\], \[15, 0, 4\]\], \[0, 0, -1\], 3\)/);
  assert.throws(() => run("RIB", ctx({ spots: [corner([0, 0, 0]), corner([40, 0, 0], 1)] })), /one part/);
});

test("holes in rows and rings, for real screws, with some left out", () => {
  assert.match(line(run("HOLE", ctx({ spots: [TOP] }), { many: "row", n: 3, dx: 3, skip: "2" }), 1), /\.hole\(row\(\[1, 2\.5, 10\], \[3, 0, 0\], 3, \[2\]\), \[0, 0, 1\], 5\)/);
  assert.match(line(run("HOLE", ctx({ spots: [face([6, 0, 10], [0, 0, 1])] }), { many: "ring", n: 4, screw: "M3", fit: "tap" }), 1), /\.screw_hole\(ring\(\[6, 0, 10\], \[0, 0, 10\], \[0, 0, 1\], 4\), \[0, 0, 1\], "M3", "tap"\)/);
  assert.match(line(run("HOLE", ctx({ spots: [TOP] }), { screw: "M4", fit: "insert", depth: 9 }), 1), /\.screw_hole\(\[1, 2\.5, 10\], \[0, 0, 1\], "M4", "insert", 9\)/);
  assert.throws(() => run("HOLE", ctx({ spots: [TOP] }), { many: "row", dz: 2 }), /leaves the face/);
});

test("patterns leave copies out, go around a picked axis and along an edge", () => {
  assert.match(line(run("ARRAY", ctx({ sel: [1] }), { skip: "2" }), 2), /cylinder\(5, 10\)\.repeat\(3, 25, 0, 0, \[2\]\)\.move\(40, 0, 0\)/);
  assert.match(line(run("ARRAYPOLAR", ctx({ sel: [1] }), { skip: "1, 4" }), 2), /\.around\(6, \[1, 4\]\)/);
  const e: Spot = { key: "e", kind: "edge", part: 0, p: [0, 0, 10], n: [1, 0, 0], pts: new Float32Array([-10, 0, 10, 10, 0, 10]), flat: false };
  assert.match(line(run("ARRAYPOLAR", ctx({ sel: [1], spots: [e] }), { about: "face" }), 2), /\.around\(6, \[0, 0, 10\], \[1, 0, 0\]\)/);
  assert.match(line(run("ARRAYPATH", ctx({ sel: [1], spots: [e] })), 2), /\.along\(\[\[10, 0, 10\], \[-10, 0, 10\]\], 5\)/);
  assert.throws(() => run("ARRAY", ctx(), { skip: "two" }), /by number/);
});

test("planes and axes are written before the shapes, and used by name", () => {
  const p = run("PLANE", ctx({ spots: [TOP] }), { d: 5, name: "Lid" });
  assert.equal(line(p, 1), `let lid = ref_plane("Lid", [1.2, 2.3, 15], [0, 0, 1]);`);
  assert.equal(line(run("PLANE", ctx({ spots: [face([10, 0, 5], [1, 0, 0]), face([-10, 0, 5], [-1, 0, 0])] }), { d: 0 }), 1), `let plane = ref_plane("Plane", [0, 0, 5], [1, 0, 0]);`);
  const ref = { ...face([1.2, 2.3, 15], [0, 0, 1], -1), key: "rLid" };
  assert.match(line(run("MIRROR", ctx({ src: p.src, spots: [ref] }), { about: "face", keep: "one" }), 2), /box\(20, y, 10\)\.mirror\(lid\.p, lid\.n\)/);
  assert.throws(() => run("PRESSPULL", ctx({ spots: [ref] })), /reference/);
});

test("on a part that mates turned, tools write where it was made", () => {
  // A quarter turn about z, then moved.
  const at: Stood = { lin: [[0, -1, 0], [1, 0, 0], [0, 0, 1]], at: [100, 0, 0] }, w = within(at)!;
  assert.deepEqual([w.p([100, 5, 0]), w.n([0, 1, 0])], [[5, 0, 0], [1, 0, 0]]);
  assert.equal(within({ lin: [[1, 0, 0], [0, 1, 0], [0, 0, 1]], at: [0, 0, 0] }), null);
  const c = ctx({ sel: [1], made: (i) => (i === 1 ? { box: BOXES[1], in: w } : null) });
  assert.match(line(run("MOVE", c, { x: 0, y: 10 }), 2), /\.move\(50, 0, 0\)/);
  assert.match(line(run("COPY", c, { x: 1 }), 3), /cylinder\(5, 10\)\.move\(40, 0, 0\)\.rotate\(0, 0, 90\)\.move\(101, 0, 0\)/);
  // Checked by the core too: `TOOLS=dir`, then `cargo test --test shaping`.
  const out = process.env.TOOLS;
  if (out) { mkdirSync(out, { recursive: true }); for (const [n, s] of built) writeFileSync(`${out}/${n}.rhai`, s); }
});
