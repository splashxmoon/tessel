//! A body as one grid sees it: which cells it fills, and every link between
//! a cell of fluid and the body with how far along it the surface is. Any
//! grid of the nest can hold the body, or the part of it that lies in it.

use super::{C, Level, Link, P, Q, VEL, W, cast, opposite, to_triangle};
use crate::mesh::{V3, dot, sub};
use rayon::prelude::*;

/// Where a grid lies, in tunnel axes.
pub(super) struct Place {
    pub n: [usize; 3],
    /// Cell size and the centre of cell 0, mm.
    pub h: f64,
    pub origin: [f64; 3],
    /// The cells the grid works out itself: from the first up to the second.
    pub first: [usize; 3],
    pub end: [usize; 3],
    pub ground: bool,
    pub slippery: bool,
}

pub(super) struct Body {
    pub solid: Vec<bool>,
    pub links: Vec<Vec<Link>>,
    pub rows: Vec<Vec<u32>>,
    pub runs: Vec<Vec<[u32; 3]>>,
    /// The triangle nearest to each cell, or `u32::MAX` far from the body,
    /// and which way each triangle faces.
    pub nearest: Vec<u32>,
    pub planes: Vec<([f32; 3], f32)>,
}

/// The cells the body fills, and how many rays found it not closed.
pub(super) fn fill(tris: &[[[f64; 3]; 3]], at: &Place) -> (Vec<bool>, usize) {
    let (h, origin, [nx, ny, nz]) = (at.h, at.origin, at.n);
    // Fill the body: a cell is solid where a ray has entered more than left.
    let mut hits: Vec<Vec<(f64, i32)>> = vec![Vec::new(); ny * nz];
    cast(tris, [origin[1], origin[2]], h, [ny, nz], |y, z, x, w| {
        hits[z * ny + y].push((x, w))
    });
    let mut solid = vec![false; nx * ny * nz];
    let mut leaks = 0;
    for (row, hits) in hits.iter_mut().enumerate() {
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut depth = 0;
        for i in 0..hits.len() {
            depth += hits[i].1;
            if depth != 0 && i + 1 < hits.len() {
                let cell = |x: f64| (((x - origin[0]) / h).ceil().max(0.0) as usize).min(nx);
                solid[row * nx + cell(hits[i].0)..row * nx + cell(hits[i + 1].0)].fill(true);
            }
        }
        leaks += (depth != 0) as usize;
    }
    drop(hits);
    (solid, leaks)
}

/// The links between the fluid and the body that fills `solid`.
pub(super) fn embed(tris: &[[[f64; 3]; 3]], place: &Place, solid: Vec<bool>) -> Body {
    let (h, origin, [nx, ny, nz]) = (place.h, place.origin, place.n);
    let (first, end) = (place.first, place.end);
    let (ground, slippery) = (place.ground, place.slippery);
    // How far each cell near the surface is from it, in cells.
    let reach = 2.0f32;
    let near: Vec<[V3; 3]> = tris
        .iter()
        .map(|t| t.map(|p| [0, 1, 2].map(|k| ((p[k] - origin[k]) / h) as f32)))
        .collect();
    let mut gap = vec![reach; nx * ny * nz];
    // And which triangle is the nearest.
    let mut nearest = vec![u32::MAX; nx * ny * nz];
    gap.par_chunks_mut(nx * ny)
        .zip(nearest.par_chunks_mut(nx * ny))
        .enumerate()
        .for_each(|(z, (gap, nearest))| {
            for (index, t) in near.iter().enumerate() {
                let lo = [0, 1, 2].map(|k| t[0][k].min(t[1][k]).min(t[2][k]) - reach);
                let hi = [0, 1, 2].map(|k| t[0][k].max(t[1][k]).max(t[2][k]) + reach);
                if (z as f32) < lo[2] || z as f32 > hi[2] {
                    continue;
                }
                let span = |k: usize, n: usize| {
                    (lo[k].ceil().max(0.0) as usize)
                        ..((hi[k].floor() + 1.0).max(0.0) as usize).min(n)
                };
                for y in span(1, ny) {
                    for x in span(0, nx) {
                        let d = to_triangle([x as f32, y as f32, z as f32], *t);
                        if d < gap[y * nx + x] {
                            gap[y * nx + x] = d;
                            nearest[y * nx + x] = index as u32;
                        }
                    }
                }
            }
        });
    // Each triangle's plane: its normal, and the normal times a corner.
    let planes: Vec<([f32; 3], f32)> = near
        .iter()
        .map(|t| {
            let n = crate::mesh::norm(crate::mesh::cross(sub(t[1], t[0]), sub(t[2], t[0])));
            (n, dot(n, t[0]))
        })
        .collect();
    drop(near);

    // Where fluid touches the body.
    let at = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let mut links = Vec::with_capacity(nz);
    let mut rows = Vec::with_capacity(nz);
    let mut runs = Vec::with_capacity(nz);
    for z in 0..nz {
        let (mut l, mut r, mut runs_z) = (Vec::new(), vec![0u32; ny + 1], Vec::new());
        for y in 0..ny {
            r[y] = l.len() as u32;
            if !(first[1]..end[1]).contains(&y) || !(first[2]..end[2]).contains(&z) {
                continue;
            }
            let mut x = first[0];
            while x < end[0] {
                if solid[at(x, y, z)] {
                    let from = x;
                    while x < end[0] && solid[at(x, y, z)] {
                        x += 1;
                    }
                    runs_z.push([y as u32, from as u32, x as u32]);
                    continue;
                }
                for (i, c) in C.iter().enumerate().skip(1) {
                    let mut p = [x as i32 - c[0], y as i32 - c[1], z as i32 - c[2]];
                    // The floor mirrors the body.
                    let mirrored = slippery && p[2] == 0;
                    if mirrored {
                        p[2] = 1;
                    }
                    let inside = at(p[0] as usize, p[1] as usize, p[2] as usize);
                    if !solid[inside] {
                        continue;
                    }
                    let f = [x as i32 + c[0], y as i32 + c[1], z as i32 + c[2]];
                    let far = !(ground && f[2] == 0)
                        && !solid[at(f[0] as usize, f[1] as usize, f[2] as usize)];
                    let here = gap[at(x, y, z)];
                    let q = if mirrored {
                        0.5
                    } else {
                        (here / (here + gap[inside]).max(1e-6)).clamp(0.02, 1.0)
                    };
                    // The wall the link meets: of the triangles nearest to
                    // its two ends, the one whose plane lies between them.
                    let ends = [[x as f32, y as f32, z as f32], p.map(|v| v as f32)];
                    let crossed = [nearest[at(x, y, z)], nearest[inside]]
                        .into_iter()
                        .filter(|t| *t != u32::MAX)
                        .map(|t| planes[t as usize])
                        .max_by(|a, b| {
                            let part = |(n, d): &([f32; 3], f32)| {
                                let (near, far) = (dot(*n, ends[0]) - d, dot(*n, ends[1]) - d);
                                // Opposite sides first, then the squarer hit.
                                (if near * far <= 0.0 { 10.0 } else { 0.0 }) + (near - far).abs()
                            };
                            part(a).total_cmp(&part(b))
                        });
                    let mut n = crossed.map_or([0.0; 3], |(n, _)| n);
                    if mirrored {
                        n[2] = -n[2];
                    }
                    l.push(Link {
                        x: x as u32,
                        dir: i as u8,
                        far,
                        q,
                        n,
                    });
                }
                x += 1;
            }
        }
        r[ny] = l.len() as u32;
        links.push(l);
        rows.push(r);
        runs.push(runs_z);
    }
    Body {
        solid,
        links,
        rows,
        runs,
        nearest,
        planes,
    }
}

/// A cell of the border, counted through its slab's plane, and a direction
/// whose population would come out of the body there.
pub(super) struct Rim {
    pub cell: u32,
    dir: u8,
    /// Which way the wall faces.
    pub n: [f32; 3],
    /// The cell of the skin whose wall model rules here too, and how far it
    /// lets the air slide.
    pub like: u32,
    pub free: f32,
}

/// What passing populations between grids needs to know where the body
/// crosses the border of a patch: the border cells are only streamed through,
/// and there the wall has to send back what meets it.
pub(super) struct Cut {
    /// Per slab: where populations would come out of the body.
    rim: Vec<Vec<Rim>>,
    /// Per slab: cells of the border that are fluid while the coarser cell
    /// they lie in is not, and the coarser cell that stands in for it.
    stand_in: Vec<Vec<(u32, u32)>>,
}

impl Cut {
    /// None if the body does not cross the border.
    pub fn new(
        child: &Level,
        parent: &Level,
        nearest: &[u32],
        planes: &[([f32; 3], f32)],
    ) -> Option<Cut> {
        let [nx, ny, nz] = child.n;
        let [px, py, _] = parent.n;
        let own = |c: [usize; 3]| (0..3).all(|k| (child.lo[k]..child.hi[k]).contains(&c[k]));
        let floor = child.ground as usize;
        let at = |c: [usize; 3]| (c[2] * ny + c[1]) * nx + c[0];
        let mut cut = Cut {
            rim: (0..nz).map(|_| Vec::new()).collect(),
            stand_in: vec![Vec::new(); nz],
        };
        let mut crossed = false;
        for z in floor..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let c = [x, y, z];
                    if own(c) {
                        continue;
                    }
                    if child.solid[at(c)] {
                        crossed = true;
                        continue;
                    }
                    let cell = (y * nx + x) as u32;
                    for i in 1..Q {
                        let from: [i64; 3] = std::array::from_fn(|k| c[k] as i64 - C[i][k] as i64);
                        if from[2] < floor as i64
                            || (0..3).any(|k| from[k] < 0 || from[k] >= child.n[k] as i64)
                        {
                            continue;
                        }
                        if child.solid[at(from.map(|v| v as usize))] {
                            let n = planes.get(nearest[at(c)] as usize);
                            cut.rim[z].push(Rim {
                                cell,
                                dir: i as u8,
                                n: n.map_or([0.0; 3], |p| p.0),
                                like: u32::MAX,
                                free: 0.0,
                            });
                        }
                    }
                    // The coarser cell this one lies in, and where in it.
                    let fine: [i64; 3] = std::array::from_fn(|k| c[k] as i64 - child.lo[k] as i64);
                    let around: [i64; 3] =
                        std::array::from_fn(|k| child.at[k] as i64 + fine[k].div_euclid(2));
                    let index =
                        |p: [i64; 3]| ((p[2] as usize * py) + p[1] as usize) * px + p[0] as usize;
                    if !parent.is_solid(index(around)) {
                        continue;
                    }
                    let mut best = (f32::MAX, None);
                    for d in 0..27i64 {
                        let step = [d % 3 - 1, d / 3 % 3 - 1, d / 9 - 1];
                        let p: [i64; 3] = std::array::from_fn(|k| around[k] + step[k]);
                        if p[2] < parent.ground as i64
                            || (0..3).any(|k| p[k] < 0 || p[k] >= parent.n[k] as i64)
                        {
                            continue;
                        }
                        let u = p.map(|v| v as usize);
                        if parent.is_solid(index(p)) || parent.in_hole(u[0], u[1], u[2]) {
                            continue;
                        }
                        let far: f32 = (0..3)
                            .map(|k| {
                                let inner = fine[k].rem_euclid(2) as f32 * 0.5 - 0.25;
                                (step[k] as f32 - inner).powi(2)
                            })
                            .sum();
                        if far < best.0 {
                            best = (far, Some(index(p) as u32));
                        }
                    }
                    if let Some(p) = best.1 {
                        cut.stand_in[z].push((cell, p));
                    }
                }
            }
        }
        crossed.then_some(cut)
    }

    /// The border's links to the body with their slabs.
    pub fn rims(&mut self) -> impl Iterator<Item = (usize, &mut Rim)> {
        let slabs = self.rim.iter_mut().enumerate();
        slabs.flat_map(|(z, list)| list.iter_mut().map(move |r| (z, r)))
    }

    /// After the border has been streamed: what met the body comes back, off
    /// a wall that slides along where the wall model says so.
    pub fn bounce(&self, level: &Level, src: &[f32], out: &mut [f32], z: usize) {
        let plane = level.n[0] * level.n[1];
        let base = z * level.slab();
        for r in &self.rim[z] {
            let (cell, i) = (r.cell as usize, r.dir as usize);
            let mut back = src[base + opposite(i) * plane + cell];
            if r.free > 0.0 {
                let u = [0, 1, 2].map(|a| src[base + (VEL + a) * plane + cell]);
                let t = u[0] * r.n[0] + u[1] * r.n[1] + u[2] * r.n[2];
                let along: f32 = (0..3).map(|a| C[i][a] as f32 * (u[a] - t * r.n[a])).sum();
                back += r.free * 6.0 * W[i] * along;
            }
            out[i * plane + cell] = back;
        }
    }

    /// After the border has been filled: mend the cells whose coarser cell
    /// is in the body and had nothing to give.
    pub fn hand_down(&self, parent: &Level, f: &[f32], child: &Level, out: &mut [f32]) {
        let plane = child.n[0] * child.n[1];
        let from = parent.n[0] * parent.n[1];
        for (z, list) in self.stand_in.iter().enumerate() {
            for (cell, p) in list {
                let (slab, p) = (*p as usize / from, *p as usize % from);
                for i in 0..P {
                    out[z * child.slab() + i * plane + *cell as usize] =
                        f[slab * parent.slab() + i * from + p];
                }
            }
        }
    }
}
