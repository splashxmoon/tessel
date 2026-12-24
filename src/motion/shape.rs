//! What the solver needs to know of a part's shape: its mass, how far a point
//! is from its surface, and where two parts touch. Metres throughout, in the
//! part's own frame: its centre of mass, turned to its principal axes.
use super::{M, V, across, add, cross, dot, len, scale, sub, turned, turned_back};
use crate::mesh::Mesh;
use std::collections::HashMap;

/// Volume, centre of mass, and the inertia about it, at a density of one.
pub fn mass(m: &Mesh) -> (f64, V, M) {
    let (lo, hi) = m.bounds();
    // Measured from the middle of the box, so far-off parts lose no digits.
    let o = [0, 1, 2].map(|k| (f64::from(lo[k]) + f64::from(hi[k])) / 2.0);
    let (mut v, mut first, mut second) = (0.0, [0.0; 3], [[0.0; 3]; 3]);
    for t in 0..m.tris.len() {
        let c = m.corners(t).map(|p| sub(p.map(f64::from), o));
        let d = dot(c[0], cross(c[1], c[2])) / 6.0;
        v += d;
        let sum = add(add(c[0], c[1]), c[2]);
        for i in 0..3 {
            first[i] += d * sum[i] / 4.0;
            for j in 0..3 {
                let own: f64 = c.iter().map(|p| p[i] * p[j]).sum();
                second[i][j] += d * (own + sum[i] * sum[j]) / 20.0;
            }
        }
    }
    let c = scale(first, 1.0 / v);
    for i in 0..3 {
        for j in 0..3 {
            second[i][j] -= v * c[i] * c[j];
        }
    }
    let all = second[0][0] + second[1][1] + second[2][2];
    let mut inertia = second.map(|r| r.map(|x| -x));
    for (k, r) in inertia.iter_mut().enumerate() {
        r[k] += all;
    }
    (v, add(o, c), inertia)
}

/// The principal moments, smallest first, and the axes they are about as the
/// columns of a rotation (Jacobi's method).
pub fn principal(mut a: M) -> (V, M) {
    let mut q = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..60 {
        let off = |i: usize, j: usize| a[i][j].abs();
        let (i, j) = [(0, 1), (0, 2), (1, 2)]
            .into_iter()
            .max_by(|x, y| off(x.0, x.1).total_cmp(&off(y.0, y.1)))
            .unwrap();
        if a[i][j].abs() <= 1e-15 * (a[0][0] + a[1][1] + a[2][2]).abs() {
            break;
        }
        let t = 0.5 * (2.0 * a[i][j]).atan2(a[j][j] - a[i][i]);
        let (s, c) = t.sin_cos();
        for r in a.iter_mut().chain(q.iter_mut()) {
            (r[i], r[j]) = (c * r[i] - s * r[j], s * r[i] + c * r[j]);
        }
        for k in 0..3 {
            (a[i][k], a[j][k]) = (c * a[i][k] - s * a[j][k], s * a[i][k] + c * a[j][k]);
        }
    }
    let mut order = [0, 1, 2];
    order.sort_by(|x, y| a[*x][*x].total_cmp(&a[*y][*y]));
    let mut r = q.map(|row| order.map(|k| row[k]));
    let col = |r: &M, k: usize| [r[0][k], r[1][k], r[2][k]];
    if dot(cross(col(&r, 0), col(&r, 1)), col(&r, 2)) < 0.0 {
        r.iter_mut().for_each(|row| row[2] = -row[2]);
    }
    (order.map(|k| a[k][k]), r)
}

/// A tree of boxes over triangles or edges.
struct Tree {
    /// Low and high corner, then either the two branches or a run of items.
    nodes: Vec<(V, V, Node)>,
    items: Vec<u32>,
}
#[derive(Clone, Copy)]
enum Node {
    Fork(u32, u32),
    Leaf(u32, u32),
}
fn hull(a: (V, V), b: (V, V)) -> (V, V) {
    (
        [0, 1, 2].map(|k| a.0[k].min(b.0[k])),
        [0, 1, 2].map(|k| a.1[k].max(b.1[k])),
    )
}
const EMPTY: (V, V) = ([f64::MAX; 3], [f64::MIN; 3]);

impl Tree {
    fn new(boxes: &[(V, V)], leaf: usize) -> Tree {
        let mut t = Tree {
            nodes: Vec::new(),
            items: (0..boxes.len() as u32).collect(),
        };
        if !boxes.is_empty() {
            t.grow(boxes, 0, boxes.len(), leaf);
        }
        t
    }
    fn grow(&mut self, boxes: &[(V, V)], from: usize, to: usize, leaf: usize) -> u32 {
        let all = self.items[from..to]
            .iter()
            .fold(EMPTY, |a, i| hull(a, boxes[*i as usize]));
        let me = self.nodes.len();
        self.nodes
            .push((all.0, all.1, Node::Leaf(from as u32, to as u32)));
        if to - from > leaf {
            let size = sub(all.1, all.0);
            let k = (0..3).max_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap();
            let mid = usize::midpoint(from, to);
            let at = |i: &u32| boxes[*i as usize].0[k] + boxes[*i as usize].1[k];
            self.items[from..to].select_nth_unstable_by(mid - from, |a, b| at(a).total_cmp(&at(b)));
            let l = self.grow(boxes, from, mid, leaf);
            let r = self.grow(boxes, mid, to, leaf);
            self.nodes[me].2 = Node::Fork(l, r);
        }
        me as u32
    }
    /// Items whose box comes within the given one.
    fn within(&self, lo: V, hi: V, mut f: impl FnMut(usize)) {
        let mut stack = vec![0u32];
        while let Some(i) = stack.pop() {
            let Some((a, b, node)) = self.nodes.get(i as usize) else {
                return;
            };
            if (0..3).any(|k| a[k] > hi[k] || b[k] < lo[k]) {
                continue;
            }
            match *node {
                Node::Fork(l, r) => stack.extend([l, r]),
                Node::Leaf(s, e) => self.items[s as usize..e as usize]
                    .iter()
                    .for_each(|i| f(*i as usize)),
            }
        }
    }
}

struct Edge {
    ends: [V; 2],
    /// The way the faces on its two sides look.
    faces: [V; 2],
}

pub struct Shape {
    verts: Vec<V>,
    tris: Vec<[u32; 3]>,
    /// The way each face looks, and what decides in from out along each of
    /// its edges and at each corner (Baerentzen and Aanaes).
    normals: Vec<V>,
    beside: Vec<[V; 3]>,
    corners: Vec<V>,
    /// The ways the surface runs off from each corner.
    ways: Vec<Vec<V>>,
    skin: Tree,
    corner_tree: Tree,
    /// Edges that stick out.
    edges: Vec<Edge>,
    edge_tree: Tree,
    /// Points all over the surface, for finding how deep parts run together.
    points: Vec<V>,
    point_tree: Tree,
    /// How far the shape reaches from its own origin.
    pub reach: f64,
}

/// Where two parts touch, in the world: the way it pushes the first part, and
/// how far the two still are apart along it (below zero when they overlap).
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub at: V,
    pub normal: V,
    pub gap: f64,
}

/// Where a part is: its centre, and its turning as a matrix.
pub type Pose = (V, M);

impl Shape {
    /// `spacing` is how far apart the points that look for overlaps may be.
    pub fn new(mesh: &Mesh, centre: V, axes: &M, spacing: f64) -> Shape {
        let verts: Vec<V> = mesh
            .verts
            .iter()
            .map(|p| scale(turned_back(axes, sub(p.map(f64::from), centre)), 1e-3))
            .collect();
        let at = |i: u32| verts[i as usize];
        let tris: Vec<[u32; 3]> = mesh
            .tris
            .iter()
            .copied()
            .filter(|t| len(cross(sub(at(t[1]), at(t[0])), sub(at(t[2]), at(t[0])))) > 1e-18)
            .collect();
        let normals: Vec<V> = tris
            .iter()
            .map(|t| {
                let n = cross(sub(at(t[1]), at(t[0])), sub(at(t[2]), at(t[0])));
                scale(n, 1.0 / len(n))
            })
            .collect();
        let mut corners = vec![[0.0; 3]; verts.len()];
        let mut ways = vec![Vec::new(); verts.len()];
        let mut sides: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (i, t) in tris.iter().enumerate() {
            for k in 0..3 {
                let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                let (u, v) = (sub(at(b), at(a)), sub(at(c), at(a)));
                let angle = (dot(u, v) / (len(u) * len(v)).max(1e-300))
                    .clamp(-1.0, 1.0)
                    .acos();
                corners[a as usize] = add(corners[a as usize], scale(normals[i], angle));
                ways[a as usize].push(scale(u, 1.0 / len(u).max(1e-300)));
                sides.entry((a.min(b), a.max(b))).or_default().push(i);
            }
        }
        let beside = tris
            .iter()
            .map(|t| {
                [0, 1, 2].map(|k| {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    sides[&(a.min(b), a.max(b))]
                        .iter()
                        .fold([0.0; 3], |s, i| add(s, normals[*i]))
                })
            })
            .collect();
        let mut keys: Vec<_> = sides.iter().collect();
        keys.sort_by_key(|k| *k.0);
        let (mut edges, mut points) = (Vec::new(), verts.clone());
        for ((a, b), on) in keys {
            let (p, q) = (at(*a), at(*b));
            let steps = (len(sub(q, p)) / spacing).ceil().clamp(1.0, 200.0) as usize;
            for s in 1..steps {
                points.push(add(p, scale(sub(q, p), s as f64 / steps as f64)));
            }
            let [i, j] = on[..] else { continue };
            // The far corner of one face lies behind the other: it sticks out.
            let far = tris[j].iter().find(|v| *v != a && *v != b);
            let bent = dot(normals[i], normals[j]) < 0.999_96;
            if bent && far.is_some_and(|f| dot(sub(at(*f), p), normals[i]) < 0.0) {
                edges.push(Edge {
                    ends: [p, q],
                    faces: [normals[i], normals[j]],
                });
            }
        }
        let dot_box = |p: &V| (*p, *p);
        let boxes: Vec<_> = tris
            .iter()
            .map(|t| t.iter().fold(EMPTY, |b, i| hull(b, (at(*i), at(*i)))))
            .collect();
        let edge_boxes: Vec<_> = edges
            .iter()
            .map(|e| hull((e.ends[0], e.ends[0]), (e.ends[1], e.ends[1])))
            .collect();
        Shape {
            skin: Tree::new(&boxes, 4),
            corner_tree: Tree::new(&verts.iter().map(dot_box).collect::<Vec<_>>(), 4),
            edge_tree: Tree::new(&edge_boxes, 4),
            point_tree: Tree::new(&points.iter().map(dot_box).collect::<Vec<_>>(), 4),
            reach: verts.iter().map(|v| len(*v)).fold(0.0, f64::max),
            verts,
            tris,
            normals,
            beside,
            corners,
            ways,
            edges,
            points,
        }
    }

    /// The nearest point of the surface, how far off it is (below zero from
    /// inside), and the way out from there.
    fn nearest(&self, p: V) -> (f64, V, V) {
        let mut best = (f64::MAX, [0.0; 3], [0.0, 0.0, 1.0]);
        let off = |i: u32| {
            let (lo, hi, _) = &self.skin.nodes[i as usize];
            (0..3)
                .map(|k| (lo[k] - p[k]).max(p[k] - hi[k]).max(0.0).powi(2))
                .sum::<f64>()
        };
        let mut stack = vec![(0.0, 0u32)];
        while let Some((d, i)) = stack.pop() {
            if d >= best.0 {
                continue;
            }
            match self.skin.nodes[i as usize].2 {
                Node::Fork(l, r) => {
                    let (l, r) = ((off(l), l), (off(r), r));
                    stack.extend(if l.0 < r.0 { [r, l] } else { [l, r] });
                }
                Node::Leaf(s, e) => {
                    for t in &self.skin.items[s as usize..e as usize] {
                        let t = *t as usize;
                        let (c, on) = self.on_triangle(t, p);
                        let d = sub(p, c);
                        let d = dot(d, d);
                        if d < best.0 {
                            let n = match on {
                                On::Face => self.normals[t],
                                On::Edge(k) => self.beside[t][k],
                                On::Corner(k) => self.corners[self.tris[t][k] as usize],
                            };
                            best = (d, c, n);
                        }
                    }
                }
            }
        }
        let away = sub(p, best.1);
        let d = best.0.sqrt();
        let inside = dot(away, best.2) < 0.0;
        let out = if d > 1e-9 {
            scale(away, if inside { -1.0 / d } else { 1.0 / d })
        } else {
            scale(best.2, 1.0 / len(best.2).max(1e-300))
        };
        (if inside { -d } else { d }, best.1, out)
    }

    /// The nearest point of one triangle, and what part of it that is
    /// (Ericson, Real-Time Collision Detection, 5.1.5).
    fn on_triangle(&self, t: usize, p: V) -> (V, On) {
        let [a, b, c] = self.tris[t].map(|i| self.verts[i as usize]);
        let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
        let (d1, d2) = (dot(ab, ap), dot(ac, ap));
        if d1 <= 0.0 && d2 <= 0.0 {
            return (a, On::Corner(0));
        }
        let bp = sub(p, b);
        let (d3, d4) = (dot(ab, bp), dot(ac, bp));
        if d3 >= 0.0 && d4 <= d3 {
            return (b, On::Corner(1));
        }
        let vc = d1 * d4 - d3 * d2;
        if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            return (add(a, scale(ab, d1 / (d1 - d3))), On::Edge(0));
        }
        let cp = sub(p, c);
        let (d5, d6) = (dot(ab, cp), dot(ac, cp));
        if d6 >= 0.0 && d5 <= d6 {
            return (c, On::Corner(2));
        }
        let vb = d5 * d2 - d1 * d6;
        if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            return (add(a, scale(ac, d2 / (d2 - d6))), On::Edge(2));
        }
        let va = d3 * d6 - d5 * d4;
        if va <= 0.0 && d4 >= d3 && d5 >= d6 {
            let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
            return (add(b, scale(sub(c, b), w)), On::Edge(1));
        }
        let k = 1.0 / (va + vb + vc);
        (add(a, add(scale(ab, vb * k), scale(ac, vc * k))), On::Face)
    }

    /// The distance of a point from the surface, in the part's own frame.
    pub fn distance(&self, p: V) -> f64 {
        self.nearest(p).0
    }

    /// Corners of `a` against the faces of `b`; `flip` when `a` is really the
    /// second part.
    fn corners_on(
        a: &Shape,
        pa: &Pose,
        b: &Shape,
        pb: &Pose,
        margin: f64,
        flip: bool,
        out: &mut Vec<Touch>,
    ) {
        /// Closer than this, which face a corner is on is told from the way
        /// its own part lies and not from the direction to the nearest point.
        const CLOSE: f64 = 2e-5;
        let (rot, shift) = between(pa, pb);
        let mut stack = vec![0u32];
        while let Some(i) = stack.pop() {
            let Some((lo, hi, node)) = a.corner_tree.nodes.get(i as usize) else {
                return;
            };
            let mid = add(turned(&rot, scale(add(*lo, *hi), 0.5)), shift);
            let r = len(sub(*hi, *lo)) / 2.0;
            if len(mid) > b.reach + r + margin || (r > 0.0 && b.distance(mid) > r + margin) {
                continue;
            }
            let (s, e) = match *node {
                Node::Fork(l, r) => {
                    stack.extend([l, r]);
                    continue;
                }
                Node::Leaf(s, e) => (s as usize, e as usize),
            };
            for v in &a.corner_tree.items[s..e] {
                let v = *v as usize;
                let p = add(turned(&rot, a.verts[v]), shift);
                let (d, _, n) = b.nearest(p);
                if d > margin || a.ways[v].is_empty() {
                    continue;
                }
                let (mut gap, mut n) = (d, n);
                if d.abs() < CLOSE {
                    let r = d.abs() + CLOSE;
                    let mut best = (-0.05, None);
                    b.skin.within(p.map(|x| x - r), p.map(|x| x + r), |t| {
                        let (c, _) = b.on_triangle(t, p);
                        if len(sub(p, c)) > r {
                            return;
                        }
                        let own = turned_back(&rot, b.normals[t]);
                        let lies = a.ways[v]
                            .iter()
                            .map(|w| dot(*w, own))
                            .fold(f64::MAX, f64::min);
                        if lies > best.0 + 1e-6 {
                            let plane = b.verts[b.tris[t][0] as usize];
                            best = (lies, Some((dot(sub(p, plane), b.normals[t]), b.normals[t])));
                        }
                    });
                    if let Some(b) = best.1 {
                        (gap, n) = b;
                    }
                }
                let normal = turned(&pb.1, n);
                out.push(Touch {
                    at: add(turned(&pb.1, p), pb.0),
                    normal: if flip { scale(normal, -1.0) } else { normal },
                    gap,
                });
            }
        }
    }

    /// Edges of `a` that cross edges of `b`.
    fn edges_on(a: &Shape, pa: &Pose, b: &Shape, pb: &Pose, margin: f64, out: &mut Vec<Touch>) {
        let (rot, shift) = between(pa, pb);
        let Some((lo, hi, _)) = b.edge_tree.nodes.first() else {
            return;
        };
        for e in &a.edges {
            let [p, q] = e.ends.map(|v| add(turned(&rot, v), shift));
            let low = [0, 1, 2].map(|k| p[k].min(q[k]) - margin);
            let high = [0, 1, 2].map(|k| p[k].max(q[k]) + margin);
            if (0..3).any(|k| low[k] > hi[k] || high[k] < lo[k]) {
                continue;
            }
            let faces = e.faces.map(|n| turned(&rot, n));
            b.edge_tree.within(low, high, |i| {
                let f = &b.edges[i];
                let (u, v) = (sub(q, p), sub(f.ends[1], f.ends[0]));
                let c = cross(u, v);
                let l = len(c);
                if l < 1e-3 * len(u) * len(v) {
                    return;
                }
                let w = sub(f.ends[0], p);
                let (s, t) = (dot(cross(w, v), c) / (l * l), dot(cross(w, u), c) / (l * l));
                if !(0.0..=1.0).contains(&s) || !(0.0..=1.0).contains(&t) {
                    return;
                }
                let mut n = scale(c, 1.0 / l);
                if dot(n, add(f.faces[0], f.faces[1])) < 0.0 {
                    n = scale(n, -1.0);
                }
                if !leans(n, &f.faces) || !leans(scale(n, -1.0), &faces) {
                    return;
                }
                let on = add(p, scale(u, s));
                let gap = dot(n, sub(on, add(f.ends[0], scale(v, t))));
                // Edges that pass on far sides of the parts are not a touch.
                if gap > margin
                    || gap < -20.0 * margin
                    || (gap.abs() > 1e-7 && b.distance(on).abs() < 0.5 * gap.abs())
                {
                    return;
                }
                out.push(Touch {
                    at: add(turned(&pb.1, on), pb.0),
                    normal: turned(&pb.1, n),
                    gap,
                });
            });
        }
    }

    /// Where two parts touch or will within `margin`, thinned out to what
    /// holds them: normals push `a` away from `b`.
    pub fn touches(a: &Shape, pa: &Pose, b: &Shape, pb: &Pose, margin: f64) -> Vec<Touch> {
        let mut all = Vec::new();
        if len(sub(pa.0, pb.0)) > a.reach + b.reach + margin {
            return all;
        }
        Shape::corners_on(a, pa, b, pb, margin, false, &mut all);
        Shape::corners_on(b, pb, a, pa, margin, true, &mut all);
        Shape::edges_on(a, pa, b, pb, margin, &mut all);
        thinned(&all)
    }

    /// How deep the furthest point of either part is inside the other, and 0
    /// when they are clear.
    pub fn depth(a: &Shape, pa: &Pose, b: &Shape, pb: &Pose) -> f64 {
        let clear = len(sub(pa.0, pb.0)) > a.reach + b.reach;
        if clear {
            return 0.0;
        }
        let first = Shape::points_in(a, pa, b, pb, 0.0);
        Shape::points_in(b, pb, a, pa, first)
    }
    fn points_in(a: &Shape, pa: &Pose, b: &Shape, pb: &Pose, mut best: f64) -> f64 {
        let (rot, shift) = between(pa, pb);
        let mut stack = vec![0u32];
        while let Some(i) = stack.pop() {
            let Some((lo, hi, node)) = a.point_tree.nodes.get(i as usize) else {
                break;
            };
            let mid = add(turned(&rot, scale(add(*lo, *hi), 0.5)), shift);
            let r = len(sub(*hi, *lo)) / 2.0;
            if len(mid) > b.reach + r || r - b.distance(mid) <= best {
                continue;
            }
            match *node {
                Node::Fork(l, r) => stack.extend([l, r]),
                Node::Leaf(s, e) => {
                    for v in &a.point_tree.items[s as usize..e as usize] {
                        let p = add(turned(&rot, a.points[*v as usize]), shift);
                        best = best.max(-b.distance(p));
                    }
                }
            }
        }
        best
    }
}

enum On {
    Face,
    Edge(usize),
    Corner(usize),
}

/// From one part's frame to another's.
fn between(from: &Pose, to: &Pose) -> (M, V) {
    let mut rot = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            rot[i][j] = (0..3).map(|k| to.1[k][i] * from.1[k][j]).sum();
        }
    }
    (rot, turned_back(&to.1, sub(from.0, to.0)))
}

/// Whether a direction square to an edge lies between its two faces' normals.
fn leans(n: V, faces: &[V; 2]) -> bool {
    let (x, y, c) = (dot(n, faces[0]), dot(n, faces[1]), dot(faces[0], faces[1]));
    x - c * y >= -1e-6 && y - c * x >= -1e-6
}

/// Of the points that push the same way, the deepest and those furthest out.
fn thinned(all: &[Touch]) -> Vec<Touch> {
    let mut left: Vec<usize> = (0..all.len()).collect();
    left.sort_by(|a, b| all[*a].gap.total_cmp(&all[*b].gap));
    let mut out = Vec::new();
    while let Some(first) = left.first().copied() {
        let n = all[first].normal;
        let (group, rest): (Vec<usize>, Vec<usize>) =
            left.iter().partition(|i| dot(all[**i].normal, n) > 0.995);
        left = rest;
        if group.len() <= 6 {
            out.extend(group.iter().map(|i| all[*i]));
            continue;
        }
        let (s, t) = across(n);
        let mut keep = vec![first];
        let near = all[first].gap + 2e-5;
        for k in 0..8 {
            let (y, x) = (f64::from(k) * std::f64::consts::FRAC_PI_4 + 0.1).sin_cos();
            let way = add(scale(s, x), scale(t, y));
            let far = |g: &mut dyn Iterator<Item = &usize>| {
                g.max_by(|a, b| dot(all[**a].at, way).total_cmp(&dot(all[**b].at, way)))
                    .copied()
            };
            keep.extend(far(&mut group.iter().filter(|i| all[**i].gap <= near)));
            keep.extend(far(&mut group.iter()));
        }
        keep.sort_unstable();
        keep.dedup();
        out.extend(keep.iter().map(|i| all[*i]));
    }
    // The same corner can be found from both parts.
    let mut one: Vec<Touch> = Vec::new();
    for t in out {
        let same = |o: &Touch| len(sub(o.at, t.at)) < 1e-6 && dot(o.normal, t.normal) > 0.995;
        if !one.iter().any(same) {
            one.push(t);
        }
    }
    one
}
