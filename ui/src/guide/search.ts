/** Search over everything the app can do: by plain words, by the names other CAD programs use, and by what was used lately. */

export type Findable = {
  label: string; group: string; about?: string; words?: string;
  /** Cannot be used now. */
  off?: boolean;
};
export type Other = "Fusion" | "SolidWorks" | "Onshape" | "AutoCAD";

/**
 * What the same thing is called elsewhere, by its id or its name here. F, S, O and A are the four programs.
 * Written from the menus of each program; a name shared by several is given to each.
 */
const NAMES: Record<string, [string, string][]> = {
  SKETCH: [["FSO", "create sketch"], ["O", "new sketch"], ["FSO", "extrude"], ["S", "extruded boss/base"], ["S", "boss extrude"], ["S", "extruded cut"], ["S", "cut extrude"], ["FSO", "revolve"], ["S", "revolved boss/base"], ["S", "revolved cut"], ["A", "extrude"], ["A", "revolve"], ["A", "polyline"], ["F", "sketch palette"], ["S", "smart dimension"], ["F", "sketch dimension"], ["S", "add relation"], ["FO", "sketch constraint"], ["S", "convert entities"], ["O", "use project"], ["F", "project"]],
  BOX: [["FA", "box"], ["A", "polysolid"]], TORUS: [["FA", "torus"]], SPRING: [["F", "coil"], ["SOA", "helix"], ["S", "helix and spiral"]], TEXT: [["SFO", "sketch text"], ["A", "mtext"], ["F", "emboss"], ["S", "wrap"]],
  PRESSPULL: [["FA", "press pull"], ["F", "offset face"], ["S", "move face"], ["O", "move face"], ["SO", "thicken"], ["A", "presspull"]],
  FILLET: [["FSOA", "fillet"], ["S", "filletxpert"], ["A", "filletedge"]], CHAMFER: [["FSOA", "chamfer"], ["A", "chamferedge"]],
  HOLE: [["FO", "hole"], ["S", "hole wizard"], ["S", "simple hole"], ["S", "advanced hole"]], SHELL: [["FSO", "shell"], ["A", "solidedit"]],
  MOVEFACE: [["SO", "move face"], ["F", "move face"], ["F", "offset face"], ["O", "replace face"]], DRAFT: [["FSO", "draft"], ["A", "taper faces"]], RIB: [["FSO", "rib"], ["F", "web"]],
  PLANE: [["F", "offset plane"], ["F", "midplane"], ["F", "construct"], ["S", "reference geometry"], ["O", "plane"], ["A", "ucs"]], AXIS: [["F", "axis through cylinder"], ["S", "axis"], ["O", "mate connector"]],
  SLICE: [["F", "split body"], ["S", "split"], ["SO", "split part"], ["A", "slice"]],
  UNION: [["FS", "combine"], ["O", "boolean union"], ["A", "union"], ["S", "add bodies"]], SUBTRACT: [["FS", "combine cut"], ["O", "boolean subtract"], ["A", "subtract"], ["S", "cavity"]], INTERSECT: [["F", "combine intersect"], ["S", "common"], ["O", "boolean intersect"], ["A", "intersect"], ["A", "interfere"]],
  MATE: [["F", "joint"], ["F", "as-built joint"], ["F", "align"], ["S", "smart mates"], ["O", "fastened mate"], ["O", "planar mate"], ["O", "mate"], ["S", "coincident mate"], ["S", "concentric mate"], ["A", "3dalign"]],
  MOVE: [["F", "move/copy"], ["S", "move/copy body"], ["O", "transform"], ["A", "3dmove"]], ROTATE: [["F", "move/copy"], ["S", "rotate component"], ["O", "transform"], ["A", "3drotate"], ["A", "rotate"]], SCALE: [["FSA", "scale"], ["O", "transform"]],
  COPY: [["F", "copy paste bodies"], ["S", "copy with mates"], ["O", "copy part"], ["O", "duplicate"]], MIRROR: [["FSO", "mirror"], ["A", "mirror3d"]],
  ARRAY: [["F", "rectangular pattern"], ["SO", "linear pattern"], ["A", "arrayrect"], ["FSOA", "array"]], ARRAYPOLAR: [["FSO", "circular pattern"], ["A", "arraypolar"], ["A", "polar array"]], ARRAYPATH: [["F", "pattern on path"], ["S", "curve driven pattern"], ["O", "curve pattern"], ["A", "arraypath"]],
  ALIGN: [["FA", "align"]], DISTRIBUTE: [["A", "distribute"]], DROP: [["F", "ground to parent"]],
  "Measure": [["FSO", "measure"], ["F", "inspect"], ["S", "evaluate"], ["A", "dist"], ["A", "measuregeom"]], "Look inside": [["F", "section analysis"], ["SO", "section view"], ["A", "sectionplane"], ["A", "clip"]],
  "Check clearance": [["F", "interference"], ["S", "interference detection"], ["S", "clearance verification"], ["O", "interference detection"], ["A", "interfere"]],
  "Pull the parts apart": [["FO", "exploded view"], ["S", "exploded view"], ["A", "explode"]], "Configurations": [["F", "configured design"], ["S", "design table"], ["SO", "configurations"], ["F", "change parameters"], ["F", "user parameters"], ["S", "equations"], ["S", "global variables"], ["O", "variable table"], ["A", "parameters manager"]],
  "Insert a model": [["F", "insert derive"], ["F", "insert into current design"], ["S", "insert components"], ["O", "insert parts and assemblies"], ["O", "derived"], ["A", "insert block"], ["A", "xref"]],
  "Check the stress": [["F", "static stress"], ["S", "simulationxpress"], ["S", "static study"], ["O", "simulation"], ["FS", "fea"], ["FS", "factor of safety"]], "Work out the heat": [["F", "thermal study"], ["S", "thermal study"]], "Find how it shakes": [["F", "modal frequencies"], ["S", "frequency study"]], "Check if it folds": [["FS", "buckling study"]],
  "Run the wind tunnel": [["S", "flow simulation"], ["S", "floxpress"]], "Run the movement": [["F", "motion study"], ["S", "motion study"], ["F", "motion link"], ["F", "drive joints"], ["O", "animate"]],
  "Slice for printing": [["F", "additive"], ["S", "print3d"], ["A", "3dprint"], ["F", "3d print"]], "Can a shop make it?": [["F", "sheet metal rules"], ["S", "dfmxpress"], ["F", "manufacture"], ["S", "costing"]],
  "Colour by: draft for a mould": [["F", "draft analysis"], ["SO", "draft analysis"]], "Colour by: wall thickness": [["S", "thickness analysis"], ["O", "thickness analysis"], ["F", "component thickness"]], "Colour by: curvature": [["F", "curvature map analysis"], ["S", "curvature"], ["O", "curvature visualization"], ["F", "zebra analysis"], ["S", "zebra stripes"]],
  "Versions": [["F", "version history"], ["O", "versions and history"], ["F", "timeline"], ["S", "featuremanager"], ["S", "rollback bar"]], "Script": [["F", "scripts and add-ins"], ["S", "macro"], ["O", "featurescript"], ["A", "autolisp"]],
  "Draft": [["FSO", "drawing"], ["S", "make drawing from part"], ["O", "create drawing"], ["A", "model space"], ["A", "layout"]], "Export STEP": [["F", "export"], ["S", "save as step"], ["O", "export"], ["A", "stepout"]], "Export STL": [["F", "save as mesh"], ["A", "stlout"]],
  "Open STEP, STL or 3MF": [["F", "upload"], ["F", "insert mesh"], ["S", "3d interconnect"], ["O", "import"], ["A", "import"]], "Open a DXF drawing": [["F", "insert dxf"], ["S", "dxf/dwg import"], ["A", "open"]],
  "Save this view": [["F", "named views"], ["SO", "named view"], ["S", "view orientation"], ["A", "view manager"]], "Show only the model": [["S", "full screen"], ["A", "cleanscreen"]], "Turn perspective off": [["F", "orthographic"], ["A", "parallel projection"]], "Turn perspective on": [["FSO", "perspective"]],
  "Keyboard shortcuts": [["S", "customize keyboard"], ["FO", "preferences"], ["A", "cui"], ["A", "options"], ["S", "mouse gestures"]], "Search everything": [["F", "design shortcuts"], ["S", "command search"], ["O", "search tools"]],
};
const WHO: Record<string, Other> = { F: "Fusion", S: "SolidWorks", O: "Onshape", A: "AutoCAD" };
const other = (a: Findable) => NAMES[a.about ?? ""] ?? NAMES[a.label] ?? NAMES[a.label.toUpperCase()] ?? [];
export const known = Object.keys(NAMES);

const plain = (s: string) => s.toLowerCase().replace(/[-/&]/g, " ").replace(/\bcolor/g, "colour").replace(/\s+/g, " ").trim();
/** Words that say nothing about which one is meant. */
const IDLE = new Set("a an the to of my it is do how can i in on with for please this that make want".split(" "));
/** One letter wrong, missing, extra or swapped. */
function near(a: string, b: string): boolean {
  if (Math.abs(a.length - b.length) > 1) return false;
  let i = 0;
  while (i < a.length && a[i] === b[i]) i++;
  const x = a.slice(i), y = b.slice(i);
  return x.slice(1) === y.slice(1) || x.slice(1) === y || x === y.slice(1) || (x[0] === y[1] && x[1] === y[0] && x.slice(2) === y.slice(2));
}
/** How well one word fits one text: 0 not at all, 4 as its start. */
const fits = (w: string, t: string): number => (t.startsWith(w) ? 4 : t.includes(` ${w}`) ? 3 : w.length > 2 && t.includes(w) ? 2 : 0);

export type Hit<T> = { a: T; /** The name it was found by, when that is another program's. */ as: string | null };
export type Used = Record<string, { n: number; at: number }>;
/** How much a thing was used, fading by half each week. */
export const warmth = (u: Used[string] | undefined, now: number) => (u ? Math.min(3, Math.log2(1 + u.n)) * 0.5 ** ((now - u.at) / 6.048e8) : 0);
export const used = (all: Used, label: string, now: number): Used => {
  const next = { ...all, [label]: { n: (all[label]?.n ?? 0) + 1, at: now } };
  // Sixty are plenty; the longest unused go.
  return Object.fromEntries(Object.entries(next).sort((a, b) => b[1].at - a[1].at).slice(0, 60));
};

/** What fits the words, the best first. With no words: what can be done now, lately used on top. */
export function search<T extends Findable>(q: string, all: T[], use: Used = {}, now = Date.now()): Hit<T>[] {
  const whole = plain(q), every = whole.split(" ").filter(Boolean), some = every.filter((w) => !IDLE.has(w)), words = some.length ? some : every;
  if (!words.length) {
    const on = all.filter((a) => !a.off), late = on.filter((a) => use[a.label]).sort((a, b) => use[b.label].at - use[a.label].at).slice(0, 5);
    return [...late, ...on.filter((a) => !late.includes(a))].map((a) => ({ a, as: null }));
  }
  const rate = (loose: boolean) => all.map((a, i) => {
    const label = plain(a.label), rest = plain(`${a.group} ${a.about ?? ""} ${a.words ?? ""}`);
    let s = 0;
    for (const w of words) {
      const k = Math.max(fits(w, label) * 2, fits(w, rest), loose && w.length > 3 && `${label} ${rest}`.split(" ").some((x) => near(w, x)) ? 1 : 0);
      if (!k) { s = 0; break; }
      s += k;
    }
    s = (s / words.length) + (s && label === whole ? 8 : 0);
    // Every word in one name of another program: worth as much as our own.
    let as: string | null = null;
    for (const [who, name] of other(a)) {
      const n = plain(name);
      if (label.includes(n)) continue;
      const k = words.map((w) => fits(w, n) || (loose && w.length > 3 && n.split(" ").some((x) => near(w, x)) ? 1 : 0));
      if (k.some((x) => !x)) continue;
      const t = (k.reduce((x, y) => x + y, 0) / k.length) * 1.7 + (n === whole ? 6 : 0);
      if (t > s) { s = t; as = `${name} in ${[...who].map((c) => WHO[c]).join(", ").replace(/, ([^,]*)$/, " and $1")}`; }
    }
    return { a, i, as, s: s && s + warmth(use[a.label], now) - (a.off ? 1.5 : 0) };
  }).filter((h) => h.s > 0);
  const hits = rate(false);
  // Only when nothing fits as typed is a slip of the finger allowed for.
  return (hits.length ? hits : rate(true)).sort((x, y) => y.s - x.s || x.i - y.i).slice(0, 40).map(({ a, as }) => ({ a, as }));
}
