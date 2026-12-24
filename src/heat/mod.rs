//! How warm does a part get? Heat runs through a closed mesh from where it is
//! made or put in to where it leaves, and this works out the temperature
//! everywhere, either once nothing changes any more or step by step in time.
//! The stress check takes the answer (`stress::Heat`) for what it does to
//! the part's size, stiffness and strength.
//!
//! How it works:
//! - The part is cut into the stress check's cells: cubes, and where the
//!   surface runs through one, just the material that is in it.
//! - The temperature is found at the cells' corners and runs straight in
//!   between, by conjugate gradients.
//! - Films of air or water, glowing and fluxes act on the true surface, cut
//!   off exactly where their box ends. A fixed temperature is a film a
//!   thousand times better than one cell of the material, so it is missed by
//!   a thousandth of the change across that cell. Glowing goes with the fourth power of the temperature and is found by
//!   Newton's method, with conductivity that changes with heat along with it.
//! - In time each step is two half-implicit ones (SDIRK2), which cannot blow
//!   up however long the step is.
//!
//! How far to trust it, measured with this code against the textbook in
//! `tests/heat.rs`:
//!
//! | Case                                               | Out by            |
//! |----------------------------------------------------|-------------------|
//! | Wall between two airs, both skins                  | 0.01%             |
//! | Bar with heat put in at one end: heat, warm end    | +0.04%, +0.05%    |
//! | Round rod that makes heat, skin kept cold: middle  | -0.5%             |
//! | The same in air: middle, skin                      | 0.0%, -0.1%       |
//! | Fin in air: tip, halfway                           | -0.5%, -0.2%      |
//! | Slab cooling in air: skin, middle, 10 to 40 steps  | -0.1%, -0.05%     |
//! | Ball glowing its heat away: skin, and as it warms  | +0.1%, +0.01%     |
//! | Conductivity that rises with heat, halfway         | 0.0%              |
//!
//! So the conduction is not what limits it. What goes in is: a film's figure
//! for air is a guess that is easily out by a third, joints between parts
//! let less heat through than solid metal, and the list's conductivities are
//! typical ones. Air is not followed: warm air rising, or one film cooling
//! less because the air is warm already, are not in it. Glowing goes to
//! surroundings of one temperature, so surfaces that see each other are not
//! in it either. Melting takes no heat here. Right after a sudden change the
//! skin wants cells thinner than the layer that has warmed so far, or it
//! overshoots a little.
use crate::mesh::Mesh;
use crate::stress::brick;
use crate::stress::cells::{Cells, Joints, NONE, P, Patch, weight};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// How a material takes heat.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    /// Conductivity: temperatures in C, coolest first, each with W/(m K).
    /// In between it goes in straight lines, beyond them it stays.
    pub conductivity: Vec<[f64; 2]>,
    /// J/(kg K). Only needed to follow the temperature in time.
    pub capacity: Option<f64>,
    pub density_g_cm3: f64,
}

/// A material from the app's list. An error if the list has no figure for
/// its conductivity.
pub fn material(name: &str) -> Result<Material, String> {
    let m = crate::engineering::material(name)
        .ok_or_else(|| format!("There is no material called \"{name}\"."))?;
    let conductivity = m
        .heat
        .conductivity
        .ok_or_else(|| format!("There is no figure for how well {} conducts heat.", m.name))?;
    let mut table: Vec<[f64; 2]> = m
        .hot
        .iter()
        .filter_map(|h| h.conductivity.map(|k| [h.celsius, k]))
        .collect();
    if table.is_empty() {
        table.push([20.0, conductivity]);
    }
    Ok(Material {
        name: m.name.into(),
        conductivity: table,
        capacity: m.heat.capacity,
        density_g_cm3: m.density,
    })
}

/// Which part of the surface.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Place {
    All,
    /// All of it inside this box, mm, model axes.
    Box {
        lo: [f32; 3],
        hi: [f32; 3],
    },
}

/// What happens at the surface. Surface with nothing said about it lets no
/// heat through. Where two overlap, both count.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Surface {
    /// Kept at a temperature.
    Fixed { on: Place, celsius: f64 },
    /// Air or water of some temperature runs along it. Still air takes away 5
    /// to 10 W/(m2 K), a fan 20 to 100, water hundreds to thousands.
    Film { on: Place, w_m2k: f64, celsius: f64 },
    /// It glows at surroundings of some temperature. Emissivity is 0.05 for
    /// polished metal and 0.9 for paint, plastic and rust.
    Radiate {
        on: Place,
        emissivity: f64,
        celsius: f64,
    },
    /// Heat put in through the surface.
    Flux { on: Place, w_m2: f64 },
}

/// Heat made inside the part, spread evenly over what is in the box.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub lo: [f32; 3],
    pub hi: [f32; 3],
    pub watts: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    /// Cells along the part's longest side.
    pub cells: u32,
    pub material: Material,
    pub surfaces: Vec<Surface>,
    pub sources: Vec<Source>,
    /// How warm the part is at the start.
    pub start_c: f64,
    /// Follow it for so long, in `steps` equal steps. None: how warm it ends
    /// up when nothing changes any more.
    pub seconds: Option<f64>,
    pub steps: u32,
}

#[derive(Clone, Serialize)]
pub struct Report {
    pub max_c: f64,
    pub max_at: [f32; 3],
    pub min_c: f64,
    pub min_at: [f32; 3],
    /// Heat put in by sources and fluxes, and heat that leaves through the
    /// rest of the surface, W. The same once nothing changes any more.
    pub in_w: f64,
    pub out_w: f64,
    /// Seconds, then the coldest, the mean and the hottest temperature. Empty
    /// unless it was followed in time.
    pub history: Vec<[f32; 4]>,
    pub grid: [usize; 3],
    pub cell_mm: f64,
    pub settled: bool,
    pub seconds: f64,
    pub notes: Vec<String>,
    /// Which numbers not to rely on, each "name: why".
    pub withheld: Vec<String>,
}

/// The part's temperatures.
#[derive(Clone)]
pub struct Field {
    /// Centre of cell 0, in mm.
    pub origin: [f32; 3],
    /// Cell size in mm.
    pub cell: f32,
    pub dims: [usize; 3],
    /// The temperature of each cell, C. x runs fastest. Zero outside the
    /// part.
    pub data: Vec<f32>,
    /// The temperature at the corners of the cells, one more along each axis,
    /// carried on a little way outside the part.
    pub corners: Vec<f32>,
}

impl Field {
    /// Temperatures given by a formula over a box, `cells` along its longest
    /// side.
    pub fn of(lo: [f32; 3], hi: [f32; 3], cells: usize, f: impl Fn([f64; 3]) -> f64) -> Field {
        let size = [0, 1, 2].map(|k| (hi[k] - lo[k]).max(1e-3));
        let cell = size[0].max(size[1]).max(size[2]) / cells.max(1) as f32;
        let dims = size.map(|s| ((s / cell).ceil() as usize).max(1));
        let read = |n: [usize; 3], off: f32| {
            let mut out = Vec::with_capacity(n.iter().product());
            for z in 0..n[2] {
                for y in 0..n[1] {
                    for x in 0..n[0] {
                        let i = [x, y, z];
                        let at = [0, 1, 2].map(|k| (lo[k] + (i[k] as f32 + off) * cell) as f64);
                        out.push(f(at) as f32);
                    }
                }
            }
            out
        };
        Field {
            origin: lo.map(|v| v + cell / 2.0),
            cell,
            dims,
            data: read(dims, 0.5),
            corners: read(dims.map(|n| n + 1), 0.0),
        }
    }

    /// The temperature at a place, C. Outside the grid, that at its edge.
    pub fn at(&self, p: [f64; 3]) -> f64 {
        let mut low = [0; 3];
        let mut part = [0.0; 3];
        for k in 0..3 {
            let v = (p[k] - self.origin[k] as f64) / self.cell as f64 + 0.5;
            let v = v.clamp(0.0, self.dims[k] as f64);
            low[k] = (v as usize).min(self.dims[k] - 1);
            part[k] = 2.0 * (v - low[k] as f64) - 1.0;
        }
        let n = self.dims.map(|n| n + 1);
        (0..8)
            .map(|a| {
                let i = [0, 1, 2].map(|k| low[k] + (a >> k & 1));
                weight(a, part) * self.corners[(i[2] * n[1] + i[1]) * n[0] + i[0]] as f64
            })
            .sum()
    }
}

type Eight = [[f64; 8]; 8];

/// Stefan and Boltzmann's constant, W/(m2 K4).
const GLOW: f64 = 5.670374e-8;
const KELVIN: f64 = 273.15;
const TOLERANCE: f64 = 1e-9;
const MAX_STEPS: usize = 20_000;
const CHUNK: usize = 2048;
const STOPPED: &str = "The heat check was stopped.";

/// Heat through one bit of surface: `by` watts for each degree above
/// `celsius`, or glowing.
struct Leak {
    patch: Patch,
    by: f64,
    celsius: f64,
    glows: bool,
}

struct Body<'a> {
    s: &'a Settings,
    cells: Cells,
    joints: Joints,
    /// For each shape of cell, how it conducts (for 1 W/(m K)) and how its
    /// heat is shared by its corners (J/K).
    conduct: Vec<Eight>,
    store: Vec<Eight>,
    leaks: Vec<Leak>,
    /// Heat put in at each corner, W.
    put: Vec<f64>,
    /// For each cell, its place in the list of cells with leaks, or NONE.
    leaky: Vec<u32>,
    leaky_count: usize,
}

/// The equations at one moment: what each cell passes on for each degree.
struct Sums<'a> {
    body: &'a Body<'a>,
    /// W/(m K) in each cell.
    conductivity: Vec<f64>,
    /// So much of the stored heat counts, 1/s.
    rate: f64,
    leaks: Vec<Eight>,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.par_chunks(CHUNK)
        .zip(b.par_chunks(CHUNK))
        .map(|(a, b)| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>())
        .collect::<Vec<f64>>()
        .iter()
        .sum()
}

impl Material {
    fn at(&self, celsius: f64) -> f64 {
        let t = &self.conductivity;
        let next = t.partition_point(|w| w[0] <= celsius);
        if next == 0 || next == t.len() {
            return t[next.saturating_sub(1)][1];
        }
        let (a, b) = (t[next - 1], t[next]);
        a[1] + (celsius - a[0]) / (b[0] - a[0]) * (b[1] - a[1])
    }

    fn check(&self, in_time: bool) -> Result<(), String> {
        let t = &self.conductivity;
        if t.is_empty()
            || t.iter()
                .any(|w| !w[0].is_finite() || !w[1].is_finite() || w[1] <= 0.0)
            || t.windows(2).any(|w| w[0][0] >= w[1][0])
        {
            return Err(
                "The material's conductivity must be above zero, and listed coolest first.".into(),
            );
        }
        if in_time {
            let capacity = self.capacity.ok_or_else(|| {
                format!("There is no figure for how much heat {} holds, which following it in time needs.", self.name)
            })?;
            let fine = |v: f64| v.is_finite() && v > 0.0;
            if !fine(capacity) || !fine(self.density_g_cm3) {
                return Err("The material's heat capacity and density must be above zero.".into());
            }
        }
        Ok(())
    }
}

impl<'a> Body<'a> {
    fn new(mesh: &Mesh, s: &'a Settings, notes: &mut Vec<String>) -> Result<Body<'a>, String> {
        s.material.check(s.seconds.is_some())?;
        let mut cells = Cells::new(mesh, s.cells, notes)?;
        let h = cells.grid.h;
        let spots = |on: &Place| match on {
            Place::All => cells.skin.clone(),
            Place::Box { lo, hi } => cells.inside(lo.map(|v| v as f64), hi.map(|v| v as f64)),
        };
        // Which leaks and which heat each bit of surface has.
        let mut leaks: Vec<Leak> = Vec::new();
        let mut fluxes: Vec<(Patch, f64)> = Vec::new();
        for (i, surface) in s.surfaces.iter().enumerate() {
            let odd = |what: &str| Err(format!("Surface {}: {what}", i + 1));
            let (on, by, celsius, glows) = match surface {
                // Held by a film so good that nothing is lost across it: a
                // thousandth of what one cell of the material holds back.
                Surface::Fixed { on, celsius } => {
                    let best = s
                        .material
                        .conductivity
                        .iter()
                        .map(|w| w[1])
                        .fold(0.0, f64::max);
                    (on, 1e3 * best / (h * 1e-3), *celsius, false)
                }
                Surface::Film { on, w_m2k, celsius } => (on, *w_m2k, *celsius, false),
                Surface::Radiate {
                    on,
                    emissivity,
                    celsius,
                } => {
                    if !(0.0..=1.0).contains(emissivity) {
                        return odd("emissivity is between 0 and 1.");
                    }
                    (on, *emissivity * GLOW, *celsius, true)
                }
                Surface::Flux { on, w_m2 } => (on, *w_m2, 0.0, false),
            };
            if !by.is_finite() || !celsius.is_finite() || celsius < -KELVIN {
                return odd("needs proper numbers.");
            }
            let own = spots(on);
            if own.is_empty() {
                return odd("none of the part's surface is in its box.");
            }
            if matches!(surface, Surface::Flux { .. }) {
                fluxes.extend(own.iter().map(|p| (*p, by * p.area as f64 * 1e-6)));
            } else if by < 0.0 {
                return odd("it cannot take away less than nothing for each degree.");
            } else {
                leaks.extend(own.iter().map(|p| Leak {
                    patch: *p,
                    by: by * p.area as f64 * 1e-6,
                    celsius,
                    glows,
                }));
            }
        }
        if s.seconds.is_none() {
            // A piece that heat cannot leave has no temperature to settle at.
            let mut touched = vec![false; cells.grid.points()];
            for l in leaks.iter().filter(|l| l.by > 0.0) {
                touched[l.patch.cell as usize] = true;
            }
            let mut keep = vec![false; cells.grid.points()];
            for piece in crate::stress::pieces(&cells) {
                if piece.iter().any(|l| touched[*l]) {
                    piece.iter().for_each(|l| keep[*l] = true);
                }
            }
            let before = cells.volume;
            cells.keep(&keep);
            if cells.volume == 0.0 {
                return Err("Nothing carries heat away from the part, so it never settles. Say where it is cooled, or follow it in time.".into());
            }
            if cells.volume < 0.9999 * before {
                notes.push(format!(
                    "{:.1}% of the part is not joined to anything that is cooled or kept at a temperature, and was left out.",
                    (1.0 - cells.volume / before) * 100.0
                ));
            }
        }
        let joints = Joints::new(&cells);
        leaks.retain(|l| cells.solid(l.patch.cell as usize));
        fluxes.retain(|l| cells.solid(l.0.cell as usize));
        let mut put = vec![0.0; joints.at.len()];
        for (p, w) in &fluxes {
            let l = p.cell as usize;
            let at = cells.grid.local(l, p.at.map(|v| v as f64));
            for (a, n) in joints.of(&cells.grid, l).into_iter().enumerate() {
                put[n] += w * weight(a, at);
            }
        }
        let shares: Vec<[f64; 8]> = cells
            .moments
            .iter()
            .map(|m| brick::mass(m).map(|row| row.iter().sum()))
            .collect();
        for (i, source) in s.sources.iter().enumerate() {
            let own: Vec<usize> = joints
                .cells
                .iter()
                .map(|l| *l as usize)
                .filter(|l| {
                    let (c, heart) = (cells.grid.centre(*l), cells.heart(*l));
                    (0..3).all(|k| {
                        let p = c[k] + heart[k] * h / 2.0;
                        p >= source.lo[k] as f64 && p <= source.hi[k] as f64
                    })
                })
                .collect();
            let volume: f64 = own.iter().map(|l| cells.share(*l)).sum();
            if volume == 0.0 || !source.watts.is_finite() {
                return Err(format!(
                    "Heat source {} has none of the part in its box.",
                    i + 1
                ));
            }
            for l in own {
                let share = &shares[cells.shape[l] as usize];
                for (a, n) in joints.of(&cells.grid, l).into_iter().enumerate() {
                    put[n] += source.watts * share[a] / volume;
                }
            }
        }
        let conduct = cells
            .moments
            .par_iter()
            .map(|m| {
                let s = brick::slopes(m);
                std::array::from_fn(|a| {
                    std::array::from_fn(|b| (s[0][a][b] + s[1][a][b] + s[2][a][b]) * h * 1e-3)
                })
            })
            .collect();
        let each = s.material.density_g_cm3 * 1e-6 * h.powi(3) * s.material.capacity.unwrap_or(0.0);
        let store = cells
            .moments
            .par_iter()
            .map(|m| brick::mass(m).map(|row| row.map(|v| v * each)))
            .collect();
        let mut leaky = vec![NONE; joints.cells.len()];
        let mut leaky_count = 0;
        for leak in &leaks {
            let c = &mut leaky[joints.number[leak.patch.cell as usize] as usize];
            if *c == NONE {
                *c = leaky_count as u32;
                leaky_count += 1;
            }
        }
        Ok(Body {
            s,
            cells,
            joints,
            conduct,
            store,
            leaks,
            put,
            leaky,
            leaky_count,
        })
    }

    /// The equations about the temperatures `t`, and the heat that goes in.
    fn sums(&self, t: &[f64], rate: f64) -> (Sums<'_>, Vec<f64>) {
        let grid = &self.cells.grid;
        let conductivity = self
            .joints
            .cells
            .par_iter()
            .map(|l| {
                let own = self.joints.of(grid, *l as usize);
                self.s
                    .material
                    .at(own.iter().map(|n| t[*n]).sum::<f64>() / 8.0)
            })
            .collect();
        let mut leaks = vec![[[0.0; 8]; 8]; self.leaky_count];
        let mut heat = self.put.clone();
        for leak in &self.leaks {
            let l = leak.patch.cell as usize;
            let at = grid.local(l, leak.patch.at.map(|v| v as f64));
            let own = self.joints.of(grid, l);
            let share: [f64; 8] = std::array::from_fn(|a| weight(a, at));
            let (by, from) = if leak.glows {
                // Glowing goes with the fourth power: a straight line that
                // touches it at the temperature it has now.
                let now: f64 = (0..8).map(|a| share[a] * t[own[a]]).sum();
                let now = (now + KELVIN).max(1.0);
                let by = 4.0 * leak.by * now.powi(3);
                let out = leak.by * (now.powi(4) - (leak.celsius + KELVIN).powi(4));
                (by, by * (now - KELVIN) - out)
            } else {
                (leak.by, leak.by * leak.celsius)
            };
            let k = &mut leaks[self.leaky[self.joints.number[l] as usize] as usize];
            for a in 0..8 {
                (0..8).for_each(|b| k[a][b] += by * share[a] * share[b]);
                heat[own[a]] += share[a] * from;
            }
        }
        let sums = Sums {
            body: self,
            conductivity,
            rate,
            leaks,
        };
        (sums, heat)
    }

    /// The heat that leaves through the surface, W.
    fn lost(&self, t: &[f64]) -> f64 {
        let grid = &self.cells.grid;
        self.leaks
            .iter()
            .map(|leak| {
                let l = leak.patch.cell as usize;
                let at = grid.local(l, leak.patch.at.map(|v| v as f64));
                let own = self.joints.of(grid, l);
                let now: f64 = (0..8).map(|a| weight(a, at) * t[own[a]]).sum();
                if leak.glows {
                    leak.by * ((now + KELVIN).powi(4) - (leak.celsius + KELVIN).powi(4))
                } else {
                    leak.by * (now - leak.celsius)
                }
            })
            .sum()
    }

    /// Stored heat, as the corners see it: J for `t` in degrees.
    fn stored(&self, t: &[f64]) -> Vec<f64> {
        (0..t.len())
            .into_par_iter()
            .map(|n| {
                self.about(n)
                    .map(|(a, l)| {
                        let k = &self.store[self.cells.shape[l] as usize][a];
                        let own = self.joints.of(&self.cells.grid, l);
                        (0..8).map(|b| k[b] * t[own[b]]).sum::<f64>()
                    })
                    .sum()
            })
            .collect()
    }

    fn about(&self, n: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let l = self.joints.at[n] as usize;
        let around = self.joints.around[n];
        (0..8)
            .filter(move |a| around >> a & 1 == 1)
            .map(move |a| (a, l - self.cells.grid.corner(a)))
    }

    /// Whether the answer changes what the equations are.
    fn bends(&self) -> bool {
        self.s.material.conductivity.len() > 1 || self.leaks.iter().any(|l| l.glows)
    }

    /// Balance the heat, starting from `t`. `held` is heat already stored for
    /// each second of a step. Goes round again while glowing or conductivity
    /// still change.
    fn settle(
        &self,
        t: &mut Vec<f64>,
        rate: f64,
        held: Option<&[f64]>,
        cancel: &AtomicBool,
        progress: &dyn Fn(f32),
    ) -> Result<bool, String> {
        const ROUNDS: usize = 60;
        for round in 0..ROUNDS {
            let (sums, mut heat) = self.sums(t, rate);
            if let Some(held) = held {
                heat.iter_mut().zip(held).for_each(|(h, s)| *h += s);
            }
            let (next, fine) = sums.solve(&heat, t, cancel, progress)?;
            let change = t
                .iter()
                .zip(&next)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f64::max);
            *t = next;
            if !fine {
                return Ok(false);
            }
            if !self.bends() || change < 1e-5 && round > 0 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn field(&self, t: &[f64]) -> Field {
        let grid = &self.cells.grid;
        let dims = grid.dims();
        let data = (0..dims.iter().product::<usize>())
            .into_par_iter()
            .map(|i| {
                let l = grid.place(i);
                if !self.cells.solid(l) {
                    return 0.0;
                }
                let (own, at) = (self.joints.of(grid, l), self.cells.heart(l));
                (0..8).map(|a| weight(a, at) * t[own[a]]).sum::<f64>() as f32
            })
            .collect();
        let n = dims.map(|n| n + 1);
        let mean = t.iter().sum::<f64>() / t.len() as f64;
        let mut corners: Vec<f32> = (0..n.iter().product::<usize>())
            .map(|i| {
                let at = [i % n[0] + 1, i / n[0] % n[1] + 1, i / (n[0] * n[1]) + 1];
                let l = (at[2] * grid.m[1] + at[1]) * grid.m[0] + at[0];
                match self.joints.id[l] {
                    NONE => f32::NAN,
                    n => t[n as usize] as f32,
                }
            })
            .collect();
        // Carried on outside the part: the mean of the neighbours that have
        // one, three points deep.
        let step = [1, n[0], n[0] * n[1]];
        for _ in 0..3 {
            let before = corners.clone();
            corners.par_iter_mut().enumerate().for_each(|(i, v)| {
                if !v.is_nan() {
                    return;
                }
                let (mut sum, mut count) = (0.0, 0.0);
                for k in 0..3 {
                    let at = i / step[k] % n[k];
                    for to in [
                        (at > 0).then(|| i - step[k]),
                        (at + 1 < n[k]).then(|| i + step[k]),
                    ] {
                        if let Some(b) = to.map(|to| before[to]).filter(|b| !b.is_nan()) {
                            sum += b;
                            count += 1.0;
                        }
                    }
                }
                if count > 0.0 {
                    *v = sum / count;
                }
            });
        }
        for v in corners.iter_mut().filter(|v| v.is_nan()) {
            *v = mean as f32;
        }
        Field {
            origin: grid.centre(grid.corner(7)).map(|v| v as f32),
            cell: grid.h as f32,
            dims,
            data,
            corners,
        }
    }

    /// The temperature in the middle of each cell's material and on the true
    /// surface: the coldest, the mean and the hottest, and where.
    fn range(&self, t: &[f64]) -> ([f64; 3], [[f32; 3]; 2]) {
        let grid = &self.cells.grid;
        let read = |l: usize, at: P| -> f64 {
            let own = self.joints.of(grid, l);
            (0..8).map(|a| weight(a, at) * t[own[a]]).sum()
        };
        let mut out = [f64::MAX, 0.0, f64::MIN];
        let mut places = [[0.0; 3]; 2];
        let mut note = |v: f64, at: [f32; 3]| {
            if v < out[0] {
                (out[0], places[0]) = (v, at);
            }
            if v > out[2] {
                (out[2], places[1]) = (v, at);
            }
        };
        let (mut sum, mut all) = (0.0, 0.0);
        for l in &self.joints.cells {
            let l = *l as usize;
            let (heart, c) = (self.cells.heart(l), grid.centre(l));
            let v = read(l, heart);
            sum += v * self.cells.share(l);
            all += self.cells.share(l);
            note(
                v,
                [0, 1, 2].map(|k| (c[k] + heart[k] * grid.h / 2.0) as f32),
            );
        }
        for p in &self.cells.skin {
            let l = p.cell as usize;
            note(read(l, grid.local(l, p.at.map(|v| v as f64))), p.at);
        }
        out[1] = sum / all;
        (out, places)
    }
}

impl Sums<'_> {
    /// What leaves corner `n` for the temperatures `t`, and what it would for
    /// one degree there alone.
    fn flow(&self, n: usize, t: &[f64]) -> (f64, f64) {
        let b = self.body;
        let (mut sum, mut own) = (0.0, 0.0);
        for (a, l) in b.about(n) {
            let shape = b.cells.shape[l] as usize;
            let c = b.joints.number[l] as usize;
            let corners = b.joints.of(&b.cells.grid, l);
            let (k, m) = (&b.conduct[shape][a], &b.store[shape][a]);
            let by = self.conductivity[c];
            let leak = self.leaks.get(b.leaky[c] as usize).map(|k| &k[a]);
            for j in 0..8 {
                let v = by * k[j] + self.rate * m[j] + leak.map_or(0.0, |k| k[j]);
                sum += v * t[corners[j]];
                if j == a {
                    own += v;
                }
            }
        }
        (sum, own)
    }

    fn solve(
        &self,
        heat: &[f64],
        from: &[f64],
        cancel: &AtomicBool,
        progress: &dyn Fn(f32),
    ) -> Result<(Vec<f64>, bool), String> {
        let mut t = from.to_vec();
        let all: Vec<(f64, f64)> = (0..t.len())
            .into_par_iter()
            .map(|n| self.flow(n, &t))
            .collect();
        let mut left: Vec<f64> = heat.iter().zip(&all).map(|(h, f)| h - f.0).collect();
        let ease: Vec<f64> = all.iter().map(|f| 1.0 / f.1.max(1e-300)).collect();
        // Weighed by `ease`, so that corners with next to no material count
        // for as little as they are.
        let mut way: Vec<f64> = left.iter().zip(&ease).map(|(l, e)| l * e).collect();
        let mut power = dot(&left, &way);
        let whole: Vec<f64> = heat.iter().zip(&ease).map(|(h, e)| h * e).collect();
        let goal = TOLERANCE * TOLERANCE * dot(heat, &whole).max(power);
        let start = power;
        let mut flow = vec![0.0; t.len()];
        for step in 0..MAX_STEPS {
            if power <= goal {
                return Ok((t, true));
            }
            if step % 16 == 0 {
                if cancel.load(Ordering::Relaxed) {
                    return Err(STOPPED.into());
                }
                progress(((start / power).ln() / (start / goal).ln()).clamp(0.0, 0.99) as f32);
            }
            flow.par_iter_mut()
                .with_min_len(CHUNK / 4)
                .enumerate()
                .for_each(|(n, f)| *f = self.flow(n, &way).0);
            let far = power / dot(&flow, &way);
            if !far.is_finite() {
                return Ok((t, false));
            }
            t.par_iter_mut()
                .zip(&way)
                .with_min_len(CHUNK)
                .for_each(|(t, w)| *t += far * w);
            left.par_iter_mut()
                .zip(&flow)
                .with_min_len(CHUNK)
                .for_each(|(l, f)| *l -= far * f);
            let eased: Vec<f64> = left
                .par_iter()
                .zip(&ease)
                .with_min_len(CHUNK)
                .map(|(l, e)| l * e)
                .collect();
            let next = dot(&left, &eased);
            let keep = next / power;
            power = next;
            way.par_iter_mut()
                .zip(&eased)
                .with_min_len(CHUNK)
                .for_each(|(w, e)| *w = e + keep * *w);
        }
        Ok((t, false))
    }
}

/// Work out how warm a part gets, for good or in time. `progress` is called
/// with the finished fraction.
pub fn run(
    mesh: &Mesh,
    s: &Settings,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<(Report, Field), String> {
    let clock = Instant::now();
    progress(0.0);
    let mut notes = Vec::new();
    let mut withheld = Vec::new();
    if !s.start_c.is_finite() || s.start_c < -KELVIN {
        return Err("The part's temperature at the start must be a proper number.".into());
    }
    let body = Body::new(mesh, s, &mut notes)?;
    let mut t = vec![s.start_c; body.joints.at.len()];
    let mut history = Vec::new();
    let mut settled = true;
    if let Some(seconds) = s.seconds {
        if !(seconds.is_finite() && seconds > 0.0) || s.steps == 0 {
            return Err(
                "Following the heat in time needs a time above zero and at least one step.".into(),
            );
        }
        // Two looks into each step (an SDIRK pair by Alexander): as exact as
        // the square of the step, and calm however long the step is.
        let g = 1.0 - 0.5f64.sqrt();
        let step = seconds / s.steps as f64;
        let rate = 1.0 / (g * step);
        let mut note = |i: u32, t: &[f64]| {
            let r = body.range(t).0;
            history.push([
                (i as f64 * step) as f32,
                r[0] as f32,
                r[1] as f32,
                r[2] as f32,
            ]);
        };
        note(0, &t);
        for i in 0..s.steps {
            let done = i as f32 / s.steps as f32;
            let tell = |_: f32| progress(done);
            let before = t.clone();
            let held: Vec<f64> = body.stored(&t).iter().map(|v| v * rate).collect();
            settled &= body.settle(&mut t, rate, Some(&held), cancel, &tell)?;
            let base: Vec<f64> = before
                .iter()
                .zip(&t)
                .map(|(a, b)| a + (1.0 - g) / g * (b - a))
                .collect();
            let held: Vec<f64> = body.stored(&base).iter().map(|v| v * rate).collect();
            settled &= body.settle(&mut t, rate, Some(&held), cancel, &tell)?;
            note(i + 1, &t);
        }
    } else {
        settled = body.settle(&mut t, 0.0, None, cancel, &|p| progress(p))?;
    }
    if !settled {
        notes.push("The temperatures had not settled, so do not rely on them.".into());
        withheld.push("temperatures: the solver did not get there.".into());
    }
    let ([min_c, _, max_c], [min_at, max_at]) = body.range(&t);
    let table = &s.material.conductivity;
    let (low, high) = (table[0][0], table[table.len() - 1][0]);
    if max_c > high.max(low + 1.0) + 100.0 {
        notes.push(format!(
            "The part reaches {max_c:.0} C, and how well {} conducts is only known up to {high:.0} C. That figure was used above it.",
            s.material.name
        ));
    }
    let in_w = body.put.iter().sum();
    let out_w = body.lost(&t);
    let field = body.field(&t);
    progress(1.0);
    let report = Report {
        max_c,
        max_at,
        min_c,
        min_at,
        in_w,
        out_w,
        history,
        grid: field.dims,
        cell_mm: body.cells.grid.h,
        settled,
        seconds: clock.elapsed().as_secs_f64(),
        notes,
        withheld,
    };
    Ok((report, field))
}
