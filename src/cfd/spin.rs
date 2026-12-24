//! Parts that turn in the air: fans, propellers, rotors, wheels.
//!
//! The part's true surface moves through a grid that stands still:
//! - Its shape is kept once, in its own frame, as a table of the distance to
//!   the surface and the way out of it, on points half a cell apart. At every
//!   step the cells it sweeps look themselves up in the table, turned by the
//!   angle it has reached.
//! - Each link that crosses the surface bounces back from the true distance
//!   (Bouzidi), with the surface's own velocity added. A blade thinner than
//!   a cell still stops the air: a link between two cells of air is cut too
//!   when the blade passes between them.
//! - Force and torque are the momentum the links exchange, counted in the
//!   frame of the moving surface (Wen and others 2014), which needs no
//!   correction when cells are covered or uncovered.
//! - A cell the surface uncovers takes its pressure and stress from the air
//!   on the side it opened to, and its speed from the surface, so that it
//!   sends out no pressure spike.
//!
//! A part with an inertia is turned by the air: its speed follows the torque
//! on it, step by step.

use super::body::{self, Place};
use super::{
    B, C, Field, Frame, Level, Options, P, Progress, Q, Report, Settings, VEL, W, opposite,
    populations, to_triangle,
};
use crate::mesh::{Mesh, cross, dot, norm, sub};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use std::sync::atomic::AtomicBool;

/// A part that turns.
#[derive(Clone, Serialize, Deserialize)]
pub struct Spinner {
    pub name: String,
    /// The way its shaft points, in model axes. Any length but zero.
    pub axis: [f64; 3],
    /// A point on the shaft, in model axes and mm.
    pub centre_mm: [f64; 3],
    /// Turns per minute, right-handed about `axis`.
    pub rpm: f64,
    /// Given, the air turns the part, starting at `rpm`. Left out, it is
    /// held at `rpm` whatever the air does.
    #[serde(default)]
    pub inertia_kg_m2: Option<f64>,
}

/// What the air did to a part that turned.
#[derive(Clone, Serialize)]
pub struct Spun {
    pub name: String,
    /// Turns per minute, averaged like the figures below.
    pub rpm: f64,
    /// Force of the air on the part along its axis.
    pub thrust_n: f64,
    /// The whole force of the air on it along the model's x, y and z: a
    /// spinning cylinder's lift, or a wheel's drag.
    pub force_n: [f64; 3],
    /// Torque of the air on the part about its axis.
    pub torque_nm: f64,
    /// Shaft power put in; negative when the air drives the part.
    pub power_w: f64,
    /// Speed of the blade tips through the air over the speed of sound.
    pub tip_mach: f64,
    /// Seconds, thrust, torque and turns per minute.
    pub history: Vec<[f32; 4]>,
}

/// Blow wind past parts that turn, with or without a body that stands still.
///
/// The report's drag, lift and the rest are those of the still body; each
/// turning part has its own entry in `Report::spinners`. A pass is the time
/// the wind takes to travel six body lengths or the slowest part to turn six
/// times, whichever is shorter.
pub fn run_moving(
    still: Option<&Mesh>,
    spinners: &[(Mesh, Spinner)],
    settings: &Settings,
    options: &Options,
    cancel: &AtomicBool,
    progress: &Progress,
) -> Result<(Report, Field), String> {
    if spinners.is_empty() && still.is_none() {
        return Err("There is nothing to put in the wind tunnel.".into());
    }
    if spinners.len() > 200 {
        return Err("The wind tunnel turns 200 parts at most.".into());
    }
    super::tunnel(still, spinners, settings, options, cancel, progress)
}

/// The lattice speed blade tips are run at. Higher is quicker, but the
/// lattice's own sound speed is only 0.58.
pub(super) const TIP_SPEED: f64 = 0.1;
/// Tip speed over wind speed assumed for a part the air turns, for want of
/// knowing it beforehand.
const FREE_RATIO: f64 = 5.0;
/// How much of its own speed the air beside a thin blade keeps. At 1 the
/// blades run away.
const SLIDE: f32 = 0.0;
/// How far from the surface a cell still has to do with it, in cells.
const NEAR: f32 = 1.8;
/// The furthest the table knows, in cells.
const BAND: f32 = 3.6;
/// Stands for "far away" in the grid's record of distances.
const FAR: f32 = 9.0;
/// Points of the table per cell.
const FINE: f32 = 2.0;

/// A turning part as the wind meets it, in tunnel axes and mm.
pub(super) struct Part {
    pub spinner: Spinner,
    pub tris: Vec<[[f64; 3]; 3]>,
    pub axis: [f64; 3],
    pub centre: [f64; 3],
    /// Turning in tunnel axes, right-handed about `axis`, in radians per
    /// second: the other way round where the axes were mirrored.
    pub omega: f64,
    hand: f64,
    /// Which tunnel axis each model axis is, and its sign.
    home: [(usize, f64); 3],
    /// The largest distance from the axis, and how far along it the part
    /// reaches from the centre.
    pub radius: f64,
    along: [f64; 2],
    /// Twice the volume over the surface: how thick a blade is.
    pub thickness: f64,
}

fn dot64(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross64(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

impl Part {
    pub fn new(mesh: &Mesh, spinner: &Spinner, fr: Frame) -> Result<Part, String> {
        let name = &spinner.name;
        let size = dot64(spinner.axis, spinner.axis).sqrt();
        if !(size.is_finite() && size > 0.0) {
            return Err(format!("The axis {name} turns about has no direction."));
        }
        if !(spinner.rpm.is_finite() && spinner.centre_mm.iter().all(|v| v.is_finite())) {
            return Err(format!(
                "The speed or centre of {name} is not a proper number."
            ));
        }
        if spinner
            .inertia_kg_m2
            .is_some_and(|i| !(i.is_finite() && i > 0.0))
        {
            return Err(format!("The inertia of {name} must be above zero."));
        }
        if mesh.tris.is_empty() {
            return Err(format!("{name} has no solid."));
        }
        if mesh.verts.iter().flatten().any(|v| !v.is_finite()) {
            return Err(format!("{name} has corners that are not proper numbers."));
        }
        let sign = fr.sign() as f64;
        let map = |p: [f64; 3]| [p[fr.axis[0]] * sign, p[fr.axis[1]], p[fr.axis[2]]];
        let tris: Vec<[[f64; 3]; 3]> = (0..mesh.tris.len())
            .map(|t| mesh.corners(t).map(|p| map(p.map(|v| v as f64))))
            .collect();
        let (axis, centre) = (map(spinner.axis.map(|v| v / size)), map(spinner.centre_mm));
        let (mut radius, mut along) = (0.0f64, [f64::MAX, f64::MIN]);
        for p in tris.iter().flatten() {
            let r = [0, 1, 2].map(|k| p[k] - centre[k]);
            let a = dot64(r, axis);
            along = [along[0].min(a), along[1].max(a)];
            radius = radius.max((dot64(r, r) - a * a).max(0.0).sqrt());
        }
        let area: f64 = tris
            .iter()
            .map(|t| {
                let e = [1, 2].map(|i| [0, 1, 2].map(|k| t[i][k] - t[0][k]));
                let n = cross64(e[0], e[1]);
                dot64(n, n).sqrt() / 2.0
            })
            .sum();
        // Two of the six wind directions mirror the axes, and a mirror turns
        // the other way.
        let hand = if (fr.axis == [1, 0, 2]) != fr.flip {
            -1.0
        } else {
            1.0
        };
        Ok(Part {
            spinner: spinner.clone(),
            tris,
            axis,
            centre,
            omega: hand * spinner.rpm * TAU / 60.0,
            hand,
            home: std::array::from_fn(|m| {
                let k = fr.axis.iter().position(|a| *a == m).unwrap();
                (k, if k == 0 { sign } else { 1.0 })
            }),
            radius,
            along,
            thickness: 2.0 * mesh.volume().abs() / area.max(1e-30),
        })
    }

    /// The box the part sweeps.
    pub fn swept(&self) -> [[f64; 3]; 2] {
        let mut b = [[0.0; 3]; 2];
        for k in 0..3 {
            let wide = self.radius * (1.0 - self.axis[k] * self.axis[k]).max(0.0).sqrt();
            let ends = self.along.map(|a| self.centre[k] + a * self.axis[k]);
            b[0][k] = ends[0].min(ends[1]) - wide;
            b[1][k] = ends[0].max(ends[1]) + wide;
        }
        b
    }

    /// The fastest its tips may go, in m/s, as far as can be told.
    pub fn tip_speed(&self, wind: f64) -> f64 {
        let tip = self.omega.abs() * self.radius * 1e-3;
        if self.spinner.inertia_kg_m2.is_some() {
            tip.max(FREE_RATIO * wind)
        } else {
            tip
        }
    }
}

/// A turning part on its grid, in cells and steps of that grid.
pub(super) struct Rotor {
    /// Index into the parts the run was given.
    pub part: usize,
    axis: [f64; 3],
    centre: [f64; 3],
    pub radius: f64,
    along: [f64; 2],
    pub angle: f64,
    pub omega: f64,
    inertia: Option<f64>,
    /// Distance to the surface (negative inside) and the way out of it, on
    /// points `1 / FINE` apart, x fastest, from `origin`.
    table: Vec<[f32; 4]>,
    n: [usize; 3],
    origin: [f32; 3],
    /// Momentum taken from the air since it was last asked: force, then
    /// torque about the centre, then the part of both that went straight
    /// through the surface, which is pressure.
    pub taken: [f64; 12],
    last_torque: f64,
    /// How freely air slides along it: 1 on thin blades whose boundary layer
    /// is much thinner than a cell, 0 where the cells can carry the layer.
    slip: f32,
}

impl Rotor {
    pub fn new(part: usize, p: &Part, place: &Place, omega: f64, inertia: Option<f64>) -> Rotor {
        let h = place.h;
        let fine = h / FINE as f64;
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for c in p.tris.iter().flatten() {
            for k in 0..3 {
                lo[k] = lo[k].min(c[k]);
                hi[k] = hi[k].max(c[k]);
            }
        }
        let margin = (BAND as f64 + 0.5) * h;
        let first = [0, 1, 2].map(|k| lo[k] - margin);
        let n = [0, 1, 2].map(|k| ((hi[k] - lo[k] + 2.0 * margin) / fine).ceil() as usize + 1);
        let (inside, _) = body::fill(
            &p.tris,
            &Place {
                n,
                h: fine,
                origin: first,
                first: [0; 3],
                end: n,
                ground: false,
                slippery: false,
            },
        );
        let near: Vec<([[f32; 3]; 3], [f32; 3])> = p
            .tris
            .iter()
            .map(|t| {
                let t = t.map(|c| [0, 1, 2].map(|k| ((c[k] - first[k]) / fine) as f32));
                (t, norm(cross(sub(t[1], t[0]), sub(t[2], t[0]))))
            })
            .collect();
        // Mirrored axes turn the triangles inside out.
        let out = if p.hand < 0.0 { -1.0 } else { 1.0 };
        let reach = BAND * FINE;
        let mut table = vec![[BAND, 0.0, 0.0, 0.0]; n[0] * n[1] * n[2]];
        table
            .par_chunks_mut(n[0] * n[1])
            .enumerate()
            .for_each(|(z, table)| {
                for (t, face) in &near {
                    let low = |k: usize| t[0][k].min(t[1][k]).min(t[2][k]) - reach;
                    let high = |k: usize| t[0][k].max(t[1][k]).max(t[2][k]) + reach;
                    if (z as f32) < low(2) || z as f32 > high(2) {
                        continue;
                    }
                    let span = |k: usize| {
                        (low(k).ceil().max(0.0) as usize)
                            ..((high(k).floor() + 1.0).max(0.0) as usize).min(n[k])
                    };
                    for y in span(1) {
                        for x in span(0) {
                            let p = [x as f32, y as f32, z as f32];
                            let d = to_triangle(p, *t) / FINE;
                            let here = &mut table[y * n[0] + x];
                            if d < here[0] {
                                let way = nearest_way(p, *t);
                                *here = if d > 1e-3 {
                                    [d, way[0], way[1], way[2]]
                                } else {
                                    [d, out * face[0], out * face[1], out * face[2]]
                                };
                            }
                        }
                    }
                }
                for (i, v) in table.iter_mut().enumerate() {
                    if inside[z * n[0] * n[1] + i] {
                        // On the surface itself the face says which way is out.
                        let turn = if v[0] > 1e-3 { -1.0 } else { 1.0 };
                        *v = [-v[0], turn * v[1], turn * v[2], turn * v[3]];
                    }
                }
            });
        Rotor {
            part,
            axis: p.axis,
            centre: [0, 1, 2].map(|k| (p.centre[k] - place.origin[k]) / h),
            radius: p.radius / h,
            along: p.along.map(|a| a / h),
            angle: 0.0,
            omega,
            inertia,
            table,
            n,
            origin: [0, 1, 2].map(|k| ((first[k] - p.centre[k]) / h) as f32),
            taken: [0.0; 12],
            last_torque: 0.0,
            slip: 0.0,
        }
    }

    /// Let air slide along the part if it is made of thin blades. A ball or
    /// a wheel keeps its grip: where the flow lets go of it depends on that.
    pub fn slide_by(&mut self, f: &Friction, p: &Part) {
        if p.thickness < 0.15 * p.radius {
            self.slip = f.share as f32 * SLIDE;
        }
    }

    /// Distance and way out at a point of the part's own frame, relative to
    /// the centre: the nearest point of the table, and from there as if the
    /// surface were flat.
    #[inline]
    fn look(&self, p: [f32; 3]) -> [f32; 4] {
        let mut i = [0usize; 3];
        let mut rest = [0.0f32; 3];
        for k in 0..3 {
            let g = (p[k] - self.origin[k]) * FINE;
            let near = (g + 0.5).floor();
            if !(near >= 0.0 && near < self.n[k] as f32) {
                return [FAR, 0.0, 0.0, 0.0];
            }
            i[k] = near as usize;
            rest[k] = (g - near) / FINE;
        }
        let v = self.table[(i[2] * self.n[1] + i[1]) * self.n[0] + i[0]];
        if v[0].abs() >= BAND {
            return [FAR * v[0].signum(), 0.0, 0.0, 0.0];
        }
        [
            v[0] + v[1] * rest[0] + v[2] * rest[1] + v[3] * rest[2],
            v[1],
            v[2],
            v[3],
        ]
    }

    /// The turn from the part's own frame into the tunnel's.
    fn turn(&self) -> [[f32; 3]; 3] {
        let (s, c) = self.angle.sin_cos();
        let a = self.axis;
        std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                let (k, same) = (3 - i.min(2) - j.min(2), i == j);
                let skew = if same {
                    0.0
                } else if (i + 1) % 3 == j {
                    -a[k]
                } else {
                    a[k]
                };
                ((if same { c } else { 0.0 }) + s * skew + (1.0 - c) * a[i] * a[j]) as f32
            })
        })
    }
}

/// The unit way from the nearest point of a triangle to `p`, by feeling out
/// the distance on both sides.
fn nearest_way(p: [f32; 3], t: [[f32; 3]; 3]) -> [f32; 3] {
    let e = 0.02;
    norm([0, 1, 2].map(|k| {
        let (mut a, mut b) = (p, p);
        a[k] += e;
        b[k] -= e;
        to_triangle(a, t) - to_triangle(b, t)
    }))
}

/// A population a turning part sends back.
struct Back {
    x: u32,
    dir: u8,
    value: f32,
}

/// One slab's part in a step.
#[derive(Default)]
struct Slab {
    /// Cells a part may reach, near ones of those, and cells deep inside.
    swept: Vec<u32>,
    near: Vec<u32>,
    deep: Vec<u32>,
    links: Vec<Back>,
    rows: Vec<u32>,
    /// Cells inside a part, with the velocity it has there.
    inside: Vec<(u32, [f32; 3])>,
    fresh: Vec<u32>,
    taken: Vec<[f64; 12]>,
}

/// Every part that turns on one grid.
pub(super) struct Swing {
    pub rotors: Vec<Rotor>,
    slabs: Vec<Slab>,
    /// For each cell of the grid: distance to the nearest part, the way out
    /// of it in that part's own frame, and which part it is.
    near: Vec<[f32; 4]>,
    who: Vec<u8>,
    fresh: Vec<bool>,
    /// Steps until the lists of near cells must be made anew.
    until: usize,
}

/// A part's place at one step, ready for use.
struct Pose {
    turn: [[f32; 3]; 3],
    /// Each direction of the lattice in the part's own frame.
    ways: [[f32; 3]; Q],
    centre: [f32; 3],
    /// Turning, as a vector.
    omega: [f32; 3],
}

impl Pose {
    fn of(r: &Rotor) -> Pose {
        let turn = r.turn();
        let own = |v: [f32; 3]| -> [f32; 3] {
            std::array::from_fn(|k| turn[0][k] * v[0] + turn[1][k] * v[1] + turn[2][k] * v[2])
        };
        Pose {
            turn,
            ways: std::array::from_fn(|i| own(C[i].map(|v| v as f32))),
            centre: r.centre.map(|v| v as f32),
            omega: r.axis.map(|v| (v * r.omega) as f32),
        }
    }
    fn own(&self, p: [f32; 3]) -> [f32; 3] {
        let v = sub(p, self.centre);
        let t = &self.turn;
        std::array::from_fn(|k| t[0][k] * v[0] + t[1][k] * v[1] + t[2][k] * v[2])
    }
    fn world(&self, v: [f32; 3]) -> [f32; 3] {
        self.turn.map(|row| dot(row, v))
    }
    fn speed(&self, p: [f32; 3]) -> [f32; 3] {
        cross(self.omega, sub(p, self.centre))
    }
}

impl Swing {
    /// Put the parts on their grid, whose cells filled by the still body
    /// they leave alone.
    pub fn new(rotors: Vec<Rotor>, level: &mut Level) -> Swing {
        let [nx, ny, nz] = level.n;
        let slabs = (0..nz)
            .into_par_iter()
            .map(|z| {
                let mut slab = Slab::default();
                if !(level.lo[2]..level.hi[2]).contains(&z) {
                    return slab;
                }
                for y in level.lo[1]..level.hi[1] {
                    for x in level.lo[0]..level.hi[0] {
                        let p = [x as f64, y as f64, z as f64];
                        let reached = rotors.iter().any(|r| {
                            let v = [0, 1, 2].map(|k| p[k] - r.centre[k]);
                            let a = dot64(v, r.axis);
                            a > r.along[0] - 2.5
                                && a < r.along[1] + 2.5
                                && dot64(v, v) - a * a < (r.radius + 2.5).powi(2)
                        });
                        if reached && !level.is_solid((z * ny + y) * nx + x) {
                            slab.swept.push((y * nx + x) as u32);
                        }
                    }
                }
                slab
            })
            .collect();
        if level.solid.is_empty() {
            level.solid = vec![false; nx * ny * nz];
        }
        let mut swing = Swing {
            rotors,
            slabs,
            near: vec![[FAR, 0.0, 0.0, 0.0]; nx * ny * nz],
            who: vec![0; nx * ny * nz],
            fresh: vec![false; nx * ny * nz],
            until: 0,
        };
        swing.place(level);
        swing
    }

    fn poses(&self) -> Vec<Pose> {
        self.rotors.iter().map(Pose::of).collect()
    }

    /// Find every cell's distance to the parts where they are now, and which
    /// cells they cover.
    fn place(&mut self, level: &mut Level) {
        let poses = self.poses();
        let [nx, ny, _] = level.n;
        let plane = nx * ny;
        let fastest = self
            .rotors
            .iter()
            .map(|r| r.omega.abs() * r.radius)
            .fold(0.0, f64::max);
        let whole = self.until == 0;
        if whole {
            // The near cells stay the near cells until something could have
            // come from beyond them.
            self.until = ((1.2 / (1.2 * fastest).max(1e-9)) as usize).clamp(1, 12);
        }
        self.until -= 1;
        let rotors = &self.rotors;
        self.slabs
            .par_iter_mut()
            .zip(self.near.par_chunks_mut(plane))
            .zip(self.who.par_chunks_mut(plane))
            .zip(self.fresh.par_chunks_mut(plane))
            .zip(level.solid.par_chunks_mut(plane))
            .enumerate()
            .for_each(|(z, ((((slab, near), who), fresh), solid))| {
                for i in slab.fresh.drain(..) {
                    fresh[i as usize] = false;
                }
                if whole {
                    slab.near.clear();
                    slab.deep.clear();
                }
                slab.inside.clear();
                let list = if whole { &slab.swept } else { &slab.near };
                let mut close = Vec::new();
                for &i in list {
                    let p = [(i as usize % nx) as f32, (i as usize / nx) as f32, z as f32];
                    let mut best = ([FAR, 0.0, 0.0, 0.0], 0);
                    for (k, r) in rotors.iter().enumerate() {
                        let v = r.look(poses[k].own(p));
                        if v[0] < best.0[0] {
                            best = (v, k);
                        }
                    }
                    let (v, k) = best;
                    let i_ = i as usize;
                    (near[i_], who[i_]) = (v, k as u8);
                    let covered = v[0] < 0.0;
                    if solid[i_] && !covered {
                        fresh[i_] = true;
                        slab.fresh.push(i);
                    }
                    solid[i_] = covered;
                    if covered && (v[0] > -FAR || !whole) {
                        slab.inside.push((i, poses[k].speed(p)));
                    }
                    if whole {
                        if v[0] <= -FAR {
                            slab.deep.push(i);
                        } else if v[0] < NEAR + 1.25 {
                            close.push(i);
                        }
                    }
                }
                if whole {
                    slab.near = close;
                }
                for &i in &slab.deep {
                    let p = [(i as usize % nx) as f32, (i as usize / nx) as f32, z as f32];
                    slab.inside
                        .push((i, poses[who[i as usize] as usize].speed(p)));
                }
            });
    }

    /// Turn the parts one step on and work out what they send back. `f`
    /// holds the grid's populations before the step.
    pub fn advance(&mut self, level: &mut Level, f: &mut [f32]) {
        for r in &mut self.rotors {
            r.angle = (r.angle + r.omega).rem_euclid(TAU);
        }
        self.place(level);
        let poses = self.poses();
        self.refill(level, f, &poses);
        self.links(level, f, &poses);
        for (k, r) in self.rotors.iter_mut().enumerate() {
            let mut sum = [0.0; 12];
            for s in &self.slabs {
                if let Some(t) = s.taken.get(k) {
                    for i in 0..12 {
                        sum[i] += t[i];
                    }
                }
            }
            for i in 0..12 {
                r.taken[i] += sum[i];
            }
            if let Some(inertia) = r.inertia {
                // Two steps' mean: the lattice's torque flickers between
                // odd and even steps.
                let torque = dot64([sum[3], sum[4], sum[5]], r.axis);
                r.omega += 0.5 * (torque + r.last_torque) / inertia;
                r.last_torque = torque;
            }
        }
    }

    /// Fill the cells a part has just uncovered.
    fn refill(&self, level: &Level, f: &mut [f32], poses: &[Pose]) {
        let [nx, ny, _] = level.n;
        let (plane, slab) = (nx * ny, level.slab());
        let from = &*f;
        let filled: Vec<(usize, usize, [f32; Q], [f32; 3])> = self
            .slabs
            .par_iter()
            .enumerate()
            .flat_map_iter(|(z, s)| {
                s.fresh.iter().map(move |&i| {
                    let i = i as usize;
                    let (x, y) = (i % nx, i / nx);
                    let cell = z * plane + i;
                    let v = self.near[cell];
                    let pose = &poses[self.who[cell] as usize];
                    let wall = pose.speed([x as f32, y as f32, z as f32]);
                    let way = pose.world([v[1], v[2], v[3]]);
                    // The air beside it on the side it opened to; failing
                    // that, on any side.
                    for least in [0.5, -2.0] {
                        let (mut sum, mut n) = ([0.0f32; Q], 0.0f32);
                        for (c, w) in C.iter().zip(W).skip(1) {
                            let to = [x as i32 + c[0], y as i32 + c[1], z as i32 + c[2]]
                                .map(|v| v as usize);
                            let j = (to[2] * ny + to[1]) * nx + to[0];
                            let facing = dot(c.map(|v| v as f32), way);
                            if facing < least
                                || level.solid[j]
                                || self.fresh[j]
                                || level.in_hole(to[0], to[1], to[2])
                            {
                                continue;
                            }
                            for q in 0..Q {
                                sum[q] += w * from[to[2] * slab + q * plane + to[1] * nx + to[0]];
                            }
                            n += w;
                        }
                        if n == 0.0 {
                            continue;
                        }
                        let mut sum = sum.map(|v| v / n);
                        let dr: f32 = sum.iter().sum();
                        let had: [f32; 3] = std::array::from_fn(|k| {
                            (0..Q).map(|q| C[q][k] as f32 * sum[q]).sum::<f32>() / (1.0 + dr)
                        });
                        let share = v[0].clamp(0.0, 1.0) / (v[0].clamp(0.0, 1.0) + 1.0);
                        let u: [f32; 3] =
                            std::array::from_fn(|k| wall[k] + share * (had[k] - wall[k]));
                        let (old, new) = (
                            populations(dr, had, [0.0; 6], 1.0),
                            populations(dr, u, [0.0; 6], 1.0),
                        );
                        for q in 0..Q {
                            sum[q] += new[q] - old[q];
                        }
                        return (z, i, sum, u);
                    }
                    (z, i, populations(0.0, wall, [0.0; 6], 1.0), wall)
                })
            })
            .collect();
        for (z, i, v, u) in filled {
            for q in 0..Q {
                f[z * slab + q * plane + i] = v[q];
            }
            for a in 0..3 {
                f[z * slab + (VEL + a) * plane + i] = u[a];
            }
        }
    }

    /// Every link a part cuts: what comes back along it, and the push.
    fn links(&mut self, level: &Level, f: &[f32], poses: &[Pose]) {
        let [nx, ny, _] = level.n;
        let (plane, slab_size) = (nx * ny, level.slab());
        let (near, who, rotors) = (&self.near, &self.who, &self.rotors);
        self.slabs.par_iter_mut().enumerate().for_each(|(z, slab)| {
            slab.links.clear();
            slab.rows.clear();
            slab.rows.resize(ny + 1, 0);
            slab.taken.clear();
            slab.taken.resize(rotors.len(), [0.0; 12]);
            let mut row = 0;
            for &i in &slab.near {
                let i = i as usize;
                let cell = z * plane + i;
                let here = near[cell];
                if !(0.0..NEAR).contains(&here[0]) {
                    continue;
                }
                let first = slab.links.len();
                let out = poses[who[cell] as usize].world([here[1], here[2], here[3]]);
                let (x, y) = (i % nx, i / nx);
                while row < y {
                    row += 1;
                    slab.rows[row] = slab.links.len() as u32;
                }
                let at = z * slab_size + i;
                for (d, c) in C.iter().enumerate().skip(1) {
                    let from = [x as i32 - c[0], y as i32 - c[1], z as i32 - c[2]];
                    let other = (from[2] as usize * ny + from[1] as usize) * nx + from[0] as usize;
                    let there = near[other];
                    // The near side: the part this cell is beside, or the one
                    // that fills the cell the link comes from.
                    let covered = level.solid[other];
                    let k = if covered { who[other] } else { who[cell] } as usize;
                    let q = if covered {
                        if there[0] >= 0.0 {
                            // The still body: its own links see to that.
                            continue;
                        }
                        let mine = who[cell] as usize == k;
                        // Where the link meets the surface as if it were
                        // flat, or if it is met too squarely askew, by the
                        // two distances.
                        let facing = dot([here[1], here[2], here[3]], poses[k].ways[d]);
                        let q = here[0] / facing.max(1e-6);
                        if mine && facing > 0.3 && q <= 1.0 {
                            q
                        } else {
                            here[0] / (here[0] - there[0]).max(1e-6)
                        }
                    } else {
                        // Both ends in the air. A part thinner than a cell
                        // may still lie between them: each end then sees the
                        // surface facing it, with the other end behind.
                        if there[0] >= NEAR || who[other] as usize != k {
                            continue;
                        }
                        let way = poses[k].ways[d];
                        let (a, b) = (
                            dot([here[1], here[2], here[3]], way),
                            -dot([there[1], there[2], there[3]], way),
                        );
                        if a <= 0.05 || b <= 0.05 {
                            continue;
                        }
                        let (enter, leave) = (here[0] / a, 1.0 - there[0] / b);
                        if enter > 1.0 || leave < 0.0 || enter > leave + 0.1 {
                            continue;
                        }
                        // And not merely past its edge.
                        let middle = 0.5 * (enter + leave);
                        let p = [
                            x as f32 - middle * c[0] as f32,
                            y as f32 - middle * c[1] as f32,
                            z as f32 - middle * c[2] as f32,
                        ];
                        if rotors[k].look(poses[k].own(p))[0] > 0.1 {
                            continue;
                        }
                        enter
                    }
                    .clamp(0.02, 1.0);
                    let o = opposite(d);
                    let wall = [
                        x as f32 - q * c[0] as f32,
                        y as f32 - q * c[1] as f32,
                        z as f32 - q * c[2] as f32,
                    ];
                    let u = poses[k].speed(wall);
                    let drag = 6.0 * W[d] * dot(c.map(|v| v as f32), u);
                    let sent = f[at + o * plane];
                    let back = if q >= 0.5 {
                        let s = 0.5 / q;
                        s * (sent + drag) + (1.0 - s) * f[at + d * plane]
                    } else {
                        let to =
                            [x as i32 + c[0], y as i32 + c[1], z as i32 + c[2]].map(|v| v as usize);
                        let far = (to[2] * ny + to[1]) * nx + to[0];
                        if level.solid[far] || (level.ground && to[2] == 0) {
                            sent + drag
                        } else {
                            let behind = f[to[2] * slab_size + o * plane + to[1] * nx + to[0]];
                            2.0 * q * sent + (1.0 - 2.0 * q) * behind + drag
                        }
                    };
                    slab.links.push(Back {
                        x: x as u32,
                        dir: d as u8,
                        value: back,
                    });
                    let push: [f64; 3] = std::array::from_fn(|a| {
                        C[o][a] as f64 * (sent as f64 + back as f64)
                            - u[a] as f64 * (sent as f64 - back as f64)
                    });
                    let arm: [f64; 3] =
                        std::array::from_fn(|a| wall[a] as f64 - rotors[k].centre[a]);
                    let turn = cross64(arm, push);
                    let n = out.map(|v| v as f64);
                    let through = dot64(push, n);
                    let press = n.map(|v| v * through);
                    let twist = cross64(arm, press);
                    let taken = &mut slab.taken[k];
                    for a in 0..3 {
                        taken[a] += push[a];
                        taken[3 + a] += turn[a];
                        taken[6 + a] += press[a];
                        taken[9 + a] += twist[a];
                    }
                }
                let k = who[cell] as usize;
                let slip = rotors[k].slip;
                if slip == 0.0 || slab.links.len() == first {
                    continue;
                }
                // The real boundary layer is far thinner than a cell. Holding
                // the air in the first cell to the surface would make one as
                // thick as the cells, which robs a blade of its lift; so it
                // slides along at its own speed, and friction is worked out
                // apart (see `friction`).
                let at_cell = [x as f32, y as f32, z as f32];
                let wall = poses[k].speed(at_cell);
                let air: [f32; 3] = std::array::from_fn(|a| f[at + (VEL + a) * plane] - wall[a]);
                let through = dot(air, out);
                let slide: [f32; 3] = std::array::from_fn(|a| slip * (air[a] - through * out[a]));
                // What this adds to the links must not add mass.
                let (mut sum, mut all) = (0.0, 0.0);
                for l in &slab.links[first..] {
                    let w = W[l.dir as usize];
                    sum += w * dot(C[l.dir as usize].map(|v| v as f32), slide);
                    all += w;
                }
                let mean = sum / all;
                let mut less = [0.0f64; 3];
                for l in &mut slab.links[first..] {
                    let c = C[l.dir as usize].map(|v| v as f32);
                    let more = 6.0 * W[l.dir as usize] * (dot(c, slide) - mean);
                    l.value += more;
                    for a in 0..3 {
                        less[a] += (wall[a] - c[a]) as f64 * more as f64;
                    }
                }
                let arm: [f64; 3] = std::array::from_fn(|a| {
                    (at_cell[a] - here[0] * out[a]) as f64 - rotors[k].centre[a]
                });
                let turn = cross64(arm, less);
                let taken = &mut slab.taken[k];
                for a in 0..3 {
                    taken[a] += less[a];
                    taken[3 + a] += turn[a];
                }
            }
            while row < ny {
                row += 1;
                slab.rows[row] = slab.links.len() as u32;
            }
        });
    }

    /// Hand the step what the parts send back to the cells from `x` on.
    #[inline]
    pub fn bounce(
        &self,
        [x, y, z]: [usize; 3],
        next: &mut usize,
        f: &mut [[f32; B]; Q],
        touches: &mut [bool; B],
    ) -> bool {
        let slab = &self.slabs[z];
        let end = slab.rows[y + 1] as usize;
        let start = *next;
        while *next < end && (slab.links[*next].x as usize) < x + B {
            let l = &slab.links[*next];
            f[l.dir as usize][l.x as usize - x] = l.value;
            touches[l.x as usize - x] = true;
            *next += 1;
        }
        *next > start
    }

    pub fn first(&self, y: usize, z: usize) -> usize {
        self.slabs[z].rows.get(y).map_or(0, |v| *v as usize)
    }

    /// The cells inside the parts hold no air, only the parts' velocity.
    pub fn settle(&self, out: &mut [f32], z: usize, plane: usize) {
        for (i, u) in &self.slabs[z].inside {
            for q in 0..P {
                out[q * plane + *i as usize] = if q < VEL { 0.0 } else { u[q - VEL] };
            }
        }
    }
}

/// What was measured on one part at one time.
#[derive(Clone, Copy)]
pub(super) struct Sample {
    /// Trunk steps from the start to the middle of the sample.
    pub at: f64,
    pub thrust_n: f64,
    pub torque_nm: f64,
    /// The whole force, in model axes.
    pub force_n: [f64; 3],
    /// The parts of these that are pressure.
    pub pressed: [f64; 2],
    /// Radians per second, right-handed about the axis in model axes.
    pub omega: f64,
}

/// Units of the trunk's cells and steps.
#[derive(Clone, Copy)]
pub(super) struct Units {
    /// Cell in metres, step in seconds, density in kg/m3.
    pub cell: f64,
    pub step: f64,
    pub density: f64,
}

impl Units {
    pub fn newtons(&self) -> f64 {
        self.density * self.cell.powi(4) / self.step.powi(2)
    }
}

/// The air a part turns in: SI units, and the Reynolds number on the run at
/// which a boundary layer turns turbulent.
#[derive(Clone, Copy)]
pub(super) struct Air {
    pub wind: f64,
    pub density: f64,
    pub viscosity: f64,
    pub sound: f64,
    pub transition: f64,
}

/// Take what a rotor has gathered over `steps` of its own grid, whose cells
/// are `ratio` of the trunk's.
pub(super) fn sample(r: &mut Rotor, p: &Part, u: Units, ratio: f64, steps: f64, at: f64) -> Sample {
    let newtons = u.newtons() * ratio * ratio / steps;
    let taken = std::mem::take(&mut r.taken);
    let along = |k: usize| dot64([taken[k], taken[k + 1], taken[k + 2]], p.axis) * newtons;
    let lever = p.hand * u.cell * ratio;
    Sample {
        at,
        thrust_n: along(0),
        torque_nm: along(3) * lever,
        force_n: p.home.map(|(k, sign)| taken[k] * sign * newtons),
        pressed: [along(6), along(9) * lever],
        omega: p.hand * r.omega / (u.step * ratio),
    }
}

/// The friction of real boundary layers on a part, as thrust and torque in
/// the part's own sense.
pub(super) struct Friction {
    pub thrust_n: f64,
    pub torque_nm: f64,
    /// How far to go by it rather than by the cells' own friction: all the
    /// way where a layer is thinner than two cells, not at all from four.
    pub share: f64,
}

/// Work friction out by the flat-plate laws, as `surface.rs` does for a
/// still body, from the speed of the surface through the wind and the
/// distance the air has run along the blade. The speed the blade adds to the
/// air around it is left out.
pub(super) fn friction(r: &Rotor, p: &Part, omega: f64, air: Air, cell_mm: f64) -> Friction {
    let Air {
        wind,
        density,
        viscosity,
        transition,
        ..
    } = air;
    let sum = p
        .tris
        .par_iter()
        .map(|t| {
            let e = [1, 2].map(|i| [0, 1, 2].map(|k| t[i][k] - t[0][k]));
            let cross = cross64(e[0], e[1]);
            let twice = dot64(cross, cross).sqrt();
            if twice <= 0.0 {
                return [0.0; 4];
            }
            let n = cross.map(|v| p.hand * v / twice);
            let area = twice / 2.0 * 1e-6;
            let at = [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0 - p.centre[k]);
            let own = cross64(p.axis.map(|a| a * omega), at.map(|v| v * 1e-3));
            // The air as the surface sees it, along the surface.
            let air = [wind - own[0], -own[1], -own[2]];
            let through = dot64(air, n);
            let air: [f64; 3] = std::array::from_fn(|k| air[k] - through * n[k]);
            let speed = dot64(air, air).sqrt();
            if speed < 1e-9 {
                return [0.0; 4];
            }
            let way = air.map(|v| v / speed);
            // Upstream along the skin until the blade ends.
            let mut run = 1.0;
            while run < 2.0 * r.radius {
                let q = [0, 1, 2].map(|k| (at[k] / cell_mm - way[k] * run) as f32);
                if r.look(q)[0] > 0.75 {
                    break;
                }
                run += 1.0;
            }
            let run = run * cell_mm * 1e-3;
            let re = (speed * run / viscosity).max(1.0);
            let local = if re < transition {
                0.664 / re.sqrt()
            } else {
                0.0592 / re.powf(0.2)
            };
            let pull = 0.5 * density * speed * speed * local * area;
            let force = way.map(|v| v * pull);
            let torque = cross64(at.map(|v| v * 1e-3), force);
            let layer = 5.0 * run / re.sqrt() / (cell_mm * 1e-3);
            [
                dot64(force, p.axis),
                dot64(torque, p.axis) * p.hand,
                area,
                area * layer,
            ]
        })
        .reduce(|| [0.0; 4], |a, b| std::array::from_fn(|k| a[k] + b[k]));
    Friction {
        thrust_n: sum[0],
        torque_nm: sum[1],
        share: ((4.0 - sum[3] / sum[2].max(1e-30)) / 2.0).clamp(0.0, 1.0),
    }
}

/// A part's figures over the later part of the run: whole turns of it only,
/// so that no blade counts more than another. Also says what cannot be
/// stood behind.
pub(super) fn report(
    p: &Part,
    samples: &[Sample],
    friction: &dyn Fn(f64) -> Friction,
    u: Units,
    air: Air,
    cells_thick: f64,
    [withheld, notes]: [&mut Vec<String>; 2],
) -> Spun {
    let (wind, sound) = (air.wind, air.sound);
    let name = p.spinner.name.clone();
    let late = &samples[samples.len() / 2..];
    let spin = late.iter().map(|s| s.omega).sum::<f64>() / late.len().max(1) as f64;
    let (from, to) = (
        late.first().map_or(0.0, |s| s.at),
        late.last().map_or(0.0, |s| s.at),
    );
    let turn = TAU / (spin.abs() * u.step).max(1e-30);
    let turns = ((to - from) / turn).floor();
    let start = if turns >= 1.0 {
        to - turns * turn
    } else {
        from
    };
    let used: Vec<&Sample> = late.iter().filter(|s| s.at > start - 1e-9).collect();
    let mean = |list: &[&Sample], f: &dyn Fn(&Sample) -> f64| {
        list.iter().map(|s| f(s)).sum::<f64>() / list.len().max(1) as f64
    };
    let omega = mean(&used, &|s| s.omega);
    let (thrust_n, torque_nm) = (mean(&used, &|s| s.thrust_n), mean(&used, &|s| s.torque_nm));
    // The air's friction in place of the cells'.
    let real = friction(p.hand * omega);
    let given = [
        thrust_n - mean(&used, &|s| s.pressed[0]),
        torque_nm - mean(&used, &|s| s.pressed[1]),
    ];
    let correction = [
        real.share * (real.thrust_n - given[0]),
        real.share * (real.torque_nm - given[1]),
    ];
    let (thrust_n, torque_nm) = (thrust_n + correction[0], torque_nm + correction[1]);
    let power_w = -torque_nm * omega;
    // The correction to the thrust is along the axis.
    let size = dot64(p.spinner.axis, p.spinner.axis).sqrt();
    let force_n = std::array::from_fn(|k| {
        mean(&used, &|s| s.force_n[k]) + correction[0] * p.spinner.axis[k] / size
    });
    if real.share > 0.0 {
        notes.push(format!(
            "Friction on {name} is worked out from the speed of its surface through the air by the flat-plate laws: torque {:.4e} N m from friction, where the cells alone gave {:.4e}; pressure gives {:.4e}. The history shows what the cells gave.",
            real.torque_nm, given[1], torque_nm - correction[1] - given[1]
        ));
    }
    // How fast the tips go through the air: the wind along the axis and the
    // turning, at right angles, and the wind across it on top.
    let along = p.axis[0].abs() * wind;
    let across = wind * (1.0 - p.axis[0] * p.axis[0]).max(0.0).sqrt();
    let tip = (along.powi(2) + (omega.abs() * p.radius * 1e-3 + across).powi(2)).sqrt();
    let tip_mach = tip / sound;
    let mut hold = |why: String| {
        for what in ["thrust_n", "torque_nm", "power_w"] {
            withheld.push(format!("{what} of {name}: {why}"));
        }
    };
    if tip_mach > 0.7 {
        hold(format!(
            "its tips move at Mach {tip_mach:.2}, where shock waves form, which are not modelled"
        ));
    }
    if turns < 1.0 && spin != 0.0 && p.spinner.inertia_kg_m2.is_none() {
        hold(format!(
            "it made only {:.1} turns; run more passes",
            samples.last().map_or(0.0, |s| s.at) / turn
        ));
    }
    if cells_thick < THIN {
        hold(format!(
            "its blades are about {cells_thick:.1} cells thick, and need {THIN:.1}; use more cells"
        ));
    }
    let halves = used.split_at(used.len() / 2);
    let drift = |f: &dyn Fn(&Sample) -> f64, size: f64| {
        (mean(halves.0, f) - mean(halves.1, f)).abs() > 0.05 * size.abs()
    };
    if p.spinner.inertia_kg_m2.is_some() {
        if drift(&|s| s.omega, omega) {
            hold(format!(
                "the air was still changing its speed at the end ({:.0} turns per minute by then); run more passes",
                samples.last().map_or(0.0, |s| s.omega) * 60.0 / TAU
            ));
        }
    } else if samples.len() > 8 && turns >= 2.0 {
        let size = torque_nm.abs().max(thrust_n.abs() * p.radius * 1e-3 * 0.05);
        if drift(
            &|s| s.thrust_n,
            thrust_n.abs().max(20.0 * size / (p.radius * 1e-3)),
        ) || drift(&|s| s.torque_nm, size)
        {
            hold("it had not settled by the end; run more passes".into());
        }
    }
    let every = samples.len().div_ceil(2000).max(1);
    Spun {
        name,
        rpm: omega * 60.0 / TAU,
        thrust_n,
        force_n,
        torque_nm,
        power_w,
        tip_mach,
        history: samples
            .iter()
            .step_by(every)
            .map(|s| {
                [
                    (s.at * u.step) as f32,
                    s.thrust_n as f32,
                    s.torque_nm as f32,
                    (s.omega * 60.0 / TAU) as f32,
                ]
            })
            .collect(),
    }
}

/// Cells a blade needs across its thickness, on average, for its figures to
/// be stood behind.
const THIN: f64 = 1.0;
