import assert from "node:assert/strict";
import { test } from "node:test";
import type { P } from "../types.ts";
import { length, same, straight } from "./geom.ts";
import { anchors, begin, corner, finish, fix, free, hop, lead, slide, walk, type Route } from "./route.ts";
import { apart, catches, links, World } from "./world.ts";
import { design, part, shapes, track } from "./sample.test-data.ts";

const parts = [part(1, "R1", "0603", [0, 0]), part(2, "R2", "0603", [10, 4]), part(3, "U1", "SOIC-8", [5, 1])], nets = { A: ["R1.2", "R2.1"], B: ["U1.1", "U1.8"] };
const d = design(parts, nets), w = new World(d, shapes), all45 = (p: P[]) => p.every((q, i) => !i || straight(p[i - 1], q, 1e-3));
const start = (world = w, at: P = [0.9, 0.1]) => begin(world.design, catches(world, at, 0.3, null, 3), 0, null) as Route;

test("a route starts on a pad of a net and says why it cannot elsewhere", () => {
  const r = start(); assert.equal(r.net, "A"); assert.deepEqual(r.at, [0.8, 0]); assert.equal(r.width, 0.2);
  assert.equal(typeof begin(d, null, 0, null), "string");
  assert.match(begin(d, catches(w, [-0.8, 0], 0.2, null, 3), 0, null) as string, /not joined/);
  const rear = new World(design([part(1, "R1", "0603", [0, 0], 0, true)], { A: ["R1.1"] }), shapes); assert.equal((begin(rear.design, catches(rear, [0.8, 0], 0.2, null, 3), 0, null) as Route).layer, 1);
});
test("a net is never drawn thinner than its class asks", () => {
  const x = { ...d, nets: d.nets.map((n) => ({ ...n, class: "Power" })), rules: { ...d.rules, classes: { Power: { clearance: null, track: 0.5, amps: null, ohms: null } } } }, from = catches(w, [0.9, 0.1], 0.3, null, 3);
  assert.equal((begin(x, from, 0, 0.25) as Route).width, 0.5); assert.equal((begin(x, from, 0, 0.8) as Route).width, 0.8);
});
test("it walks round what is in the way, at 45 degrees, with room to spare", () => {
  const r = start(), p = lead(w, r, [9.2, 4], "round");
  assert.ok(same(p[p.length - 1], [9.2, 4])); assert.ok(all45(p), JSON.stringify(p)); assert.ok(free(w, p, 0.2, 0, "A")); assert.ok(length(p) < 16, `${length(p)} long`);
});
test("or it stops short of it", () => {
  const p = lead(w, start(), [5, 2.9], "stop"), end = p[p.length - 1];
  assert.ok(!same(end, [5, 2.9])); assert.ok(free(w, p, 0.2, 0, "A")); assert.ok(end[0] > 1);
});
test("an end inside someone else's pad is never reached", () => {
  const { path, whole } = walk(w, [0.8, 0], [2.3, 2.905], 0.2, 0, "A"); assert.equal(whole, false); assert.ok(free(w, path, 0.2, 0, "A"));
});
test("a finished route joins its pads and leaves nothing to draw", () => {
  let r = start(); r = fix(r, lead(w, r, [1.8, 0], "round")); r = fix(r, lead(w, r, [9.2, 4], "round"));
  assert.equal(r.runs.length, 1); const done = finish(d, r); assert.equal(done.tracks.length, 1); assert.equal(links(new World(done.design, shapes)).filter((l) => l.net === "A").length, 0);
});
test("a via changes the layer, but not where there is no room", () => {
  let r = start(); r = fix(r, lead(w, r, [1, -1], "round")); const down = hop(w, r, 1); assert.ok(typeof down !== "string"); assert.equal(down.vias.length, 1); assert.equal(down.layer, 1);
  const over = finish(d, fix(down, lead(w, down, [9, -1], "round"))); assert.deepEqual(over.tracks.map((t) => t.layer), [0, 1]); assert.equal(over.vias.length, 1);
  assert.equal(finish(d, down).vias.length, 1);
  assert.equal(typeof hop(w, { ...r, at: [1.4, 2.9] }, 1), "string");
  assert.equal((down.before as Route).layer, 0);
});
test("what is left to join is on the right layer and not already joined", () => {
  const three = [part(1, "R1", "0603", [0, 0]), part(2, "R2", "0603", [5, 0]), part(3, "R3", "0603", [12, 0], 0, true)], x = new World(design(three, { A: ["R1.2", "R2.1", "R3.1"] }, [track("A", [[0.8, 0], [4.2, 0]])]), shapes);
  assert.deepEqual(apart(x, null, "A", [[0.8, 0]], [0.8, 0], 3), [12.8, 0]); assert.equal(apart(x, null, "A", [[0.8, 0]], [0.8, 0], 1), null);
});
test("a track without a net does not stand in its own way", () => {
  const t = track("", [[0, 5], [6, 5]]), x = new World(design([], {}, [t]), shapes), up = slide(t.path, 0, [3, 6], []); assert.equal(free(x, up, 0.2, 0, ""), false); assert.equal(free(x, up, 0.2, 0, "", (i) => i.of === t), true);
});
test("a piece slides sideways and its neighbours follow", () => {
  const p: P[] = [[0, 0], [2, 2], [8, 2], [10, 0]], up = slide(p, 1, [5, 3], []);
  assert.deepEqual(up, [[0, 0], [3, 3], [7, 3], [10, 0]]);
  const one = slide([[0, 0], [10, 0]], 0, [5, 1], []); assert.deepEqual(one, [[0, 0], [1, 1], [9, 1], [10, 0]]);
  const pinned = slide(p, 1, [5, 3], [[2, 2]]); assert.deepEqual(pinned, up);
  assert.deepEqual(slide(p, 1, [5, 1], [[2, 2]]), [[0, 0], [2, 2], [3, 1], [9, 1], [10, 0]]);
  assert.deepEqual(slide([[0, 0], [10, 0]], 0, [5, 6], []), [[0, 0], [10, 0]]);
  for (const y of [1.5, 0.5, -1, -2]) { const q = slide(p, 1, [5, y], []); assert.ok(all45(q), JSON.stringify(q)); assert.deepEqual([q[0], q[q.length - 1]], [[0, 0], [10, 0]]); }
});
test("a corner goes where it is taken and stays at 45 degrees", () => {
  const p = corner([[0, 0], [5, 0], [5, 5]], 1, [6, 1]); assert.ok(all45(p)); assert.ok(p.some((q) => same(q, [6, 1]))); assert.deepEqual([p[0], p[p.length - 1]], [[0, 0], [5, 5]]);
});
test("spots that hold others are known", () => {
  const t = track("A", [[0.8, 0], [6, 0]]), side = track("A", [[3, 0], [3, -4]]), x = new World(design(parts.slice(0, 1), { A: ["R1.2"] }, [t, side]), shapes);
  assert.equal(anchors(x, t).length, 2);
});
test("walking round stays quick on a fine pitch chip", () => {
  const x = new World(design([part(1, "U1", "TSSOP-20", [0, 0]), part(2, "U2", "TSSOP-20", [12, 0]), part(3, "U3", "TSSOP-20", [6, 0], 90)], { A: ["U1.15", "U2.5"] }), shapes), t = performance.now();
  const from = x.pads.find((i) => i.net === "A")!.shape.pts[0], r = begin(x.design, catches(x, from, 0.2, null, 1), 0, null) as Route, to = (x.pads.filter((i) => i.net === "A")[1].of as { at: P }).at, { path, whole } = walk(x, r.at, to, 0.2, 0, "A"), ms = performance.now() - t;
  console.log(`# round a chip: ${ms.toFixed(1)} ms, ${path.length} points, ${length(path).toFixed(1)} mm`); assert.ok(whole); assert.ok(free(x, path, 0.2, 0, "A")); assert.ok(ms < 300);
});
