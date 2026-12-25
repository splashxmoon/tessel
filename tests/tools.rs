//! Deleting and thickening faces, walls of their own, holes and threads by
//! size, sweeps that turn and grow, lofts on planes, and sketches laid on
//! round faces. What can be worked out by hand is.
use std::collections::HashMap;
use tessel::script::{Model, build_simple};

const PI: f64 = std::f64::consts::PI;
fn vol(src: &str) -> f64 {
    ok(src).solid.volume()
}
fn ok(src: &str) -> Model {
    let m = build_simple(src).unwrap_or_else(|e| panic!("{src}\n{e}"));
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
fn a_deleted_face_closes_the_shape() {
    let b = "box(20, 30, 10)";
    let hole = format!("({b} - cylinder(4, 30).move(0, 0, -5))");
    near(
        vol(&format!("{hole}.delete_face([4, 0, 5], [-1, 0, 0])")),
        6000.0,
        0.1,
    );
    // A blind pocket goes with its floor, a boss with its top.
    let pocket = format!("({b} - box(6, 6, 4).move(0, 0, 6))");
    fails(
        &format!("{pocket}.delete_face([3, 0, 8], [-1, 0, 0])"),
        "Choose all the faces",
    );
    let walls = "[[[3, 0, 8], [-1, 0, 0]], [[-3, 0, 8], [1, 0, 0]], [[0, 3, 8], [0, -1, 0]], [[0, -3, 8], [0, 1, 0]]]";
    near(vol(&format!("{pocket}.delete_face({walls})")), 6000.0, 0.1);
    let boss = format!("({b} + cylinder(4, 15))");
    near(
        vol(&format!("{boss}.delete_face([4, 0, 12], [1, 0, 0])")),
        6000.0,
        0.1,
    );
    // A rounded and a bevelled edge are sharp again.
    for how in ["round_edges", "bevel_edges"] {
        near(
            vol(&format!(
                "{b}.{how}([10, 0, 10], 2).delete_face([9.4, 0, 9.4], [1, 0, 1])"
            )),
            6000.0,
            0.5,
        );
    }
    // The sloped side of a wedge: the sides beside it never meet.
    fails(
        &format!("{b}.delete_face([0, 0, 10], [0, 0, 1])"),
        "do not meet",
    );
    // A hole across another shape's step stays where it was not asked for.
    let two =
        "(box(40, 20, 10) - cylinder(3, 30).move(-10, 0, -5) - cylinder(3, 30).move(10, 0, -5))";
    let one = vol("box(40, 20, 10) - cylinder(3, 30).move(10, 0, -5)");
    near(
        vol(&format!("{two}.delete_face([-7, 0, 5], [-1, 0, 0])")),
        one,
        0.1,
    );
}

#[test]
fn a_face_is_given_a_thickness() {
    near(
        vol("box(20, 30, 10).thicken_face([0, 0, 10], [0, 0, 1], 2)"),
        1200.0,
        0.01,
    );
    near(
        vol("box(20, 30, 10).thicken_face([0, 0, 10], [0, 0, 1], -2)"),
        1200.0,
        0.01,
    );
    // Round a rod: a tube.
    near(
        vol("cylinder(10, 20).thicken_face([10, 0, 10], [1, 0, 0], 2)"),
        PI * (144.0 - 100.0) * 20.0,
        12.0,
    );
    // Two faces of a corner, thickened together, share the corner.
    near(
        vol("box(20, 30, 10).thicken_face([[[0, 0, 10], [0, 0, 1]], [[10, 0, 5], [1, 0, 0]]], 2)"),
        1200.0 + 600.0 + 2.0 * 2.0 * 30.0,
        0.1,
    );
    fails(
        "box(9, 9, 9).thicken_face([0, 0, 9], [0, 0, 1], 0)",
        "cannot be zero",
    );
}

#[test]
fn walls_of_a_shell_differ() {
    let b = "box(40, 30, 20)";
    let top = "[[0, 0, 20], [0, 0, 1]]";
    let one = vol(&format!("{b}.shell(2, [{top}])"));
    near(one, 24000.0 - 36.0 * 26.0 * 18.0, 1.0);
    near(
        one,
        vol(&format!("{b}.shell(2, [0, 0, 20], [0, 0, 1])")),
        1.0,
    );
    // Open at the top and at one end.
    near(
        vol(&format!("{b}.shell(2, [{top}, [[20, 0, 10], [1, 0, 0]]])")),
        24000.0 - 38.0 * 26.0 * 18.0,
        1.0,
    );
    // The floor thicker than the rest.
    near(
        vol(&format!(
            "{b}.shell(2, [{top}], [[[0, 0, 0], [0, 0, -1], 5]])"
        )),
        24000.0 - 36.0 * 26.0 * 15.0,
        1.0,
    );
    // Thinner than the rest works too.
    near(
        vol(&format!(
            "{b}.shell(2, [{top}], [[[0, 0, 0], [0, 0, -1], 1]])"
        )),
        24000.0 - 36.0 * 26.0 * 19.0,
        1.0,
    );
    fails(
        &format!("{b}.shell(12, [{top}])"),
        "fill the whole shape; up to 9.9 mm works",
    );
}

#[test]
fn a_size_that_fails_says_which_would_do() {
    fails("box(20, 30, 10).round_edges([10, 0, 10], 14)", "mm works");
    fails("box(20, 30, 10).push_face([0, 0, 10], [0, 0, 1], -12)", "");
}

#[test]
fn holes_come_in_more_sizes() {
    let hole = |name: &str, kind: &str| {
        8000.0
            - vol(&format!(
                "box(40, 40, 5).screw_hole([0, 0, 5], [0, 0, 1], \"{name}\", \"{kind}\")"
            ))
    };
    let round = |d: f64| PI * d * d / 4.0 * 5.0;
    // ISO 273 medium and ASME B18.2.8 normal clearance.
    near(hole("M16", "clear"), round(17.5), 4.0);
    near(hole("1/4-20", "clear"), round(0.281 * 25.4), 2.0);
    near(hole("#10-32", "close"), round(0.206 * 25.4), 1.5);
    // The tap drill of 1/4-20 is a number 7, 0.201 in.
    near(hole("1/4-20 UNC", "thread"), round(0.201 * 25.4), 1.0);
    fails(
        "box(9, 9, 9).screw_hole([0, 0, 9], [0, 0, 1], \"M7\", \"clear\")",
        "not a size kept here",
    );
    fails(
        "box(9, 9, 9).tapped([0, 0, 9], [0, 0, 1], \"M7\")",
        "1/4-20",
    );
}

#[test]
fn a_tapped_hole_is_drilled_and_marked() {
    let src = "box(30, 30, 20).tapped([[-8, 0, 20], [8, 0, 20]], [0, 0, 1], \"M6\", 12)";
    let m = ok(src);
    near(m.solid.volume(), 18000.0 - 2.0 * PI * 6.25 * 12.0, 6.0);
    let t = &m.extra.threads;
    assert_eq!(t.len(), 2);
    assert_eq!(
        (t[0].d, t[0].pitch, t[0].depth, t[0].real),
        (6.0, 1.0, 12.0, false)
    );
    // Through is as deep as the part, and it goes where the part goes.
    let m =
        ok("box(30, 30, 20).tapped([0, 0, 20], [0, 0, 1], \"M6\").rotate(0, 90, 0).move(5, 0, 0)");
    let t = &m.extra.threads[0];
    near(t.depth, 20.0, 1e-6);
    near(t.p[0], 25.0, 1e-6);
    near(t.n[0], 1.0, 1e-6);
    // Gone with its hole, and no longer M6 when the part is made larger.
    let gone = |rest: &str| {
        ok(&format!(
            "box(30, 30, 20).tapped([8, 0, 20], [0, 0, 1], \"M6\"){rest}"
        ))
        .extra
        .threads
        .len()
    };
    assert_eq!(gone(""), 1);
    assert_eq!(gone(".keep_side([0, 0, 0], [-1, 0, 0])"), 0);
    assert_eq!(gone(".delete_face([10.5, 0, 10], [-1, 0, 0])"), 0);
    assert_eq!(gone(".scale(2)"), 0);
    // A real one takes more away than its drill, less than its full diameter.
    let v = 18000.0 - vol("box(30, 30, 20).tapped([0, 0, 20], [0, 0, 1], \"M6\", 12, \"real\")");
    assert!(v > PI * 6.25 * 12.0 && v < PI * 3.2 * 3.2 * 12.5, "{v}");
    // A fine pitch: M8x1 is drilled 7.
    let fine = 18000.0 - vol("box(30, 30, 20).tapped([0, 0, 20], [0, 0, 1], \"M8x1\")");
    near(fine, PI * 12.25 * 20.0, 8.0);
    fails(
        "box(9, 9, 9).tapped([0, 0, 9], [0, 0, 1], \"M4\", 5, \"yes\")",
        "\"shown\"",
    );
}

#[test]
fn a_thread_goes_on_a_round_face() {
    let rod = "cylinder(4, 30)";
    let m = ok(&format!(
        "{rod}.thread_face([4, 0, 28], [1, 0, 0], \"M8\", 15)"
    ));
    let t = &m.extra.threads[0];
    assert!(!t.hole);
    near(t.p[2], 30.0, 1e-6);
    near(t.depth, 15.0, 1e-9);
    // Cut for real: between the root and the outside over its length.
    let v = vol(&format!(
        "{rod}.thread_face([4, 0, 2], [1, 0, 0], \"M8\", 15, \"real\")"
    ));
    let (full, root) = (
        PI * 16.0 * 30.0,
        PI * 16.0 * 15.0 + PI * 3.233f64.powi(2) * 15.0,
    );
    assert!(v < full && v > root, "{v} {full} {root}");
    // A drilled hole takes the thread its drill is for.
    let hole = "(box(30, 30, 20) - cylinder(3.4, 30).move(0, 0, -5))";
    assert!(
        ok(&format!(
            "{hole}.thread_face([3.4, 0, 15], [-1, 0, 0], \"M8\")"
        ))
        .extra
        .threads[0]
            .hole
    );
    fails(
        &format!("{hole}.thread_face([3.4, 0, 15], [-1, 0, 0], \"M6\")"),
        "What fits is M8",
    );
    fails(
        &format!("{rod}.thread_face([4, 0, 2], [1, 0, 0], \"M8\", 40)"),
        "30 mm long",
    );
    fails(
        "box(9, 9, 9).thread_face([0, 0, 9], [0, 0, 1], \"M4\")",
        "round face",
    );
}

#[test]
fn a_sweep_turns_grows_and_follows_a_guide() {
    let path = "[[0, 0, 0], [0, 0, 40]]";
    // A twist keeps every section, so it keeps the volume.
    near(
        vol(&format!("rect(10, 6).sweep({path}, #{{ twist: 180 }})")),
        2400.0,
        12.0,
    );
    // Growing evenly to half: a frustum, h/3 (A + sqrt(A a) + a).
    near(
        vol(&format!("rect(10, 6).sweep({path}, #{{ scale: 0.5 }})")),
        40.0 / 3.0 * (60.0 + 30.0 + 15.0),
        0.5,
    );
    // A straight guide from 5 out to 10 doubles it.
    near(
        vol(&format!(
            "rect(10, 6).sweep({path}, #{{ guide: [[5, 0, 0], [10, 0, 40]] }})"
        )),
        40.0 / 3.0 * (60.0 + 120.0 + 240.0),
        1.0,
    );
    fails(
        &format!("circle(3).sweep({path}, #{{ guide: [[5, 0, 0], [5, 0, 20]] }})"),
        "missing",
    );
    fails(
        &format!("circle(3).sweep({path}, #{{ turn: 3 }})"),
        "It takes twist, scale, guide, bend",
    );
    fails(
        "circle(5).sweep([[0, 0, 0], [20, 0, 0], [20, 20, 0]], #{ bend: 6, scale: 3 })",
        "bends too sharply",
    );
    // Said outright what would do, and it does.
    let turn = |r: f64| {
        format!("circle({r}).sweep([[0, 0, 0], [20, 0, 0], [20, 20, 0]], #{{ bend: 4, twist: 5 }})")
    };
    fails(&turn(5.0), "may reach 4.");
    ok(&turn(3.9));
    let ring = |r: f64| {
        format!("circle({r}).sweep([[6, 0, 0], [0, 6, 0], [-6, 0, 0], [0, -6, 0], [6, 0, 0]])")
    };
    fails(&ring(3.0), "may reach 1.95 mm");
    ok(&ring(1.9));
    ok("circle(2).sweep([[0, 0, 0], [20, 0, 0], [20, 20, 0]], #{ bend: 6, twist: 90 })");
}

#[test]
fn a_loft_goes_through_outlines_on_planes() {
    let up = "[0, 0, 1]";
    // Straight between two squares: the frustum again.
    near(
        vol(&format!(
            "loft([rect(20, 20).at([0, 0, 0], {up}), rect(10, 10).at([0, 0, 30], {up})])"
        )),
        10.0 * (400.0 + 200.0 + 100.0),
        1.0,
    );
    // Three alike in a row stay a prism, smooth or not.
    for how in ["#{}", "#{ smooth: false }"] {
        near(
            vol(&format!(
                "loft([rect(20, 10), rect(20, 10), rect(20, 10)], [0, 10, 30], {how})"
            )),
            6000.0,
            0.5,
        );
    }
    // A quarter turn between planes at right angles, against Pappus: area
    // times the way of its middle, which for straight ends of the right
    // strength is close to a quarter circle.
    let r = 30.0;
    let k = 4.0 * (2f64.sqrt() - 1.0) / 3.0 * 3.0 / 2f64.sqrt();
    let v = vol(&format!(
        "loft([circle(4).at([0, 0, 0], [0, 0, 1]), circle(4).at([{r}, 0, {r}], [1, 0, 0])], #{{ start: {k}, end: {k} }})"
    ));
    near(v, PI * 16.0 * PI / 2.0 * r, 60.0);
    // Turned the other way round, a plane makes the same loft.
    let w = vol(&format!(
        "loft([circle(4).at([0, 0, 0], [0, 0, -1]), circle(4).at([{r}, 0, {r}], [-1, 0, 0])], #{{ start: {k}, end: {k} }})"
    ));
    near(v, w, 1.0);
    fails(
        &format!("loft([circle(4), circle(5).at([0, 0, 9], {up})])"),
        "lies nowhere yet",
    );
    fails(
        &format!(
            "loft([circle(4).at([0, 0, 0], {up}), circle(9).at([0, 0, 10], {up})], #{{ start: 9, end: 9 }})"
        ),
        "It works with start",
    );
}

#[test]
fn a_sketch_lies_true_on_a_round_face() {
    // Laid on a cylinder its area stays true at the surface: cut from r to
    // r - d it takes A d (1 - d / 2r).
    let (r, d) = (20.0, 1.0);
    let rod = format!("cylinder({r}, 40)");
    let whole = vol(&rod);
    let gone = whole
        - vol(&format!(
            "{rod}.wrap(rect(30, 10), [0, -{r}, 20], [0, -1, 0], {d})"
        ));
    near(gone, 300.0 * d * (1.0 - d / (2.0 * r)), 6.0);
    let more = vol(&format!(
        "{rod}.wrap(rect(30, 10), [0, -{r}, 20], [0, -1, 0], -{d})"
    )) - whole;
    near(more, 300.0 * d * (1.0 + d / (2.0 * r)), 6.0);
    // Inside a hole the same, the other way round.
    let tube = format!("(cylinder({r} + 6, 40) - cylinder({r}, 60).move(0, 0, -10))");
    let gone = vol(&tube)
        - vol(&format!(
            "{tube}.wrap(rect(30, 10), [{r}, 0, 20], [-1, 0, 0], {d})"
        ));
    near(gone, 300.0 * d * (1.0 + d / (2.0 * r)), 6.0);
    // It reads left to right from outside: what is drawn on the right comes out at +x, seen from the front.
    let m = ok(&format!(
        "cylinder({r}, 40) & cylinder({r}, 40).wrap(rect(4, 4).move(12, 0), [0, -{r}, 20], [0, -1, 0], -2) + cylinder({r} - 1, 40)"
    ));
    assert!(m.solid.volume() > 0.0);
    let b = ok(&format!(
        "(cylinder({r}, 40).wrap(rect(4, 4).move(12, 5), [0, -{r}, 20], [0, -1, 0], -2) - cylinder({r} + 0.1, 40))"
    ))
    .solid
    .bounding_box();
    assert!(
        b.min.x > 5.0 && b.max.y < 0.0 && b.min.z > 22.9 && b.max.z < 27.1,
        "{b:?}"
    );
    // On a cone, both ways up.
    for cone in ["cone(20, 10, 40)", "cone(10, 20, 40)"] {
        let gone = vol(cone)
            - vol(&format!(
                "{cone}.wrap(rect(16, 10), [0, -15, 20], [0, -1, 0], 0.5)"
            ));
        near(gone, 160.0 * 0.5, 4.0);
    }
    // On a flat face it is an engraving.
    near(
        vol("box(40, 40, 10).wrap(rect(20, 10), [0, 0, 10], [0, 0, 1], 2)"),
        16000.0 - 400.0,
        0.1,
    );
    ok("cylinder(20, 40).wrap(text(\"Tessel\", 8), [0, -20, 20], [0, -1, 0], -0.8)");
    fails(
        &format!("{rod}.wrap(rect(140, 10), [0, -20, 20], [0, -1, 0], 1)"),
        "mm goes round",
    );
    fails(
        &format!("{rod}.wrap(rect(10, 60), [0, -20, 20], [0, -1, 0], -1)"),
        "past the end",
    );
}

#[test]
fn patterns_fill_a_face_and_follow_a_line() {
    // A 40 x 20 face with 5 kept free: 30 x 10 holds 7 x 3 places at step 5.
    let n = ok(
        "print(box(40, 20, 4).fill_face([0, 0, 4], [0, 0, 1], 5, 5, \"square\").len()); box(1, 1, 1)",
    );
    assert_eq!(n.log, ["21"]);
    let v = vol(
        "let b = box(40, 20, 4); b.hole(b.fill_face([0, 0, 4], [0, 0, 1], 5, 3, \"hex\"), [0, 0, 1], 3)",
    );
    assert!(v < 3200.0 - 20.0 * PI * 2.25 * 4.0, "{v}");
    fails(
        "box(9, 9, 9).fill_face([0, 0, 9], [0, 0, 1], 2, 6, \"hex\")",
        "up to 4.4 mm works",
    );
    // 3 across with 2 left at the rim: middles 3.5 in, so 33 x 13 holds 7 x 3 at step 5.
    let full = |n: f64, deep: f64| 3200.0 - n * PI * 2.25 * deep;
    let vent = |more: &str| {
        vol(&format!(
            "box(40, 20, 4).fill_holes([0, 0, 4], [0, 0, 1], 3, 5, 2, \"square\"{more})"
        ))
    };
    // Holes this small have 24 sides, 1.1 % less than a true circle.
    near(vent(""), full(21.0, 4.0), 0.012 * 21.0 * PI * 2.25 * 4.0);
    near(
        vent(", 1.5"),
        full(21.0, 1.5),
        0.012 * 21.0 * PI * 2.25 * 1.5,
    );
    fails(
        "box(40, 20, 4).fill_holes([0, 0, 4], [0, 0, 1], 5, 5, 2, \"hex\")",
        "use a step above 5",
    );
    fails(
        "box(9, 9, 9).fill_holes([0, 0, 9], [0, 0, 1], 3, 4, 6, \"hex\")",
        "works",
    );
    near(
        vol("box(2, 2, 2).at_each([[0, 0, 0], [9, 0, 0], [0, 9, 0]])"),
        24.0,
        1e-6,
    );
    // Slivers beside a hole in the very middle once split the face in two.
    for d in [5.0, 6.8, 8.0, 12.0] {
        let b = format!("box(60, 40, 10).hole([0, 0, 10], [0, 0, 1], {d})");
        let v = vol(&format!(
            "{b}.face_outline([20, 10, 10], [0, 0, 1]).extrude(1)"
        ));
        near(v, vol(&b) / 10.0, 0.1);
        ok(&format!(
            "{b}.fill_holes([20, 10, 10], [0, 0, 1], 3, 6, 2, \"hex\")"
        ));
    }
    // Turning with the line, a bar across it stays across it.
    let b =
        ok("box(1, 6, 1).move(0, 0, 0).along([[0, 0, 0], [40, 0, 0], [40, 40, 0]], 2, \"turn\")")
            .solid
            .bounding_box();
    near(b.max.x, 43.0, 1e-6);
    near(b.max.y, 40.5, 1e-6);
}

#[test]
fn sketches_are_taken_from_a_shape() {
    let b = "(box(40, 20, 10) - cylinder(5, 30).move(0, 0, -5))";
    let area = 800.0 - PI * 25.0;
    near(
        vol(&format!(
            "{b}.face_outline([15, 0, 10], [0, 0, 1]).extrude(3)"
        )),
        area * 3.0,
        2.0,
    );
    // It lies on the face it came from.
    let m = ok(&format!(
        "{b}.face_outline([15, 0, 10], [0, 0, 1]).extrude(3)"
    ))
    .solid
    .bounding_box();
    near(m.min.z, 10.0, 1e-5);
    near(
        vol(&format!("{b}.section([0, 0, 5], [0, 0, 1]).extrude(1)")),
        area,
        1.0,
    );
    near(
        vol(&format!("{b}.shadow([0, 0, 30], [0, -1, 0]).extrude(1)")),
        400.0,
        0.1,
    );
    near(
        vol(&format!("let l = {b}.split([10, 0, 0], [1, 0, 0]); l[0]")),
        2000.0,
        0.1,
    );
    fails(
        &format!("{b}.section([0, 0, 50], [0, 0, 1])"),
        "does not pass",
    );
}

#[test]
fn the_guide_shows_the_tools_at_work() {
    let guide = tessel::script::LANGUAGE;
    let from = guide.find("TOOLS EXAMPLE").unwrap();
    let to = from + guide[from..].find("\nSTANDARD HARDWARE").unwrap();
    let src: String = guide[from..to]
        .lines()
        .skip(1)
        .collect::<Vec<_>>()
        .join("\n");
    let m = ok(&src);
    assert_eq!(m.parts.len(), 2);
    assert_eq!(m.extra.threads.len(), 1);
    assert_eq!(m.extra.threads[0].name, "M8");
    // The twisted bar keeps its section all the way.
    near(
        vol("rect(4, 2).sweep([[40, 0, 0], [40, 0, 40]], #{ twist: 360 })"),
        320.0,
        4.0,
    );
}
