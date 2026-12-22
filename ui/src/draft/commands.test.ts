import assert from "node:assert/strict";
import { test } from "node:test";
import { COMMANDS, Engine, resolve, suggest } from "./commands.ts";
import * as G from "./geom.ts";

const near = (a: number, b: number, e = 1e-6) => assert.ok(Math.abs(a - b) < e, `${a} is not ${b}`);
const run = (s: string, e = new Engine()) => { e.script(s); return e; };
const pickAt = (e: Engine, x: number, y: number) => e.click([x, y], e.at([x, y], 0.5));

test("short names are unique and reach their command", () => {
  const all = Object.entries(COMMANDS).flatMap(([n, [, , ...a]]) => [n, ...a]);
  assert.equal(new Set(all).size, all.length);
  assert.equal(resolve("tr"), "TRIM");
  assert.equal(resolve("_line"), "LINE");
  assert.equal(suggest("c")[0].name, "CIRCLE");
});

test("typed coordinates: absolute, relative, polar and close", () => {
  const e = run("L 0,0 100,0 @0,50 @100<180 C");
  assert.equal(e.doc.ents.length, 4);
  assert.equal(e.ask, null);
  assert.deepEqual(e.doc.ents.map((x) => x.t === "line" && x.b.map((n) => +n.toFixed(6))), [[100, 0], [100, 50], [0, 50], [0, 0]]);
});

test("a plain distance goes towards the pointer", () => {
  const e = run("L 0,0");
  e.cursor = [0, 10];
  e.script("25 ;");
  const l = e.doc.ents[0];
  assert.deepEqual(l.t === "line" && l.b, [0, 25]);
});

test("Enter repeats, Escape keeps what is drawn, undo and redo work", () => {
  const e = run("C 0,0 5");
  e.enter();
  assert.equal(e.name, "CIRCLE");
  e.script("20,0 D 8");
  assert.equal(e.doc.ents.length, 2);
  assert.equal((e.doc.ents[1] as { r: number }).r, 4);
  run("L 0,0 5,5", e); e.cancel();
  assert.equal(e.doc.ents.length, 3);
  e.type("u"); e.type("u");
  assert.equal(e.doc.ents.length, 1);
  e.type("redo");
  assert.equal(e.doc.ents.length, 2);
});

test("a failed command changes nothing", () => {
  const e = run("REC 0,0 10,10");
  const before = e.doc;
  run("REC 5,5 5,9", e);
  assert.equal(e.doc, before);
  assert.equal(e.log.at(-1)!.kind, "bad");
  assert.equal(e.ask, null);
});

test("select first, or select when asked", () => {
  const e = run("REC 0,0 10,10 M ALL ; 0,0 5,5");
  assert.deepEqual(e.doc.ents[0].t === "pline" && e.doc.ents[0].pts[0], [5, 5]);
  e.sel.clear(); e.sel.add(e.doc.ents[0].id);
  run("CO 0,0 20,0 40,0 ;", e);
  assert.equal(e.doc.ents.length, 3);
});

test("window takes what is inside, crossing what it touches", () => {
  const e = run("C 0,0 2 L -10,0 30,0 ;");
  e.window([-5, -5], [5, 5]);
  assert.equal(e.sel.size, 1);
  e.window([5, 5], [-5, -5]);
  assert.equal(e.sel.size, 2);
});

test("a flange: circles, polar array, trim, fillet and dimension", () => {
  const e = run("C 0,0 40 C 30,0 4 ");
  e.sel.add(e.doc.ents[1].id);
  run("ARP 0,0 6 360", e);
  assert.equal(e.doc.ents.length, 7);
  e.sel.clear();
  run("L -50,-20 50,-20 ; TR", e);
  pickAt(e, 0, -40); // the bottom of the rim
  e.enter();
  const rim = e.doc.ents.find((x) => x.t === "arc")!;
  assert.ok(rim && G.length(rim) < 2 * Math.PI * 40 - 80);
  run("F R 5", e);
  assert.equal(e.vars.fillet, 5);
  e.cancel();
  run("DDI", e);
  pickAt(e, 34, 0);
  e.script("60,20");
  const d = e.doc.ents.at(-1)!;
  assert.ok(d.t === "dim" && d.layer === "Dimensions");
  near(d.t === "dim" ? G.measure(d) : 0, 8);
});

test("fillet two lines and one corner of a rectangle", () => {
  const e = run("L 0,0 20,0 ; L 0,0 0,20 ; F R 4");
  pickAt(e, 15, 0); pickAt(e, 0, 15);
  assert.equal(e.doc.ents.filter((x) => x.t === "arc").length, 1);
  const r = run("REC 0,0 20,20 F R 5");
  pickAt(r, 10, 0); pickAt(r, 20, 10);
  near(G.area(r.doc.ents[0]), 400 - 25 + (Math.PI * 25) / 4);
});

test("stretch moves only the corners inside the crossing window", () => {
  const e = run("REC 0,0 20,10 S");
  e.window([25, 12], [15, -2]);
  e.enter();
  e.script("20,0 30,0");
  near(G.area(e.doc.ents[0]), 300);
});

test("hatch, area, blocks and explode", () => {
  const e = run("REC 0,0 20,20 C 10,10 5 H 1,1 ;");
  const h = e.doc.ents.at(-1)!;
  assert.ok(h.t === "hatch" && h.loops.length === 2);
  run("AA 1,1", e);
  assert.match(e.log.at(-1)!.text, /Area 321/);
  e.type("B"); e.type("Bolt hole"); e.script("ALL ; 10,10");
  assert.equal(e.doc.ents.length, 1);
  e.sel.clear();
  run("I 100,0 2 90", e);
  near(G.bounds(e.doc.ents[1], e.doc.blocks)[2], 120, 0.05);
  e.sel.add(e.doc.ents[1].id);
  run("X", e);
  assert.equal(e.doc.ents.length, 4);
});

test("polyline arcs leave smoothly", () => {
  const e = run("PL 0,0 10,0 A 10,4 L 0,4 C");
  near(G.area(e.doc.ents[0]), 40 + Math.PI * 2);
});

test("locked and hidden layers are left alone", () => {
  const e = run("C 0,0 5");
  e.setLayer("0", { locked: true });
  run("E ALL ;", e);
  assert.equal(e.doc.ents.length, 1);
  e.setLayer("0", { locked: false, on: false });
  assert.equal(e.at([5, 0], 1), undefined);
});

test("snaps find ends, middles, centres, crossings and tangents", () => {
  const e = run("L 0,0 20,0 ; L 10,-5 10,8 ; C 50,0 10 L 0,30");
  const at = (x: number, y: number) => { const s = e.aim([x, y], 1.5, 10); return [s.mark, s.p.map((n) => +n.toFixed(3))]; };
  assert.deepEqual(at(0.5, 0.4), ["Endpoint", [0, 0]]);
  assert.deepEqual(at(10.6, 0.7), ["Intersection", [10, 0]].map((x) => x) as unknown);
  assert.deepEqual(at(50.4, 0.6), ["Center", [50, 0]]);
  assert.deepEqual(at(60.5, 0.5), ["Quadrant", [60, 0]]);
  const c: G.P = [50, 0], b: G.P = [0, 30], w = G.angle(c, b) - Math.acos(10 / G.dist(c, b)), t = G.polar(c, w, 10);
  assert.equal(at(t[0] + 0.2, t[1] + 0.2)[0], "Tangent");
});

test("ortho and polar hold the direction", () => {
  const e = run("L 0,0");
  e.modes = { ...e.modes, osnap: false, ortho: true, polar: false };
  assert.deepEqual(e.aim([30, 4], 1, 10).p, [30, 0]);
  e.modes = { ...e.modes, ortho: false, polar: true };
  const p = e.aim([20, 20.5], 1, 10).p;
  near(p[0], p[1]);
});

test("an agent's script is one step, or nothing", () => {
  const e = run("C 0,0 5");
  const r = e.batch("# a plate\nLA Plate rim\nREC 0,0 60,40\nC 30,20 8\nT 0,45 4 0 Plate, 3 mm thick\nCO C:0,0:70,41 ; 0,0 100,0 ;\nDLI 0,0 60,0 30,-10");
  assert.equal(r.ok, true, r.said);
  assert.equal(e.doc.layer, "Plate rim");
  assert.ok(e.doc.ents.some((x) => x.t === "text" && x.text === "Plate, 3 mm thick"));
  assert.match(e.describe(), /Circle \[Plate rim\] centre 130,20 radius 8/);
  e.undo();
  assert.equal(e.doc.ents.length, 1);
  const doc = e.doc, bad = e.batch("C 0,0 9\nREC 0,0 0,5");
  assert.equal(bad.ok, false);
  assert.match(bad.said, /^Line 2 .*width and height/);
  assert.equal(e.doc, doc);
  assert.match(e.batch("L 0,0 5,5").said, /not finished/);
});

test("an edge that just touches still trims", () => {
  const e = run("C 60,40 25 L 56,64.678 56,68.3 64,68.3 64,64.678 ; TR 60,65 ;");
  const a = e.doc.ents.find((x) => x.t === "arc")!;
  assert.ok(a, e.log.at(-1)!.text);
  near(G.length(a), 2 * Math.PI * 25 - 2 * 25 * Math.asin(4 / 25), 1e-2);
});

test("undo in the middle of a command takes back its last step, never the work before it", () => {
  const e = run("C 0,0 5 L 0,0 10,0 10,10");
  assert.equal(e.doc.ents.length, 3);
  e.undo(); assert.equal(e.doc.ents.length, 2); assert.equal(e.name, "LINE");
  e.undo(); assert.equal(e.doc.ents.length, 1);
  // Nothing left of the line: the next one leaves the command, and only the one after takes the circle.
  e.undo(); assert.equal(e.ask, null); assert.equal(e.doc.ents.length, 1);
  e.undo(); assert.equal(e.doc.ents.length, 0);
});

test("trimming shows first what it will take, and Shift shows what it will add", () => {
  const e = run("L 0,0 100,0 ; L 30,-10 30,10 ; L 70,-10 70,10 ; TR");
  e.aim([50, 0], 1, 1);
  const cut = e.ask!.gone!([50, 0])[0];
  assert.ok(cut.t === "line"); near(Math.min(cut.a[0], cut.b[0]), 30); near(Math.max(cut.a[0], cut.b[0]), 70);
  assert.equal(e.ask!.show!([50, 0]).length, 0);
  e.shifted = true; assert.equal(e.ask!.gone!([50, 0]).length, 0);
  const ring: G.Shape = { t: "circle", c: [0, 0], r: 10 }, bar: G.Shape = { t: "line", a: [-20, 0], b: [20, 0] };
  for (const y of [10, -10]) { const x = G.trimmed(ring, [0, y], [bar])!; assert.ok(x.t === "arc"); near(G.nearest(x, [0, y]).d, 0); near(G.nearest(x, [0, -y]).d, Math.hypot(10, 10)); }
});
