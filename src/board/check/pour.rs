//! The copper of the zones, as far as the rules let it run.
//!
//! Where zones of different nets overlap, the smaller one is filled first and
//! the larger one goes round it, so an area drawn inside a ground plane shows.
//! Pads of the zone's own net are joined by up to four narrow bridges, so they
//! can still be soldered; its vias and tracks are joined all round.
use super::shapes::*;
use crate::board::{Design, P};
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::Vec2;
use manifold_rust::types::OpType;
use rayon::prelude::*;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};

/// Curves are drawn with straight lines, so the fill stays this much further
/// away than asked and never comes nearer than the rules.
const SPARE: f64 = 0.003;
/// The narrowest bridge from a zone to a pad.
const BRIDGE: f64 = 0.25;
/// How far a bridge runs into the fill.
const BITE: f64 = 0.02;

/// One piece of copper with the holes in it, neither closed by repeating a
/// point. Written out as one list: the outline, then each hole.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filled {
    pub outline: Vec<P>,
    pub holes: Vec<Vec<P>>,
}

impl Serialize for Filled {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_seq(std::iter::once(&self.outline).chain(&self.holes))
    }
}

/// What a zone comes to.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Fill {
    /// Its place in `board.zones`.
    pub zone: usize,
    pub net: String,
    pub layer: u8,
    pub shapes: Vec<Filled>,
    /// How many pieces were left out because they touched nothing.
    pub dropped: usize,
    /// For each shape, the copper of its net that it touches, as `copper` lists it.
    #[serde(skip)]
    pub touches: Vec<Vec<usize>>,
}

/// Two shapes that touch, each as its zone and its place in that zone's fill.
pub type Meet = [(usize, usize); 2];

/// All zones filled, and which pieces of different zones of one net meet:
/// (zone, shape) and (zone, shape).
#[derive(Clone, Debug, Default)]
pub struct Poured {
    pub fills: Vec<Fill>,
    pub meets: Vec<Meet>,
}

/// Every zone filled, in the order of `board.zones`.
pub fn pour(d: &Design) -> Vec<Fill> {
    let pads = pads_on_board(d);
    let copper = copper(d, &pads);
    pour_with(d, &pads, &copper, &AtomicBool::new(false)).fills
}

/// How far copper stays from a hole without copper: it is an edge of the board too.
pub(super) fn hole_gap(d: &Design) -> f64 {
    d.rules.edge
}

fn section(line: &[P]) -> CrossSection {
    let points: Vec<Vec2> = line.iter().map(|p| Vec2::new(p[0], p[1])).collect();
    CrossSection::hull_points(&points)
}

fn region(lines: &[Vec<P>]) -> CrossSection {
    let turn = |(i, l): (usize, &Vec<P>)| {
        let mut l: Vec<Vec2> = l.iter().map(|p| Vec2::new(p[0], p[1])).collect();
        if (area(&lines[i]) > 0.0) != (i == 0) {
            l.reverse();
        }
        l
    };
    let lines = lines.iter().enumerate().map(turn).collect();
    CrossSection::from_polygons_fill(lines)
}

/// A piece of fill whose lines are sorted into strips, to ask quickly what is in it.
pub(super) struct Piece {
    pub shape: Filled,
    lo: P,
    hi: P,
    step: f64,
    rows: Vec<Vec<(P, P)>>,
}

impl Piece {
    pub fn new(shape: Filled) -> Piece {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in &shape.outline {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let lines = || std::iter::once(&shape.outline).chain(&shape.holes);
        let count = lines().map(Vec::len).sum::<usize>().div_ceil(8).min(1000);
        let mut piece = Piece {
            lo,
            hi,
            step: ((hi[1] - lo[1]) / count as f64).max(1e-9),
            rows: vec![vec![]; count],
            shape: Filled::default(),
        };
        for l in lines() {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                let (r0, r1) = piece.strip(a[1].min(b[1]), a[1].max(b[1]));
                for r in &mut piece.rows[r0..=r1] {
                    r.push((a, b));
                }
            }
        }
        piece.shape = shape;
        piece
    }

    fn strip(&self, from: f64, to: f64) -> (usize, usize) {
        let at = |y: f64| ((y - self.lo[1]) / self.step).max(0.0) as usize;
        let top = self.rows.len() - 1;
        (at(from).min(top), at(to).min(top))
    }

    pub fn holds(&self, p: P) -> bool {
        if (0..2).any(|k| p[k] < self.lo[k] || p[k] > self.hi[k]) {
            return false;
        }
        let mut odd = false;
        for (a, b) in &self.rows[self.strip(p[1], p[1]).0] {
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            {
                odd = !odd;
            }
        }
        odd
    }

    pub fn touches(&self, s: &Shape) -> bool {
        let (lo, hi) = s.bounds();
        if (0..2).any(|k| hi[k] < self.lo[k] - HAIR || lo[k] > self.hi[k] + HAIR) {
            return false;
        }
        if s.core.iter().any(|p| self.holds(*p)) {
            return true;
        }
        let (r0, r1) = self.strip(lo[1] - HAIR, hi[1] + HAIR);
        self.rows[r0..=r1].iter().flatten().any(|(a, b)| {
            a[0].min(b[0]) <= hi[0] + HAIR
                && a[0].max(b[0]) >= lo[0] - HAIR
                && s.gap(&Shape::line(*a, *b, 0.0)).0 <= HAIR
        })
    }

    fn meets(&self, o: &Piece) -> bool {
        if (0..2).any(|k| self.hi[k] < o.lo[k] || o.hi[k] < self.lo[k]) {
            return false;
        }
        let ends = |p: &Piece| p.shape.outline.clone();
        if ends(self).iter().any(|p| o.holds(*p)) || ends(o).iter().any(|p| self.holds(*p)) {
            return true;
        }
        let n = self.shape.outline.len();
        (0..n).any(|i| {
            let line = (self.shape.outline[i], self.shape.outline[(i + 1) % n]);
            o.touches(&Shape::line(line.0, line.1, 0.0))
        })
    }
}

/// Each outline with the holes that are in it.
fn pieces(c: &CrossSection) -> Vec<Piece> {
    c.decompose()
        .iter()
        .filter_map(|part| {
            let mut shape = Filled::default();
            for l in part.to_polygons() {
                let l: Vec<P> = l.iter().map(|p| [p.x, p.y]).collect();
                if area(&l) > 0.0 {
                    shape.outline = l;
                } else {
                    shape.holes.push(l);
                }
            }
            (shape.outline.len() > 2).then(|| Piece::new(shape))
        })
        .collect()
}

fn apart(a: (P, P), b: (P, P), by: f64) -> bool {
    (0..2).any(|k| a.0[k] > b.1[k] + by || b.0[k] > a.1[k] + by)
}

/// Something the fill keeps away from, and how far.
struct Block<'a> {
    shape: &'a Shape,
    bounds: (P, P),
    keep: f64,
    /// A pad of the zone's own net, by its number: bridges cross its gap.
    own: Option<usize>,
}

/// Where the bridges of a pad end, for those that reach the fill without
/// coming too near anything: the middle of the pad to each end.
fn bridges(
    pad: &PadOnBoard,
    (wide, gap, thin): (f64, f64, f64),
    blocks: &[Block],
    free: impl Fn(P) -> bool,
) -> Vec<(P, P)> {
    let far = gap + thin + SPARE + BITE;
    let mut around = pad.shape.bounds();
    for k in 0..2 {
        around.0[k] -= far;
        around.1[k] += far;
    }
    let close: Vec<&Block> = blocks
        .iter()
        .filter(|b| b.shape != &pad.shape && !apart(around, b.bounds, b.keep + wide))
        .collect();
    let place = crate::board::Place {
        at: pad.at,
        turn: pad.turn,
        ..Default::default()
    };
    [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]]
        .into_iter()
        .filter_map(|[x, y]: P| {
            let long = (x * pad.size[0]).abs().max((y * pad.size[1]).abs()) / 2.0 + far;
            let end = on_board(&place, [x * long, y * long]);
            let tip = Shape::disc(end, 0.0);
            let whole = Shape::line(pad.at, end, wide);
            let ok = close.iter().all(|b| {
                // Copper all round the tip, and the bridge clear of other nets.
                tip.gap(b.shape).0 >= b.keep + thin + SPARE
                    && (b.own.is_some() || whole.gap(b.shape).0 >= b.keep - HAIR)
            });
            (ok && free(end)).then_some((pad.at, end))
        })
        .collect()
}

pub(super) fn pour_with(
    d: &Design,
    pads: &[PadOnBoard],
    copper: &[Copper],
    stop: &AtomicBool,
) -> Poured {
    let zones = &d.board.zones;
    let mut layers: Vec<u8> = zones.iter().map(|z| z.layer).collect();
    layers.sort();
    layers.dedup();
    let edge = d.board.outline.first().is_some_and(|o| o.len() > 2);
    let rim: Vec<Shape> = d
        .board
        .outline
        .iter()
        .flat_map(|l| (0..l.len()).map(|i| Shape::line(l[i], l[(i + 1) % l.len()], 0.0)))
        .collect();
    let boxes: Vec<(P, P)> = copper.iter().map(|c| c.shape.bounds()).collect();

    let done: Vec<(Vec<Fill>, Vec<Meet>)> = layers
        .par_iter()
        .map(|&layer| {
            let mut order: Vec<usize> = (0..zones.len())
                .filter(|z| zones[*z].layer == layer)
                .collect();
            order.sort_by(|a, b| {
                let size = |z: usize| area(&zones[z].outline).abs();
                size(*a).total_cmp(&size(*b)).then(a.cmp(b))
            });
            let mut filled: Vec<(Fill, Vec<Piece>)> = Vec::new();
            for z in order {
                let zone = &zones[z];
                let mut fill = Fill {
                    zone: z,
                    net: zone.net.clone(),
                    layer,
                    ..Default::default()
                };
                if zone.outline.len() < 3
                    || layer >= d.board.layers.max(1)
                    || stop.load(Ordering::Relaxed)
                {
                    filled.push((fill, vec![]));
                    continue;
                }
                let own = |net: &str| net == zone.net && !net.is_empty();
                let (lo, hi) = Shape {
                    core: zone.outline.clone(),
                    r: 0.0,
                }
                .bounds();
                let room = clearance_of(d, &zone.net);
                let mut blocks: Vec<Block> = Vec::new();
                let mut add = |shape, bounds, keep, own| {
                    if !apart((lo, hi), bounds, keep) {
                        blocks.push(Block {
                            shape,
                            bounds,
                            keep,
                            own,
                        });
                    }
                };
                // The nets on one layer are few, their copper is not.
                let mut asked = std::collections::HashMap::new();
                for (c, b) in copper.iter().zip(&boxes).filter(|(c, _)| c.on(layer)) {
                    if !own(&c.net) {
                        let keep = *asked
                            .entry(c.net.as_str())
                            .or_insert_with(|| clearance(d, &c.net, &zone.net));
                        add(&c.shape, *b, keep, None);
                    } else if let Owner::Pad(i) = c.owner {
                        add(&c.shape, *b, room, Some(i));
                    }
                }
                for p in pads.iter().filter(|p| p.bare) {
                    add(&p.shape, p.shape.bounds(), hole_gap(d), None);
                }
                for s in &rim {
                    add(s, s.bounds(), d.rules.edge, None);
                }
                // The zone's own edge: the fill may touch it.
                let line = &zone.outline;
                let border: Vec<Shape> = (0..line.len())
                    .map(|i| Shape::line(line[i], line[(i + 1) % line.len()], 0.0))
                    .collect();
                blocks.extend(border.iter().map(|s| Block {
                    shape: s,
                    bounds: s.bounds(),
                    keep: -SPARE,
                    own: None,
                }));
                // Everything is cut away wider by half the narrowest track, and
                // what is left is grown by as much again. So nothing narrower
                // than a track is left standing.
                let thin = (d.rules.track / 2.0).max(0.01);
                let mut whole = region(std::slice::from_ref(line));
                if edge {
                    whole = whole.intersection(&region(&d.board.outline));
                }
                let before: Vec<(f64, &Piece)> = filled
                    .iter()
                    .filter(|(f, _)| !own(&f.net))
                    .flat_map(|(f, p)| {
                        let keep = clearance(d, &f.net, &zone.net);
                        p.iter().map(move |p| (keep, p))
                    })
                    .collect();
                let wide = width_of(d, &zone.net).max(BRIDGE);
                let free = |p: P| {
                    inside(std::slice::from_ref(line), p) && (!edge || inside(&d.board.outline, p))
                };
                let corners: Vec<Vec<CrossSection>> = blocks
                    .par_iter()
                    .filter_map(|b| b.own.map(|i| (b, &pads[i])))
                    .map(|(b, pad)| {
                        // Less wide than the pad, but never too narrow to stand.
                        let wide = wide.min(pad.size[0]).min(pad.size[1]);
                        let wide = wide.max(2.0 * thin + 0.02);
                        let gap = section(&b.shape.outline(b.keep + thin + SPARE));
                        let mut cut = vec![gap];
                        for (from, to) in bridges(pad, (wide, room, thin), &blocks, free) {
                            let clear = |(keep, p): &(f64, &Piece)| {
                                !p.touches(&Shape::line(from, to, wide + 2.0 * keep))
                            };
                            if before.iter().all(clear) {
                                let half = Shape::line(from, to, 0.0);
                                cut.push(section(&half.outline(wide / 2.0 - thin)));
                            }
                        }
                        if cut.len() == 1 {
                            return cut;
                        }
                        let left = CrossSection::batch_boolean(&cut, OpType::Subtract);
                        vec![left]
                    })
                    .collect();
                let mut cut = vec![whole];
                cut.extend(
                    blocks
                        .iter()
                        .filter(|b| b.own.is_none())
                        .map(|b| section(&b.shape.outline(b.keep + thin + SPARE))),
                );
                cut.extend(corners.into_iter().flatten());
                cut.extend(before.iter().map(|(keep, p)| {
                    // Rounded a little short by its straight lines, so a little more.
                    let mut lines = vec![p.shape.outline.clone()];
                    lines.extend(p.shape.holes.iter().cloned());
                    let by = (keep + thin) * 1.01 + SPARE;
                    region(&lines).offset_with_params(by, 1, 2.0, 24)
                }));
                let base = CrossSection::batch_boolean(&cut, OpType::Subtract);
                let mut parts = if base.is_empty() {
                    vec![]
                } else {
                    pieces(&base.offset_with_params(thin, 1, 2.0, 16))
                };
                let mine: Vec<usize> = (0..copper.len())
                    .filter(|i| {
                        let c = &copper[*i];
                        c.on(layer) && own(&c.net) && !apart((lo, hi), boxes[*i], 0.0)
                    })
                    .collect();
                let mut touches: Vec<Vec<usize>> = parts
                    .par_iter()
                    .map(|p| {
                        let hit = |i: &usize| p.touches(&copper[*i].shape);
                        mine.iter().copied().filter(hit).collect()
                    })
                    .collect();
                // A zone with nothing of its net near it is shown whole. Pieces
                // that may meet another zone of the net are looked at afterwards.
                let twin = zones
                    .iter()
                    .enumerate()
                    .any(|(i, o)| i != z && o.layer == layer && own(&o.net) && o.outline.len() > 2);
                if !mine.is_empty() && !twin {
                    let all = parts.len();
                    let keep: Vec<bool> = touches.iter().map(|t| !t.is_empty()).collect();
                    let mut k = keep.iter();
                    parts.retain(|_| *k.next().unwrap());
                    touches.retain(|t| !t.is_empty());
                    fill.dropped = all - parts.len();
                }
                fill.touches = touches;
                filled.push((fill, parts));
            }
            let meets = settle(&mut filled);
            let fills = filled.into_iter().map(|(mut f, p)| {
                f.shapes = p.into_iter().map(|p| p.shape).collect();
                f
            });
            (fills.collect(), meets)
        })
        .collect();
    let mut all = Poured::default();
    for (fills, meets) in done {
        all.fills.extend(fills);
        all.meets.extend(meets);
    }
    all.fills.sort_by_key(|f| f.zone);
    all
}

/// Zones of one net that overlap on a layer count as one: a piece stays when
/// it touches copper of the net, straight or through another zone.
fn settle(filled: &mut [(Fill, Vec<Piece>)]) -> Vec<Meet> {
    let mut meets: Vec<Meet> = Vec::new();
    for a in 0..filled.len() {
        for b in a + 1..filled.len() {
            if filled[a].0.net != filled[b].0.net || filled[a].0.net.is_empty() {
                continue;
            }
            for (i, p) in filled[a].1.iter().enumerate() {
                for (j, q) in filled[b].1.iter().enumerate() {
                    if p.meets(q) {
                        meets.push([(a, i), (b, j)]);
                    }
                }
            }
        }
    }
    let mut alive: Vec<Vec<bool>> = filled
        .iter()
        .map(|(f, _)| f.touches.iter().map(|t| !t.is_empty()).collect())
        .collect();
    loop {
        let mut more = false;
        for [(a, i), (b, j)] in &meets {
            if alive[*a][*i] != alive[*b][*j] {
                alive[*a][*i] = true;
                alive[*b][*j] = true;
                more = true;
            }
        }
        if !more {
            break;
        }
    }
    let nets: Vec<(String, bool)> = filled
        .iter()
        .enumerate()
        .map(|(z, (f, _))| (f.net.clone(), alive[z].iter().any(|a| *a)))
        .collect();
    let mut now: Vec<Vec<usize>> = Vec::new();
    for (z, (f, parts)) in filled.iter_mut().enumerate() {
        let some = nets.iter().any(|(n, live)| *n == f.net && *live);
        let keep = |i: usize| !some || alive[z][i];
        let mut place = Vec::new();
        let mut next = 0;
        for i in 0..parts.len() {
            place.push(next);
            next += keep(i) as usize;
        }
        f.dropped += parts.len() - next;
        let mut i = 0;
        parts.retain(|_| {
            i += 1;
            keep(i - 1)
        });
        let mut i = 0;
        f.touches.retain(|_| {
            i += 1;
            keep(i - 1)
        });
        now.push(place);
    }
    // Pieces that meet live or go together, so what is left still names two.
    let gone = |(z, i): (usize, usize)| {
        let some = nets.iter().any(|(n, live)| *n == nets[z].0 && *live);
        some && !alive[z][i]
    };
    let name = |(z, i): (usize, usize)| (filled[z].0.zone, now[z][i]);
    meets
        .into_iter()
        .filter(|[a, _]| !gone(*a))
        .map(|[a, b]| [name(a), name(b)])
        .collect()
}
