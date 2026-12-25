/**
 * The versions of a model as a tree. Going back and changing something starts
 * a branch; what was made after that point stays. Undo walks to the version a
 * version was made from, redo to where undo came from.
 */
export type Version = {
  id: string; /** The one it was made from; empty for the first. */ parent: string; at: number;
  /** What was done, and what a person calls it and wrote about it. */
  label: string; name: string; note: string;
  script: string; /** Where the model was rolled back to, if it was. */ cut: number | null; picture: boolean;
};
export type Tree = { list: Version[]; at: string; /** Where redo goes from a version. */ next: Record<string, string> };
export const EMPTY: Tree = { list: [], at: "", next: {} };

let count = 0;
/** Lower case letters, digits and dashes only: it becomes a file name. */
export const newId = (now = Date.now()) => `${now.toString(36)}-${(count++).toString(36)}-${Math.floor(Math.random() * 1e9).toString(36)}`;
export const find = (t: Tree, id: string) => t.list.find((v) => v.id === id);
export const now = (t: Tree) => find(t, t.at);

const RUN = 60_000;
/** Puts in what was just built. A minute of typing is one version, not forty. */
export function add(t: Tree, script: string, label: string, cut: number | null, at = Date.now()): { tree: Tree; made: Version | null } {
  const old = now(t);
  if (old?.script === script && (old.cut ?? null) === cut) return { tree: t, made: null };
  const run = old && old.label === label && (label === "Edited the script" || label.startsWith("Nudged ")) && at - old.at < RUN && !old.name && !old.note && !t.list.some((v) => v.parent === old.id);
  if (old && run) {
    const v = { ...old, script, cut, at };
    return { tree: { ...t, list: t.list.map((x) => (x.id === v.id ? v : x)) }, made: v };
  }
  const v: Version = { id: newId(at), parent: old?.id ?? "", at, label, name: "", note: "", script, cut, picture: false };
  return { tree: { list: [...t.list, v], at: v.id, next: old ? { ...t.next, [old.id]: v.id } : t.next }, made: v };
}
export const back = (t: Tree) => (now(t)?.parent && find(t, now(t)!.parent)) || null;
export function forward(t: Tree): Version | null {
  const n = find(t, t.next[t.at] ?? "");
  if (n?.parent === t.at) return n;
  // After a start nobody knows the way that was taken: the newest is the likely one.
  return t.list.findLast((v) => v.parent === t.at && t.at !== "") ?? null;
}
/** The way from the first version to one, both with it. */
export function line(t: Tree, id: string): Version[] {
  const out: Version[] = [], seen = new Set<string>(), all = new Map(t.list.map((v) => [v.id, v]));
  for (let v = all.get(id); v && !seen.has(v.id); v = all.get(v.parent)) { seen.add(v.id); out.push(v); }
  return out.reverse();
}
export function goTo(t: Tree, id: string): Tree {
  if (!find(t, id) || id === t.at) return t;
  // Redo leads back the way that is walked now.
  const next = { ...t.next }, way = line(t, id);
  way.forEach((v, i) => { if (way[i + 1]) next[v.id] = way[i + 1].id; });
  return { ...t, at: id, next };
}
/** Takes one out. Those made from it now come from the one before it. */
export function lose(t: Tree, id: string): Tree {
  const v = find(t, id);
  if (!v || id === t.at) return t;
  return { ...t, list: t.list.filter((x) => x.id !== id).map((x) => (x.parent === id ? { ...x, parent: v.parent } : x)) };
}
export const change = (t: Tree, id: string, c: Partial<Version>): Tree => ({ ...t, list: t.list.map((v) => (v.id === id ? { ...v, ...c } : v)) });

export type Row = Version & { /** On the way to the version on show. */ on: boolean; /** Where it branched off, when that is not the row below it. */ from: Version | null };
/** The newest first, each with where it came from when that does not show by itself. */
export function rows(t: Tree): Row[] {
  const on = new Set(line(t, t.at).map((v) => v.id)), all = new Map(t.list.map((v) => [v.id, v]));
  const l = [...t.list].sort((a, b) => a.at - b.at);
  return l.map((v, i) => ({ ...v, on: on.has(v.id), from: i > 0 && v.parent !== l[i - 1].id ? all.get(v.parent) ?? null : null })).reverse();
}
export const called = (v: Pick<Version, "name" | "label">) => v.name || v.label;

/** "9:41", "Yesterday 9:41" or "3 May 9:41". */
export function when(at: number, today = new Date()): string {
  const d = new Date(at), time = d.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" }), day = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const days = Math.round((day(today) - day(d)) / 86_400_000);
  if (days <= 0) return time;
  if (days === 1) return `Yesterday ${time}`;
  return `${d.toLocaleDateString([], { day: "numeric", month: "short", ...(d.getFullYear() !== today.getFullYear() && { year: "numeric" }) })} ${time}`;
}

// ---- Two of them, in words ----

export type Compared = {
  a: { volume: number; size: [number, number, number]; parts: number }; b: { volume: number; size: [number, number, number]; parts: number };
  /** What the second has that the first has not, and the other way round, in mm³. Missing when the shapes could not be held against each other. */
  added?: number; removed?: number; colors?: [number, number, number][]; min?: [number, number, number]; max?: [number, number, number];
  parts: { name: string; what: "new" | "gone" | "changed" | "looks" | "same"; before?: number; after?: number }[];
};
const number = (v: number) => (v === 0 ? "0" : Math.abs(v) >= 100 ? v.toFixed(0) : String(+v.toPrecision(3)));
/** A volume in the unit in use. */
export const volume = (mm3: number, unit: "mm" | "in" = "mm") => (unit === "in" ? `${number(mm3 / 16387.064)} in³` : Math.abs(mm3) >= 1000 ? `${number(mm3 / 1000)} cm³` : `${number(mm3)} mm³`);
const length = (mm: number, unit: "mm" | "in") => (unit === "in" ? `${+(mm / 25.4).toFixed(3)} in` : `${+mm.toFixed(2)} mm`);

/** The sizes a script gives names to. */
export function params(src: string): Map<string, number> {
  const out = new Map<string, number>();
  for (const m of src.replace(/\/\/[^\n]*/g, "").matchAll(/\b(?:param|count)\s*\(\s*"([^"]+)"\s*,\s*(-?[\d.]+)/g)) if (Number.isFinite(+m[2])) out.set(m[1], +m[2]);
  return out;
}
/** Lines of the script that are only in one of the two, by the longest run they share. */
export function lines(a: string, b: string): { out: string[]; put: string[] } | null {
  let x = a.split("\n"), y = b.split("\n");
  while (x.length && y.length && x[0] === y[0]) { x = x.slice(1); y = y.slice(1); }
  while (x.length && y.length && x.at(-1) === y.at(-1)) { x = x.slice(0, -1); y = y.slice(0, -1); }
  if (x.length * y.length > 4e6) return null;
  const w = y.length + 1, t = new Uint32Array((x.length + 1) * w);
  for (let i = x.length - 1; i >= 0; i--) for (let j = y.length - 1; j >= 0; j--) t[i * w + j] = x[i] === y[j] ? t[(i + 1) * w + j + 1] + 1 : Math.max(t[(i + 1) * w + j], t[i * w + j + 1]);
  const out: string[] = [], put: string[] = [];
  for (let i = 0, j = 0; i < x.length || j < y.length; ) {
    if (i < x.length && j < y.length && x[i] === y[j]) { i++; j++; }
    else if (j >= y.length || (i < x.length && t[(i + 1) * w + j] >= t[i * w + j + 1])) out.push(x[i++]);
    else put.push(y[j++]);
  }
  const said = (l: string[]) => l.map((s) => s.trim()).filter(Boolean);
  return { out: said(out), put: said(put) };
}

/** What changed from the first to the second, the things a person asks for first. */
export function words(c: Compared, a: string, b: string, unit: "mm" | "in" = "mm"): string[] {
  const say: string[] = [], pa = params(a), pb = params(b), cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1).replace(/_/g, " ");
  for (const [k, v] of pb) { const o = pa.get(k); if (o === undefined) say.push(`New size "${cap(k)}", ${v}`); else if (o !== v) say.push(`${cap(k)} ${o} → ${v}`); }
  for (const k of pa.keys()) if (!pb.has(k)) say.push(`Size "${cap(k)}" is gone`);
  for (const p of c.parts) {
    if (p.what === "new") say.push(`New part "${p.name}", ${volume(p.after!, unit)}`);
    if (p.what === "gone") say.push(`Part "${p.name}" is gone`);
    if (p.what === "looks") say.push(`Part "${p.name}" has another colour or material`);
    if (p.what === "changed") {
      const d = p.after! - p.before!, share = p.before ? Math.abs((100 * d) / p.before) : 0;
      say.push(`Part "${p.name}" changed${share < 0.05 ? " in shape, not in volume" : `, ${share >= 10 ? share.toFixed(0) : share.toFixed(1)}% ${d > 0 ? "more" : "less"} material`}`);
    }
  }
  const ways = ["Width", "Depth", "Height"];
  c.a.size.forEach((s, k) => { if (Math.abs(s - c.b.size[k]) > 0.005) say.push(`${ways[k]} overall ${length(s, unit)} → ${length(c.b.size[k], unit)}`); });
  if (!say.length && c.added !== undefined && c.added + (c.removed ?? 0) > 1e-3) say.push("The shape is a little different");
  if (!say.length) say.push(a === b ? "They are the same" : "The model is the same. Only the script reads differently");
  return say;
}
