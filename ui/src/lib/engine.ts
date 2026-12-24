/** What the Engine panel reads, as agreed with the jet engine module. */
export type Value = { value: number; unit: string; from: "measured" | "given" | "assumed" };
export type Point = { altitude_m: number; mach: number; /** 0 to 1 */ throttle: number };
export type Station = { name: string; total_kpa: number; total_k: number; speed_m_s: number; kg_s: number };
export type Row = { name: string; kind: string; loading: number; flow: number; diffusion: number; tip_mach: number; efficiency: number };
export type EngineReport = {
  thrust_n: number; fuel_kg_s: number | null; sfc_kg_n_h: number | null; shaft_power_w: number | null; rpm: number;
  thermal_efficiency: number; propulsive_efficiency: number; stations: Station[]; rows: Row[]; surge_margin: number | null;
  warnings: string[]; assumed: string[]; notes: string[]; withheld: string[];
};
/** One point of the operating line; Rust writes a Result this way. */
export type LinePoint = { Ok: EngineReport } | { Err: string };
export type EngineState = { running: boolean; error: string | null; engine: unknown; at: Point; report: EngineReport | null; line: { points: Point[]; reports: LinePoint[] } | null };

const isValue = (v: unknown): v is Value => !!v && typeof v === "object" && typeof (v as Value).value === "number" && typeof (v as Value).unit === "string" && ["measured", "given", "assumed"].includes((v as Value).from);
const words = (key: string) => key.replace(/_(mm2|mm|deg|k|kpa|pa|rpm|kg_s|m_s|w|n)$/, "").replaceAll("_", " ");
/** Every input the engine was read with, wherever it sits, named by where it was found. */
export function inputs(engine: unknown, path = ""): (Value & { name: string })[] {
  if (isValue(engine)) return [{ ...engine, name: path }];
  if (Array.isArray(engine)) return engine.flatMap((v, i) => inputs(v, `${(v as { name?: unknown })?.name && typeof (v as { name: unknown }).name === "string" ? (v as { name: string }).name : `${path} ${i + 1}`}`.trim()));
  if (engine && typeof engine === "object") return Object.entries(engine).flatMap(([k, v]) => inputs(v, path ? `${path}, ${words(k)}` : words(k)));
  return [];
}
/** How near the compressor is to stalling, in words. The margin is a share: 0.15 is 15%. */
export function surgeWords(m: number): { level: "bad" | "warn" | "good"; about: string } {
  if (m <= 0) return { level: "bad", about: "The compressor stalls here: the air would break away from its blades and burst back out of the front." };
  if (m < 0.1) return { level: "warn", about: "Close to stalling. A gust or a quick push of the throttle could tip it over." };
  return { level: "good", about: "How much further the compressor could be pushed before its air breaks away." };
}
/** The operating line as chart points, leaving out what could not run or was held back. */
export function lineOf(l: EngineState["line"], held: (w: string[]) => boolean): { points: [number, number][]; lost: string[] } {
  const points: [number, number][] = [], lost: string[] = [];
  l?.reports.forEach((r, i) => {
    const x = l.points[i].throttle * 100;
    if ("Err" in r) lost.push(`${Math.round(x)}% throttle: ${r.Err}`);
    else if (!held(r.Ok.withheld)) points.push([x, r.Ok.thrust_n]);
  });
  return { points, lost };
}
