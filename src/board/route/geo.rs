//! Shapes on the board and how far apart they are.
//!
//! Every piece of copper is a point, a line or a rectangle made fatter by a
//! radius, so one distance does for pads, tracks and vias.
use crate::board::check::{self, on_board as put};
use crate::board::{Design, P, Place};
use std::collections::HashMap;

/// Closer than this is the same place.
pub const EPS: f64 = 1e-6;

#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pts: [P; 4],
    n: usize,
    pub r: f64,
}

pub fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

pub fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

pub fn point_line(p: P, a: P, b: P) -> f64 {
    let (d, e) = (sub(b, a), sub(p, a));
    let l = d[0] * d[0] + d[1] * d[1];
    let t = if l > 0.0 {
        ((e[0] * d[0] + e[1] * d[1]) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    far(p, [a[0] + d[0] * t, a[1] + d[1] * t])
}

fn line_line(a: P, b: P, c: P, d: P) -> f64 {
    let (u, v) = (sub(b, a), sub(d, c));
    let s1 = cross(u, sub(c, a)) * cross(u, sub(d, a));
    let s2 = cross(v, sub(a, c)) * cross(v, sub(b, c));
    if s1 < 0.0 && s2 < 0.0 {
        return 0.0;
    }
    point_line(a, c, d)
        .min(point_line(b, c, d))
        .min(point_line(c, a, b))
        .min(point_line(d, a, b))
}

impl Shape {
    pub fn dot(at: P, r: f64) -> Shape {
        Shape {
            pts: [at; 4],
            n: 1,
            r,
        }
    }

    pub fn line(a: P, b: P, r: f64) -> Shape {
        Shape {
            pts: [a, b, b, b],
            n: 2,
            r,
        }
    }

    /// A rectangle by its corners in the part's own frame, put where the part is.
    pub fn rect(lo: P, hi: P, at: &Place) -> Shape {
        let c = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
        Shape {
            pts: c.map(|p| put(at, p)),
            n: 4,
            r: 0.0,
        }
    }

    fn of(s: &check::Shape) -> Shape {
        let n = s.core.len().clamp(1, 4);
        Shape {
            pts: std::array::from_fn(|i| s.core[i.min(n - 1)]),
            n,
            r: s.r,
        }
    }

    fn edges(&self) -> impl Iterator<Item = (P, P)> + '_ {
        let n = if self.n == 4 { 4 } else { 1 };
        (0..n).map(move |i| (self.pts[i], self.pts[(i + 1) % self.n]))
    }

    fn holds(&self, p: P) -> bool {
        if self.n < 4 {
            return false;
        }
        let (mut plus, mut minus) = (false, false);
        for (a, b) in self.edges() {
            let c = cross(sub(b, a), sub(p, a));
            plus |= c > 0.0;
            minus |= c < 0.0;
        }
        !(plus && minus)
    }

    /// From its edge to a point; negative inside a rounded part, 0 inside a square one.
    pub fn point_gap(&self, p: P) -> f64 {
        if self.holds(p) {
            return -self.r;
        }
        let d = self
            .edges()
            .map(|(a, b)| point_line(p, a, b))
            .fold(f64::MAX, f64::min);
        d - self.r
    }

    /// Between the edges of two shapes, 0 or less where they overlap.
    pub fn to(&self, o: &Shape) -> f64 {
        if self.holds(o.pts[0]) || o.holds(self.pts[0]) {
            return -self.r - o.r;
        }
        let mut d = f64::MAX;
        for (a, b) in self.edges() {
            for (c, e) in o.edges() {
                d = d.min(line_line(a, b, c, e));
            }
        }
        d - self.r - o.r
    }

    /// Lowest and highest corner, with the radius.
    pub fn bounds(&self) -> (P, P) {
        let (mut lo, mut hi) = (self.pts[0], self.pts[0]);
        for p in &self.pts[..self.n] {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (
            [lo[0] - self.r, lo[1] - self.r],
            [hi[0] + self.r, hi[1] + self.r],
        )
    }

    pub fn corners(&self) -> &[P] {
        &self.pts[..self.n]
    }
}

/// Is the point inside the closed line.
pub fn inside(poly: &[P], p: P) -> bool {
    let mut odd = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            odd = !odd;
        }
    }
    odd
}

/// Inside the edge and outside every hole.
pub fn on_board(outline: &[Vec<P>], p: P) -> bool {
    outline.first().is_some_and(|e| inside(e, p)) && !outline[1..].iter().any(|h| inside(h, p))
}

pub fn outline_lines(outline: &[Vec<P>]) -> Vec<(P, P)> {
    (outline.iter())
        .flat_map(|l| (0..l.len()).map(|i| (l[i], l[(i + 1) % l.len()])))
        .collect()
}

/// A pad where its part stands.
#[derive(Clone, Debug)]
pub struct PadOn {
    /// Its place in `Design::parts`.
    pub part: usize,
    pub pin: String,
    pub net: Option<usize>,
    pub at: P,
    pub shape: Shape,
    /// First and last copper layer it is on.
    pub layers: (usize, usize),
    pub drill: f64,
    /// Only a hole: no copper.
    pub bare: bool,
    /// Its short side.
    pub short: f64,
}

pub fn layers(d: &Design) -> usize {
    (d.board.layers as usize).clamp(1, 8)
}

/// Every pad of every placed part, in the order of the parts.
pub fn pads(d: &Design) -> Vec<PadOn> {
    let mut parts = HashMap::new();
    for (i, p) in d.parts.iter().enumerate() {
        parts.entry(p.id).or_insert(i);
    }
    let mut nets = HashMap::new();
    for (i, n) in d.nets.iter().enumerate() {
        nets.entry(n.name.as_str()).or_insert(i);
    }
    check::pads_on_board(d)
        .into_iter()
        .map(|p| PadOn {
            part: parts[&p.part],
            net: (!p.bare && !p.net.is_empty()).then(|| nets[p.net.as_str()]),
            at: p.at,
            shape: Shape::of(&p.shape),
            layers: (p.layers.0 as usize, p.layers.1 as usize),
            drill: p.drill,
            bare: p.bare,
            short: p.size[0].min(p.size[1]),
            pin: p.pin,
        })
        .collect()
}

/// What a net asks of its copper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Need {
    pub width: f64,
    pub clear: f64,
}

/// Width for a current by IPC-2221, 10 degrees warmer than the air.
fn amps_width(amps: f64, copper: f64, inner: bool) -> f64 {
    let k = if inner { 0.024 } else { 0.048 };
    let mil = 0.0254;
    let area = (amps.max(0.0) / (k * 10f64.powf(0.44))).powf(1.0 / 0.725);
    area * mil * mil / copper.max(0.001)
}

pub fn need(d: &Design, net: Option<usize>) -> Need {
    let r = &d.rules;
    let class = net.and_then(|n| r.classes.get(&d.nets[n].class));
    let mut n = Need {
        width: r.track,
        clear: r.clearance,
    };
    if let Some(c) = class {
        n.clear = n.clear.max(c.clearance.unwrap_or(0.0));
        n.width = n.width.max(c.track.unwrap_or(0.0));
        if let Some(a) = c.amps {
            let w = amps_width(a, d.board.copper, layers(d) > 2);
            n.width = n.width.max((w * 100.0).ceil() / 100.0);
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_between_shapes() {
        let at = Place::default();
        let pad = Shape::rect([-1.0, -0.5], [1.0, 0.5], &at);
        assert!((pad.point_gap([2.0, 0.0]) - 1.0).abs() < 1e-12);
        assert!((pad.to(&Shape::dot([0.0, 2.0], 0.5)) - 1.0).abs() < 1e-12);
        // Inside, and straight through without a corner in it.
        assert!(pad.to(&Shape::dot([0.2, 0.1], 0.1)) < 0.0);
        assert!(pad.to(&Shape::line([-3.0, 0.0], [3.0, 0.0], 0.1)) < 0.0);
        let corner = pad.to(&Shape::dot([2.0, 1.5], 0.0));
        assert!((corner - 2f64.sqrt()).abs() < 1e-12);
    }

    #[test]
    fn a_current_asks_for_its_width() {
        // The usual figure: 1 A on 1 oz outer copper, 10 degrees, about 0.3 mm.
        assert!((amps_width(1.0, 0.035, false) - 0.3).abs() < 0.03);
    }
}
