//! Outlines and paths of true lines, arcs and curves, for extruding, turning,
//! sweeping and lofting.
use super::{LEAST, P, TURN, engine, numbers, sizes};
use cadrum::{Boundary, DVec3, Edge, Tessellation};

type P2 = [f64; 2];

#[derive(Clone, Debug)]
pub(super) enum Side<const N: usize> {
    Line([f64; N], [f64; N]),
    /// From, through and to.
    Arc([f64; N], [f64; N], [f64; N]),
    /// Smoothly through all of these.
    Curve(Vec<[f64; N]>),
    /// Smoothly through all of these and back to the first.
    Ring(Vec<[f64; N]>),
    Circle([f64; N], f64),
}

/// Where a flat outline lies in space.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub at: DVec3,
    pub x: DVec3,
    pub y: DVec3,
}

impl Frame {
    pub fn flat(z: f64) -> Frame {
        Frame {
            at: DVec3::Z * z,
            x: DVec3::X,
            y: DVec3::Y,
        }
    }
    /// Its y pointing up, as a revolve wants it.
    pub fn upright() -> Frame {
        Frame {
            at: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Z,
        }
    }
    /// Square to a direction.
    pub fn across(at: DVec3, along: DVec3) -> Frame {
        let x = if along.z.abs() > 0.999 {
            // Up: as drawn. Down: seen from below.
            (DVec3::X - along * along.x).normalize()
        } else {
            along.cross(DVec3::Z).normalize()
        };
        Frame {
            at,
            x,
            y: if along.z.abs() > 0.999 {
                along.cross(x)
            } else {
                x.cross(along)
            },
        }
    }
    fn of(&self, p: P2) -> DVec3 {
        self.at + self.x * p[0] + self.y * p[1]
    }
}

fn edge<const N: usize>(
    s: &Side<N>,
    place: &impl Fn([f64; N]) -> DVec3,
    axis: DVec3,
) -> Result<Edge, String> {
    engine("drawing the outline", || match s {
        Side::Line(a, b) => Edge::line(place(*a), place(*b)),
        Side::Arc(a, m, b) => Edge::arc_3pts(place(*a), place(*m), place(*b)),
        Side::Curve(l) => {
            let l: Vec<DVec3> = l.iter().map(|p| place(*p)).collect();
            Edge::bspline(&l, Boundary::NotAKnot)
        }
        Side::Ring(l) => {
            let l: Vec<DVec3> = l.iter().map(|p| place(*p)).collect();
            Edge::bspline(&l, Boundary::Periodic)
        }
        Side::Circle(c, r) => Ok(Edge::circle(*r, axis)?.translate(place(*c))),
    })
}

/// A closed line in the plane.
#[derive(Clone, Debug)]
pub struct Outline(pub(super) Vec<Side<2>>);

/// An outline and the holes in it.
#[derive(Clone, Debug)]
pub struct Profile {
    pub outer: Outline,
    pub holes: Vec<Outline>,
}

impl From<Outline> for Profile {
    fn from(outer: Outline) -> Profile {
        Profile {
            outer,
            holes: Vec::new(),
        }
    }
}

impl Profile {
    pub fn new(outer: Outline, holes: Vec<Outline>) -> Profile {
        Profile { outer, holes }
    }
    pub(super) fn edges(&self, f: &Frame) -> Result<Vec<Edge>, String> {
        let mut all = self.outer.edges(f)?;
        for h in &self.holes {
            all.extend(h.edges(f)?);
        }
        Ok(all)
    }
}

impl Outline {
    pub fn circle(centre: P2, r: f64) -> Outline {
        Outline(vec![Side::Circle(centre, r)])
    }
    pub fn polygon(points: &[P2]) -> Outline {
        let n = points.len();
        Outline(
            (0..n)
                .map(|i| Side::Line(points[i], points[(i + 1) % n]))
                .collect(),
        )
    }
    /// Centred on the origin.
    pub fn rect(w: f64, h: f64) -> Result<Outline, String> {
        sizes("a rectangle", &[w, h])?;
        let (x, y) = (w / 2.0, h / 2.0);
        Ok(Outline::polygon(&[[-x, -y], [x, -y], [x, y], [-x, y]]))
    }
    pub fn rounded_rect(w: f64, h: f64, r: f64) -> Result<Outline, String> {
        sizes("a rounded rectangle", &[w, h, r])?;
        if 2.0 * r > w.min(h) {
            return Err("the corners of a rounded rectangle don't fit in it".into());
        }
        let (x, y) = (w / 2.0, h / 2.0);
        let (a, b, s) = (x - r, y - r, r * std::f64::consts::FRAC_1_SQRT_2);
        Ok(Outline::from([-a, -y])
            .line([a, -y])
            .arc([a + s, -b - s], [x, -b])
            .line([x, b])
            .arc([a + s, b + s], [a, y])
            .line([-a, y])
            .arc([-a - s, b + s], [-x, b])
            .line([-x, -b])
            .arc([-a - s, -b - s], [-a, -y])
            .close())
    }
    /// A smooth closed curve through these points.
    pub fn smooth(points: &[P2]) -> Outline {
        Outline(vec![Side::Ring(points.to_vec())])
    }
    /// Drawn side by side, starting here; end it with `close`.
    #[allow(clippy::should_implement_trait)]
    pub fn from(start: P2) -> Pen<2> {
        Pen::at(start)
    }

    /// `k` times as large about the origin.
    pub(super) fn scaled(&self, k: f64) -> Outline {
        let go = |p: &P2| p.map(|x| x * k);
        let all = |l: &[P2]| l.iter().map(go).collect();
        let one = |s: &Side<2>| match s {
            Side::Line(a, b) => Side::Line(go(a), go(b)),
            Side::Arc(a, m, b) => Side::Arc(go(a), go(m), go(b)),
            Side::Curve(l) => Side::Curve(all(l)),
            Side::Ring(l) => Side::Ring(all(l)),
            Side::Circle(c, r) => Side::Circle(go(c), r * k),
        };
        Outline(self.0.iter().map(one).collect())
    }

    pub(super) fn edges(&self, f: &Frame) -> Result<Vec<Edge>, String> {
        for s in &self.0 {
            match s {
                Side::Circle(c, r) => {
                    numbers("an outline", c)?;
                    sizes("a circle", &[*r])?;
                }
                Side::Line(a, b) => numbers("an outline", &[*a, *b].concat())?,
                Side::Arc(a, m, b) => numbers("an outline", &[*a, *m, *b].concat())?,
                Side::Curve(l) | Side::Ring(l) => numbers("an outline", &l.concat())?,
            }
        }
        if self.0.is_empty() {
            return Err("an outline needs sides".into());
        }
        let place = |p| f.of(p);
        let axis = f.x.cross(f.y);
        self.0.iter().map(|s| edge(s, &place, axis)).collect()
    }
}

/// Draws an outline or a path, one side after another.
#[derive(Clone, Debug)]
pub struct Pen<const N: usize> {
    start: [f64; N],
    at: [f64; N],
    sides: Vec<Side<N>>,
}

impl<const N: usize> Pen<N> {
    fn at(start: [f64; N]) -> Pen<N> {
        Pen {
            start,
            at: start,
            sides: Vec::new(),
        }
    }
    pub fn line(mut self, to: [f64; N]) -> Pen<N> {
        if far(self.at, to) > 1e-9 {
            self.sides.push(Side::Line(self.at, to));
        }
        self.at = to;
        self
    }
    /// A part of a circle through a point on the way.
    pub fn arc(mut self, through: [f64; N], to: [f64; N]) -> Pen<N> {
        self.sides.push(Side::Arc(self.at, through, to));
        self.at = to;
        self
    }
    /// Smoothly through these points.
    pub fn curve(mut self, points: &[[f64; N]]) -> Pen<N> {
        let mut l = vec![self.at];
        l.extend(points);
        self.at = l[l.len() - 1];
        self.sides.push(Side::Curve(l));
        self
    }
}

impl Pen<2> {
    pub fn close(self) -> Outline {
        let start = self.start;
        Outline(self.line(start).sides)
    }
}

fn far<const N: usize>(a: [f64; N], b: [f64; N]) -> f64 {
    (0..N).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// A line through space to sweep along.
#[derive(Clone, Debug)]
pub struct Path(Pen<3>);

impl Path {
    pub fn from(start: P) -> Path {
        Path(Pen::at(start))
    }
    pub fn line(self, to: P) -> Path {
        Path(self.0.line(to))
    }
    pub fn arc(self, through: P, to: P) -> Path {
        Path(self.0.arc(through, to))
    }
    pub fn curve(self, points: &[P]) -> Path {
        Path(self.0.curve(points))
    }

    pub(super) fn edges(&self) -> Result<Vec<Edge>, String> {
        for s in &self.0.sides {
            let all = match s {
                Side::Line(a, b) => [*a, *b].concat(),
                Side::Arc(a, m, b) => [*a, *m, *b].concat(),
                Side::Curve(l) | Side::Ring(l) => l.concat(),
                Side::Circle(c, _) => c.to_vec(),
            };
            numbers("a path", &all)?;
        }
        let place = |p| DVec3::from_array(p);
        self.0
            .sides
            .iter()
            .map(|s| edge(s, &place, DVec3::Z))
            .collect()
    }
}

/// The line a script sweeps along: smoothly through its points, by the same
/// curve as the mesh, or straight with round bends.
pub(super) fn spine(p: &[P], bend: Option<f64>) -> Result<Vec<Edge>, String> {
    let at: Vec<DVec3> = p.iter().map(|p| DVec3::from_array(*p)).collect();
    let n = at.len();
    if n < 2 {
        return Err("a sweep needs a path of two points or more".into());
    }
    let line = |a: DVec3, b: DVec3| engine("the path", || Edge::line(a, b));
    if let Some(r) = bend {
        let mut out = Vec::new();
        let mut from = at[0];
        for w in at.windows(3) {
            let (a, b) = ((w[1] - w[0]).normalize(), (w[2] - w[1]).normalize());
            let turn = a.angle_between(b);
            if turn < 1e-6 {
                continue;
            }
            let back = r * (turn / 2.0).tan();
            let (s, e) = (w[1] - a * back, w[1] + b * back);
            // The bend's middle lies on the line that halves the corner.
            let mid = w[1] + (b - a).normalize() * (r / (turn / 2.0).cos() - r);
            if from.distance(s) > 1e-6 {
                out.push(line(from, s)?);
            }
            out.push(engine("the path", || Edge::arc_3pts(s, mid, e))?);
            from = e;
        }
        if from.distance(at[n - 1]) > 1e-6 {
            out.push(line(from, at[n - 1])?);
        }
        return Ok(out);
    }
    if n == 2 {
        return Ok(vec![line(at[0], at[1])?]);
    }
    let ring = n > 4 && at[0].distance(at[n - 1]) < 1e-9;
    let m = if ring { n - 1 } else { n };
    let on = |i: isize| -> DVec3 {
        if ring {
            at[i.rem_euclid(m as isize) as usize]
        } else if i < 0 {
            at[0] * 2.0 - at[1]
        } else if i as usize >= n {
            at[n - 1] * 2.0 - at[n - 2]
        } else {
            at[i as usize]
        }
    };
    let mut l = vec![at[0]];
    for i in 0..(if ring { m } else { m - 1 }) as isize {
        let (a, b, c, d) = (on(i - 1), on(i), on(i + 1), on(i + 2));
        for k in 1..=16 {
            let t = f64::from(k) / 16.0;
            l.push(
                b + (c - a) * (0.5 * t)
                    + (a * 2.0 - b * 5.0 + c * 4.0 - d) * (0.5 * t * t)
                    + (b * 3.0 - a - c * 3.0 + d) * (0.5 * t * t * t),
            );
        }
    }
    let end = if ring {
        l.pop();
        Boundary::Periodic
    } else {
        Boundary::NotAKnot
    };
    Ok(vec![engine("the path", || Edge::bspline(&l, end))?])
}

pub(super) enum Plane {
    Line,
    /// Flat, square to this.
    In(DVec3),
    None,
}

/// Whether a path is straight, flat or neither.
pub(super) fn plane(path: &[Edge]) -> Plane {
    let fine = Tessellation {
        deflection_linear: 0.01,
        deflection_angular: TURN,
        relative_linear: false,
    };
    let l: Vec<DVec3> = path
        .iter()
        .flat_map(|e| e.approximation_segments(fine))
        .collect();
    let Some(&a) = l.first() else {
        return Plane::Line;
    };
    let b = l
        .iter()
        .copied()
        .max_by(|p, q| p.distance(a).total_cmp(&q.distance(a)))
        .unwrap_or(a);
    let along = (b - a).normalize_or_zero();
    let off = |p: &DVec3| (*p - a) - along * (*p - a).dot(along);
    let c = l
        .iter()
        .map(off)
        .max_by(|p, q| p.length().total_cmp(&q.length()))
        .unwrap_or_default();
    if c.length() < LEAST {
        return Plane::Line;
    }
    let n = along.cross(c).normalize();
    if l.iter().all(|p| (*p - a).dot(n).abs() < LEAST) {
        Plane::In(n)
    } else {
        Plane::None
    }
}
