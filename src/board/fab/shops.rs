//! What common shops state they can make, for a plain board with 1 oz copper
//! and no extra charge where they say so. Every figure is from the shop's own
//! page, with its address and date; what a page does not say is left out.
use super::super::check::{Owner, Shape, copper, inside, near};
use super::super::{Design, Finding, P};
use super::art::{Art, Form, What, opening, openings};
use super::shape::bounds;
use serde::Serialize;
use std::collections::BTreeMap;

/// A figure in millimetres for boards of one or two layers and for more.
#[derive(Clone, Copy, Serialize)]
pub struct Limit {
    pub two: f64,
    pub more: f64,
    pub from: &'static str,
    /// The page's own date, or when it was read where it has none.
    pub date: &'static str,
}

impl Limit {
    pub fn of(&self, layers: u8) -> f64 {
        if layers > 2 { self.more } else { self.two }
    }
}

/// How the files are named.
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Names {
    /// Endings such as .GTL, with .G1 for the first inside layer.
    Protel,
    /// The same, with .G2L for the first inside layer and .XLN for drills.
    OshPark,
    /// Whole words, such as board.toplayer.ger.
    Aisler,
}

#[derive(Clone, Serialize)]
pub struct Shop {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub names: Names,
    /// Drill files in inches rather than millimetres.
    pub inch: bool,
    /// How much larger the solder mask's openings are than the pads, each way.
    pub mask: f64,
    pub track: Limit,
    pub gap: Limit,
    pub drill: Limit,
    pub widest: Option<Limit>,
    pub bare: Option<Limit>,
    pub via_ring: Limit,
    pub pad_ring: Limit,
    pub via_apart: Limit,
    pub hole_apart: Limit,
    pub web: Limit,
    pub silk: Limit,
    pub letters: Option<Limit>,
    pub silk_gap: Option<Limit>,
    pub edge: Limit,
    pub smallest: f64,
    pub largest: [P; 2],
    pub layers: &'static [u8],
    pub thick: [&'static [f64]; 2],
    /// Where size, layers and thickness are from.
    pub from: &'static str,
    pub date: &'static str,
}

const fn l(two: f64, more: f64, from: &'static str, date: &'static str) -> Limit {
    Limit {
        two,
        more,
        from,
        date,
    }
}

const READ: &str = "no date on the page, read 26 December 2026";
const JLC: &str = "https://jlcpcb.com/capabilities/pcb-capabilities";
const WAY: &str = "https://www.pcbway.com/capabilities.html";
const OSH2: &str = "https://docs.oshpark.com/services/two-layer/";
const OSHK: &str = "https://docs.oshpark.com/design-tools/kicad/kicad-design-rules/";
const AIS: &str = "https://community.aisler.net/t/2-layer-simple-design-rules/3735";
const AISD: &str = "7 July 2025";
const EUR: &str = "https://www.eurocircuits.com/services/pcb-proto/";
const EURH: &str =
    "https://www.eurocircuits.com/technical-guidelines/pcb-design-guidelines/drilled-holes/";
const EURM: &str =
    "https://www.eurocircuits.com/technical-guidelines/pcb-design-guidelines/soldermask/";
const EURS: &str =
    "https://www.eurocircuits.com/technical-guidelines/pcb-design-guidelines/legend-print/";

const ANY: [u8; 5] = [1, 2, 4, 6, 8];

pub const SHOPS: [Shop; 5] = [
    Shop {
        id: "jlcpcb",
        name: "JLCPCB",
        about: "Small holes and small vias are possible but cost more, by its own page.",
        names: Names::Protel,
        inch: false,
        mask: 0.0,
        track: l(0.10, 0.09, JLC, READ),
        gap: l(0.10, 0.09, JLC, READ),
        drill: l(0.15, 0.15, JLC, READ),
        widest: Some(l(6.3, 6.3, JLC, READ)),
        bare: Some(l(0.5, 0.5, JLC, READ)),
        // Stated as a 0.15 mm hole in a 0.25 mm pad.
        via_ring: l(0.05, 0.05, JLC, READ),
        pad_ring: l(0.18, 0.15, JLC, READ),
        via_apart: l(0.2, 0.2, JLC, READ),
        hole_apart: l(0.45, 0.45, JLC, READ),
        web: l(0.10, 0.10, JLC, READ),
        silk: l(0.15, 0.15, JLC, READ),
        letters: Some(l(1.0, 1.0, JLC, READ)),
        silk_gap: Some(l(0.15, 0.15, JLC, READ)),
        edge: l(0.2, 0.2, JLC, READ),
        smallest: 3.0,
        largest: [[670.0, 600.0], [663.0, 593.0]],
        layers: &ANY,
        thick: [&[0.4, 0.6, 0.8, 1.0, 1.2, 1.6, 2.0]; 2],
        from: JLC,
        date: READ,
    },
    Shop {
        id: "pcbway",
        name: "PCBWay",
        about: "Its two tables disagree on tracks and gaps for 1 oz copper. These are the stricter ones.",
        names: Names::Protel,
        inch: false,
        mask: 0.051,
        track: l(0.127, 0.127, WAY, READ),
        gap: l(0.152, 0.152, WAY, READ),
        drill: l(0.15, 0.15, WAY, READ),
        widest: Some(l(6.0, 6.0, WAY, READ)),
        bare: None,
        via_ring: l(0.127, 0.127, WAY, READ),
        pad_ring: l(0.254, 0.254, WAY, READ),
        via_apart: l(0.279, 0.279, WAY, READ),
        hole_apart: l(0.406, 0.406, WAY, READ),
        web: l(0.102, 0.102, WAY, READ),
        silk: l(0.15, 0.15, WAY, READ),
        letters: Some(l(0.8, 0.8, WAY, READ)),
        silk_gap: None,
        edge: l(0.25, 0.25, WAY, READ),
        smallest: 3.0,
        largest: [[600.0, 1200.0], [560.0, 1150.0]],
        layers: &ANY,
        thick: [&[
            0.2, 0.4, 0.6, 0.8, 1.0, 1.2, 1.6, 2.0, 2.4, 2.6, 2.8, 3.0, 3.2,
        ]; 2],
        from: WAY,
        date: READ,
    },
    Shop {
        id: "oshpark",
        name: "OSH Park",
        about: "The figures for more than two layers are those of its four layer service.",
        names: Names::OshPark,
        inch: false,
        mask: 0.0508,
        track: l(0.1524, 0.127, OSH2, READ),
        gap: l(0.1524, 0.127, OSH2, READ),
        drill: l(0.254, 0.254, OSH2, READ),
        widest: None,
        bare: None,
        via_ring: l(0.127, 0.1016, OSH2, READ),
        pad_ring: l(0.127, 0.1016, OSH2, READ),
        via_apart: l(0.127, 0.127, OSHK, READ),
        hole_apart: l(0.127, 0.127, OSHK, READ),
        web: l(0.1016, 0.1016, OSH2, READ),
        silk: l(0.127, 0.127, OSH2, READ),
        letters: None,
        silk_gap: None,
        edge: l(0.381, 0.381, OSH2, READ),
        smallest: 6.35,
        largest: [[406.4, 558.8]; 2],
        layers: &[2, 4, 6],
        thick: [&[1.6]; 2],
        from: OSH2,
        date: READ,
    },
    Shop {
        id: "aisler",
        name: "AISLER",
        about: "Its simple two layer and its four layer service. It fits parts only from KiCad and other design files, not from Gerber files.",
        names: Names::Aisler,
        inch: true,
        mask: 0.05,
        track: l(0.2, 0.125, AIS, AISD),
        gap: l(0.15, 0.125, AIS, AISD),
        drill: l(0.3, 0.25, AIS, AISD),
        widest: Some(l(5.6, 5.6, AIS, AISD)),
        bare: Some(l(0.5, 0.5, AIS, AISD)),
        via_ring: l(0.2, 0.1, AIS, AISD),
        pad_ring: l(0.3, 0.2, AIS, AISD),
        via_apart: l(0.3, 0.3, AIS, AISD),
        hole_apart: l(0.3, 0.3, AIS, AISD),
        web: l(0.1, 0.1, AIS, AISD),
        silk: l(0.15, 0.15, AIS, AISD),
        letters: Some(l(0.8, 0.8, AIS, AISD)),
        silk_gap: Some(l(0.125, 0.125, AIS, AISD)),
        edge: l(0.3, 0.3, AIS, AISD),
        smallest: 10.0,
        largest: [[500.0, 500.0]; 2],
        layers: &[2, 4],
        thick: [&[1.6], &[0.8, 1.6]],
        from: AIS,
        date: AISD,
    },
    Shop {
        id: "eurocircuits",
        name: "Eurocircuits",
        about: "Its PCB proto service. It drills 0.1 mm wider than the finished hole, which is counted in here.",
        names: Names::Protel,
        inch: false,
        mask: 0.03,
        track: l(0.15, 0.15, EUR, READ),
        gap: l(0.15, 0.15, EUR, READ),
        drill: l(0.25, 0.25, EUR, READ),
        widest: None,
        bare: Some(l(0.35, 0.35, EUR, READ)),
        // Stated as a pad 0.35 mm wider than the finished hole.
        via_ring: l(0.175, 0.175, EUR, READ),
        pad_ring: l(0.175, 0.175, EUR, READ),
        // Stated as 0.25 mm between the drills.
        via_apart: l(0.35, 0.35, EURH, READ),
        hole_apart: l(0.35, 0.35, EURH, READ),
        web: l(0.075, 0.075, EURM, "26 October 2020"),
        silk: l(0.1, 0.1, EURS, "27 February 2024"),
        letters: Some(l(1.0, 1.0, EURS, "27 February 2024")),
        silk_gap: Some(l(0.1, 0.1, EURS, "27 February 2024")),
        edge: l(0.25, 0.25, EUR, READ),
        smallest: 20.0,
        largest: [[580.0, 425.0], [500.0, 425.0]],
        layers: &[2, 4],
        thick: [&[1.55]; 2],
        from: EUR,
        date: READ,
    },
];

pub fn find(id: &str) -> Result<&'static Shop, String> {
    static ALL: [Shop; 5] = SHOPS;
    match id {
        "" => Ok(&ALL[0]),
        id => (ALL.iter().find(|s| s.id == id)).ok_or(format!("There is no shop called \"{id}\".")),
    }
}

/// Rounding in the last figure is no fault.
const HAIR: f64 = 0.0005;

fn mm(x: f64) -> String {
    let s = format!("{:.3}", x.max(0.0));
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s} mm")
}
/// A few names, and how many more there are.
fn some(l: &[String]) -> String {
    match l.len() {
        0..=6 => l.join(", "),
        n => format!("{} and {} more", l[..5].join(", "), n - 5),
    }
}
pub fn layer_name(n: u8, layers: u8) -> String {
    match n {
        0 => "the front".into(),
        n if n + 1 >= layers => "the back".into(),
        n => format!("inside layer {n}"),
    }
}

/// The same fault in the same place of the circuit, kept once: the worst of
/// it and how often it was found.
#[derive(Default)]
struct Heap(BTreeMap<(&'static str, String), (f64, usize, Finding)>);
impl Heap {
    fn put(&mut self, rule: &'static str, key: String, got: f64, f: impl FnOnce() -> Finding) {
        match self.0.get_mut(&(rule, key.clone())) {
            Some(e) => {
                e.1 += 1;
                if got < e.0 {
                    (e.0, e.2) = (got, f());
                }
            }
            None => {
                self.0.insert((rule, key), (got, 1, f()));
            }
        }
    }
}

pub fn check(d: &Design, a: &Art, s: &Shop) -> Vec<Finding> {
    let n = d.board.layers.max(1);
    let last = n - 1;
    let shop = s.name;
    let mut heap = Heap::default();
    let net = |s: &str| {
        if s.is_empty() {
            "Copper on no net".into()
        } else {
            s.to_string()
        }
    };
    let nets = |l: &[&str]| -> Vec<String> {
        l.iter()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect()
    };
    let part =
        |id: u32| (d.parts.iter().find(|p| p.id == id)).map_or(String::new(), |p| p.name.clone());
    let base = |bad: bool, rule: &str, says: String, at: P| Finding {
        bad,
        rule: rule.into(),
        says,
        at: Some(at),
        ..Default::default()
    };

    // The board as a whole.
    if let Some((lo, hi)) = a.edge.first().and_then(bounds) {
        let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
        let most = s.largest[usize::from(n > 2)];
        let fits = w.max(h) <= most[0].max(most[1]) && w.min(h) <= most[0].min(most[1]);
        let size = format!("The board is {} by {}.", mm(w), mm(h));
        if w.min(h) < s.smallest - HAIR {
            let says = format!(
                "{size} {shop} makes nothing smaller than {} a side. Put several on one board, or make it larger.",
                mm(s.smallest)
            );
            heap.put("size", String::new(), 0.0, || base(true, "size", says, lo));
        } else if !fits {
            let says = format!(
                "{size} {shop} makes at most {} by {}.",
                mm(most[0]),
                mm(most[1])
            );
            heap.put("size", String::new(), 0.0, || base(true, "size", says, lo));
        }
    }
    let whole = |rule: &str, says: String| Finding {
        bad: true,
        rule: rule.into(),
        says,
        ..Default::default()
    };
    if !s.layers.contains(&n) {
        let l: Vec<String> = s.layers.iter().map(|l| l.to_string()).collect();
        let says = format!(
            "The board has {n} copper layers. {shop} makes {}.",
            l.join(", ")
        );
        heap.put("layers", String::new(), 0.0, || whole("layers", says));
    }
    let thick = s.thick[usize::from(n > 2)];
    // 1.55 and 1.6 mm are the same laminate under two names.
    if !thick.iter().any(|t| (t - d.board.thickness).abs() < 0.06) {
        let l: Vec<String> = thick.iter().map(|t| t.to_string()).collect();
        let says = format!(
            "The board is {} thick. {shop} makes {} mm.",
            mm(d.board.thickness),
            l.join(", ")
        );
        heap.put("thickness", String::new(), 0.0, || whole("thickness", says));
    }

    // Tracks.
    for t in d
        .board
        .tracks
        .iter()
        .filter(|t| t.layer < n && !t.path.is_empty())
    {
        let least = s.track.of(n);
        if t.width < least - HAIR {
            heap.put("track", format!("{} {}", t.net, t.layer), t.width, || Finding {
                nets: nets(&[&t.net]),
                layer: Some(t.layer),
                ..base(true, "track", format!(
                    "{} has a track {} wide on {}. {shop} makes nothing thinner than {}. Make it wider.",
                    net(&t.net), mm(t.width), layer_name(t.layer, n), mm(least)), t.path[0])
            });
        }
    }

    // Copper to copper, and copper to the edge.
    let all = copper(d, &a.pads);
    struct Bit<'a> {
        shape: Shape,
        net: &'a str,
        layers: (u8, u8),
        /// The part and pin, or the filled area, it is a bit of.
        pad: Option<(u32, &'a str)>,
        fill: bool,
    }
    let mut bits: Vec<Bit> = (all.iter().filter(|c| c.layers.0 < n))
        .map(|c| Bit {
            shape: c.shape.clone(),
            net: &c.net,
            layers: c.layers,
            pad: match c.owner {
                Owner::Pad(i) => Some((a.pads[i].part, a.pads[i].pin.as_str())),
                _ => None,
            },
            fill: false,
        })
        .collect();
    for l in &a.layers {
        let What::Copper(k) = l.what else { continue };
        for m in &l.marks {
            let Form::Area(loops) = &m.form else { continue };
            for r in loops {
                bits.extend((0..r.len()).map(|i| Bit {
                    shape: Shape::line(r[i], r[(i + 1) % r.len()], 0.0),
                    net: m.net.as_deref().unwrap_or(""),
                    layers: (k, k),
                    pad: None,
                    fill: true,
                }));
            }
        }
    }
    let boxes: Vec<(P, P)> = bits.iter().map(|b| b.shape.bounds()).collect();
    let gap = s.gap.of(n);
    for (i, j) in near(&boxes, gap) {
        let (x, y) = (&bits[i], &bits[j]);
        let shared = x.layers.0.max(y.layers.0);
        if shared > x.layers.1.min(y.layers.1)
            || (x.net == y.net && (!x.net.is_empty() || (x.fill && y.fill)))
            || (x.pad.is_some() && x.pad == y.pad)
        {
            continue;
        }
        let (got, at) = x.shape.gap(&y.shape);
        // Copper that touches is one piece to a shop. The copper check on the
        // Board page is the one to say it should not.
        if got <= 0.0 || got >= gap - HAIR {
            continue;
        }
        let (p, q) = if x.net <= y.net { (x, y) } else { (y, x) };
        let mut parts: Vec<u32> = [p.pad, q.pad].iter().flatten().map(|p| p.0).collect();
        parts.dedup();
        let who = |b: &Bit| match b.pad {
            Some((id, pin)) => format!("{} pin {pin}", part(id)),
            None => net(b.net),
        };
        heap.put("gap", format!("{} {} {shared}", p.net, q.net), got, || {
            Finding {
                parts,
                nets: nets(&[p.net, q.net]),
                layer: Some(shared),
                ..base(
                    true,
                    "gap",
                    format!(
                        "{} and {} are {} apart on {}. {shop} needs {}. Move them apart.",
                        who(p),
                        who(q),
                        mm(got),
                        layer_name(shared, n),
                        mm(gap)
                    ),
                    at,
                )
            }
        });
    }
    let least = s.edge.of(n);
    let edges: Vec<Shape> = (a.edge.iter())
        .flat_map(|l| (0..l.len()).map(move |i| Shape::line(l[i], l[(i + 1) % l.len()], 0.0)))
        .collect();
    let mut both: Vec<(P, P)> = edges.iter().map(Shape::bounds).collect();
    both.extend(&boxes);
    let to_edge = |heap: &mut Heap, b: &Bit, got: f64, at: P, off: bool| {
        heap.put("edge", format!("{} {:?}", b.net, b.pad.map(|p| p.0)), got, || {
            let who = match b.pad {
                Some((id, pin)) => format!("{} pin {pin}", part(id)),
                None => net(b.net),
            };
            let says = if off || got <= 0.0 {
                format!("Copper of {who} runs over the board's edge, where it would be cut. {shop} needs {} between them. Move it in.", mm(least))
            } else {
                format!("Copper of {who} is {} from the board's edge. {shop} needs {}. Move it in.", mm(got), mm(least))
            };
            Finding {
                parts: b.pad.iter().map(|p| p.0).collect(),
                nets: nets(&[b.net]),
                layer: Some(b.layers.0),
                ..base(true, "edge", says, at)
            }
        });
    };
    for (i, j) in near(&both, least) {
        if i < edges.len() && j >= edges.len() {
            let b = &bits[j - edges.len()];
            let (got, at) = edges[i].gap(&b.shape);
            if got < least - HAIR {
                to_edge(&mut heap, b, got, at, false);
            }
        }
    }
    for b in bits.iter().filter(|b| !b.fill) {
        if let Some(p) = b.shape.core.iter().find(|p| !inside(&a.edge, **p)) {
            to_edge(&mut heap, b, -1.0, *p, true);
        }
    }

    // Holes.
    for h in &a.holes {
        let who = h.pin.as_ref().map_or(
            match h.role {
                "ViaDrill" => format!("A via of {}", net(&h.net)),
                _ => "A hole in the board".to_string(),
            },
            |p| format!("{} pin {}", p.0, p.1),
        );
        let ids: Vec<u32> = (h.pin.iter())
            .flat_map(|p| d.parts.iter().filter(|q| q.name == p.0).map(|q| q.id))
            .collect();
        let key = h
            .pin
            .as_ref()
            .map_or(format!("{} {}", h.role, h.across), |p| p.0.clone());
        let least = s.bare.filter(|_| !h.plated).unwrap_or(s.drill).of(n);
        let mut say = |got: f64, says: String| {
            heap.put("drill", key.clone(), got, || Finding {
                parts: ids.clone(),
                nets: nets(&[&h.net]),
                ..base(true, "drill", says, h.at)
            });
        };
        if h.across < least - HAIR {
            let kind = if h.plated {
                "hole"
            } else {
                "hole without copper"
            };
            say(
                h.across,
                format!(
                    "{who} has a {} {kind}. {shop} makes nothing smaller than {}. Make it larger.",
                    mm(h.across),
                    mm(least)
                ),
            );
        } else if let Some(w) = s.widest.filter(|w| h.across > w.of(n) + HAIR) {
            say(
                -h.across,
                format!(
                    "{who} has a {} hole. {shop} drills up to {}. Cut it as part of the board's edge.",
                    mm(h.across),
                    mm(w.of(n))
                ),
            );
        }
    }
    for v in &d.board.vias {
        let (got, least) = ((v.size - v.drill) / 2.0, s.via_ring.of(n));
        if got < least - HAIR {
            heap.put("ring", format!("via {} {}", v.size, v.drill), got, || Finding {
                nets: nets(&[&v.net]),
                ..base(true, "ring", format!(
                    "A via of {} has {} of copper round its hole. {shop} needs {}. Make the via {} wide, or its hole smaller.",
                    net(&v.net), mm(got), mm(least), mm(v.drill + 2.0 * least)), v.at)
            });
        }
    }
    for (p, slot) in (a.pads.iter().zip(&a.slots)).filter(|(p, _)| p.drill > 0.0 && !p.bare) {
        let (got, least) = (
            (p.size[0] - if slot[0] > 0.0 { slot[0] } else { p.drill })
                .min(p.size[1] - if slot[0] > 0.0 { slot[1] } else { p.drill })
                / 2.0,
            s.pad_ring.of(n),
        );
        if got < least - HAIR {
            heap.put("ring", format!("pad {}", p.part), got, || Finding {
                parts: vec![p.part],
                nets: nets(&[&p.net]),
                ..base(true, "ring", format!(
                    "{} pin {} has {} of copper round its hole. {shop} needs {}. Pick a footprint with larger pads.",
                    part(p.part), p.pin, mm(got), mm(least)), p.at)
            });
        }
    }
    let dots: Vec<Shape> = a.holes.iter().map(|h| h.shape()).collect();
    let boxes: Vec<(P, P)> = dots.iter().map(Shape::bounds).collect();
    let reach = s.via_apart.of(n).max(s.hole_apart.of(n));
    for (i, j) in near(&boxes, reach) {
        let (x, y) = (&a.holes[i], &a.holes[j]);
        let vias = x.role == "ViaDrill" && y.role == "ViaDrill";
        let least = if vias { s.via_apart } else { s.hole_apart }.of(n);
        let (got, at) = dots[i].gap(&dots[j]);
        if got < least - HAIR {
            let of = |h: &super::art::Hole| match &h.pin {
                Some(p) => p.0.clone(),
                None if h.role == "ViaDrill" => format!("a via of {}", net(&h.net)),
                None => "a hole in the board".into(),
            };
            let (p, q) = (of(x), of(y));
            let far = if got <= 0.0 {
                "run into each other".into()
            } else {
                format!("are {} apart", mm(got))
            };
            heap.put(
                "holes",
                format!("{} {}", p.clone().min(q.clone()), p.clone().max(q.clone())),
                got,
                || Finding {
                    nets: nets(&[&x.net, &y.net]),
                    ..base(
                        true,
                        "holes",
                        format!(
                            "Two holes {far}: {p} and {q}. {shop} needs {}. Move one.",
                            mm(least)
                        ),
                        at,
                    )
                },
            );
        }
    }

    // Solder mask and printing, side by side. They spoil a board less.
    for back in [false, true] {
        let side = if back { "back" } else { "front" };
        let layer = Some(if back { last } else { 0 });
        let open: Vec<_> = openings(&a.pads, back, last).collect();
        let shapes: Vec<Shape> = open.iter().map(|p| opening(p, s.mask)).collect();
        let boxes: Vec<(P, P)> = shapes.iter().map(Shape::bounds).collect();
        let web = s.web.of(n);
        for (i, j) in near(&boxes, web) {
            let (x, y) = (open[i], open[j]);
            if (x.net == y.net && !x.net.is_empty()) || (x.part == y.part && x.pin == y.pin) {
                continue;
            }
            let (got, at) = shapes[i].gap(&shapes[j]);
            if got >= web - HAIR {
                continue;
            }
            let (p, q) = (part(x.part), part(y.part));
            let who = if x.part == y.part {
                format!("the pads of {p}")
            } else {
                format!("{p} and {q}")
            };
            let mut parts = vec![x.part, y.part];
            parts.dedup();
            heap.put("mask", format!("{} {} {back}", x.part.min(y.part), x.part.max(y.part)), got, || Finding {
                parts,
                nets: nets(&[&x.net, &y.net]),
                layer,
                ..base(false, "mask", format!(
                    "There is {} of solder mask between {who}. {shop} keeps no strip thinner than {}, so solder can run across.",
                    mm(got), mm(web)), at)
            });
        }

        let Some(silk) = a.layers.iter().find(|l| l.what == What::Silk { back }) else {
            continue;
        };
        let lines: Vec<Shape> = (silk.marks.iter())
            .filter_map(|m| match &m.form {
                Form::Line { path, width } => Some((path, *width)),
                _ => None,
            })
            .flat_map(|(p, w)| match p.as_slice() {
                [a] => vec![Shape::disc(*a, w / 2.0)],
                p => p.windows(2).map(|q| Shape::line(q[0], q[1], w)).collect(),
            })
            .collect();
        let least = s.silk_gap.map_or(0.0, |g| g.of(n));
        let mut boxes: Vec<(P, P)> = open.iter().map(|p| p.shape.bounds()).collect();
        boxes.extend(lines.iter().map(Shape::bounds));
        let mut hit: BTreeMap<u32, (f64, P)> = BTreeMap::new();
        for (i, j) in near(&boxes, least) {
            if i < open.len() && j >= open.len() {
                let g = open[i].shape.gap(&lines[j - open.len()]);
                if g.0 < least - HAIR {
                    let e = hit.entry(open[i].part).or_insert(g);
                    if g.0 < e.0 {
                        *e = g;
                    }
                }
            }
        }
        if let Some(worst) = hit.values().min_by(|a, b| a.0.total_cmp(&b.0)) {
            let who = some(&hit.keys().map(|id| part(*id)).collect::<Vec<_>>());
            let says = if least > 0.0 {
                format!(
                    "Printing on the {side} is closer than {} to pads of {who}. {shop} cuts it away there.",
                    mm(least)
                )
            } else {
                format!("Printing on the {side} runs over pads of {who}. It is cut away there.")
            };
            heap.put("silk", side.into(), worst.0, || Finding {
                parts: hit.keys().copied().collect(),
                layer,
                ..base(false, "silk", says, worst.1)
            });
        }
        for t in d
            .board
            .texts
            .iter()
            .filter(|t| t.back == back && !t.text.trim().is_empty())
        {
            if let Some(h) = s.letters.map(|h| h.of(n)).filter(|h| t.height < h - HAIR) {
                heap.put("letters", String::new(), t.height, || Finding {
                    layer,
                    ..base(
                        false,
                        "letters",
                        format!(
                            "The text \"{}\" is {} high. {shop} prints clearly from {}.",
                            t.text,
                            mm(t.height),
                            mm(h)
                        ),
                        t.at,
                    )
                });
            }
        }
    }

    let mut out: Vec<Finding> = (heap.0.into_values())
        .map(|(_, n, mut f)| {
            if n > 1 {
                f.says
                    .push_str(&format!(" Found in {n} places; this is the worst."));
            }
            f
        })
        .collect();
    out.sort_by_key(|f| !f.bad);
    out
}
