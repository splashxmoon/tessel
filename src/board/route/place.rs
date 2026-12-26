//! Putting the parts on the board: many small moves, first bold and then
//! careful (annealing), then a pass that makes every part fit for certain.
//!
//! What it wants: short joins, decoupling capacitors by the supply pins they
//! serve, crystals by their chips, connectors at the edge, room for tracks.
use super::geo::*;
use super::lay::plural;
use super::tell;
use crate::board::check;
use crate::board::library::PinKind;
use crate::board::{Design, P, Part, Place};
use rayon::prelude::*;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    /// One or two plain sentences.
    pub says: String,
    pub placed: usize,
    pub left: Vec<Left>,
    /// The least track the joins would need, measured along x and y.
    pub wire_mm: f64,
    /// Width and height of the edge, when there was none and this one is a suggestion.
    pub board: Option<[f64; 2]>,
    pub stopped: bool,
    pub seconds: f64,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Left {
    pub part: u32,
    pub name: String,
    pub why: String,
}

/// Parts stand on points this far apart.
const SNAP: f64 = 0.2;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Role {
    Plain,
    /// Things people plug into: at the edge.
    Edge,
    /// Holes for screws: in the corners.
    Corner,
}

struct Body {
    part: usize,
    lo: P,
    hi: P,
    pads: Vec<(P, Option<usize>)>,
    nets: Vec<usize>,
    /// Its pads go through the board, so both sides are taken.
    through: bool,
    moves: bool,
    /// It stays on the side it was put on; new parts go on the front.
    back: bool,
    role: Role,
    /// Room for tracks round it.
    gap: f64,
}

struct Pull {
    a: (usize, usize),
    b: (usize, usize),
}

struct Job<'a> {
    bodies: Vec<Body>,
    nets: Vec<Wish>,
    pulls: Vec<Pull>,
    pulled: Vec<Vec<usize>>,
    outline: Vec<Vec<P>>,
    lines: Vec<(P, P)>,
    margin: f64,
    stop: &'a AtomicBool,
}

/// Always the same numbers, so the same design is always placed the same.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.roll() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn below(&mut self, n: usize) -> usize {
        (self.roll() % n as u64) as usize
    }
}

fn snap(v: f64) -> f64 {
    ((v / SNAP).round() * SNAP * 1e6).round() / 1e6
}

#[derive(Clone)]
struct Stand {
    at: Place,
    lo: P,
    hi: P,
    shape: Shape,
    /// Turned by something else than quarter turns.
    odd: bool,
    pads: Vec<P>,
}

fn stand(b: &Body, at: Place) -> Stand {
    let shape = Shape::rect(b.lo, b.hi, &at);
    let (lo, hi) = shape.bounds();
    Stand {
        lo,
        hi,
        shape,
        odd: at.turn.rem_euclid(90.0) != 0.0,
        pads: b.pads.iter().map(|p| check::on_board(&at, p.0)).collect(),
        at,
    }
}

impl Job<'_> {
    fn net(&self, s: &[Stand], n: usize) -> f64 {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for &(b, p) in &self.nets[n].0 {
            let q = s[b].pads[p];
            for k in 0..2 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        if self.nets[n].0.len() < 2 {
            return 0.0;
        }
        hi[0] - lo[0] + hi[1] - lo[1]
    }

    /// The area two parts share, grown by `gap`; none if they may.
    fn shared(&self, s: &[Stand], i: usize, j: usize, gap: f64) -> f64 {
        let (a, b) = (&s[i], &s[j]);
        let x = a.hi[0].min(b.hi[0]) - a.lo[0].max(b.lo[0]) + gap;
        let y = a.hi[1].min(b.hi[1]) - a.lo[1].max(b.lo[1]) + gap;
        if x <= EPS || y <= EPS {
            return 0.0;
        }
        let (p, q) = (&self.bodies[i], &self.bodies[j]);
        if a.at.back != b.at.back && !p.through && !q.through {
            return 0.0;
        }
        if (a.odd || b.odd) && a.shape.to(&b.shape) > gap {
            return 0.0;
        }
        x * y
    }

    /// How far it hangs over the edge or into a hole.
    fn over(&self, s: &Stand) -> f64 {
        let near = |p: P| {
            (self.lines.iter())
                .map(|l| point_line(p, l.0, l.1))
                .fold(f64::MAX, f64::min)
        };
        let mut out = 0.0;
        for &c in s.shape.corners() {
            let d = near(c);
            if !on_board(&self.outline, c) {
                out += d + self.margin;
            } else if d < self.margin - EPS {
                out += self.margin - d;
            }
        }
        if out == 0.0 && (self.lines.len() > 4 || s.odd) {
            // No corner is out, but an edge or a hole may still cut through.
            for l in &self.lines {
                if s.shape.to(&Shape::line(l.0, l.1, 0.0)) < self.margin - EPS {
                    out += 1.0;
                }
            }
        }
        out
    }

    fn fits(&self, s: &[Stand], i: usize, done: &[bool]) -> bool {
        self.over(&s[i]) == 0.0
            && (0..s.len()).all(|j| j == i || !done[j] || self.shared(s, i, j, 0.0) == 0.0)
    }

    /// What a part costs where it stands. `hard` is the price of sharing room.
    fn cost(&self, s: &[Stand], i: usize, hard: f64) -> f64 {
        let b = &self.bodies[i];
        let mut c = 0.0;
        for &n in &b.nets {
            c += self.net(s, n) * self.nets[n].1;
        }
        for &p in &self.pulled[i] {
            let Pull { a, b } = &self.pulls[p];
            c += 2.5 * far(s[a.0].pads[a.1], s[b.0].pads[b.1]);
        }
        let middle = [
            (s[i].lo[0] + s[i].hi[0]) / 2.0,
            (s[i].lo[1] + s[i].hi[1]) / 2.0,
        ];
        match b.role {
            Role::Plain => {}
            Role::Edge => {
                let ring = &self.outline[0];
                let d = (0..ring.len())
                    .map(|k| point_line(middle, ring[k], ring[(k + 1) % ring.len()]))
                    .fold(f64::MAX, f64::min);
                c += 8.0 * d;
            }
            Role::Corner => {
                let d = self.outline[0].iter().map(|p| far(middle, *p));
                c += 3.0 * d.fold(f64::MAX, f64::min);
            }
        }
        let over = self.over(&s[i]);
        if over > 0.0 {
            c += hard * (over * 4.0 + 1.0);
        }
        for j in 0..s.len() {
            if j == i {
                continue;
            }
            let gap = b.gap + self.bodies[j].gap;
            let wide = self.shared(s, i, j, gap);
            if wide > 0.0 {
                c += 0.8 * wide;
                let a = self.shared(s, i, j, 0.0);
                if a > 0.0 {
                    c += hard * (a + 0.5);
                }
            }
        }
        c
    }

    fn total(&self, s: &[Stand]) -> f64 {
        (0..s.len()).map(|i| self.cost(s, i, 1000.0)).sum()
    }

    /// One whole try. Gives where all stand and which found room.
    fn run(&self, seed: u64, fixed: &[Option<Place>], told: bool) -> (Vec<Stand>, Vec<bool>) {
        let mut dice = Dice(seed);
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in &self.outline[0] {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let size = [hi[0] - lo[0], hi[1] - lo[1]];
        let mut s: Vec<Stand> = (self.bodies.iter().zip(fixed))
            .map(|(b, f)| {
                let at = f.clone().unwrap_or_else(|| Place {
                    back: b.back,
                    at: [0, 1].map(|k| snap(lo[k] + size[k] * (0.15 + 0.7 * dice.unit()))),
                    ..Place::default()
                });
                stand(b, at)
            })
            .collect();
        let free: Vec<usize> = (0..s.len()).filter(|&i| self.bodies[i].moves).collect();
        if free.is_empty() {
            let all = vec![true; s.len()];
            return (s, all);
        }
        let steps = (4000 * free.len()).clamp(20_000, 300_000);
        let span = size[0].max(size[1]);
        for k in 0..steps {
            if k % 512 == 0 {
                if self.stop.load(Relaxed) {
                    break;
                }
                if told {
                    tell(0.9 * k as f64 / steps as f64, "Placing the parts".into());
                }
            }
            let f = k as f64 / steps as f64;
            let heat = 15.0 * (0.02f64 / 15.0).powf(f);
            let hard = 2.0 * 60f64.powf(f);
            let i = free[dice.below(free.len())];
            let old = s[i].at.clone();
            let kind = dice.below(10);
            if kind < 2 && free.len() > 1 {
                // Two parts change places.
                let j = free[dice.below(free.len())];
                if i == j {
                    continue;
                }
                let was = self.cost(&s, i, hard) + self.cost(&s, j, hard);
                let other = s[j].at.clone();
                let swap = |mine: &Place, its: &Place| Place {
                    at: its.at,
                    ..mine.clone()
                };
                let (a, b) = (swap(&old, &other), swap(&other, &old));
                s[i] = stand(&self.bodies[i], a);
                s[j] = stand(&self.bodies[j], b);
                let now = self.cost(&s, i, hard) + self.cost(&s, j, hard);
                if now > was && dice.unit() >= ((was - now) / heat).exp() {
                    s[i] = stand(&self.bodies[i], old);
                    s[j] = stand(&self.bodies[j], other);
                }
                continue;
            }
            let was = self.cost(&s, i, hard);
            let mut at = old.clone();
            if kind < 5 {
                at.turn = (at.turn + 90.0 * (1 + dice.below(3)) as f64) % 360.0;
            }
            if kind >= 4 {
                let reach = (span * 0.6 * (1.0 - f).powi(2)).max(1.0);
                for v in &mut at.at {
                    *v = snap(*v + reach * (2.0 * dice.unit() - 1.0));
                }
            }
            s[i] = stand(&self.bodies[i], at);
            let now = self.cost(&s, i, hard);
            if now > was && dice.unit() >= ((was - now) / heat).exp() {
                s[i] = stand(&self.bodies[i], old);
            }
        }
        let done = self.settle(&mut s, lo, hi);
        self.polish(&mut s, &done);
        (s, done)
    }

    /// Gives every part a place of its own, the big ones first.
    fn settle(&self, s: &mut [Stand], lo: P, hi: P) -> Vec<bool> {
        let mut done: Vec<bool> = self.bodies.iter().map(|b| !b.moves).collect();
        let area = |i: usize| {
            let b = &self.bodies[i];
            (b.hi[0] - b.lo[0]) * (b.hi[1] - b.lo[1])
        };
        let mut order: Vec<usize> = (0..s.len()).filter(|&i| !done[i]).collect();
        order.sort_by(|&a, &b| area(b).total_cmp(&area(a)).then(a.cmp(&b)));
        for i in order {
            if self.fits(s, i, &done) {
                done[i] = true;
                continue;
            }
            // The nearest free place, in every quarter turn. Rings of points
            // round where it was, wider each time.
            let from = s[i].at.clone();
            let step = 0.4;
            let far_off = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / step) as i32 + 2;
            let mut best: Option<(f64, Stand)> = None;
            for ring in 0..=far_off {
                for x in -ring..=ring {
                    let edge = x.abs() == ring;
                    let mut y = -ring;
                    while y <= ring {
                        let at = [
                            snap(from.at[0] + x as f64 * step),
                            snap(from.at[1] + y as f64 * step),
                        ];
                        y += if edge { 1 } else { (2 * ring).max(1) };
                        if at[0] < lo[0] || at[0] > hi[0] || at[1] < lo[1] || at[1] > hi[1] {
                            continue;
                        }
                        for q in 0..4 {
                            let turn = (from.turn + 90.0 * q as f64) % 360.0;
                            let to = Place {
                                at,
                                turn,
                                ..from.clone()
                            };
                            s[i] = stand(&self.bodies[i], to);
                            if self.fits(s, i, &done) {
                                let c = self.cost(s, i, 0.0);
                                if best.as_ref().is_none_or(|b| c < b.0) {
                                    best = Some((c, s[i].clone()));
                                }
                            }
                        }
                    }
                }
                if best.is_some() && ring % 4 == 0 {
                    break;
                }
            }
            match best {
                Some((_, b)) => {
                    s[i] = b;
                    done[i] = true;
                }
                None => s[i] = stand(&self.bodies[i], from),
            }
        }
        done
    }

    /// Small moves that help and keep everything apart.
    fn polish(&self, s: &mut [Stand], done: &[bool]) {
        for _ in 0..30 {
            let mut better = false;
            for i in (0..s.len()).filter(|&i| self.bodies[i].moves && done[i]) {
                if self.stop.load(Relaxed) {
                    return;
                }
                let mut best = (self.cost(s, i, 1000.0) - 1e-6, s[i].clone());
                let from = s[i].at.clone();
                for q in 0..4 {
                    for (x, y) in [
                        (0, 0),
                        (1, 0),
                        (-1, 0),
                        (0, 1),
                        (0, -1),
                        (4, 0),
                        (-4, 0),
                        (0, 4),
                        (0, -4),
                    ] {
                        let to = Place {
                            at: [
                                snap(from.at[0] + x as f64 * SNAP),
                                snap(from.at[1] + y as f64 * SNAP),
                            ],
                            turn: (from.turn + 90.0 * q as f64) % 360.0,
                            ..from.clone()
                        };
                        s[i] = stand(&self.bodies[i], to);
                        if self.fits(s, i, done) {
                            let c = self.cost(s, i, 1000.0);
                            if c < best.0 {
                                best = (c, s[i].clone());
                                better = true;
                            }
                        }
                    }
                }
                s[i] = best.1;
            }
            if !better {
                break;
            }
        }
    }
}

fn ground(name: &str) -> bool {
    let n = name.to_uppercase();
    n.contains("GND") || ["VSS", "0V", "GROUND", "EARTH"].contains(&n.as_str())
}

fn letters(p: &Part) -> String {
    let t = p.name.trim_end_matches(|c: char| c.is_ascii_digit());
    t.to_uppercase()
}

fn is_a(p: &Part, words: &[&str], starts: &[&str]) -> bool {
    let k = p.kind.to_lowercase();
    words.iter().any(|w| k.contains(w)) || starts.contains(&letters(p).as_str())
}

/// Farads of "100n", "4.7u" or "4u7", for putting the small ones first.
fn farads(v: &str) -> f64 {
    let v = v.trim().trim_end_matches(['F', 'f']);
    let mut number = String::new();
    let mut scale = 1.0;
    for c in v.chars() {
        match c {
            '0'..='9' | '.' => number.push(c),
            'p' | 'n' | 'u' | 'µ' | 'μ' | 'm' => {
                scale = match c {
                    'p' => 1e-12,
                    'n' => 1e-9,
                    'm' => 1e-3,
                    _ => 1e-6,
                };
                if !number.contains('.') {
                    number.push('.');
                }
            }
            _ => break,
        }
    }
    number.parse().unwrap_or(1.0) * scale
}

fn bodies(d: &Design, keep: bool, left: &mut Vec<Left>) -> Vec<Body> {
    let mut nets = std::collections::HashMap::new();
    for (i, n) in d.nets.iter().enumerate() {
        for p in &n.pins {
            nets.entry((p.part, p.pin.as_str())).or_insert(i);
        }
    }
    let track = d.rules.track + d.rules.clearance;
    let room = if d.board.layers < 2 { 1.6 } else { 1.0 };
    let mut out = vec![];
    for (i, part) in d.parts.iter().enumerate() {
        let Some(f) = d.footprint(&part.footprint) else {
            left.push(Left {
                part: part.id,
                name: part.name.clone(),
                why: if part.footprint.is_empty() {
                    "It has no footprint yet.".into()
                } else {
                    format!("There is no footprint called {}.", part.footprint)
                },
            });
            continue;
        };
        // The room it asks for, never less than its body and its pads.
        let half = [f.body[0] / 2.0, f.body[1] / 2.0];
        let (mut lo, mut hi) = (half.map(|v| -v), half);
        let mut grow = |a: P, b: P| {
            for k in 0..2 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(b[k]);
            }
        };
        f.court.iter().for_each(|p| grow(*p, *p));
        let spare = d.rules.clearance / 2.0;
        for p in &f.pads {
            let size = if p.bare { [p.drill; 2] } else { p.size };
            let (a, b) = check::Shape::rect(p.at, size, p.turn, p.round).bounds();
            grow([a[0] - spare, a[1] - spare], [b[0] + spare, b[1] + spare]);
        }
        let pads: Vec<(P, Option<usize>)> = (f.pads.iter().filter(|p| !p.bare))
            .map(|p| (p.at, nets.get(&(part.id, p.pin.as_str())).copied()))
            .collect();
        let mut own: Vec<usize> = pads.iter().filter_map(|p| p.1).collect();
        own.sort_unstable();
        own.dedup();
        let joined = pads.iter().filter(|p| p.1.is_some()).count() as f64;
        let plugs = [
            "connector",
            "header",
            "usb",
            "jack",
            "terminal",
            "socket",
            "screw",
        ];
        let role = if own.is_empty() && is_a(part, &["hole", "mount"], &["H", "MH"]) {
            Role::Corner
        } else if is_a(part, &plugs, &["J", "P", "CN", "CON"]) {
            Role::Edge
        } else {
            Role::Plain
        };
        out.push(Body {
            part: i,
            lo,
            hi,
            pads,
            nets: own,
            through: f.pads.iter().any(|p| p.drill > 0.0),
            moves: !part.place.as_ref().is_some_and(|p| p.fixed || keep),
            back: part.place.as_ref().is_some_and(|p| p.back),
            role,
            gap: track * room * (0.8 + 0.3 * joined.sqrt()),
        });
    }
    out
}

/// A net's (body, pad) pairs and what a millimetre of it costs.
type Wish = (Vec<(usize, usize)>, f64);

/// What each net's length costs, and which capacitor belongs to which pin.
fn wishes(d: &Design, bodies: &[Body]) -> (Vec<Wish>, Vec<Pull>) {
    let part = |b: usize| &d.parts[bodies[b].part];
    let pin = |b: usize, p: usize| {
        let f = d.footprint(&part(b).footprint).unwrap_or_default();
        let mut pads = f.pads.into_iter().filter(|p| !p.bare);
        pads.nth(p).map(|p| p.pin)
    };
    let mut nets: Vec<Wish> = vec![(vec![], 1.0); d.nets.len()];
    for (b, body) in bodies.iter().enumerate() {
        for (p, pad) in body.pads.iter().enumerate() {
            if let Some(n) = pad.1 {
                nets[n].0.push((b, p));
            }
        }
    }
    for (n, (pins, w)) in nets.iter_mut().enumerate() {
        let name = &d.nets[n].name;
        let poured = d.board.zones.iter().any(|z| &z.net == name);
        let clock = |p: &(usize, usize)| is_a(part(p.0), &["crystal", "resonator"], &["Y", "XTAL"]);
        *w = if poured || (ground(name) && pins.len() > 5) {
            0.08
        } else if pins.len() > 7 {
            0.3
        } else if pins.iter().any(clock) {
            4.0
        } else {
            1.0
        };
    }
    let mut caps: Vec<(f64, usize, usize, usize)> = vec![];
    for (b, body) in bodies.iter().enumerate() {
        if body.pads.len() != 2 || !is_a(part(b), &["capacitor"], &["C"]) {
            continue;
        }
        if let (Some(x), Some(y)) = (body.pads[0].1, body.pads[1].1) {
            let (gx, gy) = (ground(&d.nets[x].name), ground(&d.nets[y].name));
            if gx != gy {
                let (p, n) = if gx { (1, y) } else { (0, x) };
                caps.push((farads(&part(b).value), b, p, n));
            }
        }
    }
    caps.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut pulls = vec![];
    let mut served: std::collections::HashMap<(usize, usize), usize> = Default::default();
    for (_, b, p, n) in caps {
        let chip = |q: &(usize, usize)| {
            let o = &bodies[q.0];
            o.role == Role::Plain && o.pads.len() > 2
        };
        let mut pins: Vec<_> = nets[n].0.iter().copied().filter(chip).collect();
        // Where the diagram knows which pins take or give power, only those.
        let feeds = |q: &(usize, usize)| {
            let name = pin(q.0, q.1);
            d.symbol(&part(q.0).kind).is_some_and(|s| {
                s.pins.iter().any(|x| {
                    Some(&x.pin) == name.as_ref()
                        && matches!(x.does, PinKind::PowerIn | PinKind::PowerOut)
                })
            })
        };
        let power: Vec<_> = pins.iter().copied().filter(feeds).collect();
        if !power.is_empty() {
            pins = power;
        }
        // Every chip gets one before any gets its second, and what makes the
        // power comes after what uses it.
        let key = |q: &(usize, usize)| {
            let times = served.get(q).copied().unwrap_or(0);
            let chip = served.keys().any(|s| s.0 == q.0);
            (times, is_a(part(q.0), &["regulator"], &[]), chip, *q)
        };
        if let Some(q) = pins.iter().copied().min_by_key(key) {
            *served.entry(q).or_default() += 1;
            pulls.push(Pull { a: (b, p), b: q });
        }
    }
    (nets, pulls)
}

/// A sensible edge round this many parts: four by three, whole millimetres.
fn suggest(bodies: &[Body], d: &Design, scale: f64) -> Vec<P> {
    let margin = d.rules.edge + 0.2;
    let mut area = 0.0;
    let (mut long, mut short) = (0f64, 0f64);
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for b in bodies {
        let s = [b.hi[0] - b.lo[0], b.hi[1] - b.lo[1]];
        area += (s[0] + 2.0 * b.gap) * (s[1] + 2.0 * b.gap);
        long = long.max(s[0].max(s[1]));
        short = short.max(s[0].min(s[1]));
        if let (false, Some(p)) = (b.moves, &d.parts[b.part].place) {
            let (a, c) = Shape::rect(b.lo, b.hi, p).bounds();
            for k in 0..2 {
                lo[k] = lo[k].min(a[k] - margin);
                hi[k] = hi[k].max(c[k] + margin);
            }
        }
    }
    area *= 1.25 * scale;
    let around = 2.0 * margin + 1.0;
    let mut w = (area * 4.0 / 3.0).sqrt().max(long + around);
    let mut h = (area / w).max(w * 0.5).max(short + around);
    let mut from = [0.0, 0.0];
    if lo[0] < hi[0] {
        w = w.max(hi[0] - lo[0]);
        h = h.max(hi[1] - lo[1]);
        from = [(lo[0] + hi[0] - w) / 2.0, (lo[1] + hi[1] - h) / 2.0].map(|v| v.floor());
        // Rounding down must not leave a held part outside.
        w = w.max(hi[0] - from[0]);
        h = h.max(hi[1] - from[1]);
    }
    let (w, h) = (w.ceil(), h.ceil());
    let [x, y] = from;
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

pub fn place(d: &Design, keep: bool, stop: &AtomicBool) -> Result<(Design, Report), String> {
    let clock = std::time::Instant::now();
    if d.parts.is_empty() {
        return Err("There are no parts to place yet.".into());
    }
    let mut r = Report::default();
    let bodies = bodies(d, keep, &mut r.left);
    let mut out = d.clone();
    if bodies.is_empty() {
        return Err(
            "None of the parts has a footprint the library knows, so none can be placed.".into(),
        );
    }
    let own_edge = d.board.outline.first().is_some_and(|e| e.len() > 2);
    let (nets, pulls) = wishes(d, &bodies);
    let mut pulled = vec![vec![]; bodies.len()];
    for (k, p) in pulls.iter().enumerate() {
        pulled[p.a.0].push(k);
        pulled[p.b.0].push(k);
    }
    let fixed: Vec<Option<Place>> = (bodies.iter())
        .map(|b| (!b.moves).then(|| d.parts[b.part].place.clone()).flatten())
        .collect();
    let mut job = Job {
        bodies,
        nets,
        pulls,
        pulled,
        outline: d.board.outline.clone(),
        lines: vec![],
        margin: d.rules.edge + 0.2,
        stop,
    };
    let mut best: Option<Try> = None;
    // An edge of our own may grow until everything has room.
    for scale in [1.0, 1.2, 1.5, 2.0] {
        if !own_edge {
            job.outline = vec![suggest(&job.bodies, d, scale)];
        }
        job.lines = outline_lines(&job.outline);
        let mut tries: Vec<Try> = (0..6u64)
            .into_par_iter()
            .map(|k| {
                let (stands, done) = job.run(k + 1, &fixed, k == 0);
                Try {
                    lost: done.iter().filter(|d| !**d).count(),
                    cost: job.total(&stands),
                    stands,
                    done,
                }
            })
            .collect();
        // The sort keeps equals in order, so the answer is always the same.
        tries.sort_by(|a, b| a.lost.cmp(&b.lost).then(a.cost.total_cmp(&b.cost)));
        best = Some(tries.swap_remove(0));
        if own_edge || stop.load(Relaxed) || best.as_ref().is_some_and(|b| b.lost == 0) {
            break;
        }
    }
    let Try { stands, done, .. } = best.unwrap();
    let mut moved = vec![false; d.nets.len()];
    for ((b, s), &ok) in job.bodies.iter().zip(&stands).zip(&done) {
        if !b.moves {
            continue;
        }
        let part = &mut out.parts[b.part];
        let to = ok.then(|| s.at.clone());
        if to != part.place {
            b.nets.iter().for_each(|&n| moved[n] = true);
        }
        part.place = to;
        if ok {
            r.placed += 1;
        } else {
            r.left.push(Left {
                part: part.id,
                name: part.name.clone(),
                why: "There is no room left for it. Make the board bigger.".into(),
            });
        }
    }
    if !own_edge {
        let [a, _, c, _] = job.outline[0][..] else {
            unreachable!()
        };
        r.board = Some([c[0] - a[0], c[1] - a[1]]);
        out.board.outline = job.outline.clone();
        r.notes.push(format!(
            "The board had no edge, so one of {} by {} mm is suggested.",
            c[0] - a[0],
            c[1] - a[1]
        ));
    }
    // Tracks to where a part was are no use now.
    let stale = |net: &str| {
        d.nets
            .iter()
            .position(|n| n.name == net)
            .is_some_and(|n| moved[n])
    };
    let before = out.board.tracks.len() + out.board.vias.len();
    out.board.tracks.retain(|t| t.fixed || !stale(&t.net));
    out.board.vias.retain(|v| v.fixed || !stale(&v.net));
    if out.board.tracks.len() + out.board.vias.len() < before {
        r.notes
            .push("Tracks of the parts that moved were taken away. Route the board again.".into());
    }
    let wire: f64 = (0..job.nets.len()).map(|n| job.net(&stands, n)).sum();
    r.wire_mm = (wire * 10.0).round() / 10.0;
    let clash = (0..stands.len()).any(|i| {
        !job.bodies[i].moves
            && (0..i).any(|j| !job.bodies[j].moves && job.shared(&stands, i, j, 0.0) > 0.0)
    });
    if clash {
        r.notes
            .push("Some parts that are held in place stand on each other.".into());
    }
    r.stopped = stop.load(Relaxed);
    r.seconds = clock.elapsed().as_secs_f64();
    r.says = format!("{} placed.", plural(r.placed, "part"));
    if let Some([w, h]) = r.board {
        r.says += &format!(" The edge, {w} by {h} mm, is a suggestion.");
    }
    if !r.left.is_empty() {
        let names: Vec<_> = r.left.iter().map(|l| l.name.as_str()).collect();
        r.says += &format!(" Not on the board: {}.", names.join(", "));
    }
    if r.stopped {
        r.says = format!("Stopped early. {}", r.says);
    }
    Ok((out, r))
}

struct Try {
    lost: usize,
    cost: f64,
    stands: Vec<Stand>,
    done: Vec<bool>,
}
