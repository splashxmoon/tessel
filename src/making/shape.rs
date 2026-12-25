//! One part, read once for every process: its surface in faces, its round
//! holes, points spread over it, and rays through it.
use crate::faces::{Skin, cross, dot, size, unit};
use crate::inspect::{self, Round};
use crate::mesh::Mesh;
use manifold_rust::linalg::{Mat3x4, Vec3};
use manifold_rust::manifold::Manifold;
use rayon::prelude::*;

/// How far off the surface a ray starts, mm.
pub const OFF: f64 = 0.01;

/// A point on the surface that stands for some of its area.
#[derive(Clone, Copy)]
pub struct Sample {
    pub p: Vec3,
    pub n: Vec3,
    pub tri: usize,
    pub area: f64,
}

pub struct Shape<'a> {
    pub solid: &'a Manifold,
    tree: Tree,
    pub skin: Skin,
    /// Of each triangle, and of each face.
    pub area: Vec<f64>,
    pub face_area: Vec<f64>,
    /// The triangles across each side; itself where there is none.
    pub near: Vec<[usize; 3]>,
    /// Which closed skin each triangle belongs to: the outside, or a void.
    pub shell: Vec<u32>,
    pub lo: Vec3,
    pub hi: Vec3,
    /// Longer than anything in the part.
    pub far: f64,
    pub total: f64,
    pub volume: f64,
    pub rounds: Vec<Round>,
    /// The round hole whose wall each triangle is.
    pub hole: Vec<Option<u32>>,
    pub samples: Vec<Sample>,
    /// The samples on each face.
    pub on: Vec<Vec<usize>>,
}

pub fn v3(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}
pub fn arr(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
/// Any direction square to this one.
pub fn square_to(d: Vec3) -> Vec3 {
    let a = if d.x.abs() < 0.6 {
        Vec3::new(1.0, 0.0, 0.0)
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    };
    unit(cross(d, a))
}

impl<'a> Shape<'a> {
    pub fn new(solid: &'a Manifold) -> Shape<'a> {
        let skin = Skin::of(solid);
        let n = skin.tris.len();
        let area: Vec<f64> = (skin.tris.iter())
            .map(|t| {
                let [a, b, c] = t.map(|i| skin.verts[i]);
                size(cross(b - a, c - a)) / 2.0
            })
            .collect();
        let mut face_area = vec![0.0; skin.flat.len()];
        for (t, f) in skin.face.iter().enumerate() {
            face_area[*f as usize] += area[t];
        }
        let mut open = std::collections::HashMap::with_capacity(n);
        let mut near: Vec<[usize; 3]> = (0..n).map(|t| [t; 3]).collect();
        for (t, tri) in skin.tris.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                if let Some((o, j)) = open.remove(&(b, a)) {
                    near[t][k] = o;
                    let o: usize = o;
                    let j: usize = j;
                    near[o][j] = t;
                } else {
                    open.insert((a, b), (t, k));
                }
            }
        }
        let shell = flood(n, |t| near[t].to_vec(), |_, _| true).0;
        let (mut lo, mut hi) = (v3([f64::MAX; 3]), v3([f64::MIN; 3]));
        for v in &skin.verts {
            lo = Vec3::new(lo.x.min(v.x), lo.y.min(v.y), lo.z.min(v.z));
            hi = Vec3::new(hi.x.max(v.x), hi.y.max(v.y), hi.z.max(v.z));
        }
        let total: f64 = area.iter().sum();
        let mut s = Shape {
            rounds: inspect::rounds(&Mesh::from_solid(solid)),
            hole: vec![None; n],
            samples: Vec::new(),
            on: Vec::new(),
            volume: solid.volume(),
            far: size(hi - lo) + 1.0,
            solid,
            tree: Tree::new(&skin),
            skin,
            area,
            face_area,
            near,
            shell,
            lo,
            hi,
            total,
        };
        s.mark_holes();
        s.spread();
        s
    }

    fn mark_holes(&mut self) {
        for (i, r) in self.rounds.iter().enumerate().filter(|r| r.1.hole) {
            let (from, to) = (v3(r.from), v3(r.to));
            let (axis, long, rad) = (unit(to - from), size(to - from), r.diameter / 2.0);
            let slack = 0.03 + rad * 0.005;
            for (t, tri) in self.skin.tris.iter().enumerate() {
                let on = tri.iter().all(|v| {
                    let d = self.skin.verts[*v] - from;
                    let h = dot(d, axis);
                    (size(d - axis * h) - rad).abs() < slack && h > -slack && h < long + slack
                });
                if on && dot(self.skin.normal[t], axis).abs() < 0.05 {
                    self.hole[t] = Some(i as u32);
                }
            }
        }
    }

    /// Spreads points over every face, more on the large ones.
    fn spread(&mut self) {
        let faces = self.skin.flat.len();
        let mut of = vec![Vec::new(); faces];
        for (t, f) in self.skin.face.iter().enumerate() {
            of[*f as usize].push(t);
        }
        // Each face gets a few points of its own however small it is, so that
        // a small feature is not missed on a large part.
        let least = (6000 / faces.max(1)).clamp(1, 8);
        for (f, tris) in of.iter().enumerate() {
            let all = self.face_area[f];
            if all <= 1e-9 {
                continue;
            }
            let k = ((all / self.total * 2500.0) as usize).max(least);
            let step = all / k as f64;
            let (mut next, mut acc) = (step / 2.0, 0.0);
            for &t in tris {
                while next < acc + self.area[t] {
                    let j = self.samples.len() as f64;
                    let (mut u, mut v) = ((j * 0.754_877_7).fract(), (j * 0.569_840_3).fract());
                    if u + v > 1.0 {
                        (u, v) = (1.0 - u, 1.0 - v);
                    }
                    // Not right on a side, where two faces meet.
                    let (u, v) = (0.02 + 0.94 * u, 0.02 + 0.94 * v);
                    let [a, b, c] = self.skin.tris[t].map(|i| self.skin.verts[i]);
                    self.samples.push(Sample {
                        p: a + (b - a) * u + (c - a) * v,
                        n: self.skin.normal[t],
                        tri: t,
                        area: step,
                    });
                    next += step;
                }
                acc += self.area[t];
            }
        }
        self.on = vec![Vec::new(); faces];
        for (i, s) in self.samples.iter().enumerate() {
            self.on[self.skin.face[s.tri] as usize].push(i);
        }
    }

    /// The first triangle a ray meets, and how far off it is.
    pub fn meet(&self, p: Vec3, d: Vec3) -> Option<(f64, usize)> {
        self.tree.hit(p, d, self.far)
    }
    /// The first thing a ray meets: how far off, and the way it looks.
    pub fn hit(&self, p: Vec3, d: Vec3) -> Option<(f64, Vec3)> {
        (self.tree.hit(p, d, self.far)).map(|(t, i)| (t, self.skin.normal[i]))
    }
    pub fn open(&self, p: Vec3, d: Vec3) -> bool {
        self.hit(p, d).is_none()
    }

    /// How thick the part is behind each sample, where the far side runs along.
    pub fn thick(&self) -> Vec<Option<f64>> {
        (self.samples.par_iter())
            .map(|s| {
                let (t, n) = self.hit(s.p - s.n * OFF, s.n * -1.0)?;
                (dot(n, s.n) < -0.9).then_some(t + OFF)
            })
            .collect()
    }

    /// Breaks samples into groups on faces that touch.
    pub fn groups(&self, l: &[usize]) -> Vec<Vec<usize>> {
        let mut lit = vec![false; self.skin.flat.len()];
        for i in l {
            lit[self.face_of(*i)] = true;
        }
        let (of, n) = flood(
            self.skin.tris.len(),
            |t| self.near[t].to_vec(),
            |a, b| lit[self.skin.face[a] as usize] && lit[self.skin.face[b] as usize],
        );
        let mut out = vec![Vec::new(); n];
        for i in l {
            out[of[self.samples[*i].tri] as usize].push(*i);
        }
        out.retain(|g: &Vec<usize>| !g.is_empty());
        out
    }
    pub fn face_of(&self, sample: usize) -> usize {
        self.skin.face[self.samples[sample].tri] as usize
    }
    /// All of the faces some samples lie on.
    pub fn faces(&self, l: &[usize]) -> Vec<usize> {
        let mut on = vec![false; self.skin.flat.len()];
        for i in l {
            on[self.face_of(*i)] = true;
        }
        (0..self.skin.tris.len())
            .filter(|t| on[self.skin.face[*t] as usize])
            .collect()
    }
    pub fn area_of(&self, l: &[usize]) -> f64 {
        l.iter().map(|i| self.samples[*i].area).sum()
    }
    /// The triangles within reach of a line, on the faces that run along it.
    pub fn beside(&self, a: Vec3, b: Vec3, by: f64) -> Vec<usize> {
        let (d, l) = (unit(b - a), size(b - a));
        let off = |p: Vec3| {
            let h = dot(p - a, d).clamp(0.0, l);
            size(p - a - d * h)
        };
        (0..self.skin.tris.len())
            .filter(|t| {
                let c = self.skin.tris[*t].map(|i| self.skin.verts[i]);
                dot(self.skin.normal[*t], d).abs() < 0.1
                    && c.iter().filter(|p| off(**p) < by).count() > 1
            })
            .collect()
    }

    /// The solid turned so that `d` points up, and the turn back.
    pub fn stood(&self, d: Vec3) -> (Manifold, impl Fn(f64, f64, f64) -> Vec3 + use<>) {
        let x = square_to(d);
        let y = cross(d, x);
        let m = Mat3x4::from_cols(
            Vec3::new(x.x, y.x, d.x),
            Vec3::new(x.y, y.y, d.y),
            Vec3::new(x.z, y.z, d.z),
            Vec3::new(0.0, 0.0, 0.0),
        );
        (self.solid.transform(&m), move |a, b, c| {
            x * a + y * b + d * c
        })
    }
}

/// Numbers things that hang together.
pub fn flood(
    n: usize,
    near: impl Fn(usize) -> Vec<usize>,
    joined: impl Fn(usize, usize) -> bool,
) -> (Vec<u32>, usize) {
    let (mut of, mut count, mut todo) = (vec![u32::MAX; n], 0, Vec::new());
    for i in 0..n {
        if of[i] != u32::MAX {
            continue;
        }
        of[i] = count;
        todo.push(i);
        while let Some(a) = todo.pop() {
            for b in near(a) {
                if of[b] == u32::MAX && joined(a, b) {
                    of[b] = count;
                    todo.push(b);
                }
            }
        }
        count += 1;
    }
    (of, count as usize)
}

/// Boxes in boxes round the triangles. The kernel's own ray test looks at all
/// that touches the box round the ray, which for a slanted ray is nearly
/// everything; this one goes along it and stops at the nearest.
pub struct Tree {
    boxes: Vec<Node>,
    order: Vec<u32>,
    /// A corner and two sides of each triangle, in that order.
    tris: Vec<[Vec3; 3]>,
}
struct Node {
    lo: [f64; 3],
    hi: [f64; 3],
    /// Triangles from here, so many; or two boxes from here, and none.
    at: u32,
    n: u32,
}

impl Tree {
    fn new(skin: &Skin) -> Tree {
        let all: Vec<[Vec3; 3]> = skin.tris.iter().map(|t| t.map(|v| skin.verts[v])).collect();
        let mid: Vec<[f64; 3]> = all.iter().map(|t| arr(t[0] + t[1] + t[2])).collect();
        let mut order: Vec<u32> = (0..all.len() as u32).collect();
        let empty = || Node {
            lo: [0.0; 3],
            hi: [0.0; 3],
            at: 0,
            n: 0,
        };
        let mut boxes = vec![empty()];
        let mut todo = vec![(0, 0, all.len())];
        while let Some((b, from, to)) = todo.pop() {
            let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
            for v in order[from..to].iter().flat_map(|t| all[*t as usize]) {
                for (k, x) in arr(v).into_iter().enumerate() {
                    // A flat box still has to be hit.
                    lo[k] = lo[k].min(x - 1e-6);
                    hi[k] = hi[k].max(x + 1e-6);
                }
            }
            let (mut at, mut n) = (from as u32, (to - from) as u32);
            if to - from > 4 {
                let k = (0..3)
                    .max_by(|a, b| (hi[*a] - lo[*a]).total_cmp(&(hi[*b] - lo[*b])))
                    .unwrap_or(0);
                let half = (from + to) / 2;
                order[from..to].select_nth_unstable_by(half - from, |a, b| {
                    mid[*a as usize][k].total_cmp(&mid[*b as usize][k])
                });
                (at, n) = (boxes.len() as u32, 0);
                todo.push((boxes.len(), from, half));
                todo.push((boxes.len() + 1, half, to));
                boxes.extend([empty(), empty()]);
            }
            boxes[b] = Node { lo, hi, at, n };
        }
        let tris = (order.iter())
            .map(|t| all[*t as usize])
            .map(|[a, b, c]| [a, b - a, c - a])
            .collect();
        Tree { boxes, order, tris }
    }

    /// The nearest triangle along a ray, and how far off it is.
    fn hit(&self, p: Vec3, d: Vec3, far: f64) -> Option<(f64, usize)> {
        let (o, inv) = (
            arr(p),
            arr(d).map(|x| 1.0 / if x == 0.0 { 1e-300 } else { x }),
        );
        let mut best = (far, None);
        let mut todo = vec![0usize];
        while let Some(i) = todo.pop() {
            let b = &self.boxes[i];
            let (mut near, mut end) = (0.0f64, best.0);
            for k in 0..3 {
                let (x, y) = ((b.lo[k] - o[k]) * inv[k], (b.hi[k] - o[k]) * inv[k]);
                near = near.max(x.min(y));
                end = end.min(x.max(y));
            }
            if near > end {
                continue;
            }
            if b.n == 0 && !self.tris.is_empty() {
                // The nearer half last, so that it is looked at first.
                let (l, r) = (b.at as usize, b.at as usize + 1);
                let away = |i: usize| {
                    let b = &self.boxes[i];
                    (0..3)
                        .map(|k| {
                            (b.lo[k] + b.hi[k] - 2.0 * o[k]) / inv[k].abs().max(1.0)
                                * inv[k].signum()
                        })
                        .sum::<f64>()
                };
                todo.extend(if away(l) < away(r) { [r, l] } else { [l, r] });
                continue;
            }
            for j in b.at as usize..(b.at + b.n) as usize {
                let [a, e, f] = self.tris[j];
                let q = cross(d, f);
                let det = dot(e, q);
                if det.abs() < 1e-14 {
                    continue;
                }
                let s = p - a;
                let u = dot(s, q) / det;
                let r = cross(s, e);
                let v = dot(d, r) / det;
                // A hair over the sides, so that no ray slips between two.
                if u < -1e-9 || v < -1e-9 || u + v > 1.0 + 1e-9 {
                    continue;
                }
                let t = dot(f, r) / det;
                if t >= 0.0 && t < best.0 {
                    best = (t, Some(self.order[j] as usize));
                }
            }
        }
        best.1.map(|t| (best.0, t))
    }
}
