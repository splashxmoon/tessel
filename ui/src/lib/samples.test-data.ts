/** Made-up results in the agreed shapes, for the tests alone. Nothing the app loads may import this. */
import type { MotionState, Pose, Spinner, Spun } from "./motion";
import type { FastAnswer } from "./fast";
import type { EngineAnswer, EngineReport, EngineState } from "./engine";

const times = Array.from({ length: 121 }, (_, i) => i / 60), wave = (k: number, by = 1) => times.map((t) => Math.sin(t * Math.PI) * k * by);
const pose = (a: number): Pose => [0, 0, 0, 0, 0, Math.sin(a / 2), Math.cos(a / 2)];
export const motion: MotionState = {
  running: false, progress: 1, error: null, fits: true,
  track: { times, parts: ["base", "arm"], poses: times.map((t) => [pose(0), pose(Math.sin(t * Math.PI))]) },
  report: {
    joints: [
      { name: "elbow", kind: "hinge", a: "base", b: "arm", angle_or_mm: wave(57.3), speed: wave(30), force_n: wave(4), torque_nm: wave(0.42), power_w: wave(1.3), motor: wave(0.42), slide_mm: [] },
      { name: "slide", kind: "slider", a: "arm", b: "rod", angle_or_mm: wave(12), speed: wave(38), force_n: wave(2), torque_nm: wave(0), power_w: wave(0.2), motor: [], slide_mm: [] },
    ],
    hits: [{ a: "arm", b: "stop", time: 0.5, depth_mm: 0.4 }], energy_drift: 0.004, seconds: 3, notes: ["Parts are stiff."], withheld: [], parts: [{ name: "arm", kg: 0.02 }], motors: ["elbow"], track: ["base", "arm"],
  },
};
export const spinners: Spinner[] = [{ name: "propeller", axis: [0, 0, 1], centre_mm: [0, 0, 10], rpm: -9000, inertia_kg_m2: null }];
export const spun: Spun[] = [{ name: "propeller", rpm: -9000, thrust_n: 3.21, force_n: [0.1, 0, 3.21], torque_nm: 0.052, power_w: 49, tip_mach: 0.31, history: [[0, 0, 0, -9000], [0.01, 3, 0.05, -9000], [0.02, 3.21, 0.052, -9000]] }];

export const report: EngineReport = {
  thrust_n: 78, fuel_kg_s: 0.0033, sfc_kg_n_h: 0.152, shaft_power_w: null, electric_power_w: null, rpm: 117000, thermal_efficiency: 0.09, propulsive_efficiency: 0,
  stations: [["Intake", 100, 288, 120, 0.23], ["After the compressor", 210, 375, 90, 0.23], ["After burning", 195, 923, 60, 0.233], ["After the turbine", 130, 850, 180, 0.233], ["Nozzle", 128, 850, 340, 0.233]].map(([name, total_kpa, total_k, speed_m_s, kg_s]) => ({ name, total_kpa, total_k, speed_m_s, kg_s, speed_from: "assumed" }) as EngineReport["stations"][number]),
  rows: [{ name: "Compressor wheel", kind: "centrifugal", loading: 0.7, flow: 0.3, diffusion: 0.65, tip_mach: 1.12, efficiency: 0.74, warnings: [] }],
  surge_margin: 6, warnings: ["The turbine runs near its heat limit."], notes: ["the compressor map is a generic one"],
  inputs: [{ name: "impeller", what: "impeller diameter", value: 66, unit: "mm", from: "measured" }, { name: "turbine_inlet", what: "gas temperature into the turbine", value: 923, unit: "K", from: "given" }, { name: "burner_efficiency", what: "share of the fuel that burns", value: 0.95, unit: "", from: "assumed" }], withheld: [],
};
export const engine: Extract<EngineState, EngineAnswer> = {
  running: false, error: null, kind: "turbojet", technology: "hobby", away: false,
  limits: ["Fuel burn came out 21% too low for one engine.", "Away from its design point it was never compared.", "An estimate on paper."],
  takes: [{ name: "burner_efficiency", unit: "", lo: 0.5, hi: 1, what: "share of the fuel that burns" }, { name: "bleed", unit: "", lo: 0, hi: 0.3, what: "" }], at: { altitude_m: 0, mach: 0, throttle: 1 }, report,
  line: { points: [0.3, 0.6, 1].map((throttle) => ({ altitude_m: 0, mach: 0, throttle })), reports: [{ Err: "the compressor stalls." }, { Ok: { ...report, thrust_n: 31 } }, { Ok: report }] },
};
export const modes = { hz: [212, 640, 1310], notes: [], withheld: [], seconds: 4 };
export const campbell = { rpm: [0, 6000, 12000], hz: [[212, 640], [220, 645], [241, 655]], crossings: [{ mode: 0, order: 1, rpm: 13100, hz: 218 }], notes: [], withheld: [], seconds: 9 };
export const buckling = { factor: 0.62, notes: [], withheld: [], seconds: 5 };
export const heat = { max_c: 86.4, max_at: [0, 0, 5] as [number, number, number], parts: [0], what: "sink", material: "6061", after_s: 300, min_c: 21, in_w: 5, out_w: 4.98, history: [[0, 20, 20, 20], [60, 20.4, 40, 70], [300, 21, 52, 86.4]] as [number, number, number, number][], settled: true, seconds: 3, notes: [], withheld: [] };
export const fast: FastAnswer = {
  way: "through", direction: "+z", speed: 612, friction: false, stream_only: "This is not the thrust of an engine.",
  report: { converged: true, mach: 0, mach_max: 2.2, drag_n: 0, cd: 0, lift_n: 0, side_n: 0, exit_mach: 2.19, exit_velocity_m_s: 612, exit_pressure_pa: 28100, exit_temperature_k: 255, mass_out_kg_s: 0.284, total_pressure_loss: 0.0001, thrust_n: 173.8, stations: [{ at_mm: 0, mach: 0.2, pressure_pa: 290000 }, { at_mm: 40, mach: 2.19, pressure_pa: 28100 }], seconds: 6, notes: [], withheld: ["cd: a duct has no wind to measure it by"] },
};
