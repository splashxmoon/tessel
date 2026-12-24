//! Blade rows on their mean line.
//!
//! Each row is judged at one radius, half way between hub and tip: the
//! velocities the air meets the blades with and leaves them with, the work
//! that turning does, and an estimate of what is lost on the way.
//!
//! Angles are in degrees from the axis. For a compressor rotor they are
//! positive when the blade leans against the rotation, for vanes when they
//! send the flow the way the rotor turns. For a turbine rotor the way in is
//! positive with the rotation and the way out positive against it, as the
//! gas turns through the axis on its way.
//!
//! Losses: Lieblein's wake thickness and Howell's end-wall and secondary
//! drag for axial compressors; the usual impeller set (Coppage, Jansen,
//! Daily and Nece, Oh) for centrifugal ones; Soderberg for turbines. All
//! grow at small Reynolds numbers, which is what makes hobby engines poor.

use super::From;
use super::gas::Gas;
use crate::engineering;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// One ring of blades or vanes. Lengths in mm, angles in degrees.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Blades {
    pub blades: f64,
    /// Radii where the flow comes in, and where it goes out.
    pub hub_in: f64,
    pub tip_in: f64,
    pub hub_out: f64,
    pub tip_out: f64,
    /// Of the blade's middle line at its two ends, at half height.
    pub angle_in: f64,
    pub angle_out: f64,
    pub chord: f64,
    /// Between the blade tips and the casing.
    #[serde(default)]
    pub gap: f64,
    /// The angles are the flow's own, not the metal's: no deviation is added.
    #[serde(default)]
    pub flow_angles: bool,
    /// Loss coefficient to use in place of the estimate: of the inlet
    /// dynamic head for compressors, of the exit's energy for turbines.
    #[serde(default)]
    pub loss: Option<f64>,
}

impl Blades {
    fn area(hub: f64, tip: f64) -> f64 {
        PI * (tip * tip - hub * hub) * 1e-6
    }
    pub fn area_in(&self) -> f64 {
        Self::area(self.hub_in, self.tip_in)
    }
    pub fn area_out(&self) -> f64 {
        Self::area(self.hub_out, self.tip_out)
    }
    fn radius_in(&self) -> f64 {
        (self.hub_in + self.tip_in) / 2000.0
    }
    fn radius_out(&self) -> f64 {
        (self.hub_out + self.tip_out) / 2000.0
    }
    /// Mean blade height, m.
    fn height(&self) -> f64 {
        (self.tip_in - self.hub_in + self.tip_out - self.hub_out) / 2000.0
    }
    /// Chord over spacing at half height.
    pub fn solidity(&self) -> f64 {
        self.chord * 1e-3 * self.blades / (PI * (self.radius_in() + self.radius_out()))
    }
    fn check(&self) -> Result<(), String> {
        let sound = self.blades >= 1.0
            && self.chord > 0.0
            && self.hub_in >= 0.0
            && self.tip_in > self.hub_in
            && self.hub_out >= 0.0
            && self.tip_out > self.hub_out
            && self.gap >= 0.0
            && self.angle_in.abs() < 89.0
            && self.angle_out.abs() < 89.0;
        if sound {
            Ok(())
        } else {
            Err(
                "a blade row needs blades, a chord, tips outside hubs, and angles below 89 degrees"
                    .into(),
            )
        }
    }
}

/// A centrifugal impeller and its diffuser. Lengths in mm.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Impeller {
    pub blades: f64,
    /// Radii of the eye, and of the wheel.
    pub hub: f64,
    pub eye: f64,
    pub rim: f64,
    /// Of the passage at the rim.
    pub width: f64,
    /// At the eye's outer edge, from the axis.
    pub angle_in: f64,
    /// At the rim, from the radius, against the rotation.
    pub backsweep: f64,
    #[serde(default)]
    pub gap: f64,
    /// Whirl at the rim over the blades'; None for Wiesner's estimate.
    #[serde(default)]
    pub slip: Option<f64>,
    /// Work put in over work done on the flow; None for an estimate.
    #[serde(default)]
    pub power_input: Option<f64>,
    /// Isentropic, whole stage; None for an estimate.
    #[serde(default)]
    pub efficiency: Option<f64>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// A rotor and the vanes behind it.
    Axial {
        rotor: Blades,
        #[serde(default)]
        stator: Option<Blades>,
    },
    Centrifugal(Impeller),
    /// Vanes and the rotor behind them.
    Turbine {
        vanes: Blades,
        rotor: Blades,
    },
}

/// Flow as a stage gets it: kg/s, total K and Pa, whirl in degrees.
#[derive(Clone, Copy, Debug)]
pub struct Inflow {
    pub gas: Gas,
    pub flow: f64,
    pub temperature: f64,
    pub pressure: f64,
    pub whirl: f64,
}

/// Speeds (m/s) and angles (degrees) at half height.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Triangle {
    pub axial: f64,
    pub blade: f64,
    pub whirl: f64,
    pub absolute: f64,
    pub relative: f64,
    pub flow_angle: f64,
    pub relative_angle: f64,
}

/// What one stage does.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Row {
    pub name: String,
    /// fan, compressor, centrifugal, turbine or power turbine.
    pub kind: String,
    /// Work over blade speed squared.
    pub loading: f64,
    /// Axial speed over blade speed.
    pub flow: f64,
    /// Lieblein's diffusion factor; above 0.6 blades stall.
    pub diffusion: Option<f64>,
    /// Relative to the blade tips, where the flow comes in.
    pub tip_mach: f64,
    /// Isentropic, total to total.
    pub efficiency: f64,
    /// J/kg, put in or taken out.
    pub work: f64,
    /// Above 1 for compressors; in over out for turbines.
    pub pressure_ratio: f64,
    pub temperature_out: f64,
    pub pressure_out: f64,
    pub reaction: f64,
    /// Relative speed out over in; below 0.72 the flow tends to break away.
    pub de_haller: Option<f64>,
    /// Flow angle less blade angle where they meet, degrees.
    pub incidence: f64,
    pub entry: Triangle,
    pub exit: Triangle,
    /// Where the energy goes, as shares of the work.
    pub losses: Vec<(String, f64)>,
    /// Of the rotor blades' metal, K, and the pull at their roots, MPa.
    pub metal: Option<f64>,
    pub root_stress: Option<f64>,
    pub warnings: Vec<String>,
    /// Angle the flow leaves with, for the next stage.
    #[serde(skip)]
    pub whirl_out: f64,
}

fn viscosity(t: f64) -> f64 {
    1.716e-5 * (t / 273.15).powf(1.5) * 383.55 / (t + 110.4)
}
fn tan(deg: f64) -> f64 {
    deg.to_radians().tan()
}
fn cos(deg: f64) -> f64 {
    deg.to_radians().cos()
}
fn angle(across: f64, along: f64) -> f64 {
    across.atan2(along).to_degrees()
}

/// Flow through an opening, some of its energy lost: `loss` is the part of
/// the exit's kinetic energy. Speed, temperature and pressure, and whether
/// the opening is too small, in which case they are those of the most it
/// passes.
fn through(g: &Gas, t0: f64, p0: f64, flux: f64, loss: f64) -> (f64, f64, f64, bool) {
    let at = |v: f64| {
        let e = v * v / 2.0;
        let t = g.t_of_h(g.h(t0) - e);
        let ideal = g.t_of_h(g.h(t0) - e * (1.0 + loss));
        (t, p0 * ((g.phi(ideal) - g.phi(t0)) / g.r()).exp())
    };
    let passes = |v: f64| {
        let (t, p) = at(v);
        p / (g.r() * t) * v
    };
    let (mut a, mut b) = (0.0, g.sonic(t0));
    for _ in 0..50 {
        let (x, y) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
        if passes(x) < passes(y) {
            a = x;
        } else {
            b = y;
        }
    }
    let top = (a + b) / 2.0;
    if passes(top) < flux {
        let (t, p) = at(top);
        return (top, t, p, true);
    }
    let (mut lo, mut hi) = (0.0, top);
    for _ in 0..50 {
        let mid = (lo + hi) / 2.0;
        if passes(mid) < flux {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let (t, p) = at(lo);
    (lo, t, p, false)
}

/// What a compressor cascade does to the flow relative to it.
struct Cascade {
    /// Loss of total pressure over the inlet's dynamic head: along the
    /// blades, at the walls and tips, in shocks.
    losses: [f64; 3],
    diffusion: f64,
}

/// `b1`, `b2`: flow angles; `mach`: at half height and at the tip.
fn cascade(b: &Blades, b1: f64, b2: f64, stray: f64, reynolds: f64, mach: [f64; 2]) -> Cascade {
    let s = b.solidity();
    let turn = tan(b1) - tan(b2);
    let diffusion = 1.0 - cos(b1) / cos(b2) + cos(b1) * turn.abs() / (2.0 * s);
    let peak = cos(b2) / cos(b1) * (1.12 + 0.61 * cos(b1).powi(2) / s * turn.max(0.0));
    let wake = 0.004 / (1.0 - 1.17 * peak.clamp(1.0, 2.2).ln()).max(0.08);
    let small = (2e5 / reynolds.max(1e3)).powf(0.2).max(1.0);
    let along = 2.0 * wake * s / cos(b2)
        * (cos(b1) / cos(b2)).powi(2)
        * (1.0 + (stray / 8.0).powi(2)).min(8.0)
        * small;
    let mean = angle((tan(b1) + tan(b2)) / 2.0, 1.0);
    let lift = 2.0 / s * cos(mean) * turn.abs();
    let h = b.height();
    let spacing = b.chord * 1e-3 / s;
    let drag = (0.020 * spacing / h + 0.018 * lift * lift) * small
        + 0.29 * b.gap * 1e-3 / h * lift.powf(1.5);
    let walls = drag * s * cos(b1).powi(2) / cos(mean).powi(3);
    // A normal shock at each of the two radii, as a share of the head.
    let shock = |m: f64| {
        if m <= 1.0 {
            return 0.0;
        }
        let q = m * m;
        let after = (1.2 * q / (1.0 + 0.2 * q)).powf(3.5) * (6.0 / (7.0 * q - 1.0)).powf(2.5);
        (1.0 - after) / (1.0 - (1.0 + 0.2 * q).powf(-3.5))
    };
    Cascade {
        losses: [along, walls, (shock(mach[0]) + shock(mach[1])) / 2.0],
        diffusion,
    }
}

/// Carter's rule: how much less than the blade the flow is turned.
fn deviation(b: &Blades) -> f64 {
    if b.flow_angles {
        return 0.0;
    }
    let camber = b.angle_in - b.angle_out;
    (0.23 + b.angle_out / 500.0) * camber / b.solidity().max(0.2).sqrt()
}

impl Stage {
    pub fn check(&self) -> Result<(), String> {
        match self {
            Stage::Axial { rotor, stator } => {
                rotor.check()?;
                stator.map_or(Ok(()), |s| s.check())
            }
            Stage::Turbine { vanes, rotor } => {
                vanes.check()?;
                rotor.check()
            }
            Stage::Centrifugal(i) => {
                if i.blades >= 2.0
                    && i.hub >= 0.0
                    && i.eye > i.hub
                    && i.rim > i.eye
                    && i.width > 0.0
                    && i.angle_in.abs() < 89.0
                    && i.backsweep.abs() < 80.0
                {
                    Ok(())
                } else {
                    Err("an impeller needs at least two blades, and hub, eye and rim radii that grow in that order".into())
                }
            }
        }
    }

    /// The stage turning at `rpm`. `work_done` is the share of the ideal
    /// work left by the slow layers at the walls, falling from about 0.98 in
    /// a first stage to 0.83 in a late one.
    pub fn run(
        &self,
        name: &str,
        inflow: &Inflow,
        rpm: f64,
        work_done: f64,
    ) -> Result<Row, String> {
        self.check()?;
        if !(rpm > 0.0 && rpm.is_finite() && inflow.flow > 0.0) {
            return Err(format!("{name}: needs a shaft speed and a flow above zero"));
        }
        let mut row = match self {
            Stage::Axial { rotor, stator } => axial(rotor, stator.as_ref(), inflow, rpm, work_done),
            Stage::Centrifugal(i) => centrifugal(i, inflow, rpm),
            Stage::Turbine { vanes, rotor } => turbine(vanes, rotor, inflow, rpm),
        };
        row.name = name.into();
        if !(row.pressure_ratio.is_finite() && row.work.is_finite()) {
            return Err(format!(
                "{name}: no steady flow fits these blades at this speed"
            ));
        }
        Ok(row)
    }
}

fn axial(b: &Blades, stator: Option<&Blades>, i: &Inflow, rpm: f64, work_done: f64) -> Row {
    let g = &i.gas;
    let turns = rpm * PI / 30.0;
    let mut warnings = Vec::new();
    let (u1, u2) = (turns * b.radius_in(), turns * b.radius_out());
    let (v1, t1, p1, tight) = through(
        g,
        i.temperature,
        i.pressure,
        i.flow / (b.area_in() * cos(i.whirl)),
        0.0,
    );
    if tight {
        warnings.push("choked: more air is asked for than the entry passes".into());
    }
    let ax1 = v1 * cos(i.whirl);
    let wh1 = v1 * i.whirl.to_radians().sin();
    let b1 = angle(u1 - wh1, ax1);
    let w1 = ax1.hypot(u1 - wh1);
    let sound = g.sound(t1);
    let tip_u = turns * b.tip_in / 1000.0;
    // Whirl falls off with radius in a free vortex.
    let tip_wh = wh1 * b.radius_in() / (b.tip_in / 1000.0);
    let tip_mach = ax1.hypot(tip_u - tip_wh) / sound;
    let stray = if b.flow_angles { 0.0 } else { b1 - b.angle_in };
    let b2 = b.angle_out + deviation(b);
    // The rotor's own view: total state relative to it.
    let h1 = g.h(t1);
    let rel1 = g.t_of_h(h1 + w1 * w1 / 2.0);
    let rel2 = g.t_of_h(h1 + (w1 * w1 + u2 * u2 - u1 * u1) / 2.0);
    let prel1 = p1 * ((g.phi(rel1) - g.phi(t1)) / g.r()).exp();
    let full = prel1 * ((g.phi(rel2) - g.phi(rel1)) / g.r()).exp();
    let re = p1 / (g.r() * t1) * w1 * b.chord * 1e-3 / viscosity(t1);
    let c = cascade(b, b1, b2, stray, re, [w1 / sound, tip_mach]);
    let lost = b.loss.unwrap_or(c.losses.iter().sum());
    let left = (full - lost * (prel1 - p1)).max(p1 * 0.2);
    let (w2, t2, p2, tight) = through(g, rel2, left, i.flow / (b.area_out() * cos(b2)), 0.0);
    if tight {
        warnings.push("choked: the air does not fit out between the rotor blades".into());
    }
    let ax2 = w2 * cos(b2);
    let wh2 = u2 - w2 * b2.to_radians().sin();
    let work = work_done * (u2 * wh2 - u1 * wh1);
    let v2 = ax2.hypot(wh2);
    let a2 = angle(wh2, ax2);
    let t02 = g.t_of_h(g.h(i.temperature) + work);
    let still2 = g.t_of_h(g.h(t02) - v2 * v2 / 2.0);
    let mut p0 = p2 * ((g.phi(t02) - g.phi(still2)) / g.r()).exp();
    let mut out = a2;
    let mut vane_loss = 0.0;
    if let Some(s) = stator {
        out = s.angle_out + deviation(s);
        let m = v2 / g.sound(t2);
        let re = p2 / (g.r() * t2) * v2 * s.chord * 1e-3 / viscosity(t2);
        let stray = if s.flow_angles { 0.0 } else { a2 - s.angle_in };
        let k = cascade(s, a2, out, stray, re, [m, m]);
        vane_loss = s.loss.unwrap_or(k.losses.iter().sum()) * (p0 - p2);
        p0 = (p0 - vane_loss).max(p2 * 0.2);
        if k.diffusion > 0.6 {
            warnings.push(format!(
                "stall: the vanes behind it slow the air too much (diffusion factor {:.2}, limit 0.6)",
                k.diffusion
            ));
        }
        if stray.abs() > 10.0 {
            warnings.push(format!(
                "the air meets the vanes behind it {stray:.0} degrees off"
            ));
        }
    }
    let ratio = p0 / i.pressure;
    let ideal = g.h(g.t_after(i.temperature, ratio)) - g.h(i.temperature);
    let haller = w2 / w1;
    if work <= 0.0 {
        warnings.push("the blades take work out of the air instead of putting it in".into());
    }
    if c.diffusion > 0.6 {
        warnings.push(format!(
            "stall: the blades slow the air too much (diffusion factor {:.2}, limit 0.6)",
            c.diffusion
        ));
    } else if haller < 0.72 {
        warnings.push(format!(
            "too much diffusion: the air leaves at {haller:.2} of the speed it met the blades with (de Haller's limit is 0.72)"
        ));
    }
    if stray > 8.0 {
        warnings.push(format!(
            "stall: the air meets the blades {stray:.0} degrees too steeply"
        ));
    } else if stray < -10.0 {
        warnings.push(format!(
            "the air meets the backs of the blades, {:.0} degrees too flat; they will choke early",
            -stray
        ));
    }
    if tip_mach > 1.4 {
        warnings.push(format!(
            "the tips meet the air at Mach {tip_mach:.2}; above 1.4 the shock breaks the flow away"
        ));
    }
    let share = |x: f64| x * (prel1 - p1) / (p2 / (g.r() * t2)) / work.max(1.0);
    let ks = g.h(t2) - h1;
    Row {
        kind: "compressor".into(),
        loading: work / (u2 * u2),
        flow: ax1 / u1,
        diffusion: Some(c.diffusion),
        tip_mach,
        efficiency: ideal / work,
        work,
        pressure_ratio: ratio,
        temperature_out: t02,
        pressure_out: p0,
        reaction: ks / work,
        de_haller: Some(haller),
        incidence: stray,
        entry: Triangle {
            axial: ax1,
            blade: u1,
            whirl: wh1,
            absolute: v1,
            relative: w1,
            flow_angle: i.whirl,
            relative_angle: b1,
        },
        exit: Triangle {
            axial: ax2,
            blade: u2,
            whirl: wh2,
            absolute: v2,
            relative: w2,
            flow_angle: a2,
            relative_angle: b2,
        },
        losses: vec![
            ("along the blades".into(), share(c.losses[0])),
            ("walls and tips".into(), share(c.losses[1])),
            ("shocks".into(), share(c.losses[2])),
            (
                "vanes".into(),
                vane_loss / (p2 / (g.r() * t2)) / work.max(1.0),
            ),
        ],
        warnings,
        whirl_out: out,
        ..Row::default()
    }
}

fn centrifugal(m: &Impeller, i: &Inflow, rpm: f64) -> Row {
    let g = &i.gas;
    let turns = rpm * PI / 30.0;
    let mm = 1e-3;
    let mut warnings = Vec::new();
    let eye_area = Blades::area(m.hub, m.eye);
    let (v1, t1, p1, tight) = through(
        g,
        i.temperature,
        i.pressure,
        i.flow / (eye_area * cos(i.whirl)),
        0.0,
    );
    if tight {
        warnings.push("choked: more air is asked for than the eye passes".into());
    }
    let ax = v1 * cos(i.whirl);
    let wh1 = v1 * i.whirl.to_radians().sin();
    let (r1, r2) = ((m.hub + m.eye) / 2.0 * mm, m.rim * mm);
    let (u1, ut, u2) = (turns * r1, turns * m.eye * mm, turns * r2);
    let whirl_tip = wh1 * r1 / (m.eye * mm);
    let w1t = ax.hypot(ut - whirl_tip);
    let w1 = ax.hypot(u1 - wh1);
    let tip_mach = w1t / g.sound(t1);
    let b1 = angle(ut - whirl_tip, ax);
    let stray = b1 - m.angle_in;
    let z = m.blades;
    // Wiesner: how far the air lags the blades at the rim.
    let slip = m
        .slip
        .unwrap_or(1.0 - cos(m.backsweep).sqrt() / z.powf(0.7));
    let rim_area = 2.0 * PI * r2 * m.width * mm;
    let rho1 = p1 / (g.r() * t1);
    let mut rho2 = rho1 * 1.8;
    let mut keep = 0.9;
    let (mut vr, mut wh2, mut euler, mut w2, mut t02, mut t2) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let mut parts: [f64; 6] = [0.0; 6];
    let mut factor = 1.04;
    let mut df = 0.0;
    let mut tight = false;
    for _ in 0..60 {
        vr = i.flow / (rho2 * rim_area);
        tight = vr > g.sound(t1.max(t2));
        vr = vr.min(g.sound(t1.max(t2)));
        wh2 = slip * u2 - vr * tan(m.backsweep);
        euler = u2 * wh2 - u1 * wh1;
        w2 = vr.hypot(u2 - wh2);
        let q = euler.max(1.0);
        let r = (m.eye / m.rim).min(0.95);
        df = 1.0 - w2 / w1t + 0.75 * q / (u2 * u2) / ((w1t / w2) * (z / PI * (1.0 - r) + 2.0 * r));
        let df0 = df.max(0.0);
        let mean = (w1t + w1 + 2.0 * w2) / 4.0;
        let length = (r2 - r1) * 1.6;
        let hydraulic =
            2.0 * m.width * mm * (2.0 * PI * r2 / z) / (m.width * mm + 2.0 * PI * r2 / z);
        let re = rho1 * mean * hydraulic / viscosity(t1);
        let friction = 0.0791 / re.max(2e3).powf(0.25) * 1.3;
        let gap = m.gap * mm;
        let clearance = 0.6 * gap / (m.width * mm)
            * wh2.abs()
            * (4.0 * PI / (m.width * mm * z) * (m.eye * m.eye - m.hub * m.hub) * mm * mm
                / ((r2 - m.eye * mm) * (1.0 + rho2 / rho1))
                * wh2.abs()
                * ax)
                .sqrt();
        let a2 = wh2.atan2(vr).max(0.0);
        let v2 = vr.hypot(wh2);
        let red = rho2 * u2 * r2 / viscosity(t2.max(t1));
        let disc = if red < 3e5 {
            2.67 / red.powf(0.5)
        } else {
            0.0622 / red.powf(0.2)
        };
        let off = (w1t * (stray.to_radians()).sin()).powi(2) * 0.3;
        // The diffuser: a vaned one gives back about three quarters of the
        // speed it is handed, less at small Reynolds numbers.
        let small = (3e5 / (rho2 * v2 * m.width * mm * 10.0 / viscosity(t2.max(t1))).max(1e3))
            .powf(0.2)
            .max(1.0);
        parts = [
            off,
            0.05 * df0 * df0 * u2 * u2,
            2.0 * friction * length / hydraulic * mean * mean,
            clearance,
            (0.20 * small).min(0.6) * v2 * v2 / 2.0,
            // Outside the flow path: friction on the disc's back, and air
            // that slips back in at the rim.
            disc * (rho1 + rho2) / 2.0 * r2 * r2 * u2.powi(3) / (4.0 * i.flow)
                + (8e-5 * (3.5 * a2.powi(3)).sinh() * df0 * df0 * u2 * u2).min(0.15 * q),
        ];
        factor = m.power_input.unwrap_or(1.0 + parts[5] / q);
        t02 = g.t_of_h(g.h(i.temperature) + factor * euler.max(0.0));
        t2 = g.t_of_h(g.h(t02) - v2 * v2 / 2.0);
        // Pressure at the rim, less what the wheel itself lost.
        let inside: f64 = m.efficiency.map_or(parts[..4].iter().sum(), |e| {
            (1.0 - e) / 2.0 * factor * euler
        });
        let ideal = g.t_of_h(g.h(t02) - inside - (factor - 1.0) * euler);
        let p02 = i.pressure * ((g.phi(ideal) - g.phi(i.temperature)) / g.r()).exp();
        let p2 = p02 * ((g.phi(t2) - g.phi(t02)) / g.r()).exp();
        rho2 = 0.5 * rho2 + 0.5 * (p2 / (g.r() * t2)).max(rho1 * 0.5);
        keep = m
            .efficiency
            .unwrap_or((euler - parts[..5].iter().sum::<f64>()) / (factor * euler));
    }
    if tight {
        warnings.push("choked: the air does not fit out at the rim".into());
    }
    let work = factor * euler;
    let after = g.t_of_h(g.h(i.temperature) + (keep * work).max(-1e5));
    let ratio = ((g.phi(after) - g.phi(i.temperature)) / g.r()).exp();
    let v2 = vr.hypot(wh2);
    let leaving = v2 / g.sound(t2);
    let haller = w2 / w1t;
    if stray > 8.0 {
        warnings.push(format!(
            "stall: the air meets the blades at the eye {stray:.0} degrees too steeply"
        ));
    } else if stray < -10.0 {
        warnings.push(format!(
            "the air meets the backs of the blades at the eye, {:.0} degrees too flat; they will choke early",
            -stray
        ));
    }
    if haller < 0.5 {
        warnings.push(format!(
            "too much diffusion: the air slows to {haller:.2} of its speed inside the wheel, and breaks away below about 0.5"
        ));
    }
    if tip_mach > 1.3 {
        warnings.push(format!(
            "the eye meets the air at Mach {tip_mach:.2}; above 1.3 the shock breaks the flow away"
        ));
    }
    if leaving > 1.2 {
        warnings.push(format!(
            "the air leaves the wheel at Mach {leaving:.2}; the diffuser vanes will choke or shock"
        ));
    }
    let names = [
        "meeting the blades",
        "blade loading",
        "skin friction",
        "tip gap",
        "diffuser",
        "disc and backflow",
    ];
    Row {
        kind: "centrifugal".into(),
        loading: work / (u2 * u2),
        flow: vr / u2,
        diffusion: Some(df),
        tip_mach,
        efficiency: keep,
        work,
        pressure_ratio: ratio,
        temperature_out: t02,
        pressure_out: i.pressure * ratio,
        reaction: (g.h(t2) - g.h(t1)) / work,
        de_haller: Some(haller),
        incidence: stray,
        entry: Triangle {
            axial: ax,
            blade: u1,
            whirl: wh1,
            absolute: v1,
            relative: w1,
            flow_angle: i.whirl,
            relative_angle: angle(u1 - wh1, ax),
        },
        exit: Triangle {
            axial: vr,
            blade: u2,
            whirl: wh2,
            absolute: v2,
            relative: w2,
            flow_angle: angle(wh2, vr),
            relative_angle: angle(u2 - wh2, vr),
        },
        losses: if m.efficiency.is_some() {
            Vec::new()
        } else {
            let each = names.iter().zip(parts);
            each.map(|(n, x)| ((*n).to_string(), x / work)).collect()
        },
        warnings,
        ..Row::default()
    }
}

/// Soderberg's loss for a turbine row turning the gas through `turn`
/// degrees, as a share of the energy it leaves with.
fn soderberg(b: &Blades, turn: f64, reynolds: f64, moving: bool) -> f64 {
    let basic = 0.04 + 0.06 * (turn / 100.0).powi(2);
    let stubby = b.chord * 1e-3 / b.height();
    let wide = if moving {
        (1.0 + basic) * (0.975 + 0.075 * stubby) - 1.0
    } else {
        (1.0 + basic) * (0.993 + 0.021 * stubby) - 1.0
    };
    wide * (1e5 / reynolds.max(1e3)).powf(0.25).clamp(0.6, 3.0)
}

fn turbine(vanes: &Blades, b: &Blades, i: &Inflow, rpm: f64) -> Row {
    let g = &i.gas;
    let turns = rpm * PI / 30.0;
    let mut warnings = Vec::new();
    let (u2, u3) = (turns * b.radius_in(), turns * b.radius_out());
    let a2 = vanes.angle_out;
    // Reynolds numbers follow the speeds they give, so go round twice more.
    let (mut lv, mut lr) = (0.06, 0.08);
    let mut s = (0.0, 0.0, 0.0, false);
    let mut e = s;
    let (mut b2, mut w2, mut t0rel, mut v2t) = (0.0, 0.0, 0.0, 0.0);
    let mut stray = 0.0;
    for _ in 0..4 {
        lv = vanes.loss.unwrap_or(lv);
        lr = b.loss.unwrap_or(lr);
        let flux = i.flow / (vanes.area_out() * cos(a2));
        s = through(g, i.temperature, i.pressure, flux, lv);
        let (v2, t2, p2, _) = s;
        let ax = v2 * cos(a2);
        v2t = v2 * a2.to_radians().sin();
        b2 = angle(v2t - u2, ax);
        w2 = ax.hypot(v2t - u2);
        stray = if b.flow_angles { 0.0 } else { b2 - b.angle_in };
        t0rel = g.t_of_h(g.h(t2) + (w2 * w2 + u3 * u3 - u2 * u2) / 2.0);
        let p0rel = p2 * ((g.phi(t0rel) - g.phi(t2)) / g.r()).exp();
        let flux = i.flow / (b.area_out() * cos(b.angle_out));
        e = through(g, t0rel, p0rel, flux, lr);
        let (w3, t3, p3, _) = e;
        let re = |p: f64, t: f64, v: f64, c: f64| p / (g.r() * t) * v * c * 1e-3 / viscosity(t);
        lv = soderberg(
            vanes,
            (a2 + i.whirl).abs(),
            re(p2, t2, v2, vanes.chord),
            false,
        );
        let miss = (stray.abs() - 5.0).max(0.0).to_radians().sin();
        lr = soderberg(b, (b2 + b.angle_out).abs(), re(p3, t3, w3, b.chord), true)
            + miss * miss * (w2 / w3.max(1.0)).powi(2);
    }
    let (v2, t2, _, tight) = s;
    if tight {
        warnings.push("choked: the vanes are too tight for this much gas".into());
    }
    let (w3, t3, p3, tight) = e;
    if tight {
        warnings.push("choked: the rotor is too tight for this much gas".into());
    }
    let ax3 = w3 * cos(b.angle_out);
    let v3t = w3 * b.angle_out.to_radians().sin() - u3;
    let v3 = ax3.hypot(v3t);
    // Gas that slips over the tips does no work.
    let slips = 1.5 * b.gap * 1e-3 / b.height();
    let ideal_work = u2 * v2t + u3 * v3t;
    let work = ideal_work * (1.0 - slips.min(0.6));
    let t03 = g.t_of_h(g.h(i.temperature) - work);
    let p03 = p3 * ((g.phi(g.t_of_h(g.h(t3) + v3 * v3 / 2.0)) - g.phi(t3)) / g.r()).exp();
    let ideal = g.h(i.temperature) - g.h(g.t_after(i.temperature, p03 / i.pressure));
    let ax = v2 * cos(a2);
    let (_, t1, _, _) = through(
        g,
        i.temperature,
        i.pressure,
        i.flow / (vanes.area_in() * cos(i.whirl)),
        0.0,
    );
    if work <= 0.0 {
        warnings.push("the gas puts no work into these blades: they turn too fast for it".into());
    }
    for (what, r, x, y) in [
        ("vanes", vanes, i.whirl, a2),
        ("blades", b, b2, b.angle_out),
    ] {
        let lift = 2.0 / r.solidity() * cos(y).powi(2) * (tan(x) + tan(y));
        if lift > 1.3 {
            warnings.push(format!(
                "stall: too few {what} for the turning asked of them (Zweifel's number {lift:.2}, usually below 1.1)"
            ));
        }
    }
    if stray.abs() > 15.0 {
        warnings.push(format!("the gas meets the blades {stray:.0} degrees off"));
    }
    let reaction = (g.h(t2) - g.h(t3)) / (g.h(t1) - g.h(t3));
    if reaction < 0.0 {
        warnings.push(
            "pressure rises again through the rotor: the vanes take too much of the drop".into(),
        );
    }
    let after = v3 / g.sound(t3);
    if after > 0.7 {
        warnings.push(format!(
            "the gas leaves at Mach {after:.2}, which wastes pressure behind it"
        ));
    }
    let tip_u = turns * b.tip_in * 1e-3;
    let tip = ax.hypot(v2t * b.radius_in() / (b.tip_in * 1e-3) - tip_u) / g.sound(t2);
    Row {
        kind: "turbine".into(),
        loading: work / (u2 * u2),
        flow: ax / u2,
        diffusion: None,
        tip_mach: tip,
        efficiency: work / ideal,
        work,
        pressure_ratio: i.pressure / p03,
        temperature_out: t03,
        pressure_out: p03,
        reaction,
        de_haller: None,
        incidence: stray,
        entry: Triangle {
            axial: ax,
            blade: u2,
            whirl: v2t,
            absolute: v2,
            relative: w2,
            flow_angle: a2,
            relative_angle: b2,
        },
        exit: Triangle {
            axial: ax3,
            blade: u3,
            whirl: -v3t,
            absolute: v3,
            relative: w3,
            flow_angle: angle(v3t, ax3),
            relative_angle: b.angle_out,
        },
        losses: vec![
            ("vanes".into(), lv * v2 * v2 / 2.0 / ideal.max(1.0)),
            ("blades".into(), lr * w3 * w3 / 2.0 / ideal.max(1.0)),
            ("tip gap".into(), (ideal_work - work) / ideal.max(1.0)),
        ],
        metal: Some(t0rel),
        warnings,
        whirl_out: angle(v3t, ax3),
        ..Row::default()
    }
}

/// A material's highest temperature for long use under load, K, with density
/// (g/cm3) and cold yield strength (MPa). The first come from handbooks for
/// the materials of `engineering.rs`, which has no temperatures; the nickel
/// alloys turbines are made of are not in it, so they are here whole.
const SERVICE: &[(&str, f64)] = &[
    ("6061-T6 aluminium", 420.0),
    ("7075-T6 aluminium", 390.0),
    ("5052-H32 aluminium", 420.0),
    ("304 stainless steel", 1100.0),
    ("316 stainless steel", 1100.0),
    ("1018 steel", 700.0),
    ("4140 steel", 750.0),
    ("Grey cast iron", 700.0),
    ("C360 brass", 470.0),
    ("Ti-6Al-4V titanium", 670.0),
    ("POM (Delrin)", 360.0),
    ("Nylon PA6", 370.0),
    ("Nylon PA12", 370.0),
    ("Polycarbonate", 385.0),
    ("ABS", 355.0),
    ("PEEK", 520.0),
    ("PLA", 325.0),
    ("PETG", 340.0),
    ("ASA", 360.0),
];
const NICKEL: &[(&str, &[&str], f64, f64, f64)] = &[
    ("Inconel 718", &["718", "in718"], 920.0, 8.19, 1030.0),
    (
        "Inconel 713C",
        &["713", "713c", "in713"],
        1220.0,
        7.91,
        740.0,
    ),
    (
        "MAR-M 247",
        &["mar-m247", "marm247", "247"],
        1310.0,
        8.53,
        810.0,
    ),
];

/// Name, highest temperature in K, density in g/cm3, cold yield in MPa.
pub fn hot(material: &str) -> Option<(&'static str, f64, f64, f64)> {
    let n = material.trim().to_lowercase();
    let nickel = NICKEL
        .iter()
        .find(|m| m.0.to_lowercase() == n || m.1.contains(&n.as_str()));
    if let Some(m) = nickel {
        return Some((m.0, m.2, m.3, m.4));
    }
    let m = engineering::material(&n)?;
    let t = SERVICE.iter().find(|s| s.0 == m.name)?.1;
    Some((m.name, t, m.density, m.yield_mpa))
}

impl Row {
    /// Checks the rotor's metal: its heat, and the pull of its own weight at
    /// the blade roots. `cooled` is air blown through the blades over gas.
    pub fn check_metal(
        &mut self,
        stage: &Stage,
        rpm: f64,
        material: &str,
        cooled: f64,
        coolant: f64,
    ) {
        let Some((name, most, density, strength)) = hot(material) else {
            self.warnings.push(format!(
                "nothing is known of \"{material}\" at heat, so the metal was not checked"
            ));
            return;
        };
        let (hub, tip) = match stage {
            Stage::Axial { rotor, .. } | Stage::Turbine { rotor, .. } => (
                rotor.hub_in.min(rotor.hub_out),
                rotor.tip_in.max(rotor.tip_out),
            ),
            Stage::Centrifugal(i) => (0.0, i.rim),
        };
        // Compressor metal is as hot as the air it lets go.
        let gas = self.metal.unwrap_or(self.temperature_out);
        // Film and convection: 3 % of the flow hides about half the difference.
        let hidden = if cooled > 0.0 {
            cooled / (cooled + 0.03)
        } else {
            0.0
        };
        let metal = gas - hidden * (gas - coolant).max(0.0);
        let turns = rpm * PI / 30.0;
        let pull = density * 1000.0 * turns * turns * (tip * tip - hub * hub) * 1e-6 / 2.0 * 1e-6;
        // Tapered blades pull about 0.7 as hard as straight ones, and a
        // solid wheel holds itself with 0.8 of its rim's.
        let stress = pull
            * if matches!(stage, Stage::Centrifugal(_)) {
                0.8
            } else {
                0.7
            };
        self.metal = Some(metal);
        self.root_stress = Some(stress);
        if metal > most {
            self.warnings.push(format!(
                "too hot: the blades reach {metal:.0} K, and {name} holds to about {most:.0} K"
            ));
            return;
        }
        // Strength left, falling to a fifth at the highest temperature.
        let holds = strength * (1.0 - 0.8 * ((metal - 293.0) / (most - 293.0)).clamp(0.0, 1.0));
        if stress > holds / 1.5 {
            self.warnings.push(format!(
                "overstressed: spin pulls the {} with {stress:.0} MPa, more than two thirds of the {holds:.0} MPa {name} holds at {metal:.0} K",
                if matches!(stage, Stage::Centrifugal(_)) { "wheel" } else { "blade roots" }
            ));
        }
    }
}

/// Where a ring of blades sits in the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Fan,
    Compressor,
    Turbine,
    PowerTurbine,
}

/// A stage of a particular engine.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fitted {
    pub name: String,
    pub role: Role,
    pub stage: Stage,
    /// What the rotor is made of; empty when not said.
    #[serde(default)]
    pub material: String,
    #[serde(default = "given")]
    pub from: From,
    /// What about it was not measured or given.
    #[serde(default)]
    pub assumed: Vec<String>,
}
fn given() -> From {
    From::Given
}

/// The stages one behind the other on one shaft. Each gets what the last
/// let go; a stage that cannot run ends the row.
pub fn chain(stages: &[&Fitted], first: Inflow, rpm: f64) -> Result<Vec<Row>, String> {
    let mut at = first;
    let mut rows = Vec::new();
    for (k, s) in stages.iter().enumerate() {
        let left = [0.98, 0.93, 0.88].get(k).copied().unwrap_or(0.83);
        let mut row = s.stage.run(&s.name, &at, rpm, left)?;
        row.kind = match (s.role, &s.stage) {
            (_, Stage::Centrifugal(_)) => "centrifugal",
            (Role::Fan, _) => "fan",
            (Role::Compressor, _) => "compressor",
            (Role::Turbine, _) => "turbine",
            (Role::PowerTurbine, _) => "power turbine",
        }
        .into();
        at = Inflow {
            temperature: row.temperature_out,
            pressure: row.pressure_out,
            whirl: row.whirl_out,
            ..at
        };
        rows.push(row);
    }
    Ok(rows)
}
