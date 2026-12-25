//! Finer cells only where they are needed: in passages a few cells across,
//! such as the tunnels under a racing car's floor, and around small turning
//! parts. A passage of three cells cannot carry the air a real one does: it
//! chokes, and the lift comes out with the wrong sign.
//!
//! Passages are found from the shape itself, not from its cells, so one too
//! thin for the grid to see at all is found too. Each gets a patch: a box of
//! cells half, a quarter or an eighth the size, one inside the other, as far
//! as the budget of cells and of time goes. The finer ones cover only the
//! narrower parts of the passage.

use super::{B, Level, body, cast, rim};

/// Cells a passage should be high.
const ROOMY: f64 = 8.0;
/// The most times cells are halved.
pub(super) const DEEPEST: usize = 3;
/// The most cells in all patches together.
const PATCH_CELLS: f64 = 4_000_000.0;
/// The most work the patches may add, as a multiple of the work without. A
/// gap of one cell needs 6 to get its 8: with 3, a body 20 mm off the road
/// had 0.82 of downforce where 1.18 was measured, with 7 it has 1.06.
const PATCH_WORK: f64 = 7.0;
/// Cells of the coarser grid kept between a patch and anything else.
const APART: i64 = 4;

/// The road under one ray: where it is, and the height of the air between
/// the road and the body, in mm.
pub(super) struct Clear {
    pub at: [f64; 2],
    pub gap: f64,
}

/// A place that wants finer cells, in tunnel axes and mm.
#[derive(Clone, Debug)]
pub(super) struct Want {
    /// The box that wants its cells halved once, the part of it that wants
    /// them halved again, and so on: a tunnel's throat needs finer cells
    /// than its mouth.
    pub boxes: Vec<[[f64; 3]; 2]>,
    /// A turning part is in it, so it cannot be left out.
    pub must: bool,
}

impl Want {
    pub fn halvings(&self) -> usize {
        self.boxes.len()
    }
}

/// One stretch of air between two walls along a ray.
struct Stretch {
    ray: [usize; 2],
    from: f64,
    to: f64,
}

/// Every passage across the wind that is less than `ROOMY` cells wide, up or
/// sideways, and the clearance to the road wherever the body is over it.
/// Passages narrow along the wind are left alone: air crosses those, it is
/// not carried by them.
pub(super) fn passages(
    tris: &[[[f64; 3]; 3]],
    lo: [f64; 3],
    hi: [f64; 3],
    h: f64,
    road: Option<f64>,
) -> (Vec<Want>, Vec<Clear>) {
    let mut wants = Vec::new();
    let mut under = Vec::new();
    for axis in [2, 1] {
        // Turn the axes so that the rays, which run along x, run along `axis`.
        let turn = [axis, (axis + 1) % 3, (axis + 2) % 3];
        let turned: Vec<[[f64; 3]; 3]> =
            tris.iter().map(|t| t.map(|p| turn.map(|k| p[k]))).collect();
        let origin = [lo[turn[1]] + 0.5 * h, lo[turn[2]] + 0.5 * h];
        let n = [1, 2].map(|k| ((hi[turn[k]] - lo[turn[k]]) / h).ceil() as usize);
        let mut hits: Vec<Vec<(f64, i32)>> = vec![Vec::new(); n[0] * n[1]];
        cast(&turned, origin, h, n, |a, b, x, w| {
            hits[b * n[0] + a].push((x, w))
        });
        let mut found: Vec<Stretch> = Vec::new();
        for (r, hits) in hits.iter_mut().enumerate() {
            hits.sort_by(|a, b| a.0.total_cmp(&b.0));
            let ray = [r % n[0], r / n[0]];
            let mut depth = 0;
            // The road is a wall below everything.
            let mut wall = road.filter(|_| axis == 2);
            for (i, (x, w)) in hits.iter().enumerate() {
                if depth == 0
                    && let Some(from) = wall
                {
                    if i == 0 && axis == 2 {
                        under.push(Clear {
                            at: [0, 1].map(|k| origin[k] + ray[k] as f64 * h),
                            gap: x - from,
                        });
                    }
                    if x - from > 0.05 * h && x - from < ROOMY * h {
                        found.push(Stretch { ray, from, to: *x });
                    }
                }
                depth += w;
                if depth == 0 {
                    wall = Some(*x);
                }
            }
        }
        for group in together(&found, n) {
            // A few stray rays, such as those by a wheel's foot, are no passage.
            if group.len() < 12 {
                continue;
            }
            let mut size: Vec<f64> = group
                .iter()
                .map(|i| found[*i].to - found[*i].from)
                .collect();
            size.sort_by(f64::total_cmp);
            let narrow = size[size.len() / 4];
            let halvings = (ROOMY * h / narrow).log2().ceil().max(0.0) as usize;
            if halvings == 0 {
                continue;
            }
            let box_of = |halvings: i32| {
                // Cells before this halving, and what they are too coarse for.
                let cell = h / 2f64.powi(halvings - 1);
                let mut b = [[f64::MAX; 3], [f64::MIN; 3]];
                for s in group.iter().map(|i| &found[*i]) {
                    if s.to - s.from >= ROOMY * cell {
                        continue;
                    }
                    let across = [0, 1].map(|k| origin[k] + s.ray[k] as f64 * h);
                    for (k, from, to) in [
                        (turn[0], s.from - 2.0 * cell, s.to + 2.0 * cell),
                        (turn[1], across[0] - 3.0 * cell, across[0] + 3.0 * cell),
                        (turn[2], across[1] - 3.0 * cell, across[1] + 3.0 * cell),
                    ] {
                        b[0][k] = b[0][k].min(from);
                        b[1][k] = b[1][k].max(to);
                    }
                }
                b
            };
            let want = Want {
                boxes: (1..=halvings.min(DEEPEST) as i32).map(box_of).collect(),
                must: false,
            };
            wants.push(want);
        }
    }
    (wants, under)
}

/// Stretches on neighbouring rays that open into each other.
fn together(found: &[Stretch], n: [usize; 2]) -> Vec<Vec<usize>> {
    let mut on: Vec<Vec<usize>> = vec![Vec::new(); n[0] * n[1]];
    for (i, s) in found.iter().enumerate() {
        on[s.ray[1] * n[0] + s.ray[0]].push(i);
    }
    let mut seen = vec![false; found.len()];
    let mut groups = Vec::new();
    for start in 0..found.len() {
        if std::mem::replace(&mut seen[start], true) {
            continue;
        }
        let (mut group, mut next) = (Vec::new(), vec![start]);
        while let Some(i) = next.pop() {
            group.push(i);
            let s = &found[i];
            for (da, db) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (a, b) = (s.ray[0] as i64 + da, s.ray[1] as i64 + db);
                if a < 0 || b < 0 || a >= n[0] as i64 || b >= n[1] as i64 {
                    continue;
                }
                for &j in &on[b as usize * n[0] + a as usize] {
                    if !seen[j] && found[j].from < s.to && s.from < found[j].to {
                        seen[j] = true;
                        next.push(j);
                    }
                }
            }
        }
        groups.push(group);
    }
    groups
}

/// A box in cells of some grid, counted from the datum.
type Cells = [[i64; 3]; 2];

/// The trunk as patches need to know it.
pub(super) struct Trunk {
    pub h: f64,
    pub datum: [f64; 3],
    /// Its own cells, from the datum.
    pub own: Cells,
    pub ground: bool,
    /// Cells and work (cell updates per step of the trunk) of the chain.
    pub work: f64,
    /// Boxes no patch may touch, in mm: turning parts that live on the trunk.
    pub keep_off: Vec<[[f64; 3]; 2]>,
}

/// The boxes of a want's patches, coarsest first, or None if they do not fit
/// in the trunk.
fn boxes(t: &Trunk, w: &Want) -> Option<Vec<Cells>> {
    let mut out: Vec<Cells> = Vec::new();
    for level in (1..=w.halvings()).rev() {
        let [lo, hi] = w.boxes[level - 1];
        let cell = t.h / (1u64 << level) as f64;
        let mut b = [[0i64; 3]; 2];
        for k in 0..3 {
            let mut from = ((lo[k] - t.datum[k]) / cell / 2.0).floor() as i64;
            let mut to = ((hi[k] - t.datum[k]) / cell / 2.0).ceil() as i64;
            if let Some(finer) = out.last() {
                // Room for the border and a few cells more around the finer.
                from = from.min((finer[0][k] / 2 - APART).div_euclid(2));
                to = to.max(-(-(finer[1][k] / 2 + APART)).div_euclid(2));
            }
            (b[0][k], b[1][k]) = (2 * from, 2 * to);
            // Inside the trunk, with cells to spare.
            let halves = 1i64 << level;
            let spare = APART * ((1 << level) - 1);
            let least = (t.own[0][k] + 1) * halves + spare;
            let most = (t.own[1][k] - 1) * halves - spare;
            let floor = t.ground && k == 2;
            if k == 0 {
                // The inner loop works on whole blocks along the wind.
                let block = B as i64;
                let long = |b: &Cells| (b[1][0] - b[0][0] + block - 1) / block * block;
                let mut length = long(&b);
                while length > most - least {
                    length -= block;
                }
                if length <= 0 {
                    return None;
                }
                b[0][0] = b[0][0].min(most - length).max(least);
                b[0][0] -= b[0][0].rem_euclid(2);
                b[1][0] = b[0][0] + length;
            } else {
                if !floor {
                    b[0][k] = b[0][k].max(least + least.rem_euclid(2));
                }
                b[1][k] = b[1][k].min(most - most.rem_euclid(2));
            }
            if floor && b[0][k] < 2 * APART {
                b[0][k] = 0;
            }
            if b[1][k] - b[0][k] < 4 {
                return None;
            }
        }
        // Whatever was cut short above, the finer grid still has to fit.
        if let Some(finer) = out.last() {
            for k in 0..3 {
                let below = finer[0][k] / 2 - b[0][k];
                let floor = t.ground && k == 2 && finer[0][k] == 0;
                if (below < 2 && !floor) || b[1][k] - finer[1][k] / 2 < 2 {
                    return None;
                }
            }
        }
        out.push(b);
    }
    out.reverse();
    Some(out)
}

pub(super) fn cost(chain: &[Cells]) -> (f64, f64) {
    let (mut cells, mut work) = (0.0, 0.0);
    for (i, b) in chain.iter().enumerate() {
        let n: f64 = (0..3).map(|k| (b[1][k] - b[0][k] + 4) as f64).product();
        cells += n;
        work += n * (2u64 << i) as f64;
    }
    (cells, work)
}

fn touch(a: &Cells, b: &Cells) -> bool {
    // Both in cells half the trunk's.
    (0..3).all(|k| a[0][k] < b[1][k] + 2 * APART && b[0][k] < a[1][k] + 2 * APART)
}

/// Settle which patches to lay: those that would touch become one, and the
/// dearest are made coarser until all are within the budget. Returns each
/// want with its boxes, coarsest first, and whether anything was cut back.
pub(super) fn plan(t: &Trunk, mut wants: Vec<Want>) -> (Vec<(Want, Vec<Cells>)>, bool) {
    let mut short = false;
    let kept: Vec<Cells> = t
        .keep_off
        .iter()
        .map(|b| {
            [0, 1].map(|s| {
                std::array::from_fn(|k| ((b[s][k] - t.datum[k]) / t.h * 2.0).round() as i64)
            })
        })
        .collect();
    loop {
        let mut laid: Vec<(Want, Vec<Cells>)> = Vec::new();
        for w in std::mem::take(&mut wants) {
            match boxes(t, &w) {
                Some(b) if !b.is_empty() && (w.must || !kept.iter().any(|k| touch(k, &b[0]))) => {
                    laid.push((w, b))
                }
                _ => short |= w.halvings() > 0,
            }
        }
        // Two that touch: one box around both.
        let pair = (0..laid.len()).find_map(|i| {
            (i + 1..laid.len())
                .find(|j| touch(&laid[i].1[0], &laid[*j].1[0]))
                .map(|j| (i, j))
        });
        if let Some((i, j)) = pair {
            let b = laid.remove(j).0;
            let a = &mut laid[i].0;
            for (i, other) in b.boxes.into_iter().enumerate() {
                let Some(mine) = a.boxes.get_mut(i) else {
                    a.boxes.push(other);
                    continue;
                };
                for k in 0..3 {
                    mine[0][k] = mine[0][k].min(other[0][k]);
                    mine[1][k] = mine[1][k].max(other[1][k]);
                }
            }
            a.must |= b.must;
            wants = laid.into_iter().map(|l| l.0).collect();
            continue;
        }
        let total = laid
            .iter()
            .map(|l| cost(&l.1))
            .fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
        if total.0 <= PATCH_CELLS && total.1 <= PATCH_WORK * t.work {
            return (laid, short);
        }
        // Over budget: the dearest gives way, passages before turning parts.
        let dearest = laid
            .iter()
            .enumerate()
            .filter(|(_, l)| !l.0.must)
            .max_by(|a, b| cost(&a.1.1).1.total_cmp(&cost(&b.1.1).1))
            .or(laid
                .iter()
                .enumerate()
                .filter(|(_, l)| l.0.halvings() > 1)
                .max_by(|a, b| cost(&a.1.1).1.total_cmp(&cost(&b.1.1).1)))
            .map(|(i, _)| i);
        let Some(i) = dearest else {
            return (laid, short);
        };
        laid[i].0.boxes.pop();
        short = true;
        wants = laid
            .into_iter()
            .map(|l| l.0)
            .filter(|w| w.halvings() > 0)
            .collect();
    }
}

/// Put the grids of a plan into the nest, each inside the one before it.
/// Returns the index of the finest grid of each want.
pub(super) fn lay(
    levels: &mut Vec<Level>,
    trunk: usize,
    t: &Trunk,
    plan: &[(Want, Vec<Cells>)],
    tris: &[[[f64; 3]; 3]],
    nu: f64,
) -> Vec<usize> {
    let mut finest = Vec::new();
    for (_, chain) in plan {
        let (mut parent, mut around) = (trunk, t.own);
        for (i, b) in chain.iter().enumerate() {
            let ratio = 0.5f64.powi(i as i32 + 1);
            let h = t.h * ratio;
            let ground = t.ground && b[0][2] == 0;
            let edge = rim(false, ground);
            let n = [0, 1, 2].map(|k| (b[1][k] - b[0][k]) as usize + edge[k][0] + edge[k][1]);
            let origin =
                [0, 1, 2].map(|k| t.datum[k] + (b[0][k] as f64 - edge[k][0] as f64 + 0.5) * h);
            let lo = [0, 1, 2].map(|k| edge[k][0]);
            let hi = [0, 1, 2].map(|k| n[k] - edge[k][1]);
            let up = &levels[parent];
            let slippery = up.slippery && ground;
            let place = body::Place {
                n,
                h,
                origin,
                first: lo,
                end: hi,
                ground,
                slippery,
            };
            let (solid, _) = body::fill(tris, &place);
            let held = body::embed(tris, &place, solid);
            let at = [0, 1, 2].map(|k| (b[0][k] / 2 - around[0][k]) as usize + up.lo[k]);
            let mut level = Level {
                wall: None,
                n,
                h,
                origin,
                lo,
                hi,
                at,
                kids: Vec::new(),
                holes: Vec::new(),
                ratio,
                cut: None,
                solid: held.solid,
                links: held.links,
                rows: held.rows,
                runs: held.runs,
                ground,
                slippery,
                outer: false,
                pivot: [0, 1, 2].map(|k| ((up.origin[k] + up.pivot[k] * up.h) - origin[k]) / h),
                speed: up.speed,
                tau: vec![(0.5 + 3.0 * nu / ratio) as f32; n[0]],
                les: up.les,
            };
            let hole = [
                at,
                [0, 1, 2].map(|k| at[k] + ((b[1][k] - b[0][k]) / 2) as usize),
            ];
            let me = levels.len();
            levels[parent].kids.push(me);
            levels[parent].give_up(hole);
            level.cut = body::Cut::new(&level, &levels[parent], &held.nearest, &held.planes);
            levels.push(level);
            (parent, around) = (me, *b);
        }
        finest.push(parent);
    }
    finest
}

impl Level {
    /// Leave these cells to a finer grid: the links in them go, and links
    /// beside them no longer read from them.
    fn give_up(&mut self, hole: [[usize; 3]; 2]) {
        self.holes.push(hole);
        let inside = |c: [usize; 3]| (0..3).all(|k| (hole[0][k]..hole[1][k]).contains(&c[k]));
        for z in 0..self.n[2] {
            let old = std::mem::take(&mut self.links[z]);
            if old.is_empty() {
                continue;
            }
            let rows = std::mem::take(&mut self.rows[z]);
            let mut kept = Vec::with_capacity(old.len());
            let mut starts = vec![0u32; rows.len()];
            for y in 0..rows.len() - 1 {
                starts[y] = kept.len() as u32;
                for l in &old[rows[y] as usize..rows[y + 1] as usize] {
                    if inside([l.x as usize, y, z]) {
                        continue;
                    }
                    let c = super::C[l.dir as usize];
                    let far = [l.x as i32 + c[0], y as i32 + c[1], z as i32 + c[2]];
                    let mut l = *l;
                    l.far &= !inside(far.map(|v| v.max(0) as usize));
                    kept.push(l);
                }
            }
            starts[rows.len() - 1] = kept.len() as u32;
            self.links[z] = kept;
            self.rows[z] = starts;
        }
    }
}
