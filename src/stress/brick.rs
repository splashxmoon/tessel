//! What one cell answers to the movements of its corners, for any share of it
//! that is material. Everything here is for a cell of side 1 and stiffness 1.
//!
//! A cell has 24 movements, three at each corner, and nine bubbles that let
//! it bow inside: 1 - p^2 along each axis p, for each way of moving (Wilson's
//! incompatible modes). A bubble's strain is taken less its mean over the
//! material (Taylor's correction), so that a cut cell still gets an even
//! stress exactly right.
use super::cells::{Moments, P};

/// A sum of monomials x^a y^b z^c, numbered as in `Moments`.
type Poly = Vec<(usize, f64)>;

pub(crate) type Six = [f64; 6];

/// The strain (xx, yy, zz, xy, yz, zx) of something that moves along `axis`
/// by an amount that changes in space by `slope`: which strains take which
/// slopes.
fn strain_of(axis: usize) -> [(usize, usize); 3] {
    let (next, last) = ((axis + 1) % 3, (axis + 2) % 3);
    [(axis, axis), (3 + axis, next), (3 + last, last)]
}

/// Stress over stiffness, from strain, in a material that is alike in every
/// direction.
pub(crate) fn stress_of(e: Six, poisson: f64) -> Six {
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

/// One number for how hard a stress works the material (von Mises).
pub(crate) fn von_mises(s: Six) -> f64 {
    let d = [s[0] - s[1], s[1] - s[2], s[2] - s[0]];
    (0.5 * (d[0] * d[0] + d[1] * d[1] + d[2] * d[2])
        + 3.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5]))
        .sqrt()
}

/// How the shape of corner `a` changes along axis `k`.
fn slope(a: usize, k: usize) -> Poly {
    let s = |j: usize| if a >> j & 1 == 1 { 1.0 } else { -1.0 };
    let (i, j) = ((k + 1) % 3, (k + 2) % 3);
    let step = [1, 3, 9];
    vec![
        (0, s(k) / 4.0),
        (step[i], s(k) * s(i) / 4.0),
        (step[j], s(k) * s(j) / 4.0),
        (step[i] + step[j], s(k) * s(i) * s(j) / 4.0),
    ]
}

/// The shape of corner `a` itself.
fn corner(a: usize) -> Poly {
    (0..8)
        .map(|t: usize| {
            let on = |k: usize| t >> k & 1 == 1;
            let index = on(0) as usize + 3 * on(1) as usize + 9 * on(2) as usize;
            let sign = (0..3)
                .filter(|k| on(*k) && a >> k & 1 == 0)
                .fold(0.125, |v: f64, _| -v);
            (index, sign)
        })
        .collect()
}

fn read(poly: &Poly, p: P) -> f64 {
    let power =
        |m: usize| p[0].powi(m as i32 % 3) * p[1].powi(m as i32 / 3 % 3) * p[2].powi(m as i32 / 9);
    poly.iter().map(|(m, v)| v * power(*m)).sum()
}

/// The mean of the product of two sums over the material, as weights on its
/// moments.
fn product(a: &Poly, b: &Poly, by: f64, out: &mut dyn FnMut(usize, f64)) {
    for (i, x) in a {
        for (j, y) in b {
            out(i + j, by * x * y);
        }
    }
}

/// The sums that do not depend on how a cell is cut.
pub(crate) struct Tables {
    pub poisson: f64,
    /// For each moment, the energy of the 24 movements and 9 bubbles.
    energy: Vec<[[f64; 33]; 33]>,
    /// For an even swelling, and one along x, y and z: the forces.
    swell: Vec<[[f64; 33]; 4]>,
    /// The six strains of the 33.
    strain: Vec<[Poly; 6]>,
}

/// What a cell of one shape does.
pub(crate) struct Shape {
    /// The forces on its corners for movements of them.
    pub stiff: Box<[[f64; 24]; 24]>,
    /// The forces on its corners for a swelling of 1, and one that goes as
    /// x, y and z.
    pub swell: [[f64; 24]; 4],
    /// The bubbles' sizes for movements of the corners, and for the swelling.
    bubble: [[f64; 24]; 9],
    puff: [[f64; 4]; 9],
    /// The mean strain of each bubble, which is taken off.
    mean: [Six; 9],
}

impl Tables {
    pub fn new(poisson: f64) -> Tables {
        let mut slopes: Vec<[Poly; 3]> = Vec::with_capacity(33);
        let mut ways = Vec::with_capacity(33);
        for a in 0..8 {
            for axis in 0..3 {
                slopes.push([0, 1, 2].map(|k| slope(a, k)));
                ways.push(axis);
            }
        }
        for k in 0..3 {
            for axis in 0..3 {
                let mut s: [Poly; 3] = Default::default();
                s[k] = vec![(3usize.pow(k as u32), -4.0)];
                slopes.push(s);
                ways.push(axis);
            }
        }
        let strain: Vec<[Poly; 6]> = slopes
            .iter()
            .zip(&ways)
            .map(|(s, axis)| {
                let mut e: [Poly; 6] = Default::default();
                for (to, from) in strain_of(*axis) {
                    e[to].clone_from(&s[from]);
                }
                e
            })
            .collect();
        // Stress for strain, a column at a time.
        let stiff: [Six; 6] = std::array::from_fn(|c| {
            let mut e = [0.0; 6];
            e[c] = 1.0;
            stress_of(e, poisson)
        });
        let mut energy = vec![[[0.0; 33]; 33]; 27];
        let mut swell = vec![[[0.0; 33]; 4]; 27];
        for r in 0..33 {
            for c in 0..33 {
                for i in 0..6 {
                    for j in 0..6 {
                        if stiff[j][i] != 0.0 {
                            product(&strain[r][i], &strain[c][j], stiff[j][i], &mut |m, v| {
                                energy[m][r][c] += v
                            });
                        }
                    }
                }
            }
            for (j, at) in [0, 1, 3, 9].into_iter().enumerate() {
                for i in 0..3 {
                    let press = 1.0 / (1.0 - 2.0 * poisson);
                    product(&strain[r][i], &vec![(at, 1.0)], press, &mut |m, v| {
                        swell[m][j][r] += v
                    });
                }
            }
        }
        Tables {
            poisson,
            energy,
            swell,
            strain,
        }
    }

    pub fn shape(&self, moments: &Moments) -> Shape {
        let mut full = [[0.0; 33]; 33];
        let mut push = [[0.0; 33]; 4];
        for (m, by) in moments.iter().enumerate().filter(|(_, v)| **v != 0.0) {
            for (full, energy) in full.iter_mut().zip(&self.energy[m]) {
                for (v, e) in full.iter_mut().zip(energy) {
                    *v += by * e;
                }
            }
            for (push, swell) in push.iter_mut().zip(&self.swell[m]) {
                for (v, e) in push.iter_mut().zip(swell) {
                    *v += by * e;
                }
            }
        }
        // Taking a bubble's mean off it is adding a movement of the corners
        // that stretches the cell evenly.
        let heart = [1, 3, 9].map(|m| moments[m] / moments[0]);
        let mut mean = [[0.0; 6]; 9];
        for b in 0..9 {
            let (k, axis) = (b / 3, b % 3);
            for (to, from) in strain_of(axis) {
                if from == k {
                    mean[b][to] = -4.0 * heart[k];
                }
            }
            let by = |a: usize| 2.0 * heart[k] * if a >> k & 1 == 1 { 1.0 } else { -1.0 };
            for row in full.iter_mut() {
                row[24 + b] += (0..8).map(|a| by(a) * row[3 * a + axis]).sum::<f64>();
            }
            for c in 0..33 {
                let add: f64 = (0..8).map(|a| by(a) * full[3 * a + axis][c]).sum();
                full[24 + b][c] += add;
            }
            for push in &mut push {
                push[24 + b] += (0..8).map(|a| by(a) * push[3 * a + axis]).sum::<f64>();
            }
        }
        // Each bubble takes the size that costs least energy: solve for the
        // nine by Cholesky, with a trace of stiffness against slivers in
        // which a bubble has nothing to hold on to.
        let mut low = [[0.0; 9]; 9];
        let ridge = 1e-9 * (0..9).map(|b| full[24 + b][24 + b]).fold(0.0, f64::max);
        for i in 0..9 {
            for j in 0..=i {
                let own = full[24 + i][24 + j] + if i == j { ridge } else { 0.0 };
                let v = own - (0..j).map(|k| low[i][k] * low[j][k]).sum::<f64>();
                low[i][j] = if i == j {
                    v.max(ridge.max(1e-300)).sqrt()
                } else {
                    v / low[j][j]
                };
            }
        }
        let solve = |mut v: [f64; 9]| {
            for i in 0..9 {
                v[i] = (v[i] - (0..i).map(|k| low[i][k] * v[k]).sum::<f64>()) / low[i][i];
            }
            for i in (0..9).rev() {
                v[i] = (v[i] - (i + 1..9).map(|k| low[k][i] * v[k]).sum::<f64>()) / low[i][i];
            }
            v
        };
        let mut bubble = [[0.0; 24]; 9];
        for c in 0..24 {
            let v = solve(std::array::from_fn(|b| -full[24 + b][c]));
            (0..9).for_each(|b| bubble[b][c] = v[b]);
        }
        let mut puff = [[0.0; 4]; 9];
        for j in 0..4 {
            let v = solve(std::array::from_fn(|b| push[j][24 + b]));
            (0..9).for_each(|b| puff[b][j] = v[b]);
        }
        let mut stiff = Box::new([[0.0; 24]; 24]);
        for r in 0..24 {
            for c in 0..24 {
                let bowed: f64 = (0..9).map(|b| full[r][24 + b] * bubble[b][c]).sum();
                stiff[r][c] = full[r][c] + bowed;
            }
        }
        // Rounding must not make it lopsided.
        for r in 0..24 {
            for c in 0..r {
                let v = (stiff[r][c] + stiff[c][r]) / 2.0;
                (stiff[r][c], stiff[c][r]) = (v, v);
            }
        }
        let swell = std::array::from_fn(|j| {
            std::array::from_fn(|r| {
                let bowed: f64 = (0..9).map(|b| full[r][24 + b] * puff[b][j]).sum();
                push[j][r] - bowed
            })
        });
        Shape {
            stiff,
            swell,
            bubble,
            puff,
            mean,
        }
    }

    /// The strain at a place in a cell, from the movements of its corners and
    /// its swelling (even, and along x, y and z).
    pub fn strain(&self, shape: &Shape, u: &[f64; 24], swell: [f64; 4], p: P) -> Six {
        let mut e = [0.0; 6];
        let mut add = |c: usize, size: f64, mean: &Six| {
            for (i, poly) in self.strain[c].iter().enumerate() {
                if !poly.is_empty() {
                    e[i] += size * (read(poly, p) - mean[i]);
                }
            }
        };
        for (c, u) in u.iter().enumerate() {
            add(c, *u, &[0.0; 6]);
        }
        for b in 0..9 {
            let bowed: f64 = shape.bubble[b].iter().zip(u).map(|(r, u)| r * u).sum();
            let puffed: f64 = shape.puff[b].iter().zip(&swell).map(|(r, s)| r * s).sum();
            add(24 + b, bowed + puffed, &shape.mean[b]);
        }
        e
    }
}

/// The mean over a cell of N_a N_b, for the shapes of its corners: how its
/// mass is shared out.
pub(crate) fn mass(moments: &Moments) -> [[f64; 8]; 8] {
    std::array::from_fn(|a| {
        std::array::from_fn(|b| {
            let mut sum = 0.0;
            product(&corner(a), &corner(b), 1.0, &mut |m, v| {
                sum += v * moments[m]
            });
            sum
        })
    })
}

/// The mean over a cell of dN_a/di dN_b/dj, for xx, yy, zz, and for xy, yz
/// and zx both ways round.
pub(crate) fn slopes(moments: &Moments) -> [[[f64; 8]; 8]; 6] {
    const PAIRS: [(usize, usize); 6] = [(0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (2, 0)];
    let all: [[Poly; 3]; 8] = std::array::from_fn(|a| std::array::from_fn(|k| slope(a, k)));
    PAIRS.map(|(i, j)| {
        std::array::from_fn(|a| {
            std::array::from_fn(|b| {
                let mut sum = 0.0;
                let mut add = |m: usize, v: f64| sum += v * moments[m];
                product(&all[a][i], &all[b][j], 1.0, &mut add);
                if i != j {
                    product(&all[a][j], &all[b][i], 1.0, &mut add);
                }
                sum
            })
        })
    })
}
