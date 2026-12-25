/**
 * What the Design tab can do, one table for the ribbon, the command line and
 * the keys. Each tool turns what is chosen and a few values into a script edit.
 */
import * as E from "./edits.ts";
import * as P from "./pieces.ts";
import { steps } from "./history.ts";
import * as A from "./assemble.ts";
import { lineOf, unit } from "./measure.ts";
import { dot, strung, type Spot, type V3 } from "./spots.ts";
import { SHEET_TOOLS } from "./sheet.ts";
import { fitting, SIZES } from "./sizes.ts";
import { sum, type Sum } from "./sums.ts";

export type Values = Record<string, number | string>;
export type Field =
  | { key: string; label: string; kind: "len" | "num" | "angle" | "percent"; def: number; min?: number; hint?: string }
  | { key: string; label: string; kind: "text"; def: string }
  /** A drawing chosen from a file; its value is what the script writes for it. */
  | { key: string; label: string; kind: "file"; def: string }
  | { key: string; label: string; kind: "choice"; def: string; options: [string, string][]; /** What the script adds to the list. */ more?: (src: string) => [string, string][] };
export type Box = { lo: V3; hi: V3; mid: V3 };
export type Ctx = {
  src: string; names: string[];
  /** Chosen parts, faces and edges, and the place clicked for something new. */
  sel: number[]; spots: Spot[]; at: { p: V3; n: V3; part: number } | null;
  /** The chosen piece of the script. */
  piece: { mark: P.Mark; placed: P.Placed } | null;
  /** The box around what is on show, and around one part. */
  all: Box | null; boxOf: (i: number) => Box | null;
  /** The way each chosen face looks in the model as it stands. */
  looks?: V3[];
  /** Where each chosen edge looks, away from its part. */
  outs?: V3[];
  /** For a part that mates placed: its box where it was made, and how to tell a way or the part itself there. Faces and edges come told so already. */
  made?: (i: number) => { box: Box; in: P.Within } | null;
};
export type Did = { src: string; label: string; pick?: string[] };
export type Need = "none" | "part" | "parts" | "face" | "edge" | "corner" | "place";
export type Tool = {
  id: string; short: string[]; label: string; about: string; icon: string; group: Group;
  /** What has to be chosen first, and what to say while it is not. */
  need: Need;
  fields: Field[];
  /** Which fields make sense with these values. */
  show?: (v: Values) => string[];
  /** Something to pick on top of the part, with these values. */
  also?: (v: Values) => "face" | "edge" | null;
  /** What a click picks with these values, where that can be chosen. */
  aim?: (v: Values) => "face" | "edge";
  /** What is still to be picked, in words, for tools that take more than one thing. */
  ask?: (c: Ctx, v: Values) => string | null;
  /** The most faces, edges or corners it takes; one more lets the first go. */
  most?: number;
  /** Speaks of the model as it stands, not of parts where they were made. */
  stands?: boolean;
  /** One step away: found by its name, and under More. */
  more?: boolean;
  run: (c: Ctx, v: Values) => Did;
};
export type Group = "Create" | "Shape" | "Combine" | "Arrange"
  /** Bends and bars: offered beside a part that has them, and by name. */
  | "Sheet";

const n = (v: Values, k: string) => Number(v[k]);
/** A sum typed for a value is kept beside it, and holds as long as the value is still the one it came to. */
export const typed = (v: Values, k: string, s: Sum): Values => ({ ...v, [k]: s.v, [`=${k}`]: s.text === null ? "" : `${s.v}|${s.text}` });
export function textOf(v: Values, k: string): string | null {
  const t = String(v[`=${k}`] ?? ""), i = t.indexOf("|");
  return i > 0 && Number(t.slice(0, i)) === v[k] ? t.slice(i + 1) : null;
}
/** A value as the script gets it: the sum it was typed as, or the number. */
const amt = (v: Values, k: string) => textOf(v, k) ?? E.num(n(v, k));
const half = (v: Values, k: string) => { const t = textOf(v, k); return t ? `(${t}) / 2` : E.num(n(v, k) / 2); };
const back = (t: string) => (/^-?[\d.]+$/.test(t) ? E.num(-Number(t)) : `-(${t})`);
const amts = (v: Values, ...k: string[]) => k.map((x) => amt(v, x)).join(", ");
const sums = (v: Values, ...k: string[]) => k.some((x) => textOf(v, x) !== null);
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
  for (const s of c.spots) if (s.kind === kind && s.part < 0) stop("That is a reference, not a part. Click a face of a part.");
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
type Made = { code: string; high: number; deep: number; /** Its lowest point below its origin. */ low?: number; /** Both as the script writes them, where a sum was typed. */ highT?: string; lowT?: string };
function shape(id: string, short: string[], label: string, icon: string, about: string, fields: Field[], make: (v: Values) => Made): Tool {
  return {
    id, short, label, icon, about, group: "Create", need: "place", fields: [...fields, HOW],
    run: (c, v) => {
      for (const f of fields) if (f.kind === "len" && !(n(v, f.key) > 0) && f.min !== 0) stop(`${f.label} must be above zero.`);
      const m = make(v), low = m.low ?? 0;
      if (v.how === "new") {
        const at = c.at ?? { p: E.beside(c.all?.lo ?? null, c.all?.hi ?? null, m.deep), n: [0, 0, 1] as V3 };
        const r = E.addPart(c.src, c.names, label.toLowerCase(), stood(low ? `${m.code}.move(0, 0, ${m.lowT ?? E.num(low)})` : m.code, at));
        return { src: r.src, label: `Added a ${label.toLowerCase()}`, pick: [r.name] };
      }
      const i = c.at && c.at.part >= 0 ? c.at.part : only(c), b = c.boxOf(i);
      const at = c.at ?? { p: b ? ([b.mid[0], b.mid[1], b.hi[2]].map((x) => +x.toFixed(3)) as V3) : ([0, 0, 0] as V3), n: [0, 0, 1] as V3 };
      const solid = stood(v.how === "cut" && !low ? `${m.code}.move(0, 0, ${m.highT ? back(m.highT) : E.num(-m.high)})` : m.code, at);
      return { src: each(c, [i], (e) => `${E.wrap(e)} ${v.how === "cut" ? "-" : "+"} ${solid}`), label: `${v.how === "cut" ? "Cut a" : "Joined a"} ${label.toLowerCase()} ${v.how === "cut" ? "from" : "to"} ${said(c, i)}`, pick: [keepName(c, i)] };
    },
  };
}
const len = (key: string, label: string, def: number, min?: number): Field => ({ key, label, kind: "len", def, min });

/** Clearance hole, head width and head height, with a little room (sources in src/holes.rs). */
export const SCREWS: Record<string, [number, number, number]> = { "M2": [2.4, 4.3, 2.2], "M2.5": [2.9, 5, 2.7], "M3": [3.4, 6, 3.2], "M4": [4.5, 7.5, 4.3], "M5": [5.5, 9, 5.3], "M6": [6.6, 10.5, 6.4], "M8": [9, 13.5, 8.4], "M10": [11, 16.6, 10.4], "M12": [13.5, 18.6, 12.4],
  "M1.6": [1.8, 3.6, 2], "M14": [15.5, 21.6, 14.4], "M16": [17.5, 24.6, 16.4], "M20": [22, 30.6, 20.4], "M24": [26, 36.6, 24.4],
  "#4-40": [3.251, 5.25, 3.24], "#6-32": [4.318, 6.34, 3.9], "#8-32": [4.978, 7.46, 4.56], "#10-24": [5.613, 8.52, 5.22], "#10-32": [5.613, 8.52, 5.22],
  "1/4-20": [7.137, 10.13, 6.75], "1/4-28": [7.137, 10.13, 6.75], "5/16-18": [8.738, 12.51, 8.34], "5/16-24": [8.738, 12.51, 8.34], "3/8-16": [10.312, 14.87, 9.93], "3/8-24": [10.312, 14.87, 9.93], "1/2-13": [14.275, 19.65, 13.1], "1/2-20": [14.275, 19.65, 13.1] };
const AXIS: Field = { key: "axis", label: "Along", kind: "choice", def: "x", options: [["x", "X"], ["y", "Y"], ["z", "Z"]] };
const k3 = (v: Values, key = "axis") => "xyz".indexOf(String(v[key]));
const along = (k: number, d: number): V3 => { const r: V3 = [0, 0, 0]; r[k] = d; return r; };

/** Moves, turns or scales the chosen piece or parts. */
function carry(c: Ctx, how: { move: V3 } | { turn: V3 } | { scale: number | V3 }): string {
  if (c.piece) return P.carried(c.src, c.piece.mark, c.piece.placed, how);
  return each(c, chosen(c), (e, i) => { const mid = own(c, i)?.mid ?? [0, 0, 0]; return "move" in how ? E.moved(e, way(c, i, how.move)) : "turn" in how ? E.turned(e, c.made?.(i)?.in.turn(how.turn) ?? how.turn, mid as V3) : E.scaled(e, how.scale, mid as V3); });
}
/** A part's box, a way and the part itself, where its own line of the script speaks of them. */
const own = (c: Ctx, i: number) => c.made?.(i)?.box ?? c.boxOf(i);
const way = (c: Ctx, i: number, d: V3) => c.made?.(i)?.in.n(d) ?? d;
const stands = (c: Ctx, i: number, e: string) => c.made?.(i)?.in.stood(e) ?? e;
/** The copies to leave out, as a last value: "2, 5" becomes ", [2, 5]". */
function left(v: Values, key = "skip"): string {
  const l = String(v[key] ?? "").match(/[^\s,;]+/g) ?? [];
  if (l.some((x) => !/^\d+$/.test(x) || +x < 1)) stop("Give the copies to leave out by number, such as 2, 5.");
  return l.length ? `, [${l.map(Number).join(", ")}]` : "";
}
const SKIP: Field = { key: "skip", label: "Leave out", kind: "text", def: "" };
/** A plane or axis of the script by its variable, when that is set before the part; else its numbers. */
function named(c: Ctx, s: Spot, i: number): { p: string; n: string } {
  const t = s.part < 0 ? E.locate(c.src, c.names, i) : null, at = t?.ok && t.target.kind !== "late" ? t.target.stmt.start : 0;
  for (const m of c.src.slice(0, at).matchAll(/\blet\s+(\w+)\s*=\s*ref_(?:plane|axis)\s*\(\s*"([^"]*)"/g)) if (`r${m[2]}` === s.key) return { p: `${m[1]}.p`, n: `${m[1]}.n` };
  return { p: pt(s.p), n: dir(s.n) };
}
/** The axis of a round face, a circle or a straight edge that was picked. */
function axisOf(c: Ctx, i: number): { p: string; n: string } {
  const s = c.spots.at(-1) ?? stop("Click a round face to go around.");
  if (s.part < 0) return named(c, s, i);
  const l = lineOf(s) ?? stop("That is not round, so it has no middle to go around. Click a hole, a shaft or a round face.");
  return { p: pt(l.p.map((x) => +x.toFixed(3)) as V3), n: dir(l.n) };
}
/** Words for the script, without what would end the string. */
const words = (v: Values) => String(v.t).replace(/["\\]/g, "") || stop("Type the words.");
/** Outlines the script has by name, to sweep or lay on a face. */
export function outlines(src: string): [string, string][] {
  return [...new Set([...src.matchAll(/(?:^|\n)let\s+(\w+)\s*=\s*(?:sketch|svg|text|circle|rect|rounded_rect|polygon|gear|slot|ellipse|hexagon)\s*\((?![^;]*\.\s*(?:extrude|revolve|sweep)\s*\()/g)].map((m) => m[1]))].map((x) => [x, x]);
}
/** A solid made at a part: a new part, or joined to or cut from it. */
function made(c: Ctx, i: number, solid: string, how: string, base: string, label: string): Did {
  if (how !== "new") return { src: each(c, [i], (e) => `${E.wrap(e)} ${how === "cut" ? "-" : "+"} ${solid}`), label, pick: [keepName(c, i)] };
  if (c.made?.(i)) stop("Mates place this part, and a new part would not follow it. Join it or cut it instead.");
  const r = E.addPart(c.src, c.names, base, solid);
  return { src: r.src, label, pick: [r.name] };
}
/** The sizes just under and over a radius that nothing fits. */
function nearby(r: number, hole: boolean): string {
  const l = Object.entries(SIZES).map(([k, s]) => [k, hole ? s[2] : s[0]] as const).sort((a, b) => a[1] - b[1]), up = l.find((x) => x[1] > 2 * r), low = l.filter((x) => x[1] <= 2 * r).at(-1);
  return `${[low, up].filter((x) => !!x).map((x) => `${x[0]} needs ${E.num(x[1])}`).join(" and ")}. Press or pull the face to change it.`;
}
const keep = (c: Ctx) => chosen(c).map((i) => keepName(c, i));

export const TOOLS: Tool[] = [
  shape("BOX", ["B"], "Box", "box", "A block", [len("x", "Width", 20), len("y", "Depth", 20), len("z", "Height", 20), len("r", "Corners", 0, 0)],
    (v) => ({ code: n(v, "r") > 0 ? `rounded_box(${amts(v, "x", "y", "z", "r")})` : `box(${amts(v, "x", "y", "z")})`, high: n(v, "z"), highT: amt(v, "z"), deep: n(v, "y") })),
  shape("CYLINDER", ["CYL"], "Cylinder", "cylinder", "A round bar", [len("d", "Diameter", 20), len("h", "Height", 20)], (v) => ({ code: `cylinder(${half(v, "d")}, ${amt(v, "h")})`, high: n(v, "h"), highT: amt(v, "h"), deep: n(v, "d") })),
  shape("SPHERE", ["SPH"], "Sphere", "sphere", "A ball", [len("d", "Diameter", 20)], (v) => ({ code: `sphere(${half(v, "d")})`, high: n(v, "d"), deep: n(v, "d"), low: n(v, "d") / 2, lowT: half(v, "d") })),
  shape("CONE", [], "Cone", "cone", "A cone, or a round bar that narrows", [len("a", "Bottom", 20, 0), len("b", "Top", 0, 0), len("h", "Height", 20)], (v) => ({ code: `cone(${half(v, "a")}, ${half(v, "b")}, ${amt(v, "h")})`, high: n(v, "h"), highT: amt(v, "h"), deep: Math.max(n(v, "a"), n(v, "b")) })),
  shape("TUBE", ["PIPE"], "Tube", "tube", "A round bar with a hole through it", [len("d", "Outside", 20), len("w", "Wall", 3), len("h", "Height", 20)],
    (v) => (n(v, "w") >= n(v, "d") / 2 ? stop(`The wall is thicker than the tube. Use less than ${E.num(n(v, "d") / 2)} mm.`) : { code: `tube(${half(v, "d")}, ${sums(v, "d", "w") ? `${half(v, "d")} - (${amt(v, "w")})` : E.num(n(v, "d") / 2 - n(v, "w"))}, ${amt(v, "h")})`, high: n(v, "h"), highT: amt(v, "h"), deep: n(v, "d") })),
  shape("WEDGE", ["WE"], "Wedge", "wedge", "A ramp", [len("x", "Width", 30), len("y", "Depth", 20), len("z", "Height", 15)], (v) => ({ code: `wedge(${amts(v, "x", "y", "z")})`, high: n(v, "z"), highT: amt(v, "z"), deep: n(v, "y") })),
  shape("PYRAMID", ["PYR"], "Pyramid", "pyramid", "A pyramid with as many sides as you like", [{ key: "n", label: "Sides", kind: "num", def: 4, min: 3 }, len("d", "Across", 25), len("h", "Height", 20)], (v) => ({ code: `pyramid(${Math.round(n(v, "n"))}, ${half(v, "d")}, ${amt(v, "h")})`, high: n(v, "h"), highT: amt(v, "h"), deep: n(v, "d") })),
  shape("TORUS", ["TOR"], "Ring", "torus", "A ring", [len("d", "Across", 30), len("t", "Thickness", 6)], (v) => ({ code: `torus(${sums(v, "d", "t") ? `(${amt(v, "d")} - (${amt(v, "t")})) / 2` : E.num((n(v, "d") - n(v, "t")) / 2)}, ${half(v, "t")})`, high: n(v, "t"), deep: n(v, "d"), low: n(v, "t") / 2, lowT: half(v, "t") })),
  shape("SPRING", ["HELIX"], "Spring", "spring", "A coil of round wire", [len("d", "Across", 20), len("w", "Wire", 2), len("p", "Pitch", 5), { key: "n", label: "Turns", kind: "num", def: 6 }], (v) => ({ code: `spring(${sums(v, "d", "w") ? `(${amt(v, "d")} - (${amt(v, "w")})) / 2` : E.num((n(v, "d") - n(v, "w")) / 2)}, ${half(v, "w")}, ${amts(v, "p", "n")})`, high: n(v, "p") * n(v, "n"), deep: n(v, "d") })),
  shape("TEXT", ["T"], "Text", "text", "Letters, raised or cut in", [{ key: "t", label: "Words", kind: "text", def: "Hello" }, len("s", "Size", 10), len("h", "Thick", 2)],
    (v) => ({ code: `text("${words(v)}", ${amt(v, "s")}).extrude(${amt(v, "h")})`, high: n(v, "h"), highT: amt(v, "h"), deep: n(v, "s") })),
  { id: "SWEEP", short: ["SWP"], label: "Sweep along an edge", icon: "sweep", about: "A bead, a pipe or your own outline along an edge", group: "Create", need: "edge", most: 1, more: true,
    fields: [{ key: "of", label: "Outline", kind: "choice", def: "round", options: [["round", "Round"], ["rect", "Rectangle"]], more: outlines }, len("d", "Diameter", 4), len("w", "Width", 4), len("h", "Height", 4), { key: "twist", label: "Twist", kind: "angle", def: 0 }, { key: "k", label: "Size at the end", kind: "percent", def: 100, min: 1 }, HOW],
    show: (v) => ["of", ...(v.of === "round" ? ["d"] : v.of === "rect" ? ["w", "h"] : []), "twist", "k", "how"],
    run: (c, v) => {
      const s = c.spots[0], i = s.part, l = strung(s.pts, c.boxOf(i)?.mid ?? [0, 0, 0]).map((p) => p.map((x) => +x.toFixed(3) + 0) as V3);
      if (l.length < 2 || l.length > 200) stop("That edge is too short or too crooked to follow.");
      const ring = l.length > 3 && l[0].every((x, k) => x === l.at(-1)![k]);
      if (ring && (n(v, "twist") || n(v, "k") !== 100)) stop("This edge runs round into itself, so the outline cannot twist or change size. Use a twist of 0 and 100 %.");
      if (!(n(v, "k") > 0)) stop("Size at the end must be above zero.");
      if ((v.of === "round" ? [n(v, "d")] : v.of === "rect" ? [n(v, "w"), n(v, "h")] : [1]).some((x) => !(x > 0))) stop("The outline must be larger than zero.");
      const of = v.of === "round" ? `circle(${half(v, "d")})` : v.of === "rect" ? `rect(${amts(v, "w", "h")})` : String(v.of), set = [n(v, "twist") ? `twist: ${amt(v, "twist")}` : "", n(v, "k") !== 100 ? `scale: ${E.num(n(v, "k") / 100)}` : ""].filter(Boolean);
      return made(c, i, `${of}.sweep([${l.map(pt).join(", ")}]${set.length ? `, #{ ${set.join(", ")} }` : ""})`, String(v.how), "sweep", "Swept an outline along an edge");
    } },
  { id: "LOFT", short: ["BLEND"], label: "Loft between faces", icon: "loft", about: "A smooth body from one flat face to the next", group: "Create", need: "face", more: true, stands: true,
    fields: [{ key: "way", label: "Leaves the faces", kind: "choice", def: "square", options: [["square", "Straight out"], ["free", "Shortest way"]] }, { key: "k", label: "Strength", kind: "percent", def: 100, min: 0 }],
    show: (v) => ["way", ...(v.way === "square" ? ["k"] : [])],
    ask: (c) => (!c.spots.length ? "Click the flat face it starts from" : c.spots.length < 2 ? "Click the face it goes to, or several in turn" : null),
    run: (c, v) => {
      if (c.spots.some((s) => !s.flat)) stop("Only flat faces have an outline to start from. Let go of the round one.");
      if (c.spots.some((s) => c.made?.(s.part))) stop("Mates place one of these parts, and the loft would not follow it. Loft before mating, or write it in the script.");
      const named = c.names.length === 1 && /^(Model|Result)$/.test(c.names[0]) ? "model" : null, k = n(v, "k") / 100;
      const at = c.spots.map((s) => { const name = named ?? c.names[s.part], nth = c.names.slice(0, s.part + 1).filter((x) => x === c.names[s.part]).length; return `made(${JSON.stringify(name)}${nth > 1 ? `, ${nth}` : ""}).face_outline(${pt(s.p)}, ${dir(s.n)})`; });
      const r = E.addPart(c.src, c.names, "loft", `loft([${at.join(", ")}]${v.way === "square" ? `, #{ start: ${E.num(k)}, end: ${E.num(k)} }` : ""})`);
      return { src: r.src, label: "Lofted between faces", pick: [r.name] };
    } },

  { id: "PRESSPULL", short: ["PP", "PUSH", "OFFSETFACE"], label: "Press or pull", icon: "pull", about: "Move a face in or out, or change the size of a hole", group: "Shape", need: "face", fields: [{ key: "d", label: "By", kind: "len", def: 5 }],
    run: (c, v) => { const m = byPart(c, "face"); return { src: each(c, [...m.keys()], (e, i) => m.get(i)!.reduce((x, s) => step(x, `.push_face(${pt(s.p)}, ${dir(s.n)}, ${amt(v, "d")})`), e)), label: `${n(v, "d") < 0 ? "Pressed" : "Pulled"} a face ${E.num(Math.abs(n(v, "d")))} mm`, pick: picks(c, m) }; } },
  { id: "FILLET", short: ["F", "FILLETEDGE", "ROUND"], label: "Round edges", icon: "round", about: "Round the edges you click", group: "Shape", need: "edge", fields: [len("r", "Radius", 2)],
    run: (c, v) => edges(c, "round_edges", v, "Rounded") },
  { id: "CHAMFER", short: ["CHA", "CHAMFEREDGE", "BEVEL"], label: "Bevel edges", icon: "bevel", about: "Cut the edges you click at 45 degrees", group: "Shape", need: "edge", fields: [len("r", "Size", 1)],
    run: (c, v) => edges(c, "bevel_edges", v, "Bevelled") },
  { id: "HOLE", short: ["HO", "DRILL"], label: "Hole", icon: "hole", about: "Drill where you click, for a screw or any size", group: "Shape", need: "face",
    fields: [
      { key: "kind", label: "Mouth", kind: "choice", def: "plain", options: [["plain", "Plain"], ["bore", "Counterbore"], ["sink", "Countersink"]] },
      { key: "screw", label: "Screw", kind: "choice", def: "own", options: [["own", "Own size"], ...Object.keys(SIZES).map((s) => [s, s] as [string, string])] },
      { key: "fit", label: "For", kind: "choice", def: "free", options: [["free", "Passes freely"], ["close", "Passes closely"], ["tap", "Screw cuts thread"], ["insert", "Heat-set insert"], ["thread", "Tap drill only"], ["tapped", "Tapped, marked"], ["real", "Tapped, modelled"]] },
      len("d", "Diameter", 5), len("wide", "Head", 9), len("deep", "Head depth", 4), { key: "depth", label: "Depth", kind: "len", def: 0, min: 0, hint: "through" },
      { key: "at", label: "At", kind: "choice", def: "click", options: [["click", "Where clicked"], ["mid", "Middle of the face"]] },
      { key: "many", label: "Holes", kind: "choice", def: "one", options: [["one", "One"], ["row", "Row"], ["ring", "Ring"]] },
      { key: "n", label: "Holes", kind: "num", def: 4, min: 2 }, len("dx", "X", 20), len("dy", "Y", 0), len("dz", "Z", 0), { ...SKIP },
    ],
    show: (v) => [...(v.screw !== "own" && v.fit !== "free" ? [] : ["kind"]), "screw", ...(v.screw === "own" ? [] : ["fit"]), ...(v.screw === "own" ? ["d", ...(v.kind !== "plain" ? ["wide"] : []), ...(v.kind === "bore" ? ["deep"] : [])] : []), "depth", ...(v.many === "ring" ? [] : ["at"]), "many", ...(v.many === "one" ? [] : ["n", ...(v.many === "row" ? ["dx", "dy", "dz"] : []), "skip"])],
    run: (c, v) => {
      const m = byPart(c, "face"), s = SCREWS[String(v.screw)], d = s?.[0] ?? n(v, "d"), wide = s?.[1] ?? n(v, "wide"), deep = s?.[2] ?? n(v, "deep");
      if (!(d > 0)) stop("Diameter must be above zero.");
      const hole = (f: Spot) => {
        const p = v.at === "mid" && v.many !== "ring" ? middle(f) : onGrid(f), d3: V3 = way(c, f.part, [n(v, "dx"), n(v, "dy"), n(v, "dz")]), long = n(v, "depth") > 0 ? `, ${amt(v, "depth")}` : "";
        if (v.many !== "one" && !(n(v, "n") >= 2)) stop("Use at least two holes.");
        if (v.many === "row" && d3.some((x, k) => Math.abs(x * f.n[k]) > 1e-3)) stop("The row leaves the face. Give the distance along the face only.");
        if (v.many === "ring" && !f.flat) stop("Click a flat face for a ring of holes.");
        const at = v.many === "row" ? `row(${pt(p)}, [${E.list3(d3)}], ${Math.round(n(v, "n"))}${left(v)})` : v.many === "ring" ? `ring(${pt(p)}, ${pt(middle(f))}, ${dir(f.n)}, ${Math.round(n(v, "n"))}${left(v)})` : pt(p);
        if (s && (v.fit === "tapped" || v.fit === "real")) return `.tapped(${at}, ${dir(f.n)}, "${v.screw}"${v.fit === "real" ? `, ${amt(v, "depth")}, "real"` : long})`;
        if (s && v.fit !== "free") return `.screw_hole(${at}, ${dir(f.n)}, "${v.screw}", "${v.fit}"${long})`;
        // A flat head has to lie in its cone, so the sizes come from the standard.
        if (s && v.kind === "sink") return `.screw_hole(${at}, ${dir(f.n)}, "${v.screw}", "countersunk"${long})`;
        const a = `${at}, ${dir(f.n)}, ${s ? E.num(d) : amt(v, "d")}`, depth = amt(v, "depth");
        return v.kind === "bore" ? `.counterbore(${a}, ${depth}, ${s ? E.num(wide) : amt(v, "wide")}, ${s ? E.num(deep) : amt(v, "deep")})` : v.kind === "sink" ? `.countersink(${a}, ${depth}, ${s ? E.num(wide) : amt(v, "wide")})` : `.hole(${a}${long})`;
      };
      return { src: each(c, [...m.keys()], (e, i) => m.get(i)!.reduce((x, f) => step(x, hole(f)), e)), label: `Drilled ${v.many !== "one" ? `${Math.round(n(v, "n"))} ${s ? `${v.screw} ` : ""}holes` : c.spots.length > 1 ? `${c.spots.length} holes` : s ? `an ${v.screw} hole` : `a ${E.num(d)} mm hole`}`, pick: picks(c, m) };
    } },
  { id: "SHELL", short: ["SH", "HOLLOW"], label: "Shell", icon: "shell", about: "Hollow a part out; the faces you click stay open", group: "Shape", need: "face",
    fields: [len("w", "Wall", 2), { key: "last", label: "Last face clicked", kind: "choice", def: "open", options: [["open", "All stay open"], ["wall", "Last one gets its own wall"]] }, len("w2", "Its wall", 4)],
    show: (v) => ["w", "last", ...(v.last === "wall" ? ["w2"] : [])],
    run: (c, v) => {
      const f = c.spots.filter((s) => s.kind === "face"), i = f[0]?.part ?? only(c), own = v.last === "wall" ? f.at(-1) ?? stop("Click the face that gets its own wall.") : null, open = own ? f.slice(0, -1) : f, one = (s: Spot) => `[${pt(s.p)}, ${dir(s.n)}`;
      if (!(n(v, "w") > 0) || (own && !(n(v, "w2") > 0))) stop("A wall must be above zero.");
      if (f.some((s) => !s.flat)) stop("Only flat faces can stay open or have their own wall. Let go of the round one.");
      if (f.some((s) => s.part !== i)) stop("Click faces of one part.");
      const rest = own ? `, [${open.map((s) => `${one(s)}]`).join(", ")}], [${one(own)}, ${amt(v, "w2")}]]` : open.length > 1 ? `, [${open.map((s) => `${one(s)}]`).join(", ")}]` : open.length ? `, ${pt(open[0].p)}, ${dir(open[0].n)}` : "";
      return { src: each(c, [i], (e) => step(e, `.shell(${amt(v, "w")}${rest})`)), label: `Hollowed ${said(c, i)}`, pick: [keepName(c, i)] };
    } },
  { id: "THREAD", short: ["TH"], label: "Thread", icon: "thread", about: "A real screw thread on a rod or in a hole, marked or modelled", group: "Shape", need: "face",
    fields: [{ key: "size", label: "Size", kind: "choice", def: "fit", options: [["fit", "What fits"], ...Object.keys(SIZES).map((s) => [s, s] as [string, string])] }, { key: "how", label: "As", kind: "choice", def: "shown", options: [["shown", "Marked"], ["real", "Modelled"]] }, { key: "l", label: "Length", kind: "len", def: 0, min: 0, hint: "whole" }],
    run: (c, v) => {
      const m = byPart(c, "face"), named: string[] = [];
      const one = (s: Spot) => {
        const f = fitting(s) ?? stop("A thread goes on a round face. Click a rod or the wall of a hole, or use Hole for a new one in a flat face.");
        const size = v.size === "fit" ? f.list[0] ?? stop(`No kept thread fits a ${f.hole ? "hole" : "rod"} ${E.num(2 * f.r)} mm across. ${nearby(f.r, f.hole)}`) : String(v.size);
        named.push(size);
        return `.thread_face(${pt(s.p)}, ${dir(s.n)}, "${size}"${n(v, "l") > 0 || v.how === "real" ? `, ${amt(v, "l")}` : ""}${v.how === "real" ? `, "real"` : ""})`;
      };
      return { src: each(c, [...m.keys()], (e, i) => m.get(i)!.reduce((x, s) => step(x, one(s)), e)), label: `Threaded ${c.spots.length === 1 ? `a face ${named[0]}` : `${c.spots.length} faces`}`, pick: picks(c, m) };
    } },
  { id: "WRAP", short: ["EMBOSS", "ENGRAVE"], label: "Text or picture on a face", icon: "wrap", about: "Raised or cut in, and it follows a round face", group: "Shape", need: "face",
    fields: [{ key: "of", label: "What", kind: "choice", def: "text", options: [["text", "Words"], ["file", "A picture (SVG)"]], more: outlines }, { key: "t", label: "Words", kind: "text", def: "Hello" }, { key: "file", label: "Picture", kind: "file", def: "" }, len("s", "Size", 8), len("w", "Width", 20), len("d", "Depth", 0.6), { key: "cut", label: "As", kind: "choice", def: "up", options: [["up", "Raised"], ["in", "Cut in"]] }, { key: "a", label: "Turned", kind: "angle", def: 0 }],
    show: (v) => ["of", ...(v.of === "text" ? ["t", "s"] : v.of === "file" ? ["file", "w"] : []), "cut", "d", "a"],
    run: (c, v) => {
      const m = byPart(c, "face");
      if (!(n(v, "d") > 0)) stop("Depth must be above zero.");
      if (v.of === "text" ? !(n(v, "s") > 0) : v.of === "file" && !(n(v, "w") > 0)) stop("The size must be above zero.");
      if (v.of === "file" && !v.file) stop("Choose an SVG file.");
      const of = v.of === "text" ? `text("${words(v)}", ${amt(v, "s")})` : v.of === "file" ? `svg(${String(v.file).replace("WIDTH", () => amt(v, "w"))})` : String(v.of), d = amt(v, "d");
      return { src: each(c, [...m.keys()], (e, i) => m.get(i)!.reduce((x, s) => step(x, `.wrap(${of}, ${pt(onGrid(s))}, ${dir(s.n)}, ${v.cut === "in" ? d : back(d)}${n(v, "a") ? `, ${amt(v, "a")}` : ""})`), e)), label: `${v.cut === "in" ? "Cut" : "Raised"} ${v.of === "text" ? "words" : "a drawing"} on ${c.spots.length === 1 ? "a face" : `${c.spots.length} faces`}`, pick: picks(c, m) };
    } },
  { id: "DELETEFACE", short: ["DF", "HEAL"], label: "Delete a face", icon: "deleteFace", about: "Close a hole or a pocket, or take off a boss or a rounding", group: "Shape", need: "face", more: true, fields: [],
    run: (c) => { const m = byPart(c, "face"); return { src: each(c, [...m.keys()], (e, i) => { const l = m.get(i)!; return step(e, l.length === 1 ? `.delete_face(${pt(l[0].p)}, ${dir(l[0].n)})` : `.delete_face([${l.map((s) => `[${pt(s.p)}, ${dir(s.n)}]`).join(", ")}])`); }), label: `Deleted ${c.spots.length === 1 ? "a face" : `${c.spots.length} faces`}`, pick: picks(c, m) }; } },
  { id: "THICKEN", short: ["TK"], label: "Thicken a face", icon: "thicken", about: "A plate or a skin as thick as you say, from the faces you click", group: "Shape", need: "face", more: true, fields: [{ key: "d", label: "Thick", kind: "len", def: 2, hint: "" }],
    run: (c, v) => {
      if (!n(v, "d")) stop("Say how thick. Below zero goes into the part.");
      const m = byPart(c, "face");
      return copies({ ...c, piece: null, sel: [...m.keys()] }, (e, i) => step(stands(c, i, e), `.thicken_face([${m.get(i)!.map((s) => `[${pt(s.p)}, ${dir(s.n)}]`).join(", ")}], ${amt(v, "d")})`), "skin", "Thickened a face of");
    } },
  { id: "FILLHOLES", short: ["VENT", "PERFORATE"], label: "Fill a face with holes", icon: "vent", about: "As many holes as fit, clear of the rim and of what is there", group: "Shape", need: "face", more: true,
    fields: [len("d", "Diameter", 4), len("step", "Every", 6), len("edge", "Clear of the rim", 2, 0), { key: "kind", label: "Pattern", kind: "choice", def: "hex", options: [["hex", "Staggered"], ["square", "In a grid"]] }, { key: "depth", label: "Depth", kind: "len", def: 0, min: 0, hint: "through" }],
    run: (c, v) => {
      const m = byPart(c, "face");
      if (c.spots.some((s) => !s.flat)) stop("Click a flat face.");
      if (!(n(v, "d") > 0)) stop("Diameter must be above zero.");
      if (n(v, "step") <= n(v, "d")) stop(`The holes would run into each other. Use more than ${E.num(n(v, "d"))} mm for Every.`);
      return { src: each(c, [...m.keys()], (e, i) => m.get(i)!.reduce((x, s) => step(x, `.fill_holes(${pt(s.p)}, ${dir(s.n)}, ${amts(v, "d", "step", "edge")}, "${v.kind}"${n(v, "depth") > 0 ? `, ${amt(v, "depth")}` : ""})`), e)), label: "Filled a face with holes", pick: picks(c, m) };
    } },
  { id: "MOVEFACE", short: ["MF"], label: "Move a face", icon: "moveFace", about: "Move flat faces, holes and bosses any way; what is next to them follows", group: "Shape", need: "face", more: true, fields: [len("x", "X", 5), len("y", "Y", 0), len("z", "Z", 0)],
    run: (c, v) => {
      const m = byPart(c, "face"), d: V3 = [n(v, "x"), n(v, "y"), n(v, "z")];
      if (d.every((x) => !x)) stop("Say how far to move it.");
      return { src: each(c, [...m.keys()], (e, i) => m.get(i)!.reduce((x, s) => step(x, `.move_face(${pt(s.p)}, ${dir(s.n)}, [${c.made?.(i) ? E.list3(way(c, i, d)) : amts(v, "x", "y", "z")}])`), e)), label: `Moved ${c.spots.length === 1 ? "a face" : `${c.spots.length} faces`}`, pick: picks(c, m) };
    } },
  { id: "DRAFT", short: ["TAPER"], label: "Draft angle", icon: "draft", about: "Lean the faces you click, so that the part comes out of a mould", group: "Shape", need: "face", more: true,
    fields: [{ key: "a", label: "Angle", kind: "angle", def: 2 }, { ...AXIS, label: "Pulled along", def: "z" } as Field, { key: "from", label: "Keeps its size at", kind: "choice", def: "lo", options: [["lo", "Low end"], ["hi", "High end"]] }],
    run: (c, v) => {
      const m = byPart(c, "face"), k = k3(v);
      if (!n(v, "a") || Math.abs(n(v, "a")) > 60) stop("Use an angle up to 60 degrees.");
      if (c.spots.some((s) => !s.flat)) stop("Only flat faces can lean. Let go of the round one.");
      return { src: each(c, [...m.keys()], (e, i) => {
        const b = c.boxOf(i) ?? stop("Choose a face of a part."), at = [...b.mid] as V3, back = c.made?.(i)?.in;
        at[k] = b[v.from === "hi" ? "hi" : "lo"][k];
        return step(e, `.draft([${m.get(i)!.map((s) => `[${pt(s.p)}, ${dir(s.n)}]`).join(", ")}], ${pt((back?.p(at) ?? at).map((x) => +x.toFixed(3)) as V3)}, ${dir(way(c, i, along(k, 1)))}, ${amt(v, "a")})`);
      }), label: `Leaned ${c.spots.length === 1 ? "a face" : `${c.spots.length} faces`} ${E.num(n(v, "a"))}°`, pick: picks(c, m) };
    } },
  { id: "RIB", short: ["WEB"], label: "Rib", icon: "rib", about: "A web between two corners, down to the part, to make it stiffer", group: "Shape", need: "corner", most: 2, more: true,
    fields: [{ key: "w", label: "Thick", kind: "len", def: 3 }, { key: "way", label: "Goes", kind: "choice", def: "-z", options: [["-z", "Down"], ["z", "Up"], ["-x", "To the left"], ["x", "To the right"], ["-y", "To the front"], ["y", "To the back"]] }],
    ask: (c) => (!c.spots.length ? "Click the corner or middle where it starts" : c.spots.length < 2 ? "Click where it ends" : null),
    run: (c, v) => {
      const [a, b] = c.spots, i = a.part, k = "xyz".indexOf(String(v.way).slice(-1)), d = along(k, String(v.way).startsWith("-") ? -1 : 1);
      if (a.part !== b.part) stop("Both ends have to be on one part.");
      if (!(n(v, "w") > 0)) stop("Thick must be above zero.");
      return { src: each(c, [i], (e) => step(e, `.rib([${pt(a.p)}, ${pt(b.p)}], ${dir(way(c, i, d))}, ${amt(v, "w")})`)), label: `Added a rib to ${said(c, i)}`, pick: [keepName(c, i)] };
    } },
  { id: "PLANE", short: ["WORKPLANE", "REFPLANE"], label: "Reference plane", icon: "plane", about: "A plane off a face, or halfway between two, to cut, mirror and mate with", group: "Shape", need: "face", most: 2, more: true, stands: true, fields: [len("d", "Off by", 10), { key: "name", label: "Name", kind: "text", def: "" }],
    run: (c, v) => {
      const [a, b] = c.spots;
      if (!c.spots.every((s) => s.flat)) stop("Click a flat face.");
      if (b && Math.abs(dot(a.n, b.n)) < 0.9999) stop("Those two faces are not parallel, so there is no plane halfway.");
      const p = b ? (a.p.map((x, k) => x + (a.n[k] * dot(a.n, b.p.map((y, j) => y - a.p[j]) as V3)) / 2) as V3) : a.p;
      return refer(c, "plane", String(v.name), p.map((x, k) => +(x + a.n[k] * n(v, "d")).toFixed(3)) as V3, a.n);
    } },
  { id: "AXIS", short: ["REFAXIS"], label: "Reference axis", icon: "axis", about: "The axis of a circle, or a line along a straight edge", group: "Shape", need: "edge", most: 1, more: true, stands: true, fields: [{ key: "name", label: "Name", kind: "text", def: "" }],
    run: (c, v) => { const l = lineOf(c.spots[0]) ?? stop("That edge is neither straight nor a circle."); return refer(c, "axis", String(v.name), l.p.map((x) => +x.toFixed(3)) as V3, unit(l.n)); } },
  { id: "SLICE", short: ["SL"], label: "Slice", icon: "slice", about: "Cut a part in two, to print it in pieces or drop a side", group: "Shape", need: "part",
    fields: [{ key: "axis", label: "Across", kind: "choice", def: "z", options: [["x", "X"], ["y", "Y"], ["z", "Z"], ["face", "A face"]] }, { key: "at", label: "At", kind: "percent", def: 50 }, { key: "off", label: "Off by", kind: "len", def: 0 }, { key: "keep", label: "Keep", kind: "choice", def: "both", options: [["both", "Both"], ["low", "Lower side"], ["high", "Upper side"]] }],
    show: (v) => ["axis", v.axis === "face" ? "off" : "at", "keep"],
    also: (v) => (v.axis === "face" ? "face" : null),
    run: (c, v) => {
      const i = only(c), b = own(c, i) ?? stop("Choose a part first."), k = Math.max(0, k3(v)), p = [...b.mid].map((x) => +x.toFixed(3)) as V3, f = v.axis === "face" ? c.spots.at(-1) ?? stop("Click the face or plane to cut along.") : null;
      if (f && !f.flat) stop("Click a flat face or a plane to cut along.");
      p[k] = +(b.lo[k] + ((b.hi[k] - b.lo[k]) * n(v, "at")) / 100).toFixed(3);
      const w = f && !n(v, "off") ? named(c, f, i) : null, on = f ? (f.p.map((x, j) => +(x + f.n[j] * n(v, "off")).toFixed(3)) as V3) : p;
      const side = (e: string, s: number) => step(e, `.keep_side(${w ? w.p : pt(on)}, ${f ? (w && s > 0 ? w.n : dir(f.n.map((x) => x * s) as V3)) : dir(along(k, s))})`);
      if (v.keep !== "both") return { src: each(c, [i], (e) => side(e, v.keep === "high" ? 1 : -1)), label: `Sliced ${said(c, i)}`, pick: [keepName(c, i)] };
      const base = c.names[i] === "Model" || c.names[i] === "Result" ? "model" : c.names[i], name = E.fresh(`${base} ${f ? "other side" : ["right", "back", "top"][k]}`, c.names);
      const two = E.duplicate(c.src, c.names, i, (e) => side(e, 1), name) ?? stop("That part cannot be sliced.");
      // The copy goes right after it, so the part itself keeps its number.
      const names = [...c.names.slice(0, i).concat(base), name, ...c.names.slice(i + 1)];
      return { src: each({ ...c, src: two, names }, [i], (e) => side(e, -1)), label: `Sliced ${said(c, i)} in two`, pick: [base, name] };
    } },

  { id: "UNION", short: ["UNI", "JOIN"], label: "Join", icon: "join", about: "Make one part of the chosen ones", group: "Combine", need: "parts", fields: [], run: (c) => both(c, "join", "Joined") },
  { id: "SUBTRACT", short: ["SU"], label: "Cut", icon: "subtract", about: "Cut the others from the first one chosen", group: "Combine", need: "parts", fields: [], run: (c) => both(c, "cut", "Cut") },
  { id: "INTERSECT", short: ["IN"], label: "Overlap", icon: "overlap", about: "Keep only where they overlap", group: "Combine", need: "parts", fields: [], run: (c) => both(c, "overlap", "Overlapped") },

  { id: "MATE", short: ["J", "CONSTRAIN", "3DMATE"], label: "Mate", icon: "mate", about: "Put a face of one part to a face of another, and keep it there", group: "Combine", need: "face", most: 2,
    fields: [{ key: "by", label: "Click", kind: "choice", def: "face", options: [["face", "Faces"], ["edge", "Edges and rims"]] }, { key: "kind", label: "How", kind: "choice", def: "auto", options: [["auto", "What fits the faces"], ["coincident", "Face to face"], ["flush", "In one plane, same way"], ["concentric", "On one axis"], ["distance", "A distance apart"], ["angle", "At an angle"], ["tangent", "Touching a round face"], ["parallel", "Parallel"], ["perpendicular", "Square to each other"], ["seated", "Centred in a mouth"], ["inline", "Along one line"]] }, { key: "d", label: "Apart", kind: "len", def: 5, min: 0 }, { key: "a", label: "Angle", kind: "angle", def: 90, min: 0 }, { key: "way", label: "Way", kind: "choice", def: "", options: [["", "This way"], ["flipped", "Turned round"]] }],
    show: (v) => ["by", ...(v.kind === "distance" ? ["d"] : v.kind === "angle" ? ["a"] : []), ...(["coincident", "flush", "angle"].includes(String(v.kind)) ? [] : ["way"])],
    aim: (v) => (v.by === "edge" ? "edge" : "face"),
    ask: (c, v) => { const it = v.by === "edge" ? "edge or rim" : "face"; return c.names.length < 2 ? "A mate needs two parts, and this model has one" : !c.spots.length ? `Click ${it === "face" ? "a face" : "an edge or rim"} of the part to bring over` : c.spots.length < 2 ? `Click the ${it} it goes to, on another part` : c.spots[0].part === c.spots[1].part ? "Both are on one part. Click another part" : null; },
    run: (c, v) => {
      // A part that is mated already stands the right way round, so faces that look the same way go in one plane.
      const [a, b] = c.spots, set = !!c.looks && dot(c.looks[0], c.looks[1]) > 0.99 && A.mated(c.src, c.names[a.part] ?? "");
      if (a.part < 0) stop("A plane or an axis cannot be brought over. Click the part's face first, then the plane.");
      const kind = v.kind === "auto" ? A.offers(a, b, set)[0]?.kind ?? stop("These two do not go together. Try two rims, two straight edges, or two faces.") : String(v.kind);
      const name = (s: Spot) => (s.part < 0 ? "ground" : c.names[s.part]), value = kind === "distance" ? n(v, "d") : kind === "angle" ? n(v, "a") : undefined;
      if ([a, b].some((s) => s.part >= 0 && c.names.filter((x) => x === c.names[s.part]).length > 1)) stop(`Two parts are called "${c.names[a.part]}" or "${name(b)}". Rename one first, so that the mate knows which it means.`);
      const [p, na] = A.place(a, c.outs?.[0]), to = A.place(b, c.outs?.[1]);
      // Two mouths look at each other, as a peg looks into its hole.
      const at: [V3, V3] = [p, kind === "seated" ? (na.map((x) => -x) as V3) : na], flips = !["coincident", "flush", "angle"].includes(kind);
      return { src: E.append(c.src, A.mate(kind, name(a), at, name(b), to, value, flips && v.way === "flipped")), label: `Mated ${name(a)} and ${b.part < 0 ? b.key.slice(1) : name(b)}`, pick: [name(a)] };
    } },

  { id: "MOVE", short: ["M"], label: "Move", icon: "move", about: "Move by exact distances", group: "Arrange", need: "part", fields: [len("x", "X", 10), len("y", "Y", 0), len("z", "Z", 0)],
    run: (c, v) => ({ src: sums(v, "x", "y", "z") && !c.piece && !chosen(c).some((i) => c.made?.(i)) ? each(c, chosen(c), (e) => step(e, `.move(${amts(v, "x", "y", "z")})`)) : carry(c, { move: [n(v, "x"), n(v, "y"), n(v, "z")] }), label: `Moved ${what(c)}`, pick: keepAll(c) }) },
  { id: "ROTATE", short: ["RO", "3R"], label: "Turn", icon: "turn", about: "Turn around its middle by an exact angle", group: "Arrange", need: "part", fields: [{ ...AXIS, label: "Around", def: "z" } as Field, { key: "a", label: "Angle", kind: "angle", def: 90 }],
    run: (c, v) => ({ src: carry(c, { turn: along(k3(v), n(v, "a")) }), label: `Turned ${what(c)} ${E.num(n(v, "a"))}°`, pick: keepAll(c) }) },
  { id: "SCALE", short: ["SC"], label: "Scale", icon: "scale", about: "By a percentage, or until a side has the size you want", group: "Arrange", need: "part",
    fields: [{ key: "by", label: "To", kind: "choice", def: "pct", options: [["pct", "Percent"], ["0", "Width"], ["1", "Depth"], ["2", "Height"]] }, { key: "k", label: "Percent", kind: "percent", def: 200 }, len("s", "Size", 50)],
    show: (v) => ["by", v.by === "pct" ? "k" : "s"],
    run: (c, v) => {
      const b = c.piece ? { lo: c.piece.placed.min, hi: c.piece.placed.max } : own(c, only(c)) ?? stop("Choose a part first.");
      const k = v.by === "pct" ? n(v, "k") / 100 : n(v, "s") / (b.hi[+v.by] - b.lo[+v.by]);
      if (!(k > 0) || k > 1000) stop("That is not a size.");
      return { src: carry(c, { scale: k }), label: `Scaled ${what(c)} to ${E.num(k * 100)}%`, pick: keepAll(c) };
    } },
  { id: "COPY", short: ["CO", "CP"], label: "Copy", icon: "copy", about: "A copy, moved by exact distances", group: "Arrange", need: "part", fields: [len("x", "X", 30), len("y", "Y", 0), len("z", "Z", 0)],
    run: (c, v) => {
      const d: V3 = [n(v, "x"), n(v, "y"), n(v, "z")];
      if (c.piece) return { src: P.twin(c.src, c.piece.mark, E.moved(P.textOf(c.src, c.piece.mark), P.turnScript(c.piece.placed, d))), label: `Copied ${what(c)}`, pick: undefined };
      return copies(c, (e, i) => (sums(v, "x", "y", "z") ? step(stands(c, i, e), `.move(${amts(v, "x", "y", "z")})`) : E.moved(stands(c, i, e), d)), "copy", "Copied");
    } },
  { id: "MIRROR", short: ["MI", "MIRROR3D"], label: "Mirror", icon: "mirror", about: "A mirrored copy, or the part itself flipped", group: "Arrange", need: "part",
    fields: [{ ...AXIS, label: "Across" } as Field, { key: "about", label: "Around", kind: "choice", def: "bed", options: [["bed", "The middle of the bed"], ["self", "Its own middle"], ["face", "A face or plane"]] }, { key: "keep", label: "Keep", kind: "choice", def: "both", options: [["both", "Both"], ["one", "Only the mirrored"]] }],
    show: (v) => [...(v.about === "face" ? [] : ["axis"]), "about", "keep"],
    also: (v) => (v.about === "face" ? "face" : null),
    run: (c, v) => {
      const k = k3(v) as 0 | 1 | 2, both = v.keep === "both";
      if (v.about === "face") {
        const s = c.spots.at(-1) ?? stop("Click the face to mirror across.");
        if (!s.flat) stop("Click a flat face to mirror across.");
        const across = (e: string, i: number) => { const w = named(c, s, i); return step(e, `.mirror(${w.p}, ${w.n})`); };
        // The other side of one shape is joined to it; it stays one part.
        return both ? copies(c, across, "mirrored", "Mirrored") : { src: each(c, chosen(c), across), label: `Mirrored ${what(c)}`, pick: keep(c) };
      }
      const flip = (e: string, i: number, b: Box | null) => { const f = E.mirrored(e, k); return v.about === "self" && b ? E.moved(f, along(k, 2 * b.mid[k])) : f; };
      if (!both && v.about === "bed" && chosen(c).some((i) => c.made?.(i))) stop("Mates place this part, so mirror it around its own middle, or keep both.");
      return both ? copies(c, (e, i) => flip(stands(c, i, e), i, c.boxOf(i)), "mirrored", "Mirrored") : { src: each(c, chosen(c), (e, i) => flip(e, i, own(c, i))), label: `Mirrored ${what(c)}`, pick: keep(c) };
    } },
  { id: "ARRAY", short: ["AR", "ARRAYRECT"], label: "Rows", icon: "pattern", about: "Copies in rows and columns", group: "Arrange", need: "part", fields: [{ key: "nx", label: "Across", kind: "num", def: 3, min: 1 }, len("dx", "Every", 25), { key: "ny", label: "Back", kind: "num", def: 1, min: 1 }, len("dy", "Every", 25), { key: "nz", label: "Up", kind: "num", def: 1, min: 1 }, len("dz", "Every", 25), SKIP],
    show: (v) => ["nx", ...(n(v, "nx") > 1 ? ["dx"] : []), "ny", ...(n(v, "ny") > 1 ? ["dy"] : []), "nz", ...(n(v, "nz") > 1 ? ["dz"] : []), ...([n(v, "nx"), n(v, "ny"), n(v, "nz")].filter((x) => x > 1).length === 1 ? ["skip"] : [])],
    run: (c, v) => {
      const many = [0, 1, 2].map((k) => Math.max(1, Math.round(n(v, `n${"xyz"[k]}`)))), total = many[0] * many[1] * many[2];
      if (total < 2) stop("Use at least two copies.");
      if (total > 2000) stop("That is more than 2000 copies.");
      const one = many.filter((m) => m > 1).length === 1, turned = (i: number, d: V3) => (c.piece ? P.turnScript(c.piece.placed, d) : way(c, i, d)).map((x) => +x.toFixed(4) + 0) as V3;
      const plain = (i: number) => !c.piece && !c.made?.(i);
      const f = (e: string, i = -1) => many.reduce((x, m, k) => (m > 1 && plain(i) && sums(v, `d${"xyz"[k]}`) ? step(x, `.repeat(${m}, ${[0, 1, 2].map((j) => (j === k ? amt(v, `d${"xyz"[k]}`) : "0")).join(", ")}${one ? left(v) : ""})`) : m > 1 ? E.patterned(x, { row: turned(i, along(k, n(v, `d${"xyz"[k]}`))) }, m, one ? left(v) : "") : x), e);
      return { src: c.piece ? P.setSpan(c.src, c.piece.mark, f(P.textOf(c.src, c.piece.mark))) : each(c, chosen(c), f), label: `${total} of ${what(c)}`, pick: keepAll(c) };
    } },
  { id: "ARRAYPOLAR", short: ["AP"], label: "Around", icon: "around", about: "Copies spread around an axis", group: "Arrange", need: "part", fields: [{ key: "n", label: "Copies", kind: "num", def: 6, min: 2 }, { key: "about", label: "Around", kind: "choice", def: "bed", options: [["bed", "The middle of the bed"], ["face", "A round face or edge"]] }, SKIP],
    also: (v) => (v.about === "face" ? "face" : null),
    run: (c, v) => {
      const f = (e: string, i: number) => { if (v.about !== "face") return E.patterned(e, { around: true }, n(v, "n"), left(v)); const a = axisOf(c, i); return step(e, `.around(${Math.round(n(v, "n"))}, ${a.p}, ${a.n}${left(v)})`); };
      return { src: c.piece ? P.setSpan(c.src, c.piece.mark, f(P.textOf(c.src, c.piece.mark), c.piece.placed.part)) : each(c, chosen(c), f), label: `${n(v, "n")} of ${what(c)} around ${v.about === "face" ? "an axis" : "the middle"}`, pick: keepAll(c) };
    } },
  { id: "ARRAYPATH", short: ["AA", "PATHARRAY"], label: "Along an edge", icon: "path", about: "Copies spread along an edge you click", group: "Arrange", need: "part", more: true, fields: [{ key: "n", label: "Copies", kind: "num", def: 5, min: 2 }, { key: "turn", label: "They", kind: "choice", def: "keep", options: [["keep", "Keep their direction"], ["turn", "Turn with the edge"]] }, SKIP],
    show: (v) => ["n", "turn", ...(v.turn === "turn" ? [] : ["skip"])],
    also: () => "edge",
    run: (c, v) => {
      const s = c.spots.at(-1) ?? stop("Click the edge to follow."), i = c.piece ? c.piece.placed.part : only(c), b = c.piece ? { mid: [0, 1, 2].map((k) => (c.piece!.placed.min[k] + c.piece!.placed.max[k]) / 2) as V3 } : own(c, i)!;
      let l = strung(s.pts, b.mid);
      if (l.length > 60) l = strung(s.pts, b.mid, 0.3);
      if (l.length < 2 || l.length > 200) stop("That edge is too short or too crooked to follow.");
      const f = (e: string) => step(e, `.along([${l.map((p) => pt((c.piece ? P.toScript(c.piece.placed, p) : p).map((x) => +x.toFixed(3) + 0) as V3)).join(", ")}], ${Math.round(n(v, "n"))}${v.turn === "turn" ? `, "turn"` : left(v)})`);
      return { src: c.piece ? P.setSpan(c.src, c.piece.mark, f(P.textOf(c.src, c.piece.mark))) : each(c, [i], f), label: `${n(v, "n")} of ${what(c)} along an edge`, pick: keepAll(c) };
    } },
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
        return E.moved(e, way(c, i, along(k, to - from)));
      }), label: `Aligned ${what(c)}`, pick: keep(c) };
    } },
  { id: "DISTRIBUTE", short: ["DI"], label: "Space out", icon: "spread", about: "Equal gaps between the chosen parts", group: "Arrange", need: "parts", fields: [AXIS, { key: "gap", label: "Gap", kind: "len", def: 5, min: 0 }],
    run: (c, v) => {
      const k = k3(v), l = [...chosen(c)].sort((a, b) => c.boxOf(a)!.lo[k] - c.boxOf(b)!.lo[k]);
      let at = c.boxOf(l[0])!.hi[k] + n(v, "gap");
      return { src: each(c, l.slice(1), (e, i) => { const b = c.boxOf(i)!, d = at - b.lo[k]; at += b.hi[k] - b.lo[k] + n(v, "gap"); return E.moved(e, way(c, i, along(k, d))); }), label: `Spaced out ${what(c)}`, pick: keep(c) };
    } },
  { id: "DROP", short: ["BED"], label: "Set on the bed", icon: "bed", about: "Lower or lift parts until they stand on the bed", group: "Arrange", need: "part", fields: [],
    run: (c) => ({ src: each(c, chosen(c), (e, i) => E.moved(e, way(c, i, [0, 0, -c.boxOf(i)!.lo[2]]))), label: `Set ${what(c)} on the bed`, pick: keep(c) }) },
  ...SHEET_TOOLS,
];
/** A named plane or axis, written before the shapes so that they can use it. */
function refer(c: Ctx, kind: "plane" | "axis", given: string, p: V3, d: V3): Did {
  const taken = [...c.src.matchAll(/\bref_(?:plane|axis)\s*\(\s*"([^"]*)"/g)].map((m) => m[1]), name = E.fresh(given.replace(/["\\]/g, "").trim() || cap(kind), taken);
  const words = new Set(c.src.match(/[A-Za-z_]\w*/g)), base = name.toLowerCase().replace(/\W+/g, "_").replace(/^(?=\d)|^_+$/, "ref_");
  let id = base;
  for (let k = 2; words.has(id) || /^(let|const|fn|if|else|for|in|while|loop|do|until|return|true|false|this|switch|private|import|export|as|global|throw|try|catch|break|continue|static|var|new)$/.test(id); k++) id = `${base}_${k}`;
  const list = steps(c.src), first = list.find((s) => !["size", "table", "ref", "check", "fn"].includes(s.kind)), at = first ? first.start : c.src.length;
  const line = `let ${id} = ref_${kind}("${name}", ${pt(p)}, ${dir(d)});`;
  return { src: first ? `${c.src.slice(0, at)}${line}\n${c.src.slice(at)}` : E.append(c.src, line), label: `Added the ${kind} ${name}`, pick: [] };
}
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
const keepAll = (c: Ctx) => (c.piece ? undefined : keep(c));

function edges(c: Ctx, how: string, v: Values, did: string): Did {
  if (!(n(v, "r") > 0)) stop("Use a size above zero.");
  const m = byPart(c, "edge");
  return { src: each(c, [...m.keys()], (e, i) => step(e, `.${how}([${m.get(i)!.map((s) => pt(s.p)).join(", ")}], ${amt(v, "r")})`)), label: `${did} ${c.spots.length === 1 ? "an edge" : `${c.spots.length} edges`}`, pick: picks(c, m) };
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
  { id: "CATALOGUE", short: ["CAT", "BOLT", "LIBRARY"], label: "Catalogue", about: "Screws, bearings, motors and other standard parts" }, { id: "BOM", short: ["BILL"], label: "Bill of materials", about: "Count what the model is made of" }, { id: "STEPS", short: ["PLAY"], label: "Building steps", about: "Play how it goes together" }, { id: "DRAG", short: ["DR"], label: "Drag parts", about: "Move parts as far as their mates let them" },
  { id: "INSERT", short: ["I", "PLACE"], label: "Insert a model", about: "Bring another Tessel model in as parts of this one" }, { id: "EXPLODE", short: ["X", "3DEXPLODE"], label: "Pull apart", about: "Show the parts away from each other" }, { id: "CLEARANCE", short: ["INTERFERE"], label: "Check clearance", about: "Where parts run into each other or come too close" },
  { id: "TABLE", short: ["CONFIG"], label: "Configurations", about: "Sets of sizes for one model" }, { id: "THICKNESS", short: ["WALL"], label: "Wall thickness", about: "Colour the model by how thick it is" }, { id: "DRAFTCHECK", short: ["DRAFTANGLE"], label: "Draft check", about: "Colour the faces that would stick in a mould" }, { id: "CURVATURE", short: ["CURVE"], label: "Curvature", about: "Colour the model by how tightly it bends" },
  { id: "CORNERS", short: ["CORNER"], label: "Choose corners", about: "Clicks choose corners, middles and centres" }, { id: "KEYS", short: ["SHORTCUTS"], label: "Keyboard shortcuts", about: "See them, or change them" },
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
export function parse(line: string, unit = 1, names: Record<string, number> = {}): { id: string; values: Values; given: boolean } | null {
  const m = line.trim().match(/^(\S+)\s*(.*)$/), id = m && byName.get(m[1].toUpperCase());
  if (!m || !id) return null;
  const t = toolOf(id), values: Values = {};
  if (!t || !m[2]) return { id, values, given: false };
  const words = m[2].match(/"[^"]*"|[^\s,]+/g) ?? [];
  const rest = t.fields.filter((f) => f.kind !== "choice" && f.kind !== "file");
  for (const w of words) {
    const pick = t.fields.find((f) => f.kind === "choice" && f.options.some(([v, l]) => [v, l].some((x) => x.toLowerCase() === w.toLowerCase())));
    if (pick && pick.kind === "choice") { values[pick.key] = pick.options.find(([v, l]) => [v, l].some((x) => x.toLowerCase() === w.toLowerCase()))![0]; continue; }
    const f = rest.shift();
    if (!f) return null;
    if (f.kind === "text") { values[f.key] = w.replace(/"/g, ""); continue; }
    const x = Number(w.replace(/(mm|in|%|°)$/, ""));
    if (!Number.isFinite(x)) { try { Object.assign(values, typed(values, f.key, sum(w, names, f.kind === "len" ? unit : 1))); } catch { return null; } continue; }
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
