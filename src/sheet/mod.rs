//! Sheet metal as a shop thinks of it: one flat outline, and the lines it is
//! bent along.
//!
//! A sheet is kept laid flat, in one pair of x and y for the whole part: flat
//! parts ("panels") joined by bends, each a strip as wide as the metal the bend
//! takes. Folding is worked out from that, by any amount, so the flat pattern
//! is never derived from the solid, and a hole that runs across a bend is only
//! a hole in the outline.
//!
//! Folded part of the way, a bend keeps its length and opens its radius, as
//! the metal does on its way round the tool.
use crate::faces::{cross, dot, size, unit};
use crate::mesh::facets;
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::{Mat3x4, Vec2, Vec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::polygon::triangulate;
use manifold_rust::types::{Error, MeshGL64, OpType};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

pub mod bend;
mod build;
pub mod flat;
pub(crate) mod kept;
pub use build::{Corner, Edge, Hem, Place, Relief};
pub use kept::{Kept, Work};

pub type P2 = [f64; 2];
pub type Turn = [[f64; 3]; 3];

pub(crate) fn v3(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}
fn add(a: P2, b: P2, k: f64) -> P2 {
    [a[0] + b[0] * k, a[1] + b[1] * k]
}
fn dot2(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn from(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

/// A flat piece's place in space: `o + x * a + y * b + z * height`.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub o: Vec3,
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
}
impl Frame {
    pub fn at(&self, p: P2, h: f64) -> Vec3 {
        self.o + self.x * p[0] + self.y * p[1] + self.z * h
    }
    pub fn way(&self, d: P2) -> Vec3 {
        self.x * d[0] + self.y * d[1]
    }
    /// Along, across and height of a point in space.
    pub fn read(&self, p: Vec3) -> [f64; 3] {
        let d = p - self.o;
        [dot(d, self.x), dot(d, self.y), dot(d, self.z)]
    }
    /// The move that brings this frame onto the plain axes. Right-handed ones
    /// only.
    fn undo(&self) -> Mat3x4 {
        let (x, y, z, o) = (self.x, self.y, self.z, self.o);
        Mat3x4::from_cols(
            Vec3::new(x.x, y.x, z.x),
            Vec3::new(x.y, y.y, z.y),
            Vec3::new(x.z, y.z, z.z),
            Vec3::new(-dot(o, x), -dot(o, y), -dot(o, z)),
        )
    }
}

#[derive(Clone)]
pub struct Panel {
    /// Where there is metal, laid flat.
    pub region: CrossSection,
    /// How far a plain flange runs out from its bend; none when it has an
    /// outline of its own. Only plain ones are stretched to close a corner.
    pub plain: Option<f64>,
}

#[derive(Clone)]
pub struct Bend {
    /// The panels it joins: `a` is the one nearer the first.
    pub a: usize,
    pub b: usize,
    /// Where it starts on `a`, the way along it, and the way out of `a`.
    pub p: P2,
    pub u: P2,
    pub w: P2,
    pub long: f64,
    /// Radians; above zero it folds towards the top of the sheet.
    pub angle: f64,
    /// On the inside.
    pub r: f64,
    /// How wide the strip is that it takes.
    pub ba: f64,
    pub region: CrossSection,
    /// "flange", "hem", "jog", "fold" or "drawn".
    pub kind: &'static str,
}
impl Bend {
    pub fn spot(&self, a: f64, s: f64) -> P2 {
        add(add(self.p, self.u, a), self.w, s)
    }
    /// Along and across the bend, for a place in the flat pattern.
    pub fn read(&self, p: P2) -> P2 {
        let d = from(p, self.p);
        [dot2(d, self.u), dot2(d, self.w)]
    }
    /// Where between inside and outside the line lies that keeps its length.
    pub fn k(&self, t: f64) -> f64 {
        (self.ba / self.angle.abs().max(1e-9) - self.r) / t
    }
    /// A place on the bend, folded by `k` from flat (0) to finished (1).
    fn arc(&self, f: &Frame, t: f64, k: f64, [a, s]: P2, h: f64) -> Vec3 {
        let along = f.at(add(self.p, self.u, a), 0.0);
        let (out, up) = (f.way(self.w), f.z);
        let turn = self.angle * k;
        if turn.abs() < 1e-5 {
            return along + out * s + up * h;
        }
        let r = self.ba / turn.abs() - self.k(t) * t;
        let (sin, cos) = (turn.abs() * s / self.ba).sin_cos();
        if turn > 0.0 {
            let far = r + t - h;
            along + out * (far * sin) + up * (t + r - far * cos)
        } else {
            let far = r + h;
            along + out * (far * sin) + up * (far * cos - r)
        }
    }
    /// The frame of the panel at its far end.
    fn next(&self, f: &Frame, t: f64, k: f64) -> Frame {
        let (sin, cos) = (self.angle * k).sin_cos();
        let (out, up, along) = (f.way(self.w), f.z, f.way(self.u));
        let w = out * cos + up * sin;
        let z = up * cos - out * sin;
        let x = along * self.u[0] + w * self.w[0];
        let y = along * self.u[1] + w * self.w[1];
        let e = self.arc(f, t, k, [0.0, self.ba], 0.0);
        let p = self.spot(0.0, self.ba);
        Frame {
            o: e - x * p[0] - y * p[1],
            x,
            y,
            z,
        }
    }
    /// How many flat facets stand for the curve.
    fn steps(&self, t: f64) -> usize {
        let round = f64::from(facets(self.r + t));
        (((round * self.angle.abs() / TAU) - 1e-6).ceil() as usize).max(2)
    }
    /// The strip with nothing cut out of it.
    pub fn whole(&self) -> CrossSection {
        self.strip([0.0, self.long], [0.0, self.ba])
    }
    /// Where a place on it ends up once folded, in the middle of the sheet.
    pub fn on(&self, f: &Frame, t: f64, p: P2) -> Vec3 {
        self.arc(f, t, 1.0, p, t / 2.0)
    }
    /// A stretch of the strip, as an outline laid flat.
    fn strip(&self, a: [f64; 2], s: [f64; 2]) -> CrossSection {
        outline(&[
            self.spot(a[0], s[0]),
            self.spot(a[1], s[0]),
            self.spot(a[1], s[1]),
            self.spot(a[0], s[1]),
        ])
    }
}

/// One part of sheet metal.
#[derive(Clone)]
pub struct Sheet {
    pub t: f64,
    /// The inside radius bends get unless told otherwise.
    pub radius: f64,
    pub rule: bend::Rule,
    pub relief: Relief,
    pub corner: Corner,
    /// How far apart edges are left where a corner is closed.
    pub gap: f64,
    /// The first is the one everything hangs from.
    pub panels: Vec<Panel>,
    pub bends: Vec<Bend>,
    /// Where it stands in the model.
    pub lin: Turn,
    pub at: [f64; 3],
    /// What the flat pattern can't show, in words.
    pub notes: Vec<String>,
}

/// An outline from points, whichever way round they run.
pub(crate) fn outline(p: &[P2]) -> CrossSection {
    let mut l: Vec<Vec2> = p.iter().map(|p| Vec2::new(p[0], p[1])).collect();
    let area: f64 = (0..l.len())
        .map(|i| {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    if area < 0.0 {
        l.reverse();
    }
    CrossSection::new(vec![l])
}

/// Every corner of an outline moved. `flip` when that mirrors it.
fn moved(c: &CrossSection, flip: bool, f: impl Fn(P2) -> P2) -> CrossSection {
    let put = |p: &Vec2| {
        let q = f([p.x, p.y]);
        Vec2::new(q[0], q[1])
    };
    CrossSection::new(
        (c.to_polygons().iter())
            .map(|r| {
                let mut l: Vec<Vec2> = r.iter().map(put).collect();
                if flip {
                    l.reverse();
                }
                l
            })
            .collect(),
    )
}

/// The stretches of a line that run through an outline, measured along `u`.
pub(crate) fn crossings(c: &CrossSection, p: P2, u: P2) -> Vec<(f64, f64)> {
    let w = [-u[1], u[0]];
    let mut at: Vec<f64> = Vec::new();
    for r in c.to_polygons() {
        for i in 0..r.len() {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            let (a, b) = (from([a.x, a.y], p), from([b.x, b.y], p));
            let (x, y) = (dot2(a, w), dot2(b, w));
            if (x > 0.0) != (y > 0.0) {
                let (s, e) = (dot2(a, u), dot2(b, u));
                at.push(s + (e - s) * x / (x - y));
            }
        }
    }
    at.sort_by(f64::total_cmp);
    at.chunks_exact(2)
        .map(|c| (c[0], c[1]))
        .filter(|c| c.1 - c.0 > 1e-6)
        .collect()
}

/// A flat piece of the folded part: a panel, or one facet of a bend.
struct Cell {
    rings: Vec<Vec<P2>>,
    /// The bend and how far across it this facet runs; none for a panel.
    of: Option<(usize, f64, f64)>,
    panel: usize,
}

/// Corners nearer than this are one.
const SAME: f64 = 1e-5;

impl Sheet {
    /// A flat sheet with this outline, lying on z = 0.
    pub fn new(region: CrossSection, t: f64, radius: f64) -> Result<Sheet, String> {
        if region.is_empty() || region.area() < 1e-6 {
            return Err("sheet metal needs an outline with something in it".into());
        }
        if region.decompose().len() > 1 {
            return Err("that outline is several separate pieces, and a sheet is one".into());
        }
        Ok(Sheet {
            t,
            radius,
            rule: bend::Rule::Usual,
            relief: Relief::Square,
            corner: Corner::Closed,
            gap: (0.1 * t).max(0.1),
            panels: vec![Panel {
                region,
                plain: None,
            }],
            bends: Vec::new(),
            lin: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            at: [0.0; 3],
            notes: Vec::new(),
        })
    }

    /// Where each panel is, folded by `k`, before the part is put in place.
    pub fn frames(&self, k: f64) -> Vec<Frame> {
        let first = Frame {
            o: Vec3::new(0.0, 0.0, 0.0),
            x: Vec3::new(1.0, 0.0, 0.0),
            y: Vec3::new(0.0, 1.0, 0.0),
            z: Vec3::new(0.0, 0.0, 1.0),
        };
        let mut out: Vec<Option<Frame>> = vec![None; self.panels.len()];
        out[0] = Some(first);
        // A fold in a panel is made after the bends that hang from it, so the
        // list is gone through until nothing is left.
        let mut left: Vec<&Bend> = self.bends.iter().collect();
        while !left.is_empty() {
            let was = left.len();
            left.retain(|b| {
                let Some(f) = out[b.a] else { return true };
                out[b.b] = Some(b.next(&f, self.t, k));
                false
            });
            if left.len() == was {
                break;
            }
        }
        out.into_iter().map(|f| f.unwrap_or(first)).collect()
    }

    fn cells(&self) -> Vec<Cell> {
        let rings = |c: &CrossSection| -> Vec<Vec<P2>> {
            (c.to_polygons().iter())
                .map(|r| r.iter().map(|p| [p.x, p.y]).collect())
                .collect()
        };
        let mut out: Vec<Cell> = (self.panels.iter().enumerate())
            .map(|(i, p)| Cell {
                rings: rings(&p.region),
                of: None,
                panel: i,
            })
            .collect();
        for (i, b) in self.bends.iter().enumerate() {
            let n = b.steps(self.t);
            for j in 0..n {
                let s = [j, j + 1].map(|j| b.ba * j as f64 / n as f64);
                let c = b.region.intersection(&b.strip([-1e6, 1e6], s));
                out.push(Cell {
                    rings: rings(&c),
                    of: Some((i, s[0], s[1])),
                    panel: b.a,
                });
            }
        }
        out
    }

    /// The solid, folded by `k`: 0 is flat, 1 is finished.
    pub fn solid(&self, k: f64) -> Result<Manifold, String> {
        let m = self.shape(&self.cells(), k)?;
        Ok(m.transform(&self.placing()))
    }
    fn placing(&self) -> Mat3x4 {
        let c = |i: usize| Vec3::new(self.lin[0][i], self.lin[1][i], self.lin[2][i]);
        Mat3x4::from_cols(c(0), c(1), c(2), v3(self.at))
    }

    /// Some of the cells as one closed skin. Cells that lie side by side share
    /// their corners, so bends and panels are one piece by the way they are
    /// made and not by being joined afterwards.
    fn shape(&self, cells: &[Cell], k: f64) -> Result<Manifold, String> {
        let frames = self.frames(k);
        // Every corner of every ring gets a number; those that meet across a
        // seam are then made one.
        let mut spots: Vec<(P2, usize)> = Vec::new();
        let mut rings: Vec<Vec<Vec<usize>>> = Vec::new();
        for (c, cell) in cells.iter().enumerate() {
            let mut all = Vec::new();
            for r in &cell.rings {
                let from = spots.len();
                spots.extend(r.iter().map(|p| (*p, c)));
                all.push((from..spots.len()).collect::<Vec<usize>>());
            }
            rings.push(all);
        }
        let mut one: Vec<usize> = (0..spots.len()).collect();
        fn root(one: &mut [usize], mut i: usize) -> usize {
            while one[i] != i {
                one[i] = one[one[i]];
                i = one[i];
            }
            i
        }
        for (i, b) in self.bends.iter().enumerate() {
            let n = b.steps(self.t);
            for j in 0..=n {
                let s = b.ba * j as f64 / n as f64;
                // The two cells that meet at this line.
                let side = |c: &Cell| match c.of {
                    Some((q, lo, hi)) => q == i && ((lo - s).abs() < SAME || (hi - s).abs() < SAME),
                    None => (j == 0 && c.panel == b.a) || (j == n && c.panel == b.b),
                };
                let here: Vec<usize> = (0..cells.len()).filter(|c| side(&cells[*c])).collect();
                let mut on: Vec<(f64, usize)> = Vec::new();
                for &c in &here {
                    for v in rings[c].iter().flatten() {
                        let q = b.read(spots[*v].0);
                        if (q[1] - s).abs() < SAME {
                            on.push((q[0], *v));
                        }
                    }
                }
                on.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut marks: Vec<(f64, usize)> = Vec::new();
                for (a, v) in on {
                    match marks.last() {
                        Some((x, w)) if a - x < SAME => {
                            let (x, y) = (root(&mut one, *w), root(&mut one, v));
                            one[y] = x;
                        }
                        _ => marks.push((a, v)),
                    }
                }
                // A corner on one side has to be one on the other side too.
                for &c in &here {
                    for r in &mut rings[c] {
                        let mut out = Vec::with_capacity(r.len());
                        for x in 0..r.len() {
                            let (v, w) = (r[x], r[(x + 1) % r.len()]);
                            out.push(v);
                            let (p, q) = (b.read(spots[v].0), b.read(spots[w].0));
                            if (p[1] - s).abs() > SAME || (q[1] - s).abs() > SAME {
                                continue;
                            }
                            let (lo, hi) = (p[0].min(q[0]) + SAME, p[0].max(q[0]) - SAME);
                            let mut l: Vec<(f64, usize)> = (marks.iter())
                                .filter(|m| m.0 > lo && m.0 < hi)
                                .copied()
                                .collect();
                            if p[0] > q[0] {
                                l.reverse();
                            }
                            for (a, m) in l {
                                spots.push((b.spot(a, s), c));
                                let new = spots.len() - 1;
                                let m = root(&mut one, m);
                                one.push(m);
                                out.push(new);
                            }
                        }
                        *r = out;
                    }
                }
            }
        }

        let mut number: HashMap<usize, u64> = HashMap::new();
        let mut mesh = MeshGL64 {
            num_prop: 3,
            ..Default::default()
        };
        let mut edges: HashSet<(u64, u64)> = HashSet::new();
        let mut walls: Vec<(u64, u64)> = Vec::new();
        for (c, cell) in cells.iter().enumerate() {
            let mut ids: Vec<Vec<u64>> = Vec::new();
            for r in &rings[c] {
                let mut l: Vec<u64> = Vec::new();
                for &v in r {
                    let v = root(&mut one, v);
                    let next = number.len() as u64;
                    let id = *number.entry(v).or_insert_with(|| {
                        let p = spots[v].0;
                        let f = &frames[cells[spots[v].1].panel];
                        for h in [0.0, self.t] {
                            let q = match cells[spots[v].1].of {
                                Some((i, _, _)) => {
                                    let b = &self.bends[i];
                                    b.arc(f, self.t, k, b.read(p), h)
                                }
                                None => f.at(p, h),
                            };
                            mesh.vert_properties.extend([q.x, q.y, q.z]);
                        }
                        next
                    });
                    if l.last() != Some(&id) {
                        l.push(id);
                    }
                }
                while l.len() > 1 && l.first() == l.last() {
                    l.pop();
                }
                if l.len() > 2 {
                    for i in 0..l.len() {
                        let e = (l[i], l[(i + 1) % l.len()]);
                        edges.insert(e);
                        walls.push(e);
                    }
                    ids.push(l);
                }
            }
            let at: HashMap<u64, P2> = (rings[c].iter().flatten())
                .map(|v| (number[&root(&mut one, *v)], spots[*v].0))
                .collect();
            let polys: Vec<Vec<Vec2>> = (ids.iter())
                .map(|l| l.iter().map(|i| Vec2::new(at[i][0], at[i][1])).collect())
                .collect();
            let flat: Vec<u64> = ids.concat();
            for t in triangulate(&polys, 1e-7, false) {
                let [a, b, c] = [t.x, t.y, t.z].map(|i| flat[i as usize]);
                mesh.tri_verts.extend([2 * c, 2 * b, 2 * a]);
                mesh.tri_verts.extend([2 * a + 1, 2 * b + 1, 2 * c + 1]);
            }
            let _ = cell;
        }
        for (a, b) in walls {
            if !edges.contains(&(b, a)) {
                let l = [2 * a, 2 * b, 2 * b + 1, 2 * a, 2 * b + 1, 2 * a + 1];
                mesh.tri_verts.extend(l);
            }
        }
        if mesh.tri_verts.is_empty() {
            return Ok(Manifold::empty());
        }
        let m = Manifold::from_mesh_gl64(&mesh);
        if m.status() == Error::NoError && m.volume() > 0.0 {
            return Ok(m);
        }
        // Two pieces that only touch along one line are no single skin: make
        // each cell for itself and join them.
        if cells.len() < 2 {
            return Err("a piece of that sheet could not be made solid".into());
        }
        let each: Vec<Manifold> = (cells.iter())
            .filter(|c| !c.rings.is_empty())
            .map(|c| {
                let own = Cell {
                    rings: c.rings.clone(),
                    of: c.of,
                    panel: c.panel,
                };
                self.shape(&[own], k)
            })
            .collect::<Result<_, _>>()?;
        Ok(Manifold::batch_boolean(&each, OpType::Add))
    }

    /// What a solid takes out of the sheet, cell by cell: where it passes the
    /// line that keeps its length, or on bends the middle of the sheet if
    /// asked. Grown by `by` on all sides.
    fn passes(
        &self,
        cutter: &Manifold,
        by: f64,
        middle: bool,
    ) -> Vec<(Option<usize>, usize, CrossSection)> {
        // The sheet at its own origin, and the cutter with it. A mirrored
        // sheet is mirrored back.
        let l = self.lin;
        let col = |r: usize| Vec3::new(l[r][0], l[r][1], l[r][2]);
        let d = v3(self.at);
        let row = |c: usize| l[0][c] * d.x + l[1][c] * d.y + l[2][c] * d.z;
        let back = Mat3x4::from_cols(col(0), col(1), col(2), Vec3::new(-row(0), -row(1), -row(2)));
        let cutter = cutter.transform(&back);
        let reach = cutter.bounding_box();
        let near = |l: &[Vec3]| {
            let slack = self.t + by + 0.1;
            let pick = |v: &Vec3| [v.x, v.y, v.z];
            let (lo, hi) = (pick(&reach.min), pick(&reach.max));
            (0..3).all(|k| {
                let a = l.iter().map(|v| pick(v)[k]).fold(f64::MAX, f64::min);
                let b = l.iter().map(|v| pick(v)[k]).fold(f64::MIN, f64::max);
                a - slack <= hi[k] && b + slack >= lo[k]
            })
        };
        let frames = self.frames(1.0);
        let grown = |c: CrossSection| {
            if by > 0.0 {
                crate::slicer::grow(&c, by)
            } else {
                c
            }
        };
        let mut out = Vec::new();
        for (i, p) in self.panels.iter().enumerate() {
            let f = frames[i];
            let all: Vec<Vec3> = (p.region.to_polygons().iter().flatten())
                .map(|v| f.at([v.x, v.y], 0.0))
                .collect();
            if all.is_empty() || !near(&all) {
                continue;
            }
            let mid = Frame {
                o: f.o + f.z * (self.t / 2.0),
                ..f
            };
            let c = cutter.transform(&mid.undo()).slice(0.0);
            if !c.is_empty() {
                out.push((None, i, grown(c)));
            }
        }
        for (i, b) in self.bends.iter().enumerate() {
            let f = frames[b.a];
            let deep = if middle { 0.5 } else { b.k(self.t) } * self.t;
            let h = if b.angle > 0.0 { self.t - deep } else { deep };
            let n = b.steps(self.t);
            let mut all: Vec<CrossSection> = Vec::new();
            for j in 0..n {
                let s = [j, j + 1].map(|j| b.ba * j as f64 / n as f64);
                let [p, q] = s.map(|s| b.arc(&f, self.t, 1.0, [0.0, s], h));
                let x = f.way(b.u);
                if !near(&[p, q, p + x * b.long, q + x * b.long]) {
                    continue;
                }
                let y = unit(q - p);
                let at = Frame {
                    o: p,
                    x,
                    y,
                    z: cross(x, y),
                };
                let c = cutter.transform(&at.undo()).slice(0.0);
                if c.is_empty() {
                    continue;
                }
                // A chord is a little shorter than its arc.
                let wide = (s[1] - s[0]) / size(q - p).max(1e-12);
                let flip = b.u[0] * b.w[1] - b.u[1] * b.w[0] < 0.0;
                let c = moved(&grown(c), flip, |v| b.spot(v[0], s[0] + v[1] * wide));
                all.push(c.intersection(&b.strip([-1e6, 1e6], s)));
            }
            if !all.is_empty() {
                out.push((Some(i), b.a, CrossSection::batch_boolean(&all, OpType::Add)));
            }
        }
        out
    }

    /// Cuts the shape of a solid out of the sheet, square to it, across bends
    /// as well. Returns how much of the sheet went, in mm2.
    pub fn cut(&mut self, cutter: &Manifold, by: f64) -> f64 {
        let mut gone = 0.0;
        for (bend, panel, c) in self.passes(cutter, by, false) {
            let r = match bend {
                Some(i) => &mut self.bends[i].region,
                None => &mut self.panels[panel].region,
            };
            let was = r.area();
            *r = r.difference(&c);
            gone += was - r.area();
        }
        gone
    }

    /// Bends that were read off a solid keep only what is there of them.
    /// `sharp` ones have no curve in the solid to look at, so they run where
    /// both flat parts beside them do.
    pub(crate) fn hollow(&mut self, solid: &Manifold, sharp: &[bool]) {
        for (bend, _, c) in self.passes(solid, 0.0, true) {
            if let Some(i) = bend.filter(|i| !sharp[*i]) {
                let b = &mut self.bends[i];
                b.region = b.region.intersection(&c);
            }
        }
        for i in (0..self.bends.len()).filter(|i| sharp[*i]) {
            let b = &self.bends[i];
            let side = |p: usize, s: f64| crossings(&self.panels[p].region, b.spot(0.0, s), b.u);
            let (x, y) = (side(b.a, -2e-4), side(b.b, b.ba + 2e-4));
            let mut l = Vec::new();
            for p in &x {
                for q in &y {
                    let (lo, hi) = (p.0.max(q.0).max(0.0), p.1.min(q.1).min(b.long));
                    if hi - lo > 1e-3 {
                        l.push(b.strip([lo, hi], [0.0, b.ba]));
                    }
                }
            }
            self.bends[i].region = CrossSection::batch_boolean(&l, OpType::Add);
        }
    }

    /// The same sheet turned, moved or mirrored; none if it was scaled.
    pub fn placed(&self, lin: Turn, d: [f64; 3]) -> Option<Sheet> {
        let col = |c: usize| Vec3::new(lin[0][c], lin[1][c], lin[2][c]);
        let true_to_size = (0..3).all(|a| {
            (0..=a).all(|b| (dot(col(a), col(b)) - f64::from(u8::from(a == b))).abs() < 1e-6)
        });
        if !true_to_size {
            return None;
        }
        let mut s = self.clone();
        let l = self.lin;
        s.lin = [0, 1, 2].map(|r| [0, 1, 2].map(|c| (0..3).map(|k| lin[r][k] * l[k][c]).sum()));
        s.at = [0, 1, 2].map(|r| (0..3).map(|k| lin[r][k] * self.at[k]).sum::<f64>() + d[r]);
        Some(s)
    }
    /// A point of the model, seen from the sheet's own origin.
    pub(crate) fn home(&self, p: [f64; 3]) -> Vec3 {
        let d = [0, 1, 2].map(|k| p[k] - self.at[k]);
        let l = self.lin;
        v3([0, 1, 2].map(|c| (0..3).map(|r| l[r][c] * d[r]).sum()))
    }
    pub(crate) fn away(&self, p: Vec3) -> [f64; 3] {
        let (l, p) = (self.lin, [p.x, p.y, p.z]);
        [0, 1, 2].map(|r| (0..3).map(|k| l[r][k] * p[k]).sum::<f64>() + self.at[r])
    }
    pub fn mirrored(&self) -> bool {
        let c = |c: usize| Vec3::new(self.lin[0][c], self.lin[1][c], self.lin[2][c]);
        dot(cross(c(0), c(1)), c(2)) < 0.0
    }

    /// Flanges and bends that run through each other once it is folded.
    pub fn clashes(&self) -> Result<Vec<(usize, usize, f64)>, String> {
        let cells = self.cells();
        // One solid for each panel and each bend.
        let n = self.panels.len();
        let mut of: Vec<Vec<Cell>> = (0..n + self.bends.len()).map(|_| Vec::new()).collect();
        for c in cells {
            let i = c.of.map_or(c.panel, |(b, _, _)| n + b);
            of[i].push(c);
        }
        let all: Vec<Manifold> = (of.iter())
            .map(|l| {
                if l.iter().all(|c| c.rings.is_empty()) {
                    Ok(Manifold::empty())
                } else {
                    self.shape(l, 1.0)
                }
            })
            .collect::<Result<_, _>>()?;
        let joined = |i: usize, j: usize| {
            let (i, j) = (i.min(j), i.max(j));
            j >= n && i < n && (self.bends[j - n].a == i || self.bends[j - n].b == i)
        };
        let mut out = Vec::new();
        for i in 0..all.len() {
            for j in i + 1..all.len() {
                if joined(i, j) || all[i].is_empty() || all[j].is_empty() {
                    continue;
                }
                let (a, b) = (all[i].bounding_box(), all[j].bounding_box());
                let miss = a.max.x < b.min.x
                    || b.max.x < a.min.x
                    || a.max.y < b.min.y
                    || b.max.y < a.min.y
                    || a.max.z < b.min.z
                    || b.max.z < a.min.z;
                if miss {
                    continue;
                }
                let v = all[i].intersection(&all[j]).volume();
                if v > 1e-3 * self.t.powi(3).max(1.0) {
                    out.push((i, j, v));
                }
            }
        }
        Ok(out)
    }
}
