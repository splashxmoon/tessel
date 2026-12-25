/**
 * The steps that made a model, read straight from its script and written back
 * into it: rename, reorder, leave out, bring back. There is no second list to
 * keep in step. A step left out is a comment that starts with //~, and one that
 * went along with it starts with //~>, so any editor shows what is off.
 */
import { partCall, shut, skip, statements, type Stmt } from "./edits.ts";
import { chain, marks, NAMES, STEPS, type Span } from "./pieces.ts";

export type Kind = "size" | "table" | "fn" | "make" | "change" | "part" | "model" | "mate" | "joint" | "check" | "ref" | "sketch" | "loop" | "code";
export type Item = Span & {
  text: string; kind: Kind;
  /** What a person reads: their own words when they gave some. */
  label: string;
  /** A second word on it, such as what it changes. */
  about: string;
  /** Left out by hand, or because something it needs is. */
  off: "own" | "along" | null;
  line: number;
  /** The names it gives, changes and needs. A part's name is written part:lid. */
  makes: string[]; changes: string[]; needs: string[];
  /** The comment at its end, which is its name when it has no other. */
  note: (Span & { text: string }) | null;
};
export type Done = { src: string; also: string[] } | { why: string };

const ID = /[A-Za-z_]\w*/y;
const WORDS = new Set("let const fn if else for in while loop do until return break continue switch true false import export as private this throw try catch".split(" "));
const JOINTS = new Set("fix hinge slider cylindrical ball weld planar joint_limits joint_friction joint_spring drive motor servo push push_on twist_on contact start_speed launch gravity mass_of loose no_contact gears belt rack".split(" "));
const CHECKS = new Set(["check", "goal", "print", "not_printed", "made_of", "turns", "redo", "drop_part", "rename_part"]);
/** What is said about parts for building the assembly, not for their shape. */
const KEPT: Record<string, string> = { rests_at: "Rests at", bought: "Bought", remark: "Note", assembly: "Subassembly", build_step: "Assembly step" };
/** Calls whose first word is a part's name, or whose words are only words. */
const PLAIN = new Set(["import_part", "import_sketch", "param", "count", "text", "svg", "print", "check", "ref_plane", "ref_axis", "bearing", "screw_hole", "configurations"]);
/** What changes a list or a solid where it stands. */
const TOUCH = new Set(["push", "insert", "append", "remove", "pop", "shift", "truncate", "clear", "retain", "drain", "sort", "reverse"]);

const mark = /^([ \t]*)\/\/~(>?) ?/;
const lineOf = (src: string, i: number) => { let n = 1; for (let k = src.indexOf("\n"); k >= 0 && k < i; k = src.indexOf("\n", k + 1)) n++; return n; };
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1).replace(/_/g, " ");

/** Every name in some code, with where it is; not those in words, comments, after a dot or as a key. */
export function names(s: string): { at: number; name: string; called: boolean }[] {
  const out: { at: number; name: string; called: boolean }[] = [];
  const scan = (a: number, b: number) => {
    for (let i = a; i < b; i++) {
      if (s[i] === "`") {
        const e = Math.min(skip(s, i), b);
        for (let j = i; (j = s.indexOf("${", j)) >= 0 && j < e; ) { const c = shut(s, j + 1); if (c < 0) break; scan(j + 2, c); j = c; }
        i = e - 1;
        continue;
      }
      const e = skip(s, i);
      if (e >= 0) { i = e - 1; continue; }
      if (!/[A-Za-z_]/.test(s[i])) { if (/\d/.test(s[i])) while (/[\w]/.test(s[i + 1] ?? "")) i++; continue; }
      ID.lastIndex = i;
      const name = ID.exec(s)![0], dot = s[i - 1] === "." && s[i - 2] !== ".", rest = s.slice(i + name.length, i + name.length + 40).match(/^\s*(\(|:(?!:))?/)?.[1];
      if (!dot && rest !== ":" && !WORDS.has(name)) out.push({ at: i, name, called: rest === "(" });
      i += name.length - 1;
    }
  };
  scan(0, s.length);
  return out;
}

/** Words in quotes that may be the name of a part: not labels, text or files. */
function quoted(s: string): { at: number; text: string }[] {
  const out: { at: number; text: string }[] = [], calls: string[] = [];
  let last = "";
  for (let i = 0; i < s.length; i++) {
    if (s[i] === '"') { const e = skip(s, i); if (!PLAIN.has(calls.at(-1) ?? "")) out.push({ at: i + 1, text: s.slice(i + 1, e - 1) }); i = e - 1; continue; }
    const e = skip(s, i);
    if (e >= 0) { i = e - 1; continue; }
    if (/[A-Za-z_]/.test(s[i])) { ID.lastIndex = i; last = ID.exec(s)![0]; i += last.length - 1; continue; }
    if ("([{".includes(s[i])) { calls.push(s[i] === "(" ? last : s[i] === "[" ? calls.at(-1) ?? "" : ""); last = ""; }
    else if (")]}".includes(s[i])) { calls.pop(); last = ""; }
    else if (!/\s/.test(s[i])) last = "";
  }
  return out;
}

function touched(text: string): { makes: string[]; changes: string[]; needs: string[] } {
  const makes = new Set<string>(), changes = new Set<string>(), needs = new Set<string>();
  if (/^(private\s+)?fn\b/.test(text)) { const n = text.match(/fn\s+(\w+)/)?.[1]; return { makes: n ? [`${n}()`] : [], changes: [], needs: [...new Set(names(text.slice(text.indexOf(")") + 1)).filter((x) => x.called).map((x) => `${x.name}()`))] }; }
  const own = text.match(/^(?:let|const)\s+([A-Za-z_]\w*)/)?.[1];
  if (own) makes.add(own);
  // Names given inside a loop or a block are its own business.
  const inner = new Set([...text.matchAll(/\b(?:let|const)\s+([A-Za-z_]\w*)|\bfor\s+\(?\s*([A-Za-z_]\w*)(?:\s*,\s*([A-Za-z_]\w*))?/g)].flatMap((m) => m.slice(1).filter(Boolean)));
  for (const m of text.matchAll(/\|([^|()=]*)\|/g)) for (const w of m[1].split(",")) if (/^\s*\w+\s*$/.test(w)) inner.add(w.trim());
  for (const { at, name, called } of names(text)) {
    if (called) { needs.add(`${name}()`); continue; }
    if (name === own && at < 12 + own.length && /^(?:let|const)\s+$/.test(text.slice(0, at))) continue;
    if (inner.has(name) && name !== own) continue;
    const after = text.slice(at + name.length).match(/^\s*(?:\[[^\]]*\]\s*)?(?:([-+*/&|]?=)(?!=)|\.(\w+)\s*\()/);
    if (after?.[1] || (after?.[2] && TOUCH.has(after[2]))) changes.add(name);
    needs.add(name);
  }
  const part = text.match(/^part\s*\(\s*"([^"]*)"/)?.[1];
  for (const q of quoted(text)) needs.add(`part:${q.text}`);
  if (part !== undefined) { makes.add(`part:${part}`); needs.delete(`part:${part}`); }
  if (/^configurations\s*\(/.test(text)) makes.add("table:");
  if (/\b(param|count)\s*\(/.test(text)) needs.add("table:");
  if (own) needs.delete(own);
  return { makes: [...makes], changes: [...changes], needs: [...needs] };
}

const DID: Record<string, string> = { "-": "Cut", "+": "Join", "&": "Overlap" };
/** What an expression is, in a word or two. */
function thing(e: string): string {
  const s = e.trim().replace(/^\(+/, ""), c = chain(s);
  if (c?.base.fn) return NAMES[c.base.fn] ?? cap(c.base.fn);
  const w = s.match(/^[A-Za-z_]\w*/)?.[0];
  return w && w !== "if" ? (s[w.length] === "(" ? NAMES[w] ?? cap(w) : cap(w)) : "Shape";
}
/** The last thing done in a chain of steps. */
const lastStep = (e: string) => { const l = chain(e)?.steps.filter((x) => x.name[0] !== ":" && x.name !== "[]").at(-1)?.name; return l ? STEPS[l] ?? cap(l) : null; };

function told(text: string, last: boolean): { kind: Kind; label: string; about: string } {
  const t = text.replace(/;\s*$/, "").trim();
  const make = t.match(/^(?:let|const)\s+([A-Za-z_]\w*)\s*=(?!=)\s*([\s\S]*)$/), set = make ? null : t.match(/^([A-Za-z_]\w*)\s*([-+&]?)=(?!=)\s*([\s\S]*)$/), call = t.match(/^([A-Za-z_]\w*)\s*\(/)?.[1];
  const word = (i: number) => [...t.matchAll(/"([^"]*)"/g)][i]?.[1] ?? "";
  if (/^(private\s+)?fn\b/.test(t)) return { kind: "fn", label: cap(t.match(/fn\s+(\w+)/)?.[1] ?? "Function"), about: "function" };
  if (make) {
    const [, name, e] = make;
    if (/^(param|count)\s*\(/.test(e)) return { kind: "size", label: cap(e.match(/"([^"]*)"/)?.[1] ?? name), about: "" };
    if (/^sketch\s*\(/.test(e)) return { kind: "sketch", label: cap(name), about: "sketch" };
    if (/^ref_(plane|axis)\s*\(/.test(e)) return { kind: "ref", label: word(0) || cap(name), about: e.startsWith("ref_plane") ? "plane" : "axis" };
    if (/^[-\d."(]/.test(e) && !/[a-z_]\w*\s*\([^)]*,/.test(e) || /^[\w\s.+*/()-]+$/.test(e) && !/[A-Za-z_]\w*\s*\(/.test(e) && /[*/\d]/.test(e)) return { kind: "size", label: cap(name), about: "worked out" };
    return { kind: "make", label: cap(name), about: thing(e) === cap(name) ? "" : thing(e).toLowerCase() };
  }
  if (set) {
    const [, name, sign, e] = set, self = e.match(new RegExp(`^${name}\\s*([-+&])\\s*([\\s\\S]*)$`));
    if (sign || self) return { kind: "change", label: `${DID[sign || self![1]]} ${thing(sign ? e : self![2]).toLowerCase()}`, about: cap(name).toLowerCase() };
    return { kind: "change", label: lastStep(e) ?? thing(e), about: cap(name).toLowerCase() };
  }
  if (/^(for|while|loop|if|switch|do)\b/.test(t)) {
    const inside = t.slice(t.indexOf("{") + 1), first = inside.match(/\b([A-Za-z_]\w*)\s*([-+&])=/), step = inside.match(/\b([A-Za-z_]\w*)\s*=(?!=)\s*\1\s*(?:([-+&])|\.(\w+))/), name = first?.[1] ?? step?.[1] ?? "";
    const did = first ? `${DID[first[2]]} ${thing(inside.slice(first.index! + first[0].length)).toLowerCase()}` : step ? (step[3] ? STEPS[step[3]] ?? cap(step[3]) : DID[step[2]]) : /\bpart\s*\(/.test(inside) ? "Make parts" : "Steps";
    return { kind: "loop", label: did, about: `${/^(if|switch)/.test(t) ? "only if" : "repeated"}${name ? `, ${name.replace(/_/g, " ")}` : ""}` };
  }
  if (call === "part") return { kind: "part", label: cap(word(0) || "Part"), about: "part" };
  if (call === "configurations") return { kind: "table", label: "Configurations", about: "" };
  if (call === "mate") return { kind: "mate", label: `${cap(word(0))}`, about: `${word(1)} and ${word(2)}` };
  if (call && JOINTS.has(call)) return { kind: "joint", label: `${cap(call)}${word(0) ? ` ${word(0)}` : ""}`, about: "movement" };
  if (call && CHECKS.has(call)) return { kind: "check", label: `${cap(call)}${word(0) ? ` ${word(0)}` : ""}`, about: "" };
  if (call && KEPT[call]) return { kind: "check", label: KEPT[call], about: word(0) };
  if (call === "ref_plane" || call === "ref_axis") return { kind: "ref", label: word(0), about: call === "ref_plane" ? "plane" : "axis" };
  if (last && !/;\s*$/.test(text)) return { kind: "model", label: "Model", about: lastStep(t)?.toLowerCase() ?? "" };
  return { kind: "code", label: t.replace(/\s+/g, " ").slice(0, 40), about: "" };
}

/** Every step of a script, in order, those left out too. */
export function steps(src: string): Item[] {
  const list: { st: Stmt; off: Item["off"]; text: string }[] = statements(src).map((st) => ({ st, off: null, text: st.text }));
  // Lines of the same mark next to each other are read together, with the mark blanked out so that places still hold.
  let at = 0, run: { from: number; text: string; off: "own" | "along" } | null = null;
  const live = [...list], close = () => { if (run) { const r = run; for (const s of statements(r.text)) list.push({ st: { ...s, start: s.start + r.from, end: s.end + r.from }, off: r.off, text: s.text.replace(/\n([ \t]*) {4,5}/g, "\n$1") }); } run = null; };
  for (const l of src.split("\n")) {
    const m = l.match(mark), off = m ? (m[2] ? "along" : "own") : null;
    if (run && run.off !== off) close();
    if (m && !live.some((x) => x.st.start < at && x.st.end > at)) { run ??= { from: at, text: "", off: off! }; run.text += `${m[1]}${" ".repeat(m[0].length - m[1].length)}${l.slice(m[0].length)}\n`; }
    at += l.length + 1;
  }
  close();
  list.sort((a, b) => a.st.start - b.st.start);
  const lastLive = list.findLast((x) => !x.off);
  return list.map((x) => {
    const n = src.slice(x.st.end).match(/^[ \t]*\/\/(?!~)[ \t]*([^\n]*?)[ \t]*(?=\n|$)/), note = n && n[1] ? { start: x.st.end + n.index!, end: x.st.end + n[0].length, text: n[1] } : null;
    const t = told(x.text, x === lastLive || !!x.off && !x.st.semi), named = note && !["size", "part", "make", "fn", "ref", "sketch"].includes(t.kind);
    return { start: x.st.start, end: x.st.end, text: x.text, ...t, ...(named && { label: note.text, about: t.label.toLowerCase() }), off: x.off, line: lineOf(src, x.st.start), ...touched(x.text), note };
  });
}

/** The step a line of the script belongs to: where an error came from. */
export function stepAt(src: string, line: number): number {
  const list = steps(src), last = (i: Item) => lineOf(src, i.end);
  const i = list.findIndex((s) => !s.off && s.line <= line && last(s) >= line);
  return i >= 0 ? i : list.findLastIndex((s) => !s.off && s.line <= line);
}

/** A step with its own notes above it and the rest of its line, as whole lines where it can. */
function block(src: string, it: Item): Span {
  const from = src.lastIndexOf("\n", it.start - 1) + 1, n = src.indexOf("\n", it.end), to = n < 0 ? src.length : n + 1;
  const clean = !src.slice(from, it.start).replace(mark, "").trim(), rest = src.slice(it.end, to).trim(), alone = !rest || rest.startsWith("//");
  let start = clean ? from : it.start;
  // Notes right above go with it, but not the heading of a whole section.
  while (clean && start > 0) {
    const up = src.lastIndexOf("\n", start - 2) + 1, l = src.slice(up, start).trim();
    if (!l.startsWith("//") || l.startsWith("//~") || /[-=*#]{2}/.test(l) || up === 0) break;
    start = up;
  }
  return { start, end: alone ? to : it.end };
}
const say = (it: Item) => `"${it.label}"`;
const thingName = (n: string) => (n.startsWith("part:") ? `the part "${n.slice(5)}"` : n === "table:" ? "the configurations" : n.replace("()", ""));

/** The solid a part is made of, when `later` is about to change it only after that. */
const finished = (later: Item, part: Item) => (part.kind === "part" ? later.changes.find((n) => part.needs.includes(n)) : undefined);

/** Puts step `i` where step `to` is now. */
export function move(src: string, i: number, to: number): Done {
  const list = steps(src), it = list[i], dest = list[to];
  if (!it || !dest || i === to) return { src, also: [] };
  const up = to < i, between = up ? list.slice(to, i) : list.slice(i + 1, to + 1);
  if (it.kind === "model") return { why: "The last line is what the model is made of, so it stays last." };
  if (between.some((x) => x.kind === "model")) return { why: "Nothing can come after the last line, which is what the model is made of." };
  for (const x of between) {
    const [first, then] = up ? [x, it] : [it, x], need = first.makes.find((m) => !m.endsWith("()") && (then.needs.includes(m) || then.changes.includes(m)));
    if (need) return { why: `${say(then)} needs ${thingName(need)}, which ${say(first)} makes, so it has to come after it.` };
    const lost = finished(first, then);
    if (lost && !up) return { why: `${say(x)} takes ${lost} as it is there, so a change after it would do nothing.` };
  }
  const a = block(src, it), b = block(src, dest);
  let text = src.slice(a.start, a.end).replace(/^[ \t]+(?=\S)/, "");
  if (!text.endsWith("\n")) text += "\n";
  if (up) return { src: src.slice(0, b.start) + lead(src, b.start) + text + src.slice(b.start, a.start) + src.slice(a.end), also: [] };
  const mid = src.slice(a.end, b.end);
  return { src: src.slice(0, a.start) + mid + (mid.endsWith("\n") ? "" : "\n") + text + src.slice(b.end), also: [] };
}
const lead = (src: string, i: number) => (i === 0 || src[i - 1] === "\n" ? "" : "\n");

/** Where a step may be dropped: the first and last place it can have. */
export function reach(list: Item[], i: number): [number, number] {
  const it = list[i], ties = (a: Item, b: Item) => a.kind === "model" || b.kind === "model" || a.makes.some((m) => !m.endsWith("()") && (b.needs.includes(m) || b.changes.includes(m)));
  let lo = i, hi = i;
  if (it.kind === "model") return [i, i];
  while (lo > 0 && !ties(list[lo - 1], it)) lo--;
  while (hi < list.length - 1 && !ties(it, list[hi + 1]) && !finished(it, list[hi + 1])) hi++;
  return [lo, hi];
}

/** Each statement on lines of its own, so that it can be commented out. */
function comment(src: string, it: Item, sign: string): string {
  const from = src.lastIndexOf("\n", it.start - 1) + 1, before = src.slice(from, it.start), n = src.indexOf("\n", it.end), end = n < 0 ? src.length : n, rest = src.slice(it.end, end), keep = !rest.trim() || rest.trim().startsWith("//");
  const body = src.slice(it.start, keep ? end : it.end), clean = !before.trim();
  return src.slice(0, clean ? from : it.start) + (clean ? "" : "\n") + body.split("\n").map((l) => `${sign}${l}`).join("\n") + (keep ? "" : "\n") + src.slice(keep ? end : it.end).replace(/^[ \t]+/, "");
}
function uncomment(src: string, it: Item): string {
  const from = src.lastIndexOf("\n", it.start - 1) + 1, n = src.indexOf("\n", it.end), end = n < 0 ? src.length : n;
  return src.slice(0, from) + src.slice(from, end).split("\n").map((l) => l.replace(mark, "$1")).join("\n") + src.slice(end);
}
const fromLast = (l: Item[]) => [...l].sort((a, b) => b.start - a.start);

/** Leaves a step out, and with it everything that cannot do without it. */
export function suppress(src: string, i: number): Done {
  const list = steps(src), it = list[i];
  if (!it || it.off) return { why: "That step is left out already." };
  if (it.kind === "model") return { why: "The last line is what the model is made of. Leave out one of the steps before it instead." };
  const out = new Set([it]), gone = new Set(it.makes);
  for (const x of list.slice(i + 1).concat(it.kind === "fn" ? list.slice(0, i) : [])) if (!x.off && !out.has(x) && x.needs.concat(x.changes).some((n) => gone.has(n))) { out.add(x); x.makes.forEach((m) => gone.add(m)); }
  const model = [...out].find((x) => x.kind === "model");
  if (model) return { why: `The whole model is made of ${thingName([...gone][0])}, so nothing would be left. Leave out a step that changes it instead.` };
  const solid = (x: Item) => x.kind === "part" || x.kind === "model" || (x.kind === "loop" && /\bpart\s*\(/.test(x.text));
  if (list.some((x) => !x.off && solid(x)) && !list.some((x) => !x.off && solid(x) && !out.has(x))) return { why: "Every part needs that step, so nothing would be left of the model." };
  let s = src;
  for (const x of fromLast([...out])) s = comment(s, x, x === it ? "//~ " : "//~> ");
  return { src: s, also: [...out].filter((x) => x !== it).map((x) => x.label) };
}

/** Brings a step back, with what it needs and what had gone along with it. */
export function restore(src: string, i: number): Done {
  const list = steps(src), it = list[i];
  if (!it?.off) return { src, also: [] };
  const back = new Set([it]), has = () => new Set(list.filter((x) => !x.off || back.has(x)).flatMap((x) => x.makes));
  const maker = (n: string) => list.findLast((x) => x.off && !back.has(x) && x.makes.includes(n));
  for (let more = true; more; ) {
    more = false;
    const now = has();
    for (const x of [...back]) for (const n of x.needs) if (!now.has(n)) { const m = maker(n); if (m) { back.add(m); more = true; } }
  }
  for (let more = true; more; ) {
    more = false;
    const now = has(), given = new Set([...back].flatMap((x) => x.makes));
    for (const x of list) if (x.off === "along" && !back.has(x) && x.needs.some((n) => given.has(n)) && x.needs.every((n) => now.has(n) || !list.some((y) => y.off && y.makes.includes(n)))) { back.add(x); more = true; }
  }
  let s = src;
  for (const x of fromLast([...back])) s = uncomment(s, x);
  return { src: s, also: [...back].filter((x) => x !== it).map((x) => x.label) };
}

/** Takes a step out for good, unless something needs it. */
export function erase(src: string, i: number): Done {
  const list = steps(src), it = list[i];
  if (it.kind === "model") return { why: "The last line is what the model is made of, so it has to stay." };
  const user = it.off ? null : list.find((x) => !x.off && x !== it && x.needs.concat(x.changes).some((n) => it.makes.includes(n)));
  if (user) return { why: `${say(user)} needs it. Delete that first, or leave this step out instead.` };
  const b = block(src, it);
  return { src: src.slice(0, b.start) + src.slice(b.end), also: [] };
}

/** The part called `old`, called something else everywhere the script speaks of it. */
export function renamePart(src: string, old: string, name: string): string {
  let s = src;
  for (const q of quoted(src).filter((q) => q.text === old).reverse()) s = s.slice(0, q.at) + name + s.slice(q.at + old.length);
  return s;
}
/** Gives a step the name a person wants: a variable or a part gets it everywhere, another step as a note at its end. */
export function rename(src: string, i: number, to: string): Done {
  const list = steps(src), it = list[i], name = to.replace(/["\\\n]/g, "").trim();
  if (!it || !name) return { why: "Type a name." };
  if (it.kind === "part") {
    const p = partCall({ ...it, semi: true });
    if (!p?.name) return { why: "This part's name is worked out in the script, so change it there." };
    if (p.name === name) return { src, also: [] };
    if (list.some((x) => x !== it && x.makes.includes(`part:${name}`))) return { why: `There is already a part called "${name}".` };
    return { src: renamePart(src, p.name, name), also: [] };
  }
  const own = it.makes.find((m) => /^\w+$/.test(m));
  if (own) {
    const id = name.replace(/[^A-Za-z0-9_]+/g, "_").replace(/^_+|_+$/g, "").replace(/^(?=\d)/, "n").toLowerCase();
    if (!id) return { why: "Use a few letters for the name." };
    if (id === own) return { src, also: [] };
    if (WORDS.has(id) || names(src).some((x) => x.name === id) || id === "PI") return { why: `"${id}" is in use already.` };
    let s = src;
    // From the end, so the places before still hold. A function has names of its own.
    for (const x of fromLast(list)) if (x.kind !== "fn") {
      const all = names(x.text).filter((n) => n.name === own && !n.called);
      if (!all.length) continue;
      let t = x.text;
      for (const n of all.reverse()) t = t.slice(0, n.at) + id + t.slice(n.at + own.length);
      s = s.slice(0, x.start) + (x.off ? t.replace(/\n/g, `\n${x.off === "own" ? "//~ " : "//~> "}`) : t) + s.slice(x.end);
    }
    return { src: s, also: [] };
  }
  if (it.kind === "fn") return { why: "Rename a function in the script, with every place that calls it." };
  if (it.note) return { src: `${src.slice(0, it.note.start)} // ${name}${src.slice(it.note.end)}`, also: [] };
  const rest = src.slice(it.end).match(/^[^\n]*/)![0];
  return { src: `${src.slice(0, it.end)} // ${name}${rest.trim() ? "\n" : ""}${src.slice(it.end)}`, also: [] };
}

// ---- One step of a chain ----

export type Quiet = Span & { name: string; inner: string };
/** The steps left out of a chain: \/*~ .round_edges(…) *\/. */
export function quiet(src: string, at: Span): Quiet[] {
  return [...src.slice(at.start, at.end).matchAll(/\/\*~ ?([\s\S]*?) ?\*\//g)].map((m) => ({ start: at.start + m.index, end: at.start + m.index + m[0].length, inner: m[1], name: m[1].match(/^\s*\.(\w+)/)?.[1] ?? "" }));
}
export const hush = (src: string, s: Span): string | null => { const t = src.slice(s.start, s.end); return t.includes("*/") ? null : `${src.slice(0, s.start)}/*~ ${t} */${src.slice(s.end)}`; };
export const speak = (src: string, q: Quiet) => src.slice(0, q.start) + q.inner + src.slice(q.end);

/** Where a model rolled back to step `i` ends, or null when that is all of it. */
export function cutAfter(src: string, i: number): number | null {
  const list = steps(src), it = list[i];
  return !it || !list.slice(i + 1).some((x) => !x.off) ? null : block(src, it).end;
}
/** The same place after the script around it has changed. */
export function carryCut(old: string, src: string, cut: number | null): number | null {
  if (cut === null) return null;
  const rest = old.slice(cut);
  if (src.endsWith(rest)) return src.length - rest.length;
  return src.startsWith(old.slice(0, cut)) ? cut : null;
}
/** The steps that made one step: what it needs, and what those need. */
export function behind(list: Item[], i: number): Set<number> {
  const out = new Set([i]), want = new Set(list[i].needs);
  for (let more = true; more; ) {
    more = false;
    list.forEach((x, j) => {
      if (out.has(j) || (j > i && x.kind !== "fn") || !x.makes.concat(x.changes).some((n) => want.has(n))) return;
      out.add(j); more = true;
      x.needs.forEach((n) => want.add(n));
    });
  }
  return out;
}

export type Group = { label: string; sign: string; args: (Span & { text: string })[]; step: Span | null; quiet: Quiet | null; at: number };
/** The numbers of a step, by the shape or the change they belong to. */
export function fields(src: string, it: Item): Group[] {
  if (it.kind === "table" || it.kind === "sketch" || it.off) return [];
  const out: Group[] = [], one = (a: number, b: number, whole: boolean) => {
    const c = chain(src, a, b);
    if (!c) return;
    const { base } = c;
    if (base.fn && base.fn !== "part" && base.args.length && !base.args.some((x) => /^\[[^\]]*[a-z_]\w*\s*\(/.test(x.text))) out.push({ label: NAMES[base.fn] ?? cap(base.fn), sign: base.fn, args: base.args, step: null, quiet: null, at: base.start });
    if (whole || base.fn !== "part") for (const s of c.steps) if (s.name[0] !== ":" && s.name !== "[]") out.push({ label: STEPS[s.name] ?? cap(s.name), sign: `.${s.name}`, args: s.args.filter((x) => !/[a-z_]\w*\s*\(/.test(x.text) || /^[\w\s.+*/()-]+$/.test(x.text)), step: s, quiet: null, at: s.start });
  };
  for (const m of marks(src)) if (m.start >= it.start && m.end <= it.end) one(m.start, m.end, true);
  const sum = it.kind === "size" ? it.text.match(/^(?:let|const)\s+\w+\s*=\s*/) : null;
  if (sum && it.about) { const a = it.start + sum[0].length, b = it.end - (/;$/.test(it.text) ? 1 : 0); out.push({ label: it.label, sign: "=", args: [{ start: a, end: b, text: src.slice(a, b) }], step: null, quiet: null, at: a }); }
  if (["mate", "joint", "check", "code", "ref"].includes(it.kind)) { const from = it.text.match(/^(?:let|const)\s+\w+\s*=\s*/)?.[0].length ?? 0; one(it.start + from, it.end - (/;$/.test(it.text) ? 1 : 0), false); }
  for (const q of quiet(src, it)) out.push({ label: STEPS[q.name] ?? cap(q.name), sign: "", args: [], step: null, quiet: q, at: q.start });
  return out.sort((a, b) => a.at - b.at).filter((g, i, all) => !all.slice(0, i).some((o) => o.at === g.at && o.sign === g.sign));
}
