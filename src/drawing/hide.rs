//! Which stretches of an edge are hidden: every triangle that faces the viewer
//! is held against the edge exactly, found through a tree of boxes.
use super::P3;
use super::fit::{Kind, P2, Piece, segment, segment_loop};
use super::vec::{add, dot, mul, sub, unit};
use crate::faces::Skin;
use crate::mesh::Mesh;
use rayon::prelude::*;

#[derive(Clone, Copy)]
pub struct Edge {
    pub a: u32,
    pub b: u32,
    pub l: u32,
    pub r: u32,
}

/// A run of edges end to end, already read as lines and arcs.
pub struct Chain {
    pub verts: Vec<u32>,
    /// The two triangles beside each edge of it.
    pub sides: Vec<[u32; 2]>,
    pub pieces: Vec<Piece>,
    pub closed: bool,
}

/// One part, ready to be looked at from any side.
pub struct Body {
    pub part: usize,
    pub verts: Vec<P3>,
    pub tris: Vec<[u32; 3]>,
    pub normal: Vec<P3>,
    pub sharp: Vec<Chain>,
    pub smooth: Vec<Chain>,
    /// Triangles of curves, with the direction the true curve has at each
    /// corner: where it turns away from the viewer is an outline.
    curved: Vec<(u32, [P3; 3])>,
    /// Where each triangle is in that list, if it is.
    bent: Vec<u32>,
}

/// Where curves turn away from the viewer.
pub struct Outline {
    /// As seen, and the same held a little clear of the facets.
    pub at: Vec<P3>,
    pub clear: Vec<P3>,
    pub closed: bool,
}

const BEND: f64 = 0.82; // cos 35°

/// Edges end to end, turning where two meet; forks and corners end a run.
pub fn chains(
    edges: &[Edge],
    at: &(dyn Fn(u32) -> P3 + Sync),
    bend: f64,
) -> Vec<(Vec<u32>, Vec<[u32; 2]>, bool)> {
    let mut ends: Vec<(u32, u32)> = edges
        .iter()
        .enumerate()
        .flat_map(|(i, e)| [(e.a, i as u32), (e.b, i as u32)])
        .collect();
    ends.par_sort_unstable();
    let around = |v: u32| {
        let s = ends.partition_point(|x| x.0 < v);
        let n = ends[s..].iter().take(3).take_while(|x| x.0 == v).count();
        &ends[s..s + n]
    };
    let mut used = vec![false; edges.len()];
    // The edge that carries on past `v`, if the way is clear.
    let next = |from: u32, v: u32, i: u32| -> Option<(u32, u32)> {
        let l = around(v);
        if l.len() != 2 {
            return None;
        }
        let j = if l[0].1 == i { l[1].1 } else { l[0].1 };
        let e = edges[j as usize];
        let to = if e.a == v { e.b } else { e.a };
        let (p, q) = (sub(at(v), at(from)), sub(at(to), at(v)));
        let k = (dot(p, p) * dot(q, q)).sqrt();
        (j != i && dot(p, q) >= bend * k).then_some((j, to))
    };
    let mut out = Vec::new();
    for i in 0..edges.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let e = edges[i];
        let (mut v, mut s) = (vec![e.a, e.b], vec![[e.l, e.r]]);
        for _ in 0..2 {
            let mut last = i as u32;
            loop {
                let n = v.len();
                let Some((j, to)) = next(v[n - 2], v[n - 1], last) else {
                    break;
                };
                if used[j as usize] {
                    break;
                }
                used[j as usize] = true;
                let f = edges[j as usize];
                v.push(to);
                s.push([f.l, f.r]);
                last = j;
            }
            if v[0] == v[v.len() - 1] {
                break;
            }
            // Then on from the other end of the first edge.
            v.reverse();
            s.reverse();
        }
        let closed = v.len() > 3 && v[0] == v[v.len() - 1];
        out.push((v, s, closed));
    }
    out
}

impl Body {
    pub fn new(part: usize, m: &Mesh, size: f64) -> Body {
        let skin = Skin::of_mesh(m);
        let verts: Vec<P3> = m.verts.iter().map(|v| v.map(f64::from)).collect();
        let normal: Vec<P3> = skin.normal.iter().map(|n| [n.x, n.y, n.z]).collect();
        // Every pair of neighbours, by the edge they share.
        let mut half: Vec<(u32, u32, u32)> = m
            .tris
            .par_iter()
            .enumerate()
            .flat_map_iter(|(i, t)| {
                (0..3).map(move |k| {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    (a.min(b), a.max(b), i as u32)
                })
            })
            .collect();
        half.par_sort_unstable();
        // How sharply each curve turns from facet to facet.
        let turn = |l: u32, r: u32| {
            dot(normal[l as usize], normal[r as usize])
                .clamp(-1.0, 1.0)
                .acos()
        };
        let pairs: Vec<Edge> = half
            .windows(2)
            .filter(|w| w[0].0 == w[1].0 && w[0].1 == w[1].1)
            .map(|w| Edge {
                a: w[0].0,
                b: w[0].1,
                l: w[0].2,
                r: w[1].2,
            })
            .collect();
        let mut step = vec![0.0f64; skin.flat.len()];
        for e in &pairs {
            let (f, g) = (skin.face[e.l as usize], skin.face[e.r as usize]);
            if f == g {
                step[f as usize] = step[f as usize].max(turn(e.l, e.r));
            }
        }
        let (mut sharp, mut smooth, mut rest) = (Vec::new(), Vec::new(), Vec::new());
        for e in pairs.iter().copied() {
            let (f, g) = (skin.face[e.l as usize], skin.face[e.r as usize]);
            let a = turn(e.l, e.r);
            if a < 1e-4 {
                continue;
            }
            if a.cos() < BEND {
                sharp.push(e);
            } else if f == g {
                rest.push(e);
            } else {
                // A flat meets a curve at no more than one of its facets' turns.
                let most = step[f as usize].max(step[g as usize]);
                if a <= most * 1.05 + 1e-3 {
                    smooth.push(e);
                } else {
                    sharp.push(e);
                }
            }
        }
        // Corners of neighbouring triangles with no edge between them lean the
        // same way: as the flat they lie on, or between the facets.
        let mut same: Vec<u32> = (0..3 * m.tris.len() as u32).collect();
        fn root(s: &mut [u32], mut i: u32) -> u32 {
            while s[i as usize] != i {
                s[i as usize] = s[s[i as usize] as usize];
                i = s[i as usize];
            }
            i
        }
        let corner = |t: u32, v: u32| {
            3 * t + m.tris[t as usize].iter().position(|x| *x == v).unwrap_or(0) as u32
        };
        let mut bent = vec![false; m.tris.len()];
        for e in rest.iter().chain(&smooth) {
            bent[e.l as usize] = true;
            bent[e.r as usize] = true;
        }
        let hard: std::collections::HashSet<(u32, u32)> =
            sharp.iter().map(|e| (e.a, e.b)).collect();
        for e in &pairs {
            if !hard.contains(&(e.a, e.b)) {
                for v in [e.a, e.b] {
                    let (x, y) = (
                        root(&mut same, corner(e.l, v)),
                        root(&mut same, corner(e.r, v)),
                    );
                    same[x as usize] = y;
                }
            }
        }
        let mut lean = vec![([0.0; 3], [0.0; 3]); same.len()];
        for (i, t) in m.tris.iter().enumerate() {
            let flat = skin.flat[skin.face[i] as usize];
            for k in 0..3 {
                let at = |j: usize| verts[t[(k + j) % 3] as usize];
                let (a, b) = (unit(sub(at(1), at(0))), unit(sub(at(2), at(0))));
                let by = mul(normal[i], dot(a, b).clamp(-1.0, 1.0).acos());
                let to = &mut lean[root(&mut same, (3 * i + k) as u32) as usize];
                let to = if flat { &mut to.0 } else { &mut to.1 };
                *to = add(*to, by);
            }
        }
        let curved: Vec<(u32, [P3; 3])> = (0..m.tris.len())
            .filter(|i| bent[*i])
            .map(|i| {
                let l = [0, 1, 2].map(|k| {
                    let (flat, round) = lean[root(&mut same, (3 * i + k) as u32) as usize];
                    unit(if dot(flat, flat) > 1e-12 { flat } else { round })
                });
                (i as u32, l)
            })
            .collect();
        let mut place = vec![u32::MAX; m.tris.len()];
        for (i, (t, _)) in curved.iter().enumerate() {
            place[*t as usize] = i as u32;
        }
        // Outlines are kept to a thousandth, so the points of an arc lie that far off it.
        let tol = (size * 3e-6).max(1.3e-3);
        let run = |l: &[Edge]| -> Vec<Chain> {
            chains(l, &|v| verts[v as usize], BEND)
                .into_iter()
                .map(|(mut v, mut s, closed)| {
                    let mut p: Vec<P3> = v.iter().map(|i| verts[*i as usize]).collect();
                    let pieces = if closed {
                        let (l, by) = segment_loop(&mut p, tol, 0.03);
                        v.pop();
                        v.rotate_left(by);
                        v.push(v[0]);
                        s.rotate_left(by);
                        l
                    } else {
                        segment(&p, tol, 0.03)
                    };
                    Chain {
                        verts: v,
                        sides: s,
                        pieces,
                        closed,
                    }
                })
                .collect()
        };
        let (sharp, smooth) = (run(&sharp), run(&smooth));
        Body {
            part,
            verts,
            tris: m.tris.clone(),
            normal,
            sharp,
            smooth,
            curved,
            bent: place,
        }
    }

    /// The stretch of an edge along which the triangle beside it faces the
    /// viewer. On a curve that ends where the outline crosses, not at a facet.
    pub fn facing(&self, t: u32, a: u32, b: u32, eye: &Eye) -> Option<(f64, f64)> {
        let whole = || (dot(self.normal[t as usize], eye.to) > 1e-4).then_some((0.0, 1.0));
        let Some((_, lean)) = self.curved.get(self.bent[t as usize] as usize) else {
            return whole();
        };
        let v = self.tris[t as usize];
        let at = |x: u32| (0..3).find(|k| v[*k] == x).map(|k| dot(lean[k], eye.to));
        let (Some(x), Some(y)) = (at(a), at(b)) else {
            return whole();
        };
        match (x > 1e-6, y > 1e-6) {
            (true, true) => Some((0.0, 1.0)),
            (false, false) => None,
            (true, false) => Some((0.0, (x / (x - y)).min(1.0))),
            (false, true) => Some(((x / (x - y)).max(0.0), 1.0)),
        }
    }

    /// The outlines of its curves, as seen.
    pub fn outlines(&self, eye: &Eye, size: f64) -> Vec<Outline> {
        type End = ((u32, u32), P3, P3, f64);
        let cuts: Vec<(End, End)> = self
            .curved
            .par_iter()
            .filter_map(|(t, lean)| {
                let s = lean.map(|n| {
                    let x = dot(n, eye.to);
                    if x.abs() < 1e-6 { 0.0 } else { x }
                });
                let away = s.iter().filter(|x| **x < 0.0).count();
                let v = self.tris[*t as usize];
                // A curve that starts at a flat seen from its edge.
                if away == 0 && s.iter().filter(|x| **x == 0.0).count() == 2 {
                    let mut on = (0..3).filter(|k| s[*k] == 0.0).map(|k| {
                        let i = v[k];
                        ((i, i), self.verts[i as usize], lean[k], 0.0)
                    });
                    let (a, b) = (on.next()?, on.next()?);
                    let d = eye.flat(sub(a.1, b.1));
                    return (d[0].hypot(d[1]) > 1e-7).then_some((a, b));
                }
                if away == 0 || away == 3 {
                    return None;
                }
                let mut ends = (0..3).filter_map(|k| {
                    let j = (k + 1) % 3;
                    if (s[k] < 0.0) == (s[j] < 0.0) {
                        return None;
                    }
                    // The same way round for both triangles beside the edge.
                    let (k, j) = if v[k] < v[j] { (k, j) } else { (j, k) };
                    let f = s[k] / (s[k] - s[j]);
                    let name = match (s[k] == 0.0, s[j] == 0.0) {
                        (true, _) => (v[k], v[k]),
                        (_, true) => (v[j], v[j]),
                        _ => (v[k], v[j]),
                    };
                    let (a, b) = (self.verts[v[k] as usize], self.verts[v[j] as usize]);
                    let n = unit(add(mul(lean[k], 1.0 - f), mul(lean[j], f)));
                    // How far the true curve stands off the facet's edge.
                    let stand = dot(sub(b, a), sub(lean[j], lean[k])) / 2.0;
                    let p = add(
                        add(mul(a, 1.0 - f), mul(b, f)),
                        mul(n, stand * f * (1.0 - f)),
                    );
                    Some((name, p, n, stand.abs()))
                });
                let (a, b) = (ends.next()?, ends.next()?);
                // What points at the viewer shows as nothing.
                let d = eye.flat(sub(a.1, b.1));
                (a.0 != b.0 && d[0].hypot(d[1]) > 1e-7).then_some((a, b))
            })
            .collect();
        let mut ids: std::collections::HashMap<(u32, u32), u32> = Default::default();
        let mut points: Vec<(P3, P3, f64)> = Vec::new();
        let mut id = |e: &End| {
            let i = *ids.entry(e.0).or_insert_with(|| {
                points.push((e.1, e.2, e.3));
                points.len() as u32 - 1
            });
            let p = &mut points[i as usize];
            p.2 = p.2.max(e.3);
            i
        };
        let mut pairs: Vec<(u32, u32)> = cuts
            .iter()
            .map(|(a, b)| (id(a), id(b)))
            .map(|(a, b)| (a.min(b), a.max(b)))
            .collect();
        pairs.sort_unstable();
        pairs.dedup();
        let edges: Vec<Edge> = pairs
            .into_iter()
            .map(|(a, b)| Edge { a, b, l: 0, r: 0 })
            .collect();
        chains(&edges, &|v| points[v as usize].0, -2.0)
            .into_iter()
            .map(|(v, _, closed)| {
                let most = v.iter().map(|i| points[*i as usize].2).fold(0.0, f64::max);
                let off = 0.5 * most + 1e-5 * size;
                let of = |by: f64| {
                    let l = v.iter().map(|i| &points[*i as usize]);
                    l.map(|(p, n, _)| eye.see(add(*p, mul(*n, by)))).collect()
                };
                Outline {
                    at: of(0.0),
                    clear: of(off),
                    closed,
                }
            })
            .collect()
    }

    /// Whole circles and arcs among its edges.
    pub fn rounds(&self) -> impl Iterator<Item = (&super::fit::Round, bool)> {
        self.sharp.iter().flat_map(|c| {
            c.pieces.iter().filter_map(|p| match &p.kind {
                Kind::Arc(r) => Some((r, c.closed && p.to - p.from + 1 == c.verts.len())),
                _ => None,
            })
        })
    }
}

/// Which way a view looks: to the right, up, and towards the viewer.
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub right: P3,
    pub up: P3,
    pub to: P3,
}
impl Eye {
    pub fn flat(&self, p: P3) -> P2 {
        [dot(p, self.right), dot(p, self.up)]
    }
    pub fn see(&self, p: P3) -> P3 {
        [dot(p, self.right), dot(p, self.up), dot(p, self.to)]
    }
}

struct Tri {
    p: [P2; 3],
    /// Depth over the page: x, y and at the origin.
    k: P3,
    top: f64,
}
#[derive(Clone, Copy)]
struct Node {
    lo: P2,
    hi: P2,
    top: f64,
    /// A leaf holds `n` triangles from `at`; a branch has its
    /// second child `at` places on.
    at: u32,
    n: u32,
}

pub struct Screen {
    tris: Vec<Tri>,
    nodes: Vec<Node>,
    side: f64,
    deep: f64,
}

fn grow(tris: &mut [Tri], base: u32) -> Vec<Node> {
    let (mut lo, mut hi, mut top) = ([f64::MAX; 2], [f64::MIN; 2], f64::MIN);
    for t in tris.iter() {
        for p in &t.p {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        top = top.max(t.top);
    }
    let n = tris.len();
    let mut node = Node {
        lo,
        hi,
        top,
        at: base,
        n: n as u32,
    };
    if n <= 6 {
        return vec![node];
    }
    let k = usize::from(hi[1] - lo[1] > hi[0] - lo[0]);
    let mid = |t: &Tri| t.p[0][k] + t.p[1][k] + t.p[2][k];
    tris.select_nth_unstable_by(n / 2, |a, b| mid(a).total_cmp(&mid(b)));
    let (l, r) = tris.split_at_mut(n / 2);
    let (a, b) = if n > 4000 {
        rayon::join(|| grow(l, base), || grow(r, base + (n / 2) as u32))
    } else {
        (grow(l, base), grow(r, base + (n / 2) as u32))
    };
    node.n = 0;
    node.at = 1 + a.len() as u32;
    let mut out = Vec::with_capacity(1 + a.len() + b.len());
    out.push(node);
    out.extend(a);
    out.extend(b);
    out
}

/// Cuts `a..b` down to where `x + y t` is above zero.
fn keep(x: f64, y: f64, a: &mut f64, b: &mut f64) -> bool {
    if y.abs() < 1e-300 {
        return x > 0.0;
    }
    let t = -x / y;
    if y > 0.0 {
        *a = a.max(t);
    } else {
        *b = b.min(t);
    }
    *a < *b
}

impl Screen {
    pub fn new(bodies: &[&Body], eye: &Eye, size: f64) -> Screen {
        let mut tris: Vec<Tri> = bodies
            .par_iter()
            .flat_map(|b| {
                b.tris.par_iter().enumerate().filter_map(|(i, t)| {
                    if dot(b.normal[i], eye.to) < 1e-4 {
                        return None;
                    }
                    let q = t.map(|v| eye.see(b.verts[v as usize]));
                    let (u, v) = (sub(q[1], q[0]), sub(q[2], q[0]));
                    let d = u[0] * v[1] - u[1] * v[0];
                    if d <= 1e-14 * size * size {
                        return None;
                    }
                    let kx = (u[2] * v[1] - v[2] * u[1]) / d;
                    let ky = (v[2] * u[0] - u[2] * v[0]) / d;
                    Some(Tri {
                        p: q.map(|p| [p[0], p[1]]),
                        k: [kx, ky, q[0][2] - kx * q[0][0] - ky * q[0][1]],
                        top: q[0][2].max(q[1][2]).max(q[2][2]),
                    })
                })
            })
            .collect();
        let nodes = if tris.is_empty() {
            vec![]
        } else {
            grow(&mut tris, 0)
        };
        Screen {
            tris,
            nodes,
            side: (size * 2e-6).max(1e-6),
            deep: (size * 2e-5).max(1e-5),
        }
    }

    /// The stretches of an edge, 0 to 1, with something in front of them.
    pub fn hidden(&self, p: P3, q: P3) -> Vec<(f64, f64)> {
        let d = sub(q, p);
        let lo = [0, 1].map(|k| p[k].min(q[k]) - self.side);
        let hi = [0, 1].map(|k| p[k].max(q[k]) + self.side);
        let low = p[2].min(q[2]) + self.deep;
        let mut out: Vec<(f64, f64)> = Vec::new();
        if self.nodes.is_empty() {
            return out;
        }
        let long = d[0].hypot(d[1]);
        let mut todo = vec![0u32];
        while let Some(i) = todo.pop() {
            let n = &self.nodes[i as usize];
            if n.top <= low
                || n.lo[0] > hi[0]
                || n.hi[0] < lo[0]
                || n.lo[1] > hi[1]
                || n.hi[1] < lo[1]
            {
                continue;
            }
            // A box all to one side of a slanting edge holds nothing for it.
            if long > 0.0 {
                let c = [0, 1].map(|k| (n.lo[k] + n.hi[k]) / 2.0 - p[k]);
                let h = [0, 1].map(|k| (n.hi[k] - n.lo[k]) / 2.0 + self.side);
                if (c[0] * d[1] - c[1] * d[0]).abs() > h[0] * d[1].abs() + h[1] * d[0].abs() {
                    continue;
                }
            }
            if n.n == 0 {
                todo.push(i + n.at);
                todo.push(i + 1);
                continue;
            }
            for t in &self.tris[n.at as usize..(n.at + n.n) as usize] {
                if t.top <= low {
                    continue;
                }
                let (mut a, mut b) = (0.0, 1.0);
                let on = (0..3).all(|k| {
                    let (s, e) = (t.p[k], t.p[(k + 1) % 3]);
                    let (x, y) = (e[0] - s[0], e[1] - s[1]);
                    let l = x.hypot(y).max(1e-300);
                    let at = (x * (p[1] - s[1]) - y * (p[0] - s[0])) / l;
                    keep(at + self.side, (x * d[1] - y * d[0]) / l, &mut a, &mut b)
                });
                if on
                    && keep(t.top - p[2] - self.deep, -d[2], &mut a, &mut b)
                    && keep(
                        t.k[0] * p[0] + t.k[1] * p[1] + t.k[2] - p[2] - self.deep,
                        t.k[0] * d[0] + t.k[1] * d[1] - d[2],
                        &mut a,
                        &mut b,
                    )
                {
                    if a <= 0.0 && b >= 1.0 {
                        return vec![(0.0, 1.0)];
                    }
                    out.push((a, b));
                }
            }
        }
        if out.len() > 1 {
            out.sort_by(|x, y| x.0.total_cmp(&y.0));
            let mut one: Vec<(f64, f64)> = Vec::with_capacity(4);
            for s in out {
                match one.last_mut() {
                    Some(l) if s.0 <= l.1 + 1e-9 => l.1 = l.1.max(s.1),
                    _ => one.push(s),
                }
            }
            return one;
        }
        out
    }
}
