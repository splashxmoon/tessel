//! Copper as exact shapes in board places: pads, tracks and vias, and how far
//! apart they are.
//!
//! Every shape is a point, a line or a convex outline made fatter by a radius,
//! so a round pad, a track and a pad with round corners are all exact, and the
//! gap between any two is worked out, not estimated.
use crate::board::library::Footprint;
use crate::board::{Design, P, Part, Place};
use std::collections::HashMap;

/// Differences smaller than this, in millimetres, are only rounding.
pub const HAIR: f64 = 1e-4;

pub fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn turned(p: P, degrees: f64) -> P {
    // Quarter turns come out exact, so pads on a grid stay on it.
    let (s, c) = match degrees.rem_euclid(360.0) {
        0.0 => (0.0, 1.0),
        90.0 => (1.0, 0.0),
        180.0 => (0.0, -1.0),
        270.0 => (-1.0, 0.0),
        a => a.to_radians().sin_cos(),
    };
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

/// Where a point of a footprint comes to stand on the board. On the back it is
/// flipped left to right first, then turned, then moved.
pub fn on_board(place: &Place, p: P) -> P {
    let p = if place.back { [-p[0], p[1]] } else { p };
    let q = turned(p, place.turn);
    [q[0] + place.at[0], q[1] + place.at[1]]
}

/// A point, a line or a convex outline (turning left), and everything within `r` of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub core: Vec<P>,
    pub r: f64,
}

/// The nearest place on a line to a point.
fn onto(p: P, a: P, b: P) -> P {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    if l == 0.0 {
        return a;
    }
    let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0);
    [a[0] + d[0] * t, a[1] + d[1] * t]
}

fn side(a: P, b: P, p: P) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

/// The nearest places of two straight lines, and how far apart they are.
pub fn between(a: P, b: P, c: P, d: P) -> (f64, P, P) {
    let (s1, s2) = (side(a, b, c), side(a, b, d));
    let (s3, s4) = (side(c, d, a), side(c, d, b));
    if s1 * s2 < 0.0 && s3 * s4 < 0.0 {
        let t = s3 / (s3 - s4);
        let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        return (0.0, p, p);
    }
    let mut best = (f64::MAX, a, c);
    for (p, q) in [
        (a, onto(a, c, d)),
        (b, onto(b, c, d)),
        (onto(c, a, b), c),
        (onto(d, a, b), d),
    ] {
        let l = dist(p, q);
        if l < best.0 {
            best = (l, p, q);
        }
    }
    best
}

impl Shape {
    pub fn disc(at: P, r: f64) -> Shape {
        Shape { core: vec![at], r }
    }

    /// One straight piece of a track.
    pub fn line(a: P, b: P, width: f64) -> Shape {
        let core = if a == b { vec![a] } else { vec![a, b] };
        Shape {
            core,
            r: width / 2.0,
        }
    }

    /// A rectangle about its middle with corners of radius `round`.
    pub fn rect(at: P, size: P, turn: f64, round: f64) -> Shape {
        let r = round.clamp(0.0, size[0].min(size[1]).max(0.0) / 2.0);
        let (x, y) = (size[0] / 2.0 - r, size[1] / 2.0 - r);
        let flat = |v: f64| v < 1e-9;
        let corners = match (flat(x), flat(y)) {
            (true, true) => vec![[0.0, 0.0]],
            (true, false) => vec![[0.0, -y], [0.0, y]],
            (false, true) => vec![[-x, 0.0], [x, 0.0]],
            _ => vec![[-x, -y], [x, -y], [x, y], [-x, y]],
        };
        let core = corners.into_iter().map(|p| {
            let q = turned(p, turn);
            [q[0] + at[0], q[1] + at[1]]
        });
        Shape {
            core: core.collect(),
            r,
        }
    }

    /// The box around it: least and most.
    pub fn bounds(&self) -> (P, P) {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in &self.core {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k] - self.r);
                hi[k] = hi[k].max(p[k] + self.r);
            }
        }
        (lo, hi)
    }

    /// The straight lines of its core; a point is a line of no length.
    pub fn sides(&self) -> impl Iterator<Item = (P, P)> + '_ {
        let n = self.core.len();
        let count = if n < 3 { n.min(1) } else { n };
        (0..count).map(move |i| (self.core[i], self.core[(i + 1) % n]))
    }

    fn core_holds(&self, p: P) -> bool {
        self.core.len() > 2 && self.sides().all(|(a, b)| side(a, b, p) >= 0.0)
    }

    /// The gap between two shapes and the place in the middle of it. Zero or
    /// less means they touch.
    pub fn gap(&self, o: &Shape) -> (f64, P) {
        let r = self.r + o.r;
        if self.core.is_empty() || o.core.is_empty() {
            return (f64::MAX, [0.0; 2]);
        }
        if self.core_holds(o.core[0]) {
            return (-r, o.core[0]);
        }
        if o.core_holds(self.core[0]) {
            return (-r, self.core[0]);
        }
        let mut best = (f64::MAX, [0.0; 2], [0.0; 2]);
        for (a, b) in self.sides() {
            for (c, d) in o.sides() {
                let g = between(a, b, c, d);
                if g.0 < best.0 {
                    best = g;
                }
            }
        }
        let (l, p, q) = best;
        // From one core to the other, the gap starts after the first radius.
        let t = if l > 0.0 {
            ((self.r + (l - r) / 2.0) / l).clamp(0.0, 1.0)
        } else {
            0.5
        };
        let at = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
        (l - r, at)
    }

    /// Its outline made fatter by `grow`, turning left. Round parts are drawn
    /// with straight lines just outside the true curve, never inside it.
    pub fn outline(&self, grow: f64) -> Vec<P> {
        let r = (self.r + grow).max(0.0);
        let n = self.core.len();
        if r == 0.0 || n == 0 {
            return self.core.clone();
        }
        let step = std::f64::consts::TAU / 24.0;
        let at = |c: P, a: f64, l: f64| [c[0] + a.cos() * l, c[1] + a.sin() * l];
        if n == 1 {
            let l = r / (step / 2.0).cos();
            return (0..24)
                .map(|i| at(self.core[0], i as f64 * step, l))
                .collect();
        }
        // The way out from the line that starts at each corner.
        let out: Vec<f64> = (0..n)
            .map(|i| {
                let (a, b) = (self.core[i], self.core[(i + 1) % n]);
                (a[0] - b[0]).atan2(b[1] - a[1])
            })
            .collect();
        let mut line = Vec::new();
        for i in 0..n {
            let from = out[(i + n - 1) % n];
            let turn = (out[i] - from).rem_euclid(std::f64::consts::TAU);
            let k = (turn / step - 1e-6).ceil().max(1.0);
            let s = turn / k;
            line.push(at(self.core[i], from, r));
            for j in 0..k as usize {
                let a = from + s * (j as f64 + 0.5);
                line.push(at(self.core[i], a, r / (s / 2.0).cos()));
            }
            line.push(at(self.core[i], from + turn, r));
        }
        line
    }
}

/// A pad of a placed part, turned and flipped to where it is on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct PadOnBoard {
    pub part: u32,
    pub pin: String,
    /// Empty when the circuit joins this pin to nothing.
    pub net: String,
    pub at: P,
    pub size: P,
    pub turn: f64,
    pub round: f64,
    /// The hole across, or the short side of an oval one; 0 for none.
    pub drill: f64,
    /// An oval hole, width and height before turning; zeros for a round one.
    pub slot: P,
    /// A hole only, with no copper.
    pub bare: bool,
    pub shape: Shape,
    /// The first and last layer its copper is on.
    pub layers: (u8, u8),
}

impl PadOnBoard {
    /// The hole itself, round or oval.
    pub fn hole(&self) -> Shape {
        hole(self.at, self.drill, self.slot, self.turn)
    }

    /// The least copper left round the hole.
    pub fn ring(&self) -> f64 {
        let across = |k: usize| self.drill.max(self.slot[k]);
        let round = (self.size[0] - across(0)).min(self.size[1] - across(1));
        round / 2.0
    }
}

fn hole(at: P, drill: f64, slot: P, turn: f64) -> Shape {
    if slot[0] > 0.0 && slot[1] > 0.0 {
        Shape::rect(at, slot, turn, slot[0].min(slot[1]) / 2.0)
    } else {
        Shape::disc(at, drill / 2.0)
    }
}

/// The footprint of every part that has one, each looked up only once.
pub fn footprints(d: &Design) -> HashMap<&str, Footprint> {
    let mut all = HashMap::new();
    for p in &d.parts {
        if !p.footprint.is_empty()
            && !all.contains_key(p.footprint.as_str())
            && let Some(f) = d.footprint(&p.footprint)
        {
            all.insert(p.footprint.as_str(), f);
        }
    }
    all
}

/// Which net each pin is on: (part, pin) to the net's name.
pub fn nets_of(d: &Design) -> HashMap<(u32, &str), &str> {
    let mut of = HashMap::new();
    for n in &d.nets {
        for p in &n.pins {
            of.entry((p.part, p.pin.as_str()))
                .or_insert(n.name.as_str());
        }
    }
    of
}

/// Every pad of every placed part, in board places as seen from the front.
pub fn pads_on_board(d: &Design) -> Vec<PadOnBoard> {
    pads_with(d, &footprints(d))
}

pub(super) fn pads_with(d: &Design, feet: &HashMap<&str, Footprint>) -> Vec<PadOnBoard> {
    let nets = nets_of(d);
    let last = d.board.layers.max(1) - 1;
    let mut all = Vec::new();
    for part in &d.parts {
        let (Some(place), Some(f)) = (&part.place, feet.get(part.footprint.as_str())) else {
            continue;
        };
        for pad in &f.pads {
            let at = on_board(place, pad.at);
            let turn = if place.back {
                place.turn - pad.turn
            } else {
                place.turn + pad.turn
            };
            let own = if place.back { last } else { 0 };
            all.push(PadOnBoard {
                part: part.id,
                pin: pad.pin.clone(),
                net: nets
                    .get(&(part.id, pad.pin.as_str()))
                    .unwrap_or(&"")
                    .to_string(),
                at,
                size: pad.size,
                turn,
                round: pad.round,
                drill: pad.drill,
                slot: pad.slot,
                bare: pad.bare,
                shape: if pad.bare {
                    hole(at, pad.drill, pad.slot, turn)
                } else {
                    Shape::rect(at, pad.size, turn, pad.round)
                },
                layers: if pad.drill > 0.0 {
                    (0, last)
                } else {
                    (own, own)
                },
            });
        }
    }
    all
}

/// The room a placed part needs, in board places. Where the footprint does not
/// say, its body stands in, turning left either way.
pub fn room(part: &Part, f: &Footprint) -> Vec<P> {
    let Some(place) = &part.place else {
        return vec![];
    };
    let [x, y, _] = f.body.map(|v| v / 2.0);
    let own = if f.court.len() > 2 {
        f.court.clone()
    } else if x > 0.0 && y > 0.0 {
        vec![[-x, -y], [x, -y], [x, y], [-x, y]]
    } else {
        return vec![];
    };
    let mut line: Vec<P> = own.into_iter().map(|p| on_board(place, p)).collect();
    if area(&line) < 0.0 {
        line.reverse();
    }
    line
}

/// The area inside a closed line; less than zero when it turns right.
pub fn area(line: &[P]) -> f64 {
    let n = line.len();
    (0..n)
        .map(|i| {
            let (a, b) = (line[i], line[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// Whether a point is inside closed lines, where a line inside another is a hole.
pub fn inside(lines: &[Vec<P>], p: P) -> bool {
    let mut odd = false;
    for l in lines {
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            {
                odd = !odd;
            }
        }
    }
    odd
}

/// What a piece of copper belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Owner {
    /// A place in the list `pads_on_board` gives.
    Pad(usize),
    Track(usize),
    Via(usize),
}

/// One exact piece of copper: a pad, a via or one straight piece of a track.
#[derive(Clone, Debug)]
pub struct Copper {
    pub owner: Owner,
    pub net: String,
    pub shape: Shape,
    /// The first and last layer it is on.
    pub layers: (u8, u8),
}

impl Copper {
    pub fn on(&self, layer: u8) -> bool {
        self.layers.0 <= layer && layer <= self.layers.1
    }

    /// The gap to another piece and where it is, or nothing when they share no layer.
    pub fn gap(&self, o: &Copper) -> Option<(f64, P)> {
        (self.layers.0 <= o.layers.1 && o.layers.0 <= self.layers.1)
            .then(|| self.shape.gap(&o.shape))
    }
}

/// All the copper but the zones: pads, then vias, then tracks piece by piece.
pub fn copper(d: &Design, pads: &[PadOnBoard]) -> Vec<Copper> {
    let last = d.board.layers.max(1) - 1;
    let mut all = Vec::new();
    for (i, p) in pads.iter().enumerate().filter(|(_, p)| !p.bare) {
        all.push(Copper {
            owner: Owner::Pad(i),
            net: p.net.clone(),
            shape: p.shape.clone(),
            layers: p.layers,
        });
    }
    for (i, v) in d.board.vias.iter().enumerate() {
        all.push(Copper {
            owner: Owner::Via(i),
            net: v.net.clone(),
            shape: Shape::disc(v.at, v.size / 2.0),
            layers: (0, last),
        });
    }
    for (i, t) in d.board.tracks.iter().enumerate() {
        let pieces: Vec<(P, P)> = match t.path.as_slice() {
            [] => vec![],
            [a] => vec![(*a, *a)],
            path => path.windows(2).map(|w| (w[0], w[1])).collect(),
        };
        for (a, b) in pieces {
            all.push(Copper {
                owner: Owner::Track(i),
                net: t.net.clone(),
                shape: Shape::line(a, b, t.width),
                layers: (t.layer, t.layer),
            });
        }
    }
    all
}

/// Every two boxes nearer than `reach` to each other, by a sweep from left to right.
pub fn near(boxes: &[(P, P)], reach: f64) -> Vec<(usize, usize)> {
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|a, b| boxes[*a].0[0].total_cmp(&boxes[*b].0[0]));
    let mut open: Vec<usize> = Vec::new();
    let mut pairs = Vec::new();
    for i in order {
        let (lo, hi) = boxes[i];
        open.retain(|j| boxes[*j].1[0] + reach >= lo[0]);
        for &j in &open {
            if boxes[j].0[1] <= hi[1] + reach && lo[1] <= boxes[j].1[1] + reach {
                pairs.push((i.min(j), i.max(j)));
            }
        }
        open.push(i);
    }
    pairs
}

/// The space two nets must keep: the rules', or more where a class asks for it.
pub fn clearance(d: &Design, a: &str, b: &str) -> f64 {
    clearance_of(d, a).max(clearance_of(d, b))
}

/// The space one net asks for.
pub fn clearance_of(d: &Design, net: &str) -> f64 {
    let own = class_of(d, net).and_then(|c| c.clearance).unwrap_or(0.0);
    own.max(d.rules.clearance)
}

/// The narrowest track a net may have.
pub fn width_of(d: &Design, net: &str) -> f64 {
    let own = class_of(d, net).and_then(|c| c.track).unwrap_or(0.0);
    own.max(d.rules.track)
}

pub fn class_of<'a>(d: &'a Design, net: &str) -> Option<&'a crate::board::Class> {
    let n = d.nets.iter().find(|n| n.name == net)?;
    d.rules.classes.get(&n.class)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::library::Pad;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    }

    #[test]
    fn gaps_are_those_worked_out_by_hand() {
        let disc = |x, y, r| Shape::disc([x, y], r);
        // 3-4-5: the middles are 5 apart.
        close(disc(0.0, 0.0, 1.0).gap(&disc(3.0, 4.0, 1.5)).0, 2.5);
        // A track 0.2 wide passing 1 above a round pad 1 across.
        let t = Shape::line([-5.0, 1.0], [5.0, 1.0], 0.2);
        let (g, at) = t.gap(&disc(0.0, 0.0, 0.5));
        close(g, 0.4);
        close(at[0], 0.0);
        close(at[1], 0.7);
        // Two tracks that cross.
        let u = Shape::line([0.0, 0.0], [0.0, 3.0], 0.2);
        assert_eq!(t.gap(&u).1, [0.0, 1.0]);
        assert!(t.gap(&u).0 < 0.0);
        // A square turned 45 degrees: its corner is 0.7071 from its middle.
        let s = Shape::rect([0.0, 0.0], [1.0, 1.0], 45.0, 0.0);
        close(
            s.gap(&disc(2.0, 0.0, 0.5)).0,
            1.5 - std::f64::consts::FRAC_1_SQRT_2,
        );
        // Corner to corner of squares with corners rounded by 0.25: the middles
        // of the roundings are 1.5 apart both ways.
        let a = Shape::rect([0.0, 0.0], [1.0, 1.0], 0.0, 0.25);
        let b = Shape::rect([2.0, 2.0], [1.0, 1.0], 0.0, 0.25);
        close(a.gap(&b).0, 1.5 * 2f64.sqrt() - 0.5);
        // One inside the other, either way round.
        let big = Shape::rect([0.0, 0.0], [4.0, 4.0], 0.0, 0.0);
        assert!(big.gap(&a).0 <= 0.0 && a.gap(&big).0 <= 0.0);
        // Side by side.
        let c = Shape::rect([1.3, 0.0], [1.0, 1.0], 0.0, 0.0);
        close(Shape::rect([0.0; 2], [1.0; 2], 0.0, 0.0).gap(&c).0, 0.3);
    }

    #[test]
    fn an_outline_lies_just_outside_the_true_shape() {
        for s in [
            Shape::disc([1.0, 2.0], 0.5),
            Shape::line([0.0, 0.0], [3.0, 1.0], 0.4),
            Shape::rect([1.0, 1.0], [2.0, 1.0], 30.0, 0.2),
            Shape::rect([1.0, 1.0], [2.0, 1.0], 30.0, 0.0),
        ] {
            let line = s.outline(0.2);
            assert!(area(&line) > 0.0);
            for i in 0..line.len() {
                let edge = Shape::line(line[i], line[(i + 1) % line.len()], 0.0);
                let g = s.gap(&edge).0;
                assert!((0.2 - 1e-9..0.21).contains(&g), "{g}");
            }
        }
    }

    #[test]
    fn a_pad_stands_where_its_part_puts_it() {
        let mut d = Design {
            parts: vec![Part {
                id: 7,
                footprint: "x".into(),
                place: Some(Place {
                    at: [10.0, 20.0],
                    turn: 90.0,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            footprints: vec![Footprint {
                name: "x".into(),
                pads: vec![Pad {
                    pin: "1".into(),
                    at: [2.0, 1.0],
                    size: [1.0, 0.5],
                    turn: 30.0,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let p = &pads_on_board(&d)[0];
        assert_eq!((p.at, p.turn, p.layers), ([9.0, 22.0], 120.0, (0, 0)));
        // On the back (2, 1) is first (-2, 1), and that turned left is (-1, -2).
        d.parts[0].place.as_mut().unwrap().back = true;
        let p = &pads_on_board(&d)[0];
        assert_eq!((p.at, p.turn, p.layers), ([9.0, 18.0], 60.0, (1, 1)));
        // The shape is the flipped one: its corners are the front's, seen from behind.
        let place = d.parts[0].place.clone().unwrap();
        for c in Shape::rect([2.0, 1.0], [1.0, 0.5], 30.0, 0.0).core {
            let q = on_board(&place, c);
            assert!(p.shape.core.iter().any(|k| dist(*k, q) < 1e-9));
        }
        // With a hole it is on every layer.
        d.footprints[0].pads[0].drill = 0.3;
        d.board.layers = 4;
        assert_eq!(pads_on_board(&d)[0].layers, (0, 3));
    }

    #[test]
    fn a_class_can_ask_for_more_but_not_for_less() {
        let mut d = Design::default();
        for (n, c) in [("HV", 1.0), ("LOW", 0.05)] {
            d.nets.push(crate::board::Net {
                name: n.into(),
                class: n.into(),
                pins: vec![],
            });
            let class = crate::board::Class {
                clearance: Some(c),
                ..Default::default()
            };
            d.rules.classes.insert(n.into(), class);
        }
        assert_eq!(clearance(&d, "LOW", "HV"), 1.0);
        assert_eq!(clearance(&d, "LOW", ""), 0.2);
    }
}
