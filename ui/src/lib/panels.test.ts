/** The panels that wait for their solvers, drawn with sample data in the agreed shapes. */
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createElement, type ComponentType } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer } from "vite";
import { lineOf, surgeWords } from "./engine.ts";
import { Player } from "./motion.ts";
import * as sample from "./samples.test-data.ts";

// The panels are drawn to text, but some of what they import looks for a window as it loads.
Object.assign(globalThis, { window: globalThis, location: { hash: "" } });
const root = fileURLToPath(new URL("../..", import.meta.url));
const vite = await createServer({ root, configFile: `${root}/vite.config.ts`, server: { middlewareMode: true, hmr: false, ws: false, watch: null }, appType: "custom", logLevel: "error", optimizeDeps: { noDiscovery: true } });
after(() => vite.close());
const draw = async (file: string, name: string, props: object) => {
  const m = (await vite.ssrLoadModule(`/src/components/${file}.tsx`)) as Record<string, ComponentType<object>>;
  // Words as a person reads them: no styles or tags, and none of the breaks React leaves between texts.
  return renderToStaticMarkup(createElement(m[name], props)).replace(/<style.*?<\/style>/gs, "").replace(/<!-- -->/g, "").replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/\s+/g, " ");
};
const says = (html: string, ...l: string[]) => l.forEach((s) => assert.ok(html.includes(s), `"${s}" is missing from: ${html}`));
const never = (html: string, ...l: string[]) => l.forEach((s) => assert.ok(!html.includes(s), `"${s}" must not be in: ${html}`));
const off = { head: null, stale: false, busy: false, onRun() {}, onStop() {}, onAsk() {}, onAt() {}, onChange() {}, onStress() {} };

test("motion shows its joints, peaks and collisions, and holds back what it cannot support", async () => {
  const player = new Player(sample.motion.track!, ["base", "arm"]), all = { ...off, motion: sample.motion, joints: 2, player };
  says(await draw("MotionPanel", "MotionPanel", all), "Play", "of 2.00 s", "1 collision", "arm and stop", "0.50 s, 0.400 mm deep", "elbow", "hinge, between base and arm", "0.420 N m", "Its motor must give", "Angle, °", "Run again");
  const report = { ...sample.motion.report!, withheld: ["torque_nm: the joints fight each other", "angle_or_mm: it flew apart"] };
  const h = await draw("MotionPanel", "MotionPanel", { ...all, motion: { ...sample.motion, report } });
  says(h, "Withheld", "It flew apart.");
  // What its motor gives alone is a figure of its own.
  says(h, "Most torque Withheld", "Its motor must give 0.420 N m");
  never(await draw("MotionPanel", "MotionPanel", { ...all, stale: true }), "0.420 N m", "Pause");
  const shared = { ...sample.motion.report!, withheld: ["force_n, torque_nm: the joints hold it twice"] };
  says(await draw("MotionPanel", "MotionPanel", { ...all, motion: { ...sample.motion, report: shared } }), "Most force through it Withheld", "Most torque Withheld", "the joints hold it twice");
  says(await draw("MotionPanel", "MotionPanel", { ...all, motion: null, joints: null, player: null }), "Ask the agent to add joints");
});

test("each part that spins has its thrust, torque and power", async () => {
  says(await draw("SpinParts", "SpinSetup", { ...off, parts: [{ name: "propeller", centre: [0, 0, 10], thin: [0, 0, 1] }], spinners: sample.spinners }), "propeller at 9,000 rpm");
  says(await draw("SpinParts", "SpinResult", { spun: sample.spun, withheld: [] }), "9,000 rpm", "3.21 N", "0.0520 N m", "49.0 W", "Power it needs", "Mach 0.31", "100 mN, 0 N, 3.21 N");
  says(await draw("SpinParts", "SpinResult", { spun: [{ ...sample.spun[0], power_w: -12 }], withheld: [] }), "Power from the air", "12.0 W");
  const h = await draw("SpinParts", "SpinResult", { spun: sample.spun, withheld: ["thrust_n of propeller: shock waves form", "torque_nm of other: not this one"] });
  says(h, "Thrust withheld", "Shock waves form.", "0.0520 N m");
  never(h, "3.21");
});

test("the engine shows its stations, warnings and where each input came from", async () => {
  const all = { ...off, engine: sample.engine, at: sample.engine.at, setup: { axis: "", technology: "", inputs: { bleed: 0.02 } }, onSetup() {} };
  const h = await draw("EnginePanel", "EnginePanel", all);
  says(h, "78.00 N", "3.30 g/s", "Pressure, kPa", "210", "Temperature, °C", "650", "After the compressor", "The turbine runs near its heat limit.", "Close to stalling", "Could not run at 30% throttle: the compressor stalls.", "1 measured, 1 given, 1 assumed.", "1 of its 3 inputs is a usual value", "The compressor map is a generic one.", "6.00%", "about 120 m/s");
  never(h, "Shaft power", "NaN", "undefined");
  // How it did against real engines is always there, and off its design point it warns.
  says(h, "Fuel burn came out 21% too low", "never compared", "An estimate on paper.", "Bleed given: 0.02");
  const warned = (s: string) => s.indexOf("Away from its design point") < s.indexOf("Pressure, kPa");
  assert.ok(warned(await draw("EnginePanel", "EnginePanel", { ...all, engine: { ...sample.engine, away: true } })));
  const held = { ...sample.engine, report: { ...sample.report, withheld: ["thrust_n: the nozzle is not closed", "total_k: no fuel is known", "surge_margin: no compressor map"] } };
  const w = await draw("EnginePanel", "EnginePanel", { ...all, engine: held });
  says(w, "Thrust withheld", "The nozzle is not closed.", "Temperature withheld", "Withheld: no compressor map");
  never(w, "78.00 N", "650", "Close to stalling", "6.00%");
  // An electric fan burns nothing, may not know its speed, and has turbine-free rows.
  const fan = { ...sample.engine, report: { ...sample.report, fuel_kg_s: null, sfc_kg_n_h: null, rpm: null, electric_power_w: 1500, surge_margin: null, rows: [{ ...sample.report.rows[0], diffusion: null }], withheld: ["rpm: the shaft speed is not known"] } };
  const f = await draw("EnginePanel", "EnginePanel", { ...all, engine: fan });
  says(f, "78.00 N", "1.50 kW", "Withheld: the shaft speed is not known");
  never(f, "turns a minute", "NaN", "null", "Fuel for its thrust", "Burned each second");
  assert.deepEqual(lineOf(sample.engine.line, () => false).points, [[60, 31], [100, 78]]);
  assert.equal(surgeWords(-0.01).level, "bad");
});

test("vibration, folding and heat speak plainly and hold back", async () => {
  says(await draw("StressMore", "Vibration", { modes: sample.modes, spin: sample.campbell }), "212 Hz", "12,720 a minute", "near 13,100 rpm");
  says(await draw("StressMore", "Folding", { buckling: sample.buckling }), "It folds at 62% of this load");
  says(await draw("StressMore", "HeatResult", { heat: sample.heat }), "86.4 °C", "5.00 W");
  const h = await draw("StressMore", "HeatResult", { heat: { ...sample.heat, withheld: ["max_c: the source is smaller than a cell"] } });
  says(h, "Withheld: the source is smaller than a cell");
  never(h, "86.4");
});

test("goals tell their state in words, and an old or unknown one shows no figure", async () => {
  const goal = { n: 1, title: "Holds 50 kg", limit: "Safety factor 2 or more", part: "arm", test: "stress", state: "pass", close: false, figure: "4.86", why: "2.86 to spare.", notes: ["Held at the back."] };
  const check = { running: false, progress: 0, doing: "", error: null, rev: 1 }, all = { ...off, goals: [goal], check };
  says(await draw("GoalsPanel", "GoalsPanel", all), "The goal is met", "Holds 50 kg", "Pass", "Safety factor 2 or more, arm", "4.86", "2.86 to spare.", "About this check", "Check all goals");
  const h = await draw("GoalsPanel", "GoalsPanel", { ...all, goals: [{ ...goal, state: "stale" }, { ...goal, n: 2, state: "unknown", figure: "", why: "Nobody can tell." }] });
  says(h, "0 of 2 met", "Out of date", "Unknown", "Ask the agent to meet them");
  never(h, "4.86", "Pass");
  const run = await draw("GoalsPanel", "GoalsPanel", { ...all, check: { ...check, running: true, progress: 0.4, doing: "shake" } });
  says(run, "Finding how it rings", "40%", "Stop");
  never(run, "Check all goals");
  says(await draw("GoalsPanel", "GoalsPanel", { ...all, goals: [] }), "Ask the agent to write goals");
});

test("sample data stays in the tests", () => {
  for (const f of readdirSync(`${root}/src`, { recursive: true }) as string[]) if (/\.tsx?$/.test(f) && !/\.test/.test(f)) assert.ok(!readFileSync(`${root}/src/${f}`, "utf8").includes("samples.test-data"), f);
});

test("fast air tells its figures, says it is no engine, and quotes nothing that did not converge", async () => {
  says(await draw("FastPanel", "FastResult", { a: sample.fast }), "Mach 2.19", "faster than sound", "0.284 kg/s", "0.281 bar", "−18 °C", "173.80 N", "This is not the thrust of an engine.");
  const why = "the run has not converged: the stream still moved", report = { ...sample.fast.report, converged: false, withheld: ["exit_mach", "thrust_n", "stations"].map((n) => `${n}: ${why}`) };
  const h = await draw("FastPanel", "FastResult", { a: { ...sample.fast, report } });
  says(h, "Every figure is withheld", "The run has not converged");
  never(h, "2.19", "0.284", "173", "612", "Along the way", "0.281");
  const past = { ...sample.fast, way: "past", report: { ...sample.fast.report, mach: 1.5, drag_n: 44.4, lift_n: 3.21, withheld: ["drag_n: the wake makes up too much of it"] } };
  const p = await draw("FastPanel", "FastResult", { a: past });
  says(p, "Drag withheld", "The wake makes up too much of it.", "3.21 N", "Mach 2.20");
  never(p, "44.4", "thrust of an engine");
});

test("a part pulled along by a propeller is not called slippery", async () => {
  const r = { drag_n: -0.0113, cd: -1.2, lift_n: 0, side_n: 0, settled: true, unsteadiness: 0.02, withheld: [] };
  const h = await draw("FlowPanel", "Result", { r, up: true, spun: true });
  says(h, "11 mN", "against the wind");
  never(h, "slippery", "Cd", "-1.2");
  says(await draw("FlowPanel", "Result", { r: { ...r, drag_n: 0.5, cd: 0.3 }, up: false, spun: false }), "Cd 0.30", "Slippery");
});
