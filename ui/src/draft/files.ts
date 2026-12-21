/** Drawings in and out: DXF, PDF, and outlines turned into a solid model's script. */
import { blank, LTYPES, type Doc, type Layer } from "./commands.ts";
import * as G from "./geom.ts";
import type { Ent, P, Shape } from "./geom.ts";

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

// ---- DXF out (release 12, which every CAD program reads) ----

const plain = (s: string) => s.replace(/⌀/g, "%%c").replace(/°/g, "%%d").replace(/±/g, "%%p").replace(/[^\x20-\x7e]/g, (c) => `\\U+${c.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0")}`);
const safe = (s: string) => s.toUpperCase().replace(/[^A-Z0-9$_*-]/g, "_").slice(0, 31) || "_";
export function writeDxf(doc: Doc): string {
  const o: string[] = [], g = (...v: (string | number)[]) => { for (let i = 0; i < v.length; i += 2) o.push(String(v[i]).padStart(3), String(v[i + 1])); };
  const pt = (p: P, k = 10) => g(k, n6(p[0]), k + 10, n6(p[1]), k + 20, "0.0");
  // The exact drawing travels along in comments, which other programs skip.
  const own = JSON.stringify(doc).replace(/[^\x20-\x7e]/g, (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, "0")}`);
  const ents = doc.ents.flatMap((e) => (e.t === "insert" && doc.blocks[e.name]) || e.t !== "insert" ? [e] : []);
  const b = ents.length ? G.boxOf(ents.flatMap((e) => { const x = G.bounds(e, doc.blocks); return [[x[0], x[1]], [x[2], x[3]]] as P[]; })) : [0, 0, 100, 100];
  g(999, "Drawn in Tessel", 0, "SECTION", 2, "HEADER", 9, "$ACADVER", 1, "AC1009", 9, "$INSUNITS", 70, 4, 9, "$MEASUREMENT", 70, 1, 9, "$LTSCALE", 40, n6(doc.ltscale));
  g(9, "$EXTMIN"); pt([b[0], b[1]]); g(9, "$EXTMAX"); pt([b[2], b[3]]); g(0, "ENDSEC", 0, "SECTION", 2, "TABLES");
  const lts = Object.entries(LTYPES);
  g(0, "TABLE", 2, "LTYPE", 70, lts.length);
  for (const [n, d] of lts) { g(0, "LTYPE", 2, n.toUpperCase(), 70, 0, 3, n, 72, 65, 73, d.length, 40, n6(d.reduce((x, y) => x + y, 0))); d.forEach((x, i) => g(49, n6(i % 2 ? -x : x))); }
  g(0, "ENDTAB", 0, "TABLE", 2, "LAYER", 70, doc.layers.length);
  for (const l of doc.layers) g(0, "LAYER", 2, safe(l.name), 70, (l.frozen ? 1 : 0) + (l.locked ? 4 : 0), 62, (l.on ? 1 : -1) * toAci(l.color), 6, l.ltype.toUpperCase());
  g(0, "ENDTAB", 0, "TABLE", 2, "STYLE", 70, 1, 0, "STYLE", 2, "STANDARD", 70, 0, 40, "0.0", 41, "1.0", 50, "0.0", 71, 0, 42, "2.5", 3, "txt", 4, "", 0, "ENDTAB", 0, "ENDSEC");
  const put = (e: Ent) => {
    const head = (t: string) => { g(0, t, 8, safe(e.layer)); if (e.ltype) g(6, e.ltype.toUpperCase()); if (e.color) g(62, toAci(e.color)); };
    const poly = (pts: P[], closed: boolean, bulge?: number[]) => { if (pts.length < 2) return; if (pts.length === 2 && !closed && !bulge?.[0]) { head("LINE"); pt(pts[0]); pt(pts[1], 11); return; } head("POLYLINE"); g(66, 1); pt([0, 0]); g(70, closed ? 1 : 0); pts.forEach((p, i) => { g(0, "VERTEX", 8, safe(e.layer)); pt(p); if (bulge?.[i]) g(42, n6(bulge[i])); }); g(0, "SEQEND", 8, safe(e.layer)); };
    const words = (at: P, h: number, rot: number, s: string, centre = false) => s.split("\n").forEach((l, i) => { const p = G.add(at, G.polar([0, 0], rot - Math.PI / 2, i * h * 1.5)); if (!l) return; head("TEXT"); pt(p); g(40, n6(h), 1, plain(l), 50, n6(deg(rot))); if (centre) { g(72, 1); pt(p, 11); g(73, 2); } });
    switch (e.t) {
      case "line": head("LINE"); pt(e.a); pt(e.b, 11); break;
      case "xline": { const u = G.mul(G.unit(G.sub(e.b, e.a)), 1e4); head("LINE"); pt(G.sub(e.a, u)); pt(G.add(e.a, u), 11); break; }
      case "circle": head("CIRCLE"); pt(e.c); g(40, n6(e.r)); break;
      case "arc": head("ARC"); pt(e.c); g(40, n6(e.r), 50, n6(deg(G.norm(e.s))), 51, n6(deg(G.norm(e.e)))); break;
      case "pline": poly(e.pts, e.closed, e.bulge); break;
      case "ellipse": case "spline": { const p = G.flatten(e, 0.005), c = G.isClosed(e); poly(c ? p.slice(1) : p, c); break; }
      case "point": head("POINT"); pt(e.at); break;
      case "text": words(e.at, e.h, e.rot, e.text); break;
      case "insert": head("INSERT"); g(2, safe(e.name)); pt(e.at); g(41, n6(e.scale), 42, n6(e.flip ? -e.scale : e.scale), 43, n6(e.scale), 50, n6(deg(e.rot))); break;
      default: for (const d of G.draw(e, doc.blocks, 0.01)) {
        d.lines.forEach((l) => poly(l, false));
        d.fills.forEach((f) => { if (f.length === 3 || f.length === 4) { head("SOLID"); [f[0], f[1], f[3] ?? f[2], f[2]].forEach((p, i) => pt(p, 10 + i)); } else poly(f, true); });
        if (d.text) words(d.text.at, d.text.h, d.text.rot, d.text.text, e.t === "dim");
      }
    }
  };
  g(0, "SECTION", 2, "BLOCKS");
  for (const [n, k] of Object.entries(doc.blocks)) { g(0, "BLOCK", 8, "0", 2, safe(n), 70, 0); pt(k.base); g(3, safe(n)); k.ents.forEach(put); g(0, "ENDBLK", 8, "0"); }
  g(0, "ENDSEC", 0, "SECTION", 2, "ENTITIES"); ents.forEach(put); g(0, "ENDSEC");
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
  let id = 1, unit = 1, section = "", block: { name: string; base: P; ents: Ent[] } | null = null;
  const header = recs.find((r) => r.t === "SECTION" && r.g.some(([c, v]) => c === 2 && v.trim() === "HEADER"));
  if (header) { const i = header.g.findIndex(([c, v]) => c === 9 && v.trim() === "$INSUNITS"); if (i >= 0) unit = ({ 1: 25.4, 2: 304.8, 5: 10, 6: 1000, 13: 0.001, 14: 100 } as Record<number, number>)[+header.g[i + 1][1]] ?? 1; const j = header.g.findIndex(([c, v]) => c === 9 && v.trim() === "$LTSCALE"); if (j >= 0) doc.ltscale = +header.g[j + 1][1] || 1; }
  const ltype = (s?: string) => Object.keys(LTYPES).find((k) => s && s.trim().toUpperCase().startsWith(k.toUpperCase().slice(0, 5))) ?? null;
  const layer = (n: string) => { if (!doc.layers.some((l) => l.name === n)) doc.layers.push({ name: n, color: "#ffffff", ltype: "Continuous", lw: 0.25, on: true, frozen: false, locked: false }); return n; };
  const take = (r: Rec): Ent[] => {
    const one = (c: number) => r.g.find((x) => x[0] === c)?.[1], num = (c: number, d = 0) => { const v = parseFloat(one(c) ?? ""); return Number.isFinite(v) ? v : d; };
    // Entities drawn on the underside are mirrored.
    const under = num(230, 1) < 0 && !["LINE", "ELLIPSE", "SPLINE", "POINT", "MTEXT"].includes(r.t), fx = under ? -unit : unit;
    const at = (c: number): P => [num(c) * fx, num(c + 10) * unit], many = (c: number): P[] => { const o: P[] = []; r.g.forEach(([k, v]) => { if (k === c) o.push([+v * fx, 0]); else if (k === c + 10 && o.length) o[o.length - 1][1] = +v * unit; }); return o; };
    const aci = one(62) === undefined ? 256 : num(62), base = { layer: layer((one(8) ?? "0").trim()), color: one(420) !== undefined ? hex([16, 8, 0].map((s) => (num(420) >> s) & 255)) : aci > 0 && aci < 256 ? hex(ACI[aci]) : null, ltype: ltype(one(6)), lw: num(370, -1) >= 0 ? num(370) / 100 : null };
    const mk = (s: Shape): Ent[] => [{ ...base, ...s, id: id++ } as Ent];
    switch (r.t) {
      case "LINE": return mk({ t: "line", a: at(10), b: at(11) });
      case "XLINE": case "RAY": return mk({ t: "xline", a: at(10), b: G.add(at(10), [num(11), num(21)]) });
      case "POINT": return mk({ t: "point", at: at(10) });
      case "CIRCLE": return mk({ t: "circle", c: at(10), r: num(40) * unit });
      case "ARC": { const s = rad(num(50)), e = rad(num(51)); return mk({ t: "arc", c: at(10), r: num(40) * unit, s: G.norm(under ? Math.PI - e : s), e: G.norm(under ? Math.PI - s : e) }); }
      case "ELLIPSE": { const f = num(230, 1) < 0, a = num(41), b = num(42, G.TAU); return mk({ t: "ellipse", c: at(10), major: at(11), ratio: num(40, 1), s: f ? G.TAU - b : a, e: f ? G.TAU - a : b }); }
      case "LWPOLYLINE": { const pts: P[] = [], bulge: number[] = []; r.g.forEach(([k, v]) => { if (k === 10) { pts.push([+v * fx, 0]); bulge.push(0); } else if (k === 20 && pts.length) pts[pts.length - 1][1] = +v * unit; else if (k === 42 && pts.length) bulge[bulge.length - 1] = under ? -v : +v; }); return pts.length > 1 ? mk({ t: "pline", pts, bulge, closed: (num(70) & 1) === 1 }) : []; }
      case "POLYLINE": {
        if (num(70) & 80) { skipped.set("3D mesh", (skipped.get("3D mesh") ?? 0) + 1); return []; }
        const v = r.kids.map((k) => { const n = (c: number) => parseFloat(k.g.find((x) => x[0] === c)?.[1] ?? "0"); return { p: [n(10) * fx, n(20) * unit] as P, b: under ? -n(42) : n(42), f: n(70) }; }).filter((k) => !(k.f & 16));
        return v.length > 1 ? mk({ t: "pline", pts: v.map((k) => k.p), bulge: v.map((k) => k.b), closed: (num(70) & 1) === 1 }) : [];
      }
      case "SPLINE": { const fit = many(11), ctl = many(10), kn = r.g.filter((x) => x[0] === 40).map((x) => +x[1]), w = r.g.filter((x) => x[0] === 41).map((x) => +x[1]), d = num(71, 3), closed = (num(70) & 1) === 1; if (ctl.length > d && kn.length >= ctl.length + d + 1) { const pts = bspline(d, kn, ctl, w); if (closed) pts.pop(); return mk({ t: "pline", pts, bulge: pts.map(() => 0), closed }); } return fit.length > 1 ? mk({ t: "spline", pts: fit, closed }) : []; }
      case "TEXT": case "ATTRIB": { const h = num(40, 2.5) * unit, text = unplain(one(1) ?? ""), rot = rad(num(50)), a = num(72), v = num(73); if (!text.trim()) return []; if (!a && !v) return mk({ t: "text", at: at(10), h, rot, text }); const p = one(11) !== undefined ? at(11) : at(10), dx = a === 1 || a === 4 ? 0.5 : a === 2 ? 1 : 0, dy = a === 4 || v === 2 ? 0.5 : v === 3 ? 1 : 0; return mk({ t: "text", at: G.sub(p, G.go(G.spin([0, 0], rot), [G.textWidth(text, h) * dx, h * dy])), h, rot, text }); }
      case "MTEXT": { const h = num(40, 2.5) * unit, text = mtext(r.g.filter((x) => x[0] === 3).map((x) => x[1]).join("") + (one(1) ?? "")), k = num(71, 1) - 1, n = text.split("\n").length, rot = one(11) !== undefined ? Math.atan2(num(21), num(11)) : rad(num(50)); if (!text.trim()) return []; const row = Math.floor(k / 3), tall = h * (1 + (n - 1) * 1.5), y = row === 0 ? -h : row === 1 ? tall / 2 - h : tall - h; return mk({ t: "text", at: G.add(at(10), G.go(G.spin([0, 0], rot), [(-G.textWidth(text, h) * (k % 3)) / 2, y])), h, rot, text }); }
      case "SOLID": case "TRACE": case "3DFACE": { const p = [at(10), at(11), at(13), at(12)].filter((q, i, l) => i === 0 || !G.same(q, l[i - 1])); return p.length > 2 ? mk(r.t === "3DFACE" ? { t: "pline", pts: p, bulge: p.map(() => 0), closed: true } : { t: "hatch", loops: [p], pattern: "SOLID", scale: 1, angle: 0 }) : []; }
      case "LEADER": { const p = many(10); return p.length > 1 ? mk({ t: "leader", pts: p, text: "", h: 3.5 * unit }) : []; }
      case "INSERT": case "DIMENSION": {
        const name = (one(2) ?? "").trim(); if (!name) return [];
        if (r.t === "DIMENSION") return mk({ t: "insert", name, at: [0, 0], scale: 1, rot: 0, flip: false });
        const sx = num(41, 1), sy = num(42, 1), out: Ent[] = [], cols = Math.max(1, num(70, 1)), rows = Math.max(1, num(71, 1)); let rot = rad(num(50)), flip = sy < 0 !== sx < 0; if (sx < 0) rot += Math.PI; if (under) { rot = Math.PI - rot; flip = !flip; }
        for (let i = 0; i < cols; i++) for (let j = 0; j < rows; j++) out.push(...mk({ t: "insert", name, at: G.add(at(10), G.go(G.spin([0, 0], rad(num(50))), [i * num(44) * unit, j * num(45) * unit])), scale: Math.abs(sx) || 1, rot, flip }));
        return [...out, ...r.kids.filter((k) => k.t === "ATTRIB").flatMap(take)];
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
      default: if (!["SEQEND", "ENDSEC", "VERTEX", "ENDTAB", "ENDBLK", "VIEWPORT", "ATTDEF"].includes(r.t)) skipped.set(r.t, (skipped.get(r.t) ?? 0) + 1); return [];
    }
  };
  for (let i = 0; i < recs.length; i++) {
    const r = recs[i], v = (c: number) => r.g.find((x) => x[0] === c)?.[1];
    if (r.t === "SECTION") { section = (v(2) ?? "").trim(); continue; }
    if (r.t === "EOF") break;
    if (section === "TABLES" && r.t === "LAYER") { const n = (v(2) ?? "0").trim(), c = +(v(62) ?? 7), f = +(v(70) ?? 0); layer(n); const lw = +(v(370) ?? -3), l: Partial<Layer> = { color: v(420) !== undefined ? hex([16, 8, 0].map((s) => (+v(420)! >> s) & 255)) : hex(ACI[Math.min(255, Math.abs(c)) || 7]), on: c >= 0, frozen: !!(f & 1), locked: !!(f & 4), ltype: ltype(v(6)) ?? "Continuous", lw: lw >= 0 ? lw / 100 : 0.25 }; doc.layers = doc.layers.map((x) => (x.name === n ? { ...x, ...l } : x)); continue; }
    if (section !== "BLOCKS" && section !== "ENTITIES") continue;
    if (r.t === "BLOCK") { block = { name: (v(2) ?? "").trim(), base: [+(v(10) ?? 0) * unit, +(v(20) ?? 0) * unit], ents: [] }; continue; }
    if (r.t === "ENDBLK") { if (block && !/^\*(model|paper)_space/i.test(block.name)) doc.blocks[block.name] = { base: block.base, ents: block.ents }; block = null; continue; }
    if (r.t === "POLYLINE" || (r.t === "INSERT" && v(66)?.trim() === "1")) while (recs[i + 1] && ["VERTEX", "ATTRIB"].includes(recs[i + 1].t)) r.kids.push(recs[++i]);
    if (section === "ENTITIES" && v(67)?.trim() === "1") continue; // paper space
    (block ? block.ents : doc.ents).push(...take(r));
  }
  // A block name can differ in case from its use, and one that never came cannot be drawn.
  const names = new Map(Object.keys(doc.blocks).map((n) => [n.toUpperCase(), n])), mend = (l: Ent[]): Ent[] => l.flatMap((e): Ent[] => (e.t !== "insert" ? [e] : names.has(e.name.toUpperCase()) ? [{ ...e, name: names.get(e.name.toUpperCase())! }] : []));
  doc.ents = mend(doc.ents); for (const b of Object.values(doc.blocks)) b.ents = mend(b.ents);
  return { doc, skipped: [...skipped].map(([n, c]) => `${c} ${n}`) };
}

// ---- PDF ----

export const PAPERS: Record<string, [number, number]> = { A4: [297, 210], A3: [420, 297], A2: [594, 420], A1: [841, 594], Letter: [279.4, 215.9], Tabloid: [431.8, 279.4] };
/** A one-page vector PDF, each character one byte. `scale` is paper mm per drawing mm; 0 fits the page. */
export function writePdf(doc: Doc, o: { paper: string; portrait: boolean; scale: number; mono: boolean; title: string }): { pdf: string; scale: number } {
  let [W, H] = PAPERS[o.paper] ?? PAPERS.A4; if (o.portrait) [W, H] = [H, W];
  const shown = doc.ents.filter((e) => { const l = doc.layers.find((x) => x.name === e.layer); return e.t !== "xline" && (!l || (l.on && !l.frozen)); }); if (!shown.length) throw new Error("There is nothing to print.");
  const b = G.boxOf(shown.flatMap((e) => { const x = G.bounds(e, doc.blocks); return [[x[0], x[1]], [x[2], x[3]]] as P[]; })), foot = 9, m = 10;
  const k = o.scale || Math.min((W - 2 * m) / Math.max(1e-6, b[2] - b[0]), (H - 2 * m - foot) / Math.max(1e-6, b[3] - b[1])), mm = 72 / 25.4;
  const X = (p: P): P => [(W / 2 + (p[0] - (b[0] + b[2]) / 2) * k) * mm, ((H + foot) / 2 + (p[1] - (b[1] + b[3]) / 2) * k) * mm], f = (n: number) => n.toFixed(3), s: string[] = ["1 J 1 j"];
  const ansi = (t: string) => [...t.replace(/⌀/g, "Ø")].map((c) => { const n = c.charCodeAt(0); return n > 255 ? "?" : "()\\".includes(c) ? `\\${c}` : c; }).join("");
  const ink = (c: string, fill: boolean) => { const v = rgb(c), dark = o.mono || Math.min(...v) > 200 ? [0, 0, 0] : v; return `${dark.map((n) => (n / 255).toFixed(3)).join(" ")} ${fill ? "rg" : "RG"}`; };
  const words = (t: string, p: P, size: number, rot: number) => s.push(`BT /F1 ${f(size)} Tf ${f(Math.cos(rot))} ${f(Math.sin(rot))} ${f(-Math.sin(rot))} ${f(Math.cos(rot))} ${f(p[0])} ${f(p[1])} Tm (${ansi(t)}) Tj ET`);
  for (const e of shown) for (const d of G.draw(e, doc.blocks, 0.02 / k)) {
    const l = doc.layers.find((x) => x.name === d.ent.layer) ?? doc.layers[0], c = d.ent.color ?? l.color, dash = LTYPES[d.ent.ltype ?? l.ltype] ?? [];
    s.push(ink(c, false), ink(c, true), `${f((d.ent.lw ?? l.lw) * mm)} w [${dash.map((n) => f(Math.max(0.1, n * doc.ltscale * k * mm))).join(" ")}] 0 d`);
    for (const x of d.lines) if (x.length > 1) s.push(x.map((p, i) => { const q = X(p); return `${f(q[0])} ${f(q[1])} ${i ? "l" : "m"}`; }).join(" ") + " S");
    if (d.fills.length) s.push(d.fills.map((x) => x.map((p, i) => { const q = X(p); return `${f(q[0])} ${f(q[1])} ${i ? "l" : "m"}`; }).join(" ") + " h").join(" ") + " f*");
    if (d.text) { const t = d.text, size = (t.h * k * mm) / 0.72; t.text.split("\n").forEach((row, i) => { let p = X(t.at); const w = [...row].length * size * 0.52; if (d.ent.t === "dim") p = G.sub(p, G.go(G.spin([0, 0], t.rot), [w / 2, size * 0.36])); words(row, G.add(p, G.polar([0, 0], t.rot - Math.PI / 2, i * t.h * 1.5 * k * mm)), size, t.rot); }); }
  }
  s.push("0 0 0 rg"); words(`${o.title}   Scale ${k >= 1 ? `${G.fmt(k, 3)}:1` : `1:${G.fmt(1 / k, 3)}`}   ${o.paper}   mm`, [m * mm, 5 * mm], 8, 0);
  const body = s.join("\n"), objs = ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${f(W * mm)} ${f(H * mm)}] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>`, `<< /Length ${body.length} >>\nstream\n${body}\nendstream`, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"];
  let pdf = "%PDF-1.4\n"; const at = objs.map((x, i) => { const n = pdf.length; pdf += `${i + 1} 0 obj\n${x}\nendobj\n`; return n; }), end = pdf.length;
  pdf += `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n${at.map((n) => `${String(n).padStart(10, "0")} 00000 n \n`).join("")}trailer\n<< /Size ${objs.length + 1} /Root 1 0 R >>\nstartxref\n${end}\n%%EOF\n`;
  return { pdf, scale: k };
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
export function views(edges: Float32Array, min: number[], max: number[]): Shape[] {
  const gap = Math.max(15, Math.max(...max.map((m, i) => m - min[i])) * 0.3), W = max[0] - min[0], H = max[2] - min[2], out: Shape[] = [];
  const see: ((x: number, y: number, z: number) => P)[] = [(x, _y, z) => [x - min[0], z - min[2]], (x, y) => [x - min[0], y - min[1] + H + gap], (_x, y, z) => [y - min[1] + W + gap, z - min[2]]];
  for (const f of see) {
    const seen = new Set<string>(), key = (p: P) => `${p[0].toFixed(2)},${p[1].toFixed(2)}`, lines: Shape[] = [];
    for (let i = 0; i + 5 < edges.length; i += 6) { const a = f(edges[i], edges[i + 1], edges[i + 2]), b = f(edges[i + 3], edges[i + 4], edges[i + 5]), k = [key(a), key(b)].sort().join(" "); if (G.dist(a, b) < 0.01 || seen.has(k)) continue; seen.add(k); lines.push({ t: "line", a, b }); }
    out.push(...(lines.length < 1500 ? G.join(lines) : lines));
  }
  return out;
}
