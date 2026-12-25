import assert from "node:assert/strict";
import { test } from "node:test";
import * as G from "../draft/geom.ts";
import type { P } from "../draft/geom.ts";
import { COMMANDS, fits, dimension, resolve, suggest } from "./commands.ts";
import { edgeAt, edges, take } from "./edges.ts";
import { Sketcher } from "./engine.ts";
import { geo, measures, where, type Doc, type Rule, type Solved, type Solver } from "./model.ts";
import { fresh, put, spot, statement, uses, type Where } from "./place.ts";

const NONE = { shape: [], area: 0, open: [] };
/** Leaves everything where it is. */
const still: Solver = {
  solve: async (d) => ({ geos: d.geos, ok: true, free: 0, states: d.geos.map(() => "free" as const), points: d.geos.map((g) => g.pts.map(() => false)), repeats: [], clashes: [], sizes: d.rules.map(() => 7), areas: NONE }),
  drag: async (d) => ({ geos: d.geos, areas: NONE }),
  value: async (t, params) => { const w = params.find((p) => p.includes(`let ${t} `)); if (t === "w" || w) return 40; if (/^[\d\s*/+.-]+$/.test(t)) return Function(`return ${t}`)() as number; if (t === "w / 2") return 20; throw new Error(`nothing is called ${t} here`); },
};
/** The core itself, when a copy of it is listening: TESSEL_PORT=5298 node --test … */
const port = process.env.TESSEL_PORT, ask = async (d: object) => { const r = await fetch(`http://127.0.0.1:${port}/api/call/sketch`, { method: "POST", body: JSON.stringify(d) }); if (!r.ok) throw new Error(await r.text()); return r.json(); };
const core: Solver = { solve: (d) => ask({ do: "solve", geos: d.geos, rules: d.rules }), drag: (d, pulls) => ask({ do: "drag", geos: d.geos, rules: d.rules, pulls }), value: (text, params) => ask({ do: "value", before: params.join("\n"), text }) };
const real = { skip: port ? false : "needs TESSEL_PORT" };

const run = async (E: Sketcher, s: string) => { for (const t of s.split(" ")) { await E.type(t === ";" ? "" : t); await E.ready; } return E; };
const make = (s: string, solver = still) => run(new Sketcher(solver), s);
const click = async (E: Sketcher, p: P, tol = 0.5) => { E.click(E.aim(p, tol, 1), E.hit(p, tol, (h) => E.ask?.k !== "pick" || E.fits(h))); await E.ready; };
const words = (E: Sketcher) => E.doc.rules.map((_, i) => E.words(i));

test("short names are unique and reach their command", () => {
  const all = Object.entries(COMMANDS).flatMap(([n, c]) => [n, ...c.short]);
  assert.equal(new Set(all).size, all.length);
  assert.equal(resolve("tr"), "TRIM");
  assert.equal(suggest("rec")[0].id, "RECTANGLE");
});
test("lines run on from each other and close", async () => {
  const E = await make("L 0,0 30,0 @0,20 C");
  assert.equal(E.doc.geos.length, 3);
  assert.equal(E.ask, null);
  assert.deepEqual(words(E), ["coincident(line1.end, line2.start)", "coincident(line2.end, line3.start)", "coincident(line3.end, line1.start)"]);
});
test("the pointer suggests level, upright, ends, middles and curves", async () => {
  const E = await make("L");
  E.click(E.aim([0.2, 0.1], 0.5, 1));
  const a = E.aim([20, 0.3], 0.5, 1);
  assert.deepEqual([a.p, a.says], [[20, 0], ["Horizontal"]]);
  E.click(a); await E.ready;
  assert.deepEqual(words(E), ["coincident(line1.start, origin)", "horizontal(line1)"]);
  // Back at the first end: caught, and the line ends there.
  assert.equal(E.aim([0.2, 0.2], 0.5, 1).ref, "origin");
  E.cancel(); E.start("LINE");
  assert.deepEqual(E.aim([10.1, 0.2], 0.5, 1).hints, [{ ask: "midpoint", on: ["$", "line1"] }]);
  assert.deepEqual(E.aim([5, 0.2], 0.5, 1).hints, [{ ask: "on", on: ["$", "line1"] }]);
  // Square to a line passed over.
  await run(E, ";"); E.sel.clear();
  E.doc = { ...E.doc, geos: [...E.doc.geos, geo("tilt", "line", [[0, 30], [20, 40]])] };
  E.start("LINE"); E.click(E.aim([10, 35.2], 0.2, 1)); E.aim([15, 37.55], 0.3, 1);
  E.aim([5, 32.5], 0.3, 1);
  assert.ok(E.aim([5, 45.1], 0.5, 1).says.includes("Perpendicular"));
  E.modes.auto = false;
});
test("typed sizes become dimensions", async () => {
  const E = await make("REC 0,0 40,w");
  assert.deepEqual(words(E).slice(-2), ["length(line1, 40)", "length(line2, w)"]);
  assert.deepEqual(E.doc.geos.map((g) => g.pts[0]), [[0, 0], [40, 0], [40, 40], [0, 40]]);
  await run(E, "C 10,10 3");
  assert.equal(words(E).at(-1), "radius(circle1, 3)");
  await run(E, "C 10,10 D 8");
  assert.equal(E.doc.geos.at(-1)!.r, 4);
  await run(E, "SL 0,-30 @20,0 5");
  assert.equal(E.doc.geos.length, 10);
});
test("a second corner typed with @ goes where it says, wherever the pointer is", async () => {
  const E = await make("REC 10,30"); E.aim([-90, -90], 0.5, 1);
  await run(E, "@50,20");
  assert.deepEqual(E.doc.geos.map((g) => g.pts[0]), [[10, 30], [60, 30], [60, 50], [10, 50]]);
});

test("a new name with a value becomes a size of the part", async () => {
  const E = await make("L 0,0 30,0 ;");
  E.doc.rules.push({ ask: "length", on: ["line1"], sizes: [{ v: 30, text: "" }], at: null });
  assert.equal(await E.setSize(E.doc.rules.length - 1, "wall = 40"), true);
  assert.deepEqual(E.doc.params, ['let wall = param("wall", 40.0, 10.0, 120.0);']);
  assert.equal(E.doc.rules.at(-1)!.sizes[0].text, "wall");
  assert.equal(await E.setSize(E.doc.rules.length - 1, "nonsense + 1"), false);
  assert.match(E.log.at(-1)!.text, /nonsense/);
  await E.setSize(E.doc.rules.length - 1, "");
  assert.ok(measures(E.doc.rules.at(-1)!));
});
test("undo, redo, Enter and Escape", async () => {
  const E = await make("C 0,0 5");
  E.enter(); assert.equal(E.name, "CIRCLE");
  E.cancel(); assert.equal(E.ask, null);
  E.sel.add("circle1"); E.cancel(); assert.equal(E.sel.size, 0);
  E.undo(); await E.ready; assert.equal(E.doc.geos.length, 0);
  E.redo(); await E.ready; assert.equal(E.doc.geos.length, 1);
  E.sel.add("circle1"); E.erase(); await E.ready;
  assert.equal(E.doc.rules.length + E.doc.geos.length, 0);
});
test("a suggested rule that says nothing new goes without a word", async () => {
  const picky: Solver = { ...still, solve: async (d) => ({ ...(await still.solve(d)), repeats: d.rules.length > 1 ? [{ rule: 1, with: [0] }] : [] }) };
  const E = await make("", picky), n = E.log.length;
  await E.add([geo("a", "line", [[0, 0], [9, 0]])], [{ ask: "horizontal", on: ["a"], sizes: [], at: null }, { ask: "parallel", on: ["a", "x_axis"], sizes: [], at: null, soft: true }]);
  assert.deepEqual(words(E), ["horizontal(a)"]);
  assert.equal(E.log.length, n);
});
test("what the core refuses is taken back and said", async () => {
  const no: Solver = { ...still, solve: async (d) => { if (d.geos.length > 1) throw new Error("no"); return still.solve(d); } };
  const E = await make("C 0,0 5", no);
  await run(E, "C 9,9 2");
  assert.equal(E.doc.geos.length, 1);
  assert.deepEqual(E.log.at(-1), { kind: "bad", text: "No" });
});

test("trim shortens, splits and turns a circle into an arc", async () => {
  const E = await make("L 0,0 30,0 ; L 10,-5 10,5 ; L 20,-5 20,5 ;");
  E.doc = { ...E.doc, rules: [{ ask: "horizontal", on: ["line1"], sizes: [], at: null }, { ask: "length", on: ["line1"], sizes: [{ v: 30, text: "" }], at: null }] };
  E.start("TRIM"); await click(E, [15, 0.1]);
  assert.deepEqual(E.doc.geos.map((g) => g.pts), [[[0, 0], [10, 0]], [[10, -5], [10, 5]], [[20, -5], [20, 5]], [[20, 0], [30, 0]]]);
  assert.deepEqual(words(E), ["horizontal(line1)", "on(line1.end, line2)", "on(line4.start, line3)", "collinear(line1, line4)"]);
  await click(E, [2, 0]);
  assert.equal(E.doc.geos.length, 3);
  E.cancel();
  const c = await make("C 0,0 5 L -9,0 9,0 ;");
  c.start("TRIM"); await click(c, [0, 5]);
  const g = c.doc.geos[0];
  assert.equal(g.kind, "arc");
  assert.ok(G.same(g.pts[1], [-5, 0], 1e-9) && G.same(g.pts[2], [5, 0], 1e-9));
  assert.equal(words(c).filter((w) => w.startsWith("on(")).length, 2);
});
test("extend reaches the next curve", async () => {
  const E = await make("L 0,0 10,0 ; L 20,-5 20,5 ;");
  E.start("EXTEND"); await click(E, [9, 0]);
  assert.deepEqual(E.doc.geos[0].pts, [[0, 0], [20, 0]]);
  assert.equal(words(E).at(-1), "on(line1.end, line2)");
});
test("offset follows the whole outline and keeps its corners", async () => {
  const E = await make("REC 0,0 40,20");
  await E.change({ rules: E.doc.rules.slice(0, 8) });
  E.start("OFFSET"); await click(E, [20, 0]); E.aim([20, 5], 0.5, 1); await run(E, "2");
  const made = E.doc.geos.slice(4);
  assert.deepEqual(made.map((g) => g.pts[0].map((v) => +v.toFixed(6))).sort(), [[2, 18], [2, 2], [38, 18], [38, 2]]);
  assert.equal(words(E).filter((w) => w.startsWith("offset(")).length, 4);
});
test("a corner is rounded and stays joined", async () => {
  const E = await make("L 0,0 30,0 30,20 ; F");
  await click(E, [20, 0]); await click(E, [30, 10]); await run(E, "4");
  const a = E.doc.geos.find((g) => g.kind === "arc")!;
  assert.ok(G.same(a.pts[0], [26, 4], 1e-9));
  assert.equal(words(E).filter((w) => w.startsWith("tangent")).length, 2);
  assert.ok(!words(E).includes("coincident(line1.end, line2.start)"));
});
test("mirror and patterns stay tied to what they copy", async () => {
  const E = await make("C 10,5 2");
  E.sel = new Set(["circle1"]); E.start("MIRROR"); await run(E, "Y");
  assert.deepEqual(E.doc.geos[1].pts[0].map((v) => +v.toFixed(9)), [-10, 5]);
  assert.equal(words(E).at(-1), "symmetric(circle2, circle1, y_axis)");
  E.sel = new Set(["circle1"]); E.start("ROW"); await run(E, "3"); E.aim([20, 5], 0.5, 1); await run(E, "w,0");
  assert.deepEqual(words(E).slice(-2), ["shifted(circle3, circle1, 1 * w, 0)", "shifted(circle4, circle1, 2 * w, 0)"]);
  E.sel = new Set(["circle1"]); E.start("AROUND"); await run(E, "7 0,0");
  assert.equal(E.doc.geos.length, 11);
  assert.match(words(E).at(-1)!, /^turned\(circle10, circle1, point1, 6 \* 360\.0 \/ 7\)$/);
});
test("rules take what fits them", () => {
  const d: Doc = { params: [], rules: [], geos: [geo("a", "line", [[0, 0], [9, 0]]), geo("b", "line", [[0, 4], [9, 5]]), geo("c", "circle", [[3, 3]], 1), geo("p", "point", [[5, 5]])] };
  const w = (ask: string, ...on: string[]) => fits(ask, on, d)?.map((r: Rule) => `${r.ask}(${r.on})`) ?? null;
  assert.deepEqual(w("horizontal", "a", "b"), ["horizontal(a)", "horizontal(b)"]);
  assert.deepEqual(w("coincident", "c", "a.end"), ["on(a.end,c)"]);
  assert.deepEqual(w("symmetric", "a", "b.start", "b.end"), ["symmetric(b.start,b.end,a)"]);
  assert.equal(w("tangent", "a", "b"), null);
  assert.equal(w("parallel", "a", "c"), null);
  assert.equal(w("midpoint", "a", "p")![0], "midpoint(p,a)");
});
test("rules and sizes hold on to the origin and the axes", real, async () => {
  const E = await make("REC 10,30 @50,20", core);
  await run(E, "COINCIDENT"); await click(E, [10, 30]); await click(E, [0.1, 0.1]);
  assert.equal(words(E).at(-1), "coincident(line1.start, origin)");
  assert.equal(settled(E), 0);
  E.undo(); await E.ready; E.cancel();
  await run(E, "DIM"); await click(E, [30, 0.1]); await click(E, [35, 30]); await click(E, [40, 15]);
  for (let i = 0; i < 200 && E.editing === null; i++) await new Promise((r) => setTimeout(r, 10)); // it measures first
  assert.equal(words(E).at(-1), "distance(x_axis, line1, 30)");
  assert.equal(settled(E), 1);
});

test("a dimension measures what was picked", () => {
  const d: Doc = { params: [], rules: [], geos: [geo("a", "line", [[0, 0], [30, 10]]), geo("b", "line", [[0, 0], [0, 20]]), geo("c", "circle", [[50, 0]], 4), geo("e", "line", [[30, 0], [30, 9]])] };
  const w = (a: string, b: string | null, at: P) => { const r = dimension(d, a, b, at); return r && `${r.ask}(${r.on})`; };
  assert.equal(w("a", null, [15, -9]), "distance_x(a.start,a.end)");
  assert.equal(w("a", null, [40, 5]), "distance_y(a.start,a.end)");
  assert.equal(w("a", null, [15, 7]), "length(a)");
  assert.equal(w("a", "b", [5, 9]), "angle(a,b)");
  assert.equal(w("b", "e", [5, 9]), "distance(b,e)");
  assert.equal(w("c", null, [60, 9]), "diameter(c)");
  assert.equal(w("a", "c", [60, 9]), "distance(c.centre,a)");
});

test("edges of the part become lines, circles and arcs", () => {
  const seg: number[] = [], ring = (n: number, a: number, b: number, c: P, r: number, z: number) => { for (let i = 0; i < n; i++) for (const k of [i, i + 1]) { const t = a + ((b - a) * k) / n; seg.push(c[0] + r * Math.cos(t), c[1] + r * Math.sin(t), z); } };
  seg.push(0, 0, 5, 40, 0, 5, 0, 0, 0, 40, 0, 0);
  ring(48, 0, G.TAU, [20, 20], 6, 5); ring(12, 0, Math.PI / 2, [80, 0], 10, 5);
  const l = edges(new Float32Array(seg), { at: [0, 0, 5], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] });
  assert.equal(l.length, 3);
  assert.ok(l.every((e) => e.on));
  let n = 0; const made = l.map((e) => take(e, (k) => k + ++n).geo);
  assert.deepEqual(made.map((g) => g.kind).sort(), ["arc", "circle", "line"]);
  const c = made.find((g) => g.kind === "circle")!, a = made.find((g) => g.kind === "arc")!;
  assert.deepEqual([c.pts[0], c.r], [[20, 20], 6]);
  assert.ok(G.same(a.pts[1], [90, 0], 1e-3) && G.same(a.pts[2], [80, 10], 1e-3));
  assert.equal(edgeAt(l, [10, 0.3], 1)!.pts.length, 2);
  assert.equal(edgeAt(l, [10, 9], 1), undefined);
});

const SRC = `let wide = param("wide", 40.0, 10.0, 90.0);
part("plate", box(wide, 30, 5));
let late = 3;
part("pin", cylinder(4, 20));
`;
const W: Where = { name: "sketch1", call: null, plane: '"top"', part: null };
const got = (r: ReturnType<typeof put>) => { assert.ok("src" in r, JSON.stringify(r)); return r.src; };
test("a sketch goes into the script where what it needs exists", () => {
  const names = ["plate", "pin"], x = { shape: "extrude", amount: "5" } as const;
  assert.equal(got(put(SRC, names, W, "sketch([])", [], { ...x, as: "new", part: 0 })), `${SRC}let sketch1 = sketch([]);\npart("body", sketch1.extrude(5), "#8fc79a");\n`);
  // Cut from the first part: in front of it, unless it needs something that comes later.
  assert.equal(got(put(SRC, names, W, "sketch([length(wide)])", [], { ...x, as: "cut", part: 0 })), SRC.replace('part("plate", box(wide, 30, 5));', 'let sketch1 = sketch([length(wide)]);\npart("plate", box(wide, 30, 5) - sketch1.extrude(-5));'));
  assert.equal(got(put(SRC, names, W, "sketch([length(late)])", [], { ...x, as: "cut", part: 0 })), `${SRC}let sketch1 = sketch([length(late)]);\nredo("plate", 1, made("plate", 1) - sketch1.extrude(-5));\n`);
  assert.match(got(put("box(1, 2, 3) + sphere(4)", ["Model"], W, "sketch([])", ["let a = 1;"], { ...x, as: "cut", part: 0, through: 50 })), /^let a = 1;\nlet sketch1 = sketch\(\[\]\);\n\(box\(1, 2, 3\) \+ sphere\(4\)\) - \(sketch1\.extrude\(50\) \+ sketch1\.extrude\(-50\)\)$/);
  // A note stays with the line it is about.
  assert.equal(got(put("let a = box(1, 2, 3);\n// The middle.\n// Printed flat.\na - sphere(1)\n", ["Model"], W, "sketch([])", [], { shape: "none" })), "let a = box(1, 2, 3);\nlet sketch1 = sketch([]);\n// The middle.\n// Printed flat.\na - sphere(1)\n");
  assert.match(got(put("// Flat.\npart(\"x\", box(1, 2, 3));\n", ["x"], W, "sketch([])", [], { ...x, as: "cut", part: 0 })), /^let sketch1 = sketch\(\[\]\);\n\/\/ Flat\.\npart/);
  assert.match(got(put(SRC, names, W, "sketch([])", [], { shape: "revolve", amount: "360", as: "new", part: 0 })), /sketch1\.revolve\(\), /);
  assert.equal(spot(SRC, names, { ...W, part: 1 }), SRC.indexOf('part("pin"'));
  assert.equal(fresh("let sketch1 = 2;"), "sketch2");
  assert.deepEqual(uses('line("a", [wide, 0]) + x.y(b) // no'), ["wide", "x", "b"]);
});
test("a changed sketch goes back where it was", () => {
  const src = 'let a = 1;\nlet s = sketch([ ]); // mine\npart("x", s.extrude(2));\n', w: Where = { ...W, name: "s", call: "sketch([ ])" };
  assert.equal(got(put(src, ["x"], w, "sketch([1])", ["let b = 2;"], { shape: "none" })), 'let a = 1;\nlet b = 2;\nlet s = sketch([1]); // mine\npart("x", s.extrude(2));\n');
  assert.ok("why" in put("nothing", [], w, "sketch([1])", [], { shape: "none" }));
  assert.equal(statement(src, src.indexOf("sketch(")), 11);
});

// ---- With the core at work ----

const settled = (E: Sketcher) => { const s = E.solved as Solved; assert.ok(s.ok, E.log.at(-1)?.text); return s.free; };
test("a rectangle from its centre keeps its centre", real, async () => {
  const E = await make("REC Centre 0,0 40,20", core);
  const c = E.doc.geos.filter((g) => !g.guide).map((g) => g.pts[0]);
  assert.deepEqual(c.map((p) => p.map((v) => Math.abs(+v.toFixed(6)))), [[20, 10], [20, 10], [20, 10], [20, 10]]);
  assert.equal(E.areas.area.toFixed(3), "800.000");
  assert.equal(settled(E), 2);
});
test("every drawing command makes a sound sketch", real, async () => {
  for (const [s, free, area] of [["REC 0,0 40,20", 2, 800], ["SL 0,0 @20,0 5", 4, 200 + 25 * Math.PI], ["POL 6 5,5 10", 3, 150 * Math.sqrt(3)], ["C 3,3 5", 2, 25 * Math.PI], ["EL 0,0 10,0 4", 5, 40 * Math.PI], ["A 0,0 20,0 10", 4, 0]] as const) {
    const E = await make(s, core);
    E.cancel();
    // Placed by typing, so nothing holds it down but what the command says.
    assert.equal(settled(E), free, `${s}: ${words(E).join(" ")}`);
    assert.ok(Math.abs(E.areas.area - area) <= area * 0.01, `${s}: ${E.areas.area}`);
  }
});
test("offset of a rounded outline has one size", real, async () => {
  const E = await make("L 0,0 40,0 40,30 0,30 C F", core);
  for (const [a, b] of [[[20, 0], [40, 15]], [[40, 15], [20, 30]], [[20, 30], [0, 15]], [[0, 15], [20, 0]]] as [P, P][]) { if (!E.ask) E.start("FILLET"); await click(E, a); await click(E, b); await run(E, "5"); }
  const was = settled(E);
  E.start("OFFSET"); await click(E, [20, 0]); E.aim([20, -4], 0.5, 1); await run(E, "2");
  assert.equal(settled(E), was, words(E).join(" "));
  assert.equal(E.doc.geos.length, 16);
  const i = E.doc.rules.findIndex((r) => r.ask === "offset");
  assert.equal(E.doc.rules.filter((r) => r.ask === "offset").length, 1);
  await E.setSize(i, "3"); settled(E);
  // Nothing holds the outline down, so both may move; what is between them is the size.
  const y = (n: string) => where(E.doc, n)![1], new1 = E.doc.rules[i].on[0];
  assert.ok(Math.abs(y("line1.start") - y(`${new1}.start`) - 3) < 1e-6);
});
test("trim, mirror and copies hold together", real, async () => {
  const E = await make("REC 0,0 40,20 C 40,10 6", core);
  E.start("TRIM"); await click(E, [40, 10]); await click(E, [46, 10]); E.cancel();
  settled(E);
  assert.equal(E.areas.open.length, 0);
  assert.ok(Math.abs(E.areas.area - (800 - 18 * Math.PI)) < 0.5, String(E.areas.area));
  E.sel = new Set(E.doc.geos.map((g) => g.id)); E.start("MIRROR"); await run(E, "X"); settled(E);
  const R = await make("C 20,0 3 AR", core);
  await click(R, [23, 0]); await run(R, "; 4 @0,9"); settled(R);
  assert.deepEqual(R.doc.geos.map((g) => +g.pts[0][1].toFixed(6)), [0, 9, 18, 27]);
});
test("a size too many only measures, and a clash names its rules", real, async () => {
  const E = await make("REC 0,0 40,20", core);
  await E.dimension({ ask: "length", on: ["line3"], sizes: [], at: null });
  assert.ok(measures(E.doc.rules.at(-1)!));
  assert.match(E.log.at(-1)!.text, /only shows/);
  await E.setSize(E.doc.rules.length - 1, "50");
  assert.equal(E.solved!.ok, false);
  assert.match(E.log.at(-1)!.text, /length\(line3, 50\)/);
  E.undo(); await E.ready; settled(E);
});
test("dragging joins what it is let go on", real, async () => {
  const E = await make("L 0,0 30,0 ; L 50,20 80,30 ;", core);
  E.hold(E.hit([50, 20], 1)!); E.pull([40, 5]); E.pull([30.2, 0.1]); await E.drop(0.5);
  assert.equal(words(E).at(-1), "coincident(line2.start, line1.end)");
  assert.ok(G.same(where(E.doc, "line2.start")!, where(E.doc, "line1.end")!, 1e-6));
  E.undo(); await E.ready;
  assert.deepEqual(where(E.doc, "line2.start"), [50, 20]);
});

test("several lines of the part at once each get a name of their own", async () => {
  const side = (a: P, b: P) => ({ pts: [a, b], shut: false, on: true }), box = [side([0, 0], [9, 0]), side([9, 0], [9, 5]), side([9, 5], [0, 5]), side([0, 5], [0, 0])];
  const E = new Sketcher(still);
  E.cuts = [...box, box[0]];
  await run(E, "INTERSECT");
  assert.deepEqual(E.doc.geos.map((g) => g.id), ["line1", "line2", "line3", "line4"]);
  assert.equal(E.doc.rules.length, 4);
  // Once more brings nothing twice.
  await run(E, "INTERSECT");
  assert.equal(E.doc.geos.length, 4);
});
