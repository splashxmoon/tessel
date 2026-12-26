//! Does the copper keep to the rules, and does it make what the circuit asks for.
use super::joined::{Unjoined, groups, missing, same_net};
use super::pour::{Fill, hole_gap, pour_with};
use super::shapes::*;
use super::{list, mm, tidy};
use crate::board::{Design, Finding, P, Part, Zone};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::AtomicBool;

/// Drills wander, so holes nearer than this may break into each other. The
/// rules have no figure for it; this is what most shops ask.
const HOLES_APART: f64 = 0.25;
/// How much warmer than the air around it a track may get at its most amps.
const WARMER: f64 = 10.0;

/// The part a pad is of, or the track or via itself.
type Whose = (Option<u32>, Option<Owner>);

struct Asks {
    clear: f64,
    width: f64,
    amps: Option<f64>,
}

struct Check<'a> {
    d: &'a Design,
    pads: Vec<PadOnBoard>,
    copper: Vec<Copper>,
    boxes: Vec<(P, P)>,
    names: HashMap<u32, &'a str>,
    asks: HashMap<&'a str, Asks>,
    /// Pieces of two nets that touch.
    crossed: Vec<(usize, usize)>,
    out: Vec<Finding>,
}

fn layer_name(d: &Design, l: u8) -> String {
    match l {
        0 => "on the front".into(),
        l if l + 1 == d.board.layers => "on the back".into(),
        l => format!("on layer {}", l + 1),
    }
}

pub(super) fn board(d: &Design, stop: &AtomicBool) -> (Vec<Finding>, Vec<Unjoined>) {
    let feet = footprints(d);
    let pads = pads_with(d, &feet);
    let copper = copper(d, &pads);
    let boxes: Vec<_> = copper.iter().map(|c| c.shape.bounds()).collect();
    let poured = pour_with(d, &pads, &copper, stop);
    let mut c = Check {
        d,
        names: d.parts.iter().map(|p| (p.id, p.name.as_str())).collect(),
        asks: d
            .nets
            .iter()
            .map(|n| {
                let asks = Asks {
                    clear: clearance_of(d, &n.name),
                    width: width_of(d, &n.name),
                    amps: class_of(d, &n.name).and_then(|c| c.amps),
                };
                (n.name.as_str(), asks)
            })
            .collect(),
        pads,
        copper,
        boxes,
        crossed: vec![],
        out: vec![],
    };
    c.placed();
    c.belongs();
    let links = c.pairs();
    c.holes();
    c.sizes();
    c.edges();
    c.overlaps(&feet);
    c.texts();
    let group = groups(c.copper.len(), &links, &poured);
    let unjoined = missing(&c.pads, &c.copper, &group);
    c.open(&unjoined);
    c.loose(&links, &poured.fills);
    c.zones(&poured.fills);
    (tidy(c.out), unjoined)
}

impl Check<'_> {
    fn part(&self, id: u32) -> String {
        match self.names.get(&id) {
            Some(n) if !n.is_empty() => n.to_string(),
            _ => format!("part {id}"),
        }
    }

    fn pad(&self, i: usize) -> String {
        let p = &self.pads[i];
        if p.pin.is_empty() {
            format!("a pad of {}", self.part(p.part))
        } else {
            format!("{} pin {}", self.part(p.part), p.pin)
        }
    }

    fn owner(&self, c: &Copper) -> String {
        let of = |what: &str| {
            if c.net.is_empty() {
                format!("a {what} with no net")
            } else {
                format!("the {} {what}", c.net)
            }
        };
        match c.owner {
            Owner::Pad(i) => self.pad(i),
            Owner::Track(_) => of("track"),
            Owner::Via(_) => of("via"),
        }
    }

    fn part_of(&self, c: &Copper) -> Option<u32> {
        match c.owner {
            Owner::Pad(i) => Some(self.pads[i].part),
            _ => None,
        }
    }

    fn clear(&self, net: &str) -> f64 {
        self.asks
            .get(net)
            .map_or(self.d.rules.clearance, |a| a.clear)
    }

    fn say(&mut self, bad: bool, rule: &str, says: String) -> &mut Finding {
        let mut says = says;
        // A sentence may begin with "the GND track": it gets its capital here.
        for (small, large) in [("a ", "A "), ("the ", "The ")] {
            if let Some(rest) = says.strip_prefix(small) {
                says = format!("{large}{rest}");
            }
        }
        self.out.push(Finding {
            bad,
            rule: rule.into(),
            says,
            ..Default::default()
        });
        self.out.last_mut().unwrap()
    }

    /// The edge is there, and every part stands somewhere.
    fn placed(&mut self) {
        let d = self.d;
        let has = |p: &&Part| p.place.is_some();
        if d.board.outline.first().is_none_or(|o| o.len() < 3)
            && (d.parts.iter().any(|p| has(&p)) || !d.board.tracks.is_empty())
        {
            self.say(
                true,
                "no_edge",
                "The board has no edge yet. Draw its outline.".into(),
            );
        }
        let off: Vec<&Part> = d
            .parts
            .iter()
            .filter(|p| p.place.is_none() && !p.footprint.is_empty() && p.kind != "sim_source")
            .collect();
        if !off.is_empty() {
            let names: Vec<String> = off.iter().map(|p| self.part(p.id)).collect();
            let says = format!(
                "{} {} not on the board yet. Place {}.",
                list(&names),
                if off.len() == 1 { "is" } else { "are" },
                if off.len() == 1 { "it" } else { "them" },
            );
            self.say(true, "not_placed", says).parts = off.iter().map(|p| p.id).collect();
        }
    }

    /// Copper names a net the circuit has and a layer the board has.
    fn belongs(&mut self) {
        let b = &self.d.board;
        let tracks = b.tracks.iter().filter(|t| !t.path.is_empty());
        let zones = b.zones.iter().filter(|z| z.outline.len() > 2);
        let all: Vec<(&str, &str, Option<u8>, P)> = tracks
            .map(|t| ("track", t.net.as_str(), Some(t.layer), t.path[0]))
            .chain(b.vias.iter().map(|v| ("via", v.net.as_str(), None, v.at)))
            .chain(zones.map(|z| ("area", z.net.as_str(), Some(z.layer), z.outline[0])))
            .collect();
        for (what, net, layer, at) in all {
            if net.is_empty() {
                let says = format!(
                    "This {what} belongs to no net. Give it the net it should carry, or take it away."
                );
                let f = self.say(false, "no_net", says);
                (f.at, f.layer) = (Some(at), layer);
            } else if !self.asks.contains_key(net) {
                let says = format!(
                    "This {what} is on the net {net}, which the circuit does not have. Give it another net, or take it away."
                );
                let f = self.say(true, "unknown_net", says);
                (f.at, f.layer, f.nets) = (Some(at), layer, vec![net.into()]);
            }
            if let Some(l) = layer.filter(|l| *l >= b.layers.max(1)) {
                let says = format!(
                    "This {what} is on layer {}, but the board has only {}.",
                    l as u32 + 1,
                    b.layers
                );
                let f = self.say(true, "no_layer", says);
                (f.at, f.layer) = (Some(at), layer);
            }
        }
    }

    /// Clearance and shorts between all copper. Gives the pairs of one net that touch.
    fn pairs(&mut self) -> Vec<(usize, usize)> {
        let widest = self
            .asks
            .values()
            .map(|a| a.clear)
            .fold(self.d.rules.clearance, f64::max);
        let mut links = Vec::new();
        // The nearest place of each two things, however many pieces they have.
        let mut worst: BTreeMap<(Owner, Owner), (f64, P, usize, usize)> = BTreeMap::new();
        for (i, j) in near(&self.boxes, widest) {
            let (a, b) = (&self.copper[i], &self.copper[j]);
            if same_net(a, b) {
                if a.gap(b).is_some_and(|g| g.0 <= HAIR) {
                    links.push((i, j));
                }
                continue;
            }
            // Copper of no net at all is no fault against itself.
            let loose = |c: &Copper| c.net.is_empty() && !matches!(c.owner, Owner::Pad(_));
            if a.owner == b.owner || (loose(a) && loose(b)) {
                continue;
            }
            if let (Owner::Pad(p), Owner::Pad(q)) = (&a.owner, &b.owner) {
                let (p, q) = (&self.pads[*p], &self.pads[*q]);
                let unnamed = p.pin.is_empty() || q.pin.is_empty();
                if p.part == q.part && (p.pin == q.pin || unnamed) {
                    continue;
                }
            }
            let Some((gap, at)) = a.gap(b) else { continue };
            if gap <= HAIR {
                self.crossed.push((i, j));
            }
            if gap < self.clear(&a.net).max(self.clear(&b.net)) - HAIR {
                let key = (a.owner.clone(), b.owner.clone());
                let w = worst.entry(key).or_insert((f64::MAX, at, i, j));
                if gap < w.0 {
                    *w = (gap, at, i, j);
                }
            }
        }
        let mut tight: BTreeMap<u32, (f64, P)> = BTreeMap::new();
        for (gap, at, i, j) in worst.into_values() {
            let (a, b) = (&self.copper[i], &self.copper[j]);
            let (na, nb) = (self.owner(a), self.owner(b));
            let own = self.part_of(a).is_some() && self.part_of(a) == self.part_of(b);
            let mut parts: Vec<u32> = [a, b].iter().filter_map(|c| self.part_of(c)).collect();
            parts.dedup();
            let mut nets = vec![a.net.clone(), b.net.clone()];
            nets.retain(|n| !n.is_empty());
            let layer = a.layers.0.max(b.layers.0);
            let where_ = layer_name(self.d, layer);
            let need = self.clear(&a.net).max(self.clear(&b.net));
            let both_pads = [a, b].iter().all(|c| matches!(c.owner, Owner::Pad(_)));
            let (rule, says) = if gap <= HAIR && both_pads {
                (
                    "short",
                    format!("{na} and {nb} touch {where_}. Move them apart."),
                )
            } else if gap <= HAIR {
                let bare_pad = [(a, &na, b, &nb), (b, &nb, a, &na)]
                    .into_iter()
                    .find(|(c, ..)| c.net.is_empty() && matches!(c.owner, Owner::Pad(_)));
                match bare_pad {
                    Some((_, pad, _, other)) => (
                        "disagrees",
                        format!(
                            "{other} touches {pad}, which the circuit joins to nothing. Move the copper, or join the pin in the circuit."
                        ),
                    ),
                    None => (
                        "short",
                        format!(
                            "{na} touches {nb} {where_}, and joins two nets. Move one of them."
                        ),
                    ),
                }
            } else if own {
                let t = tight.entry(parts[0]).or_insert((gap, at));
                if gap < t.0 {
                    *t = (gap, at);
                }
                continue;
            } else {
                (
                    "clearance",
                    format!(
                        "{na} is {} from {nb} {where_}. They need {}.",
                        mm(gap),
                        mm(need)
                    ),
                )
            };
            let f = self.say(true, rule, says);
            (f.parts, f.nets) = (parts, nets);
            (f.at, f.layer) = (Some(at), Some(layer));
        }
        for (part, (gap, at)) in tight {
            let says = format!(
                "The pads of {} are {} apart, less than the clearance. That is how the part is made, so check that the shop can make it.",
                self.part(part),
                mm(gap)
            );
            let f = self.say(false, "pads_close", says);
            (f.parts, f.at) = (vec![part], Some(at));
        }
        links
    }

    /// Holes against copper and against each other.
    fn holes(&mut self) {
        let keep = hole_gap(self.d);
        let bare: Vec<usize> = (0..self.pads.len())
            .filter(|i| self.pads[*i].bare && self.pads[*i].drill > 0.0)
            .collect();
        for h in bare {
            let p = self.pads[h].clone();
            let b = p.shape.bounds();
            let mut worst: BTreeMap<Owner, (f64, P, usize)> = BTreeMap::new();
            for (i, c) in self.copper.iter().enumerate() {
                let o = &self.boxes[i];
                let far = (0..2).any(|k| o.0[k] > b.1[k] + keep || b.0[k] > o.1[k] + keep);
                if far || self.part_of(c) == Some(p.part) {
                    continue;
                }
                let (gap, at) = c.shape.gap(&p.shape);
                if gap < keep - HAIR && worst.get(&c.owner).is_none_or(|w| gap < w.0) {
                    worst.insert(c.owner.clone(), (gap, at, i));
                }
            }
            for (gap, at, i) in worst.into_values() {
                let c = &self.copper[i];
                let (what, hole) = (self.owner(c), self.part(p.part));
                let (net, layer) = (c.net.clone(), c.layers.0);
                let mut parts = vec![p.part];
                parts.extend(self.part_of(c));
                let says = if gap <= HAIR {
                    format!("{what} runs into a hole of {hole}. Move it.")
                } else {
                    format!(
                        "{what} is {} from a hole of {hole}. It needs {}.",
                        mm(gap),
                        mm(keep)
                    )
                };
                let f = self.say(true, "hole", says);
                (f.parts, f.at, f.layer) = (parts, Some(at), Some(layer));
                f.nets = if net.is_empty() { vec![] } else { vec![net] };
            }
        }
        // Every drill: where, how wide, whose part.
        let drills: Vec<(Shape, Option<u32>, String)> = self
            .pads
            .iter()
            .filter(|p| p.drill > 0.0)
            .map(|p| {
                let name = format!("a hole of {}", self.part(p.part));
                (p.hole(), Some(p.part), name)
            })
            .chain(self.d.board.vias.iter().map(|v| {
                let name = if v.net.is_empty() {
                    "a via with no net".to_string()
                } else {
                    format!("the {} via", v.net)
                };
                (Shape::disc(v.at, v.drill / 2.0), None, name)
            }))
            .collect();
        let boxes: Vec<_> = drills.iter().map(|h| h.0.bounds()).collect();
        for (i, j) in near(&boxes, HOLES_APART) {
            let (a, b) = (&drills[i], &drills[j]);
            if a.1.is_some() && a.1 == b.1 {
                continue;
            }
            let (gap, at) = a.0.gap(&b.0);
            if gap >= HOLES_APART - HAIR {
                continue;
            }
            let parts = [a.1, b.1].into_iter().flatten().collect();
            let f = if gap <= HAIR {
                let says = format!("{} and {} run into each other. Move one of them.", a.2, b.2);
                self.say(true, "holes_meet", says)
            } else {
                let says = format!(
                    "{} is {} from {}. Most shops want {} between holes.",
                    a.2,
                    mm(gap),
                    b.2,
                    mm(HOLES_APART)
                );
                self.say(false, "holes_close", says)
            };
            (f.parts, f.at) = (parts, Some(at));
        }
    }

    /// Track width, drill, via and the copper left round a hole.
    fn sizes(&mut self) {
        let (d, r) = (self.d, &self.d.rules);
        let least = |net: &str| self.asks.get(net).map_or(r.track, |a| a.width);
        let thin: Vec<_> = d
            .board
            .tracks
            .iter()
            .filter(|t| !t.path.is_empty() && t.width < least(&t.net) - HAIR)
            .map(|t| (t, least(&t.net)))
            .collect();
        for (t, need) in thin {
            let says = if t.net.is_empty() {
                format!("This track is {} wide. It needs {}.", mm(t.width), mm(need))
            } else {
                format!(
                    "the {} track is {} wide. It needs {}.",
                    t.net,
                    mm(t.width),
                    mm(need)
                )
            };
            let f = self.say(true, "track_width", says);
            (f.at, f.layer) = (Some(t.path[0]), Some(t.layer));
            f.nets = [t.net.clone()]
                .into_iter()
                .filter(|n| !n.is_empty())
                .collect();
        }
        self.amps();

        // The rules give the smallest via and its drill, and so the thinnest ring.
        let ring = ((r.via - r.drill) / 2.0).max(0.0);
        for v in &d.board.vias {
            let mut faults = Vec::new();
            if v.drill < r.drill - HAIR {
                faults.push((
                    "drill",
                    format!(
                        "has a {} hole. The smallest is {}.",
                        mm(v.drill),
                        mm(r.drill)
                    ),
                ));
            }
            if v.size < r.via - HAIR {
                faults.push((
                    "via_size",
                    format!("is {} across. It needs {}.", mm(v.size), mm(r.via)),
                ));
            } else if (v.size - v.drill) / 2.0 < ring - HAIR {
                faults.push((
                    "ring",
                    format!(
                        "has {} of copper round its hole. It needs {}.",
                        mm(((v.size - v.drill) / 2.0).max(0.0)),
                        mm(ring)
                    ),
                ));
            }
            for (rule, says) in faults {
                let who = if v.net.is_empty() {
                    "This via".to_string()
                } else {
                    format!("the {} via", v.net)
                };
                let f = self.say(true, rule, format!("{who} {says}"));
                f.at = Some(v.at);
                f.nets = [v.net.clone()]
                    .into_iter()
                    .filter(|n| !n.is_empty())
                    .collect();
            }
        }
        // One finding for a part, however many of its pads are the same.
        let mut drill: BTreeMap<u32, &PadOnBoard> = BTreeMap::new();
        let mut thin: BTreeMap<u32, (f64, P)> = BTreeMap::new();
        for p in self.pads.iter().filter(|p| p.drill > 0.0) {
            if p.drill < r.drill - HAIR {
                let w = drill.entry(p.part).or_insert(p);
                if p.drill < w.drill {
                    *w = p;
                }
            }
            let left = p.ring();
            if !p.bare && left < ring - HAIR {
                let w = thin.entry(p.part).or_insert((left, p.at));
                if left < w.0 {
                    *w = (left, p.at);
                }
            }
        }
        let small: Vec<_> = drill.iter().map(|(k, p)| (*k, p.drill, p.at)).collect();
        for (part, size, at) in small {
            let says = format!(
                "{} has a {} hole. The smallest is {}.",
                self.part(part),
                mm(size),
                mm(r.drill)
            );
            let f = self.say(true, "drill", says);
            (f.parts, f.at) = (vec![part], Some(at));
        }
        for (part, (left, at)) in thin {
            let says = format!(
                "{} has {} of copper round a hole. It needs {}.",
                self.part(part),
                mm(left.max(0.0)),
                mm(ring)
            );
            let f = self.say(true, "ring", says);
            (f.parts, f.at) = (vec![part], Some(at));
        }
    }

    /// Tracks too narrow for the amps their class carries, one finding a net.
    fn amps(&mut self) {
        let mut worst: BTreeMap<&str, (f64, f64, f64, P, u8)> = BTreeMap::new();
        for t in self.d.board.tracks.iter().filter(|t| !t.path.is_empty()) {
            let Some(amps) = self.asks.get(t.net.as_str()).and_then(|a| a.amps) else {
                continue;
            };
            let outer = t.layer == 0 || t.layer + 1 == self.d.board.layers;
            let need = width_for(amps, self.d.board.copper, outer);
            if t.width < need - HAIR && worst.get(t.net.as_str()).is_none_or(|w| t.width < w.0) {
                worst.insert(&t.net, (t.width, need, amps, t.path[0], t.layer));
            }
        }
        for (net, (width, need, amps, at, layer)) in worst {
            let says = format!(
                "the {net} track is {} wide and carries up to {amps} A. At {} it would get {WARMER} °C warmer than the air. Make it wider, or use an area.",
                mm(width),
                mm((need * 100.0).ceil() / 100.0),
            );
            let f = self.say(false, "amps", says);
            (f.nets, f.at, f.layer) = (vec![net.into()], Some(at), Some(layer));
        }
    }

    /// Copper against the edge of the board, and what lies outside it.
    fn edges(&mut self) {
        let d = self.d;
        if d.board.outline.first().is_none_or(|o| o.len() < 3) {
            return;
        }
        let rim: Vec<(Shape, (P, P))> = d
            .board
            .outline
            .iter()
            .flat_map(|l| (0..l.len()).map(|i| Shape::line(l[i], l[(i + 1) % l.len()], 0.0)))
            .map(|s| {
                let b = s.bounds();
                (s, b)
            })
            .collect();
        let keep = d.rules.edge;
        // By part for pads, by track or via for the rest: how near, and whether outside.
        let mut worst: BTreeMap<Whose, (f64, P, bool, usize)> = BTreeMap::new();
        for (i, c) in self.copper.iter().enumerate() {
            let b = &self.boxes[i];
            let mut best = (f64::MAX, c.shape.core[0]);
            for (s, o) in &rim {
                if (0..2).any(|k| o.0[k] > b.1[k] + keep || b.0[k] > o.1[k] + keep) {
                    continue;
                }
                let g = c.shape.gap(s);
                if g.0 < best.0 {
                    best = g;
                }
            }
            let out = !inside(&d.board.outline, c.shape.core[0]);
            if out || best.0 < keep - HAIR {
                let part = self.part_of(c);
                let owner = part.is_none().then(|| c.owner.clone());
                let w = worst
                    .entry((part, owner))
                    .or_insert((f64::MAX, best.1, false, i));
                if (out, -best.0) > (w.2, -w.0) {
                    *w = (best.0, best.1, out || w.2, i);
                }
            }
        }
        // A part with no copper is where its middle is.
        let with: BTreeSet<u32> = self.copper.iter().filter_map(|c| self.part_of(c)).collect();
        let lost: Vec<(u32, P)> = d
            .parts
            .iter()
            .filter(|p| !with.contains(&p.id))
            .filter_map(|p| Some((p.id, p.place.as_ref()?.at)))
            .filter(|(_, at)| !inside(&d.board.outline, *at))
            .collect();
        for (id, at) in lost {
            let says = format!(
                "{} is off the board. Move it inside the edge.",
                self.part(id)
            );
            let f = self.say(true, "off_board", says);
            (f.parts, f.at) = (vec![id], Some(at));
        }
        for ((part, _), (gap, at, out, i)) in worst {
            let c = &self.copper[i];
            let (net, layer) = (c.net.clone(), c.layers.0);
            let what = match (part, out) {
                (Some(p), true) => self.part(p),
                _ => self.owner(c),
            };
            let (rule, says) = if out {
                (
                    "off_board",
                    format!("{what} is off the board. Move it inside the edge."),
                )
            } else if gap <= HAIR {
                (
                    "edge",
                    format!("{what} runs over the edge of the board. Move it in."),
                )
            } else {
                (
                    "edge",
                    format!(
                        "{what} is {} from the edge of the board. It needs {}.",
                        mm(gap),
                        mm(keep)
                    ),
                )
            };
            let f = self.say(true, rule, says);
            (f.parts, f.at, f.layer) = (part.into_iter().collect(), Some(at), Some(layer));
            f.nets = [net].into_iter().filter(|n| !n.is_empty()).collect();
        }
    }

    /// Parts standing in each other's room.
    fn overlaps(&mut self, feet: &HashMap<&str, crate::board::library::Footprint>) {
        use crate::plate::flat::{open, touch};
        use manifold_rust::cross_section::CrossSection;
        use manifold_rust::linalg::Vec2;
        let rooms: Vec<(u32, bool, Vec<P>)> = self
            .d
            .parts
            .iter()
            .filter_map(|p| {
                let r = room(p, feet.get(p.footprint.as_str())?);
                (r.len() > 2).then(|| (p.id, p.place.as_ref().unwrap().back, r))
            })
            .collect();
        let bounds = |r: &[P]| {
            Shape {
                core: r.to_vec(),
                r: 0.0,
            }
            .bounds()
        };
        let boxes: Vec<_> = rooms.iter().map(|r| bounds(&r.2)).collect();
        let shape = |r: &[P]| {
            let l = r.iter().map(|p| Vec2::new(p[0], p[1])).collect();
            CrossSection::from_polygons_fill(vec![l])
        };
        let mut found = Vec::new();
        for (i, j) in near(&boxes, 0.0) {
            let (a, b) = (&rooms[i], &rooms[j]);
            if a.1 != b.1 {
                continue;
            }
            let (p, q) = (shape(&a.2), shape(&b.2));
            if !touch(&p, &q) {
                continue;
            }
            // Rooms side by side share an edge, and rounding makes that a sliver.
            let both = open(&p.intersection(&q), 0.002);
            if both.is_empty() {
                continue;
            }
            let c = both.bounds();
            let at = [(c.min.x + c.max.x) / 2.0, (c.min.y + c.max.y) / 2.0];
            found.push((a.0, b.0, at, a.1));
        }
        let last = self.d.board.layers.max(1) - 1;
        for (a, b, at, back) in found {
            let says = format!(
                "{} and {} stand in each other's room. Move them apart.",
                self.part(a),
                self.part(b)
            );
            let f = self.say(true, "overlap", says);
            (f.parts, f.at) = (vec![a, b], Some(at));
            f.layer = Some(if back { last } else { 0 });
        }
    }

    /// Text printed over pads, where it is left out or spoils the solder.
    fn texts(&mut self) {
        let last = self.d.board.layers.max(1) - 1;
        let mut found = Vec::new();
        for t in &self.d.board.texts {
            let long = t.text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
            if long == 0 || t.height <= 0.0 {
                continue;
            }
            // Letters are about as wide as this with the space between them.
            let size = [
                long as f64 * t.height * 0.85,
                t.height * (1.0 + 1.5 * (t.text.lines().count() - 1) as f64),
            ];
            let box_ = Shape::rect(t.at, size, t.turn, 0.0);
            let side = if t.back { last } else { 0 };
            let hit = |p: &&PadOnBoard| {
                p.layers.0 <= side && side <= p.layers.1 && p.shape.gap(&box_).0 <= 0.0
            };
            if let Some(p) = self.pads.iter().find(hit) {
                found.push((t, p.part, side));
            }
        }
        for (t, part, side) in found {
            let says = format!(
                "The text \"{}\" lies over a pad of {}. Move it, or part of it will not be printed.",
                t.text,
                self.part(part)
            );
            let f = self.say(false, "text_over_pad", says);
            (f.parts, f.at, f.layer) = (vec![part], Some(t.at), Some(side));
        }
    }

    fn open(&mut self, all: &[Unjoined]) {
        let mut nets: BTreeMap<&str, Vec<&Unjoined>> = BTreeMap::new();
        for u in all {
            nets.entry(&u.net).or_default().push(u);
        }
        for (net, l) in nets {
            let n = l.len();
            let says = format!(
                "{net} is not fully joined: {n} connection{} still to be made.",
                if n == 1 { " is" } else { "s are" }
            );
            let f = self.say(true, "not_joined", says);
            (f.nets, f.at) = (vec![net.into()], Some(l[0].from));
        }
    }

    /// Track ends that reach nothing.
    fn loose(&mut self, links: &[(usize, usize)], fills: &[Fill]) {
        let mut beside: Vec<Vec<usize>> = vec![vec![]; self.copper.len()];
        // An end on another net's copper is a short, which is said already.
        for (a, b) in links.iter().chain(&self.crossed) {
            beside[*a].push(*b);
            beside[*b].push(*a);
        }
        // The first and last piece of every track.
        let mut pieces: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        for (i, c) in self.copper.iter().enumerate() {
            if let Owner::Track(t) = c.owner {
                pieces.entry(t).or_insert((i, i)).1 = i;
            }
        }
        let mut found = Vec::new();
        for (t, (first, last)) in pieces {
            let track = &self.d.board.tracks[t];
            if track.net.is_empty() {
                continue;
            }
            let (a, b) = (track.path[0], *track.path.last().unwrap());
            let ends = if a == b && first == last {
                vec![(a, first)]
            } else {
                vec![(a, first), (b, last)]
            };
            for (at, piece) in ends {
                let end = Shape::disc(at, track.width / 2.0);
                let own = first..=last;
                let reaches = beside[piece].iter().any(|o| {
                    let c = &self.copper[*o];
                    // Its own next piece does not count, a ring closed on itself does.
                    (!own.contains(o) || o.abs_diff(piece) > 1) && c.shape.gap(&end).0 <= HAIR
                });
                let covered = || {
                    fills.iter().any(|f| {
                        f.layer == track.layer
                            && f.net == track.net
                            && f.shapes.iter().any(|s| {
                                let mut lines = vec![s.outline.clone()];
                                lines.extend(s.holes.iter().cloned());
                                inside(&lines, at)
                            })
                    })
                };
                if !reaches && !covered() {
                    found.push((track, at));
                }
            }
        }
        for (t, at) in found {
            let says = format!(
                "the {} track ends {} at nothing. Take it further, or take it away.",
                t.net,
                layer_name(self.d, t.layer)
            );
            let f = self.say(false, "loose_end", says);
            (f.nets, f.at, f.layer) = (vec![t.net.clone()], Some(at), Some(t.layer));
        }
    }

    fn zones(&mut self, fills: &[Fill]) {
        for f in fills {
            let z: &Zone = &self.d.board.zones[f.zone];
            if z.net.is_empty() || !self.asks.contains_key(z.net.as_str()) || z.outline.len() < 3 {
                continue;
            }
            if f.touches.iter().all(Vec::is_empty) {
                let says = format!(
                    "The {} area {} touches nothing of its net. Add a via or a pad to it.",
                    z.net,
                    layer_name(self.d, z.layer)
                );
                let g = self.say(false, "area_alone", says);
                (g.nets, g.at, g.layer) = (vec![z.net.clone()], Some(z.outline[0]), Some(z.layer));
            }
        }
    }
}

/// How wide a track must be to carry some amps and get no more than 10 °C
/// warmer, by the rule in IPC-2221. `copper` is its thickness in millimetres.
pub fn width_for(amps: f64, copper: f64, outer: bool) -> f64 {
    const MIL: f64 = 0.0254;
    let k = if outer { 0.048 } else { 0.024 };
    let area = (amps / (k * WARMER.powf(0.44))).powf(1.0 / 0.725);
    area * MIL * MIL / copper.max(1e-6)
}
