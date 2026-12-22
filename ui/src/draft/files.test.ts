import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { test } from "node:test";
import { blank, Engine } from "./commands.ts";
import { readDxf, toAci, toSolid, writeDxf, writePdf } from "./files.ts";
import * as G from "./geom.ts";

const near = (a: number, b: number, e = 1e-3) => assert.ok(Math.abs(a - b) < e, `${a} is not ${b}`);
function plate() {
  const e = new Engine();
  e.script("REC F 5 0,0 80,50 C 40,25 10 H 5,25 ; DLI 0,0 80,0 40,-10 EL C 20,25 26,25 3 PL 60,10 70,10 A 70,16 L 60,16 C");
  e.type("T"); e.script("5,60 4 0"); e.type("Plate ±0.1");
  e.type("B"); e.type("Mark"); e.type("L"); e.enter(); e.script("5,60");
  return e;
}
const strip = (s: string) => { const L = s.split("\n"), o: string[] = []; for (let i = 0; i + 1 < L.length; i += 2) if (!L[i + 1].startsWith("TESSEL:")) o.push(L[i], L[i + 1]); return o.join("\n"); };

test("our own DXF comes back exactly", () => {
  const d = plate().doc;
  assert.deepEqual(readDxf(writeDxf(d)).doc, d);
});
test("read as a stranger's DXF it is still the same shape", () => {
  const d = plate().doc, r = readDxf(strip(writeDxf(d)));
  assert.deepEqual(r.skipped, []);
  const a = G.boxOf(d.ents.flatMap((e) => { const b = G.bounds(e, d.blocks); return [[b[0], b[1]], [b[2], b[3]]] as G.P[]; })), b = G.boxOf(r.doc.ents.flatMap((e) => { const x = G.bounds(e, r.doc.blocks); return [[x[0], x[1]], [x[2], x[3]]] as G.P[]; }));
  a.forEach((n, i) => near(n, b[i], 0.6));
  near(G.area(r.doc.ents[0]), G.area(d.ents[0]));
  assert.ok(r.doc.ents.some((e) => e.t === "insert") && r.doc.blocks.Mark.ents.some((e) => e.t === "text" && e.text === "Plate ±0.1"));
});
test("reads modern entities, inches and mirrored arcs", () => {
  const g = (...v: unknown[]) => v.join("\n");
  const src = g(0, "SECTION", 2, "HEADER", 9, "$INSUNITS", 70, 1, 0, "ENDSEC", 0, "SECTION", 2, "ENTITIES",
    0, "LWPOLYLINE", 8, "Cut", 90, 2, 70, 1, 10, 0, 20, 0, 42, 1, 10, 2, 20, 0, 42, 1,
    0, "ARC", 8, 0, 10, 1, 20, 0, 40, 1, 50, 0, 51, 90, 230, -1,
    0, "MTEXT", 8, 0, 10, 0, 20, 0, 40, 1, 71, 7, 1, "{\\fArial|b0;Two}\\Plines",
    0, "SPLINE", 8, 0, 70, 8, 71, 3, 72, 8, 73, 4, 40, 0, 40, 0, 40, 0, 40, 0, 40, 1, 40, 1, 40, 1, 40, 1, 10, 0, 20, 0, 10, 1, 20, 1, 10, 2, 20, 1, 10, 3, 20, 0,
    0, "HATCH", 8, 0, 2, "SOLID", 70, 1, 91, 1, 92, 3, 72, 0, 73, 1, 93, 4, 10, 0, 20, 0, 10, 1, 20, 0, 10, 1, 20, 1, 10, 0, 20, 1,
    0, "WIPEOUT", 8, 0, 0, "ENDSEC", 0, "EOF", "");
  const { doc, skipped } = readDxf(src), [p, a, t, s, h] = doc.ents;
  near(G.area(p), Math.PI * 25.4 ** 2, 0.5);
  assert.ok(a.t === "arc"); near(a.c[0], -25.4); near(a.s, Math.PI / 2); near(a.e, Math.PI);
  assert.ok(t.t === "text" && t.text === "Two\nlines");
  assert.ok(s.t === "pline"); near(s.pts.at(-1)![0], 76.2); near(Math.max(...s.pts.map((q) => q[1])), 0.75 * 25.4, 0.05);
  assert.ok(h.t === "hatch"); near(G.area(h), 25.4 ** 2, 0.01);
  assert.deepEqual(skipped, ["1 WIPEOUT"]);
  assert.equal(doc.layers.some((l) => l.name === "Cut"), true);
});
test("says why a file cannot be read", () => {
  assert.throws(() => readDxf("AC1032\u0000\u0000"), /DWG/);
  assert.throws(() => readDxf("hello\nworld\n"), /DXF/);
});
test("colours keep their AutoCAD numbers", () => { assert.equal(toAci("#ff0000"), 1); assert.equal(toAci("#ffffff"), 7); });
test("plots to scale", () => {
  const { pdf, scale } = writePdf(plate().doc, { paper: "A4", portrait: false, scale: 1, mono: true, title: "Plate" });
  assert.equal(scale, 1);
  assert.ok(pdf.startsWith("%PDF") && !/NaN|undefined/.test(pdf) && [...pdf].every((c) => c.charCodeAt(0) < 256));
  if (process.env.OUT) { writeFileSync(`${process.env.OUT}/plate.pdf`, pdf, "latin1"); writeFileSync(`${process.env.OUT}/plate.dxf`, writeDxf(plate().doc)); const e = plate(); writeFileSync(`${process.env.OUT}/plate.rhai`, toSolid("extrude", e.doc.ents.filter((x) => G.isClosed(x)), 6)); writeFileSync(`${process.env.OUT}/spin.rhai`, toSolid("revolve", [{ ...blank(), id: 1, layer: "0", color: null, ltype: null, lw: null, t: "circle", c: [-20, 5], r: 4 } as unknown as G.Ent], 360, [[0, 0], [0, 10]])); }
  assert.throws(() => writePdf(blank(), { paper: "A4", portrait: false, scale: 0, mono: true, title: "" }), /nothing/);
});
test("a revolve must stay on one side of its axis", () => {
  const e = new Engine(); e.script("C 0,0 5");
  assert.throws(() => toSolid("revolve", e.doc.ents, 360, [[0, 0], [0, 1]]), /crosses/);
});
