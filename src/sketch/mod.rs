//! Sketches held together by rules: points, lines, circles, arcs, ellipses and
//! smooth curves, with what must hold between them and the sizes they must
//! have. The solver moves things as little as it can, says how many ways are
//! left to move, which geometry is settled, and which rules repeat or cannot
//! hold together.
mod dual;
mod form;
mod net;
pub mod regions;
mod relax;
pub mod text;

use net::Net;
use relax::dot;
use serde::{Deserialize, Serialize};

pub type P = [f64; 2];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Point,
    Line,
    Circle,
    Arc,
    Ellipse,
    Spline,
}
/// One piece of geometry. Its points, in order: a point; the two ends of a
/// line; the middle of a circle; middle, start and end of an arc, which runs
/// anticlockwise; middle and one tip of an ellipse; what a smooth curve goes
/// through.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Geo {
    pub id: String,
    pub kind: Kind,
    pub pts: Vec<P>,
    /// Of a circle or arc; for an ellipse half its other width.
    #[serde(default)]
    pub r: f64,
    /// Only there to build on: never an outline.
    #[serde(default)]
    pub guide: bool,
    /// A smooth curve that runs back into its start.
    #[serde(default)]
    pub closed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ask {
    Coincident,
    Horizontal,
    Vertical,
    Parallel,
    Perpendicular,
    Tangent,
    Equal,
    Concentric,
    Midpoint,
    Symmetric,
    Collinear,
    Fixed,
    On,
    Offset,
    Shifted,
    Turned,
    Length,
    Distance,
    DistanceX,
    DistanceY,
    Angle,
    Radius,
    Diameter,
}
impl Ask {
    pub const ALL: [(Ask, &'static str); 23] = [
        (Ask::Coincident, "coincident"),
        (Ask::Horizontal, "horizontal"),
        (Ask::Vertical, "vertical"),
        (Ask::Parallel, "parallel"),
        (Ask::Perpendicular, "perpendicular"),
        (Ask::Tangent, "tangent"),
        (Ask::Equal, "equal"),
        (Ask::Concentric, "concentric"),
        (Ask::Midpoint, "midpoint"),
        (Ask::Symmetric, "symmetric"),
        (Ask::Collinear, "collinear"),
        (Ask::Fixed, "fixed"),
        (Ask::On, "on"),
        (Ask::Offset, "offset"),
        (Ask::Shifted, "shifted"),
        (Ask::Turned, "turned"),
        (Ask::Length, "length"),
        (Ask::Distance, "distance"),
        (Ask::DistanceX, "distance_x"),
        (Ask::DistanceY, "distance_y"),
        (Ask::Angle, "angle"),
        (Ask::Radius, "radius"),
        (Ask::Diameter, "diameter"),
    ];
    pub fn name(self) -> &'static str {
        Ask::ALL.iter().find(|a| a.0 == self).map_or("", |a| a.1)
    }
    pub fn named(name: &str) -> Option<Ask> {
        Ask::ALL.iter().find(|a| a.1 == name).map(|a| a.0)
    }
    /// A dimension: without a value it only tells its size.
    pub fn sized(self) -> bool {
        matches!(
            self,
            Ask::Length
                | Ask::Distance
                | Ask::DistanceX
                | Ask::DistanceY
                | Ask::Angle
                | Ask::Radius
                | Ask::Diameter
        )
    }
}
/// A size: its value, and how it is written in the script.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Size {
    pub v: f64,
    #[serde(default)]
    pub text: String,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Rule {
    pub ask: Ask,
    pub on: Vec<String>,
    #[serde(default)]
    pub sizes: Vec<Size>,
    /// Where the number of a dimension is written.
    #[serde(default)]
    pub at: Option<P>,
}
impl Rule {
    /// The rule as the script writes it.
    pub fn show(&self) -> String {
        let names = self.on.iter().map(|n| format!("\"{n}\""));
        let sizes = self.sizes.iter().map(|s| {
            if s.text.is_empty() {
                text::number(s.v)
            } else {
                s.text.clone()
            }
        });
        let all: Vec<String> = names.chain(sizes).collect();
        format!("{}({})", self.ask.name(), all.join(", "))
    }
    fn measures(&self) -> bool {
        self.ask.sized() && self.sizes.is_empty()
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Drawing {
    pub geos: Vec<Geo>,
    pub rules: Vec<Rule>,
}

/// A point pulled to a place, or the rim of a circle.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pull {
    pub what: String,
    pub to: P,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Cannot move any more.
    Settled,
    Free,
    /// Part of rules that cannot hold together.
    Clash,
}
/// A rule that says what the others already say.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Repeat {
    pub rule: usize,
    pub with: Vec<usize>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Solved {
    pub geos: Vec<Geo>,
    /// Every rule that could be kept is kept.
    pub ok: bool,
    /// Ways left to move.
    pub free: usize,
    pub states: Vec<State>,
    /// Which points of each are settled.
    pub points: Vec<Vec<bool>>,
    pub repeats: Vec<Repeat>,
    /// Each the fewest rules that cannot all hold; leaving out any one of
    /// them settles it.
    pub clashes: Vec<Vec<usize>>,
    /// What every dimension measures now, by rule.
    pub sizes: Vec<Option<f64>>,
}

/// How far a sketch reaches: what "small" is measured against.
fn reach(d: &Drawing) -> f64 {
    let (mut lo, mut hi) = ([0.0f64; 2], [0.0f64; 2]);
    for g in &d.geos {
        for p in &g.pts {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k] - g.r);
                hi[k] = hi[k].max(p[k] + g.r);
            }
        }
    }
    (hi[0] - lo[0]).hypot(hi[1] - lo[1]).max(1.0)
}

/// The same small numbers every time, for leaving a place that is stuck.
struct Dice(u64);
impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}
fn shaken(geos: &[Geo], by: f64) -> Vec<Geo> {
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    let mut out = geos.to_vec();
    for g in &mut out {
        for p in &mut g.pts {
            *p = p.map(|v| v + by * dice.roll());
        }
        if g.r > 0.0 {
            g.r = (g.r + by * 0.5 * dice.roll()).max(g.r * 0.5);
        }
    }
    out
}

/// A drawing being solved: the drawing, and how large it is.
struct Bench<'a> {
    d: &'a Drawing,
    size: f64,
}
impl Bench<'_> {
    /// Solves with only some of the rules, from the given places. The places
    /// it ends in, and whether all of those rules hold there.
    fn go(
        &self,
        on: &[bool],
        from: &[Geo],
        pulls: &[Pull],
    ) -> Result<(Net<'_>, Vec<f64>, bool), String> {
        let mut from = from.to_vec();
        for again in 0.. {
            let net = Net::new(self.d, on, &from, self.size)?;
            let (x, off) = net.run(pulls)?;
            let ok = off <= relax::CLOSE * self.size * 1e3;
            // A point slid off its stretch of a smooth curve onto the next.
            if ok && again < 12 && net.slipped(&x) {
                from = net.read(&x);
                continue;
            }
            return Ok((net, x, ok));
        }
        unreachable!()
    }
    /// The same, trying again from places a little away when it gets stuck.
    fn hard(&self, on: &[bool]) -> Result<(Net<'_>, Vec<f64>, bool), String> {
        let first = self.go(on, &self.d.geos, &[])?;
        if first.2 {
            return Ok(first);
        }
        for by in [0.004, 0.05, 0.25] {
            let next = self.go(on, &shaken(&self.d.geos, by * self.size), &[])?;
            if next.2 {
                return Ok(next);
            }
        }
        Ok(first)
    }
    fn holds(&self, on: &[bool]) -> Result<bool, String> {
        Ok(self.hard(on)?.2)
    }
    /// The fewest of these rules that still cannot hold together.
    fn fewest(&self, all: &[bool], net: &Net, x: &[f64]) -> Result<Vec<usize>, String> {
        let mask = |l: &[usize]| {
            let mut m = vec![false; all.len()];
            l.iter().for_each(|i| m[*i] = true);
            // What joins points is how the sketch is made, not a suspect.
            for (i, r) in self.d.rules.iter().enumerate() {
                m[i] |= all[i] && r.ask == Ask::Coincident;
            }
            m
        };
        let every: Vec<usize> = (0..all.len())
            .filter(|i| mask(&[])[*i] != all[*i])
            .collect();
        // Where it got stuck, the rules pulling against each other are the
        // ones that are not met.
        let mut left = net.unmet(x);
        left.retain(|i| every.contains(i));
        if left.is_empty() || self.holds(&mask(&left))? {
            left = every;
        }
        // Take away in ever smaller handfuls whatever is not needed.
        let mut hand = left.len().div_ceil(2);
        while !left.is_empty() {
            let mut i = 0;
            while i < left.len() {
                let end = (i + hand).min(left.len());
                let fewer: Vec<usize> = [&left[..i], &left[end..]].concat();
                if self.holds(&mask(&fewer))? {
                    i = end;
                } else {
                    left = fewer;
                }
            }
            if hand == 1 {
                break;
            }
            hand = hand.div_ceil(2);
        }
        Ok(left)
    }
}

/// Where the geometry goes while something is dragged: only the places.
/// None when the rules cannot follow, and things best stay as they are.
pub fn drag(d: &Drawing, pulls: &[Pull]) -> Result<Option<Vec<Geo>>, String> {
    let b = Bench { d, size: reach(d) };
    let (net, x, ok) = b.go(&vec![true; d.rules.len()], &d.geos, pulls)?;
    Ok(ok.then(|| net.read(&x)))
}

/// Solves a drawing and says all there is to say about it.
pub fn solve(d: &Drawing) -> Result<Solved, String> {
    let b = Bench { d, size: reach(d) };
    let mut on = vec![true; d.rules.len()];
    let mut clashes: Vec<Vec<usize>> = Vec::new();
    let (net, x, ok) = loop {
        let (net, x, ok) = b.hard(&on)?;
        if ok || clashes.len() >= 12 {
            break (net, x, ok);
        }
        let few = b.fewest(&on, &net, &x)?;
        // The rest is solved without the last of them, a size if there is one.
        let last = few.iter().rev().find(|i| d.rules[**i].ask.sized());
        match last.or(few.last()) {
            Some(i) => on[*i] = false,
            None => break (net, x, ok),
        }
        clashes.push(few);
    };
    let (rank, settled, doubles) = analyse(&net, &x);
    let mut repeats: Vec<Repeat> = net.repeats.clone();
    if !doubles.is_empty() {
        // Rules may lean on each other just where things happen to stand. A
        // rule that truly repeats still holds after everything else moved.
        let mut fewer = on.clone();
        doubles.iter().for_each(|r| fewer[r.rule] = false);
        let there = Drawing {
            geos: net.read(&x),
            rules: d.rules.clone(),
        };
        let moved = shaken(&there.geos, 0.002 * b.size);
        let again = Bench {
            d: &there,
            size: b.size,
        };
        let (n2, x2, ok2) = again.go(&fewer, &moved, &[])?;
        let after = n2.read(&x2);
        for r in doubles {
            if ok2 && Net::new(&there, &on, &after, b.size)?.off_by(r.rule) < 1e-6 * b.size {
                repeats.push(r);
            }
        }
    }
    repeats.sort_by_key(|r| r.rule);
    let geos = net.read(&x);
    let points: Vec<Vec<bool>> = (0..d.geos.len())
        .map(|g| net.settled_points(g, &settled))
        .collect();
    let blamed: Vec<&str> = clashes
        .iter()
        .flatten()
        .flat_map(|i| &d.rules[*i].on)
        .map(|n| n.split('.').next().unwrap_or(n))
        .collect();
    let states = d
        .geos
        .iter()
        .enumerate()
        .map(|(i, g)| {
            if blamed.contains(&g.id.as_str()) {
                State::Clash
            } else if points[i].iter().all(|p| *p) && net.settled_round(i, &settled) {
                State::Settled
            } else {
                State::Free
            }
        })
        .collect();
    Ok(Solved {
        ok: ok && clashes.is_empty(),
        free: net.vars() - rank,
        states,
        points,
        repeats,
        clashes,
        sizes: net.measured(&x),
        geos,
    })
}

/// How many ways the equations hold things, which numbers they settle, and
/// the rules whose every equation follows from others.
fn analyse(net: &Net, x: &[f64]) -> (usize, Vec<bool>, Vec<Repeat>) {
    let n = net.vars();
    let mut held = vec![0.0f64; n];
    let mut rank = 0;
    let mut found: Vec<Repeat> = Vec::new();
    for isle in &net.isles {
        // In rule order, so of two that say the same the later is the repeat;
        // but first in the order that keeps the work small.
        let (r, h, none) = sift(net, x, &isle.eqs, false);
        rank += r;
        for (v, k) in h {
            held[v] += k;
        }
        if none.is_empty() {
            continue;
        }
        let mut order = isle.eqs.clone();
        order.sort_by_key(|e| (net.eqs[*e].rule.map_or(0, |r| r + 1), *e));
        let (_, _, twice) = sift(net, x, &order, true);
        let mut rules: Vec<usize> = twice.iter().filter_map(|t| net.eqs[t.0].rule).collect();
        rules.dedup();
        for rule in rules {
            let mine = isle.eqs.iter().filter(|e| net.eqs[**e].rule == Some(rule));
            let gone: Vec<_> = twice
                .iter()
                .filter(|t| net.eqs[t.0].rule == Some(rule))
                .collect();
            if mine.count() != gone.len() {
                continue;
            }
            let mut with: Vec<usize> = gone
                .iter()
                .flat_map(|t| t.1.iter())
                .filter_map(|e| net.eqs[*e].rule)
                .filter(|r| *r != rule)
                .collect();
            with.sort_unstable();
            with.dedup();
            found.push(Repeat { rule, with });
        }
    }
    let settled = held.iter().map(|h| 1.0 - h < 1e-9).collect();
    (rank, settled, found)
}

/// One row made square to those before it, over the numbers it reaches.
struct Lean {
    eq: usize,
    lo: usize,
    v: Vec<f64>,
    /// What of each earlier row was in it, to find what a later one repeats.
    was: Vec<f64>,
}
/// Goes through equations one by one and sets aside those that follow from
/// the ones before.
#[allow(clippy::type_complexity)]
fn sift(
    net: &Net,
    x: &[f64],
    order: &[usize],
    trace: bool,
) -> (usize, Vec<(usize, f64)>, Vec<(usize, Vec<usize>)>) {
    // The numbers in the order they turn up keeps each row short.
    let mut place = vec![usize::MAX; net.vars()];
    let mut names = Vec::new();
    let mut rows = Vec::with_capacity(order.len());
    let mut row = Vec::new();
    for e in order {
        net.eqs[*e].row(x, net.eqs[*e].k, &mut row);
        for (v, _) in &row {
            if place[*v] == usize::MAX {
                place[*v] = names.len();
                names.push(*v);
            }
        }
        rows.push(row.clone());
    }
    let mut base: Vec<Lean> = Vec::new();
    let mut twice = Vec::new();
    let mut full = vec![0.0; names.len()];
    for (e, row) in order.iter().zip(&rows) {
        let (mut lo, mut hi) = (usize::MAX, 0);
        for (v, d) in row {
            let p = place[*v];
            full[p] = *d;
            lo = lo.min(p);
            hi = hi.max(p + 1);
        }
        lo = lo.min(hi);
        let mut was = vec![0.0; if trace { base.len() } else { 0 }];
        // Twice over, so rounding does not add up.
        for _ in 0..2 {
            for i in (0..base.len()).rev() {
                let b = &base[i];
                let end = b.lo + b.v.len();
                if end <= lo || b.lo >= hi {
                    continue;
                }
                let k = dot(&full[b.lo..end], &b.v);
                if k == 0.0 {
                    continue;
                }
                for (f, q) in full[b.lo..end].iter_mut().zip(&b.v) {
                    *f -= k * q;
                }
                lo = lo.min(b.lo);
                hi = hi.max(end);
                if trace {
                    was[i] += k;
                }
            }
        }
        let left = dot(&full[lo..hi], &full[lo..hi]).sqrt();
        if left > 1e-7 {
            if trace {
                was.push(left);
            }
            base.push(Lean {
                eq: *e,
                lo,
                v: full[lo..hi].iter().map(|f| f / left).collect(),
                was,
            });
        } else {
            // As a sum of the original rows: solve back through how each
            // was taken apart.
            let mut from = Vec::new();
            if trace {
                for i in (0..base.len()).rev() {
                    let k = was[i] / base[i].was[i];
                    if k.abs() > 1e-7 {
                        from.push(base[i].eq);
                        for j in 0..=i {
                            was[j] -= k * base[i].was[j];
                        }
                    }
                }
            }
            twice.push((*e, from));
        }
        full[lo..hi].fill(0.0);
    }
    let mut held = vec![0.0; names.len()];
    for b in &base {
        for (h, q) in held[b.lo..].iter_mut().zip(&b.v) {
            *h += q * q;
        }
    }
    (base.len(), names.into_iter().zip(held).collect(), twice)
}
