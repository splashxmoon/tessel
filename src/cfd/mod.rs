//! A wind tunnel on the CPU: a lattice-Boltzmann solver around a closed mesh.
//!
//! How it works:
//! - D3Q19 lattice, regularised collision, Smagorinsky turbulence term above
//!   Reynolds number 500, force on the body by momentum exchange.
//! - Three to five grids inside each other, each with cells half the size of
//!   the one around it (`ROOM`). The tunnel is 19 body lengths long and 12
//!   wide, so its walls do not squeeze the flow; the fine cells are spent on
//!   the body and its near wake. Grids hand each other density, velocity and
//!   the strain the populations carry, with cubic curves in space.
//! - The surface is where the mesh is, not where the cells are: each link
//!   that crosses it bounces back from the true distance (Bouzidi).
//! - The fluid's real viscosity is used up to a Reynolds number of about
//!   40,000 per cell along the body. Boundary layers thinner than a cell are
//!   not modelled: there is no wall function. One was tried (slip from
//!   Spalding's law) and took a tenth off the drag of a cube, so it is out.
//!
//! How far to trust it, measured with this code (coefficients on the frontal
//! area, air at 30 m/s unless the Reynolds number is given):
//!
//! | Case                                   | Cells | Here | Reference  |
//! |----------------------------------------|-------|------|------------|
//! | Sphere, Re 100, drag                   | 24    | 1.10 | 1.09       |
//! | Sphere, Re 100,000, drag               | 30    | 0.47 | 0.47       |
//! | Cube, face on, drag                    | 30    | 1.02 | 1.05       |
//! | Square plate, face on, drag            | 30    | 1.07 | 1.17       |
//! | Wing NACA 2412, 80 x 120 mm, 8 deg, lift | 60  | 1.52 | about 2.0  |
//! | The same, lift                         | 120   | 1.93 | about 2.0  |
//! | The same, lift                         | 168   | 1.98 | about 2.0  |
//! | The same, drag                         | 60    | 0.62 | about 0.28 |
//! | The same, drag                         | 120   | 0.48 | about 0.28 |
//! | The same, drag                         | 168   | 0.40 | about 0.28 |
//! | Spheroid 4 to 1, nose on, drag         | 96    | 0.29 | under 0.1  |
//!
//! Cells are along the longest side; where more were asked for than six
//! million cells allow, the number is what was run. The cube's reference is
//! Hoerner's, from a test on a floor, so it is a weak one. The wing's are
//! from lifting line theory for its span, not from a tunnel.
//!
//! So: blunt and sharp-edged bodies come out within about 5 to 10%. A wing's
//! lift is right once it has some 15 cells across its thickness (the report
//! says how many it had). The drag of slender, streamlined bodies is not to
//! be trusted: 40% too high for the wing at best, three times too high for
//! the spheroid, because the friction of a boundary layer thinner than a
//! cell is overstated and the flow lets go of the tail too early. Nothing
//! here knows about transition: the drop in a sphere's drag near Reynolds
//! number 300,000 is not predicted. High Reynolds number runs are unsteady
//! and need three passes or more; `Report::settled` says when the average
//! had not settled.
//!
//! - Besides drag, lift and side force the report gives the force as a
//!   vector, its moment about the middle of the body and the point it acts
//!   through, all in model axes: what a mount, hinge or servo has to hold.
//! - The floor moves with the wind. Above Reynolds number 500 it is also free
//!   of friction (see `Level::slippery`). The ground a body stands on counts
//!   as undisturbed pressure underneath it, which adds to the lift.
use crate::mesh::{Mesh, V3, add, dot, len, mul, sub};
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
    /// The force on the body along the model's x, y and z, in newtons.
    pub force_n: [f64; 3],
    /// How hard the wind tries to turn the body about `moment_about_mm`,
    /// around the model's x, y and z, in newton millimetres. Right-handed:
    /// positive around z turns +x towards +y.
    pub moment_nmm: [f64; 3],
    /// The middle of the body's bounding box, in model axes.
    pub moment_about_mm: [f64; 3],
    /// Where the force acts: the point on its line of action nearest to
    /// `moment_about_mm`. A part held there feels no turning from the wind
    /// about the two axes across the force.
    pub centre_of_pressure_mm: [f64; 3],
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
/// The most cells in the picture of the flow that is handed back.
const FIELD_CELLS: usize = 6_000_000;
const LATTICE_SPEED: f64 = 0.08;
/// Above this lattice speed the flow is nowhere near physical.
const ABSURD_SPEED: f32 = 0.4;
/// Planes of numbers kept per cell: the populations, then the velocity they
/// carry and the eddy viscosity their last collision used.
const P: usize = Q + 4;
const VEL: usize = Q;
const NUT: usize = Q + 3;
/// The constant of the WALE model of the eddies smaller than a cell
/// (Nicoud and Ducros 1999). Unlike Smagorinsky's, its viscosity is zero in
/// plain shear, so a smooth boundary layer is not thickened by it.
const WALE: f64 = 0.325;
/// How much of the friction stress is taken from the populations; the rest
/// from the velocities of the cells around (Jacob, Malaspinas and Sagaut
/// 2018). The blend is what keeps thin fluids stable without thickening them.
const HYBRID: f32 = 0.98;
/// What grids hand each other per cell: velocity, change of density, rate of
/// strain (xx, yy, zz, xy, xz, yz) and eddy viscosity.
type State = [f32; 11];
/// The thinnest and thickest fluid, in the units of the finest grid. Thinner
/// than this the relaxation time is 0.5 to the last digit a float holds.
/// Thicker, and a grid would relax at 1 or close to it, where a collision
/// wipes out the stress and it cannot be read back from the populations.
const MIN_VISCOSITY: f64 = 2e-6;
const MAX_VISCOSITY: f64 = 0.15;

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
/// from inside the body is sent back by the wall instead.
#[derive(Clone, Copy)]
struct Link {
    x: u32,
    dir: u8,
    /// The cell one further from the wall is fluid and can be read.
    far: bool,
    /// How far along the link the wall is, from the fluid cell: 0 to 1.
    q: f32,
}

/// One grid of the nest. Each is a box of cells half the size of those of the
/// grid around it; only the finest holds the body.
struct Level {
    n: [usize; 3],
    /// Cell size, and the centre of cell 0 in tunnel axes, both in mm.
    h: f64,
    origin: [f64; 3],
    /// The cell of the grid around this one that holds this grid's cells 1, 2.
    at: [usize; 3],
    /// Empty when the body is not on this grid.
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
    /// The outermost grid: wind comes in at one end and leaves at the other.
    outer: bool,
    /// The point moments are taken about, in cells of this grid.
    pivot: [f64; 3],
    speed: f32,
    /// Relaxation time per column: thicker towards the outlet to swallow wakes.
    tau: Vec<f32>,
    /// The WALE constant squared, 0 when the flow is smooth.
    les: f32,
    /// The outermost cells, which the grid around this one sets, slab by
    /// slab, and where each slab's start.
    edge: Vec<[u32; 3]>,
    edge_rows: Vec<usize>,
}

/// Collide B cells: regularised, so only density, momentum and stress survive.
/// Volume viscosity is set so that the stress's trace relaxes at once, which
/// damps sound waves and keeps thin fluids stable.
#[inline(always)]
fn collide(
    f: &mut [[f32; B]; Q],
    tau: &[f32; B],
    u: &mut [[f32; B]; 3],
    strain: Option<&[[f32; B]; 6]>,
) {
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
        let keep = 1.0 - 1.0 / tau[k];
        (u[0][k], u[1][k], u[2][k]) = (jx * inv, jy * inv, jz * inv);
        let (nxx, nyy, nzz, nxy, nxz, nyz) = match strain {
            Some(s) => {
                let w = (HYBRID - 1.0) * (2.0 / 3.0) * rho * tau[k];
                (
                    HYBRID * nxx + w * s[0][k],
                    HYBRID * nyy + w * s[1][k],
                    HYBRID * nzz + w * s[2][k],
                    HYBRID * nxy + w * s[3][k],
                    HYBRID * nxz + w * s[4][k],
                    HYBRID * nyz + w * s[5][k],
                )
            }
            None => (nxx, nyy, nzz, nxy, nxz, nyz),
        };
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

/// The populations, as left by a collision, of fluid with this change of
/// density, velocity and rate of strain (xx, yy, zz, xy, xz, yz, per step).
/// Grids hand the flow to each other in this form, because the strain is what
/// differs between a coarse cell and a fine one.
#[inline]
fn populations(dr: f32, u: [f32; 3], s: [f32; 6], tau: f32) -> [f32; Q] {
    let rho = 1.0 + dr;
    let trace = (s[0] + s[1] + s[2]) / 3.0;
    let s = [s[0] - trace, s[1] - trace, s[2] - trace, s[3], s[4], s[5]];
    // Friction stress left after a collision.
    let k = -2.0 / 3.0 * rho * (tau - 1.0);
    let j = [rho * u[0], rho * u[1], rho * u[2]];
    let axx = 4.5 * (j[0] * u[0] + k * s[0]);
    let ayy = 4.5 * (j[1] * u[1] + k * s[1]);
    let azz = 4.5 * (j[2] * u[2] + k * s[2]);
    let axy = 9.0 * (j[0] * u[1] + k * s[3]);
    let axz = 9.0 * (j[0] * u[2] + k * s[4]);
    let ayz = 9.0 * (j[1] * u[2] + k * s[5]);
    let base = dr - (axx + ayy + azz) * (1.0 / 3.0);
    let (jx, jy, jz) = (3.0 * j[0], 3.0 * j[1], 3.0 * j[2]);
    let mut f = [0.0; Q];
    f[0] = W[0] * base;
    let mut put = |i: usize, w: f32, even: f32, odd: f32| {
        f[i] = w * (base + even + odd);
        f[i + 1] = w * (base + even - odd);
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
    f
}

/// Weights of the cubic through four cells in a row (-1, 0, 1, 2) for a
/// point `t` of the way from the second to the third.
fn cubic(t: f32) -> [f32; 4] {
    let (a, b, c) = (t + 1.0, t - 1.0, t - 2.0);
    [
        -t * b * c / 6.0,
        a * b * c / 2.0,
        -a * t * c / 2.0,
        a * t * b / 6.0,
    ]
}

/// Distance from a point to a triangle.
fn to_triangle(p: V3, [a, b, c]: [V3; 3]) -> f32 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    let (vc, vb, va) = (d1 * d4 - d3 * d2, d5 * d2 - d1 * d6, d3 * d6 - d5 * d4);
    let nearest = if d1 <= 0.0 && d2 <= 0.0 {
        a
    } else if d3 >= 0.0 && d4 <= d3 {
        b
    } else if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        add(a, mul(ab, d1 / (d1 - d3)))
    } else if d6 >= 0.0 && d5 <= d6 {
        c
    } else if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        add(a, mul(ac, d2 / (d2 - d6)))
    } else if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        add(b, mul(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))))
    } else {
        let k = 1.0 / (va + vb + vc);
        add(a, add(mul(ab, vb * k), mul(ac, vc * k)))
    };
    len(sub(p, nearest))
}

impl Level {
    fn slab(&self) -> usize {
        P * self.n[0] * self.n[1]
    }

    fn cells(&self) -> usize {
        self.n[0] * self.n[1] * self.n[2]
    }

    fn is_solid(&self, i: usize) -> bool {
        !self.solid.is_empty() && self.solid[i]
    }

    /// How many cells of the grid around it this grid covers.
    fn cover(&self) -> [i64; 3] {
        self.n.map(|n| ((n - 2) / 2) as i64)
    }

    /// Everything starts as wind, the body as still fluid. When the flow will
    /// be turbulent the wind is made a few percent uneven from cell to cell:
    /// perfectly even wind keeps the wake of a symmetric body symmetric for
    /// many body lengths, which no real tunnel does and which lowers the drag
    /// until it breaks.
    fn start(&self) -> Vec<f32> {
        let [nx, ny, _] = self.n;
        let plane = nx * ny;
        let uneven = if self.les > 0.0 {
            0.05 * self.speed
        } else {
            0.0
        };
        let mut f = vec![0.0f32; self.slab() * self.n[2]];
        f.par_chunks_mut(self.slab())
            .enumerate()
            .for_each(|(z, slab)| {
                for j in 0..plane {
                    if self.is_solid(z * plane + j) {
                        continue;
                    }
                    // The same scatter every run, so that runs can be repeated.
                    let hash = ((j % nx) as u32).wrapping_mul(73856093)
                        ^ ((j / nx) as u32).wrapping_mul(19349663)
                        ^ (z as u32).wrapping_mul(83492791);
                    let hash = hash.wrapping_mul(2654435761);
                    let part = |bits: u32| ((bits & 0xffff) as f32 / 32768.0 - 1.0) * uneven;
                    let u = [self.speed, part(hash), part(hash >> 16)];
                    let wind = populations(0.0, u, [0.0; 6], 1.0);
                    for i in 0..Q {
                        slab[i * plane + j] = wind[i];
                    }
                    for a in 0..3 {
                        slab[(VEL + a) * plane + j] = u[a];
                    }
                }
            });
        f
    }

    /// Set the inlet and the sides to the wind, plus the slight detour the air
    /// already makes that far from the body: a dipole for the body's volume
    /// and a source for its wake (drag area `cda`, in cells).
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
                        let p = populations(dr, u, [0.0; 6], 1.0);
                        for i in 0..Q {
                            slab[(i * ny + y) * nx + x] = p[i];
                        }
                        for a in 0..3 {
                            slab[((VEL + a) * ny + y) * nx + x] = u[a];
                        }
                    }
                }
            });
    }

    /// One time step from `src` into `dst`. Returns the force on the body and
    /// its moment about `pivot`.
    fn step(&self, src: &[f32], dst: &mut [f32]) -> [f64; 6] {
        let nz = self.n[2];
        dst.par_chunks_mut(self.slab())
            .enumerate()
            .filter(|(z, _)| *z > 0 && *z < nz - 1)
            .map(|(z, out)| self.step_slab(src, out, z))
            .reduce(|| [0.0; 6], |a, b| std::array::from_fn(|k| a[k] + b[k]))
    }

    fn step_slab(&self, src: &[f32], out: &mut [f32], z: usize) -> [f64; 6] {
        let [nx, ny, _] = self.n;
        let slab = self.slab();
        let plane = nx * ny;
        let mut force = [0.0f64; 6];
        let mut f = [[0.0f32; B]; Q];
        let mut u = [[0.0f32; B]; 3];
        let mut strain = [[0.0f32; B]; 6];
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
                    let here = z * slab + y * nx + lx;
                    // What set off towards the wall comes back from it. The
                    // wall is rarely half-way, so blend with a neighbour to
                    // make the round trip the right length.
                    let sent = src[here + o * plane];
                    let back = if l.q >= 0.5 {
                        let k = 0.5 / l.q;
                        k * sent + (1.0 - k) * src[here + i * plane]
                    } else if l.far {
                        let c = C[i];
                        let (zz, yy) = ((z as i32 + c[2]) as usize, (y as i32 + c[1]) as usize);
                        let behind = zz * slab + (o * ny + yy) * nx + (lx as i32 + c[0]) as usize;
                        2.0 * l.q * sent + (1.0 - 2.0 * l.q) * src[behind]
                    } else {
                        sent
                    };
                    f[i][lx - x] = back;
                    // Off the floor and then the body: the floor takes the lift.
                    let axes = if self.slippery && z == 1 && C[i][2] == 1 {
                        2
                    } else {
                        3
                    };
                    let mut push = [0.0f64; 3];
                    for a in 0..axes {
                        push[a] = C[o][a] as f64 * (sent as f64 + back as f64);
                    }
                    // The lever is taken from the cell: the step to the wall
                    // is along the push and adds no moment.
                    let arm = [lx as f64, y as f64, z as f64];
                    let arm: [f64; 3] = std::array::from_fn(|a| arm[a] - self.pivot[a]);
                    for a in 0..3 {
                        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
                        force[a] += push[a];
                        force[3 + a] += arm[b] * push[c] - arm[c] * push[b];
                    }
                }
                let mut tau: [f32; B] = self.tau[x..x + B].try_into().unwrap();
                let mut nut = [0.0f32; B];
                if self.les > 0.0 {
                    self.eddies(src, x, y, z, &mut nut, &mut strain);
                    for k in 0..B {
                        tau[k] += 3.0 * nut[k];
                    }
                }
                collide(&mut f, &tau, &mut u, (self.les > 0.0).then_some(&strain));
                for i in 0..Q {
                    let at = (i * ny + y) * nx + x;
                    out[at..at + B].copy_from_slice(&f[i]);
                }
                for a in 0..3 {
                    let at = ((VEL + a) * ny + y) * nx + x;
                    out[at..at + B].copy_from_slice(&u[a]);
                }
                let at = (NUT * ny + y) * nx + x;
                out[at..at + B].copy_from_slice(&nut);
            }
            if self.outer {
                // Outlet: copy the last column, at the reference density.
                let last = |i: usize| (i * ny + y) * nx + nx - 2;
                let dr: f32 = (0..Q).map(|i| out[last(i)]).sum();
                for i in 0..Q {
                    out[last(i) + 1] = out[last(i)] - W[i] * dr;
                }
                for i in Q..P {
                    out[last(i) + 1] = out[last(i)];
                }
            }
        }
        for [y, a, b] in &self.runs[z] {
            for i in 0..P {
                let row = (i * ny + *y as usize) * nx;
                out[row + *a as usize..row + *b as usize].fill(0.0);
            }
        }
        force
    }

    /// The eddy viscosity of B cells of a row from `x` on, by the WALE model,
    /// from the velocities of the cells around them one step ago.
    #[inline(always)]
    fn eddies(
        &self,
        src: &[f32],
        x: usize,
        y: usize,
        z: usize,
        nut: &mut [f32; B],
        strain: &mut [[f32; B]; 6],
    ) {
        let [nx, ny, _] = self.n;
        let slab = self.slab();
        let row = |a: usize, dz: i32, dy: i32| -> &[f32] {
            let at = (z as i32 + dz) as usize * slab
                + ((VEL + a) * ny + (y as i32 + dy) as usize) * nx
                + x;
            &src[at - 1..at + B + 1]
        };
        // g[a][b]: how fast velocity a changes along b, times two.
        let mut g = [[[0.0f32; B]; 3]; 3];
        let floor = self.ground && z == 1;
        for a in 0..3 {
            let here = row(a, 0, 0);
            let (north, south) = (row(a, 0, 1), row(a, 0, -1));
            let (up, down) = (row(a, 1, 0), row(a, -1, 0));
            for k in 0..B {
                g[a][0][k] = here[k + 2] - here[k];
                g[a][1][k] = north[k + 1] - south[k + 1];
                // Under the floor is its mirror image, or for a floor that
                // grips, air moving so that the floor itself moves with the wind.
                let below = match (floor, self.slippery, a) {
                    (false, ..) => down[k + 1],
                    (true, true, 2) => -here[k + 1],
                    (true, true, _) => here[k + 1],
                    (true, false, 0) => 2.0 * self.speed - here[k + 1],
                    (true, false, _) => -here[k + 1],
                };
                g[a][2][k] = up[k + 1] - below;
            }
        }
        for k in 0..B {
            let g: [[f32; 3]; 3] = std::array::from_fn(|a| std::array::from_fn(|b| 0.5 * g[a][b][k]));
            let mut g2 = [[0.0f32; 3]; 3];
            for a in 0..3 {
                for b in 0..3 {
                    g2[a][b] = g[a][0] * g[0][b] + g[a][1] * g[1][b] + g[a][2] * g[2][b];
                }
            }
            let spread = (g[0][0] + g[1][1] + g[2][2]) / 3.0;
            strain[0][k] = g[0][0] - spread;
            strain[1][k] = g[1][1] - spread;
            strain[2][k] = g[2][2] - spread;
            strain[3][k] = 0.5 * (g[0][1] + g[1][0]);
            strain[4][k] = 0.5 * (g[0][2] + g[2][0]);
            strain[5][k] = 0.5 * (g[1][2] + g[2][1]);
            let third = (g2[0][0] + g2[1][1] + g2[2][2]) / 3.0;
            let (mut ss, mut dd) = (0.0f32, 0.0f32);
            for a in 0..3 {
                for b in 0..3 {
                    let s = 0.5 * (g[a][b] + g[b][a]);
                    let d = 0.5 * (g2[a][b] + g2[b][a]) - if a == b { third } else { 0.0 };
                    ss += s * s;
                    dd += d * d;
                }
            }
            let top = dd * dd.sqrt();
            let bottom = ss * ss * ss.sqrt() + dd * dd.sqrt().sqrt();
            nut[k] = if bottom > 1e-30 { self.les * top / bottom } else { 0.0 };
        }
    }

    /// Velocity and change of density of one cell, in lattice units.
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

    /// Velocity, change of density and rate of strain (xx, yy, zz, xy, xz,
    /// yz, per step) of the cells of a row from `x` on. The strain is read
    /// from the stress the populations carry, undoing what the last collision
    /// did to it. Direction by direction, so that memory is read in order.
    fn states(&self, f: &[f32], x: usize, y: usize, z: usize, out: &mut [State]) {
        let [nx, ny, _] = self.n;
        out.fill([0.0; 11]);
        let eddy = &f[z * self.slab() + (NUT * ny + y) * nx + x..][..out.len()];
        for i in 0..Q {
            let c = C[i].map(|c| c as f32);
            let w = [
                c[0],
                c[1],
                c[2],
                1.0,
                c[0] * c[0],
                c[1] * c[1],
                c[2] * c[2],
                c[0] * c[1],
                c[0] * c[2],
                c[1] * c[2],
            ];
            let row = &f[z * self.slab() + (i * ny + y) * nx + x..][..out.len()];
            for (o, v) in out.iter_mut().zip(row) {
                for k in 0..10 {
                    o[k] += w[k] * v;
                }
            }
        }
        for (k, o) in out.iter_mut().enumerate() {
            let (j, dr) = ([o[0], o[1], o[2]], o[3]);
            let rho = 1.0 + dr;
            let u = j.map(|j| j / rho);
            let mut n = [
                o[4] - dr / 3.0 - j[0] * u[0],
                o[5] - dr / 3.0 - j[1] * u[1],
                o[6] - dr / 3.0 - j[2] * u[2],
                o[7] - j[0] * u[1],
                o[8] - j[0] * u[2],
                o[9] - j[1] * u[2],
            ];
            let trace = (n[0] + n[1] + n[2]) / 3.0;
            for a in 0..3 {
                n[a] -= trace;
            }
            // The relaxation time the collision used, eddies included.
            let tau = self.tau[x + k] + 3.0 * eddy[k];
            let s = -2.0 / 3.0 * rho * (tau - 1.0);
            *o = [
                u[0],
                u[1],
                u[2],
                dr,
                n[0] / s,
                n[1] / s,
                n[2] / s,
                n[3] / s,
                n[4] / s,
                n[5] / s,
                eddy[k],
            ];
        }
    }

    /// The same for a cell counted through the grid, x fastest.
    fn flow_at(&self, f: &[f32], i: usize) -> [f32; 4] {
        let [nx, ny, _] = self.n;
        self.flow(f, i % nx, i / nx % ny, i / (nx * ny))
    }

    /// The fastest cell, or infinity if any cell is no longer a number.
    fn fastest(&self, f: &[f32]) -> f32 {
        let [nx, ny, nz] = self.n;
        let top = (1..nz - 1)
            .into_par_iter()
            .map(|z| {
                let mut top = 0.0f32;
                for y in 1..ny - 1 {
                    for x in 1..nx - 1 {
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

    /// Note the flow on this grid in the cells around the edge of a finer one.
    fn gather(&self, f: &[f32], child: &Level, noted: &mut [State]) {
        let m = child.cover();
        let mb = m.map(|m| (m + 4) as usize);
        noted
            .par_chunks_mut(mb[0] * mb[1])
            .enumerate()
            .for_each(|(bz, plane)| {
                let rz = bz as i64 - 2;
                let edge_z = (rz < 2 && !child.ground) || rz >= m[2] - 2;
                let pz = child.at[2] as i64 + rz;
                // Under the floor: what a mirror in the floor shows.
                let (z, mirror) = if pz < 1 {
                    ((1 - pz) as usize, true)
                } else {
                    (pz as usize, false)
                };
                let mut row = vec![[0.0f32; 11]; mb[0]];
                for by in 0..mb[1] {
                    let ry = by as i64 - 2;
                    let y = (child.at[1] as i64 + ry) as usize;
                    // The whole row near an edge, else only its two ends.
                    let whole = edge_z || ry < 2 || ry >= m[1] - 2;
                    let spans = if whole {
                        [(0, mb[0]), (0, 0)]
                    } else {
                        [(0, 4), (mb[0] - 4, mb[0])]
                    };
                    for (from, to) in spans {
                        let row = &mut row[..to - from];
                        self.states(f, child.at[0] - 2 + from, y, z, row);
                        for (o, v) in plane[by * mb[0] + from..by * mb[0] + to]
                            .iter_mut()
                            .zip(row)
                        {
                            *o = match (mirror, self.slippery) {
                                (false, _) => *v,
                                (true, true) => [
                                    v[0], v[1], -v[2], v[3], v[4], v[5], v[6], v[7], -v[8], -v[9],
                                    v[10],
                                ],
                                (true, false) => [
                                    2.0 * self.speed - v[0],
                                    -v[1],
                                    -v[2],
                                    v[3],
                                    -v[4],
                                    -v[5],
                                    v[6],
                                    -v[7],
                                    v[8],
                                    v[9],
                                    v[10],
                                ],
                            };
                        }
                    }
                }
            });
    }

    /// What this grid's outermost cells should hold, from the flow noted on
    /// the grid around it, with cubic curves through four cells each way.
    fn edge_from(&self, noted: &[State]) -> Vec<[f32; P]> {
        let n = self.n;
        let [nx, ny, nz] = n;
        let mb = self.cover().map(|m| (m + 4) as usize);
        let stride = [1, mb[0], mb[0] * mb[1]];
        // Per cell along an axis: the first of the four cells around it on
        // the grid outside, and their weights.
        let table = |n: usize| -> Vec<(usize, [f32; 4])> {
            (0..n)
                .map(|i| {
                    let at = (i as f32 - 1.5) / 2.0;
                    ((at.floor() as i64 + 1) as usize, cubic(at - at.floor()))
                })
                .collect()
        };
        let t = [table(nx), table(ny), table(nz)];
        let others = |axis: usize| [(1, 2), (0, 2), (0, 1)][axis];
        // First across each face, for every cell of the grid outside that the
        // face passes.
        let across = |axis: usize, i: usize| -> Vec<State> {
            let (first, w) = &t[axis][i];
            let (a1, a2) = others(axis);
            (0..mb[a1] * mb[a2])
                .map(|j| {
                    let base = (j % mb[a1]) * stride[a1]
                        + (j / mb[a1]) * stride[a2]
                        + first * stride[axis];
                    let mut o = [0.0f32; 11];
                    for k in 0..4 {
                        let q = noted[base + k * stride[axis]];
                        for c in 0..11 {
                            o[c] += w[k] * q[c];
                        }
                    }
                    o
                })
                .collect()
        };
        let faces = [0, 1, 2].map(|axis| [across(axis, 0), across(axis, n[axis] - 1)]);
        // Then along the face.
        let cell = |&[x, y, z]: &[u32; 3]| -> [f32; P] {
            let i = [x as usize, y as usize, z as usize];
            let axis = if i[2] == 0 || i[2] == nz - 1 {
                2
            } else if i[1] == 0 || i[1] == ny - 1 {
                1
            } else {
                0
            };
            let face = &faces[axis][(i[axis] != 0) as usize];
            let (a1, a2) = others(axis);
            let ((b1, w1), (b2, w2)) = (&t[a1][i[a1]], &t[a2][i[a2]]);
            let mut v = [0.0f32; 11];
            for k2 in 0..4 {
                for k1 in 0..4 {
                    let q = face[(b2 + k2) * mb[a1] + b1 + k1];
                    let w = w1[k1] * w2[k2];
                    for c in 0..11 {
                        v[c] += w * q[c];
                    }
                }
            }
            // Cells here are half the size, so strain per step is half, and
            // so is the eddy viscosity: a quarter for the smaller eddies left
            // out, doubled by the units.
            let s = [v[4], v[5], v[6], v[7], v[8], v[9]].map(|s| 0.5 * s);
            let nut = (0.5 * v[10]).max(0.0);
            let u = [v[0], v[1], v[2]];
            let p = populations(v[3], u, s, self.tau[i[0]] + 3.0 * nut);
            std::array::from_fn(|k| match k {
                k if k < Q => p[k],
                NUT => nut,
                k => u[k - VEL],
            })
        };
        self.edge.par_iter().map(cell).collect()
    }

    /// Set this grid's outermost cells to `all`, or half-way between that
    /// and what they hold in `old`.
    fn set_edge(&self, all: &[[f32; P]], old: Option<&[f32]>, f: &mut [f32]) {
        let [nx, ny, _] = self.n;
        let (plane, slab) = (nx * ny, self.slab());
        f.par_chunks_mut(slab).enumerate().for_each(|(z, out)| {
            let from = self.edge_rows[z];
            for (i, out) in out.chunks_mut(plane).enumerate() {
                let old = old.map(|old| &old[z * slab + i * plane..]);
                for (c, p) in self.edge[from..self.edge_rows[z + 1]]
                    .iter()
                    .zip(&all[from..])
                {
                    let at = c[1] as usize * nx + c[0] as usize;
                    out[at] = match old {
                        Some(old) => 0.5 * (old[at] + p[i]),
                        None => p[i],
                    };
                }
            }
        });
    }

    /// Replace the cells of this grid just inside the edge of a finer one by
    /// the average of the eight fine cells in each.
    fn restrict(&self, child: &Level, fine: &[f32], f: &mut [f32]) {
        let [nx, ny, _] = self.n;
        let m = child.cover();
        let floor = if child.ground { 0 } else { 1 };
        f.par_chunks_mut(self.slab())
            .enumerate()
            .for_each(|(z, slab)| {
                let rz = z as i64 - child.at[2] as i64;
                if rz < floor || rz >= m[2] - 1 {
                    return;
                }
                let edge_z = (rz < 3 && !child.ground) || rz >= m[2] - 3;
                let mut rows = vec![[0.0f32; 11]; 2 * m[0] as usize];
                let mut sum = vec![[0.0f32; 11]; m[0] as usize];
                for ry in 1..m[1] - 1 {
                    // The whole row near an edge, else only its two ends.
                    let whole = edge_z || ry < 3 || ry >= m[1] - 3;
                    let spans = if whole {
                        [(1, m[0] - 1), (0, 0)]
                    } else {
                        [(1, 3.min(m[0] - 1)), ((m[0] - 3).max(3), m[0] - 1)]
                    };
                    for (from, to) in spans {
                        if to <= from {
                            continue;
                        }
                        let (from, to) = (from as usize, to as usize);
                        let sum = &mut sum[..to - from];
                        sum.fill([0.0; 11]);
                        for half in 0..4 {
                            let rows = &mut rows[..2 * (to - from)];
                            child.states(
                                fine,
                                1 + 2 * from,
                                (1 + 2 * ry) as usize + (half & 1),
                                (1 + 2 * rz) as usize + (half >> 1),
                                rows,
                            );
                            for (o, v) in sum.iter_mut().zip(rows.chunks_exact(2)) {
                                for v in v {
                                    // Momentum, not velocity, is what adds up.
                                    let rho = (1.0 + v[3]) / 8.0;
                                    for a in 0..3 {
                                        o[a] += rho * v[a];
                                    }
                                    o[3] += v[3] / 8.0;
                                    // Cells here are twice the size, so strain per step doubles.
                                    for a in 4..11 {
                                        o[a] += 2.0 * v[a] / 8.0;
                                    }
                                }
                            }
                        }
                        let y = (child.at[1] as i64 + ry) as usize;
                        for (k, v) in sum.iter().enumerate() {
                            let x = child.at[0] + from + k;
                            let u = [v[0], v[1], v[2]].map(|j| j / (1.0 + v[3]));
                            let p = populations(
                                v[3],
                                u,
                                [v[4], v[5], v[6], v[7], v[8], v[9]],
                                self.tau[x] + 3.0 * v[10],
                            );
                            for i in 0..Q {
                                slab[(i * ny + y) * nx + x] = p[i];
                            }
                            for a in 0..3 {
                                slab[((VEL + a) * ny + y) * nx + x] = u[a];
                            }
                            slab[(NUT * ny + y) * nx + x] = v[10];
                        }
                    }
                }
            });
    }
}

/// The grids, coarsest first, and what flows in them.
struct Nest {
    levels: Vec<Level>,
    now: Vec<Vec<f32>>,
    old: Vec<Vec<f32>>,
    /// Per grid but the first: the flow noted around its edge on the grid
    /// around it.
    noted: Vec<Vec<State>>,
    /// Force on the body summed over the finest grid's steps.
    force: [f64; 6],
    /// A point all grids' cell faces pass through, in tunnel axes and mm.
    datum: [f64; 3],
    /// The part that must be shown and the part worth showing if cells
    /// allow, in tunnel axes and mm.
    view: [[[f64; 3]; 2]; 2],
}

impl Nest {
    /// Move grid `l` one of its steps on, and every finer grid with it: two
    /// steps of the next for each of this one.
    fn advance(&mut self, l: usize) {
        let force = self.levels[l].step(&self.now[l], &mut self.old[l]);
        std::mem::swap(&mut self.now[l], &mut self.old[l]);
        if l + 1 == self.levels.len() {
            for k in 0..6 {
                self.force[k] += force[k];
            }
            return;
        }
        // The finer grid's edge is still at the old time. Work out what it
        // will be at the new time, and take it there through the half-way
        // point, one step of the finer grid at a time.
        self.levels[l].gather(&self.now[l], &self.levels[l + 1], &mut self.noted[l + 1]);
        let edge = self.levels[l + 1].edge_from(&self.noted[l + 1]);
        self.advance(l + 1);
        self.levels[l + 1].set_edge(&edge, Some(&self.old[l + 1]), &mut self.now[l + 1]);
        self.advance(l + 1);
        self.levels[l + 1].set_edge(&edge, None, &mut self.now[l + 1]);
        let (coarse, fine) = self.now.split_at_mut(l + 1);
        self.levels[l].restrict(&self.levels[l + 1], &fine[0], &mut coarse[l]);
    }

    /// The flow at a point from the finest grid that has it, or None in the
    /// body. `get` gives the flow of a cell of a grid.
    fn probe(
        &self,
        get: &(dyn Fn(usize, usize) -> [f32; 4] + Sync),
        p: [f64; 3],
    ) -> Option<[f32; 4]> {
        for (l, lv) in self.levels.iter().enumerate().rev() {
            let mut g = [0.0f64; 3];
            let mut inside = true;
            for t in 0..3 {
                g[t] = (p[t] - lv.origin[t]) / lv.h;
                let floor = t == 2 && lv.ground;
                let low = if floor { 0.5 } else { 1.0 };
                inside &= l == 0 || (g[t] > low - 1e-6 && g[t] < (lv.n[t] - 2) as f64 + 1e-6);
                g[t] = g[t].clamp(if floor { 1.0 } else { 0.0 }, (lv.n[t] - 1) as f64);
            }
            if !inside {
                continue;
            }
            let base = [0, 1, 2].map(|t| (g[t] as usize).min(lv.n[t] - 2));
            let (mut sum, mut fluid) = ([0.0f32; 4], 0.0f32);
            for corner in 0..8 {
                let mut w = 1.0;
                let mut i = [0; 3];
                for t in 0..3 {
                    let up = corner >> t & 1;
                    let frac = (g[t] - base[t] as f64) as f32;
                    i[t] = base[t] + up;
                    w *= if up == 1 { frac } else { 1.0 - frac };
                }
                let i = (i[2] * lv.n[1] + i[1]) * lv.n[0] + i[0];
                if w > 1e-4 && !lv.is_solid(i) {
                    let v = get(l, i);
                    fluid += w;
                    for k in 0..4 {
                        sum[k] += w * v[k];
                    }
                }
            }
            return (fluid >= 0.5).then(|| sum.map(|v| v / fluid));
        }
        None
    }

    /// The flow around the body as one even grid in model axes, as fine as
    /// `most` cells allow.
    fn picture(
        &self,
        fr: Frame,
        most: usize,
        get: &(dyn Fn(usize, usize) -> [f32; 4] + Sync),
    ) -> Field {
        let last = self.levels.last().unwrap();
        let (ground, speed) = (last.ground, last.speed);
        let mut cell = last.h;
        // `wide` of the way from the smaller view to the larger.
        let grid = |cell: f64, wide: f64| {
            let edge = |side: usize, t: usize| {
                self.view[0][side][t] + wide * (self.view[1][side][t] - self.view[0][side][t])
            };
            let mut first = [0, 1, 2].map(|t| ((edge(0, t) - self.datum[t]) / cell).floor() as i64);
            let end = [0, 1, 2].map(|t| ((edge(1, t) - self.datum[t]) / cell).ceil() as i64);
            if ground {
                // One row under the floor, to show it moving.
                first[2] = -1;
            }
            (
                first,
                [0, 1, 2].map(|t| (end[t] - first[t]).max(1) as usize),
            )
        };
        let fits = |cell: f64, wide: f64| grid(cell, wide).1.iter().product::<usize>() <= most;
        // Fine cells matter more than a wide view.
        while !fits(cell, 0.0) {
            cell *= 2.0;
        }
        let wide = (0..=8)
            .rev()
            .map(|k| k as f64 / 8.0)
            .find(|w| fits(cell, *w))
            .unwrap_or(0.0);
        let (first, n) = grid(cell, wide);
        let place = |t: usize, i: usize| self.datum[t] + (first[t] as f64 + i as f64 + 0.5) * cell;
        let mut dims = [0; 3];
        let mut origin = [0.0f32; 3];
        for t in 0..3 {
            let a = fr.axis[t];
            dims[a] = n[t];
            origin[a] = if t == 0 && fr.flip {
                -place(0, n[0] - 1) as f32
            } else {
                place(t, 0) as f32
            };
        }
        let [dx, dy, dz] = dims;
        let k = 1.0 / speed;
        let kp = 2.0 / (3.0 * speed * speed);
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
                            c[t] = m[fr.axis[t]];
                        }
                        if fr.flip {
                            c[0] = n[0] - 1 - c[0];
                        }
                        let mut p = [place(0, c[0]), place(1, c[1]), place(2, c[2])];
                        let under = ground && c[2] == 0;
                        if under {
                            p[2] += cell;
                        }
                        let at = my * dx + mx;
                        let v = match self.probe(get, p) {
                            // The floor moves with the wind, also under the body.
                            _ if under => {
                                [speed, 0.0, 0.0, self.probe(get, p).map_or(0.0, |v| v[3])]
                            }
                            Some(v) => v,
                            None => {
                                solid[at] = true;
                                continue;
                            }
                        };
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
            cell: cell as f32,
            dims,
            data,
        }
    }

    fn preview(&self, fr: Frame) -> Field {
        self.picture(fr, PREVIEW_CELLS, &|l, i| {
            self.levels[l].flow_at(&self.now[l], i)
        })
    }
}

/// Room around the body on each grid, finest first, in body lengths: ahead,
/// to each side (and above and below), and behind.
///
/// The third holds the whole near wake, and that matters: where turbulence
/// crosses from a fine grid to a coarser one close to the body, the pressure
/// inside the fine grid comes out wrong (a cube then lost a quarter of its
/// drag). The first two are thin shells that only sharpen the surface.
const ROOM: [[f64; 3]; 5] = [
    [0.08, 0.08, 0.25],
    [0.15, 0.15, 0.4],
    [1.4, 1.4, 3.4],
    [2.8, 2.8, 7.0],
    [5.5, 5.5, 13.0],
];
/// How many of the first of these may be left out.
const TIGHT: usize = 2;
/// A body this many times as long as its silhouette is thick is slender.
const SLENDER: f64 = 2.5;
/// Cells a slender body needs across its thickness. A wing 15 mm thick gave
/// 76% of its lift with 7 cells, 96% with 15 and 99% with 21.
const ENOUGH: f64 = 12.0;

/// Where each grid goes: its first and one past its last cell, counted in its
/// own cells from the datum. Coarsest first.
fn layout(
    lo: [f64; 3],
    hi: [f64; 3],
    length: f64,
    h: f64,
    datum: [f64; 3],
    ground: bool,
    tight: usize,
) -> Vec<[[i64; 3]; 2]> {
    let mut boxes: Vec<[[i64; 3]; 2]> = Vec::new();
    for (level, room) in ROOM.iter().skip(TIGHT - tight).enumerate() {
        let cell = h * (1 << level) as f64;
        let mut b = [[0i64; 3]; 2];
        for k in 0..3 {
            let before = (if k == 0 { room[0] } else { room[1] } * length).max(8.0 * cell);
            let after = (if k == 0 { room[2] } else { room[1] } * length).max(8.0 * cell);
            // Even numbers, so that cells pair up into the next grid's cells.
            b[0][k] = 2 * ((lo[k] - before - datum[k]) / cell / 2.0).floor() as i64;
            b[1][k] = 2 * ((hi[k] + after - datum[k]) / cell / 2.0).ceil() as i64;
            if let Some(finer) = boxes.last() {
                b[0][k] = b[0][k].min(2 * (finer[0][k] / 2 - 4).div_euclid(2));
                b[1][k] = b[1][k].max(2 * (finer[1][k] / 2 + 5).div_euclid(2));
            }
        }
        if ground {
            b[0][2] = 0;
        }
        // The inner loop works on whole blocks along the wind.
        b[1][0] = b[0][0] + ((b[1][0] - b[0][0]) as usize).next_multiple_of(B) as i64;
        boxes.push(b);
    }
    boxes.reverse();
    boxes
}

/// A model as the wind meets it: wind along +x.
struct Shape {
    tris: Vec<[[f64; 3]; 3]>,
    lo: [f64; 3],
    hi: [f64; 3],
    size: [f64; 3],
    /// Area of the silhouette, in mm2.
    frontal: f64,
}

impl Shape {
    fn new(mesh: &Mesh, fr: Frame, cells: u32) -> Result<Shape, String> {
        if mesh.tris.is_empty() {
            return Err("There is no solid to put in the wind tunnel.".into());
        }
        if mesh.verts.iter().flatten().any(|v| !v.is_finite()) {
            return Err("The model has corners that are not proper numbers.".into());
        }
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
        // The silhouette, on a finer raster than the flow.
        let fine = size[0].max(size[1]).max(size[2]) / cells.clamp(8, 2000) as f64 / 4.0;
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
        Ok(Shape {
            tris,
            lo,
            hi,
            size,
            frontal,
        })
    }
}

/// How many cells along its longest side a model needs for this wind
/// direction: enough across the thickness of a slender body such as a wing,
/// and no more than the engine can use for a blunt one. Unknown directions
/// and bad meshes give the plain default.
pub fn suggested_cells(mesh: &Mesh, direction: &str) -> u32 {
    let Some(Ok(shape)) = Frame::new(direction).map(|fr| Shape::new(mesh, fr, 64)) else {
        return 32;
    };
    let size = shape.size;
    let thickness = shape.frontal / size[1].max(size[2]);
    if size[0] < SLENDER * thickness {
        return 32;
    }
    let longest = size[0].max(size[1]).max(size[2]);
    ((1.3 * ENOUGH * longest / thickness).round() as u32).clamp(32, 160)
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

/// Blow wind past a closed mesh and measure the force on it.
///
/// `progress` is called from the calling thread with the finished fraction,
/// now and then the flow at that instant, and the drag so far. The field
/// returned at the end is the average over the second half of the run. A pass
/// is the time the wind takes to travel six body lengths.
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
    let ground = s.ground && fr.axis[0] != 2;
    if s.ground && !ground {
        notes.push("The floor was left out: the wind blows straight up or down.".into());
    }
    if s.fluid == "air" && s.speed > 100.0 {
        notes.push(
            "Above about 100 m/s air compresses noticeably, which this wind tunnel ignores.".into(),
        );
    }

    let Shape {
        tris,
        lo,
        hi,
        size,
        frontal,
    } = Shape::new(mesh, fr, s.cells)?;
    let longest = size[0].max(size[1]).max(size[2]);
    // The length along the wind, or for blunt plates and tall posts the
    // typical width of what the wind sees, whichever is larger.
    let length = size[0].max((size[1] * size[2]).sqrt());

    // The grids, coarsened until they fit. Cell faces pass through the middle
    // of the body, so a symmetric body stays symmetric, and through the floor.
    let mut datum = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
    if ground {
        datum[2] = lo[2];
    }
    let cells = s.cells.clamp(8, 2000) as f64;
    let mut h = longest / cells;
    let count = |b: &Vec<[[i64; 3]; 2]>| -> f64 {
        b.iter()
            .map(|b| {
                (0..3)
                    .map(|k| (b[1][k] - b[0][k] + 2) as f64)
                    .product::<f64>()
            })
            .sum()
    };
    // Too many cells: for a slender body, first keep the finest cells to a
    // thin shell around it; then make all cells larger. A blunt body sheds
    // eddies straight through such a shell, which costs more than it gains
    // (a cube lost 12% of its drag), so it gets no shell.
    let thickness = frontal / size[1].max(size[2]);
    let slender = size[0] >= SLENDER * thickness;
    let shells = if slender { TIGHT } else { 0 };
    let mut tight = 0;
    let mut boxes = layout(lo, hi, length, h, datum, ground, tight);
    while count(&boxes) > MAX_CELLS as f64 {
        if tight < shells {
            tight += 1;
        } else {
            h *= (count(&boxes) / MAX_CELLS as f64).cbrt().max(1.002);
        }
        boxes = layout(lo, hi, length, h, datum, ground, tight);
    }
    if h > longest / cells * 1.001 {
        notes.push(format!(
            "The grid was coarsened from {cells:.0} to {:.0} cells along the longest side to stay under {} million cells.",
            longest / h,
            MAX_CELLS / 1_000_000
        ));
    }
    let depth = boxes.len();
    let n = [0, 1, 2].map(|k| (boxes[depth - 1][1][k] - boxes[depth - 1][0][k] + 2) as usize);
    let [nx, ny, nz] = n;
    let origin = [0, 1, 2].map(|k| datum[k] + (boxes[depth - 1][0][k] as f64 - 0.5) * h);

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
            "The real Reynolds number is {reynolds:.0}, but this grid can only follow {simulated:.0}. The coefficients are those at {simulated:.0}."
        ));
    } else if simulated > reynolds {
        notes.push(format!(
            "The flow is so slow and sticky (Reynolds number {reynolds:.3}) that it was simulated at {simulated:.3} instead. The real drag coefficient is higher."
        ));
    }
    notes.push(format!(
        "Reynolds number and time use a body length of {length:.1} mm; both coefficients use the frontal area, {frontal:.0} mm2."
    ));
    notes.push(format!(
        "The body is {:.0} cells long along the wind and about {:.0} thick.",
        size[0] / h,
        thickness / h
    ));
    if slender && thickness / h < ENOUGH {
        notes.push(format!(
            "That is too thin in cells for a wing: with fewer than {ENOUGH:.0} the lift comes out a tenth or more too low and the drag far too high. Use more cells."
        ));
    }
    let turbulent = simulated >= 500.0;
    let slippery = ground && turbulent;
    let les = if turbulent { (WALE * WALE) as f32 } else { 0.0 };

    // How far each cell near the surface is from it, in cells.
    let reach = 2.0f32;
    let near: Vec<[V3; 3]> = tris
        .iter()
        .map(|t| t.map(|p| [0, 1, 2].map(|k| ((p[k] - origin[k]) / h) as f32)))
        .collect();
    let mut gap = vec![reach; nx * ny * nz];
    gap.par_chunks_mut(nx * ny)
        .enumerate()
        .for_each(|(z, gap)| {
            for t in &near {
                let lo = [0, 1, 2].map(|k| t[0][k].min(t[1][k]).min(t[2][k]) - reach);
                let hi = [0, 1, 2].map(|k| t[0][k].max(t[1][k]).max(t[2][k]) + reach);
                if (z as f32) < lo[2] || z as f32 > hi[2] {
                    continue;
                }
                let span = |k: usize, n: usize| {
                    (lo[k].ceil().max(0.0) as usize)
                        ..((hi[k].floor() + 1.0).max(0.0) as usize).min(n)
                };
                for y in span(1, ny) {
                    for x in span(0, nx) {
                        let d = to_triangle([x as f32, y as f32, z as f32], *t);
                        let g = &mut gap[y * nx + x];
                        *g = g.min(d);
                    }
                }
            }
        });
    drop(near);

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
                    // The floor mirrors the body.
                    let mirrored = slippery && p[2] == 0;
                    if mirrored {
                        p[2] = 1;
                    }
                    let inside = at(p[0] as usize, p[1] as usize, p[2] as usize);
                    if !solid[inside] {
                        continue;
                    }
                    let f = [x as i32 + c[0], y as i32 + c[1], z as i32 + c[2]];
                    let far = !(ground && f[2] == 0)
                        && !solid[at(f[0] as usize, f[1] as usize, f[2] as usize)];
                    let here = gap[at(x, y, z)];
                    let q = if mirrored {
                        0.5
                    } else {
                        (here / (here + gap[inside]).max(1e-6)).clamp(0.02, 1.0)
                    };
                    l.push(Link {
                        x: x as u32,
                        dir: i as u8,
                        far,
                        q,
                    });
                }
                x += 1;
            }
        }
        r[ny] = l.len() as u32;
        links.push(l);
        rows.push(r);
        runs.push(runs_z);
    }
    drop(gap);

    // The grids.
    let mut levels = Vec::with_capacity(depth);
    for (l, b) in boxes.iter().enumerate() {
        let scale = (1u64 << (depth - 1 - l)) as f64;
        let n = [0, 1, 2].map(|k| (b[1][k] - b[0][k] + 2) as usize);
        let nu = nu / scale;
        let tau = (0..n[0])
            .map(|x| {
                // Thick fluid before the outlet swallows what is left of the wake.
                let near = if l == 0 {
                    ((x as f64 / n[0] as f64 - 0.88) / 0.12).max(0.0)
                } else {
                    0.0
                };
                (0.5 + 3.0 * (nu + near * near * (0.05 - nu).max(0.0))) as f32
            })
            .collect();
        let finest = l == depth - 1;
        let empty = |len: usize| vec![vec![0u32; len]; n[2]];
        let (mut edge, mut edge_rows) = (Vec::new(), vec![0; n[2] + 1]);
        for z in 0..n[2] {
            edge_rows[z] = edge.len();
            if l == 0 || (z == 0 && ground) {
                continue;
            }
            for y in 0..n[1] {
                let whole = z == 0 || z == n[2] - 1 || y == 0 || y == n[1] - 1;
                for x in (0..n[0]).filter(|x| whole || *x == 0 || *x == n[0] - 1) {
                    edge.push([x as u32, y as u32, z as u32]);
                }
            }
        }
        edge_rows[n[2]] = edge.len();
        levels.push(Level {
            edge,
            edge_rows,
            n,
            h: h * scale,
            origin: [0, 1, 2].map(|k| datum[k] + (b[0][k] as f64 - 0.5) * h * scale),
            at: if l == 0 {
                [0; 3]
            } else {
                [0, 1, 2].map(|k| (b[0][k] / 2 - boxes[l - 1][0][k] + 1) as usize)
            },
            solid: if finest {
                std::mem::take(&mut solid)
            } else {
                Vec::new()
            },
            links: if finest {
                std::mem::take(&mut links)
            } else {
                vec![Vec::new(); n[2]]
            },
            rows: if finest {
                std::mem::take(&mut rows)
            } else {
                empty(n[1] + 1)
            },
            runs: if finest {
                std::mem::take(&mut runs)
            } else {
                vec![Vec::new(); n[2]]
            },
            ground,
            slippery,
            outer: l == 0,
            pivot: [0, 1, 2].map(|k| {
                ((lo[k] + hi[k]) / 2.0 - (datum[k] + (b[0][k] as f64 - 0.5) * h * scale))
                    / (h * scale)
            }),
            speed: speed as f32,
            tau,
            les,
        });
    }
    let total: usize = levels.iter().map(|l| l.cells()).sum();
    notes.push(format!(
        "{depth} grids inside each other, with cells of {} mm, {:.1} million cells in all. The tunnel is {:.0} mm long, {:.0} wide and {:.0} high.",
        levels.iter().rev().map(|l| format!("{:.3}", l.h).trim_end_matches('0').trim_end_matches('.').to_string()).collect::<Vec<_>>().join(", "),
        total as f64 / 1e6,
        levels[0].h * (levels[0].n[0] - 2) as f64,
        levels[0].h * (levels[0].n[1] - 2) as f64,
        levels[0].h * (levels[0].n[2] - 2) as f64,
    ));
    // What to show: at least the body with half a length of room ahead and
    // around and one behind, at best twice that and three behind.
    let outer = &levels[0];
    let mut view = [[[0.0; 3]; 2]; 2];
    for (v, room) in view.iter_mut().zip([[0.5, 0.5, 1.0], [1.0, 1.0, 3.0]]) {
        for k in 0..3 {
            let (before, after) = if k == 0 {
                (room[0], room[2])
            } else {
                (room[1], room[1])
            };
            v[0][k] = (lo[k] - before * length).max(outer.origin[k] + 0.5 * outer.h);
            v[1][k] =
                (hi[k] + after * length).min(outer.origin[k] + (outer.n[k] as f64 - 1.5) * outer.h);
        }
        if ground {
            v[0][2] = lo[2];
        }
    }
    let now: Vec<Vec<f32>> = levels.iter().map(|l| l.start()).collect();
    let noted = levels
        .iter()
        .map(|l| vec![[0.0f32; 11]; l.cover().iter().map(|m| (m + 4) as usize).product()])
        .collect();
    let mut nest = Nest {
        old: now.clone(),
        now,
        levels,
        noted,
        force: [0.0; 6],
        datum,
        view,
    };

    // The far field, in cells of the outermost grid.
    let wide = nest.levels[0].h / h;
    let centre = [0, 1, 2].map(|k| {
        let middle = if k == 2 && ground {
            lo[2]
        } else {
            (lo[k] + hi[k]) / 2.0
        };
        ((middle - nest.levels[0].origin[k]) / nest.levels[0].h) as f32
    });
    let volume = (filled as f64 / wide.powi(3)) as f32;
    let area = frontal / (h * h);
    let mut cda = 0.0;

    // Time runs in steps of the finest grid; a round is one of the coarsest.
    let per_round = 1usize << (depth - 1);
    let rounds = ((s.passes * 6.0 * across / speed / per_round as f64).ceil() as usize).max(40);
    let per_length = speed / across;
    // Forces are averaged over short stretches, which also hides sound waves.
    let stretch = (rounds / 1000)
        .max((0.05 / per_length / per_round as f64) as usize)
        .clamp(1, rounds / 10);
    let half = rounds / 2;
    let to_cd = 1.0 / (0.5 * speed * speed * area);
    let mut history: Vec<[f32; 2]> = Vec::new();
    let mut samples: Vec<[f64; 6]> = Vec::new();
    let mut average: Vec<Vec<[f32; 4]>> = nest
        .levels
        .iter()
        .map(|l| vec![[0.0f32; 4]; l.cells()])
        .collect();
    let mut averaged = 0;
    let average_every = ((rounds - half) / 64).max(1);
    let mut told = Instant::now();
    let mut shown = Instant::now();
    progress(0.0, Some(nest.preview(fr)), &history);
    for round in 1..=rounds {
        if cancel.load(Ordering::Relaxed) {
            return Err("The wind tunnel was stopped.".into());
        }
        nest.advance(0);
        let lost = !nest.force.iter().all(|v| v.is_finite());
        if round.is_multiple_of(stretch) {
            let c = nest.force.map(|v| v / (stretch * per_round) as f64 * to_cd);
            nest.force = [0.0; 6];
            samples.push(c);
            // The far field follows the drag, slowly.
            cda += 0.05 * (c[0].clamp(0.0, 3.0) * area / (wide * wide) - cda);
            let outer = &nest.levels[0];
            outer.far_field(&mut nest.now[0], centre, volume, cda as f32);
            outer.far_field(&mut nest.old[0], centre, volume, cda as f32);
            let middle = (round as f64 - 0.5 * stretch as f64) * per_round as f64;
            history.push([(middle * per_length) as f32, c[0] as f32]);
        }
        let check = round.is_multiple_of((512 / per_round).max(1)) || round == rounds;
        if lost
            || (check
                && nest
                    .levels
                    .iter()
                    .zip(&nest.now)
                    .any(|(l, f)| l.fastest(f) > ABSURD_SPEED))
        {
            return Err(format!(
                "The simulation became unstable after {:.1} body lengths of wind: the speeds in it are no longer physical, so there is no result. Try more cells or a lower wind speed.",
                (round * per_round) as f64 * per_length
            ));
        }
        if round > half && (round - half).is_multiple_of(average_every) {
            for (l, sum) in average.iter_mut().enumerate() {
                let (lv, f) = (&nest.levels[l], &nest.now[l]);
                sum.par_iter_mut().enumerate().for_each(|(i, o)| {
                    let v = lv.flow_at(f, i);
                    for k in 0..4 {
                        o[k] += v[k];
                    }
                });
            }
            averaged += 1;
        }
        if told.elapsed().as_millis() > 100 {
            told = Instant::now();
            let picture = (shown.elapsed().as_millis() > 700).then(|| {
                shown = Instant::now();
                nest.preview(fr)
            });
            progress(round as f32 / rounds as f32, picture, &history);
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
    let k = 1.0 / averaged.max(1) as f32;
    let field = if averaged > 0 {
        nest.picture(fr, FIELD_CELLS, &|l, i| average[l][i].map(|v| v * k))
    } else {
        nest.picture(fr, FIELD_CELLS, &|l, i| {
            nest.levels[l].flow_at(&nest.now[l], i)
        })
    };
    if field.cell as f64 > h * 1.5 {
        notes.push(format!(
            "The picture of the flow has cells of {:.2} mm, coarser than the {:.2} mm the body was computed with.",
            field.cell, h
        ));
    }
    if std::env::var("TESSEL_CFD_SPEED").is_ok() {
        let updates: f64 = nest
            .levels
            .iter()
            .enumerate()
            .map(|(l, lv)| (lv.cells() * rounds) as f64 * (1u64 << l) as f64)
            .sum();
        eprintln!(
            "{:.0} million cell updates per second",
            updates / clock.elapsed().as_secs_f64() / 1e6
        );
    }
    progress(1.0, None, &history);
    // Back to model axes. A moment turns like an arrow only until the axes
    // are mirrored, which two of the six wind directions do: then it flips.
    let moment_t = [3, 4, 5].map(|k| mean(&column(k)) * newtons * h);
    let force_t = [cd * newtons, cy * newtons, cz * newtons];
    let mirrored = (fr.axis == [1, 0, 2]) != fr.flip;
    let (mut force_n, mut moment_nmm, mut moment_about_mm) = ([0.0; 3], [0.0; 3], [0.0; 3]);
    for t in 0..3 {
        let sign = if t == 0 { fr.sign() as f64 } else { 1.0 };
        force_n[fr.axis[t]] = sign * force_t[t];
        moment_nmm[fr.axis[t]] = sign * moment_t[t] * if mirrored { -1.0 } else { 1.0 };
        moment_about_mm[fr.axis[t]] = sign * (lo[t] + hi[t]) / 2.0;
    }
    let pull = force_n.iter().map(|f| f * f).sum::<f64>().max(1e-300);
    let centre_of_pressure_mm = std::array::from_fn(|a| {
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        moment_about_mm[a] + (force_n[b] * moment_nmm[c] - force_n[c] * moment_nmm[b]) / pull
    });
    notes.push(format!(
        "Moments about the middle of the body ({:.1}, {:.1}, {:.1} mm): {:.3}, {:.3}, {:.3} N mm around x, y, z. The force acts through ({:.1}, {:.1}, {:.1} mm).",
        moment_about_mm[0], moment_about_mm[1], moment_about_mm[2],
        moment_nmm[0], moment_nmm[1], moment_nmm[2],
        centre_of_pressure_mm[0], centre_of_pressure_mm[1], centre_of_pressure_mm[2],
    ));
    let report = Report {
        force_n,
        moment_nmm,
        moment_about_mm,
        centre_of_pressure_mm,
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
        grid: field.dims,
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
