//! Finding the movements at which the cells balance the forces on them:
//! conjugate gradients, helped by two cheap guesses at the answer. Each
//! corner's leftover force is divided by its own stiffness, and the part is
//! also taken as a few hundred stiff blocks that move and turn as wholes,
//! for which the answer is exact. The blocks carry what the first guess is
//! slow at: long parts and thin walls that bend.
use super::cells::{FULL, Grid, Joints, NONE};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) const STOPPED: &str = "The stress check was stopped.";
/// The most steps the solver takes.
const MAX_STEPS: usize = 50_000;
/// Corners handled by one thread at a time.
const CHUNK: usize = 1024;
/// The most blocks the part is also taken as.
const MAX_BLOCKS: usize = 400;

type Matrix = Box<[[f64; 24]; 24]>;

pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// The same over all corners, in the same order whatever the threads do, so
/// that the same part always gives the same answer.
pub(crate) fn dot_all(a: &[f64], b: &[f64]) -> f64 {
    a.par_chunks(3 * CHUNK)
        .zip(b.par_chunks(3 * CHUNK))
        .map(|(a, b)| dot(a, b))
        .collect::<Vec<f64>>()
        .iter()
        .sum()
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

fn dot24(a: &[f64; 24], b: &[f64; 24]) -> f64 {
    let mut sum = [0.0; 8];
    for c in 0..3 {
        for k in 0..8 {
            sum[k] += a[8 * c + k] * b[8 * c + k];
        }
    }
    ((sum[0] + sum[1]) + (sum[2] + sum[3])) + ((sum[4] + sum[5]) + (sum[6] + sum[7]))
}

/// What a cell answers besides its own stiffness.
#[derive(Default)]
pub(crate) struct Extra {
    /// Force already in each cell (MPa: xx, yy, zz, xy, yz, zx), which
    /// stiffens it against turning when it pulls. Empty for none.
    pub stress: Vec<[f64; 6]>,
    /// For each shape of cell, how that goes with its corners.
    pub slopes: Vec<[[[f64; 8]; 8]; 6]>,
    /// So much of each cell's mass is added on.
    pub shift: f64,
    /// For each shape, how its mass is shared by its corners, tonnes.
    pub mass: Vec<[[f64; 8]; 8]>,
    /// The springs that hold the surface in some cells, N/mm.
    pub grips: Grips,
}

/// Cells whose surface is held: each has its own springs between its corners.
#[derive(Clone, Default)]
pub(crate) struct Grips {
    /// For each cell, which springs it has, or NONE. Empty for none at all.
    pub of: Vec<u32>,
    pub list: Vec<[[f64; 8]; 8]>,
}

impl Grips {
    pub fn get(&self, cell: usize) -> Option<&[[f64; 8]; 8]> {
        self.list.get(*self.of.get(cell)? as usize)
    }
}

impl Extra {
    pub fn none(&self) -> bool {
        self.stress.is_empty() && self.shift == 0.0
    }

    /// Nothing besides its stiffness in this cell.
    fn plain(&self, cell: usize) -> bool {
        self.none() && self.grips.get(cell).is_none()
    }

    /// Between corners `a` and `b` of a cell, the same along x, y and z.
    fn link(&self, cell: usize, shape: usize, h: f64, a: usize, b: usize) -> f64 {
        let mut sum = 0.0;
        if let Some(s) = self.stress.get(cell) {
            let slopes = &self.slopes[shape];
            sum += h * (0..6).map(|i| s[i] * slopes[i][a][b]).sum::<f64>();
        }
        if self.shift != 0.0 {
            sum += self.shift * self.mass[shape][a][b];
        }
        if let Some(grip) = self.grips.get(cell) {
            sum += grip[a][b];
        }
        sum
    }
}

/// The part as blocks that move and turn as wholes.
struct Blocks {
    /// The block each corner is in, or NONE where it is held.
    of: Vec<u32>,
    /// The corners of each block.
    list: Vec<Vec<u32>>,
    /// The middle of each block, in lattice steps, and one over its size.
    middle: Vec<[f64; 3]>,
    shrink: f64,
    /// How the blocks move for forces on them.
    answer: Vec<f64>,
}

/// The cells joined at their corners: what the solver works on.
pub(crate) struct Net<'a> {
    pub grid: &'a Grid,
    pub joints: &'a Joints,
    /// For each cell, its shape.
    pub shape: Vec<u32>,
    /// For each shape, the forces on its corners, for stiffness 1 and side 1.
    pub stiff: &'a [Matrix],
    /// Stiffness times cell size, N/mm.
    pub by: f64,
    /// For each cell, the share of its stiffness that heat leaves. Empty if
    /// it is all there.
    pub soft: &'a [f64],
    pub held: &'a [bool],
    pub extra: Extra,
    near: [isize; 27],
    /// For each pattern of whole cells around a corner, the force on it along
    /// x, y and z from the movements of the 27 points around it.
    stencil: Vec<[[f64; 81]; 3]>,
    /// The corners with only whole and plain cells around them.
    plain: Vec<bool>,
    /// One over each corner's own stiffness, 3 x 3.
    ease: Vec<[f64; 9]>,
    blocks: Blocks,
}

/// The inverse of a small symmetric matrix, or nothing if it has none.
pub(crate) fn invert(k: [[f64; 3]; 3]) -> [f64; 9] {
    let c = |i: usize, j: usize| {
        let (a, b) = ((i + 1) % 3, (i + 2) % 3);
        let (d, e) = ((j + 1) % 3, (j + 2) % 3);
        k[a][d] * k[b][e] - k[a][e] * k[b][d]
    };
    let det: f64 = (0..3).map(|j| k[0][j] * c(0, j)).sum();
    let size = k[0][0] * k[1][1] * k[2][2];
    if det > 1e-12 * size {
        std::array::from_fn(|i| c(i % 3, i / 3) / det)
    } else {
        std::array::from_fn(|i| {
            if i % 4 == 0 {
                1.0 / k[i / 3][i / 3].max(1e-300)
            } else {
                0.0
            }
        })
    }
}

impl<'a> Net<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        grid: &'a Grid,
        joints: &'a Joints,
        shape: &[u32],
        stiff: &'a [Matrix],
        by: f64,
        soft: &'a [f64],
        held: &'a [bool],
        extra: Extra,
    ) -> Net<'a> {
        let shape: Vec<u32> = joints.cells.iter().map(|l| shape[*l as usize]).collect();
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
                            k[i][3 * q + j] += by * stiff[0][3 * a + i][3 * b + j];
                        }
                    }
                }
            }
        }
        let mut net = Net {
            grid,
            joints,
            shape,
            stiff,
            by,
            soft,
            held,
            extra,
            near,
            stencil,
            plain: Vec::new(),
            ease: Vec::new(),
            blocks: Blocks {
                of: Vec::new(),
                list: Vec::new(),
                middle: Vec::new(),
                shrink: 1.0,
                answer: Vec::new(),
            },
        };
        let simple = net.soft.is_empty() && net.extra.none();
        net.plain = (0..joints.at.len())
            .into_par_iter()
            .map(|n| {
                simple
                    && net
                        .about(n)
                        .all(|(_, c)| net.shape[c] == FULL && net.extra.plain(c))
            })
            .collect();
        net.ease = (0..joints.at.len())
            .into_par_iter()
            .map(|n| {
                if held[n] {
                    [0.0; 9]
                } else {
                    invert(net.own(n))
                }
            })
            .collect();
        net.blocks = net.divide();
        net
    }

    /// The cells around a corner: which of their corners it is, and which
    /// cells they are.
    fn about(&self, n: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let l = self.joints.at[n] as usize;
        let around = self.joints.around[n];
        (0..8)
            .filter(move |a| around >> a & 1 == 1)
            .map(move |a| (a, self.joints.number[l - self.grid.corner(a)] as usize))
    }

    fn strength(&self, cell: usize) -> f64 {
        self.by * self.soft.get(cell).copied().unwrap_or(1.0)
    }

    /// A corner's own stiffness.
    fn own(&self, n: usize) -> [[f64; 3]; 3] {
        let mut k = [[0.0; 3]; 3];
        for (a, c) in self.about(n) {
            let shape = self.shape[c] as usize;
            let by = self.strength(c);
            let link = self.extra.link(c, shape, self.grid.h, a, a);
            for i in 0..3 {
                for j in 0..3 {
                    k[i][j] += by * self.stiff[shape][3 * a + i][3 * a + j];
                }
                k[i][i] += link;
            }
        }
        k
    }

    /// The force the cells put up at corner `n` against the movements `x`.
    pub fn pull(&self, n: usize, x: &[f64]) -> [f64; 3] {
        let id = &self.joints.id;
        let l = self.joints.at[n] as usize;
        if self.plain[n] {
            let mut u = [0.0; 81];
            for (u, step) in u.chunks_exact_mut(3).zip(&self.near) {
                let m = id[l.wrapping_add_signed(*step)] as usize;
                if let Some(x) = x.get(3 * m..3 * m + 3) {
                    u.copy_from_slice(x);
                }
            }
            let k = &self.stencil[self.joints.around[n] as usize];
            return [0, 1, 2].map(|i| dot81(&k[i], &u));
        }
        let mut out = [0.0; 3];
        for (a, c) in self.about(n) {
            let u = self.moves(c, x);
            let shape = self.shape[c] as usize;
            let by = self.strength(c);
            let k = &self.stiff[shape];
            for i in 0..3 {
                out[i] += by * dot24(&k[3 * a + i], &u);
            }
            if !self.extra.plain(c) {
                for b in 0..8 {
                    let link = self.extra.link(c, shape, self.grid.h, a, b);
                    for i in 0..3 {
                        out[i] += link * u[3 * b + i];
                    }
                }
            }
        }
        out
    }

    /// How the corners of a cell move.
    pub fn moves(&self, cell: usize, x: &[f64]) -> [f64; 24] {
        let mut u = [0.0; 24];
        let l = self.joints.cells[cell] as usize;
        for (a, n) in self.joints.of(self.grid, l).into_iter().enumerate() {
            u[3 * a..3 * a + 3].copy_from_slice(&x[3 * n..3 * n + 3]);
        }
        u
    }

    /// Cut the part into blocks and work out how they move for any force.
    fn divide(&self) -> Blocks {
        let (grid, joints) = (self.grid, self.joints);
        let corners = joints.at.len();
        let most = ((60.0 * corners as f64).sqrt() / 6.0) as usize;
        let most = most.clamp(4, MAX_BLOCKS);
        // The smallest blocks there are not too many of.
        let key = |n: usize, side: usize| {
            let i = grid.index(joints.at[n] as usize).map(|i| i / side);
            (i[2] * grid.m[1] + i[1]) * grid.m[0] + i[0]
        };
        let mut side = grid.m.into_iter().max().unwrap_or(1);
        let count = |side: usize| {
            let mut seen = vec![false; grid.points()];
            (0..corners).for_each(|n| seen[key(n, side)] = true);
            seen.iter().filter(|s| **s).count()
        };
        while side > 2 {
            let smaller = (side * 4 / 5).min(side - 1);
            if count(smaller) > most {
                break;
            }
            side = smaller;
        }
        // What hangs together within a block: two walls that pass through the
        // same one are blocks of their own.
        let mut up: Vec<u32> = (0..corners as u32).collect();
        fn top(up: &mut [u32], mut n: u32) -> u32 {
            while up[n as usize] != n {
                up[n as usize] = up[up[n as usize] as usize];
                n = up[n as usize];
            }
            n
        }
        for l in &joints.cells {
            let of = joints.of(grid, *l as usize);
            for b in 1..8 {
                let a = b & (b - 1);
                if key(of[a], side) == key(of[b], side) {
                    let (x, y) = (top(&mut up, of[a] as u32), top(&mut up, of[b] as u32));
                    up[x.max(y) as usize] = x.min(y);
                }
            }
        }
        let mut names: HashMap<(usize, u32), u32> = HashMap::new();
        let mut roots = 0;
        for n in 0..corners {
            roots += (up[n] == n as u32) as usize;
        }
        let split = roots <= 2 * most;
        let mut of = vec![NONE; corners];
        let mut list: Vec<Vec<u32>> = Vec::new();
        for n in (0..corners).filter(|n| !self.held[*n]) {
            let root = if split { top(&mut up, n as u32) } else { 0 };
            let b = *names.entry((key(n, side), root)).or_insert_with(|| {
                list.push(Vec::new());
                list.len() as u32 - 1
            });
            of[n] = b;
            list[b as usize].push(n as u32);
        }
        let middle: Vec<[f64; 3]> = list
            .iter()
            .map(|list| {
                let mut sum = [0.0; 3];
                for n in list {
                    let i = grid.index(joints.at[*n as usize] as usize);
                    (0..3).for_each(|k| sum[k] += i[k] as f64);
                }
                sum.map(|v| v / list.len() as f64)
            })
            .collect();
        let mut blocks = Blocks {
            of,
            list,
            middle,
            shrink: 1.0 / side as f64,
            answer: Vec::new(),
        };
        type Pairs = HashMap<(u32, u32), [[f64; 6]; 6]>;
        let pairs: Vec<Pairs> = joints
            .cells
            .par_chunks(4 * CHUNK)
            .enumerate()
            .map(|(chunk, cells)| {
                let mut pairs = Pairs::new();
                for (i, l) in cells.iter().enumerate() {
                    let c = chunk * 4 * CHUNK + i;
                    let corners = joints.of(grid, *l as usize);
                    let own = corners.map(|n| blocks.of[n]);
                    let plain = self.extra.plain(c);
                    // A cell that moves with its block puts up no force.
                    if plain && own.iter().all(|b| *b == own[0]) {
                        continue;
                    }
                    let shape = self.shape[c] as usize;
                    let (by, k) = (self.strength(c), &self.stiff[shape]);
                    let ways = corners.map(|n| blocks.ways(self, n));
                    for b in (0..8).filter(|b| own[*b] != NONE) {
                        // The forces on all corners when b's block moves.
                        let mut f = [[0.0; 6]; 24];
                        for r in 0..24 {
                            for w in 0..6 {
                                f[r][w] = by
                                    * (0..3).map(|j| k[r][3 * b + j] * ways[b][j][w]).sum::<f64>();
                            }
                        }
                        if !plain {
                            for a in 0..8 {
                                let link = self.extra.link(c, shape, grid.h, a, b);
                                for j in 0..3 {
                                    for w in 0..6 {
                                        f[3 * a + j][w] += link * ways[b][j][w];
                                    }
                                }
                            }
                        }
                        for a in (0..8).filter(|a| own[*a] != NONE) {
                            let to = pairs.entry((own[a], own[b])).or_insert([[0.0; 6]; 6]);
                            for v in 0..6 {
                                for w in 0..6 {
                                    to[v][w] += (0..3)
                                        .map(|j| ways[a][j][v] * f[3 * a + j][w])
                                        .sum::<f64>();
                                }
                            }
                        }
                    }
                }
                pairs
            })
            .collect();
        let size = 6 * blocks.list.len();
        let mut m = vec![0.0; size * size];
        for ((a, b), k) in pairs.iter().flatten() {
            for v in 0..6 {
                for w in 0..6 {
                    m[(6 * *a as usize + v) * size + 6 * *b as usize + w] += k[v][w];
                }
            }
        }
        // A part that nothing holds can go anywhere: keep its largest block
        // still, and the others move beside it.
        let loose = !self.held.contains(&true)
            && self.extra.grips.list.is_empty()
            && self.extra.shift == 0.0;
        if loose {
            let still = (0..blocks.list.len()).max_by_key(|b| blocks.list[*b].len());
            for p in still.into_iter().flat_map(|b| 6 * b..6 * b + 6) {
                for i in 0..size {
                    (m[p * size + i], m[i * size + p]) = (0.0, 0.0);
                }
            }
        }
        flip(&mut m, size);
        blocks.answer = m;
        blocks
    }

    /// The two guesses at how far the leftover forces `left` move the
    /// corners.
    fn guess(&self, left: &[f64], out: &mut [f64]) {
        let b = &self.blocks;
        let size = 6 * b.list.len();
        let push: Vec<f64> = b
            .list
            .par_iter()
            .flat_map_iter(|list| {
                let mut sum = [0.0; 6];
                for n in list {
                    let n = *n as usize;
                    let ways = b.ways(self, n);
                    for j in 0..3 {
                        for w in 0..6 {
                            sum[w] += ways[j][w] * left[3 * n + j];
                        }
                    }
                }
                sum
            })
            .collect();
        let shift: Vec<f64> = (0..size)
            .into_par_iter()
            .with_min_len(64)
            .map(|r| {
                let row = &b.answer[r * size..(r + 1) * size];
                let mut sum = [0.0; 8];
                for (r, p) in row.chunks_exact(8).zip(push.chunks_exact(8)) {
                    for k in 0..8 {
                        sum[k] += r[k] * p[k];
                    }
                }
                let rest = size / 8 * 8;
                sum.iter().sum::<f64>() + dot(&row[rest..], &push[rest..])
            })
            .collect();
        out.par_chunks_mut(3 * CHUNK)
            .enumerate()
            .for_each(|(c, out)| {
                for (i, out) in out.chunks_exact_mut(3).enumerate() {
                    let n = c * CHUNK + i;
                    let of = b.of[n];
                    if of == NONE {
                        out.fill(0.0);
                        continue;
                    }
                    let (e, r) = (&self.ease[n], &left[3 * n..3 * n + 3]);
                    let ways = b.ways(self, n);
                    let s = &shift[6 * of as usize..6 * of as usize + 6];
                    for j in 0..3 {
                        out[j] = dot(&e[3 * j..3 * j + 3], r) + dot(&ways[j], s);
                    }
                }
            });
    }

    /// The forces for some movements, nothing where it is held.
    pub fn apply(&self, x: &[f64], out: &mut [f64]) {
        out.par_chunks_mut(3 * CHUNK)
            .enumerate()
            .for_each(|(c, out)| {
                for (i, out) in out.chunks_exact_mut(3).enumerate() {
                    let n = c * CHUNK + i;
                    if self.held[n] {
                        out.fill(0.0);
                    } else {
                        out.copy_from_slice(&self.pull(n, x));
                    }
                }
            });
    }

    /// Find the movements at which the cells balance the forces `f`, until
    /// what is left over is `tolerance` times the load. Gives the movements,
    /// the steps taken and whether that was enough.
    pub fn solve(
        &self,
        f: &[f64],
        tolerance: f64,
        cancel: &AtomicBool,
        progress: &(dyn Fn(f32) + Sync),
    ) -> Result<(Vec<f64>, usize, bool), String> {
        const SPAN: usize = 3 * CHUNK;
        let mut left = f.to_vec();
        for (left, held) in left.chunks_exact_mut(3).zip(self.held) {
            if *held {
                left.fill(0.0);
            }
        }
        let mut x = vec![0.0; f.len()];
        let start = dot_all(&left, &left).sqrt();
        if start == 0.0 {
            return Ok((x, 0, true));
        }
        let mut eased = vec![0.0; f.len()];
        self.guess(&left, &mut eased);
        let mut way = eased.clone();
        let mut pulled = vec![0.0; f.len()];
        let mut power = dot_all(&left, &eased);
        let mut done = 0f32;
        for step in 0..MAX_STEPS {
            if step % 4 == 0 {
                if cancel.load(Ordering::Relaxed) {
                    return Err(STOPPED.into());
                }
                progress(done);
            }
            self.apply(&way, &mut pulled);
            let bend = dot_all(&pulled, &way);
            if bend.is_nan() || bend <= 0.0 {
                return Ok((x, step, false));
            }
            let far = power / bend;
            x.par_chunks_mut(SPAN)
                .zip(left.par_chunks_mut(SPAN))
                .zip(way.par_chunks(SPAN))
                .zip(pulled.par_chunks(SPAN))
                .for_each(|(((x, left), way), pulled)| {
                    for ((x, way), (left, pulled)) in
                        x.iter_mut().zip(way).zip(left.iter_mut().zip(pulled))
                    {
                        *x += far * way;
                        *left -= far * pulled;
                    }
                });
            let size = dot_all(&left, &left).sqrt();
            if size <= tolerance * start {
                return Ok((x, step + 1, true));
            }
            let near = (start / size).log10() / -tolerance.log10();
            done = done.max(near as f32).min(0.99);
            self.guess(&left, &mut eased);
            let next = dot_all(&left, &eased);
            let keep = next / power;
            power = next;
            way.par_chunks_mut(SPAN)
                .zip(eased.par_chunks(SPAN))
                .for_each(|(way, eased)| {
                    for (way, eased) in way.iter_mut().zip(eased) {
                        *way = eased + keep * *way;
                    }
                });
        }
        Ok((x, MAX_STEPS, false))
    }
}

impl Blocks {
    /// How a corner moves for each of the six ways its block can: along x, y
    /// and z, and turning about them.
    fn ways(&self, net: &Net, n: usize) -> [[f64; 6]; 3] {
        let b = self.of[n];
        if b == NONE {
            return [[0.0; 6]; 3];
        }
        let i = net.grid.index(net.joints.at[n] as usize);
        let mid = &self.middle[b as usize];
        let [x, y, z] = [0, 1, 2].map(|k| (i[k] as f64 - mid[k]) * self.shrink);
        [
            [1.0, 0.0, 0.0, 0.0, z, -y],
            [0.0, 1.0, 0.0, -z, 0.0, x],
            [0.0, 0.0, 1.0, y, -x, 0.0],
        ]
    }
}

/// Turn a symmetric matrix into its inverse, in place. A direction it does
/// nothing in (a block of one corner cannot turn) is left at nothing.
pub(crate) fn flip(m: &mut [f64], size: usize) {
    let own: Vec<f64> = (0..size).map(|i| m[i * size + i]).collect();
    let mut row = vec![0.0; size];
    for p in 0..size {
        let pivot = m[p * size + p];
        if pivot <= 1e-9 * own[p] || own[p] <= 0.0 {
            for i in 0..size {
                m[p * size + i] = 0.0;
                m[i * size + p] = 0.0;
            }
            continue;
        }
        row.copy_from_slice(&m[p * size..(p + 1) * size]);
        m.par_chunks_mut(size)
            .with_min_len(32)
            .enumerate()
            .for_each(|(i, line)| {
                if i == p {
                    line.iter_mut().for_each(|v| *v /= pivot);
                    line[p] = 1.0 / pivot;
                } else if line[p] != 0.0 {
                    let by = line[p] / pivot;
                    for (v, r) in line.iter_mut().zip(&row) {
                        *v -= by * r;
                    }
                    line[p] = -by;
                }
            });
    }
}
