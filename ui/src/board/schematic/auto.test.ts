import assert from "node:assert/strict";
import { test } from "node:test";
import type { Design } from "../types.ts";
import { arrange, relay } from "./auto.ts";
import { addParts, carry, newPart, none, shift } from "./edit.ts";
import { sceneOf } from "./paint.ts";
import { body, Book, type Box, ends, grow, isGround, isSupply, labelBox, meets, whole } from "./symbols.ts";
import { BOARD, design, many, part, SYMBOLS } from "./samples.test-data.ts";
import { agree, faults, tags } from "./wiring.ts";

const book = new Book(SYMBOLS), at = (d: Design, n: string) => d.parts.find((p) => p.name === n)!;
function check(d: Design, r: Design) {
  assert.deepEqual(r.nets, d.nets, "the nets stay as they were"); assert.deepEqual(faults(r, book), []); assert.ok(r.parts.every((p) => p.symbol)); assert.equal(agree(r, book), r);
  const l = r.parts.map((p) => ({ n: p.name, b: whole(book, p) })); for (let i = 0; i < l.length; i++) for (let k = i + 1; k < l.length; k++) assert.ok(!meets(l[i].b, l[k].b, -0.01), `${l[i].n} is on ${l[k].n}`);
  const signs = r.sheets[0].labels.map((x) => ({ x, b: labelBox(x) })); for (const s of signs) for (const p of l) assert.ok(!meets(grow(s.b, -0.3), p.b, 0), `${s.x.text} is on ${p.n}`); for (let i = 0; i < signs.length; i++) for (let k = i + 1; k < signs.length; k++) assert.ok(!meets(signs[i].b, signs[k].b, -0.05), `${signs[i].x.text} is on ${signs[k].x.text}`);
  // No wire runs through a part.
  for (const w of r.sheets[0].wires) for (let i = 1; i < w.path.length; i++) for (const p of r.parts) { const b = grow(body(book, p), -0.2), s: Box = [Math.min(w.path[i - 1][0], w.path[i][0]), Math.min(w.path[i - 1][1], w.path[i][1]), Math.max(w.path[i - 1][0], w.path[i][0]), Math.max(w.path[i - 1][1], w.path[i][1])]; assert.ok(!meets(s, b), `${w.net} runs through ${p.name}`); }
}
test("a circuit without places is laid out: nets kept, nothing on top of anything", () => check(BOARD(), arrange(BOARD(), book)));
test("supplies point up and ground hangs down", () => {
  const r = arrange(BOARD(), book), l = r.sheets[0].labels.filter((x) => isGround(x.text) || isSupply(x.text)); assert.ok(l.length > 15); assert.deepEqual(l.filter((x) => x.turn !== 0).map((x) => x.text), []);
  for (const p of r.parts.filter((x) => x.kind === "capacitor" && x.name !== "C4")) { const e = ends(book, p), g = e.find((x) => r.nets.find((n) => n.name === "GND")!.pins.some((q) => q.part === p.id && q.pin === x.pin))!; assert.ok(e.every((x) => x.at[1] >= g.at[1]), `${p.name} stands with ground below`); }
});
test("signals run from left to right", () => { const r = arrange(BOARD(), book), x = ["J2", "C4", "U3", "U2", "R2", "Q1"].map((n) => at(r, n).symbol!.at[0]); assert.deepEqual(x, [...x].sort((a, b) => a - b)); });
test("nearly every net between parts is drawn with wires", () => { const r = arrange(BOARD(), book); assert.deepEqual(tags(r, book, 0).filter((t) => !t.along), []); });
test("the same circuit is always laid out the same way", () => assert.deepEqual(arrange(BOARD(), book), arrange(BOARD(), book)));
test("a design with every part placed comes back as it is", () => { const r = arrange(BOARD(), book); assert.equal(arrange(r, book), r); });
test("what the agent adds is laid out beside what is there, which stays put", () => {
  const r = arrange(BOARD(), book), more: Design = { ...r, parts: [...r.parts, part(50, "R9", "resistor"), part(51, "D9", "led")], nets: [...r.nets.map((n) => (n.name === "AMP" ? { ...n, pins: [...n.pins, { part: 50, pin: "1" }] } : n)), { name: "N77", class: "", pins: [{ part: 50, pin: "2" }, { part: 51, pin: "2" }] }] }, x = arrange(more, book);
  check(more, x); for (const p of r.parts) assert.deepEqual(at(x, p.name).symbol, p.symbol); assert.equal(relay(x, book, 0).parts.length, 18);
});
test("parts only for the simulator, parts of no kind and parts with no nets are no trouble", () => {
  const d = design([part(1, "V1", "sim_source"), part(2, "X1", "what_is_this"), part(3, "R1", "resistor")], { A: "V1.1 X1.3" }), r = arrange(d, new Book(SYMBOLS).with(d)); assert.equal(at(r, "V1").symbol, null); assert.ok(at(r, "X1").symbol && at(r, "R1").symbol); assert.deepEqual(r.nets, d.nets);
});
test("many parts: laid out, and edited without waiting", () => {
  const d = many(500), time = <T,>(f: () => T): [T, number] => { f(); const t = performance.now(), r = f(); return [r, performance.now() - t]; }, [r, ms] = time(() => arrange(d, book)); check(d, r);
  const id = r.parts[250].id, [, step] = time(() => carry(r, book, 0, none({ parts: new Set([id]) }), shift([2.54, 5.08]))), [, look] = time(() => sceneOf(r, book, 0)), [, again] = time(() => agree(r, book)), [, put] = time(() => addParts(r, book, 0, [newPart(r, book, "resistor", "", "", { sheet: 0, at: [-100, 0], turn: 0, mirror: false })]));
  console.log(`500 parts, ${r.sheets[0].wires.length} wires: layout ${ms.toFixed(0)} ms, moving a part ${step.toFixed(1)} ms, what follows ${look.toFixed(1)} ms, reading ${again.toFixed(1)} ms, placing ${put.toFixed(1)} ms`); assert.ok(ms < 3000 && step < 120 && look < 80 && put < 120);
});
