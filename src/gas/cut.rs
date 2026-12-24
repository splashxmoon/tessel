//! What a mesh leaves of each cell of a regular grid, exactly.
//!
//! Every triangle is cut into the pieces that lie in one cell each. The
//! areas of the pieces and their moments are all that is needed: summed down
//! a column of cells they say how much of each cell face is covered, and
//! within a cell how much of its volume is. Nothing has to be stitched into
//! polygons, so no shape can confuse it, and the faces of a cell and the skin
//! in it always close to rounding error: still air stays still.
//!
//! Lengths here are in cells, from the grid's corner.
use crate::mesh::Mesh;
use rayon::prelude::*;

type P = [f64; 3];
pub type Cell = [i32; 3];

/// What a stretch of skin is to the gas.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Kind {
    Wall,
    Inlet,
    Outlet,
    /// The edge of the tunnel, far from the body.
    Far,
}

/// The skin of one kind in one cell.
#[derive(Clone, Copy, Debug)]
pub struct Skin {
    pub kind: Kind,
    /// Area as a vector out of the gas.
    pub area: P,
    /// Area counted without regard to direction.
    pub size: f64,
    pub centre: P,
}

/// An open part of a cell's face.
#[derive(Clone, Copy, Debug, Default)]
pub struct Open {
    pub area: f64,
    pub centre: P,
}

pub struct Cut {
    pub cell: Cell,
    pub volume: f64,
    pub centre: P,
    /// Lower and upper face across x, then y, then z.
    pub open: [Open; 6],
    pub skin: Vec<Skin>,
}

pub struct Cuts {
    /// Cells the skin runs through, in the order of `Cell`.
    pub cells: Vec<Cut>,
    /// Corner and size of the block of cells the mesh lies in.
    pub lo: Cell,
    pub dims: [usize; 3],
    /// Whether an uncut cell of that block is inside the mesh.
    inside: Vec<bool>,
    /// The mesh's own inside is the gas.
    duct: bool,
}

/// Sums over pieces of skin. Positions are measured from the cell's corner.
#[derive(Clone, Copy, Default)]
struct Sum {
    area: P,
    /// `moment[a][b]`: position along b times area across a.
    moment: [P; 3],
    volume: f64,
    volume_moment: P,
    size: f64,
    middle: P,
}

impl Sum {
    fn add(&mut self, o: &Sum) {
        for a in 0..3 {
            self.area[a] += o.area[a];
            self.volume_moment[a] += o.volume_moment[a];
            self.middle[a] += o.middle[a];
            for b in 0..3 {
                self.moment[a][b] += o.moment[a][b];
            }
        }
        self.volume += o.volume;
        self.size += o.size;
    }

    /// The sums of a flat polygon.
    fn of(poly: &Poly, corner: P) -> Sum {
        let mut s = Sum::default();
        let at = |i: usize| -> P { std::array::from_fn(|k| poly.p[i][k] - corner[k]) };
        let a = at(0);
        for i in 1..poly.n - 1 {
            let (b, c) = (at(i), at(i + 1));
            let u: P = std::array::from_fn(|k| b[k] - a[k]);
            let v: P = std::array::from_fn(|k| c[k] - a[k]);
            let n = [
                0.5 * (u[1] * v[2] - u[2] * v[1]),
                0.5 * (u[2] * v[0] - u[0] * v[2]),
                0.5 * (u[0] * v[1] - u[1] * v[0]),
            ];
            let size = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            // The middles of the sides integrate squares exactly.
            for (p, q) in [(a, b), (b, c), (c, a)] {
                let m: P = std::array::from_fn(|k| 0.5 * (p[k] + q[k]));
                for k in 0..3 {
                    for l in 0..3 {
                        s.moment[k][l] += m[l] * n[k] / 3.0;
                    }
                    s.middle[k] += m[k] * size / 3.0;
                }
                let w = m[0] * n[0] / 3.0;
                s.volume += w;
                s.volume_moment[0] += 0.5 * m[0] * w;
                s.volume_moment[1] += m[1] * w;
                s.volume_moment[2] += m[2] * w;
            }
            for k in 0..3 {
                s.area[k] += n[k];
            }
            s.size += size;
        }
        s
    }
}

/// A flat polygon of at most nine corners: a triangle cut by six planes.
#[derive(Clone, Copy)]
struct Poly {
    p: [P; 10],
    n: usize,
}

impl Poly {
    fn push(&mut self, p: P) {
        if self.n < 10 {
            self.p[self.n] = p;
            self.n += 1;
        }
    }

    fn range(&self, k: usize) -> (f64, f64) {
        self.p[..self.n]
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[k]), b.max(p[k])))
    }

    /// The parts below and above `at` along axis `k`.
    fn split(&self, k: usize, at: f64) -> (Poly, Poly) {
        let none = Poly {
            p: [[0.0; 3]; 10],
            n: 0,
        };
        let (mut lo, mut hi) = (none, none);
        for i in 0..self.n {
            let (a, b) = (self.p[i], self.p[(i + 1) % self.n]);
            if a[k] <= at {
                lo.push(a);
            }
            if a[k] >= at {
                hi.push(a);
            }
            if (a[k] < at && b[k] > at) || (a[k] > at && b[k] < at) {
                // Always from the lower end, so that both triangles on an
                // edge find the same point.
                let (a, b) = if a[k] < b[k] { (a, b) } else { (b, a) };
                let f = (at - a[k]) / (b[k] - a[k]);
                let mut m: P = std::array::from_fn(|j| a[j] + (b[j] - a[j]) * f);
                m[k] = at;
                lo.push(m);
                hi.push(m);
            }
        }
        (lo, hi)
    }

    /// Hands `each` the parts in every layer of cells across axis `k`. Skin
    /// lying in the plane between two layers goes to the one the gas is in.
    fn layers(self, k: usize, gas: f64, each: &mut dyn FnMut(i32, Poly)) {
        let (a, b) = self.range(k);
        if b - a < 1e-9 {
            let plane = a.round();
            let i = if (a - plane).abs() > 1e-9 {
                a.floor()
            } else if gas > 0.0 {
                plane
            } else {
                plane - 1.0
            };
            return each(i as i32, self);
        }
        let first = (a + 1e-9).floor() as i32;
        let last = (b - 1e-9).ceil() as i32 - 1;
        let mut rest = self;
        for i in first..last {
            let (lo, hi) = rest.split(k, (i + 1) as f64);
            if lo.n >= 3 {
                each(i, lo);
            }
            rest = hi;
        }
        if rest.n >= 3 {
            each(last.max(first), rest);
        }
    }
}

/// Cuts the cells. `kind` names each triangle; `duct` says that the gas is
/// inside the mesh, not around it.
pub fn cut(mesh: &Mesh, origin: P, cell: f64, duct: bool, kind: &[Kind]) -> Cuts {
    let points: Vec<P> = mesh
        .verts
        .iter()
        .map(|v| {
            std::array::from_fn(|k| {
                let x = (v[k] as f64 - origin[k]) / cell;
                // Skin a hair off a cell's face is meant to be on it.
                if (x - x.round()).abs() < 2e-5 {
                    x.round()
                } else {
                    x
                }
            })
        })
        .collect();
    let mut pieces: Vec<(Cell, Kind, Sum)> = (0..mesh.tris.len())
        .into_par_iter()
        .flat_map_iter(|t| {
            let mut out = Vec::new();
            let [a, b, c] = mesh.tris[t].map(|i| points[i as usize]);
            let mut poly = Poly {
                p: [[0.0; 3]; 10],
                n: 3,
            };
            poly.p[..3].copy_from_slice(&[a, b, c]);
            let n = Sum::of(&poly, a).area;
            let gas = if duct { n.map(|v| -v) } else { n };
            poly.layers(2, gas[2], &mut |z, p| {
                p.layers(1, gas[1], &mut |y, p| {
                    p.layers(0, gas[0], &mut |x, p| {
                        let s = Sum::of(&p, [x as f64, y as f64, z as f64]);
                        if s.size > 0.0 {
                            out.push(([x, y, z], kind[t], s));
                        }
                    });
                });
            });
            out
        })
        .collect();
    pieces.par_sort_by_key(|p| (p.0, p.1));

    // One sum a cell, with its skin kept apart by kind.
    let mut cells: Vec<Cut> = Vec::new();
    let mut sums: Vec<Sum> = Vec::new();
    for (at, kind, s) in &pieces {
        if cells.last().is_none_or(|c| c.cell != *at) {
            cells.push(Cut {
                cell: *at,
                volume: 0.0,
                centre: [0.0; 3],
                open: [Open::default(); 6],
                skin: Vec::new(),
            });
            sums.push(Sum::default());
        }
        let (c, sum) = (cells.last_mut().unwrap(), sums.last_mut().unwrap());
        sum.add(s);
        if c.skin.last().is_none_or(|k| k.kind != *kind) {
            c.skin.push(Skin {
                kind: *kind,
                area: [0.0; 3],
                size: 0.0,
                centre: [0.0; 3],
            });
        }
        let skin = c.skin.last_mut().unwrap();
        skin.size += s.size;
        for k in 0..3 {
            skin.area[k] += if duct { s.area[k] } else { -s.area[k] };
            skin.centre[k] += s.middle[k];
        }
    }
    for c in &mut cells {
        for s in &mut c.skin {
            s.centre = std::array::from_fn(|k| c.cell[k] as f64 + s.centre[k] / s.size);
        }
    }

    let (mut lo, mut hi) = ([i32::MAX; 3], [i32::MIN; 3]);
    for c in &cells {
        for k in 0..3 {
            lo[k] = lo[k].min(c.cell[k]);
            hi[k] = hi[k].max(c.cell[k]);
        }
    }
    if cells.is_empty() {
        (lo, hi) = ([0; 3], [-1; 3]);
    }
    let dims: [usize; 3] = std::array::from_fn(|k| (hi[k] - lo[k] + 1) as usize);
    let mut inside = vec![false; dims.iter().product()];

    for a in 0..3 {
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        // Down each column from its far end: what has been passed covers the
        // faces below it.
        let mut order: Vec<u32> = (0..cells.len() as u32).collect();
        order.par_sort_by_key(|i| {
            let p = cells[*i as usize].cell;
            (p[b], p[c], -p[a])
        });
        let mut i = 0;
        while i < order.len() {
            let column = cells[order[i] as usize].cell;
            let (mut area, mut mb, mut mc) = (0.0, 0.0, 0.0);
            let mut above = i32::MAX;
            while i < order.len() {
                let n = order[i] as usize;
                let at = cells[n].cell;
                if at[b] != column[b] || at[c] != column[c] {
                    break;
                }
                if a == 0 && area > 0.5 {
                    for x in at[0] + 1..above {
                        let p = [x - lo[0], at[1] - lo[1], at[2] - lo[2]].map(|v| v as usize);
                        inside[p[0] + dims[0] * (p[1] + dims[1] * p[2])] = true;
                    }
                }
                above = at[a];
                let open = |area: f64, mb: f64, mc: f64, upper: i32| {
                    let (mut f, mut fb, mut fc) = if duct {
                        (area, mb, mc)
                    } else {
                        (1.0 - area, 0.5 - mb, 0.5 - mc)
                    };
                    if f > 1.0 - 1e-7 {
                        (f, fb, fc) = (1.0, 0.5, 0.5);
                    } else if f < 1e-7 {
                        (f, fb, fc) = (0.0, 0.0, 0.0);
                    } else {
                        (fb, fc) = ((fb / f).clamp(0.0, 1.0), (fc / f).clamp(0.0, 1.0));
                    }
                    let mut centre = [0.0; 3];
                    centre[a] = (at[a] + upper) as f64;
                    centre[b] = at[b] as f64 + fb;
                    centre[c] = at[c] as f64 + fc;
                    Open { area: f, centre }
                };
                cells[n].open[2 * a + 1] = open(area, mb, mc, 1);
                let s = &mut sums[n];
                if a == 0 {
                    s.volume += area;
                    s.volume_moment[0] += 0.5 * area;
                    s.volume_moment[1] += mb;
                    s.volume_moment[2] += mc;
                }
                area += s.area[a];
                mb += s.moment[a][b];
                mc += s.moment[a][c];
                cells[n].open[2 * a] = open(area, mb, mc, 0);
                i += 1;
            }
        }
    }
    cells.par_iter_mut().zip(&sums).for_each(|(c, s)| {
        let (v, m) = if duct {
            (s.volume, s.volume_moment)
        } else {
            (1.0 - s.volume, s.volume_moment.map(|m| 0.5 - m))
        };
        c.volume = v.clamp(0.0, 1.0);
        c.centre = std::array::from_fn(|k| {
            c.cell[k] as f64
                + if v > 1e-9 {
                    (m[k] / v).clamp(0.0, 1.0)
                } else {
                    0.5
                }
        });
        // What rounding left over goes to the largest piece of skin.
        let gap: P = std::array::from_fn(|k| {
            c.open[2 * k + 1].area - c.open[2 * k].area
                + c.skin.iter().map(|s| s.area[k]).sum::<f64>()
        });
        if let Some(s) = c.skin.iter_mut().max_by(|a, b| a.size.total_cmp(&b.size)) {
            for k in 0..3 {
                s.area[k] -= gap[k];
            }
        }
    });
    Cuts {
        cells,
        lo,
        dims,
        inside,
        duct,
    }
}

impl Cuts {
    /// Whether gas fills the uncut cell `at`.
    pub fn gas(&self, at: Cell) -> bool {
        let mut p = [0; 3];
        for k in 0..3 {
            let i = at[k] - self.lo[k];
            if i < 0 || i as usize >= self.dims[k] {
                return !self.duct;
            }
            p[k] = i as usize;
        }
        self.inside[p[0] + self.dims[0] * (p[1] + self.dims[1] * p[2])] == self.duct
    }

    /// Share of the cut cells with skin facing opposite ways: a wall thinner
    /// than a cell, which the gas on its two sides leaks through.
    pub fn thin(&self) -> f64 {
        let n = self
            .cells
            .iter()
            .filter(|c| {
                let size: f64 = c.skin.iter().map(|s| s.size).sum();
                let net: P = std::array::from_fn(|k| c.skin.iter().map(|s| s.area[k]).sum::<f64>());
                net.iter().map(|v| v * v).sum::<f64>().sqrt() < 0.4 * size && size > 0.3
            })
            .count();
        n as f64 / self.cells.len().max(1) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::build_simple;

    fn check(src: &str, duct: bool) {
        let mesh = build_simple(src).unwrap().mesh;
        let kind = vec![Kind::Wall; mesh.tris.len()];
        let c = cut(&mesh, [-30.17, -30.0, -30.0], 0.93, duct, &kind);
        let full = (0..c.inside.len()).filter(|i| c.inside[*i] == duct).count() as f64;
        // Cut cells sit in the block too, marked as outside the mesh.
        let uncut_gas = if duct {
            full
        } else {
            full - c.cells.len() as f64
        };
        let gas = uncut_gas + c.cells.iter().map(|c| c.volume).sum::<f64>();
        let block: f64 = c.dims.iter().product::<usize>() as f64;
        let volume = mesh.volume() / 0.93f64.powi(3);
        let want = if duct { volume } else { block - volume };
        assert!((gas / want - 1.0).abs() < 1e-5, "{src}: {gas} for {want}");
        for c in &c.cells {
            for k in 0..3 {
                let gap = c.open[2 * k + 1].area - c.open[2 * k].area
                    + c.skin.iter().map(|s| s.area[k]).sum::<f64>();
                assert!(gap.abs() < 1e-12);
            }
        }
    }

    #[test]
    fn cut_cells_hold_the_mesh_volume_and_close() {
        for src in [
            "sphere(20)",
            "box(20, 13, 9).rotate(10, 20, 30)",
            "cylinder(20, 9) - cylinder(12, 5)",
            "box(18.6, 18.6, 18.6)",
        ] {
            check(src, false);
            check(src, true);
        }
    }
}
