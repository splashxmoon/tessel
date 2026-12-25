//! A wind tunnel on the CPU: a lattice-Boltzmann solver around a closed mesh.
//!
//! How it works:
//! - D3Q19 lattice, regularised collision, force on the body by momentum
//!   exchange. The grids around the body's own keep the third-order terms of
//!   the collision, or the wind in them grows uneven by itself (`third`).
//! - Turbulence above Reynolds number 500: Smagorinsky's eddy viscosity in
//!   the open flow, and in the cells that touch the body the WALE model with
//!   a quarter of Smagorinsky's left on (see `WALE`).
//! - Four to six grids inside each other, each with cells half the size of
//!   the one around it (`ROOM`). The tunnel is 19 body lengths long and 12
//!   wide, so its walls do not squeeze the flow; the fine cells are spent on
//!   the body and its near wake.
//! - Grids pass each other their populations as they are, not a smoothed
//!   copy of the flow (the volumetric scheme of Rohde and others): a cell
//!   beside a finer grid hands what it holds to the eight fine cells lying
//!   in it, and takes back the average of what leaves the finer grid. Mass
//!   and momentum are kept across the faces of a grid; along its edges a
//!   little leaks (0.3% of a puff of air passing through, measured).
//! - The surface is where the mesh is, not where the cells are: each link
//!   that crosses it bounces back from the true distance (Bouzidi).
//! - Wall model (`wallmodel.rs`), where the boundary layer is thinner than two
//!   cells: the skin slides under the air instead of stopping a layer of it
//!   cells thick, and holds the air where a real layer would have let go. It
//!   spans the finer cells of narrow passages too. A body thinner than the
//!   2.5 cells out it reads the air goes without.
//! - Friction (`surface.rs`). A wall that slides hands over next to none, so
//!   it is added where the wall slides; without the wall model it replaces
//!   the cells' own on a slender body. It is worked out from the speed of the air along the skin, by the flat-plate laws of
//!   Blasius and Prandtl with transition at a Reynolds number of 500,000 on
//!   the distance run. Lift and side force stay as the cells gave them.
//!   `Options` can switch it off or on.
//! - Thin passages (`gaps.rs`). Air has to get through under a car's floor,
//!   and a gap of three cells does not let it. Passages less than 8 cells
//!   wide get patches of cells half, a quarter or an eighth the size, up to 4
//!   million cells and seven times the work of the rest. The body runs through
//!   the edges of a patch.
//! - Turning parts (`spin.rs`, `run_moving`): fans, propellers, turbines,
//!   wheels, at a given speed or turned by the air. The part's true surface
//!   moves through the grid. Small ones get a patch of finer cells.
//! - Turning parts do not mix with the other two yet, because that was never
//!   tested: where a part turns the wall model is left out. A run on the
//!   graphics chip has neither patches, turning parts nor the wall model.
//!   Left to itself a run goes to the CPU when it needs any of them.
//! - The wind starts three percent askew and is straightened by the tunnel
//!   within a few body lengths, so that wakes which shed eddies start to.
//!
//! How far to trust it, measured with this code by the ignored tests in
//! `tests/cfd.rs` and `tests/cfd_validation.rs` (air; coefficients on the
//! frontal area unless said; "before" is with the wall model as it was before
//! the wall slid freely, without it where passages have patches, and in a wind
//! that grew uneven by itself):
//!
//! | Case | Cells | Before | Here | Reference |
//! |------|-------|--------|------|-----------|
//! | Sphere, Re 10, drag | 24 | 4.36 | 4.36 | 4.15 |
//! | Sphere, Re 100, drag | 24 | 1.11 | 1.11 | 1.09 |
//! | Sphere, Re 1000, drag | 32 | 0.56 | 0.56 | 0.47 |
//! | Sphere, Re 10,000, drag | 40 | 0.45 | 0.46 | 0.41 |
//! | Sphere, Re 100,000, drag | 40 | 0.46 | 0.45 | 0.47 |
//! | Sphere, Re 300,000, drag | 40 | 0.46 | 0.44 | 0.1 to 0.4 |
//! | Sphere, Re 500,000, drag | 40 | 0.33 | 0.09 | about 0.1 |
//! | Sphere, Re 1,000,000, drag | 40 | 0.37 | 0.10 | about 0.13 |
//! | Cube, face on, drag | 30 | 0.97 | 1.00 | 1.05 |
//! | Cube on the floor, drag | 40 | 1.22 | 1.09 | 1.05 |
//! | Square plate, face on, drag | 30 | 1.05 | 1.02 | 1.17 |
//! | Cylinder 5 diameters long, Re 88,000, drag | 100 | 0.75 | 0.78 | 0.74 |
//! | Cylinder 8 diameters long, Re 150, Strouhal | 80 | 0.12 | 0.12 | 0.13 to 0.18 |
//! | Spheroid 4 to 1, nose on, drag | 96 | 0.11 | 0.06 | about 0.1 |
//! | Flat plate, Re 660,000, friction (planform) | 100 | 0.0044 | 0.0039 | 0.0045 |
//! | Ahmed body, 25 degree slant, drag | 96 | 0.40 | 0.32 | 0.285 to 0.30 |
//! | Ahmed body, 35 degree slant, drag | 96 | 0.40 | 0.35 | 0.26 |
//! | Ahmed body, square back, drag | 96 | 0.41 | 0.33 | 0.25 |
//! | NACA 0012, 80 x 120 mm, 0, 4, 8 deg, lift (planform) | 120 | 0.03, 0.15, 0.28 | 0.00, 0.15, 0.34 | 0, 0.15, 0.29 |
//! | The same, drag | 120 | 0.026, 0.033, 0.058 | 0.003, 0.014, 0.035 | 0.015, 0.020, 0.035 |
//! | NACA 2412, the same, lift | 120 | 0.06, 0.15, 0.33 | 0.10, 0.27, 0.43 | 0.08, 0.22, 0.37 |
//! | The same, drag | 120 | 0.030, 0.036, 0.074 | 0.017, 0.022, 0.047 | 0.016, 0.027, 0.047 |
//! | Wing 22% thick, Re 490,000, 0, 8 deg, lift (planform) | 128 | 0.12, 0.38 | 0.47, 0.91 | 0.54, 0.95 |
//! | The same, drag | 128 | 0.089, 0.175 | 0.052, 0.152 | 0.065, 0.145 |
//! | The same 0.33 and 0.17 chords off the road, 4 deg, lift | 128 | 0.39, 0.53 | 0.83, 0.94 | 0.82, 0.92 |
//! | The same, drag | 128 | 0.165, 0.143 | 0.094, 0.087 | 0.093, 0.087 |
//! | Body with a diffuser 50 mm off the road, lift | 60 | -0.87 | -0.64 | -0.73 |
//! | The same, drag | 60 | 0.27 | 0.26 | 0.30 |
//! | The same 20 mm off the road, lift | 60 | -1.06 | -1.17 | about -1.18 |
//! | The same, drag | 60 | 0.28 | 0.29 | about 0.35 |
//!
//! Turning parts, without the wall model:
//!
//! | Case                                     | Cells | Here  | Reference    |
//! |------------------------------------------|-------|-------|--------------|
//! | Ball turning in a hollow one, torque     | 32    | 0.98 of it | exact   |
//! | Ball at Re 100, surface at 0.5 and 1 of the wind, lift | 24 | 0.49, 0.72 | 0.50, 0.72 |
//! | The same, drag                           | 24    | 1.26, 1.42 | 1.22, 1.38 |
//! | Propeller B4-70, J 0.3, 0.6, 0.9, thrust KT | 96 | 0.296, 0.169, 0.019 | 0.355, 0.226, 0.080 |
//! | The same, torque 10 KQ                   | 96    | 0.54, 0.36, 0.16 | 0.55, 0.37, 0.17 |
//! | The same at J 0.6 with 64 and 144 cells, KT | -  | 0.138, 0.188 | 0.226     |
//! | Swirl in its wake over shaft torque      | 64    | 1.07  | 1            |
//!
//! Cells are along the longest side. The thin wings' references are
//! Helmbold's formula for their aspect ratio with a section's drag, not a
//! tunnel; the 22% thick wing's are NASA's (TN D-926). Sources of the others
//! are in `tests/cfd_validation.rs`.
//!
//! So, and `trust` says the same in each report:
//! - Blunt and sharp-edged bodies: drag within about 15%, and a sphere within
//!   about 20% at any Reynolds number below its drag crisis.
//! - Round bodies past the crisis (above 400,000 or so): a sphere's drag
//!   0.09 to 0.10, where experiments give 0.08 to 0.2. In the crisis itself
//!   (250,000 to 400,000) it is 80% too high: the model lets go too late.
//! - Car shapes: drag 12 to 33% too high. The rounded nose is right now; what
//!   is left is that the pressure behind the body is too low.
//! - Thin wings: lift at 4 and 8 degrees 10% below to 22% above Helmbold's
//!   formula, most often 15 to 20% above. Drag at 8 degrees within 20%, but
//!   at no lift 0.003 instead of 0.015 of the planform: the cells push a
//!   short wing forward by 0.005. Where the pressure's part of the drag
//!   comes out below nothing it is withheld.
//! - Thick wings (22%): lift within 13% and drag within 21%, and near the
//!   ground both within 3%.
//!
//! What the error is made of, by changing one thing at a time (Ahmed's body
//! at 40 to 96 cells, a sphere and a wing):
//! - Cells: Ahmed's body at 25 degrees gives 0.38 with 48 and 0.32 with 96.
//! - Wall treatment: a wall without any friction, where the drag of a wing at
//!   no lift must be 0, gave 0.038 while the pressure on the steps of the
//!   cells was taken for friction, and gives -0.007 now, -0.001 on a wing
//!   three times as long. The air is hardly slowed by the friction asked for
//!   (see `wallmodel.rs`), so wakes of slender bodies are too fresh.
//! - Averaging for four passes instead of one and a half: 4%.
//! - Collision: without its third-order terms waves some twenty cells long
//!   grow in perfectly even wind. Lift on a wing at no angle then wandered
//!   by 0.1 of the planform for as long as a run lasted, and that was half of
//!   what thin wings lifted too much. With the terms at the body as well,
//!   thin wings at 160,000 are within 12% of the formula and Ahmed's bodies
//!   up to 0.01 closer,
//!   but a sphere at 100,000 is 15% too low and the body with a diffuser 24%
//!   too low in drag: the wall model's thresholds were picked without them.
//! - Smagorinsky's constant halved or half as much again: 2%, but 13% on
//!   the sphere. The lattice speed halved: under 1%.
//! - The tunnel's walls: half the width changes drag by under 1%.
//!
//! Also not right yet:
//! - Above Reynolds number 500 or so the beat of a wake is drowned by the
//!   shear layers rolling up at the scale of the cells, so `Report::strouhal`
//!   is to be trusted at low Reynolds numbers only.
//! - A thin turning blade loses some lift to the cells, the same amount at
//!   any load: a coefficient of 0.13 over the cells it is thick. The report
//!   gives that in newtons, and withholds the thrust where it is a large
//!   part of it, as on a propeller that hardly pushes. Torque and power are
//!   within 10%.
//! - A gap to the floor of fewer than four cells chokes, and the body is
//!   lifted by it. Where the budget for finer cells does not reach, the
//!   report says so and withholds the lift.
//! - Downforce near the road is within about 13% on the body with a diffuser.
//!   A floor with two venturi tunnels gives 2.9 with 60 cells, where it was
//!   1.97 without the wall model; nobody has measured that shape.
//! - Fast air: the run is of air that cannot be squeezed. From Mach 0.3 to
//!   0.7 pressures are scaled by Prandtl and Glauert's rule; above 0.7 the
//!   coefficients are withheld, because shock waves are not modelled.
//!
//! High Reynolds number runs are unsteady and need three passes or more;
//! `Report::settled` says when the average had not settled, and `cd_error`
//! how sure it is. `grid_study` runs three grids and gives Roache's grid
//! convergence index.
//!
//! - Besides drag, lift and side force the report gives the force as a
//!   vector, its moment about the middle of the body or a chosen point, and
//!   the point it acts through, all in model axes: what a mount, hinge or
//!   servo has to hold.
//! - The floor moves with the wind. Above Reynolds number 500 it is also free
//!   of friction (see `Level::slippery`). The ground a body stands on counts
//!   as undisturbed pressure underneath it, which adds to the lift.
use crate::mesh::{Mesh, V3, add, dot, len, mul, sub};
use crate::wall::Wall;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

mod body;
#[cfg(test)]
mod exact;
mod gaps;
#[doc(hidden)]
pub mod gpu;
mod spin;
mod stats;
mod surface;
mod wallmodel;
pub use spin::{Spinner, Spun, run_moving};
use stats::mean;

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

/// What may be chosen beyond `Settings`. Everything left out is worked out
/// from the shape.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// The area the coefficients are divided by, in mm2: a wing's planform,
    /// say. Left out, the frontal area.
    pub ref_area_mm2: Option<f64>,
    /// The length moment coefficients are divided by, in mm: a wing's chord.
    /// Left out, the body's length along the wind.
    pub ref_length_mm: Option<f64>,
    /// The point moments are taken about, in model axes and mm: a quarter
    /// chord, a hinge, a centre of gravity. Left out, the middle of the body.
    pub moment_about_mm: Option<[f64; 3]>,
    /// Where friction comes from: "model" (the boundary layer laws, see
    /// `Report::cd_friction`), "grid" (what the cells themselves give) or
    /// left empty to let the grid decide: the model where a boundary layer
    /// is thinner than a few cells.
    pub friction: String,
    /// The Reynolds number, on the distance the air has run along the body,
    /// at which the boundary layer turns turbulent. Left out, 500,000: a
    /// smooth body in clean air. A rough body or gusty air: 100,000 or less.
    pub transition_reynolds: Option<f64>,
    /// What works it out: "gpu" (the graphics chip), "cpu", or "auto" and
    /// left empty for the graphics chip where there is a usable one that can
    /// do all the run needs. By name it also runs without the wall model.
    pub device: String,
    /// The model of the boundary layer that acts on the flow: "off", or
    /// "model", "auto" or left empty for wherever the layer is thinner than a
    /// few cells and no part turns. "slip" takes all friction off the body,
    /// to check the tunnel with: a wing at no lift must then have no drag.
    pub wall: String,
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
    /// The area `cd`, `cl` and `cs` are divided by: the frontal area unless
    /// another was chosen.
    pub ref_area_mm2: f64,
    /// The length `cm` is divided by, and the Strouhal number's own.
    pub ref_length_mm: f64,
    /// Side force coefficient, like `side_n`.
    pub cs: f64,
    /// Moment coefficients around the model's x, y and z, about
    /// `moment_about_mm`: the moment over dynamic pressure, reference area
    /// and reference length.
    pub cm: [f64; 3],
    /// Lift over drag.
    pub ld: f64,
    /// Wind speed over the speed of sound.
    pub mach: f64,
    /// The part of `cd` that comes from pressure, and the part from friction.
    pub cd_pressure: f64,
    pub cd_friction: f64,
    /// The friction the grid's own cells gave. Where a boundary layer is too
    /// thin for them `cd_friction` replaces it; with the wall model at work
    /// it does so where the wall slides, and what the cells felt there counts
    /// as pressure.
    pub cd_friction_grid: f64,
    /// How sure the averages are: the standard error of the mean of the drag
    /// and lift coefficients over the time they were averaged.
    pub cd_error: f64,
    pub cl_error: f64,
    /// Body lengths of wind after which the averages were taken.
    pub averaged_from: f64,
    /// Time in body lengths, then the drag, lift and side force
    /// coefficients on the frontal area, as the grid gave them.
    pub forces: Vec<[f32; 4]>,
    /// The beat of the wake, if it has one: frequency times the body's
    /// width across the wind (`strouhal_length_mm`) over the wind speed.
    pub strouhal: Option<f64>,
    pub strouhal_length_mm: f64,
    /// That beat in hertz at the real wind speed.
    pub shedding_hz: Option<f64>,
    /// The height of the first cell in wall units, averaged over the skin
    /// and at its largest. An estimate: under 5 means the cells resolve the
    /// boundary layer, 30 to 300 suits a wall law, more is too coarse.
    pub y_plus: f64,
    pub y_plus_max: f64,
    /// The pressure coefficient at each corner of the mesh, in the order of
    /// the mesh's corners, and the size of the friction coefficient there.
    pub cp_vertex: Vec<f32>,
    pub cf_vertex: Vec<f32>,
    /// From `grid_study`: how far the drag coefficient may still be from
    /// that of an endlessly fine grid, in percent (Roache's grid
    /// convergence index over three grids).
    pub gci: Option<f64>,
    /// Figures this run cannot stand behind, each as "name: why". They are
    /// still filled in, so that nothing breaks, but are not to be quoted.
    pub withheld: Vec<String>,
    /// Cell updates per second, in millions.
    pub updates_per_second: f64,
    /// What worked it out: "gpu" or "cpu".
    pub device: String,
    /// Each turning part of `run_moving`, in the order given. Empty for
    /// `run` and `run_with`.
    pub spinners: Vec<Spun>,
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
/// Planes of numbers kept per cell: the populations, then the velocity
/// they carry.
const P: usize = Q + 3;
const VEL: usize = Q;
/// Smagorinsky's constant, for the eddies smaller than a cell in the open
/// flow.
const SMAGORINSKY: f64 = 0.12;
/// The constant of the WALE model (Nicoud and Ducros 1999), used in the
/// cells that touch the body. Smagorinsky's viscosity grows with any shear,
/// so it rubs a smooth boundary layer with the friction of the cells: three
/// times too much on a slender body. WALE's is zero in plain shear.
const WALE: f64 = 0.325;
/// How much of the Smagorinsky term stays on beside the body. WALE alone
/// there lets a wing's trailing edge run away.
const WALL_SHARE: f32 = 0.25;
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
    /// Which way the wall it meets faces.
    n: [f32; 3],
}

/// One grid of the nest. Each is a box of cells half the size of those of the
/// grid around it. The last of the chain of grids, the trunk, holds the
/// body; patches of finer cells inside the trunk hold parts of it again.
struct Level {
    n: [usize; 3],
    /// Cell size, and the centre of cell 0 in tunnel axes, both in mm.
    h: f64,
    origin: [f64; 3],
    /// The cells this grid works out itself: from `lo` up to `hi`. Around
    /// them is a border: one cell that is given on the outermost grid, two
    /// cells that the grid around it fills on the others.
    lo: [usize; 3],
    hi: [usize; 3],
    /// The cell of the grid around this one that holds this grid's first two
    /// cells of its own.
    at: [usize; 3],
    /// The grids inside this one, and the cells of this grid that each takes
    /// over: from the first up to the second. They hold nothing but what the
    /// finer grid sends out. Holes never touch each other.
    kids: Vec<usize>,
    holes: Vec<[[usize; 3]; 2]>,
    /// Cell size over the trunk's.
    ratio: f64,
    /// Where the body crosses this grid's border.
    cut: Option<body::Cut>,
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
    /// Smagorinsky term, 0 when the flow is smooth.
    les: f32,
    /// The boundary layer's grip on the flow, where the cells are too thick
    /// to give it themselves.
    wall: Option<wallmodel::Sheet>,
}

/// Collide B cells: regularised, so only density, momentum and stress survive.
/// Volume viscosity is set so that the stress's trace relaxes at once, which
/// damps sound waves and keeps thin fluids stable. `cubic` is the share of
/// the third-order terms that go with them (Malaspinas 2015), see
/// `Level::third`.
#[inline(always)]
fn collide(
    f: &mut [[f32; B]; Q],
    tau: &[f32; B],
    u: &mut [[f32; B]; 3],
    les: &[f32; B],
    cubic: f32,
) {
    let share = 9.0 * cubic;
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
        let t = 0.5 * (t + (t * t + les[k] * size * inv).sqrt());
        let keep = 1.0 - 1.0 / t;
        (u[0][k], u[1][k], u[2][k]) = (jx * inv, jy * inv, jz * inv);
        let axx = 4.5 * (exx + keep * nxx);
        let ayy = 4.5 * (eyy + keep * nyy);
        let azz = 4.5 * (ezz + keep * nzz);
        let axy = 9.0 * (exy + keep * nxy);
        let axz = 9.0 * (exz + keep * nxz);
        let ayz = 9.0 * (eyz + keep * nyz);
        let base = dr - (axx + ayy + azz) * (1.0 / 3.0);
        // Third order, for one speed: xyy and xzz along x, and so on.
        let (ux, uy, uz) = (jx * inv, jy * inv, jz * inv);
        let xyy = share * (ux * eyy + keep * (2.0 * uy * nxy + ux * nyy));
        let xzz = share * (ux * ezz + keep * (2.0 * uz * nxz + ux * nzz));
        let xxy = share * (uy * exx + keep * (2.0 * ux * nxy + uy * nxx));
        let yzz = share * (uy * ezz + keep * (2.0 * uz * nyz + uy * nzz));
        let xxz = share * (uz * exx + keep * (2.0 * ux * nxz + uz * nxx));
        let yyz = share * (uz * eyy + keep * (2.0 * uy * nyz + uz * nyy));
        let (jx, jy, jz) = (3.0 * jx, 3.0 * jy, 3.0 * jz);
        f[0][k] = W[0] * base;
        let mut put = |i: usize, w: f32, even: f32, odd: f32| {
            f[i][k] = w * (base + even + odd);
            f[i + 1][k] = w * (base + even - odd);
        };
        put(1, A, axx, jx - (xyy + xzz));
        put(3, A, ayy, jy - (xxy + yzz));
        put(5, A, azz, jz - (xxz + yyz));
        put(7, D, axx + ayy + axy, (jx + xyy) + (jy + xxy));
        put(9, D, axx + ayy - axy, (jx + xyy) - (jy + xxy));
        put(11, D, axx + azz + axz, (jx + xzz) + (jz + xxz));
        put(13, D, axx + azz - axz, (jx + xzz) - (jz + xxz));
        put(15, D, ayy + azz + ayz, (jy + yzz) + (jz + yyz));
        put(17, D, ayy + azz - ayz, (jy + yzz) - (jz + yyz));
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
    let third = |a: usize, b: usize, ab: usize| {
        9.0 * (j[a] * u[b] * u[b] + k * (2.0 * u[b] * s[ab] + u[a] * s[b]))
    };
    let (xyy, xzz) = (third(0, 1, 3), third(0, 2, 4));
    let (xxy, yzz) = (third(1, 0, 3), third(1, 2, 5));
    let (xxz, yyz) = (third(2, 0, 4), third(2, 1, 5));
    let (jx, jy, jz) = (3.0 * j[0], 3.0 * j[1], 3.0 * j[2]);
    let mut f = [0.0; Q];
    f[0] = W[0] * base;
    let mut put = |i: usize, w: f32, even: f32, odd: f32| {
        f[i] = w * (base + even + odd);
        f[i + 1] = w * (base + even - odd);
    };
    put(1, A, axx, jx - (xyy + xzz));
    put(3, A, ayy, jy - (xxy + yzz));
    put(5, A, azz, jz - (xxz + yyz));
    put(7, D, axx + ayy + axy, (jx + xyy) + (jy + xxy));
    put(9, D, axx + ayy - axy, (jx + xyy) - (jy + xxy));
    put(11, D, axx + azz + axz, (jx + xzz) + (jz + xxz));
    put(13, D, axx + azz - axz, (jx + xzz) - (jz + xxz));
    put(15, D, ayy + azz + ayz, (jy + yzz) + (jz + yyz));
    put(17, D, ayy + azz - ayz, (jy + yzz) - (jz + yyz));
    f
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

    /// Whether the next cell along `c` holds air now, turning parts included.
    fn open(&self, p: [usize; 3], c: [i32; 3]) -> bool {
        let at = [0, 1, 2].map(|k| (p[k] as i32 + c[k]) as usize);
        !self.solid[(at[2] * self.n[1] + at[1]) * self.n[0] + at[0]]
    }

    fn is_solid(&self, i: usize) -> bool {
        !self.solid.is_empty() && self.solid[i]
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
                    // And the wind starts a little askew, which the tunnel's
                    // walls put right within a few body lengths. A wake that
                    // sheds eddies needs such a push to start: in perfectly
                    // even wind it stays symmetric for a hundred diameters.
                    let u = [
                        self.speed,
                        0.03 * self.speed + part(hash),
                        0.02 * self.speed + part(hash >> 16),
                    ];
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
    fn step(&self, src: &[f32], dst: &mut [f32], swing: Option<&spin::Swing>) -> [f64; 9] {
        dst.par_chunks_mut(self.slab())
            .enumerate()
            .map(|(z, out)| {
                if !self.outer {
                    self.pass_border(src, out, z);
                    if let Some(cut) = &self.cut {
                        cut.bounce(self, src, out, z);
                    }
                }
                if (self.lo[2]..self.hi[2]).contains(&z) {
                    self.step_slab(src, out, z, swing)
                } else {
                    [0.0; 9]
                }
            })
            .reduce(|| [0.0; 9], |a, b| std::array::from_fn(|k| a[k] + b[k]))
    }

    /// Where a population reaching a cell just above the floor from below
    /// comes from: the direction, whether from the same cell, and what the
    /// floor adds. None for any other population.
    fn off_floor(&self, z: usize, i: usize) -> Option<(usize, bool, f32)> {
        let c = C[i];
        if !(self.ground && z == 1 && c[2] == 1) {
            None
        } else if self.slippery {
            // Reflected like light: no way through, but no friction.
            // Swapping the sign of z gives the direction it came down.
            let down = C.iter().position(|d| *d == [c[0], c[1], -1]).unwrap();
            Some((down, false, 0.0))
        } else {
            // The floor sends them back, dragged along by the wind.
            Some((opposite(i), true, 6.0 * W[i] * c[0] as f32 * self.speed))
        }
    }

    /// Move the populations in the border of slab `z` one cell on, without
    /// colliding them. The grid around this one filled the border with its
    /// own populations; they need two steps of this grid to cross it, and
    /// what leaves this grid needs two steps to cross it the other way.
    fn pass_border(&self, src: &[f32], out: &mut [f32], z: usize) {
        let [nx, ny, nz] = self.n;
        let slab = self.slab();
        let first = self.ground as usize;
        if z < first {
            return;
        }
        let lid = z < self.lo[2] || z >= self.hi[2];
        // The velocity the grid around handed down with them stays put.
        for i in Q..P {
            for y in 0..ny {
                let row = (i * ny + y) * nx;
                let whole = lid || y < self.lo[1] || y >= self.hi[1];
                let spans = if whole {
                    [(0, nx), (0, 0)]
                } else {
                    [(0, self.lo[0]), (self.hi[0], nx)]
                };
                for (a, b) in spans {
                    out[row + a..row + b]
                        .copy_from_slice(&src[z * slab + row + a..z * slab + row + b]);
                }
            }
        }
        for i in 0..Q {
            let c = C[i];
            let (from, same, add) = self.off_floor(z, i).unwrap_or((i, false, 0.0));
            let (dy, sz) = if from == i {
                (c[1], z as i32 - c[2])
            } else if same {
                (0, z as i32)
            } else {
                (c[1], z as i32)
            };
            let shift = if same { 0 } else { c[0] };
            for y in 0..ny {
                let sy = y as i32 - dy;
                let row = (i * ny + y) * nx;
                let stay = &src[z * slab + row..][..nx];
                let out = &mut out[row..row + nx];
                // Nothing comes from beyond the border: keep what is there.
                let reach = sy >= 0 && sy < ny as i32 && sz >= first as i32 && sz < nz as i32;
                let come = if reach {
                    &src[sz as usize * slab + (from * ny + sy as usize) * nx..][..nx]
                } else {
                    stay
                };
                let shift = if reach { shift } else { 0 };
                // The whole row in the border, else only its two ends.
                let whole = lid || y < self.lo[1] || y >= self.hi[1];
                let spans = if whole {
                    [(0, nx), (0, 0)]
                } else {
                    [(0, self.lo[0]), (self.hi[0], nx)]
                };
                for (a, b) in spans {
                    // The end cell with nothing behind it keeps its own.
                    let (a2, b2) = match shift {
                        1 => (a.max(1), b),
                        -1 => (a, b.min(nx - 1)),
                        _ => (a, b),
                    };
                    if a2 > a {
                        out[a] = stay[a];
                    }
                    if b2 < b {
                        out[b - 1] = stay[b - 1];
                    }
                    if b2 > a2 {
                        let come =
                            &come[(a2 as i32 - shift) as usize..(b2 as i32 - shift) as usize];
                        if add == 0.0 {
                            out[a2..b2].copy_from_slice(come);
                        } else {
                            for (o, v) in out[a2..b2].iter_mut().zip(come) {
                                *o = v + add;
                            }
                        }
                    }
                }
            }
        }
    }

    fn step_slab(
        &self,
        src: &[f32],
        out: &mut [f32],
        z: usize,
        swing: Option<&spin::Swing>,
    ) -> [f64; 9] {
        let [nx, ny, _] = self.n;
        let slab = self.slab();
        let plane = nx * ny;
        let mut force = [0.0f64; 9];
        let mut f = [[0.0f32; B]; Q];
        let mut u = [[0.0f32; B]; 3];
        let mut nut = [0.0f32; B];
        let holes = self.holes.iter().filter(|[a, b]| (a[2]..b[2]).contains(&z));
        for y in self.lo[1]..self.hi[1] {
            let mut holes = holes
                .clone()
                .filter(|[a, b]| (a[1]..b[1]).contains(&y))
                .peekable();
            let whole = holes.peek().is_none();
            // Where each direction's populations come from in this row.
            let mut from = [0usize; Q];
            let mut push = [0.0f32; Q];
            for i in 0..Q {
                let c = C[i];
                let (dir, same, add) = self.off_floor(z, i).unwrap_or((i, false, 0.0));
                let (yy, zz) = if dir == i {
                    (y as i32 - c[1], z as i32 - c[2])
                } else if same {
                    (y as i32, z as i32)
                } else {
                    (y as i32 - c[1], z as i32)
                };
                let base = zz as usize * slab + (dir * ny + yy as usize) * nx;
                // x starts at 1 or more, so this never reaches below the row.
                from[i] = (base as i64 - if same { 0 } else { c[0] as i64 }) as usize;
                push[i] = add;
            }
            let row = &self.rows[z];
            let mut links = self.links[z][row[y] as usize..row[y + 1] as usize]
                .iter()
                .peekable();
            let mut wall_cell = self.wall.as_ref().map_or(0, |w| w.row(y, z));
            let mut turned = swing.map_or(0, |s| s.first(y, z));
            for x in (self.lo[0]..self.hi[0]).step_by(B) {
                // Cells a finer grid has taken over need no working out.
                if !whole && holes.clone().any(|[a, b]| x >= a[0] && x + B <= b[0]) {
                    continue;
                }
                for i in 0..Q {
                    let s = &src[from[i] + x..from[i] + x + B];
                    for k in 0..B {
                        f[i][k] = s[k] + push[i];
                    }
                }
                let mut touches = [false; B];
                let mut free = [0.0f32; B];
                let mut touching = false;
                while let Some(l) = links.next_if(|l| (l.x as usize) < x + B) {
                    let (lx, i) = (l.x as usize, l.dir as usize);
                    touches[lx - x] = true;
                    touching = true;
                    let o = opposite(i);
                    let here = z * slab + y * nx + lx;
                    // What set off towards the wall comes back from it. The
                    // wall is rarely half-way, so blend with a neighbour to
                    // make the round trip the right length.
                    let sent = src[here + o * plane];
                    let back = if l.q >= 0.5 {
                        let k = 0.5 / l.q;
                        k * sent + (1.0 - k) * src[here + i * plane]
                    } else if l.far && (swing.is_none() || self.open([lx, y, z], C[i])) {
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
                    // The part of the push that goes straight through the
                    // wall is pressure; what is left, along it, is friction.
                    let n = l.n.map(|v| v as f64);
                    let through = push[0] * n[0] + push[1] * n[1] + push[2] * n[2];
                    for a in 0..3 {
                        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
                        force[a] += push[a];
                        force[3 + a] += arm[b] * push[c] - arm[c] * push[b];
                        if a < axes {
                            force[6 + a] += through * n[a];
                        }
                    }
                }
                if touching && let Some(wall) = &self.wall {
                    let at = [x, y, z];
                    let add = wall.slide(self, src, at, &mut wall_cell, &mut f, &mut free);
                    for k in 0..9 {
                        force[k] += add[k];
                    }
                }
                if let Some(s) = swing {
                    touching |= s.bounce([x, y, z], &mut turned, &mut f, &mut touches);
                }
                let mut tau: [f32; B] = self.tau[x..x + B].try_into().unwrap();
                let mut les = [self.les; B];
                if self.les > 0.0 && touching {
                    // Beside the body: WALE in place of most of Smagorinsky.
                    self.eddies(src, [x, y, z], &free, &mut nut);
                    for k in 0..B {
                        if touches[k] {
                            tau[k] += 3.0 * nut[k];
                            les[k] = WALL_SHARE * self.les;
                        }
                    }
                }
                collide(&mut f, &tau, &mut u, &les, self.third());
                for i in 0..Q {
                    let at = (i * ny + y) * nx + x;
                    out[at..at + B].copy_from_slice(&f[i]);
                }
                for a in 0..3 {
                    let at = ((VEL + a) * ny + y) * nx + x;
                    out[at..at + B].copy_from_slice(&u[a]);
                }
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
        if let Some(s) = swing {
            s.settle(out, z, plane);
        }
        for [a, b] in holes {
            for i in 0..Q {
                for y in a[1]..b[1] {
                    let row = (i * ny + y) * nx;
                    out[row + a[0]..row + b[0]].fill(0.0);
                }
            }
        }
        force
    }

    /// The eddy viscosity of B cells of a row from `x` on by the WALE model,
    /// from the velocities of the cells around them one step ago. A cell of
    /// the body holds no velocity, which is what the wall asks for where it
    /// holds the air. Where the air slides (`free`), the body's cells count
    /// as sliding with it, or the steps would stir up eddies of their own.
    fn eddies(&self, src: &[f32], [x, y, z]: [usize; 3], free: &[f32; B], nut: &mut [f32; B]) {
        let [nx, ny, _] = self.n;
        let slab = self.slab();
        let row = |a: usize, dz: i32, dy: i32| -> &[f32] {
            let at = (z as i32 + dz) as usize * slab
                + ((VEL + a) * ny + (y as i32 + dy) as usize) * nx
                + x;
            &src[at - 1..at + B + 1]
        };
        let floor = self.ground && z == 1;
        // g[a][b]: how fast velocity a changes along b.
        let mut g = [[[0.0f32; B]; 3]; 3];
        for a in 0..3 {
            let here = row(a, 0, 0);
            let (north, south) = (row(a, 0, 1), row(a, 0, -1));
            let (up, down) = (row(a, 1, 0), row(a, -1, 0));
            // Under the floor is its mirror image, or for a floor that
            // grips, air moving so that the floor itself moves with the wind.
            let (keep, add) = match (self.slippery, a) {
                (true, 2) => (-1.0, 0.0),
                (true, _) => (1.0, 0.0),
                (false, 0) => (-1.0, 2.0 * self.speed),
                (false, _) => (-1.0, 0.0),
            };
            for k in 0..B {
                let below = if floor {
                    keep * here[k + 1] + add
                } else {
                    down[k + 1]
                };
                let (mut ahead, mut behind) = (here[k + 2], here[k]);
                let (mut north, mut south) = (north[k + 1], south[k + 1]);
                let (mut up, mut below) = (up[k + 1], below);
                if free[k] > 0.0 {
                    let i = (z * ny + y) * nx + x + k;
                    let slide = free[k] * here[k + 1];
                    for (v, j) in [
                        (&mut ahead, i + 1),
                        (&mut behind, i - 1),
                        (&mut north, i + nx),
                        (&mut south, i - nx),
                        (&mut up, i + nx * ny),
                    ] {
                        if self.solid[j] {
                            *v = slide;
                        }
                    }
                    if !floor && self.solid[i - nx * ny] {
                        below = slide;
                    }
                }
                g[a][0][k] = 0.5 * (ahead - behind);
                g[a][1][k] = 0.5 * (north - south);
                g[a][2][k] = 0.5 * (up - below);
            }
        }
        let wale = (WALE * WALE) as f32;
        for k in 0..B {
            let (gxx, gxy, gxz) = (g[0][0][k], g[0][1][k], g[0][2][k]);
            let (gyx, gyy, gyz) = (g[1][0][k], g[1][1][k], g[1][2][k]);
            let (gzx, gzy, gzz) = (g[2][0][k], g[2][1][k], g[2][2][k]);
            let (sxy, sxz, syz) = (0.5 * (gxy + gyx), 0.5 * (gxz + gzx), 0.5 * (gyz + gzy));
            // The square of the gradient, and its symmetric part less the trace.
            let qxx = gxx * gxx + gxy * gyx + gxz * gzx;
            let qyy = gyx * gxy + gyy * gyy + gyz * gzy;
            let qzz = gzx * gxz + gzy * gyz + gzz * gzz;
            let qxy = gxx * gxy + gxy * gyy + gxz * gzy;
            let qyx = gyx * gxx + gyy * gyx + gyz * gzx;
            let qxz = gxx * gxz + gxy * gyz + gxz * gzz;
            let qzx = gzx * gxx + gzy * gyx + gzz * gzx;
            let qyz = gyx * gxz + gyy * gyz + gyz * gzz;
            let qzy = gzx * gxy + gzy * gyy + gzz * gzy;
            let third = (qxx + qyy + qzz) * (1.0 / 3.0);
            let (dxx, dyy, dzz) = (qxx - third, qyy - third, qzz - third);
            let (dxy, dxz, dyz) = (0.5 * (qxy + qyx), 0.5 * (qxz + qzx), 0.5 * (qyz + qzy));
            let dd = dxx * dxx + dyy * dyy + dzz * dzz + 2.0 * (dxy * dxy + dxz * dxz + dyz * dyz);
            let ss = gxx * gxx + gyy * gyy + gzz * gzz + 2.0 * (sxy * sxy + sxz * sxz + syz * syz);
            let root = dd.sqrt();
            let bottom = ss * ss * ss.sqrt() + dd * root.sqrt();
            nut[k] = if bottom > 1e-30 {
                wale * dd * root / bottom
            } else {
                0.0
            };
        }
    }

    /// Whether collisions here keep their third-order terms: on every grid but
    /// those that hold the body. Without them waves some twenty cells long
    /// grow in perfectly even wind, by up to 0.7% a step. On the outer grids,
    /// where the wind spends thousands of steps, that made it a quarter uneven
    /// after six passes, and it came at a wing five degrees askew. The grids
    /// at the body it reaches the body on within a few hundred, and there the
    /// terms take 15% off a sphere at 100,000 and a tenth off the drag and
    /// downforce of a body with a diffuser, which were right without.
    fn third(&self) -> f32 {
        self.solid.is_empty() as u8 as f32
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

    /// The same for a cell counted through the grid, x fastest.
    fn flow_at(&self, f: &[f32], i: usize) -> [f32; 4] {
        let [nx, ny, _] = self.n;
        self.flow(f, i % nx, i / nx % ny, i / (nx * ny))
    }

    fn in_hole(&self, x: usize, y: usize, z: usize) -> bool {
        self.holes.iter().any(|[a, b]| {
            (a[0]..b[0]).contains(&x) && (a[1]..b[1]).contains(&y) && (a[2]..b[2]).contains(&z)
        })
    }

    /// The fastest cell, or infinity if any cell is no longer a number.
    fn fastest(&self, f: &[f32]) -> f32 {
        let top = (self.lo[2]..self.hi[2])
            .into_par_iter()
            .map(|z| {
                let mut top = 0.0f32;
                for y in self.lo[1]..self.hi[1] {
                    for x in self.lo[0]..self.hi[0] {
                        if self.in_hole(x, y, z) {
                            continue;
                        }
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

    /// Fill the border of the finer grid with this grid's populations: every
    /// cell of this grid next to the finer one hands what it holds to the
    /// eight cells of the finer grid's border that lie in it. Nothing is
    /// worked out between cells, so exactly the mass and momentum this grid
    /// sends is what the finer grid receives.
    fn hand_down(&self, f: &[f32], child: &Level, out: &mut [f32]) {
        self.hand_down_whole(f, child, out);
        if let Some(cut) = &child.cut {
            cut.hand_down(self, f, child, out);
        }
    }

    fn hand_down_whole(&self, f: &[f32], child: &Level, out: &mut [f32]) {
        let [nx, ny, _] = self.n;
        let [cnx, cny, _] = child.n;
        let mine = |k: usize, j: usize| {
            (child.at[k] as i64 + (j as i64 - child.lo[k] as i64).div_euclid(2)) as usize
        };
        out.par_chunks_mut(child.slab())
            .enumerate()
            .for_each(|(z, out)| {
                if z < child.ground as usize {
                    return;
                }
                let lid = z < child.lo[2] || z >= child.hi[2];
                for i in 0..P {
                    for y in 0..cny {
                        let from =
                            &f[mine(2, z) * self.slab() + (i * ny + mine(1, y)) * nx..][..nx];
                        let out = &mut out[(i * cny + y) * cnx..][..cnx];
                        let whole = lid || y < child.lo[1] || y >= child.hi[1];
                        let spans = if whole {
                            [(0, cnx), (0, 0)]
                        } else {
                            [(0, child.lo[0]), (child.hi[0], cnx)]
                        };
                        for (a, b) in spans {
                            for x in a..b {
                                out[x] = from[mine(0, x)];
                            }
                        }
                    }
                }
            });
    }

    /// Take back what left the finer grid. Two of its steps after `hand_down`
    /// the border cells hold the populations that crossed out of it. Their
    /// average over the eight border cells lying in one cell of this grid is
    /// what that cell receives, so it is put where the cell will look for it:
    /// in the neighbour the population would have come from, which is a cell
    /// the finer grid has taken over and holds nothing else.
    fn hand_up(&self, [a, b]: [[usize; 3]; 2], child: &Level, fine: &[f32], f: &mut [f32]) {
        let [nx, ny, _] = self.n;
        let [cnx, cny, _] = child.n;
        let (cslab, cplane) = (child.slab(), cnx * cny);
        // The average of the eight fine cells from `at` on, less those in the
        // body.
        let average = |at: usize, plane: usize| -> f32 {
            let first = at + plane * cplane;
            let eight = [
                0,
                1,
                cnx,
                cnx + 1,
                cslab,
                cslab + 1,
                cslab + cnx,
                cslab + cnx + 1,
            ];
            if child.cut.is_some() {
                let (z, j) = (at / cslab, at % cslab);
                let cell = |o: usize| (z + o / cslab) * cplane + j + o % cslab;
                let (mut sum, mut n) = (0.0, 0.0f32);
                for o in eight {
                    if !child.solid[cell(o)] {
                        sum += fine[first + o];
                        n += 1.0;
                    }
                }
                return sum / n.max(1.0);
            }
            let mut sum = fine[first];
            for o in &eight[1..] {
                sum += fine[first + o];
            }
            sum / 8.0
        };
        f.par_chunks_mut(self.slab())
            .enumerate()
            .for_each(|(z, slab)| {
                if z < a[2] || z >= b[2] {
                    return;
                }
                let lid = (z == a[2] && !child.ground) || z == b[2] - 1;
                for y in a[1]..b[1] {
                    // Only cells on the outside of the hole have such neighbours.
                    let whole = lid || y == a[1] || y == b[1] - 1;
                    let spans = if whole {
                        [(a[0], b[0]), (0, 0)]
                    } else {
                        [(a[0], a[0] + 1), (b[0] - 1, b[0])]
                    };
                    for (from, to) in spans {
                        for x in from..to {
                            let cell = [x, y, z];
                            // The velocity there, for the cells beside it to
                            // take their gradients from.
                            let first: [usize; 3] =
                                std::array::from_fn(|k| child.lo[k] + 2 * (cell[k] - a[k]));
                            for i in VEL..VEL + 3 {
                                let at = first[2] * cslab + first[1] * cnx + first[0];
                                slab[(i * ny + y) * nx + x] = average(at, i);
                            }
                            for i in 1..Q {
                                let mut to: [i64; 3] =
                                    std::array::from_fn(|k| cell[k] as i64 + C[i][k] as i64);
                                let mut as_it_is = i;
                                if self.ground && to[2] < 1 {
                                    // Going out and down it meets the floor.
                                    // A floor that sends it straight back
                                    // keeps it on the finer grid. A slippery
                                    // one sends it on upwards into the cell
                                    // beside this one, which will look for it
                                    // here as if it were still coming down.
                                    if !self.slippery {
                                        continue;
                                    }
                                    to[2] = 1;
                                    as_it_is =
                                        C.iter().position(|d| *d == [C[i][0], C[i][1], 1]).unwrap();
                                }
                                let covered =
                                    (0..3).all(|k| to[k] >= a[k] as i64 && to[k] < b[k] as i64);
                                if covered {
                                    continue;
                                }
                                let first: [usize; 3] = std::array::from_fn(|k| {
                                    (child.lo[k] as i64 + 2 * (to[k] - a[k] as i64)) as usize
                                });
                                let at = first[2] * cslab + first[1] * cnx + first[0];
                                slab[(i * ny + y) * nx + x] = average(at, as_it_is);
                            }
                        }
                    }
                }
            });
    }
}

/// The grids, coarsest first, and what flows in them.
struct Nest {
    /// The chain up to the trunk, then the patches, each after the grid it
    /// lies in.
    levels: Vec<Level>,
    /// The last grid of the chain.
    trunk: usize,
    now: Vec<Vec<f32>>,
    old: Vec<Vec<f32>>,
    /// The turning parts of each grid.
    swings: Vec<Option<spin::Swing>>,
    /// Force on the body summed over the finest grid's steps.
    force: [f64; 9],
    /// A point all grids' cell faces pass through, in tunnel axes and mm.
    datum: [f64; 3],
    /// The part that must be shown and the part worth showing if cells
    /// allow, in tunnel axes and mm.
    view: [[[f64; 3]; 2]; 2],
}

impl Nest {
    /// Move grid `l` one of its steps on, and every finer grid with it: two
    /// steps of the next for each of this one. The finer grid goes first, so
    /// that what leaves it during those two steps is there for this one.
    fn advance(&mut self, l: usize) {
        let kids = self.levels[l].kids.len();
        for k in 0..kids {
            let kid = self.levels[l].kids[k];
            let mut fine = std::mem::take(&mut self.now[kid]);
            self.levels[l].hand_down(&self.now[l], &self.levels[kid], &mut fine);
            self.now[kid] = fine;
            self.advance(kid);
            self.advance(kid);
        }
        for k in 0..kids {
            let (kid, hole) = (self.levels[l].kids[k], self.levels[l].holes[k]);
            let mut coarse = std::mem::take(&mut self.now[l]);
            self.levels[l].hand_up(hole, &self.levels[kid], &self.now[kid], &mut coarse);
            self.now[l] = coarse;
        }
        let mut swing = self.swings[l].take();
        if let Some(s) = &mut swing {
            s.advance(&mut self.levels[l], &mut self.now[l]);
        }
        let force = self.levels[l].step(&self.now[l], &mut self.old[l], swing.as_ref());
        self.swings[l] = swing;
        std::mem::swap(&mut self.now[l], &mut self.old[l]);
        if l >= self.trunk {
            // In the trunk's units, where a cell is `ratio` of the size and
            // a step `ratio` of the time.
            let r = self.levels[l].ratio;
            for k in 0..9 {
                self.force[k] += force[k] * r * r * r * if (3..6).contains(&k) { r } else { 1.0 };
            }
        }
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
                // A grid knows the flow up to the outer faces of its own cells.
                inside &= l == 0
                    || (g[t] > lv.lo[t] as f64 - 0.5 - 1e-6 && g[t] < lv.hi[t] as f64 - 0.5 + 1e-6);
                let (first, last) = if l == 0 {
                    (lv.ground as usize * (t == 2) as usize, lv.n[t] - 1)
                } else {
                    (lv.lo[t], lv.hi[t] - 1)
                };
                g[t] = g[t].clamp(first as f64, last as f64);
            }
            if !inside {
                continue;
            }
            let base = [0, 1, 2].map(|t| (g[t] as usize).min(lv.n[t] - 2));
            let (mut sum, mut fluid, mut known) = ([0.0f32; 4], 0.0f32, 0.0f32);
            for corner in 0..8 {
                let mut w = 1.0;
                let mut i = [0; 3];
                for t in 0..3 {
                    let up = corner >> t & 1;
                    let frac = (g[t] - base[t] as f64) as f32;
                    i[t] = base[t] + up;
                    w *= if up == 1 { frac } else { 1.0 - frac };
                }
                // Cells a finer grid has taken over say nothing.
                if w <= 1e-4 || lv.in_hole(i[0], i[1], i[2]) {
                    continue;
                }
                known += w;
                let i = (i[2] * lv.n[1] + i[1]) * lv.n[0] + i[0];
                if !lv.is_solid(i) {
                    let v = get(l, i);
                    fluid += w;
                    for k in 0..4 {
                        sum[k] += w * v[k];
                    }
                }
            }
            if known <= 1e-3 {
                continue;
            }
            return (fluid >= 0.5 * known).then(|| sum.map(|v| v / fluid));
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
        let last = &self.levels[self.trunk];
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
/// to each side (and above and below), and behind. The first two are thin
/// shells that only sharpen the surface; the third holds the near wake.
const ROOM: [[f64; 3]; 6] = [
    [0.08, 0.08, 0.25],
    [0.15, 0.15, 0.4],
    [0.35, 0.6, 1.2],
    [1.0, 1.2, 3.0],
    [2.5, 2.5, 7.0],
    [5.5, 5.5, 13.0],
];
/// How many of the first of these may be left out.
const TIGHT: usize = 2;
/// The same with one shell more, the thinnest there can be, for turning
/// parts: a disc needs many cells across and few along.
const SPIN_ROOM: [[f64; 3]; 7] = [
    [0.02, 0.02, 0.04],
    ROOM[0],
    ROOM[1],
    ROOM[2],
    ROOM[3],
    ROOM[4],
    ROOM[5],
];
/// A body this many times as long as its silhouette is thick is slender.
const SLENDER: f64 = 2.5;
/// Cells a slender body needs across its thickness. A wing 15 mm thick gave
/// 76% of its lift with 7 cells, 96% with 15 and 99% with 21.
const ENOUGH: f64 = 12.0;

/// The wall model works where a smooth layer at the tail is thinner than this
/// many cells, which is where the laws' friction takes over in full. Above it
/// the cells begin to hold the layer themselves: a box at Reynolds number
/// 1300, whose layer is 2.2 cells, had 0.61 with the model and 1.01 without,
/// where three times the cells gave 0.90.
const THIN: f64 = 2.0;

/// How far off the drag and lift of a body like this one came out in tests
/// against experiments (`tests/cfd_validation.rs`). `narrow` is the Reynolds
/// number on the body's smaller width across the wind, `walled` whether the
/// wall model was at work.
fn trust(slender: bool, ground: bool, reynolds: f64, narrow: f64, walled: bool) -> &'static str {
    if reynolds < 500.0 {
        "How far to trust this: at Reynolds numbers this low, drag came out within about 5% of experiments on a sphere."
    } else if slender && ground && !walled {
        "How far to trust this: on car shapes near the road, drag came out 60 to 75% higher than experiments, and downforce within about 20%. Use it to compare shapes with care, not as the real figure."
    } else if slender && ground {
        "How far to trust this: on car shapes near the road, drag came out 10 to 35% higher than experiments, because the pressure behind the body is too low, and downforce within about 13%. Use it to compare shapes, not as the real figure."
    } else if slender {
        "How far to trust this: on a wing 22% thick, lift came out within about 12% of experiments and drag within about 20%. On thin wings lift came out most often 15 to 20% above the reference at an angle, and drag within 20% at 8 degrees but up to 0.012 (on the planform area) too low at small angles."
    } else if narrow > 250_000.0 && !walled {
        "How far to trust this: on sharp-edged blunt bodies drag came out within about 15% of experiments, but on a round body this fast it was about four times too high, because the real air clings on further round the back."
    } else if narrow > 400_000.0 {
        "How far to trust this: on sharp-edged blunt bodies drag came out within about 15% of experiments. On a sphere this fast it came out near the low end of what experiments give, 0.08 to 0.2."
    } else if narrow > 250_000.0 {
        "How far to trust this: on sharp-edged blunt bodies drag came out within about 15% of experiments. At this Reynolds number a round body's drag falls suddenly, and here it falls too late: on a sphere it was 80% too high."
    } else {
        "How far to trust this: on blunt bodies like a cube, a plate, a short cylinder or a sphere, drag came out within 15 to 20% of experiments."
    }
}

/// The border around the cells a grid works out itself: how many cells before
/// and after them along each axis. One given cell on the outermost grid, two
/// filled by the grid around it on the others, one under the floor.
fn rim(outer: bool, ground: bool) -> [[usize; 2]; 3] {
    let side = if outer { 1 } else { 2 };
    let under = if ground { 1 } else { side };
    [[side, side], [side, side], [under, side]]
}

/// Where each grid goes: its first and one past its last cell, counted in its
/// own cells from the datum. Coarsest first.
fn layout(
    lo: [f64; 3],
    hi: [f64; 3],
    length: f64,
    h: f64,
    datum: [f64; 3],
    ground: bool,
    rooms: &[[f64; 3]],
) -> Vec<[[i64; 3]; 2]> {
    let mut boxes: Vec<[[i64; 3]; 2]> = Vec::new();
    for (level, room) in rooms.iter().enumerate() {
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
        Shape::of(&[mesh], fr, cells)
    }

    fn of(meshes: &[&Mesh], fr: Frame, cells: u32) -> Result<Shape, String> {
        if meshes.iter().all(|m| m.tris.is_empty()) {
            return Err("There is no solid to put in the wind tunnel.".into());
        }
        if meshes
            .iter()
            .flat_map(|m| m.verts.iter().flatten())
            .any(|v| !v.is_finite())
        {
            return Err("The model has corners that are not proper numbers.".into());
        }
        let tris: Vec<[[f64; 3]; 3]> = meshes
            .iter()
            .flat_map(|m| (0..m.tris.len()).map(move |t| m.corners(t)))
            .map(|t| {
                t.map(|p| {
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
/// and a plain 32 for a blunt one, whose drag hardly changes with more.
/// Unknown directions and bad meshes give the plain default.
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

/// How many times as long a run takes for the finer cells it lays in narrow
/// passages: 1 without any, up to 8. For telling a person before they wait;
/// it lays out the grids as the run does, but runs nothing.
pub fn gap_work(mesh: &Mesh, s: &Settings) -> Result<f64, String> {
    let fr = Frame::new(&s.direction).ok_or("unknown wind direction")?;
    let ground = s.ground && fr.axis[0] != 2;
    let Shape {
        tris, lo, hi, size, ..
    } = Shape::new(mesh, fr, s.cells)?;
    let length = size[0].max((size[1] * size[2]).sqrt());
    let mut h = size.iter().copied().fold(0.0, f64::max) / s.cells.clamp(8, 2000) as f64;
    let mut datum = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
    let road = if lo[2] > 0.0 { 0.0 } else { lo[2] };
    if ground {
        datum[2] = road;
    }
    let count = |b: &[[i64; 3]; 2]| (0..3).map(|k| (b[1][k] - b[0][k]) as f64).product::<f64>();
    let all = |b: &Vec<[[i64; 3]; 2]>| b.iter().map(count).sum::<f64>();
    let mut tight = 0;
    let mut boxes = layout(lo, hi, length, h, datum, ground, &ROOM[TIGHT..]);
    while all(&boxes) > MAX_CELLS as f64 {
        if tight < TIGHT {
            tight += 1;
        } else {
            h *= (all(&boxes) / MAX_CELLS as f64).cbrt().max(1.002);
        }
        boxes = layout(lo, hi, length, h, datum, ground, &ROOM[TIGHT - tight..]);
    }
    let (wants, _) = gaps::passages(&tris, lo, hi, h, ground.then_some(road));
    // A grid of cells twice as large takes half as many steps.
    let work: f64 = (boxes.iter().rev().enumerate())
        .map(|(up, b)| count(b) / (1u64 << up) as f64)
        .sum();
    let around = gaps::Trunk {
        h,
        datum,
        own: *boxes.last().ok_or("there is no grid")?,
        ground,
        work,
        keep_off: Vec::new(),
    };
    let more: f64 = gaps::plan(&around, wants)
        .0
        .iter()
        .map(|(_, b)| gaps::cost(b).1)
        .sum();
    Ok(1.0 + more / work)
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
    run_with(mesh, s, &Options::default(), cancel, progress)
}

/// `run`, with a chosen reference area, reference length, point to take
/// moments about, or way of working out friction.
pub fn run_with(
    mesh: &Mesh,
    s: &Settings,
    o: &Options,
    cancel: &AtomicBool,
    progress: &Progress,
) -> Result<(Report, Field), String> {
    // On the graphics chip if it can be, else and if that fails on the CPU.
    let why = match gpu::attempt(o, |chip| {
        tunnel(Some(mesh), &[], s, o, Some(chip), cancel, progress)
    })? {
        gpu::Attempt::Done(result) => return result,
        gpu::Attempt::Left(why) => why,
    };
    let (mut report, field) = tunnel(Some(mesh), &[], s, o, None, cancel, progress)?;
    if let Some(why) = why {
        report.notes.push(format!(
            "Worked out on the CPU, not the graphics chip: {why}."
        ));
    }
    Ok((report, field))
}

/// The wind tunnel itself, for a body that stands still, parts that turn, or
/// both: on the graphics chip when one is given, else on the CPU.
fn tunnel(
    still: Option<&Mesh>,
    spinners: &[(Mesh, Spinner)],
    s: &Settings,
    o: &Options,
    chip: Option<&gpu::Lease>,
    cancel: &AtomicBool,
    progress: &Progress,
) -> Result<(Report, Field), String> {
    let clock = Instant::now();
    let mut notes = Vec::new();
    let most_cells = chip.map_or(MAX_CELLS, |c| c.most_cells);
    let fr = Frame::new(&s.direction).ok_or_else(|| {
        format!(
            "Unknown wind direction \"{}\". Use +x, -x, +y, -y, +z or -z.",
            s.direction
        )
    })?;
    let (density, viscosity, sound) = match s.fluid.as_str() {
        "air" => (1.204, 1.516e-5, 340.3),
        "water" => (998.2, 1.004e-6, 1481.0),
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
    if !matches!(o.friction.as_str(), "" | "model" | "grid") {
        return Err(format!(
            "Unknown way of working out friction \"{}\". Use model or grid, or leave it out.",
            o.friction
        ));
    }
    for (name, v) in [
        ("reference area", o.ref_area_mm2),
        ("reference length", o.ref_length_mm),
        ("transition Reynolds number", o.transition_reynolds),
    ] {
        if v.is_some_and(|v| !(v.is_finite() && v > 0.0)) {
            return Err(format!("The {name} must be above zero."));
        }
    }
    if o.moment_about_mm
        .is_some_and(|p| p.iter().any(|v| !v.is_finite()))
    {
        return Err("The point to take moments about is not made of proper numbers.".into());
    }
    let mach = s.speed / sound;

    let parts = spinners
        .iter()
        .map(|(m, p)| spin::Part::new(m, p, fr))
        .collect::<Result<Vec<_>, _>>()?;
    let turning = !parts.is_empty();
    // Without a still body the area is what the wind sees of the parts.
    let seen: Vec<&Mesh> = match still {
        Some(m) => vec![m],
        None => spinners.iter().map(|(m, _)| m).collect(),
    };
    let Shape {
        mut tris,
        mut lo,
        mut hi,
        mut size,
        frontal,
    } = Shape::of(&seen, fr, s.cells)?;
    if still.is_none() {
        tris.clear();
    }
    let still_size = size;
    for b in parts.iter().map(|p| p.swept()) {
        for k in 0..3 {
            lo[k] = lo[k].min(b[0][k]);
            hi[k] = hi[k].max(b[1][k]);
            size[k] = hi[k] - lo[k];
        }
    }
    let tris = tris;
    let nothing = Mesh::default();
    let mesh = still.unwrap_or(&nothing);
    // How many times faster than the wind the fastest blade tip goes.
    let rush = parts
        .iter()
        .map(|p| p.tip_speed(s.speed) / s.speed)
        .fold(1.0, f64::max);
    let longest = size[0].max(size[1]).max(size[2]);
    // The length along the wind, or for blunt plates and tall posts the
    // typical width of what the wind sees, whichever is larger.
    let length = size[0].max((size[1] * size[2]).sqrt());

    // The grids, coarsened until they fit. Cell faces pass through the middle
    // of the body, so a symmetric body stays symmetric, and through the floor.
    let mut datum = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
    // The road is at height 0, where the model says it is, so a floor built at
    // its ride height keeps the air under it. A body reaching below 0 stands
    // on the road at its lowest point instead.
    let road = if lo[2] > 0.0 { 0.0 } else { lo[2] };
    if ground {
        datum[2] = road;
        if lo[2] - road > 0.05 {
            notes.push(format!(
                "The road is at height 0, {:.0} mm under the lowest point of the model.",
                lo[2] - road
            ));
        }
    }
    let cells = s.cells.clamp(8, 2000) as f64;
    let mut h = longest / cells;
    let count = |b: &Vec<[[i64; 3]; 2]>| -> f64 {
        b.iter()
            .enumerate()
            .map(|(l, b)| {
                let rim = rim(l == 0, ground);
                (0..3)
                    .map(|k| (b[1][k] - b[0][k]) as f64 + (rim[k][0] + rim[k][1]) as f64)
                    .product::<f64>()
            })
            .sum()
    };
    // Too many cells: first keep the finest cells to a thin shell around the
    // body, then to a thinner one, then make all cells larger.
    let thickness = frontal / still_size[1].max(still_size[2]);
    let slender = still.is_some() && still_size[0] >= SLENDER * thickness;
    // Parts too small for the body's cells get finer ones of their own.
    let own_cells = |p: &spin::Part, h: f64| {
        let wanted = (0.75 * cells).min(110.0);
        (wanted * h / (2.0 * p.radius)).log2().ceil().max(0.0) as usize
    };
    let alone = turning && parts.iter().any(|p| own_cells(p, h) == 0);
    let (rooms, most): (&[[f64; 3]], usize) = if alone {
        (&SPIN_ROOM, TIGHT + 1)
    } else {
        (&ROOM, TIGHT)
    };
    let mut tight = if alone { 2 } else { 0 };
    let mut boxes = layout(lo, hi, length, h, datum, ground, &rooms[most - tight..]);
    // The graphics chip has room for more, but takes the shells the CPU would:
    // the same question gets the same grid on both, and the room goes into
    // smaller cells. How far out the fine cells reach changes a wing's lift.
    let shells = |tight, count| tight < most && count > MAX_CELLS as f64;
    while shells(tight, count(&boxes)) || count(&boxes) > most_cells as f64 {
        if tight < most {
            tight += 1;
        } else {
            h *= (count(&boxes) / most_cells as f64).cbrt().max(1.002);
        }
        boxes = layout(lo, hi, length, h, datum, ground, &rooms[most - tight..]);
    }
    if h > longest / cells * 1.001 {
        notes.push(format!(
            "The grid was coarsened from {cells:.0} to {:.0} cells along the longest side to stay under {} million cells.",
            longest / h,
            most_cells / 1_000_000
        ));
    }
    let depth = boxes.len();
    let inner = rim(false, ground);
    let own = boxes[depth - 1];
    let n = [0, 1, 2].map(|k| (own[1][k] - own[0][k]) as usize + inner[k][0] + inner[k][1]);
    let [nx, ny, nz] = n;
    let origin = [0, 1, 2].map(|k| datum[k] + (own[0][k] as f64 - inner[k][0] as f64 + 0.5) * h);
    let (first, end) = (
        [0, 1, 2].map(|k| inner[k][0]),
        [0, 1, 2].map(|k| n[k] - inner[k][1]),
    );

    // Fill the body: a cell is solid where a ray has entered more than left.
    let place = body::Place {
        n,
        h,
        origin,
        first,
        end,
        ground,
        slippery: false,
    };
    let (solid, leaks) = body::fill(&tris, &place);
    let filled = solid.iter().filter(|s| **s).count();
    if filled == 0 && still.is_some() {
        return Err("The body is thinner than one grid cell. Use more cells.".into());
    }
    if leaks > 0 {
        notes
            .push("The mesh is not closed everywhere, so parts of the body may be missing.".into());
    }
    let ratio = if still.is_some() {
        filled as f64 * h.powi(3) / (mesh.volume().abs()).max(1e-30)
    } else {
        1.0
    };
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
    let brisk = LATTICE_SPEED.min(spin::TIP_SPEED / rush);
    let mut speed = brisk;
    let mut nu = speed * across / reynolds;
    if nu > MAX_VISCOSITY {
        // Slow, sticky flow: lower the lattice speed first.
        speed = (MAX_VISCOSITY * reynolds / across).max(brisk / 8.0);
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
    let ref_area = o.ref_area_mm2.unwrap_or(frontal);
    let ref_length = o.ref_length_mm.unwrap_or(length);
    notes.push(if o.ref_area_mm2.is_some() {
        format!(
            "Reynolds number and time use a body length of {length:.1} mm; the coefficients use the chosen reference area, {ref_area:.0} mm2 (the frontal area is {frontal:.0} mm2)."
        )
    } else {
        format!(
            "Reynolds number and time use a body length of {length:.1} mm; both coefficients use the frontal area, {frontal:.0} mm2."
        )
    });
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
    let turbulent = simulated * rush >= 500.0;
    // The wall model is for boundary layers thinner than a few cells.
    let layer = 5.0 * across / reynolds.sqrt();
    let thin = match o.wall.as_str() {
        "" | "auto" | "model" => turbulent && layer < THIN,
        "slip" => turbulent,
        "off" => false,
        w => {
            return Err(format!(
                "Unknown wall \"{w}\". Use auto, model, slip or off, or leave it out."
            ));
        }
    };
    // Asked for by name the chip runs without it; else accuracy comes first.
    if let Some(c) = chip
        && thin
        && !turning
        && o.device != "gpu"
    {
        return Err(c.decline("it does not have the model of the air next to the surface yet"));
    }
    let slippery = ground && turbulent;
    let les = if turbulent {
        (18.0 * 2f64.sqrt() * SMAGORINSKY * SMAGORINSKY) as f32
    } else {
        0.0
    };

    let mut embedded = body::embed(&tris, &body::Place { slippery, ..place }, solid);

    // The grids.
    let mut levels = Vec::with_capacity(depth);
    for (l, b) in boxes.iter().enumerate() {
        let scale = (1u64 << (depth - 1 - l)) as f64;
        let rim_l = rim(l == 0, ground);
        let n = [0, 1, 2].map(|k| (b[1][k] - b[0][k]) as usize + rim_l[k][0] + rim_l[k][1]);
        let origin =
            [0, 1, 2].map(|k| datum[k] + (b[0][k] as f64 - rim_l[k][0] as f64 + 0.5) * h * scale);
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
        levels.push(Level {
            n,
            h: h * scale,
            origin,
            lo: [0, 1, 2].map(|k| rim_l[k][0]),
            hi: [0, 1, 2].map(|k| n[k] - rim_l[k][1]),
            at: if l == 0 {
                [0; 3]
            } else {
                let around = rim(l == 1, ground);
                [0, 1, 2].map(|k| (b[0][k] / 2 - boxes[l - 1][0][k]) as usize + around[k][0])
            },
            kids: if finest { Vec::new() } else { vec![l + 1] },
            ratio: scale,
            cut: None,
            holes: boxes
                .get(l + 1)
                .into_iter()
                .map(|finer| {
                    let from =
                        [0, 1, 2].map(|k| (finer[0][k] / 2 - b[0][k]) as usize + rim_l[k][0]);
                    [
                        from,
                        [0, 1, 2].map(|k| from[k] + ((finer[1][k] - finer[0][k]) / 2) as usize),
                    ]
                })
                .collect(),
            solid: if finest {
                std::mem::take(&mut embedded.solid)
            } else {
                Vec::new()
            },
            links: if finest {
                std::mem::take(&mut embedded.links)
            } else {
                vec![Vec::new(); n[2]]
            },
            rows: if finest {
                std::mem::take(&mut embedded.rows)
            } else {
                empty(n[1] + 1)
            },
            runs: if finest {
                std::mem::take(&mut embedded.runs)
            } else {
                vec![Vec::new(); n[2]]
            },
            ground,
            slippery,
            outer: l == 0,
            pivot: [0, 1, 2].map(|k| ((lo[k] + hi[k]) / 2.0 - origin[k]) / (h * scale)),
            speed: speed as f32,
            tau,
            les,
            wall: None,
        });
    }
    // Finer cells where the air has to pass through a few cells' width.
    let trunk = depth - 1;
    let (mut wants, under) = gaps::passages(&tris, lo, hi, h, ground.then_some(road));
    let sought = !wants.is_empty();
    let mut keep_off = Vec::new();
    for p in &parts {
        let b = p.swept();
        match own_cells(p, h).min(gaps::DEEPEST) {
            0 => keep_off.push(b),
            halvings => {
                let room = 6.0 * h / (1u64 << halvings) as f64;
                wants.push(gaps::Want {
                    boxes: vec![[b[0].map(|v| v - room), b[1].map(|v| v + room)]; halvings],
                    must: true,
                });
            }
        }
    }
    let around = gaps::Trunk {
        h,
        datum,
        own,
        ground,
        work: levels
            .iter()
            .map(|l| l.cells() as f64 / l.ratio)
            .sum::<f64>(),
        keep_off,
    };
    let (patches, short) = gaps::plan(&around, wants);
    let finest = gaps::lay(&mut levels, trunk, &around, &patches, &tris, nu);
    // Each turning part goes on the finest grid that holds all it sweeps.
    let units = spin::Units {
        cell: h * 1e-3,
        step: speed * h * 1e-3 / s.speed,
        density,
    };
    let stream = spin::Air {
        wind: s.speed,
        density,
        viscosity,
        sound,
        transition: o.transition_reynolds.unwrap_or(surface::TRANSITION),
    };
    let friction_on = |r: &spin::Rotor, p: &spin::Part, omega: f64, cell: f64| {
        let mut f = spin::friction(r, p, omega, stream, cell);
        match o.friction.as_str() {
            "model" => f.share = 1.0,
            "grid" => f.share = 0.0,
            _ => {}
        }
        f
    };
    let mut homes: Vec<Vec<spin::Rotor>> = levels.iter().map(|_| Vec::new()).collect();
    for (i, p) in parts.iter().enumerate() {
        let b = p.swept();
        let home = finest
            .iter()
            .copied()
            .chain([trunk])
            .find(|l| {
                let lv = &levels[*l];
                (0..3).all(|k| {
                    let floor = lv.ground && k == 2;
                    b[0][k]
                        > lv.origin[k] + (lv.lo[k] as f64 + if floor { -0.5 } else { 2.0 }) * lv.h
                        && b[1][k] < lv.origin[k] + (lv.hi[k] as f64 - 3.0) * lv.h
                })
            })
            .ok_or_else(|| {
                format!(
                    "{} reaches through the floor or out of the tunnel's fine cells.",
                    p.spinner.name
                )
            })?;
        let lv = &levels[home];
        let place = body::Place {
            n: lv.n,
            h: lv.h,
            origin: lv.origin,
            first: lv.lo,
            end: lv.hi,
            ground: lv.ground,
            slippery: lv.slippery,
        };
        homes[home].push(spin::Rotor::new(
            i,
            p,
            &place,
            p.omega * units.step * lv.ratio,
            p.spinner
                .inertia_kg_m2
                .map(|v| v / (density * (units.cell * lv.ratio).powi(5))),
        ));
    }
    let swings: Vec<Option<spin::Swing>> = homes
        .into_iter()
        .enumerate()
        .map(|(l, r)| (!r.is_empty()).then(|| spin::Swing::new(r, &mut levels[l])))
        .collect();
    if sought {
        let laid: Vec<String> = patches
            .iter()
            .map(|(w, b)| {
                let (cell, b) = (h / (1u64 << w.halvings()) as f64, b.last().unwrap());
                let size: [f64; 3] = std::array::from_fn(|m| {
                    let k = fr.axis.iter().position(|a| *a == m).unwrap();
                    (b[1][k] - b[0][k]) as f64 * cell
                });
                format!(
                    "{cell:.3} mm over {:.0} x {:.0} x {:.0} mm",
                    size[0], size[1], size[2]
                )
            })
            .collect();
        if !laid.is_empty() {
            notes.push(format!(
                "Narrow passages have finer cells of their own: {}.",
                laid.join("; ")
            ));
        }
        if short {
            notes.push("Some narrow passages got fewer cells than they need, to keep to the budget of cells and time.".into());
        }
    }
    // The passage between the floor and the body: a few cells cannot carry
    // the air a real gap does, so it backs up and lifts the body.
    let mut passage: Option<usize> = None;
    if !under.is_empty() {
        let (mut narrow, mut least) = (0usize, usize::MAX);
        for c in &under {
            // The finest grid that holds the whole height of it.
            let halved = patches
                .iter()
                .flat_map(|(_, b)| b.iter().enumerate())
                .filter(|(i, b)| {
                    let cell = h / (2u64 << i) as f64;
                    b[0][2] == 0
                        && c.gap <= b[1][2] as f64 * cell
                        && (0..2).all(|k| {
                            let at = (c.at[k] - datum[k]) / cell;
                            at >= b[0][k] as f64 && at < b[1][k] as f64
                        })
                })
                .map(|(i, _)| i + 1)
                .max()
                .unwrap_or(0);
            let cells = (c.gap / h * (1u64 << halved) as f64).round() as usize;
            if c.gap > 0.05 * h && cells < 4 {
                narrow += 1;
                least = least.min(cells);
            }
        }
        if narrow * 10 > under.len() * 3 {
            passage = Some(least);
            notes.push(format!(
                "The gap between the floor and the body is only {least} to 3 cells high under {:.0}% of it. That few cannot carry the air a real gap does: it backs up, and the lift comes out too high (downforce too low). Use more cells: a gap needs 4 at least, better 8.",
                100.0 * narrow as f64 / under.len() as f64
            ));
        }
    }
    let total: usize = levels.iter().map(|l| l.cells()).sum();
    notes.push(format!(
        "{depth} grids inside each other, with cells of {} mm, {:.1} million cells in all{}. The tunnel is {:.0} mm long, {:.0} wide and {:.0} high.",
        levels[..depth].iter().rev().map(|l| format!("{:.3}", l.h).trim_end_matches('0').trim_end_matches('.').to_string()).collect::<Vec<_>>().join(", "),
        total as f64 / 1e6,
        if patches.is_empty() { "" } else { " with the patches" },
        levels[0].h * (levels[0].hi[0] - levels[0].lo[0]) as f64,
        levels[0].h * (levels[0].hi[1] - levels[0].lo[1]) as f64,
        levels[0].h * (levels[0].hi[2] - levels[0].lo[2]) as f64,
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
            v[0][2] = road;
        }
    }
    if let Some(c) = chip
        && levels.len() > depth
    {
        return Err(c.decline("it cannot do the finer cells in narrow passages yet"));
    }
    // Turning parts were never tested with the wall model.
    // The body's mean thickness, at any angle to the wind: twice its volume
    // over its surface.
    let (volume, surface) = tris.iter().fold((0.0, 0.0), |(v, s), [a, b, c]| {
        let less = |p: &[f64; 3]| [0, 1, 2].map(|k| p[k] - a[k]);
        let (p, q) = (less(b), less(c));
        let n = [
            p[1] * q[2] - p[2] * q[1],
            p[2] * q[0] - p[0] * q[2],
            p[0] * q[1] - p[1] * q[0],
        ];
        let through = a[0] * n[0] + a[1] * n[1] + a[2] * n[2];
        let size = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        (v + through / 6.0, s + size / 2.0)
    });
    let sheet = 2.0 * volume.abs() / surface < wallmodel::OUT as f64 * h;
    let walled = thin && !turning && !sheet && chip.is_none();
    if still.is_some() {
        let across_wind = still_size[1].min(still_size[2]) / length;
        let narrow = simulated * across_wind;
        notes.push(trust(slender, ground, simulated, narrow, walled).into());
    }
    if thin && !walled {
        notes.push(format!(
            "The model of the air next to the surface was left out: {}. Drag of smooth, rounded shapes comes out higher for it.",
            if turning {
                "it does not work with turning parts yet"
            } else if sheet {
                "the body is too thin in cells for it"
            } else {
                "the graphics chip does not have it yet"
            }
        ));
    }
    let mut run = chip.map(|c| c.start(&levels)).transpose()?;
    // On the chip the populations are there and not here.
    let now: Vec<Vec<f32>> = match run {
        Some(_) => vec![Vec::new(); depth],
        None => levels.iter().map(|l| l.start()).collect(),
    };
    let mut nest = Nest {
        trunk,
        swings,
        old: now.clone(),
        now,
        levels,
        force: [0.0; 9],
        datum,
        view,
    };

    let mut wall = walled.then(|| {
        let skin = wallmodel::Skin::new(
            &mut nest.levels,
            trunk,
            &tris,
            speed * across / reynolds,
            o.transition_reynolds.unwrap_or(surface::TRANSITION),
            2.0 * across,
            slender,
        );
        if o.wall == "slip" {
            skin.frictionless(&mut nest.levels)
        } else {
            skin
        }
    });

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
    let mut pass = 6.0 * across / speed;
    // Blades that turn many times while the wind crosses need not wait for it.
    for p in parts
        .iter()
        .filter(|p| p.spinner.inertia_kg_m2.is_none() && p.omega != 0.0)
    {
        pass = pass.min(6.0 * std::f64::consts::TAU / (p.omega.abs() * units.step));
    }
    let rounds = ((s.passes * pass / per_round as f64).ceil() as usize).max(40);
    let per_length = speed / across;
    // Forces are averaged over short stretches, which also hides sound waves.
    let stretch = (rounds / 1000)
        .max(if turning {
            0
        } else {
            (0.05 / per_length / per_round as f64) as usize
        })
        .clamp(1, rounds / 10);
    let half = rounds / 2;
    // The wall model looks at the flow every twentieth of a body length.
    let look = ((0.05 / per_length / per_round as f64) as usize).max(1);
    let to_cd = 1.0 / (0.5 * speed * speed * area);
    let mut history: Vec<[f32; 2]> = Vec::new();
    let mut forces: Vec<[f32; 4]> = Vec::new();
    let mut samples: Vec<[f64; 9]> = Vec::new();
    let mut average: Vec<Vec<[f32; 4]>> = nest
        .levels
        .iter()
        .map(|l| vec![[0.0f32; 4]; if run.is_some() { 0 } else { l.cells() }])
        .collect();
    // Cells a blade covers now and then are averaged over the rest.
    let mut counted: Vec<Vec<u32>> = nest
        .levels
        .iter()
        .zip(&nest.swings)
        .map(|(l, s)| vec![0; if s.is_some() { l.cells() } else { 0 }])
        .collect();
    let mut spun: Vec<Vec<spin::Sample>> = parts.iter().map(|_| Vec::new()).collect();
    let mut averaged = 0;
    let average_every = ((rounds - half) / 64).max(1);
    let mut told = Instant::now();
    let mut shown = Instant::now();
    let first = match &mut run {
        Some(run) => run.preview(&nest, fr)?,
        None => nest.preview(fr),
    };
    progress(0.0, Some(first), &history);
    let timing = std::env::var("TESSEL_CFD_SPEED").is_ok();
    if timing {
        eprintln!("set up in {:.2} s", clock.elapsed().as_secs_f64());
    }
    for round in 1..=rounds {
        if cancel.load(Ordering::Relaxed) {
            return Err("The wind tunnel was stopped.".into());
        }
        let check = round.is_multiple_of((512 / per_round).max(1)) || round == rounds;
        if let Some(run) = &mut run {
            let read = check || round.is_multiple_of(stretch);
            run.round(&mut nest.force, read, cancel)?;
            if cancel.load(Ordering::Relaxed) {
                return Err("The wind tunnel was stopped.".into());
            }
        } else {
            nest.advance(0);
            if round.is_multiple_of(look)
                && let Some(wall) = &mut wall
            {
                wall.refresh(&mut nest.levels, &nest.now, 0.1);
            }
        }
        let lost = !nest.force.iter().all(|v| v.is_finite());
        if round.is_multiple_of(stretch) {
            let c = nest.force.map(|v| v / (stretch * per_round) as f64 * to_cd);
            nest.force = [0.0; 9];
            samples.push(c);
            // The turning parts' own figures, and their push on the wind.
            let mut push = c[0].clamp(0.0, 3.0);
            let at = (round as f64 - 0.5 * stretch as f64) * per_round as f64;
            for (l, swing) in nest.swings.iter_mut().enumerate() {
                let ratio = nest.levels[l].ratio;
                for r in swing.iter_mut().flat_map(|s| &mut s.rotors) {
                    let steps = (stretch * per_round) as f64 / ratio;
                    push += r.taken[0] / steps * ratio * ratio * to_cd;
                    spun[r.part].push(spin::sample(r, &parts[r.part], units, ratio, steps, at));
                }
            }
            if turning {
                push = push.clamp(-3.0, 3.0);
            }
            // The far field follows the drag, slowly.
            cda += 0.05 * (push * area / (wide * wide) - cda);
            let outer = &nest.levels[0];
            if let Some(run) = &mut run {
                run.far_field(ground, centre, volume, cda as f32)?;
            } else {
                outer.far_field(&mut nest.now[0], centre, volume, cda as f32);
                outer.far_field(&mut nest.old[0], centre, volume, cda as f32);
            }
            let middle = (round as f64 - 0.5 * stretch as f64) * per_round as f64;
            history.push([(middle * per_length) as f32, c[0] as f32]);
            forces.push([
                (middle * per_length) as f32,
                c[0] as f32,
                c[2] as f32,
                c[1] as f32,
            ]);
        }
        let absurd = check
            && match &mut run {
                Some(run) => run.fastest()? > ABSURD_SPEED,
                None => nest
                    .levels
                    .iter()
                    .zip(&nest.now)
                    .any(|(l, f)| l.fastest(f) > ABSURD_SPEED),
            };
        if lost || absurd {
            return Err(format!(
                "The simulation became unstable after {:.1} body lengths of wind: the speeds in it are no longer physical, so there is no result. Try more cells or a lower wind speed.",
                (round * per_round) as f64 * per_length
            ));
        }
        if round > half && (round - half).is_multiple_of(average_every) {
            if let Some(run) = &mut run {
                run.average()?;
            }
            for (l, sum) in average.iter_mut().enumerate() {
                let (lv, f) = (&nest.levels[l], &nest.now[l]);
                if !counted[l].is_empty() {
                    sum.par_iter_mut()
                        .zip(counted[l].par_iter_mut())
                        .enumerate()
                        .filter(|(i, _)| !lv.solid[*i])
                        .for_each(|(i, (o, n))| {
                            let v = lv.flow_at(f, i);
                            for k in 0..4 {
                                o[k] += v[k];
                            }
                            *n += 1;
                        });
                    continue;
                }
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
            let mut picture = None;
            if shown.elapsed().as_millis() > 700 {
                shown = Instant::now();
                picture = Some(match &mut run {
                    Some(run) => run.preview(&nest, fr)?,
                    None => nest.preview(fr),
                });
            }
            progress(round as f32 / rounds as f32, picture, &history);
        }
    }

    // From here on it is all on the CPU.
    if let Some(run) = run {
        average = run.sums()?;
    }
    if timing {
        eprintln!("stepped by {:.2} s", clock.elapsed().as_secs_f64());
    }
    // Statistics from where the start-up ends.
    let all = |k: usize| samples.iter().map(|c| c[k]).collect::<Vec<f64>>();
    let late = &samples[samples.len() / 2..];
    let size_of = [0, 1, 2]
        .map(|k| mean(&late.iter().map(|c| c[k]).collect::<Vec<f64>>()).powi(2))
        .iter()
        .sum::<f64>()
        .sqrt()
        .max(1e-9);
    let (from, found) = stats::settle(&all(0), size_of);
    let tail = &samples[from..];
    let column = |k: usize| tail.iter().map(|c| c[k]).collect::<Vec<f64>>();
    let drag = column(0);
    let lift = column(2);
    let halves = lift.split_at(lift.len() / 2);
    let lift_holds = (mean(halves.0) - mean(halves.1)).abs() <= 0.03 * size_of;
    let grid_force = [mean(&drag), mean(&column(1)), mean(&lift)];
    let spread = stats::spread(&drag);
    let settled = still.is_none() || s.passes >= 1.0 && found && lift_holds;
    if !settled {
        notes.push(
            "The drag had not settled by the end. Run more passes for a figure to rely on.".into(),
        );
    }
    let per_sample = (stretch * per_round) as f64 * per_length;
    let averaged_from = from as f64 * per_sample;
    let newtons = 0.5 * density * s.speed * s.speed * frontal * 1e-6;
    let k = 1.0 / averaged.max(1) as f32;
    let averaged_flow = |l: usize, i: usize| {
        let k = counted[l].get(i).map_or(k, |n| 1.0 / (*n).max(1) as f32);
        average[l][i].map(|v| v * k)
    };
    let flow_now = |l: usize, i: usize| nest.levels[l].flow_at(&nest.now[l], i);
    let get: &(dyn Fn(usize, usize) -> [f32; 4] + Sync) = if averaged > 0 {
        &averaged_flow
    } else {
        &flow_now
    };
    let field = nest.picture(fr, FIELD_CELLS, get);
    if field.cell as f64 > h * 1.5 {
        notes.push(format!(
            "The picture of the flow has cells of {:.2} mm, coarser than the {:.2} mm the body was computed with.",
            field.cell, h
        ));
    }
    let updates: f64 = nest
        .levels
        .iter()
        .map(|lv| (lv.cells() * rounds) as f64 * per_round as f64 / lv.ratio)
        .sum();
    let updates_per_second = updates / clock.elapsed().as_secs_f64() / 1e6;
    if timing {
        eprintln!("{updates_per_second:.0} million cell updates per second");
    }
    progress(1.0, None, &history);

    // The skin: pressure and friction where the mesh is. The distance the
    // air has run along the body to a point is taken from where the body
    // starts on the line through that point along the wind.
    let mirrored = (fr.axis == [1, 0, 2]) != fr.flip;
    let finest = &nest.levels[nest.trunk];
    let front: Vec<f32> = (0..ny * nz)
        .into_par_iter()
        .map(|row| {
            (0..nx)
                .find(|x| finest.solid[row * nx + x])
                .map_or(f32::INFINITY, |x| x as f32)
        })
        .collect();
    let run_at = |p: [f64; 3]| -> f64 {
        let (iy, iz) = (
            ((p[1] - origin[1]) / h).round() as i64,
            ((p[2] - origin[2]) / h).round() as i64,
        );
        let mut first = f32::INFINITY;
        for z in (iz - 1).max(0)..(iz + 2).min(nz as i64) {
            for y in (iy - 1).max(0)..(iy + 2).min(ny as i64) {
                first = first.min(front[z as usize * ny + y as usize]);
            }
        }
        if first.is_finite() {
            p[0] - (origin[0] + (first as f64 - 0.5) * h)
        } else {
            p[0] - lo[0]
        }
    };
    let transition = o.transition_reynolds.unwrap_or(surface::TRANSITION);
    let skin = surface::Skin {
        nest: &nest,
        get,
        h,
        speed,
        // The air's own viscosity, also where the grid could not follow it.
        viscosity: speed * across / reynolds,
        transition,
    };
    let outward = if mirrored { -1.0 } else { 1.0 };
    let sums = surface::sums(&skin, &tris, outward, &run_at);
    let points: Vec<[f64; 3]> = mesh
        .verts
        .iter()
        .map(|p| {
            [
                (p[fr.axis[0]] * fr.sign()) as f64,
                p[fr.axis[1]] as f64,
                p[fr.axis[2]] as f64,
            ]
        })
        .collect();
    let (mut cp_vertex, cf_vertex) = surface::corners(&skin, &points, &mesh.tris, outward, &run_at);
    let y_plus = sums.y_plus / sums.read.max(1e-30);
    if timing {
        eprintln!("skin read by {:.2} s", clock.elapsed().as_secs_f64());
    }

    // Pressure and friction. The grid's friction is that of its cells: where
    // a boundary layer is thinner than a few of them, the boundary layer
    // laws' friction takes its place.
    let pressure = [6, 7, 8].map(|k| mean(&column(k)));
    let friction_grid: [f64; 3] = std::array::from_fn(|k| grid_force[k] - pressure[k]);
    let friction_model = sums.friction.map(|f| f / frontal);
    // Thickness of a smooth boundary layer at the tail, in cells.
    let layer = 5.0 * across / reynolds.sqrt();
    let model = match o.friction.as_str() {
        "model" => 1.0,
        "grid" => 0.0,
        // A blunt body's friction is small either way, and what the cells
        // give there is the measure the blunt figures were checked with.
        _ if !slender => 0.0,
        _ => ((4.0 - layer) / 2.0).clamp(0.0, 1.0),
    };
    let sliding = wall.as_ref().map_or(0.0, |w| w.sliding(&nest.levels));
    let friction: [f64; 3] = std::array::from_fn(|k| {
        match o.friction.as_str() {
            // No laws where nothing rubs: what is left is the cells' error.
            _ if o.wall == "slip" && walled => friction_grid[k],
            // Where the wall slides it hands over next to no friction: there
            // it is the laws'. Where it holds the air it is the cells'.
            "" if walled => (1.0 - sliding) * friction_grid[k] + sliding * friction_model[k],
            _ => (1.0 - model) * friction_grid[k] + model * friction_model[k],
        }
    });
    // What the cells felt along a wall that slides is pressure on its steps
    // and edges. It stays in the drag.
    let mut pressure = pressure;
    if walled && o.wall != "slip" && o.friction.is_empty() {
        pressure[0] += sliding * friction_grid[0];
    }
    if o.wall == "slip" && walled {
        notes
            .push("There is no friction in this run: it is there to check the tunnel with.".into());
    } else if walled && o.friction.is_empty() {
        notes.push(format!(
            "A boundary layer here is about {layer:.1} cells thick at the tail, too thin for the cells to give its friction. Friction is worked out from the speed of the air along the skin by the flat-plate laws (smooth up to Reynolds number {transition:.0} on the distance run, turbulent beyond) and added to what the cells gave: drag coefficient {:.3} from the laws, {:.3} from the cells. The drag history shows what the cells gave.",
            sliding * friction_model[0] * frontal / ref_area,
            grid_force[0] * frontal / ref_area,
        ));
    } else if model > 0.0 {
        notes.push(format!(
            "A boundary layer here is about {layer:.1} cells thick at the tail, too thin for the cells to give its friction. Friction is worked out from the speed of the air along the skin by the flat-plate laws (smooth up to Reynolds number {transition:.0} on the distance run, turbulent beyond): drag coefficient {:.3} from friction, where the cells alone gave {:.3}. The drag history shows what the cells gave.",
            friction[0] * frontal / ref_area,
            friction_grid[0] * frontal / ref_area,
        ));
    }
    // Compressibility: the run is of air that cannot be squeezed. Up to
    // Mach 0.7 Prandtl and Glauert's rule scales the pressures to match.
    let squeeze = if (0.3..=0.7).contains(&mach) {
        1.0 / (1.0 - mach * mach).sqrt()
    } else {
        1.0
    };
    let mut withheld: Vec<String> = Vec::new();
    if squeeze > 1.0 {
        notes.push(format!(
            "At Mach {mach:.2} air is squeezed noticeably. Pressures, lift, the pressure part of drag and the moments are scaled up by {squeeze:.3} (the Prandtl-Glauert rule), which holds for slender bodies; a blunt body's drag changes less than that."
        ));
        for c in &mut cp_vertex {
            *c *= squeeze as f32;
        }
    } else if mach > 0.7 {
        notes.push(format!(
            "At Mach {mach:.2} shock waves form on the body. This wind tunnel does not model them, so the forces are those of slow air at the same Reynolds number and are not to be relied on."
        ));
        for name in ["cd", "cl", "cs", "cm", "cp_vertex"] {
            withheld.push(format!(
                "{name}: at Mach {mach:.2} there are shock waves, which are not modelled"
            ));
        }
    }
    let pressure = pressure.map(|p| p * squeeze);
    // Only the drag takes the modelled friction. Across the wind the cells'
    // own split of pressure from friction is not sharp enough to tell a
    // few percent of a wing's lift from friction, so lift and side force
    // stay as the cells gave them.
    let total: [f64; 3] = std::array::from_fn(|k| {
        pressure[k]
            + if k == 0 {
                friction[k]
            } else {
                friction_grid[k]
            }
    });
    let (cd, cy, cz) = (total[0], total[1], total[2]);
    if slender && thickness / h < ENOUGH {
        for name in ["cd", "cl", "ld"] {
            withheld.push(format!(
                "{name}: the body is only {:.0} cells thick, and a wing needs {ENOUGH:.0}",
                thickness / h
            ));
        }
    }
    if !(0.9..=1.1).contains(&ratio) {
        for name in ["cd", "cl", "cs", "cm"] {
            withheld.push(format!(
                "{name}: the body in the tunnel has {:.0}% of the model's volume, so the grid is too coarse for this shape",
                ratio * 100.0
            ));
        }
    }
    // No body is pushed into the wind: what the cells miss at the tips of a
    // short wing (0.007 of its planform) is then more than the drag itself.
    if walled && o.wall != "slip" && pressure[0] < 0.0 {
        for name in ["cd", "ld", "cd_pressure"] {
            withheld.push(format!(
                "{name}: the pressure on the body came out pushing it into the wind, so the drag is smaller than the error of the cells"
            ));
        }
    }
    if !settled {
        withheld.push("cd: the drag had not settled by the end of the run".into());
    }
    if let Some(cells) = passage {
        for name in ["cl", "ld", "cm"] {
            withheld.push(format!(
                "{name}: the gap under the body is as little as {cells} cells high, too few to carry its air"
            ));
        }
    }
    if sums.read < 0.9 * sums.area {
        withheld.push(format!(
            "cd_friction: the flow could be read over only {:.0}% of the skin",
            100.0 * sums.read / sums.area.max(1e-30)
        ));
    }

    // The turning parts.
    let mut turned: Vec<Spun> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let (rotor, cell) = nest
            .levels
            .iter()
            .zip(&nest.swings)
            .flat_map(|(l, s)| s.iter().flat_map(|s| &s.rotors).map(|r| (r, l.h)))
            .find(|(r, _)| r.part == i)
            .expect("every part has a grid");
        let friction = |omega: f64| friction_on(rotor, p, omega, cell);
        let one = spin::report(
            p,
            &spun[i],
            &friction,
            units,
            stream,
            p.thickness / cell,
            [&mut withheld, &mut notes],
        );
        notes.push(format!(
            "{}: {:.0} turns per minute, {:.0} cells of {cell:.3} mm across, blades about {:.1} cells thick, tips at Mach {:.2}. Thrust {:.4e} N along its axis, torque {:.4e} N m, shaft power {:.4e} W.",
            one.name,
            one.rpm,
            2.0 * p.radius / cell,
            p.thickness / cell,
            one.tip_mach,
            one.thrust_n,
            one.torque_nm,
            one.power_w
        ));
        if (0.3..=0.7).contains(&one.tip_mach) {
            notes.push(format!(
                "At Mach {:.2} the air at the tips of {} is squeezed noticeably, which this tunnel leaves out: its real thrust and torque are a little higher, by {:.0}% at the very tips.",
                one.tip_mach,
                one.name,
                100.0 * (1.0 / (1.0 - one.tip_mach.powi(2)).sqrt() - 1.0)
            ));
        }
        turned.push(one);
    }

    // The beat of the wake, from whichever force across the wind swings more.
    let width = size[1].min(size[2]);
    let (side, lift_swings) = (column(1), stats::spread(&lift));
    let swinging = if stats::spread(&side) > lift_swings {
        &side
    } else {
        &lift
    };
    // A wake's beat lies between Strouhal numbers of about 0.05 and 0.45,
    // and swings the force by a few percent at least. Faster or fainter
    // beats are sound crossing the tunnel, not eddies.
    let beat = stats::beat(swinging, per_sample).filter(|(f, size)| {
        *size > 0.01f64.max(0.02 * size_of) && (0.05..=0.45).contains(&(f * width / length))
    });
    let strouhal = beat.map(|(f, _)| f * width / length);
    let shedding_hz = beat.map(|(f, _)| f * s.speed / (length * 1e-3));
    if let (Some(st), Some(hz)) = (strouhal, shedding_hz) {
        notes.push(format!(
            "The wake sheds eddies at a steady beat: Strouhal number {st:.3} on the body's width across the wind, {width:.1} mm, which is {hz:.1} Hz at this speed."
        ));
    }

    // Back to model axes. A moment turns like an arrow only until the axes
    // are mirrored, which two of the six wind directions do: then it flips.
    let mut moment_t = [3, 4, 5].map(|k| mean(&column(k)) * newtons * h * squeeze);
    let force_t = [cd * newtons, cy * newtons, cz * newtons];
    let mut pivot_t = [0, 1, 2].map(|t| (lo[t] + hi[t]) / 2.0);
    if let Some(p) = o.moment_about_mm {
        let chosen = [0, 1, 2].map(|t| p[fr.axis[t]] * if t == 0 { fr.sign() as f64 } else { 1.0 });
        let d: [f64; 3] = std::array::from_fn(|t| chosen[t] - pivot_t[t]);
        for a in 0..3 {
            let (b, c) = ((a + 1) % 3, (a + 2) % 3);
            moment_t[a] -= d[b] * force_t[c] - d[c] * force_t[b];
        }
        pivot_t = chosen;
    }
    let (mut force_n, mut moment_nmm, mut moment_about_mm) = ([0.0; 3], [0.0; 3], [0.0; 3]);
    for t in 0..3 {
        let sign = if t == 0 { fr.sign() as f64 } else { 1.0 };
        force_n[fr.axis[t]] = sign * force_t[t];
        moment_nmm[fr.axis[t]] = sign * moment_t[t] * if mirrored { -1.0 } else { 1.0 };
        moment_about_mm[fr.axis[t]] = sign * pivot_t[t];
    }
    let pull = force_n.iter().map(|f| f * f).sum::<f64>().max(1e-300);
    let centre_of_pressure_mm = std::array::from_fn(|a| {
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        moment_about_mm[a] + (force_n[b] * moment_nmm[c] - force_n[c] * moment_nmm[b]) / pull
    });
    notes.push(format!(
        "Moments about {} ({:.1}, {:.1}, {:.1} mm): {:.3}, {:.3}, {:.3} N mm around x, y, z. The force acts through ({:.1}, {:.1}, {:.1} mm).",
        if o.moment_about_mm.is_some() { "the chosen point" } else { "the middle of the body" },
        moment_about_mm[0], moment_about_mm[1], moment_about_mm[2],
        moment_nmm[0], moment_nmm[1], moment_nmm[2],
        centre_of_pressure_mm[0], centre_of_pressure_mm[1], centre_of_pressure_mm[2],
    ));
    // Coefficients on the reference area; the frontal area unless chosen.
    let to_ref = frontal / ref_area;
    let report = Report {
        force_n,
        moment_nmm,
        moment_about_mm,
        centre_of_pressure_mm,
        drag_n: cd * newtons,
        lift_n: cz * newtons,
        side_n: cy * newtons,
        cd: cd * to_ref,
        cl: cz * to_ref,
        cs: cy * to_ref,
        cm: moment_nmm.map(|m| m / (newtons * to_ref.recip() * ref_length)),
        ld: if cd.abs() > 1e-12 { cz / cd } else { 0.0 },
        mach,
        cd_pressure: pressure[0] * to_ref,
        cd_friction: friction[0] * to_ref,
        cd_friction_grid: friction_grid[0] * to_ref,
        cd_error: stats::error_of_mean(&drag) * to_ref,
        cl_error: stats::error_of_mean(&lift) * to_ref,
        averaged_from,
        forces,
        strouhal,
        strouhal_length_mm: width,
        shedding_hz,
        y_plus,
        y_plus_max: sums.y_plus_top,
        cp_vertex,
        cf_vertex,
        gci: None,
        withheld,
        updates_per_second,
        device: if chip.is_some() { "gpu" } else { "cpu" }.into(),
        spinners: turned,
        ref_area_mm2: ref_area,
        ref_length_mm: ref_length,
        frontal_area_mm2: frontal,
        reynolds,
        reynolds_simulated: simulated,
        unsteadiness: spread / grid_force[0].abs().max(1e-9),
        settled,
        grid: field.dims,
        cell_mm: h,
        seconds: clock.elapsed().as_secs_f64(),
        notes,
        history,
    };
    Ok((report, field))
}

/// `run_with` on three grids, each with cells 1.4 times the size of the
/// next, to say how far the answer still depends on the cells. The report
/// and the field are those of the finest grid, `s.cells`; its `gci` is
/// filled in and its notes give the three drag coefficients. Takes about a
/// third longer than the one run.
pub fn grid_study(
    mesh: &Mesh,
    s: &Settings,
    o: &Options,
    cancel: &AtomicBool,
    progress: &Progress,
) -> Result<(Report, Field), String> {
    // Shares of the time: cost goes with the fourth power of the cells.
    let grids = [(1.96, 0.0, 0.05), (1.4, 0.05, 0.2), (1.0, 0.25, 0.75)];
    let mut coarser: Vec<Report> = Vec::new();
    for (k, (ratio, done, share)) in grids.into_iter().enumerate() {
        let mut one = s.clone();
        one.cells = ((s.cells as f64 / ratio).round() as u32).max(8);
        let last = k + 1 == grids.len();
        let (r, f) = run_with(mesh, &one, o, cancel, &|p, field, history| {
            // Only the finest grid's pictures and drag are worth showing.
            let empty: &[[f32; 2]] = &[];
            progress(
                done + share * p,
                field.filter(|_| last),
                if last { history } else { empty },
            )
        })?;
        if !last {
            coarser.push(r);
            continue;
        }
        let mut r = r;
        let (mid, coarse) = (&coarser[1], &coarser[0]);
        let h = [r.cell_mm, mid.cell_mm, coarse.cell_mm];
        let study = stats::gci([r.cd, mid.cd, coarse.cd], h);
        r.gci = study.map(|(_, index)| index);
        r.notes.push(match study {
            Some((order, index)) => format!(
                "Three grids, with cells of {:.2}, {:.2} and {:.2} mm, gave drag coefficients {:.3}, {:.3} and {:.3} (lift {:.3}, {:.3}, {:.3}). They close in on an answer with order {order:.1}; the finest is within about {index:.1}% of what an endlessly fine grid would give (grid convergence index).",
                h[2], h[1], h[0], coarse.cd, mid.cd, r.cd, coarse.cl, mid.cl, r.cl
            ),
            None => format!(
                "The three grids did not differ enough in cell size ({:.2}, {:.2} and {:.2} mm) to say how far the answer depends on them. Ask for more cells.",
                h[2], h[1], h[0]
            ),
        });
        if let Some(index) = r.gci.filter(|g| *g > 10.0) {
            r.withheld.push(format!(
                "cd: three grids still disagree, by a grid convergence index of {index:.0}%"
            ));
        }
        r.seconds += coarser.iter().map(|c| c.seconds).sum::<f64>();
        return Ok((r, f));
    }
    unreachable!()
}

/// Velocity and speed at a point, or None outside the field, in the body or
/// where the air stands still.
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
    (speed > 0.005).then_some([v[0], v[1], v[2], speed])
}

/// Follow the flow from `start`, with the wind or against it, for at most
/// `far` cells, and return the path. Each step is steered by the flow at four
/// points along it (Runge and Kutta's rule) and is half a cell long at most,
/// shorter wherever the flow turns by more than five degrees within it, so
/// the path bends smoothly even in a tight eddy. A point is kept wherever the
/// path has turned by three degrees or run on for a cell and a half: many
/// points in bends and eddies, few on the straight.
///
/// With the body's `wall`, the path also keeps to the real surface rather
/// than to the cubes the grid makes of it: within a cell of the surface it
/// goes the way the air a cell further out goes, less any part of that into
/// the body, and it never ends a step inside.
fn trail(
    f: &Field,
    wall: Option<&Wall>,
    start: [f32; 3],
    forward: bool,
    far: f32,
) -> Vec<[f32; 4]> {
    let way = if forward { 1.0 } else { -1.0 };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let gap = 0.15 * f.cell;
    // The flow at a point and its speed for colour.
    let flow = |p: [f32; 3]| -> Option<([f32; 3], f32)> {
        let here = sample(f, p);
        let Some(n) = wall.and_then(|w| w.near(p)).filter(|n| n.dist < f.cell) else {
            return here.map(|v| ([v[0], v[1], v[2]], v[3]));
        };
        let out: [f32; 3] = std::array::from_fn(|k| n.at[k] + n.out[k] * f.cell);
        let v = sample(f, out).or(here)?;
        let into = dot([v[0], v[1], v[2]], n.out).min(0.0);
        let v: [f32; 3] = std::array::from_fn(|k| v[k] - into * n.out[k]);
        let speed = dot(v, v).sqrt();
        (speed > 0.005).then(|| (v, here.map_or(speed, |h| h[3])))
    };
    // Which way the flow goes at a point, and how fast.
    let heading = |p: [f32; 3]| {
        flow(p).map(|(v, shown)| {
            let s = dot(v, v).sqrt();
            (v.map(|c| way * c / s), shown)
        })
    };
    let ahead = |p: [f32; 3], d: [f32; 3], by: f32| -> [f32; 3] {
        std::array::from_fn(|k| p[k] + d[k] * by * f.cell)
    };
    let mut line = Vec::new();
    let mut p = start;
    let mut step = 0.35f32;
    let (mut kept, mut since, mut gone) = ([0.0f32; 3], 0.0f32, 0.0f32);
    // Shortened steps are not progress, so they are counted apart.
    let mut tries = 0;
    while gone < far && tries < 64 {
        let Some((a, speed)) = heading(p) else { break };
        if line.is_empty() || since >= 1.5 || dot(a, kept) < 0.9986 {
            line.push([p[0], p[1], p[2], speed]);
            (kept, since) = (a, 0.0);
        }
        let Some((b, _)) = heading(ahead(p, a, 0.5 * step)) else {
            break;
        };
        let Some((c, _)) = heading(ahead(p, b, 0.5 * step)) else {
            break;
        };
        let Some((d, _)) = heading(ahead(p, c, step)) else {
            break;
        };
        let turn = dot(a, d);
        if turn < 0.9962 && step > 0.03 {
            step *= 0.5;
            tries += 1;
            continue;
        }
        tries = 0;
        let go: [f32; 3] = std::array::from_fn(|k| (a[k] + 2.0 * b[k] + 2.0 * c[k] + d[k]) / 6.0);
        p = ahead(p, go, step);
        // Never a step's end inside the body.
        p = wall.map_or(p, |w| w.outside(p, gap));
        since += step;
        gone += step;
        if turn > 0.9994 {
            step = (1.5 * step).min(0.5);
        }
    }
    // The last point, so that the trail ends where the flow took it.
    if let (Some((_, speed)), true) = (flow(p), since > 0.0) {
        line.push([p[0], p[1], p[2], speed]);
    }
    line
}

/// Paths of `count` smoke trails. Two thirds are released ahead of the body,
/// spread evenly over a window slightly larger than it. The rest start in its
/// wake and are followed both ways, so that the eddies behind it, which air
/// from ahead never enters, are drawn too. Each point is x, y, z in mm and
/// the speed over the wind speed. Unknown directions give no trails.
pub fn streamlines(f: &Field, direction: &str, count: usize) -> Vec<Vec<[f32; 4]>> {
    streamlines_along(f, None, direction, count)
}

/// The path of the air through each of `seeds`, from where it came from to
/// where it goes, kept outside the real surface of the body, `wall`. Each
/// point is x, y, z in mm and the speed over the wind speed.
pub fn paths_through(f: &Field, wall: Option<&Wall>, seeds: &[[f32; 3]]) -> Vec<Vec<[f32; 4]>> {
    let most = (3 * (f.dims[0] + f.dims[1] + f.dims[2])) as f32 / 2.0;
    seeds
        .par_iter()
        .map(|&p| {
            let p = wall.map_or(p, |w| w.outside(p, 0.15 * f.cell));
            let mut line = trail(f, wall, p, false, most);
            line.reverse();
            line.pop();
            line.extend(trail(f, wall, p, true, most));
            line
        })
        .collect()
}

/// `streamlines` kept outside the real surface of the body, `wall`.
pub fn streamlines_along(
    f: &Field,
    wall: Option<&Wall>,
    direction: &str,
    count: usize,
) -> Vec<Vec<[f32; 4]>> {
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
    // Across the wind: a window around the body, wider by `margin` of it.
    let window = |k: usize, t: f32, margin: f32| {
        let margin = margin * extent(u).max(extent(v)) + 1.0;
        let (a, b) = (lo[k] as f32 - margin, hi[k] as f32 + margin);
        place(
            k,
            a.max(0.0) + t * (b.min((f.dims[k] - 1) as f32) - a.max(0.0)),
        )
    };
    let length = extent(along).max((extent(u) * extent(v)).sqrt());
    // Along the wind: so many cells behind the body's back end, or ahead of
    // its front when negative.
    let station = |behind: f32| {
        if behind < 0.0 {
            if fr.flip {
                hi[along] as f32 - behind
            } else {
                lo[along] as f32 + behind
            }
        } else if fr.flip {
            lo[along] as f32 - behind
        } else {
            hi[along] as f32 + behind
        }
    };
    // No trail is followed for longer than this many cells.
    let most = (4 * (dx + dy + dz)) as f32;
    let ahead = count - count / 3;
    (0..count)
        .into_par_iter()
        .filter_map(|n| {
            // An even scatter for any count (the plastic number's sequences).
            let spread = |n: usize, g: [f64; 3]| g.map(|g| ((0.5 + g * n as f64) % 1.0) as f32);
            let mut p = [0.0; 3];
            let line = if n < ahead {
                let t = spread(n, [0.754_877_7, 0.569_840_3, 0.0]);
                p[along] = place(along, station(-length));
                p[u] = window(u, t[0], 0.15);
                p[v] = window(v, t[1], 0.15);
                trail(f, wall, p, true, most)
            } else {
                let t = spread(n - ahead, [0.819_172_5, 0.671_043_6, 0.549_700_5]);
                p[along] = place(along, station(1.0 + t[0] * 1.2 * length));
                p[u] = window(u, t[1], 0.0);
                p[v] = window(v, t[2], 0.0);
                // Back to where this air came from, then on from here.
                let mut line = trail(f, wall, p, false, most / 2.0);
                line.reverse();
                line.pop();
                line.extend(trail(f, wall, p, true, most / 2.0));
                line
            };
            (line.len() > 3).then_some(line)
        })
        .collect()
}
