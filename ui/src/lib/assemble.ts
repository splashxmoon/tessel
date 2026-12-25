/**
 * Putting parts together, as edits of the script: the mates that two picked
 * places could mean, things from the catalogue with their mates and holes,
 * where a drag left a part, subassemblies, and parts lists.
 */
import * as E from "./edits.ts";
import { stepAt, steps, suppress } from "./history.ts";
import { insert } from "./insert.ts";
import { circle, dot, type Spot, type V3 } from "./spots.ts";

// ---- Which mate ----

export type Offer = {
  id: string; label: string; kind: string;
  /** What has to be typed with it. */
  value?: "d" | "a";
  /** Whether the part could as well go in the other way round. */
  flips: boolean;
};
const FLAT: Offer[] = [
  { id: "coincident", label: "Face to face", kind: "coincident", flips: false }, { id: "flush", label: "Level", kind: "flush", flips: false },
  { id: "distance", label: "Apart", kind: "distance", value: "d", flips: true }, { id: "angle", label: "At an angle", kind: "angle", value: "a", flips: false },
  { id: "parallel", label: "Parallel", kind: "parallel", flips: true }, { id: "perpendicular", label: "Square", kind: "perpendicular", flips: true },
];
const by = (id: string, label?: string) => { const o = FLAT.find((x) => x.id === id)!; return label ? { ...o, label } : o; };
const ROUND: Offer = { id: "concentric", label: "On one axis", kind: "concentric", flips: true }, TOUCH: Offer = { id: "tangent", label: "Touching", kind: "tangent", flips: true };
const SEAT: Offer = { id: "seated", label: "Centred in the mouth", kind: "seated", flips: true }, LINE: Offer = { id: "inline", label: "Along one line", kind: "inline", flips: true };

/** A round rim: its middle and the way it faces. */
const rim = (s: Spot) => { const c = s.kind === "edge" ? circle(s.pts) : null; return c?.whole ? c : null; };
/** The mates two places could mean, the likely one first. `set` when the part is mated already and looks the same way as the other. */
export function offers(a: Spot, b: Spot, set = false): Offer[] {
  const ra = rim(a), rb = rim(b);
  if (a.kind === "edge" || b.kind === "edge") {
    if (ra && rb) return [SEAT];
    if (ra || rb) { const o = ra ? b : a; return o.kind === "face" && o.flat ? [{ ...SEAT, label: "Centred there" }] : []; }
    // A straight edge goes along another, or along the axis of something round.
    return [a, b].every((s) => s.kind === "edge" ? !circle(s.pts) : !s.flat) ? [LINE] : [];
  }
  if (a.flat && b.flat) return set ? [by("flush"), by("coincident"), ...FLAT.slice(2)] : FLAT;
  if (!a.flat && !b.flat) return [ROUND, TOUCH, by("distance", "Axes apart"), by("parallel"), by("angle")];
  return [TOUCH, by("distance", "Axis from the face"), by("perpendicular", "Square to the face"), by("parallel")];
}
/** Whether a part is brought over by a mate already. */
export const mated = (src: string, part: string) => steps(src).some((s) => s.kind === "mate" && !s.off && [...s.text.matchAll(/"([^"]*)"/g)][1]?.[1] === part);
const pt = (p: V3) => `[${E.list3(p.map((v) => +v.toFixed(4)) as V3)}]`, dir = (n: V3) => `[${n.map((v) => E.num(+v.toFixed(6) + 0)).join(", ")}]`;
/** The place and the way a mate takes from what was clicked. `out` is where a rim looks, away from its part. */
export function place(s: Spot, out: V3 = s.n): [V3, V3] {
  const c = rim(s);
  return c ? [c.mid, dot(c.axis, out) < 0 ? (c.axis.map((v) => -v) as V3) : c.axis] : [s.p, s.n];
}
/** What a mated part can still do, in a line. */
export function left(free: { part: string; still: boolean; left: number; ways: string[] }[], part: string): string {
  const f = free.find((x) => x.part === part);
  return !f ? "" : f.still ? `${part} stands still` : f.left ? `${part} still ${f.ways.join(", ")}` : `${part} is held fast`;
}
const q = (s: string) => JSON.stringify(s);
export function mate(kind: string, a: string, at: [V3, V3], b: string, to: [V3, V3], value?: number, flipped = false): string {
  return `mate(${q(kind)}, ${q(a)}, ${pt(at[0])}, ${dir(at[1])}, ${q(b)}, ${pt(to[0])}, ${dir(to[1])}${value === undefined ? "" : `, ${E.num(value)}`}${flipped ? ', "flipped"' : ""});`;
}

// ---- From the catalogue ----

export type Put = { family: string; size: string; name: string; on: number | null; on_item: number | null; q: V3; m: V3; flipped: boolean; rest: [V3, V3] | null };
export type Cut = { part: number; p: V3; n: V3; d: number; depth: number; inner: number };
export type Fit = { put: Put[]; cut: Cut[]; found: string; hows: string[]; washer: boolean; can_washer: boolean; notes: string[]; alike: { p: V3; n: V3 }[] };
const COLOUR = "#b9bdc6";

/** Parts of the catalogue, each mated to where it goes, with the holes they need. */
export function put(src: string, names: string[], fits: Fit[], holes: boolean): { src: string; parts: string[] } | { why: string } {
  // A bare last line that makes the model becomes a part with a name first.
  const bare = names.length === 1 ? E.locate(src, names, 0) : null, called = bare?.ok && bare.target.kind === "final" ? ["model"] : names;
  const taken = [...called], parts: string[] = [], lines: string[] = [];
  const twice = fits.flatMap((f) => f.put.map((p) => p.on)).find((i) => i !== null && names.filter((n) => n === names[i]).length > 1);
  if (twice !== undefined && twice !== null) return { why: `Two parts are called "${names[twice]}". Rename one first, so that the mate knows which it means.` };
  for (const f of fits) {
    const own: string[] = [];
    for (const p of f.put) {
      const name = E.fresh(p.name.replace(/["\\]/g, ""), taken), to = p.on_item !== null ? own[p.on_item] : called[p.on!];
      taken.push(name); own.push(name); parts.push(name);
      lines.push(`part(${q(name)}, stock(${q(p.family)}, ${q(p.size)}), ${q(COLOUR)});`);
      if (to !== undefined) lines.push(mate("seated", name, [[0, 0, 0], [0, 0, 1]], to, [p.q, p.m], undefined, p.flipped));
      if (p.rest) lines.push(rest({ part: name, at: p.rest[0], turn: p.rest[1] }));
    }
  }
  let out = src;
  if (holes) {
    for (const c of fits.flatMap((f) => f.cut)) {
      const t = E.locate(out, names, c.part);
      if (!t.ok) return { why: t.why };
      const deep = c.depth > 0 ? `, ${E.num(+c.depth.toFixed(3))}` : "", cut = c.inner > 0 ? `.groove(${pt(c.p)}, ${dir(c.n)}, ${E.num(+c.inner.toFixed(3))}, ${E.num(+c.d.toFixed(3))}, ${E.num(+c.depth.toFixed(3))})` : `.hole(${pt(c.p)}, ${dir(c.n)}, ${E.num(+c.d.toFixed(3))}${deep})`;
      out = E.rewrite(out, t.target, { expr: `${E.wrap(t.target.expr)}${cut}` });
    }
  }
  const first = E.addPart(out, names, "\u0001", "0"), line = first.src.split("\n").find((l) => l.includes("\u0001"))!;
  return { src: first.src.replace(line, () => lines.join("\n")), parts };
}
/** Another size of a part from the catalogue, written where it is made. */
export function resize(src: string, names: string[], i: number, size: string): string | null {
  const t = E.locate(src, names, i);
  if (!t.ok) return null;
  const e = t.target.expr.replace(/(\bstock\s*\(\s*"[^"]*"\s*,\s*)"[^"]*"/, (_, a) => `${a}${q(size)}`);
  return e === t.target.expr ? null : E.rewrite(src, t.target, { expr: e });
}

// ---- Where a drag left a part ----

export type Stood = { part: string; at: V3; turn: V3 };
const rest = (s: Stood) => `rests_at(${q(s.part)}, [${E.list3(s.at)}], [${E.list3(s.turn)}]);`;
const word = (text: string) => text.match(/^\w+\s*\(\s*("(?:[^"\\]|\\.)*")/)?.[1];
/** One line for each part, in place of what was said about it before. */
function say(src: string, fn: string, part: string, line: string | null): string {
  const old = E.statements(src).findLast((s) => new RegExp(`^${fn}\\s*\\(`).test(s.text) && word(s.text) === q(part));
  if (!old) return line ? E.append(src, line) : src;
  return src.slice(0, old.start) + (line ?? "") + (line ? src.slice(old.end) : src.slice(old.end).replace(/^[ \t]*\n/, ""));
}
/** The places its mates speak of go along when a part's own line is moved, turned or scaled. Places that are not plain numbers stay. */
export function carried(src: string, part: string, p: (v: V3) => V3, n: (v: V3) => V3 = (v) => v): string {
  const num = "\\s*(-?[\\d.]+)\\s*", three = `\\[${num},${num},${num}\\]`, side = new RegExp(`(${q(part).replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*,\\s*)${three}(\\s*,\\s*)${three}`, "g");
  for (const s of E.statements(src).filter((x) => /^mate\s*\(/.test(x.text)).reverse())
    src = src.slice(0, s.start) + s.text.replace(side, (_, a, x, y, z, b, i, j, k) => `${a}[${E.list3(p([+x, +y, +z]))}]${b}[${E.list3(n([+i, +j, +k]))}]`) + src.slice(s.start + s.text.length);
  return src;
}
/** As rotate() turns: about x, then y, then z, in degrees. */
export function spun(v: V3, r: V3): V3 {
  let o = v;
  r.forEach((d, i) => { const a = (d * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a), j = (i + 1) % 3, k = (i + 2) % 3, w = [...o] as V3; w[j] = o[j] * c - o[k] * s; w[k] = o[j] * s + o[k] * c; o = w; });
  return o;
}
export const rested = (src: string, l: Stood[]) => l.reduce((s, x) => say(s, "rests_at", x.part, rest(x)), src);
export const remark = (src: string, part: string, text: string) => say(src, "remark", part, text.trim() ? `remark(${q(part)}, ${q(text.trim())});` : null);
export const bought = (src: string, part: string, what: string) => say(src, "bought", part, what.trim() ? `bought(${q(part)}, ${q(what.trim())});` : null);
/** Leaves out the step on a line of the script; what needs it goes along. */
export function leaveOut(src: string, line: number): { src: string } | { why: string } { const i = stepAt(src, line); return i < 0 ? { why: "That mate is not a step of its own: change it in the script." } : suppress(src, i); }
/** The mates on some lines, as a person knows them. */
export function named(src: string, lines: number[]) { const l = steps(src); return lines.flatMap((n) => { const s = l.find((x) => x.kind === "mate" && !x.off && x.line === n) ?? l[stepAt(src, n)]; return s ? [{ line: n, label: s.label, about: s.about }] : []; }); }

// ---- Subassemblies ----

export type Group = { name: string; parts: string[] };
/** The parts in a group, those of the groups in it too. */
export function members(groups: Group[], name: string, seen: string[] = []): string[] {
  const g = groups.find((x) => x.name === name);
  return !g ? [name] : seen.includes(name) ? [] : g.parts.flatMap((p) => members(groups, p, [...seen, name]));
}
export function group(src: string, name: string, parts: string[]): string { return E.append(src, `assembly(${q(name)}, [${parts.map(q).join(", ")}]);`); }
export function ungroup(src: string, name: string): string {
  let out = src;
  for (const s of E.statements(src).filter((x) => /^assembly\s*\(/.test(x.text)).reverse()) {
    if (word(s.text) === q(name)) out = out.slice(0, s.start) + out.slice(s.end).replace(/^[ \t]*\n/, "");
    // Where it was a part of another group, its own parts take its place.
    else { const inner = E.statements(src).find((x) => /^assembly\s*\(/.test(x.text) && word(x.text) === q(name))?.text.match(/\[([\s\S]*)\]/)?.[1]; if (inner && s.text.includes(q(name))) out = out.slice(0, s.start) + s.text.replace(q(name), () => inner.trim()) + out.slice(s.end); }
  }
  return out;
}

/** The proposed order, written down to be changed. */
export function ordered(src: string, names: string[], list: { parts: number[]; say: string }[]): string {
  return list.reduce((s, x) => E.append(s, `build_step([${[...new Set(x.parts.map((i) => names[i]))].map(q).join(", ")}], ${q(x.say)});`), src);
}

// ---- One part many times ----

/** The same part again, not a copy of how it is made: it changes when the first does. */
export function again(src: string, names: string[], i: number, d: V3, n = 1): { src: string; parts: string[] } | { why: string } {
  const t = E.locate(src, names, i);
  if (!t.ok) return { why: t.why };
  const base = names[i], nth = names.slice(0, i + 1).filter((x) => x === base).length, taken = [...names], parts: string[] = [];
  if (t.target.kind === "final") return { why: "Give the model a name first: rename it, then use it again." };
  let out = src;
  for (let k = 1; k <= n; k++) {
    const name = E.fresh(base.replace(/ \d+$/, ""), taken);
    taken.push(name); parts.push(name);
    out = E.append(out, `part(${q(name)}, made(${q(base)}${nth > 1 ? `, ${nth}` : ""})${E.moved("", d.map((v) => v * k) as V3)}${t.target.kind === "part" && t.target.color ? `, ${t.target.color.startsWith('"') ? t.target.color : q(t.target.color)}` : ""});`);
  }
  return { src: out, parts };
}

// ---- Parts from other files ----

export type Link = { called: string; path: string; mark: string; at: V3; base: string; start: number; end: number };
/** A short mark of a text, to see that it changed. */
export function markOf(s: string): string { let h = 5381; for (let i = 0; i < s.length; i++) h = ((h * 33) ^ s.charCodeAt(i)) >>> 0; return h.toString(36); }
export const from = (path: string, text: string, at: V3) => `// From: ${path} (${markOf(text)}) at ${at.map((v) => +v.toFixed(4) + 0).join(" ")}\n`;
/** The models in this one that say which file they came from. */
export function links(src: string): Link[] {
  return [...src.matchAll(/^\/\/ Inserted: (.*)\n\/\/ From: (.+) \((\w+)\) at (\S+) (\S+) (\S+)$/gm)].flatMap((m) => {
    const next = src.indexOf("\n// Inserted: ", m.index + 1), body = src.slice(m.index, next < 0 ? undefined : next), f = body.match(/^fn insert_(\w+)\(PI\) \{$/m);
    // The way it is written, the function ends at the first brace that starts a line.
    const end = f ? body.indexOf("\n}", f.index) : -1;
    return end < 0 ? [] : [{ called: m[1], path: m[2], mark: m[3], at: [+m[4], +m[5], +m[6]] as V3, base: f![1], start: m.index, end: m.index + end + 2 }];
  });
}
/** Takes in what changed in the file. Where the parts stand and what is mated to them stays. */
export function relink(src: string, names: string[], l: Link, text: string): { src: string; gone: string[] } | { why: string } {
  const old = src.slice(l.start, l.end), own = E.statements(old.slice(old.search(/^fn insert_/m)).replace(/^fn insert_\w+\(PI\) \{\n/, "").replace(/\n\}$/, "")).flatMap((s) => E.partCall(s)?.name ?? []);
  const r = insert("", names.filter((n) => !own.includes(n)), text, l.called, l.at, from(l.path, text, l.at), l.base);
  if ("why" in r) return r;
  const at = r.src.indexOf("// Inserted: "), end = r.src.indexOf("\n}", r.src.indexOf(`fn insert_${l.base}(PI) {`));
  const many = r.src.slice(end).includes(`\ninsert_${l.base}(PI);`);
  if (many !== own.length > 0) return { why: `${l.called} is ${many ? "several parts" : "one part"} now and was ${many ? "one" : "several"}. Take it out and insert it again.` };
  return { src: src.slice(0, l.start) + r.src.slice(at, end + 2) + src.slice(l.end), gone: many ? own.filter((n) => !r.parts.includes(n)) : [] };
}

// ---- The bill of materials ----

export type Row = { name: string; code: string; kind: "made" | "bought" | "stand-in"; count: number; material: string; grams: number | null; note: string; rough: string; parts: number[] };
export const KINDS = { made: "Made", bought: "Bought", "stand-in": "Not printed" } as const;
/** All of it in grams, and whether something is left out of the sum. */
export function weight(rows: Row[]): { grams: number; whole: boolean } { return { grams: rows.reduce((n, r) => n + (r.grams ?? 0) * r.count, 0), whole: rows.every((r) => r.grams !== null) }; }
export const mass = (g: number) => (g >= 1000 ? `${(g / 1000).toFixed(2)} kg` : g >= 100 ? `${g.toFixed(0)} g` : g >= 10 ? `${g.toFixed(1)} g` : `${g.toFixed(2)} g`);
/** For a spreadsheet. A cell never starts as a formula. */
export function csv(rows: Row[]): string {
  const cell = (v: string | number) => { const s = typeof v === "number" ? String(v) : /^[=+\-@\t\r]/.test(v) ? `'${v}` : v; return /[",\n\r]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s; };
  const g = (v: number | null) => (v === null ? "" : +v.toFixed(3));
  return [["Item", "Quantity", "Name", "Order as", "Made or bought", "Material", "Grams each", "Grams", "Note"], ...rows.map((r, i) => [i + 1, r.count, r.name, r.code, KINDS[r.kind], r.material, g(r.grams), g(r.grams === null ? null : r.grams * r.count), r.note])].map((l) => l.map(cell).join(",")).join("\r\n") + "\r\n";
}
