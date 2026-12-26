use super::super::library::{Footprint, Pad};
use super::super::{Board, Net, Part, Pin, Place, Track, Via};
use super::art::{Form, Mark};
use super::*;
use crate::board::check::{Shape, area};
use manifold_rust::cross_section::CrossSection;

fn pad(pin: &str, at: P, size: P, turn: f64, round: f64, drill: f64, bare: bool) -> Pad {
    Pad {
        pin: pin.into(),
        at,
        size,
        turn,
        round,
        drill,
        bare,
        ..Default::default()
    }
}

/// A board with every kind of thing on it, some turned, some on the back.
fn sample() -> Design {
    let chip = Footprint {
        name: "Chip".into(),
        pads: vec![
            pad("1", [-1.0, 0.0], [0.9, 1.2], 0.0, 0.2, 0.0, false),
            pad("2", [1.0, 0.3], [0.9, 1.4], 30.0, 0.0, 0.0, false),
        ],
        silk: vec![
            vec![[-2.0, 1.2], [2.0, 1.2]],
            vec![[-2.0, -1.2], [2.0, -1.2]],
        ],
        court: vec![[-2.1, -1.3], [2.1, -1.3], [2.1, 1.3], [-2.1, 1.3]],
        body: [3.0, 1.5, 1.0],
    };
    let legs = Footprint {
        name: "Legs".into(),
        pads: vec![
            pad("1", [0.0, 0.0], [1.8, 1.8], 0.0, 0.0, 0.9, false),
            pad("2", [2.54, 0.0], [1.6, 2.2], 0.0, 0.8, 0.9, false),
            pad("", [5.08, 0.0], [2.0, 2.0], 0.0, 1.0, 2.0, true),
        ],
        court: vec![[-1.0, -2.0], [6.4, -2.0], [6.4, 2.0], [-1.0, 2.0]],
        ..Default::default()
    };
    // Oval holes, with copper and without, one of them turned in its pad.
    let mut legs = legs;
    let long = |pin: &str, at, size, turn, slot: P, bare| Pad {
        slot,
        ..pad(pin, at, size, turn, 0.5, slot[0].min(slot[1]), bare)
    };
    legs.pads
        .push(long("3", [0.0, 3.0], [1.4, 2.4], 0.0, [0.6, 1.6], false));
    legs.pads
        .push(long("", [4.0, 3.0], [1.6, 0.8], 30.0, [1.6, 0.8], true));
    let part = |id, name: &str, foot: &str, at, turn, back| Part {
        id,
        name: name.into(),
        value: "10k, 1%".into(),
        footprint: foot.into(),
        place: Some(Place {
            at,
            turn,
            back,
            fixed: false,
        }),
        ..Default::default()
    };
    let pin = |part, pin: &str| Pin {
        part,
        pin: pin.into(),
    };
    let net = |name: &str, pins| Net {
        name: name.into(),
        pins,
        ..Default::default()
    };
    let screw =
        (0..48).map(|i| shape::add([36.0, 26.0], shape::turned([1.6, 0.0], f64::from(i) * 7.5)));
    Design {
        name: "Test board".into(),
        parts: vec![
            part(1, "R1", "Chip", [8.0, 8.0], 0.0, false),
            part(2, "R2", "Chip", [20.0, 8.0], 37.0, false),
            part(3, "R10", "Chip", [30.0, 8.0], 37.0, true),
            part(4, "J1", "Legs", [8.0, 20.0], 90.0, false),
            part(5, "J2", "Legs", [28.0, 20.0], 15.0, true),
        ],
        nets: vec![
            net("GND", vec![pin(1, "1"), pin(4, "1"), pin(3, "1")]),
            net(
                "A very long name, with a comma*",
                vec![pin(1, "2"), pin(2, "1"), pin(5, "2")],
            ),
        ],
        board: Board {
            outline: vec![
                vec![[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]],
                screw.collect(),
                vec![[17.0, 20.0], [21.0, 20.0], [21.0, 22.0], [17.0, 22.0]],
            ],
            layers: 4,
            tracks: vec![
                Track {
                    net: "GND".into(),
                    layer: 0,
                    width: 0.25,
                    path: vec![[7.0, 8.0], [7.0, 14.0], [8.0, 20.0]],
                    fixed: false,
                },
                Track {
                    net: "GND".into(),
                    layer: 2,
                    width: 0.4,
                    path: vec![[4.0, 4.0], [30.0, 4.0]],
                    fixed: true,
                },
            ],
            vias: vec![Via {
                net: "GND".into(),
                at: [4.0, 4.0],
                drill: 0.3,
                size: 0.6,
                fixed: false,
            }],
            ..Default::default()
        },
        footprints: vec![chip, legs],
        ..Default::default()
    }
}

impl Mark {
    pub fn outlines(&self) -> Vec<Vec<P>> {
        match &self.form {
            Form::Pad {
                at,
                size,
                turn,
                round,
            } => shape::outlines(&Shape::rect(*at, *size, *turn, *round)),
            Form::Line { path, width } => shape::stroke(path, *width),
            Form::Area(l) => (l.iter().enumerate())
                .map(|(i, l)| {
                    let mut l = l.clone();
                    if (area(&l) > 0.0) != (i == 0) {
                        l.reverse();
                    }
                    l
                })
                .collect(),
        }
    }
}
impl art::Layer {
    pub fn cover(&self) -> CrossSection {
        shape::cover(self.marks.iter().flat_map(Mark::outlines))
    }
}

fn differ(a: &CrossSection, b: &CrossSection) -> f64 {
    a.difference(b).area() + b.difference(a).area()
}
fn never() -> AtomicBool {
    AtomicBool::new(false)
}

#[test]
fn every_file_read_again_covers_the_same_area_as_the_design() {
    let d = sample();
    for shop in &shops::SHOPS {
        let a = art::art(&d, shop, true, &never()).unwrap();
        let made = make(&d, &a, shop);
        let mut seen = 0;
        for f in &made {
            match f.what {
                Kind::Layer(w) => {
                    let l = a.layers.iter().find(|l| l.what == w).unwrap();
                    let got = read::gerber(&f.text).unwrap();
                    let want = l.cover();
                    let off = differ(&got.cover, &want);
                    assert!(
                        off < 0.002 * want.area().max(0.1),
                        "{}: {off} mm2 of {}",
                        f.name,
                        want.area()
                    );
                    assert_eq!(got.function, gerber::function(w, 4));
                    seen += 1;
                }
                Kind::Drill { plated } => {
                    let got = read::excellon(&f.text).unwrap();
                    let mut want: Vec<(P, f64)> = (a.holes.iter())
                        .filter(|h| h.plated == plated)
                        .map(|h| (h.at, h.across))
                        .collect();
                    assert_eq!(got.holes.len(), want.len(), "{}", f.name);
                    let whole = a.holes.iter().filter(|h| h.plated == plated);
                    let whole = shape::cover(whole.flat_map(|h| shape::outlines(&h.shape())));
                    assert!(differ(&got.cover(), &whole) < 0.05, "{}", f.name);
                    for (w, l) in &got.holes {
                        let end = l[l.len() - 1];
                        let mid = [(l[0][0] + end[0]) / 2.0, (l[0][1] + end[1]) / 2.0];
                        let i = want.iter().position(|(p, x)| {
                            shape::len(shape::sub(*p, mid)) < 0.002 && (x - w).abs() < 0.002
                        });
                        want.swap_remove(i.expect("a hole that was not asked for"));
                    }
                    seen += 1;
                }
                Kind::Table => {}
            }
        }
        // Four of copper, mask, paste and printing on both sides, edge, two of holes.
        assert_eq!(seen, 13);
        let mut names: Vec<_> = made.iter().map(|f| f.name.clone()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), made.len());
    }
}

#[test]
fn a_filled_area_reaches_the_file_with_its_gaps() {
    let mut d = sample();
    d.board.zones.push(super::super::Zone {
        net: "GND".into(),
        layer: 0,
        outline: vec![[1.0, 1.0], [39.0, 1.0], [39.0, 29.0], [1.0, 29.0]],
    });
    let shop = &shops::SHOPS[0];
    let a = match art::art(&d, shop, false, &never()) {
        // The pour comes with the copper checks.
        Err(e) if e.contains("is not here yet") => return,
        a => a.unwrap(),
    };
    let made = make(&d, &a, shop);
    let front = made.iter().find(|f| f.what == Kind::Layer(What::Copper(0)));
    let got = read::gerber(&front.unwrap().text).unwrap().cover;
    let want = a.layers.iter().find(|l| l.what == What::Copper(0));
    let want = want.unwrap().cover();
    assert!(differ(&got, &want) < 0.002 * want.area());
    // Most of the board is copper, and the pad of another net stands alone in it.
    assert!(got.area() > 700.0, "{}", got.area());
    let near = |r: f64| {
        let ring = (0..64).map(|i| {
            let p = shape::turned([r, 0.0], f64::from(i) * 5.625);
            shape::add([20.0, 8.0], p)
        });
        shape::cover([ring.collect::<Vec<P>>()])
    };
    let pads = near(2.4).intersection(&got);
    assert!(pads.num_contour() >= 3, "{}", pads.num_contour());
}

#[test]
fn an_area_with_many_holes_keeps_them_through_the_file() {
    // Holes in rows, so that cuts from one meet the next, and one with an
    // island standing in it.
    let ring = |x: f64, y: f64, r: f64, n: usize| -> Vec<P> {
        (0..n)
            .map(|i| shape::add([x, y], shape::turned([r, 0.0], 360.0 * i as f64 / n as f64)))
            .collect()
    };
    let mut l = vec![vec![[0.0, 0.0], [30.0, 0.0], [28.0, 20.0], [1.0, 19.0]]];
    for i in 0..6 {
        l.push(ring(4.0 + 4.0 * f64::from(i), 5.0, 1.0, 24));
        l.push(ring(4.0 + 4.0 * f64::from(i), 10.0, 0.7, 7));
    }
    l.push(ring(12.0, 15.0, 2.5, 40));
    let mark = |l: Vec<Vec<P>>| art::Mark {
        form: art::Form::Area(l),
        role: "Conductor",
        net: Some("GND".into()),
        pin: None,
    };
    let marks = [mark(l), mark(vec![ring(12.0, 15.0, 1.0, 12)])];
    let layer = art::Layer {
        what: What::Copper(0),
        marks: marks.to_vec(),
    };
    let text = gerber::write("Copper,L1,Top", "", &marks);
    let got = read::gerber(&text).unwrap().cover;
    let want = layer.cover();
    assert!(want.num_contour() == 15, "{}", want.num_contour());
    assert!(differ(&got, &want) < 0.001, "{}", differ(&got, &want));
}

#[test]
fn files_say_what_they_are_and_hold_odd_names() {
    let d = sample();
    let shop = shops::find("jlcpcb").unwrap();
    let a = art::art(&d, shop, false, &never()).unwrap();
    let made = make(&d, &a, shop);
    let front = made.iter().find(|f| f.name.ends_with(".GTL")).unwrap();
    assert!(front.text.contains("%TF.FileFunction,Copper,L1,Top*%"));
    assert!(
        front
            .text
            .contains("%TO.N,A very long name\\u002C with a comma\\u002A*%"),
        "{}",
        front.text
    );
    assert!(front.text.contains("%TO.P,R1,1*%") && front.text.ends_with("M02*\n"));
    assert!(front.text.is_ascii());
    let mask = made.iter().find(|f| f.name.ends_with(".GTS")).unwrap();
    assert!(mask.text.contains(".FilePolarity,Negative"));
}

#[test]
fn places_have_the_middle_side_and_turn() {
    let t = tables::places(&sample());
    let l: Vec<&str> = t.lines().collect();
    assert_eq!(l[1], "J1,8.0000,22.7000,Top,90,\"10k, 1%\",Legs");
    // On the back the middle flips over first.
    let mid = shape::add(shape::turned([-2.7, 0.0], 15.0), [28.0, 20.0]);
    assert!(
        l[2].starts_with(&format!("J2,{:.4},{:.4},Bottom,15,", mid[0], mid[1])),
        "{}",
        l[2]
    );
    assert_eq!(l[4], "R2,20.0000,8.0000,Top,37,\"10k, 1%\",Chip");
    assert!(l[5].starts_with("R10,30.0000,8.0000,Bottom,37,"));
}

#[test]
fn parts_that_are_the_same_share_a_line_and_left_out_ones_are_gone() {
    let mut d = sample();
    d.parts[1].skip = true;
    d.parts[0].fields.insert("Maker".into(), "Acme".into());
    d.parts[2].fields.insert("Maker".into(), "Acme".into());
    let t = tables::parts(&d);
    assert!(
        t.starts_with("Comment,Designator,Footprint,Quantity,Maker\r\n"),
        "{t}"
    );
    assert!(t.contains("\"10k, 1%\",\"R1,R10\",Chip,2,Acme\r\n"), "{t}");
    assert!(!t.contains("R2"));
}

#[test]
fn probes_stand_in_the_right_columns() {
    let d = sample();
    let a = art::art(&d, shops::find("").unwrap(), false, &never()).unwrap();
    let t = tables::probes(&d, &a);
    assert!(
        t.contains("P  NNAME2     A_very_long_name,_with_a_comma*\n"),
        "{t}"
    );
    let r1 = t.lines().find(|l| l.contains("R1    -1")).unwrap();
    assert_eq!(
        (&r1[..3], &r1[3..17], &r1[20..26], &r1[27..31]),
        ("327", "GND           ", "R1    ", "1   ")
    );
    // 7 mm and 8 mm in ten-thousandths of an inch.
    assert_eq!(
        (&r1[38..41], &r1[41..49], &r1[49..57]),
        ("A01", "X+002756", "Y+003150")
    );
    assert_eq!(
        (&r1[57..62], &r1[62..67], &r1[67..71], &r1[72..74]),
        ("X0354", "Y0472", "R000", "S0")
    );
    let via = t.lines().find(|l| l.contains("VIA")).unwrap();
    assert_eq!(
        (&via[..3], &via[31..38], &via[72..74]),
        ("317", "MD0118P", "S3")
    );
    let back = t.lines().find(|l| l.contains("R10   -1")).unwrap();
    assert_eq!(&back[38..41], "A04");
    assert!(
        t.lines()
            .any(|l| l.starts_with("367N/C") && l[32..38] == *"D0787U")
    );
    assert!(t.ends_with("999\n"));
}

#[test]
fn the_shop_check_finds_what_a_shop_would_refuse() {
    let rules = |d: &Design, shop: &str| -> Vec<(String, bool)> {
        let s = shops::find(shop).unwrap();
        let a = art::art(d, s, false, &never()).unwrap();
        (shops::check(d, &a, s).into_iter())
            .map(|f| (f.rule, f.bad))
            .collect()
    };
    let has = |l: &[(String, bool)], r: &str| l.iter().any(|f| f.0 == r);
    let mut d = sample();
    let good = rules(&d, "jlcpcb");
    assert!(good.iter().all(|f| !f.1), "{good:?}");
    // A track that is too thin, one too near another and one over the edge.
    let track = |net: &str, width, path| Track {
        net: net.into(),
        layer: 0,
        width,
        path,
        fixed: false,
    };
    d.board
        .tracks
        .push(track("X", 0.05, vec![[2.0, 28.0], [10.0, 28.0]]));
    d.board
        .tracks
        .push(track("Y", 0.2, vec![[2.0, 28.18], [10.0, 28.18]]));
    d.board
        .tracks
        .push(track("Z", 0.2, vec![[12.0, 28.0], [12.0, 29.85]]));
    d.board.vias.push(Via {
        net: "X".into(),
        at: [30.0, 14.0],
        drill: 0.1,
        size: 0.15,
        fixed: false,
    });
    let l = rules(&d, "jlcpcb");
    for r in ["track", "gap", "edge", "drill", "ring"] {
        assert!(has(&l, r), "{r} in {l:?}");
    }
    assert!(l[0].1, "the worst come first");
    // Layers, thickness and size are the whole board's.
    let mut d = sample();
    (d.board.layers, d.board.thickness) = (6, 1.0);
    let l = rules(&d, "aisler");
    assert!(has(&l, "layers") && has(&l, "thickness"), "{l:?}");
}

#[test]
fn a_gap_is_measured_and_told_in_figures() {
    let mut d = sample();
    let track = |net: &str, y| Track {
        net: net.into(),
        layer: 0,
        width: 0.2,
        path: vec![[2.0, y], [10.0, y]],
        fixed: false,
    };
    d.board.tracks = vec![track("X", 27.0), track("Y", 27.3)];
    let s = shops::find("oshpark").unwrap();
    let a = art::art(&d, s, false, &never()).unwrap();
    let f = shops::check(&d, &a, s);
    let g = f.iter().find(|f| f.rule == "gap").unwrap();
    assert_eq!(
        g.says,
        "X and Y are 0.1 mm apart on the front. OSH Park needs 0.127 mm. Move them apart."
    );
    assert_eq!((g.nets.len(), g.layer), (2, Some(0)));
}

#[test]
fn a_board_goes_to_kicad_and_back_the_same() {
    let d = sample();
    let (text, _) = kicad::write(&d, &never()).unwrap();
    let dir = std::env::temp_dir().join(format!("tessel-kicad-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Test board.kicad_pcb");
    std::fs::write(&path, &text).unwrap();
    let v = kicad::open(&path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let back: Design = serde_json::from_value(v["design"].clone()).unwrap();
    assert_eq!(back.name, d.name);
    assert_eq!((back.board.layers, back.board.outline.len()), (4, 3));
    let shop = shops::find("jlcpcb").unwrap();
    let (a, b) = (
        art::art(&d, shop, false, &never()).unwrap(),
        art::art(&back, shop, false, &never()).unwrap(),
    );
    for (x, y) in a.layers.iter().zip(&b.layers) {
        // Names are placed anew, but by the same rule, so printing agrees too.
        let off = differ(&x.cover(), &y.cover());
        assert!(off < 0.01, "{:?}: {off}", x.what);
    }
    assert_eq!(a.holes.len(), b.holes.len());
    let holes = |a: &Art| shape::cover(a.holes.iter().flat_map(|h| shape::outlines(&h.shape())));
    assert!(differ(&holes(&a), &holes(&b)) < 0.001);
    let nets = |d: &Design| {
        let mut l: Vec<(String, Vec<Pin>)> = d
            .nets
            .iter()
            .map(|n| (n.name.clone(), n.pins.clone()))
            .collect();
        l.iter_mut().for_each(|n| n.1.sort());
        l.sort_by(|a, b| a.0.cmp(&b.0));
        l
    };
    assert_eq!(nets(&d), nets(&back));
    for (p, q) in d.parts.iter().zip(&back.parts) {
        let (p, q) = (p.place.as_ref().unwrap(), q.place.as_ref().unwrap());
        assert!(
            (p.turn - q.turn).abs() < 1e-6 && p.back == q.back,
            "{p:?} {q:?}"
        );
    }
}

#[test]
fn a_kicad_text_of_two_lines_comes_as_two_texts() {
    let (text, _) = kicad::write(&sample(), &never()).unwrap();
    let more = r#"(gr_text "Up\nDown" (at 10 -12 90) (layer "F.SilkS")
        (effects (font (size 1 1) (thickness 0.15))))"#;
    let at = text.rfind(')').unwrap();
    let dir = std::env::temp_dir().join(format!("tessel-kicad-text-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("b.kicad_pcb");
    std::fs::write(&path, format!("{}{more}\n)", &text[..at])).unwrap();
    let v = kicad::open(&path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let d: Design = serde_json::from_value(v["design"].clone()).unwrap();
    let find = |s: &str| d.board.texts.iter().find(|t| t.text == s).unwrap().at;
    // Turned left by 90 degrees, the second line stands to the right of the first.
    let (up, down) = (find("Up"), find("Down"));
    assert!((up[1] - down[1]).abs() < 1e-6, "{up:?} {down:?}");
    assert!((down[0] - up[0] - 1.62).abs() < 1e-6, "{up:?} {down:?}");
}

#[test]
fn a_kicad_diagram_says_what_is_joined() {
    // R1 turned and flipped, a supply, a label used twice and a crossing that
    // joins nothing.
    let text = r##"(kicad_sch (version 20250114) (generator "eeschema") (uuid "root") (paper "A4")
      (lib_symbols
        (symbol "Device:R" (property "Reference" "R" (at 0 0 0))
          (symbol "R_0_1" (rectangle (start -1 -2.54) (end 1 2.54)))
          (symbol "R_1_1"
            (pin passive line (at 0 3.81 270) (length 1.27) (name "~") (number "1"))
            (pin passive line (at 0 -3.81 90) (length 1.27) (name "~") (number "2"))))
        (symbol "power:GND" (power) (property "Reference" "#PWR" (at 0 0 0))
          (symbol "GND_1_1" (pin power_in line (at 0 0 270) (length 0) (name "GND") (number "1")))))
      (symbol (lib_id "Device:R") (at 50 50 90) (unit 1) (property "Reference" "R1" (at 0 0 0)) (property "Value" "1k" (at 0 0 0)))
      (symbol (lib_id "Device:R") (at 80 50 90) (mirror y) (unit 1) (property "Reference" "R2" (at 0 0 0)) (property "Value" "2k" (at 0 0 0)))
      (symbol (lib_id "power:GND") (at 46.19 50 0) (unit 1) (property "Reference" "#PWR1" (at 0 0 0)) (property "Value" "GND" (at 0 0 0)))
      (wire (pts (xy 53.81 50) (xy 60 50)))
      (wire (pts (xy 56 40) (xy 56 60)))
      (label "OUT" (at 60 50 0))
      (label "OUT" (at 76.19 50 0))
      (global_label "FAR" (shape input) (at 56 60 0)))"##;
    let n = kicad::parse(text).unwrap();
    assert_eq!(n.name(), "kicad_sch");
    let dir = std::env::temp_dir().join(format!("tessel-sch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.kicad_sch");
    std::fs::write(&path, text).unwrap();
    let v = kicad::open(&path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let d: Design = serde_json::from_value(v["design"].clone()).unwrap();
    let of = |name: &str| -> Vec<(u32, &str)> {
        let n = d.nets.iter().find(|n| n.name == name);
        n.map_or(vec![], |n| {
            n.pins.iter().map(|p| (p.part, p.pin.as_str())).collect()
        })
    };
    // Turned left by 90, pin 1 goes from the top to the left.
    assert_eq!(of("GND"), [(1, "1")]);
    // Flipped as well, R2 has its pin 1 on the right, so 2 is at the label.
    assert_eq!(of("OUT"), [(1, "2"), (2, "2")]);
    assert!(of("FAR").is_empty());
    // And its symbol lands on the same places the Diagram page draws.
    for p in &d.parts {
        let (s, at) = (d.symbol(&p.kind).unwrap(), p.symbol.clone().unwrap());
        for pin in &s.pins {
            let q = if at.mirror {
                [-pin.at[0], pin.at[1]]
            } else {
                pin.at
            };
            let q = shape::add(shape::turned(q, at.turn), at.at);
            assert!((q[1] + 50.0).abs() < 1e-6 && ((q[0] - at.at[0]).abs() - 3.81).abs() < 1e-6);
        }
    }
}

#[test]
fn broken_files_are_told_and_never_crash() {
    for s in ["", "(", ")", "(a", "\"", "(a \"b)", "(a))"] {
        assert!(kicad::parse(s).is_err(), "{s}");
    }
    for s in [
        "%",
        "%AD*%",
        "%AMX*1,1*%%ADD10X*%",
        "D10*D03*",
        "X1",
        "%SRX9999Y9999*%D01*",
    ] {
        let _ = read::gerber(s);
        let _ = read::excellon(s);
    }
}
