import assert from "node:assert/strict";
import { test } from "node:test";
import { fit, general, readGeneral, sayGeneral, zone } from "./fits.ts";
import { cells, check, readFinish, readFrame, readWeld, writeFrame } from "./gdt.ts";
import { rich, richWidth } from "./glyphs.ts";
import { stack } from "./stack.ts";

const um = (z: string, d: number) => zone(z, d).map((n) => Math.round(n * 1000));
test("ISO 286 limits agree with the published tables", () => {
  // Micrometres, lowest then highest.
  const TABLE: [string, number, number, number][] = [
    ["H7", 25, 0, 21], ["g6", 25, -20, -7], ["f7", 25, -41, -20], ["h6", 25, -13, 0], ["k6", 25, 2, 15], ["n6", 25, 15, 28], ["p6", 25, 22, 35], ["s6", 25, 35, 48],
    ["K7", 25, -15, 6], ["N7", 25, -28, -7], ["P7", 25, -35, -14], ["M7", 25, -21, 0], ["R7", 25, -41, -20], ["S7", 25, -48, -27], ["N9", 25, -52, 0], ["P9", 25, -74, -22],
    ["K7", 60, -21, 9], ["P7", 60, -51, -21], ["M6", 280, -41, -9], ["H8", 100, 0, 54], ["H11", 40, 0, 160], ["c11", 45, -290, -130], ["c11", 35, -280, -120], ["u6", 28, 48, 61], ["r6", 70, 43, 62],
    ["D9", 20, 65, 117], ["JS7", 20, -10, 10], ["K7", 2, -10, 0], ["N9", 2, -29, -4],
  ];
  for (const [z, d, lo, hi] of TABLE) { const got = um(z, d); assert.ok(Math.abs(got[0] - lo) <= 0.5001 && Math.abs(got[1] - hi) <= 1, `${z} on ${d}: ${got}, not ${lo}, ${hi}`); }
});
test("fits say how tight they are, and what they cannot do", () => {
  assert.deepEqual(fit("H7/g6", 25), { hole: [25, 25.021], shaft: [24.98, 24.993], least: 0.007, most: 0.041, kind: "clearance" });
  assert.equal(fit("H7/p6", 25).kind, "interference"); assert.equal(fit("H7/k6", 25).kind, "transition"); assert.equal(fit("P7/h6", 25).most, -0.001);
  assert.throws(() => fit("g6/H7", 25), /hole in capitals/); assert.throws(() => zone("H7", 600), /500/); assert.throws(() => zone("Hh7", 10), /not a tolerance zone/); assert.throws(() => zone("K9", 25), /JS9/);
});
test("general tolerances by class and by decimals", () => {
  const m = readGeneral("ISO 2768-m"); assert.equal(general(m, 25, 0), 0.2); assert.equal(general(m, 30.1, 0), 0.3); assert.equal(general(m, 500, 0), 0.8); assert.equal(general(m, 5, 0, "radius"), 0.5); assert.equal(general(readGeneral("v"), 2, 0), null);
  const d = readGeneral(".X 0.5, .XX 0.25, angles 1"); assert.equal(general(d, 25, 2), 0.25); assert.equal(general(d, 25, 3), null); assert.equal(general(d, 25, 0, "angle"), 1); assert.match(sayGeneral(d), /\.XX ±0\.25/); assert.throws(() => readGeneral("good"), /class/);
});
test("a frame reads words, letters and symbols alike, and comes back the same", () => {
  const f = readFrame("position dia 0.1 (M) A B(M) C"); assert.deepEqual(cells(f[0]), ["⌖", "⌀0.1Ⓜ", "A", "BⓂ", "C"]);
  assert.deepEqual(readFrame(writeFrame(f)), f); assert.deepEqual(readFrame("⌖|⌀0.1Ⓜ|A|BⓂ|C"), f);
  const c = readFrame("pos ⌀0.5 A B C\n⌀0.1 A"); assert.equal(c.length, 2); assert.equal(c[1].kind, "position"); assert.deepEqual(readFrame(writeFrame(c)), c);
  assert.deepEqual(cells(readFrame("total runout 0.05 A-B")[0]), ["⌰", "0.05", "A-B"]); assert.deepEqual(cells(readFrame("pos 0.1 dia (P) 12 A")[0]), ["⌖", "⌀0.1Ⓟ12", "A"]);
  assert.throws(() => readFrame("nice 0.1"), /Start with/); assert.throws(() => readFrame("flatness A"), /size for its zone/);
});
test("nonsense in a frame is explained", () => {
  const wrong = (s: string, r: "asme" | "iso" = "asme", k?: string[]) => check(readFrame(s), r, k).filter((x) => x.level === "wrong").map((x) => x.text).join(" ");
  for (const ok of ["flatness 0.1", "position ⌀0.1 (M) A B C", "perpendicularity 0.05 A", "profile 0.2 A B", "profile 0.2", "straightness ⌀0.02 (M)", "position ⌀0 (M) A", "total runout 0.05 A-B"]) assert.equal(wrong(ok), "", ok);
  assert.match(wrong("flatness 0.1 A"), /Flatness takes no datum/); assert.match(wrong("position ⌀0.1"), /Position needs a datum: a place has to be measured/); assert.match(wrong("parallelism 0.1"), /parallel to something/);
  assert.match(wrong("runout 0.1 (M) A"), /cannot take \(M\)/); assert.match(wrong("runout ⌀0.1 A"), /no round zone/); assert.match(wrong("concentricity 0.1 A"), /its zone is round/); assert.match(wrong("position ⌀0 A"), /zone of zero/);
  assert.match(wrong("position ⌀0.1 A B A"), /there twice/); assert.match(wrong("position ⌀0.1 A B C D"), /three datums/); assert.match(wrong("runout 0.1 A(M)"), /held firmly/); assert.match(wrong("flatness 0.1 (P) 10"), /past the part/);
  assert.match(wrong("position ⌀0.1 A B\n⌀0.2 A"), /tighter than the row above/); assert.match(wrong("position ⌀0.1 A B", "asme", ["A"]), /no feature on the drawing is marked B/);
  assert.equal(wrong("position ⌀0.1 CZ", "iso"), ""); assert.match(wrong("position ⌀0.1 CZ", "asme"), /needs a datum/);
  assert.match(check(readFrame("concentricity ⌀0.1 A"), "asme")[0].text, /taken out .* 2018/); assert.deepEqual(check(readFrame("concentricity ⌀0.1 A"), "iso"), []);
});
test("finish and weld symbols read, and refuse what cannot be", () => {
  assert.deepEqual(readFinish("1.6|milled|lay =|allow 0.5"), { value: "Ra 1.6", process: "milled", lay: "=", allowance: "0.5", how: "removed" }); assert.throws(() => readFinish("Ra 0"), /above zero/);
  assert.deepEqual(readWeld("fillet 6 50-100|other v 8|around|tail GTAW"), { near: { kind: "fillet", size: "6", long: "50-100" }, far: { kind: "v", size: "8", long: "" }, around: true, field: false, tail: "GTAW" });
  assert.throws(() => readWeld("fillet 6 100-50"), /middle to middle/); assert.throws(() => readWeld("glue 3"), /not a weld/);
});
test("a stack-up against a worked example", () => {
  // A 50 ±0.2 housing less a 20 ±0.1 spacer, a 10 ±0.05 washer and a 19.5 +0/-0.3 bearing.
  const s = stack([{ name: "housing", way: 1, size: 50, up: 0.2, low: -0.2 }, { name: "spacer", way: -1, size: 20, up: 0.1, low: -0.1 }, { name: "washer", way: -1, size: 10, up: 0.05, low: -0.05 }, { name: "bearing", way: -1, size: 19.5, up: 0, low: -0.3 }]);
  const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} is not ${b}`);
  near(s.nominal, 0.5); near(s.middle, 0.65); near(s.worst[0], 0.15); near(s.worst[1], 1.15); near(s.root, Math.sqrt(0.04 + 0.01 + 0.0025 + 0.0225)); near(s.rss[0], 0.65 - Math.sqrt(0.075)); near(s.share[0], 0.4);
  assert.throws(() => stack([]), /at least one/);
});
test("symbols are drawn and words keep their place", () => {
  const r = rich({ at: [0, 0], h: 3, rot: 0, text: "4X ⌀6Ⓜ ↧10" }); assert.ok(r.lines.length >= 4 && r.fills.length === 1); assert.deepEqual(r.texts.map((t) => t.text.trim()), ["4X", "6", "M", "10"]);
  const right = rich({ at: [0, 0], h: 3, rot: 0, text: "AB", align: 1 }).texts[0]; assert.ok(Math.abs(right.at[0] + richWidth("AB", 3)) < 1e-9);
});
