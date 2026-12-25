/** Views of the model on a drawing: laid out, sized, sectioned, and drawn again when the model changes.
 *  The answers come from the Rust side, kept in views.fixture.json and checked there. RECORD=1 lists new specs in it. */
import assert from "node:assert/strict";
import { test } from "node:test";
import { fakeModel, fixture } from "./fake.test.ts";
import { Engine } from "./commands.ts";
import { readDxf, writeDxf, writePdf } from "./files.ts";
import * as G from "./geom.ts";
import { frame, size } from "./sheet.ts";
import { holeKind, local, outward, refresh, type View } from "./views.ts";

type Of<T extends G.Ent["t"]> = Extract<G.Ent, { t: T }>;
const near = (a: number, b: number, d = 0.01) => assert.ok(Math.abs(a - b) < d, `${a} is not ${b}`);
const all = <T extends G.Ent["t"]>(e: Engine, t: T) => e.doc.ents.filter((x) => x.t === t) as Of<T>[], last = <T extends G.Ent["t"]>(e: Engine, t: T) => all(e, t).at(-1)!;
const run = (e: Engine, s: string) => { const n = e.log.length; e.script(s); const said = e.log.slice(n).map((l) => l.text).join(" | "); assert.ok(!e.log.slice(n).some((l) => l.kind === "bad"), said); assert.equal(e.ask, null, `still asks: ${e.ask?.msg} (${said})`); return said; };
const board = (first = "") => { const e = new Engine(), now = { which: "before" as "before" | "after" }; e.model = fakeModel(now); if (first) run(e, first); return { e, now }; };
const view = (e: Engine, n: number): { i: Of<"insert">; v: View; at: (x: number, y: number) => string } => { const i = all(e, "insert").find((x) => x.name === `*V${n}`)!, v = e.doc.blocks[i.name].view!; return { i, v, at: (x, y) => outward(i, e.doc.blocks, [x, y]).map((q) => q.toFixed(6)).join(",") }; };
const on = (e: Engine, n: number, layer: string) => { const b = e.doc.blocks[`*V${n}`]; return b.ents.slice(0, b.view!.n).filter((x) => x.layer === layer); };
const off = (e: Engine, n: number, x: number, y: number) => { const { i } = view(e, n), p = outward(i, e.doc.blocks, [0, 0]); return `${(p[0] + x).toFixed(4)},${(p[1] + y).toFixed(4)}`; };

test("front, top, right and isometric views line up, in the third and the first angle", () => {
  for (const std of ["DRAFTSTD ASME T", "DRAFTSTD ISO F"]) {
    const { e } = board(`${std}\nVIEWBASE SE 0,0`), [f, t, r] = [1, 2, 3].map((n) => view(e, n)), third = std.endsWith("T"); assert.equal(all(e, "insert").length, 4);
    near(f.i.at[0], t.i.at[0]); near(f.i.at[1], r.i.at[1]); assert.equal(t.i.at[1] > f.i.at[1], third); assert.equal(r.i.at[0] > f.i.at[0], third);
    near(f.v.box[2] - f.v.box[0], 80); near(f.v.box[3] - f.v.box[1], 35); near(t.v.box[3] - t.v.box[1], 50); assert.ok(on(e, 1, "Hidden").length > 0 && on(e, 1, "Center").length > 0 && on(e, 4, "Hidden").length === 0);
  }
});
test("a view put beside another is the side that belongs there", () => {
  const { e } = board("DRAFTSTD ASME T\nVIEWBASE F 0,0\nVIEWPROJ V1 0,120 ;\nVIEWPROJ V1 -160,0 ;"); assert.deepEqual([2, 3].map((n) => view(e, n).v.title), ["Top", "Left"]);
  const o = board("DRAFTSTD ISO F\nVIEWBASE F 0,0\nVIEWPROJ V1 0,120 ;\nVIEWPROJ V1 -160,0 ;").e; assert.deepEqual([2, 3].map((n) => view(o, n).v.title), ["Bottom", "Right"]);
});
test("sizes follow the model, and say so when their edge is gone", async () => {
  const { e, now } = board("VIEWBASE T 0,0"), { at } = view(e, 1); run(e, `DLI ${at(-40, -25)} ${at(40, -25)} ${at(0, -45)}`); run(e, `DLI ${at(25, 15)} ${at(25, -15)} ${at(60, 0)}`); run(e, `DDI ${at(29, 15)} ${at(50, 40)}`); run(e, `DIMTOL ${at(0, -45)} ; F\nh7`);
  const [w, gap, dia] = all(e, "dim"); near(G.measure(w), 80); near(G.measure(gap), 30); near(G.measure(dia), 8); assert.ok(w.tie?.a?.[1].startsWith("v|") && dia.tie?.c?.[1].startsWith("r|")); near(w.tol!.low!, -0.03, 1e-9);
  assert.equal(await refresh(e), null); now.which = "after"; const said = await refresh(e); assert.match(said!, /1 view drawn again.*1 size/);
  const [w2, gap2, dia2] = all(e, "dim"); near(G.measure(w2), 100); near(w2.tol!.low!, -0.035, 1e-9); assert.ok(gap2.lost && G.dimLabel(gap2).includes("lost")); near(G.measure(dia2), 8); near(dia2.a[0] - w2.a[0], 85); assert.match(run(e, "TOLCHECK"), /1 size lost/); e.undo(); near(G.measure(all(e, "dim")[0]), 80);
});
test("sizes and marks on edges follow, and what holds on to nothing says so", async () => {
  const { e, now } = board("VIEWBASE T 0,0"), { at } = view(e, 1); run(e, `DLI ${at(-40, 10)} ${at(40, 0)} ${at(0, 45)}`); assert.ok(last(e, "dim").tie?.a?.[1].startsWith("e|")); run(e, `DATUM\nA\n${at(40, 0)} ${at(60, 0)}`); assert.match(run(e, `DLI ${at(-39, -24)} ${at(40, -25)} ${at(0, -45)}`), /cannot follow/); assert.match(run(e, "TOLCHECK"), /1 size on a view not held/);
  now.which = "after"; assert.match((await refresh(e))!, /1 size or note lost/); const [a, b] = all(e, "dim"); near(G.measure(a), 100); near(last(e, "sym").pts[0][0], 50); assert.ok(b.lost && !a.lost);
});
test("a detail and a cut stay on the hole they were put on", async () => {
  const { e, now } = board("DRAFTSTD ASME T\nVIEWBASE T 0,0"), { at } = view(e, 1); run(e, `VIEWDETAIL V1 ${at(25, 15)} 12 4 200,0`); run(e, `VIEWSECTION V1 F ${at(25, -30)} ${at(25, 30)} ${at(90, 0)}`); run(e, `VIEWSECTION V1 H ${at(-20, 0)} ${at(45, 0)} ${at(0, -150)}`);
  now.which = "after"; assert.match((await refresh(e))!, /4 views drawn/); near(view(e, 2).v.spec.circle![0], 35); near(view(e, 2).v.spec.circle![1], 15); near(Math.abs(view(e, 3).v.spec.cut!.line[0][1]!), 35); near(view(e, 4).v.spec.cut!.line[0][0], -25); near(view(e, 4).v.path![0][0], -25);
  // The cut still goes through the middle of the 8 mm hole: 50 wide and 10 deep, less the hole.
  near(on(e, 3, "Hatch").reduce((s, h) => s + G.area(h), 0), 500 - 80, 0.5); const line = e.doc.blocks["*V1"].ents.filter((x) => x.layer === "Section" && x.t === "pline") as Of<"pline">[]; assert.ok(Math.max(...line.flatMap((l) => l.pts.map((p) => p[0]))) > 50);
});
test("a view says when it no longer shows the model", async () => {
  const { e } = board("VIEWBASE F 0,0"); e.model = () => { throw new Error("none"); }; assert.match((await refresh(e))!, /out of date/); assert.ok(view(e, 1).v.late && e.doc.blocks["*V1"].ents.some((x) => x.t === "text" && x.text.startsWith("OUT OF DATE")));
  e.model = fakeModel({ which: "before" }); await refresh(e); assert.ok(!view(e, 1).v.late && !e.doc.blocks["*V1"].ents.some((x) => x.t === "text"));
});
test("full, half and offset sections have the area the formula gives", () => {
  const area = (e: Engine, n: number) => on(e, n, "Hatch").reduce((s, h) => s + G.area(h), 0), { e } = board("DRAFTSTD ASME T\nVIEWBASE T 0,0"), { at } = view(e, 1);
  // Through the counterbore: the step's face, less a 6 mm hole and what the 12 mm mouth adds over its top 6 mm.
  const whole = 80 * 10 + 40 * 10 - 6 * 14 - 12 * 6; run(e, `VIEWSECTION V1 F ${at(-45, 0)} ${at(45, 0)} ${at(0, -90)}`); near(area(e, 2), whole, 0.5); assert.equal(view(e, 2).v.letter, "A"); assert.ok(e.doc.blocks["*V2"].ents.some((x) => x.t === "text" && x.text === "SECTION A-A") && e.doc.blocks["*V1"].ents.some((x) => x.t === "text" && x.text === "A"));
  // In the third angle a section below is seen from below.
  assert.deepEqual(view(e, 2).v.spec.up, [0, 0, 1]); assert.deepEqual(view(e, 2).v.look, [0, 1]);
  run(e, `VIEWSECTION V1 H ${at(-20, 0)} ${at(45, 0)} ${at(0, -150)}`); near(area(e, 3), whole - (200 + 200 - 3 * 14 - 6 * 6), 0.5);
  run(e, `VIEWSECTION V1 O ${at(-45, 0)} ${at(5, 0)} ${at(5, 15)} ${at(45, 15)} ; ${at(0, -210)}`); near(area(e, 4), whole - 8 * 10, 0.5); assert.equal(view(e, 4).v.path!.length, 4);
  run(e, `VIEWSECTION V1 F ${at(-20, -30)} ${at(-20, 30)} ${at(90, 0)}`); near(area(e, 5), 50 * 20 - 6 * 14 - 12 * 6 + 2 * 8 * 15, 0.5); near(view(e, 5).i.at[1], view(e, 1).i.at[1]);
});
test("a detail stays where it was put when its hole moves", async () => {
  const { e, now } = board("DRAFTSTD ASME T\nVIEWBASE T 0,0"), { at } = view(e, 1); run(e, `VIEWDETAIL V1 ${at(25, 15)} 12 4 200,0`); assert.equal(view(e, 2).at(25, 15), "200.000000,0.000000");
  now.which = "after"; await refresh(e); assert.equal(view(e, 2).at(35, 15), "200.000000,0.000000");
});
test("a detail is larger but its sizes stay true, and a broken view keeps the full length", () => {
  const { e } = board("VIEWBASE T 0,0"), { at } = view(e, 1); run(e, `VIEWDETAIL V1 ${at(25, 15)} 12 4 200,0`); const d = view(e, 2); near(d.v.k, 4); run(e, `DDI ${d.at(29, 15)} ${d.at(33, 21)}`); near(G.measure(last(e, "dim")), 8); assert.equal(G.dimLabel(last(e, "dim")), "⌀8");
  run(e, `VIEWBREAK V1 ${at(-10, 0)} ${at(14, 0)}`); const b = view(e, 1); assert.ok(b.v.box[2] - b.v.box[0] < 65); run(e, `DLI ${b.at(-40, -25)} ${b.at(40, -25)} ${b.at(0, -45)}`); near(G.measure(last(e, "dim")), 80);
  const p: G.P = [30, 10], q = local(b.i, e.doc.blocks, outward(b.i, e.doc.blocks, p)); near(p[0], q[0]); run(e, "VIEWBREAK V1 Mend"); near(view(e, 1).v.box[2] - view(e, 1).v.box[0], 80); near(G.measure(last(e, "dim")), 80);
});
test("hole notes, hole tables, balloons and the parts list come from the model", async () => {
  const { e, now } = board("VIEWBASE T 0,0"), { at } = view(e, 1); run(e, `DIMHOLE ${at(29, 15)} ${at(60, 45)}`); assert.equal(last(e, "leader").text, "2× ⌀8 THRU"); run(e, `DIMHOLE ${at(-17, 0)} ${at(-60, 40)}`); assert.equal(last(e, "leader").text, "⌀6 THRU\n⌴ ⌀12 ↧6");
  run(e, "HOLETABLE V1 ; 200,0"); assert.deepEqual(last(e, "table").rows.map((r) => r.slice(0, 3)), [["Hole", "X", "Y"], ["A1", "20", "25"], ["B1", "65", "10"], ["B2", "65", "40"]]); assert.ok(e.doc.blocks["*V1"].ents.some((x) => x.t === "text" && x.text === "B2"));
  run(e, `BALLOON ${at(-16, 18)} ${at(-50, 60)} ; `); run(e, "PARTSLIST 200,100"); const b = last(e, "sym"), l = last(e, "table"); assert.equal(b.text, "2"); assert.equal(b.of, "post"); assert.deepEqual(l.rows.map((r) => r.slice(0, 4)), [["Item", "Quantity", "Part", "Material"], ["1", "1", "base", "6061-T6 aluminium"], ["2", "2", "post", "1018 steel"], ["", "3", "All", ""]]);
  now.which = "after"; await refresh(e); assert.equal(all(e, "leader")[0].text, "⌀8 THRU"); assert.equal(all(e, "table")[0].rows.length, 3); assert.equal(all(e, "table")[0].rows[2][1], "85"); assert.notEqual(all(e, "table")[1].rows[1][4], l.rows[1][4]);
});
test("holes that differ by a hair in the mesh are the same hole", () => { const h = { at: [0, 0] as G.P, pin: null, part: 0, d: 4.5, depth: null, bore: [7.6, 4.4] as G.P, sink: null, far: false }; assert.equal(holeKind(h), holeKind({ ...h, d: 4.5000001, bore: [7.5999998, 4.4000001] })); assert.notEqual(holeKind(h), holeKind({ ...h, bore: [7.6, 5] })); });
test("lines, parts and scale of a view can be changed", () => {
  const { e } = board("VIEWBASE F 0,0"); run(e, "VIEWEDIT V1 H N ;"); assert.equal(on(e, 1, "Hidden").length, 0); const h = view(e, 1).v.box[3]; run(e, "VIEWEDIT V1 OM\npost\nOM\npost 2\n;"); assert.ok(view(e, 1).v.box[3] < h - 10); run(e, "VIEWEDIT V1 S 2:1 ;"); near(view(e, 1).v.k, 2);
});
test("a drawing in inches keeps the part's true size", () => {
  const { e } = board("UN Inches Decimals 3 1"); run(e, "VIEWBASE T 0,0"); const { at } = view(e, 1); run(e, `DLI ${at(-40, -25)} ${at(40, -25)} ${at(0, -45)}`); near(G.measure(last(e, "dim")), 80 / 25.4, 1e-4);
  run(e, "UN MM 2 0 Y"); near(G.measure(last(e, "dim")), 80, 0.01); near(view(e, 1).v.box[2] - view(e, 1).v.box[0], 80, 0.01);
});
test("views, sizes and tables go through DXF and PDF", () => {
  const { e } = board("DRAFTSTD ASME T\nVIEWBASE T 0,0"), { at } = view(e, 1); run(e, `VIEWDETAIL V1 ${at(25, 15)} 12 4 200,0`); const d = view(e, 2); run(e, `DDI ${d.at(29, 15)} ${d.at(33, 21)}`); run(e, `VIEWSECTION V1 F ${at(-45, 0)} ${at(45, 0)} ${at(0, -90)}`); run(e, `HOLETABLE V1 ; 200,100`); run(e, `DIMHOLE ${at(29, 15)} ${at(60, 45)}`);
  const s = writeDxf(e.doc); assert.deepEqual(readDxf(s).doc, JSON.parse(JSON.stringify(e.doc))); const L = s.split("\n"), o: string[] = []; for (let i = 0; i + 1 < L.length; i += 2) if (!L[i + 1].startsWith("TESSEL:")) o.push(L[i], L[i + 1]);
  const r = readDxf(o.join("\n")); assert.deepEqual(r.skipped, []); assert.ok(r.doc.blocks.Top && r.doc.blocks["Section B"], Object.keys(r.doc.blocks).join()); const dim = r.doc.ents.find((x) => x.t === "dim") as Of<"dim">; near(G.measure(dim), 8, 0.01);
  const { pdf } = writePdf(e.doc, { paper: "A3", portrait: false, scale: 0, mono: true, title: "Views" }); assert.ok(!/NaN|undefined/.test(pdf) && pdf.includes("SECTION B-B"));
});
test("the kept answers show two different models", () => { assert.notEqual(fixture.before.stamp, fixture.after.stamp); });
test("sizes with tolerances and frames read back from a plain DXF as they were", () => {
  const { e } = board("DRAFTSTD ISO F\nREC 0,0 80,50\nC 20,20 5"); const tols = ["E 0.1", "A 0.2 -0.1", "L 0.3 0.1", "F\nh7", "B", "R"]; tols.forEach((t, i) => { run(e, `DLI 0,0 80,0 40,${-10 - i * 10}`); run(e, `DIMTOL 40,${-10 - i * 10} ; ${t}`); });
  run(e, "TOL ; 100,30\n⌖|⌀0.1Ⓜ|A|BⓂ|C\\n⌀0.05|A"); run(e, "DATUM\nA\n0,10 -20,10"); run(e, "WELD 80,50 100,70\nfillet 6"); run(e, "FINISH 40,50 40,60\nRa 1.6");
  const s = writeDxf(e.doc), L = s.split("\n"), o: string[] = []; assert.deepEqual(readDxf(s).doc, JSON.parse(JSON.stringify(e.doc))); for (let i = 0; i + 1 < L.length; i += 2) if (!L[i + 1].startsWith("TESSEL:")) o.push(L[i], L[i + 1]); const r = readDxf(o.join("\n")); assert.deepEqual(r.skipped, []);
  const dims = r.doc.ents.filter((x) => x.t === "dim") as Of<"dim">[]; assert.deepEqual(dims.map((d) => d.tol), all(e, "dim").map((d) => d.tol)); assert.deepEqual(dims.map((d) => G.dimLabel(d)), all(e, "dim").map((d) => G.dimLabel(d)));
  const f = r.doc.ents.find((x) => x.t === "sym") as Of<"sym">; assert.equal(f.text, "⌖|⌀0.1Ⓜ|A|BⓂ|C\n⌖|⌀0.05|A"); assert.equal(r.doc.ents.filter((x) => x.t === "insert").length, 3);
});
test("frames that make no sense are refused in plain words", () => {
  const { e } = board("REC 0,0 80,50"); e.script("TOL ; 100,30\nflatness 0.1 A"); assert.match(e.log.at(-1)!.text, /Flatness takes no datum/); e.cancel(); e.script("TOL ; 100,30\nposition 0.1"); assert.match(e.log.at(-1)!.text, /needs a datum/); e.cancel(); assert.equal(all(e, "sym").length, 0);
});
test("a sheet says its rules, its tolerances and its revisions, on every paper", () => {
  const { e } = board("DRAFTSTD ASME T\nGENTOL\nISO 2768-m\nREC 0,0 80,50\nLO N"); run(e, "REVISION\nA\nFirst issue\nRJ"); run(e, "REVISION\n;\nHole moved\nRJ");
  for (const p of ["A4 P", "A4 L", "A3 L", "A0 L"]) { run(e, `PAGESETUP ${p} Y`); const s = e.doc.sheets[0], f = frame(s, e.doc), [W, H] = size(s), t = f.words.map((w) => w.text); assert.ok(t.includes("Hole moved") && t.includes("B") && t.some((x) => x.includes("ISO 2768-m")) && t.some((x) => x.includes("ASME")) && t.includes("Third angle"), t.join("|")); for (const l of [...f.thick, ...f.thin]) for (const q of l) assert.ok(q[0] >= 0 && q[1] >= 0 && q[0] <= W && q[1] <= H, `${p}: ${q}`); }
});
test("the title block gives the scale on the paper, and a view says its own when it differs", () => {
  const { e } = board("VIEWBASE SC 2:1 T 0,0"), { at } = view(e, 1); run(e, `VIEWDETAIL V1 ${at(25, 15)} 24 4 300,0`);
  const says = (n: number) => { const b = e.doc.blocks[`*V${n}`]; return b.ents.slice(b.view!.n).flatMap((x) => (x.t === "text" && x.text.startsWith("SCALE") ? [x.text] : [])).join(); }, title = () => { const w = frame(e.doc.sheets[0], e.doc).words, i = w.findIndex((x) => x.text === "Scale"); return w[i + 1].text; };
  assert.deepEqual([says(1), says(2)], ["SCALE 2:1", "SCALE 4:1"]);
  run(e, "LO N\nVPSCALE 1:2"); assert.deepEqual([says(1), says(2), title()], ["", "SCALE 2:1", "1:1"]);
  run(e, "VPSCALE 1:4"); assert.deepEqual([says(1), says(2), title()], ["", "SCALE 1:1", "1:2"]);
  run(e, "UNDO\nUNDO\nUNDO"); assert.equal(says(1), "SCALE 2:1");
});
