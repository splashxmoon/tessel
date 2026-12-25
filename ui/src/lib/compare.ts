/** Versions side by side: what the core found, and the rows of the table. No drawing here. */
import type { Goal } from "./goals.ts";
import { figure } from "./sim.ts";

export type Given = { name: string; script: string };
export type Column = {
  name: string; error: string | null; picture: string; parts: number; size: [number, number, number]; volume_cm3: number; grams: number;
  /** Typical, lowest, highest. */ cost: [number, number, number] | null; materials: string[]; sizes: [string, number][]; goals: Goal[]; tested: boolean;
  gone: string[]; new: string[]; more: number; eased: string[];
};
export type ComparePoll = { running: boolean; doing: string; progress: number; error: string | null; rev: number; all?: Column[] };

/** A cell, and whether it is another than the first version's. */
export type Cell = { text: string; than?: string; differs?: boolean };
export type Row = { name: string; cells: Cell[] };

const share = (v: number, first: number) => { const p = first ? ((v - first) / first) * 100 : 0; return Math.abs(p) < 0.5 ? undefined : `${p > 0 ? "+" : "−"}${Math.abs(p) < 10 ? Math.abs(p).toFixed(1).replace(/\.0$/, "") : Math.abs(p).toFixed(0)}%`; };
const plain = (v: number) => `${+v.toFixed(3)}`.replace("-", "−");
export const money = (v: number) => `$${v < 10 ? v.toFixed(2) : v.toFixed(0)}`;

/** Everything that can be read off without a test, a row each. Sizes only where they differ. */
export function rows(all: Column[], inches: boolean): Row[] {
  const ok = all.map((c) => !c.error), first = all.find((c) => !c.error);
  const row = (name: string, text: (c: Column) => string, than?: (c: Column) => string | undefined): Row => ({
    name, cells: all.map((c, i) => (!ok[i] ? { text: "" } : { text: text(c), than: c === first ? undefined : than?.(c), differs: !!first && c !== first && text(c) !== text(first) })),
  });
  const length = (v: number) => (inches ? plain(v / 25.4) : `${+v.toFixed(2)}`), unit = inches ? "in" : "mm";
  const names = [...new Set(all.flatMap((c) => c.sizes.map(([n]) => n)))], at = (c: Column, n: string) => c.sizes.find(([k]) => k === n)?.[1];
  const changed = names.filter((n) => new Set(all.filter((c) => !c.error).map((c) => at(c, n))).size > 1);
  return [
    row("Weight, solid", (c) => `${figure(c.grams)} g`, (c) => share(c.grams, first!.grams)),
    row("Material price", (c) => (c.cost ? `${money(c.cost[0])}, ${money(c.cost[1])} to ${money(c.cost[2])}` : "No price known"), (c) => (c.cost && first!.cost ? share(c.cost[0], first!.cost[0]) : undefined)),
    row("Size", (c) => `${c.size.map(length).join(" × ")} ${unit}`),
    row("Parts", (c) => String(c.parts)),
    row("Made of", (c) => c.materials.join(", ")),
    ...changed.map((n) => row(n, (c) => { const v = at(c, n); return v === undefined ? "Not a size here" : plain(v); })),
  ];
}
/** Every goal any of them has, by its name, and how each version stands on it. */
export function goalRows(all: Column[]): { name: string; cells: (Goal | null)[] }[] {
  const name = (g: Goal) => (g.title.startsWith(g.limit) ? g.title : `${g.title} (${g.limit})`);
  const names = [...new Set(all.flatMap((c) => c.goals.map(name)))];
  return names.map((n) => ({ name: n, cells: all.map((c) => c.goals.find((g) => name(g) === n) ?? null) }));
}
export const untested = (all: Column[]) => all.some((c) => c.goals.some((g) => g.state === "unchecked"));
