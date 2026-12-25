import assert from "node:assert/strict";
import { test } from "node:test";
import { outlinesOf } from "../sketch/bring.ts";
import { crossing, edges } from "../sketch/edges.ts";
import { fitting, rings, SIZES } from "./sizes.ts";
import { sum } from "./sums.ts";
import { runs, transform, written } from "./svgfile.ts";
import type { Spot } from "./spots.ts";

const S = { width: 60, wall: 2.5 };
test("sums come out right and are written for the script", () => {
  assert.deepEqual(sum("40/3"), { v: 40 / 3, text: null });
  assert.deepEqual(sum("width / 2", S), { v: 30, text: "width / 2" });
  assert.deepEqual(sum("(width - 2*wall)/2", S), { v: 27.5, text: "(width - 2 * wall) / 2" });
  assert.deepEqual(sum("1in + 3"), { v: 28.4, text: null });
  // With inches on show a plain number next to a length is inches, a factor is not.
  assert.deepEqual(sum("2", {}, 25.4), { v: 50.8, text: null });
  assert.equal(sum("1/4", {}, 25.4).v, 6.35);
  assert.deepEqual(sum("width + 1", S, 25.4), { v: 85.4, text: "width + 25.4" });
  assert.deepEqual(sum("width / 2", S, 25.4), { v: 30, text: "width / 2" });
  assert.equal(sum("max(width, 3)", S, 25.4).text, "max(width, 76.2)");
  assert.ok(Math.abs(sum("max(width, 3)", S, 25.4).v - 76.2) < 1e-9);
  assert.equal(sum("10 - (width - 5)", S).v, -45);
  assert.equal(sum("10 - (width - 5)", S).text, "10 - (width - 5)");
  assert.equal(sum("-width", S).text, "-width");
  assert.ok(Math.abs(sum("100 * sin(30)").v - 50) < 1e-9);
  assert.throws(() => sum("heigth", S), /no size called "heigth".*width, wall/);
  assert.throws(() => sum("4 +"), /stops short/);
  assert.throws(() => sum("4 / 0"), /divides by zero/);
  assert.throws(() => sum("(4"), /not closed/);
  assert.throws(() => sum("4 5"), /does not fit/);
  assert.throws(() => sum("constructor", S), /no size/);
});

test("the threads that fit a round face", () => {
  const wall = (r: number, hole: boolean): Spot => { const pts: number[] = []; for (let i = 0; i < 48; i++) { const [a, b] = [i, i + 1].map((k) => (k * Math.PI) / 24), p = (t: number, z: number) => pts.push(r * Math.cos(t), r * Math.sin(t), z); p(a, 0); p(b, 0); p(b, 9); p(a, 0); p(b, 9); p(a, 9); } return { key: "f", kind: "face", part: 0, p: [r, 0, 4], n: [hole ? -1 : 1, 0, 0], pts: new Float32Array(pts), flat: false }; };
  assert.equal(fitting(wall(4, false))!.list[0], "M8");
  assert.equal(fitting(wall(3.4, true))!.list[0], "M8");
  assert.deepEqual(fitting(wall(4.4, false))!.list, []);
  assert.equal(Object.keys(SIZES).length, 27);
  const t = { name: "M6", part: 0, p: [0, 0, 10] as [number, number, number], n: [0, 0, 1] as [number, number, number], d: 6, pitch: 1, depth: 8, hole: true, real: false };
  assert.equal(rings([t]).length, 8 * 36 * 6);
  assert.equal(rings([{ ...t, real: true }]).length, 0);
});

test("SVG paths become plain lines and curves", () => {
  assert.equal(written(runs("M0 0h10v5H0z")), "M0 0L10 0L10 5L0 5Z");
  assert.equal(written(runs("m1,1 2,0 0,2z m5,0 1,1")), "M1 1L3 1L3 3ZM6 1L7 2Z");
  // A half circle from two flags run together, and a move worked in.
  const [r] = runs("M0 0A5 5 0 0110 0", transform("translate(1 2) scale(2)")), end = r.segs.at(-1)!.to;
  assert.deepEqual([r.from, end], [[1, 2], [21, 2]]);
  assert.ok(Math.abs(r.segs[0].to[0] - 11) < 1e-9 && Math.abs(r.segs[0].to[1] + 8) < 1e-9);
  // Curve after curve without a letter, and a smooth one that mirrors the last handle.
  assert.equal(runs("M0 0c1 0 2 1 2 2 0 1 1 2 2 2s2 1 2 2")[0].segs.length, 3);
  assert.throws(() => runs("M0 0 L x"), /cannot be read/);
});

test("a DXF comes into a sketch, and the part is crossed by a plane", () => {
  const dxf = ["0", "SECTION", "2", "ENTITIES", "0", "LWPOLYLINE", "8", "0", "70", "1", "10", "0", "20", "0", "10", "10", "20", "0", "42", "1", "10", "10", "20", "10", "10", "0", "20", "10", "0", "CIRCLE", "8", "0", "10", "5", "20", "5", "40", "2", "0", "ENDSEC", "0", "EOF"].join("\n");
  const { geos } = outlinesOf(dxf, "dxf", (k, used) => `${k}${used.length}`);
  assert.deepEqual(geos.map((g) => g.kind), ["line", "arc", "line", "line", "circle"]);
  // The bulge of 1 is half a circle of radius 5 around (10, 5).
  assert.deepEqual([geos[1].pts[0], geos[1].r], [[10, 5], 5]);
  // One upright triangle pair, crossed halfway up.
  const f = [0, 0, 0, 10, 0, 0, 10, 0, 10, 0, 0, 0, 10, 0, 10, 0, 0, 10], c = f.length / 3, buf = new ArrayBuffer(4 * (1 + 2 + c * 6 + c / 3)), u = new Uint32Array(buf), v = new Float32Array(buf);
  u[0] = 1; u[1] = c; u[2] = 0; v.set(f, 3);
  const plane = { at: [0, 0, 5], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] } as Parameters<typeof edges>[1], l = edges(crossing(buf, plane), plane);
  assert.equal(l.length, 1);
  assert.deepEqual(l[0].pts.map((p) => p[0]).sort((a, b) => a - b).filter((x) => x === 0 || x === 10), [0, 10]);
});
