//! What the app and the agent call: an engine, a point, a report.

use super::cycle;
use super::gas::Gas;
use super::matching::{Built, Throttle};
use super::rows::{Fitted, Inflow, Role, Row, Stage, chain};
use super::{Engine, Figure, Flight, From, Kind, Technology};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Where an engine is to be run.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Point {
    pub altitude_m: f64,
    pub mach: f64,
    /// Share of the most dry thrust (or shaft power) the engine can give
    /// there, 0 to 1. At 1 an afterburner, where fitted, is lit.
    pub throttle: f64,
}
impl Default for Point {
    fn default() -> Point {
        Point {
            altitude_m: 0.0,
            mach: 0.0,
            throttle: 1.0,
        }
    }
}

/// The gas at one place.
#[derive(Clone, Debug, Serialize)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub total_kpa: f64,
    pub total_k: f64,
    pub speed_m_s: f64,
    pub kg_s: f64,
    pub mach: f64,
    pub area_mm2: f64,
    /// What speed and area rest on: a measured or given area, or an assumed
    /// Mach number.
    pub speed_from: From,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub thrust_n: f64,
    pub fuel_kg_s: Option<f64>,
    pub sfc_kg_n_h: Option<f64>,
    /// Out of a power turbine, or into an electric fan.
    pub shaft_power_w: Option<f64>,
    pub electric_power_w: Option<f64>,
    /// Of the core shaft, or the only shaft.
    pub rpm: Option<f64>,
    pub fan_rpm: Option<f64>,
    pub mass_flow_kg_s: f64,
    /// N for each kg/s of air.
    pub specific_thrust: f64,
    pub thermal_efficiency: f64,
    pub propulsive_efficiency: f64,
    pub stations: Vec<Place>,
    pub rows: Vec<Row>,
    /// Percent; the smaller of fan's and compressor's.
    pub surge_margin: Option<f64>,
    pub warnings: Vec<String>,
    /// Every input in use, and where it came from.
    pub inputs: Vec<Figure>,
    /// The ones nobody measured or gave.
    pub assumed: Vec<String>,
    pub notes: Vec<String>,
    /// Figures not to be relied on or not worked out, each "name: why".
    pub withheld: Vec<String>,
}

impl Engine {
    fn on(&self, role: Role) -> Vec<&Fitted> {
        self.rows.iter().filter(|r| r.role == role).collect()
    }
    fn is_assumed(&self, name: &str) -> bool {
        self.inputs
            .get(name)
            .is_none_or(|v| v.from == From::Assumed)
    }
    fn speed(&self, role: Role) -> Option<f64> {
        let fan = matches!(role, Role::Fan | Role::PowerTurbine);
        self.known(if fan { "fan_rpm" } else { "rpm" })
            .or_else(|| self.known("rpm").filter(|_| self.kind == Kind::ElectricFan))
    }

    /// Fills in, from the blade rows, what nobody gave: a shaft speed from a
    /// usual tip speed, the flow the first blades meet head on, and the
    /// pressure the rows make of it. All stay marked assumed.
    pub fn settled(&self) -> Engine {
        let mut e = self.clone();
        let small = e.technology == Technology::Hobby;
        for (role, name) in [(Role::Compressor, "rpm"), (Role::Fan, "fan_rpm")] {
            let Some(first) = e.on(role).first().map(|r| r.stage) else {
                continue;
            };
            if e.speed(role).is_some() {
                continue;
            }
            let (tip, usual) = match &first {
                Stage::Centrifugal(i) => (i.rim, 450.0),
                Stage::Axial { rotor, .. } | Stage::Turbine { rotor, .. } => (
                    rotor.tip_in,
                    if e.kind == Kind::Turboprop {
                        250.0
                    } else if small {
                        200.0
                    } else {
                        400.0
                    },
                ),
            };
            e.set(name, usual / (tip / 1000.0) * 30.0 / PI, From::Assumed);
        }
        let Ok(at) = Flight::at(e.design.altitude_m, e.design.mach, 0.0) else {
            return e;
        };
        let air = Gas::new(e.gas, 0.0);
        let speed = at.mach * air.sound(at.temperature);
        let t0 = air.t_of_h(air.h(at.temperature) + speed * speed / 2.0);
        let keeps = e.value("intake_pressure").unwrap_or(1.0);
        let p0 = at.pressure * ((air.phi(t0) - air.phi(at.temperature)) / air.r()).exp() * keeps;
        // A propeller's air mostly passes the engine by.
        let lead = if e.kind != Kind::Turboprop && !e.on(Role::Fan).is_empty() {
            Role::Fan
        } else {
            Role::Compressor
        };
        if e.is_assumed("mass_flow")
            && let (Some(first), Some(rpm)) = (e.on(lead).first().map(|r| r.stage), e.speed(lead))
        {
            let turns = rpm * PI / 30.0 / 1000.0;
            let (u, angle, area) = match &first {
                Stage::Centrifugal(i) => (
                    turns * i.eye,
                    i.angle_in,
                    PI * (i.eye * i.eye - i.hub * i.hub) * 1e-6,
                ),
                Stage::Axial { rotor, .. } | Stage::Turbine { rotor, .. } => (
                    turns * (rotor.hub_in + rotor.tip_in) / 2.0,
                    rotor.angle_in,
                    rotor.area_in(),
                ),
            };
            if angle > 5.0 {
                let v = (u / angle.to_radians().tan()).min(0.7 * air.sound(t0));
                e.set("mass_flow", area * air.flux(t0, p0, v), From::Assumed);
            }
        }
        let Some(flow) = e.known("mass_flow") else {
            return e;
        };
        let mut inflow = Inflow {
            gas: air,
            flow,
            temperature: t0,
            pressure: p0,
            whirl: 0.0,
        };
        let makes = |e: &Engine, role: Role, first: Inflow| -> Option<Row> {
            let r = chain(&e.on(role), first, e.speed(role)?).ok()?;
            let mut last = r.last()?.clone();
            last.pressure_ratio = last.pressure_out / first.pressure;
            (last.pressure_ratio > 1.001).then_some(last)
        };
        let mut fan = e.known("fan_pressure_ratio").unwrap_or(1.0);
        if lead == Role::Fan
            && let Some(last) = makes(&e, Role::Fan, inflow)
        {
            if e.is_assumed("fan_pressure_ratio") && e.known("fan_power").is_none() {
                fan = last.pressure_ratio;
                e.set("fan_pressure_ratio", fan, From::Assumed);
            }
            inflow.temperature = last.temperature_out;
            inflow.pressure = p0 * fan;
            // The core takes what its own first blades meet head on.
            if e.is_assumed("bypass_ratio")
                && e.kind == Kind::Turbofan
                && let Some(rpm) = e.speed(Role::Compressor)
            {
                let mut core = e.clone();
                core.inputs.remove("mass_flow");
                core.rows.retain(|r| r.role == Role::Compressor);
                core.kind = Kind::Turbojet;
                core.set("rpm", rpm, From::Assumed);
                // The same rule in denser, warmer air.
                if let Some(w) = core.settled().known("mass_flow") {
                    let denser = fan / (inflow.temperature / t0);
                    let into = w * denser;
                    if into < flow * 0.95 {
                        e.set("bypass_ratio", flow / into - 1.0, From::Assumed);
                    }
                }
            }
        }
        if let Some(b) = e.known("bypass_ratio") {
            inflow.flow = flow / (1.0 + b);
        }
        if e.kind.has_core()
            && e.is_assumed("pressure_ratio")
            && let Some(last) = makes(&e, Role::Compressor, inflow)
        {
            e.set("pressure_ratio", fan * last.pressure_ratio, From::Assumed);
        }
        e
    }
}

/// Runs the engine at a point: what it gives, what goes on inside it, and
/// how far each figure can be relied on.
pub fn run(e: &Engine, at: &Point) -> Result<Report, String> {
    let e = &e.settled();
    if !(0.0..=1.0).contains(&at.throttle) {
        return Err("the throttle must lie between 0 and 1".into());
    }
    for r in &e.rows {
        r.stage.check().map_err(|x| format!("{}: {x}", r.name))?;
    }
    let there = Flight::at(at.altitude_m, at.mach, 0.0)?;
    let mut notes = e.notes.clone();
    let mut design = e.design;
    if e.kind == Kind::Ramjet && design.mach <= 0.0 {
        if at.mach <= 0.0 {
            return Err("a ramjet gives nothing standing still: give it a Mach number".into());
        }
        design = *at;
        notes.push("the ramjet was sized for the speed it was run at".into());
    }
    let built =
        Built::new(e, &Flight::at(design.altitude_m, design.mach, 0.0)?).map_err(|why| {
            // What the reader could not see is often the reason.
            match e.notes.join("; ") {
                n if n.is_empty() => why,
                n => format!("{why}. When it was measured: {n}"),
            }
        })?;
    let lit = at.throttle >= 1.0 && e.known("afterburner").is_some();
    let r = throttled(e, &built, &there, at.throttle, lit, &mut notes)?;
    let mut out = shown(e, &built, r, &there, notes);
    if lit {
        out.notes.push("the afterburner is lit".into());
    }
    Ok(out)
}

/// The engine at several points, one after the other.
pub fn line(e: &Engine, points: &[Point]) -> Vec<Result<Report, String>> {
    points.iter().map(|p| run(e, p)).collect()
}

fn throttled(
    e: &Engine,
    b: &Built,
    f: &Flight,
    throttle: f64,
    lit: bool,
    notes: &mut Vec<String>,
) -> Result<cycle::Report, String> {
    // Full throttle is the design temperature, held back where the shafts
    // would pass their design speed or the air through them grow too fast.
    let hot = e.value("turbine_inlet").unwrap_or(1.0);
    let full = if e.kind == Kind::ElectricFan {
        b.run(f, Throttle::Speed(1.0), false)?
    } else {
        let first = b.run(f, Throttle::TurbineInlet(hot), false);
        let limit = |r: &cycle::Report| {
            let m = r.matched?;
            let (n, w) = (m.core_speed?, m.compressor?);
            let most = (n / w.speed * 1.05).min(1.0);
            (n > most + 1e-6).then_some(most)
        };
        let over = match &first {
            Ok(r) => limit(r),
            Err(_) if e.kind.has_core() => Some(1.0),
            Err(_) => None,
        };
        match over {
            None => first?,
            Some(n) => {
                notes.push(format!(
                    "full throttle is held at {:.0} % shaft speed here, below the design temperature",
                    n * 100.0
                ));
                b.run(f, Throttle::Speed(n), lit)?
            }
        }
    };
    if throttle >= 1.0 {
        if lit && full.reheat_fuel_flow == 0.0 {
            return b.run(f, Throttle::TurbineInlet(hot), true);
        }
        return Ok(full);
    }
    let share = throttle.max(0.05);
    if throttle < 0.05 {
        notes.push("below 5 % the engine was run at 5 %, about its idle".into());
    }
    let most = full.thrust - full.propeller_thrust.unwrap_or(0.0);
    let hold = if e.kind.has_power_turbine() {
        Throttle::Power(full.shaft_power * share)
    } else if most > 0.0 {
        Throttle::Thrust(most * share)
    } else {
        return Err("the engine gives no thrust here even at full throttle".into());
    };
    b.run(f, hold, false)
}

fn shown(e: &Engine, b: &Built, r: cycle::Report, f: &Flight, mut notes: Vec<String>) -> Report {
    let mut warnings = r.notes.clone();
    // Whether the nozzle is the right size is judged at the design point.
    for n in &b.design.notes {
        if n.contains("nozzle is") && !warnings.contains(n) {
            warnings.push(n.clone());
        }
    }
    let mut withheld = Vec::new();
    let mut inputs = r.inputs.clone();
    for name in ["rpm", "fan_rpm"] {
        if e.known(name).is_some() {
            inputs.extend(e.figure(name));
        }
    }
    let mut assumed: Vec<String> = inputs
        .iter()
        .filter(|i| i.from == From::Assumed)
        .map(|i| {
            let unit = if i.unit.is_empty() {
                String::new()
            } else {
                format!(" {}", i.unit)
            };
            let what = if i.what.is_empty() {
                String::new()
            } else {
                format!(" ({})", i.what)
            };
            format!("{} {}{unit}{what}", i.name, tidy(i.value))
        })
        .collect();
    assumed.push(format!("parts as good as those of {}", era(e.technology)));
    assumed.extend(e.rows.iter().flat_map(|r| r.assumed.iter().cloned()));
    assumed.extend(
        e.rows
            .iter()
            .filter(|r| {
                r.material.is_empty() && matches!(r.role, Role::Turbine | Role::PowerTurbine)
            })
            .map(|r| format!("{}: made of {ALLOY}", r.name)),
    );

    let m = r.matched;
    let margin = m.and_then(|m| {
        let each = [m.fan, m.compressor].into_iter().flatten();
        each.map(|w| w.surge_margin).min_by(f64::total_cmp)
    });
    if margin.is_some() {
        notes.push(
            "surge margin and part throttle rest on a generic compressor map, not this engine's own"
                .into(),
        );
    }
    let rows = match fitted_rows(e, &r, f, &mut warnings) {
        Ok(rows) => rows,
        Err(why) => {
            withheld.push(format!("rows: {why}"));
            Vec::new()
        }
    };
    for row in &rows {
        warnings.extend(row.warnings.iter().map(|w| format!("{}: {w}", row.name)));
    }
    if e.kind == Kind::Turboprop && r.propeller_thrust.is_none() {
        withheld.push("thrust_n: without a propeller_diameter it is the jet's alone".into());
    }
    if r.sfc.is_none() && e.kind != Kind::ElectricFan {
        withheld.push("sfc_kg_n_h: there is no thrust to divide by".into());
    }
    if e.known("rpm").is_none() && e.kind.has_core() {
        withheld.push("rpm: the shaft speed is not known".into());
    }
    let electric = e.kind == Kind::ElectricFan;
    Report {
        thrust_n: r.thrust,
        fuel_kg_s: (!electric).then_some(r.fuel_flow),
        sfc_kg_n_h: r.sfc.map(|x| x * 1e-6 * 3600.0),
        shaft_power_w: (r.shaft_power > 0.0).then_some(r.shaft_power),
        electric_power_w: r.electric_power,
        rpm: m.and_then(|m| if electric { m.fan_rpm } else { m.core_rpm }),
        fan_rpm: m.and_then(|m| m.fan_rpm),
        mass_flow_kg_s: r.stations.first().map_or(0.0, |s| s.mass_flow),
        specific_thrust: r.specific_thrust,
        thermal_efficiency: r.thermal_efficiency,
        propulsive_efficiency: r.propulsive_efficiency,
        stations: r
            .stations
            .iter()
            .map(|s| Place {
                id: s.id.clone(),
                name: s.what.clone(),
                total_kpa: s.total_pressure / 1000.0,
                total_k: s.total_temperature,
                speed_m_s: s.speed,
                kg_s: s.mass_flow,
                mach: s.mach,
                area_mm2: s.area_mm2,
                speed_from: s.speed_from,
            })
            .collect(),
        rows,
        surge_margin: margin,
        warnings,
        inputs,
        assumed,
        notes,
        withheld,
    }
}

fn era(t: Technology) -> &'static str {
    match t {
        Technology::From1945 => "1945 to 1965",
        Technology::From1965 => "1965 to 1985",
        Technology::From1985 => "1985 to 2005",
        Technology::From2005 => "2005 to 2025",
        Technology::Hobby => "hobby engines",
    }
}

fn tidy(v: f64) -> String {
    let places = if v.abs() >= 100.0 {
        0
    } else if v.abs() >= 1.0 {
        2
    } else {
        4
    };
    format!("{v:.places$}")
}

/// What turbine blades are taken to be cast from when nobody says.
const ALLOY: &str = "Inconel 713C";

/// The blade rows at this running point, checked against the cycle.
fn fitted_rows(
    e: &Engine,
    r: &cycle::Report,
    f: &Flight,
    warnings: &mut Vec<String>,
) -> Result<Vec<Row>, String> {
    if e.rows.is_empty() {
        return Err("no blade rows were given or measured".into());
    }
    let m = r.matched;
    let coolant = r
        .station("3")
        .map_or(f.temperature, |s| s.total_temperature);
    let mut out = Vec::new();
    for (role, from, to) in [
        (Role::Fan, "2", if e.kind.has_bypass() { "13" } else { "7" }),
        (
            Role::Compressor,
            if e.kind.has_bypass() { "21" } else { "2" },
            "3",
        ),
        (Role::Turbine, "41", "5"),
        (Role::PowerTurbine, "45", "5"),
    ] {
        let stages = e.on(role);
        if stages.is_empty() || (role == Role::Fan && e.kind == Kind::Turboprop) {
            continue;
        }
        let Some(entry) = r.station(from) else {
            continue;
        };
        let fan = matches!(role, Role::Fan | Role::PowerTurbine);
        let speed = m.and_then(|m| if fan { m.fan_speed } else { m.core_speed });
        let rpm = e
            .speed(role)
            .ok_or("the shaft speed is not known (rpm, fan_rpm)")?
            * speed.unwrap_or(1.0);
        let first = Inflow {
            gas: Gas::new(e.gas, entry.fuel_air_ratio),
            // All the fan's air, not only what goes round the core.
            flow: entry.mass_flow,
            temperature: entry.total_temperature,
            pressure: entry.total_pressure,
            whirl: 0.0,
        };
        let cooling = if role == Role::Turbine {
            e.value("rotor_cooling").unwrap_or(0.0)
        } else {
            0.0
        };
        let mut rows = chain(&stages, first, rpm)?;
        for (row, s) in rows.iter_mut().zip(&stages) {
            let mut named = s.material.as_str();
            if named.is_empty() && matches!(role, Role::Turbine | Role::PowerTurbine) {
                named = ALLOY;
            }
            if !named.is_empty() {
                row.check_metal(&s.stage, rpm, named, cooling, coolant);
            }
        }
        let Some(last) = rows.last() else { continue };
        match role {
            Role::Fan | Role::Compressor => {
                let blades = last.pressure_out / first.pressure;
                let cycle = r
                    .station(to)
                    .map_or(blades, |s| s.total_pressure / first.pressure);
                if (blades - 1.0) < 0.85 * (cycle - 1.0) || (blades - 1.0) > 1.15 * (cycle - 1.0) {
                    warnings.push(format!(
                        "the {} blades would make {blades:.2}:1 of this flow and speed, where the cycle has {cycle:.2}:1",
                        rows[0].kind
                    ));
                }
            }
            Role::Turbine | Role::PowerTurbine => {
                let blades: f64 = rows.iter().map(|x| x.work).sum();
                let needs = r.turbine_work[usize::from(role == Role::PowerTurbine)];
                if needs > 0.0 && (blades / needs - 1.0).abs() > 0.15 {
                    warnings.push(format!(
                        "the {} blades would take {:.0} kJ from each kg of gas, where {:.0} are needed",
                        rows[0].kind,
                        blades / 1000.0,
                        needs / 1000.0
                    ));
                }
            }
        }
        out.extend(rows);
    }
    Ok(out)
}
