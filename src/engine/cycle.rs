//! The air followed through the engine, station by station.
//!
//! One pass serves both the design point and every other: at the design point
//! the pressure ratios are put in and the areas come out; elsewhere
//! `matching` tries pressure ratios from the component maps until the areas
//! come out as built.

use super::gas::{Gas, GasModel, fuel_for};
use super::matching::Match;
use super::{Engine, Figure, Flight, From, Kind, STATIONS};
use serde::Serialize;
use std::cell::RefCell;

/// Gas on its way: kg/s, total temperature and pressure, and the fuel burnt
/// in it, kg per kg of air.
#[derive(Clone, Copy, Debug)]
pub struct Stream {
    pub w: f64,
    pub t: f64,
    pub p: f64,
    pub burnt: f64,
}

/// The inputs an engine of this kind uses, all filled in.
pub(super) struct Values {
    pub mass_flow: f64,
    pub pressure_ratio: f64,
    pub fan_pr: f64,
    pub bypass: f64,
    pub t4: f64,
    pub reheat: Option<f64>,
    pub exhaust: f64,
    pub intake_pressure: f64,
    intake_eff: f64,
    pub fan_eff: f64,
    comp_eff: f64,
    turb_eff: f64,
    power_eff: f64,
    polytropic: bool,
    shaft_eff: f64,
    burner_eff: f64,
    burner_pressure: f64,
    ab_eff: f64,
    ab_pressure: f64,
    ab_dry: f64,
    nozzle_pressure: f64,
    nozzle_eff: f64,
    diverging: bool,
    mixer_pressure: f64,
    mixer_mach: f64,
    motor_eff: f64,
    bleed: f64,
    vane_cooling: f64,
    rotor_cooling: f64,
    offtake: f64,
    fuel_heat: f64,
    used: Vec<String>,
}

impl Kind {
    pub(super) fn has_core(self) -> bool {
        !matches!(self, Kind::Ramjet | Kind::ElectricFan)
    }
    pub(super) fn has_bypass(self) -> bool {
        matches!(self, Kind::Turbofan | Kind::MixedTurbofan)
    }
    pub(super) fn has_power_turbine(self) -> bool {
        matches!(self, Kind::Turboprop | Kind::Turboshaft)
    }
}

impl Values {
    pub fn of(e: &Engine) -> Result<Values, String> {
        e.check()?;
        let used = RefCell::new(Vec::new());
        let get = |name: &str| {
            used.borrow_mut().push(name.to_string());
            e.value(name)
        };
        let when = |yes: bool, name: &str, other: f64| if yes { get(name) } else { Ok(other) };
        let k = e.kind;
        let (core, bypass, shaft) = (k.has_core(), k.has_bypass(), k.has_power_turbine());
        let fan = bypass || k == Kind::ElectricFan;
        let burns = k != Kind::ElectricFan;
        let reheat = e.known("afterburner");
        if reheat.is_some() && !matches!(k, Kind::Turbojet | Kind::MixedTurbofan) {
            return Err("only a turbojet or a mixed turbofan can have an afterburner".into());
        }
        let lit = reheat.is_some();
        if lit {
            get("afterburner")?;
        }
        let by_power = k == Kind::ElectricFan && e.known("fan_pressure_ratio").is_none();
        let mut v = Values {
            mass_flow: get("mass_flow")?,
            pressure_ratio: when(core, "pressure_ratio", 1.0)?,
            fan_pr: when(fan && !by_power, "fan_pressure_ratio", 1.0)?,
            bypass: when(bypass, "bypass_ratio", 0.0)?,
            t4: when(burns, "turbine_inlet", 0.0)?,
            reheat,
            exhaust: when(shaft, "exhaust_pressure_ratio", 1.0)?,
            intake_pressure: get("intake_pressure")?,
            intake_eff: get("intake_efficiency")?,
            fan_eff: when(fan, "fan_efficiency", 1.0)?,
            comp_eff: when(core, "compressor_efficiency", 1.0)?,
            turb_eff: when(core, "turbine_efficiency", 1.0)?,
            power_eff: when(bypass || shaft, "power_turbine_efficiency", 1.0)?,
            polytropic: when(core || fan, "polytropic", 1.0)? > 0.5,
            shaft_eff: when(core, "shaft_efficiency", 1.0)?,
            burner_eff: when(burns, "burner_efficiency", 1.0)?,
            burner_pressure: when(burns, "burner_pressure", 1.0)?,
            ab_eff: when(lit, "afterburner_efficiency", 1.0)?,
            ab_pressure: when(lit, "afterburner_pressure", 1.0)?,
            ab_dry: when(lit, "afterburner_dry_pressure", 1.0)?,
            nozzle_pressure: get("nozzle_pressure")?,
            nozzle_eff: get("nozzle_efficiency")?,
            diverging: get("diverging_nozzle")? > 0.5,
            mixer_pressure: when(k == Kind::MixedTurbofan, "mixer_pressure", 1.0)?,
            mixer_mach: when(k == Kind::MixedTurbofan, "mixer_mach", 0.4)?,
            motor_eff: when(k == Kind::ElectricFan, "motor_efficiency", 1.0)?,
            bleed: when(core, "bleed", 0.0)?,
            vane_cooling: when(core, "vane_cooling", 0.0)?,
            rotor_cooling: when(core, "rotor_cooling", 0.0)?,
            offtake: when(core, "offtake", 0.0)?,
            fuel_heat: when(burns, "fuel_heat", 43.1e6)?,
            used: Vec::new(),
        };
        if by_power {
            get("fan_power").map_err(|_| {
                "an electric fan needs a fan_pressure_ratio or a fan_power".to_string()
            })?;
        }
        if core && v.pressure_ratio <= v.fan_pr {
            return Err(format!(
                "the whole engine's pressure ratio ({}) must be above the fan's own ({})",
                v.pressure_ratio, v.fan_pr
            ));
        }
        if v.bleed + v.vane_cooling + v.rotor_cooling > 0.7 {
            return Err("bleed and cooling take more than 70 % of the core air".into());
        }
        // Areas and Mach numbers are listed once it is clear which are used.
        v.used = used.into_inner();
        Ok(v)
    }
}

/// How the parts are working at one moment.
#[derive(Clone, Copy, Debug)]
pub(super) struct Point {
    pub w: f64,
    /// Flow into the engine for its pressure and temperature, over design.
    pub breath: f64,
    pub fan_pr: f64,
    /// Efficiency over its design value.
    pub fan_eff: f64,
    pub bypass: f64,
    pub comp_pr: f64,
    pub comp_eff: f64,
    pub t4: f64,
    /// Pressure behind a power turbine over that of the air outside.
    pub exhaust: f64,
    /// Shaft speeds over their design values.
    pub core_speed: f64,
    pub fan_speed: f64,
    pub reheat: Option<f64>,
}

/// What a turbine passes and gives.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Turbine {
    /// w sqrt(R T) / p at its entry, m2.
    pub swallow: f64,
    /// Pressure in over pressure out.
    pub ratio: f64,
    /// J/kg.
    pub work: f64,
}

/// An engine as built, from its design point.
#[derive(Clone, Debug, Default)]
pub(super) struct Sizes {
    pub nozzle: f64,
    pub bypass_nozzle: f64,
    pub mixer: Option<(f64, f64)>,
    pub hp: Turbine,
    pub lp: Turbine,
    pub areas: Vec<(&'static str, f64)>,
    pub ducts: Ducts,
}

/// What the ducts pass, as `Turbine::swallow` counts it: into the combustor,
/// the nozzle and the bypass nozzle.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Ducts {
    burner: f64,
    nozzle: f64,
    bypass: f64,
}

/// The share of pressure a duct keeps where it keeps `share` at its design
/// flow, and now passes `ratio` of that. Friction goes with speed squared.
pub(super) fn kept(share: f64, ratio: f64) -> f64 {
    (1.0 - (1.0 - share) * ratio * ratio).max(0.3)
}

/// Mass and energy into and out of one part, kg/s and W. Heat is counted
/// from 298 K, and fuel brings its heating value less what stays unburnt.
#[derive(Clone, Debug, Serialize)]
pub struct Balance {
    pub part: String,
    pub mass_in: f64,
    pub mass_out: f64,
    pub power_in: f64,
    pub power_out: f64,
}

/// Gas leaving by a nozzle.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Jet {
    pub mass_flow: f64,
    /// m/s, K and Pa in the plane it leaves by.
    pub speed: f64,
    pub temperature: f64,
    pub pressure: f64,
    pub mach: f64,
    pub throat_mm2: f64,
    pub exit_mm2: f64,
    /// N, before taking off the drag of slowing the incoming air.
    pub gross_thrust: f64,
    pub choked: bool,
}

pub(super) struct Pass {
    /// The settings it was made with.
    pub at: Point,
    pub stations: Vec<(&'static str, Stream)>,
    pub jet: Jet,
    pub bypass_jet: Option<Jet>,
    pub fan_power: f64,
    pub shaft_power: f64,
    pub fuel: f64,
    pub reheat_fuel: f64,
    pub hp: Turbine,
    pub lp: Turbine,
    /// Static pressure of core and bypass where they meet, and their areas.
    pub mixer: Option<(f64, f64, (f64, f64))>,
    pub flight_speed: f64,
    pub balance: Vec<Balance>,
    pub ducts: Ducts,
}

pub(super) struct Cycle {
    pub model: GasModel,
    pub kind: Kind,
    pub v: Values,
}

impl Cycle {
    pub fn new(e: &Engine) -> Result<Cycle, String> {
        Ok(Cycle {
            model: e.gas,
            kind: e.kind,
            v: Values::of(e)?,
        })
    }
    pub fn gas(&self, s: Stream) -> Gas {
        Gas::new(self.model, s.burnt)
    }
    fn heat(&self, s: Stream) -> f64 {
        s.w * self.gas(s).h(s.t)
    }

    /// The design point's own settings.
    pub fn design_point(&self) -> Point {
        let v = &self.v;
        Point {
            w: v.mass_flow,
            breath: 1.0,
            fan_pr: v.fan_pr,
            fan_eff: 1.0,
            bypass: v.bypass,
            comp_pr: v.pressure_ratio / v.fan_pr,
            comp_eff: 1.0,
            t4: v.t4,
            exhaust: v.exhaust,
            core_speed: 1.0,
            fan_speed: 1.0,
            reheat: v.reheat,
        }
    }

    /// Air as the fan or compressor gets it.
    pub fn intake(&self, f: &Flight, w: f64) -> (Stream, Stream, f64) {
        let air = Gas::new(self.model, 0.0);
        let speed = f.mach * air.sound(f.temperature);
        let ram = speed * speed / 2.0;
        let h = air.h(f.temperature);
        let t = air.t_of_h(h + ram);
        let useful = air.t_of_h(h + ram * self.v.intake_eff);
        let p = f.pressure * ((air.phi(useful) - air.phi(f.temperature)) / air.r()).exp();
        // MIL-E-5008B's allowance for shock waves.
        let m = f.mach;
        let shocks = if m <= 1.0 {
            1.0
        } else if m < 5.0 {
            1.0 - 0.075 * (m - 1.0f64).powf(1.35)
        } else {
            800.0 / (m.powi(4) + 935.0)
        };
        let at = |t, p| Stream {
            w,
            t,
            p,
            burnt: 0.0,
        };
        (
            at(f.temperature, f.pressure),
            at(t, p * shocks * self.v.intake_pressure),
            speed,
        )
    }

    /// Pressure raised `ratio` times; also the work it takes, J/kg.
    pub fn compress(&self, s: Stream, ratio: f64, eff: f64) -> (Stream, f64) {
        let g = self.gas(s);
        let t = if self.v.polytropic {
            g.t_of_phi(g.phi(s.t) + g.r() * ratio.ln() / eff, s.t)
        } else {
            g.t_of_h(g.h(s.t) + (g.h(g.t_after(s.t, ratio)) - g.h(s.t)) / eff)
        };
        let out = Stream {
            t,
            p: s.p * ratio,
            ..s
        };
        (out, g.h(t) - g.h(s.t))
    }

    /// Gas giving up `work` J/kg to a turbine.
    fn expand(&self, s: Stream, work: f64, eff: f64) -> Result<Stream, String> {
        let g = self.gas(s);
        let left = g.h(s.t) - work;
        if left / (if self.v.polytropic { 1.0 } else { eff }) < g.h(200.0)
            || g.h(s.t) - work / eff < g.h(160.0)
        {
            return Err("the compressor needs more power than the gas can give the turbine".into());
        }
        let t = g.t_of_h(left);
        let ln = if self.v.polytropic {
            (g.phi(t) - g.phi(s.t)) / (eff * g.r())
        } else {
            (g.phi(g.t_of_h(g.h(s.t) - work / eff)) - g.phi(s.t)) / g.r()
        };
        Ok(Stream {
            t,
            p: s.p * ln.exp(),
            ..s
        })
    }

    /// Work from letting gas down to pressure `p`, J/kg.
    fn work_down_to(&self, s: Stream, p: f64, eff: f64) -> f64 {
        let g = self.gas(s);
        let ln = (p / s.p).ln();
        if self.v.polytropic {
            g.h(s.t) - g.h(g.t_of_phi(g.phi(s.t) + eff * g.r() * ln, s.t))
        } else {
            eff * (g.h(s.t) - g.h(g.t_after(s.t, p / s.p)))
        }
    }

    /// Two streams made one, at the pressure of the first.
    fn join(&self, a: Stream, b: Stream) -> Stream {
        if b.w <= 0.0 {
            return a;
        }
        let air = |s: Stream| match self.model {
            GasModel::Real => s.w / (1.0 + s.burnt),
            _ => s.w,
        };
        let burnt = (air(a) * a.burnt + air(b) * b.burnt) / (air(a) + air(b));
        let mut out = Stream {
            w: a.w + b.w,
            burnt,
            ..a
        };
        out.t = self.gas(out).t_of_h((self.heat(a) + self.heat(b)) / out.w);
        out
    }

    /// Fuel burnt in `s` until it is at `t`; also the fuel, kg/s.
    fn burn(&self, s: Stream, t: f64, eff: f64, keeps: f64) -> Result<(Stream, f64), String> {
        let mut more = fuel_for(s.burnt, s.t, t, self.v.fuel_heat * eff)?;
        if self.model == GasModel::AirStandard {
            let g = self.gas(s);
            more = (g.h(t) - g.h(s.t)) / (self.v.fuel_heat * eff);
        }
        let (air, adds) = match self.model {
            GasModel::Real => (s.w / (1.0 + s.burnt), 1.0),
            _ => (s.w, 0.0),
        };
        let out = Stream {
            w: s.w + adds * air * more,
            t,
            p: s.p * keeps,
            burnt: s.burnt + more,
        };
        Ok((out, air * more))
    }

    fn swallow(&self, s: Stream) -> f64 {
        s.w * (self.gas(s).r() * s.t).sqrt() / s.p
    }

    /// Which of the two streams, if either, enters the mixer at nearly the
    /// speed of sound, so that no more of it can pass.
    pub fn mixer_full(&self, p: &Pass) -> Option<&'static str> {
        let (_, _, (a, b)) = p.mixer?;
        let full = |id: &str, area: f64| {
            p.stations.iter().find(|s| s.0 == id).is_some_and(|(_, s)| {
                let g = self.gas(*s);
                s.w > 0.97 * area * g.flux(s.t, s.p, g.sonic(s.t))
            })
        };
        if full("13", b) {
            Some("the bypass air")
        } else {
            full("5", a).then_some("the core gas")
        }
    }

    fn nozzle(&self, s: Stream, outside: f64, keeps: f64) -> Result<Jet, String> {
        let g = self.gas(s);
        let p0 = s.p * keeps;
        if p0 <= outside * 1.000_001 {
            return Err(format!(
                "nothing is left to push the jet out: {:.1} kPa at the nozzle against {:.1} kPa outside",
                p0 / 1000.0,
                outside / 1000.0
            ));
        }
        let eff = self.v.nozzle_eff;
        let drop = eff * (g.h(s.t) - g.h(g.t_after(s.t, outside / p0)));
        let v = (2.0 * drop).sqrt();
        let t = g.t_of_h(g.h(s.t) - drop);
        let area = |t: f64, p: f64, v: f64| s.w * g.r() * t / (p * v);
        let choked = v > g.sound(t);
        let (mut v, mut t, mut p, mut throat) = (v, t, outside, 0.0);
        if choked {
            let vc = g.sonic(s.t);
            let used = vc * vc / 2.0;
            let tc = g.t_of_h(g.h(s.t) - used);
            let ideal = g.t_of_h(g.h(s.t) - used / eff);
            let pc = p0 * ((g.phi(ideal) - g.phi(s.t)) / g.r()).exp();
            throat = area(tc, pc, vc);
            if !self.v.diverging {
                (v, t, p) = (vc, tc, pc);
            }
        }
        let exit = area(t, p, v);
        Ok(Jet {
            mass_flow: s.w,
            speed: v,
            temperature: t,
            pressure: p,
            mach: v / g.sound(t),
            throat_mm2: 1e6 * if choked { throat } else { exit },
            exit_mm2: 1e6 * exit,
            gross_thrust: s.w * v + (p - outside) * exit,
            choked,
        })
    }

    /// Core and bypass meeting in a duct of constant area. Returns the
    /// mixture, the static pressures they arrive with, and their areas.
    #[allow(clippy::type_complexity)]
    fn mixer(
        &self,
        core: Stream,
        cold: Stream,
        built: Option<(f64, f64)>,
    ) -> Result<(Stream, (f64, f64, (f64, f64))), String> {
        let (g, c) = (self.gas(core), self.gas(cold));
        let (a, b, v, u) = if let Some((a, b)) = built {
            let fast = "the mixer is too small for the flow";
            let v = g.speed_for(core.t, core.p, core.w / a).ok_or(fast)?;
            let u = c.speed_for(cold.t, cold.p, cold.w / b).ok_or(fast)?;
            (a, b, v, u)
        } else {
            let v = speed_at(&g, core.t, self.v.mixer_mach);
            let p = g.moving(core.t, core.p, v).1;
            if cold.p <= p * 1.0001 {
                return Err(format!(
                    "the bypass air ({:.0} kPa) cannot enter the mixer against the core gas ({:.0} kPa): raise the fan's pressure ratio or lower the bypass ratio",
                    cold.p / 1000.0,
                    p / 1000.0
                ));
            }
            let still = c.t_after(cold.t, p / cold.p);
            let u = (2.0 * (c.h(cold.t) - c.h(still))).sqrt();
            if u >= c.sound(still) {
                return Err("the bypass air enters the mixer faster than sound: lower the fan's pressure ratio or raise the bypass ratio".into());
            }
            (
                core.w / g.flux(core.t, core.p, v),
                cold.w / c.flux(cold.t, cold.p, u),
                v,
                u,
            )
        };
        let (p1, p2) = (g.moving(core.t, core.p, v).1, c.moving(cold.t, cold.p, u).1);
        let push = p1 * a + core.w * v + p2 * b + cold.w * u;
        let mut out = self.join(core, cold);
        let m = self.gas(out);
        // Static state that carries this mass, heat and momentum.
        let state = |x: f64| {
            let t = m.t_of_h(m.h(out.t) - x * x / 2.0);
            (t, out.w * m.r() * t / ((a + b) * x))
        };
        let (mut lo, mut hi) = (1.0, m.sonic(out.t));
        if state(hi).1 * (a + b) + out.w * hi > push {
            return Err("the mixed gas would choke in the mixer".into());
        }
        for _ in 0..60 {
            let mid = (lo + hi) / 2.0;
            if state(mid).1 * (a + b) + out.w * mid > push {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let (t, p) = state(lo);
        out.p = p * ((m.phi(out.t) - m.phi(t)) / m.r()).exp() * self.v.mixer_pressure;
        Ok((out, (p1, p2, (a, b))))
    }

    pub fn pass(&self, f: &Flight, at: &Point, built: Option<&Sizes>) -> Result<Pass, String> {
        let v = &self.v;
        let (outside, mut face, speed) = self.intake(f, at.w);
        face.p *= kept(v.intake_pressure, at.breath) / v.intake_pressure;
        let mut ducts = Ducts::default();
        let over = |now: f64, then: fn(&Ducts) -> f64| {
            built.map_or(1.0, |b| now / then(&b.ducts).max(1e-12))
        };
        let mut stations = vec![("0", outside), ("2", face)];
        let mut balance: Vec<Balance> = Vec::new();
        let mut note = |part: &str, ins: &[Stream], outs: &[Stream], fuel: f64, power: f64| {
            let sum = |s: &[Stream]| {
                (
                    s.iter().map(|s| s.w).sum::<f64>(),
                    s.iter().map(|s| self.heat(*s)).sum::<f64>(),
                )
            };
            let ((mi, hi), (mo, ho)) = (sum(ins), sum(outs));
            let burns = if part == "afterburner" {
                v.ab_eff
            } else {
                v.burner_eff
            };
            balance.push(Balance {
                part: part.into(),
                mass_in: mi
                    + if self.model == GasModel::Real {
                        fuel
                    } else {
                        0.0
                    },
                mass_out: mo,
                power_in: hi + fuel * v.fuel_heat * burns + power.max(0.0),
                power_out: ho + (-power).max(0.0),
            });
        };
        // A turbine away from its best speed for the work it does.
        let turbine_eff = |eff: f64, speed: f64, work: f64, design: Option<Turbine>| match design {
            Some(d) if d.work > 0.0 => {
                let off = speed / (work.max(1.0) / d.work).sqrt() - 1.0;
                eff * (1.0 - off * off).max(0.3)
            }
            _ => eff,
        };

        let mut fan_power = 0.0;
        let mut core = face;
        let mut cold = None;
        if self.kind.has_bypass() || self.kind == Kind::ElectricFan {
            let (out, work) = self.compress(face, at.fan_pr, (v.fan_eff * at.fan_eff).min(1.0));
            fan_power = work * face.w;
            note("fan", &[face], &[out], 0.0, fan_power);
            core = out;
            if self.kind.has_bypass() {
                let round = Stream {
                    w: at.w * at.bypass / (1.0 + at.bypass),
                    ..out
                };
                core.w = at.w - round.w;
                cold = Some(round);
                stations.push(("13", round));
                stations.push(("21", core));
            } else {
                stations.push(("7", out));
            }
        }
        let (mut fuel, mut shaft_power) = (0.0, 0.0);
        let (mut hp, mut lp) = (Turbine::default(), Turbine::default());
        let mut bled = None;
        if self.kind.has_core() {
            let (three, work) =
                self.compress(core, at.comp_pr, (v.comp_eff * at.comp_eff).min(1.0));
            let comp_power = work * core.w;
            note("compressor", &[core], &[three], 0.0, comp_power);
            stations.push(("3", three));
            let share = |x: f64| Stream {
                w: three.w * x,
                ..three
            };
            let to_burn = share(1.0 - v.bleed - v.vane_cooling - v.rotor_cooling);
            bled = Some(share(v.bleed));
            ducts.burner = self.swallow(to_burn);
            let keeps = kept(v.burner_pressure, over(ducts.burner, |d| d.burner));
            let (four, burnt) = self.burn(to_burn, at.t4, v.burner_eff, keeps)?;
            fuel = burnt;
            note("combustor", &[to_burn], &[four], burnt, 0.0);
            stations.push(("4", four));
            let rotor = self.join(four, share(v.vane_cooling));
            note(
                "vane cooling",
                &[four, share(v.vane_cooling)],
                &[rotor],
                0.0,
                0.0,
            );
            stations.push(("41", rotor));
            let need = comp_power / v.shaft_eff + v.offtake;
            let work = need / rotor.w;
            let eff = turbine_eff(v.turb_eff, at.core_speed, work, built.map(|b| b.hp));
            let mut out = self.expand(rotor, work, eff)?;
            hp = Turbine {
                swallow: self.swallow(rotor),
                ratio: rotor.p / out.p,
                work,
            };
            note("turbine", &[rotor], &[out], 0.0, -need);
            let cool = share(v.rotor_cooling);
            let mixed = self.join(out, cool);
            note("rotor cooling", &[out, cool], &[mixed], 0.0, 0.0);
            out = mixed;
            if self.kind.has_bypass() || self.kind.has_power_turbine() {
                stations.push(("45", out));
                let work = if self.kind.has_bypass() {
                    fan_power / v.shaft_eff / out.w
                } else {
                    let p = at.exhaust * f.pressure;
                    if p >= out.p {
                        return Err(
                            "the gas reaches the power turbine with no pressure left to drive it"
                                .into(),
                        );
                    }
                    self.work_down_to(out, p, v.power_eff)
                };
                let eff = turbine_eff(v.power_eff, at.fan_speed, work, built.map(|b| b.lp));
                // Behind a power turbine the pressure is what is known.
                let work = if self.kind.has_power_turbine() {
                    self.work_down_to(out, at.exhaust * f.pressure, eff)
                } else {
                    work
                };
                let end = self.expand(out, work, eff)?;
                lp = Turbine {
                    swallow: self.swallow(out),
                    ratio: out.p / end.p,
                    work,
                };
                note("power turbine", &[out], &[end], 0.0, -work * out.w);
                if self.kind.has_power_turbine() {
                    shaft_power = work * out.w * v.shaft_eff;
                }
                out = end;
            }
            stations.push(("5", out));
            core = out;
        }
        if self.kind == Kind::Ramjet {
            ducts.burner = self.swallow(face);
            let keeps = kept(v.burner_pressure, over(ducts.burner, |d| d.burner));
            let (four, burnt) = self.burn(face, at.t4, v.burner_eff, keeps)?;
            fuel = burnt;
            note("combustor", &[face], &[four], burnt, 0.0);
            stations.push(("4", four));
            core = four;
        }
        let mut mixer = None;
        if self.kind == Kind::MixedTurbofan
            && let Some(round) = cold.take()
        {
            let (out, how) = self.mixer(core, round, built.and_then(|b| b.mixer))?;
            note("mixer", &[core, round], &[out], 0.0, 0.0);
            stations.push(("6", out));
            mixer = Some(how);
            core = out;
        }
        let mut reheat_fuel = 0.0;
        if v.reheat.is_some() {
            let before = core;
            if let Some(t) = at.reheat {
                (core, reheat_fuel) = self.burn(before, t, v.ab_eff, v.ab_pressure)?;
            } else {
                core.p *= v.ab_dry;
            }
            note("afterburner", &[before], &[core], reheat_fuel, 0.0);
            stations.push(("7", core));
        }
        ducts.nozzle = self.swallow(core);
        ducts.bypass = cold.map_or(0.0, |c| self.swallow(c));
        // Lit, the nozzle opens to match the flow.
        let ratio = if at.reheat.is_some() {
            1.0
        } else {
            over(ducts.nozzle, |d| d.nozzle)
        };
        let jet = self.nozzle(core, f.pressure, kept(v.nozzle_pressure, ratio))?;
        let keeps = kept(v.nozzle_pressure, over(ducts.bypass, |d| d.bypass));
        let bypass_jet = cold
            .map(|c| self.nozzle(c, f.pressure, keeps))
            .transpose()?;

        // The whole engine, from the free air to the jets.
        let moving = |s: Stream, j: &Jet| {
            j.mass_flow * (self.gas(s).h(j.temperature) + j.speed * j.speed / 2.0)
        };
        let gone = bled.map_or(0.0, |b| b.w);
        let lost = if self.kind.has_core() {
            let turbines =
                hp.work * stations_flow(&stations, "41") + lp.work * stations_flow(&stations, "45");
            let compressors: f64 = fan_power
                + stations_flow(&stations, "3")
                    * (self.gas(outside).h(stations_t(&stations, "3"))
                        - self.gas(outside).h(if self.kind.has_bypass() {
                            stations_t(&stations, "21")
                        } else {
                            face.t
                        }));
            turbines - compressors - shaft_power
        } else {
            0.0
        };
        balance.push(Balance {
            part: "whole engine".into(),
            mass_in: at.w
                + if self.model == GasModel::Real {
                    fuel + reheat_fuel
                } else {
                    0.0
                },
            mass_out: jet.mass_flow + bypass_jet.map_or(0.0, |j| j.mass_flow) + gone,
            power_in: self.heat(outside)
                + at.w * speed * speed / 2.0
                + v.fuel_heat * (fuel * v.burner_eff + reheat_fuel * v.ab_eff)
                + if self.kind == Kind::ElectricFan {
                    fan_power
                } else {
                    0.0
                },
            // What the shafts lose to friction and pumps leaves as well.
            power_out: moving(core, &jet)
                + cold.zip(bypass_jet).map_or(0.0, |(c, j)| moving(c, &j))
                + bled.map_or(0.0, |b| self.heat(b))
                + shaft_power
                + lost,
        });
        Ok(Pass {
            at: *at,
            stations,
            jet,
            bypass_jet,
            fan_power,
            shaft_power,
            fuel,
            reheat_fuel,
            hp,
            lp,
            mixer,
            flight_speed: speed,
            balance,
            ducts,
        })
    }
}

fn stations_flow(s: &[(&'static str, Stream)], id: &str) -> f64 {
    s.iter().find(|x| x.0 == id).map_or(0.0, |x| x.1.w)
}
fn stations_t(s: &[(&'static str, Stream)], id: &str) -> f64 {
    s.iter().find(|x| x.0 == id).map_or(0.0, |x| x.1.t)
}

/// Speed at Mach number `m` of a flow from rest at `t0`.
pub(super) fn speed_at(g: &Gas, t0: f64, m: f64) -> f64 {
    let mut v = m * g.sound(t0);
    for _ in 0..50 {
        let t = g.t_of_h(g.h(t0) - v * v / 2.0);
        v += 0.7 * (m * g.sound(t) - v);
    }
    v
}

/// The gas at one place in the engine.
#[derive(Clone, Debug, Serialize)]
pub struct Station {
    pub id: String,
    pub what: String,
    pub mass_flow: f64,
    /// Brought to rest: K and Pa.
    pub total_temperature: f64,
    pub total_pressure: f64,
    /// As it moves: K, Pa and m/s.
    pub temperature: f64,
    pub pressure: f64,
    pub speed: f64,
    pub mach: f64,
    pub area_mm2: f64,
    /// Whether speed and area rest on a measured or given area, or on an
    /// assumed Mach number.
    pub speed_from: From,
    /// Fuel burnt so far, kg per kg of air.
    pub fuel_air_ratio: f64,
}

/// What an engine does at one moment. Every figure not in `inputs` is
/// worked out from those that are.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub kind: Kind,
    pub flight: Flight,
    pub flight_speed: f64,
    pub inputs: Vec<Figure>,
    pub stations: Vec<Station>,
    pub jets: Vec<Jet>,
    /// N, net: jets less the drag of taking the air in, plus the propeller.
    pub thrust: f64,
    pub gross_thrust: f64,
    pub ram_drag: f64,
    pub propeller_thrust: Option<f64>,
    /// N for each kg/s of air.
    pub specific_thrust: f64,
    /// kg/s.
    pub fuel_flow: f64,
    pub reheat_fuel_flow: f64,
    /// Fuel for thrust, in g/(kN s) and lb/(lbf h).
    pub sfc: Option<f64>,
    pub sfc_lb_lbf_h: Option<f64>,
    /// W, at the output shaft, or into an electric fan.
    pub shaft_power: f64,
    pub electric_power: Option<f64>,
    /// Fuel for shaft power, g/(kW h).
    pub shaft_sfc: Option<f64>,
    /// Fuel (or electricity) into jet and shaft power, that into work on the
    /// aircraft, and both together. Zero at rest, where no work is done.
    pub thermal_efficiency: f64,
    pub propulsive_efficiency: f64,
    pub overall_efficiency: f64,
    /// J taken from each kg of gas by the first turbine and by the second.
    pub turbine_work: [f64; 2],
    pub balance: Vec<Balance>,
    /// How the maps are being used, away from the design point.
    pub matched: Option<Match>,
    pub notes: Vec<String>,
}

impl Report {
    pub fn station(&self, id: &str) -> Option<&Station> {
        self.stations.iter().find(|s| s.id == id)
    }
}

/// The areas the engine must have to do what `p` says.
pub(super) fn sizes(c: &Cycle, e: &Engine, p: &Pass) -> Sizes {
    let mut areas = Vec::new();
    for (id, s) in &p.stations {
        if *id == "0" {
            continue;
        }
        let g = c.gas(*s);
        let area = e.known(&format!("area_{id}")).map_or_else(
            || {
                let m = e.value(&format!("mach_{id}")).unwrap_or(0.4);
                s.w / g.flux(s.t, s.p, speed_at(&g, s.t, m))
            },
            |a| a * 1e-6,
        );
        areas.push((*id, area));
    }
    Sizes {
        nozzle: p.jet.throat_mm2 * 1e-6,
        bypass_nozzle: p.bypass_jet.map_or(0.0, |j| j.throat_mm2 * 1e-6),
        mixer: p.mixer.map(|m| m.2),
        hp: p.hp,
        lp: p.lp,
        areas,
        ducts: p.ducts,
    }
}

/// Thrust of a propeller given `power` W, of which `quality` does what an
/// ideal one would (momentum theory).
fn propeller(power: f64, quality: f64, diameter: f64, density: f64, speed: f64) -> f64 {
    let disc = std::f64::consts::PI * diameter * diameter / 4.0;
    let thrust = |push: f64| 2.0 * density * disc * push * (speed + push);
    let (mut lo, mut hi) = (0.0, 1000.0);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if thrust(mid) * (speed + mid) < power * quality {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    thrust(lo)
}

pub(super) fn report(
    c: &Cycle,
    e: &Engine,
    f: &Flight,
    p: Pass,
    built: &Sizes,
    matched: Option<Match>,
) -> Report {
    let v = &c.v;
    let mut notes = Vec::new();
    let mut used = v.used.clone();
    let mut stations = Vec::new();
    for (id, s) in &p.stations {
        let g = c.gas(*s);
        let area = built.areas.iter().find(|a| a.0 == *id).map(|a| a.1);
        let known = e.inputs.get(&format!("area_{id}"));
        let (area, speed) = match area {
            None => (
                s.w / (f.pressure / (g.r() * f.temperature) * p.flight_speed),
                p.flight_speed,
            ),
            Some(a) => {
                used.push(if known.is_some() {
                    format!("area_{id}")
                } else {
                    format!("mach_{id}")
                });
                let v = g.speed_for(s.t, s.p, s.w / a).unwrap_or_else(|| {
                    notes.push(format!(
                        "station {id}: {:.0} mm2 is too small for {:.4} kg/s; the flow would choke there",
                        a * 1e6,
                        s.w
                    ));
                    g.sonic(s.t)
                });
                (a, v)
            }
        };
        let (t, pr) = if *id == "0" {
            (s.t, s.p)
        } else {
            g.moving(s.t, s.p, speed)
        };
        let air = c.intake(f, s.w).1;
        stations.push(Station {
            id: (*id).into(),
            what: STATIONS
                .iter()
                .find(|x| x.0 == *id)
                .map_or("", |x| x.1)
                .into(),
            mass_flow: s.w,
            total_temperature: if *id == "0" { air.t } else { s.t },
            total_pressure: if *id == "0" {
                let g = c.gas(*s);
                s.p * ((g.phi(air.t) - g.phi(s.t)) / g.r()).exp()
            } else {
                s.p
            },
            temperature: t,
            pressure: pr,
            speed,
            mach: speed / g.sound(t),
            area_mm2: if area.is_finite() { area * 1e6 } else { 0.0 },
            speed_from: if *id == "0" {
                From::Given
            } else {
                known.map_or(From::Assumed, |k| k.from)
            },
            fuel_air_ratio: s.burnt,
        });
    }
    let mut jets = vec![p.jet];
    jets.extend(p.bypass_jet);
    let last = p.stations.last().map_or(0.0, |s| s.1.burnt);
    for (j, id) in jets.iter().zip(["9", "19"]) {
        let g = Gas::new(c.model, if id == "9" { last } else { 0.0 });
        let total = g.t_of_h(g.h(j.temperature) + j.speed * j.speed / 2.0);
        stations.push(Station {
            id: id.into(),
            what: STATIONS
                .iter()
                .find(|x| x.0 == id)
                .map_or("", |x| x.1)
                .into(),
            mass_flow: j.mass_flow,
            total_temperature: total,
            total_pressure: j.pressure * ((g.phi(total) - g.phi(j.temperature)) / g.r()).exp(),
            temperature: j.temperature,
            pressure: j.pressure,
            speed: j.speed,
            mach: j.mach,
            area_mm2: j.exit_mm2,
            // Follows from the pressure outside, not from an assumption.
            speed_from: From::Given,
            fuel_air_ratio: if id == "9" { last } else { 0.0 },
        });
        if matched.is_none()
            && let Some(a) = e.inputs.get(&format!("area_{id}"))
        {
            used.push(format!("area_{id}"));
            let off = a.value / j.throat_mm2 - 1.0;
            if off.abs() > 0.05 {
                notes.push(format!(
                    "the {} nozzle is {:.0} mm2, but this cycle needs {:.0} mm2: as built it would run {}",
                    if id == "9" { "main" } else { "bypass" },
                    a.value,
                    j.throat_mm2,
                    if off < 0.0 {
                        "closer to surge and hotter"
                    } else {
                        "with less pressure and less thrust"
                    }
                ));
            }
        }
    }
    let gross: f64 = jets.iter().map(|j| j.gross_thrust).sum();
    let w = p.stations[0].1.w;
    let ram_drag = w * p.flight_speed;
    let density = f.pressure / (Gas::new(c.model, 0.0).r() * f.temperature);
    let mut propeller_thrust = None;
    if e.kind == Kind::Turboprop {
        if let Some(d) = e.known("propeller_diameter") {
            used.push("propeller_diameter".into());
            used.push("propeller_quality".into());
            let q = e.value("propeller_quality").unwrap_or(0.8);
            propeller_thrust = Some(propeller(p.shaft_power, q, d, density, p.flight_speed));
        } else {
            notes.push(
                "thrust is the jet's alone: the propeller's needs a propeller_diameter".into(),
            );
        }
    }
    let thrust = gross - ram_drag + propeller_thrust.unwrap_or(0.0);
    let fuel = p.fuel + p.reheat_fuel;
    // Jet power counts what pressure at the exit still does behind it.
    let jet_power: f64 = jets
        .iter()
        .map(|j| j.gross_thrust.powi(2) / j.mass_flow / 2.0)
        .sum::<f64>()
        - w * p.flight_speed.powi(2) / 2.0;
    let electric = (e.kind == Kind::ElectricFan).then(|| p.fan_power / v.motor_eff);
    let spent = electric.unwrap_or(fuel * v.fuel_heat);
    let made = jet_power + p.shaft_power;
    let work = thrust * p.flight_speed;
    if e.kind != Kind::ElectricFan && v.t4 > 2000.0 {
        notes.push(
            "above about 2000 K the gas starts to break up, which takes heat this does not count"
                .into(),
        );
    }
    if let Some(s) = stations.iter().find(|s| s.id == "3")
        && s.total_temperature > 950.0
    {
        notes.push(format!(
            "the compressor delivers air at {:.0} K, hotter than usual compressor alloys stand for long",
            s.total_temperature
        ));
    }
    if thrust <= 0.0 && e.kind != Kind::Turboshaft {
        notes.push("the jet leaves no faster than the air came in: there is no thrust".into());
    }
    let per_thrust = (fuel > 0.0 && thrust > 0.0).then(|| fuel / thrust);
    used.sort();
    used.dedup();
    Report {
        kind: e.kind,
        flight: *f,
        flight_speed: p.flight_speed,
        inputs: used.iter().filter_map(|n| e.figure(n)).collect(),
        stations,
        thrust,
        gross_thrust: gross,
        ram_drag,
        propeller_thrust,
        specific_thrust: thrust / w,
        fuel_flow: fuel,
        reheat_fuel_flow: p.reheat_fuel,
        sfc: per_thrust.map(|x| x * 1e6),
        sfc_lb_lbf_h: per_thrust.map(|x| x * 3600.0 * 9.80665),
        shaft_power: if electric.is_some() {
            p.fan_power
        } else {
            p.shaft_power
        },
        electric_power: electric,
        shaft_sfc: (p.shaft_power > 0.0).then(|| fuel * 3.6e9 / p.shaft_power),
        thermal_efficiency: made / spent,
        propulsive_efficiency: if made > 0.0 { work / made } else { 0.0 },
        overall_efficiency: work / spent,
        turbine_work: [p.hp.work, p.lp.work],
        balance: p.balance,
        jets,
        matched,
        notes,
    }
}

/// The engine as designed, with electric fan power turned into pressure.
pub(super) fn settled(e: &Engine, f: &Flight) -> Result<Engine, String> {
    let (Kind::ElectricFan, None, Some(power)) =
        (e.kind, e.known("fan_pressure_ratio"), e.known("fan_power"))
    else {
        return Ok(e.clone());
    };
    let c = Cycle::new(e)?;
    let face = c.intake(f, c.v.mass_flow).1;
    let (mut lo, mut hi) = (1.0, 10.0);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if c.compress(face, mid, c.v.fan_eff).1 * face.w < power {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let mut e = e.clone();
    e.set("fan_pressure_ratio", lo, From::Assumed);
    Ok(e)
}

/// The engine at its design point, working in the air of `f`.
pub fn design(e: &Engine, f: &Flight) -> Result<Report, String> {
    let e = settled(e, f)?;
    let c = Cycle::new(&e)?;
    let p = c.pass(f, &c.design_point(), None)?;
    let built = sizes(&c, &e, &p);
    Ok(report(&c, &e, f, p, &built, None))
}
