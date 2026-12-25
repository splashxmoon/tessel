//! Parts whose faults are known because they were put there, and the same
//! parts done right, which must pass.
use tessel::making::{Finding, Piece, Way, check, flat, flat_pattern, told};
use tessel::script::build_simple;

fn piece(src: &str) -> Piece {
    let r = check(&build_simple(src).unwrap());
    assert_eq!(r.pieces.len(), 1, "one part");
    r.pieces.into_iter().next().unwrap()
}
fn way<'a>(p: &'a Piece, process: &str) -> &'a Way {
    p.ways.iter().find(|w| w.process == process).unwrap()
}
fn list(w: &Way) -> String {
    let l: Vec<String> = (w.findings.iter())
        .map(|f| {
            format!(
                "[{} {} x{}] {} {}",
                f.level, f.kind, f.count, f.title, f.detail
            )
        })
        .collect();
    format!("{} ({}) {:?} {}", w.verdict, w.why, w.facts, l.join("\n"))
}
fn found<'a>(w: &'a Way, kind: &str) -> &'a Finding {
    (w.findings.iter().find(|f| f.kind == kind))
        .unwrap_or_else(|| panic!("no \"{kind}\" in {}", list(w)))
}
/// It passes with nothing to say against it.
fn clean(w: &Way) {
    assert!(w.verdict == "suits" && w.findings.is_empty(), "{}", list(w));
}
fn close(a: Option<f64>, b: f64, by: f64) {
    assert!(a.is_some_and(|a| (a - b).abs() <= by), "{a:?} is not {b}");
}

// ---- Milling ----

/// A block with one pocket: width, length, depth and corner radius.
fn pocket(w: f64, l: f64, d: f64, r: f64) -> String {
    let hole = if r > 0.0 {
        format!("rounded_box({w:?}, {l:?}, 60.0, {r:?})")
    } else {
        format!("box({w:?}, {l:?}, 60.0)")
    };
    format!("box(80, 60, 30) - {hole}.move(0, 0, {:?})", 30.0 - d)
}

#[test]
fn a_plain_pocket_is_fine_to_mill() {
    let p = piece(&pocket(40.0, 30.0, 12.0, 5.0));
    let w = way(&p, "mill");
    clean(w);
    assert!(
        w.facts
            .iter()
            .any(|f| f.0 == "Setups" && f.1.starts_with("2")),
        "{}",
        list(w)
    );
    assert_eq!(p.best, Some("mill"));
    assert!(!w.unknown.is_empty(), "silence must not read as approval");
}

#[test]
fn a_square_pocket_corner_cannot_be_milled() {
    let p = piece(&pocket(40.0, 30.0, 12.0, 0.0));
    let f = found(way(&p, "mill"), "corner");
    assert_eq!((f.level, f.count), ("stop", 4));
    close(f.limit, 4.0, 0.01);
    assert!(!f.tris.is_empty() && f.source.starts_with("https://"));
    // At one of the four corners.
    assert!(
        (f.at[0].abs() - 20.0).abs() < 0.01 && (f.at[1].abs() - 15.0).abs() < 0.01,
        "{:?}",
        f.at
    );
}

#[test]
fn a_tight_corner_is_measured_against_its_depth() {
    let p = piece(&pocket(40.0, 30.0, 24.0, 2.0));
    let f = found(way(&p, "mill"), "corner");
    assert_eq!((f.level, f.count), ("cost", 4));
    close(f.measured, 2.0, 0.03);
    close(f.limit, 8.0, 0.01);
}

#[test]
fn a_step_is_cut_from_the_side_so_its_sharp_corner_is_fine() {
    clean(way(
        &piece("box(60, 40, 30) - box(60, 40, 30).move(30, 0, 15)"),
        "mill",
    ));
    // A slot right through too.
    clean(way(
        &piece("box(60, 40, 30) - box(12, 80, 20).move(0, 0, 14)"),
        "mill",
    ));
}

#[test]
fn a_deep_narrow_slot_costs_more() {
    let p = piece("box(60, 40, 50) - box(4, 80, 40).move(0, 0, 10)");
    let f = found(way(&p, "mill"), "deep");
    assert_eq!((f.level, f.count), ("cost", 1), "{}", list(way(&p, "mill")));
    close(f.measured, 10.0, 0.1);
}

#[test]
fn thin_walls_and_floors_are_found_and_sound_ones_are_not() {
    let wall = |t: f64| {
        format!(
            "box(60, 40, 20) - rounded_box(20, 30, 15, 6).move({:?}, 0, 8)",
            30.0 - t - 10.0
        )
    };
    let p = piece(&wall(0.6));
    let f = found(way(&p, "mill"), "thin");
    assert_eq!((f.level, f.title.as_str()), ("cost", "Wall too thin"));
    close(f.measured, 0.6, 0.02);
    assert_eq!(found(way(&piece(&wall(0.3)), "mill"), "thin").level, "stop");
    clean(way(&piece(&wall(6.0)), "mill"));
    let p = piece("box(60, 40, 20) - rounded_box(40, 30, 30, 8).move(0, 0, 0.4)");
    assert_eq!(found(way(&p, "mill"), "thin").title, "Floor too thin");
}

#[test]
fn plastic_needs_thicker_walls_than_metal() {
    let src = |m: &str| {
        format!(
            "part(\"p\", box(60, 40, 14) - rounded_box(20, 30, 15, 6).move(18.8, 0, 10)); made_of(\"p\", \"{m}\");"
        )
    };
    clean(way(&piece(&src("6061")), "mill"));
    let p = piece(&src("POM"));
    close(found(way(&p, "mill"), "thin").limit, 1.5, 0.0);
    assert_eq!(p.family, "plastic");
}

#[test]
fn a_tall_fin_is_worth_a_look() {
    let p = piece("box(60, 40, 10) + box(2, 40, 40)");
    let f = found(way(&p, "mill"), "tall");
    close(f.measured, 15.0, 0.5);
    clean(way(&piece("box(60, 40, 10) + box(12, 40, 40)"), "mill"));
}

#[test]
fn a_flat_plate_with_a_cross_hole_is_no_tall_wall() {
    // Short of the end, so that the hole itself is no fault.
    let p = piece(
        "box(60, 40, 12) - cylinder(3, 40).rotate(0, 90, 0).move(5, 0, 6) - cone(3, 0.01, 1.8).rotate(0, -90, 0).move(5, 0, 6)",
    );
    assert!(
        !way(&p, "mill").findings.iter().any(|f| f.kind == "tall"),
        "{}",
        list(way(&p, "mill"))
    );
}

#[test]
fn holes_are_judged_by_depth_size_and_floor() {
    let at = |d: f64, h: f64| {
        format!(
            "box(40, 40, 60) - cylinder({:?}, 80).move(0, 0, {:?})",
            d / 2.0,
            60.0 - h
        )
    };
    let drilled = |d: f64, h: f64| {
        format!(
            "{} - cone(0.01, {:?}, {:?}).move(0, 0, {:?})",
            at(d, h),
            d / 2.0,
            d * 0.3,
            60.0 - h - d * 0.3
        )
    };
    clean(way(&piece(&drilled(8.0, 30.0)), "mill"));
    let p = piece(&drilled(4.0, 50.0));
    let f = found(way(&p, "mill"), "deep hole");
    assert_eq!(f.level, "cost");
    close(f.measured, 12.5, 0.1);
    let f = piece(&drilled(8.13, 30.0));
    let f = found(way(&f, "mill"), "drill size");
    close(f.measured, 8.13, 0.011);
    close(f.limit, 8.1, 0.001);
    let p = piece(&at(8.0, 30.0));
    assert_eq!(found(way(&p, "mill"), "square hole").level, "look");
    assert_eq!(
        found(way(&piece(&at(6.0, 40.0)), "mill"), "square hole").level,
        "cost"
    );
    // A bearing seat is wider than it is deep, and has to be flat.
    clean(way(&piece(&at(22.0, 7.0)), "mill"));
    let p = piece("box(40, 40, 10) - cylinder(0.6, 40).move(0, 0, -5)");
    found(way(&p, "mill"), "small hole");
}

#[test]
fn what_no_tool_reaches_is_told_apart() {
    // A hollow with no way in.
    let p = piece("box(40, 40, 40) - box(20, 20, 20).move(0, 0, 10)");
    let f = found(way(&p, "mill"), "hidden");
    assert_eq!((f.level, f.title.as_str()), ("stop", "Closed space inside"));
    assert_eq!(p.best, Some("print"));
    // A pocket wider inside than its mouth, too far under for a T-slot cutter.
    let p = piece(
        "box(80, 80, 40) - box(60, 60, 5).move(0, 0, 15) - rounded_box(10, 10, 40, 4).move(0, 0, 15)",
    );
    assert_eq!(
        found(way(&p, "mill"), "hidden").title,
        "No tool can reach this"
    );
    // A short undercut that such a cutter does reach.
    let p = piece(
        "box(80, 80, 40) - rounded_box(40, 40, 10, 8).move(0, 0, 15) - rounded_box(30, 30, 40, 8).move(0, 0, 15)",
    );
    let f = found(way(&p, "mill"), "undercut");
    assert_eq!(f.level, "cost", "{}", list(way(&p, "mill")));
    // 5 mm at the sides, the slant of that at the corners.
    close(f.measured, 50f64.sqrt(), 0.3);
}

#[test]
fn a_slanted_hole_needs_a_tilted_setup() {
    let p =
        piece("box(60, 60, 30) - cylinder(4, 100).move(0, 0, -50).rotate(30, 0, 0).move(0, 0, 15)");
    let f = found(way(&p, "mill"), "five axes");
    assert_eq!((f.level, f.count), ("cost", 1), "{}", list(way(&p, "mill")));
}

#[test]
fn a_block_lying_askew_is_judged_by_its_own_axes() {
    clean(way(
        &piece(&format!(
            "({}).rotate(20, 35, 10)",
            pocket(40.0, 30.0, 12.0, 5.0)
        )),
        "mill",
    ));
}

#[test]
fn a_part_too_long_for_the_machine_is_said_to_be() {
    assert_eq!(
        found(way(&piece("box(900, 60, 30)"), "mill"), "size").level,
        "cost"
    );
    assert_eq!(
        found(way(&piece("box(2600, 60, 30)"), "mill"), "size").level,
        "stop"
    );
}

// ---- Turning ----

const SHAFT: &str = "cylinder(10, 20) + cylinder(7, 30).move(0, 0, 20)";

#[test]
fn a_stepped_shaft_is_turned() {
    let p = piece(SHAFT);
    clean(way(&p, "turn"));
    assert_eq!(p.best, Some("turn"));
    // Lying down makes no difference.
    clean(way(
        &piece(&format!("({SHAFT}).rotate(0, 90, 0).move(5, 9, 3)")),
        "turn",
    ));
}

#[test]
fn a_block_is_not_turned() {
    for src in [
        "box(30, 30, 60)",
        "box(60, 40, 20) - cylinder(12, 60)",
        "hexagon(20).extrude(30)",
    ] {
        assert_eq!(way(&piece(src), "turn").verdict, "no", "{src}");
    }
}

#[test]
fn a_slender_shaft_bends_and_a_flat_on_it_is_milled() {
    let p = piece("cylinder(10, 20) + cylinder(4, 100).move(0, 0, 20)");
    let f = found(way(&p, "turn"), "slender");
    close(f.measured, 12.5, 0.2);
    let p = piece(&format!("{SHAFT} - box(20, 20, 12).move(15, 0, 38)"));
    let w = way(&p, "turn");
    let f = found(w, "milled");
    assert_eq!((f.level, f.count), ("cost", 1), "{}", list(w));
}

#[test]
fn off_axis_holes_in_a_flange_are_left_for_the_mill() {
    let p = piece(
        "cylinder(40, 12) + cylinder(20, 30) - cylinder(10, 60) - cylinder(4, 60).move(30, 0, -5).around(6)",
    );
    let f = found(way(&p, "turn"), "milled");
    assert_eq!(f.count, 6);
    assert_eq!(
        way(&p, "turn").findings.len(),
        1,
        "{}",
        list(way(&p, "turn"))
    );
}

#[test]
fn a_bore_wider_inside_is_an_undercut() {
    let p = piece("cylinder(20, 40) - cylinder(6, 60) - cylinder(12, 20).move(0, 0, 10)");
    assert_eq!(found(way(&p, "turn"), "undercut").level, "cost");
    clean(way(
        &piece("cylinder(20, 40) - cylinder(6, 60) - cylinder(12, 60).move(0, 0, 20)"),
        "turn",
    ));
}

#[test]
fn a_narrow_groove_is_found() {
    let groove = |w: f64| format!("cylinder(12, 40) - tube(20, 10, {w:?}).move(0, 0, 20)");
    close(
        found(way(&piece(&groove(0.8)), "turn"), "groove").measured,
        0.8,
        0.02,
    );
    clean(way(&piece(&groove(3.0)), "turn"));
}

// ---- Sheet ----

/// An L of sheet `t` thick, with an inside radius and a flange as long as said.
fn angle(t: f64, r: f64, flange: f64, wide: f64) -> String {
    // Inside corner at (t, t); sharp corners rounded with r inside, r + t out.
    format!(
        "let t = {t:?}; let r = {r:?}; let f = {flange:?};
         let l = polygon([[0, 0], [60, 0], [60, t], [t, t], [t, f], [0, f]]);
         if r > 0.0 {{
           l = l - (rect(r + t, r + t).move((r + t) / 2, (r + t) / 2) - circle(r + t).move(r + t, r + t))
                 + (rect(r, r).move(t + r / 2, t + r / 2) - circle(r).move(t + r, t + r));
         }}
         let body = l.extrude({wide:?}); body"
    )
}

#[test]
fn a_bent_angle_is_sheet_and_unfolds_to_the_right_length() {
    let src = angle(2.0, 3.0, 30.0, 40.0);
    let p = piece(&src);
    let w = way(&p, "sheet");
    clean(w);
    assert_eq!(p.best, Some("sheet"));
    // 55 + 25 flat, and a quarter turn at 3 + 0.4 x 2 mm.
    let long = 55.0 + 25.0 + std::f64::consts::FRAC_PI_2 * 3.8;
    let d = flat_pattern(&build_simple(&src).unwrap(), 0).unwrap();
    let (x, y) = extent(&d);
    let (a, b) = (x.max(y), x.min(y));
    assert!(
        (a - long).abs() < 0.1 && (b - 40.0).abs() < 0.05,
        "{a} by {b}, not {long} by 40"
    );
    assert_eq!(d.matches("0\nLINE\n8\nBEND").count(), 1);
}

/// How far the outline in a DXF reaches.
fn extent(d: &str) -> (f64, f64) {
    let l: Vec<&str> = d.lines().collect();
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for i in (0..l.len()).filter(|i| l[*i] == "VERTEX") {
        for k in 0..2 {
            let v: f64 = l[i + 4 + 2 * k].parse().unwrap();
            lo[k] = lo[k].min(v);
            hi[k] = hi[k].max(v);
        }
    }
    (hi[0] - lo[0], hi[1] - lo[1])
}

#[test]
fn bends_too_tight_and_flanges_too_short_are_found() {
    let p = piece(&angle(2.0, 0.0, 30.0, 40.0));
    assert_eq!(found(way(&p, "sheet"), "bend radius").level, "stop");
    let p = piece(&angle(3.0, 1.0, 30.0, 40.0));
    let f = found(way(&p, "sheet"), "bend radius");
    assert_eq!(f.level, "look");
    close(f.measured, 1.0, 0.1);
    let p = piece(&angle(3.0, 3.0, 10.0, 40.0));
    let f = found(way(&p, "sheet"), "flange");
    close(f.measured, 10.0, 0.2);
    close(f.limit, 12.0, 0.01);
}

#[test]
fn a_hole_too_near_the_bend_is_found() {
    let hole = |x: f64| {
        format!(
            "{} - cylinder(3, 20).rotate(-90, 0, 0).move({x:?}, -5, 20)",
            angle(2.0, 3.0, 30.0, 40.0).replace("; body", "")
        )
        .replace("let body = ", "")
    };
    let p = piece(&hole(10.0));
    let f = found(way(&p, "sheet"), "hole bend");
    // Its edge is at 7, and the bend starts at 5.
    close(f.measured, 2.0, 0.1);
    clean(way(&piece(&hole(30.0)), "sheet"));
    // Right through the bend it still unfolds, with a word on what bending
    // does to the hole.
    let m = build_simple(&hole(5.5)).unwrap();
    let p = check(&m).pieces.remove(0);
    let w = way(&p, "sheet");
    assert!(w.flat && w.verdict == "extra", "{}", list(w));
    // Across the hole where the bend ends, 0.5 off its middle.
    close(found(w, "cut bend").measured, 2.0 * 8.75f64.sqrt(), 0.1);
    // As much is cut away as in the solid: 28.3 mm2 where it is square to the
    // sheet, a little more where the sheet slopes.
    let whole = flat(&build_simple(&hole(200.0)).unwrap(), 0).unwrap();
    let gone = whole.area_mm2 - flat(&m, 0).unwrap().area_mm2;
    assert!((28.0..30.0).contains(&gone), "{gone}");
    // Further round, the drill also runs down into the upright flange. That
    // is no hole through the sheet, and is said apart.
    let p = piece(&hole(4.0));
    let w = way(&p, "sheet");
    assert!(w.flat, "{}", list(w));
    found(w, "cut bend");
    found(w, "thickness");
}

#[test]
fn a_flange_narrower_than_its_plate_needs_relief() {
    let bent = angle(2.0, 3.0, 30.0, 80.0);
    let cut = |more: &str| {
        format!(
            "{} - box(40, 60, 25).move(-15, 0, -1){more}",
            bent.replace("let body = ", "").replace("; body", "")
        )
    };
    // Half the flange is cut away flush with the end of the bend.
    let p = piece(&cut(""));
    found(way(&p, "sheet"), "relief");
    // With a slot beside it, it is free.
    let p = piece(&cut(" - box(24, 60, 26).move(-4, 0, -1)"));
    let w = way(&p, "sheet");
    assert!(
        !w.findings.iter().any(|f| f.kind == "relief"),
        "{}",
        list(w)
    );
}

#[test]
fn a_closed_tube_and_a_thick_corner_are_not_one_folded_sheet() {
    let p = piece("(rounded_rect(40, 30, 5) - rounded_rect(36, 26, 3)).extrude(50)");
    let w = way(&p, "sheet");
    assert_eq!(found(w, "unfold").title, "Can't be unfolded", "{}", list(w));
    // One leg 2 mm, the other 5.
    let p = piece("box(60, 40, 2) + box(5, 40, 40).move(-27.5, 0, 0)");
    assert_ne!(
        way(&p, "sheet").verdict,
        "suits",
        "{}",
        list(way(&p, "sheet"))
    );
}

#[test]
fn flanges_that_would_come_from_the_same_metal_overlap() {
    // An L-shaped floor, with a wall standing on each side of its notch. Laid
    // flat, both walls lie in the notch.
    let src = |second: &str| {
        format!(
            "let arc = (circle(5) - circle(3)) & rect(5, 5).move(2.5, -2.5);
             let wall = (arc.move(0, 5) + rect(2, 15).move(4, 12.5)).extrude(24).rotate(90, 0, 0);
             let floor = box(60, 60, 2).move(30, 30, 0) - box(30, 30, 9).move(45, 45, -3);
             floor + wall.move(30, 60, 0){second}"
        )
    };
    let p = piece(&src(" + wall.rotate(0, 0, 90).move(36, 30, 0)"));
    let f = found(way(&p, "sheet"), "unfold");
    assert_eq!(f.title, "Overlaps itself when unfolded");
    // 36 to 30 + 15 + a quarter turn at 3.8, both ways.
    let side = 15.0 + std::f64::consts::FRAC_PI_2 * 3.8 - 6.0;
    close(f.measured, side * side, 2.0);
    let p = piece(&src(""));
    let w = way(&p, "sheet");
    assert!(
        !w.findings.iter().any(|f| f.kind == "unfold"),
        "{}",
        list(w)
    );
}

// ---- Plate, and choosing ----

#[test]
fn a_flat_outline_is_cut_from_plate() {
    let p = piece(
        "(rounded_rect(80, 50, 6) - circle(4).move(20, 0) - circle(4).move(-20, 0)).extrude(5)",
    );
    clean(way(&p, "plate"));
    assert_eq!(p.best, Some("plate"));
    let p = piece("(rounded_rect(80, 50, 6) - circle(1.5).move(20, 0)).extrude(5)");
    close(found(way(&p, "plate"), "small hole").measured, 3.0, 0.1);
    assert_eq!(
        way(&piece(&pocket(40.0, 30.0, 12.0, 5.0)), "plate").verdict,
        "no"
    );
}

#[test]
fn bought_parts_are_left_out_and_loose_pieces_are_not_judged() {
    let m = build_simple("part(\"a\", box(20, 20, 10)); part(\"screw\", cylinder(3, 10).move(30, 0, 0)); not_printed(\"screw\");").unwrap();
    let r = check(&m);
    assert_eq!(
        (r.pieces.len(), r.skipped.as_slice()),
        (1, &["screw".to_string()][..])
    );
    assert!(told(&r, None).contains("Left out"));
    let p = piece("box(20, 20, 10) + box(20, 20, 10).move(50, 0, 0)");
    assert_eq!(way(&p, "mill").verdict, "unknown");
}

#[test]
fn every_word_a_person_reads_is_plain() {
    for src in [
        pocket(40.0, 30.0, 24.0, 0.0),
        angle(3.0, 1.0, 10.0, 40.0),
        SHAFT.into(),
    ] {
        let t = told(&check(&build_simple(&src).unwrap()), None);
        assert!(
            !t.contains('\u{2014}') && !t.contains("NaN") && !t.contains("inf "),
            "{t}"
        );
        assert!(t.contains("not judged"), "{t}");
    }
}

// ---- The examples ----

fn example(name: &str) -> tessel::making::Report {
    let src = std::fs::read_to_string(format!("examples/{name}.rhai")).unwrap();
    let r = check(&build_simple(&src).unwrap());
    assert!(!r.pieces.is_empty(), "{name}");
    // TELL=1 prints what the check says of each.
    if std::env::var("TELL").is_ok() {
        println!("=== {name} {:.1} s\n{}", r.seconds, told(&r, None));
    }
    for w in r.pieces.iter().flat_map(|p| &p.ways) {
        assert!(
            !w.why.is_empty() && !w.unknown.is_empty(),
            "{name} {}",
            w.process
        );
        for f in &w.findings {
            assert!(
                f.at.iter().all(|v| v.is_finite()) && !f.fix.is_empty(),
                "{name} {f:?}"
            );
        }
    }
    r
}

macro_rules! examples {
    ($($name:ident)*) => { mod examples { $(#[test] fn $name() { super::example(stringify!($name)); })* } };
}
examples!(aircraft_wing bearing_block car enclosure flanged_elbow gears heat_exchanger motor_bracket phone_stand propeller wing);

#[test]
fn a_sharp_corner_that_needs_a_tilted_setup_is_said_and_adds_none_in_silence() {
    let r = example("gears");
    let p = r.pieces.iter().find(|p| p.name == "pinion").unwrap();
    let w = way(p, "mill");
    assert_eq!(found(w, "corner at an angle").level, "cost", "{}", list(w));
    let setups = &w.facts.iter().find(|f| f.0 == "Setups").unwrap().1;
    assert!(!setups.contains("angle"), "{setups}");
}
