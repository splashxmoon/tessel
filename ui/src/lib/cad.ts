/** Files of other programs: what the core tells of one, and the script that brings it in. */
import type { ModelInfo } from "./api";

type V3 = [number, number, number];
export type CadPart = { name: string; within: string[]; color: V3 | null; min: V3; max: V3; /** A closed solid, which can be modelled with. */ usable: boolean; faults: string[]; /** With true curves. */ exact: boolean };
export type Cad = { name: string; format: string; unit: string; /** Whether the file says its unit. */ stated: boolean; parts: CadPart[]; notes: string[] };

export const isCad = (name: string) => /\.(step|stp|stl|3mf|obj|ply|off|amf|glb|gltf|svg)$/i.test(name);
/** Shapes in files Tessel has no sound way to open. The core says what each is and what to do. */
export const isForeign = (name: string) => /\.(igs|iges|sldprt|sldasm|ipt|iam|prt|asm|par|catpart|catproduct|f3d|f3z|x_t|x_b|xmt_txt|sat|sab|jt|3dm|skp|fcstd|blend|fbx|dae|usdz?|max|ma|mb|3ds|wrl|dwg|gcode|bgcode|zip|7z|rar|gz)$/i.test(name);
/** Tessel's own: a project, or a script alone. */
export const isModel = (name: string) => /\.(tessel|rhai)$/i.test(name);
/** The name of a file, on any computer. */
export const fileName = (path: string) => path.split(/[/\\]/).pop() ?? path;
export const UNITS = [["1", "Millimetres"], ["10", "Centimetres"], ["1000", "Metres"], ["25.4", "Inches"], ["304.8", "Feet"], ["0.001", "Microns"]] as const;

/** `k` is what the numbers of a file that says no unit are multiplied by. */
export function size(parts: CadPart[], k: number): V3 {
  return [0, 1, 2].map((i) => (Math.max(...parts.map((p) => p.max[i])) - Math.min(...parts.map((p) => p.min[i]))) * k) as V3;
}
/** To a tenth: round parts are measured on their facets, which fall a little short of the curve. */
export const told = (s: V3) => `${s.map((v) => (v >= 100 ? Math.round(v) : v >= 1 ? +v.toFixed(1) : +v.toPrecision(2))).join(" × ")} mm`;

const quote = (s: string) => JSON.stringify(s);
const hex = (c: V3) => `#${c.map((v) => v.toString(16).padStart(2, "0")).join("")}`;

/** `kept` is the name scripts know the file by. Parts that are no closed solids are left out. */
export function script(cad: Cad, kept: string, k: number): string {
  const one = cad.parts.length === 1, scale = k === 1 ? "" : `.scale(${k})`;
  const lines = cad.parts.filter((p) => p.usable).map((p) => `part(${quote(p.name)}, import_part(${quote(kept)}${one ? "" : `, ${quote(p.name)}`})${scale}${p.color ? `, ${quote(hex(p.color))}` : ""});`);
  return `// From ${cad.name}. A copy of it is kept with this model.\n${lines.join("\n")}\n`;
}

/** A flat picture made solid: how wide it gets, for a file that does not say, and how thick. */
export function flat(cad: Cad, kept: string, width: number | null, thick: number): string {
  const n = (v: number) => String(+v.toFixed(4));
  return `// From ${cad.name}. A copy of it is kept with this model.\n${width === null ? "" : `let width = param("width", ${n(width)}, ${n(width / 10)}, ${n(width * 10)});\n`}let thickness = param("thickness", ${n(thick)}, ${n(thick / 10)}, ${n(thick * 10)});\npart(${quote(cad.parts[0].name)}, import_sketch(${quote(kept)}${width === null ? "" : ", width"}).extrude(thickness));\n`;
}

const names = (l: string[]) => (l.length > 3 ? `${l.slice(0, 3).join(", ")} and ${l.length - 3} more` : l.join(", "));
/** How a STEP file of this model comes out: in short, and by part. */
export function curves(model: Pick<ModelInfo, "parts"> | null): { short: string; full: string } {
  const all = model?.parts ?? [], yes = all.filter((p) => p.exact).map((p) => p.name), no = all.filter((p) => !p.exact).map((p) => p.name);
  if (!yes.length) return { short: "curved surfaces become flat facets", full: "Curved surfaces are flat facets in it." };
  if (!no.length) return { short: "with true curves", full: "It is exact, with true curves." };
  return { short: `true curves in ${yes.length} of ${all.length} parts, flat facets in the rest`, full: `Exact, with true curves: ${names(yes)}. In flat facets: ${names(no)}.` };
}
