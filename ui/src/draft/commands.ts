/** The command line: AutoCAD-style commands, short names, options and typed coordinates.
 *  Each command is a generator that asks for what it needs; clicks and typing answer it. */
import * as G from "./geom.ts";
import type { Ent, P, Shape } from "./geom.ts";

export type Layer = { name: string; color: string; ltype: string; lw: number; on: boolean; frozen: boolean; locked: boolean };
export type Doc = { ents: Ent[]; layers: Layer[]; layer: string; blocks: G.Blocks; ltscale: number };
export type Ask = {
  k: "point" | "pick" | "select" | "num" | "text" | "key";
  msg: string;
  /** Keywords; the capitals are the short form. */
  opts?: string[];
  /** Rubber band from here; also what @ and plain distances are measured from. */
  base?: P;
  def?: string | number;
  /** The number is an angle in degrees. */
  ang?: boolean;
  /** For a point: a plain number is an answer too, not a distance. */
  num?: boolean;
  show?: (p: P) => Shape[];
  /** Only these can be picked. */
  want?: (e: Ent) => boolean;
};
type Pick = { e: Ent; p: P };
type Run = Generator<Ask, void, unknown>;
export type Modes = { ortho: boolean; polar: boolean; osnap: boolean; track: boolean; grid: boolean; snap: boolean; dyn: boolean };

export const LTYPES: Record<string, number[]> = { Continuous: [], Dashed: [6, 3], Hidden: [3, 1.5], Center: [15, 3, 3, 3], Phantom: [15, 3, 3, 3, 3, 3], Dot: [0.2, 2.5] };
const layer = (name: string, color = "#ffffff", ltype = "Continuous", lw = 0.25): Layer => ({ name, color, ltype, lw, on: true, frozen: false, locked: false });
export const blank = (): Doc => ({ ents: [], layers: [layer("0"), layer("Hidden", "#f0a26b", "Hidden", 0.18), layer("Center", "#e8635a", "Center", 0.18), layer("Dimensions", "#59c3b0", "Continuous", 0.18), layer("Hatch", "#8b93a7", "Continuous", 0.13)], layer: "0", blocks: {}, ltscale: 1 });

/** name: [what it does, group, short names...] */
export const COMMANDS: Record<string, [string, string, ...string[]]> = {
  LINE: ["Straight lines", "Draw", "L"], PLINE: ["Joined lines and arcs", "Draw", "PL"], CIRCLE: ["Circle", "Draw", "C"], ARC: ["Arc", "Draw", "A"],
  RECTANG: ["Rectangle", "Draw", "REC", "RECTANGLE"], POLYGON: ["Regular polygon", "Draw", "POL"], ELLIPSE: ["Ellipse", "Draw", "EL"], SPLINE: ["Smooth curve", "Draw", "SPL"],
  XLINE: ["Endless construction line", "Draw", "XL"], POINT: ["Point", "Draw", "PO"], HATCH: ["Fill an area", "Draw", "H", "BH"], BOUNDARY: ["Outline around a point", "Draw", "BO"], DONUT: ["Ring", "Draw", "DO"],
  MOVE: ["Move", "Modify", "M"], COPY: ["Copy", "Modify", "CO", "CP"], ROTATE: ["Rotate", "Modify", "RO"], SCALE: ["Scale", "Modify", "SC"], MIRROR: ["Mirror", "Modify", "MI"],
  OFFSET: ["Parallel copy", "Modify", "O"], TRIM: ["Cut back to edges", "Modify", "TR"], EXTEND: ["Lengthen to an edge", "Modify", "EX"], FILLET: ["Round a corner", "Modify", "F"], CHAMFER: ["Bevel a corner", "Modify", "CHA"],
  STRETCH: ["Stretch", "Modify", "S"], ARRAYRECT: ["Rows and columns", "Modify", "AR", "ARRAY"], ARRAYPOLAR: ["Copies around a point", "Modify", "ARP"], BREAK: ["Break in two", "Modify", "BR"], JOIN: ["Join end to end", "Modify", "J"],
  EXPLODE: ["Take apart", "Modify", "X"], LENGTHEN: ["Change length", "Modify", "LEN"], ALIGN: ["Move and turn to fit", "Modify", "AL"], ERASE: ["Delete", "Modify", "E", "DELETE"], REVERSE: ["Reverse direction", "Modify"], MATCHPROP: ["Copy properties", "Modify", "MA"],
  TEXT: ["Text", "Annotate", "T", "DT", "MT", "MTEXT"], TEXTEDIT: ["Edit text", "Annotate", "ED"], LEADER: ["Arrow with a note", "Annotate", "LE", "MLEADER"],
  DIMLINEAR: ["Horizontal or vertical size", "Annotate", "DLI"], DIMALIGNED: ["Size along a slope", "Annotate", "DAL"], DIMRADIUS: ["Radius", "Annotate", "DRA"], DIMDIAMETER: ["Diameter", "Annotate", "DDI"], DIMANGULAR: ["Angle", "Annotate", "DAN"], DIMCONTINUE: ["Next size in a row", "Annotate", "DCO"],
  BLOCK: ["Make a reusable symbol", "Block", "B"], INSERT: ["Place a symbol", "Block", "I"], PURGE: ["Remove unused symbols and layers", "Block", "PU"],
  EXTRUDE: ["Give a closed outline height", "3D", "EXT"], REVOLVE: ["Spin an outline around an axis", "3D", "REV"],
  FLATSHOT: ["Bring in views of the 3D model", "3D", "VIEWS"],
  DIST: ["Distance", "Inquiry", "DI"], AREA: ["Area and perimeter", "Inquiry", "AA"], LIST: ["Facts about objects", "Inquiry", "LI"], ID: ["Coordinates of a point", "Inquiry"],
  LAYER: ["Make or switch layer", "Layers", "LA", "-LAYER"], LAYISO: ["Show only these layers", "Layers"], LAYUNISO: ["Show all layers again", "Layers", "LAYON"], LAYOFF: ["Hide a layer", "Layers"], LTSCALE: ["Dash size", "Layers", "LTS"],
  SELECTALL: ["Select everything", "Edit", "ALL"], U: ["Undo", "Edit", "UNDO"], REDO: ["Redo", "Edit"], COPYCLIP: ["Copy to clipboard", "Edit"], CUTCLIP: ["Cut", "Edit"], PASTECLIP: ["Paste", "Edit"],
  ZOOM: ["Zoom", "View", "Z"], PLOT: ["Print to PDF", "File", "PRINT"], DXFOUT: ["Save as DXF", "File", "SAVEAS"], DXFIN: ["Open a DXF", "File", "OPEN"], NEW: ["New drawing", "File"],
  ORTHO: ["Right angles on or off", "Settings"], OSNAP: ["Object snap on or off", "Settings", "OS"], GRID: ["Grid on or off", "Settings"], SNAP: ["Grid snap on or off", "Settings", "SN"], POLAR: ["Angle tracking on or off", "Settings"],
};
const NAMES = new Map(Object.entries(COMMANDS).flatMap(([n, [, , ...a]]) => [n, ...a].map((x) => [x, n] as const)));
export const resolve = (s: string) => NAMES.get(s.trim().toUpperCase().replace(/^_/, "")) ?? null;
/** Commands that start with what has been typed, short names first. */
export function suggest(s: string): { name: string; about: string; short?: string }[] {
  const q = s.trim().toUpperCase();
  if (!q) return [];
  const exact = resolve(q);
  const list = Object.keys(COMMANDS).filter((n) => n !== exact && (n.startsWith(q) || COMMANDS[n].slice(2).some((a) => a.startsWith(q)))).sort((a, b) => a.length - b.length);
  return (exact ? [exact, ...list] : list).slice(0, 7).map((name) => ({ name, about: COMMANDS[name][0], short: COMMANDS[name][2] }));
}

const pl = (pts: P[], closed = false, bulge = pts.map(() => 0)): Shape => ({ t: "pline", pts, bulge, closed });
const box4 = (a: P, b: P): Shape => pl([a, [b[0], a[1]], b, [a[0], b[1]]], true);
const deg = (r: number) => (r * 180) / Math.PI, rad = (d: number) => (d * Math.PI) / 180;
const say2 = (p: P) => `${G.fmt(p[0], 4)}, ${G.fmt(p[1], 4)}`;

/** What the window around the engine provides. */
export type Shell = {
  zoom?: (how: "extents" | "in" | "out" | "previous" | { a: P; b: P }) => void;
  action?: (name: string) => void;
  solid?: (kind: "extrude" | "revolve", ents: Ent[], value: number, axis?: [P, P]) => string;
};

export class Engine {
  doc: Doc;
  sel = new Set<number>();
  ask: Ask | null = null;
  name = "";
  log: { text: string; kind: "in" | "out" | "bad" }[] = [];
  modes: Modes = { ortho: false, polar: true, osnap: true, track: true, grid: true, snap: false, dyn: true };
  vars = { fillet: 0, d1: 2, d2: 2, offset: 5, text: 5, dim: 3.5, pattern: "ANSI31", hscale: 1, hangle: 0, sides: 6, height: 10 };
  /** The last point given: what @ means. */
  last: P = [0, 0];
  cursor: P = [0, 0];
  clip: { base: P; ents: Ent[] } | null = null;
  /** Counts up on every change, for the window to redraw. */
  version = 0;
  shell: Shell = {};
  private run_: Run | null = null;
  private before: Doc;
  private past: Doc[] = [];
  private future: Doc[] = [];
  private repeat = "";
  private next = 1;
  private crossing: G.Box | null = null;
  private hidden: string[] | null = null;
  private lastDim: Extract<Ent, { t: "dim" }> | null = null;
  private seen = new Set<() => void>();

  constructor(doc: Doc = blank()) {
    this.doc = this.before = doc;
    this.next = Math.max(0, ...doc.ents.map((e) => e.id)) + 1;
  }
  listen(f: () => void) { this.seen.add(f); return () => { this.seen.delete(f); }; }
  changed() { this.version++; this.seen.forEach((f) => f()); }
  print(text: string, kind: "in" | "out" | "bad" = "out") { this.log.push({ text, kind }); if (this.log.length > 300) this.log.splice(0, 100); }

  load(doc: Doc) {
    this.abort();
    this.past.push(this.doc); this.future = [];
    this.doc = this.before = doc; this.sel.clear(); this.lastDim = null; this.hidden = null;
    this.next = Math.max(0, ...doc.ents.map((e) => e.id)) + 1;
    this.changed();
  }
  /** One undoable change made outside a command: a grip, a layer, a property. */
  change(f: () => void) { const b = this.doc; f(); if (this.doc !== b) { this.past.push(b); this.future = []; if (this.past.length > 200) this.past.shift(); if (!this.run_) this.before = this.doc; } this.changed(); }
  undo() { const d = this.past.pop(); if (!d) return this.print("Nothing to undo."); this.future.push(this.doc); this.doc = this.before = d; this.tidy(); this.changed(); }
  redo() { const d = this.future.pop(); if (!d) return this.print("Nothing to redo."); this.past.push(this.doc); this.doc = this.before = d; this.tidy(); this.changed(); }
  get canUndo() { return this.past.length > 0; }
  get canRedo() { return this.future.length > 0; }
  private tidy() { const ids = new Set(this.doc.ents.map((e) => e.id)); for (const i of this.sel) if (!ids.has(i)) this.sel.delete(i); }

  private boxes = new WeakMap<Ent, { b: G.Box; from: G.Blocks }>();
  box(e: Ent): G.Box { const c = this.boxes.get(e); if (c && c.from === this.doc.blocks) return c.b; const b = G.bounds(e, this.doc.blocks); this.boxes.set(e, { b, from: this.doc.blocks }); return b; }
  layerOf(e: Ent) { return this.doc.layers.find((l) => l.name === e.layer) ?? this.doc.layers[0]; }
  visible(e: Ent) { const l = this.layerOf(e); return l.on && !l.frozen; }
  /** What can be drawn against. */
  get shown() { return this.doc.ents.filter((e) => this.visible(e)); }
  /** What can be changed. */
  get free() { return this.doc.ents.filter((e) => this.visible(e) && !this.layerOf(e).locked); }
  /** Curves to cut and snap against, with symbols opened up. */
  edges(): Ent[] { return this.shown.flatMap((e) => (e.t === "insert" ? G.unpack(e, this.doc.blocks) : [e])).filter(G.isCurve); }

  add(s: Shape, like?: Partial<Ent>): Ent {
    const l = s.t === "dim" || s.t === "leader" ? "Dimensions" : s.t === "hatch" ? "Hatch" : "";
    const own = this.doc.layers.some((x) => x.name === l) && this.doc.layer === "0" ? l : this.doc.layer;
    const e = { color: null, ltype: null, lw: null, layer: own, ...like, ...s, id: this.next++ } as Ent;
    this.doc = { ...this.doc, ents: [...this.doc.ents, e] };
    return e;
  }
  put(id: number, s: Shape) { this.doc = { ...this.doc, ents: this.doc.ents.map((e) => (e.id === id ? ({ color: e.color, ltype: e.ltype, lw: e.lw, layer: e.layer, ...s, id } as Ent) : e)) }; }
  drop(ids: Iterable<number>) { const s = new Set(ids); this.doc = { ...this.doc, ents: this.doc.ents.filter((e) => !s.has(e.id)) }; for (const i of s) this.sel.delete(i); }
  swap(e: Ent, list: Shape[]) { this.drop([e.id]); return list.map((s) => this.add(s, { layer: e.layer, color: e.color, ltype: e.ltype, lw: e.lw })); }
  get(id: number) { return this.doc.ents.find((e) => e.id === id); }
  get chosen() { return this.doc.ents.filter((e) => this.sel.has(e.id)); }
  setLayer(name: string, p: Partial<Layer>) { this.doc = { ...this.doc, layers: this.doc.layers.map((l) => (l.name === name ? { ...l, ...p } : l)) }; }

  // ---- Answering ----

  start(name: string) {
    const full = resolve(name);
    if (!full) { this.print(`Unknown command "${name}". Type a few letters to see what there is.`, "bad"); this.changed(); return; }
    this.abort();
    if (full === "U") return this.undo();
    if (full === "REDO") return this.redo();
    this.print(full, "in");
    this.name = full;
    if (!["U", "REDO"].includes(full)) this.repeat = full;
    this.before = this.doc;
    this.run_ = this.command(full);
    this.advance(undefined);
  }
  private advance(v: unknown): void {
    try {
      const r = this.run_!.next(v);
      if (r.done) return this.finish();
      this.ask = r.value;
      // A selection made beforehand answers the first "select objects".
      if (this.ask.k === "select" && this.sel.size && !this.taken) { this.taken = true; return this.advance(this.chosen.filter((e) => !this.layerOf(e).locked)); }
      this.taken = this.taken || this.ask.k === "select";
    } catch (e) {
      this.print(e instanceof Error ? e.message : String(e), "bad");
      this.doc = this.before;
      return this.finish();
    }
    this.changed();
  }
  private taken = false;
  private finish() {
    this.run_ = null; this.ask = null; this.name = ""; this.taken = false; this.crossing = null;
    if (this.doc !== this.before) { this.past.push(this.before); if (this.past.length > 200) this.past.shift(); this.future = []; this.before = this.doc; }
    this.tidy();
    this.changed();
  }
  /** Leave the command but keep what it has drawn so far. */
  private abort() { if (this.run_) { this.run_ = null; this.finish(); } }
  cancel() {
    if (this.run_) { this.print("Cancelled."); this.abort(); } else { this.sel.clear(); this.changed(); }
  }
  enter() {
    if (!this.run_) return this.repeat ? this.start(this.repeat) : undefined;
    const a = this.ask!;
    if (a.k === "select") { const s = this.chosen.filter((e) => !this.layerOf(e).locked); return s.length ? this.advance(s) : (this.print("Nothing selected."), this.abort()); }
    this.advance(a.def);
  }
  click(p: P, e?: Ent) {
    const a = this.ask;
    if (!a) return;
    if (a.k === "point") { this.last = p; return this.advance(p); }
    if (a.k === "pick") { if (e && !this.layerOf(e).locked) return this.advance({ e, p } satisfies Pick); this.print(e ? "That layer is locked." : "Nothing there."); return this.changed(); }
    if (a.k === "num") { const b = a.base ?? this.last; return this.advance(a.ang ? deg(G.norm(G.angle(b, p))) : G.dist(b, p)); }
    if (a.k === "select" && e) { if (this.sel.has(e.id)) this.sel.delete(e.id); else this.sel.add(e.id); this.changed(); }
  }
  /** Window (left to right: wholly inside) or crossing (right to left: touched). */
  window(a: P, b: P, remove = false) {
    const box = G.boxOf([a, b]), cross = b[0] < a[0], ring = box4([box[0], box[1]], [box[2], box[3]]);
    for (const e of this.free) {
      const f = this.box(e), within = f[0] >= box[0] && f[1] >= box[1] && f[2] <= box[2] && f[3] <= box[3];
      const touch = () => G.boxHit(f, box) && (e.t === "insert" ? G.unpack(e, this.doc.blocks) : [e]).some((x) => { const parts = G.isCurve(x) ? [x as Shape] : G.draw(x, this.doc.blocks, 0.2).flatMap((d) => [...d.lines, ...d.fills]).filter((l) => l.length > 1).map((l) => pl(l)); return parts.length ? parts.some((c) => G.intersect(c, ring).length > 0) : true; });
      if (within || (cross && touch())) remove ? this.sel.delete(e.id) : this.sel.add(e.id);
    }
    if (cross) this.crossing = box;
    this.changed();
  }
  toPoint(s: string): P | null {
    const m = s.match(/^(@|#)?\s*(-?[\d.]+)\s*([,<])\s*(-?[\d.]+)$/);
    if (!m) return s === "@" ? this.last : null;
    const [x, y] = [+m[2], +m[4]];
    if (!Number.isFinite(x) || !Number.isFinite(y)) return null;
    const p: P = m[3] === "<" ? G.polar([0, 0], rad(y), x) : [x, y];
    return m[1] === "@" ? G.add(this.ask?.base ?? this.last, p) : p;
  }
  /** One typed answer, or a command when none is running. */
  type(raw: string) {
    const s = raw.trim(), a = this.ask;
    if (!s) return this.enter();
    if (!a) return this.start(s);
    if (a.k !== "text") this.print(s, "in");
    if (a.k === "text") return this.advance(raw);
    const bad = (m: string) => { this.print(m, "bad"); this.changed(); };
    const key = a.opts?.find((o) => { const cap = o.replace(/[^A-Z0-9]/g, ""); return s.toUpperCase() === cap || (s.length >= cap.length && o.toUpperCase().startsWith(s.toUpperCase())); });
    if (key) return this.advance(key);
    if (s.startsWith("'")) { this.shell.zoom?.("extents"); return; }
    const n = Number(s.replace(",", s.match(/^\d+,\d+$/) && a.k === "num" ? "." : ","));
    if (a.k === "num") return Number.isFinite(n) ? this.advance(n) : bad("A number is needed.");
    if (a.k === "select") {
      const w = s.toUpperCase();
      if (w === "ALL") { this.free.forEach((e) => this.sel.add(e.id)); return this.changed(); }
      if (w === "L" || w === "LAST") { const e = this.free.at(-1); if (e) this.sel.add(e.id); return this.changed(); }
      const p = this.toPoint(s);
      if (p) { const e = this.at(p, 0.5); return e ? this.click(p, e) : bad("Nothing there."); }
      const win = s.match(/^([WC]):([^:]+):([^:]+)$/i);
      if (win) { const a = this.toPoint(win[2]), b = this.toPoint(win[3]); if (a && b) { const [x, y, X, Y] = G.boxOf([a, b]); return win[1].toUpperCase() === "W" ? this.window([x, y], [X, Y]) : this.window([X, Y], [x, y]); } }
      return bad("Click objects, drag a window, or type ALL. Enter when done.");
    }
    if (a.k === "point") {
      if (Number.isFinite(n)) {
        if (a.num) return this.advance(n);
        // Direct distance: that far towards the pointer.
        const b = a.base ?? this.last, u = G.unit(G.sub(this.cursor, b)), p = G.add(b, G.mul(u, n));
        this.last = p;
        return this.advance(p);
      }
      const p = this.toPoint(s);
      if (p) { this.last = p; return this.advance(p); }
    }
    if (a.k === "pick" && this.toPoint(s)) { const p = this.toPoint(s)!, e = this.at(p, 0.5); return e ? this.click(p, e) : bad("Nothing there."); }
    bad(a.opts?.length ? `Expected a point or ${a.opts.join(", ")}.` : a.k === "point" ? "Type a point like 40,25 or @30<45, or click." : "Click an object.");
  }
  /** Several answers at once, as in a script: spaces separate, a semicolon is Enter, words for a text run to the line's end. */
  script(text: string) { for (const line of text.split("\n")) this.line(line); }
  private line(line: string) {
    let rest = line.trim();
    while (rest) {
      if (this.ask?.k === "text" && rest !== ";") { this.type(rest); return; }
      const w = rest.match(/^\S+/)![0];
      rest = rest.slice(w.length).trimStart();
      const from = this.log.length;
      if (w === ";") this.enter(); else this.type(w);
      if (this.log.slice(from).some((l) => l.kind === "bad")) return;
    }
  }
  /** An agent's script: all of it as one step to undo, or none of it. */
  batch(text: string): { ok: boolean; said: string } {
    this.abort();
    const start = this.doc, past = [...this.past], modes = this.modes, said: string[] = [];
    this.modes = { ...modes, ortho: false, snap: false };
    this.sel.clear();
    let why = "";
    const lines = text.split("\n").map((l) => l.replace(/^\s*(#|\/\/).*$/, "").trim());
    for (let i = 0; i < lines.length && !why; i++) {
      const from = this.log.length;
      this.line(lines[i]);
      for (const l of this.log.slice(from)) if (l.kind === "bad") why ||= `Line ${i + 1} ("${lines[i].slice(0, 120)}"): ${l.text}`; else if (l.kind === "out") said.push(l.text);
    }
    if (!why && this.ask) why = `The last command (${this.name}) was not finished. It was asking: ${this.ask.msg}. Use ; for Enter.`;
    this.abort();
    this.modes = modes; this.sel.clear();
    if (why) this.doc = start;
    this.before = this.doc;
    this.past = this.doc === start ? past : [...past, start].slice(-200);
    if (this.doc !== start) this.future = [];
    this.changed();
    return { ok: !why, said: why || said.slice(-40).join("\n") };
  }
  /** The drawing in words, for an agent. */
  describe(limit = 160): string {
    const n = (p: P) => `${G.fmt(p[0], 3)},${G.fmt(p[1], 3)}`, d = this.doc;
    const one = (e: Ent) => { switch (e.t) {
      case "line": case "xline": return `${n(e.a)} to ${n(e.b)}`;
      case "circle": return `centre ${n(e.c)} radius ${G.fmt(e.r, 3)}`;
      case "arc": return `centre ${n(e.c)} radius ${G.fmt(e.r, 3)} from ${G.fmt(deg(e.s), 1)} to ${G.fmt(deg(e.e), 1)} deg`;
      case "ellipse": return `centre ${n(e.c)} axes ${G.fmt(G.len(e.major), 3)} and ${G.fmt(G.len(e.major) * e.ratio, 3)}`;
      case "pline": case "spline": case "leader": return `${"closed" in e && e.closed ? "closed " : ""}${e.pts.slice(0, 14).map(n).join(" ")}${e.pts.length > 14 ? ` and ${e.pts.length - 14} more` : ""}${e.t === "leader" ? ` "${e.text}"` : ""}`;
      case "text": return `"${e.text}" at ${n(e.at)} height ${e.h}`; case "point": return n(e.at);
      case "dim": return `${e.kind} ${G.fmt(G.measure(e), 3)} from ${n(e.a)} to ${n(e.b)}, placed at ${n(e.at)}`;
      case "hatch": return `${e.pattern}, ${e.loops.length} loops`; case "insert": return `"${e.name}" at ${n(e.at)} scale ${e.scale}`; } };
    if (!d.ents.length) return `The drawing is empty. Layers: ${d.layers.map((l) => l.name).join(", ")}.`;
    const b = G.boxOf(d.ents.flatMap((e) => { const x = this.box(e); return [[x[0], x[1]], [x[2], x[3]]] as P[]; }));
    return [`${d.ents.length} objects, from ${n([b[0], b[1]])} to ${n([b[2], b[3]])}. Layers: ${d.layers.map((l) => l.name).join(", ")}. Current layer: ${d.layer}.`, ...d.ents.slice(0, limit).map((e) => `${NAMES_OF[e.t]} [${e.layer}] ${one(e)}`), ...(d.ents.length > limit ? [`and ${d.ents.length - limit} more`] : [])].join("\n");
  }
  at(p: P, reach: number): Ent | undefined {
    let best: { e: Ent; d: number } | null = null;
    const want = this.ask?.want;
    for (const e of this.shown) {
      if (want && !want(e)) continue;
      if (e.t !== "xline" && !G.boxHit(this.box(e), [p[0], p[1], p[0], p[1]], reach)) continue;
      let d = Infinity;
      if (G.isCurve(e)) d = G.nearest(e, p).d;
      else if (e.t === "hatch") d = e.loops.reduce((n, l) => n !== G.inside(p, l), false) ? reach * 0.95 : Infinity;
      else if (e.t === "text") d = reach * 0.5;
      else for (const x of G.draw(e, this.doc.blocks)) { for (const l of x.lines) if (l.length > 1) d = Math.min(d, G.nearest(pl(l), p).d); if (x.text && G.dist(p, x.text.at) < G.textWidth(x.text.text, x.text.h) / 2) d = Math.min(d, reach * 0.5); }
      if (d <= reach && (!best || d <= best.d)) best = { e, d };
    }
    return best?.e;
  }

  // ---- The commands ----

  private *point(msg: string, o: Partial<Ask> = {}): Generator<Ask, P | string | number | undefined, unknown> { return (yield { k: "point", msg, ...o }) as P; }
  private *must(msg: string, o: Partial<Ask> = {}): Generator<Ask, P, unknown> { for (;;) { const p = yield { k: "point", msg, ...o }; if (Array.isArray(p)) return p as P; if (p === undefined) throw new Error("Stopped: a point was needed."); } }
  private *some(msg = "Select objects"): Generator<Ask, Ent[], unknown> { return (yield { k: "select", msg }) as Ent[]; }
  private *num(msg: string, def: number, o: Partial<Ask> = {}): Generator<Ask, number, unknown> { const n = yield { k: "num", msg, def, ...o }; return typeof n === "number" ? n : def; }
  private *pick(msg: string, o: Partial<Ask> = {}): Generator<Ask, Pick | string | undefined, unknown> { return (yield { k: "pick", msg, ...o }) as Pick; }
  private ghosts = (list: Ent[], m: (p: P) => G.Move) => (p: P): Shape[] => { const k = m(p); return list.slice(0, 400).map((e) => G.move(e as Shape, k)); };

  private *command(name: string): Run {
    const doc = () => this.doc, v = this.vars;
    switch (name) {
      case "LINE": {
        const pts: P[] = [yield* this.must("First point")], made: number[] = [];
        for (;;) {
          const from: P = pts[pts.length - 1];
          const p: P | string | number | undefined = yield* this.point("Next point", { base: from, opts: pts.length > 2 ? ["Close", "Undo"] : pts.length > 1 ? ["Undo"] : [], show: (q) => [{ t: "line", a: from, b: q }] });
          if (p === undefined) return;
          if (p === "Undo") { this.drop([made.pop()!]); pts.pop(); this.last = pts[pts.length - 1]; continue; }
          if (p === "Close") { this.add({ t: "line", a: from, b: pts[0] }); return; }
          if (!Array.isArray(p) || G.same(p, from)) continue;
          made.push(this.add({ t: "line", a: from, b: p }).id); pts.push(p);
        }
      }
      case "PLINE": {
        const pts: P[] = [yield* this.must("First point")]; let bulge: number[] = [], arc = false;
        const heading = (): P => { const n = pts.length; if (n < 2) return [1, 0]; const s = G.segs(pl(pts, false, bulge)).at(-1)!; return s.k === "l" ? G.unit(G.sub(s.b, s.a)) : G.mul(G.left(G.unit(G.sub(G.segAt(s, 1), s.c))), Math.sign(s.sweep)); };
        // An arc leaves in the direction the last piece arrived.
        const bend = (q: P) => { const d = heading(), c = G.sub(q, pts[pts.length - 1]); return Math.tan(Math.atan2(G.cross(d, c), G.dot(d, c)) / 2); };
        for (;;) {
          const from: P = pts[pts.length - 1];
          const p: P | string | number | undefined = yield* this.point(arc ? "End of arc" : "Next point", { base: from, opts: [arc ? "Line" : "Arc", ...(pts.length > 2 ? ["Close"] : []), ...(pts.length > 1 ? ["Undo"] : [])], show: (q) => [pl([...pts, q], false, [...bulge, arc ? bend(q) : 0])] });
          if (p === "Arc" || p === "Line") { arc = p === "Arc"; continue; }
          if (p === "Undo") { pts.pop(); bulge.pop(); this.last = pts[pts.length - 1]; continue; }
          if (p === "Close") { this.add(pl(pts, true, [...bulge, arc ? bend(pts[0]) : 0])); return; }
          if (p === undefined) { if (pts.length > 1) this.add(pl(pts, false, bulge)); return; }
          if (!Array.isArray(p) || G.same(p, from)) continue;
          bulge = [...bulge, arc ? bend(p) : 0]; pts.push(p);
        }
      }
      case "CIRCLE": {
        const c = yield* this.point("Centre", { opts: ["3P", "2P", "Ttr"] });
        if (c === "3P") {
          const a = yield* this.must("First point on the circle"), b = yield* this.must("Second point"), at = (q: P): Shape[] => { const r = G.arc3(a, b, q); return r ? [{ t: "circle", c: r.c, r: r.r }] : []; };
          const s = at(yield* this.must("Third point", { show: at }))[0]; if (!s) throw new Error("Those points are in a line."); this.add(s); return;
        }
        if (c === "2P") { const a = yield* this.must("One end of the diameter"), at = (q: P): Shape => ({ t: "circle", c: G.mid(a, q), r: G.dist(a, q) / 2 }); this.add(at(yield* this.must("Other end", { base: a, show: (q) => [at(q)] }))); return; }
        if (c === "Ttr") {
          const x = yield* this.pick("First line or circle to touch"), y = yield* this.pick("Second line or circle to touch"), r = yield* this.num("Radius", v.fillet || 5);
          if (!x || !y || typeof x === "string" || typeof y === "string") return;
          const f = G.fillet(x, y, r); if (!f?.arc || f.arc.t !== "arc") throw new Error("No circle of that size touches both there.");
          this.add({ t: "circle", c: f.arc.c, r }); return;
        }
        if (!Array.isArray(c)) return;
        const show = (q: P): Shape[] => [{ t: "circle", c, r: G.dist(c, q) }];
        const r = yield* this.point("Radius", { base: c, opts: ["Diameter"], num: true, show });
        let n = Array.isArray(r) ? G.dist(c, r) : typeof r === "number" ? r : 0;
        if (r === "Diameter") n = (yield* this.num("Diameter", 10, { base: c, show: (q) => [{ t: "circle", c, r: G.dist(c, q) / 2 }] })) / 2;
        if (n <= 0) throw new Error("The radius must be above zero.");
        this.add({ t: "circle", c, r: n }); return;
      }
      case "ARC": {
        const a = yield* this.point("Start of arc", { opts: ["Center"] });
        if (a === "Center" || !Array.isArray(a)) {
          if (a === undefined) return;
          const c = yield* this.must("Centre"), s = yield* this.must("Start", { base: c }), at = (q: P): Shape => ({ t: "arc", c, r: G.dist(c, s), s: G.norm(G.angle(c, s)), e: G.norm(G.angle(c, q)) });
          const e = yield* this.point("End", { base: c, opts: ["Angle"], show: (q) => [at(q)] });
          this.add(Array.isArray(e) ? at(e) : at(G.polar(c, G.angle(c, s) + rad(yield* this.num("Angle", 90, { ang: true, base: c })), 1))); return;
        }
        const b = yield* this.point("Second point", { base: a, opts: ["Center", "End"] });
        if (b === "Center") { const c = yield* this.must("Centre", { base: a }), at = (q: P): Shape => ({ t: "arc", c, r: G.dist(c, a), s: G.norm(G.angle(c, a)), e: G.norm(G.angle(c, q)) }); this.add(at(yield* this.must("End", { base: c, show: (q) => [at(q)] }))); return; }
        if (b === "End") {
          const e = yield* this.must("End", { base: a }), r = yield* this.num("Radius", G.dist(a, e), { base: e }), h = G.dist(a, e) / 2;
          if (r < h - 1e-9) throw new Error("That radius is too small to reach.");
          const c = G.add(G.mid(a, e), G.mul(G.left(G.unit(G.sub(e, a))), Math.sqrt(Math.max(0, r * r - h * h)))); this.add({ t: "arc", c, r, s: G.norm(G.angle(c, a)), e: G.norm(G.angle(c, e)) }); return;
        }
        if (!Array.isArray(b)) return;
        const at = (q: P): Shape[] => { const s = G.arc3(a, b, q); return s ? [s] : []; }, s = at(yield* this.must("End", { base: b, show: at }))[0];
        if (!s) throw new Error("Those points are in a line."); this.add(s); return;
      }
      case "RECTANG": {
        let round = 0, bevel = 0, a = yield* this.point("First corner", { opts: ["Fillet", "Chamfer"] });
        if (a === "Fillet") { round = yield* this.num("Corner radius", 2); a = yield* this.must("First corner"); }
        if (a === "Chamfer") { bevel = yield* this.num("Bevel size", 2); a = yield* this.must("First corner"); }
        if (!Array.isArray(a)) return;
        const o = a, done = (s: Shape) => (round || bevel) && s.t === "pline" ? G.cornersOf(s, round || bevel, !!round) : s;
        const b = yield* this.point("Other corner", { base: undefined, opts: ["Dimensions"], show: (q) => [done(box4(o, q))] });
        const c: P = Array.isArray(b) ? b : b === "Dimensions" ? G.add(o, [yield* this.num("Width", 40), yield* this.num("Height", 20)]) : o;
        if (Math.abs(c[0] - o[0]) < 1e-9 || Math.abs(c[1] - o[1]) < 1e-9) throw new Error("A rectangle needs width and height.");
        this.add(done(box4(o, c))); return;
      }
      case "POLYGON": {
        const n = Math.round(yield* this.num("Number of sides", v.sides)); if (n < 3 || n > 1024) throw new Error("Between 3 and 1024 sides."); v.sides = n;
        const c = yield* this.must("Centre"), how = yield { k: "key", msg: "Corners on the circle, or sides touching it", opts: ["Inscribed", "Circumscribed"], def: "Inscribed" };
        const at = (q: P): Shape => { const w = Math.PI / n, r = G.dist(c, q) / (how === "Circumscribed" ? Math.cos(w) : 1), s = G.angle(c, q) + (how === "Circumscribed" ? w : 0); return pl(Array.from({ length: n }, (_, i) => G.polar(c, s + 2 * w * i, r)), true); };
        const r = yield* this.point("Radius", { base: c, num: true, show: (q) => [at(q)] });
        this.add(at(Array.isArray(r) ? r : G.add(c, [0, typeof r === "number" ? r : 10]))); return;
      }
      case "ELLIPSE": {
        const c = yield* this.must("Centre"), a = yield* this.must("End of one axis", { base: c, show: (q) => [{ t: "line", a: c, b: q }] }), major = G.sub(a, c), R = G.len(major);
        const at = (r: number): Shape => ({ t: "ellipse", c, major, ratio: Math.max(1e-4, r / R), s: 0, e: G.TAU });
        const r = yield* this.point("Half the other axis", { base: c, num: true, show: (q) => [at(G.dist(c, q))] });
        this.add(at(Array.isArray(r) ? G.dist(c, r) : typeof r === "number" ? r : R / 2)); return;
      }
      case "SPLINE": {
        const pts: P[] = [yield* this.must("First point")];
        for (;;) {
          const p = yield* this.point("Next point", { base: pts[pts.length - 1], opts: pts.length > 2 ? ["Close", "Undo"] : pts.length > 1 ? ["Undo"] : [], show: (q) => [{ t: "spline", pts: [...pts, q], closed: false }] });
          if (p === "Undo") pts.pop(); else if (Array.isArray(p)) pts.push(p);
          else { if (pts.length > 1) this.add({ t: "spline", pts, closed: p === "Close" }); return; }
        }
      }
      case "XLINE": {
        const a = yield* this.point("Point on the line", { opts: ["Hor", "Ver", "Ang"] });
        if (typeof a === "string") {
          const w = a === "Hor" ? 0 : a === "Ver" ? 90 : yield* this.num("Angle", 45), d = G.polar([0, 0], rad(w), 1), at = (q: P): Shape => ({ t: "xline", a: q, b: G.add(q, d) });
          for (;;) { const p = yield* this.point("Through point", { show: (q) => [at(q)] }); if (!Array.isArray(p)) return; this.add(at(p)); }
        }
        if (!Array.isArray(a)) return;
        for (;;) { const p = yield* this.point("Through point", { base: a, show: (q) => [{ t: "xline", a, b: q }] }); if (!Array.isArray(p)) return; if (!G.same(a, p)) this.add({ t: "xline", a, b: p }); }
      }
      case "POINT": for (;;) { const p = yield* this.point("Point"); if (!Array.isArray(p)) return; this.add({ t: "point", at: p }); }
      case "DONUT": {
        const i = yield* this.num("Inside diameter", 4), o = yield* this.num("Outside diameter", 8); if (o <= i || i < 0) throw new Error("The outside must be larger than the inside.");
        const ring = (c: P, d: number) => G.flatten({ t: "circle", c, r: d / 2 }).slice(1), at = (c: P): Shape => ({ t: "hatch", loops: i > 0 ? [ring(c, o), ring(c, i)] : [ring(c, o)], pattern: "SOLID", scale: 1, angle: 0 });
        for (;;) { const p = yield* this.point("Centre", { show: (q) => [{ t: "circle", c: q, r: o / 2 }] }); if (!Array.isArray(p)) return; this.add(at(p), { layer: doc().layer }); }
      }
      case "HATCH": case "BOUNDARY": {
        const find = (q: P): P[][] | null => G.boundary(q, this.edges());
        const make = (loops: P[][]) => name === "HATCH" ? this.add({ t: "hatch", loops, pattern: v.pattern, scale: v.hscale, angle: rad(v.hangle) }) : loops.forEach((l) => this.add(pl(l, true)));
        for (;;) {
          const p = yield* this.point("Click inside an area", { opts: name === "HATCH" ? ["Select", "Pattern", "sCale", "Angle"] : [] });
          if (p === "Pattern") { const k = yield { k: "key", msg: "Pattern", opts: Object.keys(G.PATTERNS), def: v.pattern }; v.pattern = String(k); continue; }
          if (p === "sCale") { v.hscale = Math.max(0.01, yield* this.num("Pattern scale", v.hscale)); continue; }
          if (p === "Angle") { v.hangle = yield* this.num("Pattern angle", v.hangle); continue; }
          if (p === "Select") { const s = (yield* this.some("Select closed outlines")).filter((e) => G.isClosed(e)); if (!s.length) throw new Error("None of those are closed."); s.sort((a, b) => G.area(b) - G.area(a)); make(s.map((e) => G.flatten(e, 0.01).slice(1))); this.sel.clear(); return; }
          if (!Array.isArray(p)) return;
          const l = find(p); if (l) make(l); else this.print("No closed area there. Check for gaps in the outline.", "bad");
        }
      }

      case "ERASE": this.drop((yield* this.some()).map((e) => e.id)); return;
      case "MOVE": case "COPY": {
        const s = yield* this.some(), a = yield* this.point("Base point", { def: undefined }); if (!Array.isArray(a)) return;
        const show = this.ghosts(s, (q) => G.shift(G.sub(q, a)));
        if (name === "MOVE") { const m = G.shift(G.sub(yield* this.must("Move to", { base: a, show }), a)); s.forEach((e) => this.put(e.id, G.move(e, m))); return; }
        for (;;) { const b = yield* this.point("Copy to", { base: a, opts: ["Array"], show }); if (b === "Array") { const n = Math.round(yield* this.num("How many in all", 3)), q = yield* this.must("Second one at", { base: a, show }), d = G.sub(q, a); for (let i = 1; i < Math.min(n, 2000); i++) s.forEach((e) => this.add(G.move(e, G.shift(G.mul(d, i))), e)); return; } if (!Array.isArray(b)) return; const m = G.shift(G.sub(b, a)); s.forEach((e) => this.add(G.move(e, m), e)); }
      }
      case "ROTATE": case "SCALE": {
        const s = yield* this.some(), c = yield* this.must("Base point"), turn = name === "ROTATE"; let copy = false, from = turn ? 0 : 1;
        for (;;) {
          const m = (n: number) => (turn ? G.spin(c, rad(n) - from) : G.spin(c, 0, n / from));
          const n = yield* this.point(turn ? "Angle" : "Scale factor", { base: c, num: true, opts: ["Copy", "Reference"], show: this.ghosts(s, (q) => (turn ? G.spin(c, G.angle(c, q) - from) : G.spin(c, 0, Math.max(1e-6, G.dist(c, q)) / from))) });
          if (n === "Copy") { copy = true; continue; }
          if (n === "Reference") { const a = yield* this.must("Reference: from"), b = yield* this.must("To", { base: a }); from = turn ? G.angle(a, b) : G.dist(a, b); continue; }
          if (n === undefined || typeof n === "string") return;
          const k = Array.isArray(n) ? (turn ? deg(G.angle(c, n)) : G.dist(c, n)) : n; if (!turn && k <= 0) throw new Error("The scale must be above zero.");
          s.forEach((e) => (copy ? this.add(G.move(e, m(k)), e) : this.put(e.id, G.move(e, m(k))))); return;
        }
      }
      case "MIRROR": {
        const s = yield* this.some(), a = yield* this.must("Mirror line: first point"), b = yield* this.must("Second point", { base: a, show: (q) => (G.same(a, q) ? [] : [{ t: "line", a, b: q }, ...this.ghosts(s, (x) => G.mirror(a, x))(q)]) });
        const k = yield { k: "key", msg: "Erase the originals?", opts: ["Yes", "No"], def: "No" }, m = G.mirror(a, b);
        s.forEach((e) => (k === "Yes" ? this.put(e.id, G.move(e, m)) : this.add(G.move(e, m), e))); return;
      }
      case "ALIGN": {
        const s = yield* this.some(), a = yield* this.must("First point on the object"), A = yield* this.must("Where it goes", { base: a }), b = yield* this.point("Second point on the object (Enter to only move)");
        if (!Array.isArray(b)) { s.forEach((e) => this.put(e.id, G.move(e, G.shift(G.sub(A, a))))); return; }
        const B = yield* this.must("Where it points", { base: b }), k = yield { k: "key", msg: "Scale to fit?", opts: ["Yes", "No"], def: "No" };
        const r = G.spin(a, G.angle(A, B) - G.angle(a, b), k === "Yes" ? G.dist(A, B) / G.dist(a, b) : 1), d = G.shift(G.sub(A, a)); s.forEach((e) => this.put(e.id, G.move(G.move(e, r), d))); return;
      }
      case "OFFSET": {
        const d = yield* this.num("Distance", v.offset); if (d <= 0) throw new Error("The distance must be above zero."); v.offset = d;
        for (;;) {
          const x = yield* this.pick("Select an object to offset"); if (!x || typeof x === "string") return;
          const p = yield* this.must("Which side", { show: (q) => { const o = G.offset(x.e, d, q); return o ? [o] : []; } }), o = G.offset(x.e, d, p);
          if (o) this.add(o, x.e); else this.print("It cannot be offset that far.", "bad");
        }
      }
      case "TRIM": case "EXTEND":
        for (;;) {
          const x = yield* this.pick(name === "TRIM" ? "Click the piece to remove" : "Click near the end to extend", { opts: ["Undo"], show: (q) => { const e = this.at(q, 1e9), o = e && this.edges().filter((y) => y.id !== e.id); return e && o && name === "EXTEND" && G.isCurve(e) ? [G.extend(e, q, o)].filter((y): y is Shape => !!y) : []; } });
          if (x === "Undo") { const l = this.steps.pop(); if (l) this.doc = l; continue; }
          if (!x || typeof x === "string") { this.steps = []; return; }
          const others = this.edges().filter((y) => y.id !== x.e.id), was = doc();
          if (name === "TRIM") {
            // An edge that only touches the piece cuts it too.
            const touch = others.flatMap((o): Shape[] => { if (G.isClosed(o) || o.t === "xline") return []; const S = G.segs(o); return [G.segAt(S[0], 0), G.segAt(S[S.length - 1], 1)].flatMap((q): Shape[] => { const n = G.nearest(x.e, q); if (n.d > 2e-3) return []; const f = G.nearest(x.e, G.add(n.p, [1e-3, 0])).p, g = G.nearest(x.e, G.add(n.p, [0, 1e-3])).p, u = G.left(G.unit(G.dist(f, n.p) > G.dist(g, n.p) ? G.sub(f, n.p) : G.sub(g, n.p))); return [{ t: "line", a: G.sub(n.p, G.mul(u, 0.01)), b: G.add(n.p, G.mul(u, 0.01)) }]; }); });
            const r = G.trim(x.e, x.p, [...others, ...touch]); if (r) this.swap(x.e, r); else this.print("No edge crosses that piece.", "bad"); }
          else { const r = G.extend(x.e, x.p, others); if (r) this.put(x.e.id, r); else this.print("There is no edge in that direction.", "bad"); }
          if (was !== doc()) this.steps.push(was);
        }
      case "FILLET": case "CHAMFER": {
        const round = name === "FILLET"; let many = false;
        for (;;) {
          const x = yield* this.pick(round ? `First object (radius ${v.fillet})` : `First line (${v.d1} x ${v.d2})`, { opts: [round ? "Radius" : "Distance", "Polyline", "Multiple"] });
          if (x === "Radius") { v.fillet = Math.max(0, yield* this.num("Radius", v.fillet || 5)); continue; }
          if (x === "Distance") { v.d1 = Math.max(0, yield* this.num("First distance", v.d1)); v.d2 = Math.max(0, yield* this.num("Second distance", v.d1)); continue; }
          if (x === "Multiple") { many = true; continue; }
          if (x === "Polyline") { const p = yield* this.pick("Select a polyline"); if (p && typeof p !== "string" && p.e.t === "pline") this.put(p.e.id, G.cornersOf(p.e, round ? v.fillet : v.d1, round)); return; }
          if (!x || typeof x === "string") return;
          const y = yield* this.pick("Second object"); if (!y || typeof y === "string") return;
          if (x.e.id === y.e.id && x.e.t === "pline") {
            // Two sides of one polyline: work on that corner alone.
            const e = x.e, n = e.pts.length, i = Math.floor(G.nearest(e, x.p).t) % n, j = Math.floor(G.nearest(e, y.p).t) % n, k = (i + 1) % n === j ? j : (j + 1) % n === i ? i : -1;
            if (k < 0) throw new Error("Pick two sides that meet.");
            const all = G.cornersOf({ t: "pline", pts: [e.pts[(k - 1 + n) % n], e.pts[k], e.pts[(k + 1) % n]], bulge: [0, 0, 0], closed: false }, round ? v.fillet : v.d1, round) as Extract<Shape, { t: "pline" }>;
            if (all.pts.length !== 4) throw new Error("That is too large for this corner.");
            this.put(e.id, { t: "pline", closed: e.closed, pts: e.pts.flatMap((p, q) => (q === k ? [all.pts[1], all.pts[2]] : [p])), bulge: e.bulge.flatMap((b, q) => (q === k ? [all.bulge[1], b] : [b])) });
          } else {
            const f = round ? G.fillet(x, y, v.fillet) : G.chamfer(x, y, v.d1, v.d2);
            if (!f) throw new Error(round ? "No fillet of that radius fits there." : "Chamfer needs two lines that are not parallel.");
            this.put(x.e.id, f.a); this.put(y.e.id, f.b);
            const extra = "arc" in f ? f.arc : f.line; if (extra && !(extra.t === "line" && G.same(extra.a, extra.b))) this.add(extra, x.e);
          }
          if (!many) return;
        }
      }
      case "STRETCH": {
        this.print("Drag a window from right to left over the corners to stretch.");
        const s = yield* this.some(), w = this.crossing, a = yield* this.must("Base point"), hit = (p: P) => !w || (p[0] >= w[0] && p[0] <= w[2] && p[1] >= w[1] && p[1] <= w[3]);
        const go = (e: Ent, d: P): Shape => {
          const f = (p: P) => (hit(p) ? G.add(p, d) : p);
          if (e.t === "line") return { ...e, a: f(e.a), b: f(e.b) };
          if (e.t === "pline" || e.t === "spline" || e.t === "leader") return { ...e, pts: e.pts.map(f) };
          if (e.t === "dim") return { ...e, a: f(e.a), b: f(e.b), at: f(e.at), c: e.c && f(e.c) };
          if (e.t === "arc") { const [p, m, q] = G.grips(e); if (hit(p) !== hit(q)) return G.arc3(f(p), G.add(m, G.mul(d, 0.5)), f(q)) ?? e; return hit(p) ? G.move(e, G.shift(d)) : e; }
          const c = "c" in e && e.c ? e.c : "at" in e ? e.at : null; return !c || hit(c) ? G.move(e, G.shift(d)) : e;
        };
        const b = yield* this.must("Stretch to", { base: a, show: (q) => s.map((e) => go(e, G.sub(q, a))) }); s.forEach((e) => this.put(e.id, go(e, G.sub(b, a)))); return;
      }
      case "ARRAYRECT": {
        const s = yield* this.some(), nx = Math.round(yield* this.num("Columns", 4)), ny = Math.round(yield* this.num("Rows", 3)); if (nx < 1 || ny < 1 || nx * ny * s.length > 20000) throw new Error("That many copies is not possible.");
        const b = G.boxOf(s.flatMap((e) => { const x = G.bounds(e, doc().blocks); return [[x[0], x[1]], [x[2], x[3]]] as P[]; })), dx = nx > 1 ? yield* this.num("Space between columns", +G.fmt((b[2] - b[0]) * 1.5 || 10)) : 0, dy = ny > 1 ? yield* this.num("Space between rows", +G.fmt((b[3] - b[1]) * 1.5 || 10)) : 0;
        for (let i = 0; i < nx; i++) for (let j = 0; j < ny; j++) if (i || j) s.forEach((e) => this.add(G.move(e, G.shift([i * dx, j * dy])), e)); return;
      }
      case "ARRAYPOLAR": {
        const s = yield* this.some(), c = yield* this.must("Centre of the array"), n = Math.round(yield* this.num("How many in all", 6)), w = yield* this.num("Angle to fill", 360); if (n < 2 || n * s.length > 20000) throw new Error("That many copies is not possible.");
        const step = rad(w) / (Math.abs(w) >= 360 ? n : n - 1); for (let i = 1; i < n; i++) s.forEach((e) => this.add(G.move(e, G.spin(c, step * i)), e)); return;
      }
      case "BREAK": {
        const x = yield* this.pick("Select an object, at the first break"); if (!x || typeof x === "string") return; if (!G.isCurve(x.e) || x.e.t === "xline") throw new Error("That cannot be broken.");
        let a = G.nearest(x.e, x.p).p, b = yield* this.point("Second break point", { opts: ["First"] }); if (b === "First") { a = yield* this.must("First break point"); b = yield* this.must("Second break point"); }
        this.swap(x.e, G.breakAt(x.e, a, Array.isArray(b) ? b : a)); return;
      }
      case "JOIN": {
        const s = yield* this.some("Select lines, arcs and polylines"), r = G.join(s.map((e) => e as Shape)); if (r.length === s.length) throw new Error("None of those meet end to end.");
        const f = s[0]; this.drop(s.map((e) => e.id)); r.forEach((e) => this.add(e, { layer: f.layer, color: f.color, ltype: f.ltype, lw: f.lw })); this.print(`${s.length} objects became ${r.length}.`); return;
      }
      case "EXPLODE": {
        let n = 0;
        for (const e of yield* this.some()) {
          if (e.t === "pline") { this.swap(e, G.segs(e).map(G.loose)); n++; }
          else if (e.t === "insert") { const l = G.unpack(e, doc().blocks); this.drop([e.id]); l.forEach((x) => this.add(x, x)); n++; }
          else if (e.t === "dim" || e.t === "hatch" || e.t === "leader" || e.t === "spline") {
            const d = G.draw(e, doc().blocks); this.swap(e, d.flatMap((x) => [...x.lines.filter((l) => l.length > 1).map((l): Shape => (l.length === 2 ? { t: "line", a: l[0], b: l[1] } : pl(l))), ...x.fills.map((l): Shape => (e.t === "hatch" ? pl(l, true) : { t: "hatch", loops: [l], pattern: "SOLID", scale: 1, angle: 0 })), ...(x.text ? [{ t: "text", at: e.t === "dim" ? G.sub(x.text.at, G.go(G.spin([0, 0], x.text.rot), [G.textWidth(x.text.text, x.text.h) / 2, x.text.h / 2])) : x.text.at, h: x.text.h, rot: x.text.rot, text: x.text.text } as Shape] : [])])); n++;
          }
        }
        this.print(n ? `${n} taken apart.` : "Nothing there can be taken apart."); return;
      }
      case "LENGTHEN": {
        const d = yield* this.num("Add this much (minus shortens)", 5);
        for (;;) {
          const x = yield* this.pick("Click near the end to change"); if (!x || typeof x === "string") return;
          const e = x.e, end = G.nearest(e, x.p).t > 0.5;
          if (e.t === "line") { const u = G.mul(G.unit(G.sub(e.b, e.a)), d); this.put(e.id, end ? { ...e, b: G.add(e.b, u) } : { ...e, a: G.sub(e.a, u) }); }
          else if (e.t === "arc") this.put(e.id, end ? { ...e, e: G.norm(e.e + d / e.r) } : { ...e, s: G.norm(e.s - d / e.r) }); else this.print("Lines and arcs only.", "bad");
        }
      }
      case "REVERSE": for (const e of yield* this.some()) { if (e.t === "line") this.put(e.id, { ...e, a: e.b, b: e.a }); if (e.t === "spline") this.put(e.id, { ...e, pts: [...e.pts].reverse() }); if (e.t === "pline") { const b = [...e.bulge]; const tail = b.length < e.pts.length ? [] : [b.pop()!]; this.put(e.id, { ...e, pts: [...e.pts].reverse(), bulge: [...b.reverse(), ...tail].map((x) => -x) }); } } return;
      case "MATCHPROP": { const x = yield* this.pick("Copy properties from"); if (!x || typeof x === "string") return; this.sel.clear(); const s = yield* this.some("Give them to"), i = new Set(s.map((e) => e.id)); this.doc = { ...doc(), ents: doc().ents.map((e) => (i.has(e.id) ? { ...e, layer: x.e.layer, color: x.e.color, ltype: x.e.ltype, lw: x.e.lw } : e)) }; return; }

      case "TEXT": {
        const at = yield* this.must("Text starts at"), h = yield* this.num("Height", v.text, { base: at }), r = yield* this.num("Angle", 0, { ang: true, base: at }); if (h <= 0) throw new Error("The height must be above zero."); v.text = h;
        const s = yield { k: "text", msg: "Text" }; if (s) this.add({ t: "text", at, h, rot: rad(r), text: String(s).replace(/\\n/g, "\n") }); return;
      }
      case "TEXTEDIT": {
        const x = yield* this.pick("Select text, a note or a dimension"); if (!x || typeof x === "string") return; const e = x.e; if (e.t !== "text" && e.t !== "leader" && e.t !== "dim") throw new Error("That has no text.");
        const s = yield { k: "text", msg: e.t === "dim" ? "Text (<> is the measured size)" : "Text", def: e.text ?? "<>" }; this.put(e.id, { ...e, text: String(s) }); return;
      }
      case "LEADER": {
        const pts: P[] = [yield* this.must("Arrow points at")];
        for (;;) { const p = yield* this.point("Next point (Enter for the note)", { base: pts[pts.length - 1], show: (q) => [pl([...pts, q])] }); if (Array.isArray(p)) { pts.push(p); if (pts.length < 3) continue; } break; }
        const s = yield { k: "text", msg: "Note" }; if (pts.length > 1) this.add({ t: "leader", pts, text: String(s ?? ""), h: v.dim }); return;
      }
      case "DIMLINEAR": case "DIMALIGNED": {
        const kind = name === "DIMLINEAR" ? "linear" : "aligned"; let a = yield* this.point("First point, or Enter to pick an object"), b: P;
        if (a === undefined) { const x = yield* this.pick("Select a line, arc or side"); if (!x || typeof x === "string") return; const s = G.segs(x.e)[Math.min(G.segs(x.e).length - 1, Math.floor(G.nearest(x.e, x.p).t))]; if (!s) return; a = G.segAt(s, 0); b = G.segAt(s, 1); }
        else b = yield* this.must("Second point", { base: a as P });
        const at = (q: P): Shape => ({ t: "dim", kind, a: a as P, b, at: q, h: v.dim }); this.lastDim = this.add(at(yield* this.must("Dimension line goes here", { show: (q) => [at(q)] }))) as Extract<Ent, { t: "dim" }>; return;
      }
      case "DIMCONTINUE": {
        let d = this.lastDim; if (!d || !this.get(d.id)) throw new Error("Place a linear or aligned dimension first.");
        for (;;) { const from: Extract<Ent, { t: "dim" }> = d; const p: P | string | number | undefined = yield* this.point("Next point", { base: from.b, show: (q) => [{ ...from, a: from.b, b: q }] }); if (!Array.isArray(p)) return; this.lastDim = d = this.add({ t: "dim", kind: from.kind, a: from.b, b: p, at: from.at, h: from.h }) as Extract<Ent, { t: "dim" }>; }
      }
      case "DIMRADIUS": case "DIMDIAMETER": {
        const x = yield* this.pick("Select an arc or circle", { want: (e) => G.segs(e).some((s) => s.k === "a") }); if (!x || typeof x === "string") return; const s = G.segs(x.e)[Math.min(G.segs(x.e).length - 1, Math.floor(G.nearest(x.e, x.p).t))]; if (!s || s.k !== "a") throw new Error("That is not an arc or circle.");
        const at = (q: P): Shape => ({ t: "dim", kind: name === "DIMRADIUS" ? "radius" : "diameter", a: s.c, b: G.polar(s.c, G.angle(s.c, q), s.r), at: q, h: v.dim }); this.add(at(yield* this.must("Text goes here", { show: (q) => [at(q)] }))); return;
      }
      case "DIMANGULAR": {
        const straight = (e: Ent) => G.segs(e).some((s) => s.k === "l");
        const x = yield* this.pick("First line", { want: straight }), y = yield* this.pick("Second line", { want: straight }); if (!x || !y || typeof x === "string" || typeof y === "string") return;
        const side = (q: Pick) => { const S = G.segs(q.e); return S[Math.min(S.length - 1, Math.floor(G.nearest(q.e, q.p).t))]; }, s = side(x), t = side(y); if (s?.k !== "l" || t?.k !== "l") throw new Error("Pick two straight lines.");
        const c = G.meet(s, t, true, true)[0]; if (!c) throw new Error("Those lines are parallel."); let [a, b] = [G.nearest(x.e, x.p).p, G.nearest(y.e, y.p).p]; if (G.cross(G.sub(a, c), G.sub(b, c)) < 0) [a, b] = [b, a];
        const at = (q: P): Shape => ({ t: "dim", kind: "angular", a, b, c, at: q, h: v.dim }); this.add(at(yield* this.must("Arc goes here", { show: (q) => [at(q)] }))); return;
      }

      case "BLOCK": {
        const n = String((yield { k: "text", msg: "Name of the symbol" }) ?? "").trim(); if (!n) return; const s = yield* this.some("Objects in the symbol"), base = yield* this.must("Base point");
        if (s.some((e) => e.t === "insert" && e.name === n)) throw new Error("A symbol cannot contain itself.");
        this.doc = { ...doc(), blocks: { ...doc().blocks, [n]: { base, ents: s } } }; this.drop(s.map((e) => e.id)); this.add({ t: "insert", name: n, at: base, scale: 1, rot: 0, flip: false }); this.print(`Symbol "${n}" holds ${s.length} objects.`); return;
      }
      case "INSERT": {
        const names = Object.keys(doc().blocks).filter((n) => !n.startsWith("*")); if (!names.length) throw new Error("There are no symbols yet. Make one with BLOCK.");
        const n = names.length === 1 ? names[0] : String(yield { k: "key", msg: "Symbol", opts: names, def: names[0] }); if (!doc().blocks[n]) return;
        const at = (p: P, scale = 1, rot = 0): Shape => ({ t: "insert", name: n, at: p, scale, rot, flip: false }), show = (e: Shape) => G.unpack({ ...e, id: 0, layer: "0", color: null, ltype: null, lw: null } as Extract<Ent, { t: "insert" }>, doc().blocks);
        const p = yield* this.must("Goes here", { show: (q) => show(at(q)) }), k = yield* this.num("Scale", 1), r = yield* this.num("Angle", 0, { ang: true, base: p }); if (k <= 0) throw new Error("The scale must be above zero."); this.add(at(p, k, rad(r))); return;
      }
      case "PURGE": {
        const used = new Set<string>(), walk = (l: Ent[]) => l.forEach((e) => { if (e.t === "insert" && !used.has(e.name)) { used.add(e.name); walk(doc().blocks[e.name]?.ents ?? []); } }); walk(doc().ents);
        const blocks = Object.fromEntries(Object.entries(doc().blocks).filter(([n]) => used.has(n))), on = new Set([...doc().ents, ...Object.values(blocks).flatMap((b) => b.ents)].map((e) => e.layer)), layers = doc().layers.filter((l) => l.name === "0" || l.name === doc().layer || on.has(l.name));
        this.print(`Removed ${Object.keys(doc().blocks).length - used.size} symbols and ${doc().layers.length - layers.length} layers.`); this.doc = { ...doc(), blocks, layers }; return;
      }

      case "EXTRUDE": case "REVOLVE": {
        const s = (yield* this.some("Select closed outlines")).filter((e) => G.isClosed(e)); if (!s.length) throw new Error("Nothing closed is selected. JOIN or BOUNDARY can close an outline.");
        if (name === "EXTRUDE") { const h = yield* this.num("Height", v.height); if (!h) throw new Error("The height cannot be zero."); v.height = h; this.print(this.shell.solid?.("extrude", s, h) ?? ""); return; }
        const a = yield* this.must("Axis: first point"), b = yield* this.must("Second point", { base: a, show: (q) => [{ t: "line", a, b: q }] }), w = yield* this.num("Angle", 360, { ang: true, base: a }); this.print(this.shell.solid?.("revolve", s, w, [a, b]) ?? ""); return;
      }

      case "DIST": { const a = yield* this.must("From"), b = yield* this.must("To", { base: a, show: (q) => [{ t: "line", a, b: q }] }), d = G.sub(b, a); this.print(`Distance ${G.fmt(G.len(d), 4)}, angle ${G.fmt(deg(G.norm(Math.atan2(d[1], d[0]))), 2)}°, across ${G.fmt(d[0], 4)}, up ${G.fmt(d[1], 4)}`); return; }
      case "ID": { const p = yield* this.must("Point"); this.print(say2(p)); return; }
      case "AREA": {
        const p = yield* this.point("Click inside an area", { opts: ["Object"] });
        if (p === "Object") { const x = yield* this.pick("Select an object"); if (x && typeof x !== "string") this.print(`Area ${G.fmt(G.area(x.e), 3)} mm², length ${G.fmt(G.length(x.e), 3)} mm`); return; }
        if (!Array.isArray(p)) return; const l = G.boundary(p, this.edges()); if (!l) throw new Error("No closed area there.");
        this.print(`Area ${G.fmt(G.area({ t: "hatch", loops: l, pattern: "SOLID", scale: 1, angle: 0 }), 2)} mm², around ${G.fmt(l.reduce((n, r) => n + G.length(pl(r, true)), 0), 2)} mm`); return;
      }
      case "LIST": for (const e of yield* this.some()) { const c = G.isCurve(e); this.print(`${NAMES_OF[e.t]} on layer ${e.layer}${c && e.t !== "xline" ? `, length ${G.fmt(G.length(e), 3)}` : ""}${G.isClosed(e) ? `, area ${G.fmt(G.area(e), 3)}` : ""}${"r" in e ? `, radius ${G.fmt(e.r, 4)}, centre ${say2(e.c)}` : ""}${e.t === "line" ? `, ${say2(e.a)} to ${say2(e.b)}` : ""}`); } return;

      case "LAYER": { const n = String((yield { k: "text", msg: "Layer to use (a new name makes it)", def: doc().layer }) ?? "").trim(); if (!n) return; if (!doc().layers.some((l) => l.name === n)) this.doc = { ...doc(), layers: [...doc().layers, layer(n)] }; this.setLayer(n, { on: true, frozen: false }); this.doc = { ...doc(), layer: n }; return; }
      case "LAYISO": { const on = new Set((yield* this.some()).map((e) => e.layer)); this.hidden = doc().layers.filter((l) => l.on && !on.has(l.name)).map((l) => l.name); this.doc = { ...doc(), layers: doc().layers.map((l) => ({ ...l, on: on.has(l.name) })), layer: [...on][0] }; this.sel.clear(); return; }
      case "LAYUNISO": { const h = this.hidden; this.doc = { ...doc(), layers: doc().layers.map((l) => (!h || h.includes(l.name) ? { ...l, on: true } : l)) }; this.hidden = null; return; }
      case "LAYOFF": { const x = yield* this.pick("Click something on the layer to hide"); if (x && typeof x !== "string") this.setLayer(x.e.layer, { on: false }); return; }
      case "LTSCALE": this.doc = { ...doc(), ltscale: Math.max(0.01, yield* this.num("Dash size", doc().ltscale)) }; return;

      case "SELECTALL": this.free.forEach((e) => this.sel.add(e.id)); return;
      case "COPYCLIP": case "CUTCLIP": { const s = yield* this.some(), b = G.boxOf(s.flatMap((e) => { const x = G.bounds(e, doc().blocks); return [[x[0], x[1]]] as P[]; })); this.clip = { base: [b[0], b[1]], ents: s }; this.print(`${s.length} copied.`); if (name === "CUTCLIP") this.drop(s.map((e) => e.id)); return; }
      case "PASTECLIP": { const c = this.clip; if (!c) throw new Error("Nothing has been copied."); const p = yield* this.must("Paste here", { show: this.ghosts(c.ents, (q) => G.shift(G.sub(q, c.base))) }); c.ents.forEach((e) => this.add(G.move(e, G.shift(G.sub(p, c.base))), e)); return; }
      case "ZOOM": {
        const a = yield* this.point("Corner of a window", { opts: ["Extents", "All", "Previous", "In", "Out"], def: "Extents" });
        if (Array.isArray(a)) { const b = yield* this.must("Other corner", { show: (q) => [box4(a, q)] }); this.shell.zoom?.({ a, b }); } else this.shell.zoom?.(a === "Previous" ? "previous" : a === "In" ? "in" : a === "Out" ? "out" : "extents"); return;
      }
      case "ORTHO": case "OSNAP": case "GRID": case "SNAP": case "POLAR": this.toggle(name.toLowerCase() as keyof Modes); return;
      default: this.shell.action?.(name); return;
    }
  }
  private steps: Doc[] = [];
  toggle(k: keyof Modes) {
    this.modes = { ...this.modes, [k]: !this.modes[k] };
    // As in AutoCAD, right angles and angle tracking replace each other.
    if (k === "ortho" && this.modes.ortho) this.modes.polar = false;
    if (k === "polar" && this.modes.polar) this.modes.ortho = false;
    this.changed();
  }

  // ---- Where the pointer really is ----

  private acquired: P[] = [];
  /** Snap a pointer position: to objects first, then tracking lines, then angles, then the grid. */
  aim(raw: P, reach: number, grid: number, grip?: P): { p: P; mark?: string; guide?: [P, P][] } {
    const a = this.ask, m = this.modes, base = grip ?? a?.base;
    const wants = grip || (a && (a.k === "point" || a.k === "num"));
    let out: { p: P; mark?: string; guide?: [P, P][] } = { p: raw };
    if (wants && m.osnap) {
      const s = this.snap(raw, reach, base);
      if (s) { out = { p: s.p, mark: s.mark }; if (m.track && s.mark !== "Nearest" && !this.acquired.some((q) => G.same(q, s.p))) this.acquired = [...this.acquired.slice(-2), s.p]; this.cursor = out.p; return out; }
    }
    if (wants && base && m.ortho) { const d = G.sub(raw, base); out.p = Math.abs(d[0]) >= Math.abs(d[1]) ? [raw[0], base[1]] : [base[0], raw[1]]; }
    else if (wants) {
      const guide: [P, P][] = []; let p = raw;
      if (base && m.polar && G.dist(raw, base) > reach) { const w = G.angle(base, raw), k = Math.round(w / (Math.PI / 12)) * (Math.PI / 12), q = G.polar(base, k, G.dist(base, raw) * Math.cos(w - k)); if (G.dist(q, raw) < reach) { p = q; guide.push([base, q]); } }
      if (m.track && m.osnap) for (const t of this.acquired) { if (G.dist(t, raw) < reach * 2) continue; for (const i of [0, 1] as const) if (Math.abs(raw[i] - t[i]) < reach) {
        // Line up with a point just visited; on an angle too, take the crossing.
        const line: G.Seg = { k: "l", a: t, b: G.add(t, i ? [1, 0] : [0, 1]) };
        const q = guide.length ? G.meet({ k: "l", a: guide[0][0], b: guide[0][1] }, line, true, true)[0] : ([i ? p[0] : t[0], i ? t[1] : p[1]] as P); if (q && G.dist(q, raw) < reach * 2) { p = q; guide.push([t, q]); if (guide[0]) guide[0][1] = q; } } }
      out = { p, guide };
    }
    if (m.snap && !out.guide?.length && (!base || !m.ortho)) out.p = [Math.round(out.p[0] / grid) * grid, Math.round(out.p[1] / grid) * grid];
    this.cursor = out.p;
    return out;
  }
  clearTracks() { this.acquired = []; }
  private snap(p: P, reach: number, base?: P): { p: P; mark: string } | null {
    const box: G.Box = [p[0] - reach, p[1] - reach, p[0] + reach, p[1] + reach], hits: { p: P; mark: string; w: number }[] = [], near: Ent[] = [];
    const say = (q: P | undefined, mark: string, w: number) => { if (q && G.dist(q, p) <= reach) hits.push({ p: q, mark, w }); };
    for (const e of this.shown.filter((x) => x.t === "xline" || G.boxHit(this.box(x), box, x.t === "arc" ? x.r : 0)).flatMap((x) => (x.t === "insert" ? (say(x.at, "Insert", 1), G.unpack(x, this.doc.blocks)) : [x]))) {
      if (e.t === "point" || e.t === "text") { say(e.at, "Node", 1); continue; }
      if (!G.isCurve(e)) continue;
      const S = G.segs(e), smooth = e.t === "ellipse" || e.t === "spline";
      for (const s of S) if (s.k === "a" && (G.dist(s.c, p) <= reach || Math.abs(G.dist(s.c, p) - s.r) <= reach)) { say(s.c, "Center", 1.2); for (let i = 0; i < 4; i++) { const q = G.polar(s.c, (i * Math.PI) / 2, s.r); if (G.nearSeg(s, q).d < 1e-6) say(q, "Quadrant", 1.3); } }
      if (e.t === "ellipse") say(e.c, "Center", 1.2);
      const n = G.nearest(e, p); if (n.d > reach) continue;
      near.push(e);
      if (e.t !== "xline" && !smooth) for (const s of S) { if (e.t !== "circle") { say(G.segAt(s, 0), "Endpoint", 1); say(G.segAt(s, 1), "Endpoint", 1); say(G.segAt(s, 0.5), "Midpoint", 1.1); } }
      if (smooth && !G.isClosed(e)) { say(G.segAt(S[0], 0), "Endpoint", 1); say(G.segAt(S[S.length - 1], 1), "Endpoint", 1); }
      if (e.t === "spline") e.pts.forEach((q) => say(q, "Node", 1.1));
      if (base) for (const s of S) {
        if (s.k === "l") { const u = G.unit(G.sub(s.b, s.a)), q = G.add(s.a, G.mul(u, G.dot(G.sub(base, s.a), u))); if (!smooth && G.nearSeg(s, q).d < 1e-6 && !G.same(q, base)) say(q, "Perpendicular", 1.4); }
        else { const d = G.dist(base, s.c); if (d > 1e-9) say(G.polar(s.c, G.angle(s.c, base), s.r), "Perpendicular", 1.5); if (d > s.r) for (const k of [1, -1]) { const q = G.polar(s.c, G.angle(s.c, base) + k * Math.acos(s.r / d), s.r); if (G.nearSeg(s, q).d < 1e-6) say(q, "Tangent", 1.35); } }
      }
      say(n.p, "Nearest", 9);
    }
    for (let i = 0; i < Math.min(near.length, 12); i++) for (let j = i + 1; j < Math.min(near.length, 12); j++) for (const q of G.intersect(near[i], near[j])) if (q[0] >= box[0] && q[0] <= box[2]) say(q, "Intersection", 1.05);
    hits.sort((a, b) => (G.dist(a.p, p) + reach * 0.3) * a.w - (G.dist(b.p, p) + reach * 0.3) * b.w);
    return hits[0] ?? null;
  }
}
export const NAMES_OF: Record<Shape["t"], string> = { line: "Line", xline: "Construction line", circle: "Circle", arc: "Arc", ellipse: "Ellipse", pline: "Polyline", spline: "Spline", point: "Point", text: "Text", leader: "Leader", dim: "Dimension", hatch: "Hatch", insert: "Symbol" };
