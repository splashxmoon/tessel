//! The areas a sketch closes off. Curves that touch or cross make one shape;
//! a shape inside another without touching it is a hole, and one inside that
//! is solid again.
use super::{Geo, Kind, P};
use crate::mesh::facets;
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::Vec2;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

/// Ends nearer than this are the same place, in millimetres.
const SAME: f64 = 1e-4;

/// An end of a line that nothing goes on from.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Open {
    pub at: P,
    /// Whose end it is, such as "side.end".
    pub what: String,
    /// The nearest other loose end, and how far off it is.
    pub near: Option<(String, f64)>,
}
pub struct Areas {
    /// Outlines and the holes in them.
    pub shape: CrossSection,
    pub closed: bool,
    pub open: Vec<Open>,
}

/// A place on the stretch of a smooth curve after point `leg`.
pub fn smooth(p: &[P], closed: bool, leg: usize, t: f64) -> P {
    let n = p.len() as isize;
    let at = |i: isize| -> P {
        if closed {
            p[i.rem_euclid(n) as usize]
        } else if i < 0 {
            [0, 1].map(|k| 2.0 * p[0][k] - p[1][k])
        } else if i >= n {
            let (a, b) = (p[p.len() - 1], p[p.len() - 2]);
            [0, 1].map(|k| 2.0 * a[k] - b[k])
        } else {
            p[i as usize]
        }
    };
    let (i, t2, t3) = (leg as isize, t * t, t * t * t);
    let w = [
        -0.5 * t3 + t2 - 0.5 * t,
        1.5 * t3 - 2.5 * t2 + 1.0,
        -1.5 * t3 + 2.0 * t2 + 0.5 * t,
        0.5 * t3 - 0.5 * t2,
    ];
    let q = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    [0, 1].map(|k| (0..4).map(|j| w[j] * q[j][k]).sum())
}

fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
/// How far round from start to end, anticlockwise.
fn sweep(g: &Geo) -> f64 {
    let [c, s, e] = [g.pts[0], g.pts[1], g.pts[2]];
    let way = |p: P| (p[1] - c[1]).atan2(p[0] - c[0]);
    let t = (way(e) - way(s)).rem_euclid(TAU);
    if t < 1e-9 { TAU } else { t }
}

/// A curve as short straight pieces, with corners where `touch` lies on it.
pub fn flat(g: &Geo, touch: &[P]) -> Vec<P> {
    let round = |c: P, r: f64, from: f64, turn: f64| {
        let n = (f64::from(facets(r)) * turn / TAU).ceil().max(2.0) as i32;
        let mut at: Vec<f64> = (0..=n)
            .map(|i| turn * f64::from(i) / f64::from(n))
            .collect();
        for p in touch {
            if (far(*p, c) - r).abs() < SAME {
                let t = ((p[1] - c[1]).atan2(p[0] - c[0]) - from).rem_euclid(TAU);
                if t < turn {
                    at.push(t);
                }
            }
        }
        at.sort_by(f64::total_cmp);
        at.dedup_by(|b, a| (*b - *a) * r < SAME * 0.5);
        let mut l: Vec<P> = at
            .iter()
            .map(|t| [c[0] + r * (from + t).cos(), c[1] + r * (from + t).sin()])
            .collect();
        for q in &mut l {
            if let Some(p) = touch.iter().find(|p| far(**p, *q) < SAME) {
                *q = *p;
            }
        }
        l
    };
    match g.kind {
        Kind::Point => Vec::new(),
        Kind::Line => g.pts.clone(),
        Kind::Circle => round(g.pts[0], g.r, 0.0, TAU),
        Kind::Arc => {
            let [c, s, e] = [g.pts[0], g.pts[1], g.pts[2]];
            let mut l = round(c, far(c, s), (s[1] - c[1]).atan2(s[0] - c[0]), sweep(g));
            l[0] = s;
            *l.last_mut().unwrap() = e;
            l
        }
        Kind::Ellipse => {
            let [c, m] = [g.pts[0], g.pts[1]];
            let (u, a) = ([m[0] - c[0], m[1] - c[1]], far(c, m));
            let v = [-u[1] / a * g.r, u[0] / a * g.r];
            let n = facets(a.max(g.r));
            let mut l: Vec<P> = (0..=n)
                .map(|i| {
                    let (s, k) = (TAU * f64::from(i) / f64::from(n)).sin_cos();
                    [c[0] + u[0] * k + v[0] * s, c[1] + u[1] * k + v[1] * s]
                })
                .collect();
            weave(&mut l, touch);
            l
        }
        Kind::Spline => {
            let legs = if g.closed {
                g.pts.len()
            } else {
                g.pts.len() - 1
            };
            let steps = if legs == 1 { 1 } else { 16 };
            let mut l = vec![g.pts[0]];
            for leg in 0..legs {
                for k in 1..=steps {
                    l.push(smooth(
                        &g.pts,
                        g.closed,
                        leg,
                        f64::from(k) / f64::from(steps),
                    ));
                }
            }
            weave(&mut l, touch);
            l
        }
    }
}
/// Puts points that lie on a curve into its run of short pieces.
fn weave(l: &mut Vec<P>, touch: &[P]) {
    for p in touch {
        let mut best = (f64::MAX, 0);
        for i in 0..l.len() - 1 {
            let d = from_piece(*p, l[i], l[i + 1]);
            if d.0 < best.0 {
                best = (d.0, i);
            }
        }
        let long = far(l[best.1], l[best.1 + 1]);
        // On the curve itself, the piece is off by no more than its bulge.
        if best.0 < SAME.max(long * 0.03)
            && far(*p, l[best.1]) > SAME
            && far(*p, l[best.1 + 1]) > SAME
        {
            l.insert(best.1 + 1, *p);
        }
    }
}
/// How far from a straight piece, and where along it.
fn from_piece(p: P, a: P, b: P) -> (f64, f64) {
    let u = [b[0] - a[0], b[1] - a[1]];
    let l = u[0] * u[0] + u[1] * u[1];
    let t = if l > 0.0 {
        (((p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1]) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (far(p, [a[0] + u[0] * t, a[1] + u[1] * t]), t)
}

/// Two round or straight things that only brush each other: their short
/// pieces may cross where the curves themselves do not.
fn brush(a: &Geo, b: &Geo) -> bool {
    let round = |g: &Geo| match g.kind {
        Kind::Circle => Some((g.pts[0], g.r)),
        Kind::Arc => Some((g.pts[0], far(g.pts[0], g.pts[1]))),
        _ => None,
    };
    let past = |l: &Geo, c: P, r: f64| {
        let (p, q) = (l.pts[0], l.pts[1]);
        let d = far(p, q).max(1e-12);
        let h = ((q[0] - p[0]) * (c[1] - p[1]) - (q[1] - p[1]) * (c[0] - p[0])) / d;
        h.abs() > r - SAME
    };
    match (round(a), round(b)) {
        (Some((c, r)), Some((d, s))) => {
            let h = far(c, d);
            h > r + s - SAME || h < (r - s).abs() + SAME
        }
        (Some((c, r)), None) if b.kind == Kind::Line => past(b, c, r),
        (None, Some((c, r))) if a.kind == Kind::Line => past(a, c, r),
        _ => false,
    }
}

/// Places that are one, told apart by a grid.
#[derive(Default)]
struct Places {
    at: Vec<P>,
    cells: HashMap<(i64, i64), Vec<usize>>,
}
impl Places {
    fn of(&mut self, p: P) -> usize {
        let cell = p.map(|v| (v / (SAME * 4.0)).floor() as i64);
        for x in cell[0] - 1..=cell[0] + 1 {
            for y in cell[1] - 1..=cell[1] + 1 {
                for i in self.cells.get(&(x, y)).into_iter().flatten() {
                    if far(self.at[*i], p) < SAME {
                        return *i;
                    }
                }
            }
        }
        self.at.push(p);
        self.cells
            .entry((cell[0], cell[1]))
            .or_default()
            .push(self.at.len() - 1);
        self.at.len() - 1
    }
}

/// Everything the outlines of a sketch close off, and where they do not.
pub fn areas(geos: &[Geo]) -> Areas {
    let real: Vec<&Geo> = geos
        .iter()
        .filter(|g| !g.guide && g.kind != Kind::Point)
        .collect();
    let mut ends: Vec<(P, String)> = Vec::new();
    for g in &real {
        let mut end = |p: P, w: &str| ends.push((p, format!("{}.{w}", g.id)));
        match g.kind {
            Kind::Line => {
                end(g.pts[0], "start");
                end(g.pts[1], "end");
            }
            Kind::Arc => {
                end(g.pts[1], "start");
                end(g.pts[2], "end");
            }
            Kind::Spline if !g.closed => {
                end(g.pts[0], "start");
                end(g.pts[g.pts.len() - 1], "end");
            }
            _ => {}
        }
    }
    let touch: Vec<P> = ends.iter().map(|e| e.0).collect();
    let boxed = |l: &[P]| {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in l {
            b = [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ];
        }
        b
    };
    let meet = |a: &[f64; 4], b: &[f64; 4]| {
        a[0] <= b[2] + SAME && b[0] <= a[2] + SAME && a[1] <= b[3] + SAME && b[1] <= a[3] + SAME
    };
    let lines: Vec<Vec<P>> = real
        .iter()
        .map(|g| {
            let mut b = boxed(&g.pts);
            if g.kind != Kind::Line {
                // Loose but safe: nothing on the curve is further out.
                let r = if g.kind == Kind::Spline {
                    far([b[0], b[1]], [b[2], b[3]])
                } else {
                    g.r.max(far(g.pts[0], *g.pts.last().unwrap()))
                };
                b = [b[0] - r, b[1] - r, b[2] + r, b[3] + r];
            }
            let near: Vec<P> = touch
                .iter()
                .copied()
                .filter(|p| meet(&b, &[p[0], p[1], p[0], p[1]]))
                .collect();
            flat(g, &near)
        })
        .collect();
    let boxes: Vec<[f64; 4]> = lines.iter().map(|l| boxed(l)).collect();

    // Cut every curve where another crosses or touches it.
    let mut cuts: Vec<Vec<(usize, f64, P)>> = vec![Vec::new(); lines.len()];
    for a in 0..lines.len() {
        for b in a + 1..lines.len() {
            if !meet(&boxes[a], &boxes[b]) {
                continue;
            }
            let crossing = !brush(real[a], real[b]);
            for i in 0..lines[a].len() - 1 {
                let (p, q) = (lines[a][i], lines[a][i + 1]);
                if !meet(&boxed(&[p, q]), &boxes[b]) {
                    continue;
                }
                for j in 0..lines[b].len() - 1 {
                    let (r, s) = (lines[b][j], lines[b][j + 1]);
                    if !meet(&boxed(&[p, q]), &boxed(&[r, s])) {
                        continue;
                    }
                    let mut corner = false;
                    for e in [r, s] {
                        let (d, t) = from_piece(e, p, q);
                        if d < SAME && (crossing || touch.contains(&e)) {
                            cuts[a].push((i, t, e));
                            corner = true;
                        }
                    }
                    for e in [p, q] {
                        let (d, t) = from_piece(e, r, s);
                        if d < SAME && (crossing || touch.contains(&e)) {
                            cuts[b].push((j, t, e));
                            corner = true;
                        }
                    }
                    if corner || !crossing {
                        continue;
                    }
                    let (u, v, w) = (
                        [q[0] - p[0], q[1] - p[1]],
                        [s[0] - r[0], s[1] - r[1]],
                        [r[0] - p[0], r[1] - p[1]],
                    );
                    let k = u[0] * v[1] - u[1] * v[0];
                    if k == 0.0 {
                        continue;
                    }
                    let t = (w[0] * v[1] - w[1] * v[0]) / k;
                    let z = (w[0] * u[1] - w[1] * u[0]) / k;
                    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&z) {
                        let x = [p[0] + u[0] * t, p[1] + u[1] * t];
                        cuts[a].push((i, t, x));
                        cuts[b].push((j, z, x));
                    }
                }
            }
        }
    }
    let mut places = Places::default();
    let mut edges: HashSet<(usize, usize)> = HashSet::new();
    for (l, cut) in lines.iter().zip(&mut cuts) {
        cut.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap());
        let mut walk: Vec<P> = Vec::new();
        let mut c = cut.iter().peekable();
        for (i, p) in l.iter().enumerate() {
            walk.push(*p);
            while let Some(x) = c.next_if(|x| x.0 == i) {
                walk.push(x.2);
            }
        }
        let ids: Vec<usize> = walk.iter().map(|p| places.of(*p)).collect();
        for w in ids.windows(2) {
            if w[0] != w[1] {
                edges.insert((w[0].min(w[1]), w[0].max(w[1])));
            }
        }
    }
    let n = places.at.len();
    let mut next: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (a, b) in &edges {
        next[*a].push(*b);
        next[*b].push(*a);
    }

    // What ends nowhere is no part of an outline.
    let loose: Vec<(P, String)> = ends
        .iter()
        .filter(|e| next[places.of(e.0)].len() == 1)
        .cloned()
        .collect();
    let open = loose
        .iter()
        .enumerate()
        .map(|(i, (at, what))| Open {
            at: *at,
            what: what.clone(),
            near: loose
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, o)| (o.1.clone(), far(o.0, *at)))
                .min_by(|a, b| a.1.total_cmp(&b.1)),
        })
        .collect();
    let mut stack: Vec<usize> = (0..n).filter(|i| next[*i].len() == 1).collect();
    while let Some(i) = stack.pop() {
        let Some(j) = next[i].pop() else { continue };
        next[j].retain(|k| *k != i);
        if next[j].len() == 1 {
            stack.push(j);
        }
    }

    // Walk round every face, always taking the next turn to the left.
    let way = |a: usize, b: usize| {
        let (p, q) = (places.at[a], places.at[b]);
        (q[1] - p[1]).atan2(q[0] - p[0])
    };
    for i in 0..n {
        next[i].sort_by(|a, b| way(i, *a).total_cmp(&way(i, *b)));
    }
    // Which places hang together.
    let mut group = vec![usize::MAX; n];
    let mut groups = 0;
    for i in 0..n {
        if group[i] != usize::MAX || next[i].is_empty() {
            continue;
        }
        let mut stack = vec![i];
        group[i] = groups;
        while let Some(a) = stack.pop() {
            for b in &next[a] {
                if group[*b] == usize::MAX {
                    group[*b] = groups;
                    stack.push(*b);
                }
            }
        }
        groups += 1;
    }
    let mut faces: Vec<Vec<Vec<P>>> = vec![Vec::new(); groups];
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    for a in 0..n {
        for b in &next[a] {
            let (mut p, mut q) = (a, *b);
            let mut loops = Vec::new();
            while seen.insert((p, q)) {
                loops.push(places.at[p]);
                let l = &next[q];
                let i = l.iter().position(|k| *k == p).unwrap();
                (p, q) = (q, l[(i + l.len() - 1) % l.len()]);
            }
            let area: f64 = (0..loops.len())
                .map(|i| {
                    let (p, q) = (loops[i], loops[(i + 1) % loops.len()]);
                    p[0] * q[1] - q[0] * p[1]
                })
                .sum();
            if area > SAME * SAME {
                faces[group[a]].push(loops);
            }
        }
    }
    let bounds: Vec<[f64; 4]> = faces.iter().map(|f| boxed(&f.concat())).collect();
    let depth = |g: usize| {
        let p = faces[g][0][0];
        let at = [p[0], p[1], p[0], p[1]];
        (0..groups)
            .filter(|h| *h != g && meet(&bounds[*h], &at) && faces[*h].iter().any(|f| within(p, f)))
            .count()
    };
    let mut layers: Vec<Vec<Vec<Vec2>>> = Vec::new();
    for g in 0..groups {
        if faces[g].is_empty() {
            continue;
        }
        let d = depth(g);
        if layers.len() <= d {
            layers.resize(d + 1, Vec::new());
        }
        layers[d].extend(
            faces[g]
                .iter()
                .map(|f| f.iter().map(|p| Vec2::new(p[0], p[1])).collect::<Vec<_>>()),
        );
    }
    let mut shape = CrossSection::from_polygons_fill(Vec::new());
    for (d, l) in layers.into_iter().enumerate() {
        let l = CrossSection::from_polygons_fill(l);
        shape = if d % 2 == 0 {
            shape.union(&l)
        } else {
            shape.difference(&l)
        };
    }
    Areas {
        closed: !shape.is_empty(),
        shape,
        open,
    }
}
fn within(p: P, l: &[P]) -> bool {
    let mut on = false;
    for i in 0..l.len() {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1])
        {
            on = !on;
        }
    }
    on
}

impl Areas {
    /// Where the outline is open, in words.
    pub fn gaps(&self) -> String {
        let at = |p: P| {
            format!(
                "[{}, {}]",
                super::text::number(p[0]),
                super::text::number(p[1])
            )
        };
        let mut out: Vec<String> = Vec::new();
        let mut told: Vec<&str> = Vec::new();
        for o in &self.open {
            if told.contains(&o.what.as_str()) {
                continue;
            }
            told.push(&o.what);
            out.push(match &o.near {
                Some((w, d)) => {
                    told.push(w);
                    format!(
                        "\"{}\" at {} ends {} mm from \"{w}\"",
                        o.what,
                        at(o.at),
                        super::text::number(*d)
                    )
                }
                None => format!("\"{}\" at {} joins nothing", o.what, at(o.at)),
            });
        }
        out.truncate(6);
        out.join("; ")
    }
}
