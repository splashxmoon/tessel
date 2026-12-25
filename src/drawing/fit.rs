//! Runs of points turned back into the lines and arcs they stand for, and
//! doubles taken out of a finished view.
use super::P3;
use super::vec::{cross, dot, len, sub, unit};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

pub type P2 = [f64; 2];

/// A circle in space: its middle, two directions across it, and its radius.
#[derive(Clone, Debug)]
pub struct Round {
    pub c: P3,
    pub u: P3,
    pub v: P3,
    pub n: P3,
    pub r: f64,
}
impl Round {
    pub fn angle(&self, p: P3) -> f64 {
        let d = sub(p, self.c);
        dot(d, self.v).atan2(dot(d, self.u))
    }
}

#[derive(Clone, Debug)]
pub enum Kind {
    Line,
    Arc(Round),
    Free,
}
/// Points `from` to `to` of a run, both included.
#[derive(Clone, Debug)]
pub struct Piece {
    pub from: usize,
    pub to: usize,
    pub kind: Kind,
}

/// The circle through three points.
fn through(a: P3, b: P3, c: P3) -> Option<Round> {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let n = cross(ab, ac);
    let nn = dot(n, n);
    if nn < 1e-18 * dot(ab, ab) * dot(ac, ac) || nn < 1e-24 {
        return None;
    }
    let (p, q) = (dot(ab, ab), dot(ac, ac));
    let (x, y) = (cross(n, ab), cross(ac, n));
    let o = [0, 1, 2].map(|k| (y[k] * p + x[k] * q) / (2.0 * nn));
    let r = len(o);
    let c = [0, 1, 2].map(|k| a[k] + o[k]);
    let n = unit(n);
    let u = unit(sub(a, c));
    Some(Round {
        c,
        u,
        v: cross(n, u),
        n,
        r,
    })
}

fn is_line(p: &[P3], tol: f64) -> bool {
    let (a, b) = (p[0], p[p.len() - 1]);
    let d = sub(b, a);
    let l = len(d);
    if l < 1e-12 {
        return p.len() < 3;
    }
    let mut last = -tol;
    p.iter().all(|q| {
        let e = sub(*q, a);
        let t = dot(e, d) / l;
        // Doubling back is not a line.
        let on = len(cross(e, d)) / l <= tol && t >= last - tol;
        last = t;
        on
    })
}

/// The circle a run lies on, and how far round it goes.
fn is_arc(p: &[P3], tol: f64) -> Option<(Round, f64)> {
    if p.len() < 4 {
        return None;
    }
    let shut = len(sub(p[0], p[p.len() - 1])) < 1e-9;
    let n = p.len() - 1;
    let k = if shut {
        [0, n / 3, 2 * n / 3]
    } else {
        [0, n / 2, n]
    };
    let c = through(p[k[0]], p[k[1]], p[k[2]])?;
    let round = p.iter().all(|q| {
        let d = sub(*q, c.c);
        (len(d) - c.r).abs() <= tol && dot(d, c.n).abs() <= tol
    });
    if !round {
        return None;
    }
    // Points at both ends of a long straight fit a wide circle too: a step
    // that stands far off it needs others like it.
    let steps: Vec<f64> = p.windows(2).map(|w| len(sub(w[1], w[0]))).collect();
    let most = steps.iter().copied().fold(0.0, f64::max);
    let stands = most * most / (8.0 * c.r);
    if stands > 2.0 * tol && steps.iter().filter(|s| **s > 0.5 * most).count() < 3 {
        return None;
    }
    // Always onwards round the circle, in steps no polygon would have.
    let mut sweep = 0.0;
    for w in p.windows(2) {
        let mut d = c.angle(w[1]) - c.angle(w[0]);
        if d < -PI {
            d += TAU;
        }
        if !(-tol / c.r..=0.7).contains(&d) {
            return None;
        }
        sweep += d;
    }
    (sweep > 0.0 && sweep < TAU + 1e-6).then_some((c, sweep))
}

/// The longest stretch from `i` that passes a test, at least `least` long.
fn longest(n: usize, i: usize, least: usize, ok: &dyn Fn(usize) -> bool) -> usize {
    if i + least >= n || !ok(i + least) {
        return i;
    }
    let (mut good, mut step) = (i + least, 1);
    while good + step < n && ok(good + step) {
        good += step;
        step *= 2;
    }
    while step > 0 {
        if good + step < n && ok(good + step) {
            good += step;
        }
        step /= 2;
    }
    good
}

/// Breaks a run into lines, arcs and what is neither. `loose` is how far the
/// cut end of a faceted arc may lie inside its circle.
pub fn segment(p: &[P3], tol: f64, loose: f64) -> Vec<Piece> {
    // Points a hair apart are one corner that was rounded twice.
    let mut keep: Vec<usize> = Vec::with_capacity(p.len());
    for i in 0..p.len() {
        if keep
            .last()
            .is_none_or(|l| len(sub(p[i], p[*l])) > 2.0 * tol)
        {
            keep.push(i);
        }
    }
    if keep.len() == p.len() || keep.len() < 3 {
        return pieces(p, tol, loose);
    }
    if keep[keep.len() - 1] != p.len() - 1 {
        keep.pop();
        keep.push(p.len() - 1);
    }
    let q: Vec<P3> = keep.iter().map(|i| p[*i]).collect();
    pieces(&q, tol, loose)
        .into_iter()
        .map(|s| Piece {
            from: keep[s.from],
            to: keep[s.to],
            kind: s.kind,
        })
        .collect()
}

fn pieces(p: &[P3], tol: f64, loose: f64) -> Vec<Piece> {
    let n = p.len();
    let mut out: Vec<Piece> = Vec::new();
    let mut i = 0;
    while i + 1 < n {
        let line = longest(n, i, 1, &|j| is_line(&p[i..=j], tol));
        // Finely cut ones may need more points before they show as round.
        let round = |j: usize| is_arc(&p[i..=j], tol).is_some();
        let arc = [3, 12, 40]
            .iter()
            .map(|least| longest(n, i, *least, &round))
            .find(|j| *j > i);
        // Too short a stretch of a circle is no arc.
        let arc = arc
            .filter(|j| *j > line)
            .and_then(|j| Some((j, is_arc(&p[i..=j], tol)?)))
            .filter(|(_, (_, sweep))| *sweep > 0.2);
        if let Some((arc, (mut c, _))) = arc {
            let step = len(sub(p[i + 1], p[i])).max(len(sub(p[arc], p[arc - 1])));
            let near = |q: P3, by: f64| {
                let d = sub(q, c.c);
                (len(d) - c.r).abs() <= loose && dot(d, c.n).abs() <= tol && by <= step * 1.01
            };
            let (mut from, mut to) = (i, arc);
            // Where a facet was cut, its end lies on the chord.
            if to + 1 < n && near(p[to + 1], len(sub(p[to + 1], p[to]))) {
                to += 1;
            }
            if let Some(l) = out.last()
                && l.to == from
                && l.to - l.from == 1
                && !matches!(l.kind, Kind::Arc(_))
                && near(p[l.from], len(sub(p[l.from], p[from])))
            {
                from = l.from;
                out.pop();
            }
            c.u = unit(sub(p[i], c.c));
            c.v = cross(c.n, c.u);
            out.push(Piece {
                from,
                to,
                kind: Kind::Arc(c),
            });
            i = to;
        } else if line > i + 1 || n - i == 2 {
            out.push(Piece {
                from: i,
                to: line,
                kind: Kind::Line,
            });
            i = line;
        } else {
            out.push(Piece {
                from: i,
                to: i + 1,
                kind: Kind::Line,
            });
            i += 1;
        }
    }
    // Short steps in a row that turn gently make up one curve.
    let mut done: Vec<Piece> = Vec::with_capacity(out.len());
    for s in out {
        if let Some(l) = done.last_mut()
            && matches!(s.kind, Kind::Line)
            && s.to - s.from == 1
            && !matches!(l.kind, Kind::Arc(_))
            && (matches!(l.kind, Kind::Free) || l.to - l.from == 1)
            && l.to == s.from
            && l.to > 0
        {
            let (a, b) = (sub(p[l.to], p[l.to - 1]), sub(p[s.to], p[s.from]));
            let (la, lb) = (len(a), len(b));
            if dot(a, b) > 0.8 * la * lb && la.max(lb) < 12.0 * la.min(lb) {
                l.to = s.to;
                l.kind = Kind::Free;
                continue;
            }
        }
        done.push(s);
    }
    whole(p, done, tol)
}

/// Arcs that go on from each other round the same circle are one, though the
/// points of each lie a hair to its own side.
fn whole(p: &[P3], l: Vec<Piece>, tol: f64) -> Vec<Piece> {
    let arc = |s: &Piece| matches!(s.kind, Kind::Arc(_));
    let mut out: Vec<Piece> = Vec::with_capacity(l.len());
    for s in l {
        out.push(s);
        // Two arcs, with or without one odd step between them.
        for back in [2, 3] {
            let n = out.len();
            if n < back || !arc(&out[n - 1]) || !arc(&out[n - back]) {
                continue;
            }
            if back == 3 && out[n - 2].to - out[n - 2].from > 1 {
                continue;
            }
            let (from, to) = (out[n - back].from, out[n - 1].to);
            if let Some((mut c, _)) = is_arc(&p[from..=to], 3.0 * tol) {
                c.u = unit(sub(p[from], c.c));
                c.v = cross(c.n, c.u);
                out.truncate(n - back);
                out.push(Piece {
                    from,
                    to,
                    kind: Kind::Arc(c),
                });
            }
        }
    }
    out
}

/// The same for a run whose end meets its start; may turn the points so that
/// no piece is split where the run happens to begin.
pub fn segment_loop(p: &mut Vec<P3>, tol: f64, loose: f64) -> (Vec<Piece>, usize) {
    let s = segment(p, tol, loose);
    if s.len() < 2 {
        return (s, 0);
    }
    let by = s[0].to;
    p.pop();
    p.rotate_left(by);
    p.push(p[0]);
    (segment(p, tol, loose), by)
}

/// What a view is made of. Angles in radians, arcs anticlockwise.
#[derive(Clone, Debug)]
pub enum Shape {
    Line(P2, P2),
    Arc(P2, f64, f64, f64),
    /// Middle, half the long axis, short over long, start and sweep.
    Ellipse(P2, P2, f64, f64, f64),
    Poly(Vec<P2>),
}
impl Shape {
    pub fn at(&self, t: f64) -> P2 {
        match self {
            Shape::Line(a, b) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t],
            Shape::Arc(c, r, s, w) => {
                let a = s + w * t;
                [c[0] + r * a.cos(), c[1] + r * a.sin()]
            }
            Shape::Ellipse(c, m, k, s, w) => {
                let (y, x) = (s + w * t).sin_cos();
                [
                    c[0] + m[0] * x - m[1] * k * y,
                    c[1] + m[1] * x + m[0] * k * y,
                ]
            }
            Shape::Poly(p) => {
                let x = t * (p.len() - 1) as f64;
                let i = (x as usize).min(p.len() - 2);
                let f = x - i as f64;
                [0, 1].map(|k| p[i][k] + (p[i + 1][k] - p[i][k]) * f)
            }
        }
    }
    pub fn steps(&self) -> usize {
        match self {
            Shape::Line(..) => 1,
            Shape::Poly(p) => p.len() - 1,
            Shape::Arc(_, _, _, w) | Shape::Ellipse(_, _, _, _, w) => {
                (w.abs() / 0.1).ceil().max(2.0) as usize
            }
        }
    }
    pub fn points(&self) -> Vec<P2> {
        let n = self.steps();
        (0..=n).map(|i| self.at(i as f64 / n as f64)).collect()
    }
    pub fn length(&self) -> f64 {
        self.points()
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum()
    }
    pub fn shift(&mut self, d: P2) {
        let go = |p: &mut P2| {
            p[0] += d[0];
            p[1] += d[1];
        };
        match self {
            Shape::Line(a, b) => {
                go(a);
                go(b);
            }
            Shape::Arc(c, ..) | Shape::Ellipse(c, ..) => go(c),
            Shape::Poly(p) => p.iter_mut().for_each(go),
        }
    }
}

/// What is left of `a..b` once some stretches are taken away.
pub fn less(a: f64, b: f64, gone: &mut [(f64, f64)], small: f64) -> Vec<(f64, f64)> {
    gone.sort_by(|x, y| x.0.total_cmp(&y.0));
    let (mut out, mut at) = (Vec::new(), a);
    for (s, e) in gone.iter() {
        if *s > at + small && at < b {
            out.push((at, s.min(b)));
        }
        at = at.max(*e);
    }
    if b > at + small {
        out.push((at, b));
    }
    out
}

/// Keeps each line and arc once; the first to come wins.
pub struct Once {
    tol: f64,
    lines: HashMap<(i64, i64), Vec<(P2, P2)>>,
    arcs: HashMap<(i64, i64), Vec<Shape>>,
    near: HashMap<(i64, i64), Vec<(P2, P2)>>,
    cell: f64,
}
impl Once {
    pub fn new(tol: f64, size: f64) -> Once {
        Once {
            tol,
            lines: HashMap::new(),
            arcs: HashMap::new(),
            near: HashMap::new(),
            cell: (size / 300.0).max(tol * 4.0),
        }
    }

    pub fn add(&mut self, s: Shape) -> Vec<Shape> {
        match &s {
            Shape::Line(a, b) => self.line(*a, *b),
            Shape::Arc(..) | Shape::Ellipse(..) => self.arc(s),
            Shape::Poly(_) => vec![s],
        }
    }

    fn line(&mut self, a: P2, b: P2) -> Vec<Shape> {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0].hypot(d[1]);
        if l < self.tol {
            return vec![];
        }
        let mut u = [d[0] / l, d[1] / l];
        if u[0] < -1e-9 || (u[0].abs() <= 1e-9 && u[1] < 0.0) {
            u = [-u[0], -u[1]];
        }
        let rho = u[0] * a[1] - u[1] * a[0];
        // Coarse in angle, since the ends decide; fine in distance.
        let key = |t: f64, r: f64| ((t / 0.02).round() as i64, (r / self.cell).floor() as i64);
        let k = key(u[1].atan2(u[0]), rho);
        let on = |p: P2| (p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1];
        let off = |p: P2| ((p[0] - a[0]) * u[1] - (p[1] - a[1]) * u[0]).abs();
        let mut gone = Vec::new();
        for i in -1..=1 {
            for j in -1..=1 {
                for (p, q) in self.lines.get(&(k.0 + i, k.1 + j)).into_iter().flatten() {
                    if off(*p) <= self.tol && off(*q) <= self.tol {
                        let (x, y) = (on(*p), on(*q));
                        gone.push((x.min(y), x.max(y)));
                    }
                }
            }
        }
        // Straight up and straight down are neighbours too.
        if k.0.abs() >= 77 {
            for j in -1..=1 {
                for i in -1..=1 {
                    let r = key(0.0, -rho).1;
                    for (p, q) in self.lines.get(&(-k.0 + i, r + j)).into_iter().flatten() {
                        if off(*p) <= self.tol && off(*q) <= self.tol {
                            let (x, y) = (on(*p), on(*q));
                            gone.push((x.min(y), x.max(y)));
                        }
                    }
                }
            }
        }
        let (x, y) = (on(a), on(b));
        let (lo, hi) = (x.min(y), x.max(y));
        let place = |t: f64| {
            // The given ends stay exactly as they came.
            if (t - x).abs() < 1e-12 {
                a
            } else if (t - y).abs() < 1e-12 {
                b
            } else {
                [a[0] + u[0] * t, a[1] + u[1] * t]
            }
        };
        let left: Vec<_> = less(lo, hi, &mut gone, self.tol)
            .into_iter()
            .map(|(s, e)| (place(s), place(e)))
            .collect();
        self.lines.entry(k).or_default().extend(&left);
        left.into_iter().map(|(p, q)| Shape::Line(p, q)).collect()
    }

    fn arc(&mut self, s: Shape) -> Vec<Shape> {
        let (c, r, k, from, sweep) = match &s {
            Shape::Arc(c, r, a, w) => (*c, [*r, 0.0], 1.0, *a, *w),
            Shape::Ellipse(c, m, k, a, w) => (*c, *m, *k, *a, *w),
            _ => return vec![s],
        };
        let size = r[0].hypot(r[1]);
        let at = c.map(|x| (x / self.cell).floor() as i64);
        let mut gone = Vec::new();
        for i in -1..=1 {
            for j in -1..=1 {
                for o in self.arcs.get(&(at[0] + i, at[1] + j)).into_iter().flatten() {
                    let (c2, r2, k2, a2, w2) = match o {
                        Shape::Arc(c, r, a, w) => (*c, [*r, 0.0], 1.0, *a, *w),
                        Shape::Ellipse(c, m, k, a, w) => (*c, *m, *k, *a, *w),
                        _ => continue,
                    };
                    let same =
                        |sign: f64| (r[0] - sign * r2[0]).hypot(r[1] - sign * r2[1]) <= self.tol;
                    let turned = !same(1.0);
                    if (c[0] - c2[0]).hypot(c[1] - c2[1]) > self.tol
                        || (k - k2).abs() * size > self.tol
                        || (turned && !same(-1.0))
                    {
                        continue;
                    }
                    let a2 = a2 + if turned { PI } else { 0.0 };
                    let d = ((a2 - from) / TAU).floor() * TAU;
                    for t in [-1.0, 0.0, 1.0] {
                        let s = a2 - d + t * TAU;
                        gone.push((s, s + w2));
                    }
                }
            }
        }
        let small = (self.tol / size.max(1e-9)).min(0.1);
        let left: Vec<Shape> = less(from, from + sweep, &mut gone, small)
            .into_iter()
            .map(|(a, b)| match &s {
                Shape::Arc(c, r, ..) => Shape::Arc(*c, *r, a, b - a),
                _ => Shape::Ellipse(c, r, k, a, b - a),
            })
            .collect();
        self.arcs
            .entry((at[0], at[1]))
            .or_default()
            .extend(left.iter().cloned());
        left
    }

    /// Remember where something drawn runs, for `covered`.
    pub fn mark(&mut self, s: &Shape) {
        for w in s.points().windows(2) {
            let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            let n = (l / self.cell * 2.0).ceil().max(1.0) as usize;
            let mut last = None;
            for i in 0..=n {
                let t = i as f64 / n as f64;
                let k = [0, 1]
                    .map(|j| ((w[0][j] + (w[1][j] - w[0][j]) * t) / self.cell).floor() as i64);
                if last != Some(k) {
                    self.near
                        .entry((k[0], k[1]))
                        .or_default()
                        .push((w[0], w[1]));
                    last = Some(k);
                }
            }
        }
    }

    /// Whether all of it runs along what has been marked.
    pub fn covered(&self, s: &Shape, tol: f64) -> bool {
        let n = (s.steps() * 2).clamp(8, 400);
        (0..=n).all(|i| {
            let p = s.at(i as f64 / n as f64);
            let k = p.map(|x| (x / self.cell).floor() as i64);
            (-1..=1).any(|i| {
                (-1..=1).any(|j| {
                    self.near
                        .get(&(k[0] + i, k[1] + j))
                        .into_iter()
                        .flatten()
                        .any(|(a, b)| apart(p, *a, *b) <= tol)
                })
            })
        })
    }
}

fn apart(p: P2, a: P2, b: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    let t = if l > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - d[0] * t).hypot(p[1] - a[1] - d[1] * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(n: usize, r: f64, to: usize) -> Vec<P3> {
        (0..=to)
            .map(|i| {
                let a = i as f64 * TAU / n as f64;
                [r * a.cos(), r * a.sin(), 5.0]
            })
            .collect()
    }

    #[test]
    fn a_ring_of_points_is_one_circle() {
        let s = segment(&ring(48, 10.0, 48), 1e-6, 0.02);
        assert_eq!(s.len(), 1);
        let Kind::Arc(c) = &s[0].kind else { panic!() };
        assert!((c.r - 10.0).abs() < 1e-9);
    }

    #[test]
    fn a_slot_outline_is_lines_and_arcs() {
        let mut p = ring(48, 10.0, 24);
        p.push([-10.0, -30.0, 5.0]);
        let s = segment(&p, 1e-6, 0.02);
        assert_eq!(s.len(), 2);
        assert!(matches!(s[0].kind, Kind::Arc(_)) && matches!(s[1].kind, Kind::Line));
    }

    #[test]
    fn doubles_go_and_parts_stay() {
        let mut o = Once::new(1e-3, 100.0);
        assert_eq!(o.add(Shape::Line([0.0, 0.0], [0.0, 10.0])).len(), 1);
        assert!(o.add(Shape::Line([0.0, 10.0], [0.0, 2.0])).is_empty());
        let l = o.add(Shape::Line([0.0, 14.0], [0.0, 2.0]));
        assert!(matches!(l[..], [Shape::Line(a, b)] if a[1].min(b[1]) == 10.0));
        assert_eq!(o.add(Shape::Arc([0.0; 2], 5.0, 0.0, PI)).len(), 1);
        let l = o.add(Shape::Arc([0.0; 2], 5.0, 0.0, TAU));
        assert!(
            matches!(l[..], [Shape::Arc(_, _, s, w)] if (s - PI).abs() < 1e-9 && (w - PI).abs() < 1e-9)
        );
    }

    /// A slot whose two halves were each rounded to a thousandth.
    #[test]
    fn a_slot_is_two_arcs_and_two_lines_wherever_it_starts() {
        let at = |x: f64| (x * 1000.0).round() / 1000.0;
        let mut p: Vec<P3> = Vec::new();
        for (cx, cy, from) in [
            (-15.499, 19.65, 0),
            (-15.501, 19.65, 90),
            (-15.501, 13.649, 180),
            (-15.499, 13.649, 270),
        ] {
            for k in 0..=6 {
                let (s, c) = f64::from(from + 15 * k).to_radians().sin_cos();
                let q = [at(cx + 1.7 * c), at(cy + 1.7 * s), 0.0];
                if p.last().is_none_or(|l| *l != q) {
                    p.push(q);
                }
            }
        }
        for start in 0..p.len() {
            let mut q = p.clone();
            q.rotate_left(start);
            q.push(q[0]);
            let (l, _) = segment_loop(&mut q, 1.3e-3, 0.03);
            let arcs = l.iter().filter(|s| matches!(s.kind, Kind::Arc(_))).count();
            assert!(l.len() == 4 && arcs == 2, "from {start}: {l:?}");
        }
    }
}
