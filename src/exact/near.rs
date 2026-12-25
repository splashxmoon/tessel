//! How far places lie from a surface of triangles: whether an exact shape and
//! its mesh are the same thing.
use super::V;

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn along(a: V, d: V, t: f64) -> V {
    [0, 1, 2].map(|k| a[k] + d[k] * t)
}
fn far(a: V, b: V) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}
pub(crate) fn to_side(p: V, a: V, b: V) -> f64 {
    let d = sub(b, a);
    let l = dot(d, d);
    let t = if l > 0.0 { dot(sub(p, a), d) / l } else { 0.0 };
    far(p, along(a, d, t.clamp(0.0, 1.0)))
}
fn to_triangle(p: V, [a, b, c]: [V; 3]) -> f64 {
    let (u, v, w) = (sub(b, a), sub(c, a), sub(p, a));
    let (uu, uv, vv, wu, wv) = (dot(u, u), dot(u, v), dot(v, v), dot(w, u), dot(w, v));
    let det = uu * vv - uv * uv;
    if det > 1e-14 * uu * vv {
        let (s, t) = ((vv * wu - uv * wv) / det, (uu * wv - uv * wu) / det);
        if s >= 0.0 && t >= 0.0 && s + t <= 1.0 {
            return far(p, along(along(a, u, s), v, t));
        }
    }
    to_side(p, a, b).min(to_side(p, b, c)).min(to_side(p, c, a))
}

struct Node {
    lo: V,
    hi: V,
    next: Result<[usize; 2], std::ops::Range<usize>>,
}

/// Triangles, sorted so that the nearest to a place is found quickly.
pub(crate) struct Skin {
    tris: Vec<[V; 3]>,
    order: Vec<usize>,
    nodes: Vec<Node>,
}

impl Skin {
    pub fn new(verts: &[V], tris: &[[u32; 3]]) -> Skin {
        let tris: Vec<[V; 3]> = tris.iter().map(|t| t.map(|i| verts[i as usize])).collect();
        let mut order: Vec<usize> = (0..tris.len()).collect();
        let mut nodes = Vec::new();
        build(&tris, &mut order, 0, &mut nodes);
        Skin { tris, order, nodes }
    }
    /// The nearest triangle and how far off it is, if within `most`.
    pub fn nearest(&self, p: V, most: f64) -> Option<(usize, f64)> {
        let off = |n: &Node| {
            let out = [0, 1, 2].map(|k| (n.lo[k] - p[k]).max(p[k] - n.hi[k]).max(0.0));
            dot(out, out).sqrt()
        };
        let mut best: Option<(usize, f64)> = None;
        let mut todo = vec![0];
        while let Some(k) = todo.pop() {
            let limit = best.map_or(most, |b| b.1);
            let node = &self.nodes[k];
            if off(node) > limit {
                continue;
            }
            match &node.next {
                Ok([a, b]) => {
                    let (a, b) = if off(&self.nodes[*a]) < off(&self.nodes[*b]) {
                        (*b, *a)
                    } else {
                        (*a, *b)
                    };
                    todo.extend([a, b]);
                }
                Err(run) => {
                    for &i in &self.order[run.clone()] {
                        let d = to_triangle(p, self.tris[i]);
                        if d <= best.map_or(most, |b| b.1) {
                            best = Some((i, d));
                        }
                    }
                }
            }
        }
        best
    }
}

fn build(tris: &[[V; 3]], order: &mut [usize], from: usize, nodes: &mut Vec<Node>) -> usize {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in order.iter().flat_map(|i| tris[*i]) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let me = nodes.len();
    nodes.push(Node {
        lo,
        hi,
        next: Err(from..from + order.len()),
    });
    if order.len() > 8 {
        let d = sub(hi, lo);
        let k = (0..3).max_by(|a, b| d[*a].total_cmp(&d[*b])).unwrap_or(0);
        let mid = order.len() / 2;
        let key = |i: usize| tris[i].iter().map(|p| p[k]).sum::<f64>();
        order.select_nth_unstable_by(mid, |a, b| key(*a).total_cmp(&key(*b)));
        let (l, r) = order.split_at_mut(mid);
        let l = build(tris, l, from, nodes);
        let r = build(tris, r, from + mid, nodes);
        nodes[me].next = Ok([l, r]);
    }
    me
}

/// A place of one surface that is not on the other, if they differ by more
/// than `off`. Where two curves only graze each other the flat pieces of a
/// mesh meet a little beside the true line, so one place in a hundred may be
/// off by some times that, and one in twenty by half as much again.
///
/// Around the places in `loose`, each with a size, they may differ by up to
/// one and a half times that: where rounded edges meet there is more than one way to blend
/// them. Those where they do are given back; else the worst place and by how
/// much it is off.
pub(crate) fn differ(
    a: (&[V], &[[u32; 3]]),
    b: (&[V], &[[u32; 3]]),
    off: f64,
    loose: &[(V, f64)],
) -> Result<Vec<V>, (V, f64)> {
    use rayon::prelude::*;
    let mut own = vec![false; loose.len()];
    // The worst place, if one is too far off, or too many are a little off.
    let mut one = |(verts, tris): (&[V], &[[u32; 3]]), s: &Skin| -> Option<(V, f64)> {
        let mut check = |p: &[V], most: f64| -> Option<(V, f64)> {
            let mut out: Vec<(V, f64)> = p
                .par_iter()
                .filter(|p| s.nearest(**p, off).is_none())
                .filter_map(|p| Some((*p, s.nearest(*p, f64::MAX)?.1)))
                .collect();
            out.retain(|(p, d)| {
                let at = loose
                    .iter()
                    .position(|(q, r)| far(*p, *q) <= 3.0 * r && *d <= 1.5 * r);
                at.map(|i| own[i] = true).is_none()
            });
            let worst = out.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1))?;
            let share = if worst.1 <= 1.5 * off { 20 } else { 100 };
            (worst.1 > most * off || out.len() * share > p.len()).then_some(worst)
        };
        let step = verts.len().div_ceil(50_000).max(1);
        let corners: Vec<V> = verts.iter().step_by(step).copied().collect();
        // A hole through a plate has corners only on its two rims, which lie on
        // the plate whether the hole is there or not. So the middles count too,
        // and more strictly: only at corners do curves graze each other.
        check(&corners, 5.0).or_else(|| check(&middles(verts, tris), 2.0))
    };
    match one(a, &Skin::new(b.0, b.1)).or_else(|| one(b, &Skin::new(a.0, a.1))) {
        Some(p) => Err(p),
        None => Ok((loose.iter().zip(own))
            .filter(|(_, o)| *o)
            .map(|(l, _)| l.0)
            .collect()),
    }
}

/// Places inside the triangles: one at least in each, more in a large one.
fn middles(verts: &[V], tris: &[[u32; 3]]) -> Vec<V> {
    let at = |t: &[u32; 3]| t.map(|i| verts[i as usize]);
    let size = |[a, b, c]: [V; 3]| {
        let (u, v) = (sub(b, a), sub(c, a));
        (dot(u, u) * dot(v, v) - dot(u, v).powi(2)).max(0.0).sqrt() / 2.0
    };
    let all: f64 = tris.iter().map(|t| size(at(t))).sum();
    let each = (all / 20_000.0).max(1e-12);
    let mut out = Vec::new();
    for t in tris.iter().step_by(tris.len().div_ceil(200_000).max(1)) {
        let [a, b, c] = at(t);
        let n = (size([a, b, c]) / each).sqrt().ceil().clamp(1.0, 100.0) as usize;
        let k = 3.0 * n as f64;
        for i in 0..n {
            for j in 0..n - i {
                let (s, t) = ((3 * i + 1) as f64 / k, (3 * j + 1) as f64 / k);
                out.push(along(along(a, sub(b, a), s), sub(c, a), t));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_off_a_surface_are_found() {
        // A flat square 10 x 10 in two triangles.
        let square = |z: f64| {
            vec![
                [0.0, 0.0, z],
                [10.0, 0.0, z],
                [10.0, 10.0, z],
                [0.0, 10.0, z],
            ]
        };
        let tris = [[0, 1, 2], [0, 2, 3]];
        let (a, b) = (square(0.0), square(0.03));
        let s = Skin::new(&a, &tris);
        let (_, d) = s.nearest([5.0, 4.0, 2.0], 3.0).unwrap();
        assert!((d - 2.0).abs() < 1e-12);
        let (_, d) = s.nearest([13.0, 14.0, 0.0], 9.0).unwrap();
        assert!((d - 5.0).abs() < 1e-12, "from its corner: 3, 4, 5");
        assert!(s.nearest([5.0, 4.0, 2.0], 1.0).is_none());
        assert!(differ((&a, &tris), (&b, &tris), 0.05, &[]).is_ok());
        assert!(differ((&a, &tris), (&b, &tris), 0.02, &[]).is_err());
        // One place may be blended another way, and is told.
        let mut c = square(0.0);
        c[2][2] = 1.0;
        let free = [([10.0, 10.0, 0.0], 5.0), ([0.0, 0.0, 0.0], 1.0)];
        let told = differ((&a, &tris), (&c, &tris), 0.05, &free);
        assert_eq!(told, Ok(vec![[10.0, 10.0, 0.0]]));
    }

    #[test]
    fn a_hole_that_is_missing_moved_or_resized_is_found() {
        type Mesh = (Vec<V>, Vec<[u32; 3]>);
        // A plate 60 x 60 x 5, with a square hole through it.
        let plate = |hole: Option<(f64, f64)>| -> Mesh {
            let (x, h) = hole.unwrap_or((30.0, 1.0));
            let ring = |a: f64, b: f64, z: f64| [[a, a, z], [b, a, z], [b, b, z], [a, b, z]];
            let mut p = Vec::new();
            for z in [0.0, 5.0] {
                p.extend(ring(0.0, 60.0, z));
                p.extend(ring(x - h, x + h, z));
            }
            let mut t = Vec::new();
            let mut quad = |a, b, c, d| t.extend([[a, b, c], [a, c, d]]);
            for i in 0..4 {
                let j = (i + 1) % 4;
                quad(i, j, j + 8, i + 8);
                quad(j, i, i + 4, j + 4);
                quad(i + 8, j + 8, j + 12, i + 12);
                if hole.is_some() {
                    quad(j + 4, i + 4, i + 12, j + 12);
                }
            }
            if hole.is_none() {
                quad(7, 6, 5, 4);
                quad(12, 13, 14, 15);
            }
            (p, t)
        };
        let same = |a: &Mesh, b: &Mesh| differ((&a.0, &a.1), (&b.0, &b.1), 0.05, &[]).is_ok();
        let good = plate(Some((30.0, 1.0)));
        assert!(same(&good, &plate(Some((30.0, 1.0)))));
        for bad in [None, Some((31.0, 1.0)), Some((30.0, 1.3))] {
            assert!(!same(&good, &plate(bad)), "{bad:?}");
            assert!(!same(&plate(bad), &good), "{bad:?}");
        }
    }
}
