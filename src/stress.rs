//! Will a part hold, and how far does it bend? A closed mesh, or several that
//! meet, is held in some places and pushed in others, and this works out how
//! far every bit of it moves and how hard its material is worked. The pushes
//! are forces, turning pushes, pressure, a pin in a hole, a push carried from
//! further off, its own weight, spinning, speeding up, the wind from the wind
//! tunnel, and heat (`crate::heat`).
//!
//! `deep` is the whole check as the app runs it: three grids, how far off the
//! answer may be, several parts, screws, prints, repeated loads and yielding.
//! `run` and `run_with` are one grid of one part. Shaking (`vibrate`,
//! `campbell`), buckling, bursting and `fatigue` work on simpler cells of
//! their own (`cells`, `solve`, `modes`, `life`).
//!
//! How the check works:
//! - The part is cut into cubic cells. A cell the surface runs through counts
//!   for just the material in it, added up along lines that end on the true
//!   surface (the finite cell method), so slanted and curved walls are not
//!   stairs. At most 150 thousand cells: past that they are made larger and
//!   the report says so.
//! - Each cell is a second order brick with 20 places that move (`quad`), so
//!   one cell through a wall bends as it should. The empty part of a cut cell
//!   keeps a ten thousandth of the stiffness, which keeps slivers calm.
//! - The movements are found by conjugate gradients until a hundred millionth
//!   of the load is left over, helped by coarser guesses (`solid`).
//! - Pushes, pressure and wind act on the true surface. Holds and joints tie
//!   the surface down with stiff springs. A part that nothing holds is
//!   allowed if its loads balance.
//! - Stress (von Mises) is read from the smooth curve that fits the best
//!   places of a cell and its neighbours, in the cells and on the true
//!   surface. Cells that touch a hold or a push at a point do not count
//!   towards the highest stress.
//! - The material stretches in proportion to the pull on it, and every
//!   movement is taken to be small. Past yield the answer stops being true,
//!   and `check` says how much of the part that is and, by Neuber's rule, how
//!   far the worst spot stretches.
//! - Parts that touch (`join`) press, open and rub: which bits do is found by
//!   trying until nothing changes. Screws are springs that are tightened
//!   first. Prints (`layers`) are softer inside their walls and weaker across
//!   their layers. How often a load is taken is in `wear`.
//!
//! How far to trust it. The published benchmarks (`bench`, run with the other
//! tests), with cells counted along the longest side:
//!
//! | Benchmark                                    | Cells   | Stress or movement there |
//! |----------------------------------------------|---------|--------------------------|
//! | NAFEMS LE1, elliptic membrane                | 33, 66  | -2.4%, -0.5%             |
//! | NAFEMS LE10, thick plate                     | 16, 32  | -2.5%, -2.7%             |
//! | NAFEMS LE11, cylinder, taper and sphere, hot | 16, 32  | -1.5%, -2.7%             |
//! | Cook's membrane, movement of the tip         | 17, 33  | -0.4%, -0.3%             |
//! | Curved beam (Golovin), inside, outside       | 32      | +0.2%, -0.4%             |
//! | Thin cylinder under pressure (Lame), highest | 20, 40  | +1.9%, +0.9%             |
//! | Thin tilted ring, spinning (Timoshenko)      | 30, 60  | +1.2%, +0.5%             |
//! | Hole in a pulled plate (Howland)             | 100     | -3.1%                    |
//!
//! The thin cylinder and the ring have one cell or less through the wall.
//! Bars are 100 mm long and 10 mm thick, held at one end and pushed across at
//! the other; the hole is 8 mm across (`tests/stress.rs`, run it with
//! `--include-ignored` to see these again):
//!
//! | Case                       | Cells through it | Movement                   | Stress                     |
//! |----------------------------|------------------|----------------------------|----------------------------|
//! | Square bar                 | 2, 4, 8, 16      | -1.3%, -0.9%, -0.8%, -0.7% | -2.5%, -1.2%, -0.6%, -0.3% |
//! | The same tilted 20 degrees | 2, 4, 8, 16      | -0.3%, -0.6%, -0.5%, -0.5% | -2.4%, -7.3%, 0.0%, -0.7%  |
//! | The same tilted 45 degrees | 2, 4, 8, 16      | -0.9%, 0.0%, -0.4%, -0.4%  | -5.3%, -0.1%, -4.6%, 0.0%  |
//! | Round bar                  | 2, 4, 8, 16      | -1.5%, +0.3%, +0.4%, +0.4% | -0.8%, +0.9%, +1.0%, +1.0% |
//! | Tube 40 across, wall 3     | 0.6, 1.2, 2.4    | +6.2%, +6.3%, +6.4%        | 0.0%, 0.0%, +0.1%          |
//! | Tube 20 across, wall 1, rim pushed in | 1, 2  | -0.7%, 0.0%                |                            |
//! | Hole in a pulled plate     | 4, 8, 16 across  |                            | -17%, -2.8%, +2.0%         |
//!
//! The tilted bars' stress is highest right at an edge, and the nearest place
//! read is up to half a cell inside it: that is what jumps about. The tube
//! settles 6% from the beam formula, a poor one for a tube this short and
//! wide. The rim is against the same tube with 4 cells through its wall.
//!
//! | Case                                       | Against       | Out by                  |
//! |--------------------------------------------|---------------|-------------------------|
//! | Spinning disc: middle, rim, edge of a hole | Timoshenko    | 0.0%, +1.1%, +0.5%      |
//! | Thick tube under pressure, bore            | Lame          | +0.4%                   |
//! | Bar turned by a torque                     | Saint-Venant  | +0.6%                   |
//! | Warmed bar held at both ends, 10, 5 and 2.5 mm thick | E a dT | +2.8%, +1.5%, +0.9%  |
//! | Bar bowed by heat across it                | beam          | 0.0%                    |
//! | Speed at which a disc bursts               | its section   | +0.2%                   |
//! | Held bar's first four frequencies          | beam          | +0.3%, 0.0%, 0.0%, -1.0% |
//! | Clamped and free plates, 2 cells thick     | Leissa        | -0.7% to -0.1%          |
//! | Spinning blade, and the speed it is hit at | beam          | +0.1% to +0.3%, +0.2%   |
//! | Column that buckles, square and round      | Euler         | +0.2%, -0.6%            |
//!
//! The bar held at both ends is held all over its end faces, which cannot
//! spread sideways, and the textbook leaves that out.
//!
//! So movement is within about 1% and stress within about 3%, on straight,
//! slanted, curved and thin walls alike. What needs care:
//! - A hole or a notch wants 8 cells across it for that, and with 4 its peak
//!   reads 17% low. The error from the three grids shows it.
//! - That error is a good guide and no bound: on a twisted bar 0.6% out it
//!   said 0.2%.
//! - A sharp inside corner has no highest stress: it grows with the number of
//!   cells. `deep` finds such corners by their shape, withholds the figure and
//!   gives the one a little way off.
//! - Curves are as round as the mesh. A bore of 10 mm radius from the app has
//!   52 flat sides, and cells finer than those find the stress at the corners
//!   between them, 2 to 5% above that of a round bore.
//! - Gaps narrower than two cells can close up. The report says so.
//! - Uneven heat leaves up to 1% of false stress in cells the surface cuts.
//!
//! Joints, screws and prints are checked against sums by hand
//! (`tests/strength.rs`), and nothing here against a real part. What the
//! formulas take for granted is taken here too: real thin shells buckle at a
//! quarter to a half of the load given here, `burst` and `fatigue` are
//! handbook rules (Robinson with 0.85, Goodman), a screw's thread is not
//! checked, and nothing damps the shaking, so it says where a part rings and
//! not how hard.
//!
//! Speed: 150 thousand cells, a solid cube, take 234 steps and 15 s, and a
//! cup with a thin wall 572 steps and 45 s, on 4 cores of a busy machine.
use crate::heat;
use crate::mesh::Mesh;
use brick::{Shape, Six, Tables, stress_of, von_mises};
use cells::{Cells, FULL, Joints, NONE, P, Patch, weight};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use solve::{Extra, Grips, Net, dot};
use std::sync::atomic::AtomicBool;

#[cfg(test)]
mod bench;
pub(crate) mod brick;
pub(crate) mod cells;
mod check;
mod deep;
mod join;
mod layers;
mod life;
mod loads;
mod modes;
mod quad;
pub mod setup;
mod solid;
mod solve;
mod study;
mod wear;

pub use deep::deep;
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
        format!(
            "There is no figure for how much {} expands with heat.",
            m.name
        )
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
    /// The surface in the box that faces this way (out of the part).
    Face {
        lo: [f32; 3],
        hi: [f32; 3],
        facing: [f32; 3],
    },
    /// The surface can slide along itself but not move in or out: it lies
    /// against something smooth, or the part is cut there where it is the
    /// mirror image of its other half.
    Slide {
        lo: [f32; 3],
        hi: [f32; 3],
        #[serde(default)]
        facing: Option<[f32; 3]>,
    },
    /// The surface is moved by this much, and held there.
    Moved {
        lo: [f32; 3],
        hi: [f32; 3],
        #[serde(default)]
        facing: Option<[f32; 3]>,
        mm: [f32; 3],
    },
    /// The surface rests on something that gives: so many newtons for each mm,
    /// all of it together, the same every way.
    Spring {
        lo: [f32; 3],
        hi: [f32; 3],
        #[serde(default)]
        facing: Option<[f32; 3]>,
        n_per_mm: f64,
    },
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
    /// Pressure on the surface in a box that faces one way.
    Press {
        lo: [f32; 3],
        hi: [f32; 3],
        #[serde(default)]
        facing: Option<[f32; 3]>,
        pascals: f64,
    },
    /// A push and a turn carried to the surface in a box, as if by something
    /// stiff fixed to it. `at` is where the push acts, which may be far off
    /// the part; none is the middle of the surface.
    Carry {
        lo: [f32; 3],
        hi: [f32; 3],
        #[serde(default)]
        facing: Option<[f32; 3]>,
        #[serde(default)]
        at: Option<[f32; 3]>,
        #[serde(default)]
        newtons: [f32; 3],
        #[serde(default)]
        newton_metres: [f32; 3],
    },
    /// A pin or a shaft in the hole in this box, pushed this way: it presses
    /// on the half of the hole it is pushed against.
    Bearing {
        lo: [f32; 3],
        hi: [f32; 3],
        newtons: [f32; 3],
    },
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
    /// What else came out: part by part, joint by joint, how long it lasts.
    pub more: setup::More,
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

impl Material {
    fn check(&self) -> Result<(), String> {
        if !(self.stiffness_mpa.is_finite() && self.stiffness_mpa > 0.0) {
            return Err("The material's stiffness must be above zero.".into());
        }
        if !(0.0..=0.49).contains(&self.poisson) {
            return Err("The material's Poisson's ratio must be between 0 and 0.49.".into());
        }
        if !(self.strength_mpa.is_finite() && self.strength_mpa > 0.0) {
            return Err("The material's strength must be above zero.".into());
        }
        if !(self.across_layers > 0.0 && self.across_layers <= 1.0) {
            return Err(
                "The material's strength across the layers must be a fraction of its strength along them: above 0, no more than 1."
                    .into(),
            );
        }
        Ok(())
    }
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
fn small<const N: usize, const M: usize>(
    mut a: [[f64; N]; N],
    mut b: [[f64; M]; N],
) -> [[f64; M]; N] {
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

/// Given a cell and the stress there in each of the answers: how bad that is,
/// and anything else worth keeping.
type Judge<'a, T> = &'a (dyn Fn(usize, &[Six]) -> (f64, T) + Sync);

/// A part cut into cells, ready to be pushed.
struct Part<'a> {
    s: &'a Settings,
    options: &'a Options<'a>,
    cells: Cells,
    joints: Joints,
    /// The corners that cannot move, the springs on held surface that the
    /// lattice does not follow, and the corners of cells with such springs.
    held: Vec<bool>,
    grips: Grips,
    gripped: Vec<bool>,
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
}

/// How the part moves for one set of loads.
struct Answer {
    x: Vec<f64>,
    settled: bool,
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
        stuff.check()?;
        let mut cells = Cells::new(mesh, s.cells, &mut notes)?;
        let (lo, hi) = mesh.bounds();
        let longest = (0..3).map(|k| (hi[k] - lo[k]) as f64).fold(0.0, f64::max);
        if s.holds.is_empty() && !loose {
            return Err(NOTHING_HOLDS.into());
        }
        let (pinned, springs) = pinned(&cells, &s.holds)?;
        let kept = if s.holds.is_empty() {
            whole_pieces(&cells)
        } else {
            firm(&cells, &pinned, &springs)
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
        let mut gripped = vec![false; joints.at.len()];
        let mut grips = Grips::default();
        // So stiff that a held spot gives by a hundredth of what a cell does.
        let hard = 100.0 * stuff.stiffness_mpa / cells.grid.h;
        for p in springs.iter().filter(|p| cells.solid(p.cell as usize)) {
            let l = p.cell as usize;
            if grips.of.is_empty() {
                grips.of = vec![NONE; joints.cells.len()];
            }
            let of = &mut grips.of[joints.number[l] as usize];
            if *of == NONE {
                *of = grips.list.len() as u32;
                grips.list.push([[0.0; 8]; 8]);
                joints
                    .of(&cells.grid, l)
                    .iter()
                    .for_each(|n| gripped[*n] = true);
            }
            let k = &mut grips.list[*of as usize];
            let at = cells.grid.local(l, p.at.map(|v| v as f64));
            for a in 0..8 {
                for b in 0..8 {
                    k[a][b] += hard * p.area as f64 * weight(a, at) * weight(b, at);
                }
            }
        }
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
            grips,
            gripped,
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
            for (c, (t, mean)) in warm.iter().enumerate() {
                let warm = heat.hot.at(*mean);
                // What holds a cell stays as much stiffer than the cell.
                if let Some(of) = part.grips.of.get(c).filter(|of| **of != NONE) {
                    let grip = &mut part.grips.list[*of as usize];
                    grip.iter_mut().flatten().for_each(|v| *v *= warm.stiffness);
                }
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
    fn net(&self, mut extra: Extra) -> Net<'_> {
        extra.grips = self.grips.clone();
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

    /// The forces of all loads on the corners, in newtons.
    fn push(&self, loads: &[Load], notes: &mut Vec<String>) -> Result<Push, String> {
        let corners = self.joints.at.len();
        let mut f = vec![0.0; 3 * corners];
        let mut pushed = vec![false; corners];
        let mut pressed = vec![false; corners];
        loads::check(&[&self.cells], loads)?;
        for spot in loads::surface(&self.cells, loads, &|_| true, notes)? {
            let touched = if spot.pushed {
                &mut pushed
            } else {
                &mut pressed
            };
            self.put(&spot.patch, spot.force, &mut f, touched);
        }
        let pull = loads::pull(loads)?;
        if pull.any {
            let pulls = self.everywhere(|p| pull.at(p));
            let body = self.weigh(&self.masses()?, &pulls);
            f.iter_mut().zip(body).for_each(|(f, b)| *f += b);
        }
        if let Some(wind) = &self.options.wind {
            self.blow(wind, &mut f, &mut pressed)?;
        }
        Ok(Push { f, pushed, pressed })
    }

    /// The wind's pressure, straight in on all of the surface.
    fn blow(&self, wind: &Wind, f: &mut [f64], pressed: &mut [bool]) -> Result<(), String> {
        for spot in blown(&self.cells, wind)? {
            self.put(&spot.patch, spot.force, f, pressed);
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
        let (mut x, _, settled) = net.solve(&push.f, TOLERANCE, cancel, progress)?;
        // Where nothing holds, pull and push should cancel; the solver's own
        // tally of that is not taken on trust.
        let pulls: Vec<P> = (0..self.joints.at.len())
            .into_par_iter()
            .map(|n| net.pull(n, &x))
            .collect();
        let (mut over, mut load) = (0.0, 0.0);
        for (n, pull) in pulls.iter().enumerate().filter(|p| !self.held[p.0]) {
            for k in 0..3 {
                over += (pull[k] - push.f[3 * n + k]).powi(2);
                load += push.f[3 * n + k].powi(2);
            }
        }
        let settled = settled && over <= (10.0 * TOLERANCE).powi(2) * load;
        if self.s.holds.is_empty() {
            // Where a loose part ends up means nothing: take off how it moved
            // and turned as a whole.
            let grid = &self.cells.grid;
            let ways =
                self.rigid(grid.centre(grid.place(grid.dims().iter().product::<usize>() / 2)));
            let own = std::array::from_fn(|a| std::array::from_fn(|b| dot(&ways[a], &ways[b])));
            let off: [[f64; 1]; 6] = std::array::from_fn(|a| [dot(&ways[a], &x)]);
            for (way, by) in ways.iter().zip(small(own, off)) {
                for (x, w) in x.iter_mut().zip(way) {
                    *x -= by[0] * w;
                }
            }
        }
        Ok(Answer { x, settled })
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
                let own =
                    (kind != FULL).then(|| self.tables.shape(&self.cells.moments[kind as usize]));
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
        judge: Judge<T>,
    ) -> Vec<(f64, T)> {
        let grid = &self.cells.grid;
        let cells = &self.cells;
        let full = self.tables.shape(&cells.moments[0]);
        let cut = self
            .joints
            .cells
            .iter()
            .any(|l| cells.shape[*l as usize] != FULL);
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

    /// The cell where `number` is largest among those that touch no hold and
    /// no push at a point, and the largest among those that do.
    fn worst(&self, pushed: &[bool], number: impl Fn(usize) -> f64) -> [Option<(f64, usize)>; 2] {
        let [mut clear, mut quirk]: [Option<(f64, usize)>; 2] = [None; 2];
        for (c, l) in self.joints.cells.iter().enumerate() {
            let own = self.joints.of(&self.cells.grid, *l as usize);
            let touches = own
                .iter()
                .any(|n| self.held[*n] || self.gripped[*n] || pushed[*n]);
            let best = if touches { &mut quirk } else { &mut clear };
            let v = number(c);
            if best.is_none_or(|b| v > b.0) {
                *best = Some((v, c));
            }
        }
        [clear, quirk]
    }

    fn middle(&self, cell: usize) -> [f32; 3] {
        self.cells
            .grid
            .centre(self.joints.cells[cell] as usize)
            .map(|v| v as f32)
    }
}

const FIRM_ONLY: &str = "Vibration, folding and bursting only take firm holds: the floor, or a box. Holds that slide, give or move are for the stress check.";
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

/// The wind's pressure, straight in on all of the surface.
fn blown(cells: &Cells, wind: &Wind) -> Result<Vec<loads::Spot>, String> {
    let flow = wind.field;
    if flow.data.len() != flow.dims.iter().product::<usize>()
        || !(flow.cell.is_finite() && flow.cell > 0.0 && wind.pascals.is_finite())
    {
        return Err("The wind's flow is not a proper grid of cells.".into());
    }
    let mut reached = false;
    let mut spots = Vec::new();
    // The pressure is read half a cell out from the surface.
    let out = 0.5 * cells.grid.h.max(flow.cell as f64);
    for patch in &cells.skin {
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
            spots.push(loads::Spot {
                patch: *patch,
                force: patch.normal.map(|v| v as f64 * by),
                pushed: false,
            });
        }
    }
    if !reached {
        return Err(
            "The wind's flow does not reach the part. Run the wind tunnel on this part first."
                .into(),
        );
    }
    Ok(spots)
}

/// What the holds stop from moving: lattice points inside the part, and the
/// bits of its surface that those do not hold.
fn pinned(cells: &Cells, holds: &[Hold]) -> Result<(Vec<bool>, Vec<Patch>), String> {
    let grid = &cells.grid;
    // A corner is in the part if it belongs to whole cells alone.
    let mut in_use = vec![false; grid.points()];
    let mut whole = vec![true; grid.points()];
    for l in cells.list() {
        let l = l as usize;
        for a in 0..8 {
            in_use[l + grid.corner(a)] = true;
            whole[l + grid.corner(a)] &= cells.shape[l] == FULL;
        }
    }
    let lowest = cells
        .skin
        .iter()
        .map(|p| p.at[2] as f64)
        .fold(f64::MAX, f64::min);
    let mut pinned = vec![false; grid.points()];
    let mut springs = Vec::new();
    for (i, hold) in holds.iter().enumerate() {
        let (lo, hi) = match hold {
            Hold::Floor => ([f64::MIN; 3], [f64::MAX, f64::MAX, lowest + 1.001 * grid.h]),
            Hold::Box { lo, hi } => (lo.map(|v| v as f64), hi.map(|v| v as f64)),
            _ => return Err(FIRM_ONLY.into()),
        };
        let within =
            |p: P, slack: f64| (0..3).all(|k| p[k] >= lo[k] - slack && p[k] <= hi[k] + slack);
        let grip = |slack: f64| -> Vec<bool> {
            (0..in_use.len())
                .into_par_iter()
                .map(|l| in_use[l] && whole[l] && within(grid.point(l), slack))
                .collect()
        };
        let mut found = grip(1e-3 * grid.h);
        // The surface in the box is held where it is, whatever the lattice.
        // No spring where all corners are held anyway.
        let mut surface = cells.inside(lo, hi);
        surface.retain(|p| {
            let l = p.cell as usize;
            (0..8).any(|a| !found[l + grid.corner(a)])
        });
        if surface.is_empty() && !found.contains(&true) {
            // The box falls between the lattice's points: take the nearest.
            found = grip(grid.h / 2.0);
        }
        if surface.is_empty() && !found.contains(&true) {
            return Err(format!(
                "Hold {} touches no part of the model. Move it onto the part.",
                i + 1
            ));
        }
        for (pinned, found) in pinned.iter_mut().zip(found) {
            *pinned |= found;
        }
        springs.extend(surface);
    }
    Ok((pinned, springs))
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

/// The cells that are held firmly. A piece is kept if what is held of it is
/// not all in one line: a loose piece would drift off, one joined to the rest
/// by an edge alone would swing, and so would one held at a single spot.
fn firm(cells: &Cells, pinned: &[bool], springs: &[Patch]) -> Vec<bool> {
    let grid = &cells.grid;
    let mut kept = vec![false; grid.points()];
    let mut own = vec![NONE; grid.points()];
    let pieces = pieces(cells);
    let mut points: Vec<Vec<P>> = vec![Vec::new(); pieces.len()];
    for (i, piece) in pieces.iter().enumerate() {
        for l in piece {
            own[*l] = i as u32;
            let corners = (0..8).map(|a| *l + grid.corner(a));
            points[i].extend(corners.filter(|l| pinned[*l]).map(|l| grid.point(l)));
        }
    }
    for p in springs {
        points[own[p.cell as usize] as usize].push(p.at.map(|v| v as f64));
    }
    for (piece, points) in pieces.iter().zip(&points) {
        let Some(a) = points.first() else { continue };
        let from = |p: &P| [0, 1, 2].map(|k| p[k] - a[k]);
        let far = points
            .iter()
            .map(from)
            .max_by(|p, q| length(*p).total_cmp(&length(*q)));
        let far = far.unwrap_or([0.0; 3]);
        let least = 1e-3 * grid.h * length(far);
        if points.iter().any(|p| length(cross(far, from(p))) > least) {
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
    check::run(mesh, s, options, cancel, progress)
}
