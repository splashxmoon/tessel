/** What can be read and changed on an object, for the panel, CHPROP and QSELECT alike. */
import { amount, colour, deg, LTYPES, JUST, NAMED, rad, type Doc, type Engine } from "./commands.ts";
import * as G from "./geom.ts";
import type { Ent, P } from "./geom.ts";
import { readFinish, readFrame, readWeld, writeFrame } from "./gdt.ts";

type V = string | number;
export type Prop = { n: string; v: V; /** Null when the value makes no sense for it. */ set?: (v: V) => Ent | null; list?: string[]; kind?: "deg" | "mm" | "area" | "text" | "lines" };
const own = "By layer";
/** Layer, colour and the like, which every object has. */
export function common(e: Ent, doc: Doc): Prop[] {
  return [
    { n: "Layer", v: e.layer, list: doc.layers.map((l) => l.name), set: (v) => (doc.layers.some((l) => l.name === v) ? { ...e, layer: String(v) } : null) },
    { n: "Colour", v: e.color === null ? own : (Object.entries(NAMED).find(([, h]) => h === e.color)?.[0] ?? e.color), kind: "text", set: (v) => { const c = v === own ? null : colour(String(v)); return c === undefined ? null : { ...e, color: c }; } },
    { n: "Line type", v: e.ltype ?? own, list: [own, ...Object.keys(LTYPES)], set: (v) => ({ ...e, ltype: v === own ? null : String(v) }) },
    { n: "Line weight", v: e.lw ?? own, set: (v) => (v === own || /^bylayer$/i.test(String(v)) ? { ...e, lw: null } : +v >= 0 ? { ...e, lw: +v } : null) },
    { n: "Dash size", v: e.lts ?? 1, set: (v) => (+v > 0 ? { ...e, lts: +v === 1 ? undefined : +v } : null) },
  ];
}
/** What this kind of object has besides. */
export function propsOf(e: Ent, doc: Doc): Prop[] {
  const at = (key: "a" | "b" | "c" | "at", l: string): Prop[] => { const p = (e as unknown as Record<string, P>)[key]; return [0, 1].map((i) => ({ n: `${l} ${"XY"[i]}`, v: p[i], kind: "mm" as const, set: (v: V) => ({ ...e, [key]: i ? [p[0], +v] : [+v, p[1]] }) as Ent })); };
  const up = (v: V, f: (n: number) => Ent) => (+v > 0 ? f(+v) : null), area: Prop[] = G.isClosed(e) ? [{ n: "Area", v: G.area(e), kind: "area" }] : [], long: Prop = { n: "Length", v: G.length(e), kind: "mm" };
  const styled = (): Prop[] => (e.t === "dim" || e.t === "leader" || e.t === "sym" || e.t === "table" ? [{ n: "Style", v: e.style ?? "Standard", list: Object.keys(doc.dims), set: (v) => (doc.dims[v] ? { ...e, style: String(v), h: undefined } : null) }, { n: "Text height", v: e.h ?? doc.dims[e.style ?? "Standard"]?.h ?? G.STANDARD.h, kind: "mm", set: (v) => up(v, (h) => ({ ...e, h })) }] : []);
  switch (e.t) {
    case "line": { const l = G.dist(e.a, e.b), w = G.angle(e.a, e.b); return [...at("a", "Start"), ...at("b", "End"), { n: "Length", v: l, kind: "mm", set: (v) => up(v, (n) => ({ ...e, b: G.polar(e.a, w, n) })) }, { n: "Angle", v: deg(G.norm(w)), kind: "deg", set: (v) => ({ ...e, b: G.polar(e.a, rad(+v), l) }) }]; }
    case "circle": return [...at("c", "Centre"), { n: "Radius", v: e.r, kind: "mm", set: (v) => up(v, (r) => ({ ...e, r })) }, { n: "Diameter", v: e.r * 2, kind: "mm", set: (v) => up(v, (d) => ({ ...e, r: d / 2 })) }, { ...long, n: "Around" }, ...area];
    case "arc": return [...at("c", "Centre"), { n: "Radius", v: e.r, kind: "mm", set: (v) => up(v, (r) => ({ ...e, r })) }, { n: "From", v: deg(e.s), kind: "deg", set: (v) => ({ ...e, s: G.norm(rad(+v)) }) }, { n: "To", v: deg(e.e), kind: "deg", set: (v) => ({ ...e, e: G.norm(rad(+v)) }) }, long];
    case "ellipse": { const R = G.len(e.major); return [...at("c", "Centre"), { n: "First half axis", v: R, kind: "mm", set: (v) => up(v, (n) => ({ ...e, major: G.mul(e.major, n / R), ratio: (e.ratio * R) / n })) }, { n: "Second half axis", v: R * e.ratio, kind: "mm", set: (v) => up(v, (n) => ({ ...e, ratio: n / R })) }, { n: "Angle", v: deg(G.norm(Math.atan2(e.major[1], e.major[0]))), kind: "deg", set: (v) => ({ ...e, major: G.polar([0, 0], rad(+v), R) }) }, long, ...area]; }
    case "text": return [{ n: "Text", v: e.text, kind: "lines", set: (v) => ({ ...e, text: String(v) }) }, ...(e.tag ? [{ n: "Tag", v: e.tag, kind: "text" as const, set: (v: V) => (String(v).trim() ? { ...e, tag: String(v).trim() } : null) }] : []), ...at("at", "Position"), { n: "Height", v: e.h, kind: "mm", set: (v) => up(v, (h) => ({ ...e, h })) }, { n: "Angle", v: deg(e.rot), kind: "deg", set: (v) => ({ ...e, rot: rad(+v) }) }, { n: "Sits on", v: e.just ?? "L", list: JUST, set: (v) => ({ ...e, just: v as G.Just }) }, { n: "Wraps at", v: e.w ?? 0, kind: "mm", set: (v) => (+v >= 0 ? { ...e, w: +v || undefined } : null) }];
    case "dim": return [{ n: "Measures", v: G.measure(e), kind: e.kind === "angular" ? "deg" : "mm" }, { n: "Text", v: e.text ?? "<>", kind: "text", set: (v) => ({ ...e, text: v === "<>" || v === "" ? undefined : String(v) }) }, ...(e.tol ? [{ n: "Tolerance", v: { equal: "Plus or minus", apart: "Two values", limits: "Limits", basic: "Basic", ref: "Reference", fit: e.tol.fit ?? "Fit" }[e.tol.k] }, ...(e.tol.k === "equal" || e.tol.k === "apart" || e.tol.k === "limits" ? [{ n: e.tol.k === "equal" ? "Plus and minus" : "Upper", v: e.tol.up ?? 0, set: (v: V) => (+v > (e.tol!.k === "equal" ? 0 : (e.tol!.low ?? 0)) ? ({ ...e, tol: { ...e.tol!, up: +v } } as Ent) : null) }, ...(e.tol.k === "equal" ? [] : [{ n: "Lower", v: e.tol.low ?? 0, set: (v: V) => (+v < (e.tol!.up ?? 0) ? ({ ...e, tol: { ...e.tol!, low: +v } } as Ent) : null) }])] : [])] : []), ...styled()];
    case "leader": return [{ n: "Text", v: e.text, kind: "lines", set: (v) => ({ ...e, text: String(v) }) }, ...(e.thread ? [{ n: "Thread", v: e.thread }] : []), ...(e.tol ? [{ n: "Tolerance", v: { equal: "Plus or minus", apart: "Two values", limits: "Limits", basic: "Basic", ref: "Reference", fit: e.tol.fit ?? "Fit" }[e.tol.k] }] : []), ...styled()];
    case "hatch": return [{ n: "Pattern", v: e.pattern, list: Object.keys(G.PATTERNS), set: (v) => ({ ...e, pattern: String(v) }) }, { n: "Spacing", v: e.scale, set: (v) => up(v, (n) => ({ ...e, scale: n })) }, { n: "Angle", v: deg(e.angle), kind: "deg", set: (v) => ({ ...e, angle: rad(+v) }) }, { n: "Area", v: G.area(e), kind: "area" }];
    case "sym": return [{ n: "Says", v: e.text, kind: "lines", set: (v) => { try { const t = String(v); if (e.kind === "frame") return { ...e, text: writeFrame(readFrame(t)) }; if (e.kind === "finish") readFinish(t); if (e.kind === "weld") readWeld(t); return { ...e, text: t }; } catch { return null; } } }, ...at("at", "Position"), ...styled()];
    case "table": return [{ n: "Title", v: e.title ?? "", kind: "text", set: (v) => ({ ...e, title: String(v) || undefined }) }, { n: "Rows", v: e.rows.length }, ...at("at", "Position"), ...styled()];
    case "insert": if (doc.blocks[e.name]?.view) { const v = doc.blocks[e.name].view!; return [{ n: "View", v: v.title }, { n: "Scale", v: v.scale }, { n: "Shows", v: v.late ? `Out of date: ${v.late}` : "The model as it is" }, ...at("at", "Position")]; } return [{ n: "Name", v: e.name, list: Object.keys(doc.blocks).filter((n) => !doc.blocks[n].view), set: (v) => (doc.blocks[v] ? { ...e, name: String(v) } : null) }, ...Object.entries(e.attrs ?? {}).map(([k, v]): Prop => ({ n: k, v, kind: "text", set: (x) => ({ ...e, attrs: { ...e.attrs, [k]: String(x) } }) })), ...at("at", "Position"), { n: "Scale", v: e.scale, set: (v) => up(v, (n) => ({ ...e, scale: n })) }, { n: "Angle", v: deg(e.rot), kind: "deg", set: (v) => ({ ...e, rot: rad(+v) }) }];
    case "point": return at("at", "Position");
    case "xline": return [...at("a", "Through").map((p, i) => ({ ...p, set: (v: V) => { const d: P = i ? [0, +v - e.a[1]] : [+v - e.a[0], 0]; return { ...e, a: G.add(e.a, d), b: G.add(e.b, d) }; } })), { n: "Angle", v: deg(G.norm(G.angle(e.a, e.b))), kind: "deg", set: (v) => ({ ...e, b: G.polar(e.a, rad(+v), 1) }) }];
    case "pline": return [{ n: "Corners", v: e.pts.length }, { n: "Closed", v: e.closed ? "Yes" : "No", list: ["Yes", "No"], set: (v) => ({ ...e, closed: v === "Yes" }) }, { n: "Width", v: e.w ?? 0, kind: "mm", set: (v) => (+v >= 0 ? { ...e, w: +v || undefined } : null) }, long, ...area];
    case "spline": return [{ n: "Points", v: e.pts.length }, { n: "Closed", v: e.closed ? "Yes" : "No", list: ["Yes", "No"], set: (v) => ({ ...e, closed: v === "Yes" }) }, long, ...area];
  }
}
export const allProps = (e: Ent, doc: Doc) => [...common(e, doc), ...propsOf(e, doc)];
/** Give one property to several objects; those without it stay as they are. Returns how many changed. */
export function setProp(E: Engine, ids: Set<number>, name: string, value: V): number {
  let n = 0;
  E.revise((e) => {
    if (!ids.has(e.id)) return e; const p = allProps(e, E.doc).find((x) => x.n === name); if (!p?.set) return e;
    let v = value; if (p.list) { const m = p.list.find((x) => x.toLowerCase() === String(v).toLowerCase()); if (m === undefined) return e; v = m; } else if (typeof p.v === "number" && typeof v === "string" && !/^by ?layer$/i.test(v)) { v = amount(v, E.doc.units.unit); if (Number.isNaN(v)) return e; }
    const x = p.set(v); if (x) n++; return x ? { ...x, id: e.id } : e;
  });
  return n;
}
/** The settings of a dimension style, in the order people meet them. */
export const STYLE_FIELDS: { k: keyof G.DimStyle; n: string; kind: "size" | "count" | "text" | "yes" | "list"; list?: [string, string][] }[] = [
  { k: "h", n: "Text height", kind: "size" }, { k: "arrow", n: "Arrow size", kind: "size" }, { k: "head", n: "Arrow", kind: "list", list: [["arrow", "Filled"], ["open", "Open"], ["tick", "Tick"], ["dot", "Dot"], ["none", "None"]] },
  { k: "over", n: "Text above the line", kind: "yes" }, { k: "gap", n: "Gap at the object", kind: "size" }, { k: "past", n: "Past the line", kind: "size" }, { k: "all", n: "Overall size", kind: "size" },
  { k: "kind", n: "Lengths as", kind: "list", list: [["decimal", "Decimals"], ["fraction", "Fractions"], ["feet", "Feet and inches"]] }, { k: "prec", n: "Decimals", kind: "count" }, { k: "aprec", n: "Angle decimals", kind: "count" }, { k: "zeros", n: "Keep ending zeros", kind: "yes" },
  { k: "pre", n: "Before the size", kind: "text" }, { k: "post", n: "After the size", kind: "text" }, { k: "times", n: "Multiply sizes by", kind: "size" },
  { k: "tol", n: "Tolerance", kind: "list", list: [["none", "None"], ["equal", "Plus or minus"], ["apart", "Two values"], ["limits", "Limits"]] }, { k: "up", n: "Upper", kind: "size" }, { k: "low", n: "Lower", kind: "size" },
];
/** A typed style setting, or undefined when it does not fit. */
export function styleValue(k: keyof G.DimStyle, s: string): G.DimStyle[typeof k] | undefined {
  const f = STYLE_FIELDS.find((x) => x.k === k)!, t = s.trim();
  if (f.kind === "text") return t; if (f.kind === "yes") return /^(y|yes|on|1)$/i.test(t) ? true : /^(n|no|off|0)$/i.test(t) ? false : undefined;
  if (f.kind === "list") return f.list!.find(([v, l]) => v === t.toLowerCase() || l.toLowerCase().startsWith(t.toLowerCase()))?.[0] as G.DimStyle["head"] | undefined;
  const n = amount(t); return Number.isFinite(n) && n >= 0 && (f.kind !== "count" || (Number.isInteger(n) && n <= 8)) && (n > 0 || !["h", "all", "times"].includes(k)) ? n : undefined;
}
