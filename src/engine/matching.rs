//! The engine away from its design point.
//!
//! Once built, an engine's areas are fixed, and where it settles is decided
//! by them: what the compressor delivers must pass the turbine, what passes
//! the turbine must pass the nozzle, and each turbine must give exactly the
//! power its compressor takes. Newton's method finds the shaft speeds,
//! flows and pressures at which all of that holds at once.
//!
//! The component maps are generic shapes scaled to the design point (as is
//! usual before an engine's own have been measured): temperature rise goes
//! with speed squared, flow with a power of speed that grows with pressure
//! ratio, and turbines swallow gas as St. Venant's ellipse has it.

use super::cycle::{Cycle, Pass, Point, Report, Sizes, Turbine, kept, report, settled, sizes};
use super::{Engine, Flight, Kind, Technology};
use serde::{Deserialize, Serialize};

/// What is held while the rest finds its balance.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Throttle {
    /// Gas temperature leaving the combustor, K.
    TurbineInlet(f64),
    /// Speed of the core shaft (or an electric fan's), over its design speed.
    Speed(f64),
    /// Thrust, N; without a propeller's.
    Thrust(f64),
    /// Fuel, kg/s.
    Fuel(f64),
    /// Power into an electric fan's shaft or out of a power turbine's, W.
    Power(f64),
}

/// Where a compressor or fan works on its map.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Working {
    /// Corrected for inlet temperature and pressure, over the design value.
    pub speed: f64,
    pub flow: f64,
    pub pressure_ratio: f64,
    pub efficiency_over_design: f64,
    /// How much further, in percent, pressure could rise at this flow before
    /// the compressor surges.
    pub surge_margin: f64,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Match {
    /// Shaft speeds over their design values, and rev/min where known.
    pub core_speed: Option<f64>,
    pub fan_speed: Option<f64>,
    pub core_rpm: Option<f64>,
    pub fan_rpm: Option<f64>,
    pub compressor: Option<Working>,
    pub fan: Option<Working>,
}

/// A compressor map: pressure ratio, flow and efficiency at any speed.
#[derive(Clone, Copy, Debug)]
struct Map {
    pressure_ratio: f64,
    /// Flow goes with speed to this power.
    steep: f64,
    /// Share of the flow from the design line to surge, at design speed.
    wide: f64,
    /// The same, added for each unit of speed lost.
    widens: f64,
    /// Fall of the pressure rise along a speed line, and its bend.
    slope: f64,
    bend: f64,
}

/// (gamma - 1) / gamma of cold air: only shapes the maps.
const K: f64 = 0.2857;

#[derive(Clone, Copy)]
enum Shape {
    Fan,
    Axial,
    Centrifugal,
}

impl Map {
    fn new(pressure_ratio: f64, shape: Shape) -> Map {
        let ln = pressure_ratio.ln();
        let (power, wide, widens, slope, bend) = match shape {
            // One stage or two hold more over their best point than many do.
            Shape::Fan => (0.65, 0.06, 0.20, 0.35, 0.12),
            Shape::Axial => (0.65, 0.03, 0.22, 0.25, 0.15),
            Shape::Centrifugal => (0.40, 0.10, 0.15, 0.25, 0.15),
        };
        Map {
            pressure_ratio,
            steep: 1.0 + power * ln,
            wide,
            widens,
            slope,
            bend,
        }
    }
    /// At corrected speed `n` and place `x` along that speed's line (-1 at
    /// surge, 0 on the best line, 1 choked): flow over design, pressure
    /// ratio, efficiency over design.
    fn at(&self, n: f64, x: f64) -> (f64, f64, f64) {
        let slow = 1.0 - n;
        let wide = (self.wide + self.widens * slow).clamp(self.wide * 0.5, 0.3);
        let flow = n.powf(self.steep) * (1.0 + wide * x);
        let rise = (self.pressure_ratio.powf(K) - 1.0) * n * n;
        let head = 1.0 - self.slope * x - self.bend * x * x;
        let pr = (1.0 + rise * head).max(0.05).powf(1.0 / K);
        let eff = (1.0 - 0.5 * slow * slow - 1.5 * (-slow).max(0.0).powi(2)) * (1.0 - 0.08 * x * x);
        (flow, pr, eff.max(0.2))
    }
    fn working(&self, n: f64, x: f64) -> Working {
        let (flow, pressure_ratio, efficiency_over_design) = self.at(n, x);
        // The surge line at the same flow.
        let (mut lo, mut hi) = (0.01, 3.0);
        for _ in 0..60 {
            let mid = (lo + hi) / 2.0;
            if self.at(mid, -1.0).0 < flow {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Working {
            speed: n,
            flow,
            pressure_ratio,
            efficiency_over_design,
            surge_margin: 100.0 * (self.at(lo, -1.0).1 / pressure_ratio - 1.0),
        }
    }
}

/// Share of its choked flow a turbine or nozzle ring takes at a pressure
/// ratio: St. Venant's ellipse, choked from 2.
fn swallowing(ratio: f64) -> f64 {
    if ratio >= 2.0 {
        return 1.0;
    }
    let x = (1.0 / ratio.max(1.0) - 0.5) / 0.5;
    (1.0 - x * x).max(0.0).sqrt()
}

/// An engine built to its design point, ready to be run elsewhere.
pub struct Built {
    engine: Engine,
    cycle: Cycle,
    sizes: Sizes,
    fan: Map,
    compressor: Map,
    design_flight: Flight,
    /// Total temperature and pressure at the design point's fan face, and
    /// temperature at the compressor's.
    face: (f64, f64),
    core_face: (f64, f64),
    pub design: Report,
    /// The design point with the afterburner out, from which matching starts.
    dry: Report,
}

/// One trial: how far out each balance is, and the pass that shows it.
type Trial = Result<(Vec<f64>, Pass), String>;

impl Built {
    pub fn new(e: &Engine, f: &Flight) -> Result<Built, String> {
        let engine = settled(e, f)?;
        let cycle = Cycle::new(&engine)?;
        let lit = cycle.pass(f, &cycle.design_point(), None)?;
        let wet = sizes(&cycle, &engine, &lit);
        let design = report(&cycle, &engine, f, lit, &wet, None);
        let mut at = cycle.design_point();
        at.reheat = None;
        let p = cycle.pass(f, &at, None)?;
        let built = sizes(&cycle, &engine, &p);
        let face = cycle.intake(f, 1.0).1;
        let find = |id: &str| p.stations.iter().find(|s| s.0 == id).map(|s| s.1);
        let core = find("21").unwrap_or(face);
        let shape = if engine.technology == Technology::Hobby {
            Shape::Centrifugal
        } else {
            Shape::Axial
        };
        Ok(Built {
            fan: Map::new(cycle.v.fan_pr, Shape::Fan),
            compressor: Map::new(cycle.v.pressure_ratio / cycle.v.fan_pr, shape),
            face: (face.t, face.p),
            core_face: (core.t, core.p),
            dry: report(&cycle, &engine, f, p, &built, None),
            design,
            sizes: built,
            design_flight: *f,
            cycle,
            engine,
        })
    }

    /// Unknowns at the design point. In order: fan speed, place on the fan
    /// map, bypass ratio; core speed, place on its map; gas temperature;
    /// power turbine exhaust pressure; and a ramjet's flow. Each kind has
    /// only those it needs, all over their design values but the places.
    fn start(&self) -> Vec<f64> {
        match self.cycle.kind {
            Kind::Turbojet => vec![1.0, 0.0, 1.0],
            Kind::Turbofan | Kind::MixedTurbofan => vec![1.0, 0.0, 1.0, 1.0, 0.0, 1.0],
            Kind::Turboprop | Kind::Turboshaft => vec![1.0, 0.0, 1.0, 0.0],
            Kind::ElectricFan => vec![1.0, 0.0],
            Kind::Ramjet => vec![1.0, 1.0],
        }
    }

    /// Speeds and places on the maps: (fan, core), as (speed, place).
    #[allow(clippy::type_complexity)]
    fn places(&self, v: &[f64]) -> (Option<(f64, f64)>, Option<(f64, f64)>) {
        match self.cycle.kind {
            Kind::Turbojet | Kind::Turboprop | Kind::Turboshaft => (None, Some((v[0], v[1]))),
            Kind::Turbofan | Kind::MixedTurbofan => (Some((v[0], v[1])), Some((v[3], v[4]))),
            Kind::ElectricFan => (Some((v[0], v[1])), None),
            Kind::Ramjet => (None, None),
        }
    }

    fn trial(&self, f: &Flight, hold: Throttle, v: &[f64]) -> Trial {
        let c = &self.cycle;
        let d = &c.v;
        let kind = c.kind;
        let face = c.intake(f, 1.0).1;
        // Flow for the same place on a map goes with pressure and falls with
        // the root of temperature; speed goes with that root.
        let warm = (face.t / self.face.0).sqrt();
        let carried = face.p / self.face.1 / warm;
        let mut at: Point = c.design_point();
        at.reheat = None;
        let (fan, core) = self.places(v);
        // A light flow also loses less in the intake.
        let breathe = |at: &mut Point, w: f64| {
            let share = d.intake_pressure;
            at.breath = w;
            at.w = d.mass_flow * w * carried * kept(share, w) / share;
        };
        let mut off = Vec::new();
        let mut core_flow = None;
        if let Some((n, x)) = fan {
            let (w, pr, eff) = self.fan.at(n, x);
            breathe(&mut at, w);
            at.fan_pr = pr;
            at.fan_eff = eff;
            at.fan_speed = n * warm;
            at.core_speed = at.fan_speed;
        }
        if kind.has_bypass() {
            at.bypass = d.bypass * v[2];
        }
        if let Some((n, x)) = core {
            let (w, pr, eff) = self.compressor.at(n, x);
            at.comp_pr = pr;
            at.comp_eff = eff;
            if kind.has_bypass() {
                core_flow = Some((n, w));
            } else {
                breathe(&mut at, w);
                at.core_speed = n * warm;
            }
        }
        match kind {
            Kind::Turbojet => at.t4 = d.t4 * v[2],
            Kind::Turbofan | Kind::MixedTurbofan => at.t4 = d.t4 * v[5],
            Kind::Turboprop | Kind::Turboshaft => {
                at.t4 = d.t4 * v[2];
                at.exhaust = 1.0 + (d.exhaust - 1.0) * v[3].exp();
                // Its speed is held by the propeller or generator.
                at.fan_speed = 1.0;
            }
            Kind::Ramjet => {
                breathe(&mut at, v[0]);
                at.t4 = d.t4 * v[1];
            }
            Kind::ElectricFan => {}
        }
        // The core of a turbofan sits behind the fan: its speed for a given
        // corrected speed needs the temperature there.
        if let Some((n, _)) = core_flow {
            let (behind, _) = c.compress(face, at.fan_pr, (d.fan_eff * at.fan_eff).min(1.0));
            at.core_speed = n * (behind.t / self.core_face.0).sqrt();
        }
        let p = c.pass(f, &at, Some(&self.sizes))?;
        if let Some((_, w)) = core_flow {
            let s = p.stations.iter().find(|s| s.0 == "21").map(|s| s.1);
            let s = s.ok_or("no core flow")?;
            let share = d.mass_flow / (1.0 + d.bypass);
            let map = share * w * (s.p / self.core_face.1) / (s.t / self.core_face.0).sqrt();
            off.push(s.w / map - 1.0);
        }
        let takes = |now: Turbine, built: Turbine| {
            now.swallow / built.swallow * swallowing(built.ratio) / swallowing(now.ratio).max(1e-3)
                - 1.0
        };
        if kind.has_core() {
            off.push(takes(p.hp, self.sizes.hp));
        }
        if kind.has_bypass() || kind.has_power_turbine() {
            off.push(takes(p.lp, self.sizes.lp));
        }
        off.push(p.jet.throat_mm2 * 1e-6 / self.sizes.nozzle - 1.0);
        if let Some(j) = &p.bypass_jet {
            off.push(j.throat_mm2 * 1e-6 / self.sizes.bypass_nozzle - 1.0);
        }
        if let Some((a, b, _)) = p.mixer {
            off.push(a / b - 1.0);
        }
        let has = "this kind of engine has no such throttle";
        off.push(match hold {
            Throttle::TurbineInlet(t) if kind != Kind::ElectricFan => at.t4 / t - 1.0,
            Throttle::Speed(n) if kind != Kind::Ramjet => at.core_speed / n - 1.0,
            Throttle::Fuel(w) if kind != Kind::ElectricFan => p.fuel / w - 1.0,
            Throttle::Power(w) if kind == Kind::ElectricFan => p.fan_power / w - 1.0,
            Throttle::Power(w) if kind.has_power_turbine() => p.shaft_power / w - 1.0,
            Throttle::Thrust(n) => jet_thrust(&p) / n - 1.0,
            _ => return Err(has.into()),
        });
        Ok((off, p))
    }

    /// What each entry of a trial balances, in the same order.
    fn balances(&self) -> Vec<&'static str> {
        let mut b = Vec::new();
        let k = self.cycle.kind;
        if k.has_bypass() {
            b.push("the core compressor and the fan's flow into it");
        }
        if k.has_core() {
            b.push("the compressor and the turbine that drives it");
        }
        if k.has_bypass() || k.has_power_turbine() {
            b.push("the gas from the first turbine and the second");
        }
        b.push("the flow and the nozzle's size");
        if k == Kind::Turbofan {
            b.push("the bypass flow and its nozzle's size");
        }
        if k == Kind::MixedTurbofan {
            b.push("the pressures of core and bypass where they mix");
        }
        b.push("everything at the throttle setting asked for");
        b
    }

    fn solve(&self, f: &Flight, hold: Throttle, from: &[f64]) -> Result<Vec<f64>, String> {
        let size = |r: &[f64]| r.iter().map(|x| x * x).sum::<f64>().sqrt();
        let mut v = from.to_vec();
        let mut in_the_way = None;
        let (mut off, _) = self.trial(f, hold, &v)?;
        for _ in 0..40 {
            if size(&off) < 1e-9 {
                return Ok(v);
            }
            let n = v.len();
            let mut m = vec![vec![0.0; n + 1]; n];
            for j in 0..n {
                let step = 1e-6;
                let mut u = v.clone();
                u[j] += step;
                let (o, _) = match self.trial(f, hold, &u) {
                    Ok(x) => x,
                    Err(_) => {
                        u[j] -= 2.0 * step;
                        let (o, p) = self.trial(f, hold, &u)?;
                        (off.iter().zip(&o).map(|(a, b)| 2.0 * a - b).collect(), p)
                    }
                };
                for i in 0..n {
                    m[i][j] = (o[i] - off[i]) / step;
                }
            }
            for i in 0..n {
                m[i][n] = -off[i];
            }
            let Some(step) = eliminate(m) else { break };
            // No more than a tenth at a time, and only downhill.
            let biggest = step.iter().fold(0.0f64, |a, b| a.max(b.abs()));
            let mut scale = (0.15 / biggest).min(1.0);
            let mut better = false;
            for _ in 0..12 {
                let u: Vec<f64> = v.iter().zip(&step).map(|(a, b)| a + scale * b).collect();
                if self.sane(&u) {
                    match self.trial(f, hold, &u) {
                        Ok((o, _)) if size(&o) < size(&off) => {
                            (v, off, better) = (u, o, true);
                            break;
                        }
                        // Only what stops the smallest step is in the way.
                        Ok(_) => in_the_way = None,
                        Err(e) => in_the_way = Some(e),
                    }
                }
                scale /= 2.0;
            }
            if !better {
                break;
            }
            in_the_way = None;
        }
        if size(&off) < 1e-6 {
            return Ok(v);
        }
        let worst = (0..off.len()).max_by(|a, b| off[*a].abs().total_cmp(&off[*b].abs()));
        let what = worst.map_or("the parts", |i| self.balances()[i]);
        if let Some(e) = in_the_way {
            return Err(e);
        }
        Err(format!(
            "no shaft speed, flow and pressure within its maps balances {what}"
        ))
    }

    fn sane(&self, v: &[f64]) -> bool {
        let (fan, core) = self.places(v);
        let ok = |p: Option<(f64, f64)>| {
            p.is_none_or(|(n, x)| (0.15..1.6).contains(&n) && x.abs() < 1.8)
        };
        ok(fan) && ok(core) && v.iter().all(|x| x.is_finite() && x.abs() < 50.0)
    }

    /// The throttle as the design point (afterburner out) has it.
    fn design_hold(&self, like: Throttle) -> Throttle {
        let r = &self.dry;
        match like {
            Throttle::TurbineInlet(_) => Throttle::TurbineInlet(self.cycle.v.t4),
            Throttle::Speed(_) => Throttle::Speed(1.0),
            Throttle::Thrust(_) => Throttle::Thrust(r.gross_thrust - r.ram_drag),
            Throttle::Fuel(_) => Throttle::Fuel(r.fuel_flow),
            Throttle::Power(_) => Throttle::Power(r.shaft_power),
        }
    }

    /// Walks from the design point to the one asked for, in steps as small
    /// as the going needs.
    fn walk(&self, f: &Flight, hold: Throttle) -> Result<Vec<f64>, String> {
        let start = self.design_hold(hold);
        let mut v = self.start();
        let (mut done, mut step) = (0.0f64, 1.0f64);
        while done < 1.0 {
            let to = (done + step).min(1.0);
            let (g, h) = (between(&self.design_flight, f, to), blend(start, hold, to));
            match self.solve(&g, h, &v) {
                Ok(u) => {
                    (v, done) = (u, to);
                    step *= 1.5;
                }
                Err(e) => {
                    step /= 2.0;
                    if step < 0.004 {
                        let last = between(&self.design_flight, f, done);
                        let full = self
                            .trial(&last, blend(start, hold, done), &v)
                            .ok()
                            .and_then(|(_, p)| self.cycle.mixer_full(&p));
                        return Err(match full {
                            Some(which) => format!("{which} chokes on its way into the mixer"),
                            None => e,
                        });
                    }
                }
            }
        }
        Ok(v)
    }

    /// The engine running at `hold` in the air of `f`, with the afterburner
    /// lit if asked and fitted. Says why when there is no such running point.
    pub fn run(&self, f: &Flight, hold: Throttle, reheat: bool) -> Result<Report, String> {
        let value = match hold {
            Throttle::TurbineInlet(x)
            | Throttle::Speed(x)
            | Throttle::Thrust(x)
            | Throttle::Fuel(x)
            | Throttle::Power(x) => x,
        };
        if !(value.is_finite() && value > 0.0) {
            return Err("the throttle setting must be above zero".into());
        }
        if reheat && self.cycle.v.reheat.is_none() {
            return Err("this engine has no afterburner".into());
        }
        let v = self
            .walk(f, hold)
            .map_err(|e| format!("the engine does not run at this setting: {e}"))?;
        self.finish(f, hold, &v, reheat)
    }

    fn finish(
        &self,
        f: &Flight,
        hold: Throttle,
        v: &[f64],
        reheat: bool,
    ) -> Result<Report, String> {
        let (_, mut p) = self.trial(f, hold, v)?;
        let (fan, core) = self.places(v);
        let warm = (self.cycle.intake(f, 1.0).1.t / self.face.0).sqrt();
        let fan_speed = fan.map(|x| x.0 * warm);
        let core_speed = core.map(|(n, _)| {
            let t = p.stations.iter().find(|s| s.0 == "21").map(|s| s.1.t);
            n * t.map_or(warm, |t| (t / self.core_face.0).sqrt())
        });
        for (name, place) in [("fan", fan), ("compressor", core)] {
            let Some((n, x)) = place else { continue };
            if x < -1.0 {
                return Err(format!(
                    "the {name} would surge: at {:.0} % corrected speed it is asked for more pressure than it can hold at so little flow",
                    n * 100.0
                ));
            }
            if x > 1.0 {
                return Err(format!(
                    "the {name} is choked: at {:.0} % corrected speed no more air passes it",
                    n * 100.0
                ));
            }
        }
        if reheat {
            // The nozzle opens just enough that the turbine notices nothing.
            let mut at = p.at;
            at.reheat = self.cycle.v.reheat;
            p = self.cycle.pass(f, &at, Some(&self.sizes))?;
        }
        let known = |n: &str| self.engine.known(n);
        let electric = self.cycle.kind == Kind::ElectricFan;
        let m = Match {
            core_speed,
            fan_speed,
            core_rpm: core_speed.and_then(|n| known("rpm").map(|r| r * n)),
            fan_rpm: fan_speed.and_then(|n| {
                known("fan_rpm")
                    .or_else(|| known("rpm").filter(|_| electric))
                    .map(|r| r * n)
            }),
            compressor: core.map(|(n, x)| self.compressor.working(n, x)),
            fan: fan.map(|(n, x)| self.fan.working(n, x)),
        };
        let mut r = report(&self.cycle, &self.engine, f, p, &self.sizes, Some(m));
        for (name, w, speed) in [
            ("fan", m.fan, fan_speed),
            ("compressor", m.compressor, core_speed),
        ] {
            // Against the pressure it adds: a fan that adds a tenth can never
            // have a tenth of the whole in hand.
            if w.is_some_and(|w| w.surge_margin < 10.0 * (1.0 - 1.0 / w.pressure_ratio)) {
                r.notes.push(format!("the {name} is close to surge"));
            }
            if speed.is_some_and(|s| s > 1.05) {
                r.notes.push(format!(
                    "the {name} shaft turns {:.0} % faster than it was designed for",
                    speed.map_or(0.0, |s| (s - 1.0) * 100.0)
                ));
            }
        }
        if let Some(four) = r.station("4")
            && four.total_temperature > self.cycle.v.t4 * 1.02
        {
            let t = four.total_temperature;
            r.notes.push(format!(
                "the turbine gets gas at {t:.0} K, hotter than the {:.0} K it was designed for",
                self.cycle.v.t4
            ));
        }
        Ok(r)
    }

    /// Running points from the design throttle down, by equal steps of shaft
    /// speed (turbine inlet temperature for a ramjet) to `lowest` of the
    /// design's. Ends early, and says why, where the engine stops running.
    pub fn operating_line(&self, f: &Flight, lowest: f64, points: usize) -> Line {
        let mut line = Line {
            points: Vec::new(),
            ended: None,
        };
        let n = points.clamp(2, 200);
        let mut v: Option<Vec<f64>> = None;
        for i in 0..n {
            let x = 1.0 - (1.0 - lowest.clamp(0.05, 1.0)) * i as f64 / (n - 1) as f64;
            let hold = if self.cycle.kind == Kind::Ramjet {
                Throttle::TurbineInlet(self.cycle.v.t4 * x)
            } else {
                Throttle::Speed(x)
            };
            let next = v
                .as_ref()
                .and_then(|v| self.solve(f, hold, v).ok())
                .map_or_else(|| self.walk(f, hold), Ok)
                .and_then(|u| Ok((self.finish(f, hold, &u, false)?, u)));
            match next {
                Ok((r, u)) => {
                    line.points.push(r);
                    v = Some(u);
                }
                Err(e) => {
                    line.ended = Some(format!("at {:.0} %: {e}", x * 100.0));
                    break;
                }
            }
        }
        line
    }
}

/// Running points in a row, and why there are no more.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub points: Vec<Report>,
    pub ended: Option<String>,
}

fn jet_thrust(p: &Pass) -> f64 {
    p.jet.gross_thrust + p.bypass_jet.map_or(0.0, |j| j.gross_thrust)
        - p.stations[0].1.w * p.flight_speed
}

fn between(a: &Flight, b: &Flight, x: f64) -> Flight {
    let mix = |a: f64, b: f64| a + (b - a) * x;
    Flight {
        pressure: a.pressure * (b.pressure / a.pressure).powf(x),
        temperature: mix(a.temperature, b.temperature),
        mach: mix(a.mach, b.mach),
    }
}

fn blend(a: Throttle, b: Throttle, x: f64) -> Throttle {
    let mix = |a: f64, b: f64| a.max(1e-9) * (b / a.max(1e-9)).powf(x);
    match (a, b) {
        (Throttle::TurbineInlet(a), Throttle::TurbineInlet(b)) => Throttle::TurbineInlet(mix(a, b)),
        (Throttle::Speed(a), Throttle::Speed(b)) => Throttle::Speed(mix(a, b)),
        (Throttle::Thrust(a), Throttle::Thrust(b)) => Throttle::Thrust(mix(a, b)),
        (Throttle::Fuel(a), Throttle::Fuel(b)) => Throttle::Fuel(mix(a, b)),
        (Throttle::Power(a), Throttle::Power(b)) => Throttle::Power(mix(a, b)),
        (_, b) => b,
    }
}

/// Solves the linear equations in the rows of `m` (last column: right side).
fn eliminate(mut m: Vec<Vec<f64>>) -> Option<Vec<f64>> {
    let n = m.len();
    for i in 0..n {
        let best = (i..n).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))?;
        m.swap(i, best);
        if m[i][i].abs() < 1e-14 {
            return None;
        }
        for r in 0..n {
            if r != i {
                let k = m[r][i] / m[i][i];
                for c in i..=n {
                    m[r][c] -= k * m[i][c];
                }
            }
        }
    }
    Some((0..n).map(|i| m[i][n] / m[i][i]).collect())
}
