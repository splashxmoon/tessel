//! Outlines and paths of true lines, arcs and curves, for extruding, turning,
//! sweeping and lofting.
use super::{LEAST, P, TURN, engine, numbers, sizes};
use cadrum::{Boundary, DVec3, Edge, Tessellation};

type P2 = [f64; 2];

#[derive(Clone, Debug)]
enum Side<const N: usize> {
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
    at: DVec3,
    x: DVec3,
    y: DVec3,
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
pub struct Outline(Vec<Side<2>>);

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
