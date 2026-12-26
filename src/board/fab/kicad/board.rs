//! Reading .kicad_pcb.
use super::super::super::check::{area, dist};
use super::super::super::library::{Footprint, Pad};
use super::super::super::{Board, Design, Net, P, Part, Pin, Place, Text, Track, Via, Zone};
use super::super::letters;
use super::super::shape::{add, bounds, turned};
use super::{Lost, Node, drawn, plain, rings, short};
use std::collections::{BTreeMap, HashMap};

/// A millionth of a millimetre, so the same footprint reads the same twice.
fn tidy(p: P) -> P {
    [
        (p[0] * 1e5).round() / 1e5 + 0.0,
        (p[1] * 1e5).round() / 1e5 + 0.0,
    ]
}

struct Nets(HashMap<String, String>);
impl Nets {
    /// By number and name up to version 9, by name alone from version 10.
    fn of(&self, n: &Node) -> String {
        let Some(l) = n.get("net") else {
            return String::new();
        };
        let given = l.words.get(2).map(|s| plain(s));
        given.unwrap_or_else(|| {
            self.0
                .get(l.word(1))
                .cloned()
                .unwrap_or_else(|| plain(l.word(1)))
        })
    }
}

pub fn read(n: &Node, lost: &mut Lost) -> Result<Design, String> {
    let version = n.get("version").map_or(0.0, |v| v.num(1));
    if version < 20_200_000.0 {
        return Err("This board is from KiCad 5 or older. Open it in a newer KiCad, save it, and try again.".into());
    }
    let copper: Vec<&str> = (n.get("layers").iter())
        .flat_map(|l| l.lists.iter())
        .map(|l| l.word(1))
        .filter(|l| l.ends_with(".Cu"))
        .collect();
    let layers = copper.len() as u8;
    if !matches!(copper.len(), 1 | 2 | 4 | 6 | 8) {
        return Err(format!(
            "The board has {} copper layers. Tessel takes 1, 2, 4, 6 or 8.",
            copper.len()
        ));
    }
    let level = |name: &str| -> Option<u8> {
        match name {
            "F.Cu" => Some(0),
            "B.Cu" => Some(layers - 1),
            s => (s.strip_prefix("In")?.strip_suffix(".Cu")?.parse().ok()).filter(|l| *l < layers),
        }
    };
    let nets = Nets(
        (n.all("net"))
            .map(|l| (l.word(1).to_string(), plain(l.word(2))))
            .collect(),
    );
    let mut joined: BTreeMap<String, Vec<Pin>> = (nets.0.values())
        .filter(|n| !n.is_empty())
        .map(|n| (n.clone(), vec![]))
        .collect();
    let mut d = Design {
        board: Board {
            layers,
            ..Default::default()
        },
        ..Default::default()
    };
    let thick = n
        .get("general")
        .and_then(|g| g.get("thickness"))
        .map_or(0.0, |t| t.num(1));
    if thick > 0.0 {
        d.board.thickness = thick;
    }

    let mut edges: Vec<Vec<P>> = Vec::new();
    for l in &n.lists {
        let layer = l.says("layer");
        match l.name() {
            "footprint" | "module" => {
                part(l, version, &nets, &mut joined, &mut d, &mut edges, lost)
            }
            "segment" | "arc" => {
                let Some(layer) = level(layer) else { continue };
                let path = if l.name() == "arc" {
                    super::arc(l.at("start"), l.at("mid"), l.at("end"))
                } else {
                    vec![l.at("start"), l.at("end")]
                };
                let net = nets.of(l);
                let (width, fixed) = (l.get("width").map_or(0.2, |w| w.num(1)), l.is("locked"));
                // Pieces that follow on each other are one track.
                match d.board.tracks.last_mut() {
                    Some(t)
                        if t.net == net
                            && t.layer == layer
                            && t.width == width
                            && t.fixed == fixed
                            && t.path.last().is_some_and(|p| dist(*p, path[0]) < 1e-6) =>
                    {
                        t.path.extend(&path[1..]);
                    }
                    _ => d.board.tracks.push(Track {
                        net,
                        layer,
                        width,
                        path,
                        fixed,
                    }),
                }
            }
            "via" => {
                if l.words.len() > 1 && ["blind", "buried", "micro"].contains(&l.word(1)) {
                    lost.add("Vias that join only some layers. They now go through the whole board, so check what they cross");
                }
                let size = l.get("size").map_or(0.6, |s| s.num(1));
                d.board.vias.push(Via {
                    net: nets.of(l),
                    at: l.at("at"),
                    drill: l.get("drill").map_or(size / 2.0, |s| s.num(1)),
                    size,
                    fixed: l.is("locked"),
                });
            }
            "zone" => {
                if l.get("keepout").is_some() {
                    lost.add("Areas where copper is not allowed");
                    continue;
                }
                if l.get("attr").is_some_and(|a| a.get("teardrop").is_some()) {
                    lost.add("Teardrops where tracks meet pads");
                    continue;
                }
                if l.get("priority").is_some() {
                    lost.add("Which filled area goes first where two lie over each other");
                }
                let on = l
                    .get("layers")
                    .map_or(vec![layer.to_string()], |l| l.words[1..].to_vec());
                let every = on.iter().any(|s| s == "*.Cu");
                let some: Vec<u8> = if every {
                    (0..layers).collect()
                } else {
                    let mut some: Vec<u8> = on.iter().filter_map(|s| level(s)).collect();
                    if on.iter().any(|s| s == "F&B.Cu") {
                        some.extend([0, layers - 1]);
                    }
                    some
                };
                for p in l.all("polygon") {
                    let outline: Vec<P> = (p.get("pts").iter())
                        .flat_map(|p| p.all("xy"))
                        .map(|p| [p.num(1), -p.num(2)])
                        .collect();
                    if outline.len() > 2 {
                        d.board.zones.extend(some.iter().map(|layer| Zone {
                            net: nets.of(l),
                            layer: *layer,
                            outline: outline.clone(),
                        }));
                    }
                }
            }
            "gr_text" => {
                let back = layer == "B.SilkS";
                if !back && layer != "F.SilkS" {
                    if layer.ends_with(".Cu") {
                        lost.add("Texts in copper");
                    }
                    continue;
                }
                d.board.texts.extend(texts(l, l.word(1), back));
            }
            "dimension" => lost.add("Dimensions drawn beside the board"),
            "image" => lost.add("Pictures"),
            "table" | "gr_text_box" => lost.add("Tables and text boxes"),
            name if name.starts_with("gr_") => match layer {
                "Edge.Cuts" => edges.extend(drawn(l, "gr", version).filter(|l| l.len() > 1)),
                "F.SilkS" | "B.SilkS" => {
                    lost.add("Lines and shapes printed on the board that belong to no part")
                }
                s if s.ends_with(".Cu") => {
                    lost.add("Lines and shapes drawn in copper outside of tracks")
                }
                s if s.ends_with(".Mask") => lost.add("Openings drawn in the solder mask"),
                _ => {}
            },
            _ => {}
        }
    }

    let (mut l, open) = rings(edges);
    lost.many("Lines of the board's edge that do not close", open);
    // The largest is the edge, the rest are cut in it.
    l.sort_by(|a, b| area(b).abs().total_cmp(&area(a).abs()));
    for r in &mut l {
        if area(r) < 0.0 {
            r.reverse();
        }
    }
    d.board.outline = l;
    lost.add(
        "Rules for tracks and gaps, which KiCad keeps in another file. Set them on the Board page",
    );
    if !d.board.zones.is_empty() {
        lost.add("How filled areas were filled. Tessel fills them again by its own rules");
    }
    if !d.parts.is_empty() {
        lost.add("Where the names of parts were printed. Tessel finds a place for each, and names of footprints' own drawings are left out");
        lost.add("3D models, and how tall the parts are. They count as 1 mm high");
    }
    d.nets = (joined.into_iter())
        .map(|(name, pins)| Net {
            name,
            pins,
            ..Default::default()
        })
        .collect();
    home(&mut d);
    Ok(d)
}

/// How far apart KiCad sets lines of a text, by their height
/// (`common/font/stroke_font.cpp`, about 1.6).
const APART: f64 = 1.62;

/// A text of KiCad, each of its lines as a text of its own.
fn texts(l: &Node, says: &str, back: bool) -> Vec<Text> {
    let lines: Vec<&str> = says.split('\n').collect();
    let last = lines.len() as f64 - 1.0;
    let justify = l.get("effects").and_then(|e| e.get("justify"));
    let has = |w: &str| justify.is_some_and(|j| j.words.iter().any(|x| x == w));
    // Lines above the one that is held in place.
    let held = if has("top") {
        0.0
    } else if has("bottom") {
        last
    } else {
        last / 2.0
    };
    (lines.iter().enumerate())
        .filter(|(_, s)| !s.trim().is_empty())
        .map(|(i, s)| {
            let mut t = text(l, s, back);
            let down = (i as f64 - held) * APART * t.height;
            t.at = add(t.at, turned([0.0, -down], t.turn));
            t
        })
        .collect()
}

fn text(l: &Node, says: &str, back: bool) -> Text {
    let font = l.get("effects").and_then(|e| e.get("font"));
    let height = font.and_then(|f| f.get("size")).map_or(1.0, |s| s.num(1));
    let mut t = Text {
        text: says.into(),
        at: l.at("at"),
        turn: l.get("at").map_or(0.0, |a| a.num(3)),
        height: if height > 0.0 { height } else { 1.0 },
        back,
    };
    // Tessel holds a text by its middle.
    if let Some(j) = l.get("effects").and_then(|e| e.get("justify")) {
        let level = Text {
            at: [0.0; 2],
            turn: 0.0,
            ..t.clone()
        };
        let half = bounds(letters::lines(&level).iter().flatten()).map_or(0.0, |b| b.1[0]);
        let has = |w: &str| j.words.iter().any(|x| x == w);
        let x = half
            * if back { -1.0 } else { 1.0 }
            * (f64::from(has("left")) - f64::from(has("right")));
        let y = t.height / 2.0 * (f64::from(has("bottom")) - f64::from(has("top")));
        t.at = add(t.at, turned([x, y], t.turn));
    }
    t
}

fn part(
    l: &Node,
    version: f64,
    nets: &Nets,
    joined: &mut BTreeMap<String, Vec<Pin>>,
    d: &mut Design,
    edges: &mut Vec<Vec<P>>,
    lost: &mut Lost,
) {
    let back = l.says("layer") == "B.Cu";
    if l.get("transform").is_some() {
        lost.add("Parts placed the way KiCad 11 writes them, which Tessel does not know yet. They stand at the wrong place");
    }
    let (at, theta) = (l.at("at"), l.get("at").map_or(0.0, |a| a.num(3)));
    let id = d.parts.len() as u32 + 1;
    // Out of KiCad's flip and into the front view about the part's own middle.
    let own = |p: P| tidy(if back { [p[0], -p[1]] } else { p });
    let turn = if back { theta + 180.0 } else { theta }.rem_euclid(360.0);
    let mut f = Footprint {
        name: short(l.word(1)).into(),
        ..Default::default()
    };
    let texts: HashMap<&str, &str> = l.all("fp_text").map(|t| (t.word(1), t.word(2))).collect();
    let said =
        |a: &str, b: &str| (l.property(a).or(texts.get(b).copied()).unwrap_or("")).to_string();
    let (mut name, value) = (said("Reference", "reference"), said("Value", "value"));
    if name.is_empty() || name.contains('*') || d.parts.iter().any(|p| p.name == name) {
        let base = name.trim_end_matches('*').to_string();
        let base = if base.is_empty() {
            "X".to_string()
        } else {
            base + "_"
        };
        name = (1..)
            .map(|i| format!("{base}{i}"))
            .find(|n| d.parts.iter().all(|p| p.name != *n))
            .unwrap_or_default();
    }

    let mut on: HashMap<String, String> = HashMap::new();
    for p in l.all("pad") {
        let (kind, shape) = (p.word(2), p.word(3));
        let layers = p.get("layers").map_or(vec![], |l| l.words[1..].to_vec());
        let bare = kind == "np_thru_hole";
        let through = bare || kind == "thru_hole";
        let side = if back { "B.Cu" } else { "F.Cu" };
        if !through && !layers.iter().any(|l| l == side || l == "*.Cu") {
            let other = layers.iter().any(|l| l.ends_with(".Cu"));
            lost.add(if other {
                "Pads on the other side than their part, as edge contacts have"
            } else {
                "Openings in the mask or the stencil that have no pad under them"
            });
            continue;
        }
        let size = p.get("size").map_or([1.0; 2], |s| [s.num(1), s.num(2)]);
        let small = size[0].min(size[1]);
        let round = match shape {
            "circle" | "oval" => small / 2.0,
            "roundrect" => {
                if p.get("chamfer").is_some() {
                    lost.add("Cut corners of pads. They are round now");
                }
                small * p.get("roundrect_rratio").map_or(0.25, |r| r.num(1))
            }
            "trapezoid" => {
                lost.add("Slanted pads. They are rectangles now");
                0.0
            }
            "custom" => {
                lost.add("Pads of a shape of their own. Only the plain pad at their middle came over, so their copper is smaller");
                let circle = p
                    .get("options")
                    .is_some_and(|o| o.says("anchor") == "circle");
                if circle { small / 2.0 } else { 0.0 }
            }
            _ => 0.0,
        };
        let angle = p.get("at").map_or(0.0, |a| a.num(3));
        let mut place = own(p.at("at"));
        let turn_own = (if back { turn - angle } else { angle - theta }).rem_euclid(360.0);
        let (mut drill, mut slot) = (0.0, [0.0; 2]);
        if let Some(h) = p.get("drill") {
            let oval = h.word(1) == "oval";
            let (w, t) = if oval {
                (h.num(2), h.num(3))
            } else {
                (h.num(1), h.num(1))
            };
            if through {
                if oval && t > 0.0 {
                    drill = w.min(t);
                    if (w - t).abs() > 1e-6 {
                        slot = tidy([w, t]);
                    }
                } else {
                    drill = w;
                }
            }
            if let Some(o) = h.get("offset") {
                if through && !bare {
                    lost.add(
                        "Pads that stand to one side of their hole. They are centred on it now",
                    );
                } else {
                    let o = turned([o.num(1), -o.num(2)], angle - theta);
                    place = own(add(p.at("at"), o));
                }
            }
        }
        if kind == "connect" {
            lost.add("Contacts that get no solder paste. They get it now");
        }
        // One pin, one net: a pad without a number, or with the number of
        // another on a different net, gets a name of its own.
        let net = nets.of(p);
        let mut pin = p.word(1).to_string();
        if (pin.is_empty() && !net.is_empty()) || on.get(&pin).is_some_and(|n| *n != net) {
            let base = pin.clone();
            pin = (1..)
                .map(|i| format!("{base}#{i}"))
                .find(|p| on.get(p).is_none_or(|n| *n == net))
                .unwrap_or_default();
        }
        if on.insert(pin.clone(), net.clone()).is_none() && !net.is_empty() {
            joined.entry(net).or_default().push(Pin {
                part: id,
                pin: pin.clone(),
            });
        }
        f.pads.push(Pad {
            pin,
            at: place,
            size: tidy(match (bare, slot[0] > 0.0) {
                (true, true) => slot,
                (true, false) => [drill; 2],
                _ => size,
            }),
            turn: (turn_own * 1e4).round() / 1e4 % 360.0,
            round: tidy([if bare { drill / 2.0 } else { round }, 0.0])[0],
            drill,
            slot,
            bare,
        });
    }

    let (mut court, mut body) = (Vec::new(), Vec::new());
    for g in &l.lists {
        let Some(line) = drawn(g, "fp", version).filter(|l| l.len() > 1) else {
            continue;
        };
        let layer = g.says("layer");
        let line = || line.iter().map(|p| own(*p)).collect::<Vec<P>>();
        match layer.split_once('.').map_or("", |l| l.1) {
            "SilkS" => f.silk.push(line()),
            "CrtYd" | "Courtyard" => court.push(line()),
            "Fab" => body.extend(line()),
            "Cuts" => edges.push(
                line()
                    .iter()
                    .map(|p| {
                        let p = if back { [-p[0], p[1]] } else { *p };
                        add(turned(p, turn), at)
                    })
                    .collect(),
            ),
            "Cu" => lost.add("Lines and shapes in copper that belong to a part but are no pads"),
            _ => {}
        }
    }
    let boxed = |l: &[P]| bounds(l).map(|(a, b)| vec![a, [b[0], a[1]], b, [a[0], b[1]]]);
    let every: Vec<P> = court.iter().flatten().copied().collect();
    let mut closed = rings(court).0;
    closed.sort_by(|a, b| area(b).abs().total_cmp(&area(a).abs()));
    f.court = closed
        .into_iter()
        .next()
        .or_else(|| boxed(&every))
        .unwrap_or_default();
    if area(&f.court) < 0.0 {
        f.court.reverse();
    }
    let body = if body.is_empty() {
        f.court.clone()
    } else {
        body
    };
    if let Some((a, b)) = bounds(&body) {
        f.body = [
            tidy([b[0] - a[0], 0.0])[0],
            tidy([b[1] - a[1], 0.0])[0],
            1.0,
        ];
    }

    // The same name may stand for footprints that were changed on the board.
    let base = f.name.clone();
    for i in 2.. {
        match d.footprints.iter().find(|g| g.name == f.name) {
            Some(g) if *g == f => break,
            Some(_) => f.name = format!("{base}-{i}"),
            None => {
                d.footprints.push(f.clone());
                break;
            }
        }
    }
    let fields = (l.all("property"))
        .map(|p| (p.word(1), p.word(2)))
        .filter(|(k, v)| !v.is_empty() && *v != "~" && !k.starts_with("ki_"))
        .filter(|(k, _)| {
            ![
                "Reference",
                "Value",
                "Footprint",
                "Sheetname",
                "Sheetfile",
                "Description",
            ]
            .contains(k)
        })
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    d.parts.push(Part {
        id,
        kind: kind(&name, &f.name),
        name,
        value,
        footprint: f.name,
        fields,
        skip: l
            .get("attr")
            .is_some_and(|a| a.words.iter().any(|w| w == "dnp")),
        symbol: None,
        place: Some(Place {
            at,
            turn,
            back,
            fixed: l.is("locked"),
        }),
    });
}

/// The library's word for a part, by the letters its name begins with.
fn kind(name: &str, footprint: &str) -> String {
    let letters: String = name
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    match letters.as_str() {
        "R" => "resistor",
        "C" => "capacitor",
        "L" => "inductor",
        "D" if footprint.contains("LED") => "led",
        "D" => "diode",
        _ => footprint,
    }
    .into()
}

/// The lower left corner of the board at 0, 0, as a board drawn here has it.
fn home(d: &mut Design) {
    let Some((lo, _)) = d.board.outline.first().and_then(bounds) else {
        return;
    };
    let by = [-lo[0], -lo[1]];
    let b = &mut d.board;
    let points = (b.outline.iter_mut().flatten())
        .chain(b.tracks.iter_mut().flat_map(|t| &mut t.path))
        .chain(b.vias.iter_mut().map(|v| &mut v.at))
        .chain(b.zones.iter_mut().flat_map(|z| &mut z.outline))
        .chain(b.texts.iter_mut().map(|t| &mut t.at))
        .chain(
            d.parts
                .iter_mut()
                .filter_map(|p| p.place.as_mut())
                .map(|p| &mut p.at),
        );
    for p in points {
        *p = tidy(add(*p, by));
    }
}
