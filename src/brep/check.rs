//! Looks over what the engine made. It can report success and give back a
//! shape with gaps, or one whose surface runs through itself.
use super::{Triangles, triangles, v};
use crate::import::faults;
use crate::mesh::Mesh;
use cadrum::{DVec3, Solid};
use rayon::prelude::*;
use std::collections::HashMap;

fn bounds(t: &Triangles) -> (DVec3, DVec3) {
    let start = (DVec3::MAX, DVec3::MIN);
    t.verts
        .iter()
        .fold(start, |(lo, hi), p| (lo.min(v(*p)), hi.max(v(*p))))
}

/// Coarse enough to be quick, fine enough to follow the shape.
fn tolerance(s: &Solid) -> f64 {
    let [lo, hi] = s.bounding_box();
    ((hi - lo).length() * 5e-4).clamp(0.002, 1.0)
}

pub(super) fn check(s: &Solid) -> Result<(), String> {
    looked(s, tolerance(s)).map(|_| ())
}

/// Checks it with triangles at least this fine, and hands those on.
pub(super) fn looked(s: &Solid, fine: f64) -> Result<Triangles, String> {
    let volume = s.volume();
    if !(volume.is_finite() && volume > 1e-12) {
        return Err("it has no volume".into());
    }
    let tol = tolerance(s).min(fine);
    let t = triangles(s, tol)?;
    let f = faults(&Mesh {
        verts: t.verts.iter().map(|p| p.map(|x| x as f32)).collect(),
        tris: t.tris.clone(),
    });
    if !f.sound() {
        return Err(format!("its surface has {}", f.list().join(", ")));
    }
    // The triangles stay within `tol` of the surface, so this is all the two
    // volumes can differ by.
    let of_mesh = filled(&t);
    if (of_mesh - volume).abs() > s.area() * tol + volume * 1e-6 {
        // Along a curve through very many points it is the engine's sum that
        // is wrong. Then the triangles, bulged out to the surface, stand.
        let long = s
            .iter_edge()
            .any(|e| e.approximation_segments(COARSE).len() > 24);
        if !long || (of_mesh - bulged(&t).0).abs() > s.area() * tol * 1.2 {
            return Err("its volume does not match its surface".into());
        }
    }
    if crosses_itself(&t, 2.0 * tol) {
        return Err("its surface runs through itself".into());
    }
    Ok(t)
}

const COARSE: cadrum::Tessellation = cadrum::Tessellation {
    deflection_linear: 0.05,
    deflection_angular: 0.1,
    relative_linear: false,
};

/// What closed triangles hold.
pub(super) fn filled(t: &Triangles) -> f64 {
    let one = |t3: &[u32; 3]| {
        let [a, b, c] = t3.map(|i| v(t.verts[i as usize]));
        a.dot(b.cross(c)) / 6.0
    };
    t.tris.iter().map(one).sum()
}

/// Whether `new` stays inside the bounds of the shape it was made from.
pub(super) fn fits(new: &Solid, old: &Solid) -> Result<bool, String> {
    let tol = tolerance(old);
    let ((a, b), (c, d)) = (bounds(&triangles(new, tol)?), bounds(&triangles(old, tol)?));
    let give = DVec3::splat(2.0 * tol);
    Ok(a.cmpge(c - give).all() && b.cmple(d + give).all())
}

/// What the shape holds, and the area by each triangle, with the triangles
/// curved the way the true surface looks at their corners. A side of a triangle
/// that runs along a circle of radius r misses it by l²/8r in its middle, and
/// the two ends' directions differ by l/r: together that gives the bulge. What
/// is left out is of the fourth order, a hundredth or less of the flat error.
pub(super) fn bulged(t: &Triangles) -> (f64, Vec<f64>) {
    let at = |i: u32| v(t.verts[i as usize]);
    let sides = |i: usize| {
        let (c, n) = (t.tris[i], t.looks[i]);
        [0, 1, 2].map(|k| {
            let (a, b) = (c[k], c[(k + 1) % 3]);
            let (m, l) = (n[k], n[(k + 1) % 3]);
            let high = (at(b) - at(a)).dot(l - m) / 8.0;
            ((a.min(b), a.max(b)), (m + l).normalize_or_zero(), high)
        })
    };
    // Where two faces meet, the side has to bulge out of both alike.
    let mut met: HashMap<(u32, u32), Vec<(DVec3, f64)>> = HashMap::new();
    for i in 0..t.tris.len() {
        for (key, n, high) in sides(i) {
            met.entry(key).or_default().push((n, high));
        }
    }
    let bulge = |key: &(u32, u32)| match met[key].as_slice() {
        [(n, h), (m, k)] => {
            let c = n.dot(*m);
            if c.abs() > 0.99 {
                return *n * ((h + k * c.signum()) / 2.0);
            }
            let d = 1.0 - c * c;
            *n * ((h - k * c) / d) + *m * ((k - h * c) / d)
        }
        l => l.first().map_or(DVec3::ZERO, |(n, h)| *n * *h),
    };
    let mut volume = 0.0;
    let mut areas = Vec::with_capacity(t.tris.len());
    for i in 0..t.tris.len() {
        let [a, b, c] = t.tris[i].map(at);
        let n = (b - a).cross(c - a);
        let all = sides(i);
        // Below a curved patch: a third of the bulge of its three sides.
        let deep: f64 = all.iter().map(|(k, ..)| bulge(k).dot(n)).sum();
        volume += a.dot(b.cross(c)) / 6.0 + deep / 6.0;
        let [p, q, r] =
            [(0, a, b), (1, b, c), (2, c, a)].map(|(k, x, y)| (x + y) / 2.0 + bulge(&all[k].0));
        let size = |a: DVec3, b: DVec3, c: DVec3| (b - a).cross(c - a).length() / 2.0;
        let one = n.length() / 2.0;
        let four = size(a, p, r) + size(p, b, q) + size(r, q, c) + size(p, q, r);
        areas.push(four + (four - one) / 3.0);
    }
    (volume, areas)
}

struct Node {
    lo: DVec3,
    hi: DVec3,
    /// Its two halves, or the run of triangles in it.
    next: Result<[usize; 2], std::ops::Range<usize>>,
}

/// Whether any side of a triangle passes through another triangle by more than
/// `deep` on both ends. Less can come from the triangles, not the shape.
pub(super) fn crosses_itself(t: &Triangles, deep: f64) -> bool {
    let at = |i: u32| -> DVec3 { v(t.verts[i as usize]) };
    let tris: Vec<[DVec3; 3]> = t.tris.iter().map(|t| t.map(at)).collect();
    let mut order: Vec<usize> = (0..tris.len()).collect();
    let mut nodes = Vec::new();
    build(&tris, &mut order, 0, &mut nodes);
    (0..tris.len()).into_par_iter().any(|i| {
        let [a, b, c] = tris[i];
        let n = (b - a).cross(c - a);
        let Some(n) = n.try_normalize() else {
            return false;
        };
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        let mut todo = vec![0];
        while let Some(k) = todo.pop() {
            let node = &nodes[k];
            if node.lo.cmpgt(hi).any() || node.hi.cmplt(lo).any() {
                continue;
            }
            match &node.next {
                Ok(two) => todo.extend(two),
                Err(run) => {
                    for &j in &order[run.clone()] {
                        if t.tris[j].iter().any(|v| t.tris[i].contains(v)) {
                            continue;
                        }
                        let o = tris[j];
                        for e in 0..3 {
                            if pierces(o[e], o[(e + 1) % 3], [a, b, c], n, deep) {
                                return true;
                            }
                        }
                    }
                }
            }
        }
        false
    })
}

fn pierces(p: DVec3, q: DVec3, [a, b, c]: [DVec3; 3], n: DVec3, deep: f64) -> bool {
    let (dp, dq) = ((p - a).dot(n), (q - a).dot(n));
    if dp.abs() <= deep || dq.abs() <= deep || (dp > 0.0) == (dq > 0.0) {
        return false;
    }
    let x = p + (q - p) * (dp / (dp - dq));
    [(a, b), (b, c), (c, a)].iter().all(|(s, e)| {
        // How far inside this side of the triangle.
        let along = (*e - *s).normalize_or_zero();
        n.cross(along).dot(x - *s) > 0.0
    })
}

fn build(tris: &[[DVec3; 3]], order: &mut [usize], from: usize, nodes: &mut Vec<Node>) -> usize {
    let (mut lo, mut hi) = (DVec3::MAX, DVec3::MIN);
    for &i in order.iter() {
        for p in tris[i] {
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    let me = nodes.len();
    nodes.push(Node {
        lo,
        hi,
        next: Err(from..from + order.len()),
    });
    if order.len() > 8 {
        let d = hi - lo;
        let k = if d.x >= d.y && d.x >= d.z {
            0
        } else if d.y >= d.z {
            1
        } else {
            2
        };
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

#[cfg(test)]
mod tests {
    use super::super::P;
    use super::*;

    fn block(at: P, size: f64) -> Triangles {
        let verts = (0..8)
            .map(|i| [0, 1, 2].map(|k| at[k] + if i >> k & 1 == 1 { size } else { 0.0 }))
            .collect();
        let q: [[u32; 4]; 6] = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let tris = q
            .iter()
            .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
            .collect();
        Triangles {
            verts,
            of: vec![0; 12],
            looks: vec![[DVec3::ZERO; 3]; 12],
            tris,
        }
    }

    #[test]
    fn bulged_triangles_give_the_formulas_for_round_shapes() {
        let pi = std::f64::consts::PI;
        // Volume and area of a sphere, a cylinder and a torus (Pappus).
        for (s, volume, area) in [
            (Solid::sphere(10.0), 4000.0 * pi / 3.0, 400.0 * pi),
            (
                Solid::cylinder(5.0, DVec3::Z * 20.0),
                500.0 * pi,
                250.0 * pi,
            ),
            (
                Solid::torus(10.0, 3.0, DVec3::Z),
                180.0 * pi * pi,
                120.0 * pi * pi,
            ),
        ] {
            let t = triangles(&s, 0.05).unwrap();
            let (v, a) = bulged(&t);
            let a: f64 = a.iter().sum();
            assert!((v / volume - 1.0).abs() < 5e-4, "{v} for {volume}");
            assert!((a / area - 1.0).abs() < 5e-4, "{a} for {area}");
            assert!((filled(&t) / volume - 1.0).abs() > 2e-3, "flat is worse");
        }
    }

    #[test]
    fn a_surface_through_itself_is_seen_and_a_hollow_is_not_one() {
        let two = |b: Triangles| {
            let mut t = block([0.0; 3], 10.0);
            t.verts.extend(b.verts);
            t.tris.extend(b.tris.iter().map(|t| t.map(|i| i + 8)));
            crosses_itself(&t, 0.01)
        };
        assert!(!two(block([3.0, 3.1, 3.2], 4.0)), "one inside the other");
        assert!(!two(block([10.0, 0.0, 0.0], 10.0)), "side by side");
        assert!(two(block([5.0, 5.1, 5.2], 10.0)), "through each other");
    }
}
