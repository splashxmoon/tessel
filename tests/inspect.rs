//! What the inspection says about models whose measures are known.
use tessel::inspect::{facts, look};
use tessel::script::build_simple;

fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() < by, "{a} is not {b}");
}

#[test]
fn mass_and_middle_are_those_of_the_shape() {
    let f = facts(&build_simple("box(20, 10, 40).move(100, 0, 5)").unwrap());
    let p = &f.parts[0];
    near(p.volume_mm3, 8000.0, 0.01);
    near(p.centre[0], 100.0, 1e-3);
    near(p.centre[2], 25.0, 1e-3);
    // m (b2 + c2) / 12 with m = 8 g
    near(p.inertia[0], 8.0 * (100.0 + 1600.0) / 12.0, 0.5);
    near(p.inertia[2], 8.0 * (100.0 + 400.0) / 12.0, 0.5);
}

#[test]
fn holes_and_shafts_are_found_with_their_sizes() {
    let src = "let p = box(60, 40, 8) + cylinder(6, 20).move(0, 0, 8);
        for x in [-20, 20] { p -= cylinder(1.7, 10).move(x, 10, -1); }
        p -= cylinder(4, 20).rotate(0, 90, 0).move(20, -10, 4);
        p";
    let f = facts(&build_simple(src).unwrap());
    let r = &f.parts[0].rounds;
    let small: Vec<_> = r
        .iter()
        .filter(|r| r.hole && (r.diameter - 3.4).abs() < 0.02)
        .collect();
    assert_eq!(small.len(), 2, "{r:?}");
    near(small[0].to[2] - small[0].from[2], 8.0, 0.01);
    let post = r.iter().find(|r| !r.hole).expect("the post");
    near(post.diameter, 12.0, 0.03);
    near(post.to[2] - post.from[2], 20.0, 0.01);
    let words = f.tell(1.24);
    assert!(words.contains("2 × hole Ø3.4 along z, 8 long"), "{words}");
}

#[test]
fn an_arc_or_a_rounded_corner_is_no_hole() {
    let f = facts(&build_simple("rounded_box(40, 30, 5, 6)").unwrap());
    assert!(f.parts[0].rounds.is_empty(), "{:?}", f.parts[0].rounds);
}

#[test]
fn clashes_gaps_and_loose_pieces_are_told() {
    let src = r#"part("base", box(20, 20, 10));
        part("pin", cylinder(3, 20).move(0, 0, 8));
        part("lid", box(20, 20, 2).move(0, 0, 30.3) + box(2, 2, 2).move(0, 0, 40));
        part("cap", box(20, 20, 2).move(0, 0, 32.5));"#;
    let f = facts(&build_simple(src).unwrap());
    assert_eq!(f.clashes.len(), 1);
    assert_eq!((f.clashes[0].a, f.clashes[0].b), (0, 1));
    near(f.clashes[0].volume_mm3, 56.5, 0.6);
    let gap = |a, b| f.gaps.iter().find(|g| (g.0, g.1) == (a, b)).unwrap().2;
    near(gap(2, 3), 0.2, 1e-3);
    assert_eq!(f.parts[2].loose.len(), 2);
    assert!(f.tell(1.0).contains("FALLS APART"));
    // A closed pocket inside is no loose piece.
    let hollow = facts(&build_simple("box(20, 20, 20).shell(2)").unwrap());
    assert!(hollow.parts[0].loose.is_empty());
}

#[test]
fn a_line_measures_walls_and_an_unknown_part_is_named() {
    let m = build_simple(r#"part("tube", tube(10, 8, 20));"#).unwrap();
    let (_, said) = look(
        &m,
        r#"{"measure": [{"through": [0, 0, 5], "along": [1, 0, 0]}]}"#,
    )
    .unwrap();
    assert!(
        said.contains("2 of tube, then 16 open, then 2 of tube"),
        "{said}"
    );
    let ask = r#"{"views": [{"cut": {"axis": "y"}}, {"from": "iso", "at": [0, 0, 0], "size": 5}]}"#;
    let (sheet, said) = look(&m, ask).unwrap();
    let sheet = sheet.unwrap();
    assert_eq!((sheet.w, sheet.h), (1280, 640));
    assert!(said.contains("cut open at y = 0"), "{said}");
    let e = look(&m, r#"{"measure": [{"between": ["tube", "lid"]}]}"#)
        .err()
        .unwrap();
    assert!(e.contains("no part \"lid\"") && e.contains("tube"), "{e}");
    assert!(look(&m, r#"{"veiws": []}"#).is_err());
}

#[test]
fn a_bore_that_opens_into_another_is_found() {
    let m = build_simple(
        "box(60, 40, 40) - cylinder(6, 80).rotate(0, 90, 0).move(-40, 0, 20) - cylinder(4, 30).move(0, 0, 20)",
    )
    .unwrap();
    let f = facts(&m);
    let r = &f.parts[0].rounds;
    assert_eq!(r.len(), 2, "{r:?}");
    assert!(r.iter().all(|r| r.hole));
    near(r[1].diameter, 8.0, 0.02);
    near(r[1].to[2], 40.0, 1e-3);
}
