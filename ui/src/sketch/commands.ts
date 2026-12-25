/** Everything that can be done in a sketch. Each command asks for what it needs, one thing at a time. */
import * as G from "../draft/geom.ts";
import type { P, Shape } from "../draft/geom.ts";
import { take } from "./edges.ts";
import { outlinesOf } from "./bring.ts";
import { near, pin, without, type Ask, type Command, type Hit, type Reply, type Sketcher } from "./engine.ts";
import { find, geo, names, owner, round, rule, RULES, shape, size, soft, tips, unshape, where, type Doc, type Geo, type Rule, type Size } from "./model.ts";

type Entry = { label: string; short: string[]; about: string; group: "Draw" | "Change" | "Rules" | "Sizes"; run: (E: Sketcher) => Command | null };
const set = (ask: string, on: string[], s: Size) => rule(ask, on, { sizes: [s] });
const point = (msg: string, more: Partial<Ask> = {}): Ask => ({ k: "point", msg, ...more });
/** Commands that do their work at once ask for nothing. */
const now = (f: (E: Sketcher) => void) => (E: Sketcher) => { f(E); return null; };

// ---- Drawing ----

function* line(E: Sketcher): Command {
  const a: Reply = yield point("Start of the line");
  if (!a.p) return;
  let from = a.p, last = "", first = "", open: Reply | null = a, n = 0;
  for (;;) {
    const r: Reply = yield point(n ? "Next point, or Enter to stop" : "End of the line, or its length", { base: from, from: last || a.ref, way: true, opts: n > 1 ? ["Close"] : [], show: (x) => [{ t: "line", a: E.at(last) ?? from, b: x.p }] });
    const start = E.at(last) ?? from, home: P | null = first ? E.at(first) : null;
    const to = r.opt === "Close" ? home : r.p;
    if (!to) return;
    const id = E.fresh("line"), shut = !!first && (r.opt === "Close" || r.ref === first);
    const rules: Rule[] = [...(last ? [rule("coincident", [last, `${id}.start`])] : open ? pin(open, `${id}.start`) : []), ...(r.opt ? [rule("coincident", [`${id}.end`, first])] : pin(r, `${id}.end`, id)), ...(r.sizes ? [set("length", [id], r.sizes[0])] : [])];
    void E.add([geo(id, "line", [start, to])], rules);
    first ||= `${id}.start`; last = `${id}.end`; from = to; open = null; n++;
    // Back on something drawn before: the outline is done.
    if (shut) return;
  }
}
const box = (a: P, b: P): Shape => ({ t: "pline", pts: [a, [b[0], a[1]], b, [a[0], b[1]]], bulge: [0, 0, 0, 0], closed: true });
function* rectangle(E: Sketcher): Command {
  let r: Reply = yield point("First corner", { opts: ["Centre"] });
  const mid = !!r.opt;
  if (mid) r = yield point("Centre of the rectangle");
  if (!r.p) return;
  const at = r.p, other = (p: P): P => (mid ? G.sub(G.mul(at, 2), p) : at);
  const s: Reply = yield point("Opposite corner, or its size as 40,20", { base: at, from: r.ref, box: true, show: (x) => [box(other(x.p), x.p)] });
  if (!s.p) return;
  const b: P = mid && s.sizes ? G.add(at, G.mul(G.sub(s.p, at), 0.5)) : s.p, a = other(b), used: string[] = [], id = (k: string) => { const n = E.fresh(k, used); used.push(n); return n; };
  if (Math.abs(a[0] - b[0]) < 1e-9 || Math.abs(a[1] - b[1]) < 1e-9) return E.say("That has no width or no height.", true);
  const [w, x, y, z] = [id("line"), id("line"), id("line"), id("line")];
  const geos = [geo(w, "line", [a, [b[0], a[1]]]), geo(x, "line", [[b[0], a[1]], b]), geo(y, "line", [b, [a[0], b[1]]]), geo(z, "line", [[a[0], b[1]], a])];
  const rules = [...[[w, x], [x, y], [y, z], [z, w]].map(([p, q]) => rule("coincident", [`${p}.end`, `${q}.start`])), ...[w, y].map((n) => rule("horizontal", [n])), ...[x, z].map((n) => rule("vertical", [n]))];
  if (mid) { const d = id("diagonal"), c = id("middle"); geos.push({ ...geo(d, "line", [a, b]), guide: true }, { ...geo(c, "point", [at]), guide: true }); rules.push(rule("coincident", [`${d}.start`, `${w}.start`]), rule("coincident", [`${d}.end`, `${y}.start`]), rule("midpoint", [c, d]), ...pin(r, c)); } else rules.push(...pin(r, `${w}.start`));
  if (s.sizes) rules.push(set("length", [w], s.sizes[0]), set("length", [x], s.sizes[1] ?? s.sizes[0])); else rules.push(...pin(s, `${x}.end`));
  void E.add(geos, rules);
}
function* circle(E: Sketcher): Command {
  const c: Reply = yield point("Centre of the circle");
  if (!c.p) return;
  let wide = false, r: Reply;
  do {
    r = yield point(wide ? "Diameter" : "Radius, or a point on the circle", { base: c.p, from: c.ref, opts: wide ? ["Radius"] : ["Diameter"], show: (x) => [{ t: "circle", c: c.p!, r: G.dist(c.p!, x.p) }] });
    if (r.opt) wide = r.opt === "Diameter";
  } while (r.opt);
  if (!r.p) return;
  const id = E.fresh("circle"), v = r.sizes?.[0];
  void E.add([geo(id, "circle", [c.p], v ? (wide ? v.v / 2 : v.v) : G.dist(c.p, r.p))], [...pin(c, `${id}.centre`), ...(v ? [set(wide ? "diameter" : "radius", [id], v)] : r.ref ? [soft("on", r.ref, id)] : [])]);
}
/** The arc that leaves `a` the way `d` points and ends in `b`. */
export function runOn(a: P, d: P, b: P): Extract<Shape, { t: "arc" }> | null {
  const n = G.left(d), ab = G.sub(b, a), k = 2 * G.dot(ab, n);
  if (Math.abs(k) < 1e-9) return null;
  const r = G.dot(ab, ab) / k, c = G.add(a, G.mul(n, r));
  return { t: "arc", c, r: Math.abs(r), ...(r > 0 ? { s: G.norm(G.angle(c, a)), e: G.norm(G.angle(c, b)) } : { s: G.norm(G.angle(c, b)), e: G.norm(G.angle(c, a)) }) };
}
/** Which way a curve arrives at its end. */
function leaves(E: Sketcher, name: string): { id: string; d: P } | null {
  const p = E.at(name);
  for (const g of p ? E.touching(name) : []) {
    const [s] = tips(g), i = G.same(E.at(s)!, p!, 1e-6) ? 0 : 1;
    if (g.kind === "line") return { id: g.id, d: G.unit(G.sub(g.pts[i], g.pts[1 - i])) };
    if (g.kind === "arc") return { id: g.id, d: G.mul(G.left(G.unit(G.sub(p!, g.pts[0]))), i ? 1 : -1) };
  }
  return null;
}
function* arc(E: Sketcher): Command {
  const a: Reply = yield point("Start of the arc");
  if (!a.p) return;
  const on = a.ref ? leaves(E, a.ref) : null, free = on ? (p: P) => runOn(a.p!, on.d, p) : () => null;
  const b: Reply = yield point("End of the arc", { base: a.p, from: a.ref, show: (x) => [free(x.p) ?? { t: "line", a: a.p!, b: x.p }] });
  if (!b.p) return;
  const smooth = free(b.p);
  const c: Reply = yield point(smooth ? "A point it goes through, or Enter to run on smoothly" : "A point it goes through, or its radius", { base: G.mid(a.p, b.p), show: (x) => { const s = G.arc3(a.p!, x.p, b.p!); return s ? [s] : []; } });
  const v = c.sizes?.[0];
  let s: Shape | null = c.end ? smooth : null;
  if (v) {
    // The side the pointer is on, and the short way round.
    const h = G.dist(a.p, b.p) / 2, m = G.mid(a.p, b.p), n = G.left(G.unit(G.sub(b.p, a.p))), side = E.aimed && G.dot(G.sub(E.aimed.p, m), n) < 0 ? -1 : 1;
    if (v.v < h) return E.say(`The ends are ${G.fmt(h * 2)} apart, so the radius is at least ${G.fmt(h)}.`, true);
    s = G.arc3(a.p, G.add(m, G.mul(n, side * (v.v - Math.sqrt(v.v * v.v - h * h) || v.v))), b.p);
  } else if (c.p) s = G.arc3(a.p, c.p, b.p);
  if (!s) return c.end ? undefined : E.say("Those three points lie on one line.", true);
  const id = E.fresh("arc"), g = unshape(id, s)!, ahead = G.same(g.pts[1], a.p, 1e-6), [p, q] = ahead ? ["start", "end"] : ["end", "start"];
  void E.add([g], [...pin(a, `${id}.${p}`), ...pin(b, `${id}.${q}`), ...(c.end && on ? [rule("tangent", [on.id, id])] : []), ...(v ? [set("radius", [id], v)] : c.ref ? [soft("on", c.ref, id)] : [])]);
}
function* slot(E: Sketcher): Command {
  const a: Reply = yield point("Centre of one end");
  if (!a.p) return;
  const b: Reply = yield point("Centre of the other end, or how far apart", { base: a.p, from: a.ref, way: true, show: (x) => [{ t: "line", a: a.p!, b: x.p }] });
  if (!b.p) return;
  const u = G.unit(G.sub(b.p, a.p)), n = G.left(u), wide = (x: P) => Math.abs(G.dot(G.sub(x, a.p!), n));
  const make = (r: number) => { const k = G.mul(n, r), [p, q] = [a.p!, b.p!]; return { top: [G.sub(p, k), G.sub(q, k)], low: [G.add(q, k), G.add(p, k)], left: [p, G.add(p, k), G.sub(p, k)], right: [q, G.sub(q, k), G.add(q, k)] } as Record<string, P[]>; };
  const c: Reply = yield point("Radius of the ends", { base: a.p, show: (x) => { const m = make(wide(x.p)), l = (p: P[]): Shape => ({ t: "line", a: p[0], b: p[1] }); return wide(x.p) < 1e-6 ? [] : [l(m.top), l(m.low), shape(geo("", "arc", m.left)), shape(geo("", "arc", m.right))]; } });
  const r = c.sizes?.[0].v ?? (c.p ? wide(c.p) : 0);
  if (!(r > 1e-9)) return;
  const m = make(r), s = E.fresh("line"), t = E.fresh("line", [s]), x = E.fresh("arc"), y = E.fresh("arc", [x]);
  const level = (b.hints ?? []).filter((h) => h.on.includes("@")).map((h) => (h.on.length > 1 ? { ...h, on: h.on.map((o) => (o === "@" ? s : o)) } : { ask: h.ask, on: [`${x}.centre`, `${y}.centre`] }));
  void E.add([geo(s, "line", m.top), geo(t, "line", m.low), geo(x, "arc", m.left), geo(y, "arc", m.right)], [
    ...[[`${s}.start`, `${x}.end`], [`${s}.end`, `${y}.start`], [`${t}.start`, `${y}.end`], [`${t}.end`, `${x}.start`]].map((p) => rule("coincident", p)), ...[[s, x], [s, y], [t, y], [t, x]].map((p) => rule("tangent", p)), rule("equal", [x, y]),
    ...pin(a, `${x}.centre`), ...pin({ ...b, hints: b.hints?.filter((h) => !h.on.includes("@")) }, `${y}.centre`), ...level.map((h) => soft(h.ask, ...h.on)), ...(b.sizes ? [set("distance", [`${x}.centre`, `${y}.centre`], b.sizes[0])] : []), ...(c.sizes ? [set("radius", [x], c.sizes[0])] : []),
  ]);
}
function* polygon(E: Sketcher): Command {
  const n: Reply = yield { k: "num", msg: "Number of sides", def: 6 }, sides = Math.round(n.num?.v ?? 6);
  if (sides < 3 || sides > 60) return E.say("A polygon has 3 to 60 sides.", true);
  const c: Reply = yield point("Centre");
  if (!c.p) return;
  const at = (p: P, i: number) => G.polar(c.p!, G.angle(c.p!, p) + (i * G.TAU) / sides, G.dist(c.p!, p)), all = (p: P) => Array.from({ length: sides }, (_, i) => at(p, i));
  const r: Reply = yield point("A corner, or how far out the corners are", { base: c.p, from: c.ref, show: (x) => [{ t: "pline", pts: all(x.p), bulge: Array(sides).fill(0), closed: true }] });
  if (!r.p) return;
  const p = all(r.p), used: string[] = [], ids = p.map(() => { const x = E.fresh("line", used); used.push(x); return x; }), ring = E.fresh("circle");
  void E.add([...ids.map((id, i) => geo(id, "line", [p[i], p[(i + 1) % sides]])), { ...geo(ring, "circle", [c.p], G.dist(c.p, r.p)), guide: true }], [
    ...ids.map((id, i) => rule("coincident", [`${id}.end`, `${ids[(i + 1) % sides]}.start`])), ...ids.map((id) => rule("on", [`${id}.start`, ring])), rule("equal", ids), ...pin(c, `${ring}.centre`), ...(r.sizes ? [set("radius", [ring], r.sizes[0])] : pin(r, `${ids[0]}.start`)),
  ]);
}
function* ellipse(E: Sketcher): Command {
  const c: Reply = yield point("Centre of the ellipse");
  if (!c.p) return;
  const t: Reply = yield point("One tip", { base: c.p, from: c.ref, show: (x) => [{ t: "line", a: c.p!, b: x.p }] });
  if (!t.p) return;
  const n = G.left(G.unit(G.sub(t.p, c.p))), wide = (p: P) => Math.abs(G.dot(G.sub(p, c.p!), n)), make = (r: number) => geo("", "ellipse", [c.p!, t.p!], r);
  const r: Reply = yield point("How wide the other way, from the centre", { base: c.p, from: c.ref, show: (x) => (wide(x.p) > 1e-6 ? [shape(make(wide(x.p)))] : []) }), w = r.sizes?.[0].v ?? (r.p ? wide(r.p) : 0);
  if (!(w > 1e-9)) return;
  const id = E.fresh("ellipse");
  void E.add([{ ...make(w), id }], [...pin(c, `${id}.centre`), ...pin(t, `${id}.tip`)]);
}
function* spline(E: Sketcher): Command {
  const l: Reply[] = [];
  for (;;) {
    const r: Reply = yield point(l.length < 2 ? "A point the curve goes through" : "Next point, or Enter to stop", { base: l.at(-1)?.p, opts: l.length > 2 ? ["Close"] : [], show: (x) => (l.length ? [{ t: "spline", pts: [...l.map((q) => q.p!), x.p], closed: false }] : []) });
    if (r.p) { l.push(r); continue; }
    if (l.length < 2) return;
    const id = E.fresh("spline");
    void E.add([{ ...geo(id, "spline", l.map((q) => q.p!)), closed: r.opt === "Close" }], l.flatMap((q, i) => pin(q, `${id}.p${i + 1}`)));
    return;
  }
}
function* dot(E: Sketcher): Command {
  for (;;) { const r: Reply = yield point("Place a point"); if (!r.p) return; const id = E.fresh("point"); void E.add([geo(id, "point", [r.p])], pin(r, id)); }
}

/** Lines of the part for the sketch, each with a name of its own, without what is there already. */
export function taken(E: Pick<Sketcher, "doc" | "fresh">, list: Parameters<typeof take>[0][]): ReturnType<typeof take>[] {
  const used: string[] = [], seen = new Set(E.doc.geos.map((g) => JSON.stringify([g.kind, g.pts]))), made: ReturnType<typeof take>[] = [];
  for (const e of list) {
    const t = take(e, (k) => E.fresh(k, used)), k = JSON.stringify([t.geo.kind, t.geo.pts]);
    if (seen.has(k)) continue;
    seen.add(k); used.push(t.geo.id); made.push(t);
  }
  return made;
}
/** Edges of the part become lines and arcs of the sketch, held where they are. */
function* project(E: Sketcher): Command {
  if (!E.edges.length) return E.say("There is no part to take edges from.", true);
  for (;;) {
    const r: Reply = yield { k: "pick", edge: true, msg: "Click an edge of the part, or Enter to stop", opts: E.edges.some((e) => e.on) ? ["All in this plane"] : [] };
    const list = r.opt ? E.edges.filter((e) => e.on) : r.edge ? [r.edge] : [];
    if (!list.length) return;
    const made = taken(E, list);
    if (made.length) void E.add(made.map((m) => m.geo), made.map((m) => m.rule));
    if (r.opt) return;
  }
}

/** Where the part crosses the plane of the sketch. */
function crossed(E: Sketcher) {
  if (!E.cuts.length) return E.say("The part does not cross this plane.", true);
  const made = taken(E, E.cuts);
  if (!made.length) return E.say("Those lines are in the sketch already.");
  void E.add(made.map((m) => m.geo), made.map((m) => m.rule));
  E.say(`Added ${made.length} ${made.length === 1 ? "line" : "lines"} where the part crosses this plane.`);
}
/** Outlines from a DXF or an SVG file, held where the file has them. */
function bring(E: Sketcher) {
  const input = document.createElement("input");
  input.type = "file"; input.accept = ".dxf,.svg,image/svg+xml";
  input.onchange = () => void (async () => {
    const f = input.files?.[0];
    if (!f) return;
    try {
      const r = outlinesOf(await f.text(), /\.svg$/i.test(f.name) ? "svg" : "dxf", (k, used) => E.fresh(k, used));
      await E.add(r.geos, r.geos.map((g) => rule("fixed", [g.id])));
      E.say(`Brought in ${r.geos.length} ${r.geos.length === 1 ? "line" : "lines"} from ${f.name}.${r.said ? ` ${r.said}` : ""}`);
    } catch (e) { E.say((e as Error).message, true); }
  })();
  input.click();
}

// ---- Changing ----

const others = (d: Doc, id: string) => d.geos.filter((g) => g.id !== id && g.kind !== "point");
const cut = (d: Doc, h: Hit): Shape[] | null => { const g = d.geos.find((x) => x.id === h.id)!; return g.kind === "spline" || g.kind === "ellipse" ? null : G.trim(shape(g), h.p, others(d, h.id).map(shape)); };
/** The curve another now ends on, and the rule that keeps it there. */
function ends(d: Doc, id: string, name: string, p: P): Rule[] {
  for (const g of others(d, id)) { const t = tips(g).find((n) => G.same(where(d, n)!, p, 1e-6)); if (t) return [soft("coincident", name, t)]; }
  const g = others(d, id).find((x) => near(x, p).d < 1e-6);
  return g ? [soft("on", name, g.id)] : [];
}
/** A sketch without the piece of a curve under the pick. */
export function trimmed(E: Sketcher, h: Hit): Partial<Doc> | string {
  const d = E.doc, g = E.geo(h.id)!;
  if (g.kind === "spline" || g.kind === "ellipse") return "Lines, circles and arcs can be trimmed; a smooth curve or an ellipse cannot yet.";
  const left = cut(d, h);
  if (!left?.length) return without(d, new Set([g.id])) as Partial<Doc>;
  const [one, two] = left.map((s, i) => ({ ...unshape(i ? E.fresh(g.kind === "line" ? "line" : "arc") : g.id, s)!, guide: g.guide }));
  const kept = (p: P) => [...names(g)].find((n) => tips(g).includes(n) && G.same(where(d, n)!, p, 1e-6)), moved = tips(g).filter((n) => { const q = where({ ...d, geos: [one] }, n); return !q || !G.same(q, where(d, n)!, 1e-6); });
  const tail = two && kept(where({ ...d, geos: [two] }, `${two.id}.end`)!);
  // What was said about an end that is gone goes with it, and so does a length; a second piece takes over what was said about its own end.
  const rules = d.rules.flatMap((r): Rule[] => {
    if ((r.ask === "length" || r.ask === "midpoint" || (r.ask === "equal" && g.kind === "line")) && r.on.includes(g.id)) return [];
    if (!r.on.some((n) => moved.includes(n))) return [r];
    if (tail && r.on.includes(tail)) return [{ ...r, on: r.on.map((n) => (n === tail ? `${two.id}.end` : n)) }];
    const l = r.on.filter((n) => !moved.includes(n));
    return r.ask === "coincident" && l.length > 1 ? [{ ...r, on: l }] : [];
  });
  const fresh = (x: Geo) => tips(x).flatMap((n) => { const p = where({ ...d, geos: [x] }, n)!; return kept(p) ? [] : ends(d, g.id, n, p); });
  return { geos: [...d.geos.map((x) => (x.id === g.id ? one : x)), ...(two ? [two] : [])], rules: [...rules, ...fresh(one), ...(two ? [...fresh(two), ...(g.kind === "line" ? [soft("collinear", one.id, two.id)] : [soft("concentric", one.id, two.id), soft("equal", one.id, two.id)])] : [])] };
}
function* trim(E: Sketcher): Command {
  for (;;) {
    const r: Reply = yield { k: "pick", msg: "Click what to cut away, or Enter to stop", want: (h, g) => !h.point && g.kind !== "point", gone: (h) => { const g = E.geo(h.id)!; return g.kind === "spline" || g.kind === "ellipse" ? null : (G.trimmed(shape(g), h.p, others(E.doc, g.id).map(shape)) ?? shape(g)); } };
    if (!r.hit) return;
    const d = trimmed(E, r.hit);
    if (typeof d === "string") E.say(d, true); else void E.change(d);
  }
}
function* extend(E: Sketcher): Command {
  for (;;) {
    const r: Reply = yield { k: "pick", msg: "Click a line or arc near the end to make longer, or Enter to stop", want: (_, g) => g.kind === "line" || g.kind === "arc" };
    if (!r.hit) return;
    const d = E.doc, g = E.geo(r.hit.id)!, s = G.extend(shape(g), r.hit.p, others(d, g.id).map(shape)), n = s && unshape(g.id, s);
    if (!n) { E.say("Nothing lies ahead of that end.", true); continue; }
    const end = tips(g).find((t) => !G.same(where({ ...d, geos: [n] }, t)!, where(d, t)!, 1e-7));
    if (!end) continue;
    const rules = d.rules.flatMap((x) => { if (x.ask === "length" && x.on.includes(g.id)) return []; const l = x.on.filter((o) => o !== end); return l.length === x.on.length ? [x] : x.ask === "coincident" && l.length > 1 ? [{ ...x, on: l }] : []; });
    void E.change({ geos: d.geos.map((x) => (x.id === g.id ? { ...n, guide: g.guide } : x)), rules: [...rules, ...ends(d, g.id, end, where({ ...d, geos: [n] }, end)!)] });
  }
}
/** What runs on from a curve, end to end, each with which way round it is walked. */
export function chain(d: Doc, id: string): { list: { g: Geo; back: boolean }[]; shut: boolean } {
  const all = d.geos.filter((g) => (g.kind === "line" || g.kind === "arc") && !g.guide), g0 = d.geos.find((g) => g.id === id)!;
  if (!tips(g0).length || g0.kind === "spline") return { list: [{ g: g0, back: false }], shut: g0.kind === "circle" };
  const list = [{ g: g0, back: false }], seen = new Set([id]);
  const tip = (x: { g: Geo; back: boolean }, far: boolean) => where(d, tips(x.g)[far !== x.back ? 1 : 0])!;
  for (const ahead of [true, false]) for (;;) {
    const p = tip(ahead ? list[list.length - 1] : list[0], ahead), next = all.filter((g) => !seen.has(g.id) && tips(g).some((t) => G.same(where(d, t)!, p, 1e-6)));
    if (next.length !== 1) break;
    const g = next[0], start = G.same(where(d, tips(g)[0])!, p, 1e-6); seen.add(g.id);
    if (ahead) list.push({ g, back: !start }); else list.unshift({ g, back: start });
  }
  return { list, shut: list.length > 1 && G.same(tip(list[0], false), tip(list[list.length - 1], true), 1e-6) };
}
/** Everything a line runs on into, a distance to the side. */
export function offset(E: Sketcher, id: string, by: Size, side: P): { geos: Geo[]; rules: Rule[] } | string {
  const d = E.doc, { list, shut } = chain(d, id), g0 = E.geo(id)!, used: string[] = [], name = (k: string) => { const n = E.fresh(k, used); used.push(n); return n; };
  if (g0.kind === "spline" || g0.kind === "ellipse" || g0.kind === "point") return "Lines, circles and arcs can be offset.";
  // Left of the way it is walked, or right.
  const left = (x: { g: Geo; back: boolean }) => { if (x.g.kind === "line") { const u = G.sub(x.g.pts[1], x.g.pts[0]); return G.cross(u, G.sub(side, x.g.pts[0])) > 0 !== x.back; } return G.dist(side, x.g.pts[0]) < rad(x.g) !== x.back; };
  const l = left(list.find((x) => x.g.id === id)!), made: Geo[] = [];
  for (const x of list) {
    const inner = l !== x.back;
    if (x.g.kind === "line") { const k = G.mul(G.left(G.unit(G.sub(x.g.pts[1], x.g.pts[0]))), inner ? by.v : -by.v); made.push({ ...geo(name("line"), "line", x.g.pts.map((p) => G.add(p, k))), guide: x.g.guide }); continue; }
    const r = rad(x.g) + (inner ? -by.v : by.v);
    if (r <= 1e-6) return "That is further in than an arc of it can go.";
    made.push({ ...geo(name(x.g.kind), x.g.kind, x.g.kind === "circle" ? x.g.pts : [x.g.pts[0], ...x.g.pts.slice(1).map((p) => G.add(x.g.pts[0], G.mul(G.sub(p, x.g.pts[0]), r / rad(x.g))))], r), guide: x.g.guide });
  }
  const rules: Rule[] = [], n = list.length, smooth: boolean[] = [];
  for (let i = 0; i < (shut && n > 1 ? n : n - 1); i++) {
    const j = (i + 1) % n, [a, b] = [list[i], list[j]], [x, y] = [made[i], made[j]], pa = tips(a.g)[a.back ? 0 : 1], pb = tips(b.g)[b.back ? 1 : 0], ka = tips(a.g).indexOf(pa), kb = tips(b.g).indexOf(pb);
    const ta = tips(x)[ka], tb = tips(y)[kb], at = where({ ...d, geos: [x] }, ta)!, bt = where({ ...d, geos: [y] }, tb)!;
    smooth[i] = G.dist(at, bt) < 1e-4 * Math.max(1, by.v);
    if (!smooth[i]) {
      const c = meet(x, y).sort((p, q) => G.dist(p, at) + G.dist(p, bt) - G.dist(q, at) - G.dist(q, bt))[0];
      if (!c) return "The corners of that do not meet any more at this distance.";
      put(x, ka, c); put(y, kb, c);
    }
    rules.push(rule("coincident", [ta, tb]));
    if (smooth[i]) rules.push(soft("tangent", x.id, y.id));
  }
  // One size drives them all. Where a corner is smooth, touching says how far off the next one is.
  list.forEach((x, i) => {
    const touched = (i > 0 && smooth[i - 1]) || (shut && n > 1 && i === 0 && smooth[n - 1]) || smooth[i];
    if (i === 0 || !touched) rules.push(rule("offset", [made[i].id, x.g.id], { sizes: [by], soft: i > 0 }));
    else rules.push(x.g.kind === "line" ? soft("parallel", made[i].id, x.g.id) : soft("concentric", made[i].id, x.g.id));
  });
  return { geos: made, rules };
}
const rad = (g: Geo) => (g.kind === "arc" ? G.dist(g.pts[0], g.pts[1]) : g.r);
const seg = (g: Geo): G.Seg => (g.kind === "line" ? { k: "l", a: g.pts[0], b: g.pts[1] } : { k: "a", c: g.pts[0], r: rad(g), s: 0, sweep: G.TAU });
/** Where two curves would meet if they went on. */
const meet = (a: Geo, b: Geo) => G.meet(seg(a), seg(b), true, true);
const put = (g: Geo, tip: number, p: P) => { g.pts = g.pts.map((q, i) => (i === (g.kind === "arc" ? tip + 1 : tip) ? p : q)); };
function* offsets(E: Sketcher): Command {
  const a: Reply = yield { k: "pick", msg: "Click the outline to offset", want: (h, g) => !h.point && g.kind !== "point" };
  if (!a.hit) return;
  const id = a.hit.id, g = E.geo(id)!;
  const r: Reply = yield point("Which side and how far: click, or type a distance", { base: a.hit.p, show: (x) => { const m = offset(E, id, size(near(g, x.p).d), x.p); return typeof m === "string" ? [] : m.geos.map(shape); } });
  if (!r.p) return;
  const by = r.sizes?.[0] ?? size(+near(E.geo(id)!, r.p).d.toFixed(3));
  if (!(by.v > 0)) return;
  const m = offset(E, id, by, r.sizes && E.aimed ? E.aimed.p : r.p);
  if (typeof m === "string") E.say(m, true); else void E.add(m.geos, m.rules);
}
/** The chosen geometry, or what is clicked now. */
function* some(E: Sketcher, msg: string): Generator<Ask, Geo[], Reply> {
  const ids = new Set([...E.sel].filter((n) => n[0] !== "#").map(owner));
  if (!ids.size) for (;;) {
    const r: Reply = yield { k: "pick", msg: ids.size ? `${ids.size} chosen. Click more, or Enter` : msg };
    if (!r.hit) break;
    if (!ids.delete(r.hit.id)) ids.add(r.hit.id);
    E.sel = new Set(ids);
  }
  return E.doc.geos.filter((g) => ids.has(g.id));
}
const copy = (g: Geo, m: G.Move): Geo => { const pts = g.pts.map((p) => G.go(m, p)); return { ...g, kept: undefined, pts: g.kind === "arc" && m.flip ? [pts[0], pts[2], pts[1]] : pts }; };
function* mirror(E: Sketcher): Command {
  const list = yield* some(E, "Click what to mirror");
  if (!list.length) return;
  const r: Reply = yield { k: "pick", msg: "Click the line to mirror across", opts: ["X axis", "Y axis"], frame: true, want: (h, g) => !h.point && g.kind === "line" && !list.includes(g) };
  const l = r.hit && E.geo(r.hit.id), [p, q]: P[] = l ? l.pts : r.opt === "X axis" ? [[0, 0], [1, 0]] : [[0, 0], [0, 1]], axis = l ? l.id : r.opt === "X axis" ? "x_axis" : "y_axis";
  if (!l && !r.opt) return;
  const used: string[] = [], m = G.mirror(p, q), made = list.map((g) => { const id = E.fresh(g.kind, used); used.push(id); return { ...copy(g, m), id }; });
  E.sel = new Set(used);
  void E.add(made, made.map((g, i) => rule("symmetric", [g.id, list[i].id, axis])));
}
function* row(E: Sketcher): Command {
  const list = yield* some(E, "Click what to repeat");
  if (!list.length) return;
  const n: Reply = yield { k: "num", msg: "How many in all", def: 3 }, count = Math.round(n.num?.v ?? 3);
  if (count < 2 || count > 200) return E.say("That takes 2 to 200.", true);
  const from = list[0].pts[0], at = (d: P) => Array.from({ length: count - 1 }, (_, i) => list.map((g) => copy(g, G.shift(G.mul(d, i + 1)))));
  const r: Reply = yield point("Where the second one goes, or the step as 20,0", { base: from, way: true, box: true, show: (x) => at(G.sub(x.p, from)).flat().map(shape) });
  if (!r.p) return;
  const d = G.sub(r.p, from), step = r.sizes ? (r.sizes.length > 1 ? r.sizes : null) : null, used: string[] = [], rules: Rule[] = [];
  const text = (k: number, i: number) => (step?.[k].text ? size(d[k] * i, `${i} * ${/^\w+$/.test(step[k].text) ? step[k].text : `(${step[k].text})`}${d[k] < 0 ? " * -1" : ""}`) : size(+(d[k] * i).toFixed(4)));
  const made = at(d).flatMap((l, i) => l.map((g, j) => { const id = E.fresh(g.kind, used); used.push(id); rules.push(rule("shifted", [id, list[j].id], { sizes: [text(0, i + 1), text(1, i + 1)] })); return { ...g, id }; }));
  void E.add(made, rules);
}
function* ring(E: Sketcher): Command {
  const list = yield* some(E, "Click what to repeat");
  if (!list.length) return;
  const n: Reply = yield { k: "num", msg: "How many around, in all", def: 6 }, count = Math.round(n.num?.v ?? 6);
  if (count < 2 || count > 360) return E.say("That takes 2 to 360.", true);
  const at = (c: P) => Array.from({ length: count - 1 }, (_, i) => list.map((g) => copy(g, G.spin(c, ((i + 1) * G.TAU) / count))));
  const r: Reply = yield point("Around which point", { show: (x) => at(x.p).flat().map(shape) });
  if (!r.p) return;
  const used: string[] = [], rules: Rule[] = [], more: Geo[] = [];
  let hub = r.ref;
  if (!hub) { hub = E.fresh("point"); used.push(hub); more.push({ ...geo(hub, "point", [r.p]), guide: true }); rules.push(...pin(r, hub)); }
  const made = at(r.p).flatMap((l, i) => l.map((g, j) => { const id = E.fresh(g.kind, used), a = ((i + 1) * 360) / count; used.push(id); rules.push(rule("turned", [id, list[j].id, hub!], { sizes: [size(a, Number.isInteger(+a.toFixed(4)) ? "" : `${i + 1} * 360.0 / ${count}`)] })); return { ...g, id }; }));
  void E.add([...more, ...made], rules);
}
function* fillet(E: Sketcher): Command {
  const line = (_: Hit, g: Geo) => g.kind === "line";
  const a: Reply = yield { k: "pick", msg: "Click one line of the corner", want: line };
  if (!a.hit) return;
  const b: Reply = yield { k: "pick", msg: "Click the other line", want: (h, g) => line(h, g) && g.id !== a.hit!.id };
  if (!b.hit) return;
  const r: Reply = yield { k: "num", msg: "Radius of the rounding", def: 3 }, v = r.num ?? size(3), d = E.doc, [x, y] = [E.geo(a.hit.id)!, E.geo(b.hit.id)!];
  const f = v.v > 0 && G.fillet({ e: shape(x), p: a.hit.p } as never, { e: shape(y), p: b.hit.p } as never, v.v), s = f && f.arc;
  if (!f || !s || f.a.t !== "line" || f.b.t !== "line") return E.say("That radius does not fit in this corner.", true);
  const id = E.fresh("arc"), g = unshape(id, s)!, nx = unshape(x.id, f.a)!, ny = unshape(y.id, f.b)!;
  // The ends that moved let go of the corner and take hold of the arc.
  const moved = [[x, nx], [y, ny]].map(([o, n]) => tips(o)[G.dist(n.pts[0], o.pts[0]) > G.dist(n.pts[1], o.pts[1]) ? 0 : 1]);
  const rules = d.rules.flatMap((q) => { if (q.ask === "length" && (q.on.includes(x.id) || q.on.includes(y.id))) return []; const l = q.on.filter((n) => !moved.includes(n)); return l.length === q.on.length ? [q] : q.ask === "coincident" && l.length > 1 ? [{ ...q, on: l }] : []; });
  const join = [nx, ny].map((n, i) => { const p = where({ ...d, geos: [n] }, moved[i])!; return rule("coincident", [moved[i], `${id}.${G.same(g.pts[1], p, 1e-5) ? "start" : "end"}`]); });
  void E.change({ geos: [...d.geos.map((q) => (q.id === x.id ? { ...nx, guide: x.guide } : q.id === y.id ? { ...ny, guide: y.guide } : q)), g], rules: [...rules, ...join, rule("tangent", [x.id, id]), rule("tangent", [y.id, id]), set("radius", [id], v)] });
}

// ---- Rules ----

/** The rules a choice of things makes, or how many more it takes. */
export function fits(ask: string, on: string[], d: Doc): Rule[] | null {
  const kind = (n: string) => (n.includes(".") || n === "origin" ? "point" : n.endsWith("_axis") ? "line" : (d.geos.find((g) => g.id === n)?.kind ?? "")), all = on.map(kind), pts = all.every((k) => k === "point"), straight = all.every((k) => k === "line"), curve = all.every((k) => k !== "point" && k !== "");
  switch (ask) {
    case "horizontal": case "vertical": return on.length && straight ? on.map((n) => rule(ask, [n])) : on.length === 2 && pts ? [rule(ask, on)] : null;
    case "fixed": return on.length ? on.map((n) => rule(ask, [n])) : null;
    case "parallel": case "collinear": return on.length > 1 && straight ? [rule(ask, on)] : null;
    case "perpendicular": return on.length === 2 && straight ? [rule(ask, on)] : null;
    case "equal": return on.length > 1 && (straight || all.every((k) => k === "circle" || k === "arc")) ? [rule(ask, on)] : null;
    case "tangent": return on.length === 2 && curve && !straight ? [rule(ask, on)] : null;
    case "concentric": return on.length > 1 && all.every((k) => k === "circle" || k === "arc" || k === "ellipse" || k === "point") && !pts ? [rule(ask, on)] : null;
    case "coincident": if (on.length !== 2) return null; if (pts) return [rule(ask, on)]; { const p = all.indexOf("point"); return p >= 0 ? [rule("on", [on[p], on[1 - p]])] : null; }
    case "midpoint": { const p = all.indexOf("point"); return on.length === 2 && p >= 0 && all[1 - p] === "line" ? [rule(ask, [on[p], on[1 - p]])] : null; }
    case "symmetric": { if (on.length !== 3) return null; const l = all[2] === "line" ? 2 : all.lastIndexOf("line"); if (l < 0) return null; const two = on.filter((_, i) => i !== l); return kind(two[0]) === kind(two[1]) ? [rule(ask, [...two, on[l]])] : null; }
  }
  return null;
}
const TAKES: Record<string, string> = { horizontal: "Click a line, or two points", vertical: "Click a line, or two points", fixed: "Click what stays in place", parallel: "Click two lines", collinear: "Click two lines", perpendicular: "Click two lines", equal: "Click two lines, or two circles or arcs", tangent: "Click two curves that touch", concentric: "Click two circles or arcs", coincident: "Click a point, then a point or a curve", midpoint: "Click a point and a line", symmetric: "Click two things, then the line between them" };
function* say(E: Sketcher, ask: string): Command {
  const pre = [...E.sel].filter((n) => n[0] !== "#"), quick = pre.length ? fits(ask, pre, E.doc) : null;
  if (quick) { void E.add([], quick); return; }
  for (;;) {
    const on: string[] = [];
    E.sel.clear();
    for (;;) {
      const r: Reply = yield { k: "pick", msg: on.length ? `${TAKES[ask]}: ${on.length} so far` : `${TAKES[ask]}, or Enter to stop`, frame: !["fixed", "equal"].includes(ask), want: (h, g) => !/_axis$/.test(g.id) || !["horizontal", "vertical", "concentric"].includes(ask) };
      if (!r.hit) { E.sel.clear(); return; }
      // Lines are wanted more often than their ends, except where a point is what it takes.
      const g = E.geo(r.hit.id)!, n = r.hit.point && !["parallel", "collinear", "perpendicular", "equal", "tangent"].includes(ask) ? r.hit.point : g.id;
      if (!on.includes(n)) on.push(n);
      E.sel = new Set(on);
      const made = fits(ask, on, E.doc);
      if (made) { void E.add([], made); break; }
      if (on.length >= 3) { E.say("That does not fit together. Start again.", true); break; }
    }
  }
}

// ---- Sizes ----

/** The dimension two picks and a place for the number ask for. */
export function dimension(d: Doc, a: string, b: string | null, at: P): Rule | null {
  const g = (n: string) => (n.includes(".") ? undefined : find(d, n)), dotted = (n: string) => n.includes(".") || n === "origin" || g(n)?.kind === "point", A = g(a), B = b ? g(b) : undefined;
  const flat = (p: P, q: P, on: string[], along: string): Rule => {
    const x = G.boxOf([p, q]), across = at[0] >= x[0] && at[0] <= x[2], up = at[1] >= x[1] && at[1] <= x[3], tilt = Math.min(Math.abs(p[0] - q[0]), Math.abs(p[1] - q[1])) > 1e-6;
    return tilt && across && !up ? rule("distance_x", on.length > 1 ? on : [`${on[0]}.start`, `${on[0]}.end`], { at }) : tilt && up && !across ? rule("distance_y", on.length > 1 ? on : [`${on[0]}.start`, `${on[0]}.end`], { at }) : rule(along, on, { at });
  };
  if (!b) return !A ? null : A.kind === "line" ? flat(A.pts[0], A.pts[1], [a], "length") : A.kind === "circle" ? rule("diameter", [a], { at }) : A.kind === "arc" ? rule("radius", [a], { at }) : null;
  const centre = (n: string, x?: Geo) => (x && (round(x) || x.kind === "ellipse") ? `${n}.centre` : n), [p, q] = [centre(a, A), centre(b, B)];
  if (A?.kind === "line" && B?.kind === "line") { const s = G.cross(G.unit(G.sub(A.pts[1], A.pts[0])), G.unit(G.sub(B.pts[1], B.pts[0]))); return Math.abs(s) < 0.02 ? rule("distance", [a, b], { at }) : rule("angle", [a, b], { at }); }
  if (A?.kind === "spline" || B?.kind === "spline") return null;
  if ((dotted(p) || p !== a) && (dotted(q) || q !== b)) return flat(where(d, p)!, where(d, q)!, [p, q], "distance");
  return A?.kind === "line" ? rule("distance", [q, a], { at }) : rule("distance", [p, b], { at });
}
function* dim(E: Sketcher): Command {
  for (;;) {
    const a: Reply = yield { k: "pick", msg: "Click a line, a circle or a point to measure, or Enter to stop", frame: true, want: (h, g) => !!h.point || g.kind !== "spline" };
    if (!a.hit) return;
    const one = a.hit.point && E.geo(a.hit.id)!.kind !== "point" ? a.hit.point : a.hit.id, only = !dimension(E.doc, one, null, a.hit.p);
    E.sel = new Set([one]);
    let b: string | null = null, at: P | undefined;
    while (!at) {
      const r: Reply = yield point(b || !only ? "Click where the number goes, or a second thing" : "Click a second thing", { frame: true });
      if (r.end || (!r.p && !r.hit)) { E.sel.clear(); return; }
      const n = r.hit && (r.hit.point && E.geo(r.hit.id)!.kind !== "point" ? r.hit.point : r.hit.id);
      if (n && !b && n !== one && n !== a.hit.id && dimension(E.doc, one, n, r.p!)) { b = n; E.sel = new Set([one, n]); } else if (b || !only) at = r.p;
    }
    const r = dimension(E.doc, one, b, at);
    E.sel.clear();
    if (r) { void E.dimension(r); return; }
  }
}

const ruleCommands = Object.fromEntries(Object.entries(RULES).map(([id, r]): [string, Entry] => [id, { label: r.label, short: [r.short], about: r.about, group: "Rules", run: (E) => say(E, r.ask) }]));
export const COMMANDS: Record<string, Entry> = {
  LINE: { label: "Line", short: ["L"], about: "Lines end to end", group: "Draw", run: line },
  RECTANGLE: { label: "Rectangle", short: ["REC", "RECTANG"], about: "From two corners or its centre", group: "Draw", run: rectangle },
  CIRCLE: { label: "Circle", short: ["C"], about: "Centre and radius", group: "Draw", run: circle },
  ARC: { label: "Arc", short: ["A"], about: "Start, end and a point between", group: "Draw", run: arc },
  SLOT: { label: "Slot", short: ["SL"], about: "Two round ends and straight sides", group: "Draw", run: slot },
  POLYGON: { label: "Polygon", short: ["POL"], about: "Equal sides around a centre", group: "Draw", run: polygon },
  ELLIPSE: { label: "Ellipse", short: ["EL"], about: "Centre, a tip and how wide", group: "Draw", run: ellipse },
  SPLINE: { label: "Smooth curve", short: ["SPL"], about: "Through the points you click", group: "Draw", run: spline },
  POINT: { label: "Point", short: ["PO"], about: "To build on", group: "Draw", run: dot },
  PROJECT: { label: "Edges of the part", short: ["PJ", "PROJ"], about: "Take edges of the part into the sketch", group: "Draw", run: project },
  INTERSECT: { label: "Where the part crosses", short: ["IS", "SECTION"], about: "The outline of the part cut by this plane", group: "Draw", run: now(crossed) },
  IMPORT: { label: "Bring in a drawing", short: ["IMP", "INSERT"], about: "Outlines from a DXF or SVG file", group: "Draw", run: now(bring) },
  TRIM: { label: "Trim", short: ["TR"], about: "Cut away up to the next crossing", group: "Change", run: trim },
  EXTEND: { label: "Extend", short: ["EX"], about: "Make longer up to the next curve", group: "Change", run: extend },
  OFFSET: { label: "Offset", short: ["O"], about: "The same outline further in or out", group: "Change", run: offsets },
  FILLET: { label: "Round a corner", short: ["F"], about: "An arc between two lines", group: "Change", run: fillet },
  MIRROR: { label: "Mirror", short: ["MI"], about: "Across a line, and it stays mirrored", group: "Change", run: mirror },
  ROW: { label: "Copies in a row", short: ["AR", "ARRAY"], about: "At equal steps", group: "Change", run: row },
  AROUND: { label: "Copies around", short: ["ARP", "ARRAYPOLAR"], about: "Around a point", group: "Change", run: ring },
  GUIDE: { label: "Guide line on or off", short: ["G"], about: "Only to build on, never an outline", group: "Change", run: now((E) => (E.sel.size ? E.guide() : E.say("Choose the lines first.", true))) },
  ERASE: { label: "Delete", short: ["E", "DEL"], about: "Take out what is chosen", group: "Change", run: function* (E) { if (E.sel.size) { E.erase(); return; } for (;;) { const r: Reply = yield { k: "pick", msg: "Click what to delete, or Enter to stop" }; if (!r.hit) return; E.erase([r.hit.id]); } } },
  DIMENSION: { label: "Dimension", short: ["D", "DIM"], about: "A length, distance, angle or radius", group: "Sizes", run: dim },
  ...ruleCommands,
  ALL: { label: "Choose everything", short: [], about: "", group: "Change", run: now((E) => { E.sel = new Set(E.doc.geos.map((g) => g.id)); }) },
  UNDO: { label: "Undo", short: ["U"], about: "Take the last step back", group: "Change", run: now((E) => queueMicrotask(() => E.undo())) },
  REDO: { label: "Redo", short: [], about: "Put it back", group: "Change", run: now((E) => queueMicrotask(() => E.redo())) },
};
const byName = new Map(Object.entries(COMMANDS).flatMap(([id, c]) => [id, ...c.short].map((k) => [k, id] as const)));
export const resolve = (t: string) => byName.get(t.trim().toUpperCase()) ?? null;
export function suggest(text: string): { id: string; label: string; about: string; short: string }[] {
  const q = text.trim().toUpperCase();
  if (!q || /[\s=]/.test(q)) return [];
  return Object.entries(COMMANDS).map(([id, c]) => ({ id, label: c.label, about: c.about || c.label, short: c.short[0] ?? "", n: id === q || c.short.includes(q) ? 0 : id.startsWith(q) ? 1 : c.short.some((s) => s.startsWith(q)) ? 2 : c.label.toUpperCase().includes(q) ? 3 : 9 })).filter((x) => x.n < 9).sort((a, b) => a.n - b.n).slice(0, 7);
}
