//! How each solid of a script was made, kept beside its mesh.
//!
//! The mesh is what Tessel shows, checks, prints and simulates. Beside it runs
//! this recipe: the same steps with their true sizes. Nothing is made from it
//! until someone asks (a STEP file, a measurement), and then a helper process
//! builds it with OpenCASCADE (`run`, and `brep` for the engine itself).
//!
//! A step the engine can't follow makes the whole body `lost`, with the name
//! of that step. That is also what every new tool starts out as, so a step
//! nobody thought of here is told and never passed over.
pub mod desk;
pub mod flat;
#[cfg(feature = "exact")]
pub(crate) mod near;
#[cfg(feature = "exact")]
pub mod run;

use crate::files::Curves;
use flat::{Area, Flat};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

pub type V = [f64; 3];
pub type Turn = [[f64; 3]; 3];
const STILL: Turn = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// One step, made from others of the kind `B`.
#[derive(Clone, Serialize, Deserialize)]
pub enum Step<B> {
    Nothing,
    /// Centred in x and y, on z = 0, as the shapes of the language are.
    Block(V),
    /// A block with every edge and corner rounded.
    SoftBlock(V, f64),
    Cylinder(f64, f64),
    Cone(f64, f64, f64),
    Ball(f64),
    Torus(f64, f64),
    /// Up by the height (down below zero), its top this many times as large.
    Extrude(Arc<Area>, f64, f64),
    /// About z, by degrees; the outline's y is up.
    Revolve(Arc<Area>, f64),
    /// Along these points: smoothly, or straight with bends of this radius.
    Sweep(Arc<Area>, Vec<V>, Option<f64>),
    Loft(Vec<(Arc<Area>, f64)>),
    /// Radius, wire radius, pitch and turns.
    Spring(f64, f64, f64, f64),
    Join(Vec<B>),
    Cut(B, Vec<B>),
    Common(B, B),
    Placed(B, Turn, V),
    /// Edges at these points, rounded or bevelled by this much.
    Soft(B, Vec<V>, f64, bool),
    /// Hollowed to this wall, open at the faces at these points.
    Shell(B, f64, Vec<V>),
    /// What lies on the side of a plane that it points to.
    Half(B, V, V),
    /// The flat face at this point moved along the way it looks.
    Push(B, V, V, f64),
    /// A part of an opened CAD file. Sent to the engine as `Kept`.
    #[serde(skip)]
    Imported(Arc<Curves>),
    Kept(usize),
}

impl<B> Step<B> {
    pub(crate) fn from(&self) -> Vec<&B> {
        match self {
            Step::Join(l) => l.iter().collect(),
            Step::Cut(a, l) => std::iter::once(a).chain(l).collect(),
            Step::Common(a, b) => vec![a, b],
            Step::Placed(a, ..)
            | Step::Soft(a, ..)
            | Step::Shell(a, ..)
            | Step::Half(a, ..)
            | Step::Push(a, ..) => vec![a],
            _ => Vec::new(),
        }
    }
    #[cfg(feature = "exact")]
    fn map<C>(&self, f: &mut impl FnMut(&B) -> C) -> Step<C> {
        match self.clone_shallow() {
            Ok(s) => s,
            Err(s) => match s {
                Step::Join(l) => Step::Join(l.iter().map(f).collect()),
                Step::Cut(a, l) => {
                    let a = f(a);
                    Step::Cut(a, l.iter().map(f).collect())
                }
                Step::Common(a, b) => {
                    let a = f(a);
                    Step::Common(a, f(b))
                }
                Step::Placed(a, t, d) => Step::Placed(f(a), *t, *d),
                Step::Soft(a, p, r, k) => Step::Soft(f(a), p.clone(), *r, *k),
                Step::Shell(a, w, o) => Step::Shell(f(a), *w, o.clone()),
                Step::Half(a, p, n) => Step::Half(f(a), *p, *n),
                Step::Push(a, p, n, d) => Step::Push(f(a), *p, *n, *d),
                _ => Step::Nothing,
            },
        }
    }
    /// The same step for another kind, if it is made from no others.
    #[cfg(feature = "exact")]
    fn clone_shallow<C>(&self) -> Result<Step<C>, &Step<B>> {
        Ok(match self {
            Step::Nothing => Step::Nothing,
            Step::Block(s) => Step::Block(*s),
            Step::SoftBlock(s, r) => Step::SoftBlock(*s, *r),
            Step::Cylinder(r, h) => Step::Cylinder(*r, *h),
            Step::Cone(a, b, h) => Step::Cone(*a, *b, *h),
            Step::Ball(r) => Step::Ball(*r),
            Step::Torus(a, b) => Step::Torus(*a, *b),
            Step::Extrude(a, h, k) => Step::Extrude(a.clone(), *h, *k),
            Step::Revolve(a, d) => Step::Revolve(a.clone(), *d),
            Step::Sweep(a, p, r) => Step::Sweep(a.clone(), p.clone(), *r),
            Step::Loft(l) => Step::Loft(l.clone()),
            Step::Spring(a, b, c, d) => Step::Spring(*a, *b, *c, *d),
            Step::Imported(c) => Step::Imported(c.clone()),
            Step::Kept(i) => Step::Kept(*i),
            _ => return Err(self),
        })
    }
}

/// The recipe of a solid, or the step that has none.
#[derive(Clone)]
pub struct Body(Result<Arc<Step<Body>>, Arc<str>>);

impl Default for Body {
    fn default() -> Body {
        Body::lost("a tool that works on the mesh only")
    }
}

impl Body {
    pub fn lost(why: &str) -> Body {
        Body(Err(why.into()))
    }
    /// The step that could not be followed, if there is one.
    pub fn why(&self) -> Option<&str> {
        self.0.as_ref().err().map(|e| &**e)
    }
    pub fn of(s: Step<Body>) -> Body {
        // Whatever is lost below stays lost.
        if let Some(e) = s.from().iter().find_map(|b| b.0.as_ref().err()) {
            return Body(Err(e.clone()));
        }
        Body(Ok(Arc::new(s)))
    }
    fn is_nothing(&self) -> bool {
        matches!(self.0.as_deref(), Ok(Step::Nothing))
    }
    fn drawn(f: &Flat, s: impl FnOnce(Arc<Area>) -> Step<Body>) -> Body {
        match &f.0 {
            Ok(a) => Body::of(s(a.clone())),
            Err(e) => Body(Err(e.clone())),
        }
    }
    pub fn extrude(f: &Flat, h: f64, twist: f64, top: f64) -> Body {
        if twist != 0.0 {
            return Body::lost("a twisted extrude or a thread");
        }
        if top < 1e-3 {
            return Body::lost("an extrude that runs to a point");
        }
        Body::drawn(f, |a| Step::Extrude(a, h, top))
    }
    pub fn revolve(f: &Flat, degrees: f64) -> Body {
        let half = f.0.as_ref().ok().map(|a| a.halved());
        match half {
            Some(None) => Body::lost("a revolve of a smooth curve that crosses its axis"),
            Some(Some(a)) => Body::of(Step::Revolve(Arc::new(a), degrees)),
            None => Body::drawn(f, |a| Step::Revolve(a, degrees)),
        }
    }
    pub fn sweep(f: &Flat, path: Vec<V>, bend: Option<f64>) -> Body {
        Body::drawn(f, |a| Step::Sweep(a, path, bend))
    }
    pub fn loft(l: &[(f64, Flat)]) -> Body {
        let mut all = Vec::new();
        for (z, f) in l {
            match &f.0 {
                Ok(a) => all.push((a.clone(), *z)),
                Err(e) => return Body(Err(e.clone())),
            }
        }
        Body::of(Step::Loft(all))
    }
    pub fn imported(c: &Curves) -> Body {
        if c.exact() {
            Body::of(Step::Imported(Arc::new(c.clone())))
        } else {
            Body::lost("an imported part that is a mesh")
        }
    }
    pub fn join(l: impl IntoIterator<Item = Body>) -> Body {
        let mut all: Vec<Body> = Vec::new();
        for b in l {
            match b.0.as_deref() {
                Ok(Step::Nothing) => {}
                // A long sum is one join, which the engine does at once.
                Ok(Step::Join(l)) => all.extend(l.iter().cloned()),
                _ => all.push(b),
            }
        }
        match all.len() {
            0 => Body::of(Step::Nothing),
            1 => all.remove(0),
            _ => Body::of(Step::Join(all)),
        }
    }
    pub fn cut(&self, o: &Body) -> Body {
        if o.is_nothing() || self.is_nothing() {
            return self.clone();
        }
        match self.0.as_deref() {
            Ok(Step::Cut(a, l)) => {
                let all = l.iter().chain([o]).cloned().collect();
                Body::of(Step::Cut(a.clone(), all))
            }
            _ => Body::of(Step::Cut(self.clone(), vec![o.clone()])),
        }
    }
    pub fn common(&self, o: &Body) -> Body {
        if o.is_nothing() || self.is_nothing() {
            return Body::of(Step::Nothing);
        }
        Body::of(Step::Common(self.clone(), o.clone()))
    }
    pub fn placed(&self, t: Turn, d: V) -> Body {
        let (b, t, d) = match self.0.as_deref() {
            Err(_) | Ok(Step::Nothing) => return self.clone(),
            Ok(Step::Placed(b, u, e)) => (
                b.clone(),
                [0, 1, 2].map(|r| [0, 1, 2].map(|c| (0..3).map(|k| t[r][k] * u[k][c]).sum())),
                [0, 1, 2].map(|r| (0..3).map(|k| t[r][k] * e[k]).sum::<f64>() + d[r]),
            ),
            _ => (self.clone(), t, d),
        };
        if t == STILL && d == [0.0; 3] {
            return b;
        }
        if !(crate::import::Place { lin: t, at: d }).even() {
            // A block stays a block; round things would no longer be round.
            let along = (0..3).all(|r| (0..3).all(|c| r == c || t[r][c] == 0.0));
            if let (true, Ok(Step::Block(s))) = (along, b.0.as_deref()) {
                let b = Body::of(Step::Block([0, 1, 2].map(|k| s[k] * t[k][k].abs())));
                let up = if t[2][2] < 0.0 { s[2] * t[2][2] } else { 0.0 };
                return b.placed(STILL, [d[0], d[1], d[2] + up]);
            }
            return Body::lost("a shape stretched more one way than another");
        }
        Body::of(Step::Placed(b, t, d))
    }
    pub fn moved(&self, x: f64, y: f64, z: f64) -> Body {
        self.placed(STILL, [x, y, z])
    }
    pub fn soft(&self, at: Vec<V>, r: f64, round: bool) -> Body {
        Body::of(Step::Soft(self.clone(), at, r, round))
    }

    /// What was drawn in short straight pieces, such as letters: true to the
    /// drawing, but not smooth.
    pub fn pieces(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen = HashMap::new();
        self.look(&mut out, &mut seen);
        out
    }
    fn look(&self, out: &mut Vec<String>, seen: &mut HashMap<usize, ()>) {
        let Ok(s) = &self.0 else { return };
        if seen.insert(Arc::as_ptr(s) as usize, ()).is_some() {
            return;
        }
        match &**s {
            Step::Extrude(a, ..) | Step::Revolve(a, _) | Step::Sweep(a, ..) => a.pieces(out),
            Step::Loft(l) => l.iter().for_each(|l| l.0.pieces(out)),
            s => s.from().iter().for_each(|b| b.look(out, seen)),
        }
    }
}

/// What a drawn sketch encloses, in the lines, arcs and curves it was drawn in.
pub fn drawn(geos: &[crate::sketch::Geo]) -> Flat {
    use crate::sketch::{Kind, regions};
    use flat::Side;
    let mut sides = Vec::new();
    for g in geos.iter().filter(|g| !g.guide) {
        match g.kind {
            Kind::Point => {}
            Kind::Line => sides.push(Side::Line(g.pts[0], g.pts[1])),
            Kind::Circle => sides.push(Side::circle(g.pts[0], g.r)),
            Kind::Arc => {
                let [c, a, b] = [g.pts[0], g.pts[1], g.pts[2]];
                let way = |p: [f64; 2]| (p[1] - c[1]).atan2(p[0] - c[0]);
                let turn = (way(b) - way(a)).rem_euclid(std::f64::consts::TAU);
                let turn = if turn < 1e-9 {
                    std::f64::consts::TAU
                } else {
                    turn
                };
                sides.push(Side::Arc { a, b, c, turn });
            }
            Kind::Ellipse => {
                let [c, m] = [g.pts[0], g.pts[1]];
                let u = [m[0] - c[0], m[1] - c[1]];
                let k = g.r / u[0].hypot(u[1]);
                // Smooth through many points of it, closer than a thousandth of a mm.
                let at = |i: i32| {
                    let (s, o) = (std::f64::consts::TAU * f64::from(i) / 96.0).sin_cos();
                    [
                        c[0] + u[0] * o - u[1] * k * s,
                        c[1] + u[1] * o + u[0] * k * s,
                    ]
                };
                sides.push(Side::Ring((0..96).map(at).collect()));
            }
            Kind::Spline if !g.closed && g.pts.len() == 2 => {
                sides.push(Side::Line(g.pts[0], g.pts[1]));
            }
            Kind::Spline => {
                let legs = g.pts.len() - usize::from(!g.closed);
                let mut l = vec![g.pts[0]];
                for leg in 0..legs {
                    let on = |k| regions::smooth(&g.pts, g.closed, leg, f64::from(k) / 16.0);
                    l.extend((1..=16).map(on));
                }
                if g.closed {
                    l.pop();
                    sides.push(Side::Ring(l));
                } else {
                    sides.push(Side::Curve(l));
                }
            }
        }
    }
    flat::enclosed(sides)
}

/// A recipe laid out flat, each step after the ones it is made from (one used
/// many times is there once), and the CAD parts it speaks of by number.
#[cfg(feature = "exact")]
pub(crate) type Laid = (Vec<Step<usize>>, Vec<crate::brep::Stored>);

#[cfg(feature = "exact")]
impl Body {
    pub(crate) fn laid(&self) -> Result<Laid, String> {
        fn go(b: &Body, seen: &mut HashMap<usize, usize>, out: &mut Laid) -> Result<usize, String> {
            let s = b.0.as_ref().map_err(|e| e.to_string())?;
            let key = Arc::as_ptr(s) as usize;
            if let Some(i) = seen.get(&key) {
                return Ok(*i);
            }
            let mut fail = None;
            let flat = match &**s {
                Step::Imported(c) => {
                    out.1.push(c.stored()?);
                    Step::Kept(out.1.len() - 1)
                }
                s => s.map(&mut |b| {
                    go(b, seen, out).unwrap_or_else(|e| {
                        fail = Some(e);
                        0
                    })
                }),
            };
            if let Some(e) = fail {
                return Err(e);
            }
            out.0.push(flat);
            seen.insert(key, out.0.len() - 1);
            Ok(out.0.len() - 1)
        }
        let mut out = (Vec::new(), Vec::new());
        go(self, &mut HashMap::new(), &mut out)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_step_is_named_all_the_way_up() {
        let hull = Body::lost("hull()");
        let b = Body::of(Step::Block([1.0; 3]));
        let all = Body::join([b.clone(), hull]).moved(1.0, 0.0, 0.0).cut(&b);
        assert_eq!(all.why(), Some("hull()"));
        assert_eq!(b.cut(&b).why(), None);
        assert!(
            Body::default().why().is_some(),
            "honest before anything else"
        );
        let egg = Body::of(Step::Ball(2.0));
        let egg = egg.placed(
            [[2.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            [0.0; 3],
        );
        assert!(egg.why().unwrap().contains("stretched"));
    }

    #[test]
    fn long_sums_are_one_step() {
        let b = Body::of(Step::Ball(1.0));
        let many = (0..5).fold(Body::of(Step::Nothing), |a, i| {
            Body::join([a, b.moved(f64::from(i), 0.0, 0.0)])
        });
        assert!(matches!(many.0.as_deref(), Ok(Step::Join(l)) if l.len() == 5));
        let cut = b.cut(&many).cut(&b);
        assert!(matches!(cut.0.as_deref(), Ok(Step::Cut(_, l)) if l.len() == 2));
        // Moves add up to one, and back where it was there is none.
        let there = b.moved(1.0, 2.0, 3.0).moved(-1.0, -2.0, -3.0);
        assert!(matches!(there.0.as_deref(), Ok(Step::Ball(_))));
    }
}
