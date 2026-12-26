import type { Design, Part } from "../types";

export const degrees = (t: number) => `${Math.round(t)} °C`;
export const watts = (w: number) => (w < 1 ? `${+(w * 1000).toFixed(w < 0.01 ? 1 : 0)} mW` : `${+w.toFixed(2)} W`);

/** The watts written in a part's fields, as the core reads them: "0.25 W", "250 mW", "1/4 W". */
export function heatOf(p: Pick<Part, "fields">): number | null {
  const m = /^\s*([\d.,]+)(?:\/([\d.]+))?\s*([mµuk]?)/.exec(p.fields.heat ?? "");
  if (!m) return null;
  const v = (Number(m[1].replace(",", ".")) / Number(m[2] ?? 1)) * ({ m: 1e-3, µ: 1e-6, u: 1e-6, k: 1e3 }[m[3]] ?? 1);
  return Number.isFinite(v) ? +v.toPrecision(12) : null;
}
/** The design with a part's heat written down, or taken away. Everything else is kept as it is. */
export function withHeat(d: Design, id: number, w: number | null): Design {
  return { ...d, parts: d.parts.map((p) => {
    if (p.id !== id) return p;
    const { heat: _, ...fields } = p.fields;
    return { ...p, fields: w === null ? fields : { ...fields, heat: `${w} W` } };
  }) };
}
