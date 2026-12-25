//! Flat geometry for the slicer: lines cut to an outline, and the middle line
//! of places too narrow for two walls.
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::Vec2;
use std::collections::HashMap;

pub type P = [f64; 2];

pub fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
pub fn mix(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
pub fn long(l: &[P]) -> f64 {
    l.windows(2).map(|w| dist(w[0], w[1])).sum()
}
pub fn nothing() -> CrossSection {
    CrossSection::from_polygons_fill(vec![])
}
/// Clipper gives a lone hole for an inverted input; nothing here makes one.
pub fn grow(c: &CrossSection, d: f64) -> CrossSection {
    if c.is_empty() || d == 0.0 {
        c.clone()
    } else if d.abs() < 0.06 {
        // Round corners of a hair's breadth show nowhere, but each one adds
        // points, and a few in a row bring everything to a halt.
        c.offset_with_params(d, 2, 2.0, 0)
    } else {
        c.offset_with_params(d, 1, 2.0, 24)
    }
}
/// Whether two outlines could meet at all, by the boxes around them.
pub fn touch(a: &CrossSection, b: &CrossSection) -> bool {
    let (a, b) = (a.bounds(), b.bounds());
    a.min.x <= b.max.x && b.min.x <= a.max.x && a.min.y <= b.max.y && b.min.y <= a.max.y
}
/// Drop slivers narrower than `w`.
pub fn open(c: &CrossSection, w: f64) -> CrossSection {
    grow(&grow(c, -w / 2.0), w / 2.0)
}
pub fn circle(at: P, r: f64) -> CrossSection {
    CrossSection::circle(r, 32).translate(Vec2::new(at[0], at[1]))
}
pub fn rect(lo: P, hi: P) -> CrossSection {
    CrossSection::from_polygons_fill(vec![vec![
        Vec2::new(lo[0], lo[1]),
        Vec2::new(hi[0], lo[1]),
        Vec2::new(hi[0], hi[1]),
        Vec2::new(lo[0], hi[1]),
    ]])
}

/// The edges of an outline, sorted into strips so that asking about one place
/// does not mean looking at all of them.
pub struct Edges {
    lo: f64,
    step: f64,
    rows: Vec<Vec<(P, P)>>,
    pub min: P,
    pub max: P,
}
impl Edges {
    pub fn new(c: &CrossSection) -> Edges {
        let polys = c.to_polygons();
        let (mut min, mut max) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in polys.iter().flatten() {
            min = [min[0].min(p.x), min[1].min(p.y)];
            max = [max[0].max(p.x), max[1].max(p.y)];
        }
        let n: usize = polys.iter().map(Vec::len).sum();
        let count = (n / 4).clamp(1, 400);
        let step = ((max[1] - min[1]) / count as f64).max(1e-6);
        let mut rows = vec![Vec::new(); if n == 0 { 0 } else { count }];
        for poly in &polys {
            for i in 0..poly.len() {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                let at = |y: f64| (((y - min[1]) / step) as usize).min(count - 1);
                let (r0, r1) = (at(a.y.min(b.y)), at(a.y.max(b.y)));
                for r in &mut rows[r0..=r1] {
                    r.push(([a.x, a.y], [b.x, b.y]));
                }
            }
        }
        Edges {
            lo: min[1],
            step,
            rows,
            min,
            max,
        }
    }
    fn row(&self, y: f64) -> Option<usize> {
        let r = (y - self.lo) / self.step;
        (r >= 0.0 && !self.rows.is_empty() && y <= self.max[1])
            .then(|| (r as usize).min(self.rows.len() - 1))
    }
    pub fn holds(&self, p: P) -> bool {
        let Some(r) = self.row(p[1]) else {
            return false;
        };
        let mut inside = false;
        for (a, b) in &self.rows[r] {
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            {
                inside = !inside;
            }
        }
        inside
    }
    /// The nearest place on the outline, if one is within `far`.
    pub fn nearest(&self, p: P, far: f64) -> Option<P> {
        if self.rows.is_empty() {
            return None;
        }
        let top = self.rows.len() - 1;
        let at = |y: f64| (((y - self.lo) / self.step).max(0.0) as usize).min(top);
        let mut best: Option<(f64, P)> = None;
        for r in &self.rows[at(p[1] - far)..=at(p[1] + far)] {
            for (a, b) in r {
                let d = [b[0] - a[0], b[1] - a[1]];
                let l = d[0] * d[0] + d[1] * d[1];
                let t = if l < 1e-18 {
                    0.0
                } else {
                    (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0)
                };
                let q = mix(*a, *b, t);
                let far_off = dist(p, q);
                if far_off <= far && best.is_none_or(|b| far_off < b.0) {
                    best = Some((far_off, q));
                }
            }
        }
        best.map(|b| b.1)
    }
    /// Where on a straight line it crosses the outline, 0 to 1, in order.
    fn cuts(&self, a: P, b: P) -> Vec<f64> {
        let mut out = Vec::new();
        if self.rows.is_empty() {
            return out;
        }
        let top = self.rows.len() - 1;
        let at = |y: f64| (((y - self.lo) / self.step).max(0.0) as usize).min(top);
        let (lo, hi) = (a[1].min(b[1]), a[1].max(b[1]));
        if hi < self.min[1] || lo > self.max[1] {
            return out;
        }
        let d = [b[0] - a[0], b[1] - a[1]];
        for r in &self.rows[at(lo)..=at(hi)] {
            for (c, e) in r {
                // Which side of the line each end is on; a touch counts once.
                let side = |p: &P| d[0] * (p[1] - a[1]) - d[1] * (p[0] - a[0]);
                let (s, t) = (side(c), side(e));
                if (s > 0.0) == (t > 0.0) {
                    continue;
                }
                let q = mix(*c, *e, s / (s - t));
                let l = d[0] * d[0] + d[1] * d[1];
                let k = ((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / l.max(1e-18);
                if (0.0..=1.0).contains(&k) {
                    out.push(k);
                }
            }
        }
        out.sort_by(f64::total_cmp);
        out.dedup_by(|x, y| (*x - *y).abs() < 1e-9);
        out
    }
    /// The parts of a line inside the outline, or outside it.
    pub fn clip(&self, line: &[P], inside: bool) -> Vec<Vec<P>> {
        let mut out: Vec<Vec<P>> = Vec::new();
        let mut now: Vec<P> = Vec::new();
        for w in line.windows(2) {
            let mut ks = vec![0.0];
            ks.extend(self.cuts(w[0], w[1]));
            ks.push(1.0);
            for k in ks.windows(2) {
                if k[1] - k[0] < 1e-9 {
                    continue;
                }
                let (a, b) = (mix(w[0], w[1], k[0]), mix(w[0], w[1], k[1]));
                if self.holds(mix(a, b, 0.5)) == inside {
                    if now.is_empty() {
                        now.push(a);
                    }
                    now.push(b);
                } else if !now.is_empty() {
                    out.push(std::mem::take(&mut now));
                }
            }
        }
        if !now.is_empty() {
            out.push(now);
        }
        // A closed line that was cut starts and ends in the middle of a stretch.
        if out.len() > 1 && line.first() == line.last() {
            let (first, last) = (out[0][0], *out[out.len() - 1].last().unwrap());
            if first == line[0] && last == line[0] {
                let mut l = out.pop().unwrap();
                l.extend(out[0].iter().skip(1));
                out[0] = l;
            }
        }
        out
    }
}

/// Points of an outline no further than `step` apart.
fn dense(poly: &[Vec2], step: f64) -> Vec<P> {
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (a, b) = ([a.x, a.y], [b.x, b.y]);
        let n = (dist(a, b) / step).ceil().max(1.0) as usize;
        out.extend((0..n).map(|k| mix(a, b, k as f64 / n as f64)));
    }
    out
}

fn turn(a: P, b: P, c: P) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
/// Whether `d` lies inside the circle through a, b and c (counter-clockwise).
fn in_circle(a: P, b: P, c: P, d: P) -> bool {
    let r = |p: P| {
        let (x, y) = (p[0] - d[0], p[1] - d[1]);
        [x, y, x * x + y * y]
    };
    let (a, b, c) = (r(a), r(b), r(c));
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
        + a[2] * (b[0] * c[1] - b[1] * c[0])
        > 1e-12
}

/// The middle lines of narrow places, each with the width that fills it.
///
/// This is the chordal axis (L. Prasad, "Morphological analysis of shapes",
/// CNLS Newsletter 139, 1997): cut the shape into Delaunay triangles between
/// points on its outline and join the middles of the inner edges.
pub fn middles(c: &CrossSection, least: f64, most: f64) -> Vec<(Vec<P>, f64)> {
    let mut out = Vec::new();
    for part in c.decompose() {
        let area = part.area();
        if area < least * least {
            continue;
        }
        let rings: Vec<Vec<P>> = (part.to_polygons().iter())
            .map(|p| dense(p, (most * 0.4).max(0.12)))
            .collect();
        let lines = trace(&rings, least);
        let total: f64 = lines.iter().map(|l| long(l)).sum();
        // As wide as it takes to fill the place exactly.
        let w = area / (total + least).max(1e-9);
        if total < 2.0 * least || w < least * 0.5 {
            continue;
        }
        for l in lines {
            out.push((l, w.clamp(least, most)));
        }
    }
    out
}

fn trace(rings: &[Vec<P>], least: f64) -> Vec<Vec<P>> {
    let pts: Vec<P> = rings.iter().flatten().copied().collect();
    let polys: Vec<Vec<Vec2>> = (rings.iter())
        .map(|r| r.iter().map(|p| Vec2::new(p[0], p[1])).collect())
        .collect();
    let mut tris: Vec<[usize; 3]> = manifold_rust::polygon::triangulate(&polys, 1e-9, false)
        .iter()
        .map(|t| [t.x as usize, t.y as usize, t.z as usize])
        .filter(|t| t.iter().all(|i| *i < pts.len()))
        .collect();
    // The outline's own edges stay; every other one may flip to its better
    // diagonal until all circles are empty (Lawson).
    let mut rim = std::collections::HashSet::new();
    let mut at = 0;
    for r in rings {
        for i in 0..r.len() {
            let (a, b) = (at + i, at + (i + 1) % r.len());
            rim.insert((a.min(b), a.max(b)));
        }
        at += r.len();
    }
    let key = |a: usize, b: usize| (a.min(b), a.max(b));
    for _ in 0..40 {
        let mut by: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (i, t) in tris.iter().enumerate() {
            for k in 0..3 {
                by.entry(key(t[k], t[(k + 1) % 3])).or_default().push(i);
            }
        }
        let mut edges: Vec<_> = by.into_iter().filter(|e| e.1.len() == 2).collect();
        edges.sort_unstable_by_key(|e| e.0);
        let mut touched = vec![false; tris.len()];
        let mut any = false;
        for ((a, b), two) in edges {
            let (i, j) = (two[0], two[1]);
            if rim.contains(&(a, b)) || touched[i] || touched[j] {
                continue;
            }
            let other = |t: [usize; 3]| t.into_iter().find(|v| *v != a && *v != b);
            let (Some(c), Some(d)) = (other(tris[i]), other(tris[j])) else {
                continue;
            };
            let (a, b) = if turn(pts[a], pts[b], pts[c]) > 0.0 {
                (a, b)
            } else {
                (b, a)
            };
            if in_circle(pts[a], pts[b], pts[c], pts[d])
                && turn(pts[c], pts[a], pts[d]) > 1e-14
                && turn(pts[d], pts[b], pts[c]) > 1e-14
            {
                tris[i] = [c, a, d];
                tris[j] = [d, b, c];
                touched[i] = true;
                touched[j] = true;
                any = true;
            }
        }
        if !any {
            break;
        }
    }
    // Middles of inner edges are the nodes; triangles join them.
    let mut nodes: Vec<P> = Vec::new();
    let mut ids: HashMap<(usize, usize), usize> = HashMap::new();
    let mut next: Vec<Vec<usize>> = Vec::new();
    for t in &tris {
        let inner: Vec<_> = (0..3)
            .map(|k| key(t[k], t[(k + 1) % 3]))
            .filter(|e| !rim.contains(e))
            .collect();
        let mut own: Vec<usize> = Vec::new();
        for e in inner {
            let n = *ids.entry(e).or_insert_with(|| {
                nodes.push(mix(pts[e.0], pts[e.1], 0.5));
                next.push(Vec::new());
                nodes.len() - 1
            });
            own.push(n);
        }
        if own.len() == 3 {
            let m = t.iter().fold([0.0; 2], |s, i| {
                [s[0] + pts[*i][0] / 3.0, s[1] + pts[*i][1] / 3.0]
            });
            nodes.push(m);
            next.push(Vec::new());
            let c = nodes.len() - 1;
            for n in own {
                next[n].push(c);
                next[c].push(n);
            }
        } else if let [a, b] = own[..] {
            next[a].push(b);
            next[b].push(a);
        }
    }
    prune(&nodes, &mut next, 2.0 * least);
    // Walk every stretch between ends and forks once.
    let mut used = std::collections::HashSet::new();
    let mut lines = Vec::new();
    let walk = |from: usize, to: usize, used: &mut std::collections::HashSet<_>| {
        let mut line = vec![nodes[from], nodes[to]];
        used.insert(key(from, to));
        let (mut was, mut now) = (from, to);
        while next[now].len() == 2 {
            let on = if next[now][0] == was {
                next[now][1]
            } else {
                next[now][0]
            };
            if !used.insert(key(now, on)) {
                break;
            }
            line.push(nodes[on]);
            (was, now) = (now, on);
        }
        line
    };
    for round in 0..2 {
        for n in 0..nodes.len() {
            if next[n].is_empty() || (round == 0 && next[n].len() == 2) {
                continue;
            }
            for m in next[n].clone() {
                if !used.contains(&key(n, m)) {
                    lines.push(smooth(&walk(n, m, &mut used)));
                }
            }
        }
    }
    lines
}

/// Take off the short whiskers that run into every corner.
fn prune(nodes: &[P], next: &mut [Vec<usize>], short: f64) {
    for _ in 0..3 {
        let mut any = false;
        for n in 0..next.len() {
            if next[n].len() != 1 {
                continue;
            }
            let (mut path, mut len) = (vec![n], 0.0);
            let (mut was, mut now) = (n, next[n][0]);
            loop {
                len += dist(nodes[was], nodes[now]);
                if len > short || next[now].len() != 2 {
                    break;
                }
                path.push(now);
                if path.len() > next.len() {
                    break;
                }
                let on = if next[now][0] == was {
                    next[now][1]
                } else {
                    next[now][0]
                };
                (was, now) = (now, on);
            }
            if len <= short && next[now].len() > 2 {
                for p in &path {
                    next[*p].clear();
                }
                next[now].retain(|x| !path.contains(x));
                any = true;
            }
        }
        if !any {
            return;
        }
    }
}

/// The zigzag between the two sides goes, and so do points on a straight line.
fn smooth(l: &[P]) -> Vec<P> {
    let closed = l.len() > 3 && l.first() == l.last();
    let n = l.len();
    let mut s: Vec<P> = (0..n)
        .map(|i| {
            if (i == 0 || i + 1 == n) && !closed {
                return l[i];
            }
            let a = l[if i == 0 { n - 2 } else { i - 1 }];
            let b = l[if i + 1 == n { 1 } else { i + 1 }];
            [
                (a[0] + 2.0 * l[i][0] + b[0]) / 4.0,
                (a[1] + 2.0 * l[i][1] + b[1]) / 4.0,
            ]
        })
        .collect();
    s = thin_out(&s, 0.02);
    s
}

/// Leaves out points that are within `off` of the line without them
/// (Ramer, Douglas and Peucker).
pub fn thin_out(l: &[P], off: f64) -> Vec<P> {
    if l.len() < 3 {
        return l.to_vec();
    }
    let mut keep = vec![false; l.len()];
    keep[0] = true;
    keep[l.len() - 1] = true;
    let mut todo = vec![(0, l.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let (mut worst, mut at) = (off, 0);
        for i in a + 1..b {
            let base = dist(l[a], l[b]);
            let d = if base < 1e-9 {
                dist(l[a], l[i])
            } else {
                turn(l[a], l[b], l[i]).abs() / base
            };
            if d > worst {
                (worst, at) = (d, i);
            }
        }
        if at > 0 {
            keep[at] = true;
            todo.push((a, at));
            todo.push((at, b));
        }
    }
    l.iter().zip(keep).filter(|k| k.1).map(|k| *k.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_cut_at_the_outline() {
        let ring = rect([0.0, 0.0], [10.0, 10.0]).difference(&rect([4.0, 4.0], [6.0, 6.0]));
        let e = Edges::new(&ring);
        let l = e.clip(&[[-5.0, 5.0], [15.0, 5.0]], true);
        let total: f64 = l.iter().map(|l| long(l)).sum();
        assert_eq!(l.len(), 2);
        assert!((total - 8.0).abs() < 1e-9);
        let out: f64 = (e.clip(&[[-5.0, 5.0], [15.0, 5.0]], false).iter())
            .map(|l| long(l))
            .sum();
        assert!((out - 12.0).abs() < 1e-9);
        assert!(e.holds([1.0, 1.0]) && !e.holds([5.0, 5.0]) && !e.holds([11.0, 5.0]));
        // A loop half inside comes out as one piece, not two.
        let l = Edges::new(&rect([0.0, 0.0], [10.0, 10.0])).clip(
            &[[5.0, 5.0], [15.0, 5.0], [15.0, 8.0], [5.0, 8.0], [5.0, 5.0]],
            true,
        );
        assert_eq!(l.len(), 1);
    }

    #[test]
    fn a_narrow_strip_becomes_one_line_of_its_width() {
        let m = middles(&rect([0.0, 0.0], [20.0, 0.5]), 0.2, 0.9);
        assert_eq!(m.len(), 1);
        assert!((m[0].1 - 0.5).abs() < 0.03, "{}", m[0].1);
        assert!(m[0].0.iter().all(|p| (p[1] - 0.25).abs() < 0.13));
        assert!(long(&m[0].0) > 18.5);
        // A thin tube is one closed line.
        let tube = circle([0.0, 0.0], 5.0).difference(&circle([0.0, 0.0], 4.5));
        let m = middles(&tube, 0.2, 0.9);
        let l: f64 = m.iter().map(|l| long(&l.0)).sum();
        assert!((l - 29.8).abs() < 0.8, "{l}");
        // A cross keeps all four arms.
        let x = rect([-10.0, -0.25], [10.0, 0.25]).union(&rect([-0.25, -10.0], [0.25, 10.0]));
        let l: f64 = middles(&x, 0.2, 0.9).iter().map(|l| long(&l.0)).sum();
        assert!((l - 40.0).abs() < 2.5, "{l}");
    }
}
