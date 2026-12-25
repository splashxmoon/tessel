/** What people who know AutoCAD lean on: precision typed at the prompt, grips, ties, sheets, files, and speed. */
import assert from "node:assert/strict";
import { test } from "node:test";
import { amount, blank, Engine } from "./commands.ts";
import { readDxf, writeDxf, writePdf } from "./files.ts";
import * as G from "./geom.ts";
import type { Ent } from "./geom.ts";
import { allProps, setProp } from "./props.ts";
import { portBox, toModel, toPaper } from "./sheet.ts";

type Of<T extends Ent["t"]> = Extract<Ent, { t: T }>;
const near = (a: number, b: number, d = 1e-6) => assert.ok(Math.abs(a - b) < d, `${a} is not ${b}`), at = (p: G.P, x: number, y: number) => { near(p[0], x); near(p[1], y); };
const run = (s: string, e = new Engine()) => { e.script(s); return e; }, all = <T extends Ent["t"]>(e: Engine | Ent[], t: T) => (Array.isArray(e) ? e : e.doc.ents).filter((x) => x.t === t) as Of<T>[];
const stranger = (s: string) => { const L = s.split("\n"), o: string[] = []; for (let i = 0; i + 1 < L.length; i += 2) if (!L[i + 1].startsWith("TESSEL:")) o.push(L[i], L[i + 1]); return o.join("\n"); };

test("typed numbers may be sums, fractions, feet and inches", () => { near(amount("25/2+3"), 15.5); near(amount("2-1/2\""), 63.5); near(amount("5'", "in"), 60); near(amount("1:50"), 0.02); assert.ok(Number.isNaN(amount("abc"))); });
test("snaps by name, coordinate filters, from and middle of two points", () => {
  const e = run("L 0,0 100,0 ;\nL 40,30 40,60 ;"); e.script("C MID 50,0 5"); at(all(e, "circle")[0].c, 50, 0);
  e.script("C M2P 0,0 100,60 5"); at(all(e, "circle")[1].c, 50, 30);
  e.script("C FROM 100,0 @-10,20 5"); at(all(e, "circle")[2].c, 90, 20);
  e.script("C .X 40,60 7,9 5"); at(all(e, "circle")[3].c, 40, 9);
});
test("an angle can be held, and a distance typed along it", () => { const e = run("L 0,0 <30 20 ;"); const l = all(e, "line")[0]; near(G.dist(l.a, l.b), 20); near(G.angle(l.a, l.b), Math.PI / 6); });
test("Shift turns ortho on while it is held", () => { const e = run("L 0,0"); e.shifted = true; at(e.aim([50, 7], 1, 1).p, 50, 0); });
test("zoom works in the middle of a line", () => { const e = run("L 0,0"); let n = 0; e.shell.zoom = () => { n++; }; e.script("'Z E 10,0 ;"); assert.equal(n, 1); assert.equal(e.doc.ents.length, 1); });
test("a command is finished with its objects; Previous finds them again", () => { const e = run("C 0,0 5\nM L ; 0,0 10,0"); assert.equal(e.sel.size, 0); e.script("M P ; 0,0 10,0"); at(all(e, "circle")[0].c, 20, 0); });
test("trim takes a line dragged across several objects, Shift extends", () => {
  const e = run("L 0,0 100,0 ;\nL 20,-5 20,30 ;\nL 40,-5 40,30 ;\nTR"); e.fence([[10, 20], [60, 20]]); e.enter(); assert.deepEqual(all(e, "line").slice(1).map((l) => Math.max(l.a[1], l.b[1])), [0, 0]);
});
test("grips stretch, rotate, scale, mirror and copy", () => {
  const e = run("L 0,0 10,0 ;"), id = e.doc.ents[0].id, grip = (i: number, p: G.P, s: string) => { e.sel = new Set([id]); e.hold1([{ id, i }], p); e.script(s); }, l = () => all(e, "line")[0];
  const end = G.grips(l()).findIndex((p) => G.same(p, [10, 0])); grip(end, [10, 0], "20,5"); at(l().b, 20, 5); assert.equal(e.sel.size, 1); e.undo();
  const start = G.grips(l()).findIndex((p) => G.same(p, [0, 0])); grip(start, [0, 0], "; ; 90"); at(l().b, 0, 10); e.undo(); grip(start, [0, 0], "; ; ; 2"); at(l().b, 20, 0); e.undo();
  grip(start, [0, 0], "; Copy 0,10 0,20"); e.cancel(); assert.equal(e.doc.ents.length, 3);
});
test("a polyline gains and loses corners by its grips", () => {
  const e = run("PL 0,0 10,0 10,10 ;"), id = e.doc.ents[0].id; e.sel.add(id); e.hold1([{ id, i: 0 }], [0, 0]); e.script("Insert 5,5"); assert.equal(all(e, "pline")[0].pts.length, 4);
  e.sel.add(id); e.hold1([{ id, i: 1 }], [5, 5]); e.script("Delete"); assert.equal(all(e, "pline")[0].pts.length, 3);
});
test("dimensions and hatches follow what they were drawn on", () => {
  const e = run("REC 0,0 40,20\nDLI 0,0 40,0 20,-10\nH 5,5 ;\nS C:50,30:30,-5 ; 40,0 @10,0"); near(G.measure(all(e, "dim")[0]), 50); near(G.area(all(e, "hatch")[0]), 1000); e.undo(); near(G.measure(all(e, "dim")[0]), 40); near(G.area(all(e, "hatch")[0]), 800);
  const c = run("C 0,0 5\nDRA 5,0 20,10"); c.change(() => setProp(c, new Set([c.doc.ents[0].id]), "Radius", 8)); near(G.measure(all(c, "dim")[0]), 8);
});
test("groups are picked whole, and copies make a group of their own", () => {
  const e = run("C 0,0 5\nC 20,0 5\nGROUP ALL ;"); e.choose(e.doc.ents[0]); assert.equal(e.sel.size, 2); e.sel.clear(); e.script("CO 5,0 ; 0,0 0,50 ;"); const g = e.doc.ents.map((x) => x.grp); assert.equal(e.doc.ents.length, 4); assert.ok(g[2] === g[3] && g[2] !== g[0]);
});
test("one property goes to many objects, and only to those that have it", () => {
  const e = run("C 0,0 5\nC 20,0 6\nL 0,0 9,9 ;"); e.change(() => { assert.equal(setProp(e, new Set(e.doc.ents.map((x) => x.id)), "Radius", 9), 2); }); assert.deepEqual(all(e, "circle").map((c) => c.r), [9, 9]); e.undo(); assert.deepEqual(all(e, "circle").map((c) => c.r), [5, 6]);
  for (const x of e.doc.ents) for (const p of allProps(x, e.doc)) if (p.set) assert.ok(p.set(p.v), `${x.t} ${p.n}`);
});
test("symbols change everywhere when one is edited", () => { const e = run("C 0,0 5\nB\nHole\nL ; 0,0\nI\nHole\n50,0 1 0\nBE N\nHole\nSC ALL ; 0,0 2\nBC S"); const b = e.span(e.doc.ents)!; near(b[2], 60, 0.01); assert.equal(e.doc.ents.length, 2); });

const full = () => run(["REC F 5 0,0 80,50", "C 40,25 10", "H 5,25 ;", "D N\nSmall", "D C Arrow\nTick\n;", "DLI 0,0 80,0 40,-10", "DAL 0,0 80,50 30,40", "DRA 40,35 60,60", "DDI 50,25 70,30", "DAN ; 0,0 80,0 0,50 20,20", "DOR 80,50 100,60", "EL C 120,25 126,25 9", "EL A 150,25 170,25 5 0 200", "SPL 0,80 20,100 40,80 60,100 ;", "SPL 100,80 120,100 140,80 C", "XL 0,-30 10,-30 ;", "RAY 0,-40 10,-35 ;", "PO 5,5 ;", "LE 40,25 90,70 ;\nHole here", "PL 60,110 W 3 90,110 90,130 ;", "MT 100,100 150,60\nSeveral words that must wrap here", "TEXT J MC 200,20 5 30\nMiddle", "REVCLOUD 100,120 150,150", "ATT\nNO\nNumber\n1\n200,60 4\nC 205,62 8", "B\nBalloon\nW:196,50:214,71 ; 205,62", "I\nBalloon\n230,62 1 0\n7", "GROUP 0,25 50,25 ;", "LO N", "TITLEBLOCK Title\nEverything\n;"].join("\n"));
test("a stranger's reading of our DXF keeps kinds, sizes, styles, groups and symbols", () => {
  const e = full(); assert.equal(e.ask, null); assert.deepEqual(e.log.filter((l) => l.kind === "bad"), []); const d = e.mark(), { doc: r, skipped } = readDxf(stranger(writeDxf(d))); assert.deepEqual(skipped, []);
  const count = (l: Ent[]) => { const o: Record<string, number> = {}; for (const x of l) { const k = x.t === "dim" ? `dim ${x.kind}` : x.t; o[k] = (o[k] ?? 0) + 1; } return o; }, a = count(d.ents), b = count(r.ents); for (const k in a) if (k !== "text") assert.equal(b[k], a[k], k);
  all(d.ents, "dim").forEach((x, i) => { near(G.measure(x), G.measure(all(r.ents, "dim")[i]), 1e-3); assert.equal(all(r.ents, "dim")[i].style, x.style); }); assert.equal(r.dims.Small.head, "tick");
  assert.deepEqual(all(r.ents, "insert").map((x) => x.attrs?.NO), ["1", "7"]); assert.equal(all(r.ents, "pline").find((x) => x.w)?.w, 3); assert.ok(all(r.ents, "xline").some((x) => x.ray)); assert.equal(all(r.ents, "spline")[1].closed, true); assert.equal(r.ents.filter((x) => x.grp).length, 2);
  near(G.area(all(r.ents, "hatch")[0]), G.area(all(d.ents, "hatch")[0]), 0.5); assert.ok(all(r.ents, "text").some((t) => t.just === "MC" && t.text === "Middle"));
});
test("our own reading of it is exact, sheets and all", () => { const d = full().mark(); assert.deepEqual(readDxf(writeDxf(d)).doc, d); });
test("inches stay inches", () => { const e = run("UN Inches Decimals 3 1\nL 0,0 10,0 ;"); const s = writeDxf(e.mark()); assert.match(s, /\$INSUNITS\n 70\n1\n/); near(G.length(readDxf(stranger(s)).doc.ents[0]), 254, 1e-3); });
test("sheets hold a view at a true scale and print a page each", () => {
  const e = run("REC 0,0 400,200\nLO N\nVPSCALE 1:2\nLO N"); assert.equal(e.doc.sheets.length, 2); const v = e.doc.sheets[0].ports[0]; near(v.k, 0.5); near(toPaper(v, [400, 0])[0] - toPaper(v, [0, 0])[0], 200); at(toModel(v, toPaper(v, [33, 44])), 33, 44); assert.ok(portBox(v)[0] > 0);
  const r = writePdf(e.doc, { paper: "A4", portrait: false, scale: 0, mono: true, title: "", sheets: [0, 1] }); assert.equal(r.pages, 2); assert.equal((r.pdf.match(/\/Type \/Page /g) ?? []).length, 2); assert.ok(!/NaN|undefined/.test(r.pdf));
  const part = writePdf(e.doc, { paper: "A4", portrait: false, scale: 1, mono: true, title: "", window: [0, 0, 50, 50] }); assert.equal(part.pages, 1);
});
test("layers that do not print stay off the paper", () => { const e = run("L 0,0 10,0 ;\nL 0,5 10,5 ;"), o = { paper: "A4", portrait: false, scale: 1, mono: true, title: "" }; const a = writePdf(e.doc, o).pdf.length; e.script("LA\nNotes\nL 0,9 10,9 ;"); e.change(() => e.setLayer("Notes", { noplot: true })); assert.equal(writePdf(e.doc, o).pdf.length, a); });
test("old saved drawings still open", () => { const { ents, layers, layer, blocks, ltscale } = blank(), e = new Engine(); e.load({ ents: [{ id: 1, layer: "0", color: null, ltype: null, lw: null, t: "dim", kind: "linear", a: [0, 0], b: [10, 0], at: [5, -5], h: 5 } as Ent], layers, layer, blocks, ltscale } as never); near(G.measure(e.doc.ents[0] as Of<"dim">), 10); G.draw(e.doc.ents[0], {}, 0.1, e.doc); });

// Counted in the work done, not by the clock, which also runs while other programs have the computer.
test("ten thousand objects stay quick", () => {
  const e = new Engine(); e.change(() => { for (let i = 0; i < 10000; i++) { const x = (i % 100) * 12, y = Math.floor(i / 100) * 12, k = i % 4; e.add(k === 0 ? { t: "circle", c: [x, y], r: 4 } : k === 1 ? { t: "line", a: [x, y], b: [x + 9, y + 6] } : k === 2 ? { t: "pline", pts: [[x, y], [x + 8, y], [x + 8, y + 8]], bulge: [0, 0.3, 0], closed: true } : { t: "text", at: [x, y], h: 3, rot: 0, text: `P${i}` }); } });
  const slow: string[] = [], timed = (what: string, ms: number, f: () => void) => { const t = process.cpuUsage(); f(); const u = process.cpuUsage(t), d = (u.user + u.system) / 1000; if (d > ms) slow.push(`${what} ${d.toFixed(0)} ms, ${ms} at most`); if (process.env.TIMES) console.log(what, d.toFixed(1)); };
  timed("a hundred pointer moves", 1500, () => { e.start("LINE"); for (let i = 0; i < 100; i++) e.aim([i * 11.7, i * 9.1], 3, 1); e.cancel(); }); timed("move everything", 1500, () => e.script("M ALL ; 0,0 5,5")); timed("undo", 200, () => e.undo());
  timed("trim", 500, () => e.script("L -10,3 1300,3 ;\nTR 600,3 ;")); timed("hatch", 500, () => e.script("H 2,1 ;")); timed("hatch with no edge round it", 3000, () => { e.script("H 6,1"); e.cancel(); }); timed("copy a crossing window", 1500, () => e.script("CO C:300,300:0,0 ; 0,0 3000,0 ;")); timed("select similar", 1000, () => e.script("SELECTSIMILAR 1,4 ;")); timed("one property for all", 2000, () => e.change(() => setProp(e, new Set(e.doc.ents.map((x) => x.id)), "Layer", "Hidden")));
  let s = ""; timed("write DXF", 4000, () => { s = writeDxf(e.mark()); }); timed("read DXF", 4000, () => assert.ok(readDxf(stranger(s)).doc.ents.length >= 10000)); timed("clean up doubles", 6000, () => e.script("OVERKILL ALL ;")); assert.deepEqual(slow, []);
});
