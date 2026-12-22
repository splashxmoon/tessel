//! Press and pull, rounded and bevelled edges, holes, slices, and finding the
//! pieces of a script in the model.
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tessel::faces::Skin;
use tessel::script::{Model, build_simple, pieces};

const PI: f64 = std::f64::consts::PI;
fn vol(src: &str) -> f64 {
    ok(src).solid.volume()
}
fn ok(src: &str) -> Model {
    let m = build_simple(src).unwrap_or_else(|e| panic!("{src}\n{e}"));
    // Whole and watertight: every edge shared by two triangles.
    let mut open = HashMap::new();
    for t in &m.mesh.tris {
        for k in 0..3 {
            *open.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1;
        }
    }
    assert!(
        open.keys().all(|(a, b)| open.contains_key(&(*b, *a))),
        "open mesh: {src}"
    );
    m
}
fn fails(src: &str, with: &str) {
    match build_simple(src) {
        Ok(_) => panic!("built: {src}"),
        Err(e) => assert!(e.contains(with), "{src}\n{e}"),
    }
}
fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

#[test]
fn faces_and_edges_are_what_a_person_sees() {
    let of = |src: &str| {
        let m = ok(src);
        let s = Skin::of_mesh(&m.mesh);
        let faces = s.flat.len();
        let runs = s.edges.iter().map(|e| e.chain).max().map_or(0, |n| n + 1);
        (faces, s.flat.iter().filter(|f| **f).count(), runs)
    };
    assert_eq!(of("box(20, 30, 10)"), (6, 6, 12));
    assert_eq!(of("cylinder(10, 20)"), (3, 2, 2));
    assert_eq!(of("sphere(10)"), (1, 0, 0));
    // Four corners and four sides, and one run around the top and the bottom.
    assert_eq!(of("rounded_box(40, 30, 10, 5)"), (10, 6, 2));
    assert_eq!(
        of("box(30, 30, 10) - cylinder(4, 30).move(0, 0, -5)"),
        (7, 6, 14)
    );
}

#[test]
fn a_face_is_pulled_and_pressed() {
    let b = "box(20, 30, 10)";
    near(
        vol(&format!("{b}.push_face([0, 0, 10], [0, 0, 1], 5)")),
        9000.0,
        1e-6,
    );
    near(
        vol(&format!("{b}.push_face([0, 0, 10], [0, 0, 1], -4)")),
        3600.0,
        1e-6,
    );
    near(
        vol(&format!("{b}.push_face([10, 0, 5], [1, 0, 0], 2.5)")),
        6750.0,
        1e-6,
    );
    // A sloped face, and a face with a hole in it.
    near(
        vol("wedge(20, 10, 20).push_face([0, 0, 10], [1, 0, 1], 1)"),
        2000.0 + 10.0 * 20.0 * 2f64.sqrt(),
        1e-6,
    );
    let plate = "(box(30, 30, 10) - cylinder(4, 30).move(0, 0, -5))";
    let v = vol(plate);
    near(
        vol(&format!("{plate}.push_face([10, 10, 10], [0, 0, 1], 10)")),
        v * 2.0,
        1e-6,
    );
    fails(
        &format!("{b}.push_face([0, 0, 10], [0, 0, 1], -10)"),
        "whole shape",
    );
    fails(
        &format!("{b}.push_face([0, 0, 90], [0, 0, 1], 1)"),
        "there is no face at [0, 0, 90]",
    );
}

#[test]
fn a_curved_face_changes_its_radius() {
    let plate = "(box(30, 30, 10) - cylinder(4, 30).move(0, 0, -5))";
    let hole = |r: f64| 9000.0 - PI * r * r * 10.0;
    // Out of the wall is into the hole, so pushing it back makes it wider.
    near(
        vol(&format!("{plate}.push_face([4, 0, 5], [-1, 0, 0], -2)")),
        hole(6.0),
        12.0,
    );
    near(
        vol(&format!("{plate}.push_face([4, 0, 5], [-1, 0, 0], 2)")),
        hole(2.0),
        6.0,
    );
    fails(
        &format!("{plate}.push_face([4, 0, 5], [-1, 0, 0], 5)"),
        "smaller distance",
    );
    near(
        vol("cylinder(10, 20).push_face([10, 0, 5], [1, 0, 0], 5)"),
        PI * 225.0 * 20.0,
        40.0,
    );
    near(
        vol("sphere(10).push_face([10, 0, 0], [1, 0, 0], 2)"),
        4.0 / 3.0 * PI * 1728.0,
        60.0,
    );
}

#[test]
fn edges_are_rounded_and_bevelled() {
    let b = "box(20, 30, 10)";
    let gone = |r: f64| r * r * (1.0 - PI / 4.0);
    near(
        vol(&format!("{b}.bevel_edges([0, -15, 10], 2)")),
        6000.0 - 2.0 * 20.0,
        1e-6,
    );
    near(
        vol(&format!("{b}.round_edges([0, -15, 10], 3)")),
        6000.0 - gone(3.0) * 20.0,
        1.5,
    );
    // All around the top: the corners are mitred.
    let top = "[[0, -15, 10], [0, 15, 10], [10, 0, 10], [-10, 0, 10]]";
    near(
        vol(&format!("{b}.bevel_edges({top}, 2)")),
        6000.0 - 2.0 * 100.0 + 4.0 * 8.0 / 3.0,
        1e-6,
    );
    // Every edge: the volume of a box rounded with a ball.
    let all = "[[0,-15,10],[0,15,10],[10,0,10],[-10,0,10],[0,-15,0],[0,15,0],[10,0,0],[-10,0,0],[10,15,5],[10,-15,5],[-10,15,5],[-10,-15,5]]";
    let (x, y, z, r) = (16.0, 26.0, 6.0, 2.0f64);
    let ball = x * y * z
        + 2.0 * r * (x * y + y * z + x * z)
        + PI * r * r * (x + y + z)
        + 4.0 / 3.0 * PI * r.powi(3);
    near(vol(&format!("{b}.round_edges({all}, 2)")), ball, 8.0);
    // The rim of a cylinder, and of a hole.
    near(
        vol("cylinder(10, 20).bevel_edges([10, 0, 20], 1)"),
        vol("cylinder(10, 20)") - PI * 10.0 + PI / 3.0,
        0.3,
    );
    let m = ok("(box(30, 30, 10) - cylinder(4, 30).move(0, 0, -5)).round_edges([4, 0, 10], 2)");
    assert!(m.solid.volume() < 9000.0 - PI * 160.0);
    // A run through straight and curved stretches.
    let r = ok("rounded_box(40, 30, 10, 5).round_edges([0, -15, 10], 2)");
    assert!((r.mesh.bounds().1[2] - 10.0).abs() < 1e-4);
    fails(&format!("{b}.round_edges([0, -15, 10], 12)"), "too large");
    fails("cylinder(3, 20).round_edges([3, 0, 20], 4)", "too large");
}

#[test]
fn an_inside_corner_is_filled() {
    let l = "(box(20, 20, 5) + box(5, 20, 20).move(-7.5, 0, 0))";
    near(vol(l), 2000.0 + 1500.0, 1e-6);
    near(
        vol(&format!("{l}.bevel_edges([-5, 0, 5], 3)")),
        3500.0 + 4.5 * 20.0,
        1e-3,
    );
    near(
        vol(&format!("{l}.round_edges([-5, 0, 5], 3)")),
        3500.0 + 9.0 * (1.0 - PI / 4.0) * 20.0,
        1.5,
    );
    // Around a boss on a plate.
    let boss = "(box(40, 40, 5) + cylinder(6, 20))";
    assert!(vol(&format!("{boss}.round_edges([6, 0, 5], 3)")) > vol(boss) + 60.0);
}

#[test]
fn a_rounded_edge_can_be_worked_on_again() {
    ok("box(20, 30, 10).round_edges([0, -15, 10], 3).push_face([0, 5, 10], [0, 0, 1], 2)");
    ok("box(20, 30, 10).round_edges([10, 15, 5], 3).round_edges([0, 15, 10], 1)");
    ok(
        "box(40, 40, 10).round_edges([20, 20, 5], 4).hole([0, 0, 10], [0, 0, 1], 5).bevel_edges([2.5, 0, 10], 1)",
    );
}

#[test]
fn holes_go_where_they_are_put() {
    let b = "box(40, 40, 10)";
    let area = |d: f64| PI * d * d / 4.0;
    near(
        vol(&format!("{b}.hole([5, 5, 10], [0, 0, 1], 6)")),
        16000.0 - area(6.0) * 10.0,
        4.0,
    );
    near(
        vol(&format!("{b}.hole([5, 5, 10], [0, 0, 1], 6, 4)")),
        16000.0 - area(6.0) * 4.0,
        2.0,
    );
    near(
        vol(&format!("{b}.hole([20, 0, 5], [1, 0, 0], 4, 15)")),
        16000.0 - area(4.0) * 15.0,
        3.0,
    );
    near(
        vol(&format!(
            "{b}.counterbore([0, 0, 10], [0, 0, 1], 4, 0, 8, 3)"
        )),
        16000.0 - area(4.0) * 7.0 - area(8.0) * 3.0,
        5.0,
    );
    let cone = PI * 2.0 / 3.0 * (16.0 + 8.0 + 4.0);
    near(
        vol(&format!("{b}.countersink([0, 0, 10], [0, 0, 1], 4, 0, 8)")),
        16000.0 - area(4.0) * 8.0 - cone,
        5.0,
    );
    // Across a round bar.
    let bar = "cylinder(10, 40)";
    assert!(vol(&format!("{bar}.hole([10, 0, 20], [1, 0, 0], 5)")) < vol(bar) - 350.0);
    near(
        vol(&format!("{b}.keep_side([0, 0, 4], [0, 0, 1])")),
        9600.0,
        1e-6,
    );
}

#[test]
fn an_open_shell_and_the_new_shapes() {
    near(
        vol("box(20, 20, 20).shell(2, [0, 0, 20], [0, 0, 1])"),
        8000.0 - 256.0 * 18.0,
        1.0,
    );
    near(vol("wedge(10, 20, 30)"), 3000.0, 1e-6);
    near(vol("pyramid(4, 10, 15)"), 1000.0, 1e-3);
    let s = ok("spring(10, 1.5, 5, 6)");
    near(
        s.solid.volume(),
        PI * 2.25 * 6.0 * (2.0 * PI * 10.0).hypot(5.0),
        40.0,
    );
    near(s.mesh.bounds().0[2].into(), 0.0, 0.1);
    let t = ok("text(\"Tessel 42\", 10).extrude(2)");
    let (lo, hi) = t.mesh.bounds();
    near((lo[0] + hi[0]).into(), 0.0, 1e-3);
    near(hi[1].into(), 5.0, 0.3);
    // The holes in the letters are holes.
    let o = ok("text(\"O\", 10).extrude(1)");
    let (lo, hi) = o.mesh.bounds();
    assert!(o.solid.volume() < f64::from((hi[0] - lo[0]) * (hi[1] - lo[1])) * 0.55);
    assert_eq!(vol("box(1, 1, 1) + nothing()"), 1.0);
    fails("text(\"\\u4e2d\", 10).extrude(1)", "no letter");
}

#[test]
fn finished_parts_can_be_changed_again() {
    let loops = "for i in 0..3 { part(\"leg\", box(4, 4, 10).move(i * 10, 0, 0)); }\n";
    let m = ok(&format!(
        "{loops}redo(\"leg\", 2, made(\"leg\", 2).move(0, 5, 0), \"#ff0000\");\ndrop_part(\"leg\", 1);"
    ));
    assert_eq!(m.parts.len(), 2);
    assert_eq!(m.parts[0].mesh.bounds().0[1], 3.0);
    assert_eq!(m.parts[0].color, [255, 0, 0]);
    fails(
        &format!("{loops}redo(\"leg\", 4, box(1, 1, 1));"),
        "number 4",
    );
}

#[test]
fn marked_pieces_are_found_where_they_ended_up() {
    let src = r#"let pin = keep__(1, cylinder(2, 10));
let holes = [];
for i in 0..3 { holes.push(keep__(2, pin.move(i * 8, 0, -1))); }
let bar = keep__(3, keep__(4, box(30, 10, 5).move(8, 0, 0)) - union(holes));
part("bar", keep__(5, bar.rotate(0, 0, 90).move(0, 0, 20)));
"#;
    let l = pieces(src, &HashMap::new(), Arc::new(AtomicBool::new(false))).unwrap();
    let ids: Vec<i64> = l.iter().map(|(_, p)| p.id).collect();
    assert_eq!(ids, [4, 1, 2, 1, 2, 1, 2, 3, 5]);
    let pin = &l[6].1;
    assert!(pin.cut && !l[0].1.cut && !l[8].1.cut);
    assert_eq!(
        (pin.within, l[5].1.within, l[8].1.within),
        (Some(3), Some(2), None)
    );
    let b = pin.shape.bounding_box();
    near((b.min.y + b.max.y) / 2.0, 16.0, 1e-9);
    near(b.min.z, 19.0, 1e-9);
    // Along x where it is written is along y in the model.
    near(pin.lin[1][0], 1.0, 1e-12);
    near(pin.lin[0][0], 0.0, 1e-12);
}

#[test]
fn a_turn_is_the_kernels_turn() {
    let src = "keep__(1, box(2, 4, 6).move(9, 0, 0)).rotate(20, 30, 40).move(1, 2, 3).scale(1, 2, 1).mirror_x().around(1)";
    let l = pieces(src, &HashMap::new(), Arc::new(AtomicBool::new(false))).unwrap();
    let p = &l[0].1;
    // The middle of the box, taken there by hand.
    let mid = [9.0, 0.0, 3.0];
    let to: Vec<f64> = (0..3)
        .map(|r| p.at[r] + (0..3).map(|k| p.lin[r][k] * mid[k]).sum::<f64>())
        .collect();
    let b = p.shape.bounding_box();
    near(to[0], (b.min.x + b.max.x) / 2.0, 1e-9);
    near(to[1], (b.min.y + b.max.y) / 2.0, 1e-9);
    near(to[2], (b.min.z + b.max.z) / 2.0, 1e-9);
}

/// Marked as the app marks them (`MARKED=dir node --test ui/src/lib/pieces.test.ts`),
/// the examples still make the same model.
#[test]
fn marks_do_not_change_a_model() {
    let Ok(dir) = std::env::var("MARKED") else {
        return;
    };
    for f in std::fs::read_dir(dir).unwrap() {
        let f = f.unwrap().path();
        let plain = std::path::Path::new("examples").join(f.file_name().unwrap());
        let [a, b] = [&f, &plain].map(|p| std::fs::read_to_string(p).unwrap());
        near(vol(&a), vol(&b), 1e-9);
        let l = pieces(&a, &HashMap::new(), Arc::default()).unwrap();
        println!("{} {}", f.display(), l.len());
        assert!(!l.is_empty() || !a.contains("keep__"));
    }
}

/// What every tool of the Design tab writes builds
/// (`TOOLS=dir node --test ui/src/lib/tools.test.ts`, then this with it set).
#[test]
fn what_the_tools_write_builds() {
    let Ok(dir) = std::env::var("TOOLS") else {
        return;
    };
    for f in std::fs::read_dir(dir).unwrap() {
        ok(&std::fs::read_to_string(f.unwrap().path()).unwrap());
    }
}
