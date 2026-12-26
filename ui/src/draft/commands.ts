/** The command line: AutoCAD-style commands, short names, options and typed coordinates.
 *  Each command is a generator that asks for what it needs; clicks and typing answer it. */
import * as G from "./geom.ts";
import type { Ent, P, Shape } from "./geom.ts";
import { relink, size, spot, tieAt } from "./links.ts";
import { MORE } from "./more.ts";
import { EVERYDAY, instead } from "./everyday.ts";
import { MAKE, unsized } from "./make.ts";
import { greet, TEMPLATE, type Logo, type Store } from "./template.ts";
import { goodMark, GUIDE, RELEASE, viewWords } from "./release.ts";
import type { Sheet } from "./sheet.ts";
import { settle, type Std } from "./tables.ts";
import { distorts, loose, dress, isView, roundTie, type Job, type PartRow } from "./views.ts";

export type Layer = { name: string; color: string; ltype: string; lw: number; on: boolean; frozen: boolean; locked: boolean; /** Seen on screen, left off paper. */ noplot?: boolean };
export type Unit = "mm" | "cm" | "m" | "in" | "ft";
export const UNIT_MM: Record<Unit, number> = { mm: 1, cm: 10, m: 1000, in: 25.4, ft: 304.8 };
export type Units = { unit: Unit; kind: G.LengthKind; prec: number; aprec: number };
export type Doc = {
  ents: Ent[]; layers: Layer[]; layer: string; blocks: G.Blocks; ltscale: number;
  /** Dimension styles, and the one in use. */
  dims: Record<string, G.DimStyle>; dim: string; units: Units; ptype: number; psize: number; sheets: Sheet[];
  /** ASME or ISO, first or third angle, general tolerances; and the model's parts when views were last drawn. */
  std?: Std; parts?: PartRow[];
  /** The firm's picture for the title block, and what a template says of sheets to come. */
  logo?: Logo; firm?: { title: Record<string, string>; block: boolean; paper: string; own?: string };
  /** How the layers were set, by the name they were kept under. */
  states?: Record<string, Layer[]>;
  /** While a symbol is being edited: its name, and the drawing it belongs to. */
  edit?: { name: string; ents: Ent[] };
};
export type Ask = {
  k: "point" | "pick" | "select" | "num" | "text" | "key" | "wait";
  /** What is being waited for, for "wait". */
  job?: Job;
  /** A pick may reach the lines inside a view of the model. */
  into?: boolean;
  msg: string;
  /** Keywords; the capitals are the short form. */
  opts?: string[];
  /** Rubber band from here; also what @ and plain distances are measured from. */
  base?: P;
  def?: string | number;
  /** The number is an angle in degrees. */
  ang?: boolean;
  /** For a point or a keyword: a plain number is an answer too, not a distance. */
  num?: boolean;
  show?: (p: P) => Shape[];
  /** Only these can be picked. */
  want?: (e: Ent) => boolean;
  /** A line dragged across objects picks each of them. */
  fence?: boolean;
  /** What a click here would take away. */
  gone?: (p: P) => Shape[];
  /** The text may have several lines. */
  lines?: boolean;
};
export type Pick = { e: Ent; p: P; /** Shift was held: the opposite, as TRIM and EXTEND do. */ shift?: boolean; /** The line lies inside this view, as its n-th; `e` carries the view's number. */ view?: Extract<Ent, { t: "insert" }>; n?: number };
export type Run = Generator<Ask, unknown, unknown>;
export type Modes = { ortho: boolean; polar: boolean; osnap: boolean; track: boolean; grid: boolean; snap: boolean; dyn: boolean };

export const LTYPES: Record<string, number[]> = { Continuous: [], Dashed: [6, 3], Hidden: [3, 1.5], Center: [15, 3, 3, 3], Phantom: [15, 3, 3, 3, 3, 3], Dot: [0.2, 2.5], DashDot: [6, 3, 0.2, 3], Border: [12, 3, 12, 3, 0.2, 3], Divide: [6, 2, 0.2, 2, 0.2, 2] };
export const WEIGHTS = [0.05, 0.09, 0.13, 0.18, 0.25, 0.35, 0.5, 0.7, 1, 1.4, 2];
export const layer = (name: string, color = "#ffffff", ltype = "Continuous", lw = 0.25): Layer => ({ name, color, ltype, lw, on: true, frozen: false, locked: false });
export const blank = (): Doc => ({ ents: [], layers: [layer("0"), layer("Hidden", "#f0a26b", "Hidden", 0.18), layer("Center", "#e8635a", "Center", 0.18), layer("Dimensions", "#59c3b0", "Continuous", 0.18), layer("Hatch", "#8b93a7", "Continuous", 0.13)], layer: "0", blocks: {}, ltscale: 1, dims: { Standard: { ...G.STANDARD } }, dim: "Standard", units: { unit: "mm", kind: "decimal", prec: 4, aprec: 2 }, ptype: 2, psize: 2, sheets: [] });
/** The snaps, with the words that ask for one of them once. */
export const SNAPS: [name: string, ...words: string[]][] = [["Endpoint", "END", "ENDP"], ["Midpoint", "MID"], ["Center", "CEN"], ["Geometric center", "GCE"], ["Node", "NOD"], ["Quadrant", "QUA"], ["Intersection", "INT"], ["Extension", "EXT"], ["Insert", "INS"], ["Perpendicular", "PER", "PERP"], ["Tangent", "TAN"], ["Parallel", "PAR"], ["Nearest", "NEA"]];
/** The numbered colours AutoCAD people type, in this app's shades. */
export const NAMED: Record<string, string> = { Red: "#e8635a", Yellow: "#f2c94c", Green: "#7bc96f", Cyan: "#59c3b0", Blue: "#5b9cf5", Magenta: "#e67fc1", White: "#ffffff", Orange: "#f0a26b", Violet: "#a48af0", Grey: "#8b93a7" };
/** "red", "1", "#e0a030" or "bylayer" (null); undefined when it is none of those. */
export function colour(s: string): string | null | undefined {
  const t = s.trim(), w = t.toLowerCase();
  if (w === "bylayer" || w === "layer") return null;
  if (/^#[0-9a-f]{6}$/i.test(t)) return w;
  const k = Object.keys(NAMED), i = k.findIndex((n) => n.toLowerCase() === w); if (i >= 0) return NAMED[k[i]];
  return +t >= 1 && +t <= 7 && Number.isInteger(+t) ? NAMED[k[+t - 1]] : undefined;
}
/** A typed number: 12.5, 1/2, 2-1/2, 5'-6 1/2" without the space, 1:50, or a sum such as 25/2+3. NaN when it is none of those. */
export function amount(s: string, unit: Unit = "mm"): number {
  const t = s.trim();
  if (/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(t)) return +t;
  const m = t.match(/^([+-])?(?:(\d+(?:\.\d*)?)')?-?(?:(\d+(?:\.\d*)?)(?=["-]|$))?(?:-?(\d+)\/(\d+))?"?$/);
  if (m && (m[2] || m[3] || m[4]) && +m[5] !== 0) { const n = (+(m[2] ?? 0) * 12 + +(m[3] ?? 0) + (m[4] ? +m[4] / +m[5] : 0)) * (m[1] === "-" ? -1 : 1); return /['"]/.test(t) ? (n * 25.4) / UNIT_MM[unit] : n; }
  const r = t.match(/^(\d+\.?\d*):(\d+\.?\d*)$/); if (r) return +r[2] ? +r[1] / +r[2] : NaN;
  if (!/^[\d.+\-*/()]+$/.test(t)) return NaN;
  let i = 0;
  const atom = (): number => { if (t[i] === "-") { i++; return -atom(); } if (t[i] === "(") { i++; const v = sum(); return t[i++] === ")" ? v : NaN; } const n = t.slice(i).match(/^(\d+\.?\d*|\.\d+)/); if (!n) return NaN; i += n[0].length; return +n[0]; };
  const product = (): number => { let v = atom(); while (t[i] === "*" || t[i] === "/") v = t[i++] === "*" ? v * atom() : v / atom(); return v; };
  const sum = (): number => { let v = product(); while (t[i] === "+" || t[i] === "-") v = t[i++] === "+" ? v + product() : v - product(); return v; };
  const v = sum(); return i === t.length && Number.isFinite(v) ? v : NaN;
}

/** name: [what it does, group, short names...] */
export const COMMANDS: Record<string, [string, string, ...string[]]> = {
  LINE: ["Straight lines", "Draw", "L"], PLINE: ["Joined lines and arcs", "Draw", "PL"], CIRCLE: ["Circle", "Draw", "C"], ARC: ["Arc", "Draw", "A"],
  RECTANG: ["Rectangle", "Draw", "REC", "RECTANGLE"], POLYGON: ["Regular polygon", "Draw", "POL"], ELLIPSE: ["Ellipse", "Draw", "EL"], SPLINE: ["Smooth curve", "Draw", "SPL"],
  XLINE: ["Endless construction line", "Draw", "XL"], RAY: ["Construction line with one end", "Draw"], POINT: ["Point", "Draw", "PO"], DIVIDE: ["Points at equal parts", "Draw", "DIV"], MEASURE: ["Points at a set distance", "Draw", "ME"],
  HATCH: ["Fill an area", "Draw", "H", "BH"], BOUNDARY: ["Outline around a point", "Draw", "BO"], DONUT: ["Ring", "Draw", "DO"], REVCLOUD: ["Revision cloud", "Draw"],
  MOVE: ["Move", "Modify", "M"], COPY: ["Copy", "Modify", "CO", "CP"], ROTATE: ["Rotate", "Modify", "RO"], SCALE: ["Scale", "Modify", "SC"], MIRROR: ["Mirror", "Modify", "MI"],
  OFFSET: ["Parallel copy", "Modify", "O"], TRIM: ["Cut back to edges", "Modify", "TR"], EXTEND: ["Lengthen to an edge", "Modify", "EX"], FILLET: ["Round a corner", "Modify", "F"], CHAMFER: ["Bevel a corner", "Modify", "CHA"],
  STRETCH: ["Stretch", "Modify", "S"], ARRAY: ["Rows, circle or path of copies", "Modify", "AR"], ARRAYRECT: ["Rows and columns", "Modify"], ARRAYPOLAR: ["Copies around a point", "Modify", "ARP"], ARRAYPATH: ["Copies along a path", "Modify"],
  BREAK: ["Break in two", "Modify", "BR"], BREAKATPOINT: ["Break at one point", "Modify"], JOIN: ["Join end to end", "Modify", "J"], PEDIT: ["Edit a polyline", "Modify", "PE"],
  MLINE: ["Two lines side by side, as for a wall", "Draw", "ML"], BLEND: ["Smooth curve between two ends", "Draw"], SOLID: ["Filled triangle or four-sided shape", "Draw", "SO"], NCOPY: ["Copy a line out of a symbol or view", "Modify"], SETBYLAYER: ["Colour, line type and weight from the layer again", "Modify"],
  EXPLODE: ["Take apart", "Modify", "X", "XPLODE", "BURST"], LENGTHEN: ["Change length", "Modify", "LEN"], ALIGN: ["Move and turn to fit", "Modify", "AL"], ERASE: ["Delete", "Modify", "E", "DELETE"], OOPS: ["Bring back what was deleted last", "Modify"], OVERKILL: ["Remove doubles and overlaps", "Modify"],
  REVERSE: ["Reverse direction", "Modify"], MATCHPROP: ["Copy properties", "Modify", "MA"], CHPROP: ["Change a property", "Modify", "CH", "PR", "MO", "PROPERTIES"], HATCHEDIT: ["Change a hatch", "Modify", "HE"], DRAWORDER: ["Bring to front or send to back", "Modify", "DR"],
  GROUP: ["Keep objects together", "Modify", "G"], UNGROUP: ["Undo a group", "Modify"],
  TEXT: ["Single line text", "Annotate", "DT"], MTEXT: ["Text in a box", "Annotate", "T", "MT"], TEXTEDIT: ["Edit text", "Annotate", "ED", "DDEDIT", "MLEADEREDIT", "MLE"], FIND: ["Find and replace words", "Annotate"], LEADER: ["Arrow with a note", "Annotate", "LE", "MLEADER", "MLD", "QLEADER"],
  DIM: ["Size of what you point at", "Annotate"], DIMLINEAR: ["Horizontal or vertical size", "Annotate", "DLI"], DIMALIGNED: ["Size along a slope", "Annotate", "DAL"], DIMRADIUS: ["Radius", "Annotate", "DRA"], DIMDIAMETER: ["Diameter", "Annotate", "DDI"], DIMANGULAR: ["Angle", "Annotate", "DAN"],
  DIMARC: ["Length along an arc", "Annotate", "DAR"], DIMORDINATE: ["Distance from the origin", "Annotate", "DOR"], DIMCONTINUE: ["Next size in a row", "Annotate", "DCO"], DIMBASELINE: ["Next size from the same start", "Annotate", "DBA"], QDIM: ["Sizes for several objects at once", "Annotate"],
  DIMSET: ["Chain, baseline or ordinate sizes over many points", "Annotate", "DSET"], DIMHOLE: ["Hole note: how many, how wide, how deep", "Annotate", "HOLE"], THREAD: ["Thread in a hole note", "Annotate"],
  DIMTOL: ["Tolerance, fit, basic or reference on a size", "Tolerances", "DTOL"], GENTOL: ["General tolerance for the rest", "Tolerances"], TOLERANCE: ["Feature control frame", "Tolerances", "TOL", "FCF"], DATUM: ["Datum letter on a feature", "Tolerances"], DATUMTARGET: ["Datum target", "Tolerances"], FINISH: ["Surface finish", "Tolerances"], WELD: ["Weld symbol", "Tolerances"], TOLCHECK: ["Look for tolerances that make no sense", "Tolerances"], STACKUP: ["Tolerance stack-up along a chain", "Tolerances", "STACK"],
  HOLETABLE: ["Table of holes with their places", "Tables"], PARTSLIST: ["Parts list with material and mass", "Tables", "BOM"], BALLOON: ["Item number on a part", "Tables"],
  MAKEDRAWING: ["Whole drawing from the 3D model: views, sizes, sheet", "Sheet", "MD", "DRAWING"], AUTODIM: ["Give every size that is missing", "Annotate", "AD"], DIMCHECK: ["What has no size yet, and what has two", "Annotate", "DCK"],
  VIEWBASE: ["Views drawn from the 3D model", "Model views", "VB"], VIEWPROJ: ["Another view beside one", "Model views", "VP"], VIEWSECTION: ["Section through a view", "Model views", "VS", "SECTION"], VIEWDETAIL: ["Enlarge part of a view", "Model views", "VD"], VIEWBREAK: ["Shorten a long view", "Model views"], VIEWEDIT: ["Lines, scale and parts of a view", "Model views"], VIEWUPDATE: ["Draw the views again from the model", "Model views", "VU"], DRAFTSTD: ["ASME or ISO, first or third angle", "Model views"],
  DIMSPACE: ["Even space between sizes", "Annotate"], DIMTEDIT: ["Move the words of a size", "Annotate", "DIMTED"], DIMEDIT: ["Change or put back the words of sizes", "Annotate", "DED"], SCALETEXT: ["Change the height of text", "Annotate"], JUSTIFYTEXT: ["Hold text by another corner, without moving it", "Annotate"], TEXTALIGN: ["Line up pieces of text", "Annotate", "TA"], TXT2MTXT: ["Join lines of text into one box", "Annotate"], TCASE: ["Capitals or small letters", "Annotate"], TABLE: ["Table to type in", "Tables", "TB"], TABLEDIT: ["Change a cell, row or column of a table", "Tables"],
  CENTERMARK: ["Centre lines of a circle", "Annotate", "CM", "DCE", "DIMCENTER"], CENTERLINE: ["Centre line between two lines", "Annotate", "CL"], DIMSTYLE: ["Dimension styles", "Annotate", "D", "DST", "DDIM"], DIMUPDATE: ["Give dimensions the current style", "Annotate"],
  BLOCK: ["Make a reusable symbol", "Block", "B"], INSERT: ["Place a symbol", "Block", "I"], BEDIT: ["Edit a symbol everywhere", "Block", "BE", "REFEDIT"], BCLOSE: ["Finish editing a symbol", "Block", "BC", "REFCLOSE"], ATTDEF: ["Text to fill in when a symbol is placed", "Block", "ATT"], ATTEDIT: ["Change a symbol's filled-in text", "Block", "ATE", "EATTEDIT"], RENAME: ["Rename a symbol, layer or style", "Block", "REN"], PURGE: ["Remove unused symbols and layers", "Block", "PU"],
  EXTRUDE: ["Give a closed outline height", "3D", "EXT"], REVOLVE: ["Spin an outline around an axis", "3D", "REV"],
  FLATSHOT: ["Bring in views of the 3D model", "3D", "VIEWS"],
  DIST: ["Distance", "Inquiry", "DI", "MEA", "MEASUREGEOM"], AREA: ["Area and perimeter", "Inquiry", "AA"], LIST: ["Facts about objects", "Inquiry", "LI"], ID: ["Coordinates of a point", "Inquiry"],
  LAYER: ["Make or switch layer", "Layers", "LA"], LAYMCUR: ["Draw on an object's layer", "Layers"], LAYMCH: ["Move objects to another's layer", "Layers"], LAYISO: ["Show only these layers", "Layers"], LAYUNISO: ["End showing only some layers", "Layers"], LAYOFF: ["Hide a layer", "Layers"], LAYON: ["Show all layers", "Layers"], LAYFRZ: ["Freeze a layer", "Layers"], LAYTHW: ["Thaw all layers", "Layers"], LAYLCK: ["Lock a layer", "Layers"], LAYULK: ["Unlock a layer", "Layers"], LAYCUR: ["Move objects to the current layer", "Layers"], COPYTOLAYER: ["Copy objects to another layer", "Layers"], LAYERSTATE: ["Keep and bring back how the layers are set", "Layers", "LAS", "LMAN"], LAYMRG: ["Merge one layer into another", "Layers"], LAYDEL: ["Delete a layer and what is on it", "Layers"],
  COLOR: ["Colour for new objects", "Layers", "COL", "COLOUR"], LINETYPE: ["Line type for new objects", "Layers", "LT"], LWEIGHT: ["Line weight for new objects", "Layers", "LW"], LTSCALE: ["Dash size", "Layers", "LTS"],
  SELECTALL: ["Select everything", "Edit", "ALL"], SELECTSIMILAR: ["Select objects like these", "Edit"], QSELECT: ["Select by a property", "Edit"], U: ["Undo", "Edit"], UNDO: ["Undo several steps, or back to a mark", "Edit"], REDO: ["Redo", "Edit"], COPYCLIP: ["Copy to clipboard", "Edit"], COPYBASE: ["Copy with a base point", "Edit"], CUTCLIP: ["Cut", "Edit"], PASTECLIP: ["Paste", "Edit"], PASTEORIG: ["Paste in the same place", "Edit"],
  ISOLATE: ["Show only these objects", "Edit", "ISOLATEOBJECTS"], HIDEOBJECTS: ["Hide objects", "Edit"], UNISOLATE: ["Show hidden objects again", "Edit", "UNISOLATEOBJECTS"],
  REGEN: ["Draw the screen again", "View", "RE", "REDRAW", "REGENALL", "R"], ZOOM: ["Zoom", "View", "Z"], PAN: ["Move the view", "View", "P"], PLOT: ["Print to PDF", "File", "PRINT"], DXFOUT: ["Save as DXF", "File", "SAVEAS", "QSAVE", "SAVE"], DXFIN: ["Open a DXF", "File", "OPEN"], NEW: ["New drawing", "File"],
  LAYOUT: ["Make, switch or remove a sheet", "Sheet", "LO", "SHEET"], PAGESETUP: ["Paper size and direction", "Sheet"], TITLEBLOCK: ["Fill in the title block, or use your own", "Sheet"], TEMPLATE: ["Keep a title block and logo for other drawings", "Sheet"], REVISION: ["Add to the revision table", "Sheet"], MVIEW: ["Add a view to the sheet", "Sheet", "MV"], VPSCALE: ["Scale of a view on the sheet", "Sheet"],
  ORTHO: ["Right angles on or off", "Settings"], OSNAP: ["Object snap on or off", "Settings"], DSETTINGS: ["Choose the object snaps", "Settings", "DS", "OS", "SE"], GRID: ["Grid on or off", "Settings"], SNAP: ["Grid snap on or off", "Settings", "SN"], POLAR: ["Angle tracking on or off", "Settings"], POLARANG: ["Step of angle tracking", "Settings"], PICKSTYLE: ["Pick whole groups on or off", "Settings"], UNITS: ["Units and decimals", "Settings", "UN"], PTYPE: ["How points look", "Settings", "DDPTYPE", "PDMODE"],
};
const NAMES = new Map(Object.entries(COMMANDS).flatMap(([n, [, , ...a]]) => [n, ...a].map((x) => [x, n] as const)));
export const resolve = (s: string) => NAMES.get(s.trim().toUpperCase().replace(/^['_-]+/, "")) ?? null;
/** Commands that start with what has been typed, short names first. */
export function suggest(s: string): { name: string; about: string; short?: string }[] {
  const q = s.trim().toUpperCase();
  if (!q) return [];
  const exact = resolve(q);
  const list = Object.keys(COMMANDS).filter((n) => n !== exact && (n.startsWith(q) || COMMANDS[n].slice(2).some((a) => a.startsWith(q)))).sort((a, b) => a.length - b.length);
  return (exact ? [exact, ...list] : list).slice(0, 7).map((name) => ({ name, about: COMMANDS[name][0], short: COMMANDS[name][2] }));
}

export const pl = (pts: P[], closed = false, bulge = pts.map(() => 0)): Shape => ({ t: "pline", pts, bulge, closed });
export const box4 = (a: P, b: P): Shape => pl([a, [b[0], a[1]], b, [a[0], b[1]]], true);
export const deg = (r: number) => (r * 180) / Math.PI, rad = (d: number) => (d * Math.PI) / 180;
/** What an object carries besides its shape. */
export const manner = (e: Ent) => ({ layer: e.layer, color: e.color, ltype: e.ltype, lw: e.lw, ...(e.lts ? { lts: e.lts } : {}), ...(e.grp ? { grp: e.grp } : {}) });
type GripAt = { id: number; i: number };

/** What the window around the engine provides. */
export type Shell = {
  zoom?: (how: "extents" | "in" | "out" | "previous" | number | { a: P; b: P } | { by: P }) => void;
  action?: (name: string) => void;
  store?: Store;
  solid?: (kind: "extrude" | "revolve", ents: Ent[], value: number, axis?: [P, P]) => string;
};
type Aim = { p: P; mark?: string; guide?: [P, P][] };

export class Engine {
  doc: Doc;
  sel = new Set<number>();
  ask: Ask | null = null;
  name = "";
  log: { text: string; kind: "in" | "out" | "bad" }[] = [];
  modes: Modes = { ortho: false, polar: true, osnap: true, track: true, grid: true, snap: false, dyn: true };
  /** Which snaps are on. */
  snaps: Record<string, boolean> = Object.fromEntries(SNAPS.map(([n]) => [n, n !== "Parallel" && n !== "Extension" && n !== "Nearest"]));
  /** Angle tracking holds to every this many degrees. */
  polarStep = 15;
  groups = true;
  vars = { fillet: 0, d1: 2, d2: 2, trim: true, offset: 5, text: 5, pattern: "ANSI31", hscale: 1, hangle: 0, sides: 6, height: 10, radius: 10, cloud: 8, datum: [0, 0] as P };
  /** Properties for new objects; null follows the layer. */
  now: { color: string | null; ltype: string | null; lw: number | null } = { color: null, ltype: null, lw: null };
  /** The sheet on show, or -1 for the drawing itself; and the view chosen on it. */
  tab = -1; port = -1;
  /** The last point given: what @ means. */
  last: P = [0, 0];
  cursor: P = [0, 0];
  clip: { base: P; ents: Ent[]; blocks: G.Blocks } | null = null;
  /** Counts up on every change, for the window to redraw. */
  version = 0;
  shell: Shell = {};
  /** Asks the 3D side for views, parts or the model's stamp. */
  model: ((job: Job) => unknown) | null = null;
  /** What sheets made from the model have no size for, in words. */
  unsized = () => unsized(this);
  private quiet: (() => void)[] = [];
  /** Hidden one by one, until UNISOLATE. */
  veiled = new Set<number>();
  /** The last thing erased, for OOPS. */
  erased: Ent[] = [];
  /** Shift turns right angles on or off while it is held. */
  shifted = false;
  hidden: string[] | null = null;
  /** Where UNDO Back goes, and how far UNDO goes back once it is done: steps, or a drawing. */
  marked: Doc | null = null; goBack: number | Doc = 0;
  lastDim: Extract<Ent, { t: "dim" }> | null = null;
  crossing: { box: G.Box; ring: P[] } | null = null;
  private run_: Run | null = null;
  private stack: { run: Run; ask: Ask; name: string; taken: boolean; deliver: boolean }[] = [];
  private before: Doc;
  private past: Doc[] = [];
  private future: Doc[] = [];
  private repeat = "";
  private next = 1;
  private nextGroup = 1;
  private prev: number[] = [];
  private seen = new Set<() => void>();
  private taken = false;
  private removing = false;

  constructor(doc: Doc = blank()) { this.doc = this.before = doc; this.number(); }
  private number() { let n = 0, g = 0; const all = this.doc.edit ? [...this.doc.ents, ...this.doc.edit.ents] : this.doc.ents; for (const e of all) { if (e.id > n) n = e.id; if (e.grp && e.grp > g) g = e.grp; } this.next = Math.max(this.next, n + 1); this.nextGroup = Math.max(this.nextGroup, g + 1); }
  listen(f: () => void) { this.seen.add(f); return () => { this.seen.delete(f); }; }
  changed() { this.version++; this.seen.forEach((f) => f()); }
  print(text: string, kind: "in" | "out" | "bad" = "out") { this.log.push({ text, kind }); if (this.log.length > 300) this.log.splice(0, 100); }
  /** Lengths, angles and points in the drawing's units. */
  len(n: number, d = this.doc.units.prec) { const u = this.doc.units; return G.sayLength(n, u.kind === "decimal" ? Math.min(d, u.prec) : u.prec, u.kind); }
  ang(r: number) { return `${G.fmt(deg(r), this.doc.units.aprec)}°`; }
  at2(p: P) { return `${this.len(p[0])}, ${this.len(p[1])}`; }

  load(doc: Doc) {
    this.abort();
    this.past.push(this.mark()); this.future = [];
    this.doc = this.before = { ...blank(), ...doc }; this.sel.clear(); this.veiled.clear(); this.lastDim = null; this.hidden = null; this.tab = this.port = -1;
    this.number();
    this.changed();
  }
  /** One undoable change made outside a command: a layer, a property. */
  change(f: () => void) { const b = this.mark(); f(); this.tieUp(b); if (this.doc !== b) { this.past.push(b); this.future = []; if (this.past.length > 200) this.past.shift(); if (!this.run_) this.before = this.mark(); } this.changed(); }
  /** One step back. In the middle of a command that is its own last step, or else the command itself; never the work before it. */
  undo() {
    if (this.run_) { if (this.ask?.opts?.includes("Undo")) return this.advance("Undo"); const inner = this.stack.length > 0, did = this.doc !== this.before; this.cancel(); if (inner || !did) return; }
    const d = this.past.pop(); if (!d) return this.print("Nothing to undo."); this.future.push(this.mark()); this.doc = this.before = d; this.tidy(); this.changed();
  }
  redo() { this.abort(); const d = this.future.pop(); if (!d) return this.print("Nothing to redo."); this.past.push(this.mark()); this.doc = this.before = d; this.tidy(); this.changed(); }
  get canUndo() { return this.past.length > 0 || !!this.run_; }
  get canRedo() { return this.future.length > 0; }
  private tidy() { if (this.sel.size) { const ids = new Set(this.doc.ents.map((e) => e.id)); for (const i of this.sel) if (!ids.has(i)) this.sel.delete(i); } if (this.tab >= this.doc.sheets.length) this.tab = this.doc.sheets.length - 1; if (this.port >= (this.doc.sheets[this.tab]?.ports.length ?? 0)) this.port = -1; }
  /** Dimensions and hatches catch up with what they hold on to. */
  private tieUp(before: Doc) { if (this.doc === before) return; this.doc = dress(this.doc); const m = relink(before, this.doc); if (m) this.doc = { ...this.doc, ents: this.doc.ents.map((e) => m.get(e.id) ?? e) }; this.doc = settle(this.doc); }

  // ---- The list of objects. A command changes its own copy in place, so thousands of edits stay quick. ----

  private own: Ent[] | null = null;
  private place: Map<number, number> | null = null;
  /** The drawing as it is, safe to keep: later edits start a new copy. */
  mark(): Doc { this.own = null; return this.doc; }
  private edit(): Ent[] { if (!this.own || this.doc.ents !== this.own) { this.own = [...this.doc.ents]; this.place = null; } this.doc = { ...this.doc, ents: this.own }; return this.own; }
  private index() { if (!this.place || this.own !== this.doc.ents) { this.edit(); this.place = new Map(this.own!.map((e, i) => [e.id, i])); } return this.place; }
  add(s: Shape, like?: Partial<Ent>): Ent {
    const l = s.t === "dim" || s.t === "leader" || s.t === "sym" || s.t === "table" ? "Dimensions" : s.t === "hatch" ? "Hatch" : "";
    const own = this.doc.layer === "0" && this.doc.layers.some((x) => x.name === l) ? l : this.doc.layer;
    const e = { ...this.now, layer: own, ...(like ? manner({ ...this.now, layer: own, ...like } as Ent) : {}), ...s, id: this.next++ } as Ent;
    const list = this.edit(); this.place?.set(e.id, list.length); list.push(e);
    return e;
  }
  put(id: number, s: Shape) { const list = this.edit(), i = this.index().get(id); if (i !== undefined) list[i] = { ...manner(list[i]), ...s, id } as Ent; }
  /** Replace whole objects, properties and all. */
  revise(f: (e: Ent) => Ent) { this.doc = { ...this.doc, ents: this.doc.ents.map(f) }; }
  drop(ids: Iterable<number>) { const s = new Set(ids); if (!s.size) return; this.own = this.doc.ents.filter((e) => !s.has(e.id)); this.place = null; this.doc = { ...this.doc, ents: this.own }; for (const i of s) this.sel.delete(i); }
  /** One object becomes several. The first keeps its place, and what holds on to it. */
  swap(e: Ent, list: Shape[]): Ent[] {
    if (!list.length) { this.drop([e.id]); return []; }
    this.put(e.id, list[0]);
    return [this.get(e.id)!, ...list.slice(1).map((s) => this.add(s, e))];
  }
  /** Copies that keep to each other: groups stay groups, dimensions hold on to the copied objects. */
  copies(list: Ent[], f: (e: Ent) => Shape): Ent[] {
    const ids = new Map<number, number>(), groups = new Map<number, number>(), out: Ent[] = [];
    list.forEach((e, i) => ids.set(e.id, this.next + i));
    for (const e of list) {
      let s = f(e);
      if ("tie" in s && s.tie) {
        if (s.t === "hatch") { const t = s.tie, all = t.ids.every((i) => ids.has(i)); s = { ...s, tie: all ? { ...t, ids: t.ids.map((i) => ids.get(i)!) } : undefined }; }
        else { const t = Object.fromEntries(Object.entries(s.tie as Record<string, G.Tie>).filter(([, v]) => v && ids.has(v[0])).map(([k, v]) => [k, [ids.get(v[0])!, v[1]]])); s = { ...s, tie: Object.keys(t).length ? t : undefined } as Shape; }
      }
      const like = { ...e }; if (e.grp) { if (!groups.has(e.grp)) groups.set(e.grp, this.nextGroup++); like.grp = groups.get(e.grp); (s as Ent).grp = like.grp; }
      out.push(this.add(s, like));
    }
    return out;
  }
  newGroup() { return this.nextGroup++; }
  newId() { return this.next++; }
  get(id: number): Ent | undefined { if (this.own === this.doc.ents && this.place) { const i = this.place.get(id); return i === undefined ? undefined : this.own[i]; } return this.doc.ents.find((e) => e.id === id); }
  get chosen() { return this.sel.size ? this.doc.ents.filter((e) => this.sel.has(e.id)) : []; }
  setLayer(name: string, p: Partial<Layer>) { this.doc = { ...this.doc, layers: this.doc.layers.map((l) => (l.name === name ? { ...l, ...p } : l)) }; }

  private boxes = new WeakMap<Ent, { b: G.Box; from: G.Blocks; dims: Doc["dims"] }>();
  box(e: Ent): G.Box { const d = this.doc, c = this.boxes.get(e); if (c && c.from === d.blocks && c.dims === d.dims) return c.b; const b = G.bounds(e, d.blocks, d); this.boxes.set(e, { b, from: d.blocks, dims: d.dims }); return b; }
  /** The box round several objects; construction lines have no size. */
  span(list: Ent[]): G.Box | null { const b: G.Box = [Infinity, Infinity, -Infinity, -Infinity]; for (const e of list) { if (e.t === "xline") continue; const x = this.box(e); if (x[0] < b[0]) b[0] = x[0]; if (x[1] < b[1]) b[1] = x[1]; if (x[2] > b[2]) b[2] = x[2]; if (x[3] > b[3]) b[3] = x[3]; } return b[0] <= b[2] ? b : null; }
  private byName: { from: Layer[]; m: Map<string, Layer> } | null = null;
  layerOf(e: Ent) { if (this.byName?.from !== this.doc.layers) this.byName = { from: this.doc.layers, m: new Map(this.doc.layers.map((l) => [l.name, l])) }; return this.byName.m.get(e.layer) ?? this.doc.layers[0]; }
  visible(e: Ent) { const l = this.layerOf(e); return l.on && !l.frozen && !(this.veiled.size && this.veiled.has(e.id)); }
  /** What can be drawn against. */
  get shown() { return this.doc.ents.filter((e) => this.visible(e)); }
  /** What can be changed. */
  get free() { return this.doc.ents.filter((e) => this.visible(e) && !this.layerOf(e).locked); }
  private inside(e: Ent): Ent[] { return e.t === "insert" ? G.unpack(e, this.doc.blocks).flatMap((x) => this.inside(x)) : [e]; }
  /** Curves to cut and snap against, with symbols opened up. */
  edges(near?: G.Box): Ent[] { return this.shown.filter((e) => !near || e.t === "xline" || G.boxHit(this.box(e), near, 1e-3)).flatMap((e) => (e.t === "insert" ? this.inside(e) : [e])).filter(G.isCurve); }
  /** The closed area round a point, looking no further than it needs to. */
  area(p: P): P[][] | null {
    const all = this.shown.filter((e) => e.t !== "xline" && (e.t === "insert" || G.isCurve(e))); if (!all.length) return null;
    let d = Infinity; for (const e of all) { const b = this.box(e), x = Math.max(b[0] - p[0], p[0] - b[2], 0), y = Math.max(b[1] - p[1], p[1] - b[3], 0); if (Math.hypot(x, y) < d && e.t !== "insert") d = Math.min(d, G.nearest(e, p).d); }
    for (let r = Math.max(1, Number.isFinite(d) ? d * 3 : 50); ; r *= 2.5) {
      const w: G.Box = [p[0] - r, p[1] - r, p[0] + r, p[1] + r], near = all.filter((e) => G.boxHit(this.box(e), w)), loops = G.boundary(p, near.flatMap((e) => this.inside(e)));
      if (near.length === all.length) return loops;
      if (loops) { const b = G.boxOf(loops[0]); if (b[0] > w[0] && b[1] > w[1] && b[2] < w[2] && b[3] < w[3]) return loops; }
    }
  }
  /** The objects a hatch's outline came from. */
  sources(loops: P[][]): number[] {
    const box = G.boxOf(loops.flat()), near = this.shown.filter((e) => (e.t === "insert" || G.isCurve(e)) && e.t !== "xline" && G.boxHit(this.box(e), box, 0.05)).map((e) => ({ e, parts: this.inside(e).filter(G.isCurve) }));
    const mids = loops.flatMap((l) => l.map((p, i) => G.mid(p, l[(i + 1) % l.length]))), gap = Math.max(1, Math.floor(mids.length / 400));
    return near.filter(({ parts }) => mids.some((m, i) => i % gap === 0 && parts.some((x) => G.nearest(x, m).d < 0.02))).map(({ e }) => e.id);
  }

  // ---- Answering ----

  start(name: string) {
    const full = resolve(name);
    // A whole line pasted in runs word by word.
    if (!full && /\S\s+\S/.test(name) && resolve(name.trim().split(/\s/)[0])) return this.script(name);
    if (!full) { this.print(instead(name) ?? `Unknown command "${name}". Type a few letters to see what there is.`, "bad"); this.changed(); return; }
    const group = COMMANDS[full][1];
    // View and settings commands work in the middle of another.
    if (this.run_ && this.ask && (group === "View" || group === "Settings" || (name.startsWith("'") && group === "Inquiry"))) { this.print(`'${full}`, "in"); return this.nest(this.command(full), full, false); }
    this.abort();
    if (full === "U") return this.undo();
    if (full === "REDO") return this.redo();
    this.print(full, "in");
    if (this.tab >= 0 && !["Sheet", "View", "File", "Settings"].includes(group) && !["AUTODIM", "DIMCHECK"].includes(full)) { this.tab = this.port = -1; this.print("Back in the drawing."); }
    this.repeat = full;
    this.go(full, this.command(full));
  }
  private go(name: string, run: Run) { this.name = name; this.before = this.mark(); this.run_ = run; this.advance(undefined); }
  /** Run something in the middle of a command; what it returns can answer the command. */
  nest(run: Run, name = this.name, deliver = true) { this.stack.push({ run: this.run_!, ask: this.ask!, name: this.name, taken: this.taken, deliver }); this.run_ = run; this.name = name; this.taken = true; this.advance(undefined); }
  private back(v?: unknown) {
    const s = this.stack.pop()!; this.run_ = s.run; this.ask = s.ask; this.name = s.name; this.taken = s.taken;
    if (v !== undefined && s.deliver) return this.answer(v);
    this.changed();
  }
  private answer(v: unknown) { if (Array.isArray(v) && typeof v[0] === "number") this.last = v as P; this.advance(v); }
  private advance(v: unknown): void {
    this.once = ""; this.hold = null; this.removing = false;
    try {
      const r = this.run_!.next(v);
      if (r.done) {
        if (this.stack.length) return this.back(r.value);
        // What was selected has been dealt with; the next command asks anew, and Previous still finds it.
        if (this.sel.size && COMMANDS[this.name] && !["Edit", "Settings", "View", "Sheet", "File"].includes(COMMANDS[this.name][1])) this.sel.clear();
        return this.finish();
      }
      this.ask = r.value;
      if (this.ask.k === "wait") return this.wait(this.ask);
      // A selection made beforehand answers the first "select objects".
      if (this.ask.k === "select" && this.sel.size && !this.taken) { this.taken = true; const s = this.ready(); if (s.length) return this.advance(s); }
      this.taken = this.taken || this.ask.k === "select";
    } catch (e) {
      this.print(e instanceof Error ? e.message : String(e), "bad");
      if (this.stack.length) return this.back();
      this.doc = this.before; this.own = null;
      return this.finish();
    }
    this.changed();
  }
  /** The 3D side may answer at once or later. Until then clicks and typing wait; Escape gives up. */
  private wait(a: Ask) {
    const run = this.run_!, done = (f: () => void) => { if (this.ask === a && this.run_ === run) f(); const q = this.quiet; this.quiet = []; q.forEach((x) => x()); }, bad = (e: unknown) => done(() => { this.print(e instanceof Error ? e.message : String(e), "bad"); if (this.stack.length) return this.back(); this.doc = this.before; this.own = null; this.finish(); });
    let r: unknown; try { if (!this.model) throw new Error("There is no 3D model to ask here."); r = this.model(a.job!); } catch (e) { return bad(e); }
    if (r && typeof (r as Promise<unknown>).then === "function") { this.changed(); void (r as Promise<unknown>).then((v) => done(() => this.advance(v)), bad); } else this.advance(r);
  }
  /** Resolves when nothing is being waited for. */
  async settled() { while (this.ask?.k === "wait") await new Promise<void>((ok) => this.quiet.push(ok)); }
  /** The selection, as a command takes it. */
  private ready() { const s = this.chosen.filter((e) => !this.layerOf(e).locked && (!this.ask?.want || this.ask.want(e))); if (s.length) this.prev = s.map((e) => e.id); return s; }
  private finish() {
    this.run_ = null; this.ask = null; this.name = ""; this.taken = false; this.crossing = null; this.stack = []; this.steps = []; this.given = null; this.once = "";
    if (this.doc !== this.before) { this.tieUp(this.before); this.past.push(this.before); if (this.past.length > 200) this.past.shift(); this.future = []; }
    this.before = this.mark();
    const far = this.goBack; this.goBack = 0; if (typeof far === "number") for (let i = 0; i < far && this.past.length; i++) this.undo(); else if (this.past.includes(far)) { while (this.doc !== far) this.undo(); } else if (this.doc !== far) this.print("The mark is too far back.", "bad");
    this.tidy();
    this.changed();
  }
  /** Leave the command but keep what it has drawn so far. */
  private abort() { if (this.run_) this.finish(); }
  cancel() {
    if (this.stack.length) { this.once = ""; return this.back(); }
    if (this.run_) { this.print("Cancelled."); this.abort(); } else { this.sel.clear(); this.changed(); }
  }
  enter() {
    if (!this.run_) return this.repeat ? this.start(this.repeat) : undefined;
    const a = this.ask!; if (a.k === "wait") return;
    if (a.k === "select") { const s = this.ready(); return s.length ? this.advance(s) : this.stack.length ? this.back() : (this.print("Nothing selected."), this.abort()); }
    this.advance(a.def);
  }
  click(p: P, e?: Ent, shift = false) {
    const a = this.ask;
    if (!a) return;
    if (a.k === "point") { this.given = this.pending; this.pending = null; this.last = p; return this.advance(p); }
    if (a.k === "pick") { const x = e && a.into ? this.within(e, p, a.want) : null; if (x) return this.advance(x); if (e && !this.layerOf(e).locked && (!a.into || !isView(e, this.doc.blocks))) return this.advance({ e, p, shift } satisfies Pick); this.print(e ? "That layer is locked." : "Nothing there."); return this.changed(); }
    if (a.k === "num") { const b = a.base ?? this.last; return this.advance(a.ang ? deg(G.norm(G.angle(b, p))) : G.dist(b, p)); }
    if (a.k === "select" && e) { this.choose(e, this.removing || shift); this.changed(); }
  }
  /** The line under a point inside a view of the model, as an object of its own. */
  within(e: Ent, p: P, want?: Ask["want"]): Pick | null {
    if (!isView(e, this.doc.blocks)) return null; let best: { x: Ent; i: number } | null = null, d = Infinity; const n = this.doc.blocks[e.name].view!.n, l = G.unpack(e, this.doc.blocks);
    for (let i = 0; i < n; i++) { const x = l[i]; if (!G.isCurve(x) || (want && !want(x))) continue; const q = G.nearest(x, p).d + (x.layer === "Visible" ? 0 : 1e-6); if (q < d) { d = q; best = { x, i }; } } return best && { e: { ...best.x, id: e.id }, p, view: e, n: best.i };
  }
  /** Add an object to the selection, or take it out; its group goes with it. */
  choose(e: Ent, remove = false) {
    if (this.ask?.want && !this.ask.want(e)) return;
    for (const x of e.grp && this.groups ? this.free.filter((y) => y.grp === e.grp) : [e]) if (remove) this.sel.delete(x.id); else this.sel.add(x.id);
  }
  /** Window (left to right: wholly inside) or crossing (right to left: touched). */
  window(a: P, b: P, remove = false) { const box = G.boxOf([a, b]); this.lasso([[box[0], box[1]], [box[2], box[1]], [box[2], box[3]], [box[0], box[3]]], b[0] < a[0], remove); }
  /** What lies inside a closed outline, or with `cross` what it touches too. */
  lasso(ring: P[], cross: boolean, remove = false) {
    const box = G.boxOf(ring), edge = pl(ring, true), square = ring.length === 4 && ring.every((p, i) => p[0] === ring[(i + 1) % 4][0] || p[1] === ring[(i + 1) % 4][1]);
    for (const e of this.free) {
      const f = this.box(e); if (!G.boxHit(f, box) && e.t !== "xline") continue;
      const fits = f[0] >= box[0] && f[1] >= box[1] && f[2] <= box[2] && f[3] <= box[3] && e.t !== "xline";
      if (fits && square) { this.choose(e, remove); continue; }
      if (!cross && !fits) continue;
      const parts = this.inside(e).flatMap((x) => (G.isCurve(x) ? [x as Shape] : G.draw(x, this.doc.blocks, 0.2, this.doc).flatMap((d) => [...d.lines, ...d.fills, ...G.wordsOf(d).map((t) => [...G.wordsBox(t), G.wordsBox(t)[0]])]).filter((l) => l.length > 1).map((l) => pl(l)))), cut = parts.some((c) => G.intersect(c, edge).length > 0), within = () => parts.every((c) => { const s = G.segs(c); return s.length > 0 && G.inside(G.segAt(s[0], 0.5), ring); });
      if (cross ? cut || within() || (!parts.length && fits) : !cut && within()) this.choose(e, remove);
    }
    if (cross && !remove) this.crossing = { box, ring };
    this.changed();
  }
  /** Objects a line of points runs across, where it meets them. */
  across(line: P[]): Pick[] { const f = pl(line), b = G.boxOf(line); return this.free.filter((e) => e.t === "xline" || G.boxHit(this.box(e), b)).flatMap((e) => { const p = this.inside(e).filter(G.isCurve).flatMap((x) => G.intersect(x, f))[0]; return p ? [{ e, p }] : []; }); }
  /** A line dragged over objects, as TRIM takes it. */
  fence(line: P[], shift = false) { for (const x of this.across(line)) { const e = this.get(x.e.id); if (e && this.ask?.fence) this.advance({ e, p: x.p, shift } satisfies Pick); } this.changed(); }

  toPoint(s: string): P | null {
    if (s === "@") return this.last;
    const m = s.match(/^([@#])?([^,<]+)([,<])([^,<]+)(,[^,<]+)?$/); if (!m) return null;
    const x = amount(m[2], this.doc.units.unit), y = amount(m[4], this.doc.units.unit);
    if (!Number.isFinite(x) || !Number.isFinite(y)) return null;
    const p: P = m[3] === "<" ? G.polar([0, 0], rad(y), x) : [x, y];
    return m[1] === "@" ? G.add(this.ask?.base ?? this.last, p) : p;
  }
  /** Which snap the next point must use, asked for by name. */
  once = "";
  /** The next point lies along this angle. */
  hold: number | null = null;
  private key(s: string, opts?: string[]) { return opts?.find((o) => o.toUpperCase() === s.toUpperCase()) ?? opts?.find((o) => { const cap = o.replace(/[^A-Z0-9]/g, ""); return s.toUpperCase() === cap || (s.length >= cap.length && o.toUpperCase().startsWith(s.toUpperCase())); }); }
  /** One typed answer, or a command when none is running. */
  type(raw: string) {
    const s = raw.trim(), a = this.ask; if (a?.k === "wait") return;
    if (!s) return a?.k === "text" && raw ? this.advance(raw) : this.enter();
    if (!a) return this.start(s);
    if (a.k === "text") return this.advance(raw);
    this.print(s, "in");
    const bad = (m: string) => { this.print(m, "bad"); this.changed(); };
    const key = this.key(s, a.opts);
    if (key) return this.advance(key);
    if (s.startsWith("'")) return this.start(s);
    const w = s.toUpperCase(), unit = this.doc.units.unit, n = amount(a.k === "num" && /^\d+,\d+$/.test(s) ? s.replace(",", ".") : s, unit);
    if (a.k === "num") { if (Number.isFinite(n)) return this.advance(n); const p = this.toPoint(s); return p && a.base ? this.click(p) : bad("A number is needed."); }
    if (a.k === "key") return a.num && Number.isFinite(n) ? this.advance(n) : bad(`Expected ${a.opts?.join(", ")}.`);
    if (a.k === "select") return this.typedSelection(s, w, bad);
    if (a.k === "point") {
      const turn = s.match(/^<(.+)$/);
      if (turn && Number.isFinite(amount(turn[1]))) { this.hold = rad(amount(turn[1])); this.print(`Held at ${turn[1]}°. Type a distance or click.`); return this.changed(); }
      if (Number.isFinite(n)) {
        if (a.num) return this.advance(n);
        // Direct distance: that far towards the pointer.
        const b = a.base ?? this.last, d = G.sub(this.cursor, b), u: P = this.hold !== null ? G.polar([0, 0], this.hold, G.dot(d, G.polar([0, 0], this.hold, 1)) < 0 && G.len(d) > 1e-9 && this.steered ? -1 : 1) : G.unit(d);
        return this.answer(G.add(b, G.mul(u, n)));
      }
      const once = SNAPS.find(([, ...k]) => k.includes(w))?.[0];
      if (once || w === "NON" || w === "NONE") { this.once = once ?? "None"; return this.changed(); }
      if (w === "M2P" || w === "MTP") return this.nest(this.between(a));
      if (w === "FROM" || w === "FRO") return this.nest(this.fromPoint(a));
      if (/^\.(X|Y|XY)$/.test(w)) return this.nest(this.filter(w, a));
    }
    const p = this.toPoint(s);
    if (p && a.k === "point") {
      if (this.once && this.once !== "None") { const q = this.snap(p, this.reach, a.base); if (!q) return bad(`No ${this.once.toLowerCase()} there.`); return this.click(q.p); }
      return this.click(p);
    }
    if (p && a.k === "pick") { const e = this.at(p, 0.5); return e ? this.click(p, e) : bad("Nothing there."); }
    if (a.k === "pick" && (w === "L" || w === "LAST")) { const e = [...this.free].reverse().find((x) => !a.want || a.want(x)); if (e) return this.click(G.grips(e)[0] ?? [0, 0], e); }
    if (resolve(s) && COMMANDS[resolve(s)!][1] === "View" && s.length > 1) return this.start(s);
    bad(a.opts?.length ? `Expected a point or ${a.opts.join(", ")}.` : a.k === "point" ? "Type a point like 40,25 or @30<45, or click." : "Click an object.");
  }
  private typedSelection(s: string, w: string, bad: (m: string) => void) {
    const over = (l: Ent[]) => { l.forEach((e) => this.choose(e, this.removing)); this.changed(); };
    if (w === "ALL") return over(this.free);
    if (w === "L" || w === "LAST") return over(this.free.slice(-1));
    if (w === "P" || w === "PREVIOUS") { const i = new Set(this.prev); return over(this.free.filter((e) => i.has(e.id))); }
    if (w === "R" || w === "REMOVE") { this.removing = true; this.print("Click what to leave out. A adds again."); return this.changed(); }
    if (w === "A" || w === "ADD") { this.removing = false; return this.changed(); }
    if (w === "W" || w === "C" || w === "WP" || w === "CP" || w === "F") { const off = this.removing; return this.nest(this.selectBy(w, off), this.name, false); }
    const p = this.toPoint(s);
    if (p) { const e = this.at(p, 0.5); return e ? this.click(p, e) : bad("Nothing there."); }
    const win = s.match(/^([WC]):([^:]+):([^:]+)$/i), a = win && this.toPoint(win[2]), b = win && this.toPoint(win[3]);
    if (a && b) { const [x, y, X, Y] = G.boxOf([a, b]); return win![1].toUpperCase() === "W" ? this.window([x, y], [X, Y], this.removing) : this.window([X, Y], [x, y], this.removing); }
    bad("Click objects, drag a window, or type ALL, Last, Previous, Window, Crossing, Fence or Remove. Enter when done.");
  }
  private *selectBy(how: string, off: boolean): Run {
    const a = yield* this.must(how === "F" ? "Fence: first point" : "First corner"), pts: P[] = [a];
    if (how.length === 1 && how !== "F") { const b = yield* this.must("Other corner", { show: (q) => [box4(a, q)] }), [x, y, X, Y] = G.boxOf([a, b]); if (how === "W") this.window([x, y], [X, Y], off); else this.window([X, Y], [x, y], off); return; }
    for (;;) { const p: P | string | number | undefined = yield* this.point("Next point", { base: pts.at(-1), show: (q) => [pl([...pts, q], how !== "F")] }); if (!Array.isArray(p)) break; pts.push(p); }
    if (how === "F") this.across(pts).forEach((x) => this.choose(x.e, off)); else if (pts.length > 2) this.lasso(pts, how === "CP", off);
  }
  private *between(a: Ask): Run { const p = yield* this.must("Middle of two points: first", { base: a.base }), q = yield* this.must("Second", { base: p }); return G.mid(p, q); }
  private *fromPoint(a: Ask): Run { const p = yield* this.must("Measured from", { base: a.base }); return yield* this.must("How far (@20,10 or @30<45)", { base: p }); }
  private *filter(w: string, a: Ask): Run {
    if (w === ".XY") return yield* this.must("Point");
    const p = yield* this.must(`${w[1]} of`, { base: a.base }), q = yield* this.point(`${w === ".X" ? "Y" : "X"} of, or a number`, { base: a.base, num: true }), n = Array.isArray(q) ? q[w === ".X" ? 1 : 0] : Number(q ?? 0);
    return w === ".X" ? [p[0], n] : [n, p[1]];
  }
  /** Several answers at once, as in a script: spaces separate, a semicolon is Enter, words for a text run to the line's end. */
  script(text: string) { for (const line of text.split("\n")) this.line(line); }
  private line(line: string) { for (const _ of this.words(line)) return; }
  /** Word by word, stopping wherever the 3D side has yet to answer. */
  private *words(line: string): Generator<void, void, void> {
    let rest = line.trim();
    while (rest) {
      if (this.ask?.k === "text" && rest !== ";") { this.type(rest); return; }
      const w = rest.match(/^\S+/)![0];
      rest = rest.slice(w.length).trimStart();
      const from = this.log.length;
      if (w === ";") this.enter(); else this.type(w);
      if (this.ask?.k === "wait") yield;
      if (this.log.slice(from).some((l) => l.kind === "bad")) return;
    }
  }
  /** An agent's script: all of it as one step to undo, or none of it. */
  batch(text: string): { ok: boolean; said: string } {
    const run = this.byLine(text); let r = run.next(), late = false; while (!r.done) { late = true; this.cancel(); r = run.next(); } return late ? { ok: false, said: "Views of the model cannot be drawn here." } : r.value;
  }
  /** The same, waiting for the 3D side wherever a command asks it for something. */
  async batchLater(text: string): Promise<{ ok: boolean; said: string }> { const run = this.byLine(text); for (;;) { const r = run.next(); if (r.done) return r.value; await this.settled(); } }
  private *byLine(text: string): Generator<void, { ok: boolean; said: string }, void> {
    this.abort();
    const start = this.mark(), past = [...this.past], modes = this.modes, said: string[] = [];
    this.modes = { ...modes, ortho: false, snap: false };
    this.sel.clear();
    let why = "";
    const lines = text.split("\n").map((l) => l.replace(/^\s*(#|\/\/).*$/, "").trim());
    for (let i = 0; i < lines.length && !why; i++) {
      const from = this.log.length;
      yield* this.words(lines[i]);
      for (const l of this.log.slice(from)) if (l.kind === "bad") why ||= `Line ${i + 1} ("${lines[i].slice(0, 120)}"): ${l.text}`; else if (l.kind === "out") said.push(l.text);
    }
    if (!why && this.ask) why = `The last command (${this.name}) was not finished. It was asking: ${this.ask.msg}. Use ; for Enter.`;
    this.abort();
    this.modes = modes; this.sel.clear();
    if (why) this.doc = start;
    this.before = this.mark();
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
      case "hatch": return `${e.pattern}, ${e.loops.length} loops`; case "sym": return `${e.kind} "${e.text.replace(/\n/g, " / ")}" at ${n(e.at)}`; case "table": return `${e.title ?? e.of?.k ?? ""} at ${n(e.at)}: ${e.rows.slice(0, 12).map((r) => r.join(" | ")).join("; ")}`; case "insert": if (d.blocks[e.name]?.view) return viewWords(e, d); return `"${e.name}" at ${n(e.at)} scale ${e.scale}`; } };
    const unit = d.units.unit === "mm" ? "" : ` One unit is one ${d.units.unit}.`, sheets = d.sheets.length ? ` Sheets: ${d.sheets.map((s) => s.name).join(", ")}.` : "";
    if (!d.ents.length) return `The drawing is empty.${unit} Layers: ${d.layers.map((l) => l.name).join(", ")}.${this.model ? `\n${GUIDE}` : ""}`;
    const b = this.span(d.ents) ?? [0, 0, 0, 0];
    return [`${d.ents.length} objects, from ${n([b[0], b[1]])} to ${n([b[2], b[3]])}.${unit} Layers: ${d.layers.map((l) => l.name).join(", ")}. Current layer: ${d.layer}.${sheets}`, ...d.ents.slice(0, limit).map((e) => `${NAMES_OF[e.t]} [${e.layer}] ${one(e)}`), ...(d.ents.length > limit ? [`and ${d.ents.length - limit} more`] : []), ...(this.model ? [GUIDE] : [])].join("\n");
  }
  /** What is under a point, leaving out what `past` holds. */
  at(p: P, reach: number, past?: Set<number>): Ent | undefined {
    let best: { e: Ent; d: number } | null = null; const want = this.ask?.want, spot: G.Box = [p[0], p[1], p[0], p[1]];
    for (const e of this.doc.ents) {
      if (past?.has(e.id) || (e.t !== "xline" && !G.boxHit(this.box(e), spot, reach))) continue;
      const deep = !!this.ask?.into && isView(e, this.doc.blocks); if (!this.visible(e) || (want && !want(e) && !deep)) continue;
      if (deep) { const x = this.within(e, p, want), q = x ? G.nearest(x.e, p).d : Infinity; if (q <= reach && (!best || q <= best.d)) best = { e, d: q }; continue; }
      let d = Infinity;
      if (G.isCurve(e)) { d = G.nearest(e, p).d; if (e.t === "pline" && e.w) d = Math.max(0, d - e.w / 2); }
      else if (e.t === "hatch") d = e.loops.reduce((n, l) => n !== G.inside(p, l), false) ? reach * 0.95 : Infinity;
      else for (const x of G.draw(e, this.doc.blocks, undefined, this.doc)) { for (const l of x.lines) if (l.length > 1) d = Math.min(d, G.nearest(pl(l), p).d); for (const l of x.fills) if (G.inside(p, l)) d = Math.min(d, reach * 0.9); for (const t of G.wordsOf(x)) if (G.inside(p, G.wordsBox(t))) d = Math.min(d, reach * 0.5); }
      if (e.t === "text" && d === Infinity) d = reach * 0.8;
      if (d <= reach && (!best || d <= best.d)) best = { e, d };
    }
    return best?.e;
  }

  // ---- Asking ----

  *point(msg: string, o: Partial<Ask> = {}): Generator<Ask, P | string | number | undefined, unknown> { return (yield { k: "point", msg, ...o }) as P; }
  *must(msg: string, o: Partial<Ask> = {}): Generator<Ask, P, unknown> { for (;;) { const p = yield { k: "point", msg, ...o }; if (Array.isArray(p)) return p as P; if (p === undefined) throw new Error("Stopped: a point was needed."); } }
  *some(msg = "Select objects", want?: Ask["want"]): Generator<Ask, Ent[], unknown> { return (yield { k: "select", msg, want }) as Ent[]; }
  *num(msg: string, def: number, o: Partial<Ask> = {}): Generator<Ask, number, unknown> { const n = yield { k: "num", msg, def, ...o }; return typeof n === "number" ? n : def; }
  *key1(msg: string, opts: string[], def: string): Generator<Ask, string, unknown> { return String(yield { k: "key", msg, opts, def }); }
  *text(msg: string, def?: string, lines = false): Generator<Ask, string, unknown> { return String((yield { k: "text", msg, def, lines }) ?? ""); }
  *pick(msg: string, o: Partial<Ask> = {}): Generator<Ask, Pick | string | undefined, unknown> { return (yield { k: "pick", msg, ...o }) as Pick; }
  /** A pick that is needed to go on. */
  *one(msg: string, want?: Ask["want"], into = false): Generator<Ask, Pick, unknown> { const x = yield* this.pick(msg, { want, ...(into ? { into } : {}) }); if (!x || typeof x === "string") throw new Error("Stopped: nothing was picked."); return x; }
  ghosts = (list: Ent[], m: (p: P) => G.Move) => (p: P): Shape[] => { const k = m(p); return list.slice(0, 400).map((e) => G.move(e as Shape, k)); };
  /** New dimensions take the style in use, and hold on to the objects at their points. */
  dim(s: Extract<Shape, { t: "dim" }>, ties = true): Extract<Ent, { t: "dim" }> {
    const near = (p?: P) => (p && ties ? tieAt(p, this.shown.filter((e) => e.t !== "dim" && G.boxHit(this.box(e), [p[0], p[1], p[0], p[1]], 1e-3 + (e.t === "arc" ? e.r * 2 : 0))), this.doc.blocks) : undefined);
    const a = s.tie?.a ?? near(s.a), b = s.tie?.b ?? near(s.b), c0 = s.tie?.c ?? ((s.kind === "angular" || s.kind === "ordinate") && ties && [a, b].some((t) => viewTie(t)) ? viewTie(near(s.c)) : undefined), view = this.viewAt(s.kind === "ordinate" ? [s.a] : s.kind === "arc" || s.kind === "angular" || s.kind === "linear" || s.kind === "aligned" ? [s.a, s.b] : [s.a]);
    if (view && this.doc.blocks[view.name].view!.kind === "iso") throw new Error("Sizes on a slanted view are not the true ones. Put this on a view that faces the edge.");
    const tie = { ...(a ? { a } : {}), ...(b ? { b } : {}), ...(c0 ? { c: c0 } : {}) }, turned = s.kind === "linear" && s.rot === undefined ? { rot: G.upright(s) ? Math.PI / 2 : 0 } : {};
    const { tie: _, from: _f, real: _r, ...rest } = s, on = (t?: G.Tie) => { const h = t && /^[vre]\|/.test(t[1]) && t !== s.tie?.c ? this.get(t[0]) : null, q = h && spot(h, t![1], this.doc.blocks); return q || null; }, pa = on(a), pb = on(b), pc = on(c0);
    let e = this.add({ ...rest, ...(pa ? { a: pa } : {}), ...(pb ? { b: pb } : {}), ...(pc ? { c: pc } : {}), ...turned, style: this.doc.dim, ...(Object.keys(tie).length ? { tie } : {}) }) as Extract<Ent, { t: "dim" }>;
    // Sizes on an enlarged or broken view say the true size.
    const flat = view && !distorts(view, this.doc.blocks, this.doc.units.unit), free = view && s.kind !== "angular" && loose({ ...e, from: view.id }); if (free) this.print("This size is not on a corner, edge or hole of the model, so it cannot follow a change. It will be marked lost instead.");
    if (view && s.kind !== "angular" && (!flat || free)) { e = size({ ...e, from: view.id }, null, new Map([[view.id, view]]), this.doc); this.put(e.id, e); }
    return e;
  }
  /** The view of the model that holds all these points. */
  viewAt(pts: P[]): Extract<Ent, { t: "insert" }> | undefined { return [...this.shown].reverse().find((e): e is Extract<Ent, { t: "insert" }> => { if (!isView(e, this.doc.blocks)) return false; const b = this.doc.blocks[e.name], q = G.inverse(G.placed(e, b.base)), w = b.view!.box, m = 0.01 * b.view!.k; return pts.every((p) => { const x = q(p); return x[0] >= w[0] - m && x[0] <= w[2] + m && x[1] >= w[1] - m && x[1] <= w[3] + m; }); }); }
  /** What a size of a round line holds on to, on an object or in a view. */
  arcTie(x: Pick, i: number, s: { c: P; r: number }): G.Tie | undefined { return x.view ? roundTie(x.view, this.doc.blocks, s.c, s.r) : [x.e.id, `s${i}`]; }
  get dimStyle(): G.DimStyle { return this.doc.dims[this.doc.dim] ?? G.STANDARD; }

  // ---- Grips ----

  /** Take hold of grips: stretch first, then Enter goes through move, rotate, scale and mirror. */
  hold1(hot: GripAt[], at: P) { this.abort(); const list = this.chosen.filter((e) => !this.layerOf(e).locked); if (list.length) this.go("GRIP", this.gripRun(hot, at, list.map((e) => e.id))); }
  private *gripRun(hot: GripAt[], at: P, ids: number[]): Run {
    const ways = ["Stretch", "MOve", "ROtate", "SCale", "MIrror"]; let way = 0, copy = false, base = at, from: number | null = null;
    for (;;) {
      const list = ids.map((i) => this.get(i)).filter((e): e is Ent => !!e), name = ways[way], h = hot[0], e0 = this.get(h.id), n = e0?.t === "pline" ? e0.pts.length : 0, side = e0?.t === "pline" && h.i >= n;
      const extra = way || hot.length > 1 || !e0 ? [] : e0.t === "pline" ? ["Insert", ...(side ? [G.segs(e0)[h.i - n]?.k === "a" ? "LIne" : "Arc"] : n > 2 ? ["Delete"] : [])] : e0.t === "arc" && (h.i === 0 || h.i === 2) ? ["LEngthen"] : e0.t === "spline" && e0.pts.length > 2 ? ["Insert", "Delete"] : [];
      const by = (q: P): Map<number, Shape> => {
        if (way === 0) { const d = G.sub(q, base), out = new Map<number, Shape>(); for (const g of hot) { const e = (out.get(g.id) ?? this.get(g.id)) as Shape | undefined; if (e) { const p = G.grips(this.get(g.id)!)[g.i]; out.set(g.id, G.dragGrip(e, g.i, G.add(p, d))); } } return out; }
        const m = way === 1 ? G.shift(G.sub(q, base)) : way === 2 ? G.spin(base, G.angle(base, q) - (from ?? 0)) : way === 3 ? G.spin(base, 0, Math.max(1e-6, G.dist(base, q) / (from ?? this.dimStyle.h * 10))) : G.mirror(base, G.same(base, q) ? G.add(base, [0, 1]) : q);
        return new Map(list.map((e) => [e.id, G.move(e as Shape, m)]));
      };
      const p: P | string | number | undefined = yield* this.point(`${name.replace("MO", "Mo").replace("RO", "Ro").replace("SC", "Sc").replace("MI", "Mi")}: ${way === 2 ? "angle" : way === 3 ? "scale" : way === 4 ? "second point of the mirror line" : "where to"} (Enter for the next way)`, { base, num: way === 2 || way === 3, opts: [...extra, "Base", ...(copy ? [] : ["Copy"]), ...(way === 2 || way === 3 ? ["Reference"] : [])], show: (q) => [...by(q).values()].slice(0, 400) });
      if (p === undefined) { way = (way + 1) % 5; from = null; continue; }
      if (p === "Base") { base = yield* this.must("Base point"); continue; }
      if (p === "Copy") { copy = true; continue; }
      if (p === "Reference") { const r = yield* this.point(way === 2 ? "Angle now, or two points" : "Length now, or two points", { num: true }); if (Array.isArray(r)) { const q = yield* this.must("To", { base: r }); from = way === 2 ? G.angle(r, q) : G.dist(r, q); } else if (typeof r === "number") from = way === 2 ? rad(r) : r; continue; }
      if (p === "Insert" && (e0?.t === "pline" || e0?.t === "spline")) { const k = side ? h.i - n : h.i, q = yield* this.must("New corner", { base, show: (x) => [vertex(e0, k, x)] }); this.put(h.id, vertex(e0, k, q)); return; }
      if (p === "Delete" && (e0?.t === "pline" || e0?.t === "spline")) { this.put(h.id, { ...e0, pts: e0.pts.filter((_, i) => i !== h.i), ...(e0.t === "pline" ? { bulge: e0.bulge.map((b, i) => (i === (h.i - 1 + n) % n ? 0 : b)).filter((_, i) => i !== h.i) } : {}) } as Shape); return; }
      if (p === "Arc" && e0?.t === "pline") { const k = h.i - n, a = e0.pts[k], b = e0.pts[(k + 1) % n], at3 = (q: P): Shape => { const x = G.arc3(a, q, b); if (!x) return e0; const ccw = G.cross(G.sub(q, a), G.sub(b, q)) > 0, w = G.turn(x.s, x.e); return { ...e0, bulge: e0.pts.map((_, i) => (i === k ? Math.tan(w / 4) * (ccw ? 1 : -1) : (e0.bulge[i] ?? 0))) }; }; this.put(h.id, at3(yield* this.must("Arc passes through", { base, show: (q) => [at3(q)] }))); return; }
      if (p === "LIne" && e0?.t === "pline") { this.put(h.id, { ...e0, bulge: e0.bulge.map((b, i) => (i === h.i - n ? 0 : b)) }); return; }
      if (p === "LEngthen" && e0?.t === "arc") { const to = (q: P): Shape => (h.i ? { ...e0, e: G.norm(G.angle(e0.c, q)) } : { ...e0, s: G.norm(G.angle(e0.c, q)) }); this.put(h.id, to(yield* this.must("Arc ends at", { base: e0.c, show: (q) => [to(q)] }))); return; }
      if (typeof p === "string") continue;
      const m = typeof p === "number" ? new Map(list.map((e) => [e.id, G.move(e as Shape, way === 2 ? G.spin(base, rad(p) - (from ?? 0)) : G.spin(base, 0, p / (from ?? 1)))])) : by(p);
      if (typeof p === "number" && way === 3 && p <= 0) throw new Error("The scale must be above zero.");
      if (copy) { const had = list.filter((e) => m.has(e.id)); this.copies(had, (e) => m.get(e.id)!); } else { m.forEach((s, id) => this.put(id, s)); return; }
    }
  }

  // ---- The commands ----

  command(name: string): Run { return MAKE[name] ? MAKE[name](this) : TEMPLATE[name] ? TEMPLATE[name](this) : RELEASE[name] ? RELEASE[name](this) : EVERYDAY[name] ? EVERYDAY[name](this) : MORE[name] ? MORE[name](this) : this.basic(name); }
  private *basic(name: string): Run {
    const doc = () => this.doc, v = this.vars;
    switch (name) {
      case "LINE": {
        const first = yield* this.point("First point", { def: undefined }), pts: P[] = [Array.isArray(first) ? first : this.last], made: number[] = []; let touch = this.given;
        for (;;) {
          const from: P = pts[pts.length - 1];
          const p: P | string | number | undefined = yield* this.point("Next point", { base: from, opts: pts.length > 2 ? ["Close", "Undo"] : pts.length > 1 ? ["Undo"] : [], show: (q) => { const t = touch && G.tangent(touch.c, touch.r, from, q, 0, q); return [{ t: "line", a: t ? t[0] : from, b: q }]; } });
          if (p === undefined) return;
          if (p === "Undo") { this.drop([made.pop()!]); pts.pop(); this.last = pts[pts.length - 1]; continue; }
          if (p === "Close") { this.add({ t: "line", a: from, b: pts[0] }); return; }
          if (!Array.isArray(p) || G.same(p, from)) continue;
          let q: P = p;
          // The first point was "somewhere tangent": now the other end settles where.
          if (touch) { const o = this.given, t = G.tangent(touch.c, touch.r, from, o?.c ?? p, o?.r ?? 0, p); if (!t) throw new Error("No line touches there."); pts[pts.length - 1] = t[0]; q = t[1]; touch = null; this.last = q; }
          made.push(this.add({ t: "line", a: pts[pts.length - 1], b: q }).id); pts.push(q);
        }
      }
      case "PLINE": {
        const pts: P[] = [yield* this.must("First point")]; let bulge: number[] = [], arc = false, w = 0, turned: P | null = null;
        const piece = (closed = false, b = bulge, q = pts): Shape => ({ ...(pl(q, closed, b) as Extract<Shape, { t: "pline" }>), ...(w ? { w } : {}) });
        const heading = (): P => { if (turned) return turned; const n = pts.length; if (n < 2) return [1, 0]; const s = G.segs(pl(pts, false, bulge)).at(-1)!; return s.k === "l" ? G.unit(G.sub(s.b, s.a)) : G.mul(G.left(G.unit(G.sub(G.segAt(s, 1), s.c))), Math.sign(s.sweep)); };
        // An arc leaves in the direction the last piece arrived.
        const bend = (q: P) => { const d = heading(), c = G.sub(q, pts[pts.length - 1]); return Math.tan(Math.atan2(G.cross(d, c), G.dot(d, c)) / 2); };
        const push = (q: P, b: number) => { bulge = [...bulge, b]; pts.push(q); this.last = q; turned = null; };
        for (;;) {
          const from: P = pts[pts.length - 1], shut = pts.length > 2 || (pts.length > 1 && !!bulge[0]);
          const p: P | string | number | undefined = yield* this.point(arc ? "End of arc" : "Next point", { base: from, opts: [...(arc ? ["Line", "Angle", "CEnter", "Direction", "Radius", "Second"] : ["Arc", "Length"]), "Width", ...(shut ? ["Close"] : []), ...(pts.length > 1 ? ["Undo"] : [])], show: (q) => [piece(false, [...bulge, arc ? bend(q) : 0], [...pts, q])] });
          if (p === "Arc" || p === "Line") { arc = p === "Arc"; continue; }
          if (p === "Undo") { pts.pop(); bulge.pop(); this.last = pts[pts.length - 1]; continue; }
          if (p === "Width") { w = Math.max(0, yield* this.num("Width of the line", w)); continue; }
          if (p === "Length") { push(G.add(from, G.mul(heading(), yield* this.num("Length", 10))), 0); continue; }
          if (p === "Direction") { turned = G.unit(G.sub(yield* this.must("Leaves towards", { base: from }), from)); continue; }
          if (p === "Angle") { const a = rad(yield* this.num("Angle it turns", 90, { ang: true, base: from })), b = Math.tan(a / 4); push(yield* this.must("End of arc", { base: from, show: (q) => [piece(false, [...bulge, b], [...pts, q])] }), b); continue; }
          if (p === "CEnter") { const c = yield* this.must("Centre", { base: from }), d = heading(), ccw = G.cross(d, G.sub(c, from)) >= 0, b = (q: P) => { const s = G.angle(c, from), e = G.angle(c, q); return Math.tan((ccw ? G.turn(s, e) : -G.turn(e, s)) / 4); }, on = (q: P) => G.polar(c, G.angle(c, q), G.dist(c, from)), q = yield* this.must("End of arc", { base: c, show: (x) => [piece(false, [...bulge, b(x)], [...pts, on(x)])] }); push(on(q), b(q)); continue; }
          if (p === "Radius") { const r = yield* this.num("Radius", v.radius), b = (q: P) => { const s = G.dist(from, q) / 2 / r; return s > 1 ? 1 : Math.tan(Math.asin(s) / 2) * (G.cross(heading(), G.sub(q, from)) < 0 ? -1 : 1); }, q = yield* this.must("End of arc", { base: from, show: (x) => [piece(false, [...bulge, b(x)], [...pts, x])] }); if (G.dist(from, q) > 2 * r + 1e-9) throw new Error("That radius is too small to reach."); push(q, b(q)); continue; }
          if (p === "Second") { const m = yield* this.must("Second point", { base: from }), b = (q: P) => { const a = G.arc3(from, m, q); return a ? Math.tan(G.turn(a.s, a.e) / 4) * (G.cross(G.sub(m, from), G.sub(q, m)) > 0 ? 1 : -1) : 0; }, q = yield* this.must("End of arc", { base: m, show: (x) => [piece(false, [...bulge, b(x)], [...pts, x])] }); push(q, b(q)); continue; }
          if (p === "Close") { this.add(piece(true, [...bulge, arc ? bend(pts[0]) : 0])); return; }
          if (p === undefined) { if (pts.length > 1) this.add(piece()); return; }
          if (!Array.isArray(p) || G.same(p, from)) continue;
          push(p, arc ? bend(p) : 0);
        }
      }
      case "CIRCLE": {
        const c = yield* this.point("Centre", { opts: ["3P", "2P", "Ttr", "TAn-tan-tan"] });
        if (c === "3P") {
          const a = yield* this.must("First point on the circle"), b = yield* this.must("Second point"), at = (q: P): Shape[] => { const r = G.arc3(a, b, q); return r ? [{ t: "circle", c: r.c, r: r.r }] : []; };
          const s = at(yield* this.must("Third point", { show: at }))[0]; if (!s) throw new Error("Those points are in a line."); this.add(s); return;
        }
        if (c === "2P") { const a = yield* this.must("One end of the diameter"), at = (q: P): Shape => ({ t: "circle", c: G.mid(a, q), r: G.dist(a, q) / 2 }); this.add(at(yield* this.must("Other end", { base: a, show: (q) => [at(q)] }))); return; }
        if (c === "Ttr") {
          const x = yield* this.one("First line or circle to touch"), y = yield* this.one("Second line or circle to touch"), r = yield* this.num("Radius", v.radius);
          const f = G.fillet(loosen(x), loosen(y), r); if (!f?.arc || f.arc.t !== "arc" || Math.abs(f.arc.r - r) > 1e-9) throw new Error("No circle of that size touches both there.");
          this.add({ t: "circle", c: f.arc.c, r }); return;
        }
        if (c === "TAn-tan-tan") { const want = (e: Ent) => ["line", "pline", "circle", "arc", "xline"].includes(e.t), s = G.touch3([yield* this.one("First line or circle to touch", want), yield* this.one("Second", want), yield* this.one("Third", want)]); if (!s) throw new Error("No circle touches all three there."); this.add({ t: "circle", ...s }); return; }
        if (!Array.isArray(c)) return;
        const show = (q: P): Shape[] => [{ t: "circle", c, r: G.dist(c, q) }];
        const r = yield* this.point("Radius", { base: c, opts: ["Diameter"], num: true, def: v.radius, show });
        let n = Array.isArray(r) ? G.dist(c, r) : typeof r === "number" ? r : 0;
        if (r === "Diameter") n = (yield* this.num("Diameter", v.radius * 2, { base: c, show: (q) => [{ t: "circle", c, r: G.dist(c, q) / 2 }] })) / 2;
        if (n <= 0) throw new Error("The radius must be above zero.");
        v.radius = n; this.add({ t: "circle", c, r: n }); return;
      }
      case "ARC": {
        const a = yield* this.point("Start of arc", { opts: ["Center"] });
        /** From a start round a centre: to a point, by an angle, or across a straight distance. */
        const round = (c: P, s: P) => { const r = G.dist(c, s), from = G.norm(G.angle(c, s)), at = (q: P): Shape => ({ t: "arc", c, r, s: from, e: G.norm(G.angle(c, q)) }), by = (w: number): Shape => (w >= 0 ? { t: "arc", c, r, s: from, e: G.norm(from + w) } : { t: "arc", c, r, s: G.norm(from + w), e: from }); return { r, at, by }; };
        const ended = function* (this: Engine, c: P, s: P): Generator<Ask, void, unknown> {
          const { r, at, by } = round(c, s), e = yield* this.point("End", { base: c, opts: ["Angle", "chord Length"], show: (q) => [at(q)] });
          if (Array.isArray(e)) { this.add(at(e)); return; }
          if (e === "Angle") { this.add(by(rad(yield* this.num("Angle", 90, { ang: true, base: c })))); return; }
          if (e === "chord Length") { const l = yield* this.num("Straight across", r, { base: s }); if (Math.abs(l) > 2 * r || !l) throw new Error("That is wider than the circle."); const w = 2 * Math.asin(Math.abs(l) / 2 / r); this.add(by(l > 0 ? w : G.TAU - w)); }
        }.bind(this);
        if (a === "Center") { const c = yield* this.must("Centre"); yield* ended(c, yield* this.must("Start", { base: c })); return; }
        if (!Array.isArray(a)) {
          // Enter carries on smoothly from the last line, arc or polyline.
          const l = [...this.shown].reverse().find((e) => (e.t === "line" || e.t === "arc" || e.t === "pline") && !G.isClosed(e)); if (!l) return;
          const s = G.segs(l).at(-1)!, p = G.segAt(s, 1), d = s.k === "l" ? G.unit(G.sub(s.b, s.a)) : G.mul(G.left(G.unit(G.sub(p, s.c))), Math.sign(s.sweep)), at = (q: P): Shape[] => { const x = leaving(p, d, q); return x ? [x] : []; }, r = at(yield* this.must("End", { base: p, show: at }))[0]; if (!r) throw new Error("That is straight ahead: use a line."); this.add(r); return;
        }
        const b = yield* this.point("Second point", { base: a, opts: ["Center", "End"] });
        if (b === "Center") { yield* ended(yield* this.must("Centre", { base: a }), a); return; }
        if (b === "End") {
          const e = yield* this.must("End", { base: a }), h = G.dist(a, e) / 2, by = (w: number): Shape => { const r = h / Math.sin(Math.abs(w) / 2), c = G.add(G.mid(a, e), G.mul(G.left(G.unit(G.sub(e, a))), h / Math.tan(w / 2))); return w > 0 ? { t: "arc", c, r, s: G.norm(G.angle(c, a)), e: G.norm(G.angle(c, e)) } : { t: "arc", c, r, s: G.norm(G.angle(c, e)), e: G.norm(G.angle(c, a)) }; };
          if (h < 1e-9) throw new Error("The ends are in the same place.");
          const k = yield* this.point("Radius", { base: e, num: true, opts: ["Angle", "Direction", "Center"], def: h });
          if (k === "Angle") { const w = rad(yield* this.num("Angle", 90)); if (!w || Math.abs(w) >= G.TAU) throw new Error("Between 0 and 360 degrees."); this.add(by(w)); return; }
          if (k === "Direction") { const at = (q: P): Shape[] => { const x = leaving(a, G.sub(q, a), e); return x ? [x] : []; }, x = yield* this.point("It leaves the start towards", { base: a, num: true, show: at }), s = at(Array.isArray(x) ? x : G.polar(a, rad(Number(x ?? 0)), 1))[0]; if (!s) throw new Error("That is a straight line."); this.add(s); return; }
          if (k === "Center") { const c = yield* this.must("Centre", { base: a }); this.add(round(c, a).at(e)); return; }
          const r = Array.isArray(k) ? G.dist(e, k) : Number(k); if (Math.abs(r) < h - 1e-9) throw new Error("That radius is too small to reach.");
          // A negative radius takes the long way round.
          const w = 2 * Math.asin(Math.min(1, h / Math.abs(r))); this.add(by(r > 0 ? w : G.TAU - w)); return;
        }
        if (!Array.isArray(b)) return;
        const at = (q: P): Shape[] => { const s = G.arc3(a, b, q); return s ? [s] : []; }, s = at(yield* this.must("End", { base: b, show: at }))[0];
        if (!s) throw new Error("Those points are in a line."); this.add(s); return;
      }
      case "RECTANG": {
        let round = 0, bevel = 0, w = 0, turn = 0, o: P;
        for (;;) {
          const a = yield* this.point("First corner", { opts: ["Fillet", "Chamfer", "Width"] });
          if (a === "Fillet") { round = yield* this.num("Corner radius", v.fillet || 2); bevel = 0; } else if (a === "Chamfer") { bevel = yield* this.num("Bevel size", v.d1 || 2); round = 0; } else if (a === "Width") w = Math.max(0, yield* this.num("Width of the line", 0)); else if (Array.isArray(a)) { o = a; break; } else return;
        }
        const done = (q: P): Shape => { const m = G.spin(o, turn), p = G.go(G.spin(o, -turn), q), s = box4(o, p), x = (round || bevel) && s.t === "pline" ? G.cornersOf(s, round || bevel, !!round) : s, y = turn ? G.move(x, m) : x; return w ? ({ ...y, w } as Shape) : y; };
        for (;;) {
          const b = yield* this.point("Other corner", { opts: ["Area", "Dimensions", "Rotation"], show: (q) => [done(q)] }); let c: P;
          if (b === "Rotation") { turn = rad(yield* this.num("Angle", deg(turn), { ang: true, base: o })); continue; }
          if (b === "Dimensions") c = G.go(G.spin(o, turn), G.add(o, [yield* this.num("Width", 40), yield* this.num("Height", 20)]));
          else if (b === "Area") { const A = yield* this.num("Area", 100), x = yield* this.num("Width", 10); if (!x) throw new Error("A rectangle needs width and height."); c = G.go(G.spin(o, turn), G.add(o, [x, A / Math.abs(x)])); }
          else if (Array.isArray(b)) c = b; else return;
          const p = G.go(G.spin(o, -turn), c); if (Math.abs(p[0] - o[0]) < 1e-9 || Math.abs(p[1] - o[1]) < 1e-9) throw new Error("A rectangle needs width and height.");
          this.add(done(c)); return;
        }
      }
      case "POLYGON": {
        const n = Math.round(yield* this.num("Number of sides", v.sides)); if (n < 3 || n > 1024) throw new Error("Between 3 and 1024 sides."); v.sides = n; const w = Math.PI / n;
        const c = yield* this.point("Centre", { opts: ["Edge"] });
        if (c === "Edge") { const a = yield* this.must("First end of a side"), at = (b: P): Shape => { const o = G.add(G.mid(a, b), G.mul(G.left(G.sub(b, a)), 0.5 / Math.tan(w))); return pl(Array.from({ length: n }, (_, i) => G.go(G.spin(o, 2 * w * i), a)), true); }; this.add(at(yield* this.must("Second end", { base: a, show: (q) => [at(q)] }))); return; }
        if (!Array.isArray(c)) return; const how = yield* this.key1("Corners on the circle, or sides touching it", ["Inscribed", "Circumscribed"], "Inscribed");
        const at = (q: P): Shape => { const r = G.dist(c, q) / (how === "Circumscribed" ? Math.cos(w) : 1), s = G.angle(c, q) + (how === "Circumscribed" ? w : 0); return pl(Array.from({ length: n }, (_, i) => G.polar(c, s + 2 * w * i, r)), true); };
        const r = yield* this.point("Radius", { base: c, num: true, show: (q) => [at(q)] });
        this.add(at(Array.isArray(r) ? r : G.add(c, [0, typeof r === "number" ? r : 10]))); return;
      }
      case "ELLIPSE": {
        let a = yield* this.point("End of one axis", { opts: ["Arc", "Center"] }), c: P, e: P; const arc = a === "Arc"; if (arc) a = yield* this.point("End of one axis", { opts: ["Center"] });
        if (a === "Center") { c = yield* this.must("Centre"); e = yield* this.must("End of one axis", { base: c, show: (q) => [{ t: "line", a: c, b: q }] }); }
        else if (Array.isArray(a)) { const f = a, b = yield* this.must("Other end of that axis", { base: f, show: (q) => [{ t: "line", a: f, b: q }] }); c = G.mid(f, b); e = f; }
        else return;
        const major = G.sub(e, c), R = G.len(major); if (R < 1e-9) throw new Error("The axis has no length.");
        const at = (r: number, s = 0, w = G.TAU): Extract<Shape, { t: "ellipse" }> => ({ t: "ellipse", c, major, ratio: Math.max(1e-4, r / R), s, e: w });
        const r = yield* this.point("Half the other axis", { base: c, num: true, show: (q) => [at(G.dist(c, q))] }), h = Array.isArray(r) ? G.dist(c, r) : typeof r === "number" ? r : R / 2;
        if (!arc) { this.add(at(h)); return; }
        /** The place on the curve seen from the centre in some direction. */
        const on = (q: P) => { const u = G.unit(major), d = G.sub(q, c); return G.norm(Math.atan2(G.cross(u, d) / h, G.dot(u, d) / R)); }, toward = (x: P | string | number | undefined) => on(Array.isArray(x) ? x : G.polar(c, G.angle(c, e) + rad(Number(x ?? 0)), 1));
        const s = toward(yield* this.point("Start angle", { base: c, num: true })), z = toward(yield* this.point("End angle", { base: c, num: true, show: (q) => [at(h, s, on(q))] })); this.add(at(h, s, z)); return;
      }
      case "SPLINE": {
        const pts: P[] = [yield* this.must("First point")];
        for (;;) {
          const p = yield* this.point("Next point", { base: pts[pts.length - 1], opts: pts.length > 2 ? ["Close", "Undo"] : pts.length > 1 ? ["Undo"] : [], show: (q) => [{ t: "spline", pts: [...pts, q], closed: false }] });
          if (p === "Undo") pts.pop(); else if (Array.isArray(p)) { if (!G.same(p, pts.at(-1)!)) pts.push(p); }
          else { if (pts.length > 1) this.add({ t: "spline", pts, closed: p === "Close" }); return; }
        }
      }
      case "XLINE": {
        const a = yield* this.point("Point on the line", { opts: ["Hor", "Ver", "Ang", "Bisect", "Offset"] });
        if (a === "Bisect") { const c = yield* this.must("Corner"), p = yield* this.must("One side", { base: c }), at = (q: P): Shape => { const u = G.add(G.unit(G.sub(p, c)), G.unit(G.sub(q, c))); return { t: "xline", a: c, b: G.add(c, G.len(u) < 1e-9 ? G.left(G.unit(G.sub(p, c))) : G.unit(u)) }; }; this.add(at(yield* this.must("Other side", { base: c, show: (q) => [at(q)] }))); return; }
        if (a === "Offset") { const d = yield* this.num("Distance", v.offset), x = yield* this.one("Select a line", (e) => G.segs(e).some((s) => s.k === "l")), s = loosen(x).e; if (s.t !== "line" && s.t !== "xline") throw new Error("Pick a straight line."); const at = (q: P): Shape => { const u = G.unit(G.sub(s.b, s.a)), n = G.mul(G.left(u), G.cross(u, G.sub(q, s.a)) > 0 ? d : -d); return { t: "xline", a: G.add(s.a, n), b: G.add(G.add(s.a, n), u) }; }; this.add(at(yield* this.must("Which side", { show: (q) => [at(q)] }))); return; }
        if (typeof a === "string") {
          const w = a === "Hor" ? 0 : a === "Ver" ? 90 : yield* this.num("Angle", 45), d = G.polar([0, 0], rad(w), 1), at = (q: P): Shape => ({ t: "xline", a: q, b: G.add(q, d) });
          for (;;) { const p = yield* this.point("Through point", { show: (q) => [at(q)] }); if (!Array.isArray(p)) return; this.add(at(p)); }
        }
        if (!Array.isArray(a)) return;
        for (;;) { const p = yield* this.point("Through point", { base: a, show: (q) => [{ t: "xline", a, b: q }] }); if (!Array.isArray(p)) return; if (!G.same(a, p)) this.add({ t: "xline", a, b: p }); }
      }
      case "RAY": { const a = yield* this.must("Starts at"); for (;;) { const p = yield* this.point("Through point", { base: a, show: (q) => [{ t: "xline", ray: true, a, b: q }] }); if (!Array.isArray(p)) return; if (!G.same(a, p)) this.add({ t: "xline", ray: true, a, b: p }); } }
      case "POINT": for (;;) { const p = yield* this.point("Point"); if (!Array.isArray(p)) return; this.add({ t: "point", at: p }); }
      case "DONUT": {
        const i = yield* this.num("Inside diameter", 4), o = yield* this.num("Outside diameter", 8); if (o <= i || i < 0) throw new Error("The outside must be larger than the inside.");
        const ring = (c: P, d: number) => G.flatten({ t: "circle", c, r: d / 2 }).slice(1), at = (c: P): Shape => ({ t: "hatch", loops: i > 0 ? [ring(c, o), ring(c, i)] : [ring(c, o)], pattern: "SOLID", scale: 1, angle: 0 });
        for (;;) { const p = yield* this.point("Centre", { show: (q) => [{ t: "circle", c: q, r: o / 2 }] }); if (!Array.isArray(p)) return; this.add(at(p), { layer: doc().layer }); }
      }
      case "HATCH": case "BOUNDARY": {
        const make = (loops: P[][], tie?: { ids: number[]; seed?: P }) => name === "HATCH" ? this.add({ t: "hatch", loops, pattern: v.pattern, scale: v.hscale, angle: rad(v.hangle), ...(tie?.ids.length ? { tie } : {}) }) : loops.forEach((l) => this.add(pl(l, true)));
        for (;;) {
          const p = yield* this.point("Click inside an area", { opts: name === "HATCH" ? ["Select", "Pattern", "sCale", "Angle"] : [] });
          if (p === "Pattern") { v.pattern = yield* this.key1("Pattern", Object.keys(G.PATTERNS), v.pattern); continue; }
          if (p === "sCale") { v.hscale = Math.max(0.01, yield* this.num("Pattern scale", v.hscale)); continue; }
          if (p === "Angle") { v.hangle = yield* this.num("Pattern angle", v.hangle); continue; }
          if (p === "Select") { const s = (yield* this.some("Select closed outlines")).filter((e) => G.isClosed(e)); if (!s.length) throw new Error("None of those are closed."); s.sort((a, b) => G.area(b) - G.area(a)); make(s.map((e) => G.flatten(e, 0.01).slice(1)), { ids: s.map((e) => e.id) }); this.sel.clear(); return; }
          if (!Array.isArray(p)) return;
          const l = this.area(p); if (l) make(l, { ids: name === "HATCH" ? this.sources(l) : [], seed: p }); else this.print("No closed area there. Check for gaps in the outline.", "bad");
        }
      }

      case "ERASE": { const s = yield* this.some(); this.erased = s; this.drop(s.map((e) => e.id)); return; }
      case "OOPS": if (!this.erased.length) throw new Error("Nothing has been deleted."); this.copies(this.erased, (e) => e); this.erased = []; return;
      case "MOVE": case "COPY": {
        const s = yield* this.some(), a = yield* this.point("Base point", { opts: ["Displacement"] }), shift = (d: P) => { const m = G.shift(d); if (name === "MOVE") s.forEach((e) => this.put(e.id, G.move(e, m))); else this.copies(s, (e) => G.move(e, m)); };
        if (a === "Displacement") { shift(yield* this.must("How far (as 20,10)", { base: [0, 0] })); return; } if (!Array.isArray(a)) return;
        const show = this.ghosts(s, (q) => G.shift(G.sub(q, a)));
        // Enter instead of a second point: the first one was the distance.
        if (name === "MOVE") { const b = yield* this.point("Move to (Enter: by the first point)", { base: a, show }); shift(Array.isArray(b) ? G.sub(b, a) : a); return; }
        for (const back: Doc[] = []; ; ) {
          const b = yield* this.point("Copy to", { base: a, opts: ["Array", ...(back.length ? ["Undo"] : [])], show });
          if (b === "Undo") { this.doc = back.pop()!; continue; }
          if (b === "Array") {
            const n = Math.round(yield* this.num("How many in all", 3)), q = yield* this.point("Second one at", { base: a, opts: ["Fit"], show }), fit = q === "Fit", z = fit ? yield* this.must("Last one at", { base: a, show }) : q; if (!Array.isArray(z)) return; if (n < 2 || n * s.length > 20000) throw new Error("That many copies is not possible.");
            const d = G.mul(G.sub(z, a), fit ? 1 / (n - 1) : 1); back.push(this.mark()); for (let i = 1; i < n; i++) shift(G.mul(d, i)); return;
          }
          if (!Array.isArray(b)) { if (!back.length) shift(a); return; } back.push(this.mark()); shift(G.sub(b, a));
        }
      }
      case "ROTATE": case "SCALE": {
        const s = yield* this.some(), c = yield* this.must("Base point"), turn = name === "ROTATE"; let copy = false, from = turn ? 0 : 1;
        for (;;) {
          const m = (n: number) => (turn ? G.spin(c, rad(n) - from) : G.spin(c, 0, n / from));
          const n = yield* this.point(turn ? "Angle" : "Scale factor", { base: c, num: true, opts: ["Copy", "Reference"], show: this.ghosts(s, (q) => (turn ? G.spin(c, G.angle(c, q) - from) : G.spin(c, 0, Math.max(1e-6, G.dist(c, q)) / from))) });
          if (n === "Copy") { copy = true; continue; }
          if (n === "Reference") {
            const a = yield* this.point(turn ? "Angle now, or two points" : "Length now, or two points", { num: true }); if (typeof a === "number") from = turn ? rad(a) : a; else if (Array.isArray(a)) { const b = yield* this.must("To", { base: a }); from = turn ? G.angle(a, b) : G.dist(a, b); }
            if (!turn && !(from > 0)) throw new Error("The length must be above zero."); continue;
          }
          if (n === undefined || typeof n === "string") return;
          const k = Array.isArray(n) ? (turn ? deg(G.angle(c, n)) : G.dist(c, n)) : n; if (!turn && k <= 0) throw new Error("The scale must be above zero.");
          if (copy) this.copies(s, (e) => G.move(e, m(k))); else s.forEach((e) => this.put(e.id, G.move(e, m(k)))); return;
        }
      }
      case "MIRROR": {
        const s = yield* this.some(), a = yield* this.must("Mirror line: first point"), b = yield* this.must("Second point", { base: a, show: (q) => (G.same(a, q) ? [] : [{ t: "line", a, b: q }, ...this.ghosts(s, (x) => G.mirror(a, x))(q)]) });
        const k = yield* this.key1("Erase the originals?", ["Yes", "No"], "No"), m = G.mirror(a, b);
        if (k === "Yes") s.forEach((e) => this.put(e.id, G.move(e, m))); else this.copies(s, (e) => G.move(e, m)); return;
      }
      case "ALIGN": {
        const s = yield* this.some(), a = yield* this.must("First point on the object"), A = yield* this.must("Where it goes", { base: a }), b = yield* this.point("Second point on the object (Enter to only move)");
        if (!Array.isArray(b)) { s.forEach((e) => this.put(e.id, G.move(e, G.shift(G.sub(A, a))))); return; }
        const B = yield* this.must("Where it points", { base: b }), k = yield* this.key1("Scale to fit?", ["Yes", "No"], "No");
        const r = G.spin(a, G.angle(A, B) - G.angle(a, b), k === "Yes" ? G.dist(A, B) / G.dist(a, b) : 1), d = G.shift(G.sub(A, a)); s.forEach((e) => this.put(e.id, G.move(G.move(e, r), d))); return;
      }
      case "OFFSET": {
        let through = false, erase = false, current = false;
        for (;;) { const d = yield { k: "num", msg: "Distance", def: v.offset, opts: ["Through", "Erase", "Layer"], base: this.last }; if (d === "Through") { through = true; break; } if (d === "Erase") { erase = (yield* this.key1("Erase the original?", ["Yes", "No"], "No")) === "Yes"; continue; } if (d === "Layer") { current = (yield* this.key1("New ones go on which layer?", ["Current", "Source"], "Source")) === "Current"; continue; } const n = typeof d === "number" ? d : v.offset; if (n <= 0) throw new Error("The distance must be above zero."); v.offset = n; break; }
        for (;;) {
          const x = yield* this.pick("Select an object to offset", { opts: this.steps.length ? ["Undo"] : [], want: G.isCurve }); if (x === "Undo") { this.doc = this.steps.pop()!; continue; } if (!x || typeof x === "string") return;
          const far = (q: P) => { const e = x.e; if (!through) return v.offset; if (e.t === "circle" || e.t === "arc") return Math.abs(G.dist(e.c, q) - e.r); if (e.t === "line") { const u = G.unit(G.sub(e.b, e.a)); return Math.abs(G.cross(u, G.sub(q, e.a))); } return G.nearest(e, q).d; };
          const p = yield* this.must(through ? "Through point" : "Which side", { show: (q) => { const o = G.offset(x.e, far(q), q); return o ? [o] : []; } }), o = G.offset(x.e, far(p), p);
          if (o) { this.steps.push(this.mark()); this.add(o, current ? { ...x.e, layer: doc().layer } : x.e); if (erase) this.drop([x.e.id]); } else this.print("It cannot be offset that far.", "bad");
        }
      }
      case "TRIM": case "EXTEND": {
        let only: Set<number> | null = null;
        for (;;) {
          const near = (e: Ent) => this.edges((name === "TRIM") !== this.shifted ? this.box(e) : undefined).filter((y) => y.id !== e.id && (!only || only.has(y.id)));
          // Shift swaps the two, so the hint follows it.
          const hint = (add: boolean) => (q: P): Shape[] => { const e = ((name === "EXTEND") !== this.shifted) === add && this.at(q, this.reach); return e && G.isCurve(e) ? [add ? G.extend(e, q, near(e)) : G.trimmed(e, q, near(e))].filter((y): y is Shape => !!y) : []; }, hints = { show: hint(true), gone: hint(false) };
          const x = yield* this.pick(name === "TRIM" ? "Click or drag across what to remove (Shift extends)" : "Click or drag near ends to extend (Shift trims)", { fence: true, want: G.isCurve, opts: ["cuTting edges", "Fence", ...(name === "TRIM" ? ["eRase"] : []), ...(this.steps.length ? ["Undo"] : [])], ...hints });
          if (x === "Undo") { const l = this.steps.pop(); if (l) this.doc = l; continue; }
          if (x === "cuTting edges") { this.sel.clear(); only = new Set((yield* this.some("Select the edges to use")).map((e) => e.id)); this.sel.clear(); continue; }
          if (x === "eRase") { this.sel.clear(); const s = yield* this.some("Select objects to delete"); this.steps.push(this.mark()); this.drop(s.map((e) => e.id)); continue; }
          if (x === "Fence") { const pts: P[] = [yield* this.must("Fence: first point")]; for (;;) { const p: P | string | number | undefined = yield* this.point("Next point", { base: pts.at(-1), show: (q) => [pl([...pts, q])] }); if (!Array.isArray(p)) break; pts.push(p); } const was = this.mark(); let n = 0; for (const y of this.across(pts)) { const e = this.get(y.e.id); if (e && this.cutBack(e, y.p, name === "EXTEND", only)) n++; } if (n) this.steps.push(was); this.print(`${n} changed.`); continue; }
          if (!x || typeof x === "string") return;
          const was = this.mark(), more = (name === "EXTEND") !== !!x.shift; if (this.cutBack(x.e, x.p, more, only)) this.steps.push(was); else this.print(more ? "There is no edge in that direction." : "No edge crosses that piece.", "bad");
        }
      }
      case "FILLET": case "CHAMFER": {
        const round = name === "FILLET"; let many = false;
        for (;;) {
          const x = yield* this.pick(round ? `First object (radius ${v.fillet}${v.trim ? "" : ", no trim"})` : `First line (${v.d1} x ${v.d2}${v.trim ? "" : ", no trim"})`, { opts: [...(round ? ["Radius"] : ["Distance", "Angle"]), "Polyline", "Trim", "Multiple", ...(this.steps.length ? ["Undo"] : [])] });
          if (x === "Radius") { v.fillet = Math.max(0, yield* this.num("Radius", v.fillet || 5)); continue; }
          if (x === "Distance") { v.d1 = Math.max(0, yield* this.num("First distance", v.d1)); v.d2 = Math.max(0, yield* this.num("Second distance", v.d1)); continue; }
          if (x === "Angle") { v.d1 = Math.max(0, yield* this.num("Length on the first line", v.d1)); const w = yield* this.num("Angle from it", 45); if (w <= 0 || w >= 90) throw new Error("Between 0 and 90 degrees."); v.d2 = v.d1 * Math.tan(rad(w)); continue; }
          if (x === "Trim") { v.trim = (yield* this.key1("Cut the lines back?", ["Trim", "No trim"], "Trim")) === "Trim"; continue; }
          if (x === "Multiple") { many = true; continue; }
          if (x === "Undo") { this.doc = this.steps.pop()!; continue; }
          if (x === "Polyline") { const p = yield* this.one("Select a polyline", (e) => e.t === "pline"); if (p.e.t === "pline") this.put(p.e.id, G.cornersOf(p.e, round ? v.fillet : v.d1, round)); return; }
          if (!x || typeof x === "string") return;
          const y = yield* this.pick("Second object (Shift for a sharp corner)"); if (!y || typeof y === "string") return; const r = y.shift ? 0 : v.fillet, d1 = y.shift ? 0 : v.d1, d2 = y.shift ? 0 : v.d2, was = this.mark();
          if (x.e.id === y.e.id && x.e.t === "pline") {
            // Two sides of one polyline: work on that corner alone.
            const e = x.e, n = e.pts.length, i = Math.floor(G.nearest(e, x.p).t) % n, j = Math.floor(G.nearest(e, y.p).t) % n, k = (i + 1) % n === j ? j : (j + 1) % n === i ? i : -1;
            if (k < 0) throw new Error("Pick two sides that meet.");
            const p = e.pts[k], a = e.pts[(k - 1 + n) % n], b = e.pts[(k + 1) % n]; let got: [P, P, number];
            if (round) { const all = G.cornersOf({ t: "pline", pts: [a, p, b], bulge: [0, 0, 0], closed: false }, r, true) as Extract<Shape, { t: "pline" }>; if (all.pts.length !== 4) throw new Error("That is too large for this corner."); got = [all.pts[1], all.pts[2], all.bulge[1]]; }
            else { const [f, g] = k === j ? [d1, d2] : [d2, d1]; if (f > G.dist(p, a) || g > G.dist(p, b)) throw new Error("That is too large for this corner."); got = [G.add(p, G.mul(G.unit(G.sub(a, p)), f)), G.add(p, G.mul(G.unit(G.sub(b, p)), g)), 0]; }
            this.put(e.id, { ...e, pts: e.pts.flatMap((q, m) => (m === k ? [got[0], got[1]] : [q])), bulge: e.bulge.flatMap((q, m) => (m === k ? [got[2], q] : [q])) });
          } else {
            const a = loosen(x), b = loosen(y), f = round ? G.fillet(a, b, r) : G.chamfer(a, b, d1, d2);
            if (!f) throw new Error(round ? "No fillet of that radius fits there." : "Chamfer needs two lines that are not parallel.");
            const extra = "arc" in f ? f.arc : f.line, real = extra && !(extra.t === "line" && G.same(extra.a, extra.b)) ? extra : null;
            if (v.trim) {
              const open = [x, y].find((q) => q.e.t === "pline");
              if (open) {
                // A line and the end of a polyline become one polyline.
                const left = (q: Pick): Shape[] => { if (q.e.t !== "pline") return []; const S = G.segs(q.e), i = Math.min(S.length - 1, Math.floor(G.nearest(q.e, q.p).t)); if (q.e.closed || (i > 0 && i < S.length - 1)) throw new Error("Pick the first or last side of the polyline."); return S.filter((_, k) => k !== i).map(G.loose); };
                const all = G.join([f.a, f.b, ...(real ? [real] : []), ...left(x), ...left(y)]); if (all.length !== 1) throw new Error("Those do not join up there."); this.put(open.e.id, { ...all[0], ...(open.e.t === "pline" && open.e.w ? { w: open.e.w } : {}) } as Shape); this.drop([x.e.id, y.e.id].filter((i) => i !== open.e.id));
              } else { this.put(x.e.id, f.a); this.put(y.e.id, f.b); if (real) this.add(real, x.e); }
            } else if (real) this.add(real, x.e);
          }
          this.steps.push(was);
          if (!many) return;
        }
      }
      case "STRETCH": {
        this.print("Drag a window from right to left over the corners to stretch.");
        const s = yield* this.some(), w = this.crossing, a = yield* this.point("Base point", { opts: ["Displacement"] }), hit = (p: P) => !w || (p[0] >= w.box[0] && p[0] <= w.box[2] && p[1] >= w.box[1] && p[1] <= w.box[3] && (w.ring.length === 4 || G.inside(p, w.ring)));
        const go = (e: Ent, d: P): Shape => {
          const f = (p: P) => (hit(p) ? G.add(p, d) : p);
          if (e.t === "line") return { ...e, a: f(e.a), b: f(e.b) };
          if (e.t === "pline" || e.t === "spline" || e.t === "leader") return { ...e, pts: e.pts.map(f) };
          if (e.t === "dim") return { ...e, a: f(e.a), b: f(e.b), at: f(e.at), ...(e.c ? { c: f(e.c) } : {}), ...(e.txt ? { txt: f(e.txt) } : {}) };
          if (e.t === "arc") { const [p, m, q] = G.grips(e); if (hit(p) !== hit(q)) return G.arc3(f(p), G.add(m, G.mul(d, 0.5)), f(q)) ?? e; return hit(p) ? G.move(e, G.shift(d)) : e; }
          if (e.t === "hatch") return { ...e, loops: e.loops.map((l) => l.map(f)) };
          const c = "c" in e && e.c ? e.c : "at" in e ? e.at : null; return !c || hit(c) ? G.move(e, G.shift(d)) : e;
        };
        if (!Array.isArray(a)) { if (a === undefined) return; const d = yield* this.must("How far (as 20,10)", { base: [0, 0] }); s.forEach((e) => this.put(e.id, go(e, d))); return; }
        const b = yield* this.point("Stretch to (Enter: by the first point)", { base: a, show: (q) => s.slice(0, 400).map((e) => go(e, G.sub(q, a))) }), d = Array.isArray(b) ? G.sub(b, a) : a; s.forEach((e) => this.put(e.id, go(e, d))); return;
      }
      case "BREAK": case "BREAKATPOINT": {
        const x = yield* this.pick(name === "BREAK" ? "Select an object, at the first break" : "Select an object"); if (!x || typeof x === "string") return; if (!G.isCurve(x.e) || x.e.t === "xline") throw new Error("That cannot be broken.");
        if (name === "BREAKATPOINT") { if (G.isClosed(x.e)) throw new Error("A closed outline cannot be broken at one point."); const p = yield* this.must("Break at"); this.swap(x.e, G.breakAt(x.e, p, p)); return; }
        let a = G.nearest(x.e, x.p).p, b = yield* this.point("Second break point", { opts: ["First"] }); if (b === "First") { a = yield* this.must("First break point"); b = yield* this.must("Second break point"); }
        this.swap(x.e, G.breakAt(x.e, a, Array.isArray(b) ? b : a)); return;
      }
      case "JOIN": {
        const s = yield* this.some("Select lines, arcs and polylines"), f = s[0]; let r: Shape[] = [];
        // Lines on one line, and arcs of one circle, join across their gaps.
        if (s.length > 1 && s.every((e) => e.t === "line")) { const u = G.unit(G.sub((f as { b: P }).b, (f as { a: P }).a)), o = (f as { a: P }).a, all = s.flatMap((e) => (e.t === "line" ? [e.a, e.b] : [])); if (all.every((p) => Math.abs(G.cross(u, G.sub(p, o))) < 1e-5)) { const t = all.map((p) => G.dot(G.sub(p, o), u)); r = [{ t: "line", a: G.add(o, G.mul(u, Math.min(...t))), b: G.add(o, G.mul(u, Math.max(...t))) }]; } }
        const arcs = s.filter((e) => e.t === "arc") as Extract<Ent, { t: "arc" }>[]; if (arcs.length === s.length && arcs.every((e) => G.same(e.c, arcs[0].c, 1e-5) && Math.abs(e.r - arcs[0].r) < 1e-5)) r = s.length > 1 ? G.joinArcs(arcs, true).map((x) => x.to) : [{ t: "circle", c: arcs[0].c, r: arcs[0].r }];
        if (!r.length) { r = G.join(s.map((e) => e as Shape)); if (r.length === s.length) throw new Error("None of those meet end to end."); }
        this.put(f.id, r[0]); this.drop(s.slice(1).map((e) => e.id)); r.slice(1).forEach((e) => this.add(e, f)); this.print(`${s.length} ${s.length === 1 ? "object" : "objects"} became ${r.length}.`); return;
      }
      case "EXPLODE": {
        let n = 0; const s = yield* this.some(), gone: number[] = []; this.sel.clear();
        for (const e of s) {
          if (e.t === "pline") { this.swap(e, G.segs(e).map(G.loose)); n++; }
          else if (e.t === "insert") { this.copies(G.unpack(e, doc().blocks), (x) => (x.t === "text" && x.tag ? { ...x, tag: undefined, prompt: undefined } : x)); gone.push(e.id); n++; }
          else if (e.t === "dim" || e.t === "hatch" || e.t === "leader" || e.t === "spline" || e.t === "sym" || e.t === "table") {
            const d = G.draw(e, doc().blocks, 0.02, doc()), look = { ...manner(e) };
            d.flatMap((x) => [...x.lines.filter((l) => l.length > 1).map((l): Shape => (l.length === 2 ? { t: "line", a: l[0], b: l[1] } : pl(l))), ...x.fills.map((l): Shape => (e.t === "hatch" ? pl(l, true) : { t: "hatch", loops: [l], pattern: "SOLID", scale: 1, angle: 0 })), ...G.wordsOf(x).map((t) => ({ t: "text", at: t.at, h: t.h, rot: t.rot, text: t.text, just: t.align === 0.5 ? "C" : t.align === 1 ? "R" : "L" }) as Shape)]).forEach((x) => this.add(x, look)); gone.push(e.id); n++;
          }
        }
        this.drop(gone); this.print(n ? `${n} taken apart.` : "Nothing there can be taken apart."); return;
      }
      case "LENGTHEN": {
        let how = "DElta", by = 5;
        const len = (e: Ent) => G.length(e), set = (e: Ent, p: P, d: number): Shape | null => { const S = G.segs(e), end = G.nearest(e, p).t > S.length / 2; if (e.t === "line") { const l = len(e) + d; if (l <= 1e-9) return null; const u = G.unit(G.sub(e.b, e.a)); return end ? { ...e, b: G.add(e.a, G.mul(u, l)) } : { ...e, a: G.sub(e.b, G.mul(u, l)) }; } if (e.t === "arc") { const w = (len(e) + d) / e.r; return w > 1e-9 && w < G.TAU ? (end ? { ...e, e: G.norm(e.s + w) } : { ...e, s: G.norm(e.e - w) }) : null; } if (e.t === "pline" && !e.closed) { const s = G.loose(S[end ? S.length - 1 : 0]) as Ent, r = set(s, end !== (S[end ? S.length - 1 : 0].k === "a" && (S[end ? S.length - 1 : 0] as { sweep: number }).sweep < 0) ? G.segAt(G.segs(s)[0], 1) : G.segAt(G.segs(s)[0], 0), d); return r && { ...G.join([...S.filter((_, i) => i !== (end ? S.length - 1 : 0)).map(G.loose), r])[0], ...(e.w ? { w: e.w } : {}) } as Shape; } return null; };
        const ask = yield* this.point("Add this much (minus shortens)", { num: true, opts: ["DElta", "Percent", "Total", "DYnamic"], def: 5 }); if (typeof ask === "string") how = ask; else if (typeof ask === "number") by = ask;
        if (how === "Percent") by = yield* this.num("New length, as a percentage", 100); else if (how === "Total") by = yield* this.num("New length", 10); else if (ask === "DElta") by = yield* this.num("Add this much (minus shortens)", 5);
        for (;;) {
          const x = yield* this.pick("Click near the end to change", { opts: this.steps.length ? ["Undo"] : [], want: (e) => e.t === "line" || e.t === "arc" || (e.t === "pline" && !e.closed) }); if (x === "Undo") { this.doc = this.steps.pop()!; continue; } if (!x || typeof x === "string") return; let d = how === "Percent" ? (len(x.e) * by) / 100 - len(x.e) : how === "Total" ? by - len(x.e) : by;
          if (how === "DYnamic") { const e = x.e, at = (q: P) => { const S = G.segs(e), end = G.nearest(e, x.p).t > S.length / 2, s = S[end ? S.length - 1 : 0]; if (s.k === "l") { const u = G.unit(G.sub(s.b, s.a)); return end ? G.dot(G.sub(q, s.b), u) : -G.dot(G.sub(q, s.a), u); } const a = end === s.sweep > 0 ? G.norm(G.angle(s.c, q) - (end ? s.s + s.sweep : s.s)) : G.norm((end ? s.s + s.sweep : s.s) - G.angle(s.c, q)); return (a > Math.PI ? a - G.TAU : a) * s.r; }; d = at(yield* this.must("New end", { show: (q) => { const r = set(e, x.p, at(q)); return r ? [r] : []; } })); }
          const r = set(x.e, x.p, d); if (!r) { this.print("That is too short or too long.", "bad"); continue; } this.steps.push(this.mark()); this.put(x.e.id, r);
        }
      }
      case "REVERSE": for (const e of yield* this.some()) { if (e.t === "line") this.put(e.id, { ...e, a: e.b, b: e.a }); if (e.t === "spline") this.put(e.id, { ...e, pts: [...e.pts].reverse() }); if (e.t === "pline") { const b = [...e.bulge]; const tail = b.length < e.pts.length || !e.pts.length ? [] : [b.pop()!]; this.put(e.id, { ...e, pts: [...e.pts].reverse(), bulge: [...b.reverse(), ...tail].map((x) => -x) }); } } return;
      case "MATCHPROP": {
        const x = yield* this.one("Copy properties from"), f = x.e; this.sel.clear(); const s = yield* this.some("Give them to"), i = new Set(s.map((e) => e.id));
        this.revise((e) => { if (!i.has(e.id)) return e; const n = { ...e, layer: f.layer, color: f.color, ltype: f.ltype, lw: f.lw, lts: f.lts } as Ent; if (n.t === "text" && f.t === "text") n.h = f.h; if ((n.t === "dim" || n.t === "leader") && (f.t === "dim" || f.t === "leader")) { n.style = f.style; n.h = f.h; } if (n.t === "hatch" && f.t === "hatch") { n.pattern = f.pattern; n.scale = f.scale; n.angle = f.angle; } if (n.t === "pline" && f.t === "pline") n.w = f.w; return n; }); return;
      }

      case "TEXT": {
        let at = yield* this.point("Text starts at", { opts: ["Justify"] }), just: G.Just = "L"; if (at === "Justify") { just = (yield* this.key1("Which part of the text sits on the point", JUST, "L")) as G.Just; at = yield* this.must("Text goes at"); } if (!Array.isArray(at)) return;
        const h = yield* this.num("Height", v.text, { base: at }), r = yield* this.num("Angle", 0, { ang: true, base: at }); if (h <= 0) throw new Error("The height must be above zero."); v.text = h;
        const s = yield* this.text("Text"); if (s) this.add({ t: "text", at, h, rot: rad(r), text: s.replace(/\\n/g, "\n"), ...(just === "L" ? {} : { just }) }); return;
      }
      case "TEXTEDIT": {
        const x = yield* this.one("Select text, a note or a dimension", (e) => e.t === "text" || e.t === "leader" || e.t === "dim" || e.t === "sym" || (e.t === "insert" && !!e.attrs)), e = x.e; if (e.t === "sym") { this.put(e.id, { ...e, text: goodMark(this, e.kind, yield* this.text("Text", e.text, true)) }); return; } if (e.t === "insert") { yield* MORE.ATTEDIT(this); return; } if (e.t !== "text" && e.t !== "leader" && e.t !== "dim") return;
        const s = yield* this.text(e.t === "dim" ? "Text (<> is the measured size)" : "Text", e.text ?? "<>", e.t !== "dim"), t = s.replace(/\\n/g, "\n"); if (e.t === "dim" && t === "<>") { const { text: _, ...rest } = e; this.put(e.id, rest); } else this.put(e.id, { ...e, text: t }); return;
      }
      case "LEADER": {
        const pts: P[] = [yield* this.must("Arrow points at")];
        for (;;) { const p = yield* this.point("Next point (Enter for the note)", { base: pts[pts.length - 1], show: (q) => [pl([...pts, q])] }); if (Array.isArray(p)) { pts.push(p); if (pts.length < 3) continue; } break; }
        const s = yield* this.text("Note", undefined, true), a = tieAt(pts[0], this.shown.filter((e) => e.t !== "leader" && G.boxHit(this.box(e), [...pts[0], ...pts[0]] as G.Box, 1e-3)), doc().blocks); if (pts.length > 1) this.add({ t: "leader", pts, text: s.replace(/\\n/g, "\n"), style: doc().dim, ...(a ? { tie: { a } } : {}) }); return;
      }
      case "DIMLINEAR": case "DIMALIGNED": {
        const kind = name === "DIMLINEAR" ? "linear" : "aligned"; let a = yield* this.point("First point, or Enter to pick an object"), b: P, rot: number | undefined, text: string | undefined;
        if (!Array.isArray(a)) { const x = yield* this.one("Select a line, arc or side", G.isCurve, true), S = G.segs(x.e), s = x.e.t === "circle" ? null : S[Math.min(S.length - 1, Math.floor(G.nearest(x.e, x.p).t))]; if (x.e.t === "circle") { a = G.add(x.e.c, [-x.e.r, 0]); b = G.add(x.e.c, [x.e.r, 0]); } else { if (!s) return; a = G.segAt(s, 0); b = G.segAt(s, 1); } }
        else b = yield* this.must("Second point", { base: a });
        for (;;) {
          const at = (q: P): Extract<Shape, { t: "dim" }> => ({ t: "dim", kind, a: a as P, b, at: q, style: doc().dim, ...(rot === undefined ? {} : { rot }), ...(text ? { text } : {}) }), p = yield* this.point("Dimension line goes here", { opts: ["Text", ...(kind === "linear" ? ["Horizontal", "Vertical", "Rotated"] : [])], show: (q) => [at(q)] });
          if (p === "Text") { text = yield* this.text("Text (<> is the measured size)", "<>"); if (text === "<>") text = undefined; continue; } if (p === "Horizontal") { rot = 0; continue; } if (p === "Vertical") { rot = Math.PI / 2; continue; } if (p === "Rotated") { rot = rad(yield* this.num("Angle", 45, { ang: true, base: a as P })); continue; }
          if (Array.isArray(p)) this.lastDim = this.dim(at(p)); return;
        }
      }
      case "DIMCONTINUE": case "DIMBASELINE": {
        let d = this.lastDim && (this.get(this.lastDim.id) as typeof this.lastDim | undefined); const row = name === "DIMCONTINUE", fits = (e: Ent) => e.t === "dim" && ["linear", "aligned", "angular", "ordinate"].includes(e.kind); let n = 1;
        if (!d) { if (!this.shown.some(fits)) throw new Error("Place a linear, aligned or angular dimension first."); d = (yield* this.one("Continue from which dimension", fits)).e as Extract<Ent, { t: "dim" }>; }
        for (const first = d; ; ) {
          const from: Extract<Ent, { t: "dim" }> = d, at = (q: P): Extract<Shape, { t: "dim" }> => {
            const { txt: _t, text: _x, tie: _i, id: _d, ...f } = row ? from : first, base = { ...f, t: "dim" as const };
            if (from.kind === "ordinate") return { ...base, a: q, b: q, at: G.add(q, G.ordinateX(from) ? [0, from.at[1] - q[1]] : [from.at[0] - q[0], 0]) };
            if (from.kind === "angular") return row ? { ...base, a: from.b, b: q, at: G.polar(from.c!, G.angle(from.c!, from.b) + G.turn(G.angle(from.c!, from.b), G.angle(from.c!, q)) / 2, G.dist(from.c!, from.at)) } : { ...base, b: q, at: G.polar(first.c!, G.angle(first.c!, first.a) + G.turn(G.angle(first.c!, first.a), G.angle(first.c!, q)) / 2, G.dist(first.c!, first.at) + n * step) };
            if (row) return { ...base, a: from.b, b: q };
            const u: P = first.kind === "aligned" ? G.unit(G.sub(first.b, first.a)) : G.polar([0, 0], first.rot ?? (G.upright(first) ? Math.PI / 2 : 0), 1), k = G.dot(G.sub(first.at, first.a), G.left(u)); return { ...base, ...(first.kind === "aligned" ? { kind: "linear" as const, rot: Math.atan2(u[1], u[0]) } : {}), b: q, at: G.add(first.at, G.mul(G.left(u), Math.sign(k || 1) * n * step)) };
          }, st = this.dimStyle, step = st.h * st.all * 2.2;
          const p: P | string | number | undefined = yield* this.point("Next point", { base: from.b, show: (q) => [at(q)] }); if (!Array.isArray(p)) return;
          const t = (row ? from.tie?.b : first.tie?.a), s = at(p); this.lastDim = d = this.dim({ ...s, ...(t && from.kind !== "ordinate" ? { tie: { a: t } } : {}) }); n++;
        }
      }
      case "DIMRADIUS": case "DIMDIAMETER": {
        const x = yield* this.one("Select an arc or circle", (e) => G.segs(e).some((s) => s.k === "a"), true), i = Math.min(G.segs(x.e).length - 1, Math.floor(G.nearest(x.e, x.p).t)), s = G.segs(x.e)[i]; if (!s || s.k !== "a") throw new Error("That is not an arc or circle.");
        const at = (q: P): Extract<Shape, { t: "dim" }> => ({ t: "dim", kind: name === "DIMRADIUS" ? "radius" : "diameter", a: s.c, b: G.polar(s.c, G.angle(s.c, q), s.r), at: q, style: doc().dim }); let text: string | undefined;
        for (;;) { const p = yield* this.point("Text goes here", { opts: ["Text"], show: (q) => [at(q)] }); if (p === "Text") { text = yield* this.text("Text (<> is the measured size)", "<>"); continue; } if (Array.isArray(p)) this.dim({ ...at(p), ...(text && text !== "<>" ? { text } : {}), tie: { c: this.arcTie(x, i, s) } }, false); return; }
      }
      case "DIMANGULAR": {
        const x = yield* this.pick("First line, an arc, or Enter for a corner point", { into: true, want: (e) => e.t !== "xline" ? G.isCurve(e) : true }); let c: P, a: P, b: P, tie: { a?: G.Tie; b?: G.Tie } = {};
        if (!x || typeof x === "string") { c = yield* this.must("Corner"); a = yield* this.must("First side", { base: c }); b = yield* this.must("Second side", { base: c }); }
        else {
          const side = (q: Pick) => { const S = G.segs(q.e), i = Math.min(S.length - 1, Math.floor(G.nearest(q.e, q.p).t)); return { s: S[i], i, t: G.nearSeg(S[i], q.p).t }; }, s = side(x);
          if (s.s.k === "a") { c = s.s.c; [a, b] = s.s.sweep > 0 ? [G.segAt(s.s, 0), G.segAt(s.s, 1)] : [G.segAt(s.s, 1), G.segAt(s.s, 0)]; if (x.e.t === "circle") { a = G.nearest(x.e, x.p).p; b = yield* this.must("Second point", { base: c }); } }
          else {
            const y = yield* this.one("Second line", (e) => G.segs(e).some((q) => q.k === "l"), true), t = side(y); if (t.s?.k !== "l") throw new Error("Pick two straight lines.");
            const m = G.meet(s.s, t.s, true, true)[0]; if (!m) throw new Error("Those lines are parallel."); c = m; a = G.nearest(x.e, x.p).p; b = G.nearest(y.e, y.p).p; if (x.view && y.view) { const far = (g: G.Seg) => { const [p, q] = [G.segAt(g, 0), G.segAt(g, 1)]; return G.dist(p, m) > G.dist(q, m) ? p : q; }; a = far(s.s); b = far(t.s); if (G.cross(G.sub(a, c), G.sub(b, c)) < 0) [a, b] = [b, a]; } else tie = { a: [x.e.id, `s${s.i}:${s.t}`], b: [y.e.id, `s${t.i}:${t.t}`] }; if (tie.a && G.cross(G.sub(a, c), G.sub(b, c)) < 0) { [a, b] = [b, a]; tie = { a: tie.b, b: tie.a }; }
          }
        }
        const at = (q: P): Extract<Shape, { t: "dim" }> => ({ t: "dim", kind: "angular", a, b, c, at: q, style: doc().dim }), p = yield* this.must("Arc goes here", { show: (q) => [at(q)] }); this.lastDim = this.dim({ ...at(p), ...(tie.a ? { tie } : {}) }, !tie.a); return;
      }

      case "BLOCK": {
        const n = (yield* this.text("Name of the symbol")).trim(); if (!n) return; if (doc().blocks[n]) { if ((yield* this.key1(`"${n}" exists. Replace it everywhere?`, ["Yes", "No"], "No")) !== "Yes") return; }
        const s = yield* this.some("Objects in the symbol"); let how = "Convert", at = yield* this.point("Base point", { opts: ["Retain the objects", "Delete them"] }); if (typeof at === "string") { how = at; at = yield* this.must("Base point"); } if (!Array.isArray(at)) return; const base = at;
        if (s.some((e) => e.t === "insert" && holds(doc().blocks, e.name, n))) throw new Error("A symbol cannot contain itself.");
        this.doc = { ...doc(), blocks: { ...doc().blocks, [n]: { base, ents: s.map(({ grp: _, ...e }) => e as Ent) } } }; const tags = s.filter((e) => e.t === "text" && e.tag) as Extract<Ent, { t: "text" }>[]; if (how[0] !== "R") this.drop(s.map((e) => e.id)); if (how[0] === "C") this.add({ t: "insert", name: n, at: base, scale: 1, rot: 0, flip: false, ...(tags.length ? { attrs: Object.fromEntries(tags.map((e) => [e.tag!, e.text])) } : {}) }); this.print(`Symbol "${n}" holds ${s.length} objects.`); return;
      }
      case "INSERT": {
        const names = Object.keys(doc().blocks).filter((n) => !n.startsWith("*") && !(doc().edit && holds(doc().blocks, n, doc().edit!.name))); if (!names.length) throw new Error("There are no symbols yet. Make one with BLOCK.");
        const n = names.length === 1 ? names[0] : yield* this.key1("Symbol", names, names[0]); if (!doc().blocks[n]) return;
        const at = (p: P, scale = 1, rot = 0): Extract<Shape, { t: "insert" }> => ({ t: "insert", name: n, at: p, scale, rot, flip: false }), show = (e: Shape) => G.unpack({ ...e, id: 0, layer: "0", color: null, ltype: null, lw: null } as Extract<Ent, { t: "insert" }>, doc().blocks);
        let to = yield* this.point("Goes here", { show: (q) => show(at(q)), ...(names.length === 1 ? { opts: [n] } : {}) }); if (to === n) to = yield* this.must("Goes here", { show: (q) => show(at(q)) }); if (!Array.isArray(to)) return; const p = to, k = yield* this.num("Scale", 1, { base: p, show: (q) => show(at(p, Math.max(1e-6, G.dist(p, q)))) }), r = yield* this.num("Angle", 0, { ang: true, base: p, show: (q) => show(at(p, k, G.angle(p, q))) }); if (k <= 0) throw new Error("The scale must be above zero.");
        const attrs: Record<string, string> = {}; for (const e of doc().blocks[n].ents) if (e.t === "text" && e.tag) attrs[e.tag] = yield* this.text(e.prompt || e.tag, e.text); this.add({ ...at(p, k, rad(r)), ...(Object.keys(attrs).length ? { attrs } : {}) }); return;
      }
      case "PURGE": {
        const used = new Set<string>(), walk = (l: Ent[]) => l.forEach((e) => { if (e.t === "insert" && !used.has(e.name)) { used.add(e.name); walk(doc().blocks[e.name]?.ents ?? []); } }), all = [...doc().ents, ...(doc().edit?.ents ?? [])]; walk(all); if (doc().edit) used.add(doc().edit!.name);
        const blocks = Object.fromEntries(Object.entries(doc().blocks).filter(([n]) => used.has(n))), on = new Set([...all, ...Object.values(blocks).flatMap((b) => b.ents)].map((e) => e.layer)), layers = doc().layers.filter((l) => l.name === "0" || l.name === doc().layer || on.has(l.name)), styles = new Set([...all, ...Object.values(blocks).flatMap((b) => b.ents)].flatMap((e) => (e.t === "dim" || e.t === "leader" || e.t === "sym" || e.t === "table" ? [e.style ?? "Standard"] : []))), dims = Object.fromEntries(Object.entries(doc().dims).filter(([n]) => n === "Standard" || n === doc().dim || styles.has(n)));
        const gone = Object.keys(doc().blocks).length - Object.keys(blocks).length; this.print(`Removed ${gone} symbols, ${doc().layers.length - layers.length} layers and ${Object.keys(doc().dims).length - Object.keys(dims).length} dimension styles.`); this.doc = { ...doc(), blocks, layers, dims }; return;
      }

      case "EXTRUDE": case "REVOLVE": {
        const s = (yield* this.some("Select closed outlines")).filter((e) => G.isClosed(e)); if (!s.length) throw new Error("Nothing closed is selected. JOIN or BOUNDARY can close an outline.");
        // Models are in millimetres, whatever the drawing is in.
        const mm = UNIT_MM[doc().units.unit], big = G.spin([0, 0], 0, mm), list = mm === 1 ? s : s.map((e) => G.move(e, big));
        if (name === "EXTRUDE") { const h = yield* this.num("Height", v.height); if (!h) throw new Error("The height cannot be zero."); v.height = h; this.print(this.shell.solid?.("extrude", list, h * mm) ?? ""); return; }
        const a = yield* this.must("Axis: first point"), b = yield* this.must("Second point", { base: a, show: (q) => [{ t: "line", a, b: q }] }), w = yield* this.num("Angle", 360, { ang: true, base: a }); this.print(this.shell.solid?.("revolve", list, w, [G.go(big, a), G.go(big, b)]) ?? ""); return;
      }

      case "DIST": {
        const a = yield* this.must("From"); let b = yield* this.point("To", { base: a, opts: ["Multiple"], show: (q) => [{ t: "line", a, b: q }] });
        if (b === "Multiple") { let all = 0, from = a; for (;;) { const p: P | string | number | undefined = yield* this.point(`Next point (so far ${this.len(all)})`, { base: from, show: (q) => [{ t: "line", a: from, b: q }] }); if (!Array.isArray(p)) break; all += G.dist(from, p); from = p; } this.print(`Distance in all ${this.len(all)}`); return; }
        if (!Array.isArray(b)) return; const d = G.sub(b, a); this.print(`Distance ${this.len(G.len(d))}, angle ${this.ang(G.norm(Math.atan2(d[1], d[0])))}, across ${this.len(d[0])}, up ${this.len(d[1])}`); return;
      }
      case "ID": { const p = yield* this.must("Point"); this.print(this.at2(p)); return; }
      case "AREA": {
        let sum = 0, way = 0; const u = doc().units.unit, tell = (a: number, l: number) => { this.print(`Area ${G.fmt(a, 2)} ${u}², around ${this.len(l, 2)} ${u}`); if (way) { sum += way * a; this.print(`In all ${G.fmt(sum, 2)} ${u}²`); } };
        for (;;) {
          const p = yield* this.point(way ? `Click inside an area to ${way > 0 ? "add" : "take away"}` : "Click inside an area", { opts: ["Object", "Corners", "Add", "Subtract"] });
          if (p === "Add" || p === "Subtract") { way = p === "Add" ? 1 : -1; continue; }
          if (p === "Object") { const x = yield* this.one("Select an object"); tell(G.area(x.e), G.length(x.e)); }
          else if (p === "Corners") { const pts: P[] = [yield* this.must("First corner")]; for (;;) { const q: P | string | number | undefined = yield* this.point("Next corner", { base: pts.at(-1), show: (x) => [pl([...pts, x], true)] }); if (!Array.isArray(q)) break; pts.push(q); } const s = pl(pts, true); tell(G.area(s), G.length(s)); }
          else if (Array.isArray(p)) { const l = this.area(p); if (!l) throw new Error("No closed area there."); tell(G.area({ t: "hatch", loops: l, pattern: "SOLID", scale: 1, angle: 0 }), l.reduce((n, r) => n + G.length(pl(r, true)), 0)); }
          else return;
          if (!way) return;
        }
      }
      case "LIST": for (const e of (yield* this.some()).slice(0, 200)) { const c = G.isCurve(e); this.print(`${NAMES_OF[e.t]} on layer ${e.layer}${c && e.t !== "xline" ? `, length ${this.len(G.length(e))}` : ""}${G.isClosed(e) ? `, area ${G.fmt(G.area(e), 3)}` : ""}${"r" in e ? `, radius ${this.len(e.r)}, centre ${this.at2(e.c)}` : ""}${e.t === "line" ? `, ${this.at2(e.a)} to ${this.at2(e.b)}` : ""}${e.t === "text" ? `, "${e.text}"` : ""}${e.t === "insert" ? `, "${e.name}" at ${this.at2(e.at)}` : ""}${e.t === "dim" ? `, ${G.dimLabel(e, doc().dims[e.style ?? "Standard"])}` : ""}`); } return;

      case "LAYER": { const n = (yield* this.text("Layer to use (a new name makes it)", doc().layer)).trim(); if (!n) return; if (!doc().layers.some((l) => l.name === n)) this.doc = { ...doc(), layers: [...doc().layers, layer(n)] }; this.setLayer(n, { on: true, frozen: false }); this.doc = { ...doc(), layer: n }; return; }
      case "LAYISO": { const on = new Set((yield* this.some()).map((e) => e.layer)); this.hidden = doc().layers.filter((l) => l.on && !on.has(l.name)).map((l) => l.name); this.doc = { ...doc(), layers: doc().layers.map((l) => ({ ...l, on: on.has(l.name) })), layer: [...on][0] }; this.sel.clear(); return; }
      case "LAYUNISO": { const h = this.hidden; this.doc = { ...doc(), layers: doc().layers.map((l) => (!h || h.includes(l.name) ? { ...l, on: true } : l)) }; this.hidden = null; return; }
      case "LTSCALE": this.doc = { ...doc(), ltscale: Math.max(0.0001, yield* this.num("Dash size", doc().ltscale)) }; return;

      case "SELECTALL": this.free.forEach((e) => this.sel.add(e.id)); return;
      case "COPYCLIP": case "CUTCLIP": case "COPYBASE": { let base = name === "COPYBASE" ? yield* this.must("Base point") : null; const s = yield* this.some(), b = this.span(s); base ??= b ? [b[0], b[1]] : [0, 0]; this.clip = { base, ents: s, blocks: doc().blocks }; this.print(`${s.length} copied.`); if (name === "CUTCLIP") this.drop(s.map((e) => e.id)); return; }
      case "PASTECLIP": case "PASTEORIG": {
        const c = this.clip; if (!c) throw new Error("Nothing has been copied."); const p = name === "PASTEORIG" ? c.base : yield* this.must("Paste here", { show: this.ghosts(c.ents, (q) => G.shift(G.sub(q, c.base))) });
        const missing = Object.fromEntries(Object.entries(c.blocks).filter(([n]) => !doc().blocks[n] && c.ents.some((e) => e.t === "insert" && holds(c.blocks, e.name, n)))); if (Object.keys(missing).length) this.doc = { ...doc(), blocks: { ...doc().blocks, ...missing } };
        const lost = [...new Set(c.ents.map((e) => e.layer))].filter((n) => !doc().layers.some((l) => l.name === n)); if (lost.length) this.doc = { ...doc(), layers: [...doc().layers, ...lost.map((n) => layer(n))] }; const m = G.shift(G.sub(p, c.base)), made = this.copies(c.ents, (e) => G.move(e, m)); this.sel = new Set(made.map((e) => e.id)); return;
      }
      case "ZOOM": {
        const a = yield* this.point("Corner of a window, or a factor", { opts: ["Extents", "All", "Previous", "Window", "Object", "In", "Out"], def: "Extents", num: true });
        if (Array.isArray(a) || a === "Window") { const p = Array.isArray(a) ? a : yield* this.must("Corner of a window"), b = yield* this.must("Other corner", { show: (q) => [box4(p, q)] }); this.shell.zoom?.({ a: p, b }); }
        else if (a === "Object") { const b = this.span(yield* this.some()); if (b) this.shell.zoom?.({ a: [b[0], b[1]], b: [b[2], b[3]] }); }
        else if (typeof a === "number") { if (a > 0) this.shell.zoom?.(a); }
        else this.shell.zoom?.(a === "Previous" ? "previous" : a === "In" ? "in" : a === "Out" ? "out" : "extents"); return;
      }
      case "PAN": { const a = yield* this.must("Drag the view, or give a base point"), b = yield* this.must("Second point", { base: a }); this.shell.zoom?.({ by: G.sub(b, a) }); return; }
      case "ORTHO": case "OSNAP": case "GRID": case "SNAP": case "POLAR": this.toggle(name.toLowerCase() as keyof Modes); return;
      default: this.shell.action?.(name); return;
    }
  }
  steps: Doc[] = [];
  /** Trim or extend one object where it was picked. */
  private cutBack(e: Ent, p: P, more: boolean, only: Set<number> | null): boolean {
    if (!G.isCurve(e)) return false;
    const others = this.edges(more ? undefined : this.box(e)).filter((y) => y.id !== e.id && (!only || only.has(y.id)));
    if (more) { const r = G.extend(e, p, others); if (r) this.put(e.id, r); return !!r; }
    // An edge that only touches the piece cuts it too.
    const touch = others.flatMap((o): Shape[] => { if (G.isClosed(o) || o.t === "xline") return []; const S = G.segs(o); return [G.segAt(S[0], 0), G.segAt(S[S.length - 1], 1)].flatMap((q): Shape[] => { const n = G.nearest(e, q); if (n.d > 2e-3) return []; const f = G.nearest(e, G.add(n.p, [1e-3, 0])).p, g = G.nearest(e, G.add(n.p, [0, 1e-3])).p, u = G.left(G.unit(G.dist(f, n.p) > G.dist(g, n.p) ? G.sub(f, n.p) : G.sub(g, n.p))); return [{ t: "line", a: G.sub(n.p, G.mul(u, 0.01)), b: G.add(n.p, G.mul(u, 0.01)) }]; }); });
    const r = G.trim(e, p, [...others, ...touch]); if (r) this.swap(e, r); return !!r;
  }
  toggle(k: keyof Modes) {
    this.modes = { ...this.modes, [k]: !this.modes[k] };
    // As in AutoCAD, right angles and angle tracking replace each other.
    if (k === "ortho" && this.modes.ortho) this.modes.polar = false;
    if (k === "polar" && this.modes.polar) this.modes.ortho = false;
    this.changed();
  }

  // ---- Where the pointer really is ----

  private acquired: P[] = [];
  private reach = 1;
  private steered = false;
  /** A circle the line must touch, once its other end is known. */
  private pending: { c: P; r: number } | null = null;
  given: { c: P; r: number } | null = null;
  /** Snap a pointer position: to objects first, then tracking lines, then angles, then the grid. */
  aim(raw: P, reach: number, grid: number): Aim {
    const a = this.ask, m = this.modes, base = a?.base, square = m.ortho !== this.shifted; this.reach = reach; this.steered = true; this.pending = null;
    const wants = a && (a.k === "point" || a.k === "num");
    let out: Aim = { p: raw };
    if (wants && this.once !== "None" && (m.osnap || this.once)) {
      const s = this.snap(raw, reach, base);
      if (s) { out = { p: s.p, mark: s.mark, ...(s.from ? { guide: [[s.from, s.p]] as [P, P][] } : {}) }; if (m.track && s.mark !== "Nearest" && !this.acquired.some((q) => G.same(q, s.p))) this.acquired = [...this.acquired.slice(-2), s.p]; if (this.hold !== null && base) out = this.along(base, s.p); this.cursor = out.p; return out; }
    }
    if (wants && base && this.hold !== null) out = this.along(base, raw);
    else if (wants && base && square) { const d = G.sub(raw, base); out.p = Math.abs(d[0]) >= Math.abs(d[1]) ? [raw[0], base[1]] : [base[0], raw[1]]; }
    else if (wants) {
      const guide: [P, P][] = [], turn = rad(this.polarStep); let p = raw;
      if (base && m.polar && G.dist(raw, base) > reach) { const w = G.angle(base, raw), k = Math.round(w / turn) * turn, q = G.polar(base, k, G.dist(base, raw) * Math.cos(w - k)); if (G.dist(q, raw) < reach) { p = q; guide.push([base, q]); } }
      if (m.track && m.osnap) for (const t of this.acquired) { if (G.dist(t, raw) < reach * 2) continue; for (const i of [0, 1] as const) if (Math.abs(raw[i] - t[i]) < reach) {
        // Line up with a point just visited; on an angle too, take the crossing.
        const line: G.Seg = { k: "l", a: t, b: G.add(t, i ? [1, 0] : [0, 1]) };
        const q = guide.length ? G.meet({ k: "l", a: guide[0][0], b: guide[0][1] }, line, true, true)[0] : ([i ? p[0] : t[0], i ? t[1] : p[1]] as P); if (q && G.dist(q, raw) < reach * 2) { p = q; guide.push([t, q]); if (guide[0]) guide[0][1] = q; } } }
      out = { p, guide };
    }
    if (m.snap && !out.guide?.length && (!base || !square) && this.hold === null) out.p = [Math.round(out.p[0] / grid) * grid, Math.round(out.p[1] / grid) * grid];
    this.cursor = out.p;
    return out;
  }
  private along(base: P, p: P): Aim { const u = G.polar([0, 0], this.hold!, 1), q = G.add(base, G.mul(u, G.dot(G.sub(p, base), u))); return { p: q, guide: [[base, q]] }; }
  clearTracks() { this.acquired = []; }
  private snap(p: P, reach: number, base?: P): { p: P; mark: string; from?: P } | null {
    const only = this.once, box: G.Box = [p[0] - reach, p[1] - reach, p[0] + reach, p[1] + reach], hits: { p: P; mark: string; w: number; from?: P; c?: { c: P; r: number } }[] = [], near: Ent[] = [], ends: [P, P][] = [];
    const on = (mark: string) => (only ? only === mark : this.snaps[mark] !== false), say = (q: P | undefined, mark: string, w: number, more?: object) => { if (q && on(mark) && G.dist(q, p) <= reach) hits.push({ p: q, mark, w, ...more }); };
    const far = on("Extension") || on("Parallel"), close: Ent[] = [];
    for (const e of this.doc.ents) { if (!(e.t === "xline" || G.boxHit(this.box(e), box, e.t === "arc" ? e.r : far && (e.t === "line" || e.t === "pline") ? reach * 25 : 0)) || !this.visible(e)) continue; if (e.t === "insert") { say(e.at, "Insert", 1); for (const x of this.inside(e)) if (x.t === "xline" || G.boxHit(this.box(x), box, x.t === "arc" ? x.r : 0)) close.push(x); } else close.push(e); }
    for (const e of close) {
      if (e.t === "point") { say(e.at, "Node", 1); continue; }
      if (e.t === "text") { say(e.at, "Insert", 1); continue; }
      if (e.t === "dim") { say(e.a, "Node", 1.2); say(e.b, "Node", 1.2); continue; }
      if (!G.isCurve(e)) continue;
      const S = G.segs(e), smooth = e.t === "ellipse" || e.t === "spline";
      for (const s of S) if (s.k === "a" && (G.dist(s.c, p) <= reach || Math.abs(G.dist(s.c, p) - s.r) <= reach)) { say(s.c, "Center", 1.2); if (only === "Center" && G.nearSeg(s, p).d <= reach) hits.push({ p: s.c, mark: "Center", w: 1 }); for (let i = 0; i < 4; i++) { const q = G.polar(s.c, (i * Math.PI) / 2, s.r); if (G.nearSeg(s, q).d < 1e-6) say(q, "Quadrant", 1.3); } }
      if (e.t === "ellipse") { say(e.c, "Center", 1.2); for (let i = 0; i < 4; i++) say(G.ellipseAt(e, (i * Math.PI) / 2), "Quadrant", 1.3); }
      if (e.t === "pline" && e.closed && on("Geometric center")) { const c = centroid(G.flatten(e, 0.05)); say(c, "Geometric center", 1.25); }
      const n = G.nearest(e, p);
      if (far && !smooth) for (const s of S) if (s.k === "l") {
        const u = G.unit(G.sub(s.b, s.a)), l = G.dist(s.a, s.b), t = G.dot(G.sub(p, s.a), u), q = G.add(s.a, G.mul(u, t));
        if (t < -reach * 0.5 || t > l + reach * 0.5) { const tip = t < 0 ? s.a : s.b; if (G.dist(tip, q) < reach * 25) { say(q, "Extension", 2.5, { from: tip }); if (G.dist(q, p) <= reach) ends.push([s.a, s.b]); } }
        if (base && Math.min(G.nearSeg(s, p).d, G.dist(p, base)) > reach) { const q = G.add(base, G.mul(u, G.dot(G.sub(p, base), u))); if (G.nearSeg(s, p).d < reach * 25) say(q, "Parallel", 3, { from: base }); }
      }
      if (n.d > reach) continue;
      near.push(e);
      if (e.t !== "xline" && !smooth) for (const s of S) { if (e.t !== "circle") { say(G.segAt(s, 0), "Endpoint", 1); say(G.segAt(s, 1), "Endpoint", 1); say(G.segAt(s, 0.5), "Midpoint", 1.1); } }
      if (smooth && !G.isClosed(e)) { say(G.segAt(S[0], 0), "Endpoint", 1); say(G.segAt(S[S.length - 1], 1), "Endpoint", 1); }
      if (e.t === "spline") e.pts.forEach((q) => say(q, "Node", 1.1));
      // Asked for by name, the nearest end or middle of what was touched will do.
      if (only === "Endpoint" || only === "Midpoint") { const s = S[Math.min(S.length - 1, Math.floor(n.t))], l = only === "Midpoint" ? [G.segAt(s, 0.5)] : [G.segAt(s, 0), G.segAt(s, 1)]; if (e.t !== "xline" && (only === "Midpoint" || e.t !== "circle")) for (const q of l) hits.push({ p: q, mark: only, w: 1 }); }
      if (only === "Tangent") for (const s of S) if (s.k === "a" && G.nearSeg(s, p).d <= reach) hits.push({ p: G.nearSeg(s, p).p, mark: "Tangent", w: 50, c: { c: s.c, r: s.r } });
      if (base) for (const s of S) {
        if (s.k === "l") { const u = G.unit(G.sub(s.b, s.a)), q = G.add(s.a, G.mul(u, G.dot(G.sub(base, s.a), u))); if (!smooth && !G.same(q, base)) { if (only === "Perpendicular") hits.push({ p: q, mark: only, w: 1 }); else if (G.nearSeg(s, q).d < 1e-6) say(q, "Perpendicular", 1.4); } }
        else { const d = G.dist(base, s.c); if (d > 1e-9) say(G.polar(s.c, G.angle(s.c, base), s.r), "Perpendicular", 1.5); if (d > s.r) for (const k of [1, -1]) { const q = G.polar(s.c, G.angle(s.c, base) + k * Math.acos(s.r / d), s.r); if (G.nearSeg(s, q).d < 1e-6) { say(q, "Tangent", 1.35, { c: { c: s.c, r: s.r } }); if (only === "Tangent") hits.push({ p: q, mark: only, w: 1, c: { c: s.c, r: s.r } }); } } }
      }
      say(n.p, "Nearest", 9);
    }
    if (on("Intersection")) for (let i = 0; i < Math.min(near.length, 12); i++) for (let j = i + 1; j < Math.min(near.length, 12); j++) for (const q of G.intersect(near[i], near[j])) if (q[0] >= box[0] && q[0] <= box[2]) say(q, "Intersection", 1.05);
    for (let i = 0; i < Math.min(ends.length, 6); i++) for (let j = i + 1; j < Math.min(ends.length, 6); j++) say(G.meet({ k: "l", a: ends[i][0], b: ends[i][1] }, { k: "l", a: ends[j][0], b: ends[j][1] }, true, true)[0], "Extension", 1.5);
    hits.sort((a, b) => (G.dist(a.p, p) + reach * 0.3) * a.w - (G.dist(b.p, p) + reach * 0.3) * b.w);
    const h = hits[0]; if (h?.mark === "Tangent" && h.c && only === "Tangent") this.pending = h.c;
    return h ? { p: h.p, mark: h.mark, ...(h.from ? { from: h.from } : {}) } : null;
  }
}
export const JUST: G.Just[] = ["L", "C", "R", "TL", "TC", "TR", "ML", "MC", "MR"];
const viewTie = (t?: G.Tie) => (t && /^[vre]\|/.test(t[1]) ? t : undefined);
/** One side of a polyline as a line or arc of its own, for commands that work on those. */
export function loosen(x: Pick): { e: Shape; p: P } { if (x.e.t !== "pline") return x; const S = G.segs(x.e); return { e: G.loose(S[Math.min(S.length - 1, Math.floor(G.nearest(x.e, x.p).t))]), p: x.p }; }
/** The arc that leaves a point in a direction and ends at another. */
export function leaving(a: P, d: P, b: P): Shape | null {
  const c = G.sub(b, a), w = 2 * Math.atan2(G.cross(d, c), G.dot(d, c)); if (Math.abs(w) < 1e-9 || G.len(c) < 1e-9) return null;
  return G.loose(G.segs(pl([a, b], false, [Math.tan(w / 4), 0]))[0]);
}
/** Whether a symbol is, or somewhere holds, another. */
export function holds(blocks: G.Blocks, name: string, other: string): boolean { return name === other || !!blocks[name]?.ents.some((e) => e.t === "insert" && e.name !== name && holds(blocks, e.name, other)); }
/** A new corner after corner k of a polyline or smooth curve. */
function vertex(e: Extract<Shape, { t: "pline" | "spline" }>, k: number, p: P): Shape {
  const pts = [...e.pts.slice(0, k + 1), p, ...e.pts.slice(k + 1)];
  return e.t === "spline" ? { ...e, pts } : { ...e, pts, bulge: pts.map((_, i) => (i <= k ? (i === k ? 0 : (e.bulge[i] ?? 0)) : i === k + 1 ? 0 : (e.bulge[i - 1] ?? 0))) };
}
export function centroid(ring: P[]): P { const A = G.ringArea(ring); if (Math.abs(A) < 1e-9) return ring[0]; let x = 0, y = 0; ring.forEach((a, i) => { const b = ring[(i + 1) % ring.length], c = G.cross(a, b); x += (a[0] + b[0]) * c; y += (a[1] + b[1]) * c; }); return [x / (6 * A), y / (6 * A)]; }
export const NAMES_OF: Record<Shape["t"], string> = { line: "Line", xline: "Construction line", circle: "Circle", arc: "Arc", ellipse: "Ellipse", pline: "Polyline", spline: "Spline", point: "Point", text: "Text", leader: "Leader", dim: "Dimension", hatch: "Hatch", insert: "Symbol", sym: "Mark", table: "Table" };
