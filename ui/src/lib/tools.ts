/**
 * What the Design tab can do, one table for the ribbon, the command line and
 * the keys. Each tool turns what is chosen and a few values into a script edit.
 */
import * as E from "./edits.ts";
import * as P from "./pieces.ts";
import type { Spot, V3 } from "./spots.ts";

export type Values = Record<string, number | string>;
export type Field =
  | { key: string; label: string; kind: "len" | "num" | "angle" | "percent"; def: number; min?: number; hint?: string }
  | { key: string; label: string; kind: "text"; def: string }
  | { key: string; label: string; kind: "choice"; def: string; options: [string, string][] };
export type Box = { lo: V3; hi: V3; mid: V3 };
export type Ctx = {
  src: string; names: string[];
  /** Chosen parts, faces and edges, and the place clicked for something new. */
  sel: number[]; spots: Spot[]; at: { p: V3; n: V3; part: number } | null;
  /** The chosen piece of the script. */
  piece: { mark: P.Mark; placed: P.Placed } | null;
  /** The box around what is on show, and around one part. */
  all: Box | null; boxOf: (i: number) => Box | null;
};
export type Did = { src: string; label: string; pick?: string[] };
export type Need = "none" | "part" | "parts" | "face" | "edge" | "place";
export type Tool = {
  id: string; short: string[]; label: string; about: string; icon: string; group: Group;
  /** What has to be chosen first, and what to say while it is not. */
  need: Need;
  fields: Field[];
  /** Which fields make sense with these values. */
  show?: (v: Values) => string[];
  run: (c: Ctx, v: Values) => Did;
};
export type Group = "Create" | "Shape" | "Combine" | "Arrange";

const n = (v: Values, k: string) => Number(v[k]);
const pt = (p: V3) => `[${E.list3(p)}]`;
const dir = (d: V3) => `[${d.map((x) => String(+x.toFixed(5) + 0)).join(", ")}]`;
const stop = (why: string): never => { throw new Error(why); };
const said = (c: Ctx, i: number) => (c.names[i] === "Model" || c.names[i] === "Result" ? "the model" : c.names[i]);
const what = (c: Ctx) => (c.piece ? c.piece.mark.label.toLowerCase() : c.sel.length === 1 ? said(c, c.sel[0]) : `${c.sel.length} parts`);
const keepName = (c: Ctx, i: number) => c.names[i];

/** The same change to the expression of each part. */
function each(c: Ctx, list: number[], f: (e: string, i: number) => string): string {
  let src = c.src;
  for (const i of list) {
    const t = E.locate(src, c.names, i);
    if (!t.ok) stop(t.why);
    else src = E.rewrite(src, t.target, { expr: f(t.target.expr, i) });
  }
  return src;
}
const step = (e: string, s: string) => `${E.wrap(e)}${s}`;
const chosen = (c: Ctx) => (c.sel.length ? c.sel : c.names.length === 1 ? [0] : stop("Choose a part first."));
const only = (c: Ctx) => chosen(c)[0];
/** The chosen faces or edges, by the part they are on. */
function byPart(c: Ctx, kind: Spot["kind"]): Map<number, Spot[]> {
  const m = new Map<number, Spot[]>();
  for (const s of c.spots) if (s.kind === kind) m.set(s.part, [...(m.get(s.part) ?? []), s]);
  if (!m.size) stop(kind === "face" ? "Click a face." : "Click an edge.");
  return m;
}
const picks = (c: Ctx, m: Map<number, Spot[]>) => [...m.keys()].map((i) => keepName(c, i));

/** Turns something built on the bed so that it stands on a face. */
export function stood(solid: string, at: { p: V3; n: V3 }): string {
  const [x, y, z] = at.n, tilt = (Math.acos(Math.max(-1, Math.min(1, z))) * 180) / Math.PI, round = (Math.atan2(y, x) * 180) / Math.PI;
  const turned = tilt < 0.01 ? solid : `${solid}.rotate(0, ${E.num(tilt)}, ${E.num(tilt > 179.99 ? 0 : round)})`;
  return E.placedAt(turned, at.p);
}

const HOW: Field = { key: "how", label: "As", kind: "choice", def: "new", options: [["new", "New part"], ["add", "Join"], ["cut", "Cut"]] };
type Made = { code: string; high: number; deep: number; /** Its lowest point below its origin. */ low?: number };
function shape(id: string, short: string[], label: string, icon: string, about: string, fields: Field[], make: (v: Values) => Made): Tool {
  return {
    id, short, label, icon, about, group: "Create", need: "place", fields: [...fields, HOW],
    run: (c, v) => {
      for (const f of fields) if (f.kind === "len" && !(n(v, f.key) > 0) && f.min !== 0) stop(`${f.label} must be above zero.`);
      const m = make(v), low = m.low ?? 0;
      if (v.how === "new") {
        const at = c.at ?? { p: E.beside(c.all?.lo ?? null, c.all?.hi ?? null, m.deep), n: [0, 0, 1] as V3 };
        const r = E.addPart(c.src, c.names, label.toLowerCase(), stood(low ? `${m.code}.move(0, 0, ${E.num(low)})` : m.code, at));
        return { src: r.src, label: `Added a ${label.toLowerCase()}`, pick: [r.name] };
      }
      const i = c.at && c.at.part >= 0 ? c.at.part : only(c), b = c.boxOf(i);
      const at = c.at ?? { p: b ? ([b.mid[0], b.mid[1], b.hi[2]].map((x) => +x.toFixed(3)) as V3) : ([0, 0, 0] as V3), n: [0, 0, 1] as V3 };
      const solid = stood(v.how === "cut" && !low ? `${m.code}.move(0, 0, ${E.num(-m.high)})` : m.code, at);
      return { src: each(c, [i], (e) => `${E.wrap(e)} ${v.how === "cut" ? "-" : "+"} ${solid}`), label: `${v.how === "cut" ? "Cut a" : "Joined a"} ${label.toLowerCase()} ${v.how === "cut" ? "from" : "to"} ${said(c, i)}`, pick: [keepName(c, i)] };
    },
  };
}
const len = (key: string, label: string, def: number, min?: number): Field => ({ key, label, kind: "len", def, min });

/** Clearance hole, head width and head height for metric screws. */
export const SCREWS: Record<string, [number, number, number]> = { "M2": [2.4, 4.3, 2.2], "M2.5": [2.9, 5, 2.7], "M3": [3.4, 6, 3.2], "M4": [4.5, 7.5, 4.3], "M5": [5.5, 9, 5.3], "M6": [6.6, 10.5, 6.4], "M8": [9, 13.5, 8.4] };
const AXIS: Field = { key: "axis", label: "Along", kind: "choice", def: "x", options: [["x", "X"], ["y", "Y"], ["z", "Z"]] };
const k3 = (v: Values, key = "axis") => "xyz".indexOf(String(v[key]));
const along = (k: number, d: number): V3 => { const r: V3 = [0, 0, 0]; r[k] = d; return r; };

/** Moves, turns or scales the chosen piece or parts. */
function carry(c: Ctx, how: { move: V3 } | { turn: V3 } | { scale: number | V3 }): string {
  if (c.piece) return P.carried(c.src, c.piece.mark, c.piece.placed, how);
  return each(c, chosen(c), (e, i) => { const mid = c.boxOf(i)?.mid ?? [0, 0, 0]; return "move" in how ? E.moved(e, how.move) : "turn" in how ? E.turned(e, how.turn, mid as V3) : E.scaled(e, how.scale, mid as V3); });
}
const keep = (c: Ctx) => chosen(c).map((i) => keepName(c, i));

export const TOOLS: Tool[] = [
  shape("BOX", ["B"], "Box", "box", "A block", [len("x", "Width", 20), len("y", "Depth", 20), len("z", "Height", 20), len("r", "Corners", 0, 0)],
    (v) => ({ code: n(v, "r") > 0 ? `rounded_box(${E.list3([n(v, "x"), n(v, "y"), n(v, "z")])}, ${E.num(n(v, "r"))})` : `box(${E.list3([n(v, "x"), n(v, "y"), n(v, "z")])})`, high: n(v, "z"), deep: n(v, "y") })),
  shape("CYLINDER", ["CYL"], "Cylinder", "cylinder", "A round bar", [len("d", "Diameter", 20), len("h", "Height", 20)], (v) => ({ code: `cylinder(${E.num(n(v, "d") / 2)}, ${E.num(n(v, "h"))})`, high: n(v, "h"), deep: n(v, "d") })),
  shape("SPHERE", ["SPH"], "Sphere", "sphere", "A ball", [len("d", "Diameter", 20)], (v) => ({ code: `sphere(${E.num(n(v, "d") / 2)})`, high: n(v, "d"), deep: n(v, "d"), low: n(v, "d") / 2 })),
  shape("CONE", [], "Cone", "cone", "A cone, or a round bar that narrows", [len("a", "Bottom", 20, 0), len("b", "Top", 0, 0), len("h", "Height", 20)], (v) => ({ code: `cone(${E.num(n(v, "a") / 2)}, ${E.num(n(v, "b") / 2)}, ${E.num(n(v, "h"))})`, high: n(v, "h"), deep: Math.max(n(v, "a"), n(v, "b")) })),
  shape("TUBE", ["PIPE"], "Tube", "tube", "A round bar with a hole through it", [len("d", "Outside", 20), len("w", "Wall", 3), len("h", "Height", 20)],
    (v) => (n(v, "w") >= n(v, "d") / 2 ? stop("The wall is thicker than the tube.") : { code: `tube(${E.num(n(v, "d") / 2)}, ${E.num(n(v, "d") / 2 - n(v, "w"))}, ${E.num(n(v, "h"))})`, high: n(v, "h"), deep: n(v, "d") })),
  shape("WEDGE", ["WE"], "Wedge", "wedge", "A ramp", [len("x", "Width", 30), len("y", "Depth", 20), len("z", "Height", 15)], (v) => ({ code: `wedge(${E.list3([n(v, "x"), n(v, "y"), n(v, "z")])})`, high: n(v, "z"), deep: n(v, "y") })),
  shape("PYRAMID", ["PYR"], "Pyramid", "pyramid", "A pyramid with as many sides as you like", [{ key: "n", label: "Sides", kind: "num", def: 4, min: 3 }, len("d", "Across", 25), len("h", "Height", 20)], (v) => ({ code: `pyramid(${Math.round(n(v, "n"))}, ${E.num(n(v, "d") / 2)}, ${E.num(n(v, "h"))})`, high: n(v, "h"), deep: n(v, "d") })),
  shape("TORUS", ["TOR"], "Ring", "torus", "A ring", [len("d", "Across", 30), len("t", "Thickness", 6)], (v) => ({ code: `torus(${E.num((n(v, "d") - n(v, "t")) / 2)}, ${E.num(n(v, "t") / 2)})`, high: n(v, "t"), deep: n(v, "d"), low: n(v, "t") / 2 })),
  shape("SPRING", ["HELIX"], "Spring", "spring", "A coil of round wire", [len("d", "Across", 20), len("w", "Wire", 2), len("p", "Pitch", 5), { key: "n", label: "Turns", kind: "num", def: 6 }], (v) => ({ code: `spring(${E.num((n(v, "d") - n(v, "w")) / 2)}, ${E.num(n(v, "w") / 2)}, ${E.num(n(v, "p"))}, ${E.num(n(v, "n"))})`, high: n(v, "p") * n(v, "n"), deep: n(v, "d") })),
  shape("TEXT", ["T"], "Text", "text", "Letters, raised or cut in", [{ key: "t", label: "Words", kind: "text", def: "Hello" }, len("s", "Size", 10), len("h", "Thick", 2)],
    (v) => ({ code: `text("${String(v.t).replace(/["\\]/g, "") || stop("Type the words.")}", ${E.num(n(v, "s"))}).extrude(${E.num(n(v, "h"))})`, high: n(v, "h"), deep: n(v, "s") })),

  { id: "PRESSPULL", short: ["PP", "PUSH"], label: "Press or pull", icon: "pull", about: "Move a face in or out, or change the size of a hole", group: "Shape", need: "face", fields: [{ key: "d", label: "By", kind: "len", def: 5 }],
    run: (c, v) => { const m = byPart(c, "face"); return { src: each(c, [...m.keys()], (e, i) => m.get(i)!.reduce((x, s) => step(x, `.push_face(${pt(s.p)}, ${dir(s.n)}, ${E.num(n(v, "d"))})`), e)), label: `${n(v, "d") < 0 ? "Pressed" : "Pulled"} a face ${E.num(Math.abs(n(v, "d")))} mm`, pick: picks(c, m) }; } },
  { id: "FILLET", short: ["F", "FILLETEDGE", "ROUND"], label: "Round edges", icon: "round", about: "Round the edges you click", group: "Shape", need: "edge", fields: [len("r", "Radius", 2)],
    run: (c, v) => edges(c, "round_edges", n(v, "r"), "Rounded") },
  { id: "CHAMFER", short: ["CHA", "CHAMFEREDGE", "BEVEL"], label: "Bevel edges", icon: "bevel", about: "Cut the edges you click at 45 degrees", group: "Shape", need: "edge", fields: [len("r", "Size", 1)],
    run: (c, v) => edges(c, "bevel_edges", n(v, "r"), "Bevelled") },
  { id: "HOLE", short: ["HO", "DRILL"], label: "Hole", icon: "hole", about: "Drill where you click, for a screw or any size", group: "Shape", need: "face",
    fields: [
      { key: "kind", label: "Mouth", kind: "choice", def: "plain", options: [["plain", "Plain"], ["bore", "Counterbore"], ["sink", "Countersink"]] },
      { key: "screw", label: "Screw", kind: "choice", def: "own", options: [["own", "Own size"], ...Object.keys(SCREWS).map((s) => [s, s] as [string, string])] },
      len("d", "Diameter", 5), len("wide", "Head", 9), len("deep", "Head depth", 4), { key: "depth", label: "Depth", kind: "len", def: 0, min: 0, hint: "through" },
      { key: "at", label: "At", kind: "choice", def: "click", options: [["click", "Where clicked"], ["mid", "Middle of the face"]] },
    ],
    show: (v) => ["kind", "screw", ...(v.screw === "own" ? ["d", ...(v.kind !== "plain" ? ["wide"] : []), ...(v.kind === "bore" ? ["deep"] : [])] : []), "depth", "at"],
    run: (c, v) => {
      const m = byPart(c, "face"), s = SCREWS[String(v.screw)], d = s?.[0] ?? n(v, "d"), wide = s?.[1] ?? n(v, "wide"), deep = s?.[2] ?? n(v, "deep");
      if (!(d > 0)) stop("Diameter must be above zero.");
      const hole = (f: Spot) => {
        const p = v.at === "mid" ? middle(f) : onGrid(f), a = `${pt(p)}, ${dir(f.n)}, ${E.num(d)}`, depth = E.num(n(v, "depth"));
        return v.kind === "bore" ? `.counterbore(${a}, ${depth}, ${E.num(wide)}, ${E.num(deep)})` : v.kind === "sink" ? `.countersink(${a}, ${depth}, ${E.num(wide)})` : n(v, "depth") > 0 ? `.hole(${a}, ${depth})` : `.hole(${a})`;
      };
      return { src: each(c, [...m.keys()], (e, i) => m.get(i)!.reduce((x, f) => step(x, hole(f)), e)), label: `Drilled ${c.spots.length > 1 ? `${c.spots.length} holes` : s ? `an ${v.screw} hole` : `a ${E.num(d)} mm hole`}`, pick: picks(c, m) };
    } },
  { id: "SHELL", short: ["SH", "HOLLOW"], label: "Shell", icon: "shell", about: "Hollow a part out; a face you click stays open", group: "Shape", need: "face", fields: [len("w", "Wall", 2)],
    run: (c, v) => {
      const f = c.spots.find((s) => s.kind === "face"), i = f?.part ?? only(c);
      if (f && !f.flat) stop("Click a flat face to leave open.");
      return { src: each(c, [i], (e) => step(e, `.shell(${E.num(n(v, "w"))}${f ? `, ${pt(f.p)}, ${dir(f.n)}` : ""})`)), label: `Hollowed ${said(c, i)}`, pick: [keepName(c, i)] };
    } },
  { id: "SLICE", short: ["SL"], label: "Slice", icon: "slice", about: "Cut a part in two, to print it in pieces or drop a side", group: "Shape", need: "part",
    fields: [{ ...AXIS, label: "Across", def: "z" } as Field, { key: "at", label: "At", kind: "percent", def: 50 }, { key: "keep", label: "Keep", kind: "choice", def: "both", options: [["both", "Both"], ["low", "Lower side"], ["high", "Upper side"]] }],
    run: (c, v) => {
      const i = only(c), b = c.boxOf(i) ?? stop("Choose a part first."), k = k3(v), p = [...b.mid].map((x) => +x.toFixed(3)) as V3;
      p[k] = +(b.lo[k] + ((b.hi[k] - b.lo[k]) * n(v, "at")) / 100).toFixed(3);
      const side = (e: string, s: number) => step(e, `.keep_side(${pt(p)}, ${dir(along(k, s))})`);
      if (v.keep !== "both") return { src: each(c, [i], (e) => side(e, v.keep === "high" ? 1 : -1)), label: `Sliced ${said(c, i)}`, pick: [keepName(c, i)] };
      const base = c.names[i] === "Model" || c.names[i] === "Result" ? "model" : c.names[i], name = E.fresh(`${base} ${["right", "back", "top"][k]}`, c.names);
      const two = E.duplicate(c.src, c.names, i, (e) => side(e, 1), name) ?? stop("That part cannot be sliced.");
      // The copy goes right after it, so the part itself keeps its number.
      const names = [...c.names.slice(0, i).concat(base), name, ...c.names.slice(i + 1)];
      return { src: each({ ...c, src: two, names }, [i], (e) => side(e, -1)), label: `Sliced ${said(c, i)} in two`, pick: [base, name] };
    } },

  { id: "UNION", short: ["UNI", "JOIN"], label: "Join", icon: "join", about: "Make one part of the chosen ones", group: "Combine", need: "parts", fields: [], run: (c) => both(c, "join", "Joined") },
  { id: "SUBTRACT", short: ["SU"], label: "Cut", icon: "subtract", about: "Cut the others from the first one chosen", group: "Combine", need: "parts", fields: [], run: (c) => both(c, "cut", "Cut") },
  { id: "INTERSECT", short: ["IN"], label: "Overlap", icon: "overlap", about: "Keep only where they overlap", group: "Combine", need: "parts", fields: [], run: (c) => both(c, "overlap", "Overlapped") },

  { id: "MOVE", short: ["M"], label: "Move", icon: "move", about: "Move by exact distances", group: "Arrange", need: "part", fields: [len("x", "X", 10), len("y", "Y", 0), len("z", "Z", 0)],
    run: (c, v) => ({ src: carry(c, { move: [n(v, "x"), n(v, "y"), n(v, "z")] }), label: `Moved ${what(c)}`, pick: keepAll(c) }) },
  { id: "ROTATE", short: ["RO", "3R"], label: "Turn", icon: "turn", about: "Turn around its middle by an exact angle", group: "Arrange", need: "part", fields: [{ ...AXIS, label: "Around", def: "z" } as Field, { key: "a", label: "Angle", kind: "angle", def: 90 }],
    run: (c, v) => ({ src: carry(c, { turn: along(k3(v), n(v, "a")) }), label: `Turned ${what(c)} ${E.num(n(v, "a"))}°`, pick: keepAll(c) }) },
  { id: "SCALE", short: ["SC"], label: "Scale", icon: "scale", about: "By a percentage, or until a side has the size you want", group: "Arrange", need: "part",
    fields: [{ key: "by", label: "To", kind: "choice", def: "pct", options: [["pct", "Percent"], ["0", "Width"], ["1", "Depth"], ["2", "Height"]] }, { key: "k", label: "Percent", kind: "percent", def: 200 }, len("s", "Size", 50)],
    show: (v) => ["by", v.by === "pct" ? "k" : "s"],
    run: (c, v) => {
      const b = c.piece ? { lo: c.piece.placed.min, hi: c.piece.placed.max } : c.boxOf(only(c)) ?? stop("Choose a part first.");
      const k = v.by === "pct" ? n(v, "k") / 100 : n(v, "s") / (b.hi[+v.by] - b.lo[+v.by]);
      if (!(k > 0) || k > 1000) stop("That is not a size.");
      return { src: carry(c, { scale: k }), label: `Scaled ${what(c)} to ${E.num(k * 100)}%`, pick: keepAll(c) };
    } },
  { id: "COPY", short: ["CO", "CP"], label: "Copy", icon: "copy", about: "A copy, moved by exact distances", group: "Arrange", need: "part", fields: [len("x", "X", 30), len("y", "Y", 0), len("z", "Z", 0)],
    run: (c, v) => {
      const d: V3 = [n(v, "x"), n(v, "y"), n(v, "z")];
      if (c.piece) return { src: P.twin(c.src, c.piece.mark, E.moved(P.textOf(c.src, c.piece.mark), P.turnScript(c.piece.placed, d))), label: `Copied ${what(c)}`, pick: undefined };
      return copies(c, (e) => E.moved(e, d), "copy", "Copied");
    } },
  { id: "MIRROR", short: ["MI", "MIRROR3D"], label: "Mirror", icon: "mirror", about: "A mirrored copy, or the part itself flipped", group: "Arrange", need: "part",
    fields: [{ ...AXIS, label: "Across" } as Field, { key: "about", label: "Around", kind: "choice", def: "bed", options: [["bed", "The middle of the bed"], ["self", "Its own middle"]] }, { key: "keep", label: "Keep", kind: "choice", def: "both", options: [["both", "Both"], ["one", "Only the mirrored"]] }],
    run: (c, v) => {
      const k = k3(v) as 0 | 1 | 2, flip = (e: string, i: number) => { const f = E.mirrored(e, k), b = c.boxOf(i); return v.about === "self" && b ? E.moved(f, along(k, 2 * b.mid[k])) : f; };
      return v.keep === "both" ? copies(c, flip, "mirrored", "Mirrored") : { src: each(c, chosen(c), flip), label: `Mirrored ${what(c)}`, pick: keep(c) };
    } },
  { id: "ARRAY", short: ["AR", "ARRAYRECT"], label: "Rows", icon: "pattern", about: "Copies in rows and columns", group: "Arrange", need: "part", fields: [{ key: "nx", label: "Across", kind: "num", def: 3, min: 1 }, len("dx", "Every", 25), { key: "ny", label: "Back", kind: "num", def: 1, min: 1 }, len("dy", "Every", 25), { key: "nz", label: "Up", kind: "num", def: 1, min: 1 }, len("dz", "Every", 25)],
    show: (v) => ["nx", ...(n(v, "nx") > 1 ? ["dx"] : []), "ny", ...(n(v, "ny") > 1 ? ["dy"] : []), "nz", ...(n(v, "nz") > 1 ? ["dz"] : [])],
    run: (c, v) => {
      const many = [0, 1, 2].map((k) => Math.max(1, Math.round(n(v, `n${"xyz"[k]}`)))), total = many[0] * many[1] * many[2];
      if (total < 2) stop("Use at least two copies.");
      if (total > 2000) stop("That is more than 2000 copies.");
      const f = (e: string) => many.reduce((x, m, k) => (m > 1 ? E.patterned(x, { row: along(k, n(v, `d${"xyz"[k]}`)) }, m) : x), e);
      return { src: c.piece ? P.setSpan(c.src, c.piece.mark, f(P.textOf(c.src, c.piece.mark))) : each(c, chosen(c), f), label: `${total} of ${what(c)}`, pick: keepAll(c) };
    } },
  { id: "ARRAYPOLAR", short: ["AP"], label: "Around", icon: "around", about: "Copies spread around the middle of the bed", group: "Arrange", need: "part", fields: [{ key: "n", label: "Copies", kind: "num", def: 6, min: 2 }],
    run: (c, v) => { const f = (e: string) => E.patterned(e, { around: true }, n(v, "n")); return { src: c.piece ? P.setSpan(c.src, c.piece.mark, f(P.textOf(c.src, c.piece.mark))) : each(c, chosen(c), f), label: `${n(v, "n")} of ${what(c)} around the middle`, pick: keepAll(c) }; } },
  { id: "ALIGN", short: ["AL", "3DALIGN"], label: "Align", icon: "align", about: "Line the others up with the first one chosen", group: "Arrange", need: "part",
    fields: [AXIS, { key: "side", label: "By", kind: "choice", def: "mid", options: [["lo", "Low side"], ["mid", "Middle"], ["hi", "High side"], ["on", "Stack after"]] }, { key: "to", label: "With", kind: "choice", def: "first", options: [["first", "The first part"], ["bed", "The bed"]] }],
    run: (c, v) => {
      const l = chosen(c), k = k3(v), side = String(v.side) as "lo" | "mid" | "hi" | "on";
      if (v.to === "first" && l.length < 2) stop("Choose two or more parts, or line it up with the bed.");
      const list = v.to === "bed" ? l : l.slice(1);
      let edge = v.to === "first" ? c.boxOf(l[0])!.hi[k] : 0;
      return { src: each(c, list, (e, i) => {
        const b = c.boxOf(i)!, to = v.to === "bed" ? 0 : side === "on" ? edge : c.boxOf(l[0])![side][k], from = side === "on" ? b.lo[k] : v.to === "bed" && k === 2 ? b.lo[k] : b[side][k];
        edge += b.hi[k] - b.lo[k];
        return E.moved(e, along(k, to - from));
      }), label: `Aligned ${what(c)}`, pick: keep(c) };
    } },
  { id: "DISTRIBUTE", short: ["DI"], label: "Space out", icon: "spread", about: "Equal gaps between the chosen parts", group: "Arrange", need: "parts", fields: [AXIS, { key: "gap", label: "Gap", kind: "len", def: 5, min: 0 }],
    run: (c, v) => {
      const k = k3(v), l = [...chosen(c)].sort((a, b) => c.boxOf(a)!.lo[k] - c.boxOf(b)!.lo[k]);
      let at = c.boxOf(l[0])!.hi[k] + n(v, "gap");
      return { src: each(c, l.slice(1), (e, i) => { const b = c.boxOf(i)!, d = at - b.lo[k]; at += b.hi[k] - b.lo[k] + n(v, "gap"); return E.moved(e, along(k, d)); }), label: `Spaced out ${what(c)}`, pick: keep(c) };
    } },
  { id: "DROP", short: ["BED"], label: "Set on the bed", icon: "bed", about: "Lower or lift parts until they stand on the bed", group: "Arrange", need: "part", fields: [],
    run: (c) => ({ src: each(c, chosen(c), (e, i) => E.moved(e, [0, 0, -c.boxOf(i)!.lo[2]])), label: `Set ${what(c)} on the bed`, pick: keep(c) }) },
];
const keepAll = (c: Ctx) => (c.piece ? undefined : keep(c));

function edges(c: Ctx, how: string, r: number, did: string): Did {
  if (!(r > 0)) stop("Use a size above zero.");
  const m = byPart(c, "edge");
  return { src: each(c, [...m.keys()], (e, i) => step(e, `.${how}([${m.get(i)!.map((s) => pt(s.p)).join(", ")}], ${E.num(r)})`)), label: `${did} ${c.spots.length === 1 ? "an edge" : `${c.spots.length} edges`}`, pick: picks(c, m) };
}
function both(c: Ctx, how: E.Combine, did: string): Did {
  const r = E.combine(c.src, c.names, c.sel, how);
  if ("why" in r) return stop(r.why);
  return { src: r.src, label: `${did} ${c.sel.map((i) => said(c, i)).join(" and ")}`, pick: [c.names[c.sel[0]] === "Model" ? "model" : c.names[c.sel[0]]] };
}
function copies(c: Ctx, f: (e: string, i: number) => string, word: string, did: string): Did {
  let src = c.src;
  const names = [...c.names], made: string[] = [];
  for (const i of chosen(c)) {
    const base = c.names[i] === "Model" || c.names[i] === "Result" ? "model" : c.names[i], name = E.fresh(`${base} ${word}`, names);
    src = E.duplicate(src, c.names, i, (e) => f(e, i), name) ?? stop("That part cannot be copied.");
    names.push(name); made.push(name);
  }
  return { src, label: `${did} ${what(c)}`, pick: made };
}
/** The middle of a flat face, kept on the face. */
export function middle(s: Spot): V3 {
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < s.pts.length; i++) { lo[i % 3] = Math.min(lo[i % 3], s.pts[i]); hi[i % 3] = Math.max(hi[i % 3], s.pts[i]); }
  return lo.map((v, k) => +((v + hi[k]) / 2).toFixed(3)) as V3;
}
/** On whole millimetres along a flat face that is square to the axes. */
function onGrid(s: Spot): V3 {
  return s.flat && s.n.some((v) => Math.abs(v) > 0.9999) ? (s.p.map((v, k) => (Math.abs(s.n[k]) > 0.5 ? v : Math.round(v * 2) / 2)) as V3) : s.p;
}

// ---- The command line ----

/** Commands that look, choose or go somewhere rather than change the model. */
export const LOOKS: { id: string; short: string[]; label: string; about: string }[] = [
  { id: "UNDO", short: ["U"], label: "Undo", about: "Take the last change back" }, { id: "REDO", short: [], label: "Redo", about: "Put it back" },
  { id: "ERASE", short: ["E", "DEL"], label: "Delete", about: "Delete what is chosen" }, { id: "RENAME", short: ["REN"], label: "Rename", about: "Rename the chosen part" }, { id: "COLOR", short: ["COL"], label: "Colour", about: "Colour the chosen parts" },
  { id: "ALL", short: ["AI_SELALL"], label: "Choose all", about: "Choose every part on show" }, { id: "HIDE", short: ["HIDEOBJECTS"], label: "Hide", about: "Hide the chosen parts" }, { id: "ISOLATE", short: ["ISO"], label: "Show only these", about: "Hide everything else" }, { id: "SHOW", short: ["UNISOLATE"], label: "Show all", about: "Show every part again" },
  { id: "SKETCH", short: ["SK"], label: "Sketch", about: "Draw on a plane or a flat face, held by rules and sizes" },
  { id: "DIST", short: ["MEASURE", "MEA"], label: "Measure", about: "Between corners, middles and centres" }, { id: "SECTION", short: ["SEC"], label: "Look inside", about: "Cut the view open" }, { id: "SIZES", short: ["DIM"], label: "Overall sizes", about: "Show how large it is" },
  { id: "ZOOM", short: ["Z", "FIT"], label: "Fit in view", about: "See everything" }, { id: "TOP", short: [], label: "Top view", about: "" }, { id: "BOTTOM", short: [], label: "Bottom view", about: "" }, { id: "FRONT", short: [], label: "Front view", about: "" }, { id: "BACK", short: [], label: "Back view", about: "" }, { id: "LEFT", short: [], label: "Left view", about: "" }, { id: "RIGHT", short: [], label: "Right view", about: "" },
  { id: "PERSPECTIVE", short: ["PERSP"], label: "Perspective on or off", about: "" }, { id: "FACES", short: ["FACE"], label: "Choose faces", about: "Clicks choose faces" }, { id: "EDGES", short: ["EDGE"], label: "Choose edges", about: "Clicks choose edges" }, { id: "PIECES", short: ["PIECE", "SUBOBJECT"], label: "Choose pieces", about: "Clicks choose the pieces a part is made of" }, { id: "PARTS", short: ["PART"], label: "Choose parts", about: "Clicks choose whole parts" },
  { id: "SAVE", short: ["QSAVE"], label: "Save", about: "Save the model" }, { id: "OPEN", short: [], label: "Open", about: "Open a model" }, { id: "NEW", short: [], label: "New part", about: "Start again" }, { id: "EXPORT", short: ["EXP", "3MF"], label: "Export 3MF", about: "For a slicer" }, { id: "STL", short: ["STLOUT"], label: "Export STL", about: "" }, { id: "STEP", short: ["STP", "STEPOUT"], label: "Export STEP", about: "For other CAD programs" }, { id: "PRINT", short: ["3DPRINT"], label: "Print", about: "Go to the Print tab" },
];
const byName = new Map<string, string>();
for (const t of [...TOOLS, ...LOOKS]) for (const k of [t.id, ...t.short]) byName.set(k, t.id);
export const toolOf = (id: string) => TOOLS.find((t) => t.id === id) ?? null;
export const defaults = (t: Tool): Values => Object.fromEntries(t.fields.map((f) => [f.key, f.def]));

/** `BOX 40,30,10` as the command and its values; lengths come in `unit` millimetres. */
export function parse(line: string, unit = 1): { id: string; values: Values; given: boolean } | null {
  const m = line.trim().match(/^(\S+)\s*(.*)$/), id = m && byName.get(m[1].toUpperCase());
  if (!m || !id) return null;
  const t = toolOf(id), values: Values = {};
  if (!t || !m[2]) return { id, values, given: false };
  const words = m[2].match(/"[^"]*"|[^\s,]+/g) ?? [];
  const rest = t.fields.filter((f) => f.kind !== "choice");
  for (const w of words) {
    const pick = t.fields.find((f) => f.kind === "choice" && f.options.some(([v, l]) => [v, l].some((x) => x.toLowerCase() === w.toLowerCase())));
    if (pick && pick.kind === "choice") { values[pick.key] = pick.options.find(([v, l]) => [v, l].some((x) => x.toLowerCase() === w.toLowerCase()))![0]; continue; }
    const f = rest.shift();
    if (!f) return null;
    if (f.kind === "text") { values[f.key] = w.replace(/"/g, ""); continue; }
    const x = Number(w.replace(/(mm|in|%|°)$/, ""));
    if (!Number.isFinite(x)) return null;
    values[f.key] = f.kind === "len" ? x * (/in$/.test(w) ? 25.4 : /mm$/.test(w) ? 1 : unit) : x;
  }
  // A size typed for a side is a size, not a percentage.
  if (t.id === "SCALE" && values.by && values.by !== "pct" && values.k !== undefined) { values.s = Number(values.k) * unit; delete values.k; }
  return { id, values, given: true };
}
export type Hint = { id: string; label: string; about: string; short: string };
export function suggest(text: string): Hint[] {
  const q = text.trim().toUpperCase();
  if (!q || /\s/.test(text.trim())) return [];
  const all = [...TOOLS, ...LOOKS].map((t) => {
    const score = t.id === q || t.short.includes(q) ? 0 : t.id.startsWith(q) ? 1 : t.short.some((s) => s.startsWith(q)) ? 2 : t.label.toUpperCase().includes(q) ? 3 : 9;
    return { score, id: t.id, label: t.label, about: t.about, short: t.short[0] ?? "" };
  });
  return all.filter((t) => t.score < 9).sort((a, b) => a.score - b.score).slice(0, 7);
}
