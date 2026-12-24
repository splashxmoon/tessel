/** What the Engine panel reads, as agreed with the jet engine module. */
export type Origin = "measured" | "given" | "assumed";
/** An input in use: what it is in words, and where it came from. */
export type Input = { name: string; value: number; unit: string; from: Origin; what: string };
export type Point = { altitude_m: number; mach: number; /** 0 to 1 */ throttle: number };
export type Station = { name: string; total_kpa: number; total_k: number; speed_m_s: number; kg_s: number; /** What the speed rests on. */ speed_from: Origin };
export type Row = { name: string; kind: string; loading: number; flow: number; diffusion: number | null; tip_mach: number; efficiency: number; warnings: string[] };
export type EngineReport = {
  thrust_n: number; fuel_kg_s: number | null; sfc_kg_n_h: number | null; shaft_power_w: number | null; electric_power_w: number | null; rpm: number | null;
  thermal_efficiency: number; propulsive_efficiency: number; stations: Station[]; rows: Row[]; /** Percent. */ surge_margin: number | null;
  warnings: string[]; inputs: Input[]; notes: string[]; withheld: string[];
};
/** One point of the operating line; Rust writes a Result this way. */
export type LinePoint = { Ok: EngineReport } | { Err: string };
export type EngineState = { running: boolean; error: string | null; at: Point; report: EngineReport | null; line: { points: Point[]; reports: LinePoint[] } | null };

/** How near the compressor is to stalling, in words. The margin is in percent. */
export function surgeWords(m: number): { level: "bad" | "warn" | "good"; about: string } {
  if (m <= 0) return { level: "bad", about: "The compressor stalls here: the air would break away from its blades and burst back out of the front." };
  if (m < 10) return { level: "warn", about: "Close to stalling. A gust or a quick push of the throttle could tip it over." };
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
