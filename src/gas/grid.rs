//! The cells: cubes inside cubes, each half the size of the one it was made
//! from, cut by the skin of the body where they meet it.
//!
//! The result is a plain list of cells and of the faces between them, so that
//! the solver need not know how large its neighbours are. What leaves one
//! cell through a face enters the other, whatever their sizes.
use super::cut::{Cell, Cuts, Kind};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

type P = [f64; 3];

/// A quick hash for cell addresses, which are already well spread.
#[derive(Default)]
pub struct Quick(u64);
impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(*b as u64);
        }
    }
    fn write_u64(&mut self, v: u64) {
        let h = (self.0 ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = h ^ (h >> 29);
    }
}
type Map<V> = HashMap<u64, V, BuildHasherDefault<Quick>>;
pub type Set = HashSet<u64, BuildHasherDefault<Quick>>;

/// Address of a cell: its level (0 the coarsest) and place at that level.
fn key(level: usize, c: Cell) -> u64 {
    (level as u64) << 60 | (c[2] as u64) << 40 | (c[1] as u64) << 20 | c[0] as u64
}
fn unkey(k: u64) -> (usize, Cell) {
    let part = |s: u32| (k >> s & 0xfffff) as i32;
    ((k >> 60) as usize, [part(0), part(20), part(40)])
}

/// An open face between two cells; the gas goes from `a` to `b` along the
/// positive `axis`.
#[derive(Clone, Copy)]
pub struct Face {
    pub a: u32,
    pub b: u32,
    pub axis: u8,
    /// m2.
    pub area: f64,
    /// m, from the grid's corner.
    pub centre: P,
}

/// A stretch of a cell's edge with nothing but a wall, an opening or the far
/// air behind it.
#[derive(Clone, Copy)]
pub struct Edge {
    pub cell: u32,
    pub kind: Kind,
    /// Out of the gas, m2.
    pub area: P,
    pub size: f64,
    pub centre: P,
}

pub struct Grid {
    pub volume: Vec<f64>,
    pub centre: Vec<P>,
    /// Edge length of the cube a cell came from, in m.
    pub size: Vec<f64>,
    pub faces: Vec<Face>,
    pub edges: Vec<Edge>,
    /// For each cell, where its entries in `around` begin.
    pub first: Vec<u32>,
    /// Face number times two, plus one if the cell is the face's `b`.
    pub around: Vec<u32>,
    pub edge_first: Vec<u32>,
    /// Finest cell in m, and the number of levels below the coarsest.
    pub cell: f64,
    pub finest: usize,
    /// Slivers that were joined to a neighbour, and cells dropped because no
    /// air gets to them.
    pub joined: usize,
    pub pockets: usize,
    find: Map<u32>,
}

/// What to divide beyond the cells near the skin.
pub struct Plan {
    /// Coarsest cells along each axis, and levels below them.
    pub roots: [i32; 3],
    pub finest: usize,
    /// Cells of each level kept around the finer ones inside them.
    pub margin: i32,
    /// Boxes in finest cells inside which cells are at least of a level.
    pub boxes: Vec<(usize, P, P)>,
    /// Cells to divide besides, by address.
    pub divide: Set,
}

impl Plan {
    /// The cells to divide at each level.
    fn divided(&self, cuts: &Cuts) -> Vec<Set> {
        let mut out: Vec<Set> = (0..self.finest).map(|_| Set::default()).collect();
        for l in (0..self.finest).rev() {
            let mut set = Set::default();
            if l + 1 == self.finest {
                for c in &cuts.cells {
                    set.insert(key(l, c.cell.map(|v| v >> 1)));
                }
            } else {
                for k in &out[l + 1] {
                    set.insert(key(l, unkey(*k).1.map(|v| v >> 1)));
                }
            }
            let top = self.roots.map(|n| (n << l) - 1);
            // Wide enough, and one at least so that neighbours never differ
            // by more than a factor of two.
            for a in 0..3 {
                let now: Vec<u64> = set.iter().copied().collect();
                for k in now {
                    let c = unkey(k).1;
                    for d in -self.margin..=self.margin {
                        let mut n = c;
                        n[a] += d;
                        if n[a] >= 0 && n[a] <= top[a] {
                            set.insert(key(l, n));
                        }
                    }
                }
            }
            set.extend(self.divide.iter().filter(|k| unkey(**k).0 == l));
            let size = (1i64 << (self.finest - l)) as f64;
            for (level, lo, hi) in &self.boxes {
                if *level <= l {
                    continue;
                }
                let a: Cell = std::array::from_fn(|k| ((lo[k] / size).floor() as i32).max(0));
                let b: Cell =
                    std::array::from_fn(|k| ((hi[k] / size).ceil() as i32 - 1).min(top[k]));
                for z in a[2]..=b[2] {
                    for y in a[1]..=b[1] {
                        for x in a[0]..=b[0] {
                            set.insert(key(l, [x, y, z]));
                        }
                    }
                }
            }
            out[l] = set;
        }
        out
    }
}

fn spread(v: i32) -> u64 {
    let mut x = v as u64 & 0x1f_ffff;
    x = (x | x << 32) & 0x1f00000000ffff;
    x = (x | x << 16) & 0x1f0000ff0000ff;
    x = (x | x << 8) & 0x100f00f00f00f00f;
    x = (x | x << 4) & 0x10c30c30c30c30c3;
    (x | x << 2) & 0x1249249249249249
}

/// Cells smaller than this part of a whole one join a neighbour.
const SLIVER: f64 = 0.3;

fn root(up: &mut [u32], mut i: u32) -> u32 {
    while up[i as usize] != i {
        up[i as usize] = up[up[i as usize] as usize];
        i = up[i as usize];
    }
    i
}

/// Builds the cells. `cell` is the size of the finest in m; the grid's corner
/// is that of `cuts`.
pub fn build(cuts: &Cuts, plan: &Plan, cell: f64) -> Result<Grid, String> {
    let finest = plan.finest;
    let divided = plan.divided(cuts);
    let place: HashMap<Cell, u32> = cuts
        .cells
        .iter()
        .enumerate()
        .map(|(i, c)| (c.cell, i as u32))
        .collect();

    // The cells left whole, and those cut, in an order that keeps neighbours
    // close in memory.
    let mut leaves: Vec<(u64, u64)> = Vec::new();
    let mut stack = Vec::new();
    for z in 0..plan.roots[2] {
        for y in 0..plan.roots[1] {
            for x in 0..plan.roots[0] {
                stack.push((0, [x, y, z]));
            }
        }
    }
    while let Some((l, c)) = stack.pop() {
        if l < finest && divided[l].contains(&key(l, c)) {
            for i in 0..8 {
                stack.push((
                    l + 1,
                    [
                        c[0] * 2 + (i & 1),
                        c[1] * 2 + (i >> 1 & 1),
                        c[2] * 2 + (i >> 2),
                    ],
                ));
            }
            continue;
        }
        let fine = c.map(|v| v << (finest - l));
        let gas = match place.get(&fine) {
            Some(i) if l == finest => {
                let c = &cuts.cells[*i as usize];
                c.volume > 0.0 && c.open.iter().any(|o| o.area > 0.0)
            }
            _ => cuts.gas(fine),
        };
        if gas {
            let order = spread(fine[0]) | spread(fine[1]) << 1 | spread(fine[2]) << 2;
            leaves.push((order, key(l, c)));
        }
    }
    if leaves.is_empty() {
        return Err("There is no room for gas in this shape at this cell size.".into());
    }
    if leaves.len() > 30_000_000 {
        return Err("That is more cells than fit in memory. Use fewer.".into());
    }
    leaves.par_sort_unstable();
    let number: Map<u32> = leaves
        .iter()
        .enumerate()
        .map(|(i, l)| (l.1, i as u32))
        .collect();

    let cut_of = |k: u64| -> Option<&super::cut::Cut> {
        let (l, c) = unkey(k);
        if l < finest {
            return None;
        }
        place.get(&c).map(|i| &cuts.cells[*i as usize])
    };
    // Faces, each found from the smaller of its two cells.
    let found: Vec<(Vec<Face>, Vec<Edge>)> = leaves
        .par_iter()
        .enumerate()
        .map(|(i, (_, k))| {
            let (l, c) = unkey(*k);
            let cut = cut_of(*k);
            let size = (1i64 << (finest - l)) as f64;
            let corner: P = c.map(|v| v as f64 * size);
            let (mut faces, mut edges) = (Vec::new(), Vec::new());
            for a in 0..3 {
                for side in 0..2 {
                    let (area, centre) = match cut {
                        Some(c) => {
                            let o = c.open[2 * a + side];
                            (o.area, o.centre)
                        }
                        None => {
                            let mut m = corner.map(|v| v + 0.5 * size);
                            m[a] = corner[a] + side as f64 * size;
                            (size * size, m)
                        }
                    };
                    if area <= 0.0 {
                        continue;
                    }
                    let mut n = c;
                    n[a] += 2 * side as i32 - 1;
                    let (area, centre) = (area * cell * cell, centre.map(|v| v * cell));
                    if n[a] < 0 || n[a] >= plan.roots[a] << l {
                        let mut v = [0.0; 3];
                        v[a] = area * (2.0 * side as f64 - 1.0);
                        edges.push(Edge {
                            cell: i as u32,
                            kind: Kind::Far,
                            area: v,
                            size: area,
                            centre,
                        });
                        continue;
                    }
                    let other = match number.get(&key(l, n)) {
                        // An equal is met from below only.
                        Some(j) if side == 1 => *j,
                        Some(_) => continue,
                        None if l == 0 => continue,
                        None => match number.get(&key(l - 1, n.map(|v| v >> 1))) {
                            Some(j) => *j,
                            None => continue,
                        },
                    };
                    let (a_, b_) = if side == 1 {
                        (i as u32, other)
                    } else {
                        (other, i as u32)
                    };
                    faces.push(Face {
                        a: a_,
                        b: b_,
                        axis: a as u8,
                        area,
                        centre,
                    });
                }
            }
            if let Some(c) = cut {
                edges.extend(c.skin.iter().map(|s| Edge {
                    cell: i as u32,
                    kind: s.kind,
                    area: s.area.map(|v| v * cell * cell),
                    size: s.size * cell * cell,
                    centre: s.centre.map(|v| v * cell),
                }));
            }
            (faces, edges)
        })
        .collect();
    let mut faces: Vec<Face> = Vec::with_capacity(leaves.len() * 3);
    let mut edges: Vec<Edge> = Vec::new();
    for (f, e) in found {
        faces.extend(f);
        edges.extend(e);
    }

    // Slivers join the neighbour they share the most with.
    let unit = cell.powi(3);
    let n = leaves.len();
    let mut up: Vec<u32> = (0..n as u32).collect();
    let mut volume: Vec<f64> = leaves
        .iter()
        .map(|(_, k)| {
            let whole = ((1i64 << (finest - unkey(*k).0)) as f64).powi(3);
            cut_of(*k).map_or(whole, |c| c.volume) * unit
        })
        .collect();
    let single = volume.clone();
    let mut joined = 0;
    for _ in 0..8 {
        let mut best: HashMap<u32, (f64, u32)> = HashMap::new();
        for f in &faces {
            let (a, b) = (root(&mut up, f.a), root(&mut up, f.b));
            if a == b {
                continue;
            }
            for (i, j) in [(a, b), (b, a)] {
                if volume[i as usize] < SLIVER * unit {
                    let e = best.entry(i).or_insert((0.0, j));
                    // Areas within a rounding error are equal, and the lower
                    // number wins, so that every run is the same.
                    if f.area > e.0 * (1.0 + 1e-9) {
                        *e = (f.area, j);
                    }
                }
            }
        }
        if best.is_empty() {
            break;
        }
        let mut order: Vec<_> = best.into_iter().collect();
        order.sort_by(|a, b| {
            volume[a.0 as usize]
                .total_cmp(&volume[b.0 as usize])
                .then(a.0.cmp(&b.0))
        });
        for (i, (_, j)) in order {
            let (a, b) = (root(&mut up, i), root(&mut up, j));
            if a != b && volume[a as usize] < SLIVER * unit {
                up[a as usize] = b;
                volume[b as usize] += volume[a as usize];
                joined += 1;
            }
        }
    }

    // Only what the air can reach counts: from the openings, or else the
    // largest room.
    let mut room: Vec<u32> = up.clone();
    for f in &faces {
        let (a, b) = (root(&mut up, f.a), root(&mut up, f.b));
        let (a, b) = (root(&mut room, a), root(&mut room, b));
        if a != b {
            room[a.max(b) as usize] = a.min(b);
        }
    }
    let mut keep: HashSet<u32> = HashSet::new();
    for e in edges.iter().filter(|e| e.kind != Kind::Wall) {
        let r = root(&mut up, e.cell);
        keep.insert(root(&mut room, r));
    }
    if keep.is_empty() {
        let mut total: HashMap<u32, f64> = HashMap::new();
        for i in 0..n as u32 {
            let r = root(&mut up, i);
            *total.entry(root(&mut room, r)).or_default() += single[i as usize];
        }
        keep.extend(
            total
                .iter()
                .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)))
                .map(|(k, _)| *k),
        );
    }

    const NONE: u32 = u32::MAX;
    let mut new = vec![NONE; n];
    let mut count = 0;
    let mut pockets = 0;
    for i in 0..n as u32 {
        let r = root(&mut up, i);
        if r == i {
            if keep.contains(&root(&mut room, r)) {
                new[i as usize] = count;
                count += 1;
            } else {
                pockets += 1;
            }
        }
    }
    let of: Vec<u32> = (0..n as u32)
        .map(|i| new[root(&mut up, i) as usize])
        .collect();
    let m = count as usize;
    let mut g = Grid {
        volume: vec![0.0; m],
        centre: vec![[0.0; 3]; m],
        size: vec![0.0; m],
        faces: Vec::with_capacity(faces.len()),
        edges: Vec::with_capacity(edges.len()),
        first: vec![0; m + 1],
        around: Vec::new(),
        edge_first: vec![0; m + 1],
        cell,
        finest,
        joined,
        pockets,
        find: Map::default(),
    };
    for (i, (_, k)) in leaves.iter().enumerate() {
        let j = of[i];
        if j == NONE {
            continue;
        }
        g.find.insert(*k, j);
        let j = j as usize;
        let (l, c) = unkey(*k);
        let size = (1i64 << (finest - l)) as f64;
        let middle = cut_of(*k).map_or(c.map(|v| (v as f64 + 0.5) * size), |c| c.centre);
        g.volume[j] += single[i];
        g.size[j] = g.size[j].max(size * cell);
        for a in 0..3 {
            g.centre[j][a] += middle[a] * cell * single[i];
        }
    }
    for j in 0..m {
        for a in 0..3 {
            g.centre[j][a] /= g.volume[j];
        }
    }
    for f in &faces {
        let (a, b) = (of[f.a as usize], of[f.b as usize]);
        if a != b && a != NONE && b != NONE {
            g.faces.push(Face { a, b, ..*f });
        }
    }
    for e in &edges {
        if of[e.cell as usize] != NONE {
            g.edges.push(Edge {
                cell: of[e.cell as usize],
                ..*e
            });
        }
    }
    g.edges.sort_by_key(|e| e.cell);
    for e in &g.edges {
        g.edge_first[e.cell as usize + 1] += 1;
    }
    for f in &g.faces {
        g.first[f.a as usize + 1] += 1;
        g.first[f.b as usize + 1] += 1;
    }
    for i in 0..m {
        g.first[i + 1] += g.first[i];
        g.edge_first[i + 1] += g.edge_first[i];
    }
    let mut at: Vec<u32> = g.first[..m].to_vec();
    g.around = vec![0; g.faces.len() * 2];
    for (i, f) in g.faces.iter().enumerate() {
        for (c, side) in [(f.a, 0), (f.b, 1)] {
            g.around[at[c as usize] as usize] = 2 * i as u32 + side;
            at[c as usize] += 1;
        }
    }
    Ok(g)
}

impl Grid {
    pub fn len(&self) -> usize {
        self.volume.len()
    }

    /// The cell holding a point given in finest cells from the corner.
    pub fn at(&self, p: P) -> Option<u32> {
        if p.iter().any(|v| *v < 0.0) {
            return None;
        }
        let c = p.map(|v| v as i32);
        (0..=self.finest)
            .rev()
            .find_map(|l| self.find.get(&key(l, c.map(|v| v >> (self.finest - l)))))
            .copied()
    }

    /// The address of every cell that may be divided again, with its number.
    pub fn whole(&self) -> impl Iterator<Item = (u64, u32)> + '_ {
        self.find
            .iter()
            .filter(|(k, _)| unkey(**k).0 < self.finest)
            .map(|(k, i)| (*k, *i))
    }
}
