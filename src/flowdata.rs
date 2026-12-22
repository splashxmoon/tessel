//! What the wind tunnel gives people: the figures of a run in one place,
//! sweeps that make polars, probes and rakes, a wake survey, the surface, and
//! files for a spreadsheet or ParaView.
//!
//! It reads the solver (cfd.rs) through its public face only. Everything that
//! is shown, exported or told to an agent comes from `numbers`, so the same
//! run never has two values for one thing.
//!
//! Units: lengths in mm as in the model, speeds in m/s, forces in N, moments
//! in N mm, pressures in Pa above that of the undisturbed stream.
use crate::cfd::{self, Field, Report, Settings};
use crate::mesh::{Mesh, V3, add, dot, len, mul, norm, sub};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};

type D3 = [f64; 3];

/// Density in kg/m3 and kinematic viscosity in m2/s: the solver's own values.
pub fn fluid(name: &str) -> Option<(f64, f64)> {
    match name {
        "air" => Some((1.204, 1.516e-5)),
        "water" => Some((998.2, 1.004e-6)),
        _ => None,
    }
}

fn cross64(a: D3, b: D3) -> D3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot64(a: D3, b: D3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The directions forces are given along, as unit vectors in model axes.
#[derive(Clone, Copy, Serialize)]
pub struct Axes {
    /// Where the air goes: drag is along it.
    pub wind: D3,
    /// Model +z, or +y when the wind blows along z.
    pub lift: D3,
    /// The remaining model axis, towards its + end.
    pub side: D3,
    /// Turning right-handed about this lifts the nose into the wind.
    pub pitch: D3,
    #[serde(skip)]
    along: usize,
    #[serde(skip)]
    up: usize,
    #[serde(skip)]
    across: usize,
}

pub fn axes(direction: &str) -> Option<Axes> {
    let b = direction.as_bytes();
    if b.len() != 2 {
        return None;
    }
    let sign = match b[0] {
        b'+' => 1.0,
        b'-' => -1.0,
        _ => return None,
    };
    let along = match b[1] {
        b'x' => 0,
        b'y' => 1,
        b'z' => 2,
        _ => return None,
    };
    let up = if along == 2 { 1 } else { 2 };
    let across = 3 - along - up;
    let unit = |k: usize, v: f64| {
        let mut u = [0.0; 3];
        u[k] = v;
        u
    };
    let (wind, lift) = (unit(along, sign), unit(up, 1.0));
    Some(Axes {
        wind,
        lift,
        side: unit(across, 1.0),
        pitch: cross64(lift, wind),
        along,
        up,
        across,
    })
}

/// The figures of one run. Coefficients are forces over the dynamic pressure
/// and the reference area; the moment is also over the reference length.
#[derive(Clone, Serialize)]
pub struct Numbers {
    pub cd: f64,
    pub cl: f64,
    /// Side force coefficient.
    pub cs: f64,
    /// Pitching moment coefficient, nose up positive.
    pub cm: f64,
    pub lift_over_drag: f64,
    pub drag_n: f64,
    pub lift_n: f64,
    pub side_n: f64,
    pub pitch_moment_nmm: f64,
    /// The point the moment is taken about, in model axes.
    pub moment_about_mm: D3,
    /// One standard deviation of Cd over the measured part of the run.
    pub cd_spread: f64,
    pub settled: bool,
    pub dynamic_pressure_pa: f64,
    pub reference_area_mm2: f64,
    pub reference_length_mm: f64,
    pub speed_m_s: f64,
    pub fluid: String,
    pub density_kg_m3: f64,
    pub viscosity_m2_s: f64,
    pub reynolds: f64,
    pub reynolds_simulated: f64,
}

/// The body length the solver uses for the Reynolds number, in mm.
pub fn body_length_mm(r: &Report, s: &Settings) -> f64 {
    let (_, nu) = fluid(&s.fluid).unwrap_or((1.204, 1.516e-5));
    r.reynolds * nu / s.speed.max(1e-12) * 1000.0
}

/// The run's figures on the solver's own references: the frontal area and the
/// body length, with the moment about the middle of the body. `cd` and `cl`
/// are the report's, digit for digit.
pub fn numbers(r: &Report, s: &Settings) -> Numbers {
    let mut n = based(
        r,
        s,
        r.frontal_area_mm2,
        body_length_mm(r, s),
        r.moment_about_mm,
    );
    (n.cd, n.cl) = (r.cd, r.cl);
    n.lift_over_drag = ratio(r.cl, r.cd);
    n
}

fn ratio(a: f64, b: f64) -> f64 {
    if b.abs() > 1e-12 { a / b } else { 0.0 }
}

/// The same run on another reference area and length, with the moment about
/// another point: what a polar needs, where the reference must not change
/// from one angle to the next.
pub fn based(r: &Report, s: &Settings, area_mm2: f64, length_mm: f64, about_mm: D3) -> Numbers {
    let (density, viscosity) = fluid(&s.fluid).unwrap_or((1.204, 1.516e-5));
    let q = 0.5 * density * s.speed * s.speed;
    let qa = (q * area_mm2 * 1e-6).max(1e-300);
    let ax = axes(&s.direction);
    // Moving the point a moment is taken about: M' = M + (o - p) x F.
    let arm = [0, 1, 2].map(|k| r.moment_about_mm[k] - about_mm[k]);
    let shift = cross64(arm, r.force_n);
    let moment = [0, 1, 2].map(|k| r.moment_nmm[k] + shift[k]);
    let pitch = ax.map_or(0.0, |a| dot64(moment, a.pitch));
    let (cd, cl) = (r.drag_n / qa, r.lift_n / qa);
    Numbers {
        cd,
        cl,
        cs: r.side_n / qa,
        cm: pitch / (qa * length_mm.max(1e-300)),
        lift_over_drag: ratio(cl, cd),
        drag_n: r.drag_n,
        lift_n: r.lift_n,
        side_n: r.side_n,
        pitch_moment_nmm: pitch,
        moment_about_mm: about_mm,
        cd_spread: r.unsteadiness * cd.abs(),
        settled: r.settled,
        dynamic_pressure_pa: q,
        reference_area_mm2: area_mm2,
        reference_length_mm: length_mm,
        speed_m_s: s.speed,
        fluid: s.fluid.clone(),
        density_kg_m3: density,
        viscosity_m2_s: viscosity,
        reynolds: r.reynolds,
        reynolds_simulated: r.reynolds_simulated,
    }
}

/// The lines an agent reads after the solver's own summary.
pub fn describe(r: &Report, s: &Settings) -> String {
    let n = numbers(r, s);
    format!(
        "Lift over drag {:.2}, side force coefficient {:.3}, pitching moment coefficient {:.3} (nose up is positive; about the middle of the body, on a length of {:.1} mm).\nDynamic pressure {:.1} Pa at {} m/s in {}. Force on the body {:.4}, {:.4}, {:.4} N along x, y, z, acting through {:.1}, {:.1}, {:.1} mm.",
        n.lift_over_drag,
        n.cs,
        n.cm,
        n.reference_length_mm,
        n.dynamic_pressure_pa,
        s.speed,
        s.fluid,
        r.force_n[0],
        r.force_n[1],
        r.force_n[2],
        r.centre_of_pressure_mm[0],
        r.centre_of_pressure_mm[1],
        r.centre_of_pressure_mm[2],
    )
}

// ---- Sweeps ----

/// A series of runs with one thing changed between them.
#[derive(Clone, Serialize, Deserialize)]
pub struct Sweep {
    /// "angle" (angle of attack, degrees), "yaw" (degrees) or "speed" (m/s).
    pub kind: String,
    pub from: f64,
    pub to: f64,
    /// How many runs, both ends included.
    pub steps: usize,
    /// "planform" or "frontal"; empty picks planform for angle of attack and
    /// frontal for the others.
    #[serde(default)]
    pub reference: String,
}

pub const MOST_STEPS: usize = 25;

impl Sweep {
    pub fn values(&self) -> Result<Vec<f64>, String> {
        if !(self.from.is_finite() && self.to.is_finite()) {
            return Err("The sweep needs a start and an end.".into());
        }
        let limit = match self.kind.as_str() {
            "angle" | "yaw" => 90.0,
            "speed" => 400.0,
            k => {
                return Err(format!("Unknown sweep \"{k}\". Use angle, yaw or speed."));
            }
        };
        if self.from.abs() > limit || self.to.abs() > limit {
            return Err(format!("Keep the sweep within {limit} either way."));
        }
        if self.kind == "speed" && self.from.min(self.to) <= 0.0 {
            return Err("The wind speed must be above zero.".into());
        }
        let n = if self.from == self.to {
            1
        } else {
            self.steps.clamp(2, MOST_STEPS)
        };
        Ok((0..n)
            .map(|i| self.from + (self.to - self.from) * i as f64 / (n.max(2) - 1) as f64)
            .collect())
    }
}

#[derive(Clone, Serialize)]
pub struct Row {
    /// The angle in degrees or the speed in m/s.
    pub x: f64,
    #[serde(flatten)]
    pub n: Numbers,
    pub seconds: f64,
}

#[derive(Clone, Serialize)]
pub struct Table {
    pub kind: String,
    /// What `x` is, and its unit.
    pub label: String,
    pub unit: String,
    pub reference: String,
    pub reference_area_mm2: f64,
    pub reference_length_mm: f64,
    pub moment_about_mm: D3,
    pub settings: Settings,
    pub rows: Vec<Row>,
    pub notes: Vec<String>,
}

/// The mesh turned right-handed about an axis through a point.
pub fn turned(mesh: &Mesh, axis: D3, degrees: f64, about: D3) -> Mesh {
    let l = dot64(axis, axis).sqrt().max(1e-300);
    let k = axis.map(|v| v / l);
    let (sin, cos) = degrees.to_radians().sin_cos();
    let mut out = mesh.clone();
    for v in &mut out.verts {
        let p = [0, 1, 2].map(|i| v[i] as f64 - about[i]);
        let (kxp, kp) = (cross64(k, p), dot64(k, p));
        for i in 0..3 {
            v[i] = (about[i] + p[i] * cos + kxp[i] * sin + k[i] * kp * (1.0 - cos)) as f32;
        }
    }
    out
}

/// The area of the body's shadow along a model axis, in mm2, to about 1%.
pub fn shadow_area(mesh: &Mesh, axis: usize) -> f64 {
    const N: usize = 384;
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    let (lo, hi) = mesh.bounds();
    let (w, h) = ((hi[u] - lo[u]) as f64, (hi[v] - lo[v]) as f64);
    if !(w > 0.0 && h > 0.0) {
        return 0.0;
    }
    let (du, dv) = (w / N as f64, h / N as f64);
    let mut hit = vec![false; N * N];
    for t in 0..mesh.tris.len() {
        let c = mesh
            .corners(t)
            .map(|p| [(p[u] - lo[u]) as f64 / du, (p[v] - lo[v]) as f64 / dv]);
        let edge = |a: [f64; 2], b: [f64; 2], p: [f64; 2]| {
            (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
        };
        if edge(c[0], c[1], c[2]).abs() < 1e-12 {
            continue;
        }
        let span = |k: usize| {
            let (a, b) = (
                c.iter().map(|p| p[k]).fold(f64::MAX, f64::min),
                c.iter().map(|p| p[k]).fold(f64::MIN, f64::max),
            );
            (a.floor().max(0.0) as usize)..(b.ceil().min(N as f64) as usize)
        };
        for j in span(1) {
            for i in span(0) {
                let p = [i as f64 + 0.5, j as f64 + 0.5];
                let e = [
                    edge(c[0], c[1], p),
                    edge(c[1], c[2], p),
                    edge(c[2], c[0], p),
                ];
                if e.iter().all(|x| *x >= 0.0) || e.iter().all(|x| *x <= 0.0) {
                    hit[j * N + i] = true;
                }
            }
        }
    }
    hit.iter().filter(|h| **h).count() as f64 * du * dv
}

/// Run the tunnel once per step and gather the coefficients into a table.
///
/// For an angle of attack or a yaw the body is turned about the middle of its
/// bounding box while the wind keeps its direction, so drag stays along the
/// wind and lift across it. `progress` gets the finished share and the rows
/// so far.
pub fn sweep(
    mesh: &Mesh,
    base: &Settings,
    sw: &Sweep,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32, &Table) + Sync),
) -> Result<Table, String> {
    let ax = axes(&base.direction).ok_or_else(|| {
        format!(
            "Unknown wind direction \"{}\". Use +x, -x, +y, -y, +z or -z.",
            base.direction
        )
    })?;
    let xs = sw.values()?;
    let (lo, hi) = mesh.bounds();
    let size = [0, 1, 2].map(|k| (hi[k] - lo[k]) as f64);
    let middle = [0, 1, 2].map(|k| (hi[k] + lo[k]) as f64 / 2.0);
    let planform = match sw.reference.as_str() {
        "planform" => true,
        "frontal" => false,
        "" => sw.kind == "angle",
        r => {
            return Err(format!(
                "Unknown reference \"{r}\". Use planform or frontal."
            ));
        }
    };
    let (area, length) = if planform {
        let a = shadow_area(mesh, ax.up);
        (a, a / size[ax.across].max(1e-9))
    } else {
        (shadow_area(mesh, ax.along), size[ax.along])
    };
    if !(area > 0.0 && length > 0.0) {
        return Err("The model has no size to measure against.".into());
    }
    let (label, unit) = match sw.kind.as_str() {
        "angle" => ("Angle of attack", "deg"),
        "yaw" => ("Yaw angle", "deg"),
        _ => ("Wind speed", "m/s"),
    };
    let mut table = Table {
        kind: sw.kind.clone(),
        label: label.into(),
        unit: unit.into(),
        reference: if planform { "planform" } else { "frontal" }.into(),
        reference_area_mm2: area,
        reference_length_mm: length,
        moment_about_mm: middle,
        settings: base.clone(),
        rows: Vec::new(),
        notes: vec![if planform {
            format!(
                "Coefficients use the planform area, {:.0} mm2, and the mean chord, {length:.1} mm. The moment is about the middle of the body.",
                area
            )
        } else {
            format!(
                "Coefficients use the frontal area with the body straight, {:.0} mm2, and its length along the wind, {length:.1} mm. The moment is about the middle of the body.",
                area
            )
        }],
    };
    for (i, x) in xs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        let (m, s) = match sw.kind.as_str() {
            "angle" => (turned(mesh, ax.pitch, *x, middle), base.clone()),
            "yaw" => (turned(mesh, ax.lift, *x, middle), base.clone()),
            _ => (
                mesh.clone(),
                Settings {
                    speed: *x,
                    ..base.clone()
                },
            ),
        };
        let (r, _) = cfd::run(&m, &s, cancel, &|p, _, _| {
            progress((i as f32 + p) / xs.len() as f32, &table)
        })?;
        table.rows.push(Row {
            x: *x,
            n: based(&r, &s, area, length, middle),
            seconds: r.seconds,
        });
        progress((i + 1) as f32 / xs.len() as f32, &table);
    }
    if table.rows.iter().any(|r| !r.n.settled) {
        table
            .notes
            .push("Some runs had not settled: their rows say so. More passes steady them.".into());
    }
    Ok(table)
}

/// A sweep under way, as the window asks about it.
#[derive(Clone, Default, Serialize)]
pub struct Sweeping {
    pub running: bool,
    pub progress: f32,
    pub table: Option<Table>,
    pub error: Option<String>,
}

/// A table as an agent reads it.
pub fn describe_table(t: &Table) -> String {
    let mut s = format!(
        "{} sweep, {} runs.\n{} ({}) | Cl | Cd | Cm | L/D | settled",
        t.label,
        t.rows.len(),
        t.label,
        t.unit
    );
    for r in &t.rows {
        let _ = write!(
            s,
            "\n{:.2} | {:.3} | {:.3} | {:.3} | {:.2} | {}",
            r.x,
            r.n.cl,
            r.n.cd,
            r.n.cm,
            r.n.lift_over_drag,
            if r.n.settled { "yes" } else { "no" }
        );
    }
    for n in &t.notes {
        let _ = write!(s, "\n- {n}");
    }
    s
}

// ---- Probes ----

fn is_solid(v: &[f32; 4]) -> bool {
    v[0] == 0.0 && v[1] == 0.0 && v[2] == 0.0
}

/// The flow at a point, between the cells around it: velocity over the wind
/// speed, pressure coefficient, and whether the nearest cell is fluid. None
/// outside the field.
pub fn at(f: &Field, p: V3) -> Option<([f32; 4], bool)> {
    let mut base = [0usize; 3];
    let mut frac = [0.0f32; 3];
    let mut near = [0usize; 3];
    if f.data.len() != f.dims[0] * f.dims[1] * f.dims[2] || f.data.is_empty() {
        return None;
    }
    for k in 0..3 {
        let g = (p[k] - f.origin[k]) / f.cell;
        if !(g >= -0.5 && g <= f.dims[k] as f32 - 0.5) {
            return None;
        }
        let g = g.clamp(0.0, (f.dims[k] - 1) as f32);
        base[k] = (g as usize).min(f.dims[k].saturating_sub(2));
        frac[k] = g - base[k] as f32;
        near[k] = (g.round() as usize).min(f.dims[k] - 1);
    }
    let cell = |i: [usize; 3]| &f.data[(i[2] * f.dims[1] + i[1]) * f.dims[0] + i[0]];
    let mut v = [0.0f32; 4];
    for corner in 0..8 {
        let mut weight = 1.0;
        let mut i = [0; 3];
        for k in 0..3 {
            let up = corner >> k & 1;
            i[k] = (base[k] + up).min(f.dims[k] - 1);
            weight *= if up == 1 { frac[k] } else { 1.0 - frac[k] };
        }
        let d = cell(i);
        for k in 0..4 {
            v[k] += weight * d[k];
        }
    }
    Some((v, !is_solid(cell(near))))
}

/// What a probe reads at one point.
#[derive(Clone, Copy, Serialize)]
pub struct Sample {
    pub at_mm: [f32; 3],
    /// Distance from the first point of the rake, in mm.
    pub along_mm: f32,
    /// False inside the body or outside the measured space; the rest is zero.
    pub fluid: bool,
    pub velocity_m_s: [f32; 3],
    pub speed_m_s: f32,
    pub pressure_pa: f32,
    pub cp: f32,
    /// Total pressure coefficient: 1 in the undisturbed stream, less where
    /// the flow has lost energy.
    pub total_cp: f32,
}

pub fn probe(f: &Field, n: &Numbers, p: V3) -> Sample {
    let mut s = Sample {
        at_mm: p,
        along_mm: 0.0,
        fluid: false,
        velocity_m_s: [0.0; 3],
        speed_m_s: 0.0,
        pressure_pa: 0.0,
        cp: 0.0,
        total_cp: 0.0,
    };
    if let Some((v, true)) = at(f, p) {
        let u = n.speed_m_s as f32;
        let speed = len([v[0], v[1], v[2]]);
        s.fluid = true;
        s.velocity_m_s = [v[0] * u, v[1] * u, v[2] * u];
        s.speed_m_s = speed * u;
        s.cp = v[3];
        s.pressure_pa = v[3] * n.dynamic_pressure_pa as f32;
        s.total_cp = v[3] + speed * speed;
    }
    s
}

/// `count` probes evenly from `a` to `b`.
pub fn rake(f: &Field, n: &Numbers, a: V3, b: V3, count: usize) -> Vec<Sample> {
    let count = count.clamp(2, 2000);
    let reach = len(sub(b, a));
    (0..count)
        .map(|i| {
            let t = i as f32 / (count - 1) as f32;
            let mut s = probe(f, n, add(a, mul(sub(b, a), t)));
            s.along_mm = reach * t;
            s
        })
        .collect()
}

/// The cells the body takes up in the field, lowest and highest per axis.
fn body_cells(f: &Field) -> Option<([usize; 3], [usize; 3])> {
    let [dx, dy, _] = f.dims;
    let (mut lo, mut hi) = ([usize::MAX; 3], [0; 3]);
    for (i, v) in f.data.iter().enumerate() {
        if is_solid(v) {
            let c = [i % dx, i / dx % dy, i / dx / dy];
            for k in 0..3 {
                lo[k] = lo[k].min(c[k]);
                hi[k] = hi[k].max(c[k]);
            }
        }
    }
    (lo[0] != usize::MAX).then_some((lo, hi))
}

/// A cut across the flow behind the body.
#[derive(Clone, Serialize)]
pub struct Wake {
    /// Where the cut is along the wind axis, in model mm, and how far that is
    /// behind the body.
    pub station_mm: f64,
    pub behind_mm: f64,
    pub cell_mm: f64,
    /// Names of the two model axes of the cut, and cells along each.
    pub axes: [String; 2],
    pub size: [usize; 2],
    /// Centre of the first cell along each of the two axes, in mm.
    pub origin_mm: [f64; 2],
    /// Speed along the wind over the wind speed, first axis fastest.
    pub speed: Vec<f32>,
    pub total_cp: Vec<f32>,
    /// Drag coefficient from the momentum the wake has lost (Jones), on the
    /// run's reference area.
    pub cd_wake: f64,
    /// The slowest air in the cut, over the wind speed.
    pub slowest: f64,
    /// Through the slowest point, along the lift axis: mm, m/s along the
    /// wind, total pressure coefficient.
    pub profile: Vec<[f32; 3]>,
    pub notes: Vec<String>,
}

/// Air with more than this share of its total pressure left is outside the wake.
const WAKE_EDGE: f64 = 0.95;

/// Survey the wake `behind` body lengths after the tail.
pub fn wake(f: &Field, direction: &str, n: &Numbers, behind: f64) -> Result<Wake, String> {
    let ax = axes(direction).ok_or("Unknown wind direction.")?;
    let (lo, hi) = body_cells(f).ok_or("There is no body in this airflow.")?;
    let a = ax.along;
    let forward = ax.wind[a] > 0.0;
    let length = (hi[a] - lo[a] + 1) as f64;
    let want = behind.clamp(0.0, 20.0) * length;
    // Keep a cell clear of the edge of the measured space.
    let last = f.dims[a].saturating_sub(2) as f64;
    let (cut, reach) = if forward {
        let c = (hi[a] as f64 + 1.0 + want).min(last);
        (c, c - hi[a] as f64)
    } else {
        let c = (lo[a] as f64 - 1.0 - want).max(1.0);
        (c, lo[a] as f64 - c)
    };
    let cut = cut.round() as usize;
    let (u, v) = if ax.across < ax.up {
        (ax.across, ax.up)
    } else {
        (ax.up, ax.across)
    };
    let size = [f.dims[u], f.dims[v]];
    let sign = ax.wind[a] as f32;
    let mut speed = Vec::with_capacity(size[0] * size[1]);
    let mut total = Vec::with_capacity(size[0] * size[1]);
    let (mut sum, mut slowest, mut where_) = (0.0f64, f64::MAX, [0usize; 2]);
    for j in 0..size[1] {
        for i in 0..size[0] {
            let mut c = [0; 3];
            c[a] = cut;
            c[u] = i;
            c[v] = j;
            let d = f.data[(c[2] * f.dims[1] + c[1]) * f.dims[0] + c[0]];
            let along = d[a] * sign;
            let g = d[3] + d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
            speed.push(along);
            total.push(g);
            if is_solid(&d) {
                continue;
            }
            // Jones: 2 sqrt(g - p) (1 - sqrt(g)), nothing where no energy was lost.
            let g64 = (g as f64).clamp(0.0, 1.0);
            // The wake ends where the air has all but its full energy; small
            // losses over the wide space outside it are the grid's, not the body's.
            if g64 > WAKE_EDGE {
                continue;
            }
            sum += 2.0 * ((g - d[3]) as f64).max(0.0).sqrt() * (1.0 - g64.sqrt());
            if (along as f64) < slowest {
                (slowest, where_) = (along as f64, [i, j]);
            }
        }
    }
    let cell = f.cell as f64;
    let pa = if ax.up == u { 0 } else { 1 };
    let other = where_[1 - pa];
    let profile = (0..size[pa])
        .map(|k| {
            let (i, j) = if pa == 0 { (k, other) } else { (other, k) };
            let at = j * size[0] + i;
            [
                f.origin[ax.up] + f.cell * k as f32,
                speed[at] * n.speed_m_s as f32,
                total[at],
            ]
        })
        .collect();
    let name = |k: usize| ["x", "y", "z"][k].to_string();
    Ok(Wake {
        station_mm: f.origin[a] as f64 + cell * cut as f64,
        behind_mm: reach * cell,
        cell_mm: cell,
        axes: [name(u), name(v)],
        size,
        origin_mm: [f.origin[u] as f64, f.origin[v] as f64],
        speed,
        total_cp: total,
        cd_wake: sum * cell * cell / n.reference_area_mm2.max(1e-300),
        slowest: if slowest == f64::MAX { 1.0 } else { slowest },
        profile,
        notes: vec![
            "The wake drag is a rough check, not the result: it counts the energy the air has lost by this cut, and on a coarse grid the air loses some to the grid as well as to the body, so it reads high.".into(),
        ],
    })
}

// ---- Surface ----

/// Pressure and friction on the skin, one value per triangle of the mesh.
#[derive(Clone, Serialize)]
pub struct Surface {
    #[serde(skip)]
    pub cp: Vec<f32>,
    /// Skin friction coefficient, negative where the air next to the skin
    /// runs against the wind.
    #[serde(skip)]
    pub cf: Vec<f32>,
    pub triangles: usize,
    pub cp_min: f32,
    pub cp_max: f32,
    pub cf_max: f32,
    /// Share of the skin where the air next to it runs against the wind.
    pub reversed_share: f64,
    /// The surface pressure and friction added up, in N along x, y, z. A
    /// check on the force the solver measures, not a replacement for it.
    pub pressure_force_n: D3,
    pub friction_force_n: D3,
    /// How far off the skin the flow was read, in mm.
    pub read_at_mm: f64,
    pub notes: Vec<String>,
}

pub fn surface(mesh: &Mesh, f: &Field, n: &Numbers, direction: &str) -> Surface {
    let wind = axes(direction).map_or([1.0, 0.0, 0.0], |a| a.wind.map(|v| v as f32));
    // The stress the simulated fluid carries, which is stickier than the real
    // one when the grid cannot follow the real Reynolds number.
    let nu = n.viscosity_m2_s * n.reynolds / n.reynolds_simulated.max(1e-300);
    let off = 1.5 * f.cell;
    let k = (2.0 * nu / (n.speed_m_s.max(1e-12) * off as f64 * 1e-3)) as f32;
    let each: Vec<(f32, f32, V3, f32)> = (0..mesh.tris.len())
        .into_par_iter()
        .map(|t| {
            let [a, b, c] = mesh.corners(t);
            let raw = mesh.face_normal(t);
            let (area, out) = (len(raw) / 2.0, norm(raw));
            let mid = mul(add(add(a, b), c), 1.0 / 3.0);
            let Some((v, _)) = at(f, add(mid, mul(out, off))) else {
                return (0.0, 0.0, [0.0; 3], area);
            };
            let vel = [v[0], v[1], v[2]];
            let along = sub(vel, mul(out, dot(vel, out)));
            let cf = k * len(along) * if dot(along, wind) < 0.0 { -1.0 } else { 1.0 };
            (v[3], cf, norm(along), area)
        })
        .collect();
    let q = n.dynamic_pressure_pa;
    let (mut press, mut rub) = ([0.0f64; 3], [0.0f64; 3]);
    let (mut all, mut back) = (0.0f64, 0.0f64);
    let (mut lo, mut hi, mut most) = (f32::MAX, f32::MIN, 0.0f32);
    for (t, (cp, cf, dir, area)) in each.iter().enumerate() {
        let out = norm(mesh.face_normal(t));
        let m2 = *area as f64 * 1e-6;
        for k in 0..3 {
            press[k] -= *cp as f64 * q * out[k] as f64 * m2;
            rub[k] += cf.abs() as f64 * q * dir[k] as f64 * m2;
        }
        all += m2;
        if *cf < 0.0 {
            back += m2;
        }
        (lo, hi, most) = (lo.min(*cp), hi.max(*cp), most.max(cf.abs()));
    }
    if each.is_empty() {
        (lo, hi) = (0.0, 0.0);
    }
    Surface {
        cp: each.iter().map(|e| e.0).collect(),
        cf: each.iter().map(|e| e.1).collect(),
        triangles: each.len(),
        cp_min: lo,
        cp_max: hi,
        cf_max: most,
        reversed_share: if all > 0.0 { back / all } else { 0.0 },
        pressure_force_n: press,
        friction_force_n: rub,
        read_at_mm: off as f64,
        notes: vec![format!(
            "Pressure and friction are read {:.2} mm off the skin, a cell and a half. Friction is the shear the grid resolves there, so on a thin boundary layer it is an estimate.",
            off
        )],
    }
}

// ---- Files ----

fn num(v: f64) -> String {
    if !v.is_finite() {
        return String::new();
    }
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn csv(head: &[&str], rows: impl Iterator<Item = Vec<f64>>) -> String {
    let mut s = head.join(",");
    s.push('\n');
    for r in rows {
        s.push_str(&r.iter().map(|v| num(*v)).collect::<Vec<_>>().join(","));
        s.push('\n');
    }
    s
}

/// A sweep as a spreadsheet: one row per run, units in the column names.
pub fn table_csv(t: &Table) -> String {
    let x = match t.kind.as_str() {
        "angle" => "angle_of_attack_deg",
        "yaw" => "yaw_deg",
        _ => "speed_m_s",
    };
    csv(
        &[
            x,
            "cl",
            "cd",
            "cs",
            "cm",
            "lift_over_drag",
            "lift_n",
            "drag_n",
            "side_n",
            "pitch_moment_nmm",
            "cd_spread",
            "settled",
            "dynamic_pressure_pa",
            "reynolds",
            "reference_area_mm2",
            "reference_length_mm",
        ],
        t.rows.iter().map(|r| {
            let n = &r.n;
            vec![
                r.x,
                n.cl,
                n.cd,
                n.cs,
                n.cm,
                n.lift_over_drag,
                n.lift_n,
                n.drag_n,
                n.side_n,
                n.pitch_moment_nmm,
                n.cd_spread,
                n.settled as u8 as f64,
                n.dynamic_pressure_pa,
                n.reynolds,
                n.reference_area_mm2,
                n.reference_length_mm,
            ]
        }),
    )
}

/// The drag while the run settled: time in body lengths of wind and in
/// seconds, the coefficient and the force.
pub fn history_csv(r: &Report, n: &Numbers) -> String {
    let per_length = body_length_mm_of(n) / 1000.0 / n.speed_m_s.max(1e-12);
    let qa = n.dynamic_pressure_pa * n.reference_area_mm2 * 1e-6;
    csv(
        &["time_body_lengths", "time_s", "cd", "drag_n"],
        r.history.iter().map(|h| {
            vec![
                h[0] as f64,
                h[0] as f64 * per_length,
                h[1] as f64,
                h[1] as f64 * qa,
            ]
        }),
    )
}

fn body_length_mm_of(n: &Numbers) -> f64 {
    n.reynolds * n.viscosity_m2_s / n.speed_m_s.max(1e-12) * 1000.0
}

pub fn samples_csv(s: &[Sample]) -> String {
    csv(
        &[
            "along_mm",
            "x_mm",
            "y_mm",
            "z_mm",
            "in_fluid",
            "vx_m_s",
            "vy_m_s",
            "vz_m_s",
            "speed_m_s",
            "pressure_pa",
            "cp",
            "total_cp",
        ],
        s.iter().map(|p| {
            vec![
                p.along_mm as f64,
                p.at_mm[0] as f64,
                p.at_mm[1] as f64,
                p.at_mm[2] as f64,
                p.fluid as u8 as f64,
                p.velocity_m_s[0] as f64,
                p.velocity_m_s[1] as f64,
                p.velocity_m_s[2] as f64,
                p.speed_m_s as f64,
                p.pressure_pa as f64,
                p.cp as f64,
                p.total_cp as f64,
            ]
        }),
    )
}

pub fn wake_csv(w: &Wake, n: &Numbers) -> String {
    let head = [
        format!("{}_mm", w.axes[0]),
        format!("{}_mm", w.axes[1]),
        "speed_along_wind_m_s".into(),
        "total_cp".into(),
    ];
    let head: Vec<&str> = head.iter().map(String::as_str).collect();
    csv(
        &head,
        (0..w.size[0] * w.size[1]).map(|k| {
            let (i, j) = (k % w.size[0], k / w.size[0]);
            vec![
                w.origin_mm[0] + w.cell_mm * i as f64,
                w.origin_mm[1] + w.cell_mm * j as f64,
                w.speed[k] as f64 * n.speed_m_s,
                w.total_cp[k] as f64,
            ]
        }),
    )
}

/// A VTK XML file with its arrays appended as raw bytes, as ParaView reads.
struct Vtk {
    kind: &'static str,
    head: String,
    arrays: String,
    data: Vec<u8>,
}

impl Vtk {
    fn new(kind: &'static str, head: String) -> Vtk {
        Vtk {
            kind,
            head,
            arrays: String::new(),
            data: Vec::new(),
        }
    }
    /// One `DataArray` whose bytes go to the end of the file.
    fn array(&mut self, ty: &str, name: &str, parts: usize, bytes: Vec<u8>) -> String {
        let at = self.data.len();
        self.data.extend((bytes.len() as u64).to_le_bytes());
        self.data.extend(bytes);
        format!(
            "<DataArray type=\"{ty}\" Name=\"{name}\" NumberOfComponents=\"{parts}\" format=\"appended\" offset=\"{at}\"/>\n"
        )
    }
    fn finish(self, body: &str) -> Vec<u8> {
        let mut out = format!(
            "<?xml version=\"1.0\"?>\n<VTKFile type=\"{}\" version=\"1.0\" byte_order=\"LittleEndian\" header_type=\"UInt64\">\n{}{}{}<AppendedData encoding=\"raw\">\n_",
            self.kind, self.head, self.arrays, body
        )
        .into_bytes();
        out.extend(self.data);
        out.extend(b"\n</AppendedData>\n</VTKFile>\n");
        out
    }
}

fn bytes(v: impl IntoIterator<Item = f32>) -> Vec<u8> {
    v.into_iter().flat_map(f32::to_le_bytes).collect()
}

/// The whole field as VTK image data (.vti): velocity in m/s, pressure in Pa
/// and as a coefficient, and which cells are the body. Positions are in mm.
pub fn vti(f: &Field, n: &Numbers) -> Vec<u8> {
    let [dx, dy, dz] = f.dims;
    let extent = format!(
        "0 {} 0 {} 0 {}",
        dx.saturating_sub(1),
        dy.saturating_sub(1),
        dz.saturating_sub(1)
    );
    let mut v = Vtk::new(
        "ImageData",
        format!(
            "<ImageData WholeExtent=\"{extent}\" Origin=\"{} {} {}\" Spacing=\"{c} {c} {c}\">\n<Piece Extent=\"{extent}\">\n<PointData Scalars=\"cp\" Vectors=\"velocity_m_s\">\n",
            f.origin[0],
            f.origin[1],
            f.origin[2],
            c = f.cell
        ),
    );
    let (u, q) = (n.speed_m_s as f32, n.dynamic_pressure_pa as f32);
    let arrays = [
        v.array(
            "Float32",
            "velocity_m_s",
            3,
            bytes(f.data.iter().flat_map(|d| [d[0] * u, d[1] * u, d[2] * u])),
        ),
        v.array(
            "Float32",
            "pressure_pa",
            1,
            bytes(f.data.iter().map(|d| d[3] * q)),
        ),
        v.array("Float32", "cp", 1, bytes(f.data.iter().map(|d| d[3]))),
        v.array(
            "UInt8",
            "solid",
            1,
            f.data.iter().map(|d| is_solid(d) as u8).collect(),
        ),
    ];
    v.arrays = arrays.concat();
    v.finish("</PointData>\n</Piece>\n</ImageData>\n")
}

/// The skin as VTK polygons (.vtp) with pressure and friction per triangle.
pub fn vtp(mesh: &Mesh, s: &Surface, n: &Numbers) -> Vec<u8> {
    let ints = |v: Vec<i32>| {
        v.into_iter()
            .flat_map(i32::to_le_bytes)
            .collect::<Vec<u8>>()
    };
    let tris = mesh.tris.len();
    let mut v = Vtk::new(
        "PolyData",
        format!(
            "<PolyData>\n<Piece NumberOfPoints=\"{}\" NumberOfVerts=\"0\" NumberOfLines=\"0\" NumberOfStrips=\"0\" NumberOfPolys=\"{tris}\">\n",
            mesh.verts.len()
        ),
    );
    let q = n.dynamic_pressure_pa as f32;
    let points = v.array(
        "Float32",
        "Points",
        3,
        bytes(mesh.verts.iter().flatten().copied()),
    );
    let join = v.array(
        "Int32",
        "connectivity",
        1,
        ints(mesh.tris.iter().flatten().map(|i| *i as i32).collect()),
    );
    let ends = v.array(
        "Int32",
        "offsets",
        1,
        ints((1..=tris as i32).map(|i| i * 3).collect()),
    );
    let cells = [
        v.array("Float32", "cp", 1, bytes(s.cp.iter().copied())),
        v.array(
            "Float32",
            "pressure_pa",
            1,
            bytes(s.cp.iter().map(|c| c * q)),
        ),
        v.array("Float32", "cf", 1, bytes(s.cf.iter().copied())),
        v.array(
            "Float32",
            "wall_shear_pa",
            1,
            bytes(s.cf.iter().map(|c| c * q)),
        ),
    ];
    v.arrays = format!(
        "<Points>\n{points}</Points>\n<Polys>\n{join}{ends}</Polys>\n<CellData Scalars=\"cp\">\n{}</CellData>\n",
        cells.concat()
    );
    v.finish("</Piece>\n</PolyData>\n")
}

/// What was run, in which units, and what came out: the report to keep.
pub fn report_json(
    r: &Report,
    s: &Settings,
    sweep: Option<&Table>,
    skin: Option<&Surface>,
    wake: Option<&Wake>,
) -> Value {
    let n = numbers(r, s);
    let per_length = body_length_mm_of(&n) / 1000.0 / n.speed_m_s.max(1e-12);
    // The cut's own grids belong in its CSV, not in a report to read.
    let wake = wake.map(|w| {
        json!({"station_mm": w.station_mm, "behind_mm": w.behind_mm, "cd_wake": w.cd_wake,
               "slowest_over_wind": w.slowest, "notes": w.notes})
    });
    json!({
        "made_by": format!("Tessel {}", env!("CARGO_PKG_VERSION")),
        "units": {
            "length": "mm", "area": "mm2", "speed": "m/s", "force": "N", "moment": "N mm",
            "pressure": "Pa above the undisturbed stream", "density": "kg/m3",
            "viscosity": "m2/s (kinematic)", "time": "s", "angle": "deg",
            "coefficients": "force / (dynamic pressure x reference area); cm also / reference length",
        },
        "settings": s,
        "axes": axes(&s.direction),
        "numbers": n,
        "report": r,
        "history": {
            "columns": ["time_body_lengths", "cd"],
            "seconds_per_body_length": per_length,
            "rows": r.history,
        },
        "sweep": sweep,
        "surface": skin,
        "wake": wake,
    })
}

// ---- What the window asks for ----

/// The last run, as far as there is one.
#[derive(Default)]
pub struct Have<'a> {
    pub field: Option<&'a Field>,
    pub report: Option<&'a Report>,
    pub settings: Option<&'a Settings>,
    pub mesh: Option<&'a Mesh>,
    pub table: Option<&'a Table>,
}

fn point(a: &Value, k: &str) -> Result<V3, String> {
    serde_json::from_value(a[k].clone()).map_err(|e| format!("{k}: {e}"))
}

/// The file of one kind: its bytes and the ending it should have.
pub fn file(kind: &str, a: &Value, h: &Have) -> Result<(Vec<u8>, &'static str), String> {
    let none = "Run the wind tunnel first.";
    if kind == "polar" {
        let t = h.table.filter(|t| !t.rows.is_empty());
        return Ok((
            table_csv(t.ok_or("Run a sweep first.")?).into_bytes(),
            "csv",
        ));
    }
    let (r, s, f) = (
        h.report.ok_or(none)?,
        h.settings.ok_or(none)?,
        h.field.ok_or(none)?,
    );
    let n = numbers(r, s);
    let behind = a["behind"].as_f64().unwrap_or(1.0);
    Ok(match kind {
        "report" => {
            let skin = h.mesh.map(|m| surface(m, f, &n, &s.direction));
            let w = wake(f, &s.direction, &n, behind).ok();
            let v = report_json(r, s, h.table, skin.as_ref(), w.as_ref());
            (
                serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?,
                "json",
            )
        }
        "history" => (history_csv(r, &n).into_bytes(), "csv"),
        "rake" => {
            let n_points = a["n"].as_u64().unwrap_or(50) as usize;
            let s = rake(f, &n, point(a, "a")?, point(a, "b")?, n_points);
            (samples_csv(&s).into_bytes(), "csv")
        }
        "wake" => (
            wake_csv(&wake(f, &s.direction, &n, behind)?, &n).into_bytes(),
            "csv",
        ),
        "field" => (vti(f, &n), "vti"),
        "surface" => {
            let m = h.mesh.ok_or(none)?;
            (vtp(m, &surface(m, f, &n, &s.direction), &n), "vtp")
        }
        k => return Err(format!("unknown airflow file {k}")),
    })
}

/// The calls of the Airflow tab that only read the last run.
pub fn call(name: &str, a: &Value, h: &Have) -> Result<Value, String> {
    let none = "Run the wind tunnel first.";
    if name == "flow_export" {
        let kind = a["kind"].as_str().ok_or("kind: missing")?;
        let path = std::path::PathBuf::from(a["path"].as_str().ok_or("path: missing")?);
        let (data, ending) = file(kind, a, h)?;
        let path = if path.extension().is_some() {
            path
        } else {
            path.with_extension(ending)
        };
        return crate::api::write(&path, &data).map(|_| json!(path));
    }
    let (r, s, f) = (
        h.report.ok_or(none)?,
        h.settings.ok_or(none)?,
        h.field.ok_or(none)?,
    );
    let n = numbers(r, s);
    match name {
        "flow_probe" => {
            let count = a["n"].as_u64().unwrap_or(50) as usize;
            Ok(json!(rake(f, &n, point(a, "a")?, point(a, "b")?, count)))
        }
        "flow_wake" => {
            let w = wake(f, &s.direction, &n, a["behind"].as_f64().unwrap_or(1.0))?;
            // The profile and the figures; the whole cut is in the CSV.
            Ok(
                json!({"station_mm": w.station_mm, "behind_mm": w.behind_mm, "cd_wake": w.cd_wake,
                      "slowest": w.slowest, "profile": w.profile, "notes": w.notes}),
            )
        }
        "flow_surface" => Ok(json!(surface(h.mesh.ok_or(none)?, f, &n, &s.direction))),
        _ => Err(format!("unknown call {name}")),
    }
}
