//! Flat outlines of true lines, arcs and smooth curves, kept beside the many
//! short straight pieces that the mesh is made from.
//!
//! The inside of an outline lies to the left of the way it runs, so a hole
//! runs the other way round. Lines and arcs can be joined, cut, offset and
//! rounded here; smooth curves only where nothing crosses them. Whatever can't
//! be done here is left to be done on the solids (`Area::Join` and the like)
//! or is refused by name. Every result is held against the area of the mesh's
//! own outline (`Flat::beside`), so a slip here can't become a wrong part.
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

pub type P = [f64; 2];

/// Places nearer than this are one, in mm.
const SAME: f64 = 1e-6;
/// Ways that differ by less than this run on smoothly, in radians.
const SMOOTH: f64 = 0.01;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Side {
    Line(P, P),
    /// From `a` to `b` about `c`, anticlockwise for a turn above zero.
    Arc {
        a: P,
        b: P,
        c: P,
        turn: f64,
    },
    /// Smoothly through all of these.
    Curve(Vec<P>),
    /// Smoothly through all of these and back into the first.
    Ring(Vec<P>),
}
pub type Loop = Vec<Side>;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Area {
    /// Closed lines, the inside on their left.
    Plain(Vec<Loop>),
    /// The same, drawn in short straight pieces: what it is that was.
    Pieces(String, Vec<Loop>),
    Join(Vec<Arc<Area>>),
    Cut(Arc<Area>, Arc<Area>),
    Common(Arc<Area>, Arc<Area>),
}

/// A flat outline, or why there is no exact one.
#[derive(Clone, Debug)]
pub struct Flat(pub Result<Arc<Area>, Arc<str>>);

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: P, b: P, k: f64) -> P {
    [a[0] + b[0] * k, a[1] + b[1] * k]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn len(a: P) -> f64 {
    a[0].hypot(a[1])
}
fn far(a: P, b: P) -> f64 {
    len(sub(a, b))
}
fn unit(a: P) -> P {
    let l = len(a).max(1e-300);
    [a[0] / l, a[1] / l]
}
fn right(d: P) -> P {
    [d[1], -d[0]]
}
fn turned(p: P, c: P, by: f64) -> P {
    let (s, k) = by.sin_cos();
    let v = sub(p, c);
    [c[0] + v[0] * k - v[1] * s, c[1] + v[0] * s + v[1] * k]
}
/// From one way to another, by the shorter turn.
fn angle(a: P, b: P) -> f64 {
    cross(a, b).atan2(dot(a, b))
}
/// The way a curve runs at the first of three of its points.
fn starts(p: P, q: P, r: P) -> P {
    let (h, k) = (far(p, q).max(1e-12), far(q, r).max(1e-12));
    let (a, b) = (sub(q, p), sub(r, p));
    let l = h + k;
    unit([0, 1].map(|i| a[i] / h * (l / k) - b[i] / l * (h / k)))
}

impl Side {
    pub fn start(&self) -> P {
        match self {
            Side::Line(a, _) | Side::Arc { a, .. } => *a,
            Side::Curve(l) | Side::Ring(l) => l[0],
        }
    }
    pub fn end(&self) -> P {
        match self {
            Side::Line(_, b) | Side::Arc { b, .. } => *b,
            Side::Curve(l) => l[l.len() - 1],
            Side::Ring(l) => l[0],
        }
    }
    /// A circle about `c`, the inside on its left.
    pub fn circle(c: P, r: f64) -> Side {
        let a = [c[0] + r, c[1]];
        Side::Arc {
            a,
            b: a,
            c,
            turn: TAU,
        }
    }
    /// The way it runs at its start or its end.
    fn way(&self, end: bool) -> P {
        match self {
            Side::Line(a, b) => unit(sub(*b, *a)),
            Side::Arc { a, b, c, turn } => {
                let r = unit(sub(if end { *b } else { *a }, *c));
                let l = [-r[1], r[0]];
                if *turn > 0.0 { l } else { [-l[0], -l[1]] }
            }
            Side::Curve(l) if l.len() == 2 => unit(sub(l[1], l[0])),
            Side::Curve(l) if end => {
                let n = l.len();
                let w = starts(l[n - 1], l[n - 2], l[n - 3]);
                [-w[0], -w[1]]
            }
            Side::Curve(l) => starts(l[0], l[1], l[2]),
            Side::Ring(l) => unit(sub(l[1], l[l.len() - 1])),
        }
    }
    fn reversed(&self) -> Side {
        let back = |l: &[P]| l.iter().rev().copied().collect::<Vec<P>>();
        match self {
            Side::Line(a, b) => Side::Line(*b, *a),
            Side::Arc { a, b, c, turn } => Side::Arc {
                a: *b,
                b: *a,
                c: *c,
                turn: -turn,
            },
            Side::Curve(l) => Side::Curve(back(l)),
            Side::Ring(l) => {
                let mut l = back(l);
                l.rotate_right(1);
                Side::Ring(l)
            }
        }
    }
    /// A place on it, `t` running from 0 to 1. Not for smooth curves.
    fn at(&self, t: f64) -> P {
        match self {
            Side::Line(a, b) => add(*a, sub(*b, *a), t),
            Side::Arc { a, c, turn, .. } => turned(*a, *c, turn * t),
            Side::Curve(l) | Side::Ring(l) => l[(t * (l.len() - 1) as f64) as usize],
        }
    }
    fn between(&self, s: f64, t: f64) -> Side {
        match self {
            Side::Arc { c, turn, .. } => Side::Arc {
                a: self.at(s),
                b: self.at(t),
                c: *c,
                turn: turn * (t - s),
            },
            Side::Line(..) => Side::Line(self.at(s), self.at(t)),
            s => s.clone(),
        }
    }
    fn long(&self) -> f64 {
        match self {
            Side::Line(a, b) => far(*a, *b),
            Side::Arc { a, c, turn, .. } => far(*a, *c) * turn.abs(),
            _ => self.points().windows(2).map(|w| far(w[0], w[1])).sum(),
        }
    }
    /// In short straight pieces, only to look at.
    fn points(&self) -> Vec<P> {
        match self {
            Side::Line(a, b) => vec![*a, *b],
            Side::Arc { turn, .. } => {
                let n = (turn.abs() / 0.1).ceil().max(2.0) as usize;
                (0..=n).map(|i| self.at(i as f64 / n as f64)).collect()
            }
            Side::Curve(l) => l.clone(),
            Side::Ring(l) => l.iter().chain(&l[..1]).copied().collect(),
        }
    }
    /// What it adds to the area on its left.
    fn area(&self) -> f64 {
        match self {
            Side::Line(a, b) => cross(*a, *b) / 2.0,
            Side::Arc { a, b, c, turn } => {
                let r = far(*a, *c);
                (cross(*c, sub(*b, *a)) + r * r * turn) / 2.0
            }
            _ => {
                (self
                    .points()
                    .windows(2)
                    .map(|w| cross(w[0], w[1]))
                    .sum::<f64>())
                    / 2.0
            }
        }
    }
    fn bounds(&self) -> [f64; 4] {
        let l = match self {
            // Loose, but nothing on it is further out.
            Side::Arc { a, c, .. } => {
                let r = far(*a, *c);
                vec![add(*c, [r, r], -1.0), add(*c, [r, r], 1.0)]
            }
            _ => self.points(),
        };
        l.iter()
            .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
                [
                    b[0].min(p[0]),
                    b[1].min(p[1]),
                    b[2].max(p[0]),
                    b[3].max(p[1]),
                ]
            })
    }
    /// How far round `p` it runs.
    fn around(&self, p: P) -> f64 {
        match self {
            Side::Arc { a, c, turn, .. } => {
                let n = (turn.abs() / (PI / 2.0)).ceil().max(1.0) as usize;
                let r = far(*a, *c);
                (0..n)
                    .map(|i| {
                        let (s, e) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
                        let (s, e) = (self.at(s), self.at(e));
                        let t = angle(sub(s, p), sub(e, p));
                        // Between the arc and its chord, it passes on the other side.
                        let beyond = cross(sub(e, s), sub(p, s)) * turn.signum() < 0.0;
                        if beyond && far(p, *c) < r {
                            t + TAU * turn.signum()
                        } else {
                            t
                        }
                    })
                    .sum()
            }
            _ => (self.points().windows(2))
                .map(|w| angle(sub(w[0], p), sub(w[1], p)))
                .sum(),
        }
    }
    /// Where along it `p` lies, if it does.
    fn on(&self, p: P) -> Option<f64> {
        match self {
            Side::Line(a, b) => {
                let (d, l) = (sub(*b, *a), far(*a, *b));
                let t = dot(sub(p, *a), d) / (l * l);
                let off = (cross(d, sub(p, *a)) / l).abs();
                (off < SAME && t * l > -SAME && (t - 1.0) * l < SAME).then(|| t.clamp(0.0, 1.0))
            }
            Side::Arc { a, c, turn, .. } => {
                let r = far(*a, *c);
                if (far(p, *c) - r).abs() > SAME {
                    return None;
                }
                let t = angle(sub(*a, *c), sub(p, *c)) * turn.signum();
                let near = SAME / r;
                let t = if t < -near { t + TAU } else { t.max(0.0) };
                (t < turn.abs() + near).then(|| (t / turn.abs()).min(1.0))
            }
            _ => None,
        }
    }
    fn curvy(&self) -> bool {
        matches!(self, Side::Curve(_) | Side::Ring(_))
    }
}

fn apart(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] > b[2] + SAME || b[0] > a[2] + SAME || a[1] > b[3] + SAME || b[1] > a[3] + SAME
}
fn bounds(l: &Loop) -> [f64; 4] {
    l.iter()
        .map(Side::bounds)
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
}
fn inside(l: &[Loop], p: P) -> bool {
    let t: f64 = l.iter().flatten().map(|s| s.around(p)).sum();
    (t / TAU).round() as i64 > 0
}
pub fn area(l: &[Loop]) -> f64 {
    l.iter().flatten().map(Side::area).sum()
}
fn reversed(l: &Loop) -> Loop {
    l.iter().rev().map(Side::reversed).collect()
}

/// Straight sides from corner to corner, however they run.
pub fn polygon(p: &[P]) -> Loop {
    let n = p.len();
    (0..n)
        .map(|i| (p[i], p[(i + 1) % n]))
        .filter(|(a, b)| far(*a, *b) > SAME)
        .map(|(a, b)| Side::Line(a, b))
        .collect()
}

/// The endless lines and circles that sides lie on.
#[derive(Clone, Copy)]
enum Base {
    Line(P, P),
    Circle(P, f64),
}
fn base(s: &Side) -> Option<Base> {
    match s {
        Side::Line(a, b) => Some(Base::Line(*a, unit(sub(*b, *a)))),
        Side::Arc { a, c, .. } => Some(Base::Circle(*c, far(*a, *c))),
        _ => None,
    }
}
fn cross_line(p: P, d: P, c: P, r: f64) -> Vec<P> {
    let (t, h) = (dot(sub(c, p), d), cross(d, sub(c, p)).abs());
    if h > r + SAME {
        return Vec::new();
    }
    let k = (r * r - h * h).max(0.0).sqrt();
    vec![add(p, d, t - k), add(p, d, t + k)]
}
fn meets(a: Base, b: Base) -> Vec<P> {
    match (a, b) {
        (Base::Line(p, d), Base::Line(q, e)) => {
            let k = cross(d, e);
            if k.abs() < 1e-10 {
                return Vec::new();
            }
            vec![add(p, d, cross(sub(q, p), e) / k)]
        }
        (Base::Line(p, d), Base::Circle(c, r)) | (Base::Circle(c, r), Base::Line(p, d)) => {
            cross_line(p, d, c, r)
        }
        (Base::Circle(c, r), Base::Circle(e, s)) => {
            let l = far(c, e);
            if l < SAME || l > r + s + SAME || l < (r - s).abs() - SAME {
                return Vec::new();
            }
            let d = unit(sub(e, c));
            let t = (l * l + r * r - s * s) / (2.0 * l);
            let h = (r * r - t * t).max(0.0).sqrt();
            let m = add(c, d, t);
            vec![add(m, right(d), h), add(m, right(d), -h)]
        }
    }
}

/// Cuts every side of `l` where one of `by` crosses or touches it. None when
/// a smooth curve is in the way.
fn cut(l: &[Loop], by: &[Loop]) -> Option<Vec<Side>> {
    let mut out = Vec::new();
    let by: Vec<(&Side, [f64; 4])> = by.iter().flatten().map(|s| (s, s.bounds())).collect();
    for s in l.iter().flatten() {
        let b = s.bounds();
        let mut at = vec![0.0, 1.0];
        for (o, _) in by.iter().filter(|(_, o)| !apart(&b, o)) {
            let (Some(x), Some(y)) = (base(s), base(o)) else {
                let (p, q) = (s.points(), o.points());
                let hit = p.windows(2).any(|v| {
                    q.windows(2).any(|w| {
                        let side = |a: P, b: P, c: P| cross(sub(b, a), sub(c, a));
                        side(v[0], v[1], w[0]) * side(v[0], v[1], w[1]) <= 0.0
                            && side(w[0], w[1], v[0]) * side(w[0], w[1], v[1]) <= 0.0
                    })
                });
                if hit {
                    return None;
                }
                continue;
            };
            let mut hits = meets(x, y);
            hits.extend([o.start(), o.end()]);
            at.extend(
                (hits.into_iter())
                    .filter(|p| o.on(*p).is_some())
                    .filter_map(|p| s.on(p)),
            );
        }
        if s.curvy() {
            out.push(s.clone());
            continue;
        }
        at.sort_by(f64::total_cmp);
        let long = s.long();
        at.dedup_by(|b, a| (*b - *a) * long < SAME * 2.0);
        // The last place must stay the end itself.
        *at.last_mut()? = 1.0;
        out.extend(at.windows(2).map(|w| s.between(w[0], w[1])));
    }
    Some(out)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Op {
    Join,
    Cut,
    Common,
}

/// Sides end to end again, those that go on in the same line made one.
fn chained(mut l: Vec<Side>) -> Option<Vec<Loop>> {
    const NEAR: f64 = 1e-5;
    let mut out = Vec::new();
    while let Some(first) = l.pop() {
        let mut ring = vec![first];
        loop {
            let last = ring.last()?;
            let (at, way) = (last.end(), last.way(true));
            if far(at, ring[0].start()) < NEAR {
                break;
            }
            // Where outlines only touch, the sharpest left keeps them apart.
            let next = (0..l.len())
                .filter(|i| far(l[*i].start(), at) < NEAR)
                .max_by(|a, b| {
                    let t = |i: &usize| angle(way, l[*i].way(false));
                    t(a).total_cmp(&t(b))
                })?;
            ring.push(l.swap_remove(next));
        }
        out.push(tidy(ring));
    }
    out.retain(|r| !r.is_empty() && area(std::slice::from_ref(r)).abs() > 1e-9);
    Some(out)
}
fn tidy(l: Loop) -> Loop {
    let one = |a: &Side, b: &Side| match (a, b) {
        (Side::Line(p, q), Side::Line(_, r)) => {
            (angle(sub(*q, *p), sub(*r, *q)).abs() < 1e-7).then_some(Side::Line(*p, *r))
        }
        (
            Side::Arc { a, c, turn, .. },
            Side::Arc {
                b, c: d, turn: t, ..
            },
        ) if far(*c, *d) < SAME && turn * t > 0.0 && (turn + t).abs() < TAU + 1e-9 => {
            Some(Side::Arc {
                a: *a,
                b: *b,
                c: *c,
                turn: turn + t,
            })
        }
        _ => None,
    };
    let mut out: Loop = Vec::new();
    for s in l {
        match out.last().and_then(|p| one(p, &s)) {
            Some(m) => *out.last_mut().unwrap() = m,
            None => out.push(s),
        }
    }
    if out.len() > 1
        && let Some(m) = one(&out[out.len() - 1], &out[0])
    {
        out[0] = m;
        out.pop();
    }
    out
}

/// Two areas made one, by their outlines. None when it can't be done so.
fn combined(a: &[Loop], b: &[Loop], op: Op) -> Option<Vec<Loop>> {
    if a.iter().chain(b).map(Vec::len).sum::<usize>() > 20_000 {
        return None;
    }
    let (boxes_a, boxes_b): (Vec<_>, Vec<_>) = (
        a.iter().map(bounds).collect(),
        b.iter().map(bounds).collect(),
    );
    let mut out = Vec::new();
    // What lies clear of the other needs no work.
    let mut near = |l: &[Loop], own: &[[f64; 4]], other: &[[f64; 4]], keep: bool| {
        let mut near = Vec::new();
        for (r, b) in l.iter().zip(own) {
            if other.iter().all(|o| apart(b, o)) {
                if keep {
                    out.push(r.clone());
                }
            } else {
                near.push(r.clone());
            }
        }
        near
    };
    let x = near(a, &boxes_a, &boxes_b, op != Op::Common);
    let y = near(b, &boxes_b, &boxes_a, op == Op::Join);
    let (pa, pb) = (cut(&x, &y)?, cut(&y, &x)?);
    // Whether a piece runs along the other outline, and the same way.
    let along = |s: &Side, l: &[Loop]| -> Option<bool> {
        if s.curvy() {
            return None;
        }
        let m = s.at(0.5);
        let way = s.between(0.5, 1.0).way(false);
        l.iter().flatten().find_map(|o| {
            let t = o.on(m)?;
            let w = match o {
                Side::Line(..) => o.way(false),
                _ => o.between(t, 1.0 + t).way(false),
            };
            (cross(way, w).abs() < 1e-4).then(|| dot(way, w) > 0.0)
        })
    };
    let mut keep = Vec::new();
    for s in pa {
        let take = match along(&s, &y) {
            Some(same) => same != (op == Op::Cut),
            None => inside(b, s.at(0.5)) == (op == Op::Common),
        };
        if take {
            keep.push(s);
        }
    }
    for s in pb {
        if along(&s, &x).is_none() && inside(a, s.at(0.5)) == (op != Op::Join) {
            keep.push(if op == Op::Cut { s.reversed() } else { s });
        }
    }
    out.extend(chained(keep)?);
    Some(out)
}

/// The line `d` further out, with round corners as the mesh's own offset has.
fn offset(l: &Loop, d: f64) -> Option<Loop> {
    let moved = |s: &Side| -> Option<Side> {
        Some(match s {
            Side::Line(a, b) => {
                let n = right(unit(sub(*b, *a)));
                Side::Line(add(*a, n, d), add(*b, n, d))
            }
            Side::Arc { a, b, c, turn } => {
                let r = far(*a, *c);
                let k = (r + d * turn.signum()) / r;
                if k * r < SAME {
                    return None;
                }
                Side::Arc {
                    a: add(*c, sub(*a, *c), k),
                    b: add(*c, sub(*b, *c), k),
                    c: *c,
                    turn: *turn,
                }
            }
            Side::Curve(p) | Side::Ring(p) => {
                let n = p.len();
                let ring = matches!(s, Side::Ring(_));
                let at = |i: usize| -> P {
                    let w = if i > 0 && i + 1 < n || ring {
                        let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
                        let (h, k) = (far(a, b).max(1e-12), far(b, c).max(1e-12));
                        // The parabola through three points, at the middle one.
                        unit([0, 1].map(|j| {
                            (b[j] - a[j]) / h * (k / (h + k)) + (c[j] - b[j]) / k * (h / (h + k))
                        }))
                    } else {
                        s.way(i > 0)
                    };
                    add(p[i], right(w), d)
                };
                let q: Vec<P> = (0..n).map(at).collect();
                // Bent tighter than the offset, it would fold over.
                let folds = (p.windows(2).zip(q.windows(2)))
                    .any(|(a, b)| dot(sub(a[1], a[0]), sub(b[1], b[0])) <= 0.0);
                if folds {
                    return None;
                }
                if ring { Side::Ring(q) } else { Side::Curve(q) }
            }
        })
    };
    let n = l.len();
    let mut sides: Vec<Side> = l.iter().map(moved).collect::<Option<_>>()?;
    let mut joints: Vec<Option<Side>> = vec![None; n];
    let closed = n == 1 && far(l[0].start(), l[0].end()) < SAME;
    if closed && !matches!(l[0], Side::Curve(_)) {
        return Some(sides);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let (u, v) = (l[i].way(true), l[j].way(false));
        let mut t = angle(u, v);
        if dot(u, v) < -1.0 + 1e-9 {
            // Straight back, as at the end of a line that is made thick.
            t = PI * d.signum();
        }
        let (e, s) = (sides[i].end(), sides[j].start());
        if t.abs() < SMOOTH {
            let m = add(e, sub(s, e), 0.5);
            set(&mut sides[i], m, true);
            set(&mut sides[j], m, false);
        } else if t * d > 0.0 {
            joints[i] = Some(Side::Arc {
                a: e,
                b: s,
                c: l[i].end(),
                turn: t,
            });
        } else {
            let c = l[i].end();
            let m = meets(base(&sides[i])?, base(&sides[j])?)
                .into_iter()
                .min_by(|a, b| far(*a, c).total_cmp(&far(*b, c)))?;
            set(&mut sides[i], m, true);
            set(&mut sides[j], m, false);
        }
    }
    // A side that now runs backwards had no room.
    for (s, o) in sides.iter().zip(l) {
        let fits = match (s, o) {
            (Side::Line(a, b), Side::Line(c, d)) => dot(sub(*b, *a), sub(*d, *c)) > 0.0,
            (Side::Arc { turn, .. }, Side::Arc { turn: t, .. }) => {
                turn * t > 0.0 && turn.abs() <= t.abs() + 1e-6
            }
            _ => true,
        };
        if !fits {
            return None;
        }
    }
    let all = sides.into_iter().zip(joints);
    Some(all.flat_map(|(s, j)| [Some(s), j]).flatten().collect())
}
/// Moves an end of a side along it.
fn set(s: &mut Side, to: P, end: bool) {
    match s {
        Side::Line(a, b) => *(if end { b } else { a }) = to,
        Side::Arc { a, b, c, turn } => {
            let was = if end { *b } else { *a };
            let by = angle(sub(was, *c), sub(to, *c));
            *turn += if end { by } else { -by };
            *(if end { b } else { a }) = to;
        }
        Side::Curve(l) => {
            let k = if end { l.len() - 1 } else { 0 };
            l[k] = to;
        }
        Side::Ring(_) => {}
    }
}

/// The least radius along a smooth ring.
fn tightest(p: &[P]) -> f64 {
    let n = p.len();
    let one = |i: usize| {
        let (a, b, c) = (p[i], p[(i + 1) % n], p[(i + 2) % n]);
        let (u, v) = (sub(b, a), sub(c, a));
        let twice = (u[0] * v[1] - u[1] * v[0]).abs();
        far(a, b) * far(b, c) * far(a, c) / (2.0 * twice).max(1e-12)
    };
    (0..n).map(one).fold(f64::MAX, f64::min)
}

/// Every corner made round, outside and in.
fn rounded(l: &Loop, r: f64) -> Option<Loop> {
    let n = l.len();
    let mut sides = l.clone();
    let mut joints: Vec<Option<Side>> = vec![None; n];
    if n == 1 {
        return match &l[0] {
            // A circle no larger than the round is rounded away, hole or not.
            Side::Arc { a, c, .. } if far(*a, *c) <= r + SAME => Some(Vec::new()),
            // Nor does a smooth ring keep a bend that is tighter.
            Side::Ring(p) if tightest(p) <= r * 1.01 => None,
            _ => Some(sides),
        };
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let t = angle(l[i].way(true), l[j].way(false));
        if t.abs() < SMOOTH {
            continue;
        }
        // The middle of the round lies on the inside of the turn, r from both.
        let d = -r * t.signum();
        let shift = |s: &Side| match base(s)? {
            Base::Line(p, w) => Some(Base::Line(add(p, right(w), d), w)),
            Base::Circle(c, q) => {
                let turn = matches!(s, Side::Arc { turn, .. } if *turn > 0.0);
                let q = if turn { q + d } else { q - d };
                (q > SAME).then_some(Base::Circle(c, q))
            }
        };
        let at = l[i].end();
        let mid = meets(shift(&l[i])?, shift(&l[j])?)
            .into_iter()
            .min_by(|a, b| far(*a, at).total_cmp(&far(*b, at)))?;
        let foot = |s: &Side| match base(s) {
            Some(Base::Line(p, w)) => add(p, w, dot(sub(mid, p), w)),
            Some(Base::Circle(c, q)) => add(c, unit(sub(mid, c)), q),
            None => mid,
        };
        let (a, b) = (foot(&l[i]), foot(&l[j]));
        set(&mut sides[i], a, true);
        set(&mut sides[j], b, false);
        let turn = angle(sub(a, mid), sub(b, mid));
        joints[i] = (turn * t > 0.0).then_some(Side::Arc { a, b, c: mid, turn });
        joints[i].as_ref()?;
    }
    for (s, o) in sides.iter().zip(l) {
        let fits = match (s, o) {
            (Side::Line(a, b), Side::Line(c, d)) => dot(sub(*b, *a), sub(*d, *c)) > -SAME,
            (Side::Arc { turn, .. }, Side::Arc { turn: t, .. }) => turn * t > 0.0,
            _ => true,
        };
        if !fits {
            return None;
        }
    }
    let all = sides.into_iter().zip(joints);
    let out: Loop = all
        .flat_map(|(s, j)| [Some(s), j])
        .flatten()
        .filter(|s| s.long() > SAME)
        .collect();
    Some(out)
}

/// The part to the right of x = 0, which is what a revolve spins.
fn halved(l: &[Loop]) -> Option<Vec<Loop>> {
    let b = l.iter().map(bounds).collect::<Vec<_>>();
    if b.iter().all(|b| b[0] > -SAME) {
        return Some(l.to_vec());
    }
    let (lo, hi) = b
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, c), b| (a.min(b[1]), c.max(b[3])));
    let out = b.iter().map(|b| b[2]).fold(1.0, f64::max) + 1.0;
    let keep = polygon(&[
        [0.0, lo - 1.0],
        [out, lo - 1.0],
        [out, hi + 1.0],
        [0.0, hi + 1.0],
    ]);
    combined(l, &[keep], Op::Common)
}

impl Area {
    /// The names of what was drawn in short straight pieces.
    pub fn pieces(&self, out: &mut Vec<String>) {
        match self {
            Area::Plain(_) => {}
            Area::Pieces(w, _) => {
                if !out.contains(w) {
                    out.push(w.clone());
                }
            }
            Area::Join(l) => l.iter().for_each(|a| a.pieces(out)),
            Area::Cut(a, b) | Area::Common(a, b) => {
                a.pieces(out);
                b.pieces(out);
            }
        }
    }
    fn each(&self, f: &impl Fn(&[Loop]) -> Option<Vec<Loop>>) -> Option<Area> {
        Some(match self {
            Area::Plain(l) => Area::Plain(f(l)?),
            Area::Pieces(w, l) => Area::Pieces(w.clone(), f(l)?),
            Area::Join(l) => Area::Join(
                l.iter()
                    .map(|a| a.each(f).map(Arc::new))
                    .collect::<Option<_>>()?,
            ),
            Area::Cut(a, b) => Area::Cut(Arc::new(a.each(f)?), Arc::new(b.each(f)?)),
            Area::Common(a, b) => Area::Common(Arc::new(a.each(f)?), Arc::new(b.each(f)?)),
        })
    }
    pub fn halved(&self) -> Option<Area> {
        self.each(&halved)
    }
    /// Its outlines, when it is made of nothing else.
    pub fn loops(&self) -> Option<&[Loop]> {
        match self {
            Area::Plain(l) | Area::Pieces(_, l) => Some(l),
            _ => None,
        }
    }
}

/// Outlines with the holes in each: those that run the other way round.
pub fn grouped(l: &[Loop]) -> Vec<(Loop, Vec<Loop>)> {
    let size = |r: &Loop| area(std::slice::from_ref(r));
    let (outer, holes): (Vec<&Loop>, Vec<&Loop>) = l.iter().partition(|r| size(r) > 0.0);
    let mut out: Vec<(Loop, Vec<Loop>)> = outer.iter().map(|r| ((*r).clone(), vec![])).collect();
    for h in holes {
        let p = h[0].at(0.37);
        let around = (0..outer.len())
            .filter(|i| inside(std::slice::from_ref(outer[*i]), p))
            .min_by(|a, b| size(outer[*a]).total_cmp(&size(outer[*b])));
        if let Some(i) = around {
            out[i].1.push(h.clone());
        }
    }
    out
}

impl Flat {
    pub fn lost(why: &str) -> Flat {
        Flat(Err(why.into()))
    }
    pub fn plain(l: Vec<Loop>) -> Flat {
        Flat(Ok(Arc::new(Area::Plain(l))))
    }
    pub fn circle(r: f64) -> Flat {
        Flat::plain(vec![vec![Side::circle([0.0; 2], r)]])
    }
    /// Straight sides, as drawn.
    pub fn polygon(p: &[P]) -> Flat {
        let l = polygon(p);
        let turn = area(std::slice::from_ref(&l)) < 0.0;
        Flat::plain(vec![if turn { reversed(&l) } else { l }])
    }
    /// What only exists as short straight pieces, called `what`.
    pub fn pieces(what: &str, l: &[Vec<P>]) -> Flat {
        let l = l.iter().map(|p| polygon(p)).filter(|l| l.len() > 2);
        Flat(Ok(Arc::new(Area::Pieces(what.into(), l.collect()))))
    }
    pub fn rounded_rect(w: f64, h: f64, r: f64) -> Flat {
        let (x, y) = (w / 2.0, h / 2.0);
        let p = [[-x, -y], [x, -y], [x, y], [-x, y]];
        if r <= 0.0 {
            return Flat::polygon(&p);
        }
        match rounded(&polygon(&p), r) {
            Some(l) => Flat::plain(vec![l]),
            None => Flat::lost("a rounded rectangle whose corners do not fit"),
        }
    }
    /// Outlines that lie clear of each other, as one area.
    pub fn beside_it(&self, o: &Flat) -> Flat {
        match (&self.0, &o.0) {
            (Ok(a), Ok(b)) => match (a.loops(), b.loops()) {
                (Some(a), Some(b)) => Flat::plain([a, b].concat()),
                _ => self.with(o, Op::Join),
            },
            _ => self.with(o, Op::Join),
        }
    }
    /// The same change to every outline, or `why` not.
    fn change(&self, why: &str, f: impl Fn(&Loop) -> Option<Loop>) -> Flat {
        let Ok(a) = &self.0 else { return self.clone() };
        let all = |l: &[Loop]| {
            let mut out = l.iter().map(&f).collect::<Option<Vec<Loop>>>()?;
            out.retain(|l| !l.is_empty());
            Some(out)
        };
        match a.each(&all) {
            Some(a) => Flat(Ok(Arc::new(a))),
            None => Flat::lost(why),
        }
    }
    /// Moved by `d` after `m`, which turns, mirrors or stretches it.
    pub fn placed(&self, m: [P; 2], d: P) -> Flat {
        let go = |p: P| [dot(m[0], p) + d[0], dot(m[1], p) + d[1]];
        let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
        let (x, y) = ([m[0][0], m[1][0]], [m[0][1], m[1][1]]);
        let even = (len(x) - len(y)).abs() < 1e-9 * len(x) && dot(x, y).abs() < 1e-9 * dot(x, x);
        let all = |l: &[P]| l.iter().map(|p| go(*p)).collect::<Vec<P>>();
        let side = |s: &Side| match s {
            Side::Line(a, b) => Side::Line(go(*a), go(*b)),
            Side::Arc { a, b, c, turn } if even => Side::Arc {
                a: go(*a),
                b: go(*b),
                c: go(*c),
                turn: turn * det.signum(),
            },
            // Stretched, a circle is an ellipse: smooth through many points of
            // it, which is within a thousandth of a millimetre at this step.
            Side::Arc { turn, .. } if turn.abs() > TAU - 1e-9 => {
                Side::Ring((0..96).map(|i| go(s.at(f64::from(i) / 96.0))).collect())
            }
            Side::Arc { turn, .. } => {
                let n = (turn.abs() / TAU * 96.0).ceil().max(8.0) as usize;
                Side::Curve((0..=n).map(|i| go(s.at(i as f64 / n as f64))).collect())
            }
            Side::Curve(l) => Side::Curve(all(l)),
            Side::Ring(l) => Side::Ring(all(l)),
        };
        self.change("a sketch squeezed flat", |l| {
            let l: Loop = l.iter().map(side).collect();
            Some(if det < 0.0 { reversed(&l) } else { l })
        })
    }
    pub fn moved(&self, x: f64, y: f64) -> Flat {
        self.placed([[1.0, 0.0], [0.0, 1.0]], [x, y])
    }
    pub fn turned(&self, degrees: f64) -> Flat {
        let (s, c) = degrees.to_radians().sin_cos();
        self.placed([[c, -s], [s, c]], [0.0; 2])
    }
    pub fn scaled(&self, x: f64, y: f64) -> Flat {
        self.placed([[x, 0.0], [0.0, y]], [0.0; 2])
    }
    pub fn offset(&self, d: f64) -> Flat {
        const WHY: &str = "an offset of a sketch where a side has no room left";
        if d == 0.0 {
            return self.clone();
        }
        // Of areas that are only joined later, the corners aren't known yet.
        match &self.0 {
            Ok(a) if a.loops().is_none() => Flat::lost(WHY),
            _ => self.change(WHY, |l| offset(l, d)),
        }
    }
    pub fn rounded(&self, r: f64) -> Flat {
        const WHY: &str = "a sketch rounded where a corner has no room";
        match &self.0 {
            Ok(a) if a.loops().is_none() => Flat::lost(WHY),
            _ => self.change(WHY, |l| rounded(l, r)),
        }
    }
    pub fn with(&self, o: &Flat, op: Op) -> Flat {
        let (a, b) = match (&self.0, &o.0) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(_), _) => return self.clone(),
            _ => return o.clone(),
        };
        if let (Area::Plain(x), Area::Plain(y)) = (&**a, &**b)
            && let Some(l) = combined(x, y, op)
        {
            // Held against sums that are always true, or done on the solids.
            let (s, t, u) = (area(x), area(y), area(&l));
            let fits = match op {
                Op::Join => u > s.max(t) - 1e-6 && u < s + t + 1e-6,
                Op::Cut => u > s - t - 1e-6 && u < s + 1e-6,
                Op::Common => u > -1e-6 && u < s.min(t) + 1e-6,
            };
            if fits {
                return Flat::plain(l);
            }
        }
        Flat(Ok(Arc::new(match op {
            Op::Join => Area::Join(vec![a.clone(), b.clone()]),
            Op::Cut => Area::Cut(a.clone(), b.clone()),
            Op::Common => Area::Common(a.clone(), b.clone()),
        })))
    }
    /// Kept only if it covers as much as the mesh's own outline does: `other`
    /// is that one's area.
    pub fn beside(self, other: f64) -> Flat {
        let Some(l) = self.0.as_ref().ok().and_then(|a| a.loops()) else {
            // Joined later, and held against the mesh then.
            return self;
        };
        let long: f64 = l.iter().flatten().map(Side::long).sum();
        let b = l.iter().map(bounds);
        let wide = b
            .map(|b| (b[2] - b[0]).max(b[3] - b[1]))
            .fold(0.0, f64::max);
        if (area(l) - other).abs() <= long * (0.025 + 2e-4 * wide) + 1e-6 {
            self
        } else {
            Flat::lost("a sketch whose true outline came out different from its mesh")
        }
    }
}

/// A line being drawn, with its true sides.
#[derive(Clone, Debug)]
pub struct Pen {
    at: P,
    sides: Vec<Side>,
}

impl Pen {
    pub fn at(at: P) -> Pen {
        Pen {
            at,
            sides: Vec::new(),
        }
    }
    fn go(&mut self, s: Side) {
        self.at = s.end();
        self.sides.push(s);
    }
    pub fn line(&mut self, to: P) {
        if far(self.at, to) > SAME {
            self.go(Side::Line(self.at, to));
        }
    }
    /// About `c`, by `turn` radians.
    pub fn arc(&mut self, to: P, c: P, turn: f64) {
        self.go(Side::Arc {
            a: self.at,
            b: to,
            c,
            turn,
        });
    }
    /// Smoothly through these, which start where the last side ended.
    pub fn curve(&mut self, l: Vec<P>) {
        if l.len() < 3 {
            l.last().copied().into_iter().for_each(|p| self.line(p));
        } else {
            self.go(Side::Curve(l));
        }
    }
    pub fn close(mut self) -> Flat {
        let Some(first) = self.sides.first().map(Side::start) else {
            return Flat::lost("an outline without sides");
        };
        self.line(first);
        let l = tidy(self.sides);
        let turn = area(std::slice::from_ref(&l)) < 0.0;
        Flat::plain(vec![if turn { reversed(&l) } else { l }])
    }
    /// The line made `t` wide, with round ends and corners.
    pub fn thick(&self, t: f64) -> Flat {
        let Some(first) = self.sides.first().map(Side::start) else {
            return Flat::circle(t / 2.0);
        };
        let there = self.sides.clone();
        let back = reversed(&there);
        let l = if far(first, self.at) < SAME {
            // Round a closed line there are two outlines, one in the other.
            let (a, b) = if area(std::slice::from_ref(&there)) > 0.0 {
                (there, back)
            } else {
                (back, there)
            };
            offset(&a, t / 2.0)
                .zip(offset(&b, t / 2.0))
                .map(|(a, b)| vec![a, b])
        } else {
            offset(&there.into_iter().chain(back).collect(), t / 2.0).map(|l| vec![l])
        };
        match l {
            Some(l) => Flat::plain(l),
            None => Flat::lost("a thick line with a bend too tight for its width"),
        }
    }
}

/// What closed lines drawn one over another enclose: those that cross make one
/// shape, and one inside another is a hole, as `sketch::regions` has it. Sides
/// may come in any order and run either way.
pub fn enclosed(sides: Vec<Side>) -> Flat {
    const NEAR: f64 = 2e-4;
    let (mut rings, mut open): (Vec<Loop>, Vec<Side>) = (Vec::new(), Vec::new());
    for s in sides {
        if far(s.start(), s.end()) < SAME {
            rings.push(vec![s]);
        } else {
            open.push(s);
        }
    }
    while let Some(first) = open.pop() {
        let mut ring = vec![first];
        while far(ring[ring.len() - 1].end(), ring[0].start()) > NEAR {
            let at = ring[ring.len() - 1].end();
            let next: Vec<usize> = (0..open.len())
                .filter(|i| far(open[*i].start(), at) < NEAR || far(open[*i].end(), at) < NEAR)
                .collect();
            let [i] = next[..] else {
                return Flat::lost("a sketch whose lines cross or branch");
            };
            let s = open.swap_remove(i);
            let mut s = if far(s.start(), at) < NEAR {
                s
            } else {
                s.reversed()
            };
            // The ends were one place to the sketch; here they must be.
            set(&mut s, at, false);
            ring.push(s);
        }
        let start = ring[0].start();
        if let Some(l) = ring.last_mut() {
            set(l, start, true);
        }
        rings.push(ring);
    }
    let mut shapes: Vec<Vec<Loop>> = Vec::new();
    for r in rings {
        let turn = area(std::slice::from_ref(&r)) < 0.0;
        let mut now = vec![if turn { reversed(&r) } else { r }];
        let mut rest = Vec::new();
        for s in shapes {
            let crossed = |a: &[Loop], b: &[Loop]| {
                let n: usize = a.iter().map(Vec::len).sum();
                cut(a, b).is_none_or(|c| c.len() > n)
            };
            if crossed(&now, &s) || crossed(&s, &now) {
                match combined(&now, &s, Op::Join) {
                    Some(j) => now = j,
                    None => return Flat::lost("a sketch with a smooth curve that is crossed"),
                }
            } else {
                rest.push(s);
            }
        }
        rest.push(now);
        shapes = rest;
    }
    // Inside an odd number of others, it is a hole.
    let deep = |i: usize| {
        let p = shapes[i][0][0].at(0.37);
        let around = (0..shapes.len()).filter(|j| *j != i && inside(&shapes[*j], p));
        around.count()
    };
    let all: Vec<Loop> = (0..shapes.len())
        .flat_map(|i| {
            let hole = deep(i) % 2 == 1;
            let l = shapes[i].iter();
            l.map(move |l| if hole { reversed(l) } else { l.clone() })
        })
        .collect();
    Flat::plain(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(f: &Flat) -> f64 {
        area(f.0.as_ref().unwrap().loops().expect("outlines"))
    }
    fn square(s: f64) -> Flat {
        Flat::rounded_rect(s, s, 0.0)
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9 * b.abs().max(1.0), "{a} is not {b}");
    }

    #[test]
    fn areas_are_those_of_true_circles() {
        near(size(&Flat::circle(3.0)), PI * 9.0);
        near(
            size(&square(10.0).with(&Flat::circle(3.0), Op::Cut)),
            100.0 - PI * 9.0,
        );
        // Two circles of radius 1 whose middles are 1 apart: the lens between
        // them is 2π/3 - √3/2 (Weisstein, "Lens", MathWorld).
        let (a, b) = (Flat::circle(1.0), Flat::circle(1.0).moved(1.0, 0.0));
        let lens = 2.0 * PI / 3.0 - 3f64.sqrt() / 2.0;
        near(size(&a.with(&b, Op::Common)), lens);
        near(size(&a.with(&b, Op::Join)), 2.0 * PI - lens);
        near(size(&a.with(&b, Op::Cut)), PI - lens);
    }

    #[test]
    fn shared_sides_vanish() {
        let ell = square(10.0).with(&square(10.0).moved(10.0, 0.0), Op::Join);
        near(size(&ell), 200.0);
        let l = ell.0.unwrap();
        assert_eq!(l.loops().unwrap()[0].len(), 4, "one plain rectangle");
        // Cut along its own side, and down to nothing.
        let half = square(10.0).with(&square(10.0).moved(5.0, 0.0), Op::Cut);
        near(size(&half), 50.0);
        near(size(&square(10.0).with(&square(10.0), Op::Cut)), 0.0);
        near(size(&square(10.0).with(&square(10.0), Op::Common)), 100.0);
    }

    #[test]
    fn corners_are_rounded_both_ways() {
        // An L: five corners turn out and one in, each a square less a quarter disc.
        let ell = Flat::polygon(&[
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 10.0],
            [10.0, 10.0],
            [10.0, 30.0],
            [0.0, 30.0],
        ]);
        let bit = (4.0 - PI) * 4.0 / 4.0;
        near(size(&ell.rounded(2.0)), 500.0 - 5.0 * bit + bit);
        assert!(ell.rounded(8.0).0.is_err(), "no room");
        // A hole smaller than the round closes up, as it does in the mesh.
        let plate = |r: f64| square(20.0).with(&Flat::circle(r), Op::Cut);
        let corners = (4.0 - PI) * 9.0;
        near(size(&plate(2.0).rounded(3.0)), 400.0 - corners);
        near(size(&plate(4.0).rounded(3.0)), 400.0 - corners - PI * 16.0);
        // Steiner: area + perimeter d + π d² for a convex shape.
        near(size(&square(10.0).offset(2.0)), 100.0 + 80.0 + PI * 4.0);
        near(size(&square(10.0).offset(-2.0)), 36.0);
        near(size(&Flat::circle(3.0).offset(-1.0)), PI * 4.0);
        assert!(square(10.0).offset(-6.0).0.is_err());
        near(
            size(&Flat::rounded_rect(20.0, 10.0, 3.0)),
            200.0 - (4.0 - PI) * 9.0,
        );
        near(
            size(&Flat::rounded_rect(20.0, 10.0, 5.0)),
            100.0 + PI * 25.0,
        );
    }

    #[test]
    fn thick_lines_and_mirrors() {
        let mut p = Pen::at([0.0, 0.0]);
        p.line([20.0, 0.0]);
        near(size(&p.thick(4.0)), 80.0 + PI * 4.0);
        p.line([20.0, 20.0]);
        // Two legs that share a corner: a square 2 x 2 twice, a quarter disc more.
        near(size(&p.thick(4.0)), 160.0 + PI * 4.0 - 4.0 + PI);
        let mut half = Pen::at([5.0, 0.0]);
        half.arc([-5.0, 0.0], [0.0, 0.0], PI);
        near(size(&half.thick(2.0)), PI / 2.0 * (36.0 - 16.0) + PI);
        near(size(&half.clone().close().scaled(-1.0, 1.0)), PI * 12.5);
        // An ellipse is π a b.
        let e = size(&Flat::circle(1.0).scaled(8.0, 3.0));
        assert!((e / (PI * 24.0) - 1.0).abs() < 1e-3, "{e}");
    }

    #[test]
    fn drawn_lines_close_in_any_order() {
        let c = |x: f64, r: f64| Side::circle([x, 0.0], r);
        let lines = vec![
            Side::Line([-10.0, -10.0], [10.0, -10.0]),
            Side::Line([-10.0, 10.0], [-10.0, -10.0]),
            Side::Line([-10.0, 10.0], [10.0, 10.0]),
            Side::Line([10.0, -10.0], [10.0, 10.0]),
            c(0.0, 5.0),
            c(0.0, 2.0),
        ];
        near(size(&enclosed(lines)), 400.0 - PI * 25.0 + PI * 4.0);
        let one = enclosed(vec![c(0.0, 1.0), c(1.0, 1.0)]);
        near(size(&one), 2.0 * PI - (2.0 * PI / 3.0 - 3f64.sqrt() / 2.0));
        assert!(
            enclosed(vec![Side::Line([0.0, 0.0], [1.0, 0.0])])
                .0
                .is_err()
        );
        // Spun, only what lies right of the axis counts.
        let ball = Flat::circle(4.0).0.unwrap().halved().unwrap();
        near(area(ball.loops().unwrap()), PI * 8.0);
    }

    #[test]
    fn an_outline_unlike_its_mesh_is_refused() {
        assert!(Flat::circle(10.0).beside(PI * 100.0 - 0.5).0.is_ok());
        assert!(Flat::circle(10.0).beside(300.0).0.is_err());
    }
}
