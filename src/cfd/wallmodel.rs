//! A wall model that acts on the flow.
//!
//! The cells are thicker than the boundary layer. A wall that simply stops
//! the air in them (bounce-back) therefore rubs it with the friction of a
//! layer several cells thick, and that false layer grows, lets go early and
//! spoils the pressure at the tail. Here the wall slides along under the air
//! instead, a little slower than the air as friction asks, wherever a real
//! layer would still follow the skin. Bounce-back off a wall that
//! slides is Bouzidi, Firdaouss and Lallemand's (Physics of Fluids 13, 2001);
//! a slip speed that carries a chosen stress is the idea of Asmuth, Janssen,
//! Olivares-Espinosa and Ivanell (Physics of Fluids 33, 2021), here for walls
//! at any angle to the cells.
//!
//! What has to be right, or a wall without any friction still drags
//! (`exact.rs` holds it against flows that are known exactly):
//! - The slide is the cell's own speed along the wall, less what friction
//!   asks for. Asked instead of the momentum the links hand over, it takes
//!   the pressure on the steps of the cells for friction: that was most of
//!   the false drag.
//! - Every link bounces half-way off the sliding wall. Bouzidi's blend for
//!   uneven distances makes and loses air on a wall that slides, and near a
//!   wall it doubles what the slide gives, which blows up.
//! - Air sliding along steps goes into the wall on one face and out on the
//!   next. Over a closed body that must come to nothing, in air and in the
//!   momentum it carries, and it does not where steps end, as at the tail of
//!   a wing. The least flow through the wall that puts both sums right is
//!   added all over the skin (`close`).
//!
//! What it does not do: slow the air by the friction it asks for. The links
//! give nearly all of it back, because the air in one cell cannot pass it on
//! to the next. Asking for eight times the friction on a wing moved its drag
//! by 0.004. So the friction in the report is added from the boundary layer
//! laws, and the air behind the body has lost too little push. Three ways of
//! making the cells keep it were tried: two drifted, and one took six times
//! too much.
//!
//! What a real layer takes depends on where the air has been. Each cell that
//! touches the body keeps a short record, handed from cell to cell along the
//! skin with the wind, and from one grid to the next: the distance run and
//! the thickness of the layer. The laws' constants are the published ones;
//! the thresholds FRONT, WAKE, BACK and ACROSS, which say where a law applies,
//! were picked here:
//! - Smooth layer: Thwaites (1949), with White's fit for the shear. It lets
//!   go where his lambda falls to -0.09.
//! - Transition at a Reynolds number on the distance run, 500,000 unless
//!   chosen otherwise.
//! - Turbulent layer: the stress at the wall from the speed two or three
//!   cells out, by the mixing length with van Driest's damping (kappa 0.41,
//!   A 26). It lets go by Head's entrainment method (1958), with Cebeci and
//!   Bradshaw's fits (1977), where its shape factor reaches 2.4.
//! - Both layers thin where the air spreads out over the skin and thicken
//!   where it draws together, as behind a ball (Rott and Crabtree 1952).
//!
//! No layer follows the skin round a sharp edge: the pressure would have to
//! fall and rise again without end, which cells smear out and the equations
//! above then miss. Two signs tell, both at 30 degrees, the angle at which
//! the flow lets go of slanted backs (Morel 1978; Ahmed, Ramm and Faltin
//! 1984): the air comes over an edge of the shape itself that turns by more,
//! or the air a few cells out moves off the skin more steeply. The first
//! holds until the air is back at the skin with its push whole. Air that runs
//! along an edge more than across it rolls up and stays fast, and is left
//! alone. The short bubble below 30 degrees is left out.
//!
//! Where a layer has let go, and in wakes, the wall holds the air again as
//! plain bounce-back does: that is what turns the flow away from the body.

use super::{C, Level, Q, VEL, W, opposite};
use rayon::prelude::*;

const KAPPA: f64 = 0.41;
const VAN_DRIEST: f64 = 26.0;
/// Thwaites' parameter where a smooth layer lets go.
const LETS_GO: f64 = -0.09;
/// Displacement over momentum thickness at which a turbulent layer lets go
/// (Cebeci and Bradshaw give 1.8 to 2.4), and just after transition.
const ROUGH_GONE: f64 = 2.4;
const ROUGH_NEW: f64 = 1.4;
/// A pressure coefficient above which the air is still arriving.
const FRONT: f64 = 0.3;
/// The Reynolds number on the displacement thickness above which a smooth
/// layer that lets go of a slender body turns turbulent and comes back down
/// within a short bubble (Owen and Klanfer 1953), and the displacement over
/// the momentum thickness where Thwaites' layer lets go.
const BUBBLE: f64 = 500.0;
const SHAPE_GONE: f64 = 3.55;
/// The cosine of the sharpest edge a layer follows.
const SHARP: f64 = 0.866;
/// How squarely the air has to come over such an edge: within 45 degrees.
const ACROSS: f64 = 0.7;
/// The share of the wind's push with which the air is back at the skin after
/// an edge. Ahmed's three backs change by 2 to 7% in drag between 0.7 and it.
const BACK: f64 = 0.9;
/// The share of the wind's push below which the air beside the wall belongs
/// to a wake. Chosen on the wings at 8 degrees and the sphere at a million.
const WAKE: f64 = 0.1;
/// How far out the speed is read, in cells. A body thinner than that has no
/// skin to speak of: the reading goes past its edges.
pub(super) const OUT: f32 = 2.5;

/// One cell of air that touches the body, as each step needs it.
#[derive(Clone)]
struct Cell {
    x: u32,
    y: u32,
    /// Its links: the first in its slab's list, and how many.
    first: u32,
    count: u32,
    n: [f32; 3],
    /// The part of the skin it answers for, in cell faces, and the same as
    /// the steps of the cells make it, with its direction.
    area: f32,
    face: [f32; 3],
    /// Turns momentum along the wall into the wall speed that gives it:
    /// xx, yy, zz, xy, xz, yz.
    turn: [f32; 6],
    /// The cell the outer speed is read from, and its height off the wall.
    out: [u32; 3],
    height: f32,
    /// Wall stress over density and speed squared.
    drag: f32,
    /// Speed of the air let through the wall, into the body.
    soak: f32,
    /// 1 where the model rules, 0 where the wall holds the air.
    free: f32,
}

/// The cells of one grid that touch the body.
pub(super) struct Sheet {
    /// Per slab, then per row the first cell.
    cells: Vec<Vec<Cell>>,
    rows: Vec<Vec<u32>>,
}

/// What is carried along the skin.
#[derive(Clone, Copy, Default)]
struct Record {
    /// Distance run, cells.
    run: f64,
    /// Thwaites' integral of speed to the fifth.
    fifth: f64,
    /// Momentum thickness of a turbulent layer, in cells, and Head's shape
    /// factor: the thickness of moving air over it.
    theta: f64,
    shape: f64,
    /// The lowest pressure coefficient passed so far, and the one at which a
    /// turbulent layer let go.
    low: f64,
    left_at: f64,
    /// Rise of the pressure coefficient per cell, smoothed along the way.
    rise: f64,
    /// Turned turbulent, 0 to 1.
    turned: f64,
    /// How firmly the layer has let go, 0 to 1, smooth and turbulent.
    smooth_gone: f64,
    rough_gone: f64,
    /// Has come over a sharp edge, 0 to 1.
    fallen: f64,
}

/// The whole skin over all grids that hold a part of the body. Lengths are
/// in cells of the trunk; speeds are the same on every grid.
pub(super) struct Skin {
    /// Each cell's grid, slab and place in the slab's list.
    cells: Vec<(u32, u32, u32)>,
    /// Cell size of its grid.
    size: Vec<f64>,
    near: Vec<Vec<(u32, [f32; 3])>>,
    /// For cells at a sharp edge the way it points, else nothing.
    brink: Vec<[f64; 3]>,
    /// Which way the skin faces at each cell.
    facing: Vec<[f32; 3]>,
    /// Outer velocity along the skin over the wind's, pressure coefficient.
    mean: Vec<[f64; 4]>,
    /// Speed of the outer air away from the skin, over the wind's.
    leaves: Vec<f64>,
    /// Velocity in the cells themselves over the wind's.
    beside: Vec<[f64; 3]>,
    records: Vec<Record>,
    seen: usize,
    viscosity: f64,
    transition: f64,
    speed: f64,
    longest: f64,
    slender: bool,
    /// Without friction: the wall only turns the air aside.
    slip: bool,
    /// Near 1 where a blunt body's smooth layer lets go before it turns.
    hold: f64,
}

impl Sheet {
    fn new(level: &Level) -> Sheet {
        let [_, ny, nz] = level.n;
        let mut cells: Vec<Vec<Cell>> = Vec::with_capacity(nz);
        let mut rows = Vec::with_capacity(nz);
        for z in 0..nz {
            let (mut list, mut starts) = (Vec::new(), vec![0u32; ny + 1]);
            for y in 0..ny {
                starts[y] = list.len() as u32;
                let span = &level.rows[z];
                if span.len() <= y + 1 {
                    continue;
                }
                let (mut a, end) = (span[y] as usize, span[y + 1] as usize);
                while a < end {
                    let x = level.links[z][a].x;
                    let mut b = a;
                    while b < end && level.links[z][b].x == x {
                        b += 1;
                    }
                    if let Some(c) = cell(level, [x as usize, y, z], a, b) {
                        list.push(c);
                    }
                    a = b;
                }
            }
            starts[ny] = list.len() as u32;
            cells.push(list);
            rows.push(starts);
        }
        Sheet { cells, rows }
    }

    /// Set the wall sliding under the cells of row `y` of slab `z` from `x`
    /// on. `f` holds what is about to collide there, bounced back already.
    /// `free` is set to how far the wall lets the air slide. Returns what
    /// this adds to the force on the body and its moment.
    #[allow(clippy::too_many_arguments)]
    pub fn slide<const B: usize>(
        &self,
        level: &Level,
        src: &[f32],
        [x, y, z]: [usize; 3],
        next: &mut usize,
        f: &mut [[f32; B]; Q],
        free: &mut [f32; B],
    ) -> [f64; 9] {
        let mut force = [0.0f64; 9];
        let [nx, ny, _] = level.n;
        let plane = nx * ny;
        let last = self.rows[z][y + 1] as usize;
        while *next < last && (self.cells[z][*next].x as usize) < x + B {
            let c = &self.cells[z][*next];
            *next += 1;
            if c.free <= 0.0 {
                continue;
            }
            let k = c.x as usize - x;
            free[k] = c.free;
            let here = z * level.slab() + y * nx + c.x as usize;
            let read = |at: usize| [0, 1, 2].map(|a| src[at + (VEL + a) * plane]);
            let flat = |v: [f32; 3]| {
                let t = v[0] * c.n[0] + v[1] * c.n[1] + v[2] * c.n[2];
                [0, 1, 2].map(|a| v[a] - t * c.n[a])
            };
            let own = flat(read(here));
            let outer = flat(read(
                c.out[2] as usize * level.slab() + c.out[1] as usize * nx + c.out[0] as usize,
            ));
            let fast = (outer[0] * outer[0] + outer[1] * outer[1] + outer[2] * outer[2]).sqrt();
            // Friction, and the momentum of the air let through.
            let rub = outer.map(|v| v * c.drag * fast * c.area);
            let take: [f32; 3] = std::array::from_fn(|a| rub[a] + c.soak * c.area * own[a]);
            let [xx, yy, zz, xy, xz, yz] = c.turn;
            let slow = [
                xx * take[0] + xy * take[1] + xz * take[2],
                xy * take[0] + yy * take[1] + yz * take[2],
                xz * take[0] + yz * take[1] + zz * take[2],
            ];
            let wall: [f32; 3] = std::array::from_fn(|a| own[a] - slow[a] - c.soak * c.n[a]);
            let arm = [c.x as f64, y as f64, z as f64];
            let arm: [f64; 3] = std::array::from_fn(|a| arm[a] - level.pivot[a]);
            // What the links hand the body in all, and straight through it.
            let (mut all, mut straight) = ([0.0f64; 3], [0.0f64; 3]);
            for l in &level.links[z][c.first as usize..(c.first + c.count) as usize] {
                let i = l.dir as usize;
                let o = opposite(i);
                let sent = src[here + o * plane];
                let slid = sent
                    + 6.0
                        * W[i]
                        * (C[i][0] as f32 * wall[0]
                            + C[i][1] as f32 * wall[1]
                            + C[i][2] as f32 * wall[2]);
                // In place of what bounced back off a wall that holds.
                let add = c.free * (slid - f[i][k]);
                let bare = sent + f[i][k];
                f[i][k] += add;
                let axes = if level.slippery && z == 1 && C[i][2] == 1 {
                    2
                } else {
                    3
                };
                let mut push = [0.0f64; 3];
                let n = l.n.map(|v| v as f64);
                let mut through = 0.0;
                for a in 0..axes {
                    push[a] = C[o][a] as f64 * add as f64;
                    all[a] += push[a] + C[o][a] as f64 * bare as f64;
                    through += C[o][a] as f64 * bare as f64 * n[a];
                }
                for a in 0..axes {
                    straight[a] += through * n[a];
                }
                for a in 0..3 {
                    let (b, d) = ((a + 1) % 3, (a + 2) % 3);
                    force[a] += push[a];
                    force[3 + a] += arm[b] * push[d] - arm[d] * push[b];
                }
            }
            // Pressure is all that is not friction, and here friction is
            // known. The caller counted what goes straight through each link.
            for a in 0..3 {
                force[6 + a] += c.free as f64 * (all[a] - straight[a]);
            }
        }
        force
    }

    /// The first cell of a row, to start `slide` with.
    pub fn row(&self, y: usize, z: usize) -> usize {
        self.rows[z][y] as usize
    }
}

impl Skin {
    /// Lay the skin over every grid that holds a part of the body, the trunk
    /// first. `viscosity` is the air's own, in the units of the trunk;
    /// `longest` the most a layer can have run, in cells.
    pub fn new(
        levels: &mut [Level],
        trunk: usize,
        tris: &[[[f64; 3]; 3]],
        viscosity: f64,
        transition: f64,
        longest: f64,
        slender: bool,
    ) -> Skin {
        let home = (levels[trunk].origin, levels[trunk].h);
        let (mut cells, mut size, mut at, mut facing) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (l, level) in levels.iter_mut().enumerate().skip(trunk) {
            let sheet = Sheet::new(level);
            for (z, list) in sheet.cells.iter().enumerate() {
                for (k, c) in list.iter().enumerate() {
                    cells.push((l as u32, z as u32, k as u32));
                    size.push(level.h / home.1);
                    let p = [c.x as usize, c.y as usize, z];
                    at.push([0, 1, 2].map(|a| {
                        ((level.origin[a] - home.0[a] + p[a] as f64 * level.h) / home.1) as f32
                    }));
                    facing.push(c.n);
                }
            }
            level.wall = Some(sheet);
        }
        // Who touches whom, by boxes of one cell of the trunk.
        let key = |p: [f32; 3]| p.map(|v| v.floor() as i32);
        let mut boxes: std::collections::HashMap<[i32; 3], Vec<u32>> = Default::default();
        for (i, p) in at.iter().enumerate() {
            boxes.entry(key(*p)).or_default().push(i as u32);
        }
        // The border of a patch goes by the skin cell nearest to it.
        for level in levels.iter_mut().skip(trunk) {
            let (n, h, origin) = (level.n, level.h, level.origin);
            let Some(cut) = &mut level.cut else { continue };
            for (z, r) in cut.rims() {
                let c = [r.cell as usize % n[0], r.cell as usize / n[0], z];
                let p: [f32; 3] = std::array::from_fn(|a| {
                    ((origin[a] - home.0[a] + c[a] as f64 * h) / home.1) as f32
                });
                let mut best = 1.5f32.powi(2);
                for b in 0..27 {
                    let b = [b % 3 - 1, b / 3 % 3 - 1, b / 9 - 1];
                    let b: [i32; 3] = std::array::from_fn(|a| key(p)[a] + b[a]);
                    for &j in boxes.get(&b).into_iter().flatten() {
                        let (q, m) = (at[j as usize], facing[j as usize]);
                        let far: f32 = (0..3).map(|a| (p[a] - q[a]).powi(2)).sum();
                        let same: f32 = (0..3).map(|a| r.n[a] * m[a]).sum();
                        if far < best && same.abs() > 0.7 {
                            (best, r.like) = (far, j);
                        }
                    }
                }
            }
        }
        let near = (0..at.len())
            .into_par_iter()
            .map(|i| {
                let (p, home) = (at[i], key(at[i]));
                let mut near = Vec::new();
                for b in 0..27 {
                    let b = [
                        home[0] + b % 3 - 1,
                        home[1] + b / 3 % 3 - 1,
                        home[2] + b / 9 - 1,
                    ];
                    for &j in boxes.get(&b).into_iter().flatten() {
                        let k = j as usize;
                        let d: [f32; 3] = std::array::from_fn(|a| p[a] - at[k][a]);
                        let reach = 1.01 * size[i].max(size[k]) as f32;
                        if k == i || d.iter().any(|v| v.abs() > reach) {
                            continue;
                        }
                        // A coarse cell can reach over a gap to the far side.
                        let same = facing[i][0] * facing[k][0]
                            + facing[i][1] * facing[k][1]
                            + facing[i][2] * facing[k][2];
                        if size[i] != size[k] && same < 0.0 {
                            continue;
                        }
                        near.push((j, d));
                    }
                }
                near
            })
            .collect::<Vec<_>>();
        let mut brink = vec![[0.0f64; 3]; at.len()];
        for (a, b, points) in edges(tris) {
            let [a, b] = [a, b].map(|p| [0, 1, 2].map(|k| ((p[k] - home.0[k]) / home.1) as f32));
            let long = crate::mesh::len(crate::mesh::sub(b, a));
            let steps = (4.0 * long).ceil().max(1.0) as usize;
            for s in 0..=steps {
                let p = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * s as f32 / steps as f32);
                let middle = key(p);
                for d in 0..27 {
                    let d = [d % 3 - 1, d / 3 % 3 - 1, d / 9 - 1];
                    let d: [i32; 3] = std::array::from_fn(|k| middle[k] + d[k]);
                    for &j in boxes.get(&d).into_iter().flatten() {
                        let far = crate::mesh::len(crate::mesh::sub(p, at[j as usize]));
                        if far < size[j as usize] as f32 {
                            brink[j as usize] = points;
                        }
                    }
                }
            }
        }
        let count = cells.len();
        Skin {
            brink,
            facing,
            cells,
            size,
            near,
            mean: vec![[0.0; 4]; count],
            leaves: vec![0.0; count],
            beside: vec![[0.0; 3]; count],
            records: vec![Record::default(); count],
            seen: 0,
            viscosity,
            transition,
            speed: levels[trunk].speed as f64,
            longest,
            slender,
            slip: false,
            hold: 1.0,
        }
    }

    /// The share of the skin the wall slides under, by the friction there.
    pub fn sliding(&self, levels: &[Level]) -> f64 {
        let (mut all, mut free) = (0.0, 0.0);
        for (i, &(l, z, k)) in self.cells.iter().enumerate() {
            let Some(sheet) = &levels[l as usize].wall else {
                continue;
            };
            let c = &sheet.cells[z as usize][k as usize];
            let m = self.mean[i];
            let fast = m[0] * m[0] + m[1] * m[1] + m[2] * m[2];
            let rub = c.area as f64 * self.size[i].powi(2) * fast;
            all += rub;
            free += rub * c.free as f64;
        }
        if all > 0.0 { free / all } else { 0.0 }
    }

    /// Take all friction off the wall.
    pub fn frictionless(mut self, levels: &mut [Level]) -> Skin {
        self.slip = true;
        for sheet in levels.iter_mut().filter_map(|l| l.wall.as_mut()) {
            for c in sheet.cells.iter_mut().flatten() {
                c.free = 1.0;
            }
        }
        self
    }

    /// Keep the wall from giving or taking air, or momentum along itself.
    /// Each cell's wall lets `soak` through, of the form a + b . u with u the
    /// air's speed along the skin there: of all that bring both sums to
    /// nothing, that is the least. `parts` holds the cells.
    fn close(&self, parts: &mut [&mut Cell]) {
        // Rows of the sums: air, then momentum along x, y and z.
        let mut m = [[0.0f64; 5]; 4];
        let own: Vec<[f64; 4]> = parts
            .iter()
            .zip(&self.beside)
            .map(|(c, u)| {
                let n = c.n.map(|v| v as f64);
                let t = u[0] * n[0] + u[1] * n[1] + u[2] * n[2];
                [1.0, u[0] - t * n[0], u[1] - t * n[1], u[2] - t * n[2]]
            })
            .collect();
        for ((c, b), size) in parts.iter().zip(&own).zip(&self.size) {
            let weight = c.free as f64 * size * size;
            let area = weight * c.area as f64;
            let out: f64 = (0..3).map(|k| c.face[k] as f64 * b[k + 1]).sum();
            for j in 0..4 {
                for k in 0..4 {
                    m[j][k] += area * b[j] * b[k];
                }
                m[j][4] += weight * out * b[j];
            }
        }
        // Where the air goes one way only the sums are not independent.
        let ridge = 1e-3 * m[0][0];
        if ridge <= 0.0 {
            return;
        }
        for j in 1..4 {
            m[j][j] += ridge;
        }
        for j in 0..4 {
            for i in 0..4 {
                if i != j {
                    let r = m[i][j] / m[j][j];
                    for k in 0..5 {
                        m[i][k] -= r * m[j][k];
                    }
                }
            }
        }
        for (c, b) in parts.iter_mut().zip(&own) {
            let through: f64 = (0..4).map(|k| m[k][4] / m[k][k] * b[k]).sum();
            c.soak = (through * self.speed) as f32;
        }
    }

    /// Take a look at the flow and work out anew what each cell's wall asks
    /// of it. `weight` is the share of this look in the running average.
    pub fn refresh(&mut self, levels: &mut [Level], now: &[Vec<f32>], weight: f64) {
        self.seen += 1;
        // An even average at first, then one that forgets.
        let share = weight.max(1.0 / self.seen as f64);
        let inv = 1.0 / self.speed;
        let grids: &[Level] = levels;
        let cells = &self.cells;
        self.mean
            .par_iter_mut()
            .zip(&mut self.beside)
            .zip(&mut self.leaves)
            .enumerate()
            .for_each(|(i, ((m, b), away))| {
                let (l, z, k) = cells[i];
                let (level, z) = (&grids[l as usize], z as usize);
                let f = &now[l as usize];
                let Some(sheet) = &level.wall else { return };
                let c = &sheet.cells[z][k as usize];
                let o = c.out.map(|v| v as usize);
                let u = level.flow(f, o[0], o[1], o[2]);
                let own = level.flow(f, c.x as usize, c.y as usize, z);
                let through = u[0] * c.n[0] + u[1] * c.n[1] + u[2] * c.n[2];
                for a in 0..3 {
                    let v = (u[a] - through * c.n[a]) as f64 * inv;
                    m[a] += share * (v - m[a]);
                    b[a] += share * (own[a] as f64 * inv - b[a]);
                }
                *away += share * (through as f64 * inv - *away);
                m[3] += share * (own[3] as f64 * 2.0 / 3.0 * inv * inv - m[3]);
            });
        if !self.slip {
            self.follow();
        }
        // The cells in the same order as `self.cells`.
        let mut parts: Vec<&mut Cell> = levels
            .iter_mut()
            .filter_map(|l| l.wall.as_mut())
            .flat_map(|s| s.cells.iter_mut().flatten())
            .collect();
        if !self.slip {
            self.rule(&mut parts);
        }
        self.close(&mut parts);
        let free: Vec<f32> = parts.iter().map(|c| c.free).collect();
        for (_, r) in levels
            .iter_mut()
            .filter_map(|l| l.cut.as_mut())
            .flat_map(|c| c.rims())
        {
            r.free = free.get(r.like as usize).copied().unwrap_or(0.0);
        }
    }

    /// The pressure coefficients, evened out over the neighbours: steps of
    /// the cells make them uneven by a few percent.
    fn pressures(&self) -> Vec<f64> {
        self.even(self.mean.iter().map(|m| m[3]).collect())
    }

    fn even(&self, mut v: Vec<f64>) -> Vec<f64> {
        let near = &self.near;
        for _ in 0..2 {
            let old = v;
            v = (0..old.len())
                .into_par_iter()
                .map(|i| {
                    let sum: f64 = near[i].iter().map(|(j, _)| old[*j as usize]).sum();
                    (old[i] + sum) / (1.0 + near[i].len() as f64)
                })
                .collect();
        }
        v
    }

    /// How fast the air spreads out over the skin, per cell: the divergence
    /// of its direction.
    fn spread(&self) -> Vec<f64> {
        let way: Vec<[f64; 3]> = self
            .mean
            .iter()
            .map(|m| {
                let fast = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
                [0, 1, 2].map(|a| m[a] / fast.max(1e-3))
            })
            .collect();
        let near = &self.near;
        let wide = (0..way.len())
            .into_par_iter()
            .map(|i| {
                let (mut sum, mut count) = (0.0, 0.0);
                for (j, d) in &near[i] {
                    let o = way[*j as usize];
                    let size: f64 = d.iter().map(|v| (*v as f64).powi(2)).sum();
                    let part: f64 = (0..3).map(|a| (way[i][a] - o[a]) * d[a] as f64).sum();
                    sum += part / size;
                    count += 1.0;
                }
                // The mean over directions within a plane holds half of it.
                2.0 * sum / f64::max(count, 1.0)
            })
            .collect();
        self.even(wide)
    }

    /// Follow the layer along the skin.
    fn follow(&mut self) {
        let cp = self.pressures();
        let spread = self.spread();
        let (mean, near) = (&self.mean, &self.near);
        let (brink, facing) = (&self.brink, &self.facing);
        // Who lies upwind of whom along the skin.
        let upwind: Vec<Vec<(u32, f64, f64)>> = (0..mean.len())
            .into_par_iter()
            .map(|i| {
                let m = mean[i];
                let fast = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
                if fast < 1e-3 {
                    return Vec::new();
                }
                let mut up: Vec<(u32, f64, f64)> = near[i]
                    .iter()
                    .filter_map(|(j, d)| {
                        // Where the wind first meets the body it only gains
                        // speed: nothing comes from a lower pressure. Without
                        // this, cells along a leading edge feed each other
                        // in circles.
                        let o = &mean[*j as usize];
                        if cp[i] > FRONT && cp[*j as usize] <= cp[i] {
                            return None;
                        }
                        if (0..3).map(|k| d[k] as f64 * o[k]).sum::<f64>() <= 0.0 {
                            return None;
                        }
                        let size = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() as f64;
                        let ahead = (0..3).map(|k| d[k] as f64 * m[k]).sum::<f64>() / fast;
                        let cos = ahead / size;
                        (cos > 0.5).then(|| (*j, cos.powi(4) / size, ahead))
                    })
                    .collect();
                let all: f64 = up.iter().map(|u| u.1).sum();
                for u in &mut up {
                    u.1 /= all;
                }
                up
            })
            .collect();
        let re = self.speed / self.viscosity;
        let (longest, transition, slender) = (self.longest, self.transition, self.slender);
        let mut next = self.records.clone();
        for _ in 0..24 {
            let old = &self.records;
            next.par_iter_mut().enumerate().for_each(|(i, new)| {
                let v = edge(cp[i]);
                let mut r = Record {
                    low: f64::MAX,
                    ..Record::default()
                };
                let up = &upwind[i];
                if up.is_empty() {
                    // Where the air first meets the body.
                    r.run = 0.5;
                    r.fifth = 0.5 * v.powi(5);
                    r.low = cp[i];
                    *new = r;
                    return;
                }
                let mut low = 0.0;
                for (j, w, d) in up {
                    let o = &old[*j as usize];
                    r.run += w * (o.run + d);
                    // Over twice the spread, as the square of a radius.
                    let thin = (-2.0 * spread[i] * d).clamp(-0.5, 0.5).exp();
                    r.fifth += w * (o.fifth * thin + d * v.powi(5));
                    // A smooth layer has none of these to hand on.
                    r.theta += w * o.turned * o.theta;
                    r.shape += w * o.turned * o.shape;
                    r.left_at += w * o.turned * o.left_at;
                    low += w * o.low;
                    r.rise += w * (0.75 * o.rise + 0.25 * (cp[i] - cp[*j as usize]) / d);
                    r.turned += w * o.turned;
                    r.smooth_gone += w * o.smooth_gone;
                    r.rough_gone += w * o.rough_gone;
                    r.fallen += w * o.fallen;
                }
                let (m, b) = (mean[i], brink[i]);
                let fast = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
                // Back at the skin with its push whole.
                if cp[i] + fast * fast > BACK {
                    r.fallen = 0.0;
                }
                // Away from the edge within the cell's own face. The air comes
                // up to an edge unhindered, and one it runs along rolls it
                // up without stopping it.
                let n = facing[i].map(|v| v as f64);
                let t = n[0] * b[0] + n[1] * b[1] + n[2] * b[2];
                let away: [f64; 3] = std::array::from_fn(|a| t * n[a] - b[a]);
                let size = (away[0] * away[0] + away[1] * away[1] + away[2] * away[2]).sqrt();
                let past = m[0] * away[0] + m[1] * away[1] + m[2] * away[2];
                if size > 0.2 && past > ACROSS * fast * size {
                    r.fallen = 1.0;
                }
                let d: f64 = up.iter().map(|(_, w, d)| w * d).sum();
                r.low = low.min(cp[i]);
                let top = edge(r.low);
                r.run = r.run.min(longest);
                r.fifth = r.fifth.min(longest * top.powi(5));
                let had = r.turned > 0.5 && r.theta > 0.0;
                let turned = (r.turned > 0.5) as u8 as f64;
                if had {
                    r.theta /= r.turned;
                    r.shape /= r.turned;
                    r.left_at /= r.turned;
                }
                r.turned = turned;
                if re * v * r.run > transition {
                    r.turned = 1.0;
                }
                if r.turned > 0.5 {
                    r.smooth_gone = 0.0;
                    if !had {
                        r.theta = (0.45 * r.fifth / (re * v.powi(6))).sqrt();
                        r.shape = head_shape(ROUGH_NEW);
                        r.rough_gone = 0.0;
                    }
                    if r.rough_gone > 0.5 && cp[i] > r.left_at - 0.05 {
                        // Gone until the pressure falls again.
                        r.rough_gone = 1.0;
                    } else {
                        if r.rough_gone > 0.5 {
                            r.shape = head_shape(ROUGH_NEW);
                        }
                        entrain(&mut r, v, re, d, spread[i]);
                        r.left_at = cp[i];
                        r.rough_gone = (head_form(r.shape) > ROUGH_GONE) as u8 as f64;
                    }
                } else {
                    r.rough_gone = 0.0;
                    r.theta = 0.0;
                    if thwaites(&r, v) < LETS_GO {
                        let theta = (0.45 * r.fifth / (re * v.powi(6))).sqrt();
                        if slender && SHAPE_GONE * theta * re * v > BUBBLE {
                            r.turned = 1.0;
                        } else {
                            r.smooth_gone = 1.0;
                        }
                    } else if r.rise < 0.0 && cp[i] - r.low < 0.02 {
                        r.smooth_gone = 0.0;
                    }
                }
                *new = r;
            });
            std::mem::swap(&mut self.records, &mut next);
        }
    }

    /// Say for each cell whether the model rules there, and the friction.
    fn rule(&mut self, parts: &mut [&mut Cell]) {
        let cp = self.pressures();
        // A blunt body whose smooth layer lets go: how that turns the flow
        // away is decided over the whole of its front, so there the wall
        // holds the air from the start.
        let (mut all, mut gone) = (0.0, 0.0);
        for (((c, m), r), size) in parts
            .iter()
            .zip(&self.mean)
            .zip(&self.records)
            .zip(&self.size)
        {
            let area = c.area as f64 * size * size;
            let left = m[3] + m[0] * m[0] + m[1] * m[1] + m[2] * m[2];
            if left > WAKE {
                all += area;
                // Over a sharp edge or by itself, smooth layers only.
                let over = r.fallen * (1.0 - r.turned);
                gone += area * r.smooth_gone.max(over);
            }
        }
        let lets_go = gone > 0.02 * all;
        self.hold += 0.1 * (lets_go as u8 as f64 - self.hold);
        let hold = self.hold;
        let (mean, records, leaves) = (&self.mean, &self.records, &self.leaves);
        let (viscosity, speed, slender) = (self.viscosity, self.speed, self.slender);
        let re = speed / viscosity;
        let size = &self.size;
        parts.par_iter_mut().enumerate().for_each(|(i, c)| {
            let (m, r) = (mean[i], &records[i]);
            let fast = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
            let v = edge(cp[i]);
            // What is left of the wind's push. Little of it: a wake.
            let left = cp[i] + fast * fast;
            let turbulent = r.turned > 0.5;
            let gone = if turbulent {
                r.rough_gone
            } else if slender {
                r.smooth_gone
            } else {
                hold
            };
            // Air that moves off more steeply than a layer can turn.
            let off = leaves[i] > (1.0 - SHARP * SHARP).sqrt() * leaves[i].hypot(fast);
            let rules = left > WAKE && gone < 0.5 && r.fallen < 0.5 && !off;
            c.free += 0.3 * (rules as u8 as f32 - c.free);
            if c.free < 0.01 {
                c.free = 0.0;
            }
            if !rules || fast < 1e-3 {
                return;
            }
            c.drag = if turbulent {
                let thick = 0.37 * r.run / (re * v * r.run).powf(0.2);
                let height = (c.height as f64 * size[i]).min(thick.max(0.5 * size[i]));
                let grip = friction_speed(fast * speed, height, viscosity);
                (grip / (fast * speed)).powi(2) as f32
            } else {
                let theta = (0.45 * r.fifth / (re * v.powi(6))).sqrt();
                let shear = (thwaites(r, v) + 0.09).max(0.0).powf(0.62);
                // Stress nu U S / theta, on the speed actually read.
                (shear * v / (re * theta) / (fast * fast)).min(0.05) as f32
            };
        });
    }
}

/// An edge from one point to another and the way it points, out of the body.
type Edge = ([f64; 3], [f64; 3], [f64; 3]);

/// The edges of the shape that stand out and turn too sharply for a layer to
/// follow.
fn edges(tris: &[[[f64; 3]; 3]]) -> Vec<Edge> {
    let key = |p: [f64; 3]| p.map(|v| (v * 1e4).round() as i64);
    let less = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|k| a[k] - b[k]);
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let volume: f64 = tris
        .iter()
        .map(|[a, b, c]| {
            a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum();
    let outward = volume.signum();
    // The first triangle on each edge: its normal and its third corner.
    let mut first: std::collections::HashMap<_, ([f64; 3], [f64; 3])> = Default::default();
    let mut out = Vec::new();
    for t in tris {
        let (e, f) = (less(t[1], t[0]), less(t[2], t[0]));
        let n = [
            e[1] * f[2] - e[2] * f[1],
            e[2] * f[0] - e[0] * f[2],
            e[0] * f[1] - e[1] * f[0],
        ];
        let size = dot(n, n).sqrt();
        if size <= 0.0 {
            continue;
        }
        let n = n.map(|v| v / size);
        for k in 0..3 {
            let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            let (p, q) = (key(a), key(b));
            let Some((m, other)) = first.insert((p.min(q), p.max(q)), (n, c)) else {
                continue;
            };
            // Standing out: each side lies behind the other. A mirrored mesh
            // faces inwards, so what tells is the direction from the edge.
            let middle = [0, 1, 2].map(|k| (c[k] + other[k]) / 2.0 - a[k]);
            let both = [0, 1, 2].map(|k| outward * (n[k] + m[k]));
            if dot(n, m) < SHARP && dot(middle, both) <= 1e-9 {
                // Two sides back to back leave no middle: a sheet's edge.
                let size = dot(both, both).sqrt().max(1e-6);
                out.push((a, b, both.map(|v| v / size)));
            }
        }
    }
    out
}

/// Edge speed from the pressure: Bernoulli.
fn edge(cp: f64) -> f64 {
    (1.0 - cp).clamp(0.0025, 9.0).sqrt()
}

/// Head's shape factor for a displacement over momentum thickness of `h`, and
/// back: Cebeci and Bradshaw's fit.
fn head_shape(h: f64) -> f64 {
    if h <= 1.6 {
        3.3 + 0.8234 * (h - 1.1).powf(-1.287)
    } else {
        3.3 + 1.5501 * (h - 0.6778).powf(-3.064)
    }
}

fn head_form(shape: f64) -> f64 {
    let over = (shape - 3.3).max(1e-3);
    if shape >= 5.3 {
        1.1 + 0.86 * over.powf(-0.777)
    } else {
        (0.6778 + 1.1536 * over.powf(-0.326)).min(3.0)
    }
}

/// Carry a turbulent layer `d` cells on: von Karman's momentum equation, with
/// Ludwieg and Tillmann's friction and Head's entrainment.
fn entrain(r: &mut Record, v: f64, re: f64, d: f64, spread: f64) {
    // How fast the outer speed changes, over that speed.
    let slope = -0.5 * r.rise / (v * v);
    let steps = (d / (4.0 * r.theta)).ceil().clamp(1.0, 12.0);
    let ds = d / steps;
    for _ in 0..steps as usize {
        let h = head_form(r.shape);
        let thick = (re * v * r.theta).max(100.0);
        let cf = 0.246 * 10f64.powf(-0.678 * h) * thick.powf(-0.268);
        let grow = 0.5 * cf - r.theta * ((h + 2.0) * slope + spread);
        let draw = 0.0306 * (r.shape - 3.0).max(1e-3).powf(-0.6169);
        let theta = (r.theta + ds * grow).max(1e-6);
        let flow = r.theta * r.shape * (1.0 - ds * (slope + spread)) + ds * draw;
        r.theta = theta;
        r.shape = (flow / theta).clamp(3.31, 20.0);
    }
}

/// Thwaites' lambda: momentum thickness squared times the speed's slope over
/// the viscosity. The slope comes from the pressure's.
fn thwaites(r: &Record, v: f64) -> f64 {
    let slope = -0.5 * r.rise / v;
    (0.45 * r.fifth / v.powi(6) * slope).clamp(-1.0, 0.25)
}

/// One cell's place on the skin, or None where the skin has no clear facing:
/// in a slit, or behind an edge thinner than a cell.
fn cell(level: &Level, p: [usize; 3], a: usize, b: usize) -> Option<Cell> {
    let at = |p: [usize; 3]| (p[2] * level.n[1] + p[1]) * level.n[0] + p[0];
    let links = &level.links[p[2]][a..b];
    let (mut n, mut face, mut all) = ([0.0f32; 3], [0.0f32; 3], 0.0);
    let mut m = [[0.0f32; 3]; 3];
    for l in links {
        let i = l.dir as usize;
        all += W[i];
        for j in 0..3 {
            n[j] += W[i] * l.n[j];
            face[j] += 6.0 * W[i] * C[i][j] as f32;
            for k in 0..3 {
                m[j][k] += 6.0 * W[i] * (C[i][j] * C[i][k]) as f32;
            }
        }
    }
    let size = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if size < 0.7 * all {
        return None;
    }
    let mut n = n.map(|v| v / size);
    let mut area = face[0] * n[0] + face[1] * n[1] + face[2] * n[2];
    if area < 0.0 {
        // A mirrored mesh faces inwards.
        n = n.map(|v| -v);
        area = -area;
    }
    if area < 1e-3 {
        return None;
    }
    // Two directions along the wall, and the exchange within that plane.
    let t = {
        let k = (0..3).min_by(|i, j| n[*i].abs().total_cmp(&n[*j].abs()))?;
        let mut e = [0.0; 3];
        e[k] = 1.0;
        crate::mesh::norm(crate::mesh::cross(n, e))
    };
    let s = crate::mesh::cross(n, t);
    let with = |a: [f32; 3], b: [f32; 3]| -> f32 {
        (0..3)
            .map(|j| (0..3).map(|k| a[j] * m[j][k] * b[k]).sum::<f32>())
            .sum()
    };
    let (tt, ss, ts) = (with(t, t), with(s, s), with(t, s));
    // Its two own directions; one that hardly exchanges anything is left out.
    let (mid, half) = ((tt + ss) / 2.0, (tt - ss) / 2.0);
    let far = (half * half + ts * ts).sqrt();
    let angle = 0.5 * ts.atan2(half);
    let mut turn = [0.0f32; 6];
    for (value, angle) in [
        (mid + far, angle),
        (mid - far, angle + std::f32::consts::FRAC_PI_2),
    ] {
        if value < 0.03 {
            continue;
        }
        let (sin, cos) = angle.sin_cos();
        let e: [f32; 3] = std::array::from_fn(|k| cos * t[k] + sin * s[k]);
        for (slot, (j, k)) in [(0, 0), (1, 1), (2, 2), (0, 1), (0, 2), (1, 2)]
            .into_iter()
            .enumerate()
        {
            turn[slot] += e[j] * e[k] / value;
        }
    }
    // How far the cell's middle is from the wall: the shares of the links.
    let near = links
        .iter()
        .map(|l| {
            let c = C[l.dir as usize];
            let along: f32 = (0..3).map(|k| c[k] as f32 * n[k]).sum();
            (along * l.q, along)
        })
        .fold((0.0, 0.0), |s, v| (s.0 + v.0.max(0.0), s.1 + v.1.max(0.0)));
    let near = if near.1 > 0.0 {
        // Averages q over links, weighted by how squarely they hit.
        near.0 / links.len() as f32
    } else {
        0.5
    };
    // The first open cell about the right way out.
    for far in [OUT, OUT - 0.5, OUT - 1.0, 1.0] {
        let reach = far - near;
        let q: [i64; 3] = std::array::from_fn(|k| (p[k] as f32 + reach * n[k]).round() as i64);
        if (0..3).any(|k| q[k] < level.lo[k] as i64 || q[k] >= level.hi[k] as i64) {
            continue;
        }
        let q = q.map(|v| v as usize);
        if level.solid[at(q)] || level.in_hole(q[0], q[1], q[2]) {
            continue;
        }
        let height = near
            + (0..3)
                .map(|k| (q[k] as f32 - p[k] as f32) * n[k])
                .sum::<f32>();
        return Some(Cell {
            x: p[0] as u32,
            y: p[1] as u32,
            first: a as u32,
            count: (b - a) as u32,
            n,
            area,
            turn,
            out: q.map(|v| v as u32),
            face,
            height: height.max(0.5),
            drag: 0.0,
            soak: 0.0,
            free: 0.0,
        });
    }
    None
}

/// u+ at y+ by the mixing length law, integrated from the wall.
fn profile(top: f64) -> f64 {
    if top <= 1.0 {
        return top;
    }
    let steps = 24;
    let grow = top.powf(1.0 / steps as f64);
    let (mut sum, mut y) = (1.0, 1.0f64);
    for _ in 0..steps {
        let middle = y * grow.sqrt();
        let mix = KAPPA * middle * (1.0 - (-middle / VAN_DRIEST).exp());
        let slope = 2.0 / (1.0 + (1.0 + 4.0 * mix * mix).sqrt());
        sum += slope * y * (grow - 1.0);
        y *= grow;
    }
    sum
}

/// The friction speed of a turbulent layer with speed `u` at height `y`: the
/// mixing length law, integrated from the wall.
fn friction_speed(u: f64, y: f64, viscosity: f64) -> f64 {
    let mut grip = (0.0592f64 / 2.0).sqrt() * u * (u * y / viscosity).max(1.0).powf(-0.1);
    for _ in 0..8 {
        let next = u / profile(grip * y / viscosity).max(1e-9);
        grip = (grip * next).sqrt();
    }
    grip
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_turbulent_law_is_the_law_of_the_wall() {
        // u+ = ln(y+) / 0.41 + about 5.2 in the logarithmic part, u+ = y+
        // at the wall.
        for (y_plus, u_plus) in [(2.0, 2.0), (100.0, 16.4), (1000.0, 22.0), (10_000.0, 27.7)] {
            let grip = friction_speed(u_plus, y_plus, 1.0);
            assert!((grip - 1.0).abs() < 0.03, "y+ {y_plus}: {grip}");
        }
    }

    #[test]
    fn thwaites_gives_blasius_on_a_flat_plate() {
        // Friction coefficient 0.664 over the root of the Reynolds number.
        let (re, run) = (1.0, 1e5);
        let r = Record {
            run,
            fifth: run,
            ..Record::default()
        };
        let theta = (0.45 * r.fifth / re).sqrt();
        let shear = (thwaites(&r, 1.0) + 0.09).powf(0.62);
        let cf = 2.0 * shear / (re * theta);
        assert!((cf * run.sqrt() / 0.664 - 1.0).abs() < 0.03, "{cf}");
    }

    #[test]
    fn a_turbulent_layer_grows_as_on_a_flat_plate_and_lets_go_against_pressure() {
        // Momentum thickness 0.036 of the length over the fifth root of the
        // Reynolds number, here 10 million at the end.
        let re = 1e4;
        let mut r = Record {
            theta: 0.036 * 50.0 / (re * 50f64).powf(0.2),
            shape: head_shape(ROUGH_NEW),
            ..Record::default()
        };
        for _ in 0..950 {
            entrain(&mut r, 1.0, re, 1.0, 0.0);
        }
        let known = 0.036 * 1000.0 / (re * 1000f64).powf(0.2);
        assert!((r.theta / known - 1.0).abs() < 0.1, "{} {known}", r.theta);
        let form = head_form(r.shape);
        assert!((1.2..1.45).contains(&form), "{form}");
        // Pressure that climbs by a wind's push over 300 cells.
        r.rise = 1.0 / 300.0;
        for k in 0..250 {
            entrain(&mut r, edge(k as f64 / 300.0), re, 1.0, 0.0);
        }
        assert!(head_form(r.shape) > ROUGH_GONE);
    }

    #[test]
    fn sharp_edges_are_found_and_point_out_of_the_body() {
        let mesh = |s: &str| crate::script::build_simple(s).unwrap().mesh;
        let tris = |s: &str| -> Vec<_> {
            let m = mesh(s);
            m.tris
                .iter()
                .map(|t| t.map(|i| m.verts[i as usize].map(|v| v as f64)))
                .collect()
        };
        let all = edges(&tris("box(10, 10, 10)"));
        assert_eq!(all.len(), 12);
        for (a, b, out) in all {
            // It stands on the floor: its middle is 5 up.
            let middle: f64 = (0..3)
                .map(|k| ((a[k] + b[k]) / 2.0 - [0.0, 0.0, 5.0][k]) * out[k])
                .sum();
            assert!(middle > 5.0, "{a:?} {b:?} {out:?}");
        }
        assert!(edges(&tris("sphere(10)")).is_empty());
        // The inner edge of a step does not stand out.
        let step = edges(&tris("box(20, 10, 10) + box(10, 10, 20).move(-5, 0, 5)"));
        assert!(step.len() > 12);
        assert!(step.iter().all(|(a, b, _)| {
            let inner = |p: &[f64; 3]| p[0].abs() < 1e-3 && (p[2] - 10.0).abs() < 1e-3;
            !(inner(a) && inner(b))
        }));
    }
}
