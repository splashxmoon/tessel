/** What a drawing works out for itself: hole tables, the parts list, stack-ups, fits and hole notes. */
import { UNIT_MM, type Doc } from "./commands.ts";
import { angleTolerance, general, readGeneral, zone, type General } from "./fits.ts";
import type { Rules } from "./gdt.ts";
import * as G from "./geom.ts";
import type { DimTol, Ent, P } from "./geom.ts";
import { stack, verdict, type Link } from "./stack.ts";
import { callout, noteWords } from "./notes.ts";
import { holeTags, isView, trueAt, type PartRow, type View } from "./views.ts";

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
export function fitted(e: Dim, zoneName: string, d: Doc): DimTol { return { k: "fit", fit: zoneName, ...zoneOf(zoneName, G.measure(e) * styleOf(d, e.style).times * UNIT_MM[d.units.unit], d) }; }
/** The deviations of a zone in drawing units, for a size in millimetres. */
export function zoneOf(name: string, size: number, d: Doc): { up: number; low: number } { const mm = UNIT_MM[d.units.unit], [low, up] = zone(name, +size.toFixed(6)), r = (n: number) => +(n / mm).toFixed(d.units.unit === "mm" ? 6 : 5) + 0; return { up: r(up), low: r(low) }; }

/** A length of the model in the drawing's unit, with as many decimals as its sizes have. */
export function sizeWords(mm: number, d: Doc): string { const u = d.units.unit, st = styleOf(d, d.dim), v = mm / UNIT_MM[u]; return u === "in" ? G.sayLength(v, st.kind === "decimal" ? Math.max(3, st.prec) : st.prec, st.kind, st.zeros, st.bare) : st.zeros ? v.toFixed(st.prec) : G.fmt(v, Math.max(2, st.prec)); }
export function holeRows(v: View, zero: P, d: Doc): string[][] { return [["Hole", "X", "Y", "Size"], ...holeTags(v).map(({ tag, hole }) => [tag, sizeWords(hole.at[0] - zero[0], d), sizeWords(hole.at[1] - zero[1], d), callout(hole, 1, d).replace(/\n/g, "  ")])]; }
export const mass = (g: number) => (g >= 1000 ? `${G.fmt(g / 1000, 3)} kg` : `${G.fmt(g, g < 10 ? 2 : 1)} g`);
export function partRows(parts: PartRow[]): string[][] {
  const known = parts.every((p) => p.grams !== null), all = parts.reduce((n, p) => n + (p.grams ?? 0) * p.quantity, 0);
  return [["Item", "Quantity", "Part", "Material", "Mass each", "Mass"], ...parts.map((p, i) => [`${i + 1}`, `${p.quantity}`, p.name, p.material || "not set", p.grams === null ? "not known" : mass(p.grams), p.grams === null ? "" : mass(p.grams * p.quantity)]), ["", `${parts.reduce((n, p) => n + p.quantity, 0)}`, "All", "", "", known ? mass(all) : all ? `${mass(all)} and more` : "not known"]];
}
type StackOf = Extract<G.TableOf, { k: "stack" }>;
/** The links of a chain, from the dimensions as they are now and the sizes that were typed. */
export function chain(of: Omit<StackOf, "k">, d: Doc, find: (id: number) => Ent | undefined): Link[] {
  const partOf = (e: Dim) => { const id = Object.values(e.tie ?? {}).find((t) => t && isView(find(t[0]), d.blocks))?.[0], sheet = d.sheets.find((s) => s.made?.includes(e.id)); if (sheet?.part) return sheet.part; const v = id === undefined ? null : find(id), n = v?.t === "insert" ? [...new Set(d.blocks[v.name].view!.parts)].map((i) => d.blocks[v.name].view!.names[i]) : []; return n.length === 1 ? n[0] : undefined; };
  return [...of.dims.map(([id, way], i): Link => { const e = find(id); if (e?.t !== "dim") throw new Error(`Size ${i + 1} of the chain is no longer on the drawing.`); if (e.lost) throw new Error(`Size ${i + 1} of the chain lost the edge it was on. Place it again.`); const t = limitsOf(e, d); if (!t) throw new Error(`${G.dimLabel(e, styleOf(d, e.style))} has no tolerance. Give it one with DIMTOL, or the drawing a general one with GENTOL.`); return { name: G.dimLabel({ ...e, tol: undefined, text: undefined }, { ...styleOf(d, e.style), tol: "none" }), way, size: G.measure(e) * styleOf(d, e.style).times, part: partOf(e), ...t }; }), ...(of.typed ?? [])];
}
/** The stack with its working: every link, both sums written out, and whether the gap is where it has to be.
 *  Worst case adds the half widths; root sum square is the usual statistical sum (ASME Y14.5.1 and any text on tolerance analysis). */
export function stackRows(links: Link[], need?: StackOf["need"]): string[][] {
  const s = stack(links), f = (n: number) => G.fmt(n, 4), pc = (n: number) => `${Math.round(n * 100)}%`;
  const rows = [["Size", "Part", "Way", "Nominal", "Lowest", "Highest", "Share"], ...links.map((l, i) => [`${l.name}${l.general ? " (general)" : ""}`, l.part ?? "", l.way > 0 ? "+" : "-", f(l.size), f(l.size + l.low), f(l.size + l.up), pc(s.share[i])]), ["Worst case", "", "", f(s.nominal), f(s.worst[0]), f(s.worst[1]), "100%"], ["Root sum square", "", "", f(s.nominal), f(s.rss[0]), f(s.rss[1]), s.spread ? pc(s.root / s.spread) : ""]];
  if (need) { const v = verdict(s, need), [lo, hi] = need, all = lo !== null && hi !== null ? `${f(lo)} to ${f(hi)}` : lo !== null ? `${f(lo)} or more` : `${f(hi!)} or less`; rows.push(["Needed", "", "", all, "", "", v.worst ? "always met" : v.rss ? "met by most" : "not met"]); }
  return rows;
}
/** The working in words, a line each. */
export function stackSteps(links: Link[], need?: StackOf["need"]): string[] {
  const s = stack(links), f = (n: number) => G.fmt(n, 4), half = links.map((l) => f((l.up - l.low) / 2)), sum = links.map((l, i) => `${l.way > 0 ? (i ? "+ " : "") : "- "}${f(l.size + (l.up + l.low) / 2)}`).join(" "), out = [`Middle: ${sum} = ${f(s.middle)}`, `Worst case: ${half.join(" + ")} = ±${f(s.spread)}, so ${f(s.worst[0])} to ${f(s.worst[1])}`, `Root sum square: √(${half.map((h) => `${h}²`).join(" + ")}) = ±${f(s.root)}, so ${f(s.rss[0])} to ${f(s.rss[1])}`, "Root sum square takes the sizes as independent, centred, and with their limits at three standard deviations. About 3 in 1000 then fall outside."];
  if (need) { const v = verdict(s, need); out.push(v.worst ? "The gap is where it has to be even in the worst case." : v.rss ? `In the worst case it misses by ${f(v.short)}. By root sum square it holds.` : `It misses by ${f(v.short)} in the worst case, and does not hold by root sum square either.`); } return out;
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
      if (e.t === "leader" && e.hole && e.tie?.a) { const v = viewOf(e.tie.a[0]), n = e.tie.a[1].split("|")[1], h = v?.holes.find((x) => x.pin === n), on = find(e.tie.a[0]); if (!v || on?.t !== "insert") return e; const tol = h && e.tol?.k === "fit" ? { k: "fit" as const, fit: e.tol.fit, ...zoneOf(e.tol.fit!, h.d, d) } : e.tol, text = noteWords({ ...e, tol }, d, { e: on, v }); return text === null || text === e.text ? e : { ...e, text, ...(tol ? { tol } : {}) }; }
      if (e.t === "table" && e.of) {
        const of = e.of; let rows: string[][] | null = null, next = of; if (of.k === "parts" && d.parts) rows = partRows(d.parts); if (of.k === "stack") rows = stackRows(chain(of, d, find), of.need);
        if (of.k === "holes") { const v = viewOf(of.view), pin = of.pin && v?.pins.find(([n]) => n === of.pin); if (v) { const zero: P = pin ? trueAt(v.spec, G.mul(pin[1], 1 / v.k)) : of.low ? trueAt(v.spec, [v.box[0] / v.k, v.box[1] / v.k]) : of.zero; if (!G.same(zero, of.zero, 1e-6)) next = { ...of, zero }; rows = holeRows(v, zero, d); } }
        return rows && (next !== of || JSON.stringify(rows) !== JSON.stringify(e.rows)) ? { ...e, rows, of: next } : e;
      }
    } catch (x) { if (e.t === "table" && e.of?.k === "stack") { const rows = [[x instanceof Error ? x.message : String(x)]]; return JSON.stringify(rows) === JSON.stringify(e.rows) ? e : { ...e, rows }; } }
    return e;
  };
  const ents = d.ents.map((e) => { const n = one(e); if (n !== e) changed = true; return n; }); return changed ? { ...d, ents } : d;
}
