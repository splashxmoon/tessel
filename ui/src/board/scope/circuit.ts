/** What a person adds to a circuit to try it: sources, test points and models. They live in Part.fields; src/board/spice.rs says how. */
import type { Design, Net, Part } from "../types";

export type Run = "still" | "time" | "frequency" | "sweep" | "noise";
export type Trouble = { says: string; parts: number[]; nets: string[]; leave: boolean };
export type PartAnswer = { id: number; name: string; watts: number; peak_watts: number; volts?: number; amps?: Record<string, number>; limit?: number; over?: boolean };
export type Answer = {
  problem?: Trouble;
  parts: PartAnswer[]; warnings: Trouble[]; notes: string[]; sources: string[];
  /** Still: one number a net. Over time and swept: a curve. */
  volts?: Record<string, number | number[]>; at?: number[]; amps?: Record<string, number[]>; watts?: Record<string, number[]>;
  gain?: Record<string, number[]>; phase?: Record<string, number[]>; source?: string; unit?: string; swept?: string;
  net?: string; out?: number[]; in?: number[]; total?: number; from?: { id: number; name: string; share: number }[];
};

export const isGround = (n: string) => /^(gnd|0|ground|0v|agnd|dgnd|pgnd|vss|earth|gnda|gndd|gndpwr)$/i.test(n);
export const isSource = (p: Part) => !!p.fields["sim.source"] || p.kind === "sim_source" || /battery/.test(p.kind);

export type Shape = "steady" | "sine" | "pulse" | "points" | "text";
/** One source. `v` are its figures as written, in the order of FIELDS. */
export type Source = { part: number; index: number; kind: "V" | "I" | "R"; plus: string; minus: string; shape: Shape; v: string[]; ac: string };
export const FIELDS: Record<Exclude<Shape, "text">, [name: string, unit: string, or: string][]> = {
  steady: [["Value", "", "5"]],
  sine: [["Middle", "", "0"], ["Height", "", "1"], ["Frequency", "Hz", "1k"], ["Starts at", "s", "0"]],
  pulse: [["Low", "", "0"], ["High", "", "5"], ["Starts at", "s", "0"], ["Rise", "s", "10n"], ["Fall", "s", "10n"], ["Stays high", "s", "500u"], ["Repeats every", "s", "1m"]],
  points: [["Times and values", "", "0 0 1m 5"]],
};
const words = (s: string) => s.replace(/[(),]/g, " ").split(/\s+/).filter(Boolean);

export function readSource(part: number, index: number, text: string): Source | null {
  const [plus, minus, k, ...rest] = words(text), kind = k?.toUpperCase();
  if (kind !== "V" && kind !== "I" && kind !== "R") return null;
  const i = rest.findIndex((w) => /^ac$/i.test(w)), isNumber = (w?: string) => !!w && /^[-+.\d]/.test(w), take = i < 0 ? 0 : isNumber(rest[i + 1]) ? (isNumber(rest[i + 2]) ? 3 : 2) : 1;
  const ac = i < 0 ? "" : rest.slice(i + 1, i + take).join(" ") || "1", w = i < 0 ? rest : [...rest.slice(0, i), ...rest.slice(i + take)];
  const base = { part, index, kind, plus, minus, ac } as const;
  const named = ({ sin: "sine", sine: "sine", pulse: "pulse", pwl: "points" } as Record<string, Shape>)[w[0]?.toLowerCase() ?? ""];
  if (named) { const v = w.slice(1); return v.every(isNumber) ? { ...base, shape: named, v: named === "points" ? [v.join(" ")] : v } : { ...base, shape: "text", v: [w.join(" ")] }; }
  const dc = /^dc$/i.test(w[0] ?? "") ? w.slice(1) : w;
  return dc.length <= 1 && (dc.length === 0 || isNumber(dc[0])) ? { ...base, shape: "steady", v: [dc[0] ?? "0"] } : { ...base, shape: "text", v: [w.join(" ")] };
}
export function writeSource(s: Source): string {
  const v = s.v.map((x) => x.trim().replace(/\s*(V|A|Hz|s|Ω)$/, "") || "0");
  const wave = s.shape === "steady" ? v[0] : s.shape === "text" ? s.v[0] : `${{ sine: "SIN", pulse: "PULSE", points: "PWL" }[s.shape]}(${v.join(" ")})`;
  return `${s.plus} ${s.minus} ${s.kind} ${wave}${s.ac && s.kind !== "R" ? ` AC ${s.ac}` : ""}`;
}
export const sourcesOf = (d: Design): Source[] => d.parts.flatMap((p) => (p.fields["sim.source"] ?? "").split(";").map((t) => t.trim()).filter(Boolean).flatMap((t, i) => readSource(p.id, i, t) ?? []));

const netOf = (d: Design, part: number, pin: string) => d.nets.find((n) => n.pins.some((q) => q.part === part && q.pin === pin))?.name ?? "";
export const netsOf = (d: Design, s: Source): [string, string] => [netOf(d, s.part, s.plus), netOf(d, s.part, s.minus)];
/** "5 V", "1 V at 1 kHz": what it does, in short. */
export function saySource(s: Source): string {
  const u = { V: "V", I: "A", R: "Ω" }[s.kind], join = (v: string, unit: string) => (/[a-zµ]$/i.test(v) ? `${v}${unit}` : `${v} ${unit}`);
  switch (s.shape) {
    case "steady": return join(s.v[0], u);
    case "sine": return `${join(s.v[1] ?? "0", u)} sine at ${join(s.v[2] ?? "0", "Hz")}`;
    case "pulse": return `${s.v[0]} to ${join(s.v[1] ?? "0", u)} pulse`;
    case "points": return "Points over time";
    case "text": return s.v[0];
  }
}

const withField = (p: Part, k: string, v: string | null): Part => { const { [k]: _, ...fields } = p.fields; return { ...p, fields: v === null ? fields : { ...fields, [k]: v } }; };
export const setField = (d: Design, ids: number[], k: string, v: string | null): Design => ({ ...d, parts: d.parts.map((p) => (ids.includes(p.id) ? withField(p, k, v) : p)) });

/** Adds a source between two nets, or changes the one there is. */
export function putSource(d: Design, s: Omit<Source, "part"> & { part: number | null }, plus: string, minus: string): Design {
  if (s.part !== null) {
    const p = d.parts.find((x) => x.id === s.part)!, all = (p.fields["sim.source"] ?? "").split(";").map((t) => t.trim()).filter(Boolean);
    let next = d;
    if (p.kind === "sim_source") next = { ...d, nets: join(join(d.nets, p.id, "1", plus), p.id, "2", minus) };
    all[s.index] = writeSource({ ...s, part: p.id });
    return setField(next, [p.id], "sim.source", all.join("; "));
  }
  const id = Math.max(0, ...d.parts.map((p) => p.id)) + 1, letter = { V: "V", I: "I", R: "RL" }[s.kind];
  let n = 1; while (d.parts.some((p) => p.name === `${letter}${n}`)) n++;
  const part: Part = { id, name: `${letter}${n}`, kind: "sim_source", value: "", footprint: "", fields: { "sim.source": writeSource({ ...s, part: id, plus: "1", minus: "2" }) }, skip: true, symbol: null, place: null };
  return { ...d, parts: [...d.parts, part], nets: join(join(d.nets, id, "1", plus), id, "2", minus) };
}
function join(nets: Net[], part: number, pin: string, to: string): Net[] {
  return nets.map((n) => {
    const has = n.pins.some((q) => q.part === part && q.pin === pin);
    if (n.name === to) return has ? n : { ...n, pins: [...n.pins, { part, pin }] };
    return has ? { ...n, pins: n.pins.filter((q) => q.part !== part || q.pin !== pin) } : n;
  });
}
export function dropSource(d: Design, s: Source): Design {
  const p = d.parts.find((x) => x.id === s.part)!;
  if (p.kind === "sim_source") return { ...d, parts: d.parts.filter((x) => x.id !== p.id), nets: d.nets.map((n) => (n.pins.some((q) => q.part === p.id) ? { ...n, pins: n.pins.filter((q) => q.part !== p.id) } : n)) };
  const left = (p.fields["sim.source"] ?? "").split(";").map((t) => t.trim()).filter(Boolean).filter((_, i) => i !== s.index);
  return setField(d, [p.id], "sim.source", left.length ? left.join("; ") : null);
}

/** A curve to show: the volts of a net, or the amps or watts of a part. */
export type Key = `v:${string}` | `a:${number}` | `w:${number}`;
/** Test points, kept in "sim.show": pin numbers for the nets there, "amps" and "watts" for the part. */
export function shownOf(d: Design): Key[] {
  const out: Key[] = [];
  for (const p of d.parts) for (const w of words(p.fields["sim.show"] ?? "")) {
    if (w === "amps") out.push(`a:${p.id}`);
    else if (w === "watts") out.push(`w:${p.id}`);
    else { const n = netOf(d, p.id, w); if (n && !out.includes(`v:${n}`)) out.push(`v:${n}`); }
  }
  return out;
}
export function toggle(d: Design, k: Key): Design {
  const on = shownOf(d).includes(k), edit = (p: Part, f: (l: string[]) => string[]) => { const l = f(words(p.fields["sim.show"] ?? "")); return withField(p, "sim.show", l.length ? l.join(" ") : null); };
  if (!k.startsWith("v:")) {
    const id = +k.slice(2), w = k[0] === "a" ? "amps" : "watts";
    return { ...d, parts: d.parts.map((p) => (p.id === id ? edit(p, (l) => (on ? l.filter((x) => x !== w) : [...l, w])) : p)) };
  }
  const net = d.nets.find((n) => n.name === k.slice(2));
  if (!net?.pins.length) return d;
  if (!on) return { ...d, parts: d.parts.map((p) => (p.id === net.pins[0].part ? edit(p, (l) => [...l, net.pins[0].pin]) : p)) };
  return { ...d, parts: d.parts.map((p) => { const pins = net.pins.filter((q) => q.part === p.id).map((q) => q.pin); return pins.length && p.fields["sim.show"] ? edit(p, (l) => l.filter((x) => !pins.includes(x))) : p; }) };
}
export function nameOf(d: Design, k: Key): string {
  if (k.startsWith("v:")) return k.slice(2);
  const n = d.parts.find((p) => p.id === +k.slice(2))?.name ?? "?";
  return k[0] === "a" ? `Amps in ${n}` : `Watts in ${n}`;
}

/** What the answer rests on, so that moving a part on the board does not make it old. */
export const essence = (d: Design) => JSON.stringify([d.parts.map(({ id, kind, value, footprint, fields }) => { const { "sim.show": _, ...f } = fields; return [id, kind, value, footprint, f]; }), d.nets.map((n) => [n.name, n.pins])]);
