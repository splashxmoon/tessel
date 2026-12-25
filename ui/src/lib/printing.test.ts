import assert from "node:assert/strict";
import { test } from "node:test";
import type { PrinterStatus, SliceSettings, SliceSummary } from "./api.ts";
import { cost, freeName, layersFor, needed, older, PLAIN, slotsFor, unusual, without } from "./printing.ts";

const status = (ams: [number, string, string][]) => ({ ams: ams.map(([slot, material, color]) => ({ slot, material, color })) }) as PrinterStatus;

test("each filament gets a slot with its material, the nearest colour, and none twice", () => {
  const s = status([[0, "PLA", "#ff0000"], [1, "PETG", "#00ff00"], [2, "PLA", "#0000ff"], [3, "", ""]]);
  assert.deepEqual(slotsFor(s, [{ kind: "PLA", color: [10, 10, 240] }, { kind: "PLA", color: [0, 0, 255] }]), [2, 0]);
  assert.deepEqual(slotsFor(s, [{ kind: "petg" }, { kind: "ABS" }]), [1, null]);
  assert.deepEqual(slotsFor(status([[0, "PLA-CF", "#000000"]]), [{ kind: "PLA" }]), [null], "filled plastic is another material");
  assert.deepEqual(slotsFor(null, [{ kind: "PLA" }]), [null]);
  assert.deepEqual(slotsFor(status([[4, "PLA", "#fff"]]), [{ kind: "PLA" }, { kind: "PLA" }]), [4, 4], "one spool can feed two");
});

test("taking a filament away moves its parts to the first and renumbers the rest", () => {
  const e = { ...PLAIN, more: ["PETG", "ABS"], tools: { lid: 1, knob: 2, box: 0 } };
  assert.deepEqual(without(e, 1), { ...PLAIN, more: ["ABS"], tools: { knob: 1 } });
  assert.deepEqual(needed(e, ["box", "knob"]), [0, 2]);
  assert.deepEqual(needed({ ...e, more: ["PETG"] }, ["knob"]), [1], "never one that is not there");
});

test("settings kept from before go at the printer's own pace", () => {
  assert.equal(older({ layer: 0.2, speed: 100 }).speed, 0);
  assert.equal(older({ speed: 60 }).speed, 60, "a speed someone chose stays");
  assert.equal(older({ speed: 100, pattern: "lines" }).speed, 100);
  assert.deepEqual(older(undefined), {});
});

test("plastic is priced filament by filament", () => {
  const sum = { grams: 30, tools: [20, 10] } as SliceSummary;
  assert.ok(Math.abs(cost(sum, (i) => [20, 50][i]) - 0.9) < 1e-9);
  assert.ok(Math.abs(cost({ grams: 30, tools: [] as number[] } as SliceSummary, () => 20) - 0.6) < 1e-9);
});

test("names, layers and what is worth saying", () => {
  assert.equal(freeName("PLA", ["PLA", "PLA mine"]), "PLA mine 2");
  assert.equal(freeName("PLA mine", ["PLA mine"]), "PLA mine 2");
  assert.deepEqual(layersFor(0.4), [0.08, 0.32]);
  assert.deepEqual(layersFor(0.6), [0.12, 0.48]);
  assert.deepEqual(unusual({ supports: true, support_style: "tree", raft: 0, brim: true, pattern: "gyroid", adaptive: false, ironing: false } as SliceSettings, { gyroid: "Gyroid" }), ["tree supports", "brim", "gyroid"]);
});
