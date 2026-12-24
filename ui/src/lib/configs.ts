/**
 * The configurations table of a script: sets of values for one part, and the
 * set in use. Read from its one statement and written back to it.
 */
import { skip, shut, statements, type Stmt } from "./edits.ts";

/** A number, or a sum of other sizes such as "width / 2". */
export type Cell = number | string;
export type Sets = { active: string; sets: { name: string; values: [string, Cell][] }[] };
export type Read = { ok: true; stmt: Stmt | null; table: Sets | null } | { ok: false; why: string };

/** The pairs of `#{ … }`, as the text of each value. */
function pairs(s: string): [string, string][] | null {
  const t = s.trim();
  if (!t.startsWith("#{") || shut(t, 1) !== t.length - 1) return null;
  const out: [string, string][] = [];
  let depth = 0, from = 2, colon = -1;
  const put = (to: number) => { if (colon >= 0) { const k = bare(t.slice(from, colon)); out.push([k.startsWith('"') ? k.slice(1, -1) : k, bare(t.slice(colon + 1, to))]); } from = to + 1; colon = -1; };
  for (let i = 2; i < t.length - 1; i++) {
    const e = skip(t, i);
    if (e >= 0) { i = e - 1; continue; }
    if ("([{".includes(t[i])) depth++; else if (")]}".includes(t[i])) depth--;
    else if (!depth && t[i] === ":" && colon < 0) colon = i;
    else if (!depth && t[i] === ",") put(i);
  }
  put(t.length - 1);
  return out;
}
const bare = (s: string) => { let t = s.trim(); while (t.startsWith("//") || t.startsWith("/*")) t = t.slice(skip(t, 0)).trim(); return t; };

export function read(src: string): Read {
  const stmt = statements(src).find((s) => /^configurations\s*\(/.test(s.text));
  if (!stmt) return { ok: true, stmt: null, table: null };
  const own = { ok: false as const, why: "The table is worked out in the script, so change it there." };
  const open = stmt.text.indexOf("("), end = shut(stmt.text, open), inside = stmt.text.slice(open + 1, end), m = inside.match(/^\s*"([^"]*)"\s*,\s*([\s\S]*)$/), sets = m && pairs(m[2]);
  if (!m || !sets) return own;
  const out: Sets = { active: m[1], sets: [] };
  for (const [name, body] of sets) {
    const values = pairs(body);
    if (!values) return own;
    const row: [string, Cell][] = [];
    for (const [k, v] of values) { if (/^"[^"\\]*"$/.test(v)) row.push([k, v.slice(1, -1)]); else if (/^-?\d+(\.\d+)?$/.test(v)) row.push([k, Number(v)]); else return own; }
    out.sets.push({ name, values: row });
  }
  return { ok: true, stmt, table: out };
}

const word = (s: string) => `"${s.replace(/["\\\n]/g, "")}"`;
const cell = (c: Cell) => (typeof c === "number" ? (Number.isInteger(c) ? `${c}.0` : String(+c.toFixed(4))) : word(c));
const text = (t: Sets) => `configurations(${word(t.active)}, #{\n${t.sets.map((s) => `  ${word(s.name)}: #{ ${s.values.map(([k, v]) => `${word(k)}: ${cell(v)}`).join(", ")} },`).join("\n")}\n});`;
/** The script with this table: in its place, or above the first size. Null takes it out. */
export function write(src: string, table: Sets | null): string {
  const r = read(src), old = r.ok ? r.stmt : null;
  if (!table || !table.sets.length) return old ? src.slice(0, old.start) + src.slice(old.end).replace(/^[ \t]*\n/, "") : src;
  if (old) return src.slice(0, old.start) + text(table) + src.slice(old.end);
  const first = statements(src)[0], at = first ? first.start : src.length;
  return `${src.slice(0, at)}${text(table)}\n${src.slice(at)}`;
}
/** What was typed in a cell: a number, a sum, or null for as the script has it. */
export function typed(s: string): Cell | null {
  const t = s.trim().replace(/^=\s*/, "").replace(/"/g, "");
  return !t ? null : /^-?\d+([.,]\d+)?$/.test(t) ? Number(t.replace(",", ".")) : t;
}
export function set(t: Sets, name: string, size: string, v: Cell | null): Sets {
  return { ...t, sets: t.sets.map((s) => (s.name !== name ? s : { ...s, values: v === null ? s.values.filter(([k]) => k !== size) : s.values.some(([k]) => k === size) ? s.values.map(([k, o]) => [k, k === size ? v : o] as [string, Cell]) : [...s.values, [size, v]] })) };
}
export const valueOf = (t: Sets, name: string, size: string): Cell | null => t.sets.find((s) => s.name === name)?.values.find(([k]) => k === size)?.[1] ?? null;
