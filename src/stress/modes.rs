//! How a part shakes, on its own or while it spins, and the load at which it
//! buckles. Both ask for the movements a matrix only stretches; they are
//! found in the space that a handful of random starts spans after solving
//! with them over and over (block Lanczos, with every new direction kept
//! square to all before it).
use super::solve::{Extra, Net, STOPPED, dot_all};
use super::{Field, Load, Options, P, Part, Settings, along, brick, cross};
use crate::mesh::Mesh;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// How many starts are followed side by side: that many shapes with the very
/// same frequency can be told apart.
const SIDE: usize = 4;
/// The most corners these take on, since every direction is kept.
const MAX_CORNERS: usize = 300_000;
const TOLERANCE: f64 = 1e-8;

#[derive(Clone, Serialize)]
pub struct Modes {
    /// The natural frequencies, lowest first, as felt by the part itself if
    /// it spins. Those of a loose part leave out its six ways to drift.
    pub hz: Vec<f64>,
    pub notes: Vec<String>,
    pub withheld: Vec<String>,
    pub seconds: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rotor {
    pub axis: [f32; 3],
    pub centre: [f32; 3],
    /// The speeds to look at, slowest first.
    pub rpms: Vec<f64>,
    /// How many times a turn something nudges it: 1 for being out of
    /// balance, the number of vanes for passing them.
    pub orders: Vec<u32>,
    /// How many frequencies.
    pub modes: usize,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Crossing {
    /// Which frequency, lowest 0.
    pub mode: usize,
    pub order: u32,
    pub rpm: f64,
    pub hz: f64,
}

#[derive(Clone, Serialize)]
pub struct Campbell {
    pub rpm: Vec<f64>,
    /// For each speed, the frequencies, lowest first, as the spinning part
    /// itself feels them.
    pub hz: Vec<Vec<f64>>,
    /// The speeds at which something that comes round so many times a turn
    /// hits a natural frequency.
    pub crossings: Vec<Crossing>,
    pub notes: Vec<String>,
    pub withheld: Vec<String>,
    pub seconds: f64,
}

#[derive(Clone, Serialize)]
pub struct Buckling {
    /// How many times all the loads could grow before the part buckles. Below
    /// 1 it does. Never reads above a million.
    pub factor: f64,
    pub notes: Vec<String>,
    pub withheld: Vec<String>,
    pub seconds: f64,
}

/// The sizes and directions of a symmetric matrix, largest first, by turning
/// away its off-diagonal numbers (Jacobi).
fn spread(mut a: Vec<Vec<f64>>) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = a.len();
    let mut v: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| (i == j) as u8 as f64).collect())
        .collect();
    for _ in 0..60 {
        let off: f64 = (0..n)
            .map(|i| (0..i).map(|j| a[i][j] * a[i][j]).sum::<f64>())
            .sum();
        let all: f64 = (0..n).map(|i| a[i][i] * a[i][i]).sum();
        if off <= 1e-28 * all {
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                if a[p][q] == 0.0 {
                    continue;
                }
                let t = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = if t >= 0.0 { 1.0 } else { -1.0 } / (t.abs() + (t * t + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in a.iter_mut().chain(v.iter_mut()) {
                    let (x, y) = (row[p], row[q]);
                    row[p] = c * x - s * y;
                    row[q] = s * x + c * y;
                }
                for k in 0..n {
                    let (x, y) = (a[p][k], a[q][k]);
                    a[p][k] = c * x - s * y;
                    a[q][k] = s * x + c * y;
                }
            }
        }
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|i, j| a[*j][*j].total_cmp(&a[*i][*i]));
    let sizes = order.iter().map(|i| a[*i][*i]).collect();
    let ways = order
        .iter()
        .map(|i| v.iter().map(|row| row[*i]).collect())
        .collect();
    (sizes, ways)
}

/// A number with a turned part.
type C = [f64; 2];

fn times(a: C, b: C) -> C {
    [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]
}

fn less(a: C, b: C) -> C {
    [a[0] - b[0], a[1] - b[1]]
}

fn over(a: C, b: C) -> C {
    let d = b[0] * b[0] + b[1] * b[1];
    [
        (a[0] * b[0] + a[1] * b[1]) / d,
        (a[1] * b[0] - a[0] * b[1]) / d,
    ]
}

fn root(a: C) -> C {
    let r = a[0].hypot(a[1]);
    let re = ((r + a[0]) / 2.0).max(0.0).sqrt();
    let im = ((r - a[0]) / 2.0).max(0.0).sqrt();
    [re, if a[1] < 0.0 { -im } else { im }]
}

/// The sizes a square matrix of any kind stretches by (Householder, then QR
/// steps with Wilkinson's shifts).
fn sizes(a: &[Vec<f64>]) -> Option<Vec<C>> {
    let n = a.len();
    let mut a = a.to_vec();
    for k in 0..n.saturating_sub(2) {
        let mut v: Vec<f64> = (k + 1..n).map(|i| a[i][k]).collect();
        let long = v.iter().map(|v| v * v).sum::<f64>().sqrt();
        if long == 0.0 {
            continue;
        }
        v[0] += if v[0] >= 0.0 { long } else { -long };
        let size: f64 = v.iter().map(|v| v * v).sum();
        for j in 0..n {
            let s: f64 = v.iter().enumerate().map(|(i, v)| v * a[k + 1 + i][j]).sum();
            v.iter()
                .enumerate()
                .for_each(|(i, v)| a[k + 1 + i][j] -= 2.0 * s / size * v);
        }
        for row in a.iter_mut() {
            let s: f64 = v.iter().enumerate().map(|(i, v)| v * row[k + 1 + i]).sum();
            v.iter()
                .enumerate()
                .for_each(|(i, v)| row[k + 1 + i] -= 2.0 * s / size * v);
        }
    }
    let mut h: Vec<Vec<C>> = a
        .iter()
        .map(|r| r.iter().map(|v| [*v, 0.0]).collect())
        .collect();
    let size = |c: C| c[0].abs() + c[1].abs();
    let mut out = Vec::with_capacity(n);
    let (mut end, mut tries) = (n, 0);
    while end > 0 {
        let e = end - 1;
        let from = (1..end)
            .rev()
            .find(|i| size(h[*i][*i - 1]) <= 1e-15 * (size(h[*i][*i]) + size(h[*i - 1][*i - 1])))
            .unwrap_or(0);
        if from == e {
            out.push(h[e][e]);
            end -= 1;
            tries = 0;
            continue;
        }
        tries += 1;
        if tries > 300 {
            return None;
        }
        // The size of the last 2 x 2 nearest to its last number.
        let half = [
            (h[e - 1][e - 1][0] - h[e][e][0]) / 2.0,
            (h[e - 1][e - 1][1] - h[e][e][1]) / 2.0,
        ];
        let link = times(h[e - 1][e], h[e][e - 1]);
        let square = times(half, half);
        let r = root([square[0] + link[0], square[1] + link[1]]);
        let mean = [h[e][e][0] + half[0], h[e][e][1] + half[1]];
        let (x, y) = ([mean[0] + r[0], mean[1] + r[1]], less(mean, r));
        let mut shift = if size(less(x, h[e][e])) < size(less(y, h[e][e])) {
            x
        } else {
            y
        };
        if tries % 20 == 0 {
            shift = [h[e][e][0] + size(h[e][e - 1]), h[e][e][1]];
        }
        for i in from..end {
            h[i][i] = less(h[i][i], shift);
        }
        let mut turns = Vec::with_capacity(end - from);
        for i in from..e {
            let (x, y) = (h[i][i], h[i + 1][i]);
            let long = (x[0] * x[0] + x[1] * x[1] + y[0] * y[0] + y[1] * y[1]).sqrt();
            let (c, s) = if long == 0.0 {
                ([1.0, 0.0], [0.0, 0.0])
            } else {
                (over(x, [long, 0.0]), over(y, [long, 0.0]))
            };
            let (cc, sc) = ([c[0], -c[1]], [s[0], -s[1]]);
            for j in i..end {
                let (x, y) = (h[i][j], h[i + 1][j]);
                let (a, b) = (times(cc, x), times(sc, y));
                h[i][j] = [a[0] + b[0], a[1] + b[1]];
                h[i + 1][j] = less(times(c, y), times(s, x));
            }
            turns.push((c, s, cc, sc));
        }
        for (i, (c, s, cc, sc)) in turns.into_iter().enumerate() {
            let i = from + i;
            for row in h.iter_mut().take((i + 2).min(end)).skip(from) {
                let (x, y) = (row[i], row[i + 1]);
                let (a, b) = (times(x, c), times(y, s));
                row[i] = [a[0] + b[0], a[1] + b[1]];
                row[i + 1] = less(times(y, cc), times(x, sc));
            }
        }
        for i in from..end {
            h[i][i] = [h[i][i][0] + shift[0], h[i][i][1] + shift[1]];
        }
    }
    Some(out)
}

fn add(to: &mut [f64], by: f64, v: &[f64]) {
    to.par_iter_mut()
        .zip(v)
        .with_min_len(4096)
        .for_each(|(t, v)| *t += by * v);
}

/// The movements that `b` answers most strongly beside the net's stiffness:
/// the largest `m` in b x = m K x, and their x with x K x = 1.
fn strongest(
    net: &Net,
    b: &(dyn Fn(&[f64]) -> Vec<f64> + Sync),
    count: usize,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<(Vec<f64>, Vec<Vec<f64>>), String> {
    let free = net.held.iter().filter(|h| !**h).count() * 3;
    let most = (6 * count + 40).min(free);
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut starts: Vec<Vec<f64>> = (0..SIDE.min(free))
        .map(|_| {
            let rough: Vec<f64> = (0..3 * net.held.len())
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    seed as f64 / u64::MAX as f64 - 0.5
                })
                .collect();
            b(&rough)
        })
        .collect();
    // The directions so far, what stiffness makes of them and what b does.
    let [mut v, mut kv, mut bv]: [Vec<Vec<f64>>; 3] = Default::default();
    let mut table: Vec<Vec<f64>> = Vec::new();
    let mut before: Vec<f64> = Vec::new();
    loop {
        for start in std::mem::take(&mut starts) {
            let (mut x, _, fine) = net.solve(&start, TOLERANCE, cancel, &|_| {})?;
            if !fine {
                return Err(SOFT.into());
            }
            let mut kx = vec![0.0; x.len()];
            net.apply(&x, &mut kx);
            let first = dot_all(&x, &kx).sqrt();
            if first <= 0.0 || first.is_nan() {
                continue;
            }
            for _ in 0..2 {
                for (v, kv) in v.iter().zip(&kv) {
                    let by = -dot_all(&x, kv);
                    add(&mut x, by, v);
                    add(&mut kx, by, kv);
                }
            }
            let size = dot_all(&x, &kx).max(0.0).sqrt();
            if size < 1e-7 * first {
                continue;
            }
            x.par_iter_mut().for_each(|v| *v /= size);
            kx.par_iter_mut().for_each(|v| *v /= size);
            let bx = b(&x);
            let row: Vec<f64> = v.iter().map(|v| dot_all(v, &bx)).collect();
            for (line, r) in table.iter_mut().zip(&row) {
                line.push(*r);
            }
            let mut row = row;
            row.push(dot_all(&x, &bx));
            table.push(row);
            v.push(x);
            kv.push(kx);
            bv.push(bx.clone());
            starts.push(bx);
        }
        let (sizes, ways) = spread(table.clone());
        let top: Vec<f64> = sizes.iter().take(count).copied().collect();
        let scale = top.first().copied().unwrap_or(0.0).abs();
        let still = top.len() == before.len()
            && top.len() == count.min(free)
            && top
                .iter()
                .zip(&before)
                .all(|(a, b)| (a - b).abs() <= 1e-7 * a.abs().max(1e-6 * scale));
        progress((v.len() as f32 / most as f32).min(0.99));
        if still || starts.is_empty() || v.len() >= most {
            let shapes = ways
                .iter()
                .take(count)
                .map(|way| {
                    let mut x = vec![0.0; 3 * net.held.len()];
                    for (v, by) in v.iter().zip(way) {
                        add(&mut x, *by, v);
                    }
                    x
                })
                .collect();
            return Ok((top, shapes));
        }
        before = top;
    }
}

const SOFT: &str = "The part gives way under this load or at this speed before it can shake about it: it has already buckled.";

/// The speed a rotor turns at, and what turning does to its mass.
struct Turning {
    axis: P,
    centre: [f32; 3],
}

/// A part with loads on it, and how it shakes in a few of its shapes.
struct Shaking<'a, 'b> {
    part: &'b Part<'a>,
    mass: Vec<[[f64; 8]; 8]>,
    slopes: Vec<[[[f64; 8]; 8]; 6]>,
}

impl<'a, 'b> Shaking<'a, 'b> {
    fn new(part: &'b Part<'a>) -> Result<Shaking<'a, 'b>, String> {
        Ok(Shaking {
            part,
            mass: part.masses()?,
            slopes: part.cells.moments.par_iter().map(brick::slopes).collect(),
        })
    }

    /// The stress the loads leave in each cell.
    fn stress(
        &self,
        loads: &[Load],
        notes: &mut Vec<String>,
        cancel: &AtomicBool,
    ) -> Result<Vec<[f64; 6]>, String> {
        let push = self.part.all_loads(loads, notes)?;
        if push.f.iter().all(|v| *v == 0.0) {
            return Ok(Vec::new());
        }
        let net = self.part.net(Extra::default());
        let answer = self.part.solve(&net, &push, cancel, &|_| {})?;
        if !answer.settled {
            return Err("The stress from the loads did not settle, so nothing more can be said. Use fewer cells.".into());
        }
        Ok(self
            .part
            .locals(&answer.x)
            .iter()
            .map(|l| l.middle)
            .collect())
    }

    /// A little of the mass's own stiffness, for a part that nothing holds:
    /// far below its slowest shaking.
    fn shift(&self) -> Result<f64, String> {
        if !self.part.s.holds.is_empty() {
            return Ok(0.0);
        }
        let dims = self.part.cells.grid.dims();
        let thin =
            *dims.iter().min().unwrap_or(&1) as f64 / *dims.iter().max().unwrap_or(&1) as f64;
        let fast = self.part.s.material.stiffness_mpa / self.part.density()?;
        Ok(0.1 * fast / self.part.longest.powi(2) * (thin * thin).max(1e-3))
    }

    fn net(&self, stress: Vec<[f64; 6]>, shift: f64) -> Net<'_> {
        self.part.net(Extra {
            slopes: if stress.is_empty() {
                Vec::new()
            } else {
                self.slopes.clone()
            },
            stress,
            shift,
            mass: self.mass.clone(),
            ..Extra::default()
        })
    }

    fn weigh(&self, x: &[f64]) -> Vec<f64> {
        self.part.weigh(&self.mass, x)
    }

    /// The slowest shapes: their speeds squared (rad/s) and movements, with
    /// x M x = 1.
    fn slowest(
        &self,
        stress: Vec<[f64; 6]>,
        count: usize,
        cancel: &AtomicBool,
        progress: &(dyn Fn(f32) + Sync),
    ) -> Result<(Vec<f64>, Vec<Vec<f64>>), String> {
        let shift = self.shift()?;
        let loose = if shift > 0.0 { 6 } else { 0 };
        let net = self.net(stress, shift);
        let (m, mut x) = strongest(&net, &|v| self.weigh(v), count + loose, cancel, progress)?;
        let mut squares = Vec::new();
        for (m, x) in m.iter().zip(&mut x) {
            let by = m.max(1e-300).sqrt();
            x.iter_mut().for_each(|v| *v /= by);
            squares.push(1.0 / m.max(1e-300) - shift);
        }
        let loose = loose.min(squares.len());
        Ok((squares.split_off(loose), x.split_off(loose)))
    }
}

/// How a spinning part shakes, boiled down to a few shapes: x'' + s G x' +
/// (K + A + s^2 (B - S)) x = 0, with s the speed in rad/s.
struct Small {
    /// K + A: the part's stiffness and what steady loads add.
    still: Vec<Vec<f64>>,
    /// B - S: what spinning adds by pulling, less what it takes by carrying
    /// outwards whatever moves outwards.
    spun: Vec<Vec<f64>>,
    /// G: what moves is pushed aside.
    aside: Vec<Vec<f64>>,
}

impl Small {
    /// The frequencies at a speed, lowest first, and whether one of them
    /// grows by itself.
    fn hz(&self, speed: f64) -> Option<(Vec<f64>, bool)> {
        let n = self.still.len();
        let mut a = vec![vec![0.0; 2 * n]; 2 * n];
        for i in 0..n {
            a[i][n + i] = 1.0;
            for j in 0..n {
                a[n + i][j] = -(self.still[i][j] + speed * speed * self.spun[i][j]);
                a[n + i][n + j] = -speed * self.aside[i][j];
            }
        }
        // Speeds and movements of one size, so that rounding hurts neither.
        let scale = (0..n)
            .map(|i| a[n + i][i].abs())
            .fold(0.0, f64::max)
            .sqrt()
            .max(1e-300);
        for i in 0..n {
            for j in 0..n {
                a[i][n + j] *= scale;
                a[n + i][j] /= scale;
            }
        }
        let found = sizes(&a)?;
        let top = found.iter().map(|c| c[0].hypot(c[1])).fold(0.0, f64::max);
        let grows = found.iter().any(|c| c[0] > 1e-5 * top);
        // They come in pairs, one each way round.
        let mut hz: Vec<f64> = found.iter().map(|c| c[1].abs() / (2.0 * PI)).collect();
        hz.sort_by(f64::total_cmp);
        Some((
            hz.chunks_exact(2).map(|c| (c[0] + c[1]) / 2.0).collect(),
            grows,
        ))
    }
}

impl Shaking<'_, '_> {
    /// Boil the part down to the shapes given.
    fn small(
        &self,
        shapes: &[&Vec<f64>],
        steady: &[[f64; 6]],
        spin: &[[f64; 6]],
        turning: &Turning,
    ) -> Small {
        // Make the shapes square to each other by mass, and drop those that
        // say nothing new.
        let mut v: Vec<Vec<f64>> = Vec::new();
        let mut mv: Vec<Vec<f64>> = Vec::new();
        for x in shapes {
            let mut x = x.to_vec();
            for _ in 0..2 {
                for (v, mv) in v.iter().zip(&mv) {
                    let by = -dot_all(&x, mv);
                    add(&mut x, by, v);
                }
            }
            let mx = self.weigh(&x);
            let size = dot_all(&x, &mx).max(0.0).sqrt();
            if size > 1e-3 {
                v.push(x.iter().map(|v| v / size).collect());
                mv.push(mx.iter().map(|v| v / size).collect());
            }
        }
        let table = |f: &dyn Fn(&[f64]) -> Vec<f64>| -> Vec<Vec<f64>> {
            let made: Vec<Vec<f64>> = v.iter().map(|x| f(x)).collect();
            v.iter()
                .map(|a| made.iter().map(|b| dot_all(a, b)).collect())
                .collect()
        };
        let plain = self.net(Vec::new(), 0.0);
        let pull = |net: &Net, x: &[f64]| {
            let mut out = vec![0.0; x.len()];
            net.apply(x, &mut out);
            out
        };
        let bare = table(&|x| pull(&plain, x));
        let more = |stress: &[[f64; 6]]| {
            if stress.is_empty() {
                return vec![vec![0.0; v.len()]; v.len()];
            }
            let net = self.net(stress.to_vec(), 0.0);
            let mut all = table(&|x| pull(&net, x));
            for (row, bare) in all.iter_mut().zip(&bare) {
                row.iter_mut().zip(bare).for_each(|(a, b)| *a -= b);
            }
            all
        };
        let turn = |f: &(dyn Fn(P) -> P + Sync), x: &[f64]| {
            let moved: Vec<f64> = x
                .par_chunks_exact(3)
                .flat_map_iter(|v| f([v[0], v[1], v[2]]))
                .collect();
            self.weigh(&moved)
        };
        let axis = turning.axis;
        let out = table(&|x| {
            turn(
                &|v| {
                    let up: f64 = (0..3).map(|k| v[k] * axis[k]).sum();
                    [0, 1, 2].map(|k| v[k] - up * axis[k])
                },
                x,
            )
        });
        let mut aside = table(&|x| turn(&|v| cross(axis, v).map(|v| 2.0 * v), x));
        for i in 0..v.len() {
            for j in 0..=i {
                let g = (aside[i][j] - aside[j][i]) / 2.0;
                (aside[i][j], aside[j][i]) = (g, -g);
            }
        }
        let sum = |a: &[Vec<f64>], b: &[Vec<f64>], by: f64| -> Vec<Vec<f64>> {
            a.iter()
                .zip(b)
                .map(|(a, b)| a.iter().zip(b).map(|(a, b)| a + by * b).collect())
                .collect()
        };
        Small {
            still: sum(&bare, &more(steady), 1.0),
            spun: sum(&more(spin), &out, -1.0),
            aside,
        }
    }
}

/// Settings with cells few enough that every direction can be kept.
fn lighter(mesh: &Mesh, s: &Settings, notes: &mut Vec<String>) -> Result<Settings, String> {
    let mut s = s.clone();
    loop {
        let cells = super::Cells::new(mesh, s.cells, &mut Vec::new())?;
        let corners = super::Joints::new(&cells).at.len();
        if corners <= MAX_CORNERS || s.cells <= 8 {
            return Ok(s);
        }
        let by = (MAX_CORNERS as f64 / corners as f64).cbrt() * 0.97;
        let fewer = ((s.cells as f64 * by) as u32).max(8);
        notes.push(format!(
            "The cells were coarsened from {} to {fewer} along the longest side to find how the part shakes or buckles.",
            s.cells
        ));
        s.cells = fewer;
    }
}

/// The one spinning load, as an axis, a point and a speed.
fn spinning(loads: &[Load]) -> Result<Option<(Turning, f64)>, String> {
    let mut found = None;
    for load in loads {
        if let Load::Spin { axis, centre, rpm } = load {
            if found.is_some() {
                return Err("A part can only spin about one line while it shakes.".into());
            }
            let turning = Turning {
                axis: along(*axis)?,
                centre: *centre,
            };
            found = Some((turning, *rpm));
        }
    }
    Ok(found)
}

/// Loads that only a part at rest has.
fn steady(loads: &[Load]) -> Vec<Load> {
    loads
        .iter()
        .filter(|l| !matches!(l, Load::Spin { .. }))
        .cloned()
        .collect()
}

/// A shape as a field: its largest movement is 1 mm, and the fourth number is
/// how far each cell moves.
fn picture(part: &Part, x: &[f64]) -> Field {
    let most = x
        .chunks_exact(3)
        .map(|v| super::dot(v, v).sqrt())
        .fold(0.0, f64::max);
    let x: Vec<f64> = x.iter().map(|v| v / most.max(1e-300)).collect();
    let mut field = part.field(&x, |_| 0.0);
    for d in &mut field.data {
        d[3] = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    }
    field
}

/// The `count` lowest natural frequencies of a part and the shapes it shakes
/// in. The settings' loads pull it taut or press it slack first, and a `Spin`
/// among them makes it shake as it does while it turns. With no holds it
/// hangs free.
pub fn vibrate(
    mesh: &Mesh,
    s: &Settings,
    options: &Options,
    count: usize,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<(Modes, Vec<Field>), String> {
    let clock = Instant::now();
    progress(0.0);
    let count = count.clamp(1, 40);
    let mut notes = Vec::new();
    let s = lighter(mesh, s, &mut notes)?;
    let part = Part::new(mesh, &s, options, true)?;
    notes.extend(part.notes.clone());
    let shaking = Shaking::new(&part)?;
    let spin = spinning(&s.loads)?;
    let rest = shaking.stress(&steady(&s.loads), &mut notes, cancel)?;
    let mut withheld = part.withheld.clone();
    let Some((turning, rpm)) = spin.filter(|s| s.1 != 0.0) else {
        let (squares, shapes) = shaking.slowest(rest, count, cancel, progress)?;
        progress(1.0);
        let hz = squares
            .iter()
            .map(|w| w.max(0.0).sqrt() / (2.0 * PI))
            .collect();
        let modes = Modes {
            hz,
            notes,
            withheld,
            seconds: clock.elapsed().as_secs_f64(),
        };
        return Ok((modes, shapes.iter().map(|x| picture(&part, x)).collect()));
    };
    let pull = shaking.pull(&turning, rpm, cancel)?;
    let speed = rpm * PI / 30.0;
    let both = sum_stress(&rest, &pull, 1.0);
    let (_, shapes) = shaking.slowest(both, count + 6, cancel, progress)?;
    let each: Vec<[f64; 6]> = pull
        .iter()
        .map(|s| s.map(|v| v / (speed * speed)))
        .collect();
    let small = shaking.small(&shapes.iter().collect::<Vec<_>>(), &rest, &each, &turning);
    let (mut hz, grows) = small.hz(speed).ok_or("The frequencies did not settle.")?;
    if grows {
        withheld.push(GROWS.into());
    }
    hz.truncate(count);
    notes.push("The frequencies are those the spinning part itself feels. The shapes leave out how spinning pushes what moves aside, so where two frequencies lie close they are mixtures of the ones shown.".into());
    progress(1.0);
    let modes = Modes {
        hz,
        notes,
        withheld,
        seconds: clock.elapsed().as_secs_f64(),
    };
    let shown = shapes
        .iter()
        .take(count)
        .map(|x| picture(&part, x))
        .collect();
    Ok((modes, shown))
}

const GROWS: &str =
    "hz: at this speed one way of moving grows by itself, so the part cannot run there.";

fn sum_stress(a: &[[f64; 6]], b: &[[f64; 6]], by: f64) -> Vec<[f64; 6]> {
    if a.is_empty() {
        return b.iter().map(|s| s.map(|v| v * by)).collect();
    }
    a.iter()
        .zip(b)
        .map(|(a, b)| std::array::from_fn(|i| a[i] + by * b[i]))
        .collect()
}

impl Shaking<'_, '_> {
    /// The stress that spinning alone leaves.
    fn pull(
        &self,
        turning: &Turning,
        rpm: f64,
        cancel: &AtomicBool,
    ) -> Result<Vec<[f64; 6]>, String> {
        let load = Load::Spin {
            axis: turning.axis.map(|v| v as f32),
            centre: turning.centre,
            rpm,
        };
        let all = self.stress(&[load], &mut Vec::new(), cancel)?;
        // Heat and wind are in every answer; take them off again.
        let same = self.part.options.heat.is_some() || self.part.options.wind.is_some();
        let still = if same {
            self.stress(&[], &mut Vec::new(), cancel)?
        } else {
            Vec::new()
        };
        Ok(if still.is_empty() {
            all
        } else {
            sum_stress(&all, &still, -1.0)
        })
    }
}

/// How the natural frequencies change with the speed a rotor turns at, and
/// the speeds at which something that comes round with every turn hits one.
/// A `Spin` among the settings' loads is left out for the rotor's own.
pub fn campbell(
    mesh: &Mesh,
    s: &Settings,
    options: &Options,
    rotor: &Rotor,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<Campbell, String> {
    let clock = Instant::now();
    progress(0.0);
    if rotor.rpms.is_empty()
        || rotor.rpms.iter().any(|r| !r.is_finite() || *r < 0.0)
        || rotor.rpms.windows(2).any(|w| w[0] >= w[1])
    {
        return Err("The speeds must be proper numbers from nothing up, slowest first.".into());
    }
    let count = rotor.modes.clamp(1, 30);
    let mut notes = Vec::new();
    let s = lighter(mesh, s, &mut notes)?;
    let part = Part::new(mesh, &s, options, true)?;
    notes.extend(part.notes.clone());
    let mut withheld = part.withheld.clone();
    let shaking = Shaking::new(&part)?;
    let turning = Turning {
        axis: along(rotor.axis)?,
        centre: rotor.centre,
    };
    let rest = shaking.stress(&steady(&s.loads), &mut notes, cancel)?;
    let fastest = rotor.rpms.iter().copied().fold(1.0, f64::max);
    let speed = |rpm: f64| rpm * PI / 30.0;
    let pull = shaking.pull(&turning, fastest, cancel)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(STOPPED.into());
    }
    // The shapes at rest and those pulled taut at full speed span what the
    // part does in between.
    let (_, slow) = shaking.slowest(rest.clone(), count + 6, cancel, &|p| progress(0.45 * p))?;
    let taut = sum_stress(&rest, &pull, 1.0);
    let fast = shaking.slowest(taut, count + 6, cancel, &|p| progress(0.45 + 0.45 * p));
    let fast = match fast {
        Ok((_, fast)) => fast,
        Err(e) if e == SOFT => {
            notes.push("Spinning at full speed presses some of the part together until it would buckle. The shapes at rest were used for all speeds.".into());
            Vec::new()
        }
        Err(e) => return Err(e),
    };
    let square = speed(fastest).powi(2);
    let each: Vec<[f64; 6]> = pull.iter().map(|s| s.map(|v| v / square)).collect();
    let small = shaking.small(
        &slow.iter().chain(&fast).collect::<Vec<_>>(),
        &rest,
        &each,
        &turning,
    );
    let at = |rpm: f64| {
        small
            .hz(speed(rpm))
            .ok_or("The frequencies did not settle.".to_string())
    };
    let mut hz = Vec::new();
    let mut unsafe_from = None;
    for rpm in &rotor.rpms {
        let (mut found, grows) = at(*rpm)?;
        if grows && unsafe_from.is_none() {
            unsafe_from = Some(*rpm);
        }
        found.truncate(count);
        hz.push(found);
    }
    if let Some(rpm) = unsafe_from {
        withheld.push(format!(
            "hz: from {rpm:.0} rpm one way of moving grows by itself, so the part cannot run there."
        ));
    }
    let mut crossings = Vec::new();
    for w in 0..rotor.rpms.len().saturating_sub(1) {
        for mode in 0..hz[w].len().min(hz[w + 1].len()) {
            for order in &rotor.orders {
                let line = |rpm: f64| *order as f64 * rpm / 60.0;
                let (mut a, mut b) = (rotor.rpms[w], rotor.rpms[w + 1]);
                let above = hz[w][mode] > line(a);
                if *order == 0 || above == (hz[w + 1][mode] > line(b)) {
                    continue;
                }
                for _ in 0..30 {
                    let mid = (a + b) / 2.0;
                    let now = at(mid)?.0;
                    if (now[mode] > line(mid)) == above {
                        a = mid;
                    } else {
                        b = mid;
                    }
                }
                let rpm = (a + b) / 2.0;
                crossings.push(Crossing {
                    mode,
                    order: *order,
                    rpm,
                    hz: line(rpm),
                });
            }
        }
    }
    crossings.sort_by(|a, b| a.rpm.total_cmp(&b.rpm));
    notes.push("The frequencies are those the spinning part itself feels, numbered from the lowest at each speed: where two lines meet they swap numbers. Being out of balance, which turns with the part, pushes steadily in this view and shows where a frequency falls to nothing.".into());
    progress(1.0);
    Ok(Campbell {
        rpm: rotor.rpms.clone(),
        hz,
        crossings,
        notes,
        withheld,
        seconds: clock.elapsed().as_secs_f64(),
    })
}

/// How many times larger all the loads must be for the part to buckle, and
/// the shape it buckles into.
pub fn buckling(
    mesh: &Mesh,
    s: &Settings,
    options: &Options,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<(Buckling, Field), String> {
    let clock = Instant::now();
    progress(0.0);
    if s.holds.is_empty() {
        return Err(super::NOTHING_HOLDS.into());
    }
    let mut notes = Vec::new();
    let s = lighter(mesh, s, &mut notes)?;
    let part = Part::new(mesh, &s, options, false)?;
    notes.extend(part.notes.clone());
    let shaking = Shaking {
        part: &part,
        mass: Vec::new(),
        slopes: part.cells.moments.par_iter().map(brick::slopes).collect(),
    };
    let stress = shaking.stress(&s.loads, &mut notes, cancel)?;
    if stress.is_empty() {
        return Err("Nothing pushes on the part. Give it a push, its own weight or wind.".into());
    }
    let plain = part.net(Extra::default());
    // Only what the stress adds, by the difference it makes.
    let full = shaking.net(stress, 0.0);
    let slack = |x: &[f64]| {
        let (mut a, mut b) = (vec![0.0; x.len()], vec![0.0; x.len()]);
        plain.apply(x, &mut a);
        full.apply(x, &mut b);
        a.iter().zip(&b).map(|(a, b)| a - b).collect::<Vec<f64>>()
    };
    let (m, x) = strongest(&plain, &slack, 2, cancel, progress)?;
    let mut withheld = part.withheld.clone();
    let factor = if m[0] > 1e-6 { 1.0 / m[0] } else { 1e6 };
    if factor >= 1e6 {
        notes.push(
            "Nothing in the part is pressed hard enough for it to buckle under this load.".into(),
        );
    }
    notes.push("This is for a perfectly straight part whose material does not give. Real thin shells buckle at a quarter to a half of it, straight columns close to it. Check the stress as well: a stocky part gives before it buckles.".into());
    if factor < 1.0 {
        withheld.push("shape and stress: the part buckles before the load is fully on.".into());
    }
    progress(1.0);
    let buckling = Buckling {
        factor,
        notes,
        withheld,
        seconds: clock.elapsed().as_secs_f64(),
    };
    Ok((buckling, picture(&part, &x[0])))
}

#[cfg(test)]
mod tests {
    use super::{sizes, spread};

    #[test]
    fn small_matrices_are_taken_apart_right() {
        let (s, v) = spread(vec![
            vec![2.0, 1.0, 0.0],
            vec![1.0, 2.0, 0.0],
            vec![0.0, 0.0, 5.0],
        ]);
        assert!(
            (s[0] - 5.0).abs() < 1e-12 && (s[1] - 3.0).abs() < 1e-12 && (s[2] - 1.0).abs() < 1e-12
        );
        assert!((v[1][0] - v[1][1]).abs() < 1e-12);
        // Sizes 1, 2 and 3 +- 4i.
        let a = [
            [1.0, 5.0, 2.0, -1.0],
            [0.0, 2.0, 1.0, 3.0],
            [0.0, 0.0, 3.0, 4.0],
            [0.0, 0.0, -4.0, 3.0],
        ];
        // Mixed up by a turn that leaves the sizes alone.
        let (c, s) = (0.6, 0.8);
        let mut a: Vec<Vec<f64>> = a.iter().map(|r| r.to_vec()).collect();
        for (p, q) in [(0, 3), (1, 2), (0, 1)] {
            for row in a.iter_mut() {
                (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
            }
            for k in 0..4 {
                (a[p][k], a[q][k]) = (c * a[p][k] - s * a[q][k], s * a[p][k] + c * a[q][k]);
            }
        }
        let mut found = sizes(&a).unwrap();
        found.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        for (got, want) in found
            .iter()
            .zip([[1.0, 0.0], [2.0, 0.0], [3.0, -4.0], [3.0, 4.0]])
        {
            assert!((got[0] - want[0]).abs() < 1e-10 && (got[1] - want[1]).abs() < 1e-10);
        }
    }
}
