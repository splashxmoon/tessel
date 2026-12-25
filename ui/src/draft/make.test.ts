/** A whole drawing made from the model: complete, not said twice, and still right when the model changes. */
import assert from "node:assert/strict";
import { test } from "node:test";
import { double, biarc } from "./everyday.ts";
import { fakeModel } from "./fake.test.ts";
import { Engine } from "./commands.ts";
import { readDxf, strangers, writeDxf, writePdf } from "./files.ts";
import * as G from "./geom.ts";
import { helvetica } from "./glyphs.ts";
import { review } from "./make.ts";
import { today } from "./sheet.ts";
import { refresh } from "./views.ts";

const made = (first = "", typed = "MD ONe\nbase\n;") => { const e = new Engine(), now = { which: "before" as "before" | "after" }; e.model = fakeModel(now); e.script(first); e.script(typed); assert.deepEqual(e.log.filter((l) => l.kind === "bad").map((l) => l.text), []); assert.equal(e.ask, null); return { e, now }; };
const sizes = (e: Engine) => e.doc.ents.filter((x): x is Extract<G.Ent, { t: "dim" }> => x.t === "dim");
const plot = { paper: "A4", portrait: false, scale: 1, mono: true, title: "" };
/** Boxes of all words on the drawing: sizes and notes. */
const words = (e: Engine) => e.doc.ents.filter((x) => x.t === "dim" || x.t === "leader").flatMap((x) => G.draw(x, e.doc.blocks, 0.05, e.doc).flatMap((d) => G.wordsOf(d).map((w) => ({ id: x.id, b: G.boxOf(G.wordsBox({ ...w, text: "" }).concat(((t) => { const l = helvetica(t.text) * (t.h / 0.72), a = t.align ?? 0, m = G.spin([0, 0], t.rot); return ([[-l * a, 0], [l * (1 - a), 0], [l * (1 - a), t.h], [-l * a, t.h]] as G.P[]).map((p) => G.add(t.at, G.go(m, p))); })(w))) }))));

for (const [name, first] of [["ISO in the first angle", "DRAFTSTD ISO F"], ["ASME in the third angle", "DRAFTSTD ASME T"], ["ASME in inches", "UN Inches Decimals 3 1\nDRAFTSTD ASME T"]]) test(`a drawing made by itself gives every size once and no words overlap: ${name}`, () => {
  const { e } = made(first), s = e.doc.sheets[0], r = review(e.doc, new Set(s.made))!; assert.deepEqual(r.lines, []); assert.ok(sizes(e).length > 4 && s.part && s.title.Date === today());
  const w = words(e); for (const [i, a] of w.entries()) for (const b of w.slice(i + 1)) if (a.id !== b.id) assert.ok(!G.boxHit(a.b, b.b, -0.05), `${a.id} and ${b.id} overlap`);
  // The sizes over all are there to read: 80 wide, 50 deep, 20 high.
  const u = name.endsWith("inches") ? 25.4 : 1, said = sizes(e).map((d) => +(G.measure(d) * u).toFixed(3)); for (const n of [80, 50, 20]) assert.ok(said.includes(n), `${n} is not among ${said}`);
});
test("sizes run the way they are asked to", () => {
  const kinds = (way: string) => new Set(sizes(made("", `MD SI ${way} ONe\nbase\n;`).e).map((d) => d.kind)); assert.ok(kinds("Ordinate").has("ordinate")); assert.ok(!kinds("Baseline").has("ordinate")); assert.ok(!kinds("Chain").has("ordinate"));
});
test("a model change moves the sizes, marks what lost its place, and says what has no size", async () => {
  const { e, now } = made(); now.which = "after"; const said = (await refresh(e))!; assert.match(said, /drawn again/); const l = sizes(e), r = review(e.doc, new Set(e.doc.sheets[0].made))!, lacks = r.lack.places.length + r.lack.notes.length;
  assert.ok(l.some((d) => !d.lost && Math.abs(G.measure(d) - 100) < 0.01), "the new width is there"); assert.equal(/no size now/.test(said), lacks > 0); for (const d of l) if (d.lost) assert.match(G.dimLabel(d), /lost/);
  if (lacks) { e.script("AD ;"); const again = review(e.doc, new Set([...e.doc.sheets[0].made!, ...e.doc.ents.map((x) => x.id)]))!; assert.equal(again.lack.places.length + again.lack.notes.length, 0); }
});
test("made again, it takes the place of the old one, unless somebody worked on that", () => {
  const { e } = made(), n = e.doc.ents.length; e.script("MD ONe\nbase\n;"); assert.equal(e.doc.sheets.length, 1); assert.equal(e.doc.ents.length, n); const d = sizes(e)[0]; e.change(() => e.put(d.id, { ...d, tol: { k: "equal", up: 0.1 } })); e.script("MD ONe\nbase\n;"); assert.equal(e.doc.sheets.length, 2); assert.ok(e.log.some((l) => /own work/.test(l.text)));
  e.undo(); assert.equal(e.doc.sheets.length, 1);
});
test("the PDF is the sheet at its true size: every size line has its length on the paper", () => {
  const { e } = made(), s = e.doc.sheets[0], { pdf } = writePdf(e.doc, { ...plot, sheets: [0] }), box = pdf.match(/MediaBox \[0 0 ([\d.]+) ([\d.]+)\]/)!, mm = 72 / 25.4, paper = s.paper === "A4" ? [297, 210] : [420, 297]; assert.ok(Math.abs(+box[1] - paper[0] * mm) < 0.01 && Math.abs(+box[2] - paper[1] * mm) < 0.01);
  // The outline of the part: a line 80 mm long at the scale of the sheet.
  const k = (() => { const t = e.doc.blocks[(e.doc.ents.find((x) => x.t === "insert") as Extract<G.Ent, { t: "insert" }>).name].view!; return t.k * s.ports[0].k; })(), lines = [...pdf.matchAll(/([\d.-]+) ([\d.-]+) m ([\d.-]+) ([\d.-]+) l S/g)].map((m) => Math.hypot(+m[3] - +m[1], +m[4] - +m[2]) / mm); assert.ok(lines.some((l) => Math.abs(l - 80 * k) < 0.01));
  // Outlines are drawn heavier than sizes: 0.5 against 0.18 mm or so.
  const w = new Set([...pdf.matchAll(/([\d.]+) w/g)].map((m) => +(+m[1] / mm).toFixed(2))); assert.ok([...w].some((x) => x >= 0.35) && [...w].some((x) => x <= 0.18)); assert.match(pdf, /THRU\) Tj/);
  // The table at the end of the file points at the objects.
  const from = +pdf.match(/startxref\n(\d+)/)![1]; assert.equal(pdf.slice(from, from + 4), "xref"); [...pdf.slice(from).matchAll(/(\d{10}) 00000 n/g)].forEach((m, i) => assert.ok(pdf.startsWith(`${i + 1} 0 obj`, +m[1])));
});
test("a logo goes into the PDF as it is, and letters Helvetica lacks as outlines or not at all", () => {
  const { e } = made(), jpeg = btoa("\xff\xd8\xff\xe0 not much of a picture \xff\xd9"); e.change(() => { e.doc = { ...e.doc, logo: { jpeg, w: 40, h: 20 }, sheets: e.doc.sheets.map((s) => ({ ...s, title: { ...s.title, Company: "Жук “A” €", Finish: "Ra 1.6 – Ø" } })) }; }); const o = { ...plot, sheets: [0] };
  assert.equal(strangers(e.doc, o), "Жук"); assert.throws(() => writePdf(e.doc, o), /Жук/); const g = { w: 0.6, lines: [[[0, 0], [0.5, 0], [0.5, 0.7]]] as G.P[][] }, { pdf } = writePdf(e.doc, { ...o, letters: { Ж: g, у: g, к: g } }); assert.ok(pdf.includes(atob(jpeg)) && /\/Im1 Do/.test(pdf) && /\/XObject << \/Im1 \d+ 0 R >>/.test(pdf) && pdf.includes("\x93A\x94 \x80") && !pdf.includes("?"));
});
test("every sheet is a layout of its own in a DXF, on paper of its size", () => {
  const { e } = made(); e.script("LO N"); const s = writeDxf(e.doc), n = (r: RegExp) => (s.match(r) ?? []).length; assert.equal(e.doc.sheets.length, 2); assert.equal(n(/^LAYOUT$/gm), 3); assert.equal(n(/^\*Paper_Space\d*$/gm), 6); assert.deepEqual(readDxf(s).doc, JSON.parse(JSON.stringify(e.doc)));
  // Every handle is used once, and what points at one finds it.
  const L = s.split("\n"), own: string[] = [], to: string[] = []; for (let i = 0; i + 1 < L.length; i += 2) { const c = +L[i]; if (c === 5 && L[i - 1] !== "$HANDSEED" || c === 105) own.push(L[i + 1]); if (c === 330 || c === 340 || c === 350) to.push(L[i + 1]); } assert.equal(new Set(own).size, own.length); const has = new Set([...own, "0"]); assert.deepEqual(to.filter((h) => !has.has(h)), []);
});
test("two arcs join smoothly wherever the ends lie", () => {
  for (const [b, v] of [[[20, 10], [1, 0]], [[20, 10], [0, 1]], [[0, 10], [-1, 0]], [[20, 0], [1, 0]], [[-5, 8], [0.6, 0.8]]] as [G.P, G.P][]) { const S = G.segs(biarc([0, 0], [1, 0], b, v)), dir = (s: G.Seg, t: number): G.P => (s.k === "l" ? G.unit(G.sub(s.b, s.a)) : G.mul(G.polar([0, 0], s.s + s.sweep * t + Math.PI / 2, 1), Math.sign(s.sweep))); const ok = (p: G.P, q: G.P) => assert.ok(G.dist(p, q) < 1e-6, `${p} is not ${q}, to ${b}`); ok(dir(S[0], 0), [1, 0]); ok(dir(S[0], 1), dir(S[1], 0)); ok(dir(S[1], 1), v); }
  const [a, b] = double([[0, 0], [100, 0]], false, 20, "Top"); assert.deepEqual([G.bounds(a as G.Ent, {})[1], G.bounds(b as G.Ent, {})[1]], [0, -20]);
});
test("a freeform part is never said to be sized in full", () => {
  const { e } = made(); for (const b of Object.values(e.doc.blocks)) if (b.view) for (let i = 0; i < 8; i++) b.ents.push({ ...b.ents[0], id: 9000 + i, layer: "Visible", t: "pline", pts: [[0, 0], [3 + i, 7], [11, 9 + i]], bulge: [0, 0, 0], closed: false } as G.Ent), b.view.parts.push(0), (b.view.n = b.ents.length);
  e.log.length = 0; e.script("DIMCHECK"); const said = e.log.map((l) => l.text).join("\n"); assert.match(said, /is freeform/); assert.doesNotMatch(said, /Every face, hole/);
});
