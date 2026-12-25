//! Sheet metal: sizes worked out by hand or printed by others, and the same
//! part reached two ways.
use std::f64::consts::PI;
use tessel::making::{as_sheet, check, flat, flat_pattern};
use tessel::script::{Model, build_simple};
use tessel::sheet::bend::Rule;
use tessel::sheet::{Kept, Sheet, flat::Flat};

fn build(src: &str) -> Model {
    build_simple(src).unwrap_or_else(|e| panic!("{src}\n{e}"))
}
fn fails(src: &str) -> String {
    match build_simple(src) {
        Ok(_) => panic!("this should not build:\n{src}"),
        Err(e) => e.to_string(),
    }
}
fn sheet(m: &Model) -> Sheet {
    match m.extra.work.of(0) {
        Some(Kept::Sheet(s)) => (**s).clone(),
        _ => panic!("not kept as sheet metal"),
    }
}
fn pattern(src: &str) -> Flat {
    flat(&build(src), 0).unwrap()
}
fn wide(f: &Flat) -> [f64; 2] {
    [f.hi[0] - f.lo[0], f.hi[1] - f.lo[1]]
}
#[track_caller]
fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}
fn size(m: &Model) -> [f64; 3] {
    let b = m.solid.bounding_box();
    [b.max.x - b.min.x, b.max.y - b.min.y, b.max.z - b.min.z]
}
/// One skin with nothing loose: the solid is a single whole piece.
#[track_caller]
fn whole(m: &Model) {
    assert_eq!(m.solid.decompose().len(), 1, "one piece");
    assert!(m.solid.volume() > 0.0);
}

const TRAY: &str = r#"
let s = sheet_metal(rect(100, 60), 2);
s = s.flange([50, 0, 0], 20);
s = s.flange([-50, 0, 0], 20);
"#;

#[test]
fn a_u_channel_comes_out_at_the_length_sendcutsend_prints() {
    // Their worked example, in inches: 4 + 10 + 4 with K 0.38, radius 0.063,
    // 0.119 sheet is 17.612 long flat.
    let f = pattern(
        r#"let i = 25.4;
let s = sheet_metal(rect(10 * i, 3 * i), 0.119 * i, #{radius: 0.063 * i, k: 0.38});
s = s.flange([5 * i, 0, 0], 4 * i);
s.flange([-5 * i, 0, 0], 4 * i)"#,
    );
    near(wide(&f)[0] / 25.4, 17.612, 0.0012);
    near(wide(&f)[1] / 25.4, 3.0, 1e-6);
    near(f.lines[0].deduction / 25.4, 0.194, 6e-4);
}

#[test]
fn a_flange_stands_where_it_was_asked_for_and_holds_the_right_metal() {
    let m = build(&format!("{TRAY} s"));
    whole(&m);
    let s = size(&m);
    near(s[0], 100.0, 1e-6);
    near(s[1], 60.0, 1e-6);
    near(s[2], 20.0, 1e-6);
    // Two walls and a floor, the bends a quarter ring each. Facets lie inside
    // the true circle outside and in, so a little is allowed.
    let ring = PI / 4.0 * (16.0 - 4.0);
    let want = 60.0 * (2.0 * 92.0 + 2.0 * 2.0 * 16.0 + 2.0 * ring);
    near(m.solid.volume(), want, want * 2e-3);

    let out = size(&build(
        "sheet_metal(rect(100, 60), 2).flange([50, 0, 0], 20, #{at: \"outside\"})",
    ));
    near(out[0], 102.0, 1e-6);
    let out = size(&build(
        "sheet_metal(rect(100, 60), 2).flange([50, 0, 0], 20, #{at: \"bend\"})",
    ));
    near(out[0], 104.0, 1e-6);
    // Down is the other way, measured the same.
    let m = build("sheet_metal(rect(100, 60), 2).flange([50, 0, 0], 20, -90)");
    let b = m.solid.bounding_box();
    near(b.min.z, -18.0, 1e-6);
    near(b.max.z, 2.0, 1e-6);
}

#[test]
fn four_flanges_make_a_box_whose_corners_close_and_unfold() {
    for corner in ["closed", "overlap", "open"] {
        let m = build(&format!(
            r#"let s = sheet_metal(rect(80, 50), 1.5, #{{corner: "{corner}"}});
for p in [[40, 0, 0], [0, 25, 0], [-40, 0, 0], [0, -25, 0]] {{ s = s.flange(p, 20); }}
s"#
        ));
        whole(&m);
        let s = sheet(&m);
        assert!(
            s.clashes().unwrap().is_empty(),
            "{corner}: {:?}",
            s.clashes()
        );
        let f = s.flat();
        assert_eq!(f.overlap_mm2, 0.0, "{corner}");
        assert_eq!(f.lines.len(), 4);
        // Outside sizes: 80 + 2 x 20 less two deductions.
        let bd = f.lines[0].deduction;
        near(wide(&f)[0], 120.0 - 2.0 * bd, 1e-3);
        near(wide(&f)[1], 90.0 - 2.0 * bd, 1e-3);
        let d = size(&m);
        near(d[0], 80.0, 1e-6);
        near(d[1], 50.0, 1e-6);
        near(d[2], 20.0, 1e-6);
    }
    let gap = |c: &str| {
        build(&format!(
            r#"let s = sheet_metal(rect(80, 50), 1.5, #{{corner: "{c}"}});
s.flange([40, 0, 0], 20).flange([0, 25, 0], 20)"#
        ))
        .solid
        .volume()
    };
    assert!(gap("overlap") > gap("closed") && gap("closed") > gap("open"));
}

#[test]
fn a_hole_across_a_bend_is_a_plain_hole_in_the_flat() {
    let m = build(&format!("{TRAY} s - box(12, 10, 14).move(50, 0, -5)"));
    let s = sheet(&m);
    let f = s.flat();
    assert_eq!(f.rings.len(), 2, "one outline and one hole");
    // The bend line is broken by it.
    assert_eq!(f.lines[0].at.len(), 2);
    near(m.solid.volume(), s.solid(1.0).unwrap().volume(), 12.0);
    // The shop check now lays it flat too, and says what bending does to it.
    let r = check(&m);
    let w = r.pieces[0]
        .ways
        .iter()
        .find(|w| w.process == "sheet")
        .unwrap();
    assert!(w.flat, "{w:?}");
    assert!(w.findings.iter().any(|f| f.kind == "cut bend"), "{w:?}");
}

#[test]
fn a_drawn_part_with_a_hole_across_its_bend_unfolds_like_the_designed_one() {
    let cut = "- cylinder(5, 60).rotate(0, 45, 0).move(30, 5, -10)";
    let made = format!("let s = sheet_metal(rect(100, 60), 2).flange([50, 0, 0], 40); s {cut}");
    let a = pattern(&made);
    // The same solid, but nothing left that knows it was a sheet.
    let mut m = build(&made);
    m.extra.work.0.clear();
    let b = flat(&m, 0).unwrap();
    near(a.area_mm2, b.area_mm2, 0.004 * a.area_mm2);
    let (mut x, mut y) = (wide(&a), wide(&b));
    x.sort_by(f64::total_cmp);
    y.sort_by(f64::total_cmp);
    near(x[0], y[0], 0.02);
    near(x[1], y[1], 0.02);
    assert_eq!(a.rings.len(), b.rings.len());
}

#[test]
fn the_flat_and_the_folded_part_weigh_the_same() {
    // With K at the middle of the sheet a bend keeps its volume exactly.
    let m = build(
        r#"let s = sheet_metal(rect(100, 60), 2, #{k: 0.5, radius: 3});
s = s.flange([50, 0, 0], 25).flange([-50, 0, 0], 25, 120);
s.hem([0, 30, 0], 8, "open")"#,
    );
    let s = sheet(&m);
    let (a, b) = (s.solid(0.0).unwrap(), s.solid(1.0).unwrap());
    near(a.volume(), b.volume(), 0.002 * a.volume());
    let half = s.solid(0.5).unwrap();
    near(a.volume(), half.volume(), 0.002 * a.volume());
    let z = |m: &manifold_rust::manifold::Manifold| {
        let b = m.bounding_box();
        b.max.z - b.min.z
    };
    near(z(&a), 2.0, 1e-6);
    assert!(z(&half) > 2.0);
    near(s.flat().area_mm2 * 2.0, a.volume(), 0.5);
}

#[test]
fn hems_folds_and_jogs() {
    for (kind, high) in [
        ("closed", 2.1),
        ("open", 3.0),
        ("teardrop", 4.0),
        ("rolled", 4.0),
    ] {
        let m = build(&format!(
            r#"sheet_metal(rect(60, 40), 1).hem([30, 0, 0], 8, "{kind}")"#
        ));
        whole(&m);
        near(size(&m)[2], high, 0.02);
        near(size(&m)[0], 60.0, 0.02);
        assert!(sheet(&m).clashes().unwrap().is_empty(), "{kind}");
        // The shop check reads them back, but for the one that ends in a curl.
        let r = check(&m);
        let w = &r.pieces[0].ways[2];
        assert!(
            w.verdict == if kind == "rolled" { "unknown" } else { "suits" },
            "{kind}: {w:?}"
        );
    }
    // A fold leaves the flat outline as it was.
    let m = build("sheet_metal(rect(80, 40), 2).fold([10, -20, 2], [10, 20, 2], 90)");
    whole(&m);
    let f = sheet(&m).flat();
    near(wide(&f)[0], 80.0, 1e-3);
    near(f.lines[0].at[0][0][0], 10.0, 1e-3);
    // A jog lifts one side by just what was asked, and keeps it level.
    let m = build("sheet_metal(rect(80, 40), 2).jog([10, -20, 2], [10, 20, 2], 6)");
    whole(&m);
    near(size(&m)[2], 8.0, 2e-3);
    let m = build("sheet_metal(rect(80, 40), 2).jog([10, -20, 2], [10, 20, 2], -6, #{angle: 45})");
    near(size(&m)[2], 8.0, 2e-3);
    // A low step is not square: 6 - 6 cos a = 3 at 60 degrees.
    let m = build("sheet_metal(rect(80, 40), 2).jog([10, -20, 2], [10, 20, 2], 3)");
    near(size(&m)[2], 5.0, 2e-3);
    near(sheet(&m).flat().lines[0].angle, 60.0, 1e-3);
    assert!(
        fails("sheet_metal(rect(80, 40), 2).jog([10, -20, 2], [10, 20, 2], 1, #{angle: 90})")
            .contains("less than its two bends")
    );
}

#[test]
fn a_flange_shorter_than_its_edge_gets_a_relief() {
    let vol = |r: &str| {
        let m = build(&format!(
            r#"sheet_metal(rect(80, 60), 2, #{{relief: "{r}"}}).flange([40, 0, 0], 20, #{{width: 30}})"#
        ));
        whole(&m);
        let r = check(&m);
        let w = r.pieces[0]
            .ways
            .iter()
            .find(|w| w.process == "sheet")
            .unwrap()
            .clone();
        (
            m.solid.volume(),
            w.findings.iter().any(|f| f.kind == "relief"),
        )
    };
    let (square, a) = vol("square");
    let (round, b) = vol("round");
    let (tear, c) = vol("tear");
    assert!(tear > square && tear > round);
    assert_eq!((a, b, c), (false, false, true));
}

#[test]
fn tabs_fit_the_slots_cut_for_them() {
    let m = build(
        r#"let wall = sheet_metal(rect(60, 40), 2).tabs([30, 0, 0], 2, 8, 2.5);
let wall = wall.rotate(0, -90, 0).move(0, 0, -30);
let floor = sheet_metal(rect(100, 80), 2).slots_for(wall, 0.15);
part("wall", wall); part("floor", floor);"#,
    );
    assert_eq!(m.extra.work.0.len(), 2);
    let (a, b) = (&m.solids[0], &m.solids[1]);
    assert!(a.intersection(b).volume() < 1e-6, "the tabs touch nothing");
    let f = flat(&m, 1).unwrap();
    assert_eq!(f.rings.len(), 3, "two slots");
    near(f.area_mm2, 8000.0 - 2.0 * 8.3 * 2.3, 0.1);
    assert!(
        fails("sheet_metal(rect(9, 9), 1).slots_for(box(5, 5, 5).move(50, 0, 0))")
            .contains("no slot")
    );
}

#[test]
fn moving_and_mirroring_keep_it_a_sheet_and_adding_metal_ends_it() {
    let m = build(&format!("{TRAY} s.rotate(20, 30, 40).move(5, 6, 7)"));
    let a = pattern(&format!("{TRAY} s"));
    near(sheet(&m).flat().area_mm2, a.area_mm2, 1e-6);
    let d = sheet(&m).solid(1.0).unwrap().difference(&m.solid).volume();
    near(d, 0.0, 1e-3);
    // Seen in a mirror, what goes up still goes up.
    let one =
        "sheet_metal(rect(100, 60), 2).flange([50, 0, 0], 20) - cylinder(4, 9).move(20, 10, -2)";
    let f = pattern(&format!("({one}).mirror_x()"));
    let g = pattern(one);
    near(f.lo[0], -g.hi[0], 1e-6);
    assert!(f.lines[0].up && g.lines[0].up);
    let e = fails(&format!("{TRAY} (s + box(5, 5, 5)).flange([0, 30, 0], 10)"));
    assert!(e.contains("ordinary solid"), "{e}");
}

#[test]
fn an_ordinary_solid_becomes_sheet_metal() {
    // A sharp shelled box: four corners are cut open, all bends get a radius.
    let m = build(r#"as_sheet(box(80, 50, 20) - box(76, 46, 20).move(0, 0, 2))"#);
    whole(&m);
    let s = sheet(&m);
    assert_eq!((s.panels.len(), s.bends.len()), (5, 4));
    assert!(m.log.iter().any(|n| n.contains("4 corners")), "{:?}", m.log);
    let d = size(&m);
    near(d[0], 80.0, 0.01);
    near(d[1], 50.0, 0.01);
    near(d[2], 20.0, 0.01);
    assert!(s.clashes().unwrap().is_empty());
    assert_eq!(s.flat().overlap_mm2, 0.0);

    // Right the way round: a designed part, stripped, is the same again.
    let src = r#"let s = sheet_metal(rect(80, 50), 1.5, #{k: 0.4});
s = s.flange([40, 0, 0], 20).flange([-40, 0, 0], 15, 60);
s - cylinder(4, 20).move(10, 5, -5)"#;
    let was = build(src);
    let mut like = Sheet::new(sheet(&was).panels[0].region.clone(), 1.0, f64::NAN).unwrap();
    like.gap = f64::NAN;
    like.rule = Rule::K(0.4);
    let (now, _) = as_sheet(&was.solid, &like).unwrap();
    near(now.flat().area_mm2, sheet(&was).flat().area_mm2, 2.0);
    let off = now.solid(1.0).unwrap().difference(&was.solid).volume();
    assert!(off < 2e-3 * was.solid.volume(), "{off}");

    assert!(fails("as_sheet(box(20, 20, 20))").contains("one thickness"));
}

#[test]
fn the_dxf_has_true_circles_and_every_bend() {
    let m = build(&format!("{TRAY} s - cylinder(4, 9).move(0, 10, -2)"));
    let d = flat_pattern(&m, 0).unwrap();
    assert_eq!(d.matches("\nCIRCLE\n").count(), 1, "{d}");
    assert!(d.contains("40\n4.0"), "{d}");
    assert_eq!(d.matches("\nLINE\n8\nBEND_UP").count(), 2);
    assert_eq!(d.matches("BEND_DOWN").count(), 1, "only the layer");
    // Direction, angle and radius stand beside each line.
    assert_eq!(d.matches("UP 90%%d R").count(), 2, "{d}");
}

#[test]
fn a_bend_table_is_used_and_never_guessed_past() {
    let f = |rows: &str, a: f64| {
        format!(
            "sheet_metal(rect(100, 60), 2, #{{radius: 2, deductions: {rows}}}).flange([50, 0, 0], 20, {a:?})"
        )
    };
    let flat = pattern(&f("[[2, 90, 3.6]]", 90.0));
    near(wide(&flat)[0], 120.0 - 3.6, 1e-3);
    near(flat.lines[0].deduction, 3.6, 1e-9);
    assert!(fails(&f("[[2, 90, 3.6]]", 45.0)).contains("stops short"));
    assert!(fails(&f("[[3, 90, 3.6]]", 90.0)).contains("no row"));
    assert!(fails(&f("[[2, 90, 30]]", 90.0)).contains("no bend can have"));
}

#[test]
fn mistakes_are_told_plainly() {
    for (src, say) in [
        (
            "sheet_metal(circle(20), 1).flange([20, 0, 0], 10)",
            "curved",
        ),
        (
            "sheet_metal(rect(40, 40), 1).flange([0, 0, 0], 10)",
            "no free edge",
        ),
        (
            "sheet_metal(rect(40, 40), 2).flange([20, 0, 0], 3)",
            "all bend",
        ),
        ("sheet_metal(rect(40, 40), 0)", "thickness"),
        ("sheet_metal(rect(40, 40), 1, #{colour: 1})", "no setting"),
        ("sheet_metal(rect(40, 40), 1, #{k: 0.7})", "K factor"),
        (
            "sheet_metal(rect(40, 40), 1, #{k: 0.4, rule: \"DIN 6935\"})",
            "one way",
        ),
        ("box(9, 9, 9).flange([4, 0, 0], 10)", "sheet_metal()"),
        (
            "sheet_metal(rect(40, 40), 1).hem([20, 0, 0], 5, \"shut\")",
            "\"closed\"",
        ),
    ] {
        let e = fails(src);
        assert!(e.contains(say), "{src}: {e}");
        assert!(!e.contains('\u{2014}'), "{e}");
    }
}

#[test]
fn the_example_in_the_guide_builds_and_unfolds() {
    let text = tessel::script::LANGUAGE;
    let text = &text[text.find("SHEET EXAMPLE").unwrap()..];
    let src = &text[text.find('\n').unwrap()..text.find("\nFRAMES").unwrap()];
    let m = build(src);
    let s = sheet(&m);
    let f = s.flat();
    assert_eq!((f.lines.len(), f.rings.len()), (3, 2));
    assert!(s.clashes().unwrap().is_empty());
    let r = check(&m);
    assert_eq!(r.pieces[0].best, Some("sheet"));
    let w = &r.pieces[0].ways[2];
    assert!(w.flat && w.verdict == "extra" && w.basis.is_some(), "{w:?}");
}
