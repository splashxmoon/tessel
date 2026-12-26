/**
 * What an agent wants to change, taken apart so that a person can keep it,
 * keep some of it, or drop it. Three scripts are held against each other: the
 * one the agent was given (base), the one in the editor now (mine) and the
 * agent's (theirs). What both changed stays as the person has it.
 *
 * Everything works on whole statements, and inside one on its words, so
 * comments, spacing and all that nobody changed stay as they were.
 */
import { skip, statements } from "./edits.ts";
import { steps, type Item } from "./history.ts";

/** How much the agent does by itself. */
export type Level = "advise" | "suggest" | "do";
export const LEVELS: [Level, string, string][] = [
  ["advise", "Advise", "Answers and tests. Never changes the model."],
  ["suggest", "Suggest", "Shows what it would change. You decide."],
  ["do", "Do it", "Changes the model as it goes. Undo works."],
];

/** What the core keeps of an agent's version, with its chat. */
export type Offer = {
  rev: number; base: string; script: string;
  /** The document it was made for, and what that was called. */
  doc: string; name: string; level: Level; state: "open" | "kept" | "dropped";
  /** Changes the person does not want to see any more. */
  skip: string[];
  asked: string;
  /** The agent finished; otherwise it was stopped, and this is the last version that built. */
  whole: boolean;
};

/** A number a person may change before keeping it. */
export type Value = { id: string; label: string; from: number | null; to: number; min: number | null; max: number | null; whole: boolean };
export type Change = {
  id: string; title: string; how: "add" | "remove" | "change";
  /** All of it in words, one line each; the title alone when there is no more to say. */
  lines: string[]; values: Value[];
  /** Goals this touches, in words. */
  goals: string[];
  /** Open to take, already in the script, or changed by the person too. */
  state: "open" | "there" | "clash";
  yours: string | null; theirs: string | null;
};
export type Reading = {
  /** Another model altogether rather than a change to this one. */
  fresh: boolean; changes: Change[];
};
export type Taking = { /** Values changed first. */ tune?: Record<string, number>; /** Take the agent's where both changed it. */ force?: boolean };

// ---- Words of a statement ----

type Word = { raw: string; at: number; norm: string };
const OPS = ["..=", "===", "!==", "<=", ">=", "==", "!=", "+=", "-=", "*=", "/=", "&=", "|=", "&&", "||", "..", "#{", "=>", "::", "**"];
/** The words of some code, without spaces and comments. */
function words(s: string): Word[] {
  const out: Word[] = [];
  for (let i = 0; i < s.length; ) {
    if (/\s/.test(s[i])) { i++; continue; }
    const comment = s[i] === "/" && (s[i + 1] === "/" || s[i + 1] === "*"), e = skip(s, i);
    if (comment) { i = e; continue; }
    let end = e;
    if (end < 0) {
      const m = s.slice(i, i + 200).match(/^(?:[A-Za-z_]\w*|\d+(?:\.(?!\.)\d*)?(?:[eE][-+]?\d+)?)/);
      end = i + (m ? m[0].length : OPS.find((o) => s.startsWith(o, i))?.length ?? 1);
    }
    const raw = s.slice(i, end);
    out.push({ raw, at: i, norm: /^\d/.test(raw) ? String(Number(raw)) : raw });
    i = end;
  }
  return out;
}
const isNum = (w: Word) => /^\d/.test(w.raw);
const bare = (l: Word[]) => (l.at(-1)?.raw === ";" ? l.slice(0, -1) : l);

// ---- A script as a row of statements ----

/** A statement, all that stands before it since the last one, and the comment behind it. */
type Unit = { pre: string; text: string; tail: string; semi: boolean; words: Word[]; norm: string; key: string; item: Item | null };
type Parsed = { units: Unit[]; end: string };

/** What a statement is about, by which it is known again after a change. */
function keyOf(text: string): string {
  const m = text.match(/^(?:private\s+)?(let|const|fn)\s+([A-Za-z_]\w*)/);
  if (m) return `${m[1] === "fn" ? "fn" : "let"} ${m[2]}`;
  const set = text.match(/^([A-Za-z_]\w*)\s*(?:[-+*/&]?=)(?!=)/);
  if (set) return `set ${set[1]}`;
  const c = text.match(/^([A-Za-z_]\w*)\s*\(\s*(?:"([^"]*)")?/);
  if (c) return c[1] === "goal" ? `goal ${(c[2] ?? "").match(/^[^<>=]*/)![0].trim()}` : c[1] === "configurations" ? c[1] : `${c[1]} ${c[2] ?? ""}`;
  return "";
}
const memo = new Map<string, Parsed>();
function parse(src: string): Parsed {
  const had = memo.get(src);
  if (had) return had;
  const items = new Map(steps(src).filter((i) => !i.off).map((i) => [i.start, i]));
  const units: Unit[] = [];
  let at = 0;
  for (const st of statements(src)) {
    const tail = src.slice(st.end).match(/^[ \t]*\/\/(?!~)[^\n]*/)?.[0] ?? "", w = words(st.text);
    units.push({ pre: src.slice(at, st.start), text: st.text, tail, semi: st.semi, words: w, norm: bare(w).map((x) => x.norm).join(" "), key: keyOf(st.text), item: items.get(st.start) ?? null });
    at = st.end + tail.length;
  }
  const out = { units, end: src.slice(at) };
  memo.set(src, out);
  if (memo.size > 12) memo.delete(memo.keys().next().value!);
  return out;
}
/** Block statements close themselves; anything else needs its semicolon once something follows. */
const open = (u: Unit) => !u.semi && !/^(?:private\s+)?(?:fn|if|for|while|loop|do|switch)\b[\s\S]*\}$/.test(u.text);
function print(units: Unit[], end: string): string {
  let out = "";
  // Whatever follows a note to the end of the line starts a new one, or it would become part of the note.
  units.forEach((u, i) => { const glued = i > 0 && !u.pre.includes("\n") && (units[i - 1].tail.includes("//") || !/\s/.test(u.pre)); out += (glued ? `\n${u.pre.trimStart()}` : u.pre) + u.text + (i < units.length - 1 && open(u) ? ";" : "") + u.tail; });
  return out + (units.at(-1)?.tail.includes("//") && end && !end.startsWith("\n") ? "\n" : "") + end;
}

/** Which statement of `b` each one of `a` became, or -1. */
function pair(a: Unit[], b: Unit[]): number[] {
  const out = a.map(() => -1);
  let lo = 0, na = a.length, nb = b.length;
  while (lo < na && lo < nb && a[lo].norm === b[lo].norm) { out[lo] = lo; lo++; }
  while (na > lo && nb > lo && a[na - 1].norm === b[nb - 1].norm) out[--na] = --nb;
  const n = na - lo, m = nb - lo;
  if (!n || !m) return out;
  const like = (x: Unit, y: Unit): number => {
    if (x.norm === y.norm) return 10;
    if (x.key !== y.key) return 0;
    // Steps on one variable are told apart by how much they have in common.
    if (x.key && !x.key.startsWith("set ") && !/ $/.test(x.key)) return 6;
    const have = new Set(x.words.map((w) => w.norm)), same = y.words.filter((w) => have.has(w.norm)).length / Math.max(x.words.length, y.words.length);
    return same > 0.55 ? 5 * same : 0;
  };
  // Very long scripts go by names alone.
  if (n * m > 4_000_000) {
    const at = new Map<string, number[]>();
    for (let j = lo; j < nb; j++) (at.get(b[j].norm) ?? at.set(b[j].norm, []).get(b[j].norm)!).push(j);
    let last = lo - 1;
    for (let i = lo; i < na; i++) { const j = at.get(a[i].norm)?.find((x) => x > last); if (j !== undefined) { out[i] = j; last = j; } }
    return out;
  }
  const best = new Float64Array((n + 1) * (m + 1)), w = m + 1;
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) {
    const s = like(a[lo + i], b[lo + j]);
    best[i * w + j] = Math.max(best[(i + 1) * w + j], best[i * w + j + 1], s ? s + best[(i + 1) * w + j + 1] : 0);
  }
  for (let i = 0, j = 0; i < n && j < m; ) {
    const s = like(a[lo + i], b[lo + j]), v = best[i * w + j];
    if (s && Math.abs(v - s - best[(i + 1) * w + j + 1]) < 1e-9) { out[lo + i] = lo + j; i++; j++; }
    else if (Math.abs(v - best[(i + 1) * w + j]) < 1e-9) i++; else j++;
  }
  return out;
}

// ---- Merging inside one statement ----

/** Runs of words that differ: from `a` (from, to) to `b` (from, to). */
function hunks(a: Word[], b: Word[]): [number, number, number, number][] {
  const n = a.length, m = b.length, w = m + 1, l = new Uint32Array((n + 1) * w);
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) l[i * w + j] = a[i].norm === b[j].norm ? l[(i + 1) * w + j + 1] + 1 : Math.max(l[(i + 1) * w + j], l[i * w + j + 1]);
  const out: [number, number, number, number][] = [];
  let i = 0, j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && a[i].norm === b[j].norm) { i++; j++; continue; }
    const from: [number, number] = [i, j];
    while ((i < n || j < m) && !(i < n && j < m && a[i].norm === b[j].norm)) { if (j >= m || (i < n && l[(i + 1) * w + j] >= l[i * w + j + 1])) i++; else j++; }
    out.push([from[0], i, from[1], j]);
  }
  return out;
}
/** Both changes in one statement, or null when they touch each other. */
function merge3(base: string, mine: string, theirs: string): string | null {
  const [b, m, t] = [base, mine, theirs].map(words);
  if (b.length * Math.max(m.length, t.length) > 4_000_000) return null;
  const own = hunks(b, m), new_ = hunks(b, t), put: { from: number; to: number; text: string }[] = [];
  for (const [b0, b1, t0, t1] of new_) {
    const text = t0 < t1 ? theirs.slice(t[t0].at, t[t1 - 1].at + t[t1 - 1].raw.length) : "";
    const same = own.find((o) => o[0] === b0 && o[1] === b1);
    if (same && m.slice(same[2], same[3]).map((x) => x.norm).join(" ") === t.slice(t0, t1).map((x) => x.norm).join(" ")) continue;
    // At least one word nobody changed has to stand between the two.
    if (own.some((o) => o[0] <= b1 && b0 <= o[1])) return null;
    const by = own.filter((o) => o[1] < b0).reduce((s, o) => s + (o[3] - o[2]) - (o[1] - o[0]), 0), a = b0 + by, z = b1 + by;
    if (a < z) put.push({ from: m[a].at, to: m[z - 1].at + m[z - 1].raw.length, text });
    else {
      const at = a < m.length ? m[a].at : mine.length, gap = t1 < t.length ? theirs.slice(t[t1 - 1].at + t[t1 - 1].raw.length, t[t1].at) : "";
      put.push({ from: at, to: at, text: text + gap });
    }
  }
  return put.reduceRight((s, p) => s.slice(0, p.from) + p.text + s.slice(p.to), mine);
}

// ---- What the agent changed ----

/** One statement added, taken out or changed. */
type Op = { id: string; b: number; t: number };
type Plan = { B: Parsed; T: Parsed; ops: Op[]; groups: Op[][]; fresh: boolean; /** Where each statement of theirs comes from in base. */ from: number[] };
const DEFAULT_AT: Record<string, number> = { param: 2, count: 2 };

function plan(base: string, theirs: string): Plan {
  const B = parse(base), T = parse(theirs), to = pair(B.units, T.units), from = T.units.map(() => -1);
  to.forEach((t, b) => { if (t >= 0) from[t] = b; });
  const ops: Op[] = [], had = new Map<string, number>();
  const id = (s: string) => { const n = had.get(s) ?? 0; had.set(s, n + 1); return n ? `${s} (${n + 1})` : s; };
  B.units.forEach((u, b) => {
    if (to[b] < 0) ops.push({ id: id(`- ${u.key || u.norm}`), b, t: -1 });
    else if (u.norm !== T.units[to[b]].norm) ops.push({ id: id(`~ ${u.key || u.norm}`), b, t: to[b] });
  });
  T.units.forEach((u, t) => { if (from[t] < 0) ops.push({ id: id(`+ ${u.key.startsWith("set ") || !u.key ? u.norm : u.key}`), b: -1, t }); });
  const kept = to.filter((t, b) => t >= 0 && (B.units[b].norm === T.units[t].norm || !B.units[b].key.startsWith("set "))).length;
  const names = (p: Parsed) => new Set(p.units.flatMap((u) => u.item?.makes ?? []));
  const nb = names(B), nt = names(T), fresh = T.units.length > 0 && (B.units.length === 0 || (B.units.length > 2 && kept / B.units.length < 0.3));

  // What needs a new name goes with what makes it, and so does what lets go of an old one.
  const up = ops.map((_, i) => i), top = (i: number): number => (up[i] === i ? i : (up[i] = top(up[i]))), join = (i: number, j: number) => { up[top(i)] = top(j); };
  const link = (side: "b" | "t", p: Parsed, only: (n: string) => boolean) => {
    const makes = new Map<string, number>();
    ops.forEach((o, i) => { if (o[side] >= 0) for (const n of p.units[o[side]].item?.makes ?? []) if (only(n)) { const j = makes.get(n); if (j !== undefined) join(i, j); makes.set(n, i); } });
    ops.forEach((o, i) => { if (o[side] >= 0) { const it = p.units[o[side]].item; for (const n of [...(it?.needs ?? []), ...(it?.changes ?? [])]) { const j = makes.get(n); if (j !== undefined) join(i, j); } } });
  };
  // Moved to another place: gone from one and new in the other.
  const moved = new Set(ops.filter((o) => o.b >= 0 && o.t < 0).flatMap((o) => B.units[o.b].item?.makes ?? []).filter((n) => nt.has(n)));
  link("t", T, (n) => !nb.has(n) || moved.has(n));
  link("b", B, (n) => !nt.has(n) || moved.has(n));
  for (const n of moved) { const l = ops.flatMap((o, i) => ((o.b >= 0 ? B.units[o.b] : T.units[o.t]).item?.makes.includes(n) ? [i] : [])); l.forEach((i) => join(i, l[0])); }
  // A step in another place is one change, not one taken out and one added.
  ops.forEach((o, i) => { if (o.t < 0) { const j = ops.findIndex((x, k) => x.b < 0 && T.units[x.t].norm === B.units[o.b].norm && !ops.some((y, l) => l !== i && l !== k && y.t < 0 && top(l) === top(k))); if (j >= 0) join(i, j); } });
  // A model is its last line, or its parts: going from one to the other is one change.
  const last = (p: Parsed) => p.units.length > 0 && p.units.at(-1)!.item?.kind === "model";
  if (last(B) !== last(T)) {
    const l = ops.flatMap((o, i) => ([o.b >= 0 ? B.units[o.b] : null, o.t >= 0 ? T.units[o.t] : null].some((u) => u?.item?.kind === "model" || u?.item?.kind === "part") ? [i] : []));
    l.forEach((i) => join(i, l[0]));
  }
  const groups = new Map<number, Op[]>();
  ops.forEach((o, i) => { const k = top(i); (groups.get(k) ?? groups.set(k, []).get(k)!).push(o); });
  return { B, T, ops, groups: [...groups.values()], fresh, from };
}

// ---- Held against the script as it is now ----

type Fate = "open" | "there" | "clash";
type Held = { P: Plan; M: Parsed; /** Where each statement of base is in mine. */ at: number[]; own: number[]; /** Names the person has taken out since. */ gone: Set<string>; /** Statements that cannot be told apart by name, where the person added or took out one. */ twins: Set<string> };
function hold(base: string, mine: string, theirs: string): Held {
  const P = plan(base, theirs), M = parse(mine), at = pair(P.B.units, M.units), old = new Set(at);
  const names = (p: Parsed) => new Set(p.units.flatMap((u) => u.item?.makes ?? [])), have = names(M), gone = new Set([...names(P.B)].filter((n) => !have.has(n)));
  const count = (p: Parsed) => { const c = new Map<string, number>(); for (const u of p.units) if (u.key && !u.key.startsWith("set ")) c.set(u.key, (c.get(u.key) ?? 0) + 1); return c; };
  const b = count(P.B), m = count(M), twins = new Set([...b].filter(([k, n]) => (n > 1 || (m.get(k) ?? 0) > 1) && n !== (m.get(k) ?? 0)).map(([k]) => k));
  return { P, M, at, own: M.units.map((_, i) => i).filter((i) => !old.has(i)), gone, twins };
}
/** The person's own statement in the way of one the agent adds. */
function rival(h: Held, u: Unit): number {
  const makes = (u.item?.makes ?? []).filter((n) => n !== "table:");
  return h.own.find((i) => h.M.units[i].item?.makes.some((n) => makes.includes(n))) ?? -1;
}
function fate(h: Held, o: Op, group: Op[]): Fate {
  const { B, T } = h.P;
  // It needs something the person has taken out, and does not bring it along.
  const lacks = (u: Unit) => { const it = u.item, made = new Set(group.flatMap((x) => (x.t >= 0 ? T.units[x.t].item?.makes ?? [] : []))); return [...(it?.needs ?? []), ...(it?.changes ?? [])].some((n) => h.gone.has(n) && !made.has(n)); };
  if (o.b < 0) {
    const u = T.units[o.t];
    if (h.own.some((i) => h.M.units[i].norm === u.norm)) return "there";
    if (lacks(u)) return "clash";
    return rival(h, u) >= 0 ? "clash" : "open";
  }
  const m = h.at[o.b], mine = m < 0 ? null : h.M.units[m], was = B.units[o.b];
  if (o.t < 0) {
    if (!mine) return "there";
    if (mine.norm !== was.norm || noted(was.text, mine.text).length || h.twins.has(was.key)) return "clash";
    // The person has since built on what the agent takes out.
    const gone = was.item?.makes ?? [], makers = new Set(group.filter((x) => x.t >= 0).flatMap((x) => T.units[x.t].item?.makes ?? []));
    const uses = (i: number) => h.M.units[i].item?.needs.some((n) => gone.includes(n) && !makers.has(n));
    const changed = h.at.flatMap((i, b) => (i >= 0 && i !== m && h.M.units[i].norm !== B.units[b].norm ? [i] : []));
    return [...h.own, ...changed].some(uses) ? "clash" : "open";
  }
  const u = T.units[o.t];
  if (!mine) return "clash";
  if (mine.norm === u.norm) return "there";
  if (lacks(u)) return "clash";
  if (mine.text === was.text) return "open";
  if (mine.norm !== was.norm && h.twins.has(was.key)) return "clash";
  const both = merge3(was.text, mine.text, u.text), own = noted(was.text, mine.text);
  // A note inside what the agent rewrites would go with it.
  if (both !== null && own.length) { const l = new Set(comments(both)); if (own.some((n) => !l.has(n))) return "clash"; }
  return both === null ? "clash" : words(both).map((w) => w.norm).join() === mine.words.map((w) => w.norm).join() ? "there" : "open";
}
const fates = (h: Held, g: Op[]): Fate => { const l = g.map((o) => fate(h, o, g)); return l.includes("clash") ? "clash" : l.every((f) => f === "there") ? "there" : "open"; };

/** The notes in some code, each one whole: `// ...` to the end of its line, or all of a block. */
function notes(s: string): { at: number; end: number; text: string }[] {
  const out: { at: number; end: number; text: string }[] = [];
  for (let i = 0; i < s.length; ) {
    const e = skip(s, i);
    if (e >= 0 && s[i] === "/") out.push({ at: i, end: e, text: s.slice(i, e).trimEnd() });
    i = e < 0 ? i + 1 : e;
  }
  return out;
}
const comments = (s: string) => notes(s).map((n) => n.text);
/** Whether the person wrote notes, or switched something off, inside this statement. */
const noted = (was: string, mine: string) => { const old = new Set(comments(was)); return comments(mine).filter((n) => !old.has(n)); };
/** The notes right above a statement the agent adds, with a blank line where it had one. */
function lead(pre: string, known: Set<string>): string {
  const l = notes(pre), take: string[] = [];
  let at = pre.length, first = pre.length;
  while (l.length && pre.slice(l.at(-1)!.end, at).split("\n").length <= 2) { const n = l.pop()!; if (!known.has(n.text)) take.unshift(n.text); at = first = n.at; }
  return `${pre.slice(0, first).split("\n").length > 2 && take.length ? "\n" : ""}\n${take.map((n) => `${n}\n`).join("")}`;
}

/** The script with these changes in it, and nothing else touched. */
function put(h: Held, chosen: Op[][], o: Taking): string {
  const { P, M } = h, { B, T } = P, list: (Unit | null)[] = [...M.units], extra = new Map<number, Unit[]>(), loose = new Map<number, string[]>();
  const known = new Set(M.units.flatMap((u) => comments(u.pre)).concat(comments(M.end))), kept = new Set(T.units.flatMap((u) => comments(u.pre)).concat(comments(T.end)));
  const where = (t: number) => (P.from[t] >= 0 ? h.at[P.from[t]] : h.own.find((i) => M.units[i].norm === T.units[t].norm) ?? -1);
  const said = (p: string, q: string) => comments(p).join("\n") === comments(q).join("\n");
  for (const g of chosen) for (const op of [...g].sort((x, y) => x.t - y.t)) {
    const f = fate(h, op, g);
    if (f === "there" || (f === "clash" && !o.force)) continue;
    const u = op.t >= 0 ? { ...T.units[op.t], text: tuned(T.units[op.t], op.id, o.tune) } : null;
    let at = op.b >= 0 ? h.at[op.b] : u ? rival(h, u) : -1;
    if (at >= 0 && u) {
      const mine = list[at] ?? M.units[at], was = op.b >= 0 ? B.units[op.b] : null, both = was && mine.text !== was.text && f === "open" ? merge3(was.text, mine.text, u.text) : null;
      // Notes the person left alone follow the agent's, so that they do not go out of date.
      const pre = was && said(mine.pre, was.pre) && !said(u.pre, was.pre) && comments(u.pre).length ? mine.pre.match(/^\s*?(?=\n?[^\n]*$)/)![0] + u.pre.replace(/^\s*\n/, "\n") : mine.pre;
      list[at] = { ...mine, text: both ?? u.text, semi: both ? /;$/.test(both) : u.semi, pre, tail: was && mine.tail.trim() === was.tail.trim() ? u.tail : mine.tail };
      continue;
    }
    if (!u) {
      if (at < 0) continue;
      // What the person noted there or switched off stays, before whatever comes next.
      const m = list[at] ?? M.units[at], b = B.units[op.b], was = new Set(comments(b.pre)), stay = comments(m.pre).filter((l) => kept.has(l) || !was.has(l));
      if (m.tail.trim() && m.tail.trim() !== b.tail.trim()) stay.push(m.tail.trim());
      list[at] = null;
      if (stay.length) loose.set(at, stay);
      continue;
    }
    // Before what follows it in the agent's script, so after what the person put there.
    at = M.units.length;
    for (let t = op.t + 1; t < T.units.length; t++) { const i = where(t); if (i >= 0) { at = i; break; } }
    for (let t = op.t - 1; t >= 0; t--) { const i = where(t); if (i >= 0) { if (at <= i) at = i + 1; break; } }
    const row = extra.get(at) ?? extra.set(at, []).get(at)!;
    row.push({ ...u, pre: lead(u.pre, known), item: { start: op.t } as Item });
    row.sort((x, y) => x.item!.start - y.item!.start);
  }
  const out: Unit[] = [];
  let wait: string[] = [];
  const emit = (u: Unit) => { out.push(wait.length ? { ...u, pre: `${out.length ? "\n\n" : ""}${wait.join("\n")}${u.pre.startsWith("\n") ? "" : "\n"}${u.pre}` } : u); wait = []; };
  for (let i = 0; i <= list.length; i++) { (extra.get(i) ?? []).forEach(emit); const u = list[i]; if (u) emit(u); wait.push(...(loose.get(i) ?? [])); }
  if (out.length && (list[0] === null || !comments(out[0].pre).length)) out[0] = { ...out[0], pre: out[0].pre.replace(/^\s+/, "") };
  if (wait.length) return `${print(out, "")}\n${wait.join("\n")}${M.end.startsWith("\n") ? "" : "\n"}${M.end}`;
  return print(out, M.end || (M.units.length ? "" : "\n"));
}

// ---- Numbers a person may change first ----

/** The numbers of a statement worth showing: which word each is, what it is called and what it was. */
function numbers(o: Op, P: Plan): (Omit<Value, "id"> & { word: number })[] {
  if (o.t < 0) return [];
  const t = P.T.units[o.t], b = o.b >= 0 ? P.B.units[o.b] : null, signed = (l: Word[], i: number) => Number(l[i].raw) * (l[i - 1]?.raw === "-" && /^[=(,[]$/.test(l[i - 2]?.raw ?? "(") ? -1 : 1);
  const label = t.item?.label ?? "", w = t.words, call = w.findIndex((x, i) => DEFAULT_AT[x.raw] !== undefined && w[i + 1]?.raw === "(" && w[i - 1]?.raw === "=");
  // A slider: its value, with how far it goes.
  if (call >= 0) {
    const args = split(w, call + 1), d = args[1];
    if (!d || d.length > 2 || !isNum(w[d.at(-1)!])) return [];
    const lim = (k: number) => (args[k]?.length && args[k].length <= 2 && isNum(w[args[k].at(-1)!]) ? signed(w, args[k].at(-1)!) : null);
    let from: number | null = null;
    if (b) { const k = b.words.findIndex((x, i) => DEFAULT_AT[x.raw] !== undefined && b.words[i + 1]?.raw === "("), a = k >= 0 ? split(b.words, k + 1)[1] : undefined; if (a && a.length <= 2 && isNum(b.words[a.at(-1)!])) from = signed(b.words, a.at(-1)!); }
    const to = signed(w, d.at(-1)!);
    return b && from === to ? [] : [{ word: d.at(-1)!, label, from, to, min: lim(2), max: lim(3), whole: w[call].raw === "count" }];
  }
  if (/^let /.test(t.key) && bare(w).length <= 5 && isNum(bare(w).at(-1)!) && bare(w).length - (bare(w).at(-2)?.raw === "-" ? 1 : 0) === 4) {
    const i = bare(w).length - 1, l = b && bare(b.words), was = l && isNum(l.at(-1)!) && l.length <= 5 ? signed(l, l.length - 1) : null;
    return [{ word: i, label, from: was, to: signed(w, i), min: null, max: null, whole: !w[i].raw.includes(".") }];
  }
  // The same words with other numbers in them.
  if (!b || b.words.length !== w.length || t.item?.kind === "check") return [];
  const other = w.flatMap((x, i) => (x.norm === b.words[i].norm ? [] : [i]));
  if (!other.length || other.length > 3 || other.some((i) => !isNum(w[i]) || !isNum(b.words[i]))) return [];
  return other.map((i) => ({ word: i, label, from: signed(b.words, i), to: signed(w, i), min: null, max: null, whole: false }));
}
/** Which words each argument of the call that opens at `from` has. */
function split(w: Word[], from: number): number[][] {
  const out: number[][] = [[]];
  for (let i = from + 1, depth = 0; i < w.length; i++) {
    const r = w[i].raw;
    if (depth === 0 && r === ")") break;
    if (/^[([{]$|^#\{$/.test(r)) depth++; else if (/^[)\]}]$/.test(r)) depth--;
    if (depth === 0 && r === ",") out.push([]); else out.at(-1)!.push(i);
  }
  return out;
}
const plain = (n: number) => String(+n.toFixed(3));
/** The statement with the numbers the person wants in it instead. */
function tuned(u: Unit, id: string, tune: Taking["tune"]): string {
  if (!tune) return u.text;
  let s = u.text;
  for (let i = u.words.length - 1; i >= 0; i--) {
    const v = tune[`${id}#${i}`], w = u.words[i];
    if (v === undefined || !Number.isFinite(v) || !isNum(w)) continue;
    const minus = u.words[i - 1]?.raw === "-" && /^[=(,[]$/.test(u.words[i - 2]?.raw ?? "("), n = plain(Math.abs(v)), text = w.raw.includes(".") && !n.includes(".") ? `${n}.0` : n;
    const from = minus ? u.words[i - 1].at : w.at;
    s = s.slice(0, from) + (v < 0 ? "-" : "") + text + s.slice(w.at + w.raw.length);
  }
  return s;
}

// ---- In words ----

const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1).replace(/_/g, " ");
const low = (s: string) => s.charAt(0).toLowerCase() + s.slice(1);
const goalText = (u: Unit) => [...u.text.matchAll(/"([^"]*)"/g)].slice(0, 2).map((m) => m[1]).filter((s, i) => !i || /[<>=]|collisions/.test(s)).join(", ");
/** One statement's change as a person would say it. */
function say(o: Op, P: Plan): string {
  const t = o.t >= 0 ? P.T.units[o.t] : null, b = o.b >= 0 ? P.B.units[o.b] : null, u = (t ?? b)!, it = u.item, name = it?.label ?? "the script", on = it?.about && it.kind !== "make" && !/^(part|size|function|worked out|repeated.*|only if.*)$/.test(it.about) ? ` on ${it.about}` : "";
  if (u.key.startsWith("goal ")) return t && b ? `Goal ${goalText(b)} → ${goalText(t)}` : `${t ? "New goal" : "Goal taken out"}: ${goalText(u)}`;
  if (it?.kind === "size") {
    const v = numbers(o, P)[0];
    if (!b) return `New size: ${name}${v ? `, ${plain(v.to)}` : ""}`;
    if (!t) return `Size taken out: ${name}`;
    if (v && v.from !== null) return `${name} ${plain(v.from)} → ${plain(v.to)}`;
    return v ? `${name} is now ${plain(v.to)}` : `${name}: other limits or formula`;
  }
  if (it?.kind === "part") return t && b ? `Part ${name}: changed` : `${t ? "New part" : "Part taken out"}: ${name}`;
  if (t && b) { const l = numbers(o, P); return `${name}${on}${l.length ? `: ${l.map((v) => `${plain(v.from!)} → ${plain(v.to)}`).join(", ")}` : ": made another way"}`; }
  if (it?.kind === "change" || it?.kind === "loop") return `${t ? "New step" : "Step taken out"}: ${low(name)}${on}`;
  return `${t ? "Adds" : "Takes out"} ${low(name)}${on}`;
}
const ORDER = ["part", "model", "make", "change", "loop", "sketch", "mate", "joint", "size", "table", "fn", "ref", "check", "code"];
function describe(h: Held, g: Op[]): Change {
  const { P } = h, unit = (o: Op) => (o.t >= 0 ? P.T.units[o.t] : P.B.units[o.b]);
  const rank = (o: Op) => (unit(o).item?.kind === "part" && o.b >= 0 && o.t >= 0 ? 2.5 : ORDER.indexOf(unit(o).item?.kind ?? "code"));
  const sorted = [...g].sort((x, y) => rank(x) - rank(y)), lines = [...new Set(sorted.map((o) => say(o, P)))], goals = g.filter((o) => unit(o).key.startsWith("goal ")).map((o) => say(o, P));
  const [x, y] = [g.find((o) => o.t < 0), g.find((o) => o.b < 0)];
  if (g.length === 2 && x && y && P.B.units[x.b].norm === P.T.units[y.t].norm) { const it = unit(y).item; lines.splice(0, lines.length, `Moves ${low(it?.label ?? "a step")}${it?.about && it.kind === "change" ? ` on ${it.about}` : ""} to another place`); }
  const state = fates(h, g), hit = state === "clash" ? g.find((o) => fate(h, o, g) === "clash")! : null;
  const one = (s: string) => { const l = s.replace(/\s+/g, " ").trim(); return l.length > 90 ? `${l.slice(0, 89)}…` : l; };
  const m = hit && (hit.b >= 0 ? h.at[hit.b] : rival(h, unit(hit)));
  // Two values of one size read better than two lines of script.
  const size = (t: string): [string, string] => { const k = t.match(/^([^=]*=\s*(?:param|count)\s*\(\s*"[^"]*"\s*,\s*)(-?[\d.]+)([\s\S]*)$/); return k ? [words(k[1] + "0" + k[3]).map((w) => w.norm).join(" "), plain(Number(k[2]))] : ["", ""]; };
  let yours = hit ? (m! >= 0 ? one(h.M.units[m!].text) : "Taken out") : null, theirs = hit ? (hit.t >= 0 ? one(P.T.units[hit.t].text) : "Taken out") : null;
  if (hit && m! >= 0 && hit.t >= 0) { const [a, va] = size(h.M.units[m!].text), [b, vb] = size(P.T.units[hit.t].text); if (a && a === b) [yours, theirs] = [va, vb]; }
  const how = g.every((o) => o.b < 0) ? "add" : g.every((o) => o.t < 0) ? "remove" : "change";
  return {
    id: g.map((o) => o.id).sort()[0], title: lines[0], lines: lines.slice(1), how, goals, state,
    values: g.flatMap((o) => numbers(o, P).map(({ word, ...v }) => ({ id: `${o.id}#${word}`, ...v }))),
    yours, theirs,
  };
}

const ALL = "all";
/** What the agent wants, change by change, against the script as it is now. */
export function read(base: string, mine: string, theirs: string): Reading {
  const h = hold(base, mine, theirs);
  if (h.P.fresh) {
    const T = h.P.T.units, parts = T.filter((u) => u.item?.kind === "part").map((u) => u.item!.label), sizes = T.filter((u) => /\b(param|count)\s*\(/.test(u.text)).length;
    const same = same_(h.M, h.P.T), goals = T.filter((u) => u.key.startsWith("goal ")).map((u) => `New goal: ${goalText(u)}`);
    const lines = [parts.length ? `${parts.length === 1 ? "Part" : `${parts.length} parts`}: ${parts.slice(0, 6).join(", ")}${parts.length > 6 ? " and more" : ""}` : "", sizes ? `${sizes} ${sizes === 1 ? "size" : "sizes"} to adjust` : "", h.P.B.units.length && !same_(h.M, h.P.B) ? "What you changed since is not in it. Undo brings it back." : ""].filter(Boolean);
    return { fresh: true, changes: [{ id: ALL, title: h.M.units.length ? "A new model in place of this one" : "A new model", how: "change", lines, values: [], goals, state: same ? "there" : "open", yours: null, theirs: null }] };
  }
  return { fresh: false, changes: h.P.groups.map((g) => describe(h, g)) };
}
const same_ = (a: Parsed, b: Parsed) => a.units.length === b.units.length && a.units.every((u, i) => u.norm === b.units[i].norm);
/** Nothing but spacing and comments sets them apart. */
export const same = (a: string, b: string) => a === b || same_(parse(a), parse(b));

/** The script with the chosen changes in it. What the person changed too is only taken with `force`. */
export function take(base: string, mine: string, theirs: string, ids: string[], o: Taking = {}): string {
  const h = hold(base, mine, theirs);
  if (h.P.fresh) return ids.includes(ALL) ? theirs : mine;
  const chosen = h.P.groups.filter((g) => ids.includes(describe(h, g).id) && (o.force || fates(h, g) === "open"));
  return chosen.length ? put(h, chosen, o) : mine;
}

/** All that does not get in the person's way, and what was left because it does. */
export function merge(base: string, mine: string, theirs: string): { src: string; left: string[] } {
  const r = read(base, mine, theirs), open_ = r.changes.filter((c) => c.state === "open").map((c) => c.id);
  // Another model altogether never takes the place of one the person has worked on since.
  if (r.fresh && !same(base, mine)) return { src: mine, left: open_ };
  return { src: open_.length ? take(base, mine, theirs, open_) : mine, left: r.changes.filter((c) => c.state === "clash").map((c) => c.id) };
}

/** Why a value cannot be used, or null when it can. */
export function wrong(v: Value, n: number): string | null {
  if (!Number.isFinite(n)) return "Type a number.";
  if (v.whole && !Number.isInteger(n) && v.max !== null) return "This one is a whole number.";
  if (v.min !== null && n < v.min) return `At least ${plain(v.min)}.`;
  if (v.max !== null && n > v.max) return `At most ${plain(v.max)}.`;
  return null;
}
export { cap as capital };

// ---- What becomes of a suggestion ----

/** What the person chose in a suggestion so far. */
export type Picked = { skip: string[]; /** Take the agent's here, over the person's own. */ force: string[]; tune: Record<string, number> };
export const NOTHING: Picked = { skip: [], force: [], tune: {} };

/** Whether a suggestion is about the document that is open. */
export const belongs = (o: Offer, doc: string, script: string) => (!!o.doc && o.doc === doc) || same(o.base, script);

/** The script with what the person chose of it. */
export function chosen(o: Offer, mine: string, r: Reading, p: Picked): string {
  const free = r.changes.filter((c) => c.state === "open" && !p.skip.includes(c.id)).map((c) => c.id);
  const over = r.changes.filter((c) => c.state === "clash" && p.force.includes(c.id)).map((c) => c.id);
  const src = free.length ? take(o.base, mine, o.script, free, { tune: p.tune }) : mine;
  return over.length ? take(o.base, src, o.script, over, { tune: p.tune, force: true }) : src;
}

/** In "Do it": the agent's next version put into the script. `last` is its version before, once one went in. */
export const follow = (o: Offer, last: string | null, mine: string) => merge(last ?? o.base, mine, o.script);

/** What was kept, for the chat and for the agent to know. */
export function kept(r: Reading, p: Picked): string {
  const could = r.changes.filter((c) => c.state !== "there"), took = (c: Change) => (c.state === "open" ? !p.skip.includes(c.id) : p.force.includes(c.id));
  const out = could.filter((c) => !took(c)), values = could.filter(took).flatMap((c) => c.values).filter((v) => p.tune[v.id] !== undefined && p.tune[v.id] !== v.to);
  const more = values.map((v) => `${low(v.label)} ${plain(p.tune[v.id])} instead of ${plain(v.to)}`);
  return `Kept ${out.length ? `${could.length - out.length} of ${could.length} suggested changes` : "the suggestion"}${more.length ? `, with ${more.join(", ")}` : ""}.${out.length ? ` Left out: ${out.map((c) => low(c.title)).join("; ")}.` : ""}`;
}

/** What would go in as chosen, whether a value typed for it cannot be used, and what the button for it says. */
export function taking(r: Reading | null, p: Picked): { taken: Change[]; bad: boolean; keeping: string } {
  const all = r?.changes.filter((c) => c.state !== "there") ?? [], taken = all.filter((c) => (c.state === "open" ? !p.skip.includes(c.id) : p.force.includes(c.id)));
  return {
    taken, bad: taken.some((c) => c.values.some((v) => wrong(v, p.tune[v.id] ?? v.to))),
    keeping: r?.fresh ? "Use it" : !taken.length || all.length === 1 ? "Keep" : taken.length === all.length ? "Keep all" : `Keep ${taken.length}`,
  };
}

/** Which new model has come on show: `was` for as long as it is the same one, whatever the person does meanwhile. */
export const arrives = (was: string | null, key: string | null, fits: boolean, idle: () => boolean) => (key !== null && (was === key || (fits && idle())) ? key : null);
