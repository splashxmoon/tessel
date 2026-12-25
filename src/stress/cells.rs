//! The part as cubes on a lattice, shared by the stress check and the heat
//! check. Cells deep in the part are whole. A cell the surface runs through
//! keeps only the material that is really in it, as the 27 moments the sums
//! need, so slanted and curved surfaces do not become stairs.
//!
//! The moments come from lines through the middles of 5 x 5 x 5 sub-cells
//! along x, y and z, cut exactly where they meet the mesh. A flat side along
//! the axes comes out exact wherever it lies, a slanted or curved one to
//! about a thousandth of a cell's volume.
use crate::mesh::Mesh;
use rayon::prelude::*;
use std::collections::HashMap;

/// Where something is or points, mm.
pub(crate) type P = [f64; 3];
/// The mean over a whole cell of x^a y^b z^c in the material (nothing where
/// there is none), at a + 3 b + 9 c, with x, y and z from -1 to 1 across it.
pub(crate) type Moments = [f64; 27];

pub(crate) const NONE: u32 = u32::MAX;
/// The shape number of a whole cell.
pub(crate) const FULL: u32 = 0;
/// The most cells of solid that are solved for.
pub(crate) const MAX_SOLID: usize = 2_000_000;
/// The most lattice points, solid or not, that memory is spent on.
const MAX_LATTICE: usize = 48_000_000;
/// The most differently cut cells: each takes a matrix of its own.
const MAX_SHAPES: usize = 250_000;
/// The mean of x^a y^b z^c up to the fourth power of each, at a + 5 b + 25 c:
/// what second order cells need.
pub(crate) type Rich = [f64; 125];
/// How many cells there may be, and how finely the cut ones are measured.
#[derive(Clone, Copy)]
pub(crate) struct Room {
    pub solid: usize,
    pub lattice: usize,
    pub shapes: usize,
    /// For second order cells: keeps the `Rich` moments, off finer lines.
    pub rich: bool,
}
const PLAIN: Room = Room {
    solid: MAX_SOLID,
    lattice: MAX_LATTICE,
    shapes: MAX_SHAPES,
    rich: false,
};
/// Sub-cells along a cell's side. Odd, so that one is in the middle.
const SUB: usize = 5;
/// The same for second order cells, which are larger.
const FINE_SUB: usize = 9;
/// A cell with less material than this in it is taken as empty.
const SLIVER: f64 = 0.01;

/// Which side of the edge a-b the point is on. Neighbouring triangles always
/// agree, so a ray can neither slip between them nor hit both.
fn side(a: P, b: P, y: f64, z: f64) -> bool {
    let swap = (a[1], a[2]) > (b[1], b[2]);
    let (p, q) = if swap { (b, a) } else { (a, b) };
    ((q[1] - p[1]) * (z - p[2]) - (q[2] - p[2]) * (y - p[1]) >= 0.0) != swap
}

/// Where the line along x at (y, z) goes through a triangle, and whether it
/// goes in there (1) or comes out (-1).
fn pierce(t: &[P; 3], y: f64, z: f64) -> Option<(f64, i32)> {
    let [a, b, c] = *t;
    let e = [[b[1] - a[1], b[2] - a[2]], [c[1] - a[1], c[2] - a[2]]];
    let area = e[0][0] * e[1][1] - e[0][1] * e[1][0];
    if area == 0.0 {
        return None;
    }
    let s = side(a, b, y, z);
    if s != side(b, c, y, z) || s != side(c, a, y, z) {
        return None;
    }
    let (dy, dz) = (y - a[1], z - a[2]);
    let u = (dy * e[1][1] - dz * e[1][0]) / area;
    let v = (dz * e[0][0] - dy * e[0][1]) / area;
    let x = a[0] + u * (b[0] - a[0]) + v * (c[0] - a[0]);
    Some((x, if area < 0.0 { 1 } else { -1 }))
}

/// The lattice. A cell goes by the number of its lowest corner, so cells and
/// points share one numbering, and a spare layer of points all round means a
/// neighbour is never out of range.
pub(crate) struct Grid {
    /// Points along each axis: three more than cells.
    pub m: [usize; 3],
    /// Cell size, mm.
    pub h: f64,
    /// Where point (0, 0, 0) is, mm.
    pub lo: P,
}

impl Grid {
    /// The step from a cell to its corner `a`: bit k of `a` is one point
    /// along axis k.
    pub fn corner(&self, a: usize) -> usize {
        (a & 1) + (a >> 1 & 1) * self.m[0] + (a >> 2) * self.m[0] * self.m[1]
    }

    pub fn points(&self) -> usize {
        self.m.iter().product()
    }

    pub fn index(&self, l: usize) -> [usize; 3] {
        [
            l % self.m[0],
            l / self.m[0] % self.m[1],
            l / (self.m[0] * self.m[1]),
        ]
    }

    /// Where a point is, mm.
    pub fn point(&self, l: usize) -> P {
        let i = self.index(l);
        [0, 1, 2].map(|k| self.lo[k] + i[k] as f64 * self.h)
    }

    /// The middle of a cell, mm.
    pub fn centre(&self, l: usize) -> P {
        self.point(l).map(|v| v + self.h / 2.0)
    }

    /// The cell across side `side` of cell `l`: -x, +x, -y, +y, -z, +z.
    pub fn beyond(&self, l: usize, side: usize) -> usize {
        let step = self.corner(1 << (side / 2));
        if side % 2 == 1 { l + step } else { l - step }
    }

    /// A place in a cell's own measure: -1 to 1 across it.
    pub fn local(&self, l: usize, p: P) -> P {
        let c = self.centre(l);
        [0, 1, 2].map(|k| ((p[k] - c[k]) * 2.0 / self.h).clamp(-1.0, 1.0))
    }

    /// The numbers of cells, lattice spares left off.
    pub fn dims(&self) -> [usize; 3] {
        self.m.map(|m| m - 3)
    }

    /// The lattice number of the `i`-th cell of a field, x fastest.
    pub fn place(&self, i: usize) -> usize {
        let n = self.dims();
        ((i / (n[0] * n[1]) + 1) * self.m[1] + i / n[0] % n[1] + 1) * self.m[0] + i % n[0] + 1
    }

    /// The lines through the middles of the cells: a hair off, so that they
    /// miss edges and sides that lie exactly on the grid.
    fn line(&self, k: usize, i: usize) -> f64 {
        const HAIR: P = [2.1e-4, 1.3e-4, 0.7e-4];
        self.lo[k] + self.h * (0.5 + HAIR[k] + i as f64)
    }
}

/// How the trilinear shape of corner `a` reads at a place in a cell.
pub(crate) fn weight(a: usize, p: P) -> f64 {
    (0..3)
        .map(|k| (1.0 + if a >> k & 1 == 1 { p[k] } else { -p[k] }) / 2.0)
        .product()
}

/// A flat bit of the true surface.
#[derive(Clone, Copy)]
pub(crate) struct Patch {
    /// The lattice number of the cell of material behind it.
    pub cell: u32,
    pub at: [f32; 3],
    /// Straight out of the part.
    pub normal: [f32; 3],
    pub area: f32,
}

pub(crate) struct Cells {
    pub grid: Grid,
    /// For each lattice number, the shape of the cell there, or NONE.
    pub shape: Vec<u32>,
    /// The shapes there are. The first is a whole cell.
    pub moments: Vec<Moments>,
    /// The same with more powers, for second order cells. Else empty.
    pub rich: Vec<Rich>,
    pub skin: Vec<Patch>,
    /// How many neighbours are both solid without touching: a gap too
    /// narrow for the cells to keep open.
    pub glued: usize,
    /// The material, mm3.
    pub volume: f64,
    pub tris: Vec<[P; 3]>,
}

/// Cut a polygon to lo <= axis <= hi.
fn trim(poly: &[P], axis: usize, lo: f64, hi: f64) -> Vec<P> {
    let half = |poly: &[P], keep: &dyn Fn(&P) -> f64| {
        let mut out = Vec::with_capacity(poly.len() + 2);
        for (i, a) in poly.iter().enumerate() {
            let b = &poly[(i + 1) % poly.len()];
            let (da, db) = (keep(a), keep(b));
            if da >= 0.0 {
                out.push(*a);
            }
            if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
                let t = da / (da - db);
                out.push([0, 1, 2].map(|k| a[k] + t * (b[k] - a[k])));
            }
        }
        out
    };
    let low = half(poly, &|p| p[axis] - lo);
    half(&low, &|p| hi - p[axis])
}

fn cross(a: P, b: P) -> P {
    [0, 1, 2].map(|k| a[(k + 1) % 3] * b[(k + 2) % 3] - a[(k + 2) % 3] * b[(k + 1) % 3])
}

/// Takes a bit of surface: its cube, its normal and its corners.
type Take<'a> = &'a mut dyn FnMut([usize; 3], P, &[P]);

/// The surface cut up along a grid of cubes of side `h` whose cube (0, 0, 0)
/// starts at `lo`, keeping what is between cubes `from` and `to`. Calls `out`
/// with the cube just behind each bit, its normal and its corners.
fn cut_up(t: &[P; 3], lo: P, h: f64, range: [[f64; 2]; 3], out: Take) {
    let [a, b, c] = *t;
    let sub = |a: P, b: P| [0, 1, 2].map(|k| a[k] - b[k]);
    let n = cross(sub(b, a), sub(c, a));
    let size = n.iter().map(|v| v * v).sum::<f64>().sqrt();
    if size == 0.0 {
        return;
    }
    let n = n.map(|v| v / size);
    // A hair inwards, so that a side lying on the grid belongs to the cube
    // of material behind it.
    let shift = n.map(|v| -1e-5 * h * v);
    let start = t.map(|p| [0, 1, 2].map(|k| p[k] + shift[k])).to_vec();
    let slabs = |poly: &[P], k: usize| {
        let low = poly.iter().map(|p| p[k]).fold(f64::MAX, f64::min);
        let high = poly.iter().map(|p| p[k]).fold(f64::MIN, f64::max);
        let first = ((low - lo[k]) / h).floor().max(range[k][0]);
        let last = ((high - lo[k]) / h).floor().min(range[k][1]);
        first as i64..last as i64 + 1
    };
    let slab = |poly: &[P], k: usize, i: i64| {
        let from = lo[k] + i as f64 * h;
        let part = trim(poly, k, from, from + h);
        (part.len() > 2).then_some(part)
    };
    for iz in slabs(&start, 2) {
        let Some(row) = slab(&start, 2, iz) else {
            continue;
        };
        for iy in slabs(&row, 1) {
            let Some(bar) = slab(&row, 1, iy) else {
                continue;
            };
            for ix in slabs(&bar, 0) {
                let Some(bit) = slab(&bar, 0, ix) else {
                    continue;
                };
                let mut around = [0.0; 3];
                for j in 1..bit.len() - 1 {
                    let c = cross(sub(bit[j], bit[0]), sub(bit[j + 1], bit[0]));
                    (0..3).for_each(|k| around[k] += c[k] / 2.0);
                }
                if (0..3).map(|k| around[k] * n[k]).sum::<f64>() > 1e-9 * h * h {
                    let bit: Vec<P> = bit
                        .iter()
                        .map(|p| [0, 1, 2].map(|k| p[k] - shift[k]))
                        .collect();
                    out([ix as usize, iy as usize, iz as usize], n, &bit);
                }
            }
        }
    }
}

/// A flat bit of surface as spots, three to a triangle, which add up anything
/// that goes with the square of the distance exactly.
fn spots(cell: u32, corners: &[P], normal: P, out: &mut dyn FnMut(Patch)) {
    let sub = |a: P, b: P| [0, 1, 2].map(|k| a[k] - b[k]);
    for j in 1..corners.len() - 1 {
        let t = [corners[0], corners[j], corners[j + 1]];
        let across = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let area = (0..3).map(|k| across[k] * normal[k]).sum::<f64>() / 6.0;
        for e in 0..3 {
            let spot = [0, 1, 2].map(|k| (t[e][k] + t[(e + 1) % 3][k]) / 2.0);
            out(Patch {
                cell,
                at: spot.map(|v| v as f32),
                normal: normal.map(|v| v as f32),
                area: area as f32,
            });
        }
    }
}

/// What the lines through one cell find: its moments, and which of its sides
/// (bit 0 to 5: -x, +x, ...) have material against them.
fn measure<const SUB: usize>(
    grid: &Grid,
    l: usize,
    tris: &[[P; 3]],
    depth: i32,
    rich: bool,
) -> (Moments, Option<Box<Rich>>, u8) {
    let i = grid.index(l);
    let step = grid.h / SUB as f64;
    let mid: P = std::array::from_fn(|k| grid.line(k, i[k]));
    let low = grid.point(l);
    let spot = |k: usize, j: usize| mid[k] + (j as f64 - (SUB / 2) as f64) * step;
    // hits[axis][line]: a line along `axis`, numbered by its places along the
    // next axis and the one after.
    let mut hits: [Vec<Vec<(f64, i32)>>; 3] = std::array::from_fn(|_| vec![Vec::new(); SUB * SUB]);
    for (axis, hits) in hits.iter_mut().enumerate() {
        let (next, last) = ((axis + 1) % 3, (axis + 2) % 3);
        for t in tris {
            let turned = t.map(|p| [p[axis], p[next], p[last]]);
            for (j, hits) in hits.iter_mut().enumerate() {
                if let Some((x, w)) = pierce(&turned, spot(next, j % SUB), spot(last, j / SUB))
                    && x > low[axis]
                    && x < low[axis] + grid.h
                {
                    hits.push((x, w));
                }
            }
        }
        for hits in hits.iter_mut() {
            hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
    }
    let change = |hits: &[(f64, i32)], from: f64, to: f64| -> i32 {
        let (a, b, sign) = if from <= to {
            (from, to, 1)
        } else {
            (to, from, -1)
        };
        let between = hits.iter().filter(|(x, _)| *x > a && *x <= b);
        sign * between.map(|(_, w)| w).sum::<i32>()
    };
    let half = SUB / 2;
    let mut inside = [[[0i32; SUB]; SUB]; SUB];
    for x in 0..SUB {
        let a = depth + change(&hits[0][half * SUB + half], mid[0], spot(0, x));
        for y in 0..SUB {
            // Lines along y are numbered by z, then x.
            let b = a + change(&hits[1][x * SUB + half], mid[1], spot(1, y));
            for z in 0..SUB {
                inside[z][y][x] = b + change(&hits[2][y * SUB + x], mid[2], spot(2, z));
            }
        }
    }
    // The mean of 1, p, p^2, p^3 and p^4 over a stretch, as a share of the
    // cell.
    let stretch = |k: usize, from: f64, to: f64| -> [f64; 5] {
        let p = |v: f64| ((v - low[k]) * 2.0 / grid.h - 1.0).clamp(-1.0, 1.0);
        let (a, b) = (p(from), p(to));
        std::array::from_fn(|j| (b.powi(j as i32 + 1) - a.powi(j as i32 + 1)) / (2 * j + 2) as f64)
    };
    let mut moments = [0.0; 27];
    let mut more = rich.then(|| Box::new([0.0; 125]));
    let mut sides = 0u8;
    for z in 0..SUB {
        for y in 0..SUB {
            for x in 0..SUB {
                let at = [x, y, z];
                let here = inside[z][y][x];
                let whole: [[f64; 5]; 3] = std::array::from_fn(|k| {
                    let from = low[k] + at[k] as f64 * step;
                    stretch(k, from, from + step)
                });
                // Along each axis that meets the surface in this sub-cell,
                // the stretch of the line that is in the material.
                let mut part: [Option<[f64; 5]>; 3] = [None; 3];
                for k in 0..3 {
                    let line = &hits[k][at[(k + 2) % 3] * SUB + at[(k + 1) % 3]];
                    let from = low[k] + at[k] as f64 * step;
                    let own = || line.iter().filter(|(x, _)| *x > from && *x < from + step);
                    if own().next().is_none() {
                        continue;
                    }
                    let mut state = here - change(line, from, spot(k, at[k]));
                    let (mut last, mut sum) = (from, [0.0; 5]);
                    for (x, w) in own().copied().chain([(from + step, 0)]) {
                        if state != 0 {
                            let s = stretch(k, last, x);
                            (0..5).for_each(|j| sum[j] += s[j]);
                        }
                        state += w;
                        last = x;
                    }
                    part[k] = Some(sum);
                }
                let met = part.iter().flatten().count();
                let mut axes = whole;
                let mut share = 1.0;
                match met {
                    0 => share = if here != 0 { 1.0 } else { 0.0 },
                    1 => (0..3).for_each(|k| axes[k] = part[k].unwrap_or(whole[k])),
                    _ => {
                        let each = (0..3).filter_map(|k| part[k].map(|p| p[0] / whole[k][0]));
                        share = each.sum::<f64>() / met as f64;
                    }
                }
                for (m, v) in moments.iter_mut().enumerate() {
                    *v += share * axes[0][m % 3] * axes[1][m / 3 % 3] * axes[2][m / 9];
                }
                if let Some(more) = &mut more
                    && share != 0.0
                {
                    for (m, v) in more.iter_mut().enumerate() {
                        *v += share * axes[0][m % 5] * axes[1][m / 5 % 5] * axes[2][m / 25];
                    }
                }
                if here != 0 {
                    for k in 0..3 {
                        sides |= ((at[k] == 0) as u8) << (2 * k);
                        sides |= ((at[k] == SUB - 1) as u8) << (2 * k + 1);
                    }
                }
            }
        }
    }
    (moments, more, sides)
}

/// The moments of a whole cell.
pub(crate) fn whole() -> Moments {
    const ONE: P = [1.0, 0.0, 1.0 / 3.0];
    std::array::from_fn(|m| ONE[m % 3] * ONE[m / 3 % 3] * ONE[m / 9])
}

/// The same up to the fourth powers.
pub(crate) fn whole_rich() -> Rich {
    const ONE: [f64; 5] = [1.0, 0.0, 1.0 / 3.0, 0.0, 0.2];
    std::array::from_fn(|m| ONE[m % 5] * ONE[m / 5 % 5] * ONE[m / 25])
}

impl Cells {
    /// `n` cells of size `h` centred on `mid`. Gives nothing if there are too
    /// many cells or shapes; then by how much `h` should grow.
    fn fill(
        tris: &[[P; 3]],
        mid: P,
        n: [usize; 3],
        h: f64,
        room: Room,
    ) -> Result<(Cells, usize), f64> {
        let grid = Grid {
            m: n.map(|n| n + 3),
            h,
            lo: [0, 1, 2].map(|k| mid[k] - (n[k] as f64 / 2.0 + 1.0) * h),
        };
        // How deep in the part the middle of each cell is: rays along x that
        // count how often they went in and came out.
        let (first, m) = (grid.line(0, 0), grid.m);
        let mut hits: Vec<Vec<(f64, i32)>> = vec![Vec::new(); m[1] * m[2]];
        for t in tris {
            let range = |k: usize| {
                let low = t[0][k].min(t[1][k]).min(t[2][k]);
                let high = t[0][k].max(t[1][k]).max(t[2][k]);
                let from = ((low - grid.line(k, 0)) / h).floor().max(0.0) as usize;
                let to = ((high - grid.line(k, 0)) / h).ceil().max(0.0) as usize + 1;
                from..to.min(m[k])
            };
            for z in range(2) {
                for y in range(1) {
                    if let Some(hit) = pierce(t, grid.line(1, y), grid.line(2, z)) {
                        hits[z * m[1] + y].push(hit);
                    }
                }
            }
        }
        let mut depth = vec![0i8; grid.points()];
        let leaks: usize = depth
            .par_chunks_mut(m[0])
            .zip(hits.par_iter_mut())
            .map(|(row, hits)| {
                hits.sort_by(|a, b| a.0.total_cmp(&b.0));
                let cell = |x: f64| (((x - first) / h).ceil().max(0.0) as usize).min(m[0]);
                let mut deep = 0;
                for i in 0..hits.len() {
                    deep += hits[i].1;
                    if deep != 0 && i + 1 < hits.len() {
                        row[cell(hits[i].0)..cell(hits[i + 1].0)].fill(deep.clamp(-99, 99) as i8);
                    }
                }
                (deep != 0) as usize
            })
            .sum();
        drop(hits);

        // The surface, cut up by cell.
        let all = m.map(|m| [0.0, m as f64 - 1.0]);
        let mut bits: Vec<(u32, u32, Patch)> = tris
            .par_iter()
            .enumerate()
            .flat_map_iter(|(t, tri)| {
                let mut bits = Vec::new();
                cut_up(tri, grid.lo, h, all, &mut |i, normal, corners| {
                    let cell = ((i[2] * m[1] + i[1]) * m[0] + i[0]) as u32;
                    spots(cell, corners, normal, &mut |p| {
                        bits.push((cell, t as u32, p))
                    });
                });
                bits
            })
            .collect();
        bits.par_sort_unstable_by_key(|b| (b.0, b.1));

        let mut shape: Vec<u32> = depth
            .par_iter()
            .map(|d| if *d != 0 { FULL } else { NONE })
            .collect();
        let groups: Vec<&[(u32, u32, Patch)]> = bits.chunk_by(|a, b| a.0 == b.0).collect();
        type Found = (u32, Moments, Option<Box<Rich>>, u8);
        let found: Vec<Found> = groups
            .par_iter()
            .map(|group| {
                let mut own: Vec<u32> = group.iter().map(|b| b.1).collect();
                own.dedup();
                let near: Vec<[P; 3]> = own.iter().map(|t| tris[*t as usize]).collect();
                let l = group[0].0 as usize;
                let deep = depth[l] as i32;
                let (moments, rich, sides) = if room.rich {
                    measure::<FINE_SUB>(&grid, l, &near, deep, true)
                } else {
                    measure::<SUB>(&grid, l, &near, deep, false)
                };
                (l as u32, moments, rich, sides)
            })
            .collect();
        drop(depth);
        let mut moments = vec![whole()];
        let mut rich = if room.rich {
            vec![whole_rich()]
        } else {
            Vec::new()
        };
        let mut known: HashMap<[i32; 27], u32> = HashMap::new();
        let mut sides: HashMap<u32, [u8; 2]> = HashMap::new();
        for ((l, own, more, touch), group) in found.iter().zip(&groups) {
            shape[*l as usize] = if own[0] < SLIVER {
                NONE
            } else if own
                .iter()
                .zip(&moments[0])
                .all(|(a, b)| (a - b).abs() < 1e-4)
            {
                FULL
            } else {
                // The ways its surface faces, numbered as its sides.
                let mut faces = 0;
                for (_, _, p) in *group {
                    for side in 0..6 {
                        let out = p.normal[side / 2] * if side % 2 == 1 { 1.0 } else { -1.0 };
                        faces |= ((out > 0.7) as u8) << side;
                    }
                }
                sides.insert(*l, [*touch, faces]);
                // Cells cut alike share one shape.
                let key = own.map(|v| (v * 1e5).round() as i32);
                *known.entry(key).or_insert_with(|| {
                    moments.push(*own);
                    rich.extend(more.as_deref());
                    moments.len() as u32 - 1
                })
            };
        }
        if moments.len() > room.shapes {
            return Err((moments.len() as f64 / room.shapes as f64)
                .sqrt()
                .max(1.002));
        }
        // Nothing may touch the lattice's outermost layers.
        let filled = shape.par_iter().filter(|s| **s != NONE).count();
        if filled > room.solid {
            return Err((filled as f64 / room.solid as f64).cbrt().max(1.002));
        }
        let mut cells = Cells {
            volume: 0.0,
            grid,
            shape,
            moments,
            rich,
            skin: Vec::new(),
            glued: 0,
            tris: tris.to_vec(),
        };
        cells.volume = cells.measure();
        // Two walls that face each other across the side between two cells.
        cells.glued = sides
            .iter()
            .flat_map(|(l, own)| (0..3).map(move |k| (*l as usize, *own, 2 * k + 1)))
            .filter(|(l, own, side)| {
                let to = cells.grid.beyond(*l, *side) as u32;
                sides.get(&to).is_some_and(|other| {
                    own[1] >> side & 1 == 1
                        && other[1] >> (side - 1) & 1 == 1
                        && own[0] >> side & 1 == 0
                        && other[0] >> (side - 1) & 1 == 0
                })
            })
            .count();
        cells.skin = bits.into_iter().filter_map(|b| cells.back(b.2)).collect();
        cells.skin.par_sort_by_key(|p| p.cell);
        Ok((cells, leaks))
    }

    fn measure(&self) -> f64 {
        let sum: f64 = self.list().iter().map(|l| self.share(*l as usize)).sum();
        sum * self.grid.h.powi(3)
    }

    /// How much of a cell is material.
    pub fn share(&self, l: usize) -> f64 {
        self.moments[self.shape[l] as usize][0]
    }

    /// The middle of the material in a cell, -1 to 1 across it.
    pub fn heart(&self, l: usize) -> P {
        let m = &self.moments[self.shape[l] as usize];
        [m[1] / m[0], m[3] / m[0], m[9] / m[0]]
    }

    pub fn solid(&self, l: usize) -> bool {
        self.shape[l] != NONE
    }

    /// The cells of the part, lowest number first.
    pub fn list(&self) -> Vec<u32> {
        (0..self.shape.len() as u32)
            .filter(|l| self.shape[*l as usize] != NONE)
            .collect()
    }

    /// A bit of surface put onto a cell that has material: its own, or the
    /// nearest one behind it where its own held next to nothing.
    fn back(&self, mut patch: Patch) -> Option<Patch> {
        let l = patch.cell as usize;
        if !self.solid(l) {
            let i = self.grid.index(l);
            let deep =
                [0, 1, 2].map(|k| patch.at[k] as f64 - 0.6 * self.grid.h * patch.normal[k] as f64);
            let mut best = (f64::MAX, None);
            for q in 0..27 {
                let j = [q % 3, q / 3 % 3, q / 9];
                if (0..3).any(|k| i[k] + j[k] == 0 || i[k] + j[k] > self.grid.m[k]) {
                    continue;
                }
                let to = [0, 1, 2].map(|k| i[k] + j[k] - 1);
                let to = (to[2] * self.grid.m[1] + to[1]) * self.grid.m[0] + to[0];
                if self.solid(to) {
                    let c = self.grid.centre(to);
                    let away = (0..3).map(|k| (c[k] - deep[k]).powi(2)).sum::<f64>();
                    if away < best.0 {
                        best = (away, Some(to as u32));
                    }
                }
            }
            patch.cell = best.1?;
        }
        Some(patch)
    }

    /// The cell of material behind a spot on the surface.
    pub fn behind(&self, on: P, normal: P) -> Option<u32> {
        let g = &self.grid;
        let i: [f64; 3] =
            std::array::from_fn(|k| ((on[k] - 1e-4 * g.h * normal[k] - g.lo[k]) / g.h).floor());
        if (0..3).any(|k| i[k] < 0.0 || i[k] >= (g.m[k] - 1) as f64) {
            return None;
        }
        let i = i.map(|v| v as usize);
        let patch = Patch {
            cell: ((i[2] * g.m[1] + i[1]) * g.m[0] + i[0]) as u32,
            at: on.map(|v| v as f32),
            normal: normal.map(|v| v as f32),
            area: 0.0,
        };
        self.back(patch).map(|p| p.cell)
    }

    /// The bits of surface near a place, in quarter-cell pieces. `reach` is
    /// how far off they may be, mm.
    pub fn near(&self, at: P, reach: f64) -> Vec<Patch> {
        let within = |p: P| (0..3).map(|k| (p[k] - at[k]).powi(2)).sum::<f64>().sqrt() <= reach;
        let (lo, hi) = (at.map(|v| v - reach), at.map(|v| v + reach));
        const FINE: usize = 4;
        let (g, h) = (&self.grid, self.grid.h / FINE as f64);
        let range = [0, 1, 2].map(|k| {
            let most = (g.m[k] * FINE) as f64 - 1.0;
            let place = |v: f64| ((v - g.lo[k]) / h).floor().clamp(0.0, most);
            [place(lo[k]) - 1.0, place(hi[k]) + 1.0].map(|v| v.clamp(0.0, most))
        });
        let mut out = Vec::new();
        for t in &self.tris {
            cut_up(t, g.lo, h, range, &mut |i, normal, corners| {
                // Whether it is in reach goes by the middle of its cube, set
                // on the surface: the way the surface happens to be cut into
                // triangles must not matter.
                let c: P = std::array::from_fn(|k| g.lo[k] + (i[k] as f64 + 0.5) * h);
                let off: f64 = (0..3).map(|k| (c[k] - corners[0][k]) * normal[k]).sum();
                if !within([0, 1, 2].map(|k| c[k] - off * normal[k])) {
                    return;
                }
                let i = i.map(|v| v / FINE);
                let cell = ((i[2] * g.m[1] + i[1]) * g.m[0] + i[0]) as u32;
                spots(cell, corners, normal, &mut |p| out.extend(self.back(p)));
            });
        }
        out
    }

    /// The surface inside a box, cut exactly where the box ends. A side that
    /// lies on the box's own side is in it.
    pub fn inside(&self, lo: P, hi: P) -> Vec<Patch> {
        let g = &self.grid;
        let slack = 1e-4 * g.h;
        let all = g.m.map(|m| [0.0, m as f64 - 1.0]);
        let mut out: Vec<Patch> = self
            .tris
            .par_iter()
            .flat_map_iter(|t| {
                let mut poly = t.to_vec();
                for k in 0..3 {
                    if poly.len() > 2 {
                        poly = trim(&poly, k, lo[k] - slack, hi[k] + slack);
                    }
                }
                let mut own = Vec::new();
                for j in 1..poly.len().max(2) - 1 {
                    let t = [poly[0], poly[j], poly[j + 1]];
                    cut_up(&t, g.lo, g.h, all, &mut |i, normal, corners| {
                        let cell = ((i[2] * g.m[1] + i[1]) * g.m[0] + i[0]) as u32;
                        spots(cell, corners, normal, &mut |p| own.extend(self.back(p)));
                    });
                }
                own
            })
            .collect();
        out.par_sort_by_key(|p| p.cell);
        out
    }

    /// The place on the surface nearest to `p`, and how far off it is.
    pub fn nearest(&self, p: P) -> (P, f64) {
        let sub = |a: P, b: P| [0, 1, 2].map(|k| a[k] - b[k]);
        let dot = |a: P, b: P| (0..3).map(|k| a[k] * b[k]).sum::<f64>();
        let mut best = (p, f64::MAX);
        for t in &self.tris {
            let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
            let size = dot(n, n);
            let mut tries = Vec::with_capacity(4);
            if size > 0.0 {
                let off = dot(sub(p, t[0]), n) / size;
                let flat = [0, 1, 2].map(|k| p[k] - off * n[k]);
                if (0..3).all(|j| dot(cross(sub(t[(j + 1) % 3], t[j]), sub(flat, t[j])), n) >= 0.0)
                {
                    tries.push(flat);
                }
            }
            for j in 0..3 {
                let (a, e) = (t[j], sub(t[(j + 1) % 3], t[j]));
                let s = (dot(sub(p, a), e) / dot(e, e).max(1e-300)).clamp(0.0, 1.0);
                tries.push([0, 1, 2].map(|k| a[k] + s * e[k]));
            }
            for q in tries {
                let away = dot(sub(p, q), sub(p, q)).sqrt();
                if away < best.1 {
                    best = (q, away);
                }
            }
        }
        best
    }

    /// Leave out the cells that `keep` does not have.
    pub fn keep(&mut self, keep: &[bool]) {
        for (shape, keep) in self.shape.iter_mut().zip(keep) {
            if !keep {
                *shape = NONE;
            }
        }
        let mut skin = std::mem::take(&mut self.skin);
        skin.retain(|p| self.solid(p.cell as usize));
        self.skin = skin;
        self.volume = self.measure();
    }

    /// Cut a mesh into cells, `asked` along its longest side. They are centred
    /// on the part, so a symmetric part stays symmetric, and their size is
    /// nudged until the part's thinnest side is a whole number of them. Then
    /// they are coarsened until they fit.
    pub fn new(mesh: &Mesh, asked: u32, notes: &mut Vec<String>) -> Result<Cells, String> {
        Cells::within(mesh, asked, PLAIN, notes)
    }

    /// The same with room for only so many cells.
    pub fn within(
        mesh: &Mesh,
        asked: u32,
        room: Room,
        notes: &mut Vec<String>,
    ) -> Result<Cells, String> {
        if mesh.tris.is_empty() {
            return Err("There is no solid to check.".into());
        }
        if mesh.verts.iter().flatten().any(|v| !v.is_finite()) {
            return Err("The model has corners that are not proper numbers.".into());
        }
        let tris: Vec<[P; 3]> = (0..mesh.tris.len())
            .map(|t| mesh.corners(t).map(|p| p.map(|v| v as f64)))
            .collect();
        let (lo, hi) = mesh.bounds();
        let size = [0, 1, 2].map(|k| (hi[k] - lo[k]) as f64);
        let mid = [0, 1, 2].map(|k| (hi[k] as f64 + lo[k] as f64) / 2.0);
        let thinnest = size[0].min(size[1]).min(size[2]);
        if thinnest <= 0.0 {
            return Err("The model is flat. The stress check needs a closed solid.".into());
        }
        let longest = size[0].max(size[1]).max(size[2]);
        let asked = asked.clamp(4, 2000) as f64;
        let mut h = longest / asked;
        if thinnest < 0.999 * h {
            let needed = (longest / thinnest).ceil();
            return Err(if needed <= 2000.0 {
                format!(
                    "The part is thinner than one cell. Use at least {needed:.0} cells along its longest side."
                )
            } else {
                "The part is too thin for this check: its longest side is more than 2000 times its thinnest."
                    .into()
            });
        }
        h = thinnest / (thinnest / h).round();
        let finest = h;
        let (cells, leaks) = loop {
            // A last hundredth of a cell on either side is not worth a cell.
            let n = size.map(|v| ((v / h - 0.018).ceil() as usize).max(1));
            let points = n.iter().map(|n| n + 3).product::<usize>();
            if points > room.lattice {
                h *= (points as f64 / room.lattice as f64).cbrt().max(1.002);
            } else {
                match Cells::fill(&tris, mid, n, h, room) {
                    Ok(done) => break done,
                    Err(grow) => h *= grow,
                }
            }
            if thinnest >= h {
                h = thinnest / (thinnest / h).floor();
            }
        };
        if h > finest * 1.001 {
            notes.push(format!(
                "The cells were coarsened from {:.0} to {:.0} along the longest side: {} thousand cells of solid, {} million of solid and air together, or {} thousand cells cut differently by the surface, is the most this check takes on.",
                longest / finest,
                longest / h,
                room.solid / 1000,
                room.lattice / 1_000_000,
                room.shapes / 1000
            ));
        }
        if thinnest < 0.999 * h {
            return Err(format!(
                "The part is too thin for this check: it is {thinnest:.2} mm at its thinnest, and there are too many cells in it unless they are {h:.2} mm or larger."
            ));
        }
        if cells.volume == 0.0 {
            return Err("The part is thinner than one cell everywhere. Use more cells.".into());
        }
        if leaks > 0 {
            notes.push(
                "The mesh is not closed everywhere, so parts of the model may be missing.".into(),
            );
        }
        let ratio = cells.volume / mesh.volume().abs().max(1e-30);
        if ratio < 0.25 && leaks == 0 {
            return Err("The part is mostly thinner than one cell. Use more cells.".into());
        }
        if (ratio - 1.0).abs() > 0.03 {
            let more = if ratio > 1.0 { "more" } else { "less" };
            notes.push(format!(
                "The cells are coarse for this shape: the part as checked has {:.0}% {more} volume than the model. Use more cells.",
                (ratio - 1.0).abs() * 100.0
            ));
        }
        if cells.glued > 0 {
            notes.push(format!(
                "In {} places a gap in the part is narrower than two cells or so, and the check takes the two sides of it as joined. Use more cells if they should move apart.",
                cells.glued
            ));
        }
        Ok(cells)
    }
}

/// The corners of the cells, numbered.
pub(crate) struct Joints {
    /// For each lattice point, its number among the corners in use, or NONE.
    pub id: Vec<u32>,
    /// For each corner in use, its lattice point.
    pub at: Vec<u32>,
    /// Which of the eight cells around a corner are solid: bit `a` is the
    /// cell that has it as its corner `a`.
    pub around: Vec<u8>,
    /// The cells, by lattice number, and the way back.
    pub cells: Vec<u32>,
    pub number: Vec<u32>,
}

impl Joints {
    pub fn new(cells: &Cells) -> Joints {
        let grid = &cells.grid;
        let list = cells.list();
        let mut id = vec![NONE; grid.points()];
        let mut number = vec![NONE; grid.points()];
        for (i, l) in list.iter().enumerate() {
            number[*l as usize] = i as u32;
            for a in 0..8 {
                id[*l as usize + grid.corner(a)] = 0;
            }
        }
        let mut at = Vec::new();
        for (l, id) in id.iter_mut().enumerate().filter(|(_, id)| **id == 0) {
            *id = at.len() as u32;
            at.push(l as u32);
        }
        let around = at
            .iter()
            .map(|l| {
                (0..8)
                    .map(|a| (cells.solid(*l as usize - grid.corner(a)) as u8) << a)
                    .sum()
            })
            .collect();
        Joints {
            id,
            at,
            around,
            cells: list,
            number,
        }
    }

    /// The numbers of the eight corners of a cell.
    pub fn of(&self, grid: &Grid, l: usize) -> [usize; 8] {
        std::array::from_fn(|a| self.id[l + grid.corner(a)] as usize)
    }
}
