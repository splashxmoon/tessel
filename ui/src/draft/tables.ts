/** What a drawing works out for itself: hole tables, the parts list, stack-ups, fits and hole notes. */
import { UNIT_MM, type Doc } from "./commands.ts";
import { angleTolerance, general, readGeneral, zone, type General } from "./fits.ts";
import type { Rules } from "./gdt.ts";
import * as G from "./geom.ts";
import type { DimTol, Ent, P } from "./geom.ts";
import { stack, type Link } from "./stack.ts";
import { holeTags, isView, type Hole, type PartRow, type View } from "./views.ts";

/** The rules a drawing follows, how its views are laid out, and its general tolerances. */
export type Std = { rules: Rules; angle: 1 | 3; general?: string };
export const stdOf = (d: Doc): Std => d.std ?? (d.units.unit === "in" || d.units.unit === "ft" ? { rules: "asme", angle: 3 } : { rules: "iso", angle: 1 });
type Dim = Extract<Ent, { t: "dim" }>;
const styleOf = (d: Doc, s?: string) => d.dims[s ?? "Standard"] ?? G.STANDARD;
const generalOf = (d: Doc): General | null => { const s = stdOf(d).general; if (!s) return null; try { return readGeneral(s); } catch { return null; } };

/** Signed limits of a size from its own tolerance, its style or the general note; null when it has none. */
export function limitsOf(e: Dim, d: Doc): { up: number; low: number; general?: boolean } | null {
  const t = e.tol, st = styleOf(d, e.style); if (t) { if (t.k === "basic" || t.k === "ref") return null; const up = t.up ?? 0; return { up, low: t.k === "equal" ? -up : (t.low ?? 0) }; }
  if (st.tol !== "none") return { up: st.up, low: st.tol === "equal" ? -st.up : -st.low };
  const g = generalOf(d); if (!g) return null; const v = G.measure(e) * (e.kind === "angular" ? 1 : st.times), mm = UNIT_MM[d.units.unit], angle = e.kind === "angular";
  const n = "iso" in g ? (angle ? angleTolerance(g.iso, Math.min(G.dist(e.c!, e.a), G.dist(e.c!, e.b)) * mm) : general(g, v * mm, 0, e.kind === "radius" ? "radius" : "length")) : general(g, v, (G.sayLength(v, st.prec, "decimal", st.zeros).split(".")[1] ?? "").length, angle ? "angle" : "length");
  return n === null ? null : { up: angle || !("iso" in g) ? n : n / mm, low: -(angle || !("iso" in g) ? n : n / mm), general: true };
}
/** A fit's limits in drawing units on the size as it is now. */
export function fitted(e: Dim, zoneName: string, d: Doc): DimTol { const mm = UNIT_MM[d.units.unit], [low, up] = zone(zoneName, G.measure(e) * styleOf(d, e.style).times * mm), r = (n: number) => +(n / mm).toFixed(d.units.unit === "mm" ? 6 : 5) + 0; return { k: "fit", fit: zoneName, up: r(up), low: r(low) }; }

const short = (n: number, unit: Doc["units"]["unit"], prec = 2) => G.fmt(n / UNIT_MM[unit], unit === "in" ? Math.max(3, prec) : prec);
/** A hole in one or more lines: how many, how wide, how deep, and what is at its mouth. */
export function callout(h: Hole, n: number, d: Doc): string {
  const u = d.units.unit, asme = stdOf(d).rules === "asme", f = (x: number) => short(x, u), l = [`${n > 1 ? `${n}${asme ? "X" : "×"} ` : ""}⌀${f(h.d)}${h.depth === null ? " THRU" : ` ↧${f(h.depth)}`}`];
  if (h.bore) l.push(`⌴ ⌀${f(h.bore[0])} ↧${f(h.bore[1])}`); if (h.sink) l.push(`⌵ ⌀${f(h.sink[0])} × ${G.fmt(h.sink[1], 1)}°`); if (h.far) l.push("FROM FAR SIDE"); return l.join("\n");
}
export const alike = (v: View, h: Hole) => v.holes.filter((x) => x.part === h.part && x.far === h.far && Math.abs(x.d - h.d) < 1e-3 && JSON.stringify([x.depth, x.bore, x.sink]) === JSON.stringify([h.depth, h.bore, h.sink]));
export function holeRows(v: View, zero: P, d: Doc): string[][] { const u = d.units.unit; return [["Hole", "X", "Y", "Size"], ...holeTags(v).map(({ tag, hole }) => [tag, short(hole.at[0] - zero[0], u), short(hole.at[1] - zero[1], u), callout(hole, 1, d).replace(/\n/g, "  ")])]; }
const mass = (g: number) => (g >= 1000 ? `${G.fmt(g / 1000, 3)} kg` : `${G.fmt(g, g < 10 ? 2 : 1)} g`);
export function partRows(parts: PartRow[]): string[][] {
  const known = parts.every((p) => p.grams !== null), all = parts.reduce((n, p) => n + (p.grams ?? 0) * p.quantity, 0);
  return [["Item", "Quantity", "Part", "Material", "Mass each", "Mass"], ...parts.map((p, i) => [`${i + 1}`, `${p.quantity}`, p.name, p.material || "not set", p.grams === null ? "not known" : mass(p.grams), p.grams === null ? "" : mass(p.grams * p.quantity)]), ["", `${parts.reduce((n, p) => n + p.quantity, 0)}`, "All", "", "", known ? mass(all) : `${mass(all)} and more`]];
}
/** The links of a chain, from the dimensions as they are now. */
export function chain(dims: [number, 1 | -1][], d: Doc, find: (id: number) => Ent | undefined): Link[] {
  return dims.map(([id, way], i) => { const e = find(id); if (e?.t !== "dim") throw new Error(`Size ${i + 1} of the chain is no longer on the drawing.`); const t = limitsOf(e, d); if (!t) throw new Error(`${G.dimLabel(e, styleOf(d, e.style))} has no tolerance. Give it one with DIMTOL, or the drawing a general one with GENTOL.`); return { name: G.dimLabel({ ...e, tol: undefined, text: undefined }, { ...styleOf(d, e.style), tol: "none" }), way, size: G.measure(e) * styleOf(d, e.style).times, ...t }; });
}
export function stackRows(links: Link[]): string[][] {
  const s = stack(links), f = (n: number) => G.fmt(n, 4), pc = (n: number) => `${Math.round(n * 100)}%`;
  return [["Size", "Way", "Nominal", "Lowest", "Highest", "Share"], ...links.map((l, i) => [`${l.name}${l.general ? " (general)" : ""}`, l.way > 0 ? "+" : "-", f(l.size), f(l.size + l.low), f(l.size + l.up), pc(s.share[i])]), ["Worst case", "", f(s.nominal), f(s.worst[0]), f(s.worst[1]), "100%"], ["Root sum square", "", f(s.nominal), f(s.rss[0]), f(s.rss[1]), s.spread ? pc(s.root / s.spread) : ""]];
}
const itemOf = (part: string, parts: PartRow[]) => { const i = parts.findIndex((p) => p.name === part || p.names.includes(part)); return i < 0 ? "?" : `${i + 1}`; };
/** Everything that is worked out from something else is worked out again. The same drawing comes back when nothing differs. */
export function settle(d: Doc): Doc {
  if (!d.ents.some((e) => e.t === "table" || (e.t === "dim" && e.tol?.k === "fit") || (e.t === "leader" && e.hole) || (e.t === "sym" && e.of))) return d;
  let ids: Map<number, Ent> | null = null, changed = false; const find = (id: number) => (ids ??= new Map(d.ents.map((e) => [e.id, e]))).get(id), viewOf = (id: number) => { const e = find(id); return isView(e, d.blocks) ? d.blocks[e.name].view! : null; };
  const one = (e: Ent): Ent => {
    try {
      if (e.t === "dim" && e.tol?.k === "fit") { const t = fitted(e, e.tol.fit!, d); return t.up === e.tol.up && t.low === e.tol.low ? e : { ...e, tol: t }; }
      if (e.t === "sym" && e.of && d.parts) { const text = itemOf(e.of, d.parts); return text === e.text ? e : { ...e, text }; }
      if (e.t === "leader" && e.hole && e.tie?.a) { const v = viewOf(e.tie.a[0]), n = e.tie.a[1].split("|")[1], h = v?.holes.find((x) => x.pin === n); if (!v || !h) return e; const text = callout(h, alike(v, h).length, d); return text === e.text ? e : { ...e, text }; }
      if (e.t === "table" && e.of) {
        const of = e.of; let rows: string[][] | null = null, next = of; if (of.k === "parts" && d.parts) rows = partRows(d.parts); if (of.k === "stack") rows = stackRows(chain(of.dims, d, find));
        if (of.k === "holes") { const v = viewOf(of.view), pin = of.pin && v?.pins.find(([n]) => n === of.pin); if (v) { const zero: P = pin ? (G.mul(pin[1], 1 / v.k) as P) : of.zero; if (!G.same(zero, of.zero, 1e-6)) next = { ...of, zero }; rows = holeRows(v, zero, d); } }
        return rows && (next !== of || JSON.stringify(rows) !== JSON.stringify(e.rows)) ? { ...e, rows, of: next } : e;
      }
    } catch (x) { if (e.t === "table" && e.of?.k === "stack") { const rows = [[x instanceof Error ? x.message : String(x)]]; return JSON.stringify(rows) === JSON.stringify(e.rows) ? e : { ...e, rows }; } }
    return e;
  };
  const ents = d.ents.map((e) => { const n = one(e); if (n !== e) changed = true; return n; }); return changed ? { ...d, ents } : d;
}
