//! A wall model that acts on the flow.
//!
//! The cells are thicker than the boundary layer. A wall that simply stops
//! the air in them (bounce-back) therefore rubs it with the friction of a
//! layer several cells thick, and that false layer grows, lets go early and
//! spoils the pressure at the tail. Here the wall slides along under the air
//! instead, just fast enough that the momentum the air loses to it is what a
//! real boundary layer would take: the inverse momentum exchange method of
//! Asmuth, Janssen, Olivares-Espinosa and Ivanell (Physics of Fluids 33,
//! 2021), here for walls at any angle to the cells.
//!
//! What a real layer takes depends on where the air has been. Each cell that
//! touches the body keeps a short record, handed from cell to cell along the
//! skin with the wind: the distance run and the integrals the two classic
//! methods need. All constants are the published ones, none is fitted here:
//! - Smooth layer: Thwaites (1949), with White's fit for the shear. It lets
//!   go where his lambda falls to -0.09.
//! - Transition at a Reynolds number on the distance run, 500,000 unless
//!   chosen otherwise.
//! - Turbulent layer: the stress at the wall from the speed two or three
//!   cells out, by the mixing length with van Driest's damping (kappa 0.41,
//!   A 26). It lets go in rising pressure by Stratford's criterion (1959).
//!
//! Where a layer has let go, and in wakes, the wall holds the air again as
//! plain bounce-back does: that is what turns the flow away from the body.

use super::{C, Level, Q, VEL, W, opposite};
use rayon::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

const KAPPA: f64 = 0.41;
const VAN_DRIEST: f64 = 26.0;
/// Thwaites' parameter where a smooth layer lets go.
const LETS_GO: f64 = -0.09;
/// A pressure coefficient above which the air is still arriving.
const FRONT: f64 = 0.3;
/// The Reynolds number on the displacement thickness above which a smooth
/// layer that lets go of a slender body turns turbulent and comes back down
/// within a short bubble (Owen and Klanfer 1953), and the displacement over
/// the momentum thickness where Thwaites' layer lets go.
const BUBBLE: f64 = 500.0;
const SHAPE_GONE: f64 = 3.55;
/// The share of the wind's push below which the air beside the wall belongs
/// to a wake. Chosen on the wings at 8 degrees and the sphere at a million.
const WAKE: f64 = 0.1;
/// The least share of the eddy viscosity kept beside the wall. With none, a
/// ripple from cell to cell grows over some ten body lengths in smooth flow;
/// a tenth stopped it on the wings, this leaves a margin.
const FLOOR: f32 = 0.25;
/// How far out the speed is read, in cells.
const OUT: f32 = 2.5;

/// One cell of air that touches the body.
#[derive(Clone)]
struct Cell {
    x: u32,
    y: u32,
    /// Its links: the first in its slab's list, and how many.
    first: u32,
    count: u32,
    n: [f32; 3],
    /// The part of the skin it answers for, in cell faces.
    area: f32,
    /// Turns momentum along the wall into the wall speed that gives it:
    /// xx, yy, zz, xy, xz, yz.
    turn: [f32; 6],
    /// The cell the outer speed is read from, and its height off the wall.
    out: [u32; 3],
    height: f32,
    /// Wall stress over density and speed squared.
    drag: f32,
    /// 1 where the model rules, 0 where the wall holds the air.
    free: f32,
    /// 1 where the air is still arriving, 0 past the front.
    front: f32,
}

/// What is carried along the skin.
#[derive(Clone, Copy, Default)]
struct Record {
    /// Distance run, cells.
    run: f64,
    /// Thwaites' integral of speed to the fifth.
    fifth: f64,
    /// Stratford's equivalent run, times the top speed to the fourth.
    fourth: f64,
    /// The lowest pressure coefficient passed so far.
    low: f64,
    /// Rise of the pressure coefficient per cell, smoothed along the way.
    rise: f64,
    /// Turned turbulent, 0 to 1.
    turned: f64,
    /// How firmly the layer has let go, 0 to 1, smooth and turbulent.
    smooth_gone: f64,
    rough_gone: f64,
}

pub(super) struct Skin {
    /// Per slab, then per row the first cell.
    cells: Vec<Vec<Cell>>,
    rows: Vec<Vec<u32>>,
    /// First cell of each slab, counting through all of them.
    base: Vec<usize>,
    near: Vec<Vec<(u32, [f32; 3])>>,
    mean: Vec<[f64; 4]>,
    records: Vec<Record>,
    /// The mean strain in each cell, as bits. Only the thread that works out
    /// the cell's slab touches it.
    strain: Vec<AtomicU32>,
    /// The share of each step in that mean.
    slow: f32,
    seen: usize,
    viscosity: f64,
    transition: f64,
    speed: f64,
    longest: f64,
    slender: bool,
    /// Near 1 where a blunt body's smooth layer lets go before it turns.
    hold: f64,
}

impl Skin {
    /// The cells that touch the body. `viscosity` is the air's own, in the
    /// units of the grid; `longest` the most a layer can have run, in cells.
    pub fn new(
        level: &Level,
        viscosity: f64,
        transition: f64,
        longest: f64,
        slender: bool,
    ) -> Skin {
        let [nx, ny, nz] = level.n;
        let at = |p: [usize; 3]| (p[2] * ny + p[1]) * nx + p[0];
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
                    if let Some(c) = cell(level, [x as usize, y, z], a, b, &at) {
                        list.push(c);
                    }
                    a = b;
                }
            }
            starts[ny] = list.len() as u32;
            cells.push(list);
            rows.push(starts);
        }
        let mut base = vec![0; nz + 1];
        for z in 0..nz {
            base[z + 1] = base[z] + cells[z].len();
        }
        let mut index = vec![u32::MAX; nx * ny * nz];
        for (z, list) in cells.iter().enumerate() {
            for (k, c) in list.iter().enumerate() {
                index[at([c.x as usize, c.y as usize, z])] = (base[z] + k) as u32;
            }
        }
        let near = cells
            .iter()
            .enumerate()
            .flat_map(|(z, list)| list.iter().map(move |c| (z, c)))
            .map(|(z, c)| {
                let mut near = Vec::new();
                for dz in -1i32..=1 {
                    for dy in -1i32..=1 {
                        for dx in -1i32..=1 {
                            let p = [c.x as i32 + dx, c.y as i32 + dy, z as i32 + dz];
                            if (dx, dy, dz) == (0, 0, 0)
                                || (0..3).any(|k| p[k] < 0 || p[k] >= level.n[k] as i32)
                            {
                                continue;
                            }
                            let j = index[at(p.map(|v| v as usize))];
                            if j != u32::MAX {
                                near.push((j, [-dx as f32, -dy as f32, -dz as f32]));
                            }
                        }
                    }
                }
                near
            })
            .collect::<Vec<_>>();
        let count = near.len();
        Skin {
            cells,
            rows,
            base,
            near,
            mean: vec![[0.0; 4]; count],
            records: vec![Record::default(); count],
            strain: (0..count).map(|_| Default::default()).collect(),
            // Half a body length.
            slow: level.speed / (0.25 * longest as f32),
            seen: 0,
            viscosity,
            transition,
            speed: level.speed as f64,
            longest,
            slender,
            hold: 1.0,
        }
    }

    /// Set the wall sliding under the cells of row `y` of slab `z` from `x`
    /// on. `f` holds what is about to collide there, bounced back already.
    /// Returns what this adds to the force on the body and its moment.
    #[allow(clippy::too_many_arguments)]
    pub fn slide<const B: usize>(
        &self,
        level: &Level,
        src: &[f32],
        [x, y, z]: [usize; 3],
        next: &mut usize,
        f: &mut [[f32; B]; Q],
        held: &mut [f32; B],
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
            // Eddy viscosity only for strain beyond the mean: the shear-improved
            // model of Leveque, Toschi, Shao and Bertoglio (2007). The steady
            // strain beside the wall is the model's own business. Where the
            // air is still arriving the strain is steady too, but there it
            // is the flow's, and without any eddy viscosity thin noses blow up.
            let kept = &self.strain[self.base[z] + *next - 1];
            let now = {
                let g = |i: usize| f[i][k];
                let dr: f32 = (0..Q).map(g).sum();
                let j = [
                    g(1) - g(2) + g(7) - g(8) + g(9) - g(10) + g(11) - g(12) + g(13) - g(14),
                    g(3) - g(4) + g(7) - g(8) - g(9) + g(10) + g(15) - g(16) + g(17) - g(18),
                    g(5) - g(6) + g(11) - g(12) - g(13) + g(14) + g(15) - g(16) - g(17) + g(18),
                ];
                let mut p = [
                    g(1) + g(2) + g(7) + g(8) + g(9) + g(10) + g(11) + g(12) + g(13) + g(14),
                    g(3) + g(4) + g(7) + g(8) + g(9) + g(10) + g(15) + g(16) + g(17) + g(18),
                    g(5) + g(6) + g(11) + g(12) + g(13) + g(14) + g(15) + g(16) + g(17) + g(18),
                ];
                for a in 0..3 {
                    p[a] -= dr / 3.0 + j[a] * j[a];
                }
                let mean = (p[0] + p[1] + p[2]) / 3.0;
                let xy = g(7) + g(8) - g(9) - g(10) - j[0] * j[1];
                let xz = g(11) + g(12) - g(13) - g(14) - j[0] * j[2];
                let yz = g(15) + g(16) - g(17) - g(18) - j[1] * j[2];
                (p.iter().map(|v| (v - mean).powi(2)).sum::<f32>()
                    + 2.0 * (xy * xy + xz * xz + yz * yz))
                    .sqrt()
            };
            let mean = f32::from_bits(kept.load(Relaxed));
            kept.store((mean + self.slow * (now - mean)).to_bits(), Relaxed);
            let beyond = (1.0 - mean / now.max(1e-12)).max(0.0);
            held[k] = 1.0 - c.free + c.free * beyond.max(c.front).max(FLOOR);
            let here = z * level.slab() + y * nx + c.x as usize;
            let links = &level.links[z][c.first as usize..(c.first + c.count) as usize];
            let read = |at: usize| [0, 1, 2].map(|a| src[at + (VEL + a) * plane]);
            let u = read(here);
            let dr: f32 = (0..Q).map(|i| f[i][k]).sum();
            // Momentum handed to the wall, less what pressure and the air
            // streaming past the steps of the cells account for: what is left
            // is friction. Counting the second as friction too gives a smooth
            // body without any the drag of a rough one.
            let u2 = 1.5 * (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]);
            let mut push = [0.0f32; 3];
            for l in links {
                let i = l.dir as usize;
                let o = opposite(i);
                let along = C[i][0] as f32 * u[0] + C[i][1] as f32 * u[1] + C[i][2] as f32 * u[2];
                let still = 2.0 * W[i] * (dr + 4.5 * along * along - u2);
                let p = src[here + o * plane] + f[i][k] - still;
                for a in 0..3 {
                    push[a] += C[o][a] as f32 * p;
                }
            }
            let flat = |v: [f32; 3]| {
                let t = v[0] * c.n[0] + v[1] * c.n[1] + v[2] * c.n[2];
                [0, 1, 2].map(|a| v[a] - t * c.n[a])
            };
            let push = flat(push);
            let outer = flat(read(
                c.out[2] as usize * level.slab() + c.out[1] as usize * nx + c.out[0] as usize,
            ));
            let fast = (outer[0] * outer[0] + outer[1] * outer[1] + outer[2] * outer[2]).sqrt();
            let want = c.drag * fast * c.area;
            let miss = [0, 1, 2].map(|a| push[a] - want * outer[a]);
            let [xx, yy, zz, xy, xz, yz] = c.turn;
            let mut wall = [
                xx * miss[0] + xy * miss[1] + xz * miss[2],
                xy * miss[0] + yy * miss[1] + yz * miss[2],
                xz * miss[0] + yz * miss[1] + zz * miss[2],
            ];
            // It never runs ahead of the air it slides under.
            let top = fast.max((u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt());
            let size = (wall[0] * wall[0] + wall[1] * wall[1] + wall[2] * wall[2]).sqrt();
            let part = c.free * if size > top { top / size } else { 1.0 };
            wall = wall.map(|v| v * part);
            let arm = [c.x as f64, y as f64, z as f64];
            let arm: [f64; 3] = std::array::from_fn(|a| arm[a] - level.pivot[a]);
            for l in links {
                let i = l.dir as usize;
                let o = opposite(i);
                let add = 6.0
                    * W[i]
                    * (C[i][0] as f32 * wall[0]
                        + C[i][1] as f32 * wall[1]
                        + C[i][2] as f32 * wall[2]);
                f[i][k] += add;
                let axes = if level.slippery && z == 1 && C[i][2] == 1 {
                    2
                } else {
                    3
                };
                let mut push = [0.0f64; 3];
                for a in 0..axes {
                    push[a] = C[o][a] as f64 * add as f64;
                }
                let n = l.n.map(|v| v as f64);
                let through = push[0] * n[0] + push[1] * n[1] + push[2] * n[2];
                for a in 0..3 {
                    let (b, d) = ((a + 1) % 3, (a + 2) % 3);
                    force[a] += push[a];
                    force[3 + a] += arm[b] * push[d] - arm[d] * push[b];
                    if a < axes {
                        force[6 + a] += through * n[a];
                    }
                }
            }
        }
        force
    }

    /// The first cell of a row, to start `slide` with.
    pub fn row(&self, y: usize, z: usize) -> usize {
        self.rows[z][y] as usize
    }

    /// Take a look at the flow and work out anew what each cell's wall asks
    /// of it. `weight` is the share of this look in the running average.
    pub fn refresh(&mut self, level: &Level, now: &[f32], weight: f64) {
        let [nx, ny, _] = level.n;
        self.seen += 1;
        // An even average at first, then one that forgets.
        let share = weight.max(1.0 / self.seen as f64);
        let inv = 1.0 / self.speed;
        let flat: Vec<(usize, &Cell)> = self
            .cells
            .iter()
            .enumerate()
            .flat_map(|(z, l)| l.iter().map(move |c| (z, c)))
            .collect();
        self.mean.par_iter_mut().zip(&flat).for_each(|(m, (z, c))| {
            let o = c.out.map(|v| v as usize);
            let u = level.flow(now, o[0], o[1], o[2]);
            let p = level.flow_at(now, (z * ny + c.y as usize) * nx + c.x as usize)[3];
            let through = u[0] * c.n[0] + u[1] * c.n[1] + u[2] * c.n[2];
            for a in 0..3 {
                let v = (u[a] - through * c.n[a]) as f64 * inv;
                m[a] += share * (v - m[a]);
            }
            m[3] += share * (p as f64 * 2.0 / 3.0 * inv * inv - m[3]);
        });
        // The pressure evened out over the neighbours: steps of the cells
        // make it uneven by a few percent.
        let mean = &self.mean;
        let near = &self.near;
        let mut cp: Vec<f64> = mean.iter().map(|m| m[3]).collect();
        for _ in 0..2 {
            let old = cp;
            cp = (0..old.len())
                .into_par_iter()
                .map(|i| {
                    let sum: f64 = near[i].iter().map(|(j, _)| old[*j as usize]).sum();
                    (old[i] + sum) / (1.0 + near[i].len() as f64)
                })
                .collect();
        }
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
        // Edge speed from the pressure: Bernoulli.
        let edge = |cp: f64| (1.0 - cp).clamp(0.0025, 9.0).sqrt();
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
                    r.fourth = 0.5 * v.powi(4);
                    r.low = cp[i];
                    *new = r;
                    return;
                }
                let mut low = 0.0;
                for (j, w, d) in up {
                    let o = &old[*j as usize];
                    r.run += w * (o.run + d);
                    r.fifth += w * (o.fifth + d * v.powi(5));
                    r.fourth += w * o.fourth;
                    low += w * o.low;
                    r.rise += w * (0.75 * o.rise + 0.25 * (cp[i] - cp[*j as usize]) / d);
                    r.turned += w * o.turned;
                    r.smooth_gone += w * o.smooth_gone;
                    r.rough_gone += w * o.rough_gone;
                }
                let d: f64 = up.iter().map(|(_, w, d)| w * d).sum();
                r.low = low.min(cp[i]);
                let top = edge(r.low);
                // Up to the lowest pressure the run counts by speed; from
                // there on it counts in full.
                r.fourth += d * if cp[i] <= low { v.powi(4) } else { top.powi(4) };
                r.run = r.run.min(longest);
                r.fifth = r.fifth.min(longest * top.powi(5));
                r.fourth = r.fourth.min(longest * top.powi(4));
                if re * v * r.run > transition {
                    r.turned = 1.0;
                }
                if r.turned > 0.5 {
                    r.smooth_gone = 0.0;
                    let run = r.fourth / top.powi(4);
                    let up = (cp[i] - r.low) / (1.0 - r.low).max(0.05);
                    let slope = r.rise.max(0.0) / (1.0 - r.low).max(0.05);
                    let limit = 0.39 * (1e-6 * re * top * run).powf(0.1);
                    if up > 4.0 / 7.0 || up * (run * slope).sqrt() > limit {
                        r.rough_gone = 1.0;
                    } else if up < 0.02 {
                        r.rough_gone = 0.0;
                    }
                } else {
                    r.rough_gone = 0.0;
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
        // A blunt body whose smooth layer lets go: how that turns the flow
        // away is decided over the whole of its front, so there the wall
        // holds the air from the start.
        let (mut all, mut gone) = (0.0, 0.0);
        for ((c, m), r) in self
            .cells
            .iter()
            .flatten()
            .zip(&self.mean)
            .zip(&self.records)
        {
            let left = m[3] + m[0] * m[0] + m[1] * m[1] + m[2] * m[2];
            if left > WAKE {
                all += c.area as f64;
                gone += c.area as f64 * r.smooth_gone;
            }
        }
        let lets_go = gone > 0.02 * all;
        self.hold += 0.1 * (lets_go as u8 as f64 - self.hold);
        let hold = self.hold;
        let (mean, records) = (&self.mean, &self.records);
        let (viscosity, speed) = (self.viscosity, self.speed);
        let base = &self.base;
        self.cells.par_iter_mut().enumerate().for_each(|(z, list)| {
            for (k, c) in list.iter_mut().enumerate() {
                let i = base[z] + k;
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
                c.front = (cp[i] / FRONT).clamp(0.0, 1.0) as f32;
                let rules = left > WAKE && gone < 0.5;
                c.free += 0.3 * (rules as u8 as f32 - c.free);
                if c.free < 0.01 {
                    c.free = 0.0;
                }
                if !rules || fast < 1e-3 {
                    continue;
                }
                c.drag = if turbulent {
                    let thick = 0.37 * r.run / (re * v * r.run).powf(0.2);
                    let height = (c.height as f64).min(thick.max(0.5));
                    let grip = friction_speed(fast * speed, height, viscosity);
                    (grip / (fast * speed)).powi(2) as f32
                } else {
                    let theta = (0.45 * r.fifth / (re * v.powi(6))).sqrt();
                    let shear = (thwaites(r, v) + 0.09).max(0.0).powf(0.62);
                    // Stress nu U S / theta, on the speed actually read.
                    (shear * v / (re * theta) / (fast * fast)).min(0.05) as f32
                };
            }
        });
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
fn cell(
    level: &Level,
    p: [usize; 3],
    a: usize,
    b: usize,
    at: &dyn Fn([usize; 3]) -> usize,
) -> Option<Cell> {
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
        if level.solid[at(q)] {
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
            height: height.max(0.5),
            drag: 0.0,
            free: 0.0,
            front: 1.0,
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
}
