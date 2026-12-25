/** Notes that read their words off the part: holes, threads, slots, bevels and radii, each with how many are alike. */
import { type Doc } from "./commands.ts";
import * as G from "./geom.ts";
import type { DimTol, Ent } from "./geom.ts";
import { bitsOf, chamfersOf, radiusAt, ringOf, slotsOf, square, type Square } from "./needs.ts";
import { sizeWords, stdOf } from "./tables.ts";
import { readThread } from "./threads.ts";
import { holeKind, trueAt, type Hole, type View } from "./views.ts";

type Leader = Extract<Ent, { t: "leader" }>;
/** What else a hole's note says: a thread, a tolerance on its size. */
export type More = { thread?: string; tol?: DimTol; of?: View };
const times = (n: number, d: Doc) => (n > 1 ? `${n}${stdOf(d).rules === "asme" ? "X" : "×"} ` : "");
/** A signed deviation, as it stands behind a size. */
const signed = (n: number) => (Math.abs(n) < 1e-9 ? "0" : `${n > 0 ? "+" : "-"}${+Math.abs(n).toFixed(5)}`);
/** A hole in one or more lines: how many, how wide, how deep, and what is at its mouth. */
export function callout(h: Hole, n: number, d: Doc, more: More = {}): string {
  const f = (x: number) => sizeWords(x, d), deep = (x: number | null) => (x === null ? " THRU" : ` ↧${f(x)}`), asme = stdOf(d).rules === "asme", l: string[] = [], t = more.thread ? readThread(more.thread) : null, tol = more.tol, ring = more.of && ringOf(more.of, h);
  const drill = `⌀${f(h.d)}${tol && !t ? (tol.k === "fit" ? ` ${tol.fit} (${signed(tol.up ?? 0)} / ${signed(tol.low ?? 0)})` : tol.k === "equal" ? ` ±${+(tol.up ?? 0).toFixed(5)}` : ` ${signed(tol.up ?? 0)} / ${signed(tol.low ?? 0)}`) : ""}${deep(h.depth)}`;
  if (t) { const cut = `${t.name}${asme ? `-${t.cls}` : t.cls === "6H" || t.cls === "2B" ? "" : `-${t.cls}`}${t.depth ? ` ↧${f(t.depth)}` : h.depth === null ? " THRU" : ` ↧${f(h.depth)}`}`; if (asme) l.push(`${times(n, d)}${drill}`, cut); else { l.push(`${times(n, d)}${cut}`); if (h.depth !== null && t.depth) l.push(drill); } } else l.push(`${times(n, d)}${drill}`);
  if (h.bore) l.push(`⌴ ⌀${f(h.bore[0])} ↧${f(h.bore[1])}`); if (h.sink) l.push(`⌵ ⌀${f(h.sink[0])} × ${G.fmt(h.sink[1], 1)}°`); if (h.far) l.push("FROM FAR SIDE");
  if (ring) l.push(`EQUALLY SPACED ON ⌀${f(ring.d)}`, ...(ring.first > 0.05 ? [`FIRST AT ${G.fmt(ring.first, 1)}°`] : [])); return l.join("\n");
}
export const alike = (v: View, h: Hole) => v.holes.filter((x) => x.part === h.part && holeKind(x) === holeKind(h));

/** The words a note has now, or null when what it pointed at is not there to read. */
export function noteWords(e: Leader, d: Doc, view: { e: Extract<Ent, { t: "insert" }>; v: View }): string | null {
  const [, pin, a] = e.tie!.a![1].split("|"), v = view.v; if (e.hole === true) { const h = v.holes.find((x) => x.pin === pin); return h ? callout(h, alike(v, h).length, d, { thread: e.thread, tol: e.tol, of: v }) : null; }
  const s = square(view.e, v); if (!s) return null; return wordsFor(e.hole as "arc", d, s, pin, a);
}
export function wordsFor(kind: "arc" | "round" | "slot" | "chamfer", d: Doc, s: Square, pin: string, a: string): string | null {
  const v = s.v, f = (x: number) => sizeWords(x, d), at = (n: string) => { const p = v.pins.find(([q]) => q === n)?.[1]; return p && trueAt(v.spec, G.mul(p, 1 / v.k)); };
  if (kind === "arc" || kind === "round") { const r = radiusAt(d, s, pin, +a); if (!r) return null; const l = bitsOf(d, s).turns.filter((t) => !t.hidden && Math.abs(t.r - r) < 0.012 && t.sweep > G.TAU - 1e-3 === (kind === "round")), n = new Set(l.map((t) => t.c.map((x) => Math.round(x * 20)).join())).size; return `${times(n, d)}${kind === "arc" ? `R${f(r)}` : `⌀${f(2 * r)}`}`; }
  const p = at(pin); if (!p) return null;
  if (kind === "slot") { const all = slotsOf(d, s).filter((w) => !w.hidden), w = all.find((x) => G.same(x.a, p, 0.02) || G.same(x.b, p, 0.02)); if (!w) return null; const long = G.dist(w.a, w.b), n = all.filter((x) => Math.abs(x.r - w.r) < 0.012 && Math.abs(G.dist(x.a, x.b) - long) < 0.012).length; return `${times(n, d)}SLOT ${f(2 * w.r)} × ${f(long + 2 * w.r)}`; }
  const q = at(a); if (!q) return null; const dx = Math.abs(p[0] - q[0]), dy = Math.abs(p[1] - q[1]); if (dx < 1e-3 || dy < 1e-3) return null; const same = chamfersOf(d, s).filter((c) => { const x = Math.abs(c.a[0] - c.b[0]), y = Math.abs(c.a[1] - c.b[1]); return Math.abs(Math.min(x, y) - Math.min(dx, dy)) < 0.012 && Math.abs(Math.max(x, y) - Math.max(dx, dy)) < 0.012; }).length;
  return `${times(same, d)}${Math.abs(dx - dy) < 0.012 ? `${f(dx)} × 45°` : `${f(Math.min(dx, dy))} × ${f(Math.max(dx, dy))}`}`;
}
