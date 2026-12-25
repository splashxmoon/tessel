/** Drawings in and out: DXF, PDF, and outlines turned into a solid model's script. */
import { blank, LTYPES, UNIT_MM, type Doc, type Layer } from "./commands.ts";
export { PAPERS } from "./sheet.ts";
import { frame, PAPERS, portBox, sayScale, size, toPaper, type Sheet } from "./sheet.ts";
import { cells, KINDS, readFrame, writeFrame } from "./gdt.ts";
import * as G from "./geom.ts";
import type { Ent, P, Shape } from "./geom.ts";
import { helvetica } from "./glyphs.ts";
import { NO_DASH } from "./paint.ts";
import type { Logo } from "./template.ts";

const deg = (r: number) => (r * 180) / Math.PI, rad = (d: number) => (d * Math.PI) / 180;
const n6 = (n: number) => (Math.abs(n) < 1e-9 ? "0.0" : Number(n.toFixed(6)).toString()).replace(/^(-?\d+)$/, "$1.0");

// ---- AutoCAD's numbered colours ----

const ACI: [number, number, number][] = Array.from({ length: 256 }, (_, i) => {
  const base: [number, number, number][] = [[0, 0, 0], [255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255], [255, 255, 255], [128, 128, 128], [192, 192, 192]];
  if (i < 10) return base[i];
  if (i >= 250) { const g = [51, 91, 132, 173, 214, 255][i - 250]; return [g, g, g]; }
  const h = (Math.floor((i - 10) / 10) * 15) / 60, v = [255, 189, 129, 104, 79][Math.floor((i % 10) / 2)], low = i % 2 ? v / 2 : 0, k = Math.floor(h), f = h - k;
  const up = low + (v - low) * f, down = v - (v - low) * f;
  return ([[v, up, low], [down, v, low], [low, v, up], [low, down, v], [up, low, v], [v, low, down]] as [number, number, number][])[k].map(Math.round) as [number, number, number];
});
const rgb = (c: string): [number, number, number] => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16)) as [number, number, number];
const hex = (c: number[]) => `#${c.map((n) => n.toString(16).padStart(2, "0")).join("")}`;
export function toAci(c: string): number {
  const [r, g, b] = rgb(c); let best = 7, d = Infinity;
  for (let i = 1; i < 256; i++) { const q = ACI[i], e = (q[0] - r) ** 2 + (q[1] - g) ** 2 + (q[2] - b) ** 2; if (e < d) { d = e; best = i; } }
  return best;
}

// ---- DXF out (AutoCAD 2004, with real dimensions, hatches, curves and symbols) ----

const plain = (s: string) => s.replace(/⌀/g, "%%c").replace(/°/g, "%%d").replace(/±/g, "%%p").replace(/[^\x20-\x7e]/g, (c) => `\\U+${c.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0")}`);
const wide = (s: string) => s.replace(/[\\{}]/g, "\\$&").replace(/\n/g, "\\P").replace(/[^\x20-\x7e]/g, (c) => `\\U+${c.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0")}`);
const safe = (s: string) => plain(s.replace(/[<>/\\":;?*|=`,]/g, "_").trim()).slice(0, 250) || "_";
const true24 = (c: string) => parseInt(c.slice(1), 16);
const MODEL = "*Model_Space", PAPER = "*Paper_Space", UNIT_NO = { mm: 4, cm: 5, m: 6, in: 1, ft: 2 } as const, WTS = [0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200, 211];
const HEADS = { arrow: "", open: "_OPEN30", tick: "_ARCHTICK", dot: "_DOT", none: "_NONE" } as const;
// Feature control frames, in the letters of the gdt font that other programs draw them with.
const MODS: [string, string][] = [["Ⓜ", "m"], ["Ⓛ", "l"], ["Ⓢ", "s"], ["Ⓟ", "p"], ["⌀", "n"]];
export function toFcf(text: string): string {
  const say = (s: string) => [...s].map((c) => { const m = MODS.find(([k]) => k === c); if (m) return `{\\Fgdt;${m[1]}}`; const n = "ⒻⓉⓊⒺⓇ".indexOf(c); return n < 0 ? plain(c) : `(${"FTUER"[n]})`; }).join("");
  return readFrame(text).map((r) => [`{\\Fgdt;${KINDS[r.kind].font}}`, ...cells(r).slice(1).map(say)].join("%%v")).join("^J");
}
export function fromFcf(s: string): string {
  const rows = s.split(/\^J|\n/).filter((r) => r.replace(/%%v/gi, "").trim()).map((r) => r.replace(/\{?\\Fgdt(?:\.shx)?(?:\|[^;]*)?;([a-z])\}?/gi, (_, c: string) => Object.values(KINDS).find((k) => k.font === c)?.sign ?? MODS.find(([, m]) => m === c)?.[0] ?? c).replace(/(?:%%v)+/gi, "|").replace(/\|\s*$/, "")); const text = unplain(rows.join("\n")).replace(/[{}]/g, "");
  try { return writeFrame(readFrame(text)); } catch { return text; }
}
export function writeDxf(whole: Doc): string {
  // Halfway through editing a symbol, the drawing itself is saved, with the symbol as it is now.
  const { edit, ...rest } = whole, doc: Doc = edit ? { ...rest, ents: edit.ents, blocks: { ...whole.blocks, [edit.name]: { base: whole.blocks[edit.name]?.base ?? [0, 0], ents: whole.ents } } } : whole;
  const o: string[] = []; let hand = 0x100;
  const g = (...v: (string | number)[]) => { for (let i = 0; i < v.length; i += 2) o.push(String(v[i]).padStart(3), String(v[i + 1])); }, next = () => (hand++).toString(16).toUpperCase();
  const pt = (p: P, k = 10) => g(k, n6(p[0]), k + 10, n6(p[1]), k + 20, "0.0"), ld = (c: string) => true24(c), weight = (mm: number) => WTS.reduce((a, b) => (Math.abs(b - mm * 100) < Math.abs(a - mm * 100) ? b : a));
  // The exact drawing travels along in comments, which other programs skip.
  const own = JSON.stringify(whole).replace(/[^\x20-\x7e]/g, (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, "0")}`);
  const real = (l: Ent[]) => l.filter((e) => e.t !== "insert" || doc.blocks[e.name]), ents = real(doc.ents), all = { b: [Infinity, Infinity, -Infinity, -Infinity] as G.Box };
  for (const e of ents) { const x = G.bounds(e, doc.blocks, doc); if (x[0] <= x[2]) all.b = [Math.min(all.b[0], x[0]), Math.min(all.b[1], x[1]), Math.max(all.b[2], x[2]), Math.max(all.b[3], x[3])]; } const b: G.Box = all.b[0] <= all.b[2] ? all.b : [0, 0, 100, 100];
  // Names must differ whatever their capitals.
  const names = (l: string[], as = (n: string) => n) => { const used = new Set<string>(), m = new Map<string, string>(); for (const n of l) { let s = safe(as(n)), i = 1; while (used.has(s.toUpperCase())) s = `${safe(as(n))}_${i++}`; used.add(s.toUpperCase()); m.set(n, s); } return (n: string) => m.get(n) ?? safe(n); };
  const L = names(doc.layers.map((l) => l.name)), B = names(Object.keys(doc.blocks), (n) => doc.blocks[n].view?.title ?? n), D = names(Object.keys(doc.dims)), used = new Set(Object.values(doc.dims).map((d) => HEADS[d.head]).filter(Boolean));
  const rec: Record<string, string> = {}; const sheets = doc.sheets ?? [], papers = sheets.length > 1 ? [PAPER, ...sheets.slice(1).map((_, i) => `${PAPER}${i}`)] : [PAPER], layouts: Record<string, string> = {}; for (const n of [MODEL, ...papers, ...used, ...Object.keys(doc.blocks)]) rec[n] = next(); for (const n of [MODEL, ...papers]) layouts[n] = next();
  // The frames of views stay off the paper, as AutoCAD users have them.
  let vports = "Viewports"; while (doc.layers.some((l) => l.name.toLowerCase() === vports.toLowerCase())) vports += "_";
  const dims: { name: string; rec: string; e: Extract<Ent, { t: "dim" }> }[] = [], signs: { name: string; rec: string; e: Ent }[] = [], handles = new Map<number, string>(), bunch = new Map<number, string>();

  // Entities first, into their own lists, since dimensions add blocks as they go.
  const into = (f: () => void): string[] => { const from = o.length; f(); return o.splice(from); };
  const put = (e: Ent, owner: string, paper = false) => {
    const head = (t: string, sub: string) => { const h = next(); if (!handles.has(e.id) && owner === rec[MODEL]) handles.set(e.id, h); g(0, t, 5, h); if (e.grp && owner === rec[MODEL]) { if (!bunch.has(e.grp)) bunch.set(e.grp, next()); g(102, "{ACAD_REACTORS", 330, bunch.get(e.grp)!, 102, "}"); } g(330, owner, 100, "AcDbEntity"); if (paper) g(67, 1); g(8, L(e.layer)); if (e.ltype) g(6, e.ltype.toUpperCase()); if (e.color) g(62, toAci(e.color)); if (e.lts) g(48, n6(e.lts)); if (e.lw !== null) g(370, weight(e.lw)); if (e.color) g(420, ld(e.color)); g(100, sub); return h; };
    const poly = (pts: P[], closed: boolean, bulge?: number[], w = 0) => { if (pts.length < 2) return; head("LWPOLYLINE", "AcDbPolyline"); g(90, pts.length, 70, closed ? 1 : 0); if (w) g(43, n6(w)); pts.forEach((p, i) => { g(10, n6(p[0]), 20, n6(p[1])); if (bulge?.[i]) g(42, n6(bulge[i])); }); };
    const words = (t: G.Words) => t.text.split("\n").forEach((l, i) => { if (!l) return; const p = G.add(t.at, G.polar([0, 0], t.rot - Math.PI / 2, i * t.h * 1.5)); head("TEXT", "AcDbText"); pt(p); g(40, n6(t.h), 1, plain(l), 50, n6(deg(t.rot))); if (t.align) { g(72, t.align === 1 ? 2 : 1); pt(p, 11); } g(100, "AcDbText"); });
    const loose = (l: G.Drawn[]) => { for (const d of l) { d.lines.forEach((x) => poly(x, false)); d.fills.forEach((f) => { if (f.length === 3 || f.length === 4) { head("SOLID", "AcDbTrace"); [f[0], f[1], f[3] ?? f[2], f[2]].forEach((p, i) => pt(p, 10 + i)); } else fill([f], "SOLID", 1, 0); }); G.wordsOf(d).forEach(words); } }, pointer = (pts: P[], style?: string) => { const s = doc.dims[style ?? "Standard"] ?? G.STANDARD; head("LEADER", "AcDbLeader"); g(3, doc.dims[style ?? "Standard"] ? D(style ?? "Standard") : "Standard", 71, 1, 72, 0, 73, 3, 74, 0, 75, 0, 40, n6(s.h), 41, n6(s.h), 76, pts.length); pts.forEach((p) => pt(p)); };
    const fill = (loops: P[][], pattern: string, scale: number, angle: number) => {
      const solid = pattern === "SOLID"; head("HATCH", "AcDbHatch"); g(10, "0.0", 20, "0.0", 30, "0.0", 210, "0.0", 220, "0.0", 230, "1.0", 2, pattern, 70, solid ? 1 : 0, 71, 0, 91, loops.length);
      loops.forEach((l, i) => { g(92, i ? 18 : 3, 72, 0, 73, 1, 93, l.length); l.forEach((p) => g(10, n6(p[0]), 20, n6(p[1]))); g(97, 0); }); g(75, 0, 76, 1);
      if (!solid) { const list = G.PATTERNS[pattern] ?? G.PATTERNS.ANSI31; g(52, n6(deg(angle)), 41, n6(scale), 77, 0, 78, list.length); list.forEach((x, i) => { const a = rad(x.a) + angle, u = G.polar([0, 0], a, 1), n = G.left(u), gap = x.gap * scale, dash = x.dash?.map((q) => q * scale), base = G.mul(n, pattern === "ANSI32" && i ? gap / 3 : 0), off = G.add(G.mul(n, gap), G.mul(u, dash ? (dash[0] + dash[1]) / 2 : 0)); g(53, n6(deg(a)), 43, n6(base[0]), 44, n6(base[1]), 45, n6(off[0]), 46, n6(off[1]), 79, dash ? 2 : 0); if (dash) g(49, n6(dash[0]), 49, n6(-dash[1])); }); }
      g(98, 0);
    };
    switch (e.t) {
      case "line": head("LINE", "AcDbLine"); pt(e.a); pt(e.b, 11); break;
      case "xline": head(e.ray ? "RAY" : "XLINE", e.ray ? "AcDbRay" : "AcDbXline"); pt(e.a); pt(G.unit(G.sub(e.b, e.a)), 11); break;
      case "circle": head("CIRCLE", "AcDbCircle"); pt(e.c); g(40, n6(e.r)); break;
      case "arc": head("ARC", "AcDbCircle"); pt(e.c); g(40, n6(e.r), 100, "AcDbArc", 50, n6(deg(G.norm(e.s))), 51, n6(deg(G.norm(e.e)))); break;
      case "pline": poly(e.pts, e.closed, e.bulge, e.w); break;
      case "ellipse": { const turn = e.ratio > 1, m = turn ? G.mul(G.left(e.major), e.ratio) : e.major, whole = G.isClosed(e), s = whole ? 0 : G.norm(e.s - (turn ? Math.PI / 2 : 0)); head("ELLIPSE", "AcDbEllipse"); pt(e.c); pt(m, 11); g(210, "0.0", 220, "0.0", 230, "1.0", 40, n6(turn ? 1 / e.ratio : e.ratio), 41, n6(s), 42, n6(whole ? G.TAU : s + G.turn(e.s, e.e))); break; }
      case "spline": { const c = G.beziers(e.pts, e.closed), n = (c.length - 1) / 3, knots = [0, 0, 0, 0, ...Array.from({ length: n - 1 }, (_, i) => [i + 1, i + 1, i + 1]).flat(), n, n, n, n]; head("SPLINE", "AcDbSpline"); g(210, "0.0", 220, "0.0", 230, "1.0", 70, e.closed ? 9 : 8, 71, 3, 72, knots.length, 73, c.length, 74, e.pts.length, 42, "0.0000001", 43, "0.0000001", 44, "0.0000000001"); knots.forEach((k) => g(40, n6(k))); c.forEach((p) => pt(p)); e.pts.forEach((p) => pt(p, 11)); break; }
      case "point": head("POINT", "AcDbPoint"); pt(e.at); break;
      case "text": {
        const j = e.just ?? "L", h = j.length > 1 ? { L: 0, C: 1, R: 2 }[j[1] as "L"] : { L: 0, C: 1, R: 2 }[j as "L"], v = j.length > 1 ? (j[0] === "T" ? 3 : 2) : 0, line = G.layText(e);
        if (e.tag) { head("ATTDEF", "AcDbText"); pt(line.at); g(40, n6(e.h), 1, plain(e.text.replace(/\n/g, " ")), 50, n6(deg(e.rot))); if (h || v) { g(72, h); pt(e.at, 11); } g(100, "AcDbAttributeDefinition", 280, 0, 3, plain(e.prompt || e.tag), 2, safe(e.tag).replace(/ /g, "_"), 70, 0); if (v) g(74, v); break; }
        if (!line.text.includes("\n") && !e.w) { head("TEXT", "AcDbText"); pt(line.at); g(40, n6(e.h), 1, plain(e.text), 50, n6(deg(e.rot))); if (h || v) { g(72, h); pt(e.at, 11); } g(100, "AcDbText"); if (v) g(73, v); break; }
        const top = j[0] === "M" && j.length > 1 ? e.at : j.length > 1 ? e.at : G.add(e.at, G.polar([0, 0], e.rot + Math.PI / 2, e.h)), s = wide(e.text), parts = s.match(/[\s\S]{1,240}/g) ?? [""]; head("MTEXT", "AcDbMText"); pt(top); g(40, n6(e.h), 41, n6(e.w ?? 0), 71, (v === 2 ? 4 : 1) + h, 72, 1); parts.slice(0, -1).forEach((x) => g(3, x)); g(1, parts.at(-1)!, 50, n6(deg(e.rot)), 73, 2, 44, "0.9"); break;
      }
      case "insert": {
        const tags = doc.blocks[e.name].ents.filter((x) => x.t === "text" && x.tag) as Extract<Ent, { t: "text" }>[], h = head("INSERT", "AcDbBlockReference"); if (tags.length) g(66, 1); g(2, B(e.name)); pt(e.at); g(41, n6(e.scale), 42, n6(e.flip ? -e.scale : e.scale), 43, n6(e.scale), 50, n6(deg(e.rot)));
        if (tags.length) { const at = G.unpack({ ...e, attrs: undefined }, { [e.name]: { ...doc.blocks[e.name], ents: tags } }) as typeof tags; at.forEach((x) => { const w = G.layText({ ...x, text: e.attrs?.[x.tag!] ?? x.text, just: "L" }); g(0, "ATTRIB", 5, next(), 330, h, 100, "AcDbEntity", 8, L(x.layer), 100, "AcDbText"); pt(w.at); g(40, n6(w.h), 1, plain(w.text.replace(/\n/g, " ")), 50, n6(deg(w.rot)), 100, "AcDbAttribute", 280, 0, 2, safe(x.tag!).replace(/ /g, "_"), 70, 0); }); g(0, "SEQEND", 5, next(), 330, h, 100, "AcDbEntity", 8, L(e.layer)); } break;
      }
      case "hatch": fill(e.loops, e.pattern, e.scale, e.angle); break;
      case "leader": {
        // Signs in the note are lines, drawn after those of the arrow itself.
        const d = G.draw(e, doc.blocks, 0.01, doc)[0], bare = G.draw({ ...e, text: "" }, doc.blocks, 0.01, doc)[0]; pointer(e.pts, e.style); loose([{ ...d, lines: d.lines.slice(bare.lines.length), fills: d.fills.slice(bare.fills.length) }]); break;
      }
      case "sym": case "table": {
        // A frame is a frame to other programs too. The other signs have no record of their own there: they go out as nameless blocks.
        if (e.t === "sym" && e.kind === "frame") { let said = ""; try { said = toFcf(e.text); } catch { /* drawn as lines */ } if (said) { const from = e.pts.at(-1); if (from) { const b = G.bounds({ ...e, pts: [] }, doc.blocks, doc); pointer([...e.pts, from[0] > (b[0] + b[2]) / 2 ? [b[2], e.at[1]] : e.at], e.style); } head("TOLERANCE", "AcDbFcf"); g(3, doc.dims[e.style ?? "Standard"] ? D(e.style ?? "Standard") : "Standard"); pt(e.at); g(1, said); pt([1, 0], 11); break; } }
        const name = `*U${signs.length + 1}`; signs.push({ name, rec: next(), e }); head("INSERT", "AcDbBlockReference"); g(2, name); pt([0, 0]); break;
      }
      case "dim": {
        // An arc's length has no plain record of its own: it goes out as lines and words.
        if (e.kind === "arc") { loose([G.drawDim(e, doc.dims[e.style ?? "Standard"])]); break; }
        const st = doc.dims[e.style ?? "Standard"] ?? G.STANDARD, k = { linear: 0, aligned: 1, diameter: 3, radius: 4, angular: 5, ordinate: 6 }[e.kind], x = e.kind === "ordinate" && G.ordinateX(e) ? 64 : 0, name = `*D${dims.length + 1}`, block = { name, rec: next(), e }; dims.push(block); const d = G.drawDim(e, st), says = G.dimWords(e, st), mid = d.lines.length || d.text ? G.add(says.at, G.polar([0, 0], says.rot + Math.PI / 2, says.h / 2)) : e.at;
        head("DIMENSION", "AcDbDimension"); g(2, name); const n = e.kind === "aligned" ? G.left(G.unit(G.sub(e.b, e.a))) : G.left(G.polar([0, 0], e.rot ?? (G.upright(e) ? Math.PI / 2 : 0), 1));
        const line = G.add(e.b, G.mul(n, G.dot(G.sub(e.at, e.b), n))), u = G.unit(G.sub(e.at, e.a)), r = G.dist(e.a, e.b); pt(e.kind === "ordinate" ? (e.c ?? [0, 0]) : e.kind === "radius" ? e.a : e.kind === "diameter" ? G.sub(e.a, G.mul(u, r)) : e.kind === "angular" ? e.at : line); pt(mid, 11);
        g(70, k + 32 + x + (e.txt ? 128 : 0), 1, e.lost ? plain(`${e.text ?? "<>"} (lost)`) : e.text ? plain(e.text) : "", 71, 5, 42, n6(e.kind === "angular" ? rad(G.measure(e)) : G.measure(e) * st.times), 3, doc.dims[e.style ?? "Standard"] ? D(e.style ?? "Standard") : "Standard");
        if (e.kind === "linear" || e.kind === "aligned") { g(100, "AcDbAlignedDimension"); pt(e.a, 13); pt(e.b, 14); if (e.kind === "linear") g(50, n6(deg(e.rot ?? (G.upright(e) ? Math.PI / 2 : 0))), 100, "AcDbRotatedDimension"); }
        else if (e.kind === "radius" || e.kind === "diameter") { g(100, e.kind === "radius" ? "AcDbRadialDimension" : "AcDbDiametricDimension"); pt(G.add(e.a, G.mul(u, r)), 15); g(40, n6(Math.max(0, G.dist(e.at, e.a) - r))); }
        else if (e.kind === "angular") { g(100, "AcDb3PointAngularDimension"); pt(e.a, 13); pt(e.b, 14); pt(e.c!, 15); }
        else { g(100, "AcDbOrdinateDimension"); pt(e.a, 13); pt(e.at, 14); }
        // What this one dimension says differently from its style.
        const own: (string | number)[] = [], t = e.tol, flat = e.real ? G.measure({ ...e, real: undefined }) : 0; if (e.real && flat > 1e-9) own.push(1070, 144, 1040, n6((G.measure(e) / flat) * st.times));
        if (t) { const up = t.up ?? 0, low = t.k === "equal" ? up : -(t.low ?? 0), two = t.k === "equal" || t.k === "apart" || t.k === "fit"; own.push(1070, 71, 1070, two ? 1 : 0, 1070, 72, 1070, t.k === "limits" ? 1 : 0); if (two || t.k === "limits") own.push(1070, 47, 1040, n6(up), 1070, 48, 1040, n6(low), 1070, 272, 1070, Math.max(...[up, low].map((n) => (String(+n.toFixed(5)).split(".")[1] ?? "").length))); if (t.k === "basic") own.push(1070, 147, 1040, n6(-st.h * 0.45)); if (t.k === "fit") own.push(1070, 3, 1000, plain(`${st.pre}<> ${t.fit}${st.post}`)); if (t.k === "ref") own.push(1070, 3, 1000, plain(`(${st.pre}<>${st.post})`)); }
        if (own.length) g(1001, "ACAD", 1000, "DSTYLE", 1002, "{", ...own, 1002, "}");
      }
    }
  };
  const main = into(() => ents.forEach((e) => put(e, rec[MODEL])));
  const inner = Object.entries(doc.blocks).map(([n, k]) => ({ n, base: k.base, out: into(() => real(k.ents).forEach((e) => put(e, rec[n]))) }));
  const onPaper = sheets.map((s, n) => into(() => {
    const own = rec[papers[n]], f = frame(s, doc), sheet: Ent = { id: -1, layer: "0", color: null, ltype: null, lw: null, t: "point", at: [0, 0] }, [W, H] = size(s);
    [{ x: 0, y: 0, w: W, h: H, at: [W / 2, H / 2] as P, k: 1 }, ...s.ports].forEach((v, i) => { g(0, "VIEWPORT", 5, next(), 330, own, 100, "AcDbEntity", 67, 1, 8, i ? vports : "0", 100, "AcDbViewport"); pt([v.x + v.w / 2, v.y + v.h / 2]); g(40, n6(v.w), 41, n6(v.h), 68, i + 1, 69, i + 1, 12, n6(v.at[0]), 22, n6(v.at[1]), 13, "0.0", 23, "0.0", 14, "10.0", 24, "10.0", 15, "10.0", 25, "10.0", 16, "0.0", 26, "0.0", 36, "1.0", 17, "0.0", 27, "0.0", 37, "0.0", 42, "50.0", 43, "0.0", 44, "0.0", 45, n6(v.h / v.k), 50, "0.0", 51, "0.0", 72, 1000, 90, 32864, 281, 0); });
    const at = (x: Shape, lw: number | null) => put({ ...sheet, ...x, lw } as Ent, own, true); f.thick.forEach((l) => at({ t: "pline", pts: l, bulge: [], closed: false }, 0.5)); f.thin.forEach((l) => at(l.length > 2 ? { t: "pline", pts: l, bulge: [], closed: false } : { t: "line", a: l[0], b: l[1] }, null)); f.words.forEach((w) => at({ t: "text", at: w.at, h: w.h, rot: w.rot, text: w.text, just: w.align === 0.5 ? "C" : w.align === 1 ? "R" : "L" }, null));
  }));
  const marks = signs.map((d) => ({ ...d, out: into(() => { const like = { ...d.e, t: "point", at: [0, 0] } as unknown as Ent; for (const x of G.draw(d.e, doc.blocks, 0.01, doc)) { for (const l of x.lines) if (l.length > 1) put({ ...like, t: "pline", pts: l, bulge: [], closed: false } as unknown as Ent, d.rec); for (const f of x.fills) put({ ...like, t: "hatch", loops: [f], pattern: "SOLID", scale: 1, angle: 0 } as unknown as Ent, d.rec); for (const w of G.wordsOf(x)) put({ ...like, t: "text", at: w.at, h: w.h, rot: w.rot, text: w.text, just: w.align === 0.5 ? "C" : w.align === 1 ? "R" : "L" } as unknown as Ent, d.rec); } }) }));
  const drawn = dims.map((d) => ({ ...d, out: into(() => { const x = G.drawDim(d.e, doc.dims[d.e.style ?? "Standard"]), like = { ...d.e, t: "point" } as unknown as Ent; for (const l of x.lines) for (let i = 1; i < l.length; i++) put({ ...like, t: "line", a: l[i - 1], b: l[i] } as Ent, d.rec); for (const f of x.fills) if (f.length === 3) { g(0, "SOLID", 5, next(), 330, d.rec, 100, "AcDbEntity", 8, L(d.e.layer), 100, "AcDbTrace"); [f[0], f[1], f[2], f[2]].forEach((p, i) => pt(p, 10 + i)); } for (const w of G.wordsOf(x)) put({ ...like, t: "text", at: w.at, h: w.h, rot: w.rot, text: w.text, just: w.align === 0.5 ? "C" : w.align === 1 ? "R" : "L" } as Ent, d.rec); }) }));
  const groups = new Map<number, string[]>(); for (const e of ents) if (e.grp && handles.has(e.id)) { const l = groups.get(e.grp); if (l) l.push(handles.get(e.id)!); else groups.set(e.grp, [handles.get(e.id)!]); }

  const table = (name: string, n: number, rows: (owner: string) => void) => { const h = next(); g(0, "TABLE", 2, name, 5, h, 330, 0, 100, "AcDbSymbolTable", 70, n); if (name === "DIMSTYLE") g(100, "AcDbDimStyleTable", 71, 0); rows(h); g(0, "ENDTAB"); }, row = (t: string, owner: string, sub: string, name: string, flags = 0, h = next()) => { g(0, t, t === "DIMSTYLE" ? 105 : 5, h, 330, owner, 100, "AcDbSymbolTableRecord", 100, sub, 2, name, 70, flags); return h; };
  const tables = into(() => {
    const w = b[2] - b[0], h = b[3] - b[1];
    table("VPORT", 1, (t) => { row("VPORT", t, "AcDbViewportTableRecord", "*Active"); g(10, "0.0", 20, "0.0", 11, "1.0", 21, "1.0", 12, n6((b[0] + b[2]) / 2), 22, n6((b[1] + b[3]) / 2), 13, "0.0", 23, "0.0", 14, "10.0", 24, "10.0", 15, "10.0", 25, "10.0", 16, "0.0", 26, "0.0", 36, "1.0", 17, "0.0", 27, "0.0", 37, "0.0", 40, n6(Math.max(h, w / 1.6, 1e-3) * 1.1), 41, "1.6", 42, "50.0", 43, "0.0", 44, "0.0", 50, "0.0", 51, "0.0", 71, 0, 72, 1000, 73, 1, 74, 3, 75, 0, 76, 0, 77, 0, 78, 0); });
    const lts = Object.entries(LTYPES).filter(([n]) => n !== "Continuous"); table("LTYPE", lts.length + 3, (t) => { for (const n of ["ByBlock", "ByLayer", "Continuous"]) { row("LTYPE", t, "AcDbLinetypeTableRecord", n); g(3, "", 72, 65, 73, 0, 40, "0.0"); } for (const [n, d] of lts) { row("LTYPE", t, "AcDbLinetypeTableRecord", n.toUpperCase()); g(3, n, 72, 65, 73, d.length, 40, n6(d.reduce((x, y) => x + y, 0))); d.forEach((x, i) => g(49, n6(i % 2 ? -x : x), 74, 0)); } });
    const names0 = doc.layers.some((l) => l.name === "0") ? doc.layers : [blank().layers[0], ...doc.layers]; table("LAYER", names0.length + (sheets.length ? 1 : 0), (t) => { if (sheets.length) { row("LAYER", t, "AcDbLayerTableRecord", vports); g(62, 8, 6, "Continuous", 290, 0, 370, 13); } for (const l of names0) { row("LAYER", t, "AcDbLayerTableRecord", L(l.name), (l.frozen ? 1 : 0) + (l.locked ? 4 : 0)); g(62, (l.on ? 1 : -1) * toAci(l.color), 420, ld(l.color), 6, l.ltype === "Continuous" ? "Continuous" : l.ltype.toUpperCase()); if (l.noplot) g(290, 0); g(370, weight(l.lw)); } });
    table("STYLE", 1, (t) => { row("STYLE", t, "AcDbTextStyleTableRecord", "Standard"); g(40, "0.0", 41, "1.0", 50, "0.0", 71, 0, 42, "2.5", 3, "arial.ttf", 4, ""); });
    table("VIEW", 0, () => {}); table("UCS", 0, () => {}); table("APPID", 1, (t) => { row("APPID", t, "AcDbRegAppTableRecord", "ACAD"); });
    table("DIMSTYLE", Object.keys(doc.dims).length, (t) => { for (const [n, d] of Object.entries(doc.dims)) { row("DIMSTYLE", t, "AcDbDimStyleTableRecord", D(n)); g(3, plain(d.pre || d.post ? `${d.pre}<>${d.post}` : ""), 40, n6(d.all), 41, n6(d.arrow), 42, n6(d.gap), 44, n6(d.past), 140, n6(d.h), 141, "2.5", 144, n6(d.times), 147, n6(d.h * 0.45), 47, n6(d.up), 48, n6(d.low), 71, d.tol === "equal" || d.tol === "apart" ? 1 : 0, 72, d.tol === "limits" ? 1 : 0, 73, 0, 74, 0, 77, d.over ? 1 : 0, 78, d.zeros ? 0 : 8, 79, d.zeros ? 0 : 2, 179, d.aprec, 271, d.prec, 272, Math.max(d.prec, 2), 277, { decimal: 2, fraction: 5, feet: 4 }[d.kind], 278, 46); if (HEADS[d.head]) g(342, rec[HEADS[d.head]]); } });
    const records = [MODEL, ...papers, ...used, ...Object.keys(doc.blocks)]; table("BLOCK_RECORD", records.length + dims.length + signs.length, (t) => { for (const n of records) g(0, "BLOCK_RECORD", 5, rec[n], 330, t, 100, "AcDbSymbolTableRecord", 100, "AcDbBlockTableRecord", 2, doc.blocks[n] ? B(n) : n, ...(layouts[n] ? [340, layouts[n]] : [])); for (const d of [...dims, ...signs]) g(0, "BLOCK_RECORD", 5, d.rec, 330, t, 100, "AcDbSymbolTableRecord", 100, "AcDbBlockTableRecord", 2, d.name); });
  });
  const blocks = into(() => {
    const block = (name: string, owner: string, base: P, out: string[], flags = 0) => { g(0, "BLOCK", 5, next(), 330, owner, 100, "AcDbEntity"); if (papers.includes(name)) g(67, 1); g(8, "0", 100, "AcDbBlockBegin", 2, name, 70, flags); pt(base); g(3, name, 1, ""); for (const x of out) o.push(x); g(0, "ENDBLK", 5, next(), 330, owner, 100, "AcDbEntity"); if (papers.includes(name)) g(67, 1); g(8, "0", 100, "AcDbBlockEnd"); };
    block(MODEL, rec[MODEL], [0, 0], []); papers.forEach((n, i) => block(n, rec[n], [0, 0], i ? onPaper[i] : []));
    for (const n of used) block(n, rec[n], [0, 0], into(() => { const like = { id: -1, layer: "0", color: null, ltype: null, lw: null }, line = (a: P, c: P) => put({ ...like, t: "line", a, b: c } as Ent, rec[n]); if (n === "_OPEN30") { line([-1, 0.268], [0, 0]); line([0, 0], [-1, -0.268]); line([0, 0], [-1, 0]); } if (n === "_ARCHTICK") line([-0.5, -0.5], [0.5, 0.5]); if (n === "_DOT") put({ ...like, t: "circle", c: [0, 0], r: 0.25 } as Ent, rec[n]); }));
    for (const x of inner) block(B(x.n), rec[x.n], x.base, x.out, doc.blocks[x.n].ents.some((e) => e.t === "text" && e.tag) ? 2 : 0); for (const d of [...drawn, ...marks]) block(d.name, d.rec, [0, 0], d.out, 1);
  });
  const objects = into(() => { const root = next(), gs = next(), ls = next(), l = [...groups].map(([k, ids], i) => ({ h: bunch.get(k)!, name: `*A${i + 1}`, ids })); g(0, "DICTIONARY", 5, root, 330, 0, 100, "AcDbDictionary", 281, 1, 3, "ACAD_GROUP", 350, gs, 3, "ACAD_LAYOUT", 350, ls, 0, "DICTIONARY", 5, gs, 330, root, 100, "AcDbDictionary", 281, 1); for (const x of l) g(3, x.name, 350, x.h); for (const x of l) { g(0, "GROUP", 5, x.h, 330, gs, 100, "AcDbGroup", 300, "", 70, 1, 71, 1); x.ids.forEach((i) => g(340, i)); }
    // One layout for the drawing and one for each sheet, on paper of its true size, printed 1:1.
    const said = names(["Model", ...(sheets.length ? sheets.map((_, i) => String(i)) : ["Layout1"])], (n) => sheets[+n]?.name ?? n), tabs = [["Model", MODEL] as const, ...(sheets.length ? sheets.map((_, i) => [String(i), papers[i]] as const) : [["Layout1", PAPER] as const])]; g(0, "DICTIONARY", 5, ls, 330, root, 100, "AcDbDictionary", 281, 1); for (const [n, p] of tabs) g(3, said(n), 350, layouts[p]);
    tabs.forEach(([n, p], i) => {
      const s = i ? sheets[i - 1] : undefined, [W, H] = s ? size(s) : [297, 210], inch = !!s && /^(Letter|Legal|Tabloid|AN|AR)/.test(s.paper), iso = !!s && /^A\d$/.test(s.paper), z = (v: number) => (inch ? v / 25.4 : v).toFixed(2), name = s ? `${iso ? "ISO_full_bleed_" : ""}${s.paper.replace(/ /g, "_")}_(${z(W)}_x_${z(H)}_${inch ? "Inches" : "MM"})` : "";
      g(0, "LAYOUT", 5, layouts[p], 330, ls, 100, "AcDbPlotSettings", 1, "", 2, "none_device", 4, name, 6, "", 40, "0.0", 41, "0.0", 42, "0.0", 43, "0.0", 44, n6(W), 45, n6(H), 46, "0.0", 47, "0.0", 48, "0.0", 49, "0.0", 140, "0.0", 141, "0.0", 142, "1.0", 143, "1.0", 70, i ? 688 : 1712, 72, inch ? 0 : 1, 73, 0, 74, i ? 5 : 0, 7, "", 75, 16, 147, "1.0", 148, "0.0", 149, "0.0");
      g(100, "AcDbLayout", 1, said(n), 70, 1, 71, i, 10, "0.0", 20, "0.0", 11, n6(W), 21, n6(H), 12, "0.0", 22, "0.0", 32, "0.0", 14, "0.0", 24, "0.0", 34, "0.0", 15, n6(W), 25, n6(H), 35, "0.0", 146, "0.0", 13, "0.0", 23, "0.0", 33, "0.0", 16, "1.0", 26, "0.0", 36, "0.0", 17, "0.0", 27, "1.0", 37, "0.0", 76, 0, 330, rec[p]);
    }); });

  g(999, "Drawn in Tessel", 0, "SECTION", 2, "HEADER", 9, "$ACADVER", 1, "AC1018", 9, "$DWGCODEPAGE", 3, "ANSI_1252", 9, "$HANDSEED", 5, (hand + 1).toString(16).toUpperCase(), 9, "$INSUNITS", 70, UNIT_NO[doc.units.unit], 9, "$MEASUREMENT", 70, UNIT_NO[doc.units.unit] < 3 ? 0 : 1, 9, "$LTSCALE", 40, n6(doc.ltscale), 9, "$PSLTSCALE", 70, 0, 9, "$PDMODE", 70, doc.ptype, 9, "$PDSIZE", 40, n6(doc.psize), 9, "$CLAYER", 8, L(doc.layer), 9, "$DIMSTYLE", 2, D(doc.dim), 9, "$LUNITS", 70, { decimal: 2, fraction: 5, feet: 4 }[doc.units.kind], 9, "$LUPREC", 70, doc.units.prec);
  g(9, "$EXTMIN"); pt([b[0], b[1]]); g(9, "$EXTMAX"); pt([b[2], b[3]]); g(0, "ENDSEC", 0, "SECTION", 2, "CLASSES", 0, "ENDSEC", 0, "SECTION", 2, "TABLES"); const add = (l: string[]) => { for (const x of l) o.push(x); }; add(tables); g(0, "ENDSEC", 0, "SECTION", 2, "BLOCKS"); add(blocks); g(0, "ENDSEC", 0, "SECTION", 2, "ENTITIES"); add(main); if (onPaper[0]) add(onPaper[0]); g(0, "ENDSEC", 0, "SECTION", 2, "OBJECTS"); add(objects); g(0, "ENDSEC");
  for (let i = 0; i < own.length; i += 240) g(999, `TESSEL:${own.slice(i, i + 240)}`);
  g(0, "EOF");
  return o.join("\n") + "\n";
}

// ---- DXF in ----

type Rec = { t: string; g: [number, string][]; kids: Rec[] };
/** Points on a B-spline, by its knots and control points. */
function bspline(deg: number, knots: number[], ctl: P[], w: number[]): P[] {
  const out: P[] = [], a = knots[deg], b = knots[ctl.length], n = Math.min(2000, Math.max(24, ctl.length * 12));
  for (let i = 0; i <= n; i++) {
    const u = a + ((b - a) * i) / n; let k = deg; while (k < ctl.length - 1 && u >= knots[k + 1]) k++;
    const d = Array.from({ length: deg + 1 }, (_, j) => { const q = j + k - deg, m = w[q] ?? 1; return [ctl[q][0] * m, ctl[q][1] * m, m]; });
    for (let r = 1; r <= deg; r++) for (let j = deg; j >= r; j--) { const q = j + k - deg, z = knots[q + deg - r + 1] - knots[q], f = z ? (u - knots[q]) / z : 0; d[j] = d[j].map((v, x) => d[j - 1][x] * (1 - f) + v * f); }
    out.push([d[deg][0] / d[deg][2], d[deg][1] / d[deg][2]]);
  }
  return out;
}
const unplain = (s: string) => s.replace(/%%c/gi, "⌀").replace(/%%d/gi, "°").replace(/%%p/gi, "±").replace(/%%[uok]/gi, "").replace(/\\U\+([0-9A-F]{4})/gi, (_, h) => String.fromCharCode(parseInt(h, 16)));
const mtext = (s: string) => unplain(s.replace(/\\P/g, "\n").replace(/\\S([^;^/#]*)[\^/#]([^;]*);/g, "$1/$2").replace(/\\[ACcFfHhQTWp][^;\\]*;/g, "").replace(/\\[LlOoKk]/g, "").replace(/\\~/g, " ").replace(/\\([\\{}])/g, "\u0001$1").replace(/(?<!\u0001)[{}]/g, "").replace(/\u0001/g, ""));

/** What a dimension says differently from its style, by variable number. */
function overrides(g: [number, string][]): Map<number, string> { const out = new Map<number, string>(); let i = g.findIndex(([c, v]) => c === 1000 && v.trim() === "DSTYLE"); if (i < 0) return out; for (i += 2; i + 1 < g.length && g[i][0] === 1070; i += 2) out.set(+g[i][1], g[i + 1][1]); return out; }
function tolOf(o: Map<number, string>): { tol?: G.DimTol } {
  const n = (k: number) => +(o.get(k) ?? 0) || 0, up = n(47), low = n(48), post = unplain(o.get(3) ?? ""), fit = post.match(/<>\s([A-Za-z]{1,2}\d{1,2})/)?.[1];
  if (n(147) < 0) return { tol: { k: "basic" } }; if (/^\(.*<>.*\)$/.test(post)) return { tol: { k: "ref" } }; if (n(72)) return { tol: { k: "limits", up, low: 0 - low } }; if (!n(71)) return {}; if (fit) return { tol: { k: "fit", fit, up, low: 0 - low } }; return { tol: up === low ? { k: "equal", up } : { k: "apart", up, low: 0 - low } };
}
export function readDxf(src: string): { doc: Doc; skipped: string[] } {
  if (src.startsWith("AutoCAD Binary DXF")) throw new Error("This is a binary DXF. Save it as a text (ASCII) DXF first.");
  if (/^AC10\d\d/.test(src)) throw new Error("This is a DWG file. Save it as DXF first; Tessel cannot read DWG.");
  const L = src.split(/\r\n|\r|\n/), recs: Rec[] = []; let own = "";
  for (let i = 0; i + 1 < L.length; i += 2) {
    const c = parseInt(L[i], 10), v = L[i + 1]; if (Number.isNaN(c)) throw new Error(`This is not a readable DXF file (line ${i + 1}).`);
    if (c === 999) { if (v.startsWith("TESSEL:")) own += v.slice(7); continue; }
    if (c === 0) recs.push({ t: v.trim(), g: [], kids: [] }); else recs.at(-1)?.g.push([c, v]);
  }
  if (!recs.some((r) => r.t === "SECTION")) throw new Error("This is not a DXF file.");
  if (own) try { const d = JSON.parse(own) as Doc; if (Array.isArray(d.ents) && Array.isArray(d.layers)) return { doc: { ...blank(), ...d }, skipped: [] }; } catch { /* read it as any other DXF */ }
  const doc = blank(), skipped = new Map<string, number>(); doc.layers = [doc.layers[0]];
  const tick = new Map<string, string>(), heads = new Map<string, G.DimStyle["head"]>(), byHandle = new Map<string, number>(), clusters: string[][] = []; let id = 1, unit = 1, section = "", block: { name: string; base: P; ents: Ent[] } | null = null;
  const header = recs.find((r) => r.t === "SECTION" && r.g.some(([c, v]) => c === 2 && v.trim() === "HEADER"));
  if (header) { const i = header.g.findIndex(([c, v]) => c === 9 && v.trim() === "$INSUNITS"); if (i >= 0) unit = ({ 1: 25.4, 2: 304.8, 5: 10, 6: 1000, 13: 0.001, 14: 100 } as Record<number, number>)[+header.g[i + 1][1]] ?? 1; const j = header.g.findIndex(([c, v]) => c === 9 && v.trim() === "$LTSCALE"); if (j >= 0) doc.ltscale = +header.g[j + 1][1] || 1; const get = (n: string) => { const k = header.g.findIndex(([c, v]) => c === 9 && v.trim() === n); return k < 0 ? NaN : +header.g[k + 1][1]; }; if (get("$PDMODE") >= 0) doc.ptype = get("$PDMODE"); if (get("$PDSIZE") > 0) doc.psize = get("$PDSIZE") * unit; }
  // Symbols that hold a blank to fill in, known before anything is placed.
  const blanks = new Map<string, Set<string>>(); { let name = ""; for (const r of recs) { if (r.t === "BLOCK") name = (r.g.find((x) => x[0] === 2)?.[1] ?? "").trim().toUpperCase(); if (r.t === "ENDBLK") name = ""; if (r.t === "ATTDEF" && name) { const t = (r.g.find((x) => x[0] === 2)?.[1] ?? "").trim(); blanks.set(name, (blanks.get(name) ?? new Set()).add(t)); } } }
  const ltype = (s?: string) => Object.keys(LTYPES).find((k) => s && s.trim().toUpperCase().startsWith(k.toUpperCase().slice(0, 5))) ?? null;
  const layer = (n: string) => { if (!doc.layers.some((l) => l.name === n)) doc.layers.push({ name: n, color: "#ffffff", ltype: "Continuous", lw: 0.25, on: true, frozen: false, locked: false }); return n; };
  const styleOf = (n?: string) => { const k = Object.keys(doc.dims).find((x) => x.toUpperCase() === (n ?? "").trim().toUpperCase()); return k ? { style: k } : {}; };
  /** Three points and a place on the arc: which way round follows from the place. */
  const angled = (c: P, a: P, b: P, at: P, more: object): Shape => { const s = G.angle(c, a), on = G.norm(G.angle(c, at) - s) <= G.norm(G.angle(c, b) - s); return { t: "dim", kind: "angular", c, a: on ? a : b, b: on ? b : a, at, ...more } as Shape; };
  const take = (r: Rec): Ent[] => {
    const one = (c: number) => r.g.find((x) => x[0] === c)?.[1], num = (c: number, d = 0) => { const v = parseFloat(one(c) ?? ""); return Number.isFinite(v) ? v : d; };
    // Entities drawn on the underside are mirrored.
    const under = num(230, 1) < 0 && !["LINE", "ELLIPSE", "SPLINE", "POINT", "MTEXT"].includes(r.t), fx = under ? -unit : unit;
    const at = (c: number): P => [num(c) * fx, num(c + 10) * unit], many = (c: number): P[] => { const o: P[] = []; r.g.forEach(([k, v]) => { if (k === c) o.push([+v * fx, 0]); else if (k === c + 10 && o.length) o[o.length - 1][1] = +v * unit; }); return o; };
    const aci = one(62) === undefined ? 256 : num(62), base = { layer: layer((one(8) ?? "0").trim()), color: one(420) !== undefined ? hex([16, 8, 0].map((s) => (num(420) >> s) & 255)) : aci > 0 && aci < 256 ? hex(ACI[aci]) : null, ltype: ltype(one(6)), lw: num(370, -1) >= 0 ? num(370) / 100 : null, ...(num(48, 1) > 0 && num(48, 1) !== 1 ? { lts: num(48, 1) } : {}) };
    const mk = (s: Shape): Ent[] => { const h = one(5)?.trim(); if (h) byHandle.set(h.toUpperCase(), id); return [{ ...base, ...s, id: id++ } as Ent]; };
    switch (r.t) {
      case "LINE": return mk({ t: "line", a: at(10), b: at(11) });
      case "XLINE": case "RAY": return mk({ t: "xline", a: at(10), b: G.add(at(10), [num(11), num(21)]), ...(r.t === "RAY" ? { ray: true } : {}) });
      case "POINT": return mk({ t: "point", at: at(10) });
      case "CIRCLE": return mk({ t: "circle", c: at(10), r: num(40) * unit });
      case "ARC": { const s = rad(num(50)), e = rad(num(51)); return mk({ t: "arc", c: at(10), r: num(40) * unit, s: G.norm(under ? Math.PI - e : s), e: G.norm(under ? Math.PI - s : e) }); }
      case "ELLIPSE": { const f = num(230, 1) < 0, a = num(41), b = num(42, G.TAU); return mk({ t: "ellipse", c: at(10), major: at(11), ratio: num(40, 1), s: f ? G.TAU - b : a, e: f ? G.TAU - a : b }); }
      case "LWPOLYLINE": { const pts: P[] = [], bulge: number[] = []; r.g.forEach(([k, v]) => { if (k === 10) { pts.push([+v * fx, 0]); bulge.push(0); } else if (k === 20 && pts.length) pts[pts.length - 1][1] = +v * unit; else if (k === 42 && pts.length) bulge[bulge.length - 1] = under ? -v : +v; }); return pts.length > 1 ? mk({ t: "pline", pts, bulge, closed: (num(70) & 1) === 1, ...(num(43) || num(40) ? { w: (num(43) || num(40)) * unit } : {}) }) : []; }
      case "POLYLINE": {
        if (num(70) & 80) { skipped.set("3D mesh", (skipped.get("3D mesh") ?? 0) + 1); return []; }
        const v = r.kids.map((k) => { const n = (c: number) => parseFloat(k.g.find((x) => x[0] === c)?.[1] ?? "0"); return { p: [n(10) * fx, n(20) * unit] as P, b: under ? -n(42) : n(42), f: n(70) }; }).filter((k) => !(k.f & 16));
        return v.length > 1 ? mk({ t: "pline", pts: v.map((k) => k.p), bulge: v.map((k) => k.b), closed: (num(70) & 1) === 1 }) : [];
      }
      case "SPLINE": { const fit = many(11), ctl = many(10), kn = r.g.filter((x) => x[0] === 40).map((x) => +x[1]), w = r.g.filter((x) => x[0] === 41).map((x) => +x[1]), d = num(71, 3), closed = (num(70) & 1) === 1; if (ctl.length > d && kn.length >= ctl.length + d + 1) { const pts = bspline(d, kn, ctl, w);
        // A curve that is ours comes back as its points; any other keeps its exact path.
        if (fit.length > 1) { const p = closed && G.same(fit[0], fit[fit.length - 1]) ? fit.slice(0, -1) : fit, mine: Shape = { t: "spline", pts: p, closed }, b = G.boxOf(pts), near = Math.max(1e-6, G.dist([b[0], b[1]], [b[2], b[3]]) * 1e-3); if (pts.every((q, i) => i % 5 || G.nearest(mine, q).d < near)) return mk(mine); }
        if (closed) pts.pop(); return mk({ t: "pline", pts, bulge: pts.map(() => 0), closed }); } return fit.length > 1 ? mk({ t: "spline", pts: fit, closed }) : []; }
      case "TEXT": case "ATTRIB": case "ATTDEF": { const h = num(40, 2.5) * unit, text = unplain(one(1) ?? ""), rot = rad(num(50)), a = num(72), v = r.t === "TEXT" ? num(73) : num(74), tag = r.t === "ATTDEF" ? { tag: (one(2) ?? "").trim() || "TEXT", prompt: unplain(one(3) ?? "") } : {}; if (!text.trim() && r.t !== "ATTDEF") return []; if (!a && !v) return mk({ t: "text", at: at(10), h, rot, text, ...tag }); if (a < 3 && (v === 0 || v > 1) && one(11) !== undefined) { const just = `${v === 3 ? "T" : v === 2 ? "M" : ""}${"LCR"[a]}` as G.Just; return mk({ t: "text", at: at(11), h, rot, text, just, ...tag }); } const p = one(11) !== undefined ? at(11) : at(10), dx = a === 1 || a === 4 ? 0.5 : a === 2 ? 1 : 0, dy = a === 4 || v === 2 ? 0.5 : v === 3 ? 1 : 0; return mk({ t: "text", at: G.sub(p, G.go(G.spin([0, 0], rot), [G.textWidth(text, h) * dx, h * dy])), h, rot, text, ...tag }); }
      case "MTEXT": { const h = num(40, 2.5) * unit, text = mtext(r.g.filter((x) => x[0] === 3).map((x) => x[1]).join("") + (one(1) ?? "")), k = num(71, 1) - 1, rot = one(11) !== undefined ? Math.atan2(num(21), num(11)) : rad(num(50)), w = num(41) * unit, row = Math.floor(k / 3); if (!text.trim()) return []; const s: Extract<Shape, { t: "text" }> = { t: "text", at: at(10), h, rot, text, just: `${row === 1 ? "M" : "T"}${"LCR"[k % 3]}` as G.Just, ...(w > h ? { w } : {}) }; return mk(row === 2 ? { ...s, at: G.add(s.at, G.polar([0, 0], rot + Math.PI / 2, h * (1 + (G.textRows(s).length - 1) * 1.5))) } : s); }
      case "SOLID": case "TRACE": case "3DFACE": { const p = [at(10), at(11), at(13), at(12)].filter((q, i, l) => i === 0 || !G.same(q, l[i - 1])); return p.length > 2 ? mk(r.t === "3DFACE" ? { t: "pline", pts: p, bulge: p.map(() => 0), closed: true } : { t: "hatch", loops: [p], pattern: "SOLID", scale: 1, angle: 0 }) : []; }
      case "TOLERANCE": { const text = fromFcf(r.g.filter((x) => x[0] === 1 || x[0] === 3).map((x) => x[1]).slice(-1)[0] ?? ""); return text.trim() ? mk({ t: "sym", kind: "frame", at: at(10), pts: [], text, ...styleOf(one(3)) }) : []; }
      case "LEADER": { const p = many(10); return p.length > 1 ? mk({ t: "leader", pts: p, text: "", ...styleOf(one(3)) }) : []; }
      case "INSERT": case "DIMENSION": {
        const name = (one(2) ?? "").trim();
        if (r.t === "DIMENSION") {
          const kind = num(70) & 7, over = overrides(r.g), text = one(1)?.trim(), d13 = at(13), d14 = at(14), st = styleOf(one(3)), words = { ...st, ...tolOf(over), ...(text && text !== "<>" ? { text: mtext(text) } : {}), ...(num(70) & 128 ? { txt: at(11) } : {}) }, times = doc.dims[st.style ?? "Standard"]?.times ?? 1, far = Math.abs(+(over.get(144) ?? times)) / times, truly = (s: Shape): Shape => (s.t === "dim" && s.kind !== "angular" && far > 0 && Math.abs(far - 1) > 1e-9 ? { ...s, real: s.kind === "ordinate" ? [G.mul(s.a, far), G.mul(s.c ?? [0, 0], far)] : [G.mul(s.a, far), G.mul(s.b, far)] } : s); if (under) return name ? mk({ t: "insert", name, at: [0, 0], scale: 1, rot: 0, flip: false }) : [];
          if (kind === 0 || kind === 1) return mk(truly({ t: "dim", kind: kind ? "aligned" : "linear", a: d13, b: d14, at: at(10), ...(kind ? {} : { rot: G.norm(rad(num(50))) % Math.PI }), ...words }));
          if (kind === 4 || kind === 3) { const p = at(10), q = at(15), c = kind === 4 ? p : G.mid(p, q), r0 = G.dist(c, q), out = G.dist(c, at(11)), t = G.unit(G.sub(q, c)); return mk(truly({ t: "dim", kind: kind === 4 ? "radius" : "diameter", a: c, b: q, at: out > 1e-9 ? G.add(c, G.mul(t, Math.max(out, r0 * 0.6))) : q, ...words })); }
          if (kind === 5) return mk(angled(at(15), d13, d14, at(10), words));
          if (kind === 2) { const c = G.meet({ k: "l", a: d13, b: d14 }, { k: "l", a: at(15), b: at(10) }, true, true)[0]; if (c) return mk(angled(c, G.dist(d13, c) > G.dist(d14, c) ? d13 : d14, G.dist(at(15), c) > G.dist(at(10), c) ? at(15) : at(10), at(16), words)); }
          if (kind === 6) return mk(truly({ t: "dim", kind: "ordinate", a: d13, b: d13, c: at(10), at: d14, rot: num(70) & 64 ? 0 : 1, ...words }));
        }
        if (!name) return []; if (r.t === "DIMENSION") return mk({ t: "insert", name, at: [0, 0], scale: 1, rot: 0, flip: false });
        const sx = num(41, 1), sy = num(42, 1), out: Ent[] = [], cols = Math.max(1, num(70, 1)), rows = Math.max(1, num(71, 1)); let rot = rad(num(50)), flip = sy < 0 !== sx < 0; if (sx < 0) rot += Math.PI; if (under) { rot = Math.PI - rot; flip = !flip; }
        for (let i = 0; i < cols; i++) for (let j = 0; j < rows; j++) { const known = blanks.get(name.toUpperCase()), tags = r.kids.filter((k) => k.t === "ATTRIB").map((k) => { const v = (c: number) => (k.g.find((x) => x[0] === c)?.[1] ?? ""); return [v(2).trim(), unplain(v(1))] as const; }).filter(([t]) => known?.has(t)); out.push(...mk({ t: "insert", name, ...(tags.length ? { attrs: Object.fromEntries(tags) } : {}), at: G.add(at(10), G.go(G.spin([0, 0], rad(num(50))), [i * num(44) * unit, j * num(45) * unit])), scale: Math.abs(sx) || 1, rot, flip })); }
        return [...out, ...r.kids.filter((k) => k.t === "ATTRIB" && !blanks.get(name.toUpperCase())?.has((k.g.find((x) => x[0] === 2)?.[1] ?? "").trim())).flatMap(take)];
      }
      case "HATCH": {
        const loops: P[][] = [], g = r.g; let i = g.findIndex((x) => x[0] === 91); const next = () => +(g[++i]?.[1] ?? 0), paths = i < 0 ? 0 : +g[i][1];
        const seek = (c: number) => { while (++i < g.length && g[i][0] !== c); return +(g[i]?.[1] ?? 0); };
        for (let n = 0; n < Math.min(paths, 5000) && i < g.length; n++) {
          const kind = seek(92), ring: P[] = [];
          if (kind & 2) { const has = seek(72); seek(73); const cnt = seek(93), pts: P[] = [], bulge: number[] = []; for (let k = 0; k < cnt; k++) { const x = seek(10), y = next(); pts.push([x * fx, y * unit]); bulge.push(has && g[i + 1]?.[0] === 42 ? next() * (under ? -1 : 1) : 0); } if (pts.length > 1) ring.push(...G.flatten({ t: "pline", pts, bulge, closed: true }).slice(1)); }
          else for (let k = 0, c = seek(93); k < c; k++) {
            const type = seek(72);
            if (type === 1) { const a: P = [seek(10) * fx, next() * unit], b: P = [seek(11) * fx, next() * unit]; ring.push(a, b); }
            else if (type === 2 || type === 3) {
              const c0: P = [seek(10) * fx, next() * unit], mj: P | null = type === 3 ? [seek(11) * fx, next() * unit] : null, q = seek(40), s = rad(seek(50)), e = rad(seek(51)), ccw = seek(73), sw = Math.abs(e - s) < 1e-9 ? G.TAU : e - s, m = 48;
              for (let j = 0; j <= m; j++) { const w = (s + (sw * j) / m) * (ccw ? 1 : -1); ring.push(mj ? [c0[0] + mj[0] * Math.cos(w) - mj[1] * q * Math.sin(w), c0[1] + mj[1] * Math.cos(w) + mj[0] * q * Math.sin(w)] : [c0[0] + Math.cos(w) * q * fx, c0[1] + Math.sin(w) * q * unit]); }
            } else { const d = seek(94); seek(73); seek(74); const kn = seek(95), cn = seek(96), knots = Array.from({ length: kn }, () => seek(40)), ctl = Array.from({ length: cn }, () => [seek(10) * fx, next() * unit] as P); if (cn > d) ring.push(...bspline(d, knots, ctl, [])); }
          }
          const tidy = ring.filter((p, k) => k === 0 || !G.same(p, ring[k - 1])); if (tidy.length > 2) loops.push(tidy);
        }
        const p = (one(2) ?? "SOLID").trim().toUpperCase(); return loops.length ? mk({ t: "hatch", loops, pattern: num(70) === 1 ? "SOLID" : G.PATTERNS[p] ? p : "ANSI31", scale: num(41, 1) || 1, angle: rad(num(52)) }) : [];
      }
      default: if (!["SEQEND", "ENDSEC", "VERTEX", "ENDTAB", "ENDBLK", "VIEWPORT"].includes(r.t)) skipped.set(r.t, (skipped.get(r.t) ?? 0) + 1); return [];
    }
  };
  for (let i = 0; i < recs.length; i++) {
    const r = recs[i], v = (c: number) => r.g.find((x) => x[0] === c)?.[1];
    if (r.t === "SECTION") { section = (v(2) ?? "").trim(); continue; }
    if (r.t === "EOF") break;
    if (section === "TABLES" && r.t === "LAYER") { const n = (v(2) ?? "0").trim(), c = +(v(62) ?? 7), f = +(v(70) ?? 0); layer(n); const lw = +(v(370) ?? -3), l: Partial<Layer> = { ...(v(290)?.trim() === "0" ? { noplot: true } : {}), color: v(420) !== undefined ? hex([16, 8, 0].map((s) => (+v(420)! >> s) & 255)) : hex(ACI[Math.min(255, Math.abs(c)) || 7]), on: c >= 0, frozen: !!(f & 1), locked: !!(f & 4), ltype: ltype(v(6)) ?? "Continuous", lw: lw >= 0 ? lw / 100 : 0.25 }; doc.layers = doc.layers.map((x) => (x.name === n ? { ...x, ...l } : x)); continue; }
    if (section === "TABLES" && r.t === "BLOCK_RECORD") { const k = Object.entries(HEADS).find(([, n]) => n && n === (v(2) ?? "").trim().toUpperCase()); if (k) heads.set((v(5) ?? "").trim(), k[0] as G.DimStyle["head"]); continue; }
    if (section === "TABLES" && r.t === "DIMSTYLE") {
      const n = (v(2) ?? "Standard").trim(), f = (c: number, d: number) => { const x = parseFloat(v(c) ?? ""); return Number.isFinite(x) ? x : d; }, S = G.STANDARD, [pre, post] = (v(3) ?? "").includes("<>") ? unplain(v(3)!).split("<>") : ["", unplain(v(3) ?? "")], lu = f(277, 2);
      const key = Object.keys(doc.dims).find((k) => k.toUpperCase() === n.toUpperCase()); if (key && key !== n) delete doc.dims[key]; tick.set(n, (v(342) ?? v(5) ?? "").trim());
      doc.dims[n] = { ...S, h: f(140, 2.5) * unit, arrow: (f(142, 0) || f(41, 2.5)) * unit, gap: f(42, 0.625) * unit, past: f(44, 1.25) * unit, head: f(142, 0) ? "tick" : "arrow", over: f(77, 0) !== 0, prec: Math.min(8, f(271, 2)), aprec: Math.min(8, f(179, 0)), kind: lu === 5 ? "fraction" : lu === 4 ? "feet" : "decimal", zeros: !(f(78, 8) & 8), pre: pre.trim(), post: post ?? "", times: Math.abs(f(144, 1)) || 1, all: f(40, 1) || 1, tol: f(72, 0) ? "limits" : f(71, 0) ? (f(47, 0) === f(48, 0) ? "equal" : "apart") : "none", up: f(47, 0), low: f(48, 0) }; continue;
    }
    if (section === "OBJECTS" && r.t === "GROUP") { clusters.push(r.g.filter((x) => x[0] === 340).map((x) => x[1].trim().toUpperCase())); continue; }
    if (section !== "BLOCKS" && section !== "ENTITIES") continue;
    if (r.t === "BLOCK") { block = { name: (v(2) ?? "").trim(), base: [+(v(10) ?? 0) * unit, +(v(20) ?? 0) * unit], ents: [] }; continue; }
    if (r.t === "ENDBLK") { if (block && !/^(\*(model|paper)_space|_(OPEN30|ARCHTICK|DOT|NONE)$|\*D\d+$)/i.test(block.name) || (block && /^\*D/i.test(block.name))) doc.blocks[block.name] = { base: block.base, ents: block.ents }; block = null; continue; }
    if (r.t === "POLYLINE" || (r.t === "INSERT" && v(66)?.trim() === "1")) while (recs[i + 1] && ["VERTEX", "ATTRIB"].includes(recs[i + 1].t)) r.kids.push(recs[++i]);
    if (section === "ENTITIES" && v(67)?.trim() === "1") continue; // paper space
    (block ? block.ents : doc.ents).push(...take(r));
  }
  for (const [n, h] of tick) if (heads.has(h) && doc.dims[n]) doc.dims[n].head = heads.get(h)!;
  if (!doc.dims[doc.dim]) doc.dim = Object.keys(doc.dims)[0];
  clusters.forEach((l, i) => { const ids = new Set(l.map((h) => byHandle.get(h))); if (ids.size > 1) doc.ents = doc.ents.map((e) => (ids.has(e.id) ? { ...e, grp: i + 1 } : e)); });
  // A block name can differ in case from its use, and one that never came cannot be drawn.
  const names = new Map(Object.keys(doc.blocks).map((n) => [n.toUpperCase(), n])), mend = (l: Ent[]): Ent[] => l.flatMap((e): Ent[] => (e.t !== "insert" ? [e] : names.has(e.name.toUpperCase()) ? [{ ...e, name: names.get(e.name.toUpperCase())! }] : []));
  doc.ents = mend(doc.ents); for (const b of Object.values(doc.blocks)) b.ents = mend(b.ents);
  const inUse = new Set([...doc.ents, ...Object.values(doc.blocks).flatMap((b) => b.ents)].flatMap((e) => (e.t === "insert" ? [e.name] : []))); for (const n of Object.keys(doc.blocks)) if (n.startsWith("*") && !inUse.has(n)) delete doc.blocks[n];
  return { doc, skipped: [...skipped].map(([n, c]) => `${c} ${n}`) };
}

// ---- PDF ----

export type PlotAs = { paper: string; portrait: boolean; scale: number; mono: boolean; title: string; /** Only this part of the drawing. */ window?: G.Box; /** These sheets instead, a page each. */ sheets?: number[]; /** Outlines for what Helvetica does not have. */ letters?: Letters };
/** Letters of size 1: how far each moves the next one, and its outline. */
export type Letters = Record<string, { w: number; lines: P[][] }>;
/** What a PDF's Helvetica has beyond Latin-1, and the byte for each. */
const WIN: Record<string, number> = { "€": 128, "‚": 130, "ƒ": 131, "„": 132, "…": 133, "†": 134, "‡": 135, "‰": 137, "Š": 138, "‹": 139, "Œ": 140, "Ž": 142, "‘": 145, "’": 146, "“": 147, "”": 148, "•": 149, "–": 150, "—": 151, "™": 153, "š": 154, "›": 155, "œ": 156, "ž": 158, "Ÿ": 159 };
const inWin = (c: string) => { const n = c.codePointAt(0)!; return (n >= 32 && n < 127) || (n >= 160 && n < 256) || !!WIN[c]; }, tidy = (t: string) => t.replace(/⌀/g, "Ø").replace(/[⌒\x00-\x1f]/g, "").replace(/\u2212/g, "-").replace(/[\u2002-\u200a\u202f]/g, " ").normalize("NFC");
/** The letters a printout needs from a font: none for western European words. */
export function strangers(doc: Doc, o: PlotAs): string { const odd = new Set<string>(); plot(doc, o, odd); return [...odd].join(""); }
/** A vector PDF, each character one byte. `scale` is paper over real size; 0 fits the page. */
export function writePdf(doc: Doc, o: PlotAs): { pdf: string; scale: number; pages: number } {
  const odd = new Set<string>(), r = plot(doc, o, odd); if (odd.size) throw new Error(`"${[...odd].join("")}" cannot be printed without a font that has it.`); return r;
}
function plot(doc: Doc, o: PlotAs, odd: Set<string>): { pdf: string; scale: number; pages: number } {
  const mm = 72 / 25.4, f = (n: number) => n.toFixed(3), layers = new Map(doc.layers.map((l) => [l.name, l])), base = doc.layers[0], real = UNIT_MM[doc.units?.unit ?? "mm"];
  const shown = doc.ents.filter((e) => { const l = layers.get(e.layer); return !l || (l.on && !l.frozen && !l.noplot); }), pages: { W: number; H: number; body: string }[] = [], sheets = (o.sheets ?? []).map((i) => doc.sheets[i]).filter(Boolean); if (!shown.length && !sheets.length) throw new Error("There is nothing to print.");
  const ansi = (t: string) => [...t].map((c) => { const n = WIN[c] ?? c.charCodeAt(0); return n > 126 ? String.fromCharCode(n) : "()\\".includes(c) ? `\\${c}` : c; }).join(""), images: Logo[] = [], ink = (c: string, fill: boolean) => { const v = rgb(c), dark = o.mono || Math.min(...v) > 200 ? [0, 0, 0] : v; return `${dark.map((n) => (n / 255).toFixed(3)).join(" ")} ${fill ? "rg" : "RG"}`; };
  /** Words cut where they pass from Helvetica to outlines and back. */
  const runs = (t: string) => tidy(t).match(/[\s\S]/gu)?.reduce<{ own: boolean; t: string }[]>((l, c) => { const own = !inWin(c), last = l.at(-1); if (own && !o.letters?.[c]) odd.add(c); if (last?.own === own) last.t += c; else l.push({ own, t: c }); return l; }, []) ?? [];
  const wide1 = (r: { own: boolean; t: string }) => (r.own ? [...r.t].reduce((n, c) => n + (o.letters?.[c]?.w ?? 1), 0) : helvetica(r.t)), span = (t: string) => runs(t).reduce((n, r) => n + wide1(r), 0);
  const words = (s: string[], t: string, p: P, size: number, rot: number) => {
    let x = 0; const c = Math.cos(rot), d = Math.sin(rot), at = (x: number, y: number): P => [p[0] + (x * c - y * d) * size, p[1] + (x * d + y * c) * size];
    for (const r of runs(t)) {
      if (!r.own) { const q = at(x, 0); s.push(`BT /F1 ${f(size)} Tf ${f(c)} ${f(d)} ${f(-d)} ${f(c)} ${f(q[0])} ${f(q[1])} Tm (${ansi(r.t)}) Tj ET`); x += wide1(r); continue; }
      for (const k of r.t) { const g = o.letters?.[k]; if (g?.lines.length) s.push(`${g.lines.map((l) => `${line(l, (q) => at(x + q[0], q[1]))} h`).join(" ")} f`); x += g?.w ?? 1; }
    }
  };
  const line = (l: P[], X: (p: P) => P) => l.map((p, i) => { const q = X(p); return `${f(q[0])} ${f(q[1])} ${i ? "l" : "m"}`; }).join(" ");
  /** The drawing through X, with k paper mm for each unit; `see` is the part in view. */
  const paint = (s: string[], X: (p: P) => P, k: number, see: G.Box) => {
    for (const e of shown) {
      if (e.t !== "xline" && !G.boxHit(G.bounds(e, doc.blocks, doc), see)) continue;
      const far = G.dist([see[0], see[1]], [see[2], see[3]]), mid: P = [(see[0] + see[2]) / 2, (see[1] + see[3]) / 2];
      const parts = e.t === "xline" ? (() => { const u = G.unit(G.sub(e.b, e.a)), t = G.dot(G.sub(mid, e.a), u), a = G.add(e.a, G.mul(u, e.ray ? Math.max(0, t - far) : t - far)), b = G.add(e.a, G.mul(u, t + far)); return e.ray && t + far < 0 ? [] : [{ lines: [[a, b]], fills: [], ent: e as Ent } as G.Drawn & { ent: Ent }]; })() : G.draw(e, doc.blocks, 0.02 / k, doc);
      for (const d of parts) {
        const l = layers.get(d.ent.layer) ?? base; if (d.ent.layer !== e.layer && (!l.on || l.frozen || l.noplot)) continue; const c = d.ent.color ?? l.color, dash = NO_DASH.has(d.ent.t) ? [] : (LTYPES[d.ent.ltype ?? l.ltype] ?? []), size = doc.ltscale * (d.ent.lts ?? 1) * k * mm;
        s.push(ink(c, false), ink(c, true), `${f((d.ent.lw ?? l.lw) * mm)} w [${dash.map((n) => f(Math.max(0.1, n * size))).join(" ")}] 0 d`);
        for (const x of d.lines) if (x.length > 1) s.push(`${line(x, X)} S`);
        if (d.fills.length) s.push(`${d.fills.map((x) => `${line(x, X)} h`).join(" ")} f*`);
        for (const t of G.wordsOf(d)) { const z = (t.h * k * mm) / 0.72; t.text.split("\n").forEach((row, i) => { const w = span(row) * z, p = G.add(X(t.at), G.go(G.spin([0, 0], t.rot), [-w * (t.align ?? 0), -i * t.h * 1.5 * k * mm])); words(s, row, p, z, t.rot); }); }
      }
    }
  };
  let used = 1;
  for (const sheet of sheets) {
    const [W, H] = size(sheet), s = ["1 J 1 j"], fr = frame(sheet, doc), X = (p: P): P => G.mul(p, mm);
    for (const v of sheet.ports) { const b = portBox(v), a = v.w / 2 / v.k, c = v.h / 2 / v.k; s.push(`q ${f(b[0] * mm)} ${f(b[1] * mm)} ${f(v.w * mm)} ${f(v.h * mm)} re W n`); paint(s, (p) => G.mul(toPaper(v, p), mm), v.k, [v.at[0] - a, v.at[1] - c, v.at[0] + a, v.at[1] + c]); s.push("Q"); }
    s.push("0 0 0 rg 0 0 0 RG [] 0 d", `${f(0.5 * mm)} w`, ...fr.thick.map((l) => `${line(l, X)} S`), `${f(0.25 * mm)} w`, ...fr.thin.map((l) => `${line(l, X)} S`)); fr.words.forEach((t) => words(s, t.text, X(t.at), (t.h * mm) / 0.72, t.rot));
    for (const q of fr.images) { let n = images.findIndex((l) => l.jpeg === q.logo.jpeg); if (n < 0) n = images.push(q.logo) - 1; s.push(`q ${f(q.w * mm)} 0 0 ${f(q.h * mm)} ${f(q.at[0] * mm)} ${f(q.at[1] * mm)} cm /Im${n + 1} Do Q`); }
    pages.push({ W, H, body: s.join("\n") }); used = (sheet.ports[0]?.k ?? real) / real;
  }
  if (!sheets.length) {
    const [W, H] = size(o), boxes = shown.filter((e) => e.t !== "xline").map((e) => G.bounds(e, doc.blocks, doc)).filter((x) => x[0] <= x[2]); if (!o.window && !boxes.length) throw new Error("There is nothing to print.");
    const b = o.window ?? boxes.reduce((a, x): G.Box => [Math.min(a[0], x[0]), Math.min(a[1], x[1]), Math.max(a[2], x[2]), Math.max(a[3], x[3])]), foot = 9, m = 10, k = o.scale ? o.scale * real : Math.min((W - 2 * m) / Math.max(1e-6, b[2] - b[0]), (H - 2 * m - foot) / Math.max(1e-6, b[3] - b[1]));
    const s = ["1 J 1 j"], X = (p: P): P => [(W / 2 + (p[0] - (b[0] + b[2]) / 2) * k) * mm, ((H + foot) / 2 + (p[1] - (b[1] + b[3]) / 2) * k) * mm]; if (o.window) { const [p, q] = [X([b[0], b[1]]), X([b[2], b[3]])]; s.push(`q ${f(p[0])} ${f(p[1])} ${f(q[0] - p[0])} ${f(q[1] - p[1])} re W n`); } paint(s, X, k, b); if (o.window) s.push("Q");
    used = k / real; s.push("0 0 0 rg"); words(s, `${o.title}   Scale ${sayScale(used)}   ${o.paper}   ${doc.units?.unit ?? "mm"}`, [m * mm, 5 * mm], 8, 0); pages.push({ W, H, body: s.join("\n") });
  }
  const objs = ["<< /Type /Catalog /Pages 2 0 R >>", `<< /Type /Pages /Kids [${pages.map((_, i) => `${4 + i * 2} 0 R`).join(" ")}] /Count ${pages.length} >>`, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>", ...pages.flatMap((p, i) => [`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${f(p.W * mm)} ${f(p.H * mm)}] /Resources << /Font << /F1 3 0 R >>${images.length ? ` /XObject << ${images.map((_, n) => `/Im${n + 1} ${4 + pages.length * 2 + n} 0 R`).join(" ")} >>` : ""} >> /Contents ${5 + i * 2} 0 R >>`, `<< /Length ${p.body.length} >>\nstream\n${p.body}\nendstream`]), ...images.map((l) => { const b = atob(l.jpeg); return `<< /Type /XObject /Subtype /Image /Width ${l.w} /Height ${l.h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${b.length} >>\nstream\n${b}\nendstream`; })];
  let pdf = "%PDF-1.4\n"; const at = objs.map((x, i) => { const n = pdf.length; pdf += `${i + 1} 0 obj\n${x}\nendobj\n`; return n; }), end = pdf.length;
  pdf += `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n${at.map((n) => `${String(n).padStart(10, "0")} 00000 n \n`).join("")}trailer\n<< /Size ${objs.length + 1} /Root 1 0 R >>\nstartxref\n${end}\n%%EOF\n`;
  return { pdf, scale: used, pages: pages.length };
}

// ---- Into 3D ----

/** Closed outlines as a model script. Outlines inside others become holes. */
export function toSolid(kind: "extrude" | "revolve", ents: Ent[], value: number, axis?: [P, P]): string {
  const num = (n: number) => { const s = Number(n.toFixed(3)).toString(); return s.includes(".") ? s : `${s}.0`; };
  let list: Shape[] = ents.map((e) => e as Shape), side = 1;
  if (kind === "revolve") {
    const [a, b] = axis!, up = G.spin(a, Math.PI / 2 - G.angle(a, b)), back = G.shift(G.mul(a, -1)); list = list.map((e) => G.move(G.move(e, up), back));
    const x = G.boxOf(list.flatMap((e) => G.flatten(e, 0.05))); if (x[0] < -1e-3 && x[2] > 1e-3) throw new Error("The outline crosses the axis. Keep it on one side."); if (x[2] <= 1e-3) side = -1;
    if (side < 0) list = list.map((e) => G.move(e, G.mirror([0, 0], [0, 1])));
  } else { const x = G.boxOf(list.flatMap((e) => G.flatten(e, 0.05))); list = list.map((e) => G.move(e, G.shift([-(x[0] + x[2]) / 2, -(x[1] + x[3]) / 2]))); }
  const rings = list.map((e) => ({ e, p: G.flatten(e, 0.02).slice(1), a: G.area(e) })).filter((r) => r.a > 1e-6).sort((a, b) => b.a - a.a); if (!rings.length) throw new Error("Those outlines have no area.");
  const out = rings.map((r, i) => { const depth = rings.slice(0, i).filter((o) => G.inside(r.p[0], o.p)).length, s = r.e.t === "circle" ? `circle(${num(r.e.r)}).move(${num(r.e.c[0])}, ${num(r.e.c[1])})` : `polygon([${r.p.map((p) => `[${num(p[0])}, ${num(p[1])}]`).join(", ").replace(/((?:\[[^\]]*\], ){6})/g, "$1\n  ")}])`; return i ? `outline ${depth % 2 ? "-=" : "+="} ${s};` : `let outline = ${s};`; });
  return kind === "extrude"
    ? `// Extruded from the drawing.\nlet height = param("height", ${num(Math.abs(value))}, ${num(Math.min(0.5, Math.abs(value)))}, ${num(Math.max(50, Math.abs(value) * 4))});\n\n${out.join("\n")}\noutline.extrude(height)\n`
    : `// Revolved from the drawing.\nlet turn = param("turn", ${num(Math.min(360, Math.abs(value)))}, 10.0, 360.0);\n\n${out.join("\n")}\noutline.revolve(turn)\n`;
}

/** Top, front and right views of a model, third angle, from its sharp edges. */
/** The model is in millimetres; `unit` is the drawing's. */
export function views(edges: Float32Array, min: number[], max: number[], unit: keyof typeof UNIT_MM = "mm"): Shape[] {
  const gap = Math.max(15, Math.max(...max.map((m, i) => m - min[i])) * 0.3), W = max[0] - min[0], H = max[2] - min[2], out: Shape[] = [];
  const see: ((x: number, y: number, z: number) => P)[] = [(x, _y, z) => [x - min[0], z - min[2]], (x, y) => [x - min[0], y - min[1] + H + gap], (_x, y, z) => [y - min[1] + W + gap, z - min[2]]];
  for (const f of see) {
    const seen = new Set<string>(), key = (p: P) => `${p[0].toFixed(2)},${p[1].toFixed(2)}`, lines: Shape[] = [];
    for (let i = 0; i + 5 < edges.length; i += 6) { const a = f(edges[i], edges[i + 1], edges[i + 2]), b = f(edges[i + 3], edges[i + 4], edges[i + 5]), k = [key(a), key(b)].sort().join(" "); if (G.dist(a, b) < 0.01 || seen.has(k)) continue; seen.add(k); lines.push({ t: "line", a, b }); }
    out.push(...(lines.length < 1500 ? G.join(lines) : lines));
  }
  const m = G.spin([0, 0], 0, 1 / UNIT_MM[unit]); return unit === "mm" ? out : out.map((s) => G.move(s, m));
}
