/** Every command, typed as someone would, with what it should leave behind; then undone and redone. */
import assert from "node:assert/strict";
import { test } from "node:test";
import { COMMANDS, Engine, LTYPES, type Doc } from "./commands.ts";
import * as G from "./geom.ts";
import type { Ent } from "./geom.ts";
import { fakeModel } from "./fake.test.ts";
import { RIBBON } from "./ribbon.ts";

type Of<T extends Ent["t"]> = Extract<Ent, { t: T }>;
const all = <T extends Ent["t"]>(e: Engine, t: T) => e.doc.ents.filter((x) => x.t === t) as Of<T>[], last = (e: Engine) => e.doc.ents.at(-1)!;
const near = (a: number, b: number, d = 1e-6) => Math.abs(a - b) < d, at = (p: G.P, x: number, y: number) => near(p[0], x) && near(p[1], y);
const said = (e: Engine, w: RegExp) => e.log.some((l) => w.test(l.text));
// A plate with a hole, two lines that would meet, and a symbol with a blank to fill in.
const PLATE = "REC 0,0 40,20\nC 20,10 5", LINES = "L 60,0 100,0 ;\nL 60,10 60,40 ;", TAG = "ATTDEF\nNUMBER\nWhich number\n7\n0,50 3\nC 0,45 2\nB\nTag\nALL ; 0,45";
const FROM_TOP = "DRAFTSTD ASME T\nVIEWBASE T 0,0", W80 = "DLI 0,0 80,0 40,-10", signs = (e: Engine, k: string) => all(e, "sym").filter((x) => x.kind === k);
/** set up, what is typed, and whether it worked; "still" for commands that leave the drawing alone. */
const CASES: Record<string, [string, string, (e: Engine, was: Doc) => unknown, "still"?]> = {
  LINE: ["", "L 0,0 10,0 @5<90 C", (e) => all(e, "line").length === 3],
  PLINE: ["", "PL 0,0 W 2 10,0 A 10,10 L 0,10 C", (e) => { const p = all(e, "pline")[0]; return p.w === 2 && p.closed && near(p.bulge[1], 1); }],
  CIRCLE: ["", "C 3P 5,0 0,5 -5,0", (e) => { const c = all(e, "circle")[0]; return at(c.c, 0, 0) && near(c.r, 5); }],
  ARC: ["", "A 10,0 0,10 -10,0", (e) => { const a = all(e, "arc")[0]; return near(a.r, 10) && near(G.length(a), Math.PI * 10); }],
  RECTANG: ["", "REC C 2 0,0 20,10", (e) => near(G.area(last(e)), 200 - 4 * 2)],
  POLYGON: ["", "POL 6 0,0 I 10", (e) => all(e, "pline")[0].pts.length === 6 && near(G.length(last(e)), 60)],
  ELLIPSE: ["", "EL 0,0 20,0 5", (e) => { const x = all(e, "ellipse")[0]; return at(x.c, 10, 0) && near(x.ratio, 0.5); }],
  SPLINE: ["", "SPL 0,0 10,10 20,0 ;", (e) => all(e, "spline")[0].pts.length === 3],
  XLINE: ["", "XL H 0,5 ;", (e) => all(e, "xline")[0].a[1] === all(e, "xline")[0].b[1]],
  RAY: ["", "RAY 0,0 1,1 ;", (e) => all(e, "xline")[0].ray],
  POINT: ["", "PO 3,4 ;", (e) => at(all(e, "point")[0].at, 3, 4)],
  DIVIDE: ["L 0,0 30,0 ;", "DIV 10,0 3", (e) => all(e, "point").length === 2],
  MEASURE: ["L 0,0 30,0 ;", "ME 10,0 10", (e) => all(e, "point").length >= 2],
  HATCH: [PLATE, "H 2,2 ;", (e) => { const h = all(e, "hatch")[0]; return h.loops.length === 2 && near(G.area(h), 800 - Math.PI * 25, 0.5); }],
  BOUNDARY: [PLATE, "BO 2,2 ;", (e) => all(e, "pline").length > 1],
  DONUT: ["", "DO 4 8 0,0 ;", (e) => e.doc.ents.length > 0],
  REVCLOUD: ["", "REVCLOUD 0,0 60,40", (e) => all(e, "pline")[0].bulge.every((b) => b !== 0)],
  MOVE: [PLATE, "M 20,5 ; 0,0 @10,5", (e) => at(all(e, "circle")[0].c, 30, 15)],
  COPY: [PLATE, "CO 20,5 ; 0,0 A 4 50,0", (e) => all(e, "circle").length === 4 && at(all(e, "circle")[3].c, 170, 10)],
  ROTATE: [LINES, "RO 80,0 ; 60,0 R 0 90", (e) => at(all(e, "line")[0].b, 60, 40)],
  SCALE: [LINES, "SC 80,0 ; 60,0 R 40 20", (e) => at(all(e, "line")[0].b, 80, 0)],
  MIRROR: [LINES, "MI 80,0 ; 50,0 50,10 N", (e) => all(e, "line").length === 3 && last(e).t === "line" && at((last(e) as Of<"line">).a, 40, 0)],
  OFFSET: [PLATE, "O 2 25,10 30,10 ;", (e) => near((last(e) as Of<"circle">).r, 7)],
  TRIM: ["L 0,0 100,0 ;\nL 40,-10 40,10 ;", "TR 80,0 ;", (e) => at(all(e, "line")[0].b, 40, 0)],
  EXTEND: ["L 0,0 30,0 ;\nL 40,-10 40,10 ;", "EX 28,0 ;", (e) => at(all(e, "line")[0].b, 40, 0)],
  FILLET: [LINES, "F R 5 80,0 60,30", (e) => near(all(e, "arc")[0].r, 5) && at(all(e, "line")[0].a, 65, 0)],
  CHAMFER: [LINES, "CHA D 4 6 80,0 60,30", (e) => at(all(e, "line")[0].a, 64, 0) && at(all(e, "line")[1].a, 60, 6)],
  STRETCH: [PLATE, "S C:50,30:30,-5 ; 40,0 @10,0", (e) => near(G.area(all(e, "pline")[0]), 1000)],
  ARRAY: ["C 0,0 2", "AR L ; PO 0,20 4 ; ; ;", (e) => all(e, "circle").length === 4],
  ARRAYRECT: ["C 0,0 2", "ARRAYRECT L ; 3 2 10 20", (e) => all(e, "circle").length === 6],
  ARRAYPOLAR: ["C 10,0 2", "ARP L ; 0,0 6 ;", (e) => all(e, "circle").length === 6 && all(e, "circle").every((c) => near(G.len(c.c), 10))],
  ARRAYPATH: ["L 0,50 100,50 ;\nC 0,50 2", "ARRAYPATH L ; 50,50 ; ; 5 ;", (e) => all(e, "circle").length === 5 && all(e, "circle").every((c) => near(c.c[1], 50))],
  BREAK: ["L 0,0 100,0 ;", "BR 40,0 60,0", (e) => all(e, "line").length === 2],
  BREAKATPOINT: ["L 0,0 100,0 ;", "BREAKATPOINT 40,0 40,0", (e) => all(e, "line").length === 2 && near(all(e, "line").reduce((n, l) => n + G.length(l), 0), 100)],
  JOIN: ["L 0,0 10,0 10,10 ;", "J ALL ;", (e) => all(e, "pline").length === 1 && !all(e, "line").length],
  PEDIT: [PLATE, "PE 0,10 W 3 ;", (e) => all(e, "pline")[0].w === 3],
  MLINE: ["", "ML J Z S 10 0,0 100,0 100,50 ;", (e) => { const l = all(e, "pline"); return l.length === 2 && at(l[0].pts[1], 95, 5) && at(l[1].pts[1], 105, -5) && !!l[0].grp && l[0].grp === l[1].grp; }],
  BLEND: ["L 0,0 10,0 ;\nL 30,20 50,20 ;", "BLEND 9,0 31,20", (e) => { const p = all(e, "pline")[0], s = G.segs(p) as Extract<G.Seg, { k: "a" }>[]; const dir = (x: Extract<G.Seg, { k: "a" }>, t: number) => x.s + x.sweep * t + (Math.sign(x.sweep) * Math.PI) / 2; return at(p.pts[0], 10, 0) && at(p.pts[2], 30, 20) && near(Math.sin(dir(s[0], 0)), 0) && near(Math.sin(dir(s[0], 1) - dir(s[1], 0)), 0) && near(Math.sin(dir(s[1], 1)), 0); }],
  SOLID: ["", "SO 0,0 10,0 0,10 10,10", (e) => near(G.area(last(e)), 100)],
  NCOPY: [`${TAG}`, "NCOPY 2,45 0,45 50,45", (e) => all(e, "circle").length === 1 && at(all(e, "circle")[0].c, 50, 45)],
  SETBYLAYER: ["COL red\nL 0,0 10,0 ;", "SETBYLAYER ALL ;", (e) => last(e).color === null],
  DIMSPACE: ["DLI 0,0 20,0 10,10\nDLI 0,0 50,0 25,13\nDLI 0,0 80,0 40,31", "DIMSPACE 10,10 25,13 40,31 ; A", (e) => { const l = all(e, "dim").map((d) => d.at[1]); return near(l[0], 10) && near(l[1], 17) && near(l[2], 24); }],
  DIMTEDIT: [W80, "DIMTEDIT 60,-10 20,-30", (e) => at(all(e, "dim")[0].txt!, 20, -30) && at(all(e, "dim")[0].at, 20, -30)],
  DIMEDIT: [W80, "DED N\nabout <>\n60,-10 ;", (e) => all(e, "dim")[0].text === "about <>"],
  SCALETEXT: ["DT 0,0 5 0\nHello", "SCALETEXT 2,2 ; 8", (e) => all(e, "text")[0].h === 8],
  JUSTIFYTEXT: ["DT 0,0 5 0\nHello", "JUSTIFYTEXT 2,2 ; MC", (e) => { const t = all(e, "text")[0], b = G.bounds(t, {}); return t.just === "MC" && near(b[0], 0) && near(b[1], 0) && near(t.at[1], 2.5); }],
  TEXTALIGN: ["DT 0,0 5 0\nOne\nDT 7,-20 5 0\nTwo\nDT 3,-9 5 0\nThree", "TA ALL ; U 1,2 10", (e) => { const l = all(e, "text"); return at(l[1].at, 0, -20) && at(l[2].at, 0, -10); }],
  TXT2MTXT: ["DT 0,0 5 0\nOne\nDT 0,-9 5 0\nTwo", "TXT2MTXT ALL ;", (e) => all(e, "text").length === 1 && all(e, "text")[0].text === "One\nTwo"],
  TCASE: ["DT 0,0 5 0\nfirst part", "TCASE ALL ; T", (e) => all(e, "text")[0].text === "First Part"],
  TABLE: ["", "TB 3 2\nCuts\n0,0\nPart | Length | Many\nRail | 200 | 2", (e) => { const t = all(e, "table")[0]; return t.title === "Cuts" && t.rows[1][1] === "200" && t.rows[0].length === 3; }],
  TABLEDIT: ["TB 2 2\nBits\n0,0\na | b\nc | d", "TABLEDIT 0,0\nb2\n7\n+row\n;", (e) => { const t = all(e, "table")[0]; return t.rows[1][1] === "7" && t.rows.length === 3; }],
  LAYCUR: [`${W80}`, "LAYCUR 60,-10 ;", (e) => all(e, "dim")[0].layer === "0"],
  COPYTOLAYER: [`${PLATE}\n${W80}`, "COPYTOLAYER 25,10 ; 60,-10", (e) => all(e, "circle").length === 2 && all(e, "circle")[1].layer === "Dimensions"],
  LAYERSTATE: [`LA\nWalls\n${PLATE}\nLA\n0\nLAS S\nUsual\nLAYOFF 25,10`, "LAS R Usual", (e) => e.shown.length === 2],
  UNDO: ["", "L 0,0 1,0 ;\nUNDO M\nL 0,1 1,1 ;\nL 0,2 1,2 ;\nUNDO B\nL 0,3 1,3 ;\nL 0,4 1,4 ;\nL 0,5 1,5 ;\nUNDO 2", (e) => all(e, "line").map((l) => l.a[1]).join() === "0,3"],
  REGEN: [PLATE, "RE", () => true, "still"],
  EXPLODE: [PLATE, "X 0,10 ;", (e) => all(e, "line").length === 4],
  LENGTHEN: ["L 0,0 100,0 ;", "LEN T 150 90,0 ;", (e) => at(all(e, "line")[0].b, 150, 0)],
  ALIGN: ["L 0,0 10,0 ;", "AL L ; 0,0 50,50 10,0 50,60 N", (e) => at(all(e, "line")[0].b, 50, 60)],
  ERASE: [PLATE, "E 25,10 ;", (e) => !all(e, "circle").length],
  OOPS: [`${PLATE}\nE 25,10 ;`, "OOPS", (e) => all(e, "circle").length === 1],
  OVERKILL: ["L 0,0 50,0 ;\nL 20,0 80,0 ;\nL 0,0 50,0 ;", "OVERKILL ALL ;", (e) => all(e, "line").length === 1 && near(G.length(last(e)), 80)],
  REVERSE: ["L 0,0 50,0 ;", "REVERSE L ;", (e) => at(all(e, "line")[0].a, 50, 0)],
  MATCHPROP: [`${PLATE}\nCH 25,10 ; Colour\nred`, "MA 25,10 0,10 ;", (e) => all(e, "pline")[0].color === "#e8635a"],
  CHPROP: [PLATE, "CH ALL ; Colour\nBlue", (e) => e.doc.ents.every((x) => x.color === "#5b9cf5")],
  HATCHEDIT: [`${PLATE}\nH 2,2 ;`, "HE 2,2 P ANSI37 C 2 A 30 ;", (e) => { const h = all(e, "hatch")[0]; return h.pattern === "ANSI37" && h.scale === 2 && near(h.angle, Math.PI / 6); }],
  DRAWORDER: [PLATE, "DR 0,10 ; F", (e) => last(e).t === "pline"],
  GROUP: [PLATE, "GROUP ALL ;", (e) => e.doc.ents.every((x) => x.grp && x.grp === e.doc.ents[0].grp)],
  UNGROUP: [`${PLATE}\nGROUP ALL ;`, "UNGROUP 25,10 ;", (e) => e.doc.ents.every((x) => !x.grp)],
  TEXT: ["", "TEXT J MC 10,10 4 0\nHello", (e) => { const t = all(e, "text")[0]; return t.text === "Hello" && t.just === "MC" && t.h === 4; }],
  MTEXT: ["", "MT 0,50 40,0\nSome words that have to wrap", (e) => { const t = all(e, "text")[0]; return t.w === 40 && G.textRows(t).length > 1; }],
  TEXTEDIT: ["T 0,0 5 0\nOld", "ED 1,1\nNew", (e) => all(e, "text")[0].text === "New"],
  FIND: ["T 0,0 5 0\nM6 bolt", "FIND\nM6\nM8", (e) => all(e, "text")[0].text === "M8 bolt"],
  LEADER: ["", "LE 0,0 20,20 ;\nWeld here", (e) => all(e, "leader")[0].text === "Weld here"],
  DIM: [PLATE, "DIM 25,10 40,30", (e) => ["radius", "diameter"].includes(all(e, "dim")[0].kind)],
  DIMLINEAR: ["", "DLI 0,0 30,40 15,-10", (e) => near(G.measure(all(e, "dim")[0]), 30)],
  DIMALIGNED: ["", "DAL 0,0 30,40 0,30", (e) => near(G.measure(all(e, "dim")[0]), 50)],
  DIMRADIUS: [PLATE, "DRA 25,10 40,30", (e) => near(G.measure(all(e, "dim")[0]), 5)],
  DIMDIAMETER: [PLATE, "DDI 25,10 40,30", (e) => near(G.measure(all(e, "dim")[0]), 10)],
  DIMANGULAR: [LINES, "DAN ; 60,0 100,0 60,40 70,10", (e) => near(G.measure(all(e, "dim")[0]), 90)],
  DIMARC: ["A 10,0 0,10 -10,0", "DAR 0,10 0,20", (e) => near(G.measure(all(e, "dim")[0]), Math.PI * 10)],
  DIMORDINATE: ["", "DOR 30,40 50,41", (e) => near(G.measure(all(e, "dim")[0]), 40)],
  DIMCONTINUE: ["DLI 0,0 10,0 5,-10", "DCO 25,0 ;", (e) => { const d = all(e, "dim"); return d.length === 2 && near(G.measure(d[1]), 15) && near(d[1].at[1], -10); }],
  DIMBASELINE: ["DLI 0,0 10,0 5,-10", "DBA 25,0 ;", (e) => { const d = all(e, "dim"); return d.length === 2 && near(G.measure(d[1]), 25) && d[1].at[1] < -10; }],
  QDIM: ["L 0,0 0,10 ;\nL 20,0 20,10 ;\nL 50,0 50,10 ;", "QDIM ALL ; 25,-10", (e) => all(e, "dim").map((d) => Math.round(G.measure(d))).sort().join() === "20,30"],
  CENTERMARK: [PLATE, "CM 25,10 ;", (e) => all(e, "line").length >= 2 && all(e, "line").every((l) => l.layer === "Center")],
  CENTERLINE: ["L 0,0 50,0 ;\nL 0,20 50,20 ;", "CL 25,0 25,20", (e) => near((last(e) as Of<"line">).a[1], 10)],
  DIMSTYLE: ["", "D N\nSmall\nD C Text\n2\n;", (e) => e.doc.dim === "Small" && e.doc.dims.Small.h === 2],
  DIMUPDATE: ["DLI 0,0 10,0 5,-10\nD N\nSmall", "DIMUPDATE ALL ;", (e) => all(e, "dim")[0].style === "Small"],
  BLOCK: [PLATE, "B\nPlate\nALL ; 0,0", (e) => all(e, "insert").length === 1 && e.doc.blocks.Plate.ents.length === 2],
  INSERT: [`${PLATE}\nB\nPlate\nALL ; 0,0`, "I\nPlate\n100,0 2 90", (e) => { const i = all(e, "insert")[1]; return i.scale === 2 && near(i.rot, Math.PI / 2); }],
  BEDIT: [`${PLATE}\nB\nPlate\nALL ; 0,0`, "BE 0,10", (e) => e.doc.edit?.name === "Plate" && e.doc.ents.length === 2],
  BCLOSE: [`${PLATE}\nB\nPlate\nALL ; 0,0\nBE 0,10\nE 25,10 ;`, "BC S", (e) => !e.doc.edit && e.doc.blocks.Plate.ents.length === 1 && all(e, "insert").length === 1],
  ATTDEF: ["", "ATT\nNUMBER\nWhich number\n7\n0,50 3", (e) => all(e, "text")[0].tag === "NUMBER"],
  ATTEDIT: [TAG, "ATE 2,45\n12", (e) => all(e, "insert")[0].attrs?.NUMBER === "12"],
  RENAME: [`${PLATE}\nB\nPlate\nALL ; 0,0`, "REN S\nPlate\nBase", (e) => !!e.doc.blocks.Base && all(e, "insert")[0].name === "Base"],
  PURGE: [`${PLATE}\nB\nPlate\nALL ; 0,0\nE ALL ;`, "PU", (e) => !Object.keys(e.doc.blocks).length],
  EXTRUDE: [PLATE, "EXT 0,10 ; 5", (e) => said(e, /made extrude 5/), "still"],
  REVOLVE: [PLATE, "REV 0,10 ; 0,0 0,10 360", (e) => said(e, /made revolve 360/), "still"],
  FLATSHOT: ["", "FLATSHOT", (e) => said(e, /asked FLATSHOT/), "still"],
  DIST: ["", "DI 0,0 30,40", (e) => said(e, /50/), "still"],
  AREA: [PLATE, "AA O 0,10", (e) => said(e, /800/), "still"],
  LIST: [PLATE, "LI 25,10 ;", (e) => said(e, /5/), "still"],
  ID: ["", "ID 12,34", (e) => said(e, /12.*34/), "still"],
  LAYER: ["", "LA\nWalls", (e) => e.doc.layer === "Walls"],
  LAYMCUR: [`LA\nWalls\n${PLATE}\nLA\n0`, "LAYMCUR 25,10", (e) => e.doc.layer === "Walls"],
  LAYMCH: [`${PLATE}\nLA\nWalls\nL 60,0 100,0 ;`, "LAYMCH 25,10 ; 80,0", (e) => all(e, "circle")[0].layer === "Walls"],
  LAYISO: [PLATE, "LAYISO 25,10 ;", (e) => e.doc.layers.filter((l) => l.on && !l.locked).length === 1],
  LAYUNISO: [`${PLATE}\nLAYISO 25,10 ;`, "LAYUNISO", (e) => e.doc.layers.every((l) => l.on)],
  LAYOFF: [`LA\nWalls\n${PLATE}\nLA\n0`, "LAYOFF 25,10", (e) => !e.shown.length],
  LAYON: [`LA\nWalls\n${PLATE}\nLA\n0\nLAYOFF 25,10`, "LAYON", (e) => e.shown.length === 2],
  LAYFRZ: [`LA\nWalls\n${PLATE}\nLA\n0`, "LAYFRZ 25,10", (e) => e.doc.layers.some((l) => l.frozen)],
  LAYTHW: [`LA\nWalls\n${PLATE}\nLA\n0\nLAYFRZ 25,10`, "LAYTHW", (e) => e.shown.length === 2],
  LAYLCK: [PLATE, "LAYLCK 25,10", (e) => !e.free.length],
  LAYULK: [`${PLATE}\nLAYLCK 25,10`, "LAYULK", (e) => e.free.length === 2],
  LAYMRG: [`LA\nWalls\n${PLATE}\nLA\n0\nL 60,0 100,0 ;`, "LAYMRG 25,10 80,0", (e) => !e.doc.layers.some((l) => l.name === "Walls") && e.doc.ents.every((x) => x.layer === "0")],
  LAYDEL: [`LA\nWalls\n${PLATE}\nLA\n0\nL 60,0 100,0 ;`, "LAYDEL 25,10 Y", (e) => e.doc.ents.length === 1],
  COLOR: ["", "COL\nred", (e) => { e.script("C 0,0 5"); return last(e).color === "#e8635a"; }, "still"],
  LINETYPE: ["", "LT Hidden", (e) => { e.script("C 0,0 5"); return last(e).ltype === "Hidden"; }, "still"],
  LWEIGHT: ["", "LW 0.5", (e) => { e.script("C 0,0 5"); return last(e).lw === 0.5; }, "still"],
  LTSCALE: ["", "LTS 2", (e) => e.doc.ltscale === 2],
  SELECTALL: [PLATE, "SELECTALL", (e) => e.sel.size === 2, "still"],
  SELECTSIMILAR: [`${PLATE}\nC 100,0 9`, "SELECTSIMILAR 25,10 ;", (e) => e.sel.size === 2, "still"],
  QSELECT: [`${PLATE}\nC 100,0 9`, "QSELECT Circle Radius Above\n6", (e) => e.sel.size === 1, "still"],
  U: ["C 0,0 5", "U", (e) => !e.doc.ents.length, "still"], REDO: ["C 0,0 5\nU", "REDO", (e) => e.doc.ents.length === 1, "still"],
  COPYCLIP: [PLATE, "COPYCLIP ALL ;", (e) => e.clip?.ents.length === 2, "still"], COPYBASE: [PLATE, "COPYBASE 0,0 ALL ;", (e) => at(e.clip!.base, 0, 0), "still"],
  CUTCLIP: [PLATE, "CUTCLIP ALL ;", (e) => !e.doc.ents.length && e.clip?.ents.length === 2],
  PASTECLIP: [`${PLATE}\nCOPYBASE 0,0 ALL ;`, "PASTECLIP 100,0", (e) => at(all(e, "circle")[1].c, 120, 10)], PASTEORIG: [`${PLATE}\nCOPYCLIP ALL ;`, "PASTEORIG", (e) => at(all(e, "circle")[1].c, 20, 10)],
  ISOLATE: [PLATE, "ISOLATE 25,10 ;", (e) => e.shown.length === 1, "still"], HIDEOBJECTS: [PLATE, "HIDEOBJECTS 25,10 ;", (e) => e.shown.length === 1, "still"], UNISOLATE: [`${PLATE}\nHIDEOBJECTS 25,10 ;`, "UNISOLATE", (e) => e.shown.length === 2, "still"],
  ZOOM: ["", "Z E", (e) => said(e, /zoomed extents/), "still"], PAN: ["", "P 0,0 10,0", (e) => said(e, /zoomed .*by/), "still"],
  PLOT: ["", "PLOT", (e) => said(e, /asked PLOT/), "still"], DXFOUT: ["", "DXFOUT", (e) => said(e, /asked DXFOUT/), "still"], DXFIN: ["", "DXFIN", (e) => said(e, /asked DXFIN/), "still"], NEW: ["", "NEW", (e) => said(e, /asked NEW/), "still"],
  LAYOUT: [PLATE, "LO N", (e) => e.tab === 0 && e.doc.sheets[0].ports.length === 1],
  PAGESETUP: ["LO N", "PAGESETUP A4 P N", (e) => { const s = e.doc.sheets[0]; return s.paper === "A4" && s.portrait && !s.block; }],
  TITLEBLOCK: ["LO N", "TITLEBLOCK Title\nBracket\n;", (e) => e.doc.sheets[0].title.Title === "Bracket"],
  MVIEW: ["LO N", "MV 20,20 100,100", (e) => e.doc.sheets[0].ports.length === 2], VPSCALE: ["LO N", "VPSCALE 1:50", (e) => near(e.doc.sheets[0].ports[0].k, 0.02)],
  ORTHO: ["", "ORTHO", (e) => e.modes.ortho, "still"], OSNAP: ["", "OSNAP", (e) => !e.modes.osnap, "still"], GRID: ["", "GRID", (e) => !e.modes.grid, "still"], SNAP: ["", "SN", (e) => e.modes.snap, "still"], POLAR: ["", "POLAR", (e) => !e.modes.polar, "still"],
  DSETTINGS: ["", "DS Clear Endpoint ;", (e) => Object.values(e.snaps).filter(Boolean).length === 1, "still"], POLARANG: ["", "POLARANG 30", (e) => e.polarStep === 30, "still"], PICKSTYLE: ["", "PICKSTYLE", (e) => !e.groups, "still"],
  UNITS: ["L 0,0 254,0 ;", "UN Inches Decimals 3 1 Y", (e) => e.doc.units.unit === "in" && near(G.length(last(e)), 10)], PTYPE: ["", "PTYPE 3 5", (e) => e.doc.ptype === 3 && e.doc.psize === 5],
  VIEWBASE: ["", "VIEWBASE SE 0,0", (e) => all(e, "insert").length === 4 && e.doc.blocks["*V1"].view?.title === "Front"],
  VIEWPROJ: [FROM_TOP, "VIEWPROJ V1 0,-120 ;", (e) => e.doc.blocks["*V2"].view?.title === "Front"],
  VIEWSECTION: [FROM_TOP, "VIEWSECTION V1 F -45,0 45,0 0,-90", (e) => e.doc.blocks["*V2"].ents.some((x) => x.t === "hatch")],
  VIEWDETAIL: [FROM_TOP, "VIEWDETAIL V1 25,15 12 4 200,0", (e) => e.doc.blocks["*V2"].view?.scale === 4],
  VIEWBREAK: [FROM_TOP, "VIEWBREAK V1 -10,0 14,0", (e) => { const b = e.doc.blocks["*V1"].view!.box; return b[2] - b[0] < 65; }],
  VIEWEDIT: ["VIEWBASE F 0,0", "VIEWEDIT V1 H N ;", (e) => !e.doc.blocks["*V1"].ents.some((x) => x.layer === "Hidden")],
  VIEWUPDATE: [FROM_TOP, "VIEWUPDATE", (e) => said(e, /as it is now/), "still"],
  DRAFTSTD: ["", "DRAFTSTD ASME T", (e) => e.doc.std?.rules === "asme" && e.doc.std.angle === 3],
  GENTOL: ["", "GENTOL\nISO 2768-m", (e) => e.doc.std?.general === "ISO 2768-m"],
  DIMTOL: [W80, "DIMTOL 40,-10 ; A 0.2 -0.1", (e) => { const t = all(e, "dim")[0].tol; return t?.up === 0.2 && t.low === -0.1; }],
  TOLERANCE: [PLATE, "TOL 25,10 60,30\nposition ⌀0.1 (M) A B C", (e) => signs(e, "frame")[0].text === "⌖|⌀0.1Ⓜ|A|B|C"],
  DATUM: [PLATE, "DATUM\nA\n0,0 0,-15", (e) => signs(e, "datum")[0].text === "A"],
  DATUMTARGET: [PLATE, "DATUMTARGET 10,5 -20,20\nA1\n⌀6", (e) => signs(e, "target")[0].text === "⌀6|A1"],
  FINISH: [PLATE, "FINISH 10,20 10,30\nRa 1.6|milled", (e) => signs(e, "finish")[0].text === "Ra 1.6|milled|removed" && !signs(e, "finish")[0].rot],
  WELD: [PLATE, "WELD 40,0 60,20\nfillet 6 50-100|around", (e) => signs(e, "weld")[0].pts.length === 1],
  TOLCHECK: [`${PLATE}\nDATUM\nA\n0,0 0,-15`, "TOLCHECK", (e) => said(e, /Datum A is marked but no frame/), "still"],
  STACKUP: ["DLI 0,0 80,0 40,-10\nDLI 0,0 30,0 15,-20\nDIMTOL ALL ; E 0.1", "STACKUP 40,-10 S 15,-20 ; 100,0", (e) => { const r = all(e, "table")[0].rows; return r.at(-2)![4] === "49.8" && r.at(-2)![5] === "50.2" && said(e, /Nominal 50/) && said(e, /√\(0\.1² \+ 0\.1²\) = ±0\.1414/); }],
  DIMSET: ["", "DIMSET B 0,0 20,0 50,0 ; 25,-10", (e) => all(e, "dim").map((d) => G.measure(d)).join() === "20,50"],
  DIMHOLE: [FROM_TOP, "DIMHOLE 29,15 60,45", (e) => all(e, "leader")[0].text === "2X ⌀8 THRU"],
  HOLETABLE: [FROM_TOP, "HOLETABLE V1 ; 200,0", (e) => all(e, "table")[0].rows.length === 4],
  PARTSLIST: [FROM_TOP, "PARTSLIST 200,100", (e) => all(e, "table")[0].rows.length === 4 && e.doc.parts?.length === 2],
  BALLOON: [FROM_TOP, "BALLOON -16,18 -50,60 ;", (e) => signs(e, "balloon")[0].text === "2"],
  MAKEDRAWING: ["", "MAKEDRAWING ONe\nbase\n;", (e) => e.doc.sheets[0].part === "base" && all(e, "dim").length > 5 && !all(e, "dim").some((d) => !d.tie) && said(e, /Every face, hole and radius seen has its size/)],
  AUTODIM: ["VIEWBASE T 0,0", "AUTODIM W C ;", (e) => all(e, "dim").length > 3 && all(e, "leader").length === 2 && said(e, /sizes and 2 notes placed/)],
  DIMCHECK: ["VIEWBASE T 0,0\nDLI END -40,-25 END 40,-25 0,-40", "DIMCHECK", (e) => said(e, /No size for the holes ⌀8 \(2 alike\)/) && !said(e, /right face is/), "still"],
  THREAD: ["VIEWBASE T 0,0\nAUTODIM ;", "THREAD L ;\nM9x1", (e) => all(e, "leader").some((l) => l.text === "2× M9×1 THRU")],
  TEMPLATE: ["LO N\nTITLEBLOCK Company\nTessel works\n;", "TEMPLATE U\nHouse\n", (e) => e.doc.sheets[0].title.Company === "House of brackets" && e.doc.sheets[0].title["Drawn by"] === "RJ"],
  REVISION: ["LO N", "REVISION\nA\nFirst issue\nRJ", (e) => e.doc.sheets[0].revs?.[0].text === "First issue" && e.doc.sheets[0].title.Revision === "A"],
};
const board = () => { const e = new Engine(); e.model = fakeModel({ which: "before" }); e.shell = { store: { all: () => [{ name: "House", paper: "A3", portrait: false, block: true, title: { Company: "House of brackets", "Drawn by": "RJ" } }], put: () => {} }, zoom: (h) => e.print(`zoomed ${typeof h === "string" ? h : JSON.stringify(h)}`), solid: (k, _l, v) => `made ${k} ${v}`, action: undefined }; return e; };

for (const [name, [first, typed, good, still]] of Object.entries(CASES)) test(`${name}: ${COMMANDS[name]?.[0]}`, () => {
  const e = board(); e.script(first); assert.equal(e.ask, null, `setup asks: ${e.ask?.msg}`); assert.ok(!e.log.some((l) => l.kind === "bad"), e.log.find((l) => l.kind === "bad")?.text);
  // The window's own dialogs only answer to commands that ask for them.
  if (["PLOT", "DXFOUT", "DXFIN", "NEW", "FLATSHOT"].includes(name)) e.shell.action = (n) => e.print(`asked ${n}`);
  const was = structuredClone(e.mark()), held = e.mark(), log = e.log.length; e.script(typed);
  const talk = () => e.log.slice(log).map((l) => l.text).join(" | ");
  assert.equal(e.ask, null, `still asks: ${e.ask?.msg} (${talk()})`); assert.ok(!e.log.slice(log).some((l) => l.kind === "bad"), talk());
  const now = structuredClone(e.mark()); assert.ok(good(e, was), `${talk()}\n${JSON.stringify(e.doc.ents.slice(-3))}`); assert.deepEqual(held, was, "an old drawing was changed in place");
  if (name === "UNDO") return; if (still) return void (name === "U" || name === "REDO" || assert.deepEqual(now, was));
  assert.notDeepEqual(now, was); e.undo(); if (typed.includes("\nD C")) e.undo(); assert.deepEqual(e.doc, was); e.redo(); if (typed.includes("\nD C")) e.redo(); assert.deepEqual(e.doc, now);
});

test("every command is tested here and has a place in the ribbon", () => {
  const there = RIBBON.flatMap((r) => [...r.buttons, ...r.more.flatMap(([, l]) => l)]);
  assert.deepEqual(Object.keys(COMMANDS).filter((n) => !CASES[n]), []); assert.deepEqual(Object.keys(COMMANDS).filter((n) => !there.includes(n)), []); assert.equal(new Set(there).size, there.length);
  assert.ok(Object.keys(LTYPES).length > 5);
});
test("what AutoCAD has and this does not says what to use instead", () => {
  const e = new Engine(); for (const [n, w] of [["UCS", /ROTATE/], ["-XREF", /paste/], ["wipeout", /TRIM/]] as const) { e.start(n); const l = e.log.at(-1)!; assert.equal(l.kind, "bad"); assert.match(l.text, w); } e.start("NOSUCH"); assert.match(e.log.at(-1)!.text, /Unknown/);
});
test("a line pasted in one go runs word by word", () => { const e = new Engine(); e.type("L 0,0 10,0 ;"); assert.equal(e.doc.ents.length, 1); e.type("E ALL ;"); assert.equal(e.doc.ents.length, 0); });
