//! A small good design that gives no findings, broken in one way at a time.
use super::*;
use crate::board::library::{Footprint, Pad, PinKind, Symbol, SymbolPin};
use crate::board::{Class, Net, P, Part, Pin, Place, Spot, Text, Track, Via, Zone};
use std::time::Instant;

fn symbol(kind: &str, pins: &[(&str, PinKind)]) -> Symbol {
    let pins = pins.iter().enumerate().map(|(i, (name, does))| SymbolPin {
        pin: (i + 1).to_string(),
        name: name.to_string(),
        does: *does,
        ..Default::default()
    });
    Symbol {
        kind: kind.into(),
        pins: pins.collect(),
        ..Default::default()
    }
}

/// Pads in a row along x, 1 by 1, `step` apart, the first at the middle.
fn row(name: &str, count: usize, step: f64, drill: f64) -> Footprint {
    let pads = (0..count).map(|i| Pad {
        pin: (i + 1).to_string(),
        at: [i as f64 * step, 0.0],
        size: [1.0, 1.0],
        drill,
        ..Default::default()
    });
    let far = (count - 1) as f64 * step + 0.75;
    Footprint {
        name: name.into(),
        pads: pads.collect(),
        court: vec![[-0.75, -0.75], [far, -0.75], [far, 0.75], [-0.75, 0.75]],
        ..Default::default()
    }
}

fn part(id: u32, name: &str, kind: &str, value: &str, footprint: &str, at: P) -> Part {
    Part {
        id,
        name: name.into(),
        kind: kind.into(),
        value: value.into(),
        footprint: footprint.into(),
        symbol: Some(Spot {
            at: [id as f64, 0.0],
            ..Default::default()
        }),
        place: Some(Place {
            at,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn net(name: &str, pins: &[(u32, &str)]) -> Net {
    Net {
        name: name.into(),
        class: String::new(),
        pins: pins
            .iter()
            .map(|(part, pin)| Pin {
                part: *part,
                pin: pin.to_string(),
            })
            .collect(),
    }
}

fn track(net: &str, layer: u8, path: &[P]) -> Track {
    Track {
        net: net.into(),
        layer,
        width: 0.3,
        path: path.to_vec(),
        fixed: false,
    }
}

fn via(net: &str, at: P) -> Via {
    Via {
        net: net.into(),
        at,
        drill: 0.3,
        size: 0.6,
        fixed: false,
    }
}

fn square(lo: P, hi: P) -> Vec<P> {
    vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]
}

/// A connector feeds a chip that lights an LED and talks to another chip.
fn good() -> Design {
    use PinKind::*;
    let mut d = Design {
        symbols: vec![
            symbol("connector", &[("1", Passive), ("2", Passive)]),
            symbol("resistor", &[("1", Passive), ("2", Passive)]),
            symbol("capacitor", &[("1", Passive), ("2", Passive)]),
            symbol("electrolytic capacitor", &[("+", Passive), ("-", Passive)]),
            symbol("diode", &[("K", Passive), ("A", Passive)]),
            symbol("led", &[("K", Passive), ("A", Passive)]),
            symbol(
                "chip",
                &[
                    ("VCC", PowerIn),
                    ("GND", PowerIn),
                    ("OUT", Output),
                    ("SDA", Both),
                ],
            ),
            symbol(
                "sensor",
                &[
                    ("VCC", PowerIn),
                    ("GND", PowerIn),
                    ("SDA", OpenDrain),
                    ("NC", Unused),
                    ("EN", Input),
                ],
            ),
            symbol(
                "regulator",
                &[("VIN", PowerIn), ("GND", PowerIn), ("VOUT", PowerOut)],
            ),
        ],
        footprints: vec![
            row("two", 2, 2.0, 0.0),
            row("four", 4, 2.0, 0.0),
            row("five", 5, 2.0, 0.0),
            row("header", 2, 2.0, 0.5),
        ],
        parts: vec![
            part(1, "J1", "connector", "", "header", [5.0, 25.0]),
            part(2, "U1", "chip", "", "four", [10.0, 20.0]),
            part(3, "C1", "capacitor", "100n", "two", [10.0, 15.0]),
            part(4, "R1", "resistor", "1k", "two", [20.0, 20.0]),
            part(5, "D1", "led", "", "two", [26.0, 20.0]),
            part(6, "R2", "resistor", "4.7k", "two", [20.0, 10.0]),
            part(7, "U2", "sensor", "", "five", [10.0, 5.0]),
        ],
        nets: vec![
            net(
                "VCC",
                &[(1, "1"), (2, "1"), (3, "1"), (6, "1"), (7, "1"), (7, "5")],
            ),
            net("GND", &[(1, "2"), (2, "2"), (3, "2"), (5, "1"), (7, "2")]),
            net("LIGHT", &[(2, "3"), (4, "1")]),
            net("LED", &[(4, "2"), (5, "2")]),
            net("SDA", &[(2, "4"), (6, "2"), (7, "3")]),
        ],
        ..Default::default()
    };
    d.board.outline = vec![square([0.0, 0.0], [40.0, 30.0])];
    d.board.zones = vec![Zone {
        net: "GND".into(),
        layer: 0,
        outline: square([0.0, 0.0], [40.0, 30.0]),
    }];
    d.board.tracks = vec![
        track("VCC", 0, &[[5.0, 25.0], [5.0, 20.0], [10.0, 20.0]]),
        track("VCC", 0, &[[5.0, 20.0], [5.0, 15.0], [10.0, 15.0]]),
        track("VCC", 0, &[[5.0, 15.0], [5.0, 5.0], [10.0, 5.0]]),
        track(
            "VCC",
            0,
            &[[5.0, 5.0], [5.0, 2.0], [18.0, 2.0], [18.0, 5.0]],
        ),
        track("VCC", 0, &[[18.0, 5.0], [20.0, 7.0], [20.0, 10.0]]),
        track(
            "LIGHT",
            0,
            &[[14.0, 20.0], [14.0, 22.0], [20.0, 22.0], [20.0, 20.0]],
        ),
        track(
            "LED",
            0,
            &[[22.0, 20.0], [22.0, 22.0], [28.0, 22.0], [28.0, 20.0]],
        ),
        track(
            "SDA",
            0,
            &[[16.0, 20.0], [16.0, 12.0], [22.0, 12.0], [22.0, 10.0]],
        ),
        track("SDA", 0, &[[16.0, 12.0], [14.0, 12.0], [14.0, 5.0]]),
    ];
    d
}

fn rules(f: &[Finding]) -> Vec<&str> {
    f.iter().map(|f| f.rule.as_str()).collect()
}

fn board(d: &Design) -> Vec<Finding> {
    copper::board(d, &AtomicBool::new(false)).0
}

/// The board check of a design that differs in one way.
fn broken(change: impl Fn(&mut Design), expect: &[&str]) -> Vec<Finding> {
    let mut d = good();
    change(&mut d);
    let f = board(&d);
    let says: Vec<_> = f.iter().map(|f| (&f.rule, &f.says, f.at)).collect();
    assert_eq!(rules(&f), expect, "{says:#?}");
    f
}

fn miswired(change: impl Fn(&mut Design), expect: &[&str]) -> Vec<Finding> {
    let mut d = good();
    change(&mut d);
    let f = circuit::circuit(&d);
    let says: Vec<_> = f.iter().map(|f| (&f.rule, &f.says, f.at)).collect();
    assert_eq!(rules(&f), expect, "{says:#?}");
    for f in &f {
        assert!(
            f.says.ends_with('.') && !f.says.contains("  "),
            "{}",
            f.says
        );
    }
    f
}

#[test]
fn a_good_design_has_no_findings() {
    broken(|_| (), &[]);
    miswired(|_| (), &[]);
}

#[test]
fn an_empty_design_has_no_findings() {
    let d = Design::default();
    for what in ["circuit", "board"] {
        let a = call(&d, &json!({ "do": what }), &AtomicBool::new(false)).unwrap();
        assert_eq!(a["findings"], json!([]));
    }
    assert!(call(&d, &json!({"do": "x"}), &AtomicBool::new(false)).is_err());
}

#[test]
fn copper_too_near_or_touching_is_found_with_its_distance() {
    let f = broken(
        |d| {
            d.board
                .tracks
                .push(track("VCC", 1, &[[30.0, 5.0], [35.0, 5.0]]))
        },
        &["loose_end", "loose_end"],
    );
    assert!(!f[0].bad);
    let f = broken(
        |d| {
            d.board
                .tracks
                .push(track("VCC", 1, &[[30.0, 5.0], [35.0, 5.0]]));
            d.board
                .tracks
                .push(track("SDA", 1, &[[30.0, 5.4], [35.0, 5.4]]));
        },
        &[
            "clearance",
            "loose_end",
            "loose_end",
            "loose_end",
            "loose_end",
        ],
    );
    assert!(
        f[0].says.contains("0.1 mm") && f[0].says.contains("0.2 mm"),
        "{}",
        f[0].says
    );
    assert_eq!((f[0].layer, f[0].at.unwrap()[1]), (Some(1), 5.2));
    // Straight across a track of another net.
    let f = broken(
        |d| {
            d.board.tracks[7].path = vec![
                [16.0, 20.0],
                [16.0, 23.0],
                [16.0, 12.0],
                [22.0, 12.0],
                [22.0, 10.0],
            ]
        },
        &["short"],
    );
    assert_eq!(f[0].nets, ["LIGHT", "SDA"]);
    // On the back a track 0.2 wide passes a via 0.6 across: with 0.6 between
    // their middles the gap is 0.2, just enough, and with 0.55 it is not.
    let by = |y: f64| {
        move |d: &mut Design| {
            d.board.vias = vec![via("SDA", [16.0, 16.0]), via("LIGHT", [14.0, 22.0])];
            let path = [[16.0, 16.0], [16.0, y], [14.0, y]];
            d.board.tracks.push(track("SDA", 1, &path));
            d.board.tracks[9].width = 0.2;
        }
    };
    broken(by(21.4), &["loose_end"]);
    let f = broken(by(21.45), &["clearance", "loose_end"]);
    assert!(f[0].says.contains(" 0.15 mm"), "{}", f[0].says);
}

#[test]
fn a_class_widens_the_space_a_net_needs() {
    let two = |d: &mut Design| {
        d.board
            .tracks
            .push(track("VCC", 1, &[[30.0, 5.0], [35.0, 5.0], [35.0, 6.0]]));
        d.board
            .tracks
            .push(track("SDA", 1, &[[30.0, 5.7], [34.0, 5.7]]));
    };
    broken(two, &["loose_end"; 4]);
    let f = broken(
        |d| {
            two(d);
            d.nets[4].class = "wide".into();
            let c = Class {
                clearance: Some(0.5),
                track: Some(0.3),
                ..Default::default()
            };
            d.rules.classes.insert("wide".into(), c);
        },
        &[
            "clearance",
            "loose_end",
            "loose_end",
            "loose_end",
            "loose_end",
        ],
    );
    assert!(f[0].says.contains("0.4 mm") && f[0].says.contains("0.5 mm"));
    let f = broken(
        |d| {
            d.nets[4].class = "wide".into();
            let c = Class {
                track: Some(0.4),
                ..Default::default()
            };
            d.rules.classes.insert("wide".into(), c);
        },
        &["track_width", "track_width"],
    );
    assert_eq!(f[0].nets, ["SDA"]);
}

#[test]
fn copper_that_disagrees_with_the_circuit_is_found() {
    broken(
        |d| d.board.tracks[6].net = "GONE".into(),
        &["unknown_net", "short", "short", "not_joined"],
    );
    // The unused pin of U2 stands at (16, 5).
    let f = broken(
        |d| {
            d.board
                .tracks
                .push(track("SDA", 0, &[[14.0, 5.0], [16.0, 5.0]]))
        },
        &["disagrees"],
    );
    assert_eq!(f[0].parts, [7]);
    assert!(f[0].says.contains("U2 pin 4"));
    broken(
        |d| d.board.tracks[6].layer = 5,
        &["no_layer", "not_joined", "loose_end", "loose_end"],
    );
}

#[test]
fn the_edge_and_holes_keep_their_distance() {
    // Half of 0.3 leaves 0.1 to the edge.
    let f = broken(
        |d| {
            d.board
                .tracks
                .push(track("VCC", 1, &[[30.0, 0.25], [35.0, 0.25]]))
        },
        &["edge", "loose_end", "loose_end"],
    );
    assert!(f[0].says.contains("0.1 mm") && f[0].says.contains("0.3 mm"));
    // A hole cut in the board counts as edge.
    broken(
        |d| {
            d.board.outline.push(square([30.0, 5.0], [32.0, 7.0]));
            d.board
                .tracks
                .push(track("VCC", 1, &[[33.0, 3.0], [31.0, 3.0], [31.0, 9.0]]));
        },
        &["edge", "loose_end", "loose_end"],
    );
    let f = broken(
        |d| d.board.vias.push(via("GND", [50.0, 10.0])),
        &["off_board"],
    );
    assert_eq!(f[0].at, Some([50.0, 10.0]));
    let f = broken(
        |d| d.parts[6].place.as_mut().unwrap().at = [10.0, -5.0],
        &[
            "off_board",
            "not_joined",
            "not_joined",
            "not_joined",
            "loose_end",
            "loose_end",
        ],
    );
    assert_eq!(f[0].parts, [7]);
    // A screw hole of 3 mm, 0.2 from the track beside it.
    let f = broken(
        |d| {
            d.footprints.push(Footprint {
                name: "screw".into(),
                pads: vec![Pad {
                    drill: 3.0,
                    size: [3.0, 3.0],
                    bare: true,
                    ..Default::default()
                }],
                ..Default::default()
            });
            d.parts
                .push(part(9, "H1", "hole", "", "screw", [32.0, 10.0]));
            d.board
                .tracks
                .push(track("VCC", 1, &[[30.15, 5.0], [30.15, 15.0]]));
        },
        &["hole", "loose_end", "loose_end"],
    );
    assert!(f[0].says.contains("0.2 mm"), "{}", f[0].says);
    broken(|d| d.board.outline.clear(), &["no_edge"]);
}

#[test]
fn sizes_below_the_rules_are_found() {
    broken(|d| d.board.tracks[6].width = 0.1, &["track_width"]);
    let with = |drill: f64, size: f64| {
        move |d: &mut Design| {
            let mut v = via("GND", [35.0, 5.0]);
            (v.drill, v.size) = (drill, size);
            d.board.vias.push(v);
        }
    };
    broken(with(0.2, 0.6), &["drill"]);
    broken(with(0.3, 0.5), &["via_size"]);
    broken(with(0.5, 0.7), &["ring"]);
    broken(with(0.4, 0.8), &[]);
    broken(|d| d.footprints[3].pads[0].drill = 0.9, &["ring"]);
    // Vias 0.5 apart: 0.2 between the holes.
    broken(
        |d| d.board.vias = vec![via("GND", [35.0, 5.0]), via("GND", [35.5, 5.0])],
        &["holes_close"],
    );
    broken(
        |d| d.board.vias = vec![via("GND", [35.0, 5.0]), via("GND", [35.0, 5.0])],
        &["holes_meet"],
    );
}

#[test]
fn parts_that_overlap_or_are_not_placed_are_found() {
    let add = |at: P, back: bool| {
        move |d: &mut Design| {
            for (id, at) in [(8, [33.0, 10.0]), (9, at)] {
                let mut p = part(id, &format!("R{id}"), "resistor", "1k", "two", at);
                p.place.as_mut().unwrap().back = back && id == 9;
                d.parts.push(p);
            }
        }
    };
    // Rooms 1.5 deep: side by side at 1.5, one in the other at 1.4.
    broken(add([33.0, 11.5], false), &[]);
    let f = broken(add([33.0, 11.4], false), &["overlap"]);
    assert_eq!(f[0].parts, [8, 9]);
    // Exactly on top of each other: the pads meet too, but they have no nets.
    let f = broken(add([33.0, 10.0], false), &["short", "short", "overlap"]);
    assert!(f[0].bad);
    // On the other side there is room.
    broken(add([35.0, 10.0], true), &[]);
    let f = broken(
        |d| d.parts[3].place = None,
        &["not_placed", "loose_end", "loose_end"],
    );
    assert_eq!(f[0].parts, [4]);
}

#[test]
fn a_net_left_open_says_what_is_missing() {
    let mut d = good();
    d.board.tracks.remove(6);
    let (f, open) = copper::board(&d, &AtomicBool::new(false));
    assert_eq!(rules(&f), ["not_joined"]);
    assert_eq!(
        open,
        [Unjoined {
            net: "LED".into(),
            from: [22.0, 20.0],
            to: [28.0, 20.0]
        }]
    );
    assert_eq!(open, unjoined(&d));
    // With no copper at all every net wants one connection less than it has pads.
    d.board.tracks.clear();
    d.board.zones.clear();
    let want: usize = d.nets.iter().map(|n| n.pins.len() - 1).sum();
    assert_eq!(unjoined(&d).len(), want);
    // A track that stops short.
    let f = broken(
        |d| d.board.tracks[6].path = vec![[22.0, 20.0], [22.0, 22.0], [25.0, 22.0]],
        &["not_joined", "loose_end"],
    );
    assert_eq!(f[1].at, Some([25.0, 22.0]));
}

#[test]
fn a_via_joins_the_two_sides() {
    let mut d = good();
    d.board.tracks[6] = track("LED", 0, &[[22.0, 20.0], [22.0, 23.0]]);
    d.board
        .tracks
        .push(track("LED", 1, &[[22.0, 23.0], [28.0, 23.0]]));
    d.board
        .tracks
        .push(track("LED", 0, &[[28.0, 23.0], [28.0, 20.0]]));
    assert_eq!(unjoined(&d).len(), 1);
    d.board.vias = vec![via("LED", [22.0, 23.0]), via("LED", [28.0, 23.0])];
    assert_eq!(board(&d), vec![]);
}

#[test]
fn small_faults_are_worth_a_look() {
    let text = |at: P, back: bool| {
        move |d: &mut Design| {
            d.board.texts.push(Text {
                text: "A".into(),
                at,
                turn: 0.0,
                height: 1.0,
                back,
            })
        }
    };
    let f = broken(text([10.0, 15.5], false), &["text_over_pad"]);
    assert!(!f[0].bad && f[0].parts == [3]);
    broken(text([10.0, 15.5], true), &[]);
    broken(text([10.0, 17.5], false), &[]);
    // A pad with a hole is on both sides.
    broken(text([5.0, 25.0], true), &["text_over_pad"]);
    let f = broken(
        |d| {
            d.nets[0].class = "power".into();
            let c = Class {
                amps: Some(3.0),
                ..Default::default()
            };
            d.rules.classes.insert("power".into(), c);
        },
        &["amps"],
    );
    // The known figure for 3 A, 1 oz, 10 °C outside: about 1.37 mm.
    assert!((width_for(3.0, 0.035, true) - 1.35).abs() < 0.03);
    assert!(f[0].says.contains("1.3"), "{}", f[0].says);
    broken(
        |d| {
            d.board.zones.push(Zone {
                net: "SDA".into(),
                layer: 1,
                outline: square([30.0, 5.0], [35.0, 10.0]),
            })
        },
        &["area_alone"],
    );
}

fn area_of(f: &Filled) -> f64 {
    shapes::area(&f.outline) + f.holes.iter().map(|h| shapes::area(h)).sum::<f64>()
}

/// A board of 20 by 20 with one pad of 2 by 2 in the middle, on net `pad`.
fn plate(pad: &str) -> Design {
    let mut f = row("one", 1, 1.0, 0.0);
    f.pads[0].size = [2.0, 2.0];
    let mut d = Design {
        footprints: vec![f],
        parts: vec![part(1, "X1", "test", "", "one", [10.0, 10.0])],
        nets: vec![net("GND", &[]), net("SIG", &[]), net("PWR", &[])],
        ..Default::default()
    };
    d.nets
        .iter_mut()
        .find(|n| n.name == pad)
        .unwrap()
        .pins
        .push(Pin {
            part: 1,
            pin: "1".into(),
        });
    d.board.outline = vec![square([0.0, 0.0], [20.0, 20.0])];
    d.board.zones = vec![Zone {
        net: "GND".into(),
        layer: 0,
        outline: square([-5.0, -5.0], [25.0, 25.0]),
    }];
    d
}

/// Every piece of copper of another net keeps its distance from every fill,
/// worked out exactly from the shapes and not from what was cut away.
fn keeps_clear(d: &Design) {
    let pads = pads_on_board(d);
    let all = shapes::copper(d, &pads);
    for f in pour(d) {
        for s in &f.shapes {
            let piece = pour::Piece::new(s.clone());
            for c in all.iter().filter(|c| c.on(f.layer) && c.net != f.net) {
                let need = clearance(d, &c.net, &f.net);
                assert!(!piece.holds(c.shape.core[0]));
                for l in std::iter::once(&s.outline).chain(&s.holes) {
                    for i in 0..l.len() {
                        let edge = Shape::line(l[i], l[(i + 1) % l.len()], 0.0);
                        let g = c.shape.gap(&edge).0;
                        assert!(g >= need - HAIR, "{g} from {:?}", c.owner);
                    }
                }
            }
        }
    }
}

#[test]
fn a_zone_keeps_clear_of_the_edge_and_of_other_nets() {
    let d = plate("SIG");
    let f = &pour(&d)[0];
    assert_eq!((f.shapes.len(), f.shapes[0].holes.len()), (1, 1));
    // 0.3 in from the edge, and 2.4 square cut out for the pad with rounded corners.
    let want = 19.4 * 19.4 - (2.4 * 2.4 - (4.0 - std::f64::consts::PI) * 0.04);
    let got = area_of(&f.shapes[0]);
    assert!((got - want).abs() < 0.3 && got <= want, "{got} {want}");
    keeps_clear(&d);
}

#[test]
fn a_pad_of_the_zones_net_gets_four_bridges() {
    let mut d = plate("GND");
    let f = pour(&d).remove(0);
    // The gap is cut into four corners.
    assert_eq!((f.shapes.len(), f.shapes[0].holes.len()), (1, 4));
    assert_eq!(f.touches, [[0]]);
    // The window gets each shape as one list, the outline first.
    let a = call(&d, &json!({"do": "pour"}), &AtomicBool::new(false)).unwrap();
    let shape = &a["zones"][0]["shapes"][0];
    assert_eq!(shape.as_array().unwrap().len(), 5);
    assert_eq!(shape[0], json!(f.shapes[0].outline));
    assert_eq!(board(&d), vec![]);
    // A track of another net close to its right leaves three.
    d.board
        .tracks
        .push(track("SIG", 0, &[[11.5, 8.0], [11.5, 12.0]]));
    let f = pour(&d).remove(0);
    let at = |p: P| {
        f.shapes
            .iter()
            .any(|s| pour::Piece::new(s.clone()).holds(p))
    };
    assert!(at([8.9, 10.0]) && at([10.0, 11.1]) && at([10.0, 8.9]) && !at([11.1, 10.0]));
    keeps_clear(&d);
    // On the back, turned: the bridges turn with the pad.
    let mut d = plate("GND");
    let p = d.parts[0].place.as_mut().unwrap();
    (p.turn, p.back) = (30.0, true);
    d.board.zones[0].layer = 1;
    let f = pour(&d).remove(0);
    let piece = pour::Piece::new(f.shapes[0].clone());
    let (s, c) = 30f64.to_radians().sin_cos();
    assert!(piece.holds([10.0 + 1.1 * c, 10.0 + 1.1 * s]) && f.shapes[0].holes.len() == 4);
}

#[test]
fn islands_go_unless_they_touch_their_net() {
    let mut d = plate("GND");
    // A wall of another net cuts the right side off.
    d.board
        .tracks
        .push(track("SIG", 0, &[[15.0, 0.0], [15.0, 20.0]]));
    let f = pour(&d).remove(0);
    assert_eq!((f.shapes.len(), f.dropped), (1, 1));
    // A via there keeps it, though it still is not joined to the pad.
    d.board.vias.push(via("GND", [17.0, 10.0]));
    let f = pour(&d).remove(0);
    assert_eq!((f.shapes.len(), f.dropped), (2, 0));
    // An area drawn over both, of the same net, belongs to them.
    d.board.zones.push(Zone {
        net: "GND".into(),
        layer: 0,
        outline: square([16.0, 1.0], [18.0, 3.0]),
    });
    let f = pour(&d);
    assert_eq!(
        (f[0].shapes.len(), f[1].shapes.len(), f[1].dropped),
        (2, 1, 0)
    );
}

#[test]
fn the_smaller_zone_goes_first() {
    let mut d = plate("GND");
    d.board.vias.push(via("PWR", [4.0, 4.0]));
    d.board.zones.push(Zone {
        net: "PWR".into(),
        layer: 0,
        outline: square([2.0, 2.0], [6.0, 6.0]),
    });
    let f = pour(&d);
    assert!((area_of(&f[1].shapes[0]) - 16.0).abs() < 0.05);
    let ground = pour::Piece::new(f[0].shapes[0].clone());
    assert!(!ground.holds([4.0, 4.0]) && !ground.holds([6.19, 4.0]) && ground.holds([6.21, 4.0]));
    // The order they were drawn in changes nothing.
    d.board.zones.reverse();
    let g = pour(&d);
    assert_eq!((&f[0].shapes, &f[1].shapes), (&g[1].shapes, &g[0].shapes));
}

#[test]
fn a_poured_good_board_keeps_clear() {
    keeps_clear(&good());
    // Parts at any angle on both sides, with tracks and vias strewn between
    // them, one net that wants more room and an area inside the ground.
    let mut seed = 7u64;
    let mut next = |to: f64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 40) as f64 / (1u64 << 24) as f64 * to
    };
    let mut d = Design {
        footprints: vec![row("four", 4, 1.6, 0.0), row("header", 4, 2.54, 0.5)],
        nets: ["GND", "HV", "A", "B"].map(|n| net(n, &[])).into(),
        ..Default::default()
    };
    d.nets[1].class = "HV".into();
    let class = Class {
        clearance: Some(0.6),
        ..Default::default()
    };
    d.rules.classes.insert("HV".into(), class);
    d.board.outline = vec![
        square([0.0, 0.0], [60.0, 60.0]),
        square([20.0, 20.0], [24.0, 26.0]),
    ];
    for i in 0..40u32 {
        let foot = ["four", "header"][i as usize % 2];
        let mut p = part(
            i + 1,
            &format!("U{i}"),
            "x",
            "",
            foot,
            [next(60.0), next(60.0)],
        );
        let place = p.place.as_mut().unwrap();
        (place.turn, place.back) = (next(360.0), i % 3 == 0);
        d.parts.push(p);
        for k in 0..4 {
            d.nets[next(4.0) as usize].pins.push(Pin {
                part: i + 1,
                pin: (k + 1).to_string(),
            });
        }
        let name = ["GND", "HV", "A", "B"][next(4.0) as usize];
        d.board.vias.push(via(name, [next(60.0), next(60.0)]));
        let path = [[next(60.0), next(60.0)], [next(60.0), next(60.0)]];
        d.board.tracks.push(track(name, (i % 2) as u8, &path));
    }
    for (net, layer, lo, hi) in [
        ("GND", 0, 0.0, 60.0),
        ("GND", 1, 0.0, 60.0),
        ("HV", 0, 10.0, 40.0),
    ] {
        d.board.zones.push(Zone {
            net: net.into(),
            layer,
            outline: square([lo, lo], [hi, hi]),
        });
    }
    assert!(pour(&d).iter().all(|f| !f.shapes.is_empty()));
    keeps_clear(&d);
    // The two areas on the front keep clear of each other too.
    let f = pour(&d);
    for s in &f[2].shapes {
        for t in &f[0].shapes {
            let t = pour::Piece::new(t.clone());
            for p in std::iter::once(&s.outline).chain(&s.holes).flatten() {
                assert!(!t.touches(&Shape::disc(*p, 0.6 - HAIR)));
            }
        }
    }
    // The quick way to find what is near finds what comparing all with all does.
    let pads = pads_on_board(&d);
    let all = shapes::copper(&d, &pads);
    let boxes: Vec<_> = all.iter().map(|c| c.shape.bounds()).collect();
    let pairs: std::collections::BTreeSet<_> = near(&boxes, 0.6).into_iter().collect();
    for i in 0..all.len() {
        for j in i + 1..all.len() {
            assert!(all[i].shape.gap(&all[j].shape).0 > 0.6 || pairs.contains(&(i, j)));
        }
    }
}

#[test]
fn areas_that_share_an_edge_are_joined() {
    let mut d = plate("GND");
    d.board.vias.push(via("GND", [18.0, 18.0]));
    d.board.zones = [0.0, 14.0]
        .map(|x| Zone {
            net: "GND".into(),
            layer: 0,
            outline: square([x, 0.0], [x + if x > 0.0 { 6.0 } else { 14.0 }, 20.0]),
        })
        .into();
    let one = |d: &Design| {
        let pads = pads_on_board(d);
        let group = joined(d, &pads, &shapes::copper(d, &pads));
        group[0] == group[1]
    };
    assert!(one(&d));
    d.board.zones[1].outline[0][0] = 14.1;
    d.board.zones[1].outline[3][0] = 14.1;
    assert!(!one(&d));
}

#[test]
fn an_oval_hole_counts_as_long_as_it_is() {
    let mut d = plate("SIG");
    d.board.zones.clear();
    let p = &mut d.footprints[0].pads[0];
    (p.size, p.drill, p.slot) = ([2.0, 1.4], 0.6, [1.6, 0.6]);
    assert_eq!(board(&d), vec![]);
    d.footprints[0].pads[0].slot = [1.8, 0.6];
    let f = board(&d);
    assert_eq!(rules(&f), ["ring"]);
    assert!(f[0].says.contains("0.1 mm"), "{}", f[0].says);
}

/// USB-C, a regulator, a chip, a light and I2C, all from the library.
#[test]
fn a_real_circuit_from_the_library_is_clean() {
    let chip = "ic:VDD,GND,PA0,SDA,SCL,NRST";
    let mut d = Design {
        parts: vec![
            part(1, "J1", "usb_c", "", "USB-C", [10.0, 10.0]),
            part(2, "U1", "regulator_gov", "3.3V", "SOT-223", [30.0, 10.0]),
            part(3, "C1", "capacitor", "10u", "0805", [30.0, 16.0]),
            part(4, "C2", "capacitor", "10u", "0805", [36.0, 18.0]),
            part(5, "U2", chip, "", "SOT-23-6", [50.0, 10.0]),
            part(6, "C3", "capacitor", "100n", "0603", [50.0, 14.0]),
            part(7, "R1", "resistor", "1k", "0603", [60.0, 10.0]),
            part(8, "D1", "led", "", "LED 0603", [65.0, 10.0]),
            part(9, "R2", "resistor", "4.7k", "0603", [60.0, 14.0]),
            part(10, "R3", "resistor", "4.7k", "0603", [60.0, 18.0]),
            part(11, "J2", "connector_4", "", "Header 1x4", [70.0, 10.0]),
            part(12, "R4", "resistor", "10k", "0603", [60.0, 22.0]),
        ],
        ..Default::default()
    };
    // Pins by their names, as the library has them.
    let sym: Vec<Symbol> = d.parts.iter().map(|p| d.symbol(&p.kind).unwrap()).collect();
    let mut join = |name: &str, ends: &[(u32, &str)]| {
        let pins = ends.iter().flat_map(|(part, called)| {
            let s = &sym[*part as usize - 1];
            let hit = s
                .pins
                .iter()
                .filter(move |p| p.name == *called || p.pin == *called);
            hit.map(|p| Pin {
                part: *part,
                pin: p.pin.clone(),
            })
        });
        let mut n = net(name, &[]);
        n.pins = pins.collect();
        assert!(n.pins.len() >= ends.len(), "{name}");
        d.nets.push(n);
    };
    join("VBUS", &[(1, "VBUS"), (2, "VIN"), (3, "1")]);
    let ground = [
        (1, "GND"),
        (1, "SHIELD"),
        (2, "GND"),
        (3, "2"),
        (4, "2"),
        (5, "GND"),
    ];
    join(
        "GND",
        &[&ground[..], &[(6, "2"), (8, "K"), (11, "1")]].concat(),
    );
    let supply = [
        (2, "VOUT"),
        (4, "1"),
        (5, "VDD"),
        (6, "1"),
        (9, "1"),
        (10, "1"),
    ];
    join("3V3", &[&supply[..], &[(11, "2"), (12, "1")]].concat());
    join("LIGHT", &[(5, "PA0"), (7, "1")]);
    join("LED", &[(7, "2"), (8, "A")]);
    join("SDA", &[(5, "SDA"), (9, "2"), (11, "3")]);
    join("SCL", &[(5, "SCL"), (10, "2"), (11, "4")]);
    join("RESET", &[(5, "NRST"), (12, "2")]);
    let look = |d: &Design| {
        let f = circuit::circuit(d);
        f.into_iter().map(|f| (f.rule, f.says)).collect::<Vec<_>>()
    };
    assert_eq!(look(&d), []);
    // The chip's own supply pins are known by their names.
    d.nets[2]
        .pins
        .retain(|p| !(p.part == 5 || p.part == 6 || p.part == 4));
    let f = look(&d);
    assert!(
        f.iter().any(|f| f.0 == "no_supply" && f.1.contains("U2")),
        "{f:#?}"
    );
}

#[test]
fn faults_in_the_circuit_are_found() {
    let off = |d: &mut Design, net: usize, part: u32| d.nets[net].pins.retain(|p| p.part != part);
    let on = |d: &mut Design, net: usize, part: u32, pin: &str| {
        d.nets[net].pins.push(Pin {
            part,
            pin: pin.into(),
        })
    };
    let f = miswired(|d| off(d, 3, 5), &["open_pin", "one_pin"]);
    assert_eq!(
        (f[0].parts.as_slice(), f[0].at),
        ([5].as_slice(), Some([5.0, 0.0]))
    );
    miswired(|d| d.parts[3].name = "R2".into(), &["same_name"]);
    miswired(|d| d.parts[3].value.clear(), &["no_value"]);
    miswired(|d| d.parts[3].footprint.clear(), &["no_footprint"]);
    miswired(|d| d.parts[3].footprint = "none".into(), &["no_footprint"]);
    let f = miswired(|d| d.parts[6].footprint = "two".into(), &["no_pad"]);
    assert!(
        f[0].says.contains("3 and 5") || f[0].says.contains("3, 5"),
        "{}",
        f[0].says
    );
    miswired(|d| d.parts[3].kind = "mystery".into(), &["unknown_part"]);
    miswired(|d| on(d, 2, 7, "4"), &["leave_alone"]);
    miswired(|d| on(d, 2, 77, "1"), &["lost_pin"]);
    miswired(|d| on(d, 2, 4, "2"), &["two_nets", "bridged"]);
    // The chip loses its supply.
    miswired(|d| d.nets[0].pins.retain(|p| p.part != 2), &["no_supply"]);
    // Nothing brings the supply any more.
    miswired(
        |d| d.nets[0].pins.retain(|p| p.part != 1),
        &["open_pin", "no_supply"],
    );
    // An input beside nothing but a capacitor.
    miswired(
        |d| {
            d.nets[0].pins.retain(|p| !(p.part == 7 && p.pin == "5"));
            d.parts
                .push(part(9, "C2", "capacitor", "1n", "two", [30.0, 5.0]));
            d.nets.push(net("EN", &[(7, "5"), (9, "1")]));
            on(d, 1, 9, "2");
        },
        &["not_driven"],
    );
    // A second chip's output on the same net.
    let f = miswired(
        |d| {
            d.parts.push(part(9, "U3", "chip", "", "four", [30.0, 5.0]));
            on(d, 0, 9, "1");
            on(d, 1, 9, "2");
            on(d, 2, 9, "3");
        },
        &["outputs_fight", "capacitor_far"],
    );
    assert_eq!(f[0].parts, [2, 9]);
    // Two regulators on one net.
    miswired(
        |d| {
            for (id, name) in [(9, "U3"), (10, "U4")] {
                d.parts
                    .push(part(id, name, "regulator", "", "four", [12.0, 14.0]));
                on(d, 0, id, "1");
                on(d, 1, id, "2");
            }
            d.nets.push(net("3V3", &[(9, "3"), (10, "3")]));
        },
        &["supplies_joined"],
    );
    let f = miswired(
        |d| {
            off(d, 1, 2);
            on(d, 0, 2, "2");
        },
        &["supply_short"],
    );
    assert!(f[0].bad);
    // Wires of I2C with no resistor, and no capacitor at the chips.
    miswired(|d| off(d, 4, 6), &["open_pin", "no_pull_up"]);
    miswired(
        |d| {
            d.parts.remove(2);
            off(d, 0, 3);
            off(d, 1, 3);
        },
        &["no_capacitor", "no_capacitor"],
    );
    miswired(
        |d| d.parts[2].place.as_mut().unwrap().at = [30.0, 5.0],
        &["capacitor_far", "capacitor_far"],
    );
}

#[test]
fn lights_and_parts_with_a_right_way_round() {
    // Straight from the output to the LED: the chip may limit it, or not.
    let f = miswired(
        |d| {
            d.nets[2].pins[1] = Pin {
                part: 5,
                pin: "2".into(),
            };
            d.nets.remove(3);
            d.parts.remove(3);
        },
        &["led_no_resistor"],
    );
    assert!(!f[0].bad);
    let add = |kind: &'static str, high: &'static str, low: &'static str| {
        move |d: &mut Design| {
            d.parts.push(part(9, "X9", kind, "10u", "two", [30.0, 5.0]));
            for (n, pin) in [(0, high), (1, low)] {
                d.nets[n].pins.push(Pin {
                    part: 9,
                    pin: pin.into(),
                });
            }
        }
    };
    let f = miswired(add("led", "2", "1"), &["led_no_resistor"]);
    assert!(f[0].bad);
    miswired(add("diode", "1", "2"), &[]);
    miswired(add("diode", "2", "1"), &["wrong_way"]);
    miswired(add("electrolytic capacitor", "1", "2"), &[]);
    miswired(add("electrolytic capacitor", "2", "1"), &["wrong_way"]);
    // Through its resistor from ground to the supply.
    miswired(
        |d| {
            d.parts.push(part(9, "D2", "led", "", "two", [30.0, 5.0]));
            d.parts
                .push(part(10, "R3", "resistor", "1k", "two", [30.0, 8.0]));
            for (n, part, pin) in [(0, 9, "1"), (1, 10, "1")] {
                d.nets[n].pins.push(Pin {
                    part,
                    pin: pin.into(),
                });
            }
            d.nets.push(net("N1", &[(9, "2"), (10, "2")]));
        },
        &["wrong_way"],
    );
}

/// 300 parts in a grid of 20 by 15, joined by 3,000 pieces of track, on a
/// board with ground on both sides.
fn large() -> Design {
    let mut d = Design {
        footprints: vec![row("four", 4, 2.0, 0.0)],
        ..Default::default()
    };
    d.nets.push(net("GND", &[]));
    for i in 0..300u32 {
        let at = [5.0 + (i % 20) as f64 * 10.0, 5.0 + (i / 20) as f64 * 10.0];
        d.parts
            .push(part(i + 1, &format!("U{i}"), "x", "", "four", at));
        d.nets[0].pins.push(Pin {
            part: i + 1,
            pin: "4".into(),
        });
        d.board.vias.push(via("GND", [at[0] + 6.0, at[1] + 1.2]));
        // Two nets on each part, five pieces each on the front.
        for k in 0..2 {
            let name = format!("N{i}_{k}");
            let x = at[0] + 2.0 * k as f64;
            let up = if k == 0 { 1.5 } else { -1.5 };
            let mut path = vec![[x, at[1]]];
            for s in 1..=5 {
                path.push([x + 0.25 * (s % 2) as f64, at[1] + up * s as f64 / 2.0]);
            }
            d.board.tracks.push(track(&name, 0, &path));
            d.nets.push(net(&name, &[(i + 1, ["1", "2"][k])]));
        }
    }
    d.board.outline = vec![square([0.0, 0.0], [210.0, 155.0])];
    for layer in 0..2 {
        d.board.zones.push(Zone {
            net: "GND".into(),
            layer,
            outline: square([0.0, 0.0], [210.0, 155.0]),
        });
    }
    d
}

#[test]
fn a_large_board_is_checked_quickly() {
    let d = large();
    assert_eq!(
        d.board
            .tracks
            .iter()
            .map(|t| t.path.len() - 1)
            .sum::<usize>(),
        3000
    );
    let mut best = f64::MAX;
    let mut found = vec![];
    for _ in 0..5 {
        let t = Instant::now();
        found = board(&d);
        best = best.min(t.elapsed().as_secs_f64() * 1e3);
    }
    let t = Instant::now();
    pour(&d);
    println!(
        "board {best:.0} ms, pour {:.0} ms",
        t.elapsed().as_secs_f64() * 1e3
    );
    // Only the free ends, for the nets go nowhere.
    assert!(
        found.iter().all(|f| f.rule == "loose_end"),
        "{:?}",
        &found[..3]
    );
    // Far above what it takes, so that a busy computer does not fail it.
    assert!(best < 1000.0, "{best} ms");
}

#[test]
fn parts_of_the_library_are_no_fault_by_themselves() {
    for name in crate::board::library::footprints() {
        let mut d = Design {
            parts: vec![part(1, "X1", "x", "", &name, [50.0, 50.0])],
            ..Default::default()
        };
        d.board.outline = vec![square([0.0, 0.0], [100.0, 100.0])];
        // Some are made with their pads nearer than the rules, and that is said.
        let f = board(&d);
        assert!(f.iter().all(|f| f.rule == "pads_close"), "{name}: {f:#?}");
    }
}
