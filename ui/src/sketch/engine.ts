/**
 * The sketch being drawn: what is in it, the command in hand, what the pointer
 * catches and which rules that suggests. The core solves; this only asks it.
 */
import * as G from "../draft/geom.ts";
import type { P, Shape } from "../draft/geom.ts";
import { COMMANDS, resolve } from "./commands.ts";
import { edgeAt, type Edge } from "./edges.ts";
import { find, flat, FRAME, isSize, measures, names, owner, round, rule, shape, size, soft, tips, where, type Areas, type Doc, type Geo, type Pull, type Rule, type Size, type Solved, type Solver } from "./model.ts";

/** Something to say about the point ("$") or the curve ("@") being drawn. */
export type Hint = { ask: string; on: string[] };
export type Aim = { p: P; /** An existing point caught. */ ref?: string; hints: Hint[]; mark?: string; says: string[]; guide: [P, P][] };
export type Hit = { id: string; /** The point of it that was hit. */ point?: string; p: P };
export type Reply = { p?: P; ref?: string; hints?: Hint[]; hit?: Hit; sizes?: Size[]; num?: Size; opt?: string; edge?: Edge; end?: true };
export type Ask = {
  k: "point" | "pick" | "num"; msg: string; opts?: string[]; def?: number;
  /** Where the point is measured from: a place, or the name of a point that may still move. */
  base?: P; from?: string;
  /** The new piece runs straight from the base, so level, upright and square are worth catching. */
  way?: boolean;
  /** Two sizes typed as 40,20 measure from the base. */
  box?: boolean;
  /** The origin and the axes can be picked too. */
  frame?: boolean;
  /** Picks edges of the part, not of the sketch. */
  edge?: boolean;
  /** Picks that make sense here. */
  want?: (h: Hit, g: Geo) => boolean;
  show?: (a: Aim) => Shape[];
  /** What a click here would take away. */
  gone?: (h: Hit) => Shape | null;
};
export type Command = Generator<Ask, void, Reply>;
export type Modes = { osnap: boolean; grid: boolean; ortho: boolean; auto: boolean; snap: boolean; marks: boolean };

const NONE: Areas = { shape: [], area: 0, open: [] };

export class Sketcher {
  doc: Doc;
  solved: Solved | null = null;
  areas: Areas = NONE;
  ask: Ask | null = null;
  name = "";
  last = "";
  sel = new Set<string>();
  modes: Modes = { osnap: true, grid: true, ortho: false, auto: true, snap: false, marks: true };
  log: { kind: "in" | "out" | "bad"; text: string }[] = [];
  /** The size being typed over, by its place among the rules. */
  editing: number | null = null;
  aimed: Aim | null = null;
  /** The edges of the part, seen from here. */
  edges: Edge[] = [];
  /** Where the part crosses the plane of the sketch. */
  cuts: Edge[] = [];
  /** How near the pointer has to be, as last asked. */
  tol = 1;
  version = 0;
  /** Settles once everything asked of the core so far is in. */
  ready: Promise<void> = Promise.resolve();
  private run: Command | null = null;
  private undone: Doc[] = [];
  private done: Doc[] = [];
  private turn = 0;
  private listeners = new Set<() => void>();
  /** Lines and points passed over in this command: what a new line may follow. */
  private passed: string[] = [];
  private held: { from: Doc; pulls: (to: P) => Pull[]; busy: boolean; next: P | null; point?: string; moved: boolean; over: boolean; idle: (() => void) | null } | null = null;
  private solver: Solver;

  constructor(solver: Solver, doc: Doc = { geos: [], rules: [], params: [] }) { this.solver = solver; this.doc = doc; this.ready = this.settle(); }

  listen(f: () => void) { this.listeners.add(f); return () => void this.listeners.delete(f); }
  changed() { this.version++; this.listeners.forEach((f) => f()); }
  say(text: string, bad = false) { this.log = [...this.log.slice(-60), { kind: bad ? "bad" : "out", text }]; this.changed(); }
  geo(id: string) { return find(this.doc, id); }
  at(name: string) { return where(this.doc, name); }
  state(id: string) { const i = this.doc.geos.findIndex((g) => g.id === id); return this.solved?.states[i] ?? "free"; }
  get canUndo() { return this.done.length > 0; }
  get canRedo() { return this.undone.length > 0; }
  /** A name nothing has yet: line1, line2. */
  fresh(kind: string, more: string[] = []): string {
    const taken = new Set([...this.doc.geos.map((g) => g.id), ...more]);
    for (let i = 1; ; i++) if (!taken.has(kind + i)) return kind + i;
  }
  get base(): P | undefined { const a = this.ask; return (a?.from && this.at(a.from)) || a?.base; }

  // ---- Changing it ----

  /** One step of undo: the new sketch shows at once, and the rules move it into place. */
  change(doc: Partial<Doc>): Promise<void> {
    this.done = [...this.done.slice(-200), this.doc]; this.undone = [];
    this.doc = { ...this.doc, ...doc }; this.changed();
    return (this.ready = this.settle(true));
  }
  add(geos: Geo[], rules: Rule[] = []) { return this.change({ geos: [...this.doc.geos, ...geos], rules: [...this.doc.rules, ...rules] }); }
  undo() { this.travel(this.done, this.undone); }
  redo() { this.travel(this.undone, this.done); }
  private travel(from: Doc[], to: Doc[]) { const d = from.pop(); if (!d) return; this.stop(); to.push(this.doc); this.doc = d; this.sel.clear(); this.editing = null; this.changed(); this.ready = this.settle(); }

  private async settle(back = false): Promise<void> {
    const turn = ++this.turn;
    for (let again = 0; again < 4; again++) {
      const doc = this.doc; let s: Solved;
      try { s = await this.solver.solve(doc); } catch (e) {
        if (turn !== this.turn) return;
        if (back && this.done.length) { this.doc = this.done.pop()!; this.say(said(e), true); back = false; continue; }
        this.say(said(e), true); return;
      }
      if (turn !== this.turn) return;
      const drop = new Set<number>(), free = new Set<number>();
      for (const c of s.clashes) c.filter((i) => doc.rules[i].soft).slice(-1).forEach((i) => drop.add(i));
      if (s.ok) for (const r of s.repeats) if (doc.rules[r.rule].soft) drop.add(r.rule); else if (isSize(doc.rules[r.rule]) && doc.rules[r.rule] === this.asked) free.add(r.rule);
      if (drop.size || free.size) {
        this.doc = { ...doc, geos: s.ok ? merge(doc.geos, s.geos) : doc.geos, rules: doc.rules.flatMap((r, i) => (drop.has(i) ? [] : free.has(i) ? [{ ...r, sizes: [] }] : [r])) };
        if (free.size) this.say("The other rules already settle that size, so it only shows what it measures.");
        this.asked = null;
        continue;
      }
      this.doc = { ...doc, geos: merge(doc.geos, s.geos), rules: doc.rules.some((r) => r.soft) ? doc.rules.map(({ soft: _, ...r }) => r) : doc.rules };
      const was = this.solved?.clashes.length ?? 0;
      this.solved = s; this.areas = s.areas; this.asked = null;
      if (s.clashes.length > was) this.say(`These cannot all hold: ${s.clashes[s.clashes.length - 1].map((i) => this.words(i)).join(", ")}. Change or delete one of them.`, true);
      this.changed(); return;
    }
  }
  /** The size a person has just set: when it is one too many it turns into a measurement. */
  private asked: Rule | null = null;
  /** A rule as it is written, short. */
  words(i: number): string { const r = this.doc.rules[i]; return `${r.ask}(${[...r.on, ...r.sizes.map((s) => s.text || G.fmt(s.v, 3))].join(", ")})`; }

  /** A new dimension, first with the size it has now. */
  async dimension(r: Rule): Promise<void> {
    const before = this.doc, n = before.rules.length;
    let v: number | null | undefined;
    try { v = (await this.solver.solve({ ...before, rules: [...before.rules, r] })).sizes[n]; } catch (e) { this.say(said(e), true); return; }
    if (v === null || v === undefined || this.doc !== before) return;
    const set = { ...r, sizes: [size(+v.toFixed(3))] };
    this.asked = set;
    await this.change({ rules: [...before.rules, set] });
    const at = this.doc.rules.length - 1;
    if (this.doc.rules[at] && isSize(this.doc.rules[at]) && !measures(this.doc.rules[at])) { this.editing = at; this.changed(); }
  }
  /** Reads `12`, `width / 2` or `wall = 3`. */
  async amount(text: string): Promise<{ size: Size; params: string[] }> {
    const t = text.trim(), m = t.match(/^([A-Za-z_]\w*)\s*=\s*(.+)$/), params = this.doc.params;
    const n = Number(t.replace(/(mm|°)$/, "").trim());
    if (t && Number.isFinite(n)) return { size: size(n), params };
    if (!m) return { size: size(await this.solver.value(t, params), t), params };
    const [, name, to] = m, v = await this.solver.value(to, params);
    let known = true; try { await this.solver.value(name, params); } catch { known = false; }
    if (known) throw new Error(`There is already a size called ${name}. Type ${name} to use it.`);
    // The same reach as a slider made from a number in the panel; a length of nothing would not build.
    const lo = +(v > 0 ? v / 4 : v < 0 ? v * 2 : -20).toFixed(2), hi = +(v > 0 ? v * 3 : v < 0 ? -v : 20).toFixed(2), say = (x: number) => (Number.isInteger(x) ? `${x}.0` : String(x));
    const line = Number.isFinite(Number(to)) ? `let ${name} = param("${name}", ${say(v)}, ${say(lo)}, ${say(hi)});` : `let ${name} = ${to};`;
    return { size: size(v, name), params: [...params, line] };
  }
  async setSize(i: number, text: string): Promise<boolean> {
    const r = this.doc.rules[i];
    if (!r) return false;
    if (!text.trim()) { this.editing = null; await this.change({ rules: this.doc.rules.map((x, j) => (j === i ? { ...x, sizes: [] } : x)) }); return true; }
    let a: { size: Size; params: string[] };
    try { a = await this.amount(text); } catch (e) { this.say(said(e), true); return false; }
    if (r.ask !== "distance_x" && r.ask !== "distance_y" && r.ask !== "angle" && r.ask !== "shifted" && !(a.size.v > 0 || (r.ask === "distance" && a.size.v === 0))) { this.say("That size has to be above zero.", true); return false; }
    const now = { ...r, sizes: r.sizes.length > 1 ? [a.size, ...r.sizes.slice(1)] : [a.size] };
    this.editing = null; this.asked = now;
    await this.change({ params: a.params, rules: this.doc.rules.map((x, j) => (j === i ? now : x)) });
    return true;
  }
  /** Takes out what is chosen, and the rules about it. */
  erase(list: Iterable<string> = this.sel) {
    const l = [...list], ids = new Set(l.filter((n) => n[0] !== "#").map(owner)), rules = new Set(l.filter((n) => n[0] === "#").map((n) => +n.slice(1)));
    if (!l.length) return;
    this.sel.clear(); this.editing = null;
    void this.change(without(this.doc, ids, rules));
  }
  guide() {
    const ids = new Set([...this.sel].map(owner)), on = this.doc.geos.filter((g) => ids.has(g.id)), all = on.every((g) => g.guide);
    if (on.length) void this.change({ geos: this.doc.geos.map((g) => (ids.has(g.id) ? { ...g, guide: !all } : g)) });
  }
  rename(id: string, to: string) {
    const n = to.trim().replace(/\W+/g, "_");
    if (!n || n === id) return;
    if (this.geo(n) || /^(origin|x_axis|y_axis)$/.test(n)) return this.say(`${n} is taken.`, true);
    const f = (x: string) => (owner(x) === id ? n + x.slice(id.length) : x);
    this.sel = new Set([...this.sel].map(f));
    void this.change({ geos: this.doc.geos.map((g) => (g.id === id ? { ...g, id: n } : g)), rules: this.doc.rules.map((r) => (r.on.some((x) => owner(x) === id) ? { ...r, on: r.on.map(f) } : r)) });
  }

  // ---- Commands ----

  start(name: string) {
    if (!COMMANDS[name]) return;
    this.stop(); this.name = name; this.last = name; this.passed = []; this.editing = null;
    const c = COMMANDS[name].run(this);
    if (!c) { this.name = ""; this.changed(); return; }
    this.run = c; this.step();
  }
  private step(r?: Reply) {
    if (!this.run) return;
    let n: IteratorResult<Ask, void>;
    try { n = r ? this.run.next(r) : this.run.next(); } catch (e) { this.say(said(e), true); this.stop(); return; }
    if (n.done) this.stop(); else this.ask = n.value;
    this.changed();
  }
  private stop() { this.run?.return(); this.run = null; this.ask = null; this.name = ""; this.aimed = null; }
  /** Escape: first the size being typed, then the command, then the choice. */
  cancel() { if (this.editing !== null) this.editing = null; else if (this.ask) this.stop(); else this.sel.clear(); this.changed(); }
  /** Enter with nothing typed: go on, or do the last command again. */
  enter() { if (this.ask) this.step({ end: true }); else if (this.last) this.start(this.last); }
  click(a: Aim, hit?: Hit) {
    const k = this.ask;
    if (!k) return;
    if (k.edge) { const e = edgeAt(this.edges, a.p, this.tol); if (e) this.step({ edge: e }); return; }
    if (k.k === "pick") { if (hit && this.fits(hit)) this.step({ hit, p: a.p }); return; }
    if (k.k === "num" && !this.base) return;
    if (k.k === "num") { const v = G.dist(this.base!, a.p); if (v > 1e-9) this.step({ num: size(+v.toFixed(3)), p: a.p, hit }); return; }
    const b = this.base;
    if (b && G.same(b, a.p)) return;
    this.step({ p: a.p, ref: a.ref, hints: this.modes.auto ? a.hints : [], hit });
  }
  fits(h: Hit) { const g = this.geo(h.id); return !!g && (this.ask?.want?.(h, g) ?? true); }
  /** A line typed below: a command, a choice, a place or a size. */
  async type(raw: string): Promise<void> {
    const t = raw.trim(), a = this.ask;
    if (!t) return this.enter();
    this.log = [...this.log.slice(-60), { kind: "in", text: t }];
    if (!a) {
      const c = resolve(t);
      if (c) this.start(c); else if (/^\w+\s*=/.test(t)) { try { const p = (await this.amount(t)).params; void this.change({ params: p }); this.say(`Added the size ${t.split("=")[0].trim()}.`); } catch (e) { this.say(said(e), true); } } else this.say(`There is no command ${t}.`, true);
      return;
    }
    const opt = a.opts?.find((o) => o.toLowerCase() === t.toLowerCase() || caps(o) === t.toUpperCase());
    if (opt) return this.step({ opt });
    if (a.k === "pick") return this.say("Click it in the sketch.", true);
    const base = this.base;
    const at = t.match(/^(@?)\s*([^,<]+)([,<])([^,<]+)$/);
    try {
      if (at && a.k === "point") {
        const [x, y] = [(await this.amount(at[2])).size, (await this.amount(at[4])).size];
        if (this.ask !== a) return;
        if (at[3] === "<") return this.step({ p: G.polar(base ?? [0, 0], (y.v * Math.PI) / 180, x.v), sizes: base ? [x] : undefined });
        if (a.box && base) { const way = !at[1] && this.aimed ? G.sub(this.aimed.p, base) : [1, 1]; return this.step({ p: G.add(base, [way[0] < 0 ? -x.v : x.v, way[1] < 0 ? -y.v : y.v]), sizes: [{ ...x, v: Math.abs(x.v) }, { ...y, v: Math.abs(y.v) }] }); }
        return this.step({ p: at[1] && base ? G.add(base, [x.v, y.v]) : [x.v, y.v] });
      }
      const n = await this.amount(t);
      if (this.ask !== a) return;
      if (n.params !== this.doc.params) this.doc = { ...this.doc, params: n.params };
      if (a.k === "num") return this.step({ num: n.size });
      if (!base) return this.say("Type a place as x,y.", true);
      if (!(n.size.v > 0)) return this.say("That size has to be above zero.", true);
      const to = this.aimed?.p ?? G.add(base, [1, 0]), u = G.same(to, base) ? ([1, 0] as P) : G.unit(G.sub(to, base));
      this.step({ p: G.add(base, G.mul(u, n.size.v)), sizes: [n.size], hints: this.modes.auto ? this.aimed?.hints.filter((h) => h.on.includes("@")) : [] });
    } catch (e) { this.say(said(e), true); }
  }

  // ---- The pointer ----

  /** What lies under a place: points before curves. */
  hit(p: P, tol: number, want?: (h: Hit, g: Geo) => boolean): Hit | undefined {
    let best: Hit | undefined, d = tol;
    for (const g of this.doc.geos) names(g).forEach((n, i) => { const x = G.dist(g.pts[i], p), h = { id: g.id, point: n, p: g.pts[i] }; if (x < d && (!want || want(h, g))) { d = x; best = h; } });
    if (best) return best;
    if (this.ask?.frame && Math.hypot(...p) < tol) { const h = { id: "origin", point: "origin", p: [0, 0] as P }; if (!want || want(h, FRAME[0])) return h; }
    d = tol;
    for (const g of this.doc.geos) if (g.kind !== "point") { const h0 = { id: g.id, p }; if (want && !want(h0, g)) continue; const n = near(g, p); if (n.d < d) { d = n.d; best = { id: g.id, p: n.p }; } }
    if (!best && this.ask?.frame) for (const g of FRAME.slice(1)) { const n = near(g, p); if (n.d < d && (!want || want({ id: g.id, p }, g))) { d = n.d; best = { id: g.id, p: n.p }; } }
    return best;
  }
  /** The place meant by the pointer, and the rules that go with it. */
  aim(raw: P, tol: number, step: number): Aim {
    this.tol = tol;
    const a = this.ask, base = this.base, out: Aim = { p: raw, hints: [], says: [], guide: [] }, { osnap, ortho, snap } = this.modes;
    const done = (x: Partial<Aim>) => (this.aimed = { ...out, ...x });
    if (!a || a.k === "pick") return done({});
    if (osnap) {
      let ref: string | undefined, d = tol, p: P = raw;
      const see = (n: string, q: P) => { const x = G.dist(q, raw); if (x < d && n !== a.from) { d = x; ref = n; p = q; } };
      see("origin", [0, 0]);
      for (const g of this.doc.geos) names(g).forEach((n, i) => see(n, g.pts[i]));
      if (ref) { this.pass(ref); return done({ p, ref, mark: ref === "origin" ? "Node" : /centre$/.test(ref) ? "Center" : "Endpoint", says: [ref === "origin" ? "Origin" : /centre$/.test(ref) ? "Centre" : "End"] }); }
      for (const g of this.doc.geos) if (g.kind === "line") { const m = G.mid(g.pts[0], g.pts[1]), x = G.dist(m, raw); if (x < d) { d = x; p = m; ref = g.id; } }
      if (ref) return done({ p, hints: [{ ask: "midpoint", on: ["$", ref] }], mark: "Midpoint", says: ["Middle"] });
    }
    const curves = osnap ? this.doc.geos.filter((g) => g.kind !== "point").map((g) => ({ g, n: near(g, raw) })).filter((x) => x.n.d < tol).sort((x, y) => x.n.d - y.n.d) : [];
    curves.slice(0, 1).forEach((c) => this.pass(c.g.id));
    if (curves.length > 1) {
      const [x, y] = curves, c = G.intersect(shape(x.g), shape(y.g)).filter((q) => G.dist(q, raw) < tol).sort((u, v) => G.dist(u, raw) - G.dist(v, raw))[0];
      if (c) return done({ p: c, hints: [{ ask: "on", on: ["$", x.g.id] }, { ask: "on", on: ["$", y.g.id] }], mark: "Intersection", says: ["Crossing"] });
    }
    // Which way it runs.
    let ray: { u: P; hint: Hint; say: string; guide: [P, P][] } | null = null;
    if (base && a.way) {
      const v = G.sub(raw, base), l = G.len(v), ways: [P, Hint, string][] = [[[1, 0], { ask: "horizontal", on: ["@"] }, "Horizontal"], [[0, 1], { ask: "vertical", on: ["@"] }, "Vertical"]];
      if (!ortho && osnap) for (const n of this.passed) {
        const g = this.geo(n);
        if (g?.kind === "line" && n === g.id) { const u = G.unit(G.sub(g.pts[1], g.pts[0])); if (Math.min(Math.abs(u[0]), Math.abs(u[1])) > 1e-6) ways.push([u, { ask: "parallel", on: ["@", n] }, "Parallel"], [G.left(u), { ask: "perpendicular", on: ["@", n] }, "Perpendicular"]); }
      }
      // On from the end of an arc without a corner.
      if (a.from && osnap && !ortho) for (const g of this.touching(a.from)) if (g.kind === "arc") ways.push([G.left(G.unit(G.sub(base, g.pts[0]))), { ask: "tangent", on: ["@", g.id] }, "Tangent"]);
      let off = ortho ? Infinity : Math.min(tol * 0.8, l * 0.09);
      for (const [u, hint, say] of ways) { const x = Math.abs(G.cross(u, v)); if (l > 1e-9 && x < off) { off = x; ray = { u, hint, say, guide: [] }; } }
    }
    if (ray && base) {
      const u = ray.u, on = (p: P) => Math.abs(G.cross(u, G.sub(p, base))) < 1e-6 * Math.max(1, G.dist(p, base));
      const c = curves[0], far = 1e5, cross = c && G.intersect({ t: "line", a: G.sub(base, G.mul(u, far)), b: G.add(base, G.mul(u, far)) }, shape(c.g)).filter((q) => G.dist(q, raw) < tol * 1.6 && !G.same(q, base))[0];
      if (cross && on(cross)) return done({ p: cross, hints: [ray.hint, { ask: "on", on: ["$", c.g.id] }], mark: "Nearest", says: [ray.say, "On a curve"], guide: [[base, cross]] });
      let t = G.dot(G.sub(raw, base), u); if (snap) t = Math.round(t / step) * step;
      // Level or upright with a point passed over.
      let p = G.add(base, G.mul(u, t)); const hints = [ray.hint], says = [ray.say], guide: [P, P][] = [[base, p]];
      if (osnap) for (const n of this.passed) { const q = this.at(n), k = Math.abs(u[0]) > 0.5 ? 0 : 1; if (!q || n === a.from || !(ray.hint.ask === "horizontal" || ray.hint.ask === "vertical") || Math.abs(q[k] - p[k]) > tol * 0.7 || Math.abs(q[1 - k] - p[1 - k]) < 1e-6) continue; p = k ? [p[0], q[1]] : [q[0], p[1]]; hints.push({ ask: k ? "horizontal" : "vertical", on: ["$", n] }); says.push("Lined up"); guide[0] = [base, p]; guide.push([q, p]); break; }
      return done({ p, hints, says, guide });
    }
    if (curves.length) return done({ p: curves[0].n.p, hints: [{ ask: "on", on: ["$", curves[0].g.id] }], mark: "Nearest", says: ["On a curve"] });
    if (osnap && !snap) for (const k of [1, 0]) if (Math.abs(raw[k]) < tol * 0.7) { const p: P = k ? [raw[0], 0] : [0, raw[1]]; return done({ p, hints: [{ ask: "on", on: ["$", k ? "x_axis" : "y_axis"] }], mark: "Nearest", says: [k ? "On the x axis" : "On the y axis"] }); }
    if (snap) return done({ p: raw.map((v) => Math.round(v / step) * step) as P });
    return done({ p: raw });
  }
  private pass(n: string) { this.passed = [n, ...this.passed.filter((x) => x !== n)].slice(0, 4); }
  /** The curves that end in the same place as this point. */
  touching(name: string): Geo[] { const p = this.at(name); return p ? this.doc.geos.filter((g) => tips(g).some((t) => G.same(where(this.doc, t)!, p, 1e-6))) : []; }

  choose(name: string, more: boolean) { if (!more) { if (this.sel.has(name) && this.sel.size === 1) return; this.sel = new Set([name]); } else if (!this.sel.delete(name)) this.sel.add(name); this.changed(); }
  window(a: P, b: P, more: boolean) {
    const x = G.boxOf([a, b]), cross = b[0] < a[0], s = more ? new Set(this.sel) : new Set<string>(), edge: Shape = { t: "pline", pts: [[x[0], x[1]], [x[2], x[1]], [x[2], x[3]], [x[0], x[3]]], bulge: [0, 0, 0, 0], closed: true };
    const inside = (p: P) => p[0] >= x[0] && p[0] <= x[2] && p[1] >= x[1] && p[1] <= x[3];
    for (const g of this.doc.geos) { const l = g.kind === "point" ? g.pts : flat(g); if (l.every(inside) || (cross && (l.some(inside) || (g.kind !== "point" && G.intersect({ t: "pline", pts: l, bulge: l.map(() => 0), closed: false }, edge).length > 0)))) s.add(g.id); }
    this.sel = s; this.changed();
  }

  edgeNear(p: P, tol: number) { return edgeAt(this.edges, p, tol); }

  // ---- Dragging ----

  /** Takes hold of a point or a curve; with several chosen they move together. */
  hold(h: Hit) {
    const g = this.geo(h.id)!, from = this.doc, many = this.sel.has(h.id) && [...this.sel].filter((n) => n[0] !== "#").length > 1;
    const all = (l: Geo[]) => (to: P): Pull[] => { const d = G.sub(to, h.p); return l.flatMap((x) => names(x).map((n, i) => ({ what: n, to: G.add(x.pts[i], d) }))); };
    const pulls = h.point && !many ? (to: P) => [{ what: h.point!, to }] : many ? all(from.geos.filter((x) => this.sel.has(x.id))) : round(g) || g.kind === "ellipse" ? (to: P) => [{ what: g.id, to }] : all([g]);
    this.held = { from, pulls, busy: false, next: null, point: many ? undefined : h.point, moved: false, over: false, idle: null };
  }
  /** Only the newest place counts: older ones that did not get their turn are skipped. */
  pull(to: P) {
    const h = this.held;
    if (!h) return;
    h.next = to; h.moved = true;
    if (h.busy) return;
    h.busy = true;
    void (async () => {
      while (h.next) {
        const p = h.next; h.next = null;
        try { const r = await this.solver.drag(this.doc, h.pulls(p)); if (r) { this.doc = { ...this.doc, geos: merge(this.doc.geos, r.geos) }; this.areas = r.areas; this.changed(); } } catch (e) { this.say(said(e), true); }
      }
      h.busy = false; h.idle?.();
    })();
  }
  /** Lets go; a point let go on another point or curve stays on it. */
  async drop(tol: number): Promise<void> {
    const h = this.held;
    if (!h) return;
    if (h.busy) await new Promise<void>((done) => { h.idle = done; });
    this.held = null;
    if (!h.moved) return;
    const doc = this.doc, p = h.point && this.at(h.point), id = h.point && owner(h.point), extra: Rule[] = [];
    if (p && this.modes.osnap && this.modes.auto) {
      const joined = this.together(h.point!), free = (n: string) => owner(n) !== id && !joined.has(n);
      const t = [["origin", [0, 0] as P] as const, ...doc.geos.flatMap((g) => names(g).map((n, i) => [n, g.pts[i]] as const))].filter(([n, q]) => free(n) && G.dist(p, q) < tol).sort((x, y) => G.dist(p, x[1]) - G.dist(p, y[1]))[0];
      if (t) extra.push(soft("coincident", h.point!, t[0]));
      else { const c = this.hit(p, tol * 0.6, (x, g) => !x.point && ![...joined, h.point!].some((n) => owner(n) === g.id) && !doc.rules.some((r) => r.ask === "on" && r.on.includes(h.point!) && r.on.includes(g.id))); if (c) extra.push(soft("on", h.point!, c.id)); }
    }
    this.done = [...this.done.slice(-200), h.from]; this.undone = [];
    this.doc = { ...doc, rules: [...doc.rules, ...extra] };
    await (this.ready = this.settle());
  }
  get dragging() { return !!this.held?.moved; }
  /** Every point joined to this one. */
  together(name: string): Set<string> {
    const s = new Set([name]);
    for (let n = 0; n !== s.size;) { n = s.size; for (const r of this.doc.rules) if (r.ask === "coincident" && r.on.some((x) => s.has(x))) r.on.forEach((x) => s.add(x)); }
    return s;
  }
}

/** The capital letters of a choice pick it. */
export const caps = (o: string) => o.replace(/[^A-Z0-9]/g, "");
export const said = (e: unknown) => { const t = e instanceof Error ? e.message : String(e); return t ? t[0].toUpperCase() + t.slice(1) : t; };
export function near(g: Geo, p: P): { p: P; d: number } {
  if (g.kind !== "spline") return G.nearest(shape(g), p);
  const l = flat(g); let best = { p: l[0], d: Infinity };
  for (let i = 1; i < l.length; i++) { const n = G.nearSeg({ k: "l", a: l[i - 1], b: l[i] }, p); if (n.d < best.d) best = n; }
  return best;
}
/** New places for the same things. What did not move stays the same object, so its picture is kept. */
function merge(old: Geo[], now: Geo[]): Geo[] {
  return old.map((g, i) => { const n = now[i]; return !n || (n.r === g.r && n.pts.every((p, k) => p[0] === g.pts[k][0] && p[1] === g.pts[k][1])) ? g : { ...g, pts: n.pts, r: g.kind === "circle" || g.kind === "arc" || g.kind === "ellipse" ? n.r : g.r }; });
}
export function without(d: Doc, ids: Set<string>, rules: Set<number> = new Set()): Partial<Doc> {
  return { geos: d.geos.filter((g) => !ids.has(g.id)), rules: d.rules.flatMap((r, i) => { if (rules.has(i)) return []; const left = r.on.filter((n) => !ids.has(owner(n))); return left.length === r.on.length ? [r] : r.ask === "coincident" && left.length > 1 ? [{ ...r, on: left }] : []; }) };
}
/** The hints about a new point or curve as rules about it. */
export const pin = (r: Reply, point: string, curve = ""): Rule[] => [
  ...(r.ref && point ? [rule("coincident", [point, r.ref])] : []),
  ...(r.hints ?? []).filter((h) => (h.on.includes("@") ? !!curve : !!point)).map((h) => soft(h.ask, ...h.on.map((n) => (n === "$" ? point : n === "@" ? curve : n)))),
];
