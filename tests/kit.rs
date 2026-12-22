//! The engineering kit: hardware, threads, wings, paths and checks, held
//! against published sizes and hand calculations.
use tessel::script::{Model, build_simple};

fn build(s: &str) -> Model {
    build_simple(s).unwrap_or_else(|e| panic!("{e}\n{s}"))
}
fn volume(s: &str) -> f64 {
    build(s).solid.volume()
}
fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b} within {by}");
}
fn bounds(s: &str) -> ([f32; 3], [f32; 3]) {
    build(s).mesh.bounds()
}
/// A number the script works out, read back from its message.
fn said(s: &str) -> f64 {
    let m = build(&format!("{s}; box(1, 1, 1)"));
    m.log[0].parse().unwrap_or_else(|_| panic!("{:?}", m.log))
}
fn fails(s: &str, with: &str) {
    let e = build_simple(s)
        .err()
        .unwrap_or_else(|| panic!("built: {s}"));
    assert!(e.contains(with), "{e}");
}
const PI: f64 = std::f64::consts::PI;

#[test]
fn hardware_has_its_standard_sizes() {
    let m4 = |k: &str| said(&format!("print(metric(\"M4\").{k})"));
    assert_eq!(
        ["clear", "tap", "head_d", "nut", "sunk_d"].map(m4),
        [4.5, 3.3, 7.0, 7.0, 8.96]
    );
    let (lo, hi) = bounds("bearing(\"608ZZ\")");
    near(f64::from(hi[0] - lo[0]), 22.0, 0.05);
    near(f64::from(hi[2] - lo[2]), 7.0, 1e-3);
    let (lo, hi) = bounds("screw(\"M5\", 20)");
    near(f64::from(lo[2]), -20.0, 1e-3);
    near(f64::from(hi[2]), 5.0, 1e-3);
    fails("screw(\"M7\", 20)", "M2, M2.5");
    fails("bearing(\"6089\")", "608");
    // Each goes into the room made for it, and a nut cannot turn in its trap.
    let inside = |part: &str, cut: &str| {
        volume(&format!(
            "(box(40, 40, 30).move(0, 0, -30) & ({part} - {cut})) + box(1, 1, 1).move(50, 0, 0)"
        )) - 1.0
    };
    near(
        inside("nut(\"M4\").move(0, 0, -3.3)", "nut_trap(\"M4\")"),
        0.0,
        1e-3,
    );
    near(
        inside("bearing(\"608\").move(0, 0, -7)", "bearing_seat(\"608\")"),
        0.0,
        1e-3,
    );
    near(
        inside(
            "screw(\"M4\", 12).move(0, 0, -4.4)",
            "screw_cut(\"M4\", \"cap\", 20)",
        ),
        0.0,
        1e-3,
    );
    near(
        inside(
            "screw(\"M4\", 12, \"countersunk\")",
            "screw_cut(\"M4\", \"countersunk\", 20)",
        ),
        0.0,
        1e-3,
    );
    assert!(
        inside(
            "nut(\"M4\").rotate(0, 0, 30).move(0, 0, -3.3)",
            "nut_trap(\"M4\")"
        ) > 1.0
    );
}

#[test]
fn screw_holes_go_where_they_are_put() {
    let plate = 40.0 * 40.0 * 10.0;
    let took = |s: &str| plate - volume(&format!("box(40, 40, 10).screw_hole({s})"));
    near(
        took("[5, 5, 10], [0, 0, 1], \"M5\", \"clear\""),
        PI * 2.75 * 2.75 * 10.0,
        2.0,
    );
    // From the front, through 40 mm.
    near(
        took("[0, -20, 5], [0, -1, 0], \"M3\", \"clear\""),
        PI * 1.7 * 1.7 * 40.0,
        6.0,
    );
    // An insert's hole is its length and 1 mm, unless told otherwise.
    near(
        took("[0, 0, 10], [0, 0, 1], \"M3\", \"insert\""),
        PI * 4.0 * 6.7,
        1.0,
    );
    near(
        took("[0, 0, 10], [0, 0, 1], \"M3\", \"tap\", 6"),
        PI * 1.3 * 1.3 * 6.0,
        0.5,
    );
    fails(
        "box(40, 40, 10).screw_hole([0, 0, 10], [0, 0, 1], \"M8\", \"tap\")",
        "insert",
    );
    fails(
        "box(40, 40, 10).screw_hole([0, 0, 10], [0, 0, 1], \"M8\", \"insert\")",
        "give the depth",
    );
    fails(
        "box(40, 40, 10).screw_hole([0, 0, 90], [0, 0, 1], \"M3\", \"clear\")",
        "there is no face at [0, 0, 90]",
    );
}

#[test]
fn a_thread_is_right_handed_and_fits_its_nut() {
    let (lo, hi) = bounds("metric_thread(\"M8\", 12)");
    near(f64::from(hi[0] - lo[0]), 8.0, 0.08);
    // Between a rod at the root and one at the crest: near the pitch cylinder.
    near(
        volume("metric_thread(\"M8\", 12)"),
        PI * 3.59 * 3.59 * 12.0,
        25.0,
    );
    let nut = "let n = cylinder(8, 10) - thread_cut(\"M8\", 12).move(0, 0, -1);";
    let clash = |turned: f64, up: f64| {
        said(&format!(
            "{nut} print(clash(n, metric_thread(\"M8\", 30).move(0, 0, -11).rotate(0, 0, {turned}).move(0, 0, {up})))"
        ))
    };
    near(clash(0.0, 0.0), 0.0, 0.01);
    // Turned clockwise seen from above by a quarter, a right-handed screw goes down a quarter pitch.
    near(clash(-90.0, -1.25 / 4.0), 0.0, 0.01);
    assert!(clash(-90.0, 1.25 / 4.0) > 5.0);
}

#[test]
fn paths_have_true_arcs() {
    // A half disc, a quarter turn, and an arc through three points.
    near(
        volume("path([-10, 0]).line([10, 0]).arc([-10, 0], 10).close().extrude(1)"),
        PI * 50.0,
        0.5,
    );
    near(
        volume("path([0, 0]).line([10, 0]).arc([0, 10], 10).close().extrude(1)"),
        PI * 25.0,
        0.2,
    );
    near(
        volume("path([-10, 0]).arc([0, 10], [10, 0]).close().extrude(1)"),
        PI * 50.0,
        0.5,
    );
    near(
        volume("path([0, 0]).line([10, 0]).arc([0, 10], -10).close().extrude(1)"),
        100.0 - PI * 25.0,
        0.2,
    );
    near(
        volume("path([0, 0]).line([20, 0]).line([20, 20]).thicken(2).extrude(1)"),
        79.0 + PI * 1.25,
        1.0,
    );
    near(volume("slot(20, 6).extrude(1)"), 14.0 * 6.0 + PI * 9.0, 0.4);
    fails("path([0, 0]).arc([10, 0], 4)", "at least 5");
    near(
        said("print(hull([circle(5), circle(5).move(20, 0)]).width)"),
        30.0,
        1e-6,
    );
}

#[test]
fn a_bent_pipe_keeps_its_section() {
    // Legs of 40 less the bend, and a quarter of the bend's own ring.
    let along = 2.0 * 30.0 + PI * 5.0;
    near(
        volume("circle(4).sweep([[0, 0, 0], [40, 0, 0], [40, 40, 0]], 10)"),
        PI * 16.0 * along,
        40.0,
    );
    fails(
        "circle(4).sweep([[0, 0, 0], [40, 0, 0], [40, 40, 0]], 3)",
        "tighter than the sketch",
    );
    fails(
        "circle(4).sweep([[0, 0, 0], [8, 0, 0], [8, 40, 0]], 10)",
        "does not fit",
    );
    // A path that comes home makes one closed ring.
    let ring = build("circle(3).sweep([[20,0,0],[0,20,0],[-20,0,0],[0,-20,0],[20,0,0]])");
    assert_eq!(ring.solid.genus(), 1);
    let (lo, hi) = ring.mesh.bounds();
    near(f64::from(hi[0] + lo[0]), 0.0, 0.01);
}

#[test]
fn a_twisted_loft_keeps_nose_and_tail() {
    let m = build(
        "loft([naca(\"2412\",100).move(-25,0), naca(\"2412\",100).move(-25,0).rotate(5)],[0,120]) & box(400, 400, 1).move(0, 0, 60)",
    );
    let (lo, hi) = m.mesh.bounds();
    near(f64::from(lo[0]), -25.0, 0.3);
    near(f64::from(hi[0]), 75.0, 0.3);
    // A square to a circle, and a square turned: both keep their corners.
    let (lo, hi) = bounds("loft([rect(20, 20), circle(10)], [0, 10])");
    near(f64::from(hi[0] - lo[0]), 20.0, 1e-3);
    near(
        volume("loft([rect(20, 20), rect(20, 20).rotate(10)], [0, 10])"),
        3980.0,
        21.0,
    );
}

#[test]
fn wings_are_the_size_they_should_be() {
    let w = "[[0, 100, 0, 0, 0, \"2412\"], [300, 50, 40, 10, -2, \"0010\"]]";
    let size = |k: &str| said(&format!("print(wing_size({w}).{k})"));
    near(size("area"), 22500.0, 1e-6);
    // MAC = 2/3 c (1 + t + t²)/(1 + t), at (b/6)(1 + 2t)/(1 + t) of the full span b.
    near(size("mac"), 77.7778, 1e-3);
    near(size("mac_y"), 133.3333, 1e-3);
    near(size("mac_x"), 40.0 * 133.3333 / 300.0, 1e-3);
    let (lo, hi) = bounds(&format!("wing({w})"));
    near(f64::from(lo[0]), 0.0, 0.2);
    near(f64::from(hi[0]), 100.0, 0.2);
    near(f64::from(hi[1] - lo[1]), 300.0, 1e-3);
    // Twist above zero lifts the nose.
    let up = "wing([[0, 100, 0, 0, 10, \"0012\"], [10, 100, 0, 0, 10, \"0012\"]])";
    let front = |z: f64| volume(&format!("{up} & box(20, 100, 100).move(10, 0, {z})"));
    assert!(front(0.0) > 2.0 * front(-100.0));
    // 23012: thickest 12 %, most camber 1.84 % at 15 % of the chord.
    let (lo, hi) = bounds("naca(\"23012\", 100).extrude(1)");
    near(f64::from(hi[1] - lo[1]), 12.0, 0.15);
    near(f64::from(hi[1]), 7.6, 0.1);
    // Points in the usual order, from the tail over the top.
    let own = "[[1,0],[0.7,0.05],[0.4,0.08],[0.2,0.07],[0.05,0.04],[0,0],[0.05,-0.02],[0.2,-0.03],[0.4,-0.03],[0.7,-0.01],[1,0]]";
    let (lo, hi) = bounds(&format!("naca({own}, 200).extrude(1)"));
    near(f64::from(hi[0] - lo[0]), 200.0, 1e-3);
    near(f64::from(hi[1]), 16.0, 0.2);
}

#[test]
fn a_propeller_hangs_together() {
    let p = build("propeller([[5, 12, 40], [30, 18, 22], [60, 8, 12]], 3, 8, 10, \"4412\")");
    assert_eq!(p.solid.decompose().len(), 1);
    let (_, hi) = p.mesh.bounds();
    near(f64::from(hi[0]), 60.0, 0.2);
    fails(
        "propeller([[9, 12, 40], [30, 18, 22]], 3, 8, 10, \"4412\")",
        "inside the hub",
    );
    near(volume("nose(\"cone\", 30, 10)"), PI * 1000.0, 12.0);
    near(
        volume("nose(\"von karman\", 30, 10)"),
        PI * 100.0 * 15.0,
        15.0,
    );
    let (lo, hi) =
        bounds("box(200, 100, 20).move(0, 0, -20) & naca_duct(100, 30, 10).move(-50, 0, 0)");
    near(f64::from(hi[1] - lo[1]), 30.0, 1e-3);
    near(f64::from(lo[2]), -10.0, 1e-3);
}

#[test]
fn edges_can_be_named() {
    let b = 20.0 * 20.0 * 20.0;
    let cut = 0.5 * 20.0;
    near(
        volume("box(20, 20, 20).bevel_edges(\"vertical\", 1)"),
        b - 4.0 * cut,
        0.5,
    );
    near(
        volume("box(20, 20, 20).bevel_edges(\"top\", 1)"),
        b - 4.0 * cut + 4.0 / 3.0,
        0.7,
    );
    near(
        volume("box(20, 20, 20).bevel_edges(\"bottom\", 1)"),
        b - 4.0 * cut + 4.0 / 3.0,
        0.7,
    );
    fails("sphere(5).round_edges(\"top\", 1)", "no top edges");
}

#[test]
fn placing_and_lettering() {
    let (lo, hi) = bounds("cylinder(2, 10).at([20, 0, 0], [1, 0, 0])");
    near(f64::from(lo[0]), 20.0, 1e-3);
    near(f64::from(hi[0]), 30.0, 1e-3);
    let (lo, hi) = bounds("box(2, 2, 2).grid(3, 2, 10, 20)");
    assert_eq!([hi[0] - lo[0], hi[1] - lo[1]], [22.0, 22.0]);
    assert_eq!([hi[0] + lo[0], hi[1] + lo[1]], [0.0, 0.0]);
    let plain = 60.0 * 20.0 * 10.0;
    assert!(
        volume("box(60, 20, 10).engrave(\"AB\", [0, -10, 5], [0, -1, 0], 6, 0.6)") < plain - 5.0
    );
    assert!(
        volume("box(60, 20, 10).engrave(\"AB\", [0, -10, 5], [0, -1, 0], 6, -0.6)") > plain + 5.0
    );
    assert_eq!(
        volume("honeycomb(60, 40, 6, 1.5).extrude(1) - box(60, 40, 1) + box(1, 1, 1)"),
        1.0
    );
}

#[test]
fn a_script_can_check_itself() {
    build("let a = box(10, 10, 10); check(clash(a, a.move(10.2, 0, 0)) < 0.01, \"apart\"); a");
    near(
        said("print(gap(box(10, 10, 10), box(10, 10, 10).move(10.2, 0, 0)))"),
        0.2,
        1e-3,
    );
    fails(
        "check(1 > 2, \"the lid hits the base\"); box(1, 1, 1)",
        "the lid hits the base",
    );
}

#[test]
fn hardware_is_seen_but_not_printed() {
    let m = build(
        "part(\"plate\", box(20, 20, 5)); part(\"pin\", cylinder(3, 90)); not_printed(\"pin\")",
    );
    assert_eq!(m.parts.len(), 2);
    let p = m.printed();
    assert_eq!(p.parts.len(), 1);
    near(p.solid.volume(), 2000.0, 1e-6);
    let bodies = tessel::arrange::bodies(&m, false).unwrap();
    assert_eq!(bodies.len(), 1);
    // Named again by hand, it still is not.
    let m = build(
        "part(\"a\", box(5, 5, 5)); part(\"b\", box(9, 9, 9)); not_printed(\"b\"); rename_part(\"b\", 1, \"c\")",
    );
    assert_eq!(m.printed().parts.len(), 1);
    // With nothing else to print, it is what gets printed.
    let m = build("part(\"a\", box(5, 5, 5)); not_printed(\"a\")");
    assert_eq!(m.printed().parts.len(), 1);
}

#[test]
fn what_goes_quietly_wrong_is_said() {
    let hears = |s: &str, what: &str| {
        let m = build(s);
        assert!(m.log.iter().any(|l| l.contains(what)), "{:?}", m.log);
    };
    hears("box(200,200,10).round_edges([[0,-70,10]],2)", "30 mm away");
    hears(
        "(rect(40,30)+rect(80,2)).fillet(2).extrude(3)",
        "thinner than 4 mm",
    );
    hears(
        "let d = param(\"d\", 100, 0, 50); box(d, 5, 5)",
        "outside its own limits",
    );
    hears("rounded_box(10, 10, 5, 8)", "does not fit");
    hears(
        "polygon([[0,0],[10,10],[10,0],[0,10.5]]).extrude(1)",
        "crosses itself",
    );
    // Nothing to say about what is right.
    for s in [
        "rect(40, 30).fillet(5).extrude(2)",
        "(rect(40, 30) - circle(8)).fillet(3).extrude(2)",
        "polygon([[0,0],[40,0],[0,30]]).fillet(3).extrude(2)",
        "box(20, 20, 20).round_edges([[10, 10, 5]], 2).hole([0, 0, 20], [0, 0, 1], 5)",
        "gear(2, 20).extrude(5)",
        "box(20, 20, 20).hole([10.3, 0, 10], [1, 0, 0], 5)",
    ] {
        assert_eq!(build(s).log, Vec::<String>::new(), "{s}");
    }
}

#[test]
fn a_wrong_call_is_told_the_right_one() {
    fails("box(10, 20)", "box(x, y, z)");
    fails("box(10, 20, 5).fillet(2)", ".fillet(r)");
    fails("cube(10)", "Use box");
    build("gear(2, 20.0).extrude(4.0)");
    build("box(2, 2, 2).repeat(3.0, 5, 0, 0).around(2.0)");
}

#[test]
fn gears_mesh() {
    // A 40-tooth ring around a 16-tooth gear, 12 modules apart.
    let s = "let r = ring_gear(2, 40, 4).extrude(5); let g = gear(2, 16).rotate(TURN).move(24, 0).extrude(5); print(clash(r, g))";
    let best = (0..12)
        .map(|i| said(&s.replace("TURN", &(f64::from(i) * 22.5 / 12.0).to_string())))
        .fold(f64::MAX, f64::min);
    near(best, 0.0, 0.05);
}

#[test]
fn the_guide_only_shows_what_works() {
    let guide = tessel::script::LANGUAGE;
    let example = &guide[guide.find("\nEXAMPLE").unwrap() + 1..];
    let src: String = example.lines().skip(1).collect::<Vec<_>>().join("\n");
    let m = build(&src);
    assert_eq!(m.log, Vec::<String>::new());
    assert_eq!(m.parts.len(), 2);
}

#[test]
fn examples_hold_at_both_ends_of_every_slider() {
    use std::{collections::HashMap, sync::Arc};
    for f in std::fs::read_dir("examples").unwrap() {
        let path = f.unwrap().path();
        // Finer cells take many seconds each.
        if path.ends_with("heat_exchanger.rhai") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        let m = build(&src);
        for p in &m.params {
            for v in [p.min, p.max] {
                let set = HashMap::from([(p.name.clone(), v)]);
                let r = tessel::script::build(&src, &set, Arc::default());
                assert!(r.is_ok(), "{path:?} {} = {v}: {:?}", p.name, r.err());
            }
        }
    }
}

#[test]
fn engineering_fits_and_materials_reach_the_script() {
    // H7 on 35 mm is 0 to +25 µm; the script models the middle of the zone.
    near(
        volume(
            "let f = iso_fit(\"H7/k6\", 35); check(f.kind == \"transition\", \"kind\"); cylinder(f.hole / 2, 10)",
        ),
        std::f64::consts::PI * (35.0125f64 / 2.0).powi(2) * 10.0,
        // Facets take about 0.15 %.
        30.0,
    );
    let m = build(
        r#"part("block", box(10, 10, 10)); made_of("block", "6061");
           part("pin", cylinder(2, 5).move(20, 0, 0));
           check(material_data("304").density == 8.0, "304");"#,
    );
    assert_eq!(m.parts[0].material, "6061-T6 aluminium");
    assert!(m.parts[1].material.is_empty());
    let told = tessel::inspect::facts(&m).tell(1.24);
    assert!(told.contains("2.7 g solid in 6061-T6 aluminium"), "{told}");
    for bad in [
        r#"part("a", box(1, 1, 1)); made_of("a", "cheese")"#,
        r#"iso_fit("H7g6", 10); box(1, 1, 1)"#,
    ] {
        assert!(build_simple(bad).is_err());
    }
}
