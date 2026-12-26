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
