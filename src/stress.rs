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
use crate::heat;
use crate::mesh::Mesh;
use brick::{Shape, Six, Tables, stress_of, von_mises};
use cells::{Cells, FULL, Joints, NONE, P, Patch, weight};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use solve::{Extra, Net, dot};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub(crate) mod brick;
pub(crate) mod cells;
mod life;
mod modes;
mod solve;
mod study;

pub use life::{Burst, Endurance, Life, burst, endurance, fatigue, lasts};
pub use modes::{Buckling, Campbell, Crossing, Modes, Rotor, buckling, campbell, vibrate};
pub use study::grid_study;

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
    const POISSON: [(&str, f64); 15] = [
        ("aluminium", 0.33),
        ("stainless", 0.29),
        ("cast iron", 0.26),
        ("inconel", 0.29),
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

/// What a material does at one temperature.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Warm {
    pub celsius: f64,
    /// The share of its stiffness and strength at 20 C that it still has.
    pub stiffness: f64,
    pub strength: f64,
    /// How much longer it gets for each degree above 20 C, on the way from
    /// there to here.
    pub expansion: f64,
}

/// What heat does to a material.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hot {
    /// The temperature at which the part, held as it is, has no stress in it.
    pub rest_c: f64,
    /// Coolest first. In between it goes in straight lines.
    pub table: Vec<Warm>,
    /// Hotter than this there are no figures, and the last ones are used.
    pub limit_c: f64,
}

/// What heat does to a material from the app's list. An error if the list has
/// no figure for how much it expands. Where it has none for how soft and weak
/// it gets, the figures for 20 C are used and `limit_c` says up to where that
/// is fair.
pub fn hot(name: &str, rest_c: f64) -> Result<Hot, String> {
    let m = crate::engineering::material(name)
        .ok_or_else(|| format!("There is no material called \"{name}\"."))?;
    let expansion = m.heat.expansion.ok_or_else(|| {
        format!("There is no figure for how much {} expands with heat.", m.name)
    })?;
    let mut table: Vec<Warm> = m
        .hot
        .iter()
        .map(|h| Warm {
            celsius: h.celsius,
            stiffness: h.stiffness,
            strength: h.strength,
            expansion: h.expansion.unwrap_or(expansion),
        })
        .collect();
    let limit_c = table.last().map_or(50.0, |h| h.celsius);
    if table.is_empty() {
        table.push(Warm {
            celsius: 20.0,
            stiffness: 1.0,
            strength: 1.0,
            expansion,
        });
    }
    Ok(Hot {
        rest_c,
        table,
        limit_c,
    })
}

impl Hot {
    /// The figures at a temperature.
    pub fn at(&self, celsius: f64) -> Warm {
        let next = self.table.partition_point(|w| w.celsius <= celsius);
        if next == 0 || next == self.table.len() {
            let end = self.table[next.saturating_sub(1)];
            return Warm { celsius, ..end };
        }
        let (a, b) = (self.table[next - 1], self.table[next]);
        let t = (celsius - a.celsius) / (b.celsius - a.celsius);
        let mix = |a: f64, b: f64| a + t * (b - a);
        Warm {
            celsius,
            stiffness: mix(a.stiffness, b.stiffness),
            strength: mix(a.strength, b.strength),
            expansion: mix(a.expansion, b.expansion),
        }
    }

    /// How much longer than at rest it is, as a fraction.
    fn swell(&self, celsius: f64) -> f64 {
        let long = |c: f64| self.at(c).expansion * (c - 20.0);
        long(celsius) - long(self.rest_c)
    }

    fn check(&self) -> Result<(), String> {
        let fine = |w: &Warm| {
            w.celsius.is_finite()
                && w.expansion.is_finite()
                && w.stiffness.is_finite()
                && w.stiffness > 0.0
                && w.strength.is_finite()
                && w.strength > 0.0
        };
        if self.table.is_empty()
            || !self.table.iter().all(fine)
            || self.table.windows(2).any(|w| w[0].celsius >= w[1].celsius)
            || !self.rest_c.is_finite()
        {
            return Err("What heat does to the material must be a list of proper numbers, coolest first, with stiffness and strength above zero.".into());
        }
        Ok(())
    }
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
    /// Spinning about a line through `centre`: the part pulls outwards on
    /// itself.
    Spin {
        axis: [f32; 3],
        centre: [f32; 3],
        rpm: f64,
    },
    /// A turning push, right-handed about the way it points, spread over the
    /// surface within `spread_mm` of a point.
    Torque {
        at: [f32; 3],
        newton_metres: [f32; 3],
        spread_mm: f32,
    },
    /// Pressure straight in on all of the surface inside a box. Below zero it
    /// sucks.
    Pressure {
        lo: [f32; 3],
        hi: [f32; 3],
        pascals: f64,
    },
    /// The part itself speeds up by this much, so its mass hangs back: a push
    /// of minus mass times this all through it. Its weight is a load apart.
    Accelerate { m_s2: [f64; 3] },
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Cells along the part's longest side.
    pub cells: u32,
    pub material: Material,
    /// Where it is held. With none, the loads must balance each other.
    pub holds: Vec<Hold>,
    pub loads: Vec<Load>,
}

/// Wind on the part: the flow from `cfd::run` and the wind's dynamic pressure
/// in pascals (half density times speed squared).
#[derive(Clone, Copy)]
pub struct Wind<'a> {
    pub field: &'a crate::cfd::Field,
    pub pascals: f64,
}

/// The part's temperatures from `heat::run`, and what they do to what it is
/// made of.
#[derive(Clone)]
pub struct Heat<'a> {
    pub field: &'a heat::Field,
    pub hot: Hot,
}

/// What a check can take in besides its settings.
#[derive(Clone, Default)]
pub struct Options<'a> {
    pub wind: Option<Wind<'a>>,
    pub heat: Option<Heat<'a>>,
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
    /// print, its strength across the layers) over the highest stress; with
    /// heat, the least of that over all cells, each at its own temperature.
    /// Below 1 the part gives. Never reads above a million.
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
    /// How far off the movement and the stress may be because the cells are
    /// not finer, in percent. Only `grid_study` can tell.
    pub move_error: Option<f64>,
    pub stress_error: Option<f64>,
    /// Which numbers not to rely on, each "name: why".
    pub withheld: Vec<String>,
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

/// The solver stops when the forces left over are this small beside the load.
const TOLERANCE: f64 = 1e-8;
/// Standard gravity, mm/s2.
const GRAVITY: f64 = 9806.65;

/// A number to three figures that count.
fn figures(v: f64) -> String {
    let decimals = (2.0 - v.abs().log10().floor()).clamp(0.0, 9.0);
    format!("{v:.*}", decimals as usize)
}

fn cross(a: P, b: P) -> P {
    [0, 1, 2].map(|k| a[(k + 1) % 3] * b[(k + 2) % 3] - a[(k + 2) % 3] * b[(k + 1) % 3])
}

fn length(v: P) -> f64 {
    dot(&v, &v).sqrt()
}

/// The unit vector along an axis that was asked for.
fn along(axis: [f32; 3]) -> Result<P, String> {
    let axis = axis.map(|v| v as f64);
    let size = length(axis);
    if size.is_finite() && size > 0.0 {
        Ok(axis.map(|v| v / size))
    } else {
        Err("The line it spins about must point somewhere.".into())
    }
}

/// Solve a small set of equations, by the largest pivot. A direction with
/// nothing in it gets nothing.
fn small<const N: usize, const M: usize>(mut a: [[f64; N]; N], mut b: [[f64; M]; N]) -> [[f64; M]; N] {
    let size = (0..N).map(|i| a[i][i].abs()).fold(0.0, f64::max);
    let mut used = [false; N];
    let mut order = [usize::MAX; N];
    for c in 0..N {
        let best = (0..N)
            .filter(|r| !used[*r])
            .max_by(|x, y| a[*x][c].abs().total_cmp(&a[*y][c].abs()));
        let Some(p) = best.filter(|p| a[*p][c].abs() > 1e-12 * size) else {
            continue;
        };
        used[p] = true;
        order[c] = p;
        for r in (0..N).filter(|r| *r != p) {
            let by = a[r][c] / a[p][c];
            for k in 0..N {
                a[r][k] -= by * a[p][k];
            }
            for k in 0..M {
                b[r][k] -= by * b[p][k];
            }
        }
    }
    std::array::from_fn(|c| {
        let p = order[c];
        if p == usize::MAX {
            [0.0; M]
        } else {
            b[p].map(|v| v / a[p][c])
        }
    })
}

/// A part cut into cells, ready to be pushed.
struct Part<'a> {
    s: &'a Settings,
    options: &'a Options<'a>,
    cells: Cells,
    joints: Joints,
    held: Vec<bool>,
    tables: Tables,
    /// For each shape of cell, its stiffness.
    stiff: Vec<Box<[[f64; 24]; 24]>>,
    /// For each cell, the share of its stiffness and strength that heat
    /// leaves, and its swelling: even, and along x, y and z. Empty when cold.
    soft: Vec<f64>,
    weak: Vec<f64>,
    swell: Vec<[f64; 4]>,
    longest: f64,
    notes: Vec<String>,
    withheld: Vec<String>,
}

/// The forces on the corners.
struct Push {
    f: Vec<f64>,
    /// The corners with a push at a point on them.
    pushed: Vec<bool>,
    /// The corners with any force on the surface.
    pressed: Vec<bool>,
    /// The forces added up, the swelling from heat left out.
    total: P,
}

/// How the part moves for one set of loads.
struct Answer {
    x: Vec<f64>,
    steps: usize,
    settled: bool,
    held_n: P,
}

/// The stress in the middle of a cell's material, and how it changes across
/// the cell, MPa.
struct Local {
    middle: Six,
    slope: [Six; 3],
}

impl<'a> Part<'a> {
    /// `loose` allows a part that nothing holds.
    fn new(
        mesh: &Mesh,
        s: &'a Settings,
        options: &'a Options<'a>,
        loose: bool,
    ) -> Result<Part<'a>, String> {
        let mut notes = Vec::new();
        let mut withheld = Vec::new();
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
        let mut cells = Cells::new(mesh, s.cells, &mut notes)?;
        let (lo, hi) = mesh.bounds();
        let longest = (0..3).map(|k| (hi[k] - lo[k]) as f64).fold(0.0, f64::max);
        if s.holds.is_empty() && !loose {
            return Err(NOTHING_HOLDS.into());
        }
        let pinned = pinned(&cells, &s.holds)?;
        let kept = if s.holds.is_empty() {
            whole_pieces(&cells)
        } else {
            firm(&cells, &pinned)
        };
        let before = cells.volume;
        cells.keep(&kept);
        if cells.volume == 0.0 {
            return Err(
                "The part is only held at one spot or along one line, so it could still swing about it. Hold a wider patch."
                    .into(),
            );
        }
        if cells.volume < 0.9999 * before {
            let out = (1.0 - cells.volume / before) * 100.0;
            notes.push(if s.holds.is_empty() {
                format!("{out:.1}% of the part is not joined face to face to its largest piece, and was left out.")
            } else {
                format!("{out:.1}% of the part is not joined face to face to anything that is held firmly, and was left out.")
            });
        }
        let joints = Joints::new(&cells);
        let held = joints.at.iter().map(|l| pinned[*l as usize]).collect();
        let tables = Tables::new(stuff.poisson);
        let stiff = cells
            .moments
            .par_iter()
            .map(|m| tables.shape(m).stiff)
            .collect();
        let mut part = Part {
            s,
            options,
            cells,
            joints,
            held,
            tables,
            stiff,
            soft: Vec::new(),
            weak: Vec::new(),
            swell: Vec::new(),
            longest,
            notes: Vec::new(),
            withheld: Vec::new(),
        };
        if let Some(heat) = &options.heat {
            heat.hot.check()?;
            let grid = &part.cells.grid;
            let warm: Vec<([f64; 8], f64)> = part
                .joints
                .cells
                .par_iter()
                .map(|l| {
                    let l = *l as usize;
                    let t: [f64; 8] =
                        std::array::from_fn(|a| heat.field.at(grid.point(l + grid.corner(a))));
                    (t, t.iter().sum::<f64>() / 8.0)
                })
                .collect();
            if warm.iter().any(|(_, t)| !t.is_finite()) {
                return Err("The part's temperatures are not proper numbers.".into());
            }
            for (t, mean) in &warm {
                let warm = heat.hot.at(*mean);
                part.soft.push(warm.stiffness);
                part.weak.push(warm.strength);
                let e = t.map(|t| heat.hot.swell(t));
                let mut swell = [e.iter().sum::<f64>() / 8.0, 0.0, 0.0, 0.0];
                for (a, e) in e.iter().enumerate() {
                    for k in 0..3 {
                        swell[k + 1] += if a >> k & 1 == 1 { e / 8.0 } else { -e / 8.0 };
                    }
                }
                part.swell.push(swell);
            }
            let hottest = warm.iter().map(|w| w.1).fold(f64::MIN, f64::max);
            if hottest > heat.hot.limit_c {
                withheld.push(format!(
                    "safety: the part reaches {hottest:.0} C, and there are no figures for {} above {:.0} C. It is weaker than this says.",
                    stuff.name, heat.hot.limit_c
                ));
            }
        }
        (part.notes, part.withheld) = (notes, withheld);
        Ok(part)
    }

    /// The cells joined up, with what else they answer to.
    fn net(&self, extra: Extra) -> Net<'_> {
        Net::new(
            &self.cells.grid,
            &self.joints,
            &self.cells.shape,
            &self.stiff,
            self.s.material.stiffness_mpa * self.cells.grid.h,
            &self.soft,
            &self.held,
            extra,
        )
    }

    /// Tonnes per mm3: with N and mm, that gives seconds.
    fn density(&self) -> Result<f64, String> {
        let density = self.s.material.density_g_cm3;
        if density.is_finite() && density > 0.0 {
            Ok(density * 1e-9)
        } else {
            Err("Weight, spinning, speeding up and vibration need a material with a density above zero.".into())
        }
    }

    /// For each shape of cell, how its mass is shared by its corners, tonnes.
    fn masses(&self) -> Result<Vec<[[f64; 8]; 8]>, String> {
        let each = self.density()? * self.cells.grid.h.powi(3);
        Ok(self
            .cells
            .moments
            .par_iter()
            .map(|m| brick::mass(m).map(|row| row.map(|v| v * each)))
            .collect())
    }

    /// The part's mass times something given at every corner.
    fn weigh(&self, mass: &[[[f64; 8]; 8]], v: &[f64]) -> Vec<f64> {
        let (joints, grid) = (&self.joints, &self.cells.grid);
        let mut out = vec![0.0; v.len()];
        out.par_chunks_mut(3).enumerate().for_each(|(n, out)| {
            let l = joints.at[n] as usize;
            for a in (0..8).filter(|a| joints.around[n] >> a & 1 == 1) {
                let l = l - grid.corner(a);
                let m = &mass[self.cells.shape[l] as usize][a];
                for (b, to) in joints.of(grid, l).into_iter().enumerate() {
                    (0..3).for_each(|k| out[k] += m[b] * v[3 * to + k]);
                }
            }
        });
        out
    }

    /// Something worked out from where each corner is.
    fn everywhere(&self, f: impl Fn(P) -> P + Sync) -> Vec<f64> {
        let grid = &self.cells.grid;
        self.joints
            .at
            .par_iter()
            .flat_map_iter(|l| f(grid.point(*l as usize)))
            .collect()
    }

    /// Put a force on a spot of surface: shared by its cell's corners.
    fn put(&self, patch: &Patch, force: P, f: &mut [f64], touched: &mut [bool]) {
        let (l, grid) = (patch.cell as usize, &self.cells.grid);
        let p = grid.local(l, patch.at.map(|v| v as f64));
        for (a, n) in self.joints.of(grid, l).into_iter().enumerate() {
            let share = weight(a, p);
            (0..3).for_each(|k| f[3 * n + k] += share * force[k]);
            touched[n] = true;
        }
    }

    /// The surface within reach of a push, always at least a spot about a cell
    /// across.
    fn spot(&self, at: P, spread: f64, name: &str, notes: &mut Vec<String>) -> Vec<Patch> {
        let h = self.cells.grid.h;
        let found = self.cells.near(at, spread);
        let area: f64 = found.iter().map(|p| p.area as f64).sum();
        if area > 0.1 * h * h {
            return found;
        }
        let (at, off) = self.cells.nearest(at);
        if off > spread.max(2.0 * h) {
            notes.push(format!(
                "{name} at a point {off:.1} mm away from the part. It was put on the nearest bit of surface."
            ));
        }
        let mut reach = (0.5 * h).max(spread);
        loop {
            let found = self.cells.near(at, reach);
            if !found.is_empty() || reach > 4.0 * self.longest {
                return found;
            }
            reach *= 2.0;
        }
    }

    /// The forces of all loads on the corners, in newtons.
    fn push(&self, loads: &[Load], notes: &mut Vec<String>) -> Result<Push, String> {
        let corners = self.joints.at.len();
        let mut f = vec![0.0; 3 * corners];
        let mut pushed = vec![false; corners];
        let mut pressed = vec![false; corners];
        let mass = loads
            .iter()
            .any(|l| matches!(l, Load::Weight { .. } | Load::Spin { .. } | Load::Accelerate { .. }))
            .then(|| self.masses())
            .transpose()?;
        let mass = mass.unwrap_or_default();
        // The pull on each corner's share of the mass, mm/s2.
        let mut pull = vec![[0.0; 3]; 1];
        let mut spins: Vec<(P, P, f64)> = Vec::new();
        for (i, load) in loads.iter().enumerate() {
            let odd = |what: &str| Err(format!("Load {}, {what}", i + 1));
            match load {
                Load::Force {
                    at,
                    newtons,
                    spread_mm,
                } => {
                    if at.iter().chain(newtons).any(|v| !v.is_finite()) {
                        return odd("a push, needs proper numbers for where it is and how hard.");
                    }
                    let name = format!("Load {} pushes", i + 1);
                    let spot =
                        self.spot(at.map(|v| v as f64), (*spread_mm as f64).max(0.0), &name, notes);
                    let area: f64 = spot.iter().map(|p| p.area as f64).sum();
                    for p in &spot {
                        let share = p.area as f64 / area;
                        self.put(p, newtons.map(|v| v as f64 * share), &mut f, &mut pushed);
                    }
                }
                Load::Torque {
                    at,
                    newton_metres,
                    spread_mm,
                } => {
                    if at.iter().chain(newton_metres).any(|v| !v.is_finite()) {
                        return odd("a turning push, needs proper numbers for where it is and how hard.");
                    }
                    let name = format!("Load {} turns", i + 1);
                    let spot =
                        self.spot(at.map(|v| v as f64), (*spread_mm as f64).max(0.0), &name, notes);
                    let area: f64 = spot.iter().map(|p| p.area as f64).sum();
                    let place = |p: &Patch| p.at.map(|v| v as f64);
                    let mut middle = [0.0; 3];
                    for p in &spot {
                        let at = place(p);
                        (0..3).for_each(|k| middle[k] += p.area as f64 / area * at[k]);
                    }
                    // Each bit pushes as if the spot were a disc being turned.
                    let from = |p: &Patch| {
                        let at = place(p);
                        [0, 1, 2].map(|k| at[k] - middle[k])
                    };
                    let mut hard = [[0.0; 3]; 3];
                    for p in &spot {
                        let r = from(p);
                        for a in 0..3 {
                            hard[a][a] += p.area as f64 * dot(&r, &r);
                            (0..3).for_each(|b| hard[a][b] -= p.area as f64 * r[a] * r[b]);
                        }
                    }
                    let turn = small(hard, newton_metres.map(|v| [v as f64 * 1000.0]));
                    let turn = turn.map(|v| v[0]);
                    for p in &spot {
                        let push = cross(turn, from(p)).map(|v| v * p.area as f64);
                        self.put(p, push, &mut f, &mut pushed);
                    }
                }
                Load::Pressure { lo, hi, pascals } => {
                    if lo.iter().chain(hi).any(|v| v.is_nan()) || !pascals.is_finite() {
                        return odd("a pressure, needs proper numbers for where it is and how hard.");
                    }
                    let slack = 0.01 * self.cells.grid.h as f32;
                    let mut any = false;
                    for p in &self.cells.skin {
                        if (0..3).all(|k| p.at[k] >= lo[k] - slack && p.at[k] <= hi[k] + slack) {
                            any = true;
                            // Pascals on mm2 are millionths of a newton.
                            let by = -pascals * 1e-6 * p.area as f64;
                            self.put(p, p.normal.map(|v| v as f64 * by), &mut f, &mut pressed);
                        }
                    }
                    if !any {
                        return odd("a pressure, has none of the part's surface in its box.");
                    }
                }
                Load::Weight { g } => {
                    if !g.is_finite() {
                        return odd("the part's weight, needs a proper number of g.");
                    }
                    pull[0][2] -= GRAVITY * g;
                }
                Load::Accelerate { m_s2 } => {
                    if m_s2.iter().any(|v| !v.is_finite()) {
                        return odd("speeding up, needs proper numbers.");
                    }
                    (0..3).for_each(|k| pull[0][k] -= 1000.0 * m_s2[k]);
                }
                Load::Spin { axis, centre, rpm } => {
                    if !rpm.is_finite() || centre.iter().any(|v| !v.is_finite()) {
                        return odd("spinning, needs proper numbers.");
                    }
                    spins.push((
                        along(*axis)?,
                        centre.map(|v| v as f64),
                        (rpm * std::f64::consts::PI / 30.0).powi(2),
                    ));
                }
            }
        }
        if !mass.is_empty() {
            let pulls = self.everywhere(|p| {
                let mut a = pull[0];
                for (axis, centre, fast) in &spins {
                    let r = [0, 1, 2].map(|k| p[k] - centre[k]);
                    let up = dot(&r, axis);
                    (0..3).for_each(|k| a[k] += fast * (r[k] - up * axis[k]));
                }
                a
            });
            let body = self.weigh(&mass, &pulls);
            f.iter_mut().zip(body).for_each(|(f, b)| *f += b);
        }
        if let Some(wind) = &self.options.wind {
            self.blow(wind, &mut f, &mut pressed)?;
        }
        let mut total = [0.0; 3];
        for v in f.chunks_exact(3) {
            (0..3).for_each(|k| total[k] += v[k]);
        }
        Ok(Push {
            f,
            pushed,
            pressed,
            total,
        })
    }

    /// The wind's pressure, straight in on all of the surface.
    fn blow(&self, wind: &Wind, f: &mut [f64], pressed: &mut [bool]) -> Result<(), String> {
        let flow = wind.field;
        if flow.data.len() != flow.dims.iter().product::<usize>()
            || !(flow.cell.is_finite() && flow.cell > 0.0 && wind.pascals.is_finite())
        {
            return Err("The wind's flow is not a proper grid of cells.".into());
        }
        let mut reached = false;
        // The pressure is read half a cell out from the surface.
        let out = 0.5 * self.cells.grid.h.max(flow.cell as f64);
        for patch in &self.cells.skin {
            let mut cell = Some(0);
            for k in (0..3).rev() {
                let p = patch.at[k] as f64 + out * patch.normal[k] as f64;
                let g = ((p - flow.origin[k] as f64) / flow.cell as f64).round();
                let inside = g >= 0.0 && g < flow.dims[k] as f64;
                cell = cell
                    .filter(|_| inside)
                    .map(|c| c * flow.dims[k] + g as usize);
            }
            let Some(cell) = cell else { continue };
            reached = true;
            let by = -flow.data[cell][3] as f64 * wind.pascals * 1e-6 * patch.area as f64;
            if by != 0.0 {
                self.put(patch, patch.normal.map(|v| v as f64 * by), f, pressed);
            }
        }
        if !reached {
            return Err(
                "The wind's flow does not reach the part. Run the wind tunnel on this part first."
                    .into(),
            );
        }
        Ok(())
    }

    /// The forces with which the part swells against itself in the heat.
    fn swelling(&self) -> Vec<f64> {
        let (joints, grid) = (&self.joints, &self.cells.grid);
        let mut f = vec![0.0; 3 * joints.at.len()];
        if self.swell.is_empty() {
            return f;
        }
        let shapes: Vec<[[f64; 24]; 4]> = self
            .cells
            .moments
            .par_iter()
            .map(|m| self.tables.shape(m).swell)
            .collect();
        let by = self.s.material.stiffness_mpa * grid.h * grid.h;
        for (c, l) in joints.cells.iter().enumerate() {
            let l = *l as usize;
            let shape = &shapes[self.cells.shape[l] as usize];
            for (a, n) in joints.of(grid, l).into_iter().enumerate() {
                for k in 0..3 {
                    let push: f64 = (0..4).map(|j| self.swell[c][j] * shape[j][3 * a + k]).sum();
                    f[3 * n + k] += by * self.soft[c] * push;
                }
            }
        }
        f
    }

    /// Make the forces on a part that nothing holds balance, by letting it
    /// speed up a little as a whole. They must nearly do so already.
    fn balance(&self, push: &mut Push, notes: &mut Vec<String>) -> Result<(), String> {
        let mass = self.masses()?;
        let grid = &self.cells.grid;
        let middle = grid.centre(grid.place(grid.dims().iter().product::<usize>() / 2));
        let ways = self.rigid(middle);
        let heavy: Vec<Vec<f64>> = ways.iter().map(|w| self.weigh(&mass, w)).collect();
        let inertia: [[f64; 6]; 6] =
            std::array::from_fn(|a| std::array::from_fn(|b| dot(&ways[a], &heavy[b])));
        let off: [[f64; 1]; 6] = std::array::from_fn(|a| [dot(&ways[a], &push.f)]);
        let size: f64 = push.f.chunks_exact(3).map(|f| dot(f, f).sqrt()).sum();
        let arm = self.longest / 2.0;
        let worst = (0..6)
            .map(|a| off[a][0].abs() / if a < 3 { 1.0 } else { arm })
            .fold(0.0, f64::max)
            / size.max(1e-300);
        if worst > 0.05 {
            return Err(NOTHING_HOLDS.into());
        }
        if worst > 0.001 {
            notes.push(format!(
                "Nothing holds the part and the loads are {:.1}% out of balance. The rest was taken up by letting the whole part speed up a little.",
                worst * 100.0
            ));
        }
        let speed = small(inertia, off);
        for (heavy, speed) in heavy.iter().zip(speed) {
            for (f, h) in push.f.iter_mut().zip(heavy) {
                *f -= speed[0] * h;
            }
        }
        Ok(())
    }

    /// The six ways to move without changing shape.
    fn rigid(&self, middle: P) -> [Vec<f64>; 6] {
        std::array::from_fn(|w| {
            self.everywhere(|p| {
                let mut unit = [0.0; 3];
                unit[w % 3] = 1.0;
                if w < 3 {
                    unit
                } else {
                    cross(unit, [0, 1, 2].map(|k| p[k] - middle[k]))
                }
            })
        })
    }

    /// Everything the settings put on the part, balanced if nothing holds it.
    fn all_loads(&self, loads: &[Load], notes: &mut Vec<String>) -> Result<Push, String> {
        let mut push = self.push(loads, notes)?;
        if self.s.holds.is_empty() {
            self.balance(&mut push, notes)?;
        }
        for (f, s) in push.f.iter_mut().zip(self.swelling()) {
            *f += s;
        }
        Ok(push)
    }

    fn solve(
        &self,
        net: &Net,
        push: &Push,
        cancel: &AtomicBool,
        progress: &(dyn Fn(f32) + Sync),
    ) -> Result<Answer, String> {
        let (mut x, steps, settled) = net.solve(&push.f, TOLERANCE, cancel, progress)?;
        // What the holds push back with: the pull of the cells on the held
        // corners, less what was pushed straight onto them. At the other
        // corners pull and push should cancel; the solver's own tally of that
        // is not taken on trust.
        let pulls: Vec<P> = (0..self.joints.at.len())
            .into_par_iter()
            .map(|n| net.pull(n, &x))
            .collect();
        let mut held_n = [0.0; 3];
        let (mut over, mut load) = (0.0, 0.0);
        for (n, pull) in pulls.iter().enumerate() {
            for k in 0..3 {
                let off = pull[k] - push.f[3 * n + k];
                if self.held[n] {
                    held_n[k] += off;
                } else {
                    over += off * off;
                    load += push.f[3 * n + k].powi(2);
                }
            }
        }
        let settled = settled && over <= (10.0 * TOLERANCE).powi(2) * load;
        if self.s.holds.is_empty() {
            // Where a loose part ends up means nothing: take off how it moved
            // and turned as a whole.
            let grid = &self.cells.grid;
            let ways = self.rigid(grid.centre(grid.place(grid.dims().iter().product::<usize>() / 2)));
            let own = std::array::from_fn(|a| std::array::from_fn(|b| dot(&ways[a], &ways[b])));
            let off: [[f64; 1]; 6] = std::array::from_fn(|a| [dot(&ways[a], &x)]);
            for (way, by) in ways.iter().zip(small(own, off)) {
                for (x, w) in x.iter_mut().zip(way) {
                    *x -= by[0] * w;
                }
            }
        }
        Ok(Answer {
            x,
            steps,
            settled,
            held_n,
        })
    }

    /// The strain put on a cell's corners and by heat, as a stress at places
    /// in it, MPa.
    fn stress_at(&self, shape: &Shape, c: usize, x: &[f64], places: &[P], out: &mut [Six]) {
        let (grid, l) = (&self.cells.grid, self.joints.cells[c] as usize);
        let mut u = [0.0; 24];
        for (a, n) in self.joints.of(grid, l).into_iter().enumerate() {
            (0..3).for_each(|k| u[3 * a + k] = x[3 * n + k] / grid.h);
        }
        let swell = self.swell.get(c).copied().unwrap_or([0.0; 4]);
        let by = self.s.material.stiffness_mpa * self.soft.get(c).copied().unwrap_or(1.0);
        for (p, out) in places.iter().zip(out) {
            let mut e = self.tables.strain(shape, &u, swell, *p);
            let even = swell[0] + (0..3).map(|k| swell[k + 1] * p[k]).sum::<f64>();
            (0..3).for_each(|k| e[k] -= even);
            *out = stress_of(e, self.tables.poisson).map(|s| s * by);
        }
    }

    /// The stress all through each cell, as a straight-line change.
    fn locals(&self, x: &[f64]) -> Vec<Local> {
        let full = self.tables.shape(&self.cells.moments[0]);
        (0..self.joints.cells.len())
            .into_par_iter()
            .map(|c| {
                let l = self.joints.cells[c] as usize;
                let kind = self.cells.shape[l];
                let own = (kind != FULL).then(|| self.tables.shape(&self.cells.moments[kind as usize]));
                let (heart, wide) = (self.cells.heart(l), self.width(l));
                let mut places = [heart; 7];
                for k in 0..3 {
                    places[1 + 2 * k][k] -= wide[k];
                    places[2 + 2 * k][k] += wide[k];
                }
                let mut s = [[0.0; 6]; 7];
                self.stress_at(own.as_ref().unwrap_or(&full), c, x, &places, &mut s);
                Local {
                    middle: s[0],
                    slope: std::array::from_fn(|k| {
                        std::array::from_fn(|i| {
                            (s[2 + 2 * k][i] - s[1 + 2 * k][i]) / (2.0 * wide[k].max(1e-6))
                        })
                    }),
                }
            })
            .collect()
    }

    /// How far a cell's material spreads about its middle, in the cell's own
    /// measure.
    fn width(&self, l: usize) -> P {
        let m = &self.cells.moments[self.cells.shape[l] as usize];
        let heart = self.cells.heart(l);
        [2, 6, 18]
            .iter()
            .enumerate()
            .map(|(k, i)| (m[*i] / m[0] - heart[k] * heart[k]).max(1e-6).sqrt())
            .collect::<Vec<f64>>()
            .try_into()
            .unwrap_or([0.577; 3])
    }

    /// The stress about a cell the surface cuts, as a straight-line change
    /// that fits it and its neighbours best: a cell with little in it says
    /// little that is right by itself. From the cell's centre, in cells.
    fn fitted(&self, l: usize, locals: &[Local]) -> [Six; 4] {
        let grid = &self.cells.grid;
        let mut a = [[0.0; 4]; 4];
        let mut b = [[0.0; 6]; 4];
        for q in 0..27usize {
            let step = [q % 3, q / 3 % 3, q / 9].map(|v| v as f64 - 1.0);
            let to = l + (q % 3) + (q / 3 % 3) * grid.m[0] + (q / 9) * grid.m[0] * grid.m[1];
            let to = to - 1 - grid.m[0] - grid.m[0] * grid.m[1];
            let c = self.joints.number[to];
            if c == NONE {
                continue;
            }
            let local = &locals[c as usize];
            let by = self.cells.share(to);
            let (heart, wide) = (self.cells.heart(to), self.width(to));
            let at = [
                1.0,
                step[0] + heart[0] / 2.0,
                step[1] + heart[1] / 2.0,
                step[2] + heart[2] / 2.0,
            ];
            for r in 0..4 {
                (0..4).for_each(|c| a[r][c] += by * at[r] * at[c]);
                (0..6).for_each(|i| b[r][i] += by * at[r] * local.middle[i]);
            }
            for k in 0..3 {
                let w = wide[k] / 2.0;
                a[k + 1][k + 1] += by * w * w / 3.0;
                (0..6).for_each(|i| b[k + 1][i] += by * w * w / 3.0 * local.slope[k][i] * 2.0);
            }
        }
        small(a, b)
    }

    /// Go over every cell and give what `judge` makes of the hardest place in
    /// it: it is given the stress there in each of the answers, and says how
    /// bad that is and anything else worth keeping.
    ///
    /// The places are the middle of the cell and of each of its sides that is
    /// open to the air, and the true surface where that cuts the cell. A side
    /// with a step beside it is left out: next to a sharp inside corner the
    /// stress means nothing.
    fn survey<T: Copy + Send + Sync>(
        &self,
        answers: &[&[f64]],
        pressed: &[bool],
        judge: &(dyn Fn(usize, &[Six]) -> (f64, T) + Sync),
    ) -> Vec<(f64, T)> {
        let grid = &self.cells.grid;
        let cells = &self.cells;
        let full = self.tables.shape(&cells.moments[0]);
        let cut = self.joints.cells.iter().any(|l| cells.shape[*l as usize] != FULL);
        let locals: Vec<Vec<Local>> = if cut {
            answers.iter().map(|x| self.locals(x)).collect()
        } else {
            Vec::new()
        };
        let stepped = |l: usize, side: usize| {
            let out = grid.beyond(l, side);
            (0..6)
                .filter(|other| other / 2 != side / 2)
                .any(|other| cells.solid(grid.beyond(out, other)))
        };
        (0..self.joints.cells.len())
            .into_par_iter()
            .map(|c| {
                let l = self.joints.cells[c] as usize;
                let mut best: Option<(f64, T)> = None;
                let mut try_it = |s: &[Six]| {
                    let found = judge(c, s);
                    if best.as_ref().is_none_or(|b| found.0 > b.0) {
                        best = Some(found);
                    }
                };
                if cells.shape[l] == FULL {
                    let mut places = vec![[0.0; 3]];
                    for side in 0..6 {
                        if !cells.solid(grid.beyond(l, side)) && !stepped(l, side) {
                            let mut p = [0.0; 3];
                            p[side / 2] = if side % 2 == 1 { 1.0 } else { -1.0 };
                            places.push(p);
                        }
                    }
                    let read: Vec<Vec<Six>> = answers
                        .iter()
                        .map(|x| {
                            let mut out = vec![[0.0; 6]; places.len()];
                            self.stress_at(&full, c, x, &places, &mut out);
                            out
                        })
                        .collect();
                    for p in 0..places.len() {
                        try_it(&read.iter().map(|r| r[p]).collect::<Vec<Six>>());
                    }
                } else {
                    let fits: Vec<[Six; 4]> = locals.iter().map(|s| self.fitted(l, s)).collect();
                    let read = |at: P| -> Vec<Six> {
                        let at = [1.0, at[0], at[1], at[2]];
                        fits.iter()
                            .map(|f| std::array::from_fn(|i| (0..4).map(|r| at[r] * f[r][i]).sum()))
                            .collect()
                    };
                    try_it(&read(cells.heart(l).map(|v| v / 2.0)));
                    let bare = !self.joints.of(grid, l).iter().any(|n| pressed[*n]);
                    let from = cells.skin.partition_point(|p| (p.cell as usize) < l);
                    let own = cells.skin[from..].iter();
                    for patch in own.take_while(|p| p.cell as usize == l) {
                        let p = grid.local(l, patch.at.map(|v| v as f64));
                        let mut s = read(p.map(|v| v / 2.0));
                        if bare {
                            s.iter_mut().for_each(|s| *s = bared(*s, patch.normal));
                        }
                        try_it(&s);
                    }
                }
                // There is always the middle.
                best.unwrap_or_else(|| judge(c, &vec![[0.0; 6]; answers.len()]))
            })
            .collect()
    }

    /// A field from the movements and one number for each cell.
    fn field(&self, x: &[f64], number: impl Fn(usize) -> f64 + Sync) -> Field {
        let grid = &self.cells.grid;
        let n = grid.dims();
        let data = (0..n[0] * n[1] * n[2])
            .into_par_iter()
            .map(|i| {
                let l = grid.place(i);
                let c = self.joints.number[l];
                if c == NONE {
                    return [0.0; 4];
                }
                let mut mean = [0.0; 3];
                for n in self.joints.of(grid, l) {
                    (0..3).for_each(|k| mean[k] += x[3 * n + k] / 8.0);
                }
                [
                    mean[0] as f32,
                    mean[1] as f32,
                    mean[2] as f32,
                    number(c as usize) as f32,
                ]
            })
            .collect();
        Field {
            origin: grid.centre(grid.corner(7)).map(|v| v as f32),
            cell: grid.h as f32,
            dims: n,
            data,
        }
    }

    /// The furthest any point moves, and where that is: over the corners
    /// inside the part and the true surface.
    fn furthest(&self, x: &[f64]) -> (f64, [f32; 3]) {
        let grid = &self.cells.grid;
        let mut best = (0.0, [0.0; 3]);
        let whole = |l: usize| self.cells.shape[l] == FULL;
        for (n, v) in x.chunks_exact(3).enumerate() {
            let l = self.joints.at[n] as usize;
            let around = self.joints.around[n];
            let inside = (0..8).any(|a| around >> a & 1 == 1 && whole(l - grid.corner(a)));
            let moved = length([v[0], v[1], v[2]]);
            if inside && moved > best.0 {
                best = (moved, grid.point(l).map(|v| v as f32));
            }
        }
        for patch in &self.cells.skin {
            let l = patch.cell as usize;
            if whole(l) {
                continue;
            }
            let p = grid.local(l, patch.at.map(|v| v as f64));
            let mut v = [0.0; 3];
            for (a, n) in self.joints.of(grid, l).into_iter().enumerate() {
                let share = weight(a, p);
                (0..3).for_each(|k| v[k] += share * x[3 * n + k]);
            }
            if length(v) > best.0 {
                best = (length(v), patch.at);
            }
        }
        best
    }

    /// The cell where `number` is largest among those that touch no hold and
    /// no push at a point, and the largest among those that do.
    fn worst(
        &self,
        pushed: &[bool],
        number: impl Fn(usize) -> f64,
    ) -> (Option<(f64, usize)>, Option<(f64, usize)>) {
        let (mut clear, mut quirk): (Option<(f64, usize)>, Option<(f64, usize)>) = (None, None);
        for (c, l) in self.joints.cells.iter().enumerate() {
            let own = self.joints.of(&self.cells.grid, *l as usize);
            let touches = own.iter().any(|n| self.held[*n] || pushed[*n]);
            let best = if touches { &mut quirk } else { &mut clear };
            let v = number(c);
            if best.is_none_or(|b| v > b.0) {
                *best = Some((v, c));
            }
        }
        (clear, quirk)
    }

    fn middle(&self, cell: usize) -> [f32; 3] {
        self.cells
            .grid
            .centre(self.joints.cells[cell] as usize)
            .map(|v| v as f32)
    }

    /// Whether the walls are too thin for the cells where the surface is
    /// slanted or curved, in words.
    fn coarse(&self) -> Option<String> {
        let grid = &self.cells.grid;
        let mut thick: Vec<f64> = Vec::new();
        let (mut area, mut cut) = (0.0, 0.0);
        for p in &self.cells.skin {
            area += p.area;
            let main = p.normal.iter().fold(0f32, |a, v| a.max(v.abs()));
            if main > 0.999 {
                continue;
            }
            cut += p.area;
            // Straight in from the surface, half a cell at a time.
            let mut far = 0.0;
            loop {
                let at = [0, 1, 2]
                    .map(|k| p.at[k] as f64 - (far + 0.25) * grid.h * p.normal[k] as f64);
                let i = [0, 1, 2].map(|k| ((at[k] - grid.lo[k]) / grid.h).floor());
                if far > 4.0 || (0..3).any(|k| i[k] < 0.0 || i[k] >= grid.m[k] as f64) {
                    break;
                }
                let l = (i[2] as usize * grid.m[1] + i[1] as usize) * grid.m[0] + i[0] as usize;
                if !self.cells.solid(l) || self.cells.share(l) < 0.3 && far > 0.5 {
                    break;
                }
                far += 0.5;
            }
            thick.push(far);
        }
        if cut < 0.1 * area || thick.is_empty() {
            return None;
        }
        let middle = thick.len() / 2;
        let thick = *thick.select_nth_unstable_by(middle, |a, b| a.total_cmp(b)).1;
        (thick < 2.0).then(|| {
            format!(
                "About {:.0}% of the surface is slanted or curved, and the walls there are less than 2 cells thick. The stress in them can be out by a fifth or more. Use more cells.",
                cut / area * 100.0
            )
        })
    }
}

const NOTHING_HOLDS: &str = "Nothing holds the part, so the first push would send it flying. Say where it is fixed: the floor it stands on, or a box around the place.";

/// A stress on a surface nothing presses on: no part of it can pull or rub
/// across that surface.
fn bared(s: Six, normal: [f32; 3]) -> Six {
    let n = normal.map(|v| v as f64);
    let full = [[s[0], s[3], s[5]], [s[3], s[1], s[4]], [s[5], s[4], s[2]]];
    let t = full.map(|row| dot(&row, &n));
    let out = dot(&t, &n);
    let at = |i: usize, j: usize| full[i][j] - n[i] * t[j] - t[i] * n[j] + out * n[i] * n[j];
    [at(0, 0), at(1, 1), at(2, 2), at(0, 1), at(1, 2), at(2, 0)]
}

/// The lattice points that the holds stop from moving. A box takes in the
/// corners up to half a cell outside it, and those beyond that are only there
/// for material inside it.
fn pinned(cells: &Cells, holds: &[Hold]) -> Result<Vec<bool>, String> {
    let grid = &cells.grid;
    let list = cells.list();
    let mut in_use = vec![false; grid.points()];
    let mut lowest = f64::MAX;
    for l in &list {
        let l = *l as usize;
        for a in 0..8 {
            in_use[l + grid.corner(a)] = true;
        }
    }
    for p in &cells.skin {
        lowest = lowest.min(p.at[2] as f64);
    }
    let slack = grid.h / 2.0;
    let mut pinned = vec![false; grid.points()];
    for (i, hold) in holds.iter().enumerate() {
        let within = |p: P, slack: f64| match hold {
            Hold::Floor => p[2] <= lowest + grid.h * 1.001,
            Hold::Box { lo, hi } => {
                (0..3).all(|k| p[k] >= lo[k] as f64 - slack && p[k] <= hi[k] as f64 + slack)
            }
        };
        let grips = |l: usize| {
            within(grid.point(l), slack)
                || (0..8).all(|a| {
                    let cell = l - grid.corner(a);
                    !cells.solid(cell) || {
                        let (c, heart) = (grid.centre(cell), cells.heart(cell));
                        within([0, 1, 2].map(|k| c[k] + heart[k] * slack), 0.0)
                    }
                })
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

/// The pieces of the part: cells that hang together face to face.
pub(crate) fn pieces(cells: &Cells) -> Vec<Vec<usize>> {
    let mut seen = vec![false; cells.grid.points()];
    let mut out = Vec::new();
    for start in cells.list() {
        let start = start as usize;
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut piece = vec![start];
        let mut next = 0;
        while let Some(&l) = piece.get(next) {
            next += 1;
            for side in 0..6 {
                let to = cells.grid.beyond(l, side);
                if cells.solid(to) && !seen[to] {
                    seen[to] = true;
                    piece.push(to);
                }
            }
        }
        out.push(piece);
    }
    out
}

/// The largest piece.
fn whole_pieces(cells: &Cells) -> Vec<bool> {
    let mut kept = vec![false; cells.grid.points()];
    let largest = pieces(cells).into_iter().max_by_key(|p| p.len());
    largest.into_iter().flatten().for_each(|l| kept[l] = true);
    kept
}

/// The cells that are held firmly. A piece is kept if its pinned corners are
/// not all in one line: a loose piece would drift off, one joined to the rest
/// by an edge alone would swing, and so would one held at a single spot.
fn firm(cells: &Cells, pinned: &[bool]) -> Vec<bool> {
    let grid = &cells.grid;
    let spread = |points: Vec<usize>| {
        let mut points = points.into_iter();
        let from = |a: [usize; 3], l: usize| {
            let b = grid.index(l);
            [0, 1, 2].map(|k| b[k] as i64 - a[k] as i64)
        };
        let Some(a) = points.next().map(|l| grid.index(l)) else {
            return false;
        };
        let Some(ab) = points.by_ref().map(|l| from(a, l)).find(|d| *d != [0; 3]) else {
            return false;
        };
        points.any(|l| {
            let ac = from(a, l);
            (0..3).any(|k| ab[(k + 1) % 3] * ac[(k + 2) % 3] != ab[(k + 2) % 3] * ac[(k + 1) % 3])
        })
    };
    let mut kept = vec![false; grid.points()];
    for piece in pieces(cells) {
        let corners = piece
            .iter()
            .flat_map(|l| (0..8).map(|a| *l + grid.corner(a)))
            .filter(|l| pinned[*l])
            .collect();
        if spread(corners) {
            piece.iter().for_each(|l| kept[*l] = true);
        }
    }
    kept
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
    run_with(mesh, s, &Options { wind, heat: None }, cancel, progress)
}

/// The same, with the part's temperatures as well.
pub fn run_with(
    mesh: &Mesh,
    s: &Settings,
    options: &Options,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<(Report, Field), String> {
    let clock = Instant::now();
    progress(0.0);
    let part = Part::new(mesh, s, options, true)?;
    let mut notes = part.notes.clone();
    notes.extend(part.coarse());
    let push = part.all_loads(&s.loads, &mut notes)?;
    if push.f.iter().all(|v| *v == 0.0) {
        if s.holds.is_empty() {
            return Err(NOTHING_HOLDS.into());
        }
        return Err("Nothing pushes on the part. Give it a push, its own weight or wind.".into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(solve::STOPPED.into());
    }
    let net = part.net(Extra::default());
    let answer = part.solve(&net, &push, cancel, progress)?;
    let steps = answer.steps;
    if !answer.settled {
        notes.push(format!(
            "The answer had not settled after {steps} steps, so do not rely on it. Long parts with thin walls take the most steps, and fewer cells take fewer."
        ));
    }
    let (max_move, max_move_at) = part.furthest(&answer.x);
    if max_move > 0.1 * part.longest {
        notes.push(
            "The part moves by more than a tenth of its size. That is further than this check is good for: it takes every movement to be small."
                .into(),
        );
    }

    let stress: Vec<f64> = part
        .survey(&[&answer.x], &push.pressed, &|_, s| (von_mises(s[0]), ()))
        .into_iter()
        .map(|v| v.0)
        .collect();
    // Right at a hold or under a push at a point the stress is a quirk of
    // holding and pushing at exact corners, so those cells do not count.
    let (clear, quirk) = part.worst(&push.pushed, |c| stress[c]);
    let worst = match (clear, quirk) {
        (Some(clear), quirk) => {
            if let Some(quirk) = quirk.filter(|q| q.0 > clear.0) {
                notes.push(format!(
                    "Right at the holds and under the pushes the stress reads up to {} MPa. That comes from holding and pushing at exact points and is left out of the highest stress.",
                    figures(quirk.0)
                ));
            }
            clear
        }
        (None, quirk) => {
            notes.push(
                "Every cell touches a hold or a push, so the highest stress is read right there, where it is not to be trusted. Use more cells."
                    .into(),
            );
            quirk.unwrap_or((0.0, 0))
        }
    };
    let stuff = &s.material;
    let weakest = stuff.strength_mpa * stuff.across_layers;
    // The cell worked hardest for what its heat leaves of its strength.
    let load = match part.weak.is_empty() {
        true => worst.0,
        false => {
            let (clear, quirk) = part.worst(&push.pushed, |c| stress[c] / part.weak[c]);
            clear.or(quirk).map_or(0.0, |v| v.0)
        }
    };
    if stuff.across_layers < 1.0 {
        notes.push(format!(
            "The part is taken as solid all through and as strong as {} is across its layers, {} MPa. Printed with sparse infill it is weaker and bends more.",
            stuff.name,
            figures(weakest)
        ));
    }
    let field = part.field(&answer.x, |c| stress[c]);
    progress(1.0);
    let report = Report {
        max_move_mm: max_move,
        max_move_at,
        max_stress_mpa: worst.0,
        max_stress_at: part.middle(worst.1),
        safety: weakest / load.max(weakest * 1e-6),
        load_n: push.total,
        held_n: answer.held_n,
        grid: field.dims,
        cell_mm: part.cells.grid.h,
        steps,
        settled: answer.settled,
        seconds: clock.elapsed().as_secs_f64(),
        notes,
        move_error: None,
        stress_error: None,
        withheld: part.withheld.clone(),
    };
    Ok((report, field))
}
