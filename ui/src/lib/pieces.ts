/**
 * The pieces of a design as they stand in its script: every solid that is
 * joined on, cut away, put in a list or given a name, wherever it is written.
 * The core is asked where each ended up, so a click leads back to its code.
 */
import { isChain, moved, scaled, statements, turned, type V3 } from "./edits.ts";

export type Span = { start: number; end: number };
export type Role = "add" | "cut" | "keep";
export type Mark = Span & {
  id: number;
  /** What a person would call it. */
  label: string;
  /** The variable it is the value of, if any. */
  name: string | null;
  /** How it goes into what is around it, and the sign that says so. */
  role: Role | null;
  op: Span | null;
  /** Where it sits: a value, a term of a sum, an item of a list, or an argument. */
  place: "value" | "term" | "item" | "arg" | "whole";
  /** Its whole statement, when it stands at the top level, not in a loop or a function. */
  stmt: Span;
  top: boolean;
  /** Inside a function, where outside names mean nothing. */
  fn: boolean;
  /** The variable a `+=` or `-=` changes with it. */
  into: string | null;
};
export type Arg = Span & { text: string };
export type Step = Span & { name: string; args: Arg[] };
export type Chain = { base: Span & { text: string; fn: string | null; args: Arg[] }; steps: Step[] };
/** Where a marked piece is in the model; `lin` turns directions in the script into the model's, then `at` moves them. */
export type Placed = { id: number; part: number; within: number | null; cut: boolean; min: V3; max: V3; volume: number; lin: [V3, V3, V3]; at: V3 };

export const NAMES: Record<string, string> = {
  box: "Box", import_part: "CAD part", rounded_box: "Rounded box", soft_box: "Soft box", cylinder: "Cylinder", cone: "Cone", tube: "Tube", sphere: "Sphere", torus: "Ring", wedge: "Wedge", pyramid: "Pyramid", spring: "Spring",
  screw_thread: "Thread", gyroid: "Lattice", hull: "Hull", union: "Group", loft: "Loft", circle: "Round bar", rect: "Bar", rounded_rect: "Bar", polygon: "Profile", svg: "Logo", text: "Text", gear: "Gear", naca: "Wing",
  sheet_metal: "Sheet metal", as_sheet: "Sheet metal", frame: "Frame",
};
/** What each function's numbers mean, for the fields. */
export const SIGNS: Record<string, string[]> = {
  box: ["Width", "Depth", "Height"], rounded_box: ["Width", "Depth", "Height", "Corners"], soft_box: ["Width", "Depth", "Height", "Edges"], cylinder: ["Radius", "Height"], cone: ["Bottom radius", "Top radius", "Height"],
  tube: ["Outer radius", "Inner radius", "Height"], sphere: ["Radius"], torus: ["Ring radius", "Tube radius"], wedge: ["Width", "Depth", "Height"], pyramid: ["Sides", "Radius", "Height"], spring: ["Coil radius", "Wire radius", "Pitch", "Turns"],
  screw_thread: ["Diameter", "Pitch", "Length"], gyroid: ["Width", "Depth", "Height", "Cell", "Wall"], circle: ["Radius"], rect: ["Width", "Height"], rounded_rect: ["Width", "Height", "Corners"], text: ["Words", "Size"], gear: ["Module", "Teeth"], naca: ["Profile", "Chord"], svg: ["Path", "Width"],
  ".move": ["X", "Y", "Z"], ".rotate": ["X", "Y", "Z"], ".scale": ["X", "Y", "Z"], ".extrude": ["Height", "Twist", "Top"], ".revolve": ["Angle"], ".offset": ["By"], ".fillet": ["Radius"], ".shell": ["Wall", "Open at", "Facing"], ".repeat": ["Copies", "X", "Y", "Z"], ".around": ["Copies"],
  ".round_edges": ["Edges", "Radius"], ".bevel_edges": ["Edges", "Size"], ".push_face": ["At", "Facing", "By"], ".hole": ["At", "Facing", "Diameter", "Depth"], ".counterbore": ["At", "Facing", "Diameter", "Depth", "Wide", "Wide depth"], ".countersink": ["At", "Facing", "Diameter", "Depth", "Wide"], ".keep_side": ["At", "Facing"],
  ".mirror": ["At", "Facing"], ".along": ["Path", "Copies", "Skip"], ".move_face": ["At", "Facing", "By"], ".draft": ["Faces", "Hinge", "Pull", "Angle"], ".rib": ["Line", "Way", "Thick"], ".screw_hole": ["At", "Facing", "Screw", "Kind", "Depth"], ".at": ["At", "Facing"],
  ".tapped": ["At", "Facing", "Thread", "Depth", "Cut"], ".thread_face": ["At", "Facing", "Thread", "Length", "Cut"], ".wrap": ["What", "At", "Facing", "Depth", "Turned"], ".delete_face": ["At", "Facing"], ".thicken_face": ["Faces", "Thick"], ".fill_holes": ["At", "Facing", "Diameter", "Every", "Clear of the rim", "Pattern", "Depth"], ".sweep": ["Path", "Settings"],
  mate: ["Mate", "Part", "At", "Facing", "To part", "At", "Facing", "Value"], bearing: ["Size"], ref_plane: ["Name", "At", "Facing"], ref_axis: ["Name", "At", "Along"],
  sheet_metal: ["Outline", "Thickness", "Settings"], as_sheet: ["Solid", "Settings"], frame: ["Profile", "Lines", "Settings"],
  ".flange": ["At", "Height", "Angle"], ".hem": ["At", "Length", "Kind", "Opening"], ".fold": ["From", "To", "Angle"], ".jog": ["From", "To", "Step", "Settings"], ".tab": ["At", "Width", "Sticks out"], ".tabs": ["At", "Tabs", "Width", "Sticks out"], ".slots_for": ["Part", "Gap"], ".folded": ["Folded"],
  ".bars": ["Profile", "Lines", "Settings"], ".joint": ["At", "Joint", "Runs on"], ".gusset": ["At", "Side", "Thickness"], ".caps": ["Thickness"], ".turned": ["At", "By"],
};
export const STEPS: Record<string, string> = {
  move: "Move", rotate: "Turn", scale: "Scale", mirror_x: "Mirror across X", mirror_y: "Mirror across Y", mirror_z: "Mirror across Z", shell: "Shell", on_bed: "Drop to the bed", repeat: "Pattern in a row", around: "Pattern around", extrude: "Extrude", revolve: "Spin", sweep: "Sweep", offset: "Offset", fillet: "Round corners",
  tapped: "Tapped hole", thread_face: "Thread", wrap: "On a face", delete_face: "Delete a face", thicken_face: "Thicken a face", fill_holes: "Fill with holes", at_each: "Copies at places", face_outline: "Outline of a face", section: "Section", shadow: "Shadow", split: "Split",
  round_edges: "Round edges", bevel_edges: "Bevel edges", push_face: "Press or pull", hole: "Hole", counterbore: "Counterbore", countersink: "Countersink", keep_side: "Slice", mirror: "Mirror", along: "Pattern along a path", move_face: "Move a face", draft: "Draft", rib: "Rib", screw_hole: "Screw hole", at: "Place", add: "Join", cut: "Cut", intersect: "Overlap",
  flange: "Flange", hem: "Hem", fold: "Bend", jog: "Jog", tab: "Tab", tabs: "Tabs", slots_for: "Slots for a part", unfolded: "Laid flat", folded: "Part folded",
  bars: "More bars", joint: "Joint", gusset: "Gusset", caps: "End caps", turned: "Turn a bar",
};
/** Calls that never give a solid, or whose own statement is not a piece. */
const NOT = new Set(["fill_face", "row", "ring", "ref_plane", "ref_axis", "mate", "configurations", "param", "count", "part", "not_printed", "check", "redo", "drop_part", "made", "print", "sin", "cos", "tan", "sind", "cosd", "tand", "min", "max", "abs", "sqrt", "floor", "ceil", "round", "atan", "atan2", "asin", "acos", "debug", "range"]);

const word = /[A-Za-z_]\w*/y;
const at = (re: RegExp, s: string, i: number) => { re.lastIndex = i; return re.exec(s)?.[0] ?? null; };

/** Past a comment or a string at `i`, else -1. */
function skip(s: string, i: number): number {
  const c = s[i];
  if (c === "/" && s[i + 1] === "/") { const n = s.indexOf("\n", i); return n < 0 ? s.length : n; }
  if (c === "/" && s[i + 1] === "*") { const n = s.indexOf("*/", i + 2); return n < 0 ? s.length : n + 2; }
  if (c === '"' || c === "`" || c === "'") { for (let j = i + 1; j < s.length; j++) { if (s[j] === "\\") j++; else if (s[j] === c) return j + 1; } return s.length; }
  return -1;
}
/** Without the space and comments at its ends. */
function trim(s: string, a: number, b: number): Span {
  for (;;) {
    while (a < b && /\s/.test(s[a])) a++;
    const e = s[a] === "/" ? skip(s, a) : -1;
    if (e < 0 || a >= b) break;
    a = Math.min(e, b);
  }
  // The end of the last thing that is neither.
  let end = a;
  for (let i = a; i < b; i++) { const e = skip(s, i); if (e >= 0) { if (s[i] !== "/") end = Math.min(e, b); i = e - 1; } else if (!/\s/.test(s[i])) end = i + 1; }
  return { start: a, end };
}
function shut(s: string, open: number, to: number): number {
  let depth = 0;
  for (let i = open; i < to; i++) {
    const e = skip(s, i);
    if (e >= 0) { i = e - 1; continue; }
    if ("([{".includes(s[i])) depth++;
    else if (")]}".includes(s[i]) && --depth === 0) return i;
  }
  return -1;
}
/** Splits at the commas outside brackets. */
function list(s: string, a: number, b: number): Arg[] {
  const out: Arg[] = [];
  let depth = 0, from = a;
  const put = (to: number) => { const t = trim(s, from, to); if (t.end > t.start) out.push({ ...t, text: s.slice(t.start, t.end) }); from = to + 1; };
  for (let i = a; i < b; i++) {
    const e = skip(s, i);
    if (e >= 0) { i = e - 1; continue; }
    if ("([{".includes(s[i])) depth++;
    else if (")]}".includes(s[i])) depth--;
    else if (s[i] === "," && depth === 0) put(i);
  }
  put(b);
  return out;
}

/** A base and the steps after it, or null when it is anything else. */
export function chain(s: string, a = 0, b = s.length): Chain | null {
  ({ start: a, end: b } = trim(s, a, b));
  let i = a, fn: string | null = null, args: Arg[] = [];
  const w = at(word, s, i);
  if (w) {
    if (/^(if|switch|fn|for|while|loop|let|const|return)$/.test(w)) return null;
    i += w.length;
    const p = trim(s, i, b).start;
    if (s[p] === "(") { const e = shut(s, p, b); if (e < 0) return null; fn = w; args = list(s, p + 1, e); i = e + 1; }
  } else if (s[i] === "(" || s[i] === "[") {
    const e = shut(s, i, b);
    if (e < 0) return null;
    i = e + 1;
  } else return null;
  const base = { start: a, end: i, text: s.slice(a, i), fn, args }, steps: Step[] = [];
  while (i < b) {
    const d = trim(s, i, b).start;
    if (d >= b) break;
    if (s[d] === "[") { const e = shut(s, d, b); if (e < 0) return null; steps.push({ start: d, end: e + 1, name: "[]", args: [] }); i = e + 1; continue; }
    if (s[d] !== "." || s[d + 1] === ".") return null;
    const n = trim(s, d + 1, b).start, name = at(word, s, n);
    if (!name) return null;
    i = n + name.length;
    const p = trim(s, i, b).start;
    if (s[p] === "(") { const e = shut(s, p, b); if (e < 0) return null; steps.push({ start: d, end: e + 1, name, args: list(s, p + 1, e) }); i = e + 1; }
    else steps.push({ start: d, end: i, name: `:${name}`, args: [] });
  }
  return { base, steps };
}

/** The terms of a sum of solids, or null when it holds other signs. */
function terms(s: string, a: number, b: number): { span: Span; op: Span | null; sign: string }[] | null {
  const out: { span: Span; op: Span | null; sign: string }[] = [];
  let depth = 0, from = a, op: Span | null = null, sign = "+", had = false;
  for (let i = a; i < b; i++) {
    const e = skip(s, i);
    if (e >= 0) { had ||= s[i] !== "/"; i = e - 1; continue; }
    const c = s[i];
    if ("([{".includes(c)) { depth++; had = true; continue; }
    if (")]}".includes(c)) { depth--; continue; }
    if (depth || /\s/.test(c)) continue;
    if (c === "." && s[i + 1] === ".") return null;
    if ("+-&".includes(c) && had) {
      if (s[i + 1] === c || s[i + 1] === "=") return null;
      out.push({ span: trim(s, from, i), op, sign });
      op = { start: i, end: i + 1 }; sign = c; from = i + 1; had = false;
      continue;
    }
    if ("*/%|^<>=!?".includes(c)) return null;
    had = true;
  }
  out.push({ span: trim(s, from, b), op, sign });
  return out.every((t) => t.span.end > t.span.start) ? out : null;
}

/** All of a part, or what a function gives back. */
const WHOLE = { name: null, role: null, op: null, place: "whole" as const };
/** Every piece of a script. */
export function marks(src: string): Mark[] {
  const out: Mark[] = [];
  type Here = { stmt: Span; top: boolean; fn: boolean; into: string | null };
  const role = (sign: string): Role => (sign === "-" ? "cut" : sign === "&" ? "keep" : "add");
  const called = (s: Span): string => {
    const c = chain(src, s.start, s.end);
    if (!c) return "Shape";
    if (c.base.fn) return NAMES[c.base.fn] ?? c.base.fn.replace(/_/g, " ");
    const w = at(word, src, s.start);
    if (w) return w.replace(/_/g, " ");
    const inside = trim(src, c.base.start + 1, c.base.end - 1), first = terms(src, inside.start, inside.end)?.[0]?.span;
    return first ? called(first) : "Shape";
  };
  const mark = (s: Span, m: Pick<Mark, "name" | "role" | "op" | "place">, h: Here) => { out.push({ id: out.length + 1, ...s, ...m, ...h, label: m.name ? m.name.replace(/_/g, " ") : m.place === "whole" && (terms(src, s.start, s.end)?.length ?? 0) > 1 ? "All of it" : called(s) }); };

  const blocks = (a: number, b: number, h: Here) => {
    for (let i = a; i < b; i++) {
      const e = skip(src, i);
      if (e >= 0) { i = e - 1; continue; }
      if (src[i] === "(" || src[i] === "[") { const x = shut(src, i, b); if (x < 0) return; i = x; }
      else if (src[i] === "{") { const x = shut(src, i, b); if (x < 0) return; body(i + 1, x, { ...h, top: false }); i = x; }
    }
  };
  /** `self` says what the whole expression is, or null when that is a piece already. */
  const expr = (a: number, b: number, self: Pick<Mark, "name" | "role" | "op" | "place"> | null, h: Here) => {
    const s = trim(src, a, b);
    if (s.end <= s.start) return;
    if (/^(if|switch|while|loop|for)\b/.test(src.slice(s.start, s.end))) return blocks(s.start, s.end, h);
    const all = terms(src, s.start, s.end);
    if (!all) return;
    if (all.length === 1) return term(s, self, h);
    if (self) mark(s, self, h);
    for (const t of all) term(t.span, { name: null, role: role(t.sign), op: t.op, place: "term" }, h);
  };
  const term = (s: Span, self: Pick<Mark, "name" | "role" | "op" | "place"> | null, h: Here) => {
    const c = chain(src, s.start, s.end);
    if (!c) return;
    const { base, steps } = c, first = src[base.start], named = !base.fn && first !== "(" && first !== "[";
    const measured = steps.some((x) => x.name[0] === ":" || x.name === "push" || x.name === "[]" || x.name === "len");
    if (self && !measured && first !== "[" && !(base.fn && NOT.has(base.fn)) && !(named && !steps.length)) mark(s, self, h);
    if (first === "(") expr(base.start + 1, base.end - 1, null, h);
    if (first === "[") items(base, h);
    for (const x of [...base.args, ...steps.flatMap((p) => p.args)]) {
      if (src[x.start] === "[") items(x, h);
      else if (/[A-Za-z_(]/.test(src[x.start])) expr(x.start, x.end, base.fn === "part" ? WHOLE : base.fn && NOT.has(base.fn) ? null : { name: null, role: steps.some((p) => p.name === "cut" && p.start < x.start && p.end >= x.end) ? "cut" : "add", op: null, place: "arg" }, h);
    }
  };
  const items = (s: Span, h: Here) => { for (const x of list(src, s.start + 1, s.end - 1)) if (/[A-Za-z_(]/.test(src[x.start])) expr(x.start, x.end, { name: null, role: "add", op: null, place: "item" }, h); };
  const body = (a: number, b: number, h: Here | null) => {
    for (const st of statements(src.slice(a, b))) {
      const from = a + st.start, to = a + st.end - (st.semi ? 1 : 0), here: Here = { ...(h ?? { stmt: { start: from, end: a + st.end }, top: true, fn: false }), into: null };
      const t = src.slice(from, to);
      if (/^(private\s+)?fn\b/.test(t)) { blocks(from, to, { ...here, fn: true }); continue; }
      if (/^(for|while|loop|if|switch|do)\b/.test(t)) { blocks(from, to, here); continue; }
      const def = t.match(/^(?:let|const)\s+([A-Za-z_]\w*)\s*=(?!=)/), set = def ? null : t.match(/^([A-Za-z_]\w*)\s*([+\-&]?)=(?!=)/), ret = t.match(/^return\b/);
      if (def) expr(from + def[0].length, to, { name: def[1], role: null, op: null, place: "value" }, here);
      else if (set) {
        const sign = set[2], i = from + set[0].length - 2;
        expr(from + set[0].length, to, sign ? { name: null, role: role(sign), op: { start: i, end: i + 1 }, place: "value" } : { name: set[1], role: null, op: null, place: "value" }, { ...here, into: sign ? set[1] : null });
      } else if (ret) expr(from + 6, to, here.fn ? WHOLE : null, here);
      else expr(from, to, here.fn && !st.semi ? WHOLE : null, here);
    }
  };
  body(0, src.length, null);
  return out;
}

/** The script with a mark around each piece, for the core to follow. */
export function marked(src: string, all: Mark[]): string {
  const cuts: { at: number; open: boolean; wide: number; text: string }[] = [];
  for (const m of all) {
    const wide = m.end - m.start;
    cuts.push({ at: m.start, open: true, wide, text: `keep__(${m.id}, ` }, { at: m.end, open: false, wide, text: ")" });
  }
  // Where several meet: ends before starts, and the widest outermost.
  cuts.sort((a, b) => a.at - b.at || +a.open - +b.open || (a.open ? b.wide - a.wide : a.wide - b.wide));
  let out = "", from = 0;
  for (const c of cuts) { out += src.slice(from, c.at) + c.text; from = c.at; }
  return out + src.slice(from);
}

// ---- Changing a piece ----

const splice = (src: string, s: Span, text: string) => src.slice(0, s.start) + text + src.slice(s.end);
export const setSpan = splice;
export const textOf = (src: string, m: Span) => src.slice(m.start, m.end);

type M3 = [V3, V3, V3];
const straight = (m: M3) => m.every((r, i) => r.every((v, j) => Math.abs(v - +(i === j)) < 1e-9));
function inverse(m: M3): M3 {
  const [[a, b, c], [d, e, f], [g, h, i]] = m, det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g), k = 1 / det;
  return [[(e * i - f * h) * k, (c * h - b * i) * k, (b * f - c * e) * k], [(f * g - d * i) * k, (a * i - c * g) * k, (c * d - a * f) * k], [(d * h - e * g) * k, (b * g - a * h) * k, (a * e - b * d) * k]];
}
const apply = (m: M3, v: V3): V3 => m.map((r) => r[0] * v[0] + r[1] * v[1] + r[2] * v[2]) as V3;
const times = (a: M3, b: M3): M3 => a.map((r) => [0, 1, 2].map((c) => r[0] * b[0][c] + r[1] * b[1][c] + r[2] * b[2][c])) as M3;
const RAD = Math.PI / 180;
const about = ([x, y, z]: V3): M3 => {
  const [sx, cx, sy, cy, sz, cz] = [x, y, z].flatMap((v) => [Math.sin(v * RAD), Math.cos(v * RAD)]);
  return times([[cz, -sz, 0], [sz, cz, 0], [0, 0, 1]], times([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]], [[1, 0, 0], [0, cx, -sx], [0, sx, cx]]));
};
const angles = (m: M3): V3 => [Math.atan2(m[2][1], m[2][2]) / RAD, Math.asin(Math.max(-1, Math.min(1, -m[2][0]))) / RAD, Math.atan2(m[1][0], m[0][0]) / RAD];

/** A point in the model, in the place where the piece is written. */
export const toScript = (p: Placed, v: V3): V3 => apply(inverse(p.lin), [v[0] - p.at[0], v[1] - p.at[1], v[2] - p.at[2]]);
/** A direction in the model, there. */
export const turnScript = (p: Placed, v: V3): V3 => apply(inverse(p.lin), v);

/** A part that mates placed: what is seen and picked in the model, told where the part was made. */
export type Stood = Pick<Placed, "lin" | "at">;
export type Within = { p: (v: V3) => V3; n: (v: V3) => V3; turn: (r: V3) => V3; /** The part as it stands, written out. */ stood: (expr: string) => string };
export function within(s: Stood | null | undefined): Within | null {
  if (!s || (straight(s.lin) && s.at.every((v) => Math.abs(v) < 1e-9))) return null;
  const back = inverse(s.lin), clean = (v: V3, k: number) => v.map((x) => Math.round(x * k) / k + 0) as V3;
  return {
    p: (v) => clean(apply(back, [v[0] - s.at[0], v[1] - s.at[1], v[2] - s.at[2]]), 1e4), n: (v) => clean(apply(back, v), 1e6), turn: (r) => clean(angles(times(back, times(about(r), s.lin))), 1e4),
    stood: (e) => moved(straight(s.lin) ? e : `${whole(e)}.rotate(${angles(s.lin).map((v) => +v.toFixed(4) + 0).join(", ")})`, clean(s.at, 1e4)),
  };
}

/** Moved, turned or scaled in the model, written into the piece where it stands in the script. */
export function carried(src: string, m: Span, p: Placed, how: { move: V3 } | { turn: V3 } | { scale: number | V3 }): string {
  const e = textOf(src, m), mid = toScript(p, [0, 1, 2].map((k) => (p.min[k] + p.max[k]) / 2) as V3);
  if ("move" in how) return splice(src, m, moved(e, turnScript(p, how.move)));
  if ("turn" in how) return splice(src, m, turned(e, straight(p.lin) ? how.turn : angles(times(inverse(p.lin), times(about(how.turn), p.lin))), mid));
  const k = how.scale;
  return splice(src, m, scaled(e, typeof k === "number" || straight(p.lin) ? k : Math.max(...k.map((v) => Math.abs(v - 1))) === 0 ? 1 : k.reduce((a, b) => (Math.abs(b - 1) > Math.abs(a - 1) ? b : a), 1), mid));
}

const whole = (e: string) => (isChain(e) ? e : `(${e})`);
/** A step put after a piece: `.round_edges(…)`. */
export const stepped = (src: string, m: Span, step: string) => splice(src, m, `${whole(textOf(src, m))}${step}`);

/** Joined, cut or overlapping: changes the sign in front of the piece. */
export function setRole(src: string, m: Mark, to: Role): string | null {
  return m.op ? splice(src, m.op, { add: "+", cut: "-", keep: "&" }[to]) : null;
}

/** Another one beside it, going into the same thing the same way. */
export function twin(src: string, m: Mark, expr: string): string {
  const e = textOf(src, m);
  if (m.place === "item") return splice(src, m, `${e}, ${expr}`);
  if (m.place === "term" && m.op) return splice(src, { start: m.end, end: m.end }, ` ${src.slice(m.op.start, m.op.end)} ${whole(expr)}`);
  if (m.place === "term") return splice(src, { start: m.end, end: m.end }, ` + ${whole(expr)}`);
  return splice(src, m, m.place === "arg" ? `(${e} + ${whole(expr)})` : `${e} + ${whole(expr)}`);
}

/** Takes a piece out of the script. */
export function without(src: string, m: Mark): string {
  if (m.place === "term" && m.op) {
    let a = m.op.start;
    while (a > 0 && /[ \t]/.test(src[a - 1])) a--;
    return splice(src, { start: a, end: m.end }, "");
  }
  if (m.place === "item") {
    const after = src.slice(m.end).match(/^\s*,\s*/), before = src.slice(0, m.start).match(/,\s*$/);
    return after ? splice(src, { start: m.start, end: m.end + after[0].length }, "") : before ? splice(src, { start: m.start - before[0].length, end: m.end }, "") : splice(src, m, "");
  }
  if (m.place === "value" && m.role && m.top) {
    const line = src.slice(0, m.stmt.start).match(/(^|\n)[ \t]*$/) ? src.slice(m.stmt.end).match(/^[ \t]*\n/)?.[0].length ?? 0 : 0;
    return splice(src, { start: m.stmt.start, end: m.stmt.end + line }, "");
  }
  if (m.place === "term") {
    // First in a sum: what is joined next takes its place.
    const next = src.slice(m.end).match(/^\s*\+\s*/);
    if (next) return splice(src, { start: m.start, end: m.end + next[0].length }, "");
  }
  return splice(src, m, "nothing()");
}

/** The smallest piece whose surface was clicked first, then what it is part of. */
export function order(hits: number[], all: Placed[]): number[] {
  return [...new Set(hits)].sort((a, b) => all[a].volume - all[b].volume || a - b);
}

// ---- How something is made, for the panel ----

export type Row =
  /** Another piece, joined on or cut away. */
  | { kind: "piece"; mark: Mark; role: Role }
  /** A shape and its sizes. */
  | { kind: "shape"; fn: string; label: string; args: Arg[]; span: Span }
  /** Something done to it afterwards. */
  | { kind: "step"; step: Step }
  | { kind: "code"; span: Span };

/** What an expression is made of, in order: its shape or its terms, then its steps. */
export function making(src: string, all: Mark[], at: Span, seen: string[] = []): Row[] {
  const s = trim(src, at.start, at.end), text = src.slice(s.start, s.end);
  const find = (x: Span) => all.find((m) => m.start === x.start && m.end === x.end);
  if (/^[A-Za-z_]\w*$/.test(text)) {
    // A name: how it was first made, then everything done to it since.
    if (seen.includes(text)) return [];
    const own = all.filter((m) => m.name === text && m.start < at.start), first = own.at(-1);
    const later = all.filter((m) => m.into === text && (!first || m.start > first.start) && m.start < at.start);
    return [...(first ? making(src, all, first, [...seen, text]) : []), ...later.map((mark) => ({ kind: "piece" as const, mark, role: mark.role ?? "add" }))];
  }
  const parts = terms(src, s.start, s.end);
  if (parts && parts.length > 1) return parts.flatMap((t): Row[] => {
    const role = ({ "-": "cut", "&": "keep" } as Record<string, Role>)[t.sign] ?? "add", m = find(t.span), name = src.slice(t.span.start, t.span.end);
    if (m) return [{ kind: "piece", mark: m, role }];
    if (/^[A-Za-z_]\w*$/.test(name)) { const v = all.filter((x) => x.name === name && x.start < at.start).at(-1); if (v) return [{ kind: "piece", mark: v, role }]; }
    return [{ kind: "code", span: t.span }];
  });
  const c = chain(src, s.start, s.end);
  if (!c) return [{ kind: "code", span: s }];
  const { base, steps } = c, did: Row[] = steps.filter((x) => x.name[0] !== ":" && x.name !== "[]").map((step) => ({ kind: "step", step }));
  if (src[base.start] === "(") return [...making(src, all, { start: base.start + 1, end: base.end - 1 }, seen), ...did];
  if (base.fn === "union" || base.fn === "hull") {
    const l = base.args[0], items = l && src[l.start] === "[" ? all.filter((m) => m.place === "item" && m.start > l.start && m.end < l.end && !all.some((o) => o !== m && o.place === "item" && o.start > l.start && o.end < l.end && o.start <= m.start && o.end >= m.end && o.end - o.start > m.end - m.start)) : [];
    if (items.length) return [...items.map((mark) => ({ kind: "piece" as const, mark, role: "add" as const })), ...did];
  }
  if (base.fn) return [{ kind: "shape", fn: base.fn, label: NAMES[base.fn] ?? base.fn.replace(/_/g, " "), args: base.args, span: base }, ...did];
  if (/^[A-Za-z_]/.test(base.text)) {
    const v = all.filter((x) => x.name === base.text && x.start < at.start).at(-1);
    return [v ? { kind: "piece", mark: v, role: "add" } : { kind: "code", span: base }, ...did];
  }
  return [{ kind: "code", span: base }, ...did];
}

/** Turns a plain number into a slider of its own, declared at the top. */
export function slider(src: string, arg: Span, label: string): { src: string; name: string } | null {
  const v = Number(src.slice(arg.start, arg.end));
  if (!Number.isFinite(v)) return null;
  const taken = new Set([...src.matchAll(/\b[A-Za-z_]\w*\b/g)].map((m) => m[0])), quoted = new Set([...src.matchAll(/(?:param|count)\(\s*"([^"]*)"/g)].map((m) => m[1]));
  const base = label.toLowerCase().replace(/[^a-z0-9]+/g, " ").trim() || "size";
  let name = base;
  for (let i = 2; quoted.has(name) || taken.has(name.replace(/ /g, "_")); i++) name = `${base} ${i}`;
  const id = name.replace(/ /g, "_"), f = (x: number) => (Number.isInteger(x) ? `${x}.0` : String(+x.toFixed(3)));
  const lo = v > 0 ? v / 4 : v < 0 ? v * 2 : -20, hi = v > 0 ? v * 3 : v < 0 ? -v : 20;
  const line = `let ${id} = param("${name}", ${f(v)}, ${f(+lo.toFixed(2))}, ${f(+hi.toFixed(2))});\n`;
  // After the notes at the very top, with the other sizes.
  let to = 0;
  for (const m of src.matchAll(/^let\s+\w+\s*=\s*(?:param|count)\([^\n]*\n/gm)) if (m.index < arg.start) to = m.index + m[0].length;
  if (!to) to = src.match(/^(?:[ \t]*\/\/[^\n]*\n|[ \t]*\n)*/)![0].length;
  if (to > arg.start) return null;
  return { src: splice(src, arg, id).slice(0, to) + line + splice(src, arg, id).slice(to), name };
}
