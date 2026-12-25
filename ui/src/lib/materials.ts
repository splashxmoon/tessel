/** The materials library as the core tells it, and putting one on a part. No drawing here. */
import { append, statements } from "./edits.ts";
import { figure } from "./sim.ts";

export type Figure = { value: number; low: number | null; high: number | null; source: string };
export type Card = { name: string; kind: string; made: string; printable: boolean; own: boolean; base: string; note: string; unfit: string | null; hot_c: number | null; figures: Record<string, Figure> };
export type Key = { key: string; label: string; unit: string; min: number; max: number; needed: boolean };
export type Library = { materials: Card[]; keys: Key[]; kinds: string[] };
export type Pick = { name: string; why: string[] };
export type Found = { taken: string[]; lost: string[]; fits: Pick[]; unsure: Pick[] };

/** How far a figure spreads, in words. */
export function spread(f: Figure): string {
  const lo = f.low !== null && f.low < f.value ? f.low : null, hi = f.high !== null && f.high > f.value ? f.high : null;
  return lo !== null && hi !== null ? `${figure(lo)} to ${figure(hi)}` : lo !== null ? `${figure(lo)} or more` : hi !== null ? `up to ${figure(hi)}` : "Spread not known";
}
/** The three figures that tell most, for a line in the list. */
export function brief(c: Card): string {
  const f = (k: string, unit: string, d = "") => (c.figures[k] ? `${d}${figure(c.figures[k].value)} ${unit}` : null);
  return [f("density", "g/cm³"), f("yield_mpa", "MPa"), f("most_c", "°C", "to "), f("price", "USD/kg")].filter(Boolean).join(", ");
}
/** A name for a copy that nothing else has. */
export function copyName(name: string, taken: string[]): string {
  const low = new Set(taken.map((t) => t.toLowerCase())), base = `My ${name}`;
  if (!low.has(base.toLowerCase())) return base;
  for (let i = 2; ; i++) if (!low.has(`${base} ${i}`.toLowerCase())) return `${base} ${i}`;
}

const quote = (s: string) => `"${s.replace(/["\\\n]/g, "")}"`;
/** The script with this part made of this material: in the line that says so now, or in a new one. */
export function madeOf(src: string, part: string, material: string): string {
  const line = `made_of(${quote(part)}, ${quote(material)});`;
  const said = statements(src).findLast((s) => s.text.match(/^made_of\s*\(\s*"([^"]*)"\s*,\s*"[^"]*"\s*\)\s*;?$/)?.[1].toLowerCase() === part.toLowerCase());
  if (said) return src.slice(0, said.start) + line + src.slice(said.end);
  // Behind another statement on the last line it may lack its semicolon.
  return append(src, line);
}
