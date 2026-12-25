//! One second order cell: a cube with twenty places that move, its corners and
//! the middles of its edges (the serendipity brick), for any share of it that
//! is material. Because it holds every curve up to the second power, whichever
//! way that runs, a wall one cell thick bends right even when it is slanted.
//!
//! Sizes here are for the cube from -1 to 1. A sum of monomials
//! x^a y^b z^c with powers up to two is numbered a + 3 b + 9 c.
use super::cells::{P, Rich};
use super::small;

pub(crate) const NODES: usize = 20;
pub(crate) const FREE: usize = 3 * NODES;
/// The lower half of a symmetric matrix of 60 by 60, row by row.
pub(crate) const HALF: usize = FREE * (FREE + 1) / 2;
type Poly = [f64; 27];
/// Stress for a pull du_i/dx_p: rows and columns at 3 i + p.
pub(crate) type Stuff = [[f64; 9]; 9];

/// Where each of the twenty is: the eight corners (bit k of the number is the
/// side along axis k), then four edges along x, four along y, four along z.
pub(crate) fn place(a: usize) -> P {
    let side = |bit: usize| if bit & 1 == 1 { 1.0 } else { -1.0 };
    if a < 8 {
        return [side(a), side(a >> 1), side(a >> 2)];
    }
    let (k, e) = ((a - 8) / 4, (a - 8) % 4);
    let mut p = [0.0; 3];
    p[(k + 1) % 3] = side(e);
    p[(k + 2) % 3] = side(e >> 1);
    p
}

/// The two corners an edge runs between.
pub(crate) fn ends(edge: usize) -> [usize; 2] {
    let (k, p) = ((edge - 8) / 4, place(edge));
    let low = (0..3)
        .filter(|j| *j != k && p[*j] > 0.0)
        .map(|j| 1 << j)
        .sum();
    [low, low | 1 << k]
}

fn times(a: &Poly, b: &Poly) -> Poly {
    let mut out = [0.0; 27];
    for (i, x) in a.iter().enumerate().filter(|v| *v.1 != 0.0) {
        for (j, y) in b.iter().enumerate().filter(|v| *v.1 != 0.0) {
            let sum = [i % 3 + j % 3, i / 3 % 3 + j / 3 % 3, i / 9 + j / 9];
            debug_assert!(sum.iter().all(|v| *v < 3));
            out[sum[0] + 3 * sum[1] + 9 * sum[2]] += x * y;
        }
    }
    out
}

fn slope(a: &Poly, k: usize) -> Poly {
    let step = 3usize.pow(k as u32);
    let mut out = [0.0; 27];
    for (i, v) in a.iter().enumerate() {
        let power = i / step % 3;
        if power > 0 {
            out[i - step] += power as f64 * v;
        }
    }
    out
}

fn powers(p: P) -> Poly {
    let each = p.map(|v| [1.0, v, v * v]);
    std::array::from_fn(|m| each[0][m % 3] * each[1][m / 3 % 3] * each[2][m / 9])
}

fn read(a: &Poly, at: &Poly) -> f64 {
    a.iter().zip(at).map(|(x, y)| x * y).sum()
}

pub(crate) struct Quad {
    /// How each of the twenty shapes goes, and how it changes along x, y, z.
    shape: [Poly; NODES],
    slope: [[Poly; 3]; NODES],
    /// Twice a turn about each axis, added up over the twenty places.
    arm: f64,
}

impl Quad {
    pub fn new() -> Quad {
        let shape: [Poly; NODES] = std::array::from_fn(|a| {
            let p = place(a);
            let line = |k: usize, one: f64, by: f64, square: f64| {
                let step = 3usize.pow(k as u32);
                let mut v = [0.0; 27];
                (v[0], v[step], v[2 * step]) = (one, by, square);
                v
            };
            let flat = |k: usize| {
                if p[k] == 0.0 {
                    line(k, 1.0, 0.0, -1.0)
                } else {
                    line(k, 0.5, 0.5 * p[k], 0.0)
                }
            };
            let all = times(&times(&flat(0), &flat(1)), &flat(2));
            if a >= 8 {
                return all;
            }
            // (x + y + z - 2) of the corner's own sides, one axis at a time so
            // that no power goes past two.
            let mut out = [0.0; 27];
            for k in 0..3 {
                let more = times(&all, &line(k, -2.0 / 3.0, p[k], 0.0));
                out.iter_mut().zip(more).for_each(|(o, m)| *o += m);
            }
            out
        });
        let arm = (0..NODES).map(|a| place(a)[0].powi(2) + place(a)[1].powi(2));
        Quad {
            slope: std::array::from_fn(|a| std::array::from_fn(|k| slope(&shape[a], k))),
            shape,
            arm: arm.sum(),
        }
    }

    pub fn weights(&self, p: P) -> [f64; NODES] {
        let at = powers(p);
        std::array::from_fn(|a| read(&self.shape[a], &at))
    }

    /// The forces for movements, for a cell of side `h`: the lower half.
    pub fn stiff(&self, m: &Rich, stuff: &Stuff, h: f64) -> Box<[f64; HALF]> {
        let index = |i: usize, j: usize| {
            (i % 3 + j % 3) + 5 * (i / 3 % 3 + j / 3 % 3) + 25 * (i / 9 + j / 9)
        };
        let mut half = vec![[0.0; 27]; FREE];
        for a in 0..NODES {
            for p in 0..3 {
                let s = &self.slope[a][p];
                for j in 0..27 {
                    half[3 * a + p][j] = (0..27)
                        .filter(|i| s[*i] != 0.0)
                        .map(|i| s[i] * m[index(i, j)])
                        .sum();
                }
            }
        }
        let mut out = Box::new([0.0; HALF]);
        for a in 0..NODES {
            for b in 0..=a {
                let mut g = [[0.0; 3]; 3];
                for p in 0..3 {
                    for q in 0..3 {
                        g[p][q] = read(&half[3 * a + p], &self.slope[b][q]);
                    }
                }
                for i in 0..3 {
                    for j in 0..3 {
                        let (r, c) = (3 * a + i, 3 * b + j);
                        if c > r {
                            continue;
                        }
                        let mut sum = 0.0;
                        for p in 0..3 {
                            for q in 0..3 {
                                sum += stuff[3 * i + p][3 * j + q] * g[p][q];
                            }
                        }
                        out[r * (r + 1) / 2 + c] = 4.0 * h * sum;
                    }
                }
            }
        }
        out
    }

    /// The mean of each shape over the cell, and of it times x, y and z: how a
    /// pull all through the cell is shared by its places.
    pub fn shares(&self, m: &Rich) -> [[f64; 4]; NODES] {
        std::array::from_fn(|a| {
            std::array::from_fn(|j| {
                let more = [0, 1, 5, 25][j];
                (0..27)
                    .map(|i| self.shape[a][i] * m[i % 3 + 5 * (i / 3 % 3) + 25 * (i / 9) + more])
                    .sum()
            })
        })
    }

    /// The mean of each slope, and of it times x, y and z.
    pub fn leans(&self, m: &Rich) -> Vec<[[f64; 4]; 3]> {
        (0..NODES)
            .map(|a| {
                std::array::from_fn(|k| {
                    std::array::from_fn(|j| {
                        let more = [0, 1, 5, 25][j];
                        (0..27)
                            .map(|i| {
                                self.slope[a][k][i]
                                    * m[i % 3 + 5 * (i / 3 % 3) + 25 * (i / 9) + more]
                            })
                            .sum()
                    })
                })
            })
            .collect()
    }

    /// Take out of the movements (or forces) of a cell what moves and turns it
    /// as a whole.
    pub fn still(&self, u: &mut [f64; FREE]) {
        let mut go = [0.0; 3];
        let mut turn = [0.0; 3];
        for a in 0..NODES {
            let (p, v) = (PLACES[a], [u[3 * a], u[3 * a + 1], u[3 * a + 2]]);
            for k in 0..3 {
                go[k] += v[k];
                let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                turn[k] += p[i] * v[j] - p[j] * v[i];
            }
        }
        go.iter_mut().for_each(|v| *v /= NODES as f64);
        turn.iter_mut().for_each(|v| *v /= self.arm);
        for a in 0..NODES {
            let p = PLACES[a];
            for k in 0..3 {
                let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                u[3 * a + k] -= go[k] + turn[i] * p[j] - turn[j] * p[i];
            }
        }
    }

    /// How the movement changes in space, ready to be read at any place.
    pub fn bent(&self, u: &[f64; FREE], h: f64) -> Bent {
        let mut out = [[0.0; 27]; 9];
        for a in 0..NODES {
            for i in 0..3 {
                for p in 0..3 {
                    let by = 2.0 / h * u[3 * a + i];
                    for (o, s) in out[3 * i + p].iter_mut().zip(&self.slope[a][p]) {
                        *o += by * s;
                    }
                }
            }
        }
        Bent(out)
    }
}

/// The changes du_i/dx_p over one cell, at 3 i + p.
pub(crate) struct Bent([Poly; 9]);

impl Bent {
    pub fn at(&self, p: P) -> [f64; 9] {
        let at = powers(p);
        std::array::from_fn(|i| read(&self.0[i], &at))
    }
}

const PLACES: [P; NODES] = [
    [-1., -1., -1.],
    [1., -1., -1.],
    [-1., 1., -1.],
    [1., 1., -1.],
    [-1., -1., 1.],
    [1., -1., 1.],
    [-1., 1., 1.],
    [1., 1., 1.],
    [0., -1., -1.],
    [0., 1., -1.],
    [0., -1., 1.],
    [0., 1., 1.],
    [-1., 0., -1.],
    [-1., 0., 1.],
    [1., 0., -1.],
    [1., 0., 1.],
    [-1., -1., 0.],
    [1., -1., 0.],
    [-1., 1., 0.],
    [1., 1., 0.],
];

/// One number for how hard a stress works the material (von Mises).
pub(crate) fn von_mises32(s: &[f32; 6]) -> f64 {
    super::von_mises(s.map(|v| v as f64))
}

/// `y += K x` for the lower half of a symmetric matrix, in small numbers for
/// room and large ones for the sums.
pub(crate) fn half_times(k: &[f32], x: &[f64; FREE], by: f64, y: &mut [f64; FREE]) {
    let mut at = 0;
    for r in 0..FREE {
        let row = &k[at..at + r + 1];
        at += r + 1;
        let (own, to) = (x[r], &mut y[..r]);
        let push = by * own;
        let mut sums = [0.0; 4];
        let (rows, rest) = row[..r].as_chunks::<4>();
        let (xs, xr) = x[..r].as_chunks::<4>();
        let (ys, yr) = to.as_chunks_mut::<4>();
        for ((k, x), y) in rows.iter().zip(xs).zip(ys) {
            for j in 0..4 {
                let v = k[j] as f64;
                sums[j] += v * x[j];
                y[j] += v * push;
            }
        }
        let mut sum = sums.iter().sum::<f64>();
        for ((k, x), y) in rest.iter().zip(xr).zip(yr) {
            sum += *k as f64 * x;
            *y += *k as f64 * push;
        }
        y[r] += by * (sum + row[r] as f64 * own);
    }
}

/// The inverse of a symmetric matrix given by its lower half (Cholesky). A
/// direction with next to nothing in it is held a little.
pub(crate) fn inverse(mut a: Box<[f64; HALF]>) -> Box<[f64; HALF]> {
    let at = |r: usize, c: usize| r * (r + 1) / 2 + c;
    for r in 0..FREE {
        let own = a[at(r, r)];
        for c in 0..=r {
            let (rows, cols) = (at(r, 0), at(c, 0));
            let mut sum = a[rows + c];
            for k in 0..c {
                sum -= a[rows + k] * a[cols + k];
            }
            a[rows + c] = if r == c {
                sum.max(1e-10 * own).max(1e-300).sqrt()
            } else {
                sum / a[cols + c]
            };
        }
    }
    // L turned round in place, then its transpose times itself.
    for c in 0..FREE {
        a[at(c, c)] = 1.0 / a[at(c, c)];
        for r in c + 1..FREE {
            let sum: f64 = (c..r).map(|k| a[at(r, k)] * a[at(k, c)]).sum();
            a[at(r, c)] = -sum / a[at(r, r)];
        }
    }
    let mut out = Box::new([0.0; HALF]);
    for r in 0..FREE {
        for c in 0..=r {
            out[at(r, c)] = (r..FREE).map(|k| a[at(k, r)] * a[at(k, c)]).sum();
        }
    }
    out
}

/// Stress from the change of movement for a material that is alike every way,
/// or, with `up`, one built in layers across that way: there it stretches as
/// if its stiffness were `ease` of what it is along them.
pub(crate) fn stuff(stiffness: f64, poisson: f64, up: Option<(P, f64)>) -> Stuff {
    let ease = up.map_or(1.0, |u| u.1);
    // How it gives, along its own axes with the layers across the third.
    let mut give = [[0.0; 6]; 6];
    for i in 0..3 {
        for j in 0..3 {
            give[i][j] = if i == j { 1.0 } else { -poisson } / stiffness;
        }
    }
    give[2][2] /= ease;
    let shear = 2.0 * (1.0 + poisson) / stiffness;
    give[3][3] = shear;
    give[4][4] = shear / ease;
    give[5][5] = shear / ease;
    let one = std::array::from_fn(|i| std::array::from_fn(|j| (i == j) as u8 as f64));
    let hard: [[f64; 6]; 6] = small(give, one);
    // As a full tensor, turned to where `up` points.
    let six = |i: usize, j: usize| if i == j { i } else { [3, 5, 4][i + j - 1] };
    let own: Stuff = std::array::from_fn(|a| {
        std::array::from_fn(|b| hard[six(a / 3, a % 3)][six(b / 3, b % 3)])
    });
    let Some((up, _)) = up else { return own };
    let least = (0..3)
        .min_by(|a, b| up[*a].abs().total_cmp(&up[*b].abs()))
        .unwrap_or(0);
    let mut side = [0.0; 3];
    side[least] = 1.0;
    let x = super::cross(up, side);
    let size = super::length(x);
    let x = x.map(|v| v / size);
    let axes = [x, super::cross(up, x), up];
    // One index at a time.
    let mut t: Vec<f64> = own.iter().flatten().copied().collect();
    for _ in 0..4 {
        let mut next = vec![0.0; 81];
        for (i, v) in next.iter_mut().enumerate() {
            let (rest, last) = (i / 3, i % 3);
            *v = (0..3).map(|k| axes[k][last] * t[k * 27 + rest]).sum();
        }
        t = next;
    }
    // Four turns bring the indices back round in their first order.
    std::array::from_fn(|a| std::array::from_fn(|b| t[9 * a + b]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stress::cells::whole_rich;

    #[test]
    fn the_shapes_are_one_at_their_own_place_and_none_at_the_others() {
        let q = Quad::new();
        for a in 0..NODES {
            assert_eq!(place(a), PLACES[a]);
            for (b, w) in q.weights(place(a)).iter().enumerate() {
                assert!((w - (a == b) as u8 as f64).abs() < 1e-12, "{a} {b} {w}");
            }
        }
        for e in 8..NODES {
            let [a, b] = ends(e).map(place);
            assert_eq!([0, 1, 2].map(|k| (a[k] + b[k]) / 2.0), place(e));
        }
    }

    #[test]
    fn a_cell_bent_any_way_stores_what_the_textbook_says() {
        // u = z x, w = -x^2 / 2 with no Poisson: a strain of z along x, turned
        // about by 30 degrees in the x-z plane.
        let (q, h) = (Quad::new(), 2.0);
        let k = q.stiff(&whole_rich(), &stuff(7.0, 0.0, None), h);
        let (s, c) = 30f64.to_radians().sin_cos();
        let mut u = [0.0; FREE];
        for a in 0..NODES {
            let p = place(a);
            let (x, z) = (c * p[0] + s * p[2], c * p[2] - s * p[0]);
            let (du, dw) = (z * x, -x * x / 2.0);
            u[3 * a] = c * du - s * dw;
            u[3 * a + 2] = s * du + c * dw;
        }
        let half: Vec<f32> = k.iter().map(|v| *v as f32).collect();
        let mut f = [0.0; FREE];
        half_times(&half, &u, 1.0, &mut f);
        let work: f64 = f.iter().zip(&u).map(|(a, b)| a * b).sum();
        // Stiffness times the mean of z^2, a third, times the volume.
        assert!((work - 7.0 / 3.0 * 8.0).abs() < 1e-5, "{work}");
        // Moving as a whole takes no force, and is taken out.
        let mut u = [0.0; FREE];
        for a in 0..NODES {
            let p = place(a);
            u[3 * a] = 1.0 - 0.3 * p[1];
            u[3 * a + 1] = 0.3 * p[0];
        }
        q.still(&mut u);
        assert!(u.iter().all(|v| v.abs() < 1e-12));
    }

    #[test]
    fn layers_turn_with_the_way_they_are_laid() {
        let flat = stuff(1000.0, 0.3, None);
        let same = stuff(1000.0, 0.3, Some(([0.6, 0.0, 0.8], 1.0)));
        let gap = |a: &Stuff, b: &Stuff| {
            let both = a.iter().flatten().zip(b.iter().flatten());
            both.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
        };
        assert!(gap(&flat, &same) < 1e-9);
        // Laid along x, x is the soft way.
        let x = stuff(1000.0, 0.0, Some(([1.0, 0.0, 0.0], 0.5)));
        assert!((x[0][0] - 500.0).abs() < 1e-9 && (x[4][4] - 1000.0).abs() < 1e-9);
        assert!((x[1][1] - 250.0).abs() < 1e-9 && (x[5][5] - 500.0).abs() < 1e-9);
    }

    #[test]
    fn a_matrix_times_its_inverse_is_one() {
        let q = Quad::new();
        let mut k = q.stiff(&whole_rich(), &stuff(1.0, 0.3, None), 1.0);
        (0..FREE).for_each(|r| k[r * (r + 1) / 2 + r] += 0.1);
        let as32 = |k: &[f64; HALF]| k.iter().map(|v| *v as f32).collect::<Vec<f32>>();
        let (a, b) = (as32(&k), as32(&inverse(k)));
        let x: [f64; FREE] = std::array::from_fn(|i| (i as f64 * 1.7).sin());
        let (mut y, mut z) = ([0.0; FREE], [0.0; FREE]);
        half_times(&a, &x, 1.0, &mut y);
        half_times(&b, &y, 1.0, &mut z);
        assert!(x.iter().zip(&z).all(|(a, b)| (a - b).abs() < 1e-4));
    }
}
