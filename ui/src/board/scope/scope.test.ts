import assert from "node:assert/strict";
import { test } from "node:test";
import type { Design, Part } from "../types.ts";
import * as C from "./circuit.ts";
import * as M from "./measure.ts";

const near = (a: number | null | undefined, b: number, by = 1e-3) => assert.ok(a !== null && a !== undefined && Math.abs(a / b - 1) < by, `${a} is not ${b}`);
const at = Array.from({ length: 5001 }, (_, i) => i * 1e-6), sine = at.map((t) => 1 + 2 * Math.sin(2 * Math.PI * 1000 * t));

test("numbers are said with the letter for their size", () => {
  assert.equal(M.eng(0.0047, "A"), "4.7 mA");
  assert.equal(M.eng(-12, "V"), "−12 V");
  assert.equal(M.eng(999.96, "Hz"), "1 kHz");
  assert.equal(M.eng(0, "W"), "0 W");
  assert.equal(M.eng(-3.0103, "dB"), "−3.01 dB");
  assert.equal(M.eng(null, "V"), "–");
});

test("a sine is measured as the book has it", () => {
  const m = M.measure(at, sine)!;
  near(m.high, 3); near(m.low, -1); near(m.mean, 1); near(m.rms, Math.sqrt(3)); near(m.hz, 1000);
  // From a tenth to nine tenths of a sine: 2 asin(0.8) / w.
  near(m.rise, (2 * Math.asin(0.8)) / (2 * Math.PI * 1000));
  const half = M.measure(at, sine, 0, 0.5e-3)!;
  near(half.mean, 1 + 4 / Math.PI); assert.equal(half.hz, null);
  assert.equal(M.measure(at, at.map(() => 5))!.hz, null);
});

test("no peak is lost when a long curve is drawn small", () => {
  const y = at.map(() => 0); y[2501] = 9;
  const p = M.points(at, y, (x) => x * 2e4, 0, 5e-3, 100);
  assert.ok(p.length < 600 && p.some((q) => q[1] === 9));
  assert.deepEqual(M.marks(0, 1, 5), [0, 0.2, 0.4, 0.6000000000000001, 0.8, 1]);
  assert.deepEqual(M.marks(10, 1e4, 6, true), [10, 100, 1000, 10000]);
  assert.deepEqual(M.marks(4, 45, 6, true), [5, 10, 20]);
  assert.deepEqual(M.marks(-190, 0, 4, false, true), [-180, -90, 0]);
});

const part = (id: number, name: string, fields = {}): Part => ({ id, name, kind: "resistor", value: "1k", footprint: "", fields, skip: false, symbol: null, place: null });
const design = (): Design => ({ name: "", parts: [part(1, "R1"), part(2, "R2")], nets: [{ name: "A", class: "", pins: [{ part: 1, pin: "1" }] }, { name: "OUT", class: "", pins: [{ part: 1, pin: "2" }, { part: 2, pin: "1" }] }, { name: "GND", class: "", pins: [{ part: 2, pin: "2" }] }], sheets: [], board: {} as Design["board"], rules: {} as Design["rules"] });

test("a source reads as it was written", () => {
  for (const t of ["1 2 V 5", "1 2 V SIN(0 1 1k 0) AC 1", "3 2 I PULSE(0 5 0 1n 1n 5u 10u)", "1 2 V PWL(0 0 1m 5)", "1 2 R 50", "1 2 V 2 AC 1 90"]) assert.equal(C.writeSource(C.readSource(1, 0, t)!), t);
  assert.equal(C.readSource(1, 0, "1 2 V EXP(0 1 2n 3n)")!.shape, "text");
  assert.equal(C.readSource(1, 0, "1 2 wobble"), null);
  assert.equal(C.saySource(C.readSource(1, 0, "1 2 V SIN(0 1 1k)")!), "1 V sine at 1kHz");
});

test("a source is added, moved and taken away without a trace", () => {
  const d = design(), s = { part: null, index: 0, kind: "V" as const, plus: "1", minus: "2", shape: "steady" as const, v: ["5"], ac: "" };
  const a = C.putSource(d, s, "A", "GND"), got = C.sourcesOf(a)[0];
  assert.equal(a.parts[2].name, "V1"); assert.ok(a.parts[2].skip);
  assert.deepEqual(C.netsOf(a, got), ["A", "GND"]);
  assert.deepEqual(C.netsOf(C.putSource(a, { ...got, v: ["9"] }, "OUT", "GND"), got), ["OUT", "GND"]);
  assert.deepEqual(C.dropSource(a, got), d);
});

test("test points come and go, and do not make an answer old", () => {
  const d = design(), a = C.toggle(C.toggle(d, "v:OUT"), "a:2");
  assert.deepEqual(C.shownOf(a), ["v:OUT", "a:2"]);
  assert.equal(C.essence(a), C.essence(d));
  assert.deepEqual(C.toggle(C.toggle(a, "a:2"), "v:OUT"), d);
  assert.notEqual(C.essence(C.setField(d, [1], "power", "1")), C.essence(d));
});
