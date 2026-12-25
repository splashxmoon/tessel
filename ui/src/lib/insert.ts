/**
 * Brings another model into this one. Its script becomes a function, so its
 * names cannot meet the ones here; its sizes and parts get a name in front.
 */
import * as E from "./edits.ts";
import { names, renamePart } from "./history.ts";

export type Inserted = { src: string; parts: string[]; /** What did not come along. */ left: string[] } | { why: string };
const id = (s: string) => s.toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "").replace(/^(?=\d)/, "n") || "part";

/** `move` is where to put it, for a model without mates or joints, which know their own places. `from` is a line that
 *  says which file it came from, `as` the name its function has already. */
export function insert(src: string, here: string[], other: string, called: string, move: E.V3, from = "", as?: string): Inserted {
  const left: string[] = [], taken = [...here], parts: string[] = [];
  let base = id(called), s = other.replace(/\r/g, "");
  if (/\binsert_\w+\s*\(\s*PI\b/.test(s) && new RegExp(`\\binsert_${base}\\b`).test(s)) base += "_2";
  for (let n = 2; new RegExp(`\\binsert_${base}\\b`).test(src); n++) base = `${id(called)}_${n}`;
  if (as) base = as;
  const plain = called.toLowerCase().replace(/[^a-z0-9 ]+/g, " ").trim() || "part", front = (n: string) => `${base.replace(/_/g, " ")} ${n}`;
  if (/^\s*import\b/m.test(s)) return { why: "That model takes in files of its own, so it cannot be put into another." };
  const drop = (re: RegExp, what: string) => { for (const st of E.statements(s).filter((x) => re.test(x.text)).reverse()) { s = s.slice(0, st.start) + s.slice(st.end); if (!left.includes(what)) left.push(what); } };
  drop(/^configurations\s*\(/, "its configurations");
  // Sizes keep their own sliders, under a name that says whose they are.
  s = s.replace(/\b(param|count)(\s*\(\s*)"([^"]*)"/g, (_, f, open, n) => `${f}${open}"${front(n)}"`);
  s = s.replace(/\b(ref_plane|ref_axis)(\s*\(\s*)"([^"]*)"/g, (_, f, open, n) => `${f}${open}"${front(n)}"`);
  const list = E.statements(s), last = list.at(-1), bare = !!last && !last.semi && !/^(let|const|fn|if|for|while|loop|part|private)\b/.test(last.text);
  const tied = /\b(mate|hinge|slider|cylindrical|fix|gravity|ref_plane|ref_axis|contact|push_on)\s*\(/.test(s), shift = !tied && move.some((v) => Math.abs(v) > 1e-9);
  // From the end, so that places before still hold.
  for (const st of [...list].reverse()) {
    const p = E.partCall(st);
    if (p && shift) s = s.slice(0, st.start) + st.text.replace(p.expr, () => E.moved(p.expr, move)) + s.slice(st.end);
  }
  for (const n of new Set(list.map((st) => E.partCall(st)?.name).filter((n): n is string => !!n))) {
    const to = E.fresh(n.toLowerCase().startsWith(plain) ? n : `${plain} ${n}`, taken);
    taken.push(to); parts.push(to);
    s = renamePart(s, n, to);
  }
  // Functions cannot stand in a function: they go next to it, under names of their own.
  let fns = "";
  const own = E.statements(s).filter((x) => /^(private\s+)?fn\b/.test(x.text)), called2 = own.map((x) => x.text.match(/fn\s+(\w+)/)![1]);
  for (const st of [...own].reverse()) { fns = `${st.text}\n${fns}`; s = s.slice(0, st.start) + s.slice(st.end).replace(/^[ \t]*\n/, ""); }
  const rename = (t: string) => { let r = t; for (const x of names(t).filter((n) => (n.called || /fn\s+$/.test(t.slice(0, n.at))) && called2.includes(n.name)).reverse()) r = `${r.slice(0, x.at)}${base}_${x.name}${r.slice(x.at + x.name.length)}`; return r; };
  s = rename(s); fns = rename(fns);
  const body = s.trim().split("\n").map((l) => (l ? `  ${l}` : l)).join("\n"), fn = `// Inserted: ${called}\n${from}${fns}fn insert_${base}(PI) {\n${body}\n}\n`;
  if (!bare) return { src: E.append(src, `${fn}insert_${base}(PI);`), parts, left };
  const name = E.fresh(plain, taken), r = E.addPart(E.append(src, fn.trimEnd()), here, name, shift ? `insert_${base}(PI).move(${E.list3(move)})` : `insert_${base}(PI)`);
  return { src: r.src, parts: [...parts, r.name], left };
}
