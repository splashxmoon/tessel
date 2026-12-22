//! Will a printed part hold, and how far does it bend? A closed mesh is held
//! in some places and pushed in others, by forces, its own weight or the wind
//! from the wind tunnel, and this works out how far every bit of it moves and
//! how hard its material is worked.
//!
//! How it works:
//! - The part is cut into cubic cells, solid where a cell's middle is inside
//!   the mesh, the way the wind tunnel does it. Slanted and curved surfaces
//!   become stairs. No more than 2 million cells are solid: past that the
//!   cells are made larger and the report says so.
//! - The material stretches in proportion to the pull on it, the same in
//!   every direction, and every movement is taken to be small. The part is
//!   taken as solid: sparse infill, layers that peel apart, buckling and
//!   what happens once the material has started to give are not in it.
//! - Each cell is a brick with eight corners that move. Between corners the
//!   movement runs straight, and a brick like that cannot bend without also
//!   shearing, which makes a wall a few cells thick far too stiff (shear
//!   locking). So each cell may bow inside as well: nine bubbles, one for the
//!   x, y and z movement along each axis, shaped 1 - s2 from one side to the
//!   other (Wilson's incompatible modes; on cubes they get an even stress
//!   exactly right without Taylor's correction). A bubble belongs to one cell
//!   and takes the size that costs least energy, so it is folded into the
//!   cell's 24 by 24 stiffness, which is worked out once for a cube of side 1
//!   at 2 x 2 x 2 Gauss points and scaled by cell size and stiffness.
//! - The movements are found by conjugate gradients, each corner's leftover
//!   force first divided by its own stiffness (Jacobi), until what is left
//!   over is a millionth of the load. No matrix is stored. A corner feels the
//!   27 corners around and including it, and how depends only on which of the
//!   eight cells around it are solid: one small table for each of the 256
//!   patterns does for the whole part. Threads share out the corners, and
//!   each corner's force is written by one thread only.
//! - A hold stops all movement of the corners it takes in. The floor takes
//!   every corner within one cell of the lowest; a box takes the corners
//!   inside it and up to half a cell outside, which is as far as the cells
//!   can be from the true surface. A piece that does not hang together face
//!   to face with cells that are held firmly is left out, and the report
//!   says so.
//! - Wind pushes straight in on every side of a cell that is open to the air,
//!   with the pressure the flow has in the empty cell outside; its rubbing
//!   along the surface is left out. A push is spread evenly over the open
//!   sides within reach of its point, weight over all cells.
//! - Stress (von Mises) is read in the middle of each cell and in the middle
//!   of each of its sides that is open to the air: the skin of a bending wall
//!   is where it is worked hardest, and with the bubbles the reading there is
//!   as good as in the middle. A side with a step beside it is not read: the
//!   step is a notch the real part does not have. Cells that touch a hold or
//!   a push do not count towards the highest stress, which is set against the
//!   strength across the layers, the weakest way to load a print.
//!
//! How far to trust it, measured with this code against the textbook. Cells
//! are counted through the thickness; a bar is 100 x 10 x 10 mm unless it
//! says otherwise.
//!
//! | Case                                    | Cells        | Movement                 | Stress               |
//! |-----------------------------------------|--------------|--------------------------|----------------------|
//! | Bar pulled along its length             | 4            | -0.4%                    | 0.0%                 |
//! | Bar held at one end, pushed across      | 1, 2         | -1.4%, -1.4%             |                      |
//! | The same                                | 4, 8, 16     | -0.9%, -0.7%, -0.6%      | +0.1%, +0.2%, 0.0%   |
//! | The same with plain bricks, no bubbles  | 1, 2, 4, 8   | -37%, -14%, -4.5%, -1.6% | -40%, -17%, -6%, -2% |
//! | The same in rubber, Poisson's ratio 0.48 | 4, 8        | -2.6%, -2.0%             |                      |
//! | Bar twisted by a couple near its end    | 4, 8, 16     | -5.0%, -1.4%, -0.4%      | -8%, -2%, -0.7%      |
//! | Strip 60 x 10 x 2 mm sagging by weight  | 1, 2, 4, 8   | -2.0% to -2.2%           | -0.3%                |
//! | Column 10 x 10 x 100 mm, its own weight | 4            | -0.9%                    | 0.0%                 |
//! | Round bar 10 mm across, pushed across   | 4, 8, 16, 24 | +4%, -8%, -7%, +1%       | +5%, -8%, -7%, +2%   |
//! | Bar tilted 20 degrees, pushed across    | 4, 8, 16     | +28%, +13%, +8%          | -14%, +2%, +8%       |
//! | Tube 40 across, wall 3, bent as a whole | 1.5, 3, 6, 9 | -17%, -6%, -4%, -3%      |                      |
//! | Tube 20 across, wall 1, rim pushed in   | 1, 2, 4      | +50%, +3%, -2%           |                      |
//! | Plate 100 x 40 x 4, hole 8 across, pulled | 8, 16, 24 |                          | -22%, -13%, -5%      |
//!
//! The stress is the one on the skin, a thickness or more from the hold. The
//! tube with its rim pushed in is against the same tube at 8 cells, there
//! being no textbook for it. The plate's cells are counted across the hole,
//! and its stress is the peak beside the hole against 3.14 times the stress
//! far from it (Howland).
//!
//! So: walls that run along the axes bend right within 2 or 3% from a single
//! cell through their thickness, where plain bricks are a third too stiff.
//! (The half percent that stays as the cells get finer is most likely real:
//! an end held fast cannot thin sideways as the textbook beam does.) Twisting
//! gets no help from the bubbles and wants 8 cells to be within 2%. Slanted
//! and curved walls are only as good as their stairs. They want 8 cells
//! through the thickness to be within 10 to 15%, are 30% out at 4, and can
//! be out either way; a curved wall one cell thick is not to be trusted at
//! all. The report says when the walls are that thin.
//!
//! Round a hole or a notch the stress is read half a cell in from the edge,
//! where it has already fallen off, so the peak reads low: by a fifth with 8
//! cells across the hole, by a twentieth with 24.
//!
//! The highest stress next to a hold read 5% under the textbook's for the
//! bar. Right in a sharp inside corner, and beside a push on a very small
//! spot, it grows with the number of cells, as it does in every calculation
//! of this kind: spread a push over the area it really acts on.
//!
//! Speed: the steps needed grow with the cells along the part, from 4 for
//! each cell along a stocky bar to 50 for thin walls. On 18 cores with other
//! work running beside it, 41 thousand cells of solid took 650 steps and 0.4
//! s, 160 thousand 2100 steps and 3 to 7 s, 2 million 2700 steps and 80 s.
use crate::mesh::Mesh;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// What a part is made of, taken as solid all through.
#[derive(Clone, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    /// How hard it is to stretch (Young's modulus), in MPa.
    pub stiffness_mpa: f64,
    /// How much it thins sideways when stretched (Poisson's ratio).
    pub poisson: f64,
    /// The stress at which it starts to give for good (yield), in MPa; for a
    /// print, pulled along the layers.
    pub strength_mpa: f64,
    /// A print's strength pulled across its layers, as a fraction of
    /// `strength_mpa`. 1 for anything not built up in layers.
    pub across_layers: f64,
    pub density_g_cm3: f64,
}

/// A material from the app's own list (`engineering::material`), by any of
/// the names that list knows it by, with what this check needs besides.
///
/// Poisson's ratio is not in that list, so the handbook figure for each kind
/// of material is used. A material that is laid down layer by layer on a
/// filament printer is taken at six tenths of its strength across the layers:
/// makers' sheets and tests put that anywhere from a third to most of the
/// strength along them, so put in your own figure where it matters. Any
/// other material is as strong one way as the other. The figures are typical
/// ones: brand, temper and how a print was made all move them.
pub fn material(name: &str) -> Option<Material> {
    let m = crate::engineering::material(name)?;
    const POISSON: [(&str, f64); 14] = [
        ("aluminium", 0.33),
        ("stainless", 0.29),
        ("cast iron", 0.26),
        ("steel", 0.29),
        ("brass", 0.31),
        ("titanium", 0.34),
        ("pom", 0.35),
        ("nylon", 0.39),
        ("polycarbonate", 0.37),
        ("abs", 0.35),
        ("peek", 0.38),
        ("pla", 0.36),
        ("petg", 0.38),
        ("asa", 0.35),
    ];
    let kind = m.name.to_lowercase();
    let poisson = POISSON
        .iter()
        .find(|(k, _)| kind.contains(k))
        .map_or(0.33, |(_, v)| *v);
    Some(Material {
        name: m.name.into(),
        stiffness_mpa: m.e_gpa * 1000.0,
        poisson,
        strength_mpa: m.yield_mpa,
        across_layers: if m.made.contains("FDM") { 0.6 } else { 1.0 },
        density_g_cm3: m.density,
    })
}

/// Where the part cannot move.
#[derive(Clone, Serialize, Deserialize)]
pub enum Hold {
    /// Everything within one cell of the part's lowest point: it stands on
    /// the bed or is glued down.
    Floor,
    /// Everything inside this box, mm, model axes.
    Box { lo: [f32; 3], hi: [f32; 3] },
}

/// What pushes on the part.
#[derive(Clone, Serialize, Deserialize)]
pub enum Load {
    /// A push spread over the surface within `spread_mm` of a point.
    Force {
        at: [f32; 3],
        newtons: [f32; 3],
        spread_mm: f32,
    },
    /// Its own weight, times this many g, along -z.
    Weight { g: f64 },
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Cells along the part's longest side.
    pub cells: u32,
    pub material: Material,
    pub holds: Vec<Hold>,
    pub loads: Vec<Load>,
}

/// Wind on the part: the flow from `cfd::run` and the wind's dynamic pressure
/// in pascals (half density times speed squared).
pub struct Wind<'a> {
    pub field: &'a crate::cfd::Field,
    pub pascals: f64,
}

#[derive(Clone, Serialize)]
pub struct Report {
    /// The furthest any point of the part moves, and where that point is.
    pub max_move_mm: f64,
    pub max_move_at: [f32; 3],
    /// The highest stress (von Mises) away from the holds and the pushes, and
    /// the middle of the cell it is in.
    pub max_stress_mpa: f64,
    pub max_stress_at: [f32; 3],
    /// The safety factor against yield: the material's strength (for a
    /// print, its strength across the layers) over the highest stress. Below
    /// 1 the part gives. Never reads above a million.
    pub safety: f64,
    /// All the forces put on the part, added up.
    pub load_n: [f64; 3],
    /// What the holds push back with: minus `load_n` when the answer is good.
    pub held_n: [f64; 3],
    /// Cells along the model's x, y and z.
    pub grid: [usize; 3],
    pub cell_mm: f64,
    /// How many steps the solver took, and whether it got there.
    pub steps: usize,
    pub settled: bool,
    /// How long the calculation took.
    pub seconds: f64,
    pub notes: Vec<String>,
}

#[derive(Clone)]
pub struct Field {
    /// Centre of cell 0, in mm.
    pub origin: [f32; 3],
    /// Cell size in mm.
    pub cell: f32,
    pub dims: [usize; 3],
    /// How far the cell moves along x, y and z in mm, then its stress (von
    /// Mises) in MPa. x runs fastest. Zero outside the part.
    pub data: Vec<[f32; 4]>,
}

/// The most cells of solid that are solved for.
const MAX_SOLID: usize = 2_000_000;
/// The most lattice points, solid or not, that memory is spent on.
const MAX_LATTICE: usize = 48_000_000;
/// The solver stops when the forces left over are this small beside the load.
const TOLERANCE: f64 = 1e-6;
/// The most steps the solver takes.
const MAX_STEPS: usize = 50_000;
/// Corners handled by one thread at a time.
const CHUNK: usize = 1024;
const NONE: u32 = u32::MAX;
/// Standard gravity, m/s2.
const GRAVITY: f64 = 9.80665;
const STOPPED: &str = "The stress check was stopped.";

/// Which side of the edge a-b the point is on. Neighbouring triangles always
/// agree, so a ray can neither slip between them nor hit both.
fn side(a: [f64; 3], b: [f64; 3], y: f64, z: f64) -> bool {
    let swap = (a[1], a[2]) > (b[1], b[2]);
    let (p, q) = if swap { (b, a) } else { (a, b) };
    ((q[1] - p[1]) * (z - p[2]) - (q[2] - p[2]) * (y - p[1]) >= 0.0) != swap
}

/// Cast rays along x through a grid of (y, z) points and call `hit` with the
/// column, the row, the crossing's x and whether the ray goes in or comes out.
/// The same as the wind tunnel's, so both see the same body.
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

/// The part as cubes on a lattice of points. A cell goes by the number of its
/// lowest corner, so cells and points share one numbering, and a spare layer
/// of points all round means a neighbour is never out of range.
struct Grid {
    /// Points along each axis: three more than cells.
    m: [usize; 3],
    /// Cell size, mm.
    h: f64,
    /// Where point (0, 0, 0) is, mm.
    lo: [f64; 3],
    solid: Vec<bool>,
}

impl Grid {
    /// `n` cells of size `h` centred on `mid`, solid where a cell's centre is
    /// inside the mesh: where a ray has entered more than left. Also counts
    /// the rays that never came out again.
    fn fill(tris: &[[[f64; 3]; 3]], mid: [f64; 3], n: [usize; 3], h: f64) -> (Grid, usize) {
        let m = n.map(|n| n + 3);
        let lo = [0, 1, 2].map(|k| mid[k] - (n[k] as f64 / 2.0 + 1.0) * h);
        let first = lo.map(|v| v + 1.5 * h);
        let mut hits: Vec<Vec<(f64, i32)>> = vec![Vec::new(); n[1] * n[2]];
        cast(tris, [first[1], first[2]], h, [n[1], n[2]], |y, z, x, w| {
            hits[z * n[1] + y].push((x, w))
        });
        let mut solid = vec![false; m[0] * m[1] * m[2]];
        let mut leaks = 0;
        for (row, hits) in hits.iter_mut().enumerate() {
            hits.sort_by(|a, b| a.0.total_cmp(&b.0));
            let start = ((row / n[1] + 1) * m[1] + row % n[1] + 1) * m[0] + 1;
            let cell = |x: f64| start + (((x - first[0]) / h).ceil().max(0.0) as usize).min(n[0]);
            let mut depth = 0;
            for i in 0..hits.len() {
                depth += hits[i].1;
                if depth != 0 && i + 1 < hits.len() {
                    solid[cell(hits[i].0)..cell(hits[i + 1].0)].fill(true);
                }
            }
            leaks += (depth != 0) as usize;
        }
        (Grid { m, h, lo, solid }, leaks)
    }

    /// The step from a cell to its corner `a`: bit k of `a` is one point
    /// along axis k.
    fn corner(&self, a: usize) -> usize {
        (a & 1) + (a >> 1 & 1) * self.m[0] + (a >> 2) * self.m[0] * self.m[1]
    }

    fn index(&self, l: usize) -> [usize; 3] {
        [
            l % self.m[0],
            l / self.m[0] % self.m[1],
            l / (self.m[0] * self.m[1]),
        ]
    }

    /// Where a point is, mm.
    fn point(&self, l: usize) -> [f64; 3] {
        let i = self.index(l);
        [0, 1, 2].map(|k| self.lo[k] + i[k] as f64 * self.h)
    }

    /// The middle of a cell, mm.
    fn centre(&self, l: usize) -> [f64; 3] {
        self.point(l).map(|v| v + self.h / 2.0)
    }

    /// The cell across side `side` of cell `l`: -x, +x, -y, +y, -z, +z.
    fn beyond(&self, l: usize, side: usize) -> usize {
        let step = self.corner(1 << (side / 2));
        if side % 2 == 1 { l + step } else { l - step }
    }

    /// The middle of that side, mm.
    fn face(&self, l: usize, side: usize) -> [f64; 3] {
        let mut p = self.centre(l);
        p[side / 2] += if side % 2 == 1 { 0.5 } else { -0.5 } * self.h;
        p
    }

    /// Whether another cell stands up beside the open side `side` of cell
    /// `l`: the surface there is a stair, not a flat.
    fn stepped(&self, l: usize, side: usize) -> bool {
        let out = self.beyond(l, side);
        (0..6)
            .filter(|other| other / 2 != side / 2)
            .any(|other| self.solid[self.beyond(out, other)])
    }

    /// Whether these points are not all in one line. A stiff piece held at
    /// three such points has no way left to move.
    fn spread(&self, mut points: impl Iterator<Item = usize>) -> bool {
        let from = |a: [usize; 3], l: usize| {
            let b = self.index(l);
            [0, 1, 2].map(|k| b[k] as i64 - a[k] as i64)
        };
        let Some(a) = points.next().map(|l| self.index(l)) else {
            return false;
        };
        let Some(ab) = points.by_ref().map(|l| from(a, l)).find(|d| *d != [0; 3]) else {
            return false;
        };
        points.any(|l| {
            let ac = from(a, l);
            (0..3).any(|k| ab[(k + 1) % 3] * ac[(k + 2) % 3] != ab[(k + 2) % 3] * ac[(k + 1) % 3])
        })
    }

    /// The cells of the part, lowest number first.
    fn cells(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.solid.len()).filter(|l| self.solid[*l])
    }

    /// The points that the holds stop from moving. A box takes in the
    /// corners up to half a cell outside it, which is as far as the cells
    /// can be from the true surface.
    fn pinned(&self, holds: &[Hold]) -> Result<Vec<bool>, String> {
        let mut in_use = vec![false; self.solid.len()];
        for l in self.cells() {
            for a in 0..8 {
                in_use[l + self.corner(a)] = true;
            }
        }
        let floor = self.cells().next().map_or(0, |l| self.index(l)[2]) + 1;
        let slack = self.h / 2.0;
        let mut pinned = vec![false; self.solid.len()];
        for (i, hold) in holds.iter().enumerate() {
            let grips = |l: usize| match hold {
                Hold::Floor => self.index(l)[2] <= floor,
                Hold::Box { lo, hi } => {
                    let p = self.point(l);
                    (0..3).all(|k| p[k] >= lo[k] as f64 - slack && p[k] <= hi[k] as f64 + slack)
                }
            };
            let grip: Vec<bool> = (0..in_use.len())
                .into_par_iter()
                .map(|l| in_use[l] && grips(l))
                .collect();
            if !grip.contains(&true) {
                return Err(format!(
                    "Hold {} touches no part of the model. Move it onto the part.",
                    i + 1
                ));
            }
            for (pinned, grip) in pinned.iter_mut().zip(grip) {
                *pinned |= grip;
            }
        }
        Ok(pinned)
    }

    /// The cells that are held firmly. A piece is the cells that hang
    /// together face to face, and it is kept if its pinned corners are not
    /// all in one line: a loose piece would drift off, one joined to the
    /// rest by an edge alone would swing, and so would one held at a single
    /// spot.
    fn firm(&self, pinned: &[bool]) -> Vec<bool> {
        let mut seen = vec![false; self.solid.len()];
        let mut kept = vec![false; self.solid.len()];
        for start in self.cells() {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut piece = vec![start];
            let mut next = 0;
            while let Some(&l) = piece.get(next) {
                next += 1;
                for side in 0..6 {
                    let to = self.beyond(l, side);
                    if self.solid[to] && !seen[to] {
                        seen[to] = true;
                        piece.push(to);
                    }
                }
            }
            let corners = piece
                .iter()
                .flat_map(|l| (0..8).map(|a| *l + self.corner(a)));
            if self.spread(corners.filter(|l| pinned[*l])) {
                for l in piece {
                    kept[l] = true;
                }
            }
        }
        kept
    }
}

/// The strain (xx, yy, zz, xy, yz, zx) of something that moves along `axis`
/// by an amount that changes in space by `slope`.
fn strain_of(slope: [f64; 3], axis: usize) -> [f64; 6] {
    let (next, last) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut e = [0.0; 6];
    e[axis] = slope[axis];
    e[3 + axis] = slope[next];
    e[3 + last] = slope[last];
    e
}

/// Stress over stiffness, from strain, in a material that is alike in every
/// direction.
fn stress_of(e: [f64; 6], poisson: f64) -> [f64; 6] {
    let shear = 0.5 / (1.0 + poisson);
    let swell = poisson / ((1.0 + poisson) * (1.0 - 2.0 * poisson)) * (e[0] + e[1] + e[2]);
    [
        swell + 2.0 * shear * e[0],
        swell + 2.0 * shear * e[1],
        swell + 2.0 * shear * e[2],
        shear * e[3],
        shear * e[4],
        shear * e[5],
    ]
}

/// A number to three figures that count.
fn figures(v: f64) -> String {
    let decimals = (2.0 - v.abs().log10().floor()).clamp(0.0, 9.0);
    format!("{v:.*}", decimals as usize)
}

/// One number for how hard a stress works the material (von Mises).
fn von_mises(s: [f64; 6]) -> f64 {
    let d = [s[0] - s[1], s[1] - s[2], s[2] - s[0]];
    (0.5 * (d[0] * d[0] + d[1] * d[1] + d[2] * d[2])
        + 3.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5]))
        .sqrt()
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// The same for one row of a corner's pattern, which is where the time goes:
/// eight running sums, so the processor can work on them side by side.
fn dot81(a: &[f64; 81], b: &[f64; 81]) -> f64 {
    let mut sum = [0.0; 8];
    for c in 0..10 {
        for k in 0..8 {
            sum[k] += a[8 * c + k] * b[8 * c + k];
        }
    }
    ((sum[0] + sum[1]) + (sum[2] + sum[3]))
        + ((sum[4] + sum[5]) + (sum[6] + sum[7]))
        + a[80] * b[80]
}

/// One cubic cell of side 1 and stiffness 1.
struct Brick {
    /// The forces on its eight corners, three each, for movements of them.
    stiff: [[f64; 24]; 24],
    /// The strain at its centre and at the middle of each side (-x, +x, -y,
    /// +y, -z, +z) for movements of its corners.
    strain: [[[f64; 24]; 6]; 7],
}

impl Brick {
    fn new(poisson: f64) -> Brick {
        // Strain at a point, each coordinate from -1 to 1, from the 24
        // movements of the corners and the 9 sizes of the bubbles.
        let strains = |p: [f64; 3]| {
            let mut w = [[0.0; 33]; 6];
            let mut put = |col: usize, slope: [f64; 3], axis: usize| {
                for (row, e) in w.iter_mut().zip(strain_of(slope, axis)) {
                    row[col] = e;
                }
            };
            for a in 0..8 {
                let s = [0, 1, 2].map(|k| if a >> k & 1 == 1 { 1.0 } else { -1.0 });
                let part = [0, 1, 2].map(|k| (1.0 + s[k] * p[k]) / 2.0);
                let slope = [
                    s[0] * part[1] * part[2],
                    s[1] * part[2] * part[0],
                    s[2] * part[0] * part[1],
                ];
                for axis in 0..3 {
                    put(3 * a + axis, slope, axis);
                }
            }
            // A bubble is 1 - p[k]^2: nothing at the two sides across axis k,
            // most in the middle.
            for k in 0..3 {
                let mut slope = [0.0; 3];
                slope[k] = -4.0 * p[k];
                for axis in 0..3 {
                    put(24 + 3 * k + axis, slope, axis);
                }
            }
            w
        };
        // The energy of all 33, summed at the eight Gauss points.
        let g = 1.0 / 3f64.sqrt();
        let mut full = [[0.0; 33]; 33];
        for point in 0..8 {
            let w = strains([0, 1, 2].map(|k| if point >> k & 1 == 1 { g } else { -g }));
            for c in 0..33 {
                let s = stress_of(std::array::from_fn(|e| w[e][c]), poisson);
                for r in 0..33 {
                    full[r][c] += (0..6).map(|e| w[e][r] * s[e]).sum::<f64>() / 8.0;
                }
            }
        }
        // Each bubble takes the size that costs least energy. In a cube no
        // bubble feels another, so each is settled on its own.
        let settle = |row: &[f64; 33], c: usize| {
            row[c]
                - (24..33)
                    .map(|b| row[b] * full[b][c] / full[b][b])
                    .sum::<f64>()
        };
        let mut stiff = [[0.0; 24]; 24];
        for r in 0..24 {
            for c in 0..24 {
                stiff[r][c] = settle(&full[r], c);
            }
        }
        let mut strain = [[[0.0; 24]; 6]; 7];
        for (i, at) in strain.iter_mut().enumerate() {
            let mut p = [0.0; 3];
            if i > 0 {
                p[(i - 1) / 2] = if i % 2 == 0 { 1.0 } else { -1.0 };
            }
            let w = strains(p);
            for e in 0..6 {
                for c in 0..24 {
                    at[e][c] = settle(&w[e], c);
                }
            }
        }
        Brick { stiff, strain }
    }
}

/// The cells joined at their corners: what the solver works on.
struct Net<'a> {
    grid: &'a Grid,
    /// For each lattice point, its number among the corners in use, or NONE.
    id: Vec<u32>,
    /// For each corner in use, its lattice point.
    at: Vec<u32>,
    /// Which of the eight cells around a corner are solid: bit `a` is the
    /// cell that has it as its corner `a`.
    around: Vec<u8>,
    held: Vec<bool>,
    /// The steps to the 27 lattice points around and including a point.
    near: [isize; 27],
    /// For each pattern of cells around a corner, the force on it along x, y
    /// and z from the movements of those 27 points.
    stencil: Vec<[[f64; 81]; 3]>,
}

impl Net<'_> {
    /// The numbers of the eight corners of a cell.
    fn cell(&self, l: usize) -> [usize; 8] {
        std::array::from_fn(|a| self.id[l + self.grid.corner(a)] as usize)
    }

    /// The numbers of the four corners of one side of a cell.
    fn face(&self, l: usize, side: usize) -> [usize; 4] {
        let (axis, up) = (side / 2, side % 2);
        std::array::from_fn(|j| {
            // The two bits of j, with the side's own bit put in at its axis.
            let a = ((j >> axis) << (axis + 1)) | (up << axis) | (j & ((1 << axis) - 1));
            self.id[l + self.grid.corner(a)] as usize
        })
    }

    /// The force the cells put up at corner `n` against the movements `x`.
    fn pull(&self, n: usize, x: &[f64]) -> [f64; 3] {
        let l = self.at[n] as usize;
        let mut u = [0.0; 81];
        for (u, step) in u.chunks_exact_mut(3).zip(&self.near) {
            let m = self.id[l.wrapping_add_signed(*step)] as usize;
            if let Some(x) = x.get(3 * m..3 * m + 3) {
                u.copy_from_slice(x);
            }
        }
        let k = &self.stencil[self.around[n] as usize];
        [0, 1, 2].map(|i| dot81(&k[i], &u))
    }

    /// Find the movements at which the cells balance the forces `f`, by
    /// conjugate gradients. Gives the movements, the steps taken and whether
    /// that was enough.
    ///
    /// `left` is the force not yet balanced, `way` the direction the corners
    /// are moved in next and `pulled` what the cells answer to that.
    fn solve(
        &self,
        f: &[f64],
        cancel: &AtomicBool,
        progress: &(dyn Fn(f32) + Sync),
    ) -> Result<(Vec<f64>, usize, bool), String> {
        let span = 3 * CHUNK;
        // One over each corner's own stiffness: the cheap first guess at how
        // far a leftover force moves it. Nothing where it is held.
        let ease: Vec<f64> = (0..self.at.len())
            .flat_map(|n| {
                let k = &self.stencil[self.around[n] as usize];
                [0, 1, 2].map(|i| {
                    if self.held[n] {
                        0.0
                    } else {
                        1.0 / k[i][39 + i]
                    }
                })
            })
            .collect();
        let mut left: Vec<f64> = f
            .iter()
            .zip(&ease)
            .map(|(f, e)| if *e > 0.0 { *f } else { 0.0 })
            .collect();
        let mut way: Vec<f64> = left.iter().zip(&ease).map(|(r, e)| r * e).collect();
        let mut x = vec![0.0; f.len()];
        let mut pulled = vec![0.0; f.len()];
        let start = dot(&left, &left).sqrt();
        if start == 0.0 {
            return Ok((x, 0, true));
        }
        let mut power = dot(&left, &way);
        let mut done = 0f32;
        for step in 0..MAX_STEPS {
            if step % 8 == 0 {
                if cancel.load(Ordering::Relaxed) {
                    return Err(STOPPED.into());
                }
                progress(done);
            }
            // Sums are added up in the same order whatever the threads do, so
            // the same part always gives the same answer.
            let bend: f64 = pulled
                .par_chunks_mut(span)
                .enumerate()
                .map(|(c, out)| {
                    let mut sum = 0.0;
                    for (i, out) in out.chunks_exact_mut(3).enumerate() {
                        let n = c * CHUNK + i;
                        if !self.held[n] {
                            out.copy_from_slice(&self.pull(n, &way));
                            sum += dot(out, &way[3 * n..3 * n + 3]);
                        }
                    }
                    sum
                })
                .collect::<Vec<f64>>()
                .iter()
                .sum();
            if bend.is_nan() || bend <= 0.0 {
                return Ok((x, step, false));
            }
            let far = power / bend;
            let sums: Vec<[f64; 2]> = x
                .par_chunks_mut(span)
                .zip(left.par_chunks_mut(span))
                .zip(way.par_chunks(span))
                .zip(pulled.par_chunks(span))
                .zip(ease.par_chunks(span))
                .map(|((((x, left), way), pulled), ease)| {
                    let mut sum = [0.0; 2];
                    let moved = x.iter_mut().zip(way);
                    let eased = left.iter_mut().zip(pulled).zip(ease);
                    for ((x, way), ((left, pulled), ease)) in moved.zip(eased) {
                        *x += far * way;
                        *left -= far * pulled;
                        sum[0] += *left * *left;
                        sum[1] += *left * *left * ease;
                    }
                    sum
                })
                .collect();
            let size = sums.iter().map(|s| s[0]).sum::<f64>().sqrt();
            if size <= TOLERANCE * start {
                return Ok((x, step + 1, true));
            }
            done = done.max(((start / size).log10() / 6.0) as f32).min(0.99);
            let next = sums.iter().map(|s| s[1]).sum::<f64>();
            let keep = next / power;
            power = next;
            way.par_chunks_mut(span)
                .zip(left.par_chunks(span))
                .zip(ease.par_chunks(span))
                .for_each(|((way, left), ease)| {
                    for (way, (left, ease)) in way.iter_mut().zip(left.iter().zip(ease)) {
                        *way = left * ease + keep * *way;
                    }
                });
        }
        Ok((x, MAX_STEPS, false))
    }
}

/// Work out how a closed mesh moves and how hard its material is worked when
/// it is held in some places and pushed in others.
///
/// `progress` is called from the calling thread with the finished fraction,
/// which follows how far the leftover forces have shrunk.
pub fn run(
    mesh: &Mesh,
    s: &Settings,
    wind: Option<Wind>,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<(Report, Field), String> {
    let clock = Instant::now();
    let mut notes = Vec::new();
    progress(0.0);
    let stuff = &s.material;
    if !(stuff.stiffness_mpa.is_finite() && stuff.stiffness_mpa > 0.0) {
        return Err("The material's stiffness must be above zero.".into());
    }
    if !(0.0..=0.49).contains(&stuff.poisson) {
        return Err("The material's Poisson's ratio must be between 0 and 0.49.".into());
    }
    if !(stuff.strength_mpa.is_finite() && stuff.strength_mpa > 0.0) {
        return Err("The material's strength must be above zero.".into());
    }
    if !(stuff.across_layers > 0.0 && stuff.across_layers <= 1.0) {
        return Err(
            "The material's strength across the layers must be a fraction of its strength along them: above 0, no more than 1."
                .into(),
        );
    }
    let weakest = stuff.strength_mpa * stuff.across_layers;
    if mesh.tris.is_empty() {
        return Err("There is no solid to check.".into());
    }
    if mesh.verts.iter().flatten().any(|v| !v.is_finite()) {
        return Err("The model has corners that are not proper numbers.".into());
    }
    let tris: Vec<[[f64; 3]; 3]> = (0..mesh.tris.len())
        .map(|t| mesh.corners(t).map(|p| p.map(|v| v as f64)))
        .collect();
    let (lo, hi) = mesh.bounds();
    let size = [0, 1, 2].map(|k| (hi[k] - lo[k]) as f64);
    let mid = [0, 1, 2].map(|k| (hi[k] as f64 + lo[k] as f64) / 2.0);
    let thinnest = size[0].min(size[1]).min(size[2]);
    if thinnest <= 0.0 {
        return Err("The model is flat. The stress check needs a closed solid.".into());
    }
    let longest = size[0].max(size[1]).max(size[2]);

    // The cells. They are centred on the part, so a symmetric part stays
    // symmetric, and their size is nudged until the part's thinnest side is
    // a whole number of them: nothing sways a plate's stiffness like its
    // thickness. Then they are coarsened until they fit.
    let asked = s.cells.clamp(4, 2000) as f64;
    let mut h = longest / asked;
    if thinnest < 0.999 * h {
        let needed = (longest / thinnest).ceil();
        return Err(if needed <= 2000.0 {
            format!(
                "The part is thinner than one cell. Use at least {needed:.0} cells along its longest side."
            )
        } else {
            "The part is too thin for this check: its longest side is more than 2000 times its thinnest."
                .into()
        });
    }
    h = thinnest / (thinnest / h).round();
    let finest = h;
    let too_many = |count: usize, most: usize| (count as f64 / most as f64).cbrt().max(1.002);
    let (mut grid, leaks, filled) = loop {
        let n = size.map(|v| ((v / h).round() as usize).max(1));
        let points = n.iter().map(|n| n + 3).product::<usize>();
        if points > MAX_LATTICE {
            h *= too_many(points, MAX_LATTICE);
        } else {
            let (grid, leaks) = Grid::fill(&tris, mid, n, h);
            let filled = grid.cells().count();
            if filled <= MAX_SOLID {
                break (grid, leaks, filled);
            }
            h *= too_many(filled, MAX_SOLID);
        }
        if thinnest >= h {
            h = thinnest / (thinnest / h).floor();
        }
    };
    if h > finest * 1.001 {
        notes.push(format!(
            "The cells were coarsened from {:.0} to {:.0} along the longest side: {} million cells of solid, or {} million of solid and air together, is the most this check takes on.",
            longest / finest,
            longest / h,
            MAX_SOLID / 1_000_000,
            MAX_LATTICE / 1_000_000
        ));
    }
    if thinnest < 0.999 * h {
        return Err(format!(
            "The part is too thin for this check: it is {thinnest:.2} mm at its thinnest, and there are too many cells in it unless they are {h:.2} mm or larger."
        ));
    }
    if filled == 0 {
        return Err("The part is thinner than one cell everywhere. Use more cells.".into());
    }
    if leaks > 0 {
        notes.push(
            "The mesh is not closed everywhere, so parts of the model may be missing.".into(),
        );
    }
    let ratio = filled as f64 * h.powi(3) / mesh.volume().abs().max(1e-30);
    if ratio < 0.25 && leaks == 0 {
        return Err("The part is mostly thinner than one cell. Use more cells.".into());
    }
    if (ratio - 1.0).abs() > 0.03 {
        let (more, thick, stiff) = if ratio > 1.0 {
            ("more", "thick", "stiff")
        } else {
            ("less", "thin", "soft")
        };
        notes.push(format!(
            "The cells are coarse for this shape: the part as checked has {:.0}% {more} volume than the model. Its walls are about that much too {thick}, and where they bend they read up to three times that too {stiff}. Use more cells.",
            (ratio - 1.0).abs() * 100.0
        ));
    }

    if s.holds.is_empty() {
        return Err(
            "Nothing holds the part, so the first push would send it flying. Say where it is fixed: the floor it stands on, or a box around the place."
                .into(),
        );
    }
    let pinned = grid.pinned(&s.holds)?;
    let kept = grid.firm(&pinned);
    let left = kept.iter().filter(|k| **k).count();
    if left == 0 {
        return Err(
            "The part is only held at one spot or along one line, so it could still swing about it. Hold a wider patch."
                .into(),
        );
    }
    if left < filled {
        notes.push(format!(
            "{:.1}% of the part is not joined face to face to anything that is held firmly, and was left out.",
            (filled - left) as f64 / filled as f64 * 100.0
        ));
    }
    grid.solid = kept;
    let grid = grid;

    // Number the corners in use.
    let mut id = vec![NONE; grid.solid.len()];
    for l in grid.cells() {
        for a in 0..8 {
            id[l + grid.corner(a)] = 0;
        }
    }
    let mut at = Vec::new();
    for (l, id) in id.iter_mut().enumerate().filter(|(_, id)| **id == 0) {
        *id = at.len() as u32;
        at.push(l as u32);
    }
    let around: Vec<u8> = at
        .iter()
        .map(|l| {
            (0..8)
                .map(|a| (grid.solid[*l as usize - grid.corner(a)] as u8) << a)
                .sum()
        })
        .collect();
    let held: Vec<bool> = at.iter().map(|l| pinned[*l as usize]).collect();

    let brick = Brick::new(stuff.poisson);
    let stride = [0, 1, 2].map(|k| grid.corner(1 << k) as isize);
    let near = std::array::from_fn(|q| {
        (0..3)
            .map(|k| (q as isize / 3isize.pow(k as u32) % 3 - 1) * stride[k])
            .sum()
    });
    let mut stencil = vec![[[0.0; 81]; 3]; 256];
    for (cells, k) in stencil.iter_mut().enumerate() {
        for a in (0..8).filter(|a| cells >> a & 1 == 1) {
            for b in 0..8 {
                let q: usize = (0..3)
                    .map(|k| ((b >> k & 1) + 1 - (a >> k & 1)) * 3usize.pow(k as u32))
                    .sum();
                for i in 0..3 {
                    for j in 0..3 {
                        k[i][3 * q + j] +=
                            stuff.stiffness_mpa * h * brick.stiff[3 * a + i][3 * b + j];
                    }
                }
            }
        }
    }
    let net = Net {
        grid: &grid,
        id,
        at,
        around,
        held,
        near,
        stencil,
    };

    // The forces on the corners, in newtons.
    let mut f = vec![0.0; 3 * net.at.len()];
    let mut pushed = vec![false; net.at.len()];
    let skin: Vec<(u32, u8)> = grid
        .cells()
        .flat_map(|l| (0..6).map(move |side| (l, side)))
        .filter(|(l, side)| !grid.solid[grid.beyond(*l, *side)])
        .map(|(l, side)| (l as u32, side as u8))
        .collect();
    // How much of the surface the cells follow in steps, and how many cells
    // the walls are thick: the run of solid straight in from each open side,
    // and of all those runs the middle one.
    let stepped = skin
        .iter()
        .filter(|(l, side)| grid.stepped(*l as usize, *side as usize))
        .count();
    let mut runs: Vec<u32> = skin
        .iter()
        .map(|(l, side)| {
            let (mut l, mut run) = (*l as usize, 0);
            while grid.solid[l] {
                run += 1;
                l = grid.beyond(l, *side as usize ^ 1);
            }
            run
        })
        .collect();
    let middle = runs.len() / 2;
    let thick = *runs.select_nth_unstable(middle).1;
    if stepped * 10 > skin.len() && thick < 10 {
        notes.push(format!(
            "About {:.0}% of the surface is slanted or curved, which the cells follow in steps, and the walls are about {thick} {} thick. Stepped walls that thin can read 10 to 30% too soft or too stiff, and a curved wall of 1 cell far worse. Use more cells.",
            stepped as f64 / skin.len() as f64 * 100.0,
            if thick == 1 { "cell" } else { "cells" }
        ));
    }
    for (i, load) in s.loads.iter().enumerate() {
        match load {
            Load::Force {
                at,
                newtons,
                spread_mm,
            } => {
                if at.iter().chain(newtons).any(|v| !v.is_finite()) {
                    return Err(format!(
                        "Load {}, a push, needs proper numbers for where it is and how hard.",
                        i + 1
                    ));
                }
                let away: Vec<f64> = skin
                    .iter()
                    .map(|(l, side)| {
                        let p = grid.face(*l as usize, *side as usize);
                        (0..3)
                            .map(|k| (p[k] - at[k] as f64).powi(2))
                            .sum::<f64>()
                            .sqrt()
                    })
                    .collect();
                // Always at least the nearest bit of surface.
                let nearest = away.iter().copied().fold(f64::MAX, f64::min);
                let reach = (*spread_mm as f64).max(nearest + 1e-6 * h);
                let share = 0.25 / away.iter().filter(|d| **d <= reach).count() as f64;
                for ((l, side), _) in skin.iter().zip(&away).filter(|(_, d)| **d <= reach) {
                    for n in net.face(*l as usize, *side as usize) {
                        for k in 0..3 {
                            f[3 * n + k] += share * newtons[k] as f64;
                        }
                        pushed[n] = true;
                    }
                }
                if nearest > (*spread_mm as f64).max(2.0 * h) {
                    notes.push(format!(
                        "Load {} pushes at a point {nearest:.1} mm away from the part. It was put on the nearest bit of surface.",
                        i + 1
                    ));
                }
            }
            Load::Weight { g } => {
                if !(stuff.density_g_cm3.is_finite() && stuff.density_g_cm3 > 0.0 && g.is_finite())
                {
                    return Err(format!(
                        "Load {}, the part's weight, needs a material with a density above zero.",
                        i + 1
                    ));
                }
                // Grams per cm3 are millionths of a kilogram per mm3.
                let each = stuff.density_g_cm3 * 1e-6 * h.powi(3) * GRAVITY * g / 8.0;
                for l in grid.cells() {
                    for n in net.cell(l) {
                        f[3 * n + 2] -= each;
                    }
                }
            }
        }
    }
    if let Some(wind) = &wind {
        let flow = wind.field;
        if flow.data.len() != flow.dims.iter().product::<usize>()
            || !(flow.cell.is_finite() && flow.cell > 0.0 && wind.pascals.is_finite())
        {
            return Err("The wind's flow is not a proper grid of cells.".into());
        }
        let mut reached = false;
        for (l, side) in &skin {
            let (l, side) = (*l as usize, *side as usize);
            let (axis, out) = (side / 2, if side % 2 == 1 { 1.0 } else { -1.0 });
            // The pressure is read in the middle of the empty cell outside.
            let mut p = grid.centre(l);
            p[axis] += out * h;
            let mut cell = Some(0);
            for k in (0..3).rev() {
                let g = ((p[k] - flow.origin[k] as f64) / flow.cell as f64).round();
                let inside = g >= 0.0 && g < flow.dims[k] as f64;
                cell = cell
                    .filter(|_| inside)
                    .map(|c| c * flow.dims[k] + g as usize);
            }
            let Some(cell) = cell else { continue };
            reached = true;
            // Pascals on mm2 are millionths of a newton; pressure pushes in.
            let share = -out * flow.data[cell][3] as f64 * wind.pascals * h * h * 1e-6 / 4.0;
            for n in net.face(l, side) {
                f[3 * n + axis] += share;
            }
        }
        if !reached {
            return Err(
                "The wind's flow does not reach the part. Run the wind tunnel on this part first."
                    .into(),
            );
        }
    }
    if f.iter().all(|v| *v == 0.0) {
        return Err("Nothing pushes on the part. Give it a push, its own weight or wind.".into());
    }
    let mut load_n = [0.0; 3];
    for v in f.chunks_exact(3) {
        for k in 0..3 {
            load_n[k] += v[k];
        }
    }

    let (x, steps, settled) = net.solve(&f, cancel, progress)?;

    // What the holds push back with: the pull of the cells on the held
    // corners, less what was pushed straight onto them. At the other corners
    // pull and push should cancel; the solver's own tally of that is not
    // taken on trust.
    let pulls: Vec<[f64; 3]> = (0..net.at.len())
        .into_par_iter()
        .map(|n| net.pull(n, &x))
        .collect();
    let mut held_n = [0.0; 3];
    let (mut over, mut load) = (0.0, 0.0);
    for (n, pull) in pulls.iter().enumerate() {
        for k in 0..3 {
            let off = pull[k] - f[3 * n + k];
            if net.held[n] {
                held_n[k] += off;
            } else {
                over += off * off;
                load += f[3 * n + k] * f[3 * n + k];
            }
        }
    }
    let settled = settled && over <= (10.0 * TOLERANCE).powi(2) * load;
    if !settled {
        notes.push(format!(
            "The answer had not settled after {steps} steps, so do not rely on it. Long parts with thin walls take the most steps, and fewer cells take fewer."
        ));
    }
    let (mut max_move, mut max_move_at) = (0.0, 0);
    for (n, v) in x.chunks_exact(3).enumerate() {
        let moved = dot(v, v).sqrt();
        if moved > max_move {
            (max_move, max_move_at) = (moved, n);
        }
    }
    if max_move > 0.1 * longest {
        notes.push(
            "The part moves by more than a tenth of its size. That is further than this check is good for: it takes every movement to be small."
                .into(),
        );
    }

    // Each cell's movement and stress. The stress is read in the middle of
    // the cell and in the middle of each side that is open to the air, where
    // a wall that bends is worked hardest; the largest counts. A side with a
    // step beside it is left out: the step is a notch the real part does not
    // have, and next to it the stress reads a third or more too high.
    let n = grid.m.map(|m| m - 3);
    let place = |i: usize| {
        ((i / (n[0] * n[1]) + 1) * grid.m[1] + i / n[0] % n[1] + 1) * grid.m[0] + i % n[0] + 1
    };
    let data: Vec<[f32; 4]> = (0..n[0] * n[1] * n[2])
        .into_par_iter()
        .map(|i| {
            let l = place(i);
            if !grid.solid[l] {
                return [0.0; 4];
            }
            let mut u = [0.0; 24];
            for (a, c) in net.cell(l).iter().enumerate() {
                u[3 * a..3 * a + 3].copy_from_slice(&x[3 * c..3 * c + 3]);
            }
            let mut worst = 0f64;
            let flat = |side: usize| !grid.solid[grid.beyond(l, side)] && !grid.stepped(l, side);
            for (spot, strain) in brick.strain.iter().enumerate() {
                if spot == 0 || flat(spot - 1) {
                    let e = strain.map(|row| dot(&row, &u) / h);
                    worst = worst.max(stuff.stiffness_mpa * von_mises(stress_of(e, stuff.poisson)));
                }
            }
            let mean = [0, 1, 2].map(|k| (0..8).map(|a| u[3 * a + k]).sum::<f64>() / 8.0);
            [mean[0] as f32, mean[1] as f32, mean[2] as f32, worst as f32]
        })
        .collect();
    // Right at a hold or under a push at a point the stress is a quirk of
    // holding and pushing at exact corners, so those cells do not count.
    let mut clear: Option<(f32, usize)> = None;
    let mut quirk = (0f32, 0);
    for (i, d) in data.iter().enumerate() {
        let l = place(i);
        if !grid.solid[l] {
            continue;
        }
        if net.cell(l).iter().any(|c| net.held[*c] || pushed[*c]) {
            if d[3] > quirk.0 {
                quirk = (d[3], l);
            }
        } else if clear.is_none_or(|c| d[3] > c.0) {
            clear = Some((d[3], l));
        }
    }
    let (max_stress, max_stress_at) = match clear {
        Some(clear) => {
            if quirk.0 > clear.0 {
                notes.push(format!(
                    "Right at the holds and under the pushes the stress reads up to {} MPa. That comes from holding and pushing at exact points and is left out of the highest stress.",
                    figures(quirk.0 as f64)
                ));
            }
            clear
        }
        None => {
            notes.push(
                "Every cell touches a hold or a push, so the highest stress is read right there, where it is not to be trusted. Use more cells."
                    .into(),
            );
            quirk
        }
    };
    let max_stress = max_stress as f64;
    if stuff.across_layers < 1.0 {
        notes.push(format!(
            "The part is taken as solid all through and as strong as {} is across its layers, {} MPa. Printed with sparse infill it is weaker and bends more.",
            stuff.name,
            figures(weakest)
        ));
    }
    progress(1.0);
    let report = Report {
        max_move_mm: max_move,
        max_move_at: grid.point(net.at[max_move_at] as usize).map(|v| v as f32),
        max_stress_mpa: max_stress,
        max_stress_at: grid.centre(max_stress_at).map(|v| v as f32),
        safety: weakest / max_stress.max(weakest * 1e-6),
        load_n,
        held_n,
        grid: n,
        cell_mm: h,
        steps,
        settled,
        seconds: clock.elapsed().as_secs_f64(),
        notes,
    };
    let field = Field {
        origin: grid.centre(grid.corner(7)).map(|v| v as f32),
        cell: h as f32,
        dims: n,
        data,
    };
    Ok((report, field))
}
