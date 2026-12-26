/**
 * Changes to a part, written into the script as text. The script stays the one
 * source of truth: every control in the view ends up here, and the edit goes
 * through the usual build, so undo and the agent keep working.
 */

export type V3 = [number, number, number];
/** One top-level statement: where it is, and whether a semicolon closes it. */
export type Stmt = { start: number; end: number; text: string; semi: boolean };
/** Where a part of the model is made in the script. */
export type Target =
  | { kind: "part"; stmt: Stmt; name: string; expr: string; color: string | null }
  | { kind: "final"; stmt: Stmt; expr: string }
  /** Made in a loop or a function: changed after the fact, with `redo(…)` at the end of the script. */
  | { kind: "late"; stmt: Stmt | null; name: string; nth: number; expr: string; color: string | null }
  /** Still being made, in a model that is rolled back: the variable `name`, changed by a step of its own. */
  | { kind: "var"; stmt: Stmt; name: string; expr: string };
export type Found = { ok: true; target: Target } | { ok: false; why: string };

const OPS = "+-*/%&|^<>=!?,";

/** Skips a comment or a string at `i`; returns where it ends, or -1 when there is none. */
export function skip(s: string, i: number): number {
  const c = s[i];
  if (c === "/" && s[i + 1] === "/") { const n = s.indexOf("\n", i); return n < 0 ? s.length : n; }
  if (c === "/" && s[i + 1] === "*") { const n = s.indexOf("*/", i + 2); return n < 0 ? s.length : n + 2; }
  if (c === '"' || c === "`" || c === "'") {
    for (let j = i + 1; j < s.length; j++) {
      if (s[j] === "\\") j++;
      else if (s[j] === c) return j + 1;
    }
    return s.length;
  }
  return -1;
}

/** The next character that is not space or comment, from `i`. */
function next(s: string, i: number): number {
  while (i < s.length) {
    if (/\s/.test(s[i])) { i++; continue; }
    const e = s[i] === "/" && (s[i + 1] === "/" || s[i + 1] === "*") ? skip(s, i) : -1;
    if (e < 0) return i;
    i = e;
  }
  return i;
}

/** The script's top-level statements, in order. */
export function statements(src: string): Stmt[] {
  const out: Stmt[] = [];
  let depth = 0, start = next(src, 0);
  const close = (end: number, semi: boolean) => {
    out.push({ start, end, text: src.slice(start, end), semi });
    start = next(src, end);
    return start;
  };
  for (let i = start; i < src.length; i++) {
    const e = skip(src, i);
    if (e >= 0) { i = e - 1; continue; }
    const c = src[i];
    if (c === "(" || c === "[" || c === "{") depth++;
    else if (c === ")" || c === "]") depth--;
    else if (c === "}") {
      depth--;
      if (depth === 0) {
        // A block ends a statement unless the expression goes on after it.
        const n = next(src, i + 1), w = src.slice(n, n + 4);
        if (n < src.length && !(w === "else" || src[n] === "." || src[n] === ";" || src[n] === ")" || OPS.includes(src[n]))) i = close(i + 1, false) - 1;
      }
    } else if (c === ";" && depth === 0) i = close(i + 1, true) - 1;
  }
  const rest = src.slice(start).trimEnd();
  if (start < src.length && rest) out.push({ start, end: start + rest.length, text: rest, semi: false });
  return out;
}

/** Splits `a, b, c` at the commas that are not inside brackets or strings. */
function args(s: string): string[] {
  const out: string[] = [];
  let depth = 0, from = 0;
  for (let i = 0; i < s.length; i++) {
    const e = skip(s, i);
    if (e >= 0) { i = e - 1; continue; }
    const c = s[i];
    if ("([{".includes(c)) depth++;
    else if (")]}".includes(c)) depth--;
    else if (c === "," && depth === 0) { out.push(s.slice(from, i).trim()); from = i + 1; }
  }
  out.push(s.slice(from).trim());
  return out;
}

/** The matching closing bracket for the one at `open`. */
export function shut(s: string, open: number): number {
  let depth = 0;
  for (let i = open; i < s.length; i++) {
    const e = skip(s, i);
    if (e >= 0) { i = e - 1; continue; }
    if ("([{".includes(s[i])) depth++;
    else if (")]}".includes(s[i]) && --depth === 0) return i;
  }
  return -1;
}

const literal = (a: string) => (/^"[^"\\]*"$/.test(a) ? a.slice(1, -1) : null);

/** `part("name", solid, "#colour")` taken apart, or null for any other statement. */
export function partCall(st: Stmt): { name: string | null; expr: string; color: string | null } | null {
  const t = st.text.replace(/;\s*$/, "").trim(), m = t.match(/^part\s*\(/);
  if (!m) return null;
  const open = m[0].length - 1, end = shut(t, open);
  if (end !== t.length - 1) return null;
  const a = args(t.slice(open + 1, end));
  if (a.length < 2 || a.length > 3) return null;
  return { name: literal(a[0]), expr: a[1], color: a[2] === undefined ? null : literal(a[2]) };
}

/** `redo("name", 2, solid, "#colour")` taken apart. */
function redoCall(st: Stmt): { name: string | null; nth: number; expr: string; color: string | null } | null {
  const t = st.text.replace(/;\s*$/, "").trim(), m = t.match(/^redo\s*\(/);
  if (!m || shut(t, m[0].length - 1) !== t.length - 1) return null;
  const a = args(t.slice(m[0].length, -1)), n = /^\d+$/.test(a[1] ?? "") ? +a.splice(1, 1)[0] : 1;
  return a.length < 2 || a.length > 3 ? null : { name: literal(a[0]), nth: n, expr: a[1], color: a[2] === undefined ? null : literal(a[2]) };
}

const KEYWORDS = /^(let|const|fn|if|for|while|loop|do|return|import|export|print|part|redo|drop_part|rename_part|switch)\b/;
/** The last statement, when it is the bare expression that makes the model. */
function finalExpr(list: Stmt[]): Stmt | null {
  const last = list.at(-1);
  return last && !last.semi && !KEYWORDS.test(last.text) && !/^\/\//.test(last.text) ? last : null;
}

/** Ends the name of something unfinished in a rolled-back model; the core writes it. */
export const UNDONE = "…";
/** Finds where part number `i` of the built model is made. */
export function locate(src: string, names: string[], i: number): Found {
  const list = statements(src), name = names[i];
  if (name === undefined) return { ok: false, why: "There is no such part." };
  if (name.endsWith(UNDONE)) {
    const v = name.slice(0, -1), last = list.at(-1), m = last?.semi ? last.text.match(new RegExp(`^(?:let\\s+)?${v}\\s*=(?!=)\\s*`)) : null;
    if (names.filter((n) => n === name).length > 1) return { ok: false, why: `This is one of several in "${v}". Change the step that makes them, or roll forward first.` };
    const end = src.length;
    return { ok: true, target: m ? { kind: "var", stmt: last!, name: v, expr: last!.text.slice(m[0].length).replace(/\s*;$/, "") } : { kind: "var", stmt: { start: end, end, text: "", semi: true }, name: v, expr: v } };
  }
  const calls = list.map((s) => ({ s, p: partCall(s) })).filter((x) => x.p && x.p.name === name);
  const same = names.map((n, j) => [n, j] as const).filter(([n]) => n === name).map(([, j]) => j);
  const k = same.indexOf(i);
  if (calls.length && calls.length === same.length) {
    const { s, p } = calls[k];
    return { ok: true, target: { kind: "part", stmt: s, name, expr: p!.expr, color: p!.color } };
  }
  const fin = finalExpr(list);
  if (!calls.length && fin && i === names.length - 1 && (name === "Model" || name === "Result")) return { ok: true, target: { kind: "final", stmt: fin, expr: fin.text } };
  const nth = k + 1, last = list.findLastIndex((s) => /^(drop_part|rename_part)\b/.test(s.text));
  // The change already there is changed further, unless the counting shifted since.
  const old = list.findLastIndex((s, j) => { const a = j > last ? redoCall(s) : null; return a?.name === name && a.nth === nth; });
  if (old >= 0) { const a = redoCall(list[old])!; return { ok: true, target: { kind: "late", stmt: list[old], name, nth, expr: a.expr, color: a.color } }; }
  return { ok: true, target: { kind: "late", stmt: null, name, nth, expr: `made(${quote(name)}, ${nth})`, color: null } };
}

// ---- Numbers and expressions ----

/** A number as a person would write it: 12, 12.5, -0.375. */
export function num(n: number): string {
  const r = Math.round(n * 1000) / 1000;
  return Object.is(r, -0) ? "0" : String(r);
}
const list3 = (v: V3) => v.map(num).join(", ");

/** True when nothing outside brackets would bind looser than a method call. */
export function isChain(e: string): boolean {
  const t = e.trim();
  let depth = 0;
  for (let i = 0; i < t.length; i++) {
    const x = skip(t, i);
    if (x >= 0) { i = x - 1; continue; }
    const c = t[i];
    if ("([{".includes(c)) depth++;
    else if (")]}".includes(c)) depth--;
    else if (depth === 0 && (OPS.includes(c) || /\s/.test(c)) && !(c === "-" && i === 0 && /^-\d/.test(t))) return false;
  }
  return !/^(if|switch|fn)\b/.test(t);
}
const wrap = (e: string) => (isChain(e) ? e.trim() : `(${e.trim()})`);

const NUM = String.raw`(-?\d+(?:\.\d+)?)`;
const tail = (f: string, n: number) => new RegExp(String.raw`\.${f}\(\s*${Array(n).fill(NUM).join(String.raw`\s*,\s*`)}\s*\)\s*$`);

/** `x.move(1, 2, 3)` as `x` and [1, 2, 3], when the move is the whole expression's last step. */
export function placed(expr: string): { base: string; at: V3 } | null {
  const m = expr.trim().match(tail("move", 3));
  if (!m) return null;
  const base = expr.trim().slice(0, m.index).trim();
  return isChain(base) ? { base, at: [+m[1], +m[2], +m[3]] } : null;
}
const at = (base: string, v: V3) => (v.every((n) => Math.abs(n) < 5e-4) ? base : `${base}.move(${list3(v)})`);

/** Where a part turns and grows from: its last move, else the middle of its box. */
export function pivot(t: Target, middle: V3): V3 {
  return placed(t.expr)?.at ?? middle;
}

export function moved(expr: string, d: V3): string {
  const p = placed(expr);
  return p ? at(p.base, [p.at[0] + d[0], p.at[1] + d[1], p.at[2] + d[2]]) : at(wrap(expr), d);
}

/** Applies `step` (".rotate(…)", ".scale(…)") around the pivot, keeping the last move last. */
function around(expr: string, step: (base: string) => string, middle: V3): string {
  const p = placed(expr);
  if (p) return at(step(p.base), p.at);
  const c = middle, back: V3 = [-c[0], -c[1], -c[2]];
  return at(step(at(wrap(expr), back)), c);
}

export function turned(expr: string, r: V3, middle: V3): string {
  return around(expr, (base) => {
    // One axis at a time adds up, so a turn after a turn stays one step.
    const m = base.match(tail("rotate", 3)), axis = r.findIndex((n) => Math.abs(n) > 1e-9);
    if (m && r.filter((n) => Math.abs(n) > 1e-9).length === 1) {
      const old: V3 = [+m[1], +m[2], +m[3]];
      if (old.every((n, i) => i === axis || n === 0)) {
        const sum = old.map((n, i) => (i === axis ? (((n + r[i]) % 360) + 540) % 360 - 180 : 0)) as V3;
        const rest = base.slice(0, m.index);
        return sum.every((n) => n === 0) ? rest : `${rest}.rotate(${list3(sum)})`;
      }
    }
    return `${base}.rotate(${list3(r)})`;
  }, middle);
}

export function scaled(expr: string, k: number | V3, middle: V3): string {
  return around(expr, (base) => {
    const m = base.match(tail("scale", 1));
    if (typeof k === "number" && m) {
      const n = +m[1] * k, rest = base.slice(0, m.index);
      return Math.abs(n - 1) < 5e-4 ? rest : `${rest}.scale(${num(n)})`;
    }
    return typeof k === "number" ? `${base}.scale(${num(k)})` : `${base}.scale(${list3(k)})`;
  }, middle);
}

/** Mirrored across the plane through the origin square to `axis`. */
export function mirrored(expr: string, axis: 0 | 1 | 2): string {
  const f = `.mirror_${"xyz"[axis]}()`, p = placed(expr);
  if (!p) return `${wrap(expr)}${f}`;
  const v = [...p.at] as V3;
  v[axis] = -v[axis];
  return at(`${p.base}${f}`, v);
}

/** Copies in a row (`n` along `step`), or `n` copies around the vertical axis. */
export function patterned(expr: string, how: { row: V3 } | { around: true }, n: number, /** A last value, such as the copies left out. */ more = ""): string {
  const count = Math.max(1, Math.min(2000, Math.round(n)));
  if ("around" in how) return `${wrap(expr)}.around(${count}${more})`;
  const p = placed(expr);
  return p ? at(`${p.base}.repeat(${count}, ${list3(how.row)}${more})`, p.at) : `${wrap(expr)}.repeat(${count}, ${list3(how.row)}${more})`;
}

// ---- Statements ----

const quote = (s: string) => `"${s.replace(/["\\\n\r]/g, "").trim()}"`;
const write = (name: string, expr: string, color: string | null) => `part(${quote(name)}, ${expr.trim()}${color ? `, ${quote(color)}` : ""});`;
const splice = (src: string, st: Stmt, text: string) => src.slice(0, st.start) + text + src.slice(st.end);

/** The target written back with a new expression, name or colour. */
export function rewrite(src: string, t: Target, change: { expr?: string; name?: string; color?: string | null }): string {
  const expr = change.expr ?? t.expr;
  if (t.kind === "var") {
    // Its name and colour come with a later step.
    if (change.expr === undefined) return src;
    return t.stmt.text ? splice(src, t.stmt, `${t.stmt.text.slice(0, t.stmt.text.indexOf("=") + 1)} ${expr.trim()};`) : append(src, `${t.name} = ${expr.trim()};`);
  }
  if (t.kind === "late") {
    const color = change.color !== undefined ? change.color : t.color;
    let out = src;
    if (change.expr !== undefined || change.color !== undefined) {
      const line = `redo(${quote(t.name)}, ${t.nth}, ${expr.trim()}${color ? `, ${quote(color)}` : ""});`;
      out = t.stmt ? splice(src, t.stmt, line) : append(src, line);
    }
    return change.name === undefined ? out : append(out, `rename_part(${quote(t.name)}, ${t.nth}, ${quote(change.name)});`);
  }
  if (t.kind === "final" && change.name === undefined && change.color === undefined) return splice(src, t.stmt, expr.trim());
  const name = change.name ?? (t.kind === "part" ? t.name : "model");
  const color = change.color !== undefined ? change.color : t.kind === "part" ? t.color : null;
  return splice(src, t.stmt, write(name, expr, color));
}

/** Takes the statement out, with the line it stood on when nothing else is there. */
export function remove(src: string, t: Target): string {
  if (t.kind === "late") return append(src, `drop_part(${quote(t.name)}, ${t.nth});`);
  if (t.kind === "var") return src;
  let a = t.stmt.start, b = t.stmt.end;
  const lineStart = src.lastIndexOf("\n", a - 1) + 1, rest = src.indexOf("\n", b);
  const lineEnd = rest < 0 ? src.length : rest;
  if (!src.slice(lineStart, a).trim() && !src.slice(b, lineEnd).trim()) { a = lineStart; b = Math.min(src.length, lineEnd + 1); }
  return src.slice(0, a) + src.slice(b);
}

/** A new last line, in front of a bare expression that makes the model. */
export function append(src: string, line: string): string {
  const fin = finalExpr(statements(src));
  return insert(src, fin ? fin.start : src.length, line);
}

/** A name not yet used by any part. */
export function fresh(base: string, taken: string[]): string {
  const low = new Set(taken.map((n) => n.toLowerCase()));
  if (!low.has(base.toLowerCase())) return base;
  for (let i = 2; ; i++) if (!low.has(`${base} ${i}`.toLowerCase())) return `${base} ${i}`;
}

/**
 * Makes room for a new part: a bare last expression that makes the model becomes
 * a named part first, so adding one does not rename it. Returns the script and
 * where new statements go.
 */
function room(src: string, names: string[]): { src: string; at: number } {
  const list = statements(src), fin = finalExpr(list);
  if (!fin) return { src, at: src.length };
  if (names.length && (names.at(-1) === "Model" || names.at(-1) === "Result")) {
    const text = write(names.length === 1 ? "model" : "result", fin.text, null);
    return { src: src.slice(0, fin.start) + text + src.slice(fin.end), at: fin.start + text.length };
  }
  // Something else comes last (not a solid): new parts go in front of it.
  return { src, at: fin.start };
}
function insert(src: string, where: number, line: string): string {
  const before = src.slice(0, where).replace(/[ \t]*$/, ""), after = src.slice(where);
  const lead = !before || before.endsWith("\n") ? "" : "\n";
  return `${before}${lead}${line}\n${after.replace(/^\n/, "")}`;
}

/** A copy of the part right after it, under a new name. */
export function duplicate(src: string, names: string[], i: number, expr: (e: string) => string, name?: string): string | null {
  const f = locate(src, names, i);
  if (!f.ok) return null;
  const t = f.target, label = name ?? fresh(`${t.kind === "final" ? "model" : t.name} copy`, names);
  if (t.kind === "final") {
    const r = room(src, names);
    return insert(r.src, r.at, write(label, expr(t.expr), null));
  }
  if (t.kind === "var") return append(src, write(label.replace(UNDONE, ""), expr(t.name), null));
  if (t.kind === "late") return append(src, write(label, expr(`made(${quote(t.name)}, ${t.nth})`), t.color));
  return insert(src, t.stmt.end, write(label, expr(t.expr), t.color));
}

const COLORS = ["#7aa2d6", "#e9a15f", "#8fc79a", "#d78fb8", "#d9c46e", "#9a8fe0"];
/** A new part at the end of the script. */
export function addPart(src: string, names: string[], base: string, solid: string): { src: string; name: string } {
  const name = fresh(base, names), r = room(src, names);
  return { src: insert(r.src, r.at, write(name, solid, COLORS[names.length % COLORS.length])), name };
}
/** Several lines with parts of their own at the end; what made the model before stays a part. */
export function addLines(src: string, names: string[], lines: string): string {
  const r = room(src, names);
  return insert(r.src, r.at, `\n${lines.trim()}`);
}
/** Where a new part goes on its own: on the bed in front of what is there, on the side the camera starts from. */
export const beside = (lo: V3 | null, hi: V3 | null, deep: number): V3 => (lo && hi ? [Math.round((lo[0] + hi[0]) / 2), Math.floor(lo[1] - 8 - deep / 2), 0] : [0, 0, 0]);
export const placedAt = (solid: string, v: V3) => at(solid, v);
export { list3, wrap };

export type Combine = "join" | "cut" | "overlap";
/**
 * Joins, cuts or keeps the overlap of parts. The first keeps its name and colour;
 * the result stands where the last of them was made, so every name it uses exists.
 */
export function combine(src: string, names: string[], picks: number[], how: Combine): { src: string } | { why: string } {
  if (picks.length < 2) return { why: "Choose two or more parts first." };
  const found = picks.map((i) => locate(src, names, i));
  const bad = found.find((f) => !f.ok);
  if (bad && !bad.ok) return { why: bad.why };
  const ts = found.map((f) => (f as { target: Target }).target);
  if (ts.some((t) => t.kind === "var")) return { why: "Some of these are still being made. Roll forward to combine finished parts, or join them in the script." };
  if (ts.some((t) => t.kind === "late")) {
    // Some are only there once their loop has run, so this happens after it.
    const sign = { join: " + ", cut: " - ", overlap: " & " }[how];
    const ref = (t: Target) => { const n = t.kind === "final" ? "" : t.name, same = names.flatMap((x, j) => (x === n ? [j] : [])); return `${quote(n)}, ${same.indexOf(picks[ts.indexOf(t)]) + 1}`; };
    if (ts.some((t) => t.kind === "final")) return { why: "Give the model a name first (Rename), then combine them." };
    let out = append(src, `redo(${ref(ts[0])}, ${ts.map((t) => `made(${ref(t)})`).join(sign)});`);
    // From the last one back, so the numbers of the others still hold.
    for (const t of ts.slice(1).sort((a, b) => picks[ts.indexOf(b)] - picks[ts.indexOf(a)])) out = append(out, `drop_part(${ref(t)});`);
    return { src: out };
  }
  const op = { join: " + ", cut: " - ", overlap: " & " }[how];
  const expr = ts.map((t) => wrap(t.expr)).join(op);
  const first = ts[0], last = [...ts].sort((a, b) => b.stmt!.start - a.stmt!.start)[0] as Extract<Target, { kind: "part" | "final" }>;
  const name = first.kind === "part" ? first.name : "model", color = first.kind === "part" ? first.color : null;
  // Out from the end, so earlier places stay where they were.
  let out = src;
  for (const t of [...ts].sort((a, b) => b.stmt!.start - a.stmt!.start) as Extract<Target, { kind: "part" | "final" }>[]) {
    out = t === last ? splice(out, t.stmt, last.kind === "final" && first.kind === "final" ? expr : write(name, expr, color)) : remove(out, t);
  }
  return { src: out };
}
