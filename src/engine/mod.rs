//! Jet engines on paper: what an engine gives, from what it is made of.
//!
//! A running engine cannot be solved whole in 3D on a desk. This is what
//! engineers use before that:
//! - `cycle`: the air followed station by station through intake, fan,
//!   compressor, combustor, turbine, mixer, afterburner and nozzle.
//! - `matching`: the same engine away from its design point, where shafts,
//!   flow and power must balance: any throttle, altitude and speed.
//! - `rows`: blade rows on their mean line: velocity triangles, work,
//!   losses, and warnings of stall, choking and hot metal.
//! - `read`: radii, areas, blade counts and angles measured on a model.
//!
//! How far to trust it. This is a design estimate, never a certificate: no
//! engine should be built, run or stood beside on the strength of it.
//! - Every input carries where it came from (`From`). A thrust that rests on
//!   assumed efficiencies is only as good as they are; the report lists them.
//! - Against published engines, with nothing adjusted to suit them (see
//!   `tests/engine.rs`, which prints these and gives the sources):
//!
//!   | engine, at sea level, still | figure | here | published | off |
//!   |---|---|---|---|---|
//!   | J79-GE-17, dry | thrust | 48.2 kN | 52.8 kN | -8.6 % |
//!   | | fuel per thrust | 0.870 lb/lbf h | 0.84 | +3.6 % |
//!   | J79-GE-17, lit | fuel per thrust | 2.06 lb/lbf h | 1.965 | +4.9 % |
//!   | CFM56-7B27 | thrust | 108.0 kN | 121.4 kN | -11.0 % |
//!   | | fuel per thrust | 11.4 g/kN s | 10.6 | +8.0 % |
//!   | AMT Olympus HP | thrust | 229 N | 230 N | -0.6 % |
//!   | | fuel | 503 g/min | 640 | -21.3 % |
//!
//!   So: expect a tenth either way on a large engine whose cycle is known,
//!   and more on fuel for hobby engines, whose losses are the least known.
//!   What the makers do not publish was worked out from what they do: the
//!   CFM56's temperature and flow from its combustor's, the J79's afterburner
//!   temperature from its gain in thrust, the Olympus's from its exhaust.
//!   The `Technology` chosen matters more than all of this: taken for one
//!   era older, the J79 comes out 26 % low on thrust.
//! - Off the design point nothing has been compared with a real engine. The
//!   component maps are generic shapes scaled to the design point, not the
//!   engine's own. Trends are right; surge margin is a guide to where trouble
//!   lies, not a figure to rely on.
//! - Mean-line losses are correlations from full-size cascade tests. Within
//!   a few points of efficiency for ordinary blades; much looser for hobby
//!   sizes, thin tip gaps and transonic tips.
//! - Not modelled: starting, transients, combustion stability, cooling
//!   passages, vibration, blade untwist, installation drag, dissociation.

pub mod cycle;
pub mod gas;
pub mod matching;
pub mod read;
pub mod rows;
mod run;

pub use read::read;
pub use run::{Place, Point, Report, line, run};

use gas::GasModel;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

/// Where a figure comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum From {
    /// Read off the model's geometry.
    Measured,
    /// Stated by a person or a data sheet.
    Given,
    /// Neither: a typical value, or one inferred from others.
    Assumed,
}

/// A number, its unit and where it came from. In JSON a bare number counts
/// as given.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Value {
    pub value: f64,
    pub unit: String,
    pub from: From,
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Value, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Either {
            Bare(f64),
            Full {
                value: f64,
                #[serde(default)]
                unit: String,
                from: From,
            },
        }
        Ok(match Either::deserialize(d)? {
            Either::Bare(value) => Value {
                value,
                unit: String::new(),
                from: From::Given,
            },
            Either::Full { value, unit, from } => Value { value, unit, from },
        })
    }
}

/// An input as the report shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Figure {
    pub name: String,
    pub value: f64,
    pub unit: String,
    pub from: From,
    /// What it is.
    pub what: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Turbojet,
    /// Fan air and core air leave by their own nozzles.
    Turbofan,
    /// They are mixed first and leave by one.
    MixedTurbofan,
    /// A free power turbine drives a propeller.
    Turboprop,
    /// A free power turbine drives a shaft: helicopters, generators.
    Turboshaft,
    Ramjet,
    /// A ducted fan on an electric motor.
    ElectricFan,
}

/// What the parts can be expected to do when nobody says. The four eras are
/// the "levels of technology" of Mattingly, Heiser and Pratt, Aircraft Engine
/// Design, table 4.4. Only the last could be checked against papers that
/// quote the table; the others are as remembered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Technology {
    #[serde(rename = "1945-65")]
    From1945,
    #[serde(rename = "1965-85")]
    From1965,
    #[default]
    #[serde(rename = "1985-2005")]
    From1985,
    #[serde(rename = "2005-25")]
    From2005,
    /// Palm-sized engines and ducted fans, whose losses are far larger.
    #[serde(rename = "hobby")]
    Hobby,
}

/// Every input by name: unit, lowest, highest, what it is.
pub const INPUTS: &[(&str, &str, f64, f64, &str)] = &[
    ("mass_flow", "kg/s", 1e-5, 1e4, "air taken in"),
    (
        "pressure_ratio",
        "",
        1.0,
        100.0,
        "intake to combustor, fan included",
    ),
    ("fan_pressure_ratio", "", 1.0, 10.0, "across the fan"),
    (
        "bypass_ratio",
        "",
        0.01,
        100.0,
        "air round the core over air through it",
    ),
    (
        "turbine_inlet",
        "K",
        400.0,
        2400.0,
        "gas leaving the combustor",
    ),
    (
        "afterburner",
        "K",
        600.0,
        2400.0,
        "gas leaving the afterburner; leave out for none",
    ),
    (
        "exhaust_pressure_ratio",
        "",
        1.0001,
        10.0,
        "left for the jet behind a power turbine",
    ),
    ("propeller_diameter", "m", 0.01, 20.0, ""),
    (
        "propeller_quality",
        "",
        0.05,
        1.0,
        "share of the shaft power an ideal propeller would need",
    ),
    (
        "fan_power",
        "W",
        0.1,
        1e8,
        "shaft power of an electric fan, in place of its pressure ratio",
    ),
    (
        "rpm",
        "1/min",
        1.0,
        1e6,
        "core shaft, or the only shaft, at the design point",
    ),
    (
        "fan_rpm",
        "1/min",
        1.0,
        1e6,
        "fan shaft at the design point",
    ),
    (
        "intake_pressure",
        "",
        0.1,
        1.0,
        "total pressure kept by the intake",
    ),
    (
        "intake_efficiency",
        "",
        0.1,
        1.0,
        "of turning flight speed into pressure",
    ),
    ("fan_efficiency", "", 0.1, 1.0, ""),
    ("compressor_efficiency", "", 0.1, 1.0, ""),
    (
        "turbine_efficiency",
        "",
        0.1,
        1.0,
        "turbine driving the compressor",
    ),
    (
        "power_turbine_efficiency",
        "",
        0.1,
        1.0,
        "turbine driving the fan or shaft",
    ),
    (
        "polytropic",
        "",
        0.0,
        1.0,
        "1: the efficiencies are polytropic; 0: isentropic",
    ),
    (
        "shaft_efficiency",
        "",
        0.1,
        1.0,
        "power reaching the other end of a shaft",
    ),
    ("burner_efficiency", "", 0.1, 1.0, "fuel burnt"),
    (
        "burner_pressure",
        "",
        0.3,
        1.0,
        "total pressure kept by the combustor",
    ),
    ("afterburner_efficiency", "", 0.1, 1.0, "fuel burnt"),
    (
        "afterburner_pressure",
        "",
        0.3,
        1.0,
        "total pressure kept, lit",
    ),
    (
        "afterburner_dry_pressure",
        "",
        0.3,
        1.0,
        "total pressure kept, unlit",
    ),
    (
        "nozzle_pressure",
        "",
        0.3,
        1.0,
        "total pressure kept by the nozzle",
    ),
    (
        "nozzle_efficiency",
        "",
        0.1,
        1.0,
        "of turning pressure into speed",
    ),
    (
        "diverging_nozzle",
        "",
        0.0,
        1.0,
        "1: opens again behind the throat, always to the right size",
    ),
    ("mixer_pressure", "", 0.3, 1.0, "total pressure kept"),
    ("mixer_mach", "", 0.05, 0.95, "of the core gas entering it"),
    (
        "motor_efficiency",
        "",
        0.05,
        1.0,
        "electric motor and drive",
    ),
    (
        "bleed",
        "",
        0.0,
        0.5,
        "compressor air taken away, share of core air",
    ),
    (
        "vane_cooling",
        "",
        0.0,
        0.4,
        "compressor air put back before the turbine rotor",
    ),
    (
        "rotor_cooling",
        "",
        0.0,
        0.4,
        "compressor air put back behind the turbine",
    ),
    (
        "offtake",
        "W",
        0.0,
        1e8,
        "shaft power taken for pumps and generators",
    ),
    ("fuel_heat", "J/kg", 1e6, 1.5e8, "lower heating value"),
];

/// An engine at its design point: a kind, a level of technology, and
/// whichever inputs are known. The rest are filled in and marked assumed.
///
/// Besides `INPUTS`, `area_N` (mm2) gives the flow area at station N, and
/// `mach_N` the Mach number there where the area is not known.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Engine {
    pub kind: Kind,
    #[serde(default)]
    pub technology: Technology,
    #[serde(default)]
    pub gas: GasModel,
    #[serde(default, deserialize_with = "with_units")]
    pub inputs: BTreeMap<String, Value>,
    /// Blade rows, in flow order.
    #[serde(default)]
    pub rows: Vec<rows::Fitted>,
    /// Height and speed it is designed for; the throttle there is full.
    #[serde(default)]
    pub design: Point,
    /// What was noticed while it was measured.
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Inputs written as bare numbers get the unit they are taken in.
fn with_units<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Value>, D::Error> {
    let mut all = BTreeMap::<String, Value>::deserialize(d)?;
    for (name, v) in &mut all {
        if v.unit.is_empty() {
            v.unit = unit(name).into();
        }
    }
    Ok(all)
}

/// Stations in flow order: number and what it is.
pub const STATIONS: &[(&str, &str)] = &[
    ("0", "free air"),
    ("2", "fan or compressor face"),
    ("13", "behind the fan, bypass"),
    ("21", "behind the fan, core"),
    ("3", "compressor exit"),
    ("4", "combustor exit"),
    ("41", "turbine rotor entry"),
    ("45", "between the turbines"),
    ("5", "turbine exit"),
    ("6", "mixer exit"),
    ("7", "nozzle entry"),
    ("9", "jet"),
    ("19", "bypass jet"),
];

impl Engine {
    pub fn new(kind: Kind) -> Engine {
        Engine {
            kind,
            technology: Technology::default(),
            gas: GasModel::Real,
            inputs: BTreeMap::new(),
            rows: Vec::new(),
            design: Point::default(),
            notes: Vec::new(),
        }
    }
    pub fn of(mut self, t: Technology) -> Engine {
        self.technology = t;
        self
    }
    /// States an input.
    pub fn with(mut self, name: &str, value: f64) -> Engine {
        self.set(name, value, From::Given);
        self
    }
    pub fn set(&mut self, name: &str, value: f64, from: From) {
        let unit = unit(name).into();
        self.inputs.insert(name.into(), Value { value, unit, from });
    }

    /// Refuses names and values that cannot be meant.
    pub fn check(&self) -> Result<(), String> {
        for (name, i) in &self.inputs {
            let (low, high) = if let Some(k) = INPUTS.iter().find(|k| k.0 == name) {
                (k.2, k.3)
            } else {
                let station = name
                    .strip_prefix("area_")
                    .map(|s| (s, 1e9))
                    .or_else(|| name.strip_prefix("mach_").map(|s| (s, 0.95)));
                match station {
                    Some((s, high)) if STATIONS.iter().any(|x| x.0 == s) => (1e-3, high),
                    _ => return Err(format!("an engine has no input called \"{name}\"")),
                }
            };
            let taken = unit(name);
            if !i.unit.is_empty() && i.unit != taken {
                return Err(match taken {
                    "" => format!("{name} has no unit, but was given in {}", i.unit),
                    _ => format!("{name} is taken in {taken}, but was given in {}", i.unit),
                });
            }
            if !(i.value >= low && i.value <= high) {
                return Err(format!(
                    "{name} is {}, but must lie between {low} and {high}",
                    i.value
                ));
            }
        }
        Ok(())
    }

    pub fn known(&self, name: &str) -> Option<f64> {
        self.inputs.get(name).map(|i| i.value)
    }
    /// The value in use: the one put in, or else a typical one.
    pub fn value(&self, name: &str) -> Result<f64, String> {
        self.known(name)
            .or_else(|| self.typical(name))
            .ok_or_else(|| {
                let what = INPUTS.iter().find(|k| k.0 == name).map_or("", |k| k.4);
                format!("this engine needs a {name} ({what})")
            })
    }

    fn typical(&self, name: &str) -> Option<f64> {
        let level = self.technology as usize;
        let era = |v: [f64; 5]| Some(v[level]);
        let hot = self.known("turbine_inlet").or_else(|| self.typical_heat());
        // Mattingly's rule for cooling air: none below 1333 K, then rising
        // with temperature, half to the vanes and half to the rotor.
        let cooling = match hot {
            Some(t) if level < 4 => ((t - 1333.3) / 8888.9).max(0.0),
            _ => 0.0,
        };
        match name {
            "turbine_inlet" => self.typical_heat(),
            "intake_pressure" => era([0.90, 0.95, 0.98, 0.995, 0.98]),
            "intake_efficiency" | "shaft_efficiency" if level < 4 => {
                Some(if name == "shaft_efficiency" {
                    0.99
                } else {
                    1.0
                })
            }
            "intake_efficiency" => Some(1.0),
            "shaft_efficiency" => Some(0.98),
            "fan_efficiency" => era([0.78, 0.82, 0.86, 0.89, 0.70]),
            "compressor_efficiency" => era([0.80, 0.84, 0.88, 0.90, 0.74]),
            "turbine_efficiency" if cooling > 0.0 => era([0.80, 0.83, 0.87, 0.89, 0.78]),
            "turbine_efficiency" | "power_turbine_efficiency" => {
                era([0.80, 0.85, 0.89, 0.91, 0.78])
            }
            "polytropic" => era([1.0, 1.0, 1.0, 1.0, 0.0]),
            "burner_efficiency" => era([0.88, 0.94, 0.99, 0.995, 0.95]),
            "burner_pressure" => era([0.90, 0.92, 0.94, 0.96, 0.94]),
            "afterburner_efficiency" => era([0.85, 0.91, 0.96, 0.97, 0.85]),
            "afterburner_pressure" => era([0.90, 0.92, 0.94, 0.95, 0.90]),
            "afterburner_dry_pressure" => Some(0.97),
            "nozzle_pressure" => era([0.95, 0.97, 0.98, 0.995, 1.0]),
            "nozzle_efficiency" => era([1.0, 1.0, 1.0, 1.0, 0.95]),
            "mixer_pressure" => Some(0.98),
            "mixer_mach" => Some(0.45),
            "motor_efficiency" => Some(if level == 4 { 0.80 } else { 0.93 }),
            "propeller_quality" => Some(if level == 4 { 0.65 } else { 0.80 }),
            "exhaust_pressure_ratio" => Some(1.10),
            "vane_cooling" | "rotor_cooling" => Some(cooling),
            "bleed" | "offtake" | "diverging_nozzle" => Some(0.0),
            "fuel_heat" => Some(43.1e6),
            // Usual Mach numbers along the axis, to turn flow into areas.
            "mach_2" => Some(0.50),
            "mach_13" | "mach_21" => Some(0.45),
            "mach_3" => Some(0.30),
            "mach_4" => Some(0.15),
            "mach_41" | "mach_45" | "mach_5" => Some(0.40),
            "mach_6" | "mach_7" => Some(0.30),
            _ => None,
        }
    }
    fn typical_heat(&self) -> Option<f64> {
        Some([1110.0, 1390.0, 1780.0, 2000.0, 1050.0][self.technology as usize])
    }

    /// One input as the report shows it.
    fn figure(&self, name: &str) -> Option<Figure> {
        let what = INPUTS.iter().find(|k| k.0 == name).map_or(
            if name.starts_with("area_") {
                "flow area at that station"
            } else {
                "Mach number at that station"
            },
            |k| k.4,
        );
        let known = self.inputs.get(name);
        Some(Figure {
            name: name.into(),
            value: known.map(|k| k.value).or_else(|| self.typical(name))?,
            unit: unit(name).into(),
            from: known.map_or(From::Assumed, |k| k.from),
            what: what.into(),
        })
    }
}

fn unit(name: &str) -> &'static str {
    let other = if name.starts_with("area_") { "mm2" } else { "" };
    INPUTS.iter().find(|k| k.0 == name).map_or(other, |k| k.1)
}

/// Where and how fast it flies.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Flight {
    /// Still air outside, Pa and K.
    pub pressure: f64,
    pub temperature: f64,
    pub mach: f64,
}

impl Flight {
    /// Standing still at sea level on a standard day.
    pub const STATIC: Flight = Flight {
        pressure: 101_325.0,
        temperature: 288.15,
        mach: 0.0,
    };

    /// The standard atmosphere, up to 32 km; `warmer` is K above standard.
    pub fn at(altitude_m: f64, mach: f64, warmer: f64) -> Result<Flight, String> {
        if !(-1000.0..=32_000.0).contains(&altitude_m) {
            return Err("altitude must lie between -1000 and 32,000 m".into());
        }
        if !(0.0..=6.0).contains(&mach) || !(-100.0..=100.0).contains(&warmer) {
            return Err("Mach number must lie between 0 and 6, and the day within 100 K".into());
        }
        // Heights in the standard are geopotential.
        let h = altitude_m * 6_356_766.0 / (6_356_766.0 + altitude_m);
        const G_R: f64 = 9.80665 / 287.05287;
        let low = |h: f64| (288.15 - 0.0065 * h, 101_325.0);
        let (t, p) = if h <= 11_000.0 {
            let (t, p) = low(h);
            (t, p * (t / 288.15f64).powf(G_R / 0.0065))
        } else {
            let (t, p) = low(11_000.0);
            let p = p * (t / 288.15f64).powf(G_R / 0.0065);
            let level = p * (-G_R * (h.min(20_000.0) - 11_000.0) / t).exp();
            if h <= 20_000.0 {
                (t, level)
            } else {
                let up = t + 0.001 * (h - 20_000.0);
                (up, level * (up / t).powf(-G_R / 0.001))
            }
        };
        Ok(Flight {
            pressure: p,
            temperature: t + warmer,
            mach,
        })
    }
}
