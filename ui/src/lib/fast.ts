/** Fast air: what is asked of it, and what comes back. No drawing here, so it runs under the tests. */

/** The speed of sound in air at 15 °C, m/s. */
export const SOUND = 340.3;
/** Pressures in bar and temperatures in °C, as a person says them. */
export type FastSetup = { way: "past" | "through"; direction: string; part: string; speed: number; bar: number; warm: number; outside: number; friction: boolean; cells: number };
export const FAST: FastSetup = { way: "through", direction: "+z", part: "", speed: 510, bar: 3, warm: 15, outside: 1, friction: false, cells: 64 };
export type FastReport = {
  converged: boolean; mach: number; mach_max: number; drag_n: number; cd: number; lift_n: number; side_n: number;
  exit_mach: number; exit_velocity_m_s: number; exit_pressure_pa: number; exit_temperature_k: number; mass_out_kg_s: number; total_pressure_loss: number; thrust_n: number;
  stations: { at_mm: number; mach: number; pressure_pa: number }[]; seconds: number; notes: string[]; withheld: string[];
};
/** `speed` is what the view's speeds are measured by: the wind, or the stream as it leaves. */
export type FastAnswer = { way: FastSetup["way"]; direction: string; speed: number; friction: boolean; stream_only: string; report: FastReport };

export const fastAsk = (s: FastSetup) => ({
  way: s.way, direction: s.direction, friction: s.friction, cells: s.cells,
  ...(s.way === "past" ? { speed: s.speed } : { part: s.part, inlet_pressure_pa: Math.round(s.bar * 1e5), inlet_temperature_k: s.warm + 273.15, pressure_pa: Math.round(s.outside * 1e5) }),
});
/** What keeps it from running, or null. */
export const fastLacks = (s: FastSetup) => (s.way === "through" && s.bar <= s.outside ? "The pressure before it must be higher than outside, or nothing goes through." : null);
