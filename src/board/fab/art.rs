//! What goes on every layer of the board, worked out once and written out in
//! whichever form a file wants.
use super::super::check::{PadOnBoard, Shape, footprints, inside, on_board, pads_on_board, room};
use super::super::{Design, P, Text};
use super::letters;
use super::shape::{add, bounds, len, sub, turned};
use super::shops::Shop;
use serde_json::json;
use std::sync::atomic::AtomicBool;

/// The opening the solder mask leaves for a pad.
pub fn opening(p: &PadOnBoard, more: f64) -> Shape {
    let mut s = p.shape.clone();
    if s.r > 0.0 {
        s.r += more;
        s
    } else {
        // A square corner stays square when the opening is made larger.
        Shape::rect(p.at, grown(p.size, more), p.turn, 0.0)
    }
}
fn grown(size: P, more: f64) -> P {
    [size[0] + 2.0 * more, size[1] + 2.0 * more]
}

/// A hole to drill.
#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub at: P,
    pub across: f64,
    /// The ends of the way the drill goes, for a long hole.
    pub slot: Option<[P; 2]>,
    pub plated: bool,
    /// What it is for, in the words of Gerber's .AperFunction (5.6.10).
    pub role: &'static str,
    pub net: String,
    /// The part's name and the pin, for a component's hole.
    pub pin: Option<(String, String)>,
}

#[derive(Clone, Debug)]
pub enum Form {
    Pad {
        at: P,
        size: P,
        turn: f64,
        round: f64,
    },
    Line {
        path: Vec<P>,
        width: f64,
    },
    /// An outline and the holes in it.
    Area(Vec<Vec<P>>),
}

/// One thing on a layer.
#[derive(Clone, Debug)]
pub struct Mark {
    pub form: Form,
    pub role: &'static str,
    /// None where a net has no meaning, empty for copper joined to nothing.
    pub net: Option<String>,
    pub pin: Option<(String, String)>,
}

impl Mark {
    fn new(form: Form, role: &'static str) -> Mark {
        Mark {
            form,
            role,
            net: None,
            pin: None,
        }
    }
    fn pad(p: &PadOnBoard, more: f64, role: &'static str) -> Mark {
        let form = Form::Pad {
            at: p.at,
            size: grown(p.size, more),
            turn: p.turn,
            round: opening(p, more).r,
        };
        Mark::new(form, role)
    }
}

/// Which side a layer is on, or how deep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Copper(u8),
    Mask { back: bool },
    Paste { back: bool },
    Silk { back: bool },
    Edge,
}

pub struct Layer {
    pub what: What,
    pub marks: Vec<Mark>,
}

impl Hole {
    pub fn shape(&self) -> Shape {
        match self.slot {
            Some([a, b]) => Shape::line(a, b, self.across),
            None => Shape::disc(self.at, self.across / 2.0),
        }
    }
}

/// The pads with their long holes, `[0, 0]` for round ones. A hole without
/// copper is as large as itself, whatever its pad says.
fn drilled(d: &Design) -> (Vec<PadOnBoard>, Vec<P>) {
    let (feet, mut pads) = (footprints(d), pads_on_board(d));
    // The shared pads come in the order of the parts and their footprints.
    let slots: Vec<P> = (d.parts.iter().filter(|p| p.place.is_some()))
        .filter_map(|p| feet.get(p.footprint.as_str()))
        .flat_map(|f| f.pads.iter().map(|p| p.slot))
        .collect();
    for (p, s) in pads.iter_mut().zip(&slots).filter(|(p, _)| p.bare) {
        p.size = if s[0].min(s[1]) > 0.0 {
            *s
        } else {
            [p.drill; 2]
        };
        p.round = p.size[0].min(p.size[1]) / 2.0;
        p.shape = Shape::rect(p.at, p.size, p.turn, p.round);
    }
    (pads, slots)
}

/// Everything the files are written from.
pub struct Art {
    pub layers: Vec<Layer>,
    pub holes: Vec<Hole>,
    pub pads: Vec<PadOnBoard>,
    /// The long hole of each pad, as wide and high as it is.
    pub slots: Vec<P>,
    /// The board's edge and the cuts in it that are not round holes.
    pub edge: Vec<Vec<P>>,
    /// What the person should know about how it was made.
    pub notes: Vec<String>,
}

/// The widest round hole made with a drill. Shops state from 5.6 to 6.3 mm;
/// a wider one is cut as part of the edge.
const DRILL: f64 = 5.6;

/// The middle and width of a ring that is a hole for the drill.
fn circle(l: &[P]) -> Option<(P, f64)> {
    ring(l).filter(|c| c.1 <= DRILL)
}

/// The middle and width of a ring that is a circle drawn with many points.
pub fn ring(l: &[P]) -> Option<(P, f64)> {
    if l.len() < 24 {
        return None;
    }
    let n = l.len() as f64;
    let c = l
        .iter()
        .fold([0.0; 2], |c, p| [c[0] + p[0] / n, c[1] + p[1] / n]);
    let r = len(sub(l[0], c));
    let step = 2.0 * r * (std::f64::consts::PI / n).sin();
    let even = (0..l.len()).all(|i| {
        (len(sub(l[i], c)) - r).abs() < 0.002
            && (len(sub(l[(i + 1) % l.len()], l[i])) - step).abs() < 0.01
    });
    even.then_some((c, 2.0 * r))
}

/// The filled areas of a layer: outline and holes, with the net.
type Fill = (u8, String, Vec<Vec<P>>);

fn pour(d: &Design, stop: &AtomicBool) -> Result<Vec<Fill>, String> {
    if d.board.zones.is_empty() {
        return Ok(vec![]);
    }
    let v = super::super::check::call(d, &json!({"area": "check", "do": "pour"}), stop)?;
    // A shape is a list of lines, the outer one first, or has them by name.
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Filled {
        Lines(Vec<Vec<P>>),
        Named { outline: Vec<P>, holes: Vec<Vec<P>> },
    }
    #[derive(serde::Deserialize)]
    struct Zone {
        net: String,
        layer: u8,
        shapes: Vec<Filled>,
    }
    let lines = |f| match f {
        Filled::Lines(l) => l,
        Filled::Named { outline, holes } => std::iter::once(outline).chain(holes).collect(),
    };
    let zones: Vec<Zone> =
        serde_json::from_value(v["zones"].clone()).map_err(|e| format!("filled areas: {e}"))?;
    Ok((zones.into_iter())
        .flat_map(|z| (z.shapes.into_iter()).map(move |s| (z.layer, z.net.clone(), lines(s))))
        .filter(|z| z.2.first().is_some_and(|l| l.len() > 2))
        .collect())
}

const SILK: f64 = 0.15;

pub fn art(d: &Design, shop: &Shop, open_vias: bool, stop: &AtomicBool) -> Result<Art, String> {
    let b = &d.board;
    let outer = b.outline.first().filter(|l| l.len() > 2);
    let outer = outer.ok_or("The board has no edge yet. Draw it on the Board page first.")?;
    let mut notes = Vec::new();
    let (pads, slots) = drilled(d);
    let feet = footprints(d);
    let unknown: Vec<&str> = (d.parts.iter())
        .filter(|p| p.place.is_some() && !feet.contains_key(p.footprint.as_str()))
        .map(|p| p.name.as_str())
        .collect();
    if !unknown.is_empty() {
        notes.push(format!(
            "No pads are known for {}, so nothing is made for them.",
            unknown.join(", ")
        ));
    }
    let away: Vec<&str> = (d.parts.iter())
        .filter(|p| p.place.is_none())
        .map(|p| p.name.as_str())
        .collect();
    if !away.is_empty() {
        notes.push(format!(
            "Not on the board yet, so left out: {}.",
            away.join(", ")
        ));
    }
    let last = b.layers.max(1) - 1;
    let of = |p: &PadOnBoard| d.parts.iter().find(|q| q.id == p.part);
    let name = |p: &PadOnBoard| {
        (
            of(p).map(|q| q.name.clone()).unwrap_or_default(),
            p.pin.clone(),
        )
    };

    let mut holes: Vec<Hole> = (pads.iter().zip(&slots).filter(|(p, _)| p.drill > 0.0))
        .map(|(p, s)| Hole {
            at: p.at,
            across: if s[0].min(s[1]) > 0.0 {
                s[0].min(s[1])
            } else {
                p.drill
            },
            slot: ((s[0] - s[1]).abs() > 1e-6 && s[0].min(s[1]) > 0.0).then(|| {
                let far = (s[0] - s[1]).abs() / 2.0;
                let to = if s[0] > s[1] { [far, 0.0] } else { [0.0, far] };
                [180.0, 0.0].map(|t| add(p.at, turned(to, p.turn + t)))
            }),
            plated: !p.bare,
            role: if p.bare {
                "MechanicalDrill"
            } else {
                "ComponentDrill"
            },
            net: p.net.clone(),
            pin: Some(name(p)),
        })
        .collect();
    holes.extend(b.vias.iter().map(|v| Hole {
        at: v.at,
        across: v.drill,
        slot: None,
        plated: true,
        role: "ViaDrill",
        net: v.net.clone(),
        pin: None,
    }));
    let mut edge = vec![outer.clone()];
    let mut screws = Vec::new();
    for l in b.outline.iter().skip(1).filter(|l| l.len() > 2) {
        match circle(l) {
            Some(c) => screws.push(c),
            None => edge.push(l.clone()),
        }
    }
    holes.extend(screws.iter().map(|(at, across)| Hole {
        at: *at,
        across: *across,
        slot: None,
        plated: false,
        role: "MechanicalDrill",
        net: String::new(),
        pin: None,
    }));

    let fills = pour(d, stop)?;
    let mut layers = Vec::new();
    for n in 0..b.layers {
        let mut marks: Vec<Mark> = (fills.iter().filter(|f| f.0 == n))
            .map(|(_, net, l)| Mark {
                net: Some(net.clone()),
                ..Mark::new(Form::Area(l.clone()), "Conductor")
            })
            .collect();
        marks.extend(
            (b.tracks.iter())
                .filter(|t| t.layer == n && !t.path.is_empty())
                .map(|t| {
                    let form = Form::Line {
                        path: t.path.clone(),
                        width: t.width,
                    };
                    Mark {
                        net: Some(t.net.clone()),
                        ..Mark::new(form, "Conductor")
                    }
                }),
        );
        marks.extend(b.vias.iter().map(|v| {
            let form = Form::Pad {
                at: v.at,
                size: [v.size; 2],
                turn: 0.0,
                round: v.size / 2.0,
            };
            Mark {
                net: Some(v.net.clone()),
                ..Mark::new(form, "ViaPad")
            }
        }));
        marks.extend(
            (pads.iter())
                .filter(|p| !p.bare && p.layers.0 <= n && n <= p.layers.1)
                .map(|p| Mark {
                    net: Some(p.net.clone()),
                    pin: Some(name(p)),
                    ..Mark::pad(
                        p,
                        0.0,
                        if p.drill > 0.0 {
                            "ComponentPad"
                        } else {
                            "SMDPad,CuDef"
                        },
                    )
                }),
        );
        layers.push(Layer {
            what: What::Copper(n),
            marks,
        });
    }

    for back in [false, true] {
        let mut mask: Vec<Mark> = openings(&pads, back, last)
            .map(|p| Mark::pad(p, shop.mask, "Material"))
            .collect();
        let dot = |at: P, across: f64| {
            let form = Form::Pad {
                at,
                size: [across; 2],
                turn: 0.0,
                round: across / 2.0,
            };
            Mark::new(form, "Material")
        };
        mask.extend(
            screws
                .iter()
                .map(|(at, w)| dot(*at, w + 2.0 * shop.mask.max(0.05))),
        );
        if open_vias {
            mask.extend((b.vias.iter()).map(|v| dot(v.at, v.size + 2.0 * shop.mask)));
        }
        let paste: Vec<Mark> = (pads.iter())
            .filter(|p| p.drill == 0.0 && !p.bare && of(p).is_some_and(|q| !q.skip))
            .filter(|p| on_side(p, back, last))
            .map(|p| Mark::pad(p, 0.0, "Material"))
            .collect();
        let mut left = Vec::new();
        let silk = silk(d, &pads, shop, back, &mut left);
        if !left.is_empty() {
            let more = left.len().saturating_sub(8);
            left.truncate(8);
            notes.push(format!(
                "There is no room on the {} to print the names of these parts: {}{}.",
                if back { "back" } else { "front" },
                left.join(", "),
                if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                }
            ));
        }
        layers.push(Layer {
            what: What::Mask { back },
            marks: mask,
        });
        layers.push(Layer {
            what: What::Paste { back },
            marks: paste,
        });
        layers.push(Layer {
            what: What::Silk { back },
            marks: silk,
        });
    }
    let line = |l: &Vec<P>| {
        let mut path = l.clone();
        path.push(l[0]);
        Mark::new(Form::Line { path, width: 0.1 }, "Profile")
    };
    layers.push(Layer {
        what: What::Edge,
        marks: edge.iter().map(line).collect(),
    });
    Ok(Art {
        layers,
        holes,
        pads,
        slots,
        edge,
        notes,
    })
}

/// The pads the solder mask leaves free on one side.
pub fn openings(pads: &[PadOnBoard], back: bool, last: u8) -> impl Iterator<Item = &PadOnBoard> {
    (pads.iter()).filter(move |p| p.drill > 0.0 || on_side(p, back, last))
}

/// Whether a pad without a hole is on this side. A board with one layer of
/// copper has none on the back.
fn on_side(p: &PadOnBoard, back: bool, last: u8) -> bool {
    p.layers.0 == if back { last } else { 0 } && (!back || last > 0)
}

/// The printing on one side: outlines of parts, their names and the texts.
/// Names that find no room are not printed and go to `left`.
fn silk(
    d: &Design,
    pads: &[PadOnBoard],
    shop: &Shop,
    back: bool,
    left: &mut Vec<String>,
) -> Vec<Mark> {
    let mark = |path: Vec<P>, width: f64| Mark::new(Form::Line { path, width }, "Material");
    let mut out = Vec::new();
    let mut busy: Vec<(P, P)> = (openings(pads, back, d.board.layers.max(1) - 1))
        .map(|p| opening(p, shop.mask + 0.1).bounds())
        .collect();
    // Lines a name rather stays off, but may cross.
    let mut drawn: Vec<(P, P)> = Vec::new();
    let mut names = Vec::new();
    let feet = footprints(d);
    for part in &d.parts {
        let (Some(at), Some(f)) = (&part.place, feet.get(part.footprint.as_str())) else {
            continue;
        };
        if at.back != back {
            continue;
        }
        let to = |l: &Vec<P>| l.iter().map(|p| on_board(at, *p)).collect::<Vec<P>>();
        let lines: Vec<Vec<P>> = f.silk.iter().filter(|l| !l.is_empty()).map(to).collect();
        let own = pads
            .iter()
            .filter(|p| p.part == part.id)
            .map(|p| p.shape.bounds());
        let corners: Vec<P> = own.flat_map(|(a, b)| [a, b]).collect();
        let round = room(part, f);
        if let Some(b) = bounds(round.iter().chain(lines.iter().flatten()).chain(&corners)) {
            names.push((part, b));
        }
        drawn.extend(lines.iter().flat_map(|l| l.windows(2)).filter_map(bounds));
        out.extend(lines.into_iter().map(|l| mark(l, SILK)));
    }
    for t in d.board.texts.iter().filter(|t| t.back == back) {
        let l = letters::lines(t);
        busy.extend(bounds(l.iter().flatten()));
        out.extend(l.into_iter().map(|l| mark(l, letters::width(t.height))));
    }
    // A name stands above its part, or where there is room for it: below,
    // beside, or on top of the part itself.
    for (part, (lo, hi)) in names {
        let height = 1.0;
        let wide = bounds(
            letters::lines(&text(&part.name, [0.0; 2], height, back))
                .iter()
                .flatten(),
        )
        .map_or(0.0, |(a, b)| b[0] - a[0]);
        let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let (up, along) = (height / 2.0 + 0.3, wide / 2.0 + 0.4);
        let spots = [
            [mid[0], hi[1] + up],
            [mid[0], lo[1] - up],
            [hi[0] + along, mid[1]],
            [lo[0] - along, mid[1]],
            mid,
        ];
        let boxes = |c: P| {
            let (x, y) = (wide / 2.0 + 0.1, height / 2.0 + 0.1);
            ([c[0] - x, c[1] - y], [c[0] + x, c[1] + y])
        };
        let free = |c: &P, also: &[(P, P)]| {
            let (a, b) = boxes(*c);
            let on = d.board.outline.first().is_none_or(|l| {
                [a, b, [a[0], b[1]], [b[0], a[1]]]
                    .iter()
                    .all(|p| inside(std::slice::from_ref(l), *p))
            });
            on && !(busy.iter().chain(also))
                .any(|(l, h)| a[0] < h[0] && l[0] < b[0] && a[1] < h[1] && l[1] < b[1])
        };
        let spot = (spots.iter().find(|c| free(c, &drawn))).or(spots.iter().find(|c| free(c, &[])));
        let Some(&at) = spot else {
            left.push(part.name.clone());
            continue;
        };
        busy.push(boxes(at));
        out.extend(
            (letters::lines(&text(&part.name, at, height, back)).into_iter())
                .map(|l| mark(l, letters::width(height))),
        );
    }
    out
}

fn text(s: &str, at: P, height: f64, back: bool) -> Text {
    Text {
        text: s.into(),
        at,
        turn: 0.0,
        height,
        back,
    }
}
