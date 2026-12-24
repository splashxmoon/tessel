//! Mates, roll-back, configurations, patterns and the tools that change a face.
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tessel::inspect;
use tessel::script::{Model, build, build_simple, build_upto};

fn ok(src: &str) -> Model {
    build_simple(src).unwrap_or_else(|e| panic!("{e}\n{src}"))
}
fn no(src: &str) -> String {
    match build_simple(src) {
        Ok(_) => panic!("this should not build:\n{src}"),
        Err(e) => e,
    }
}
fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() < by, "{a} is not {b}");
}
fn bounds(m: &Model, name: &str) -> ([f64; 3], [f64; 3]) {
    let i = m.parts.iter().position(|p| p.name == name).unwrap();
    let b = m.solids[i].bounding_box();
    ([b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z])
}
fn until(src: &str, upto: usize) -> Result<Model, String> {
    let stop = Arc::new(AtomicBool::new(false));
    build_upto(src, Some(upto), &HashMap::new(), stop)
}

/// A plate with a hole, and a pin made somewhere else, lying down.
const PIN: &str = r#"
part("plate", box(40, 40, 10).hole([0, 0, 10], [0, 0, 1], 8));
part("pin", (cylinder(4, 30) + cylinder(8, 3)).rotate(0, 90, 0).move(60, 5, 20));
"#;

// ---- Names that scripts may already use ----

#[test]
fn scripts_with_functions_of_their_own_build_as_before() {
    let own = ok("fn row(n) { box(n, n, n) }
        fn ring(p, m, a, n) { cylinder(p, n) }
        fn mirror(s) { s.mirror_x() }
        fn along(s, a, n) { s.move(a, 0, n) }
        fn rib(a, b) { box(a, 1, b) }
        fn draft(a) { a }
        let mate = row(4);
        let row = 3.0; let ring = 2.0; let mirror = 5.0; let along = 1.0; let configurations = 2;
        part(\"a\", mate); part(\"b\", ring(row, 0, 0, 4).move(20, 0, 0));
        part(\"c\", mirror(box(2, 2, 2).move(mirror, 0, 30)));
        part(\"d\", along(rib(4, 5), 40, ring) + draft(box(1, 1, 1)).move(40, 0, 2));");
    near(own.solids[0].volume(), 64.0, 1e-6);
    near(bounds(&own, "b").1[2], 4.0, 1e-6);
    near(bounds(&own, "c").0[0], -6.0, 1e-6);
    near(bounds(&own, "d").0[2], 2.0, 1e-6);
}

// ---- Mates ----

#[test]
fn a_pin_goes_into_its_hole() {
    // The pin's wall at its middle; the head's underside looks along +x.
    let src = format!(
        "{PIN}
        mate(\"concentric\", \"pin\", [80, 5, 24], [0, 0, 1], \"plate\", [4, 0, 5], [-1, 0, 0]);
        mate(\"coincident\", \"pin\", [63, 5, 26], [1, 0, 0], \"plate\", [10, 10, 10], [0, 0, 1]);"
    );
    let m = ok(&src);
    let (lo, hi) = bounds(&m, "pin");
    near(hi[2], 13.0, 1e-3);
    near(lo[2], -17.0, 1e-3);
    near((lo[0] + hi[0]) / 2.0, 0.0, 1e-3);
    near((lo[1] + hi[1]) / 2.0, 0.0, 1e-3);
    // Nothing was asked of the plate, so it stays.
    near(bounds(&m, "plate").0[0], -20.0, 1e-9);
    let free = &m.extra.free;
    let pin = free.iter().find(|f| f.part == "pin").unwrap();
    assert!(!pin.still && pin.left == 1, "{pin:?}");
    assert_eq!(pin.ways, ["turns about z"]);
    assert!(free.iter().any(|f| f.part == "plate" && f.still));
}

#[test]
fn every_kind_of_mate_holds() {
    let two = |mate: &str| {
        ok(&format!(
            "part(\"base\", box(40, 40, 10));
             part(\"top\", box(20, 10, 6).rotate(20, 30, 10).move(50, 10, 40));
             part(\"rod\", cylinder(3, 30).rotate(60, 20, 0).move(-50, 0, 30));
             {mate}"
        ))
    };
    // Where the tilted faces are is found by turning them the same way.
    let turned = "fn at(p) { let c = box(1e-3, 1e-3, 1e-3).move(p[0], p[1], p[2] - 5e-4).rotate(20, 30, 10).move(50, 10, 40);
            [(c.min_x + c.max_x) / 2, (c.min_y + c.max_y) / 2, (c.min_z + c.max_z) / 2] }
        fn way(p) { let a = at(p); let o = at([0, 0, 0]); [a[0] - o[0], a[1] - o[1], a[2] - o[2]] }";
    let m = two(&format!(
        "{turned} mate(\"coincident\", \"top\", at([0, 0, 0]), way([0, 0, -1]), \"base\", [0, 0, 10], [0, 0, 1]);"
    ));
    let (lo, hi) = bounds(&m, "top");
    near(lo[2], 10.0, 1e-3);
    near(hi[2], 16.0, 1e-3);
    let left = m.extra.free.iter().find(|f| f.part == "top").unwrap();
    assert_eq!(left.left, 3);
    assert_eq!(left.ways, ["slides in the plane facing z", "turns about z"]);

    let m = two(&format!(
        "{turned} mate(\"distance\", \"top\", at([0, 0, 0]), way([0, 0, -1]), \"base\", [0, 0, 10], [0, 0, 1], 7);"
    ));
    near(bounds(&m, "top").0[2], 17.0, 1e-3);

    let m = two(&format!(
        "{turned} mate(\"flush\", \"top\", at([0, 0, 6]), way([0, 0, 1]), \"base\", [0, 0, 10], [0, 0, 1]);"
    ));
    near(bounds(&m, "top").1[2], 10.0, 1e-3);

    let m = two(&format!(
        "{turned} mate(\"parallel\", \"top\", at([0, 0, 6]), way([0, 0, 1]), \"base\", [0, 0, 10], [0, 0, 1]);"
    ));
    let (lo, hi) = bounds(&m, "top");
    near(hi[2] - lo[2], 6.0, 1e-3);

    // The faces that would touch stand 90 degrees open, so the block stands up.
    let m = two(&format!(
        "{turned} mate(\"angle\", \"top\", at([0, 0, 0]), way([0, 0, -1]), \"base\", [0, 0, 10], [0, 0, 1], 90);"
    ));
    let top = m.extra.free.iter().find(|f| f.part == "top").unwrap();
    assert_eq!(top.left, 5);
}

#[test]
fn a_round_part_rests_on_a_face() {
    let m = ok("part(\"base\", box(40, 40, 10));
        part(\"rod\", cylinder(3, 30).rotate(0, 80, 0).move(0, 0, 40));
        mate(\"tangent\", \"rod\", [15, 3, 42.6], [0, 1, 0], \"base\", [0, 0, 10], [0, 0, 1]);");
    let (lo, hi) = bounds(&m, "rod");
    near(lo[2], 10.0, 0.01);
    near(hi[2], 16.0, 0.01);
}

#[test]
fn mates_survive_a_change_of_size() {
    let src = |d: f64| {
        format!(
            "let deep = {d:.1};
             part(\"box\", box(40, 30, deep));
             part(\"lid\", box(40, 30, 3).move(0, 0, 60));
             mate(\"coincident\", \"lid\", [0, 0, 60], [0, 0, -1], \"box\", [0, 0, deep], [0, 0, 1]);"
        )
    };
    near(bounds(&ok(&src(20.0)), "lid").0[2], 20.0, 1e-4);
    near(bounds(&ok(&src(35.0)), "lid").0[2], 35.0, 1e-4);
}

#[test]
fn mates_that_cannot_hold_are_named_with_their_line() {
    let e = no("part(\"a\", box(10, 10, 10));
part(\"b\", box(10, 10, 10).move(30, 0, 0));
mate(\"distance\", \"b\", [30, 0, 0], [0, 0, -1], \"a\", [0, 0, 10], [0, 0, 1], 5);
mate(\"distance\", \"b\", [30, 0, 0], [0, 0, -1], \"a\", [0, 0, 10], [0, 0, 1], 8);");
    assert!(
        e.contains("distance mate between \"b\" and \"a\" cannot hold"),
        "{e}"
    );
    assert!(e.contains("line 4"), "{e}");
    let e = no(
        "part(\"a\", box(10, 10, 10));\nmate(\"coincident\", \"a\", [0, 0, 10], [0, 0, 1], \"lid\", [0, 0, 0], [0, 0, 1]);",
    );
    assert!(e.contains("no \"lid\"") && e.contains("line 2"), "{e}");
    let e = no(&format!(
        "{PIN}mate(\"concentric\", \"pin\", [80, 5, 24], [0, 0, 1], \"plate\", [10, 10, 10], [0, 0, 1]);"
    ));
    assert!(e.contains("round"), "{e}");
    let e = no(
        "part(\"a\", box(1, 1, 1)); mate(\"glued\", \"a\", [0,0,0], [0,0,1], \"ground\", [0,0,0], [0,0,1]);",
    );
    assert!(e.contains("no mate \"glued\""), "{e}");
}

#[test]
fn a_joint_against_a_mate_is_told_by_part() {
    let base = "part(\"base\", box(40, 40, 10));
        part(\"arm\", box(30, 6, 4).move(10, 0, 10));
        mate(\"coincident\", \"arm\", [10, 0, 10], [0, 0, -1], \"base\", [0, 0, 10], [0, 0, 1]);";
    // About z the arm keeps lying on the base; about x it cannot.
    ok(&format!(
        "{base} hinge(\"swing\", \"base\", \"arm\", [0, 0, 10], [0, 0, 1]);"
    ));
    let e = no(&format!(
        "{base} hinge(\"tip\", \"base\", \"arm\", [0, 0, 10], [1, 0, 0]);"
    ));
    assert!(
        e.contains("\"tip\"")
            && e.contains("\"arm\"")
            && e.contains("\"base\"")
            && e.contains("coincident"),
        "{e}"
    );
    // The joint reads the parts after the mates have placed them.
    let m = ok("part(\"base\", box(40, 40, 10)); fix(\"base\");
        part(\"arm\", box(30, 6, 4).move(10, 0, 50));
        mate(\"coincident\", \"arm\", [10, 0, 50], [0, 0, -1], \"base\", [0, 0, 10], [0, 0, 1]);
        hinge(\"swing\", \"base\", \"arm\", [0, 0, 10], [0, 0, 1]);");
    near(bounds(&m, "arm").0[2], 10.0, 1e-4);
    assert!(m.motion.is_some());
}

// ---- Rolling back ----

#[test]
fn rolling_back_shows_what_stands_so_far() {
    let src = "let width = 20.0;\nlet body = box(width, 20, 10);\nlet pin = cylinder(3, 20);\nbody -= pin;\npart(\"body\", body);\n";
    let to = |s: &str| src.find(s).unwrap() + s.len();
    let m = until(src, to("cylinder(3, 20);")).unwrap();
    let names: Vec<_> = m.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["body…", "pin…"]);
    assert!(m.extra.rolled.as_ref().unwrap().contains("last 2 steps"));
    assert!(m.log.iter().any(|l| l.contains("Rolled back")));
    let m = until(src, to("body -= pin;")).unwrap();
    assert_eq!(m.parts.len(), 1);
    assert!(m.solids[0].volume() < 4000.0);
    // Everything built is no roll-back at all.
    assert!(until(src, src.len()).unwrap().extra.rolled.is_none());
    let e = until(src, to("20.0;")).err().unwrap();
    assert!(e.contains("Nothing solid"), "{e}");
    // What comes after may even be broken.
    let broken = format!("{src}part(\"x\", nonsense(3));");
    assert!(until(&broken, to("body -= pin;")).is_ok());
}

// ---- Configurations ----

#[test]
fn a_configuration_sets_the_sizes() {
    let src = |on: &str| {
        format!(
            "configurations(\"{on}\", #{{
                \"small\": #{{ width: 20.0, height: \"width / 2 + 1\" }},
                \"large\": #{{ width: 60.0, \"wall height\": 9.0, height: \"min(wall_height * 2, 40)\" }},
            }});
            let width = param(\"width\", 30.0, 10.0, 100.0);
            let wall = param(\"wall height\", 5.0, 1.0, 20.0);
            let height = param(\"height\", 10.0, 1.0, 50.0);
            let half = width / 2;
            box(width, half, height)"
        )
    };
    let m = ok(&src("small"));
    near(m.params[0].value, 20.0, 1e-9);
    near(m.params[2].value, 11.0, 1e-9);
    assert_eq!(m.extra.table.as_ref().unwrap().active, "small");
    assert!(m.extra.worked.iter().any(|w| w.0 == "half" && w.1 == 10.0));
    near(ok(&src("large")).params[2].value, 18.0, 1e-9);
    // A slider being dragged still wins, and equations follow it.
    let set = HashMap::from([("width".to_string(), 40.0)]);
    let m = build(&src("small"), &set, Arc::new(AtomicBool::new(false))).unwrap();
    near(m.params[2].value, 21.0, 1e-9);
    assert!(no(&src("huge")).contains("There are: large, small"));
    let e = no(
        "configurations(\"a\", #{ \"a\": #{ x: \"y\", y: \"x\" } }); let x = param(\"x\", 1.0, 0.0, 2.0); box(x, 1, 1)",
    );
    assert!(e.contains("circle"), "{e}");
}

// ---- Patterns ----

#[test]
fn patterns_leave_copies_out() {
    let v = |s: &str| ok(s).solid.volume();
    near(v("box(2, 2, 2).repeat(5, 4, 0, 0, [2, 4])"), 24.0, 1e-6);
    near(v("box(2, 2, 2).move(10, 0, 0).around(6, [1])"), 40.0, 1e-6);
    near(
        v("box(2, 2, 2).move(10, 0, 0).around(4, [0, 0, 20], [1, 0, 0])"),
        32.0,
        1e-6,
    );
    let m = ok("box(2, 2, 2).around(2, [5, 0, 0], [0, 0, 1])");
    near(m.solid.bounding_box().max.x, 11.0, 1e-6);
    near(
        v("box(2, 2, 2).along([[0, 0, 0], [20, 0, 0], [20, 20, 0]], 5)"),
        40.0,
        1e-6,
    );
    near(
        v("box(2, 2, 2).along([[0, 0, 0], [20, 0, 0], [20, 20, 0]], 5, [5])"),
        32.0,
        1e-6,
    );
    let m = ok("box(2, 2, 2).mirror([10, 0, 0], [1, 0, 0])");
    near(m.solid.bounding_box().max.x, 21.0, 1e-6);
    assert!(no("box(2, 2, 2).repeat(3, 4, 0, 0, [7])").contains("no copy 7"));
}

#[test]
fn one_step_drills_a_pattern() {
    let one = 100.0 * 60.0 * 5.0
        - ok("box(100, 60, 5).hole([0, 0, 5], [0, 0, 1], 6)")
            .solid
            .volume();
    let cut = |s: &str| 100.0 * 60.0 * 5.0 - ok(&format!("box(100, 60, 5){s}")).solid.volume();
    near(
        cut(".hole(row([-40, 0, 5], [20, 0, 0], 5), [0, 0, 1], 6)"),
        5.0 * one,
        1e-3,
    );
    near(
        cut(".hole(row([-40, 0, 5], [20, 0, 0], 5, [3]), [0, 0, 1], 6)"),
        4.0 * one,
        1e-3,
    );
    near(
        cut(".hole(ring([20, 0, 5], [0, 0, 5], [0, 0, 1], 6), [0, 0, 1], 6)"),
        6.0 * one,
        1e-3,
    );
    let m = cut(".screw_hole(row([-40, 0, 5], [20, 0, 0], 4), [0, 0, 1], \"M4\", \"cap\")");
    near(
        m,
        4.0 * cut(".screw_hole([0, 0, 5], [0, 0, 1], \"M4\", \"cap\")"),
        1e-3,
    );
}

// ---- Faces ----

#[test]
fn draft_leans_the_sides() {
    let all = "[[[10, 0, 5], [1, 0, 0]], [[-10, 0, 5], [-1, 0, 0]], [[0, 10, 5], [0, 1, 0]], [[0, -10, 5], [0, -1, 0]]]";
    let m = ok(&format!(
        "box(20, 20, 10).draft({all}, [0, 0, 0], [0, 0, 1], 5)"
    ));
    // A pyramid's stump: 20 below, narrower by the tangent on each side above.
    let top = 20.0 - 2.0 * 10.0 * 5f64.to_radians().tan();
    near(
        m.solid.volume(),
        10.0 / 3.0 * (400.0 + top * top + 20.0 * top),
        1e-3,
    );
    // A round boss becomes a cone.
    let m = ok("cylinder(10, 20).draft([[[10, 0, 5], [1, 0, 0]]], [0, 0, 0], [0, 0, 1], 3)");
    let (mut hi, b) = (0.0f64, 10.0 - 20.0 * 3f64.to_radians().tan());
    for v in &m.mesh.verts {
        if v[2] > 19.0 {
            hi = hi.max(f64::from(v[0].hypot(v[1])));
        }
    }
    near(hi, b, 0.03);
    let e = no("box(20, 20, 10).draft([[[0, 0, 10], [0, 0, 1]]], [0, 0, 0], [0, 0, 1], 5)");
    assert!(e.contains("along the pull"), "{e}");
}

#[test]
fn faces_and_holes_move() {
    let m = ok("box(20, 20, 10).move_face([0, 0, 10], [0, 0, 1], [5, 0, 2])");
    near(m.solid.volume(), 20.0 * 20.0 * 12.0, 1e-3);
    near(m.solid.bounding_box().max.x, 15.0, 1e-6);
    let hole = "box(40, 40, 10).hole([0, 0, 10], [0, 0, 1], 6)";
    let m = ok(&format!(
        "{hole}.move_face([3, 0, 5], [-1, 0, 0], [8, 0, 0])"
    ));
    near(m.solid.volume(), ok(hole).solid.volume(), 1e-2);
    let f = inspect::facts(&m);
    assert_eq!(f.parts[0].rounds.len(), 1);
    near(f.parts[0].rounds[0].from[0], 8.0, 1e-3);
    let e = no(&format!(
        "{hole}.move_face([3, 0, 5], [-1, 0, 0], [80, 0, 0])"
    ));
    assert!(e.contains("leave the part"), "{e}");
}

#[test]
fn a_rib_fills_a_corner() {
    let l = "box(40, 20, 4) + box(4, 20, 30).move(-18, 0, 0)";
    let m = ok(&format!(
        "({l}).rib([[-16, 0, 24], [10, 0, 4]], [0, 0, -1], 3)"
    ));
    // Half of 26 by 20, 3 thick.
    near(
        m.solid.volume() - ok(l).solid.volume(),
        0.5 * 26.0 * 20.0 * 3.0,
        1.0,
    );
    let e = no("box(40, 20, 4).rib([[30, 0, 10], [50, 0, 10]], [0, 0, -1], 3)");
    assert!(e.contains("rib"), "{e}");
}

// ---- References, clearance, thickness, pulled apart ----

#[test]
fn references_can_be_worked_with() {
    let m = ok("let mid = ref_plane(\"Middle\", [0, 0, 5], [0, 0, 2]);
        ref_axis(\"Bore\", [0, 0, 0], [0, 0, 1]);
        box(20, 20, 10).keep_side(mid.p, mid.n)");
    near(m.solid.volume(), 2000.0, 1e-6);
    assert_eq!(m.extra.refs.len(), 2);
    near(m.extra.refs[0].n[2], 1.0, 1e-9);
}

#[test]
fn clearance_thickness_and_exploding() {
    let m = ok(
        "part(\"a\", box(20, 20, 10)); part(\"b\", box(20, 20, 10).move(0, 0, 10.4)); part(\"c\", box(4, 4, 4).move(0, 0, 8));",
    );
    let l = inspect::clearance(&m, 1.0, None).unwrap();
    assert_eq!(l.len(), 3);
    assert!(l[0].clash_mm3 > 1.0);
    near(l[2].gap, 0.4, 1e-6);
    near(
        inspect::clearance(&m, 0.0, Some([0, 1])).unwrap()[0].gap,
        0.4,
        1e-6,
    );
    let go = inspect::exploded(&m);
    assert!(go.iter().any(|g| g.iter().any(|v| v.abs() > 5.0)));
    let (sheet, said) = inspect::look(&m, r#"{"views": [{"explode": 1}]}"#).unwrap();
    assert!(sheet.is_some() && said.contains("pulled apart"));
    let m = ok("box(30, 30, 10).shell(2)");
    let t = &inspect::thickness(&m)[0];
    assert_eq!(t.len(), m.parts[0].mesh.tris.len());
    near(
        f64::from(t.iter().copied().fold(f32::MAX, f32::min)),
        2.0,
        1e-3,
    );
}
