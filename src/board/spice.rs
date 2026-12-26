//! What the circuit does: volts and amps, still, over time and over frequency.
//!
//! How it works:
//! - `build.rs` turns the design into lines of SPICE text, one for each part,
//!   and finds what cannot be answered before any sums: a net that floats, a
//!   loop of sources or coils, a part without a model. `text.rs` reads those
//!   lines, and the `.model` and `.subckt` text of makers, into parts.
//! - Every part gives amps and charges for the volts across it, with their
//!   slopes (`parts.rs`, `dual.rs`): resistors, capacitors, coils that share a
//!   field or not, sources, controlled sources, sums of volts and amps, diodes
//!   (zeners and LEDs too), bipolar transistors (Gummel-Poon), MOSFETs
//!   (levels 1 and 3), op-amps, regulators, switches and the 555.
//! - The unknowns are the volts of each net and the amps of sources and coils.
//!   The sparse sums are done by `sparse.rs`.
//! - Still: Newton's way. Where that does not settle, first with a small
//!   leak at every net that is taken away in steps, then with the sources
//!   turned up from nought, then by letting it settle as if over time.
//! - Over time: trapezoids, or Gear's second order when asked for. The step
//!   follows how the charges bend; it lands on every corner of a source and
//!   on the moment a switch or a 555 clicks. The two steps after a corner are
//!   backward Euler, or trapezoids would ring for ever.
//! - Over frequency and noise: small swings around the still point.
//!
//! How far to trust it, measured by the tests in `proof.rs` (they print these
//! figures). The answers beside it are worked out by hand from the same
//! simple models, so this shows the sums are right, not that a real part is
//! like its model:
//!
//! | Case | Here | By hand | Error |
//! |------|------|---------|-------|
//! | Divider | 7.5 V | 7.5 V | 0.0000% |
//! | RC, step, worst moment | | | 0.007% |
//! | RC, gain and phase at the corner | 0.70711, -45° | the same | 0.0000% |
//! | RLC, step, worst moment | | | 0.28% |
//! | RLC, step, Gear | | | 0.58% |
//! | RLC, gain at resonance | 3.1623 | 3.1623 | 0.0000% |
//! | Transformer, 1 to 2 | 2 | 2 | 0.0000% |
//! | Diode and resistor | 0.69289 V | 0.69289 V | 0.0000% |
//! | Diode bridge, top | 15.473 V | 15.473 V | -0.005% |
//! | Diode bridge, ripple | 1.228 V | 1.234 V | -0.45% |
//! | Common emitter, gain | 153.88 | 153.91 | -0.024% |
//! | Amplifier with a 2N3904, gain | 4.571 | 4.580 | -0.20% |
//! | The same over time, against its gain here | 4.5706 | 4.5706 | 0.001% |
//! | MOSFET, levels 1 and 3, body effect | | | 0.0000% |
//! | Op-amp filter, corner and a decade up | 0.5, 0.009901 | the same | -0.002% |
//! | Op-amp, gain of 10, at its corner | 7.0709 | 7.0711 | -0.003% |
//! | Op-amp, slew | 0.49997 V/µs | 0.5 V/µs | -0.005% |
//! | Op-amp, upper limit | 13.509 V | 13.5 V | 0.07% |
//! | Regulator, and short of volts | 4.999, 4.299 V | 5, 4.3 V | -0.02% |
//! | 555, frequency | 685.8 Hz | 687.0 Hz | -0.17% |
//! | 555, share of the time high | 52.27% | 52.38% | -0.22% |
//! | Ring of three, frequency | 348.1 kHz | 346.3 kHz | 0.51% |
//! | Buck converter, volts | 5.981 V | 6 V | -0.31% |
//! | Buck converter, ripple in the coil | 0.3008 A | 0.3 A | 0.25% |
//! | Buck converter, ripple out | 3.775 mV | 3.75 mV | 0.66% |
//! | Two-transistor blinker, frequency | 149.9 Hz | 146.0 Hz | 2.7% |
//! | Noise of 10 kΩ, for a root hertz | 12.875 nV | 12.875 nV | 0.0000% |
//! | Noise of R and C in all | 2.0356 µV | 2.0357 µV | -0.005% |
//!
//! The larger errors are partly the hand formulas': the one for the blinker
//! leaves the transistors' own volts half out, and those for the buck
//! converter and the ripple take straight lines for curves.
//!
//! What it does not do, or was not checked:
//! - It was never set beside another SPICE program or a circuit on a bench.
//! - The named parts (`models.lib`) are typical ones. A maker's own model,
//!   pasted into `sim.model`, says more. Volts given for an LED or a zener
//!   make a model that is right at that one point.
//! - MOSFET level 3 was checked only one effect at a time. Power MOSFETs
//!   (VDMOS) are taken as level 1 with a body diode, and the charge of the
//!   gate is split evenly. BSIM models are not read.
//! - Bipolar transistors leave out how transit time grows with amps (ITF,
//!   VTF, XTF) and the junction to the substrate. Such leavings are told in
//!   the notes of a run.
//! - An op-amp has one pole, a slew, limits near its supplies and a most amps.
//!   Its offset is nought unless a model says so.
//! - A regulator is a steady one: no switching regulators, no negative ones,
//!   and its enable pin is not looked at. Chips have no model of their own.
//! - No lines with delay, JFETs, or sources given by a Laplace formula.
//! - Copper of the board does not count: tracks have no ohms or coils here.
//! - Nothing warms up: a part stays at the temperature of the run.
//! - Of a run with more swings than can be kept (some thousands) the newest
//!   stretch stays, and a warning says from when.
//!
//! What a person adds is kept in `Part.fields`, always as text. This is the
//! one place where that is told. Pins are pin numbers, as in `Net.pins`.
//!
//! | Field | What it says |
//! |-------|--------------|
//! | `sim.source` | A source on this part: pin +, pin -, `V`, `I` or `R`, and its value: `1 2 V 5`, `1 2 V SIN(0 1 1k) AC 1`, `1 2 I PULSE(0 1 0 1u 1u 5m 10m)`, `PWL(0 0 1m 5)`. Several with `;` between. Amps come out of the first pin. |
//! | `sim.model` | A name from `models.lib`, or a maker's `.model` or `.subckt` text. |
//! | `sim.pins` | For a `.subckt`: this part's pins in the order of its own, `3 2 7 4 6`. |
//! | `sim.show` | The curves to show: pins whose net is shown, and `amps` or `watts` of the part. |
//! | `sim.skip` | `yes` leaves the part out of the run: its pins carry nothing. |
//! | `sim.switch` | `open`, `closed`, or the moments: `close 1m 3m` closes at 1 ms and opens at 3 ms. |
//! | `sim.start` | What a run that starts with the power off begins with: volts on a capacitor, amps in a coil. |
//! | `sim.turn` | How far a potentiometer is turned, 0 to 1. Halfway if left out. |
//! | `sim.share` | How much of its field a transformer shares, 0 to 1. 0.999 if left out. |
//!
//! A source that is no real part is a `Part` of kind `sim_source`: pins 1 (+)
//! and 2 (-), `skip` true, no footprint, symbol or place. It is not in the
//! checks, the bill, the layout or the shop files.
//!
//! These say more about the part itself, and are used when they are there:
//! `power` (the most watts it takes, `0.125`, `250m` or `1/4W`), `voltage`,
//! `amps`, `esr`, `dcr`, `ohms`, `vf` and `if` (LED, diode), `vz` and `iz`
//! (zener), `rds_on` and `vth` (MOSFET), `ctr` (optocoupler), `vout`, `vref`
//! and `dropout` (regulator).
use super::Design;
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;

mod answer;
mod build;
mod dual;
mod expr;
mod parts;
#[cfg(test)]
mod proof;
mod solve;
mod sparse;
mod text;

pub use answer::tell;

/// "still", "time", "frequency", "sweep" and "noise" run; "progress" says how
/// far the run is that the window started. A circuit without an answer comes
/// back as {"problem": {says, parts, nets, leave}}.
pub fn call(d: &Design, a: &Value, stop: &AtomicBool) -> Result<Value, String> {
    match a["do"].as_str().unwrap_or("") {
        "progress" => Ok(answer::progress()),
        "tell" => {
            tell(d, if a["ask"].is_object() { &a["ask"] } else { a }, stop).map(Value::String)
        }
        k @ ("still" | "time" | "frequency" | "sweep" | "noise") => {
            match answer::run(d, a, k, true, stop) {
                Ok(f) => Ok(f.value),
                Err(t) if t.says == solve::STOPPED => Err(t.says),
                Err(t) => Ok(json!({ "problem": t })),
            }
        }
        x => Err(format!("\"{x}\" is not something the simulation can do.")),
    }
}
