import assert from "node:assert/strict";
import { test } from "node:test";
import type { Design, P } from "../types.ts";
import { addLabel, addParts, addWire, badName, bring, carry, copy, land, mirrored, newPart, none, paste, quarter, relabel, remove, removeSheet, renameNet, renumber, shift, slide, then, toSheet, transform } from "./edit.ts";
import { Book, ends, facing, isGround, isSupply, put, same, signOf } from "./symbols.ts";
import { design, part, pt, SYMBOLS } from "./samples.test-data.ts";
import { agree, cut, faults, islands, joints, pinsOn, settle, tags, tidy, type Settled } from "./wiring.ts";

const book = new Book(SYMBOLS), ok = (r: Settled) => { assert.equal(r.ask, null); assert.deepEqual(faults(r.design, book), []); return r.design; };
const nets = (d: Design) => { const n = new Map(d.parts.map((p) => [p.id, p.name])); return Object.fromEntries(d.nets.map((x) => [x.name, x.pins.map((p) => `${n.get(p.part)}.${p.pin}`).sort().join(" ")])); };
const wire = (d: Design, ...p: P[]) => ok(addWire(d, book, 0, p));
/** R1 and R2 side by side: pins at -2, 2 and 8, 12. */
const pair = () => design([part(1, "R1", "resistor", [0, 0]), part(2, "R2", "resistor", [10, 0]), part(3, "R3", "resistor", [5, -6], 90)]);

test("a symbol is mirrored, then turned, then moved", () => {
  const s = { sheet: 0, at: [10, 0] as P, turn: 90, mirror: true }; assert.deepEqual(put(s, [2, 1]), [9, -2]); assert.equal(facing(s, 0), 270); assert.equal(facing({ ...s, mirror: false }, 0), 90);
});
test("supplies and grounds are told by their names", () => {
  for (const n of ["GND", "AGND", "GNDA", "VSS", "0V", "GND_PWR", "gnd", "PGND"]) assert.ok(isGround(n), n);
  for (const n of ["VCC", "+5V", "3V3", "+3.3V", "VBUS", "VDD", "AVDD", "+12V", "-12V", "VBAT", "VDD_IO", "5V", "VIN", "+3V3"]) assert.ok(isSupply(n), n);
  for (const n of ["RESET", "OUT", "V1OUT", "VMID", "SDA", "N1", "VOUT_SENSE", "D5", "COM", "VREF", "GNDX1Y"]) assert.equal(signOf(n), "flag", n);
});
test("a wire makes a net, and a second one joins it", () => {
  let d = wire(pair(), pt(2, 0), pt(8, 0)); assert.deepEqual(nets(d), { N1: "R1.2 R2.1" });
  d = wire(d, pt(5, 0), pt(5, -4)); assert.deepEqual(nets(d), { N1: "R1.2 R2.1 R3.2" }); assert.equal(d.sheets[0].wires.length, 3); assert.deepEqual(joints(d.sheets[0], pinsOn(d, book, 0)), [pt(5, 0)]);
});
test("wires that only cross are not joined", () => {
  let d = wire(pair(), pt(2, 0), pt(8, 0)); d = wire(d, pt(5, 3), pt(5, -4)); assert.deepEqual(nets(d), { N1: "R1.2 R2.1", N2: "R3.2" }); assert.equal(joints(d.sheets[0], pinsOn(d, book, 0)).length, 0);
});
test("cutting a wire splits the net, and the larger side keeps the name", () => {
  let d = wire(pair(), pt(2, 0), pt(8, 0)); d = wire(d, pt(5, 0), pt(5, -4)); d = ok(renameNet(d, "N1", "OUT"));
  const i = d.sheets[0].wires.findIndex((w) => w.path.some((p) => same(p, pt(8, 0)))); d = cut(d, book, 0, { wires: new Set([i]) });
  assert.deepEqual(nets(d), { OUT: "R1.2 R3.2" }); assert.deepEqual(faults(d, book), []); assert.equal(d.sheets[0].wires.length, 1);
});
test("two labelled sides both keep the name when the wire between them goes", () => {
  let d = wire(pair(), pt(2, 0), pt(8, 0)); d = ok(addLabel(d, book, 0, "A", pt(3, 0))); d = ok(addLabel(d, book, 0, "A", pt(7, 0)));
  const i = d.sheets[0].wires.findIndex((w) => same(w.path[0], pt(3, 0)) && same(w.path[1], pt(7, 0)) || same(w.path[1], pt(3, 0)) && same(w.path[0], pt(7, 0))); assert.ok(i >= 0);
  d = cut(d, book, 0, { wires: new Set([i]) }); assert.deepEqual(nets(d), { A: "R1.2 R2.1" }); assert.deepEqual(faults(d, book), []);
});
test("taking a label away parts what only the label joined", () => {
  let d = ok(addLabel(pair(), book, 0, "A", pt(2, 0))); d = ok(addLabel(d, book, 0, "A", pt(8, 0))); assert.deepEqual(nets(d), { A: "R1.2 R2.1" });
  d = remove(d, book, 0, none({ labels: new Set([1]) })); assert.deepEqual(nets(d), { A: "R1.2" });
});
test("joining two nets with names of their own asks which stays, a made-up name gives way", () => {
  let d = ok(addLabel(pair(), book, 0, "A", pt(2, 0))); d = ok(addLabel(d, book, 0, "B", pt(8, 0)));
  const r = addWire(d, book, 0, [pt(2, 0), pt(8, 0)]); assert.deepEqual(r.ask?.sort(), ["A", "B"]); assert.equal(r.design.sheets[0].wires.length === 0 || r.ask !== null, true);
  const b = ok(addWire(d, book, 0, [pt(2, 0), pt(8, 0)], ["B"])); assert.deepEqual(nets(b), { B: "R1.2 R2.1" }); assert.ok(b.sheets[0].labels.every((l) => l.text === "B"));
  let e = wire(pair(), pt(2, 0), pt(4, 0)); e = ok(addLabel(e, book, 0, "A", pt(4, 0))); assert.deepEqual(nets(e), { A: "R1.2" });
});
test("renaming reaches the board, and onto a taken name it asks", () => {
  let d = wire(pair(), pt(2, 0), pt(8, 0)); d = { ...d, board: { ...d.board, tracks: [{ net: "N1", layer: 0, width: 0.2, path: [[0, 0], [1, 0]], fixed: false }] } };
  d = ok(renameNet(d, "N1", "OUT")); assert.equal(d.board.tracks[0].net, "OUT"); assert.equal(d.sheets[0].wires[0].net, "OUT");
  d = ok(addLabel(d, book, 0, "IN", pt(-2, 0))); assert.deepEqual(renameNet(d, "OUT", "IN").ask, ["OUT", "IN"]); assert.deepEqual(nets(renameNet(d, "OUT", "IN", ["IN"]).design), { IN: "R1.1 R1.2 R2.1" });
});
test("a label can be made to say something else without the rest of its net", () => {
  let d = ok(addLabel(pair(), book, 0, "GND", pt(2, 0))); d = ok(addLabel(d, book, 0, "GND", pt(8, 0))); d = ok(relabel(d, book, 0, 1, "AGND")); assert.deepEqual(nets(d), { GND: "R1.2", AGND: "R2.1" });
});
test("wires follow a part at right angles and stay in their net", () => {
  let d = wire(pair(), pt(2, 0), pt(8, 0)); d = wire(d, pt(5, 0), pt(5, -4)); const before = nets(d);
  for (const act of [shift(pt(0, 5)), shift(pt(-3, -2)), quarter(pt(0, 0)), mirrored(pt(0, 0)), then(quarter(pt(0, 0)), shift(pt(1, 7)))]) { const m = ok(carry(d, book, 0, none({ parts: new Set([1]) }), act)); assert.deepEqual(nets(m), before); for (const w of m.sheets[0].wires) for (let i = 1; i < w.path.length; i++) assert.ok(w.path[i][0] === w.path[i - 1][0] || w.path[i][1] === w.path[i - 1][1]); assert.ok(m.sheets[0].wires.some((w) => w.path.some((p) => ends(book, m.parts[0]).some((e) => e.pin === "2" && same(e.at, p))))); }
});
test("pins that touch get a wire when they are pulled apart", () => {
  let d = ok(land(design([part(1, "R1", "resistor", [0, 0]), part(2, "R2", "resistor", [4, 0])]), book, 0, [1, 2])); assert.deepEqual(nets(d), { N1: "R1.2 R2.1" });
  d = ok(carry(d, book, 0, none({ parts: new Set([2]) }), shift(pt(4, 3)))); assert.deepEqual(nets(d), { N1: "R1.2 R2.1" }); assert.equal(d.sheets[0].wires.length, 1);
});
test("a wire that follows never runs over a pin of another net", () => {
  let d = design([part(1, "R1", "resistor", [0, 0]), part(2, "R2", "resistor", [20, 0]), part(3, "C1", "capacitor", [10, 5]), part(4, "C2", "capacitor", [10, 3])]); d = wire(d, pt(2, 0), pt(18, 0)); const n = nets(d);
  for (let y = -6; y <= 8; y++) for (const x of [0, 1, 3]) assert.deepEqual(nets(ok(carry(d, book, 0, none({ parts: new Set([1, 2]) }), shift(pt(x, y))))), n, `${x} ${y}`);
  for (let y = -6; y <= 8; y++) if (y) { const r = ok(carry(d, book, 0, none({ parts: new Set([2]) }), shift(pt(0, y)))); assert.deepEqual(nets(r), n, `${y}`); }
});
test("a part put across a wire goes into it", () => {
  const d = wire(pair(), pt(2, 0), pt(8, 0)), p = newPart(d, book, "resistor", "1k", "", { sheet: 0, at: pt(5, 0), turn: 0, mirror: false }), r = ok(addParts(d, book, 0, [p]));
  assert.equal(p.name, "R4"); const l = Object.values(nets(r)).sort(); assert.deepEqual(l, ["R1.2 R4.1", "R2.1 R4.2"]); assert.equal(r.sheets[0].wires.length, 2);
});
test("deleting a part leaves the wire others still use and takes the rest", () => {
  let d = wire(pair(), pt(2, 0), pt(8, 0)); d = wire(d, pt(5, 0), pt(5, -4)); d = ok(addLabel(d, book, 0, "GND", pt(12, 0)));
  let r = remove(d, book, 0, none({ parts: new Set([2]) })); assert.deepEqual(nets(r), { N1: "R1.2 R3.2" }); assert.equal(r.sheets[0].labels.length, 0); assert.deepEqual(faults(r, book), []);
  r = remove(d, book, 0, none({ parts: new Set([1, 2, 3]) })); assert.deepEqual(r.nets, []); assert.equal(r.sheets[0].wires.length, 0);
});
test("a pasted copy has names of its own, but the same supplies and labels", () => {
  let d = wire(pair(), pt(2, 0), pt(8, 0)); d = ok(addLabel(d, book, 0, "GND", pt(12, 0))); d = ok(addLabel(d, book, 0, "IN", pt(-2, 0)));
  const c = copy(d, book, 0, none({ parts: new Set([1, 2]) })); assert.deepEqual([c.wires.length, c.labels.length], [1, 2]);
  const r = ok(paste(d, book, 0, c, shift(pt(0, 10)))); assert.deepEqual(nets(r), { N1: "R1.2 R2.1", GND: "R2.2 R5.2", IN: "R1.1 R4.1", N2: "R4.2 R5.1" }); assert.equal(new Set(r.parts.map((p) => p.id)).size, 5);
  const one = ok(paste(d, book, 0, copy(d, book, 0, none({ parts: new Set([3]) })), shift(pt(0, 20)))); assert.equal(one.nets.length, d.nets.length);
});
test("a symbol of one's own goes into the design once", () => {
  const own = { symbols: [{ ...SYMBOLS[0], kind: "mine" }], footprints: [{ name: "pad", pads: [], silk: [], court: [], body: [1, 1, 1] as [number, number, number] }] }, d = pair(), r = bring(d, "mine", "pad", own); assert.deepEqual([r.symbols?.length, r.footprints?.length], [1, 1]); assert.equal(bring(r, "mine", "pad", own), r); assert.equal(bring(d, "resistor", "0603", own), d);
});
test("the id of a deleted part is not used again", () => { const d = pair(), a = newPart(d, book, "resistor", "", "", { sheet: 0, at: [0, 0], turn: 0, mirror: false }), b = newPart(d, book, "resistor", "", "", { sheet: 0, at: [0, 0], turn: 0, mirror: false }); assert.ok(b.id > a.id); });
test("sliding a piece of a wire keeps its ends and refuses to touch another net", () => {
  let d = wire(pair(), pt(2, 0), pt(8, 0)); const r = slide(d, book, 0, 0, 0, pt(0, 3))!; assert.deepEqual(r.sheets[0].wires[0].path, [pt(2, 0), pt(2, 3), pt(8, 3), pt(8, 0)]); assert.deepEqual(faults(r, book), []);
  assert.deepEqual(slide(r, book, 0, 0, 1, pt(0, 0))!.sheets[0].wires[0].path, [pt(2, 0), pt(8, 0)]); assert.equal(slide(d, book, 0, 0, 0, pt(0, -4)), null);
});
test("wires are kept in their plainest form", () => {
  const w = tidy([{ net: "A", path: [pt(0, 0), pt(4, 0)] }, { net: "A", path: [pt(2, 0), pt(6, 0)] }, { net: "A", path: [pt(6, 0), pt(6, 3)] }], []); assert.deepEqual(w.map((x) => x.path), [[pt(0, 0), pt(6, 0), pt(6, 3)]]);
  assert.equal(tidy([{ net: "A", path: [pt(0, 0), pt(4, 0)] }], [pt(1, 0)]).length, 2);
});
test("the nets win over wires that say otherwise", () => {
  const d = design([part(1, "R1", "resistor", [0, 0]), part(2, "R2", "resistor", [10, 0])], { A: "R1.2", B: "R2.1", C: "R1.1" }); d.sheets[0].wires.push({ net: "A", path: [pt(2, 0), pt(8, 0)] }); d.sheets[0].labels.push({ text: "WRONG", at: pt(-2, 0), turn: 180 });
  const r = agree(d, book); assert.deepEqual(nets(r), nets(d)); assert.deepEqual(faults(r, book), []); assert.equal(r.sheets[0].wires.length, 0); assert.equal(agree(r, book), r);
});
test("a net without wires shows its name at every pin", () => {
  const d = design([part(1, "R1", "resistor", [0, 0]), part(2, "R2", "resistor", [10, 0])], { A: "R1.2 R2.1", GND: "R2.2" }), t = tags(d, book, 0); assert.deepEqual(t.map((x) => `${x.text}${x.turn}`).sort(), ["A0", "A180", "GND0"]);
  assert.equal(tags(wire(pair(), pt(2, 0), pt(8, 0)), book, 0).length, 0);
});
test("labels join sheets, and moving parts to another sheet keeps the nets", () => {
  let d = design([part(1, "R1", "resistor", [0, 0]), part(2, "R2", "resistor", [10, 0]), part(3, "R3", "resistor", [20, 0])], {}, 2); d = wire(d, pt(2, 0), pt(8, 0)); d = wire(d, pt(12, 0), pt(18, 0)); const n = nets(d);
  const m = ok(toSheet(d, book, 0, none({ parts: new Set([2, 3]) }), 1)); assert.deepEqual(nets(m), n); assert.equal(m.sheets[1].wires.length, 1); assert.equal(tags(m, book, 0).length, 1);
  const r = removeSheet(m, book, 1); assert.deepEqual([r.parts.length, r.sheets.length], [1, 1]); assert.deepEqual(faults(r, book), []);
});
test("numbering again reads from left to right", () => {
  const d = renumber(design([part(1, "R7", "resistor", [20, 0]), part(2, "R3", "resistor", [0, 0]), part(3, "C9", "capacitor", [0, 9])])); assert.deepEqual(d.parts.map((p) => p.name), ["R2", "R1", "C1"]);
  assert.match(badName(d, 1, "r1"), /already/); assert.equal(badName(d, 1, "R9"), "");
});
test("a kind nobody knows is a box whose pins stay where they are", () => {
  const b = new Book(), d = design([part(1, "U1", "odd", [0, 0])], { A: "U1.1", B: "U1.5" }), a = ends(b.with(d), d.parts[0]); assert.equal(a.length, 5); assert.deepEqual(ends(b.with({ ...d, nets: [] }), d.parts[0]), a);
});

/** The same numbers every run. */
const dice = (seed: number) => () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 2 ** 32; };
test("after any run of edits the nets are what the diagram shows", () => {
  for (let run = 0; run < 60; run++) {
    const r = dice(run + 1), n = (k: number) => Math.floor(r() * k), at = () => pt(n(40) - 20, n(30) - 15), kinds = ["resistor", "capacitor", "led", "npn", "opamp", "regulator"]; let d = design([], {}, 1); const did: string[] = [];
    for (let step = 0; step < 45; step++) {
      const s = d.sheets[0], some = <T,>(l: T[], c = 3) => new Set(l.length ? Array.from({ length: 1 + n(c) }, () => l[n(l.length)]) : []), c = none({ parts: some(d.parts.map((p) => p.id)), wires: r() < 0.3 ? some([...s.wires.keys()]) : new Set(), labels: r() < 0.3 ? some([...s.labels.keys()]) : new Set() });
      const all = [...d.nets.map((x) => x.name), "GND", "VCC", "SIG"], pins = pinsOn(d, book, 0), spot = () => (pins.length && r() < 0.7 ? pins[n(pins.length)].at : at()), was = d, before = JSON.stringify(nets(d)); let what = "", still = false;
      switch (step < 5 ? 0 : n(10)) {
        case 0: { what = "place"; const p = newPart(d, book, kinds[n(kinds.length)], "", "", { sheet: 0, at: at(), turn: n(4) * 90, mirror: r() < 0.5 }); d = addParts(d, book, 0, [p], all).design; break; }
        case 1: case 2: case 3: { what = "wire"; const a = spot(), b = spot(); d = addWire(d, book, 0, [a, r() < 0.5 ? [a[0], b[1]] : [b[0], a[1]], b], all).design; break; }
        case 4: what = "label"; d = addLabel(d, book, 0, ["GND", "VCC", "SIG"][n(3)], spot(), undefined, all).design; break;
        case 5: { what = "move"; const act = [shift(pt(n(11) - 5, n(11) - 5)), quarter(at()), mirrored(at())][n(3)], t = transform(d, book, 0, c, act); assert.equal(JSON.stringify(nets(t)), before, `run ${run}: a move alone changes no net`); d = carry(d, book, 0, c, act, all).design; break; }
        case 6: what = "remove"; d = remove(d, book, 0, r() < 0.5 ? none({ parts: some(d.parts.map((p) => p.id), 1) }) : { ...c, parts: new Set() }); break;
        case 7: { what = "cut"; if (s.wires.length) d = cut(d, book, 0, { wires: some([...s.wires.keys()]) }); break; }
        case 8: { what = "paste"; if (d.parts.length < 25) d = paste(d, book, 0, copy(d, book, 0, c), shift(at()), all).design; break; }
        case 9: { what = "slide"; if (s.wires.length) { const w = n(s.wires.length); d = slide(d, book, 0, w, n(s.wires[w].path.length - 1), at()) ?? d; still = true; } break; }
      }
      did.push(what); assert.deepEqual(faults(d, book), [], `run ${run}, step ${step}: ${did.slice(-4)}`); if (still) assert.equal(JSON.stringify(nets(d)), before, `run ${run}: a slide changes no net`);
      assert.equal(settle(d, book).ask, null); assert.equal(agree(d, book), d, `run ${run}, step ${step}, ${what}: nothing to put right`); assert.ok(was.sheets.length === 1); void islands;
    }
  }
});
