//! What a person means by a "face" and an "edge" on a triangle mesh, and the
//! tools that work on one: press and pull, round, bevel, drill and slice.
//! The view and the tools share this, so what lights up is what gets cut.
use crate::mesh::{Mesh, facets};
use crate::script::{note, short};
use manifold_rust::linalg::{Mat3x4, Vec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::{Error, MeshGL64, OpType};
use std::collections::HashMap;
use std::f64::consts::PI;

#[path = "heal.rs"]
pub mod heal;
#[path = "reshape.rs"]
pub mod reshape;

const CREASE: f64 = 0.82; // cos 35°
/// How far a cutter stands clear of the surface it cuts.
const CLEAR: f64 = 0.01;

pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}
pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}
pub fn size(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}
pub fn unit(a: Vec3) -> Vec3 {
    a * (1.0 / size(a).max(1e-300))
}

/// A sharp edge between two triangles; `a` to `b` runs anticlockwise on `left`.
pub struct Edge {
    pub a: usize,
    pub b: usize,
    pub left: usize,
    pub right: usize,
    /// Edges that run on into each other smoothly share a number.
    pub chain: u32,
}

/// A solid's surface, sorted into faces and edges.
pub struct Skin {
    pub verts: Vec<Vec3>,
    pub tris: Vec<[usize; 3]>,
    /// Each triangle's direction, taken from its whole flat patch.
    pub normal: Vec<Vec3>,
    pub face: Vec<u32>,
    /// Whether each face is flat.
    pub flat: Vec<bool>,
    pub edges: Vec<Edge>,
    /// Faces that run into each other without an edge between them.
    blends: Vec<(u32, u32)>,
}

struct Groups(Vec<u32>);
impl Groups {
    fn new(n: usize) -> Self {
        Self((0..n as u32).collect())
    }
    fn find(&mut self, mut i: usize) -> usize {
        while self.0[i] as usize != i {
            self.0[i] = self.0[self.0[i] as usize];
            i = self.0[i] as usize;
        }
        i
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        self.0[a.max(b)] = a.min(b) as u32;
    }
    /// Numbers from 0 up, in the order the groups first appear.
    fn numbered(&mut self) -> (Vec<u32>, usize) {
        let mut names = vec![u32::MAX; self.0.len()];
        let mut n = 0;
        let out = (0..self.0.len())
            .map(|i| {
                let g = self.find(i);
                if names[g] == u32::MAX {
                    names[g] = n;
                    n += 1;
                }
                names[g]
            })
            .collect();
        (out, n as usize)
    }
}

impl Skin {
    pub fn of_mesh(m: &Mesh) -> Skin {
        Skin::new(
            m.verts
                .iter()
                .map(|v| Vec3::new(v[0].into(), v[1].into(), v[2].into()))
                .collect(),
            m.tris.iter().map(|t| t.map(|i| i as usize)).collect(),
        )
    }

    pub fn of(m: &Manifold) -> Skin {
        let (verts, tris) = crate::mesh::welded(m);
        Skin::new(verts, tris)
    }

    fn new(verts: Vec<Vec3>, tris: Vec<[usize; 3]>) -> Skin {
        let raw: Vec<Vec3> = tris
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| verts[i]);
                cross(b - a, c - a)
            })
            .collect();
        // A needle of a triangle points nowhere in particular; it goes with
        // the neighbour along its longest side.
        let longest: Vec<usize> = tris
            .iter()
            .map(|t| {
                let l = |k: usize| size(verts[t[k]] - verts[t[(k + 1) % 3]]);
                (0..3).max_by(|a, b| l(*a).total_cmp(&l(*b))).unwrap_or(0)
            })
            .collect();
        let needle: Vec<bool> = tris
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let k = longest[i];
                let l = size(verts[t[k]] - verts[t[(k + 1) % 3]]);
                size(raw[i]) < l * l * 1e-4 || size(raw[i]) < l * 2e-4
            })
            .collect();
        let mut open: HashMap<(usize, usize), usize> = HashMap::with_capacity(tris.len());
        let mut pairs = Vec::with_capacity(tris.len() * 3 / 2);
        for (i, t) in tris.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                match open.remove(&(b, a)) {
                    // Reported the way round the first of the two has it.
                    Some(o) => pairs.push((b, a, o, i)),
                    None => {
                        open.insert((a, b), i);
                    }
                }
            }
        }
        let dir: Vec<Vec3> = raw.iter().map(|n| unit(*n)).collect();
        let mut flat = Groups::new(tris.len());
        for &(a, b, l, r) in &pairs {
            let along = |i: usize| {
                let (t, k) = (tris[i], longest[i]);
                (t[k] == a && t[(k + 1) % 3] == b) || (t[k] == b && t[(k + 1) % 3] == a)
            };
            if (needle[l] && along(l))
                || (needle[r] && along(r))
                || (!needle[l] && !needle[r] && dot(dir[l], dir[r]) > 0.9999)
            {
                flat.join(l, r);
            }
        }
        let sums = |flat: &mut Groups| {
            let (patch, n) = flat.numbered();
            let mut sum = vec![Vec3::new(0.0, 0.0, 0.0); n];
            for (i, p) in patch.iter().enumerate() {
                sum[*p as usize] += raw[i];
            }
            (patch, n, sum)
        };
        let (patch, _, sum) = sums(&mut flat);
        // Two needles side by side can cut a flat face in two; as wholes the
        // halves show that they lie in one plane.
        for &(_, _, l, r) in &pairs {
            let (p, q) = (patch[l] as usize, patch[r] as usize);
            if p != q && dot(unit(sum[p]), unit(sum[q])) > 0.999_999 {
                flat.join(l, r);
            }
        }
        let (patch, n, sum) = sums(&mut flat);
        let area: Vec<f64> = sum.iter().map(|v| size(*v)).collect();
        let dir: Vec<Vec3> = sum.iter().map(|v| unit(*v)).collect();
        // Patches that only bend gently into their neighbours make up a curve,
        // unless one is much larger than what is around it: that one is a flat.
        let mut near: Vec<Vec<u32>> = vec![Vec::new(); n];
        for &(_, _, l, r) in &pairs {
            let (l, r) = (patch[l], patch[r]);
            if l != r && dot(dir[l as usize], dir[r as usize]) >= CREASE {
                near[l as usize].push(r);
                near[r as usize].push(l);
            }
        }
        let own: Vec<bool> = near
            .iter_mut()
            .enumerate()
            .map(|(p, l)| {
                l.sort_unstable();
                l.dedup();
                l.sort_by(|a, b| area[*a as usize].total_cmp(&area[*b as usize]));
                l.is_empty() || area[p] > 3.0 * area[l[l.len() / 2] as usize]
            })
            .collect();
        let mut faces = Groups::new(n);
        for (p, l) in near.iter().enumerate() {
            for q in l {
                if !own[p] && !own[*q as usize] {
                    faces.join(p, *q as usize);
                }
            }
        }
        let mut members = vec![0; n];
        for p in 0..n {
            members[faces.find(p)] += 1;
        }
        let (of, count) = faces.numbered();
        let mut is_flat = vec![true; count];
        for p in 0..n {
            is_flat[of[p] as usize] = members[faces.find(p)] == 1;
        }
        let normal: Vec<Vec3> = patch.iter().map(|p| dir[*p as usize]).collect();
        let mut edges: Vec<Edge> = pairs
            .into_iter()
            .filter(|(_, _, l, r)| dot(normal[*l], normal[*r]) < CREASE)
            .map(|(a, b, left, right)| Edge {
                a,
                b,
                left,
                right,
                chain: 0,
            })
            .collect();
        link(&verts, &normal, &mut edges);
        let mut blends: Vec<(u32, u32)> = near
            .iter()
            .enumerate()
            .flat_map(|(p, l)| l.iter().map(move |q| (p, *q as usize)))
            .map(|(p, q)| (of[p], of[q]))
            .filter(|(p, q)| p < q)
            .collect();
        blends.sort_unstable();
        blends.dedup();
        Skin {
            face: patch.iter().map(|p| of[*p as usize]).collect(),
            flat: is_flat,
            verts,
            tris,
            normal,
            edges,
            blends,
        }
    }

    /// The faces that have to move together: a curve takes along whatever it
    /// runs into smoothly, a flat goes alone.
    fn moving(&self, face: u32) -> Vec<bool> {
        let mut on = vec![false; self.flat.len()];
        on[face as usize] = true;
        let mut more = !self.flat[face as usize];
        while more {
            more = false;
            for (a, b) in &self.blends {
                let (a, b) = (*a as usize, *b as usize);
                if on[a] != on[b] {
                    (on[a], on[b]) = (true, true);
                    more = true;
                }
            }
        }
        on
    }

    /// The face nearest a point, looking the way it was seen when picked.
    pub fn face_at(&self, p: Vec3, n: Vec3) -> Result<u32, String> {
        let mut best = (f64::MAX, 0);
        for (i, t) in self.tris.iter().enumerate() {
            if dot(self.normal[i], n) < 0.7 {
                continue;
            }
            let d = to_triangle(p, t.map(|k| self.verts[k]));
            if d < best.0 {
                best = (d, i);
            }
        }
        if best.0 > self.reach() {
            return Err(self.missed("face", p, best.0));
        }
        self.told("face", p, best.0);
        Ok(self.face[best.1])
    }

    fn chain_at(&self, p: Vec3) -> Result<u32, String> {
        let far = |e: &Edge| to_line(p, self.verts[e.a], self.verts[e.b]);
        let best = self
            .edges
            .iter()
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .ok_or("this shape has no edges")?;
        if far(best) > self.reach() {
            return Err(self.missed("edge", p, far(best)));
        }
        self.told("edge", p, far(best));
        Ok(best.chain)
    }

    fn missed(&self, what: &str, p: Vec3, by: f64) -> String {
        let near = if by < 1e9 {
            format!("; the nearest is {} mm away", short(by))
        } else {
            String::new()
        };
        format!("there is no {what} at {}{near}", place(p))
    }
    /// Taking one that lies a good way off is worth a word.
    fn told(&self, what: &str, p: Vec3, by: f64) {
        if by > 0.5 + 0.1 * self.reach() {
            note(format!(
                "no {what} at {}, so the nearest was used, {} mm away",
                place(p),
                short(by)
            ));
        }
    }

    /// Sizes may have changed since something was picked, so look this far.
    fn reach(&self) -> f64 {
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for v in &self.verts {
            for (k, x) in [v.x, v.y, v.z].into_iter().enumerate() {
                lo[k] = lo[k].min(x);
                hi[k] = hi[k].max(x);
            }
        }
        1.0 + 0.12 * size(Vec3::new(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]))
    }

    /// Does an edge stand out, rather than run along an inside corner?
    pub fn convex(&self, e: &Edge) -> bool {
        let d = self.verts[e.b] - self.verts[e.a];
        dot(cross(self.normal[e.left], d), self.normal[e.right]) < 0.0
    }
}

/// Numbers the edges so that each smooth run shares one.
fn link(verts: &[Vec3], normal: &[Vec3], edges: &mut [Edge]) {
    let mut at: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, e) in edges.iter().enumerate() {
        at.entry(e.a).or_default().push(i);
        at.entry(e.b).or_default().push(i);
    }
    let out = |i: usize, v: usize| {
        let e = &edges[i];
        unit(if e.a == v {
            verts[e.b] - verts[e.a]
        } else {
            verts[e.a] - verts[e.b]
        })
    };
    let out_ward = |e: &Edge| {
        let d = verts[e.b] - verts[e.a];
        dot(cross(normal[e.left], d), normal[e.right]) < 0.0
    };
    let on = |i: usize, v: usize| -> Option<usize> {
        let d = out(i, v);
        at[&v]
            .iter()
            .filter(|j| **j != i && out_ward(&edges[**j]) == out_ward(&edges[i]))
            .map(|j| (*j, -dot(d, out(*j, v))))
            .filter(|(_, c)| *c > 0.86)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(j, _)| j)
    };
    let mut runs = Groups::new(edges.len());
    for (i, e) in edges.iter().enumerate() {
        for v in [e.a, e.b] {
            if let Some(j) = on(i, v)
                && on(j, v) == Some(i)
            {
                runs.join(i, j);
            }
        }
    }
    let (names, _) = runs.numbered();
    for (e, n) in edges.iter_mut().zip(names) {
        e.chain = n;
    }
}

fn to_line(p: Vec3, a: Vec3, b: Vec3) -> f64 {
    let d = b - a;
    let t = (dot(p - a, d) / dot(d, d).max(1e-300)).clamp(0.0, 1.0);
    size(p - (a + d * t))
}
fn to_triangle(p: Vec3, [a, b, c]: [Vec3; 3]) -> f64 {
    let n = cross(b - a, c - a);
    let inside = [(a, b), (b, c), (c, a)]
        .iter()
        .all(|(u, v)| dot(cross(*v - *u, p - *u), n) >= 0.0);
    if inside && size(n) > 1e-12 {
        dot(p - a, unit(n)).abs()
    } else {
        to_line(p, a, b).min(to_line(p, b, c)).min(to_line(p, c, a))
    }
}

fn made(verts: &[Vec3], tris: &[[usize; 3]]) -> Result<Manifold, String> {
    let m = Manifold::from_mesh_gl64(&MeshGL64 {
        num_prop: 3,
        vert_properties: verts.iter().flat_map(|p| [p.x, p.y, p.z]).collect(),
        tri_verts: tris.iter().flatten().map(|i| *i as u64).collect(),
        ..Default::default()
    });
    if m.status() == Error::NoError {
        Ok(m)
    } else {
        Err("that is too much for this shape; try a smaller size".into())
    }
}

/// The way each corner of a face goes when the face moves out by `d`: along
/// its own sides, and staying on the faces next to it.
fn drift(s: &Skin, face: u32, on: &[bool], d: f64) -> HashMap<usize, Vec3> {
    if s.flat[face as usize] {
        let mut to = HashMap::new();
        for (i, t) in s.tris.iter().enumerate() {
            if s.face[i] == face {
                t.iter().for_each(|v| {
                    to.insert(*v, s.normal[i] * d);
                });
            }
        }
        return to;
    }
    // Least squares over the planes that meet in each corner.
    let mut eq: HashMap<usize, Vec<(Vec3, f64)>> = HashMap::new();
    for (i, t) in s.tris.iter().enumerate() {
        if on[s.face[i] as usize] {
            for v in t {
                eq.entry(*v).or_default();
            }
        }
    }
    for (i, t) in s.tris.iter().enumerate() {
        for v in t {
            if let Some(l) = eq.get_mut(v)
                && !l.iter().any(|(n, _)| dot(*n, s.normal[i]) > 0.99999)
            {
                l.push((s.normal[i], if on[s.face[i] as usize] { d } else { 0.0 }));
            }
        }
    }
    eq.into_iter()
        .map(|(v, l)| {
            let mut m = [[0.0; 4]; 3];
            for (n, k) in l {
                let n = [n.x, n.y, n.z];
                for r in 0..3 {
                    for c in 0..3 {
                        m[r][c] += n[r] * n[c];
                    }
                    m[r][3] += n[r] * k;
                }
            }
            for r in 0..3 {
                m[r][r] += 1e-7;
            }
            for i in 0..3 {
                for r in 0..3 {
                    if r != i {
                        let k = m[r][i] / m[i][i];
                        for c in 0..4 {
                            m[r][c] -= k * m[i][c];
                        }
                    }
                }
            }
            let x = [0, 1, 2].map(|i| m[i][3] / m[i][i]);
            (v, Vec3::new(x[0], x[1], x[2]))
        })
        .collect()
}

/// The slab between some faces and where they go.
fn slab(s: &Skin, on: &[bool], go: &HashMap<usize, Vec3>, d: f64) -> Result<Manifold, String> {
    let mut index: HashMap<usize, usize> = HashMap::new();
    let (mut from, mut to) = (Vec::new(), Vec::new());
    let mut tris = Vec::new();
    let (mut area, mut over) = (0.0, 0.0);
    let mut rim: HashMap<(usize, usize), ()> = HashMap::new();
    for (i, t) in s.tris.iter().enumerate() {
        if !on[s.face[i] as usize] {
            continue;
        }
        let k = t.map(|v| {
            *index.entry(v).or_insert_with(|| {
                from.push(s.verts[v]);
                to.push(s.verts[v] + go[&v]);
                from.len() - 1
            })
        });
        let flips = |q: &[Vec3]| dot(cross(q[k[1]] - q[k[0]], q[k[2]] - q[k[0]]), s.normal[i]);
        let was = flips(&from).max(0.0);
        area += was;
        if flips(&to) < 0.0 {
            over += was;
        }
        tris.push(k);
        for j in 0..3 {
            let (a, b) = (k[j], k[(j + 1) % 3]);
            if rim.remove(&(b, a)).is_none() {
                rim.insert((a, b), ());
            }
        }
    }
    // A sliver turned over does no harm; a real part of the face does.
    if over > area * 0.02 {
        return Err("that face has nowhere left to go; use a smaller distance".into());
    }
    let n = from.len();
    let mut all: Vec<[usize; 3]> = Vec::new();
    for [a, b, c] in &tris {
        all.push([a + n, b + n, c + n]);
        all.push([*c, *b, *a]);
    }
    let mut rim: Vec<_> = rim.into_keys().collect();
    rim.sort_unstable();
    for (a, b) in rim {
        all.push([a, b, b + n]);
        all.push([a, b + n, a + n]);
    }
    if d < 0.0 {
        all.iter_mut().for_each(|t| t.swap(0, 1));
    }
    from.append(&mut to);
    made(&from, &all)
}

/// Pull a face out by `d`, or press it in when `d` is below zero.
pub fn push_face(m: &Manifold, p: Vec3, n: Vec3, d: f64) -> Result<Manifold, String> {
    pushed(m, p, n, d).map_err(|e| {
        if e.starts_with("there is no") {
            return e;
        }
        let sign = d.signum();
        instead(m, e, d.abs(), sign, |v| pushed(m, p, n, v * sign).is_ok())
    })
}
/// An error with a value that would do, when the shape is small enough to look for one.
fn instead(m: &Manifold, e: String, failed: f64, sign: f64, works: impl Fn(f64) -> bool) -> String {
    let most = if m.num_tri() > 6000 {
        None
    } else {
        heal::most(failed, works)
    };
    match most {
        Some(v) => format!("{e}. {} mm works", short(v * sign)),
        None => e,
    }
}
fn pushed(m: &Manifold, p: Vec3, n: Vec3, d: f64) -> Result<Manifold, String> {
    if d == 0.0 {
        return Ok(m.clone());
    }
    let s = Skin::of(m);
    let face = s.face_at(p, unit(n))?;
    let on = s.moving(face);
    let go = drift(&s, face, &on, d);
    let slab = slab(&s, &on, &go, d)?;
    let op = if d > 0.0 {
        OpType::Add
    } else {
        OpType::Subtract
    };
    let out = m.boolean(&slab, op);
    if out.is_empty() {
        return Err("that would press the whole shape away".into());
    }
    Ok(out)
}

/// One step along an edge: where it starts, and the two faces beside it.
struct Step {
    from: usize,
    to: usize,
    dir: Vec3,
    /// Out of the left and the right face.
    out: [Vec3; 2],
    /// Along those faces, away from the edge.
    along: [Vec3; 2],
    faces: [u32; 2],
    /// Half the angle between the faces.
    half: f64,
}

/// Round (`round`) or bevel the edges that pass these points.
pub fn soften(m: &Manifold, points: &[Vec3], r: f64, round: bool) -> Result<Manifold, String> {
    softened(m, points, r, round).map_err(|e| {
        if e.starts_with("there is no") || e.starts_with("choose") || e.starts_with("this shape") {
            return e;
        }
        instead(m, e, r, 1.0, |v| softened(m, points, v, round).is_ok())
    })
}
fn softened(m: &Manifold, points: &[Vec3], r: f64, round: bool) -> Result<Manifold, String> {
    let s = Skin::of(m);
    let mut picked: Vec<u32> = Vec::new();
    for p in points {
        let c = s.chain_at(*p)?;
        if !picked.contains(&c) {
            picked.push(c);
        }
    }
    if picked.is_empty() {
        return Err("choose at least one edge".into());
    }
    let mut cut = Vec::new();
    let mut fill = Vec::new();
    for convex in [true, false] {
        let steps: Vec<Step> = s
            .edges
            .iter()
            .filter(|e| picked.contains(&e.chain) && s.convex(e) == convex)
            .map(|e| step(&s, e))
            .collect();
        let steps = aligned(steps);
        for run in runs(&steps) {
            let tube = tube(&s, &steps, &run, r, round, convex)?;
            if convex { &mut cut } else { &mut fill }.push(tube);
        }
        if convex && round {
            cut.extend(corners(&s, &steps, r)?);
        }
    }
    let mut out = m.clone();
    if !fill.is_empty() {
        out = out.boolean(&Manifold::batch_boolean(&fill, OpType::Add), OpType::Add);
    }
    if !cut.is_empty() {
        out = out.boolean(
            &Manifold::batch_boolean(&cut, OpType::Add),
            OpType::Subtract,
        );
    }
    if out.status() != Error::NoError || out.is_empty() {
        return Err("that is too large for this shape; try a smaller size".into());
    }
    Ok(out)
}

fn step(s: &Skin, e: &Edge) -> Step {
    let dir = unit(s.verts[e.b] - s.verts[e.a]);
    let out = [s.normal[e.left], s.normal[e.right]];
    let along = [unit(cross(out[0], dir)), unit(cross(dir, out[1]))];
    Step {
        from: e.a,
        to: e.b,
        dir,
        out,
        along,
        faces: [s.face[e.left], s.face[e.right]],
        half: dot(along[0], along[1]).clamp(-1.0, 1.0).acos() / 2.0,
    }
}

/// Turns steps that meet the same way round, one's end at the next one's start.
/// Otherwise a run breaks between them, and at an inside bend that leaves a
/// thin spike standing.
fn aligned(mut steps: Vec<Step>) -> Vec<Step> {
    let mut at: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, s) in steps.iter().enumerate() {
        at.entry(s.from).or_default().push(i);
        at.entry(s.to).or_default().push(i);
    }
    let mut seen = vec![false; steps.len()];
    for i in 0..steps.len() {
        if seen[i] {
            continue;
        }
        seen[i] = true;
        let mut todo = vec![i];
        while let Some(i) = todo.pop() {
            for v in [steps[i].from, steps[i].to] {
                let here = &at[&v];
                for &j in here {
                    let straight = dot(steps[i].dir, steps[j].dir).abs() > 0.86;
                    if seen[j] || !(here.len() == 2 || straight) {
                        continue;
                    }
                    seen[j] = true;
                    if (steps[i].to == v) == (steps[j].to == v) {
                        let s = &mut steps[j];
                        std::mem::swap(&mut s.from, &mut s.to);
                        s.dir *= -1.0;
                        s.out.swap(0, 1);
                        s.along.swap(0, 1);
                        s.faces.swap(0, 1);
                    }
                    todo.push(j);
                }
            }
        }
    }
    steps
}

/// Orders the picked steps into runs: through a corner when just two of them
/// meet there and one side stays on the same face.
fn runs(steps: &[Step]) -> Vec<Vec<usize>> {
    let mut starts: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut ends: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, s) in steps.iter().enumerate() {
        starts.entry(s.from).or_default().push(i);
        ends.entry(s.to).or_default().push(i);
    }
    let none = Vec::new();
    // Which step goes on from this one's end, if any.
    let next: Vec<Option<usize>> = steps
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let (come, go) = (
                ends.get(&a.to).unwrap_or(&none),
                starts.get(&a.to).unwrap_or(&none),
            );
            let fits = |j: usize| {
                let b = &steps[j];
                let turn = dot(a.dir, b.dir);
                let same = (0..2).any(|k| a.faces[k] == b.faces[k]);
                i != j && (a.half - b.half).abs() < 0.12 && (turn > 0.86 || (same && turn > -0.9))
            };
            if come.len() == 1 && go.len() == 1 {
                return go.iter().copied().find(|j| fits(*j));
            }
            // Several meet here: only a smooth run goes on.
            go.iter()
                .copied()
                .filter(|j| fits(*j) && dot(a.dir, steps[*j].dir) > 0.86)
                .max_by(|x, y| dot(a.dir, steps[*x].dir).total_cmp(&dot(a.dir, steps[*y].dir)))
        })
        .collect();
    let mut has_prev = vec![false; steps.len()];
    let mut link = vec![None; steps.len()];
    for (i, n) in next.iter().enumerate() {
        if let Some(j) = n
            && !has_prev[*j]
        {
            has_prev[*j] = true;
            link[i] = Some(*j);
        }
    }
    let mut seen = vec![false; steps.len()];
    let mut out = Vec::new();
    let open = (0..steps.len()).filter(|i| !has_prev[*i]);
    for i in open.chain(0..steps.len()) {
        if seen[i] {
            continue;
        }
        let mut run = vec![i];
        seen[i] = true;
        while let Some(j) = link[run[run.len() - 1]] {
            if seen[j] {
                break;
            }
            seen[j] = true;
            run.push(j);
        }
        out.push(run);
    }
    out
}

/// The outline taken away (or filled in) at a step, around the edge: first
/// the corner itself, then across from the left face to the right one.
fn profile(st: &Step, r: f64, round: bool, convex: bool) -> Vec<Vec3> {
    let c = if convex { CLEAR } else { -CLEAR };
    let l = if round { r / st.half.tan() } else { r };
    let (pl, pr) = (st.along[0] * l, st.along[1] * l);
    let mut ring = vec![(st.out[0] + st.out[1]) * (c / (1.0 + dot(st.out[0], st.out[1])))];
    ring.push(pl + st.out[0] * c);
    ring.push(pl);
    if round {
        let mid = unit(st.along[0] + st.along[1]) * (r / st.half.sin());
        let (a, b) = (unit(pl - mid), unit(pr - mid));
        let sweep = dot(a, b).clamp(-1.0, 1.0).acos();
        let n = ((f64::from(facets(r)) * sweep / (2.0 * PI)).ceil() as usize).max(3);
        for k in 1..n {
            let t = k as f64 / n as f64;
            let q = a * ((1.0 - t) * sweep).sin() + b * (t * sweep).sin();
            ring.push(mid + q * (r / sweep.sin()));
        }
    }
    ring.push(pr);
    ring.push(pr + st.out[1] * c);
    ring
}

fn tube(
    s: &Skin,
    steps: &[Step],
    run: &[usize],
    r: f64,
    round: bool,
    convex: bool,
) -> Result<Manifold, String> {
    let too_big = || {
        Err(format!(
            "{} is too large for that edge; try a smaller size",
            crate::script::short(r)
        ))
    };
    let first = &steps[run[0]];
    let last = &steps[run[run.len() - 1]];
    let closed = first.from == last.to && run.len() > 2;
    // The same number of points everywhere, so the rings can be skinned.
    let shapes: Vec<Vec<Vec3>> = run
        .iter()
        .map(|i| profile(&steps[*i], r, round, convex))
        .collect();
    let n = shapes.iter().map(Vec::len).min().unwrap_or(0);
    let shapes: Vec<Vec<Vec3>> = if shapes.iter().any(|x| x.len() != n) {
        // Angles differ a little along the run: use the first one's count.
        run.iter()
            .map(|i| {
                let p = profile(&steps[*i], r, round, convex);
                resample(&p, n)
            })
            .collect()
    } else {
        shapes
    };
    for (i, sh) in run.iter().zip(&shapes) {
        // Where the new surface meets each face there has to be a face.
        let st = &steps[*i];
        let mid = (s.verts[st.from] + s.verts[st.to]) * 0.5;
        for (side, q) in [(0, sh[2]), (1, sh[n - 2])] {
            let q = mid + q;
            let on = s
                .tris
                .iter()
                .enumerate()
                .filter(|(t, _)| s.face[*t] == st.faces[side])
                .any(|(_, t)| to_triangle(q, t.map(|k| s.verts[k])) < 0.03 + r * 0.12);
            if !on {
                return too_big();
            }
        }
    }
    let slide = |q: Vec3, d: Vec3, plane: Vec3| q - d * (dot(q, plane) / dot(d, plane));
    let corner = |a: usize, b: usize| -> Vec<Vec3> {
        let (da, db) = (steps[run[a]].dir, steps[run[b]].dir);
        let plane = unit(da + db);
        (0..n)
            .map(|k| (slide(shapes[a][k], da, plane) + slide(shapes[b][k], db, plane)) * 0.5)
            .collect()
    };
    // An open end stops on the face it runs into.
    let end = |a: usize, v: usize, d: Vec3| -> Vec<Vec3> {
        let st = &steps[run[a]];
        let stop = s
            .tris
            .iter()
            .enumerate()
            .filter(|(i, t)| t.contains(&v) && !st.faces.contains(&s.face[*i]))
            .map(|(i, _)| s.normal[i])
            .filter(|n| dot(*n, d).abs() > 0.25)
            .max_by(|a, b| dot(*a, d).abs().total_cmp(&dot(*b, d).abs()));
        // Clear of the end when there is nothing beyond it.
        let over = match stop {
            Some(n) if convex && dot(n, d) > 0.0 => CLEAR,
            _ => 0.0,
        };
        shapes[a]
            .iter()
            .map(|q| slide(*q, d, stop.unwrap_or(d)) + d * over)
            .collect()
    };
    let mut rings: Vec<(Vec3, Vec<Vec3>)> = Vec::new();
    let at = |v: usize| s.verts[v];
    rings.push((
        at(first.from),
        if closed {
            corner(run.len() - 1, 0)
        } else {
            end(0, first.from, first.dir * -1.0)
        },
    ));
    for i in 1..run.len() {
        rings.push((at(steps[run[i]].from), corner(i - 1, i)));
    }
    if !closed {
        rings.push((at(last.to), end(run.len() - 1, last.to, last.dir)));
    }
    let count = rings.len();
    let verts: Vec<Vec3> = rings
        .iter()
        .flat_map(|(v, q)| q.iter().map(|q| *v + *q))
        .collect();
    for i in 0..run.len() {
        let j = (i + 1) % count;
        if (0..n).any(|k| dot(verts[j * n + k] - verts[i * n + k], steps[run[i]].dir) <= 0.0) {
            return too_big();
        }
    }
    let mut tris = Vec::new();
    for i in 0..run.len() {
        let j = (i + 1) % count;
        for k in 0..n {
            let l = (k + 1) % n;
            let (a, b, c, d) = (i * n + k, i * n + l, j * n + k, j * n + l);
            tris.push([a, b, d]);
            tris.push([a, d, c]);
        }
    }
    if !closed {
        let e = (count - 1) * n;
        for k in 1..n - 1 {
            tris.push([0, k + 1, k]);
            tris.push([e, e + k, e + k + 1]);
        }
    }
    // Inside out or not depends on the way the run goes.
    let inside: f64 = tris
        .iter()
        .map(|t| dot(verts[t[0]], cross(verts[t[1]], verts[t[2]])))
        .sum();
    if inside < 0.0 {
        tris.iter_mut().for_each(|t| t.swap(0, 1));
    }
    made(&verts, &tris)
}
fn resample(p: &[Vec3], n: usize) -> Vec<Vec3> {
    // The first three and last two points have a meaning; the arc between them
    // can take any number.
    let arc = &p[2..p.len() - 1];
    let want = n - 3;
    let mut out = p[..2].to_vec();
    for k in 0..want {
        let t = k as f64 * (arc.len() - 1) as f64 / (want - 1) as f64;
        let i = (t as usize).min(arc.len() - 2);
        out.push(arc[i] + (arc[i + 1] - arc[i]) * (t - i as f64));
    }
    out.push(p[p.len() - 1]);
    out
}

/// Where three rounded edges meet, a ball rounds the corner as well.
fn corners(s: &Skin, steps: &[Step], r: f64) -> Result<Vec<Manifold>, String> {
    let mut at: HashMap<usize, Vec<(Vec3, &Step)>> = HashMap::new();
    for st in steps {
        at.entry(st.from).or_default().push((st.dir, st));
        at.entry(st.to).or_default().push((st.dir * -1.0, st));
    }
    let mut out = Vec::new();
    let mut list: Vec<_> = at.into_iter().filter(|(_, l)| l.len() == 3).collect();
    list.sort_by_key(|(v, _)| *v);
    for (v, l) in list {
        let mut faces: Vec<Vec3> = Vec::new();
        for (_, st) in &l {
            for n in st.out {
                if !faces.iter().any(|f| dot(*f, n) > 0.999) {
                    faces.push(n);
                }
            }
        }
        let [a, b, c] = faces[..] else { continue };
        let det = dot(a, cross(b, c));
        if det.abs() < 0.15 {
            continue;
        }
        // The ball touches all three faces.
        let mid = s.verts[v] - (cross(b, c) + cross(c, a) + cross(a, b)) * (r / det);
        let far = 1.0 + 2.0 * CLEAR / size(s.verts[v] - mid);
        let mut hull = vec![mid, mid + (s.verts[v] - mid) * far];
        hull.extend(faces.iter().map(|n| mid + *n * (r + CLEAR)));
        for (d, st) in &l {
            let on = s.verts[v] + *d * dot(mid - s.verts[v], *d);
            let lift = (st.out[0] + st.out[1]) * (CLEAR / (1.0 + dot(st.out[0], st.out[1])));
            hull.push(on + lift);
        }
        let ball = Manifold::sphere(r, facets(r)).translate(mid);
        out.push(Manifold::hull(&hull).boolean(&ball, OpType::Subtract));
    }
    Ok(out)
}

fn place(p: Vec3) -> String {
    format!("[{}, {}, {}]", short(p.x), short(p.y), short(p.z))
}
/// Is there a face to work on here, looking that way?
pub fn on_face(m: &Manifold, p: Vec3, n: Vec3) -> Result<(), String> {
    Skin::of(m).face_at(p, unit(n)).map(|_| ())
}
/// Where a direction points once its shape stands on a face looking to `n`.
pub fn stand_way(n: Vec3, v: Vec3) -> Vec3 {
    let z = unit(n);
    let x = if z.z.abs() > 0.999 {
        Vec3::new(1.0, 0.0, 0.0)
    } else {
        unit(cross(Vec3::new(0.0, 0.0, 1.0), z))
    };
    x * v.x + cross(z, x) * v.y + z * v.z
}
/// Stands a shape made around the z axis on a face: z points out of it.
pub fn stand(m: &Manifold, p: Vec3, n: Vec3) -> Manifold {
    let [x, y, z] = [(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)]
        .map(|(a, b, c)| stand_way(n, Vec3::new(a, b, c)));
    m.transform(&Mat3x4 { x, y, z, w: p })
}

/// What a drill takes out: a hole, with a wider or a sloped mouth if asked.
/// A depth of 0 goes right through.
pub struct Drill {
    pub d: f64,
    pub depth: f64,
    pub bore: Option<(f64, f64)>,
    pub sink: Option<f64>,
}
pub fn drill(m: &Manifold, p: Vec3, n: Vec3, k: &Drill) -> Result<Manifold, String> {
    drilled(m, p, n, k).map(|d| d.0)
}
/// Also tells how far above the face the drill started.
pub fn drilled(m: &Manifold, p: Vec3, n: Vec3, k: &Drill) -> Result<(Manifold, f64), String> {
    let s = Skin::of(m);
    let face = s.face_at(p, unit(n))?;
    let wide = k.bore.map_or(k.d, |b| b.0).max(k.sink.unwrap_or(k.d));
    // Drilled into a curve, the mouth has to clear the bulge around it.
    let up = if s.flat[face as usize] {
        CLEAR
    } else {
        wide / 2.0
    };
    let b = m.bounding_box();
    let deep = if k.depth > 0.0 {
        k.depth
    } else {
        size(b.max - b.min) + size(p - (b.min + b.max) * 0.5) + 1.0
    };
    let rod = |r: f64, h: f64| {
        Manifold::cylinder(h + up, r, r, facets(r)).translate(Vec3::new(0.0, 0.0, -h))
    };
    let mut bit = rod(k.d / 2.0, deep);
    if let Some((w, h)) = k.bore {
        bit = bit.boolean(&rod(w / 2.0, h), OpType::Add);
    }
    if let Some(w) = k.sink {
        // 90 degrees across, as most screw heads are.
        let h = (w - k.d) / 2.0;
        let cone = Manifold::cylinder(h, k.d / 2.0, w / 2.0, facets(w / 2.0));
        bit = bit
            .boolean(&cone.translate(Vec3::new(0.0, 0.0, -h)), OpType::Add)
            .boolean(&rod(w / 2.0, 0.0), OpType::Add);
    }
    let out = m.boolean(&stand(&bit, p, n), OpType::Subtract);
    if out.is_empty() {
        return Err("that hole takes the whole shape away".into());
    }
    if m.volume() - out.volume() < 1e-3 {
        note(format!("the hole at {} takes nothing away", place(p)));
    }
    Ok((out, up))
}
