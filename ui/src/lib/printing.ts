import type { Material, PrinterStatus, SliceSettings, SliceSummary } from "./api";
import type { Paint } from "./plateview";

/** A ball painted on a piece, in the model's own millimetres. */
export type Dab = { body: string; at: [number, number, number]; r: number; what: Paint; infill?: number | null; walls?: number | null; pattern?: string | null };
export type Pause = { z: number; what: "pause" | "filament" };
/** What a print has besides the pieces and the settings. */
export type Extras = { dabs: Dab[]; pauses: Pause[]; /** Which filament each part is in, by its name. */ tools: Record<string, number>; /** The second filament and on. */ more: string[]; purge: number };
export const PLAIN: Extras = { dabs: [], pauses: [], tools: {}, more: [], purge: 0 };
const put = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);
const whole = (v: unknown): v is number => Number.isInteger(v) && (v as number) >= 0;
/** The same from a file nobody has checked: what is damaged is left out, so that the rest still prints. */
export function sound(v: unknown): Extras {
  if (!put(v)) return PLAIN;
  const list = (l: unknown) => (Array.isArray(l) ? l.filter(put) : []), or = <T,>(ok: boolean, x: unknown) => (ok ? (x as T) : null);
  const dabs = list(v.dabs).filter((d) => typeof d.body === "string" && typeof d.what === "string" && Array.isArray(d.at) && d.at.length === 3 && d.at.every(Number.isFinite) && Number.isFinite(d.r) && (d.r as number) > 0);
  return {
    dabs: dabs.map((d) => ({ ...(d as Dab), ...("infill" in d && { infill: or<number>(Number.isFinite(d.infill), d.infill) }), ...("walls" in d && { walls: or<number>(whole(d.walls), d.walls) }), ...("pattern" in d && { pattern: or<string>(typeof d.pattern === "string", d.pattern) }) })),
    pauses: list(v.pauses).filter((p) => Number.isFinite(p.z) && (p.what === "pause" || p.what === "filament")) as Pause[],
    tools: put(v.tools) ? (Object.fromEntries(Object.entries(v.tools).filter(([, n]) => whole(n))) as Record<string, number>) : {},
    more: Array.isArray(v.more) && v.more.every((m) => typeof m === "string") ? v.more : [],
    purge: Number.isFinite(v.purge) && (v.purge as number) >= 0 ? (v.purge as number) : 0,
  };
}
export type TuneId = "heat" | "flow" | "fit";
export type Way = { turn: [[number, number, number], [number, number, number], [number, number, number]]; picks: ("best" | "now" | "strong" | "clean" | "looks")[]; why: string[]; under: number; high: number };

/** Settings kept before printers had a pace of their own said 100 mm/s for all. */
export const older = (s: Partial<SliceSettings> | undefined): Partial<SliceSettings> => (s && s.pattern === undefined && s.speed === 100 ? { ...s, speed: 0 } : s ?? {});

/** Taking a filament away moves what was in it to the first one. */
export const without = (e: Extras, n: number): Extras => ({
  ...e, more: e.more.filter((_, i) => i !== n - 1),
  tools: Object.fromEntries(Object.entries(e.tools).flatMap(([k, t]) => (t === n || t === 0 ? [] : [[k, t > n ? t - 1 : t]]))),
});
/** The filaments the parts on the bed really use, lowest first. */
export const needed = (e: Extras, parts: string[]) => [...new Set(parts.map((p) => Math.min(e.tools[p] ?? 0, e.more.length)))].sort((a, b) => a - b);

/** As strict as the core, which starts nothing on another material. */
export const sameStuff = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();
const far = (a: string, b: number[]) => { const n = parseInt(a.replace("#", "").slice(0, 6), 16); return Number.isNaN(n) ? 1e6 : Math.hypot((n >> 16) - b[0], ((n >> 8) & 255) - b[1], (n & 255) - b[2]); };
/** A slot for each filament: the right material, the nearest colour, and no slot twice while there are enough. */
export function slotsFor(s: PrinterStatus | null | undefined, wants: { kind: string; color?: number[] }[]): (number | null)[] {
  const taken = new Set<number>();
  return wants.map((w) => {
    const fits = (s?.ams ?? []).filter((t) => t.material && sameStuff(t.material, w.kind));
    const by = [...fits].sort((a, b) => (w.color ? far(a.color, w.color) - far(b.color, w.color) : 0));
    const t = by.find((x) => !taken.has(x.slot)) ?? by[0];
    if (t) taken.add(t.slot);
    return t ? t.slot : null;
  });
}

/** Layers thin and thick enough for a nozzle, mm: a fifth to four fifths of it, as in the core. */
export const layersFor = (nozzle: number): [number, number] => [Math.max(0.04, Math.round(nozzle * 20) / 100), Math.round(nozzle * 80) / 100];
/** What the plastic costs, each filament at its own price for a kilogram. */
export const cost = (sum: SliceSummary, price: (tool: number) => number) => (sum.tools.length ? sum.tools : [sum.grams]).reduce((n, g, i) => n + (g / 1000) * price(i), 0);
/** What of the settings is unusual enough to say while the section is folded. */
export const unusual = (s: SliceSettings, names: Record<string, string>) => [
  s.supports && (s.support_style === "tree" ? "tree supports" : "supports"), s.raft > 0 ? "raft" : s.brim && "brim",
  s.pattern !== "lines" && (names[s.pattern] ?? s.pattern).toLowerCase(), s.adaptive && "varying layers", s.ironing && "ironing",
].filter(Boolean) as string[];
/** The first free name like "PLA mine", so nothing of the person's is written over. */
export const freeName = (from: string, taken: string[]) => { const base = `${from.replace(/ mine( \d+)?$/, "")} mine`; for (let n = 1; ; n++) { const t = n > 1 ? `${base} ${n}` : base; if (!taken.includes(t)) return t; } };
export const kindOf = (all: Material[], name: string) => all.find((m) => m.name === name)?.kind ?? name;
