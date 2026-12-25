/**
 * Sheet metal and frames in the Design tab: the tools that write them into the
 * script, and the settings of one that is already there.
 */
import * as E from "./edits.ts";
import type { Spot, V3 } from "./spots.ts";
import type { Ctx, Did, Field, Tool, Values } from "./tools.ts";

const n = (v: Values, k: string) => Number(v[k]);
const stop = (why: string): never => { throw new Error(why); };
const pt = (p: V3) => `[${E.list3(p.map((x) => +x.toFixed(3)) as V3)}]`;
const q = (s: string) => `"${s.replace(/["\\\n\r]/g, "").trim()}"`;
const len = (key: string, label: string, def: number, more: { min?: number; hint?: string } = {}): Field => ({ key, label, kind: "len", def, ...more });
const pick = (key: string, label: string, options: [string, string][], def = options[0][0]): Field => ({ key, label, kind: "choice", def, options });
const above = (v: Values, ...l: [string, string][]) => { for (const [k, label] of l) if (!(n(v, k) > 0)) stop(`${label} must be above zero.`); };

/** One part's expression changed, from the faces or edges picked on it. */
function step(c: Ctx, word: string, f: (s: Spot[]) => string): Did {
  const s = c.spots, i = s[0]?.part ?? -1;
  if (i < 0) stop("That is a reference, not a part. Click the part itself.");
  if (s.some((x) => x.part !== i)) stop("Work on one part at a time.");
  return add(c, i, word, f(s));
}
function add(c: Ctx, i: number, word: string, steps: string): Did {
  const t = E.locate(c.src, c.names, i);
  if (!t.ok) return stop(t.why);
  const name = c.names[i];
  return { src: E.rewrite(c.src, t.target, { expr: `${E.wrap(t.target.expr)}${steps}` }), label: `${word} ${name === "Model" || name === "Result" ? "the model" : name}`, pick: [name] };
}
const one = (c: Ctx) => (c.sel.length ? c.sel[0] : c.names.length === 1 ? 0 : stop("Choose a part first."));

/** Set down where it was clicked, or in front of what is there. */
function place(c: Ctx, base: string, solid: string, deep: number, label: string): Did {
  const at = c.at ?? { p: E.beside(c.all?.lo ?? null, c.all?.hi ?? null, deep), n: [0, 0, 1] as V3 };
  const [x, y, z] = at.n, deg = (r: number) => (r * 180) / Math.PI, tilt = deg(Math.acos(Math.max(-1, Math.min(1, z))));
  const stood = tilt < 0.01 ? solid : `${solid}.rotate(0, ${E.num(tilt)}, ${E.num(tilt > 179.99 ? 0 : deg(Math.atan2(y, x)))})`;
  const r = E.addPart(c.src, c.names, base, E.placedAt(stood, at.p));
  return { src: r.src, label, pick: [r.name] };
}

/** The middle of a flat face, and its own two directions with how far it reaches along each. */
export function laid(s: Spot): { mid: V3; long: V3; short: V3 } {
  const [x, y, z] = s.n, up = Math.abs(z) > 0.999, l = Math.hypot(x, y) || 1;
  const u: V3 = up ? [1, 0, 0] : [-y / l, x / l, 0], w: V3 = [y * u[2] - z * u[1], z * u[0] - x * u[2], x * u[1] - y * u[0]];
  const reach = [u, w].map((d) => { let lo = Infinity, hi = -Infinity; for (let i = 0; i < s.pts.length; i += 3) { const t = s.pts[i] * d[0] + s.pts[i + 1] * d[1] + s.pts[i + 2] * d[2]; lo = Math.min(lo, t); hi = Math.max(hi, t); } return { lo, hi, size: hi - lo }; });
  const off = [u, w].map((d, k) => (reach[k].lo + reach[k].hi) / 2 - (s.p[0] * d[0] + s.p[1] * d[1] + s.p[2] * d[2]));
  const mid = s.p.map((v, k) => v + u[k] * off[0] + w[k] * off[1]) as V3;
  return reach[0].size >= reach[1].size ? { mid, long: u, short: w } : { mid, long: w, short: u };
}
const LINE: Field[] = [pick("run", "Bend line", [["across", "Across it"], ["along", "Along it"]]), pick("at", "At", [["mid", "Middle"], ["click", "Where clicked"]]), len("off", "Shifted by", 0)];
const MOVES = pick("moves", "Which side moves", [["auto", "Smaller side moves"], ["a", "One side"], ["b", "Other side"]]);
/** The two points of a bend line on a face, and the side that is to move. */
function bendLine(f: Spot, v: Values): { line: string; moves: string | null } {
  if (!f.flat) stop("Click a flat face of the sheet.");
  const l = laid(f), d = v.run === "along" ? l.long : l.short, side = v.run === "along" ? l.short : l.long;
  const p = (v.at === "click" ? f.p : l.mid).map((x, k) => x + side[k] * n(v, "off")) as V3, far = (d: V3, by: number) => p.map((x, k) => x + d[k] * by) as V3;
  return { line: `${pt(p)}, ${pt(far(d, 10))}`, moves: v.moves === "auto" ? null : pt(far(side, v.moves === "a" ? 10 : -10)) };
}
const said = (l: [string, string | null][]) => l.filter((x) => x[1] !== null).map(([k, s]) => `${k}: ${s}`).join(", ");
const map = (l: [string, string | null][]) => { const s = said(l); return s ? `, #{ ${s} }` : ""; };
const UP = pick("dir", "Which way", [["up", "Up"], ["down", "Down"]]);
const angle = (v: Values) => n(v, "a") * (v.dir === "down" ? -1 : 1);

export const PROFILES = [
  "SHS 20x20x2", "SHS 25x25x2", "SHS 30x30x2", "SHS 40x40x3", "SHS 50x50x3", "SHS 60x60x4", "SHS 80x80x4", "SHS 100x100x5",
  "RHS 40x20x2", "RHS 50x30x3", "RHS 60x40x3", "RHS 80x40x3", "RHS 100x50x4",
  "CHS 21.3x2.6", "CHS 26.9x2.6", "CHS 33.7x3.2", "CHS 42.4x3.2", "CHS 48.3x3.2", "CHS 60.3x3.2",
  "L 30x30x3", "L 40x40x4", "L 50x50x5", "L 60x60x6", "UPE 80", "UPE 100", "UPE 120", "IPE 80", "IPE 100", "IPE 120", "HEA 100", "HEA 120",
  "T-slot 20x20", "T-slot 30x30", "T-slot 40x40", "T-slot 80x40",
];
const KINDS: Record<string, string> = { SHS: "Square tube", RHS: "Rectangular tube", CHS: "Round tube", L: "Angle", UPE: "Channel", IPE: "I beam", HEA: "Wide beam", "T-slot": "Aluminium extrusion" };
/** "SHS 40x40x3" as "Square tube 40x40x3". */
export const plainly = (p: string) => { const [k, ...rest] = p.split(" "); return KINDS[k] ? `${KINDS[k]} ${["UPE", "IPE", "HEA"].includes(k) ? `${k} ` : ""}${rest.join(" ")}` : p; };
const PROFILE = pick("profile", "Profile", [...PROFILES.map((p) => [p, plainly(p)] as [string, string]), ["own", "Another size"]], "SHS 40x40x3");
const OWN: Field = { key: "own", label: "Size", kind: "text", def: "SHS 45x45x3" };
const profile = (v: Values) => (v.profile === "own" ? String(v.own).trim() || stop("Type the size, such as SHS 45x45x3.") : String(v.profile));
/** How wide a square or round bar is; other bars have two widths. */
export function across(p: string): number | null {
  const m = p.trim().match(/^(SHS|CHS|T-slot|rod)\s*([\d.]+)(?:\s*x\s*([\d.]+))?.*?(\s+in)?$/i);
  if (!m || (/^t-slot$/i.test(m[1]) && m[3] !== undefined && m[2] !== m[3])) return null;
  return +m[2] * (m[4] ? 25.4 : 1);
}
const JOINTS: [string, string][] = [["mitre", "Mitred"], ["butt", "Butted"], ["cope", "Coped"]];

const near = (c: Ctx) => (c.spots.length ? null : "Click near where the bars meet");
export const SHEET_TOOLS: Tool[] = [
  { id: "SHEET", short: ["SM", "SHEETMETAL"], label: "Sheet metal", icon: "fold", about: "A bent sheet: an angle, a channel, a tray, or a flat sheet to add bends to", group: "Create", need: "place", more: true,
    fields: [pick("form", "Shape", [["angle", "Angle"], ["channel", "Channel"], ["tray", "Tray"], ["flat", "Flat"]]), len("x", "Width", 80), len("y", "Depth", 60), len("h", "Wall", 30), len("t", "Thickness", 2), len("r", "Bend radius", 0, { min: 0, hint: "as thick" })],
    show: (v) => ["form", "x", "y", ...(v.form === "flat" ? [] : ["h"]), "t", "r"],
    run: (c, v) => {
      above(v, ["x", "Width"], ["y", "Depth"], ["t", "Thickness"], ...(v.form === "flat" ? [] : [["h", "Wall"] as [string, string]]));
      const [x, y] = [n(v, "x") / 2, n(v, "y") / 2], to: V3[] = { flat: [], angle: [[x, 0, 0]], channel: [[x, 0, 0], [-x, 0, 0]], tray: [[x, 0, 0], [-x, 0, 0], [0, y, 0], [0, -y, 0]] }[String(v.form)] as V3[];
      const s = `sheet_metal(rect(${E.num(2 * x)}, ${E.num(2 * y)}), ${E.num(n(v, "t"))}${map([["radius", n(v, "r") > 0 ? E.num(n(v, "r")) : null]])})${to.map((p) => `.flange(${pt(p)}, ${E.num(n(v, "h"))})`).join("")}`;
      return place(c, { flat: "sheet", angle: "bracket", channel: "channel", tray: "tray" }[String(v.form)]!, s, 2 * y, "Added sheet metal");
    } },
  { id: "TOSHEET", short: ["ASSHEET"], label: "Turn into sheet metal", icon: "layers", about: "A sketch pulled to a thickness, or a solid as thick everywhere, becomes a sheet that unfolds", group: "Shape", need: "part", more: true,
    fields: [len("r", "Bend radius", 0, { min: 0, hint: "as thick" }), pick("corner", "Corners", [["closed", "Closed corners"], ["overlap", "Overlapping"], ["open", "Open"]])],
    run: (c, v) => {
      const i = one(c), t = E.locate(c.src, c.names, i);
      if (!t.ok) return stop(t.why);
      const e = t.target.expr.trim();
      if (calls(e).length) stop("It is sheet metal already.");
      const how = map([["radius", n(v, "r") > 0 ? E.num(n(v, "r")) : null], ["corner", v.corner === "closed" ? null : q(String(v.corner))]]);
      // A sketch pulled up is a flat sheet of its own outline.
      const at = e.lastIndexOf(".extrude("), end = at < 0 ? -1 : E.shut(e, at + 8), inside = end === e.length - 1 ? split(e.slice(at + 9, end)) : [];
      const flat = at > 0 && inside.length === 1 && E.isChain(e.slice(0, at));
      return { src: E.rewrite(c.src, t.target, { expr: flat ? `sheet_metal(${e.slice(0, at)}, ${inside[0]}${how})` : `as_sheet(${e}${how})` }), label: `Turned ${c.names[i]} into sheet metal`, pick: [c.names[i]] };
    } },
  { id: "FLANGE", short: ["FL"], label: "Flange", icon: "fold", about: "Bend up a wall along the straight edges you click", group: "Sheet", need: "edge",
    fields: [len("h", "Height", 20), { key: "a", label: "Angle", kind: "angle", def: 90 }, UP, pick("at", "Stands", [["inside", "Within the outline"], ["outside", "Outside it"], ["bend", "Bend starts at the edge"]]), pick("wide", "How wide", [["full", "Whole edge"], ["part", "Part of it"], ["ends", "Short of the ends"]]), len("w", "Width", 20), len("i", "One end", 5, { min: 0 }), len("j", "Other end", 5, { min: 0 }), len("r", "Bend radius", 0, { min: 0, hint: "as the part" })],
    show: (v) => ["h", "a", "dir", "at", "wide", ...(v.wide === "part" ? ["w"] : v.wide === "ends" ? ["i", "j"] : []), "r"],
    run: (c, v) => {
      above(v, ["h", "Height"], ["a", "Angle"]);
      const a = angle(v), how: [string, string | null][] = [["at", v.at === "inside" ? null : q(String(v.at))], ["width", v.wide === "part" ? E.num(n(v, "w")) : null], ["inset", v.wide === "ends" ? `[${E.num(n(v, "i"))}, ${E.num(n(v, "j"))}]` : null], ["radius", n(v, "r") > 0 ? E.num(n(v, "r")) : null]];
      const more = said(how) ? map([["angle", a === 90 ? null : E.num(a)], ...how]) : a === 90 ? "" : `, ${E.num(a)}`;
      return step(c, "Added a flange to", (s) => s.map((x) => `.flange(${pt(x.p)}, ${E.num(n(v, "h"))}${more})`).join(""));
    } },
  { id: "HEM", short: [], label: "Hem", icon: "round", about: "Fold an edge back on itself, for a safe or stiff edge", group: "Sheet", need: "edge",
    fields: [pick("kind", "Kind", [["closed", "Closed"], ["open", "Open"], ["teardrop", "Teardrop"], ["rolled", "Rolled"]]), len("l", "Length", 8), len("g", "Opening", 0, { min: 0, hint: "usual" })],
    show: (v) => ["kind", "l", ...(v.kind === "closed" ? [] : ["g"])],
    run: (c, v) => { above(v, ["l", "Length"]); return step(c, "Hemmed", (s) => s.map((x) => `.hem(${pt(x.p)}, ${E.num(n(v, "l"))}${v.kind === "closed" ? "" : `, ${q(String(v.kind))}${n(v, "g") > 0 ? `, ${E.num(n(v, "g"))}` : ""}`})`).join("")); } },
  { id: "BEND", short: ["BENDLINE"], label: "Bend", icon: "bevel", about: "Bend a flat part along a line across it", group: "Sheet", need: "face", most: 1,
    fields: [{ key: "a", label: "Angle", kind: "angle", def: 90 }, UP, ...LINE, MOVES],
    run: (c, v) => { above(v, ["a", "Angle"]); return step(c, "Bent", ([f]) => { const l = bendLine(f, v); return `.fold(${l.line}, ${l.moves ? `#{ angle: ${E.num(angle(v))}, moves: ${l.moves} }` : E.num(angle(v))})`; }); } },
  { id: "JOG", short: ["JOGGLE"], label: "Jog", icon: "slice", about: "A step up or down across a flat part, to lie over another sheet", group: "Sheet", need: "face", most: 1,
    fields: [len("h", "Step", 5), UP, ...LINE, MOVES],
    run: (c, v) => { above(v, ["h", "Step"]); return step(c, "Jogged", ([f]) => { const l = bendLine(f, v); return `.jog(${l.line}, ${E.num(n(v, "h") * (v.dir === "down" ? -1 : 1))}${map([["moves", l.moves]])})`; }); } },
  { id: "TABS", short: ["TAB"], label: "Tabs", icon: "pattern", about: "Tabs that stick out of an edge, to go through slots in another part", group: "Sheet", need: "edge", most: 1,
    fields: [{ key: "n", label: "Tabs", kind: "num", def: 2, min: 1 }, len("w", "Width", 10), len("o", "Sticks out", 2)],
    run: (c, v) => { above(v, ["w", "Width"], ["o", "Sticks out"], ["n", "Tabs"]); return step(c, "Added tabs to", ([e]) => `.tabs(${pt(e.p)}, ${Math.round(n(v, "n"))}, ${E.num(n(v, "w"))}, ${E.num(n(v, "o"))})`); } },
  { id: "SLOTS", short: ["SLOTSFOR"], label: "Slots", icon: "subtract", about: "Cut the first part you choose where the second passes through it", group: "Sheet", need: "parts",
    fields: [len("g", "Gap", 0.1, { min: 0 })],
    run: (c, v) => {
      const [a, b] = c.sel.slice(0, 2).map((i) => c.names[i]);
      if (c.sel.length > 2) stop("Choose two parts: the sheet, then the one that goes through it.");
      if (a === b || c.names.filter((x) => x === a || x === b).length > 2) stop("Two parts have the same name. Rename one first.");
      // At the end, where both are made.
      return { src: E.append(c.src, `redo(${q(a)}, made(${q(a)}).slots_for(made(${q(b)}), ${E.num(n(v, "g"))}));`), label: `Cut slots in ${a}`, pick: [a] };
    } },

  { id: "FRAME", short: ["WELDMENT"], label: "Frame", icon: "cube", about: "Standard bars along lines, cut to meet, with a cut list", group: "Create", need: "place", more: true,
    fields: [pick("form", "Shape", [["table", "Table"], ["ring", "Rectangle"], ["box", "Box"], ["bar", "One bar"]]), PROFILE, OWN, len("x", "Width", 600), len("y", "Depth", 400), len("z", "Height", 700), pick("size", "Sizes", [["out", "Sizes are outside"], ["mid", "Between middles of bars"]]), pick("joint", "Joints", JOINTS), pick("caps", "Ends", [["no", "Open ends"], ["yes", "Capped ends"]])],
    show: (v) => ["form", "profile", ...(v.profile === "own" ? ["own"] : []), "x", ...(v.form === "bar" ? [] : ["y"]), ...(v.form === "table" || v.form === "box" ? ["z"] : []), ...(v.form === "bar" ? [] : ["size", "joint"]), ...(/^(SHS|RHS|CHS)/i.test(profile({ own: "SHS", ...v })) && (v.form === "table" || v.form === "bar") ? ["caps"] : [])],
    run: (c, v) => {
      const p = profile(v), form = String(v.form), tall = form === "table" || form === "box", wide = form === "bar" ? 0 : v.size === "mid" ? 0 : across(p) ?? stop("Outside sizes work for square and round bars. Choose Between middles for this one.");
      above(v, ["x", "Width"], ...(form === "bar" ? [] : [["y", "Depth"] as [string, string]]), ...(tall ? [["z", "Height"] as [string, string]] : []));
      const [x, y] = [n(v, "x") - wide, n(v, "y") - wide].map((s) => s / 2), z = n(v, "z") - wide / 2, low = wide / 2;
      if (form !== "bar" && (x <= wide || y <= wide || (tall && z - low <= wide))) stop("That is too small for these bars.");
      const ring = (h: number) => `[${([[-x, -y, h], [x, -y, h], [x, y, h], [-x, y, h], [-x, -y, h]] as V3[]).map(pt).join(", ")}]`;
      const legs = (from: number, to: number) => `[${([[-x, -y], [x, -y], [x, y], [-x, y]]).map(([a, b]) => `[${pt([a, b, from])}, ${pt([a, b, to])}]`).join(", ")}]`;
      const how = map([["joint", form === "bar" || v.joint === "mitre" ? null : q(String(v.joint))]]);
      let s = form === "bar" ? `frame(${q(p)}, [${pt([-n(v, "x") / 2, 0, 0])}, ${pt([n(v, "x") / 2, 0, 0])}])`
        : form === "ring" ? `frame(${q(p)}, ${ring(low)}${how})` : `frame(${q(p)}, ${ring(z)}${how}).bars(${q(p)}, ${legs(form === "table" ? 0 : low, z)})${form === "box" ? `.bars(${q(p)}, ${ring(low)})` : ""}`;
      if (v.caps === "yes" && (form === "table" || form === "bar") && /^(SHS|RHS|CHS)/i.test(p)) s += ".caps(3)";
      return place(c, form === "table" ? "table" : form === "bar" ? "bar" : "frame", s, n(v, "y"), "Added a frame");
    } },
  { id: "BAR", short: ["ADDBAR"], label: "Add a bar", icon: "plus", about: "A bar between two others of a frame", group: "Sheet", need: "face", most: 2,
    fields: [{ ...PROFILE, def: "same", options: [["same", "Same as the frame"], ...(PROFILE as { options: [string, string][] }).options] } as Field, OWN, pick("runs", "Runs", [["square", "Square to the second"], ["points", "As clicked"]])],
    show: (v) => ["profile", ...(v.profile === "own" ? ["own"] : []), "runs"],
    ask: (c) => (!c.spots.length ? "Click the bar where it starts" : c.spots.length < 2 ? "Click the bar where it ends" : null),
    run: (c, v) => step(c, "Added a bar to", ([a, b]) => {
      const f = frames(c.src, c.names, a.part), p = v.profile === "same" ? f?.profile ?? stop("Choose a profile: the script does not say which one the frame has.") : profile(v);
      return `.bars(${q(p)}, [${pt(a.p)}, ${pt(b.p)}], #{ between: ${q(String(v.runs))} })`;
    }) },
  { id: "JOINT", short: ["MITRE", "COPE"], label: "Frame joint", icon: "join", about: "How the bars are cut where they meet. When butted, the bar you click runs on", group: "Sheet", need: "face", most: 1, ask: near,
    fields: [pick("kind", "Joint", [...JOINTS, ["none", "Not cut"]])],
    run: (c, v) => step(c, "Changed a joint of", ([s]) => `.joint(${pt(s.p)}, ${q(String(v.kind))}${v.kind === "butt" ? `, ${pt(s.p)}` : ""})`) },
  { id: "GUSSET", short: [], label: "Gusset", icon: "rib", about: "Plates in the corners where bars meet", group: "Sheet", need: "face", most: 1, ask: near,
    fields: [len("s", "Side", 60), len("t", "Thickness", 5)],
    run: (c, v) => { above(v, ["s", "Side"], ["t", "Thickness"]); return step(c, "Added a gusset to", ([s]) => `.gusset(${pt(s.p)}, ${E.num(n(v, "s"))}, ${E.num(n(v, "t"))})`); } },
  { id: "CAPS", short: ["ENDCAPS"], label: "End caps", icon: "bed", about: "Close the open ends of the tubes with plates", group: "Sheet", need: "part", fields: [len("t", "Thickness", 3)],
    run: (c, v) => { above(v, ["t", "Thickness"]); return add(c, one(c), "Capped", `.caps(${E.num(n(v, "t"))})`); } },
  { id: "TURNBAR", short: [], label: "Turn a bar", icon: "turn", about: "Turn a bar about its own length, such as an angle or a channel", group: "Sheet", need: "face", most: 1, fields: [{ key: "a", label: "By", kind: "angle", def: 90 }],
    run: (c, v) => (n(v, "a") ? step(c, "Turned a bar of", ([s]) => `.turned(${pt(s.p)}, ${E.num(n(v, "a"))})`) : stop("Say how far to turn it.")) },
];

// ---- What is written already ----

/** A call in the script: where it is, and its values as written. */
export type Call = { name: string; open: number; end: number; args: string[] };
function split(s: string): string[] {
  const out: string[] = [];
  let depth = 0, from = 0;
  for (let i = 0; i < s.length; i++) {
    const e = E.skip(s, i);
    if (e >= 0) { i = e - 1; continue; }
    if ("([{".includes(s[i])) depth++; else if (")]}".includes(s[i])) depth--;
    else if (s[i] === "," && !depth) { out.push(s.slice(from, i)); from = i + 1; }
  }
  out.push(s.slice(from));
  return out.map((x) => x.trim());
}
/** Every place that starts a sheet or a frame. */
export function calls(src: string, names = "sheet_metal|as_sheet"): Call[] {
  const out: Call[] = [], start = new RegExp(`(${names})\\s*\\(`, "y");
  for (let i = 0; i < src.length; i++) {
    const e = E.skip(src, i);
    if (e >= 0) { i = e - 1; continue; }
    if (/[\w.]/.test(src[i - 1] ?? "")) continue;
    start.lastIndex = i;
    const m = start.exec(src);
    if (!m) continue;
    const open = i + m[0].length - 1, end = E.shut(src, open);
    if (end > 0) out.push({ name: m[1], open, end, args: split(src.slice(open + 1, end)) });
  }
  return out;
}
/** The one that part `i` starts from, when the script leaves no doubt. */
export function root(src: string, names: string[], i: number, what?: string): Call | null {
  const all = calls(src, what), t = E.locate(src, names, i);
  if (!t.ok || t.target.kind === "late") return all.length === 1 && names.length === 1 ? all[0] : null;
  const st = t.target.stmt, own = all.filter((c) => c.open > st.start && c.end < st.end);
  if (own.length) return own.length === 1 ? own[0] : null;
  // Made in a variable before.
  const v = t.target.expr.match(/^\s*\(*\s*(\w+)/)?.[1];
  if (!v) return null;
  const set = new RegExp(`^(let\\s+)?${v}\\s*=(?!=)`), made = E.statements(src).filter((s) => s.start < st.start && set.test(s.text));
  const found = all.filter((c) => made.some((s) => c.open > s.start && c.end < s.end));
  return found.length === 1 ? found[0] : null;
}
/** The settings in #{ ... }, as written. */
export function settings(c: Call): Record<string, string> {
  const m = c.args.at(-1)?.match(/^#\{([\s\S]*)\}$/);
  return m ? Object.fromEntries(split(m[1]).filter(Boolean).map((s) => { const k = s.indexOf(":"); return [s.slice(0, k).trim(), s.slice(k + 1).trim()]; })) : {};
}
const write = (src: string, c: Call, args: string[]) => `${src.slice(0, c.open + 1)}${args.join(", ")}${src.slice(c.end)}`;
/** The script with settings changed; null takes one out. */
export function setTo(src: string, c: Call, change: Record<string, string | null>): string {
  const now = { ...settings(c), ...change } as Record<string, string | null>, s = said(Object.entries(now));
  const args = /^#\{/.test(c.args.at(-1) ?? "") ? c.args.slice(0, -1) : c.args;
  return write(src, c, s ? [...args, `#{ ${s} }`] : args);
}
/** The script with the value in place `k` of a call changed. */
export const setArg = (src: string, c: Call, k: number, to: string) => write(src, c, c.args.map((a, i) => (i === k ? to : a)));
export const number = (s: string | undefined) => (s !== undefined && /^-?\d+(\.\d+)?$/.test(s) ? Number(s) : null);
export const word = (s: string | undefined) => s?.match(/^"([^"]*)"$/)?.[1] ?? null;

/** What part `i` starts from when it is a frame, with its profile when that is written out. */
export function frames(src: string, names: string[], i: number): { call: Call; profile: string | null } | null {
  const c = root(src, names, i, "frame");
  return c && { call: c, profile: word(c.args[0]) };
}
/** Another profile for the whole frame: every bar of the old size changes. */
export function reprofile(src: string, c: Call, from: string, to: string, all: Call[] = barsAfter(src, c)): string {
  const same = [c, ...all].filter((x) => word(x.args[0]) === from).sort((a, b) => b.open - a.open);
  return same.reduce((s, x) => { const at = s.indexOf(q(from), x.open); return at < 0 || at > x.end ? s : s.slice(0, at) + q(to) + s.slice(at + from.length + 2); }, src);
}
/** The .bars(...) calls between this frame and the next. */
function barsAfter(src: string, c: Call): Call[] {
  const next = calls(src, "frame").find((f) => f.open > c.open)?.open ?? src.length, out: Call[] = [];
  for (let i = c.end; i < next; i++) {
    const e = E.skip(src, i);
    if (e >= 0) { i = e - 1; continue; }
    const m = src.slice(i, i + 24).match(/^\.bars\s*\(/);
    if (!m) continue;
    const open = i + m[0].length - 1, end = E.shut(src, open);
    if (end > 0) out.push({ name: "bars", open, end, args: split(src.slice(open + 1, end)) });
  }
  return out;
}

/** The script that shows part `i` folded to `k`, for the view only. Null when it cannot be told which part that is. */
export function foldedTo(src: string, names: string[], i: number, k: number): string | null {
  const name = names[i], t = E.locate(src, names, i);
  if (!t.ok || names.filter((x) => x === name).length > 1) return null;
  // Without a name it is the last expression; anything else is done after all that is cut later.
  return t.target.kind === "final" || t.target.kind === "var" ? E.rewrite(src, t.target, { expr: `${E.wrap(t.target.expr)}.folded(${E.num(k)})` }) : E.append(src, `redo(${q(name)}, made(${q(name)}).folded(${E.num(k)}));`);
}

/** A shop's bend table, a bend a line: inside radius, angle, value. Spaces, commas or tabs between. */
export function readTable(text: string): { rows: [number, number, number][] } | { why: string } {
  const rows: [number, number, number][] = [];
  for (const [i, l] of text.split("\n").entries()) {
    if (!l.trim()) continue;
    const v = (l.match(/[^\s,;]+/g) ?? []).map(Number);
    if (v.length !== 3 || v.some((x) => !Number.isFinite(x))) return { why: `Line ${i + 1} needs three numbers: radius, angle and value.` };
    rows.push(v as [number, number, number]);
  }
  return rows.length ? { rows } : { why: "Type at least one line: radius, angle and value." };
}
export const tableText = (s: string | undefined) => (s?.match(/\[[^[\]]*\]/g) ?? []).map((r) => r.slice(1, -1).split(",").map((x) => x.trim()).join("  ")).join("\n");

// ---- What the core sends ----

export type Work = { part: number; kind: "sheet"; thickness: number; radius: number; bends: number } | { part: number; kind: "frame"; members: number; nodes: V3[] };
export type BendLine = { n: number; at: [[number, number], [number, number]][]; angle: number; up: boolean; radius: number; allowance: number; deduction: number; k: number; kind: string };
export type Flat = { rings: [number, number][][]; lines: BendLine[]; lo: [number, number]; hi: [number, number]; thickness: number; area_mm2: number; cut_mm: number; starts: number; overlap_mm2: number; rule: string; notes: string[] };
export type Cut = { profile: string; count: number; length: number; angles: [number, number]; how: string; coped: [boolean, boolean]; kg_each: number; members: number[]; too_long: boolean };
export type Stock = { profile: string; bars: number[][]; used_mm: number; waste_mm: number; waste_pct: number; fewest: boolean; kg: number; listed: boolean };
export type CutList = { bar_mm: number; kerf_mm: number; cuts: Cut[]; stock: Stock[]; plates: { kind: string; count: number; thickness: number; size: [number, number] }[]; kg: number; notes: string[] };

/** A path for the pattern, y turned over because a screen counts downwards. */
export const outline = (f: Flat) => f.rings.map((r) => `M${r.map(([x, y]) => `${+x.toFixed(2)} ${+(f.hi[1] + f.lo[1] - y).toFixed(2)}`).join("L")}Z`).join("");
