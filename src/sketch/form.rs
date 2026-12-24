//! What each rule asks for, as equations that are zero when it holds.
use super::dual::{Dual, MOST, Two};
use std::f64::consts::{PI, TAU};

/// A number in an equation: one being solved for, or one that is known.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Arg {
    Var(usize),
    Is(f64),
}
pub type Spot = [Arg; 2];

/// The equations, each with the numbers it takes in order. `k` is the size
/// asked for, where there is one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// a - b = k
    Diff,
    /// p = (a + b) / 2, one axis
    Middle,
    /// how far p is to the left of the line a b = k
    Beside,
    /// how far p is to the left of the line a b = ±r
    BesideRound(f64),
    /// p and q are equally far from the line a b, on opposite sides
    Mirrored,
    /// |p q| = k
    Apart,
    /// |p q| = r
    ApartRound,
    /// |p q| = ± r1 ± r2
    ApartRounds(f64, f64),
    /// |a b| = |c d|
    SameLength,
    /// a b runs the way c d does
    Along,
    /// a b is square to c d
    Square,
    /// the turn from a b to c d = k
    Turn,
    /// the turn from c s round to c e = k, anticlockwise
    Sweep,
    /// the length of the arc c s e with radius r = k
    ArcLength,
    /// p' is p turned about c; axis 0 or 1
    Turned(f64, f64, usize),
    /// c' p' runs the way c p does once turned
    TurnedWay(f64, f64),
    /// c' p' runs the way c p does once mirrored in the line a b
    MirroredWay,
    /// p lies on the ellipse c m b
    OnEllipse,
    /// the line a b touches the ellipse c m b
    LineEllipse(f64),
    /// at p on the ellipse c m b, the line a b runs along it
    EllipseLine,
    /// at p on the ellipse c m b, the circle around o runs along it
    EllipseRound,
    /// at p on both, the two ellipses run alike
    Ellipses,
    /// p is a share t along the smooth curve from b to c with a before and d
    /// after, one axis; the flags say when there is nothing before or after
    OnSpline(bool, bool),
}

/// The angle brought to within half a turn of zero.
pub fn wrap(a: f64) -> f64 {
    a - TAU * (a / TAU).round()
}

/// Which way out an ellipse faces at p.
fn outward(p: Two, c: Two, m: Two, b: Dual) -> Two {
    let u = (m - c).unit();
    let a = (m - c).size();
    let d = p - c;
    let (x, y) = (d.dot(u), u.cross(d));
    let (gx, gy) = (x.over(a * a), y.over(b * b));
    Two(gx * u.0 - gy * u.1, gx * u.1 + gy * u.0).unit()
}

impl Form {
    pub fn eval(self, a: &[Dual], k: f64) -> Dual {
        let p = |i: usize| Two(a[i], a[i + 1]);
        match self {
            Form::Diff => (a[0] - a[1]).plus(-k),
            Form::Middle => a[0] - (a[1] + a[2]).times(0.5),
            Form::Beside => (p(4) - p(2)).unit().cross(p(0) - p(2)).plus(-k),
            Form::BesideRound(s) => (p(4) - p(2)).unit().cross(p(0) - p(2)) - a[6].times(s),
            Form::Mirrored => {
                let u = (p(6) - p(4)).unit();
                u.cross(p(0) - p(4)) + u.cross(p(2) - p(4))
            }
            Form::Apart => (p(0) - p(2)).size().plus(-k),
            Form::ApartRound => (p(0) - p(2)).size() - a[4],
            Form::ApartRounds(s, t) => (p(0) - p(2)).size() - a[4].times(s) - a[5].times(t),
            Form::SameLength => (p(2) - p(0)).size() - (p(6) - p(4)).size(),
            Form::Along => (p(2) - p(0)).unit().cross((p(6) - p(4)).unit()),
            Form::Square => (p(2) - p(0)).unit().dot((p(6) - p(4)).unit()),
            Form::Turn => {
                let (u, v) = (p(2) - p(0), p(6) - p(4));
                let t = Dual::angle(u.dot(v), u.cross(v));
                Dual {
                    v: wrap(t.v - k),
                    d: t.d,
                }
            }
            Form::Sweep => {
                let (u, v) = (p(2) - p(0), p(4) - p(0));
                let t = Dual::angle(u.dot(v), u.cross(v));
                // Asked for nothing, it says how far round it goes.
                let v = if k == 0.0 {
                    t.v.rem_euclid(TAU)
                } else {
                    wrap(t.v - k)
                };
                Dual { v, d: t.d }
            }
            Form::ArcLength => {
                let (u, v) = (p(2) - p(0), p(4) - p(0));
                let t = Dual::angle(u.dot(v), u.cross(v));
                let t = Dual {
                    v: t.v.rem_euclid(TAU),
                    d: t.d,
                };
                (t * a[6]).plus(-k)
            }
            Form::Turned(cos, sin, axis) => {
                let q = p(4) + (p(2) - p(4)).turned(cos, sin);
                if axis == 0 { a[0] - q.0 } else { a[1] - q.1 }
            }
            Form::TurnedWay(cos, sin) => {
                let (u, v) = ((p(2) - p(0)).unit(), (p(6) - p(4)).unit());
                u.cross(v.turned(cos, sin))
            }
            Form::MirroredWay => {
                let (u, v) = ((p(2) - p(0)).unit(), (p(6) - p(4)).unit());
                let l = (p(10) - p(8)).unit();
                u.cross(l.times(v.dot(l).times(2.0)) - v)
            }
            Form::OnEllipse => {
                let u = (p(4) - p(2)).unit();
                let d = p(0) - p(2);
                let (x, y) = (d.dot(u).over((p(4) - p(2)).size()), u.cross(d).over(a[6]));
                Two(x, y).size().plus(-1.0)
            }
            Form::LineEllipse(s) => {
                let (n, u) = ((p(2) - p(0)).unit(), (p(6) - p(4)).unit());
                let big = (p(6) - p(4)).size() * n.cross(u);
                let small = a[8] * n.dot(u);
                n.cross(p(4) - p(0)) - Two(big, small).size().times(s)
            }
            Form::EllipseLine => outward(p(0), p(2), p(4), a[6]).dot((p(9) - p(7)).unit()),
            Form::EllipseRound => outward(p(0), p(2), p(4), a[6]).cross((p(0) - p(7)).unit()),
            Form::Ellipses => {
                outward(p(0), p(2), p(4), a[6]).cross(outward(p(0), p(7), p(9), a[11]))
            }
            Form::OnSpline(first, last) => {
                let (b, c, t) = (a[2], a[3], a[5]);
                let before = if first { b.times(2.0) - c } else { a[1] };
                let after = if last { c.times(2.0) - b } else { a[4] };
                let (t2, one) = (t * t, Dual::just(1.0));
                let t3 = t2 * t;
                let w = [
                    t2 - t3.times(0.5) - t.times(0.5),
                    t3.times(1.5) - t2.times(2.5) + one,
                    t2.times(2.0) - t3.times(1.5) + t.times(0.5),
                    t3.times(0.5) - t2.times(0.5),
                ];
                a[0] - before * w[0] - b * w[1] - c * w[2] - after * w[3]
            }
        }
    }
}

/// One equation of a sketch.
#[derive(Clone, Debug)]
pub struct Eq {
    /// The rule it is for; none for what makes an arc an arc.
    pub rule: Option<usize>,
    pub form: Form,
    pub args: Vec<Arg>,
    pub k: f64,
    /// What `k` measures where the sketch starts, to go there in steps.
    pub from: f64,
}
impl Eq {
    /// Its value with the numbers as they are.
    pub fn at(&self, x: &[f64], k: f64) -> Dual {
        let mut a = [Dual::just(0.0); MOST];
        for (i, v) in self.args.iter().enumerate() {
            a[i] = match v {
                Arg::Var(n) => Dual::var(x[*n], i),
                Arg::Is(v) => Dual::just(*v),
            };
        }
        self.form.eval(&a[..self.args.len()], k)
    }
    /// Its value and slopes, brought to the same scale: about how many
    /// millimetres the sketch is from meeting it.
    pub fn row(&self, x: &[f64], k: f64, out: &mut Vec<(usize, f64)>) -> f64 {
        let r = self.at(x, k);
        out.clear();
        for (i, v) in self.args.iter().enumerate() {
            if let Arg::Var(n) = v {
                match out.iter_mut().find(|o| o.0 == *n) {
                    Some(o) => o.1 += r.d[i],
                    None => out.push((*n, r.d[i])),
                }
            }
        }
        let size = out.iter().map(|o| o.1 * o.1).sum::<f64>().sqrt();
        if size < 1e-9 {
            out.clear();
            return r.v;
        }
        out.iter_mut().for_each(|o| o.1 /= size);
        r.v / size
    }
}
/// Half a turn in degrees, for sizes that are angles.
pub const DEGREE: f64 = PI / 180.0;
