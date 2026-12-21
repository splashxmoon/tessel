//! A wind tunnel on the CPU: a lattice-Boltzmann solver around a closed mesh.
//!
//! D3Q19 lattice, regularised collision, Smagorinsky turbulence term above
//! Reynolds number 500, bounce-back walls, force by momentum exchange. The
//! body is made of cubic cells; there is no wall model.
//!
//! How far to trust it, from measurements with this code:
//! - Sphere at Reynolds number 100: drag 1.24, 1.17 and 1.17 with 16, 24 and
//!   40 cells across, against 1.09 from Schiller and Naumann: 7 to 14% high.
//! - Sharp-edged bodies at high Reynolds number, 24 cells across: cube 1.13
//!   (textbook 1.05), square plate 1.28 (textbook 1.17): about 10% high.
//! - Smooth bodies at high Reynolds number: only a few thousand can be followed
//!   (`Report::reynolds_simulated` says how many), so boundary layers are too
//!   thick. Drag comes out too high, by half for a sphere at Reynolds number
//!   5000 with 32 cells and more for wings. Lift of a wing comes out too low
//!   and needs 90 cells or more; a stall angle means nothing here.
//!
//! - The floor moves with the wind. Above Reynolds number 500 it is also free
//!   of friction (see `Tunnel::slippery`). A sample car gave a drag of 0.75
//!   with 30 cells along it and 0.80 with 53. The ground a body stands on
//!   counts as undisturbed pressure underneath it, which adds to the lift.
//!
//! So it is good for comparing shapes on the same settings and for seeing
//! where the air separates, not for certifying a drag figure.
use crate::mesh::Mesh;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Where the air goes: "+x", "-x", "+y", "-y", "+z" or "-z".
    pub direction: String,
    /// Wind speed in m/s.
    pub speed: f64,
    /// "air" or "water".
    pub fluid: String,
    /// Cells along the body's longest side.
    pub cells: u32,
    /// Put the model's lowest point on a floor that moves with the wind.
    pub ground: bool,
    /// How many times the wind crosses the whole tunnel.
    pub passes: f64,
}

#[derive(Clone, Serialize)]
pub struct Report {
    /// Force along the wind, in newtons.
    pub drag_n: f64,
    /// Force along model +z (along model +y when the wind blows along z).
    pub lift_n: f64,
    /// Force along the remaining model axis, positive towards its + end.
    pub side_n: f64,
    pub cd: f64,
    /// Based on the frontal area, like `cd`, not on a wing's planform.
    pub cl: f64,
    pub frontal_area_mm2: f64,
    pub reynolds: f64,
    pub reynolds_simulated: f64,
    /// Standard deviation of the drag divided by its mean.
    pub unsteadiness: f64,
    pub settled: bool,
    /// Cells of the tunnel along the model's x, y and z.
    pub grid: [usize; 3],
    pub cell_mm: f64,
    /// How long the calculation took.
    pub seconds: f64,
    pub notes: Vec<String>,
    /// Time in body lengths travelled by the wind, and the drag coefficient.
    pub history: Vec<[f32; 2]>,
}

#[derive(Clone)]
pub struct Field {
    /// Centre of cell 0, in mm.
    pub origin: [f32; 3],
    /// Cell size in mm.
    pub cell: f32,
    pub dims: [usize; 3],
    /// Velocity over wind speed, then the pressure coefficient. x runs fastest.
    /// Solid cells have no velocity and the mean pressure of the fluid around.
    pub data: Vec<[f32; 4]>,
}

pub type Progress<'a> = dyn Fn(f32, Option<Field>, &[[f32; 2]]) + Sync + 'a;

const Q: usize = 19;
/// Directions come in opposite pairs: 1-2, 3-4, and so on.
const C: [[i32; 3]; Q] = [
    [0, 0, 0],
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
    [1, 1, 0],
    [-1, -1, 0],
    [1, -1, 0],
    [-1, 1, 0],
    [1, 0, 1],
    [-1, 0, -1],
    [1, 0, -1],
    [-1, 0, 1],
    [0, 1, 1],
    [0, -1, -1],
    [0, 1, -1],
    [0, -1, 1],
];
const A: f32 = 1.0 / 18.0;
const D: f32 = 1.0 / 36.0;
const W: [f32; Q] = [
    1.0 / 3.0,
    A,
    A,
    A,
    A,
    A,
    A,
    D,
    D,
    D,
    D,
    D,
    D,
    D,
    D,
    D,
    D,
    D,
    D,
];

/// Cells handled at once in the inner loop.
const B: usize = 16;
const MAX_CELLS: usize = 6_000_000;
const PREVIEW_CELLS: usize = 700_000;
const LATTICE_SPEED: f64 = 0.08;
/// Above this lattice speed the flow is nowhere near physical.
const ABSURD_SPEED: f32 = 0.4;
const SMAGORINSKY: f64 = 0.12;
/// The thinnest and thickest fluid the lattice represents faithfully. Thinner
/// still runs, but then the turbulence model and the grid set the friction and
/// the Reynolds number would be a fiction.
const MIN_VISCOSITY: f64 = 5e-4;
const MAX_VISCOSITY: f64 = 1.0 / 3.0;

fn opposite(i: usize) -> usize {
    if i == 0 { 0 } else { ((i - 1) ^ 1) + 1 }
}

/// How tunnel axes (0 along the wind, 1 sideways, 2 up) map to model axes.
/// A headwind along a negative axis mirrors the model, which changes nothing
/// in the physics and is undone when results are mapped back.
#[derive(Clone, Copy)]
struct Frame {
    axis: [usize; 3],
    flip: bool,
}

impl Frame {
    fn new(direction: &str) -> Option<Frame> {
        let (axis, flip) = match direction {
            "+x" => ([0, 1, 2], false),
            "-x" => ([0, 1, 2], true),
            "+y" => ([1, 0, 2], false),
            "-y" => ([1, 0, 2], true),
            "+z" => ([2, 0, 1], false),
            "-z" => ([2, 0, 1], true),
            _ => return None,
        };
        Some(Frame { axis, flip })
    }
    fn sign(&self) -> f32 {
        if self.flip { -1.0 } else { 1.0 }
    }
}

/// Which side of the edge a-b the point is on. Neighbouring triangles always
/// agree, so a ray can neither slip between them nor hit both.
fn side(a: [f64; 3], b: [f64; 3], y: f64, z: f64) -> bool {
    let swap = (a[1], a[2]) > (b[1], b[2]);
    let (p, q) = if swap { (b, a) } else { (a, b) };
    ((q[1] - p[1]) * (z - p[2]) - (q[2] - p[2]) * (y - p[1]) >= 0.0) != swap
}

/// Cast rays along x through a grid of (y, z) points and call `hit` with the
/// column, the row, the crossing's x and whether the surface faces upwind.
fn cast(
    tris: &[[[f64; 3]; 3]],
    origin: [f64; 2],
    h: f64,
    n: [usize; 2],
    mut hit: impl FnMut(usize, usize, f64, i32),
) {
    // A tiny offset keeps rays off edges that lie exactly on the grid.
    let at = [origin[0] + h * 1.3e-4, origin[1] + h * 0.7e-4];
    for t in tris {
        let [a, b, c] = *t;
        let e = [[b[1] - a[1], b[2] - a[2]], [c[1] - a[1], c[2] - a[2]]];
        let area = e[0][0] * e[1][1] - e[0][1] * e[1][0];
        if area == 0.0 {
            continue;
        }
        let range = |k: usize| {
            let lo = a[k + 1].min(b[k + 1]).min(c[k + 1]);
            let hi = a[k + 1].max(b[k + 1]).max(c[k + 1]);
            let first = ((lo - at[k]) / h).ceil().max(0.0) as usize;
            let end = (((hi - at[k]) / h).floor() + 1.0).max(0.0) as usize;
            first..end.min(n[k])
        };
        for iz in range(1) {
            let z = at[1] + h * iz as f64;
            for iy in range(0) {
                let y = at[0] + h * iy as f64;
                let s = side(a, b, y, z);
                if s != side(b, c, y, z) || s != side(c, a, y, z) {
                    continue;
                }
                let (dy, dz) = (y - a[1], z - a[2]);
                let u = (dy * e[1][1] - dz * e[1][0]) / area;
                let v = (dz * e[0][0] - dy * e[0][1]) / area;
                let x = a[0] + u * (b[0] - a[0]) + v * (c[0] - a[0]);
                hit(iy, iz, x, if area < 0.0 { 1 } else { -1 });
            }
        }
    }
}

/// A place where the fluid touches the body: the population that would arrive
/// from inside the body bounces back instead.
#[derive(Clone, Copy)]
struct Link {
    x: u32,
    dir: u32,
}

struct Tunnel {
    n: [usize; 3],
    /// Cell size, and the centre of cell 0 in tunnel axes, both in mm.
    h: f64,
    origin: [f64; 3],
    solid: Vec<bool>,
    /// Per slab: the links, where each row's links start, and the solid runs.
    links: Vec<Vec<Link>>,
    rows: Vec<Vec<u32>>,
    runs: Vec<Vec<[u32; 3]>>,
    ground: bool,
    /// The floor lets air slide along it. Above Reynolds number 500 a floor
    /// moving with the wind rubs with under 1% of the wind's pressure, but
    /// cells this size would overstate it many times over and pile air up
    /// against the nose of the body.
    slippery: bool,
    speed: f32,
    /// Relaxation time per column: thicker towards the outlet to swallow wakes.
    tau: Vec<f32>,
    /// Smagorinsky term, 0 when switched off.
    les: f32,
}

/// Collide B cells: regularised, so only density, momentum and stress survive.
/// Volume viscosity is set so that the stress's trace relaxes at once, which
/// damps sound waves and keeps thin fluids stable.
#[inline(always)]
fn collide(f: &mut [[f32; B]; Q], tau: &[f32; B], les: f32) {
    for k in 0..B {
        let s = |i: usize| f[i][k] + f[i + 1][k];
        let d = |i: usize| f[i][k] - f[i + 1][k];
        let (s1, s3, s5, s7, s9) = (s(1), s(3), s(5), s(7), s(9));
        let (s11, s13, s15, s17) = (s(11), s(13), s(15), s(17));
        let (d1, d3, d5, d7, d9) = (d(1), d(3), d(5), d(7), d(9));
        let (d11, d13, d15, d17) = (d(11), d(13), d(15), d(17));
        let dr = f[0][k] + (s1 + s3 + s5) + (s7 + s9 + s11) + (s13 + s15 + s17);
        let rho = 1.0 + dr;
        let inv = 1.0 / rho;
        let jx = d1 + d7 + d9 + d11 + d13;
        let jy = d3 + d7 - d9 + d15 + d17;
        let jz = d5 + d11 - d13 + d15 - d17;
        // Stress carried by the motion itself.
        let (exx, eyy, ezz) = (jx * jx * inv, jy * jy * inv, jz * jz * inv);
        let (exy, exz, eyz) = (jx * jy * inv, jx * jz * inv, jy * jz * inv);
        // What is left over is friction.
        let third = dr * (1.0 / 3.0);
        let nxx = s1 + s7 + s9 + s11 + s13 - third - exx;
        let nyy = s3 + s7 + s9 + s15 + s17 - third - eyy;
        let nzz = s5 + s11 + s13 + s15 + s17 - third - ezz;
        let nxy = s7 - s9 - exy;
        let nxz = s11 - s13 - exz;
        let nyz = s15 - s17 - eyz;
        let mean = (nxx + nyy + nzz) * (1.0 / 3.0);
        let (nxx, nyy, nzz) = (nxx - mean, nyy - mean, nzz - mean);
        let size =
            (nxx * nxx + nyy * nyy + nzz * nzz + 2.0 * (nxy * nxy + nxz * nxz + nyz * nyz)).sqrt();
        let t = tau[k];
        let t = 0.5 * (t + (t * t + les * size * inv).sqrt());
        let keep = 1.0 - 1.0 / t;
        let axx = 4.5 * (exx + keep * nxx);
        let ayy = 4.5 * (eyy + keep * nyy);
        let azz = 4.5 * (ezz + keep * nzz);
        let axy = 9.0 * (exy + keep * nxy);
        let axz = 9.0 * (exz + keep * nxz);
        let ayz = 9.0 * (eyz + keep * nyz);
        let base = dr - (axx + ayy + azz) * (1.0 / 3.0);
        let (jx, jy, jz) = (3.0 * jx, 3.0 * jy, 3.0 * jz);
        f[0][k] = W[0] * base;
        let mut put = |i: usize, w: f32, even: f32, odd: f32| {
            f[i][k] = w * (base + even + odd);
            f[i + 1][k] = w * (base + even - odd);
        };
        put(1, A, axx, jx);
        put(3, A, ayy, jy);
        put(5, A, azz, jz);
        put(7, D, axx + ayy + axy, jx + jy);
        put(9, D, axx + ayy - axy, jx - jy);
        put(11, D, axx + azz + axz, jx + jz);
        put(13, D, axx + azz - axz, jx - jz);
        put(15, D, ayy + azz + ayz, jy + jz);
        put(17, D, ayy + azz - ayz, jy - jz);
    }
}

impl Tunnel {
    fn slab(&self) -> usize {
        Q * self.n[0] * self.n[1]
    }

    /// Everything starts as undisturbed wind; the body as still fluid.
    fn start(&self) -> Vec<f32> {
        let [nx, ny, _] = self.n;
        let u = self.speed;
        let mut f = vec![0.0f32; self.slab() * self.n[2]];
        f.par_chunks_mut(self.slab())
            .enumerate()
            .for_each(|(z, slab)| {
                let solid = &self.solid[z * ny * nx..];
                for i in 0..Q {
                    let cu = C[i][0] as f32 * u;
                    let v = W[i] * (3.0 * cu + 4.5 * cu * cu - 1.5 * u * u);
                    for (c, s) in slab[i * ny * nx..(i + 1) * ny * nx].iter_mut().zip(solid) {
                        *c = if *s { 0.0 } else { v };
                    }
                }
            });
        f
    }

    /// Set the inlet and the sides to the wind, plus the slight detour the air
    /// already makes that far from the body: a dipole for the body's volume
    /// and a source for its wake (drag area `cda`, in cells). Holding plain
    /// wind there would squeeze the flow and overstate the drag by a tenth.
    fn far_field(&self, f: &mut [f32], centre: [f32; 3], volume: f32, cda: f32) {
        let [nx, ny, nz] = self.n;
        let pi = std::f32::consts::PI;
        // The floor acts like a mirror: a twin body sits underneath.
        let twin = if self.ground { 2.0 } else { 1.0 };
        let dipole = twin * 3.0 * volume / (8.0 * pi);
        let source = twin * cda / (8.0 * pi);
        let first = self.ground as usize;
        f.par_chunks_mut(self.slab())
            .enumerate()
            .skip(first)
            .for_each(|(z, slab)| {
                let lid = z == nz - 1 || z == 0;
                for y in 0..ny {
                    let whole = lid || y == 0 || y == ny - 1;
                    for x in 0..if whole { nx } else { 1 } {
                        let r = [
                            x as f32 - centre[0],
                            y as f32 - centre[1],
                            z as f32 - centre[2],
                        ];
                        let r2 = r[0] * r[0] + r[1] * r[1] + r[2] * r[2];
                        let r3 = r2 * r2.sqrt();
                        let along = source / r3 - 3.0 * dipole * r[0] / (r3 * r2);
                        let u = [
                            self.speed * (1.0 + dipole / r3 + along * r[0]),
                            self.speed * along * r[1],
                            self.speed * along * r[2],
                        ];
                        let u2 = u[0] * u[0] + u[1] * u[1] + u[2] * u[2];
                        let dr = 1.5 * (self.speed * self.speed - u2);
                        for i in 0..Q {
                            let c = C[i];
                            let cu = c[0] as f32 * u[0] + c[1] as f32 * u[1] + c[2] as f32 * u[2];
                            slab[(i * ny + y) * nx + x] =
                                W[i] * (dr + (1.0 + dr) * (3.0 * cu + 4.5 * cu * cu - 1.5 * u2));
                        }
                    }
                }
            });
    }

    /// One time step from `src` into `dst`. Returns the force on the body.
    fn step(&self, src: &[f32], dst: &mut [f32]) -> [f64; 3] {
        let nz = self.n[2];
        dst.par_chunks_mut(self.slab())
            .enumerate()
            .filter(|(z, _)| *z > 0 && *z < nz - 1)
            .map(|(z, out)| self.step_slab(src, out, z))
            .reduce(|| [0.0; 3], |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2]])
    }

    fn step_slab(&self, src: &[f32], out: &mut [f32], z: usize) -> [f64; 3] {
        let [nx, ny, _] = self.n;
        let slab = self.slab();
        let mut force = [0.0f64; 3];
        let mut f = [[0.0f32; B]; Q];
        for y in 1..ny - 1 {
            // Where each direction's populations come from in this row.
            let mut from = [0usize; Q];
            let mut push = [0.0f32; Q];
            for i in 0..Q {
                let c = C[i];
                if self.slippery && z == 1 && c[2] == 1 {
                    // Reflected like light: no way through, but no friction.
                    // Swapping the sign of z gives the direction it came down.
                    let down = C.iter().position(|d| *d == [c[0], c[1], -1]).unwrap();
                    let base = z * slab + (down * ny + (y as i32 - c[1]) as usize) * nx;
                    from[i] = (base as i64 - c[0] as i64) as usize;
                } else if self.ground && z == 1 && c[2] == 1 {
                    // The floor sends them back, dragged along by the wind.
                    from[i] = z * slab + (opposite(i) * ny + y) * nx;
                    push[i] = 6.0 * W[i] * c[0] as f32 * self.speed;
                } else {
                    let (zz, yy) = (z as i32 - c[2], y as i32 - c[1]);
                    let base = zz as usize * slab + (i * ny + yy as usize) * nx;
                    // x starts at 1, so this never reaches below the row.
                    from[i] = (base as i64 - c[0] as i64) as usize;
                }
            }
            let row = &self.rows[z];
            let mut links = self.links[z][row[y] as usize..row[y + 1] as usize]
                .iter()
                .peekable();
            for x in (1..nx - 1).step_by(B) {
                for i in 0..Q {
                    let s = &src[from[i] + x..from[i] + x + B];
                    for k in 0..B {
                        f[i][k] = s[k] + push[i];
                    }
                }
                while let Some(l) = links.next_if(|l| (l.x as usize) < x + B) {
                    let (lx, i) = (l.x as usize, l.dir as usize);
                    let o = opposite(i);
                    let v = src[z * slab + (o * ny + y) * nx + lx];
                    f[i][lx - x] = v;
                    // Off the floor and then the body: the floor takes the lift.
                    let axes = if self.slippery && z == 1 && C[i][2] == 1 {
                        2
                    } else {
                        3
                    };
                    for a in 0..axes {
                        force[a] += (2 * C[o][a]) as f64 * v as f64;
                    }
                }
                let tau = self.tau[x..x + B].try_into().unwrap();
                collide(&mut f, tau, self.les);
                for i in 0..Q {
                    let at = (i * ny + y) * nx + x;
                    out[at..at + B].copy_from_slice(&f[i]);
                }
            }
            // Outlet: copy the last column, at the reference density.
            let last = |i: usize| (i * ny + y) * nx + nx - 2;
            let dr: f32 = (0..Q).map(|i| out[last(i)]).sum();
            for i in 0..Q {
                out[last(i) + 1] = out[last(i)] - W[i] * dr;
            }
        }
        for [y, a, b] in &self.runs[z] {
            for i in 0..Q {
                let row = (i * ny + *y as usize) * nx;
                out[row + *a as usize..row + *b as usize].fill(0.0);
            }
        }
        force
    }

    /// Density change and velocity of one cell, in lattice units.
    fn flow(&self, f: &[f32], x: usize, y: usize, z: usize) -> [f32; 4] {
        let [nx, ny, _] = self.n;
        let base = z * self.slab() + y * nx + x;
        let mut m = [0.0f32; 4];
        for i in 0..Q {
            let v = f[base + i * ny * nx];
            m[3] += v;
            for a in 0..3 {
                m[a] += C[i][a] as f32 * v;
            }
        }
        let inv = 1.0 / (1.0 + m[3]);
        [m[0] * inv, m[1] * inv, m[2] * inv, m[3]]
    }

    /// The fastest cell, or infinity if any cell is no longer a number.
    fn fastest(&self, f: &[f32]) -> f32 {
        let [nx, ny, nz] = self.n;
        let top = (1..nz - 1)
            .into_par_iter()
            .map(|z| {
                let mut top = 0.0f32;
                for y in 1..ny - 1 {
                    for x in 1..nx {
                        let [u, v, w, r] = self.flow(f, x, y, z);
                        let s = u * u + v * v + w * w + 0.0 * r;
                        top = if s.is_finite() {
                            top.max(s)
                        } else {
                            f32::INFINITY
                        };
                    }
                }
                top
            })
            .reduce(|| 0.0, f32::max);
        top.sqrt()
    }

    /// Turn the flow into a field in model axes, keeping every `every`-th cell.
    fn field(
        &self,
        fr: Frame,
        every: usize,
        get: impl Fn(usize, usize, usize) -> [f32; 4] + Sync,
    ) -> Field {
        let mut dims = [0; 3];
        let mut origin = [0.0f32; 3];
        for t in 0..3 {
            let a = fr.axis[t];
            dims[a] = (self.n[t] - 1) / every + 1;
            origin[a] = if t == 0 && fr.flip {
                -(self.origin[0] + self.h * (self.n[0] - 1) as f64) as f32
            } else {
                self.origin[t] as f32
            };
        }
        let [dx, dy, dz] = dims;
        let k = 1.0 / self.speed;
        let kp = 2.0 / (3.0 * self.speed * self.speed);
        let mut data = vec![[0.0f32; 4]; dx * dy * dz];
        let mut solid = vec![false; data.len()];
        data.par_chunks_mut(dx * dy)
            .zip(solid.par_chunks_mut(dx * dy))
            .enumerate()
            .for_each(|(mz, (data, solid))| {
                for my in 0..dy {
                    for mx in 0..dx {
                        let m = [mx, my, mz];
                        let mut c = [0; 3];
                        for t in 0..3 {
                            c[t] = m[fr.axis[t]] * every;
                        }
                        if fr.flip {
                            c[0] = self.n[0] - 1 - c[0];
                        }
                        let at = my * dx + mx;
                        if self.solid[(c[2] * self.n[1] + c[1]) * self.n[0] + c[0]] {
                            solid[at] = true;
                            continue;
                        }
                        let v = get(c[0], c[1], c[2]);
                        let mut o = [0.0, 0.0, 0.0, v[3] * kp];
                        for t in 0..3 {
                            o[fr.axis[t]] = v[t] * k;
                        }
                        o[fr.axis[0]] *= fr.sign();
                        data[at] = o;
                    }
                }
            });
        // Carry the pressure into the skin of the body, so it can be painted.
        let skin: Vec<(usize, f32)> = (0..data.len())
            .into_par_iter()
            .filter(|i| solid[*i])
            .filter_map(|i| {
                let c = [i % dx, i / dx % dy, i / dx / dy];
                let (mut sum, mut n) = (0.0, 0);
                for z in c[2].saturating_sub(1)..(c[2] + 2).min(dz) {
                    for y in c[1].saturating_sub(1)..(c[1] + 2).min(dy) {
                        for x in c[0].saturating_sub(1)..(c[0] + 2).min(dx) {
                            let j = (z * dy + y) * dx + x;
                            if !solid[j] {
                                sum += data[j][3];
                                n += 1;
                            }
                        }
                    }
                }
                (n > 0).then(|| (i, sum / n as f32))
            })
            .collect();
        for (i, p) in skin {
            data[i][3] = p;
        }
        Field {
            origin,
            cell: (self.h * every as f64) as f32,
            dims,
            data,
        }
    }

    fn preview(&self, fr: Frame, f: &[f32]) -> Field {
        let mut every = 1;
        while self
            .n
            .iter()
            .map(|n| (n - 1) / every + 1)
            .product::<usize>()
            > PREVIEW_CELLS
        {
            every += 1;
        }
        self.field(fr, every, |x, y, z| self.flow(f, x, y, z))
    }
}

/// The grid around a body, before the fluid is chosen.
struct Layout {
    n: [usize; 3],
    origin: [f64; 3],
}

/// Room of 1.5 body lengths ahead and to each side, 3.5 behind.
fn layout(lo: [f64; 3], hi: [f64; 3], length: f64, h: f64, ground: bool) -> Layout {
    let size = |k: usize| (((hi[k] - lo[k]) / h - 1e-3).ceil() as usize).max(1);
    let room = |k: f64| (k * length / h).ceil() as usize;
    let start = |k: usize, before: usize| {
        // Centre the body on its cells, so a symmetric body stays symmetric.
        let slack = size(k) as f64 * h - (hi[k] - lo[k]);
        lo[k] - slack / 2.0 - (before as f64 - 0.5) * h
    };
    let (ahead, beside) = (room(1.5), room(1.5));
    let inside = ahead + size(0) + room(3.5);
    let below = if ground { 1 } else { beside };
    Layout {
        // The inner loop works on whole blocks between inlet and outlet.
        n: [
            inside.next_multiple_of(B) + 2,
            size(1) + 2 * beside,
            below + size(2) + beside,
        ],
        origin: [
            start(0, ahead),
            start(1, beside),
            if ground {
                lo[2] - 0.5 * h
            } else {
                start(2, below)
            },
        ],
    }
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

/// Blow wind past a closed mesh and measure the force on it.
///
/// `progress` is called from the calling thread with the finished fraction,
/// now and then the flow at that instant, and the drag so far. The field
/// returned at the end is the average over the second half of the run.
pub fn run(
    mesh: &Mesh,
    s: &Settings,
    cancel: &AtomicBool,
    progress: &Progress,
) -> Result<(Report, Field), String> {
    let clock = Instant::now();
    let mut notes = Vec::new();
    let fr = Frame::new(&s.direction).ok_or_else(|| {
        format!(
            "Unknown wind direction \"{}\". Use +x, -x, +y, -y, +z or -z.",
            s.direction
        )
    })?;
    let (density, viscosity) = match s.fluid.as_str() {
        "air" => (1.204, 1.516e-5),
        "water" => (998.2, 1.004e-6),
        f => return Err(format!("Unknown fluid \"{f}\". Use air or water.")),
    };
    if !(s.speed.is_finite() && s.speed > 0.0) {
        return Err("The wind speed must be above zero.".into());
    }
    if !(s.passes.is_finite() && s.passes > 0.0) {
        return Err("The number of passes must be above zero.".into());
    }
    if mesh.tris.is_empty() {
        return Err("There is no solid to put in the wind tunnel.".into());
    }
    if mesh.verts.iter().flatten().any(|v| !v.is_finite()) {
        return Err("The model has corners that are not proper numbers.".into());
    }
    let ground = s.ground && fr.axis[0] != 2;
    if s.ground && !ground {
        notes.push("The floor was left out: the wind blows straight up or down.".into());
    }
    if s.fluid == "air" && s.speed > 100.0 {
        notes.push(
            "Above about 100 m/s air compresses noticeably, which this wind tunnel ignores.".into(),
        );
    }

    // Into tunnel axes.
    let tris: Vec<[[f64; 3]; 3]> = (0..mesh.tris.len())
        .map(|t| {
            mesh.corners(t).map(|p| {
                [
                    (p[fr.axis[0]] * fr.sign()) as f64,
                    p[fr.axis[1]] as f64,
                    p[fr.axis[2]] as f64,
                ]
            })
        })
        .collect();
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in tris.iter().flatten() {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    if size.iter().any(|v| *v <= 0.0) {
        return Err("The model is flat. The wind tunnel needs a closed solid.".into());
    }
    let longest = size[0].max(size[1]).max(size[2]);
    // The length along the wind, or for blunt plates and tall posts the
    // typical width of what the wind sees, whichever is larger.
    let length = size[0].max((size[1] * size[2]).sqrt());

    // The grid, coarsened until it fits.
    let cells = s.cells.clamp(8, 2000) as f64;
    let mut h = longest / cells;
    let mut lay = layout(lo, hi, length, h, ground);
    while lay.n.iter().map(|n| *n as f64).product::<f64>() > MAX_CELLS as f64 {
        let over = lay.n.iter().map(|n| *n as f64).product::<f64>() / MAX_CELLS as f64;
        h *= over.cbrt().max(1.002);
        lay = layout(lo, hi, length, h, ground);
    }
    if h > longest / cells * 1.001 {
        notes.push(format!(
            "The grid was coarsened from {cells:.0} to {:.0} cells along the longest side to stay under {} million cells.",
            longest / h,
            MAX_CELLS / 1_000_000
        ));
    }
    let Layout { n, origin } = lay;
    let [nx, ny, nz] = n;

    // Fill the body: a cell is solid where a ray has entered more than left.
    let mut hits: Vec<Vec<(f64, i32)>> = vec![Vec::new(); ny * nz];
    cast(&tris, [origin[1], origin[2]], h, [ny, nz], |y, z, x, w| {
        hits[z * ny + y].push((x, w))
    });
    let mut solid = vec![false; nx * ny * nz];
    let mut leaks = 0;
    for (row, hits) in hits.iter_mut().enumerate() {
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut depth = 0;
        for i in 0..hits.len() {
            depth += hits[i].1;
            if depth != 0 && i + 1 < hits.len() {
                let cell = |x: f64| (((x - origin[0]) / h).ceil().max(0.0) as usize).min(nx);
                solid[row * nx + cell(hits[i].0)..row * nx + cell(hits[i + 1].0)].fill(true);
            }
        }
        leaks += (depth != 0) as usize;
    }
    drop(hits);
    let filled = solid.iter().filter(|s| **s).count();
    if filled == 0 {
        return Err("The body is thinner than one grid cell. Use more cells.".into());
    }
    if leaks > 0 {
        notes
            .push("The mesh is not closed everywhere, so parts of the body may be missing.".into());
    }
    let ratio = filled as f64 * h.powi(3) / (mesh.volume().abs()).max(1e-30);
    if ratio < 0.25 && leaks == 0 {
        return Err("The body is mostly thinner than one grid cell. Use more cells.".into());
    }
    if !(0.9..=1.1).contains(&ratio) {
        notes.push(format!(
            "The grid is coarse for this shape: the body in the tunnel has {:.0}% of the model's volume. Use more cells.",
            ratio * 100.0
        ));
    }

    // The silhouette, on a finer raster than the flow.
    let fine = h / 4.0;
    let m = [1, 2].map(|k| (size[k] / fine).ceil() as usize + 1);
    let mut seen = vec![false; m[0] * m[1]];
    cast(
        &tris,
        [lo[1] + fine / 2.0, lo[2] + fine / 2.0],
        fine,
        m,
        |y, z, _, _| seen[z * m[0] + y] = true,
    );
    let frontal = seen.iter().filter(|s| **s).count() as f64 * fine * fine;

    // Pick the lattice's viscosity, and own up when it cannot match.
    let reynolds = s.speed * length * 1e-3 / viscosity;
    let across = length / h;
    let mut speed = LATTICE_SPEED;
    let mut nu = speed * across / reynolds;
    if nu > MAX_VISCOSITY {
        // Slow, sticky flow: lower the lattice speed first.
        speed = (MAX_VISCOSITY * reynolds / across).max(LATTICE_SPEED / 8.0);
        nu = (speed * across / reynolds).min(MAX_VISCOSITY);
    }
    nu = nu.max(MIN_VISCOSITY);
    let simulated = speed * across / nu;
    let simulated = if (simulated / reynolds - 1.0).abs() < 1e-6 {
        reynolds
    } else {
        simulated
    };
    if simulated < reynolds {
        notes.push(format!(
            "The real Reynolds number is {reynolds:.0}, but this grid can only follow {simulated:.0}. The coefficients are those at {simulated:.0}; streamlined bodies in particular will show too much drag."
        ));
    } else if simulated > reynolds {
        notes.push(format!(
            "The flow is so slow and sticky (Reynolds number {reynolds:.3}) that it was simulated at {simulated:.3} instead. The real drag coefficient is higher."
        ));
    }
    notes.push(format!(
        "Reynolds number and time use a body length of {length:.1} mm; both coefficients use the frontal area."
    ));

    let turbulent = simulated >= 500.0;
    let slippery = ground && turbulent;

    // Where fluid touches the body.
    let at = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let mut links = Vec::with_capacity(nz);
    let mut rows = Vec::with_capacity(nz);
    let mut runs = Vec::with_capacity(nz);
    for z in 0..nz {
        let (mut l, mut r, mut runs_z) = (Vec::new(), vec![0u32; ny + 1], Vec::new());
        for y in 0..ny {
            r[y] = l.len() as u32;
            if y == 0 || y == ny - 1 || z == 0 || z == nz - 1 {
                continue;
            }
            let mut x = 1;
            while x < nx - 1 {
                if solid[at(x, y, z)] {
                    let from = x;
                    while x < nx - 1 && solid[at(x, y, z)] {
                        x += 1;
                    }
                    runs_z.push([y as u32, from as u32, x as u32]);
                    continue;
                }
                for (i, c) in C.iter().enumerate().skip(1) {
                    let mut p = [x as i32 - c[0], y as i32 - c[1], z as i32 - c[2]];
                    if slippery && p[2] == 0 {
                        // The floor mirrors the body.
                        p[2] = 1;
                    }
                    if solid[at(p[0] as usize, p[1] as usize, p[2] as usize)] {
                        l.push(Link {
                            x: x as u32,
                            dir: i as u32,
                        });
                    }
                }
                x += 1;
            }
        }
        r[ny] = l.len() as u32;
        links.push(l);
        rows.push(r);
        runs.push(runs_z);
    }

    let tau = (0..nx)
        .map(|x| {
            let near = ((x as f64 / nx as f64 - 0.88) / 0.12).max(0.0);
            (0.5 + 3.0 * (nu + near * near * (0.05 - nu).max(0.0))) as f32
        })
        .collect();
    let les = if turbulent {
        18.0 * 2f64.sqrt() * SMAGORINSKY * SMAGORINSKY
    } else {
        0.0
    };
    let t = Tunnel {
        n,
        h,
        origin,
        solid,
        links,
        rows,
        runs,
        ground,
        slippery,
        speed: speed as f32,
        tau,
        les: les as f32,
    };

    let centre = [0, 1, 2].map(|k| {
        let middle = if k == 2 && ground {
            lo[2]
        } else {
            (lo[k] + hi[k]) / 2.0
        };
        ((middle - t.origin[k]) / h) as f32
    });
    let area = frontal / (h * h);
    let mut cda = 0.0;
    let mut a = t.start();
    let mut b = a.clone();
    let steps = ((s.passes * nx as f64 / speed).ceil() as usize).max(100);
    let per_length = speed / across;
    // Forces are averaged over short stretches, which also hides sound waves.
    let stretch = (steps / 1000)
        .max((0.05 / per_length) as usize)
        .clamp(1, steps / 10);
    let half = steps / 2;
    let to_cd = 1.0 / (0.5 * speed * speed * area);
    let mut history: Vec<[f32; 2]> = Vec::new();
    let mut samples: Vec<[f64; 3]> = Vec::new();
    let mut sum = [0.0f64; 3];
    let mut average = vec![[0.0f32; 4]; nx * ny * nz];
    let mut averaged = 0;
    let average_every = ((steps - half) / 200).max(8);
    let mut told = Instant::now();
    let mut shown = Instant::now();
    progress(0.0, Some(t.preview(fr, &a)), &history);
    for step in 1..=steps {
        if cancel.load(Ordering::Relaxed) {
            return Err("The wind tunnel was stopped.".into());
        }
        let force = t.step(&a, &mut b);
        std::mem::swap(&mut a, &mut b);
        for k in 0..3 {
            sum[k] += force[k];
        }
        if step % stretch == 0 {
            let c = sum.map(|v| v / stretch as f64 * to_cd);
            sum = [0.0; 3];
            samples.push(c);
            let middle = step as f64 - 0.5 * stretch as f64;
            // The far field follows the drag, slowly.
            cda += 0.05 * (c[0].clamp(0.0, 3.0) * area - cda);
            for g in [&mut a, &mut b] {
                t.far_field(g, centre, filled as f32, cda as f32);
            }
            history.push([(middle * per_length) as f32, c[0] as f32]);
        }
        let lost = !force.iter().all(|v| v.is_finite());
        if lost || ((step % 64 == 0 || step == steps) && t.fastest(&a) > ABSURD_SPEED) {
            return Err(format!(
                "The simulation became unstable after {:.1} body lengths of wind: the speeds in it are no longer physical, so there is no result. Try more cells or a lower wind speed.",
                step as f64 * per_length
            ));
        }
        if step > half && (step - half).is_multiple_of(average_every) {
            average
                .par_chunks_mut(nx * ny)
                .enumerate()
                .for_each(|(z, out)| {
                    for (i, o) in out.iter_mut().enumerate() {
                        let v = t.flow(&a, i % nx, i / nx, z);
                        for k in 0..4 {
                            o[k] += v[k];
                        }
                    }
                });
            averaged += 1;
        }
        if told.elapsed().as_millis() > 100 {
            told = Instant::now();
            let picture = (shown.elapsed().as_millis() > 700).then(|| {
                shown = Instant::now();
                t.preview(fr, &a)
            });
            progress(step as f32 / steps as f32, picture, &history);
        }
    }

    // Statistics over the second half.
    let tail = &samples[samples.len() / 2..];
    let column = |k: usize| tail.iter().map(|c| c[k]).collect::<Vec<f64>>();
    let drag = column(0);
    let (cd, cy, cz) = (mean(&drag), mean(&column(1)), mean(&column(2)));
    let spread = (drag.iter().map(|v| (v - cd).powi(2)).sum::<f64>() / drag.len() as f64).sqrt();
    let (early, late) = drag.split_at(drag.len() / 2);
    let drift = (mean(late) - mean(early)).abs() / cd.abs().max(1e-9);
    let settled = s.passes >= 1.0 && drift < 0.03;
    if !settled {
        notes.push(
            "The drag had not settled by the end. Run more passes for a figure to rely on.".into(),
        );
    }
    let newtons = 0.5 * density * s.speed * s.speed * frontal * 1e-6;
    let mut grid = [0; 3];
    for k in 0..3 {
        grid[fr.axis[k]] = n[k];
    }
    let k = 1.0 / averaged.max(1) as f32;
    let field = if averaged > 0 {
        t.field(fr, 1, |x, y, z| average[at(x, y, z)].map(|v| v * k))
    } else {
        t.field(fr, 1, |x, y, z| t.flow(&a, x, y, z))
    };
    progress(1.0, None, &history);
    let report = Report {
        drag_n: cd * newtons,
        lift_n: cz * newtons,
        side_n: cy * newtons,
        cd,
        cl: cz,
        frontal_area_mm2: frontal,
        reynolds,
        reynolds_simulated: simulated,
        unsteadiness: spread / cd.abs().max(1e-9),
        settled,
        grid,
        cell_mm: h,
        seconds: clock.elapsed().as_secs_f64(),
        notes,
        history,
    };
    Ok((report, field))
}

/// Velocity and speed at a point, or None outside the field or in the body.
fn sample(f: &Field, p: [f32; 3]) -> Option<[f32; 4]> {
    let mut base = [0usize; 3];
    let mut frac = [0.0f32; 3];
    for k in 0..3 {
        let g = (p[k] - f.origin[k]) / f.cell;
        if !(g >= 0.0 && g <= (f.dims[k] - 1) as f32) {
            return None;
        }
        base[k] = (g as usize).min(f.dims[k].saturating_sub(2));
        frac[k] = g - base[k] as f32;
    }
    let mut v = [0.0f32; 3];
    for corner in 0..8 {
        let mut weight = 1.0;
        let mut i = [0; 3];
        for k in 0..3 {
            let up = corner >> k & 1;
            i[k] = (base[k] + up).min(f.dims[k] - 1);
            weight *= if up == 1 { frac[k] } else { 1.0 - frac[k] };
        }
        let d = f.data[(i[2] * f.dims[1] + i[1]) * f.dims[0] + i[0]];
        for k in 0..3 {
            v[k] += weight * d[k];
        }
    }
    let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (speed > 0.01).then_some([v[0], v[1], v[2], speed])
}

/// Paths of `count` smoke trails released ahead of the body, spread evenly
/// over a window slightly larger than the body. Each point is x, y, z in mm
/// and the speed over the wind speed. Unknown directions give no trails.
pub fn streamlines(f: &Field, direction: &str, count: usize) -> Vec<Vec<[f32; 4]>> {
    let Some(fr) = Frame::new(direction) else {
        return Vec::new();
    };
    let [dx, dy, dz] = f.dims;
    if count == 0 || dx * dy * dz == 0 || f.data.len() != dx * dy * dz {
        return Vec::new();
    }
    // The body is where nothing moves at all.
    let (mut lo, mut hi) = ([usize::MAX; 3], [0; 3]);
    for (i, v) in f.data.iter().enumerate() {
        if v[0] == 0.0 && v[1] == 0.0 && v[2] == 0.0 {
            let c = [i % dx, i / dx % dy, i / dx / dy];
            for k in 0..3 {
                lo[k] = lo[k].min(c[k]);
                hi[k] = hi[k].max(c[k]);
            }
        }
    }
    if lo[0] == usize::MAX {
        (lo, hi) = ([0; 3], [dx - 1, dy - 1, dz - 1]);
    }
    let [along, u, v] = fr.axis;
    let place = |k: usize, i: f32| f.origin[k] + f.cell * i.clamp(0.0, (f.dims[k] - 1) as f32);
    let extent = |k: usize| (hi[k] - lo[k] + 1) as f32;
    let window = |k: usize, t: f32| {
        let margin = 0.15 * extent(u).max(extent(v)) + 1.0;
        let (a, b) = (lo[k] as f32 - margin, hi[k] as f32 + margin);
        place(
            k,
            a.max(0.0) + t * (b.min((f.dims[k] - 1) as f32) - a.max(0.0)),
        )
    };
    let ahead = extent(along).max((extent(u) * extent(v)).sqrt());
    let release = if fr.flip {
        hi[along] as f32 + ahead
    } else {
        lo[along] as f32 - ahead
    };
    let limit = 8 * (dx + dy + dz);
    (0..count)
        .into_par_iter()
        .filter_map(|n| {
            // An even scatter for any count (the plastic number's sequence).
            let t = [0.754_877_7_f64, 0.569_840_3].map(|g| ((0.5 + g * n as f64) % 1.0) as f32);
            let mut p = [0.0; 3];
            p[along] = place(along, release);
            p[u] = window(u, t[0]);
            p[v] = window(v, t[1]);
            let mut line = Vec::new();
            for step in 0..limit {
                let Some(a) = sample(f, p) else { break };
                if step % 2 == 0 {
                    line.push([p[0], p[1], p[2], a[3]]);
                }
                // Half a cell at a time, steered by the flow at the midpoint.
                let go = |v: [f32; 4], far: f32| {
                    let k = far * f.cell / v[3];
                    [p[0] + v[0] * k, p[1] + v[1] * k, p[2] + v[2] * k]
                };
                let Some(m) = sample(f, go(a, 0.25)) else {
                    break;
                };
                p = go(m, 0.5);
            }
            (line.len() > 1).then_some(line)
        })
        .collect()
}
