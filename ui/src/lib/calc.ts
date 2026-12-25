/** The quick sums as the core tells them: what is asked, what is filled in, and how it is said. No drawing here. */
export type Value = number | string | null;
export type Field = { key: string; label: string; unit: string; hint: string; when: [string, string[]] | null } & (
  | { kind: "number"; start: number; min: number; max: number }
  | { kind: "maybe"; min: number; max: number }
  | { kind: "choice"; start: string; of: [string, string][] }
  | { kind: "material"; start: string });
export type Sum = { id: string; title: string; about: string; fields: Field[]; formulas: string[]; sources: string[] };
export type Out = { key: string; label: string; unit: string; value: number | null; why: string; level: "good" | "warn" | "bad" | "" };
export type Answer = { out: Out[]; notes: string[] };
export type Filled = { values: Record<string, { value: number | string; from: string }>; notes: string[] };
export type Values = Record<string, Value>;

/** What the person typed, else what the model says, else what it starts with. */
export const value = (f: Field, own: Values, read: Filled | null): Value => (f.key in own ? own[f.key] : read?.values[f.key]?.value ?? (f.kind === "maybe" ? null : f.start));
/** Every value for the sum. A field that is out of the question is left out, and so is one left empty. */
export function given(s: Sum, own: Values, read: Filled | null): Record<string, number | string> {
  const out: Record<string, number | string> = {};
  for (const f of s.fields) { const v = value(f, own, read); if (asked(f, s, own, read) && v !== null) out[f.key] = v; }
  return out;
}
/** Whether it is shown, by what is chosen elsewhere. */
export function asked(f: Field, s: Sum, own: Values, read: Filled | null): boolean {
  if (!f.when) return true;
  const other = s.fields.find((o) => o.key === f.when![0]);
  return !!other && f.when[1].includes(String(value(other, own, read)));
}
/** The first number a person has to give before there is an answer. */
export const empty = (s: Sum, own: Values, read: Filled | null) => s.fields.find((f) => f.kind !== "maybe" && asked(f, s, own, read) && value(f, own, read) === null);

const IN = 25.4;
export type Shown = { value: number; unit: string };
/** Lengths follow the person's unit; everything else stays as the books have it. */
export const shown = (v: number, unit: string, inches: boolean): Shown => (inches && unit === "mm" ? { value: v / IN, unit: "in" } : { value: v, unit });
export const back = (v: number, unit: string, inches: boolean) => (inches && unit === "mm" ? +(v * IN).toFixed(6) : v);
/** Four figures at least: a sum is as exact as what goes in. */
export function say(v: number): string {
  const a = Math.abs(v);
  if (a && (a >= 1e7 || a < 1e-4)) return v.toExponential(2).replace("-", "−").replace("e+", "e").replace(/^(−?[\d.]+)e(.*)$/, "$1 × 10^$2");
  return v.toLocaleString("en", { maximumFractionDigits: a >= 1000 ? 0 : a >= 100 ? 1 : a >= 1 ? 2 : 4 }).replace("-", "−");
}
/** The same sum for a script. */
export function line(s: Sum, own: Values, read: Filled | null): string {
  const v = Object.entries(given(s, own, read)).map(([k, x]) => `${k}: ${typeof x === "string" ? JSON.stringify(x) : Number.isInteger(x) ? `${x}.0` : x}`);
  return `let ${s.id} = calc("${s.id}", #{ ${v.join(", ")} });`;
}
