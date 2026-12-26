use super::*;

/// The corners of a pad, turned as it stands.
fn corners(p: &Pad) -> [P; 4] {
    let (s, c) = p.turn.to_radians().sin_cos();
    let (w, h) = (p.size[0] / 2.0, p.size[1] / 2.0);
    [[-w, -h], [w, -h], [w, h], [-w, h]]
        .map(|[x, y]| [p.at[0] + x * c - y * s, p.at[1] + x * s + y * c])
}
/// Whether some line keeps the two apart (separating axis).
fn apart(a: &Pad, b: &Pad) -> bool {
    let (a4, b4) = (corners(a), corners(b));
    [a.turn, a.turn + 90.0, b.turn, b.turn + 90.0]
        .iter()
        .any(|t| {
            let (s, c) = t.to_radians().sin_cos();
            let span = |q: &[P; 4]| {
                let d = q.map(|p| p[0] * c + p[1] * s);
                (
                    d.iter().cloned().fold(f64::MAX, f64::min),
                    d.iter().cloned().fold(f64::MIN, f64::max),
                )
            };
            let ((a0, a1), (b0, b1)) = (span(&a4), span(&b4));
            a1 <= b0 + 1e-9 || b1 <= a0 + 1e-9
        })
}

#[test]
fn pads_never_overlap_and_lie_in_the_room() {
    for name in footprints() {
        let f = footprint(&name).unwrap_or_else(|| panic!("no {name}"));
        assert_eq!(f.name, name);
        for (i, a) in f.pads.iter().enumerate() {
            assert!(a.size[0] > 0.0 && a.size[1] > 0.0, "{name} {}", a.pin);
            assert!(a.round <= a.size[0].min(a.size[1]) / 2.0 + 1e-9, "{name}");
            // Copper all round a hole.
            let hole = if a.slot == [0.0; 2] {
                [a.drill; 2]
            } else {
                a.slot
            };
            let rim = if a.bare { 0.0 } else { 0.15 };
            if a.drill > 0.0 {
                for k in 0..2 {
                    assert!(a.size[k] >= hole[k] + 2.0 * rim, "{name} {}", a.pin);
                }
            }
            for q in corners(a) {
                assert!(
                    q[0] > f.court[0][0]
                        && q[0] < f.court[2][0]
                        && q[1] > f.court[0][1]
                        && q[1] < f.court[2][1],
                    "{name}: pad {} is outside its room",
                    a.pin
                );
            }
            for b in &f.pads[i + 1..] {
                assert!(apart(a, b), "{name}: {} and {} overlap", a.pin, b.pin);
            }
        }
    }
}

#[test]
fn every_symbol_pin_has_a_pad_in_every_footprint_it_comes_in() {
    let more = (1..=144).map(|n| format!("ic_{n}"));
    let more = more.chain((1..=40).map(|n| format!("connector_{n}")));
    for kind in kinds().into_iter().chain(more) {
        let s = symbol(&kind).unwrap_or_else(|| panic!("no {kind}"));
        assert_eq!(s.kind, kind);
        assert!(!s.footprints.is_empty(), "{kind}");
        for name in &s.footprints {
            let f = footprint(name).unwrap_or_else(|| panic!("{kind} asks for {name}"));
            for p in &s.pins {
                assert!(
                    f.pads.iter().any(|q| q.pin == p.pin),
                    "{kind} {} in {name}",
                    p.pin
                );
            }
        }
    }
}

#[test]
fn pins_stand_on_the_grid_each_in_its_own_place() {
    for kind in kinds() {
        let s = symbol(&kind).unwrap();
        for (i, p) in s.pins.iter().enumerate() {
            for v in p.at {
                assert!(
                    (v / 2.54 - (v / 2.54).round()).abs() < 1e-9,
                    "{kind} {}",
                    p.pin
                );
            }
            assert!(
                [0.0, 90.0, 180.0, 270.0].contains(&p.turn),
                "{kind} {}",
                p.turn
            );
            assert!(
                s.pins[i + 1..]
                    .iter()
                    .all(|q| q.at != p.at && q.pin != p.pin),
                "{kind}"
            );
        }
    }
}

/// The pads KiCad has published for the same packages. For the SOT-23 it is what
/// the sum gives; KiCad's file has the gap 0.05 mm wider.
#[test]
fn the_sum_agrees_with_published_land_patterns() {
    for (name, pin, at, size) in [
        ("0201", "1", [-0.32, 0.0], [0.46, 0.4]),
        ("0402", "1", [-0.51, 0.0], [0.54, 0.64]),
        ("0603", "1", [-0.825, 0.0], [0.8, 0.95]),
        ("0805", "1", [-0.9125, 0.0], [1.025, 1.4]),
        ("1206", "2", [1.4625, 0.0], [1.125, 1.75]),
        ("2512", "1", [-2.9625, 0.0], [1.225, 3.35]),
        ("SOT-23", "1", [-0.925, 0.95], [1.5, 0.6]),
        ("SOT-23", "3", [0.925, 0.0], [1.5, 0.6]),
        ("SOT-23-5", "5", [1.1375, 0.95], [1.325, 0.6]),
        ("SOIC-8", "1", [-2.475, 1.905], [1.95, 0.6]),
        ("SOIC-16W", "16", [4.65, 4.445], [2.05, 0.6]),
        ("TSSOP-20", "20", [2.8625, 2.925], [1.475, 0.4]),
        ("QFN-56", "1", [-3.4375, 2.6], [0.875, 0.2]),
        ("QFN-56", "15", [-2.6, -3.4375], [0.2, 0.875]),
        ("QFN-56", "57", [0.0, 0.0], [3.2, 3.2]),
    ] {
        let f = footprint(name).unwrap();
        let p = f.pads.iter().find(|p| p.pin == pin).unwrap();
        for k in 0..2 {
            assert!(
                (p.at[k] - at[k]).abs() < 1e-6,
                "{name} {pin}: {:?} not {at:?}",
                p.at
            );
            assert!(
                (p.size[k] - size[k]).abs() < 1e-6,
                "{name} {pin}: {:?} not {size:?}",
                p.size
            );
        }
    }
}

#[test]
fn names_forgive_case_and_dashes_and_refuse_nonsense() {
    assert_eq!(footprint("soic 8").unwrap().name, "SOIC-8");
    assert_eq!(footprint("header 2×5").unwrap().pads.len(), 10);
    assert_eq!(footprint("DIP-28W").unwrap().pads[27].at[0], 7.62);
    for n in [
        "",
        "DIP-7",
        "DIP-",
        "Header 0x4",
        "Header 3x4",
        "QFN-33",
        "JST PH 1",
        "0604",
    ] {
        assert!(footprint(n).is_none(), "{n}");
    }
    let s = symbol("ic:VCC,GND,IN,OUT").unwrap();
    assert_eq!(
        (s.pins[2].name.as_str(), s.pins[2].pin.as_str()),
        ("IN", "3")
    );
    assert!(symbol("ic_0").is_none() && symbol("ic:").is_none() && symbol("nothing").is_none());
}

#[test]
fn the_window_gets_what_it_asks_for_by_name() {
    let ask = |a| call(&Design::default(), &a, &AtomicBool::new(false)).unwrap();
    let r = ask(json!({"do": "footprints", "names": ["soic-8", "nowhere"]}));
    assert_eq!(r["footprints"].as_array().unwrap().len(), 1);
    assert_eq!(r["footprints"][0]["name"], "soic-8");
    let all = ask(json!({"do": "symbols"}));
    let all = all["symbols"].as_array().unwrap();
    assert!(all.len() > 30 && all.iter().all(|s| s["kind"] != "ground"));
}

fn ask(d: &Design, a: Value) -> Result<Value, String> {
    call(d, &a, &AtomicBool::new(false))
}

#[test]
fn values_read_the_same_however_they_are_written() {
    for (text, unit, v, neat) in [
        ("4k7", "ohm", 4700.0, "4.7k"),
        ("4.7k", "ohm", 4700.0, "4.7k"),
        ("4,7 kΩ", "ohm", 4700.0, "4.7k"),
        ("4R7", "ohm", 4.7, "4.7"),
        ("R47", "ohm", 0.47, "470m"),
        ("0", "ohm", 0.0, "0"),
        ("330", "", 330.0, "330"),
        ("1M", "ohm", 1e6, "1M"),
        ("5m", "ohm", 5e-3, "5m"),
        ("10k 1%", "ohm", 1e4, "10k"),
        ("100n", "F", 1e-7, "100n"),
        ("0.1uF", "F", 1e-7, "100n"),
        ("100nF 50V X7R", "F", 1e-7, "100n"),
        ("10uF", "F", 1e-5, "10u"),
        ("2µ2", "F", 2.2e-6, "2.2u"),
        ("22 pF", "F", 2.2e-11, "22p"),
        ("10uH", "H", 1e-5, "10u"),
        ("16MHz", "Hz", 1.6e7, "16M"),
        ("32.768k", "Hz", 32768.0, "32.768k"),
        ("500mA", "A", 0.5, "500m"),
        ("1/4W", "W", 0.25, "250m"),
        ("999.9999999k", "ohm", 1e6, "1M"),
    ] {
        let got = value::read(text, unit).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert!((got - v).abs() <= v * 1e-6, "{text}: {got}");
        assert_eq!(value::neat(got), neat, "{text}");
    }
    #[rustfmt::skip]
    let bad = [("", "ohm"), ("abc", "ohm"), ("-5", "ohm"), ("nan", "ohm"), ("1e9", "ohm"), ("4k7k", "ohm"),
        ("4.7k7", "ohm"), ("k", "ohm"), ("1/0", "ohm"), ("10uF", "ohm"), ("4k7", "nothing"), ("Ω", "ohm"), ("é", "")];
    for (text, unit) in bad {
        let r = value::read(text, unit);
        assert!(r.is_err() || unit == "nothing", "{text} gave {r:?}");
    }
    let r = ask(
        &Design::default(),
        json!({"do": "value", "text": "10uF", "kind": "resistor"}),
    );
    assert!(r.unwrap_err().contains("farads"));
}

#[test]
fn the_same_things_to_buy_are_on_one_line() {
    let part = |id: u32, name: &str, kind: &str, value: &str, footprint: &str| crate::board::Part {
        id,
        name: name.into(),
        kind: kind.into(),
        value: value.into(),
        footprint: footprint.into(),
        ..Default::default()
    };
    let parts = vec![
        part(1, "R10", "resistor", "4k7", "0603"),
        part(2, "R2", "resistor", "4.7k", "0603"),
        part(3, "R3", "resistor", "4k7", "0805"),
        part(4, "C1", "capacitor", "100n", "0603"),
        part(5, "C2", "capacitor", "0.1uF", "0603"),
        part(6, "C3", "capacitor", "100n 50V", "0603"),
        part(7, "C4", "capacitor", "100n", "0603"),
        part(8, "V1", "sim_source", "5", ""),
        part(9, "H1", "mounting_hole", "", "Mounting hole M3"),
    ];
    let mut d = Design {
        parts,
        ..Design::default()
    };
    d.parts[6].skip = true;
    d.parts[0].fields.insert("Maker".into(), "Yageo".into());
    d.parts[1]
        .fields
        .insert("manufacturer".into(), "yageo".into());
    d.parts[1].fields.insert("sim.model".into(), "x".into());
    let r = ask(&d, json!({"do": "bom"})).unwrap();
    let names = |k: &str| -> Vec<Value> {
        (r[k].as_array().unwrap().iter())
            .map(|l| l["names"].clone())
            .collect()
    };
    assert_eq!(
        names("lines"),
        [
            json!(["C1", "C2"]),
            json!(["C3"]),
            json!(["R2", "R10"]),
            json!(["R3"])
        ]
    );
    assert_eq!(names("skipped"), [json!(["C4"])]);
    assert_eq!(r["lines"][2]["quantity"], 2);
    assert_eq!(r["lines"][2]["maker"], "yageo");
    assert_eq!(r["lines"][2]["fields"], json!({}));
}

#[test]
fn every_real_part_has_its_pads_and_its_datasheet() {
    let mut seen = std::collections::BTreeSet::new();
    for p in parts::PARTS {
        assert!(seen.insert(p.number), "{} twice", p.number);
        assert!(p.source.starts_with("http"), "{}", p.number);
        let s = symbol(&p.kind()).unwrap_or_else(|| panic!("no {}", p.kind()));
        let f = footprint(p.footprint).unwrap_or_else(|| panic!("no {}", p.footprint));
        assert_eq!(f.name, p.footprint);
        for q in &s.pins {
            assert!(
                f.pads.iter().any(|x| x.pin == q.pin),
                "{} {}",
                p.number,
                q.pin
            );
        }
        // And no copper without a pin, but for the shell of a socket.
        for x in f.pads.iter().filter(|x| !x.bare && x.pin != "SH") {
            assert!(
                s.pins.iter().any(|q| q.pin == x.pin),
                "{} pad {}",
                p.number,
                x.pin
            );
        }
    }
}

#[test]
fn search_finds_what_people_type() {
    for (text, kind, value, land) in [
        ("4k7 0603", "resistor", "4k7", "0603"),
        ("4k7 0402 1%", "resistor", "4k7", "0402"),
        ("100n 50V", "capacitor", "100n", "0603"),
        ("resistors", "resistor", "", "0603"),
        ("330", "resistor", "330", "0603"),
        ("10uH", "inductor", "10uH", ""),
        ("16MHz", "crystal", "16MHz", ""),
        ("555", "timer_555", "", "SOIC-8"),
        ("ne555p", "timer_555", "NE555", "DIP-8"),
        ("BC547", "npn_cbe", "BC547B", "TO-92"),
        (
            "esp32-s3",
            "esp32-s3-wroom-1",
            "ESP32-S3-WROOM-1",
            "ESP32-S3-WROOM-1",
        ),
        ("sot-23 mosfet", "nmos", "", "SOT-23"),
        ("header 1x5", "connector_5", "", "Header 1x5"),
        ("JST PH 4", "connector_4", "", "JST PH 4"),
        ("connector 12", "connector_12", "", "Header 1x12"),
        ("ic 24", "ic_24", "", "TSSOP-24"),
        ("usb-c", "usb_c", "", "USB-C"),
        ("neopixel", "ws2812b", "WS2812B", "LED 5050"),
    ] {
        let f = search::search(text);
        let f = f.first().unwrap_or_else(|| panic!("nothing for {text}"));
        assert_eq!((f.kind.as_str(), f.value.as_str()), (kind, value), "{text}");
        assert!(
            land.is_empty() || f.footprint == land,
            "{text}: {}",
            f.footprint
        );
        assert!(f.footprint.is_empty() || footprint(&f.footprint).is_some());
    }
    let f = &search::search("100n 50V")[0];
    assert_eq!(f.fields["voltage"], "50V");
    assert!(search::search("flux capacitor 9000x").is_empty());
    let r = ask(
        &Design::default(),
        json!({"do": "search", "text": "", "most": 5}),
    )
    .unwrap();
    assert_eq!(r["found"].as_array().unwrap().len(), 5);
    assert!(r["of"].as_u64().unwrap() > 60);
}

const MOD: &str = r#"(footprint "Two and a peg" (version 20240108) (generator "by hand") (layer "F.Cu")
  (property "Height" "2.5 mm")
  (fp_line (start 0 -1) (end 4 -1) (stroke (width 0.12) (type solid)) (layer "F.SilkS"))
  (fp_arc (start 0 0) (mid 1 -1) (end 2 0) (layer "F.SilkS"))
  (fp_rect (start 0 -1.5) (end 4 1.5) (layer "F.Fab"))
  (fp_rect (start -1 -2) (end 5 2) (layer "F.CrtYd"))
  (fp_text reference "REF**" (at 0 0) (layer "F.SilkS"))
  (pad "1" thru_hole oval (at 0 -1 90) (size 2 1.4) (drill oval 1.2 0.6) (layers "*.Cu" "*.Mask"))
  (pad "2" smd roundrect (at 4 1) (size 1 2) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.2))
  (pad "" np_thru_hole circle (at 2 0) (size 0.8 0.8) (drill 0.8) (layers "*.Cu" "*.Mask"))
  (pad "2" smd rect (at 4 1) (size 0.5 0.5) (layers "F.Paste"))
)"#;
const SYM: &str = r#"(kicad_symbol_lib (version 20231120) (generator "by hand")
  (symbol "TWIN" (property "Reference" "U" (at 0 0 0)) (property "Value" "TWIN" (at 0 0 0))
    (property "Footprint" "Mine:Two and a peg" (at 0 0 0)) (property "Description" "Two gates (\"twin\")" (at 0 0 0))
    (symbol "TWIN_1_1" (polyline (pts (xy -2.54 2.54) (xy 2.54 0) (xy -2.54 -2.54)))
      (pin input line (at -5.08 0 0) (length 2.54) (name "A" (effects)) (number "1" (effects)))
      (pin output line (at 5.08 0 180) (length 2.54) (name "Y" (effects)) (number "2" (effects))))
    (symbol "TWIN_2_1" (circle (center 0 0) (radius 2.54))
      (pin input line (at -5.08 0 0) (length 2.54) (name "A" (effects)) (number "3" (effects)))
      (pin open_collector line (at 5.08 0 180) (length 2.54) (name "Y" (effects)) (number "4" (effects)))))
  (symbol "TRIPLET" (extends "TWIN") (property "Value" "TRIPLET" (at 0 0 0)))
)"#;

#[test]
fn a_kicad_footprint_comes_in_right_way_up_about_its_middle() {
    let (f, notes) = kicad::footprint(MOD).unwrap();
    assert_eq!(f.name, "Two and a peg");
    assert_eq!(f.body, [4.0, 3.0, 2.5]);
    assert_eq!(
        f.court,
        [[-3.0, -2.0], [3.0, -2.0], [3.0, 2.0], [-3.0, 2.0]]
    );
    assert_eq!(f.pads.len(), 3);
    let [a, b, c] = [&f.pads[0], &f.pads[1], &f.pads[2]];
    assert_eq!(
        (a.at, a.size, a.turn, a.drill, a.slot),
        ([-2.0, 1.0], [2.0, 1.4], 90.0, 0.6, [1.2, 0.6])
    );
    assert_eq!(
        (b.pin.as_str(), b.at, b.round, b.drill),
        ("2", [2.0, -1.0], 0.2, 0.0)
    );
    assert!(c.bare && c.pin.is_empty() && c.drill == 0.8);
    // The arc bulges up, as it does in KiCad.
    assert!(f.silk[1].iter().any(|p| (p[1] - 1.0).abs() < 0.02));
    assert!(notes.iter().any(|n| n.contains("paste")));
    for bad in [
        "",
        "(footprint",
        "(footprint \"x\")",
        "(footprint \"x\"))",
        "hello",
        "(kicad_symbol_lib)",
    ] {
        assert!(kicad::footprint(bad).is_err(), "{bad}");
    }
    assert!(kicad::footprint(&"(".repeat(100_000)).is_err());
}

#[test]
fn a_kicad_symbol_of_two_pieces_stands_side_by_side() {
    let (all, notes) = kicad::symbols(SYM).unwrap();
    assert_eq!(
        all.iter().map(|s| s.kind.as_str()).collect::<Vec<_>>(),
        ["TWIN", "TRIPLET"]
    );
    let s = &all[0];
    assert_eq!(
        (s.label.as_str(), s.prefix.as_str()),
        ("Two gates (\"twin\")", "U")
    );
    assert_eq!(s.footprints, ["Two and a peg"]);
    let p = |k: usize| {
        (
            s.pins[k].pin.as_str(),
            s.pins[k].at,
            s.pins[k].turn,
            s.pins[k].does,
        )
    };
    assert_eq!(p(0), ("1", [-5.08, 0.0], 180.0, PinKind::Input));
    assert_eq!(p(1), ("2", [5.08, 0.0], 0.0, PinKind::Output));
    assert_eq!(p(2), ("3", [7.62, 0.0], 180.0, PinKind::Input));
    assert_eq!(p(3), ("4", [17.78, 0.0], 0.0, PinKind::OpenDrain));
    assert_eq!(s.circles, [([12.7, 0.0], 2.54)]);
    // Each pin has the line that leads to it.
    assert!(s.lines.contains(&vec![[-5.08, 0.0], [-2.54, 0.0]]));
    assert_eq!(all[1].pins, s.pins);
    assert!(notes.iter().any(|n| n.contains("2 pieces")));
}

/// One test, since there is one shelf for the whole program.
#[test]
fn a_persons_own_are_kept_and_never_take_the_place_of_ours() {
    let dir = std::env::temp_dir().join(format!("tessel-own-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    load(&dir);
    let d = Design::default();
    let ours = r#"(footprint "SOIC-8" (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu")))"#;
    let files = json!([{"name": "a.kicad_sym", "text": SYM}, {"name": "b.kicad_mod", "text": MOD},
        {"name": "c.kicad_mod", "text": ours}, {"name": "d.txt", "text": "hello"}]);
    let r = ask(&d, json!({"do": "import", "files": files})).unwrap();
    assert_eq!(r["symbols"], json!(["TWIN", "TRIPLET"]));
    assert_eq!(r["footprints"], json!(["Two and a peg", "SOIC-8, own"]));
    assert!(r["notes"].to_string().contains("d.txt"));
    assert_eq!(footprint("SOIC-8").unwrap().pads.len(), 8);
    assert_eq!(footprint("SOIC-8, own").unwrap().pads.len(), 1);
    let f = ask(&d, json!({"do": "footprint", "name": "Two and a peg"})).unwrap();
    assert_eq!(f["source"], "Your own");
    let found = search::search("twin");
    assert!(found[0].own && found[0].kind == "TWIN");
    // Gone from memory, and back from the disk.
    load(&dir.join("elsewhere"));
    assert!(symbol("TWIN").is_none());
    load(&dir);
    assert_eq!(symbol("twin").unwrap().pins.len(), 4);
    // Brought in again, it takes the place of the one before.
    ask(
        &d,
        json!({"do": "import", "files": [{"name": "b", "text": MOD}]}),
    )
    .unwrap();
    assert_eq!(own::all().footprints.len(), 2);
    ask(&d, json!({"do": "forget", "symbol": "TWIN"})).unwrap();
    assert!(symbol("TWIN").is_none() && symbol("TRIPLET").is_some());
    assert!(ask(&d, json!({"do": "forget", "symbol": "resistor"})).is_err());
    assert!(ask(&d, json!({"do": "import", "path": "/etc/hosts"})).is_err());
    // A file that cannot be read is put aside, not written over.
    std::fs::write(dir.join("components.json"), "{broken").unwrap();
    load(&dir);
    assert!(own::all() == own::Own::default() && dir.join("components-unreadable.json").exists());
    load(&dir.join("elsewhere"));
    let _ = std::fs::remove_dir_all(&dir);
}
