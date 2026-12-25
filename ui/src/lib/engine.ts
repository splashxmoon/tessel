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
/** What the core sends: the figures, the line over the throttle, and what must be said beside them. */
export type EngineAnswer = {
  at: Point; report: EngineReport; line: { points: Point[]; reports: LinePoint[] }; kind: string; technology: string;
  /** Away from the point it was designed for. */
  away: boolean;
  /** How it did against real engines: fuel, away from the design point, and that it is an estimate. */
  limits: string[];
  /** Every input that can be given. */
  takes: Take[];
};
export type Take = { name: string; unit: string; lo: number; hi: number; what: string };
export type EngineState = { running: boolean; error: string | null } & ({ report: null } | EngineAnswer);
/** What is asked of it beside where it runs. */
export type EngineSetup = { axis: string; technology: string; inputs: Record<string, number> };
export const AXES: Record<string, [number, number, number] | undefined> = { "": undefined, x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1] };
export const engineAsk = (at: Point, s: EngineSetup) => ({ ...at, inputs: s.inputs, ...(AXES[s.axis] ? { axis: AXES[s.axis] } : {}), ...(s.technology ? { technology: s.technology } : {}) });
/** An input in words: its own, or its name when it has none. */
export const inputName = (v: { name: string; what: string }) => { const w = v.what || v.name.replaceAll("_", " "); return w[0].toUpperCase() + w.slice(1); };

/** How near the compressor is to stalling, in words. The margin is in percent. */
export function surgeWords(m: number): { level: "bad" | "warn" | "good"; about: string } {
  if (m <= 0) return { level: "bad", about: "The compressor stalls here: the air would break away from its blades and burst back out of the front." };
  if (m < 10) return { level: "warn", about: "Close to stalling. A gust or a quick push of the throttle could tip it over." };
  return { level: "good", about: "How much further the compressor could be pushed before its air breaks away." };
}
/** The operating line as chart points, leaving out what could not run or was held back. */
export function lineOf(l: EngineAnswer["line"] | null, held: (w: string[]) => boolean): { points: [number, number][]; lost: string[] } {
  const points: [number, number][] = [], lost: string[] = [];
  l?.reports.forEach((r, i) => {
    const x = l.points[i].throttle * 100;
    if ("Err" in r) lost.push(`${Math.round(x)}% throttle: ${r.Err}`);
    else if (!held(r.Ok.withheld)) points.push([x, r.Ok.thrust_n]);
  });
  return { points, lost };
}
