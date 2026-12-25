//! Views of solids whose edges, sections and holes are known by hand.
use std::f64::consts::PI;
use std::time::Instant;
use tessel::drawing::{
    Break, Cut, Ink, P2, Shape, Spec, View, area, call, parts, prepared, stamp, view,
};
use tessel::script::{Model, build_simple};

const FRONT: ([f64; 3], [f64; 3]) = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
const TOP: ([f64; 3], [f64; 3]) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);

fn model(src: &str) -> Model {
    build_simple(src).unwrap()
}
fn plain((right, up): ([f64; 3], [f64; 3])) -> Spec {
    Spec {
        centre: false,
        ..Spec::looking(right, up)
    }
}
fn draw(m: &Model, s: &Spec) -> View {
    view(m, &prepared(m).unwrap(), s, &[]).unwrap()
}
fn total(v: &View, ink: Ink) -> f64 {
    v.lines
        .iter()
        .filter(|l| l.ink == ink)
        .map(|l| l.shape.length())
        .sum()
}
fn count(v: &View, ink: Ink) -> usize {
    v.lines.iter().filter(|l| l.ink == ink).count()
}
fn has(v: &View, ink: Ink, a: P2, b: P2) -> bool {
    let near = |p: P2, q: P2| (p[0] - q[0]).hypot(p[1] - q[1]) < 5e-3;
    v.lines.iter().any(|l| {
        l.ink == ink
            && matches!(l.shape, Shape::Line(p, q) if near(p, a) && near(q, b) || near(p, b) && near(q, a))
    })
}
fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() < by, "{a} is not {b}");
}
fn cut_area(v: &View) -> f64 {
    v.faces.iter().flat_map(|(_, r)| r).map(|r| area(r)).sum()
}
fn cut(line: &[(f64, Option<f64>)]) -> Option<Cut> {
    Some(Cut {
        along: [1.0, 0.0, 0.0],
        line: line.to_vec(),
    })
}

#[test]
fn a_box_is_four_lines_from_the_front_and_nine_from_a_corner() {
    let m = model("box(60, 40, 20)");
    let v = draw(&m, &plain(FRONT));
    assert_eq!(
        (v.lines.len(), count(&v, Ink::Visible)),
        (4, 4),
        "{:?}",
        v.lines
    );
    assert!(has(&v, Ink::Visible, [-30.0, 0.0], [30.0, 0.0]));
    assert!(has(&v, Ink::Visible, [30.0, 0.0], [30.0, 20.0]));
    let s = 0.5f64.sqrt();
    let iso = plain((
        [s, s, 0.0],
        [
            -(1.0 / 6.0f64).sqrt(),
            (1.0 / 6.0f64).sqrt(),
            (2.0 / 3.0f64).sqrt(),
        ],
    ));
    let v = draw(&m, &iso);
    assert_eq!(
        (count(&v, Ink::Visible), count(&v, Ink::Hidden)),
        (9, 3),
        "{:?}",
        v.lines
    );
    // Each edge is shortened by the square root of two thirds.
    near(
        total(&v, Ink::Visible),
        3.0 * 120.0 * (2.0 / 3.0f64).sqrt(),
        1e-2,
    );
}

#[test]
fn a_stepped_block_hides_what_lies_behind_the_step() {
    // The step is at the back, so the front hides its foot.
    let m = model(
        "box(60, 40, 20) + box(60, 15, 30).move(0, 12.5, 0) - box(20, 10, 12).move(0, 15.01, -1)",
    );
    let v = draw(&m, &plain(FRONT));
    assert!(
        has(&v, Ink::Visible, [-30.0, 20.0], [30.0, 20.0]),
        "{:?}",
        v.lines
    );
    assert!(has(&v, Ink::Visible, [-30.0, 30.0], [30.0, 30.0]));
    // The pocket in the back shows dashed: two sides and a roof.
    assert!(has(&v, Ink::Hidden, [-10.0, 0.0], [-10.0, 11.0]));
    assert!(has(&v, Ink::Hidden, [10.0, 0.0], [10.0, 11.0]));
    assert!(has(&v, Ink::Hidden, [-10.0, 11.0], [10.0, 11.0]));
    assert_eq!(count(&v, Ink::Hidden), 3, "{:?}", v.lines);
    // From behind, the step itself is what cannot be seen, and the pocket can.
    let back = draw(&m, &plain(([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0])));
    assert!(
        has(&back, Ink::Hidden, [-30.0, 20.0], [30.0, 20.0]),
        "{:?}",
        back.lines
    );
    assert!(has(&back, Ink::Visible, [-10.0, 11.0], [10.0, 11.0]));
    // Hidden lines can be left out.
    let bare = draw(
        &m,
        &Spec {
            hidden: false,
            ..plain(FRONT)
        },
    );
    assert_eq!(count(&bare, Ink::Hidden), 0);
}

#[test]
fn an_edge_that_passes_behind_a_post_is_cut_where_the_post_starts() {
    let m =
        model("box(60, 10, 10).move(0, 20, 0) + box(10, 10, 30) + box(10, 40, 2).move(0, 5, 0)");
    let v = draw(&m, &plain(FRONT));
    assert!(
        has(&v, Ink::Visible, [-30.0, 10.0], [-5.0, 10.0]),
        "{:?}",
        v.lines
    );
    assert!(has(&v, Ink::Hidden, [-5.0, 10.0], [5.0, 10.0]));
    assert!(has(&v, Ink::Visible, [5.0, 10.0], [30.0, 10.0]));
}

#[test]
fn round_edges_are_circles_and_the_sides_of_a_shaft_are_lines() {
    let m = model("cylinder(10, 40)");
    let top = draw(&m, &plain(TOP));
    assert_eq!(top.lines.len(), 1, "{:?}", top.lines);
    let Shape::Arc(c, r, _, sweep) = &top.lines[0].shape else {
        panic!("{:?}", top.lines)
    };
    near(*r, 10.0, 5e-3);
    near(c[0].hypot(c[1]), 0.0, 5e-3);
    near(*sweep, 2.0 * PI, 1e-6);
    let side = draw(
        &m,
        &Spec {
            centre: true,
            ..plain(FRONT)
        },
    );
    assert_eq!(count(&side, Ink::Visible), 4, "{:?}", side.lines);
    near(total(&side, Ink::Visible), 120.0, 0.1);
    // A line through the middle, running past both ends.
    let Some(l) = side.lines.iter().find(|l| l.ink == Ink::Centre) else {
        panic!("no centre line")
    };
    let (a, b) = (l.shape.at(0.0), l.shape.at(1.0));
    near(a[0], 0.0, 1e-2);
    assert!(a[1].min(b[1]) < -1.0 && a[1].max(b[1]) > 41.0);
    // Tilted, the rims are ellipses.
    let s = 0.5f64.sqrt();
    let tilt = draw(&m, &plain(([1.0, 0.0, 0.0], [0.0, s, s])));
    let e = tilt.lines.iter().find_map(|l| match &l.shape {
        Shape::Ellipse(_, m, k, ..) => Some((m[0].hypot(m[1]), *k)),
        _ => None,
    });
    let (major, k) = e.expect("an ellipse");
    near(major, 10.0, 5e-3);
    near(k, s, 1e-3);
}

#[test]
fn rounded_corners_leave_tangent_lines_only_when_asked() {
    let m = model("rounded_rect(40, 30, 5).extrude(10)");
    let v = draw(&m, &plain(FRONT));
    assert_eq!(count(&v, Ink::Visible), 4, "{:?}", v.lines);
    let t = draw(
        &m,
        &Spec {
            tangent: true,
            ..plain(FRONT)
        },
    );
    assert_eq!(count(&t, Ink::Tangent), 2, "{:?}", t.lines);
    assert!(has(&t, Ink::Tangent, [-15.0, 0.0], [-15.0, 10.0]));
    // From above: four sides and four quarter circles.
    let top = draw(&m, &plain(TOP));
    let arcs = top.lines.iter().filter(|l| matches!(l.shape, Shape::Arc(_, r, _, w) if (r - 5.0).abs() < 0.01 && (w - PI / 2.0).abs() < 0.01)).count();
    assert_eq!((top.lines.len(), arcs), (8, 4), "{:?}", top.lines);
}

#[test]
fn a_full_section_has_the_area_the_formula_gives() {
    // A tube of 20 and 12, 50 long: two walls of 50 by 4.
    let m = model("cylinder(10, 50) - cylinder(6, 60).move(0, 0, -5)");
    let v = draw(
        &m,
        &Spec {
            cut: cut(&[(0.0, Some(0.0))]),
            ..plain(FRONT)
        },
    );
    assert_eq!(v.faces.len(), 2);
    near(cut_area(&v), 2.0 * 50.0 * 4.0, 1.0);
    // Across the axis it is a ring.
    let across = Spec {
        cut: Some(Cut {
            along: [1.0, 0.0, 0.0],
            line: vec![(0.0, Some(25.0))],
        }),
        ..plain(TOP)
    };
    let v = draw(&m, &across);
    assert_eq!((v.faces.len(), v.faces[0].1.len()), (1, 2));
    near(cut_area(&v), PI * (100.0 - 36.0), 0.5);
}

#[test]
fn half_and_offset_sections_cut_only_where_the_line_says() {
    let tube = model("cylinder(10, 50) - cylinder(6, 60).move(0, 0, -5)");
    // Only the right half is cut; the left shows the outside.
    let half = Spec {
        cut: cut(&[(0.0, None), (0.0, Some(0.0))]),
        hidden: false,
        ..plain(FRONT)
    };
    let v = draw(&tube, &half);
    near(cut_area(&v), 50.0 * 4.0, 1.0);
    assert!(v.faces.iter().all(|f| f.1[0].iter().all(|p| p[0] > 5.0)));
    // Two holes at different depths, both met by one stepped line, and no line
    // where it steps.
    let plate = model(
        "box(80, 60, 10) - cylinder(5, 20).move(-20, -15, -5) - cylinder(5, 20).move(20, 15, -5)",
    );
    let step = Spec {
        cut: cut(&[(0.0, Some(15.0)), (0.0, Some(-15.0))]),
        ..plain(FRONT)
    };
    let v = draw(&plate, &step);
    near(cut_area(&v), 10.0 * (80.0 - 20.0), 0.5);
    assert!(
        !v.lines
            .iter()
            .any(|l| l.shape.points().iter().all(|p| p[0].abs() < 0.1)),
        "{:?}",
        v.lines
    );
    // A hole that is cut away takes its centre line with it.
    let centres = |cut| {
        let v = draw(
            &plate,
            &Spec {
                cut,
                ..Spec::looking(FRONT.0, FRONT.1)
            },
        );
        count(&v, Ink::Centre)
    };
    assert_eq!(centres(None), 2);
    assert_eq!(centres(cut(&[(0.0, Some(0.0))])), 1);
    assert_eq!(centres(cut(&[(0.0, Some(15.0))])), 2);
    assert_eq!(centres(cut(&[(0.0, None), (0.0, Some(0.0))])), 2);
    // A part can be left whole.
    let two = model(
        "part(\"shell\", cylinder(10, 50) - cylinder(6, 60).move(0, 0, -5)); part(\"pin\", cylinder(5, 60))",
    );
    let s = Spec {
        cut: cut(&[(0.0, Some(0.0))]),
        whole: vec!["pin".into()],
        ..plain(FRONT)
    };
    let v = draw(&two, &s);
    assert!(v.faces.iter().all(|f| f.0 == 0));
    near(cut_area(&v), 400.0, 1.0);
}

#[test]
fn a_detail_keeps_to_its_circle_and_a_break_shortens_the_part() {
    let m = model("box(200, 10, 20)");
    let v = draw(
        &m,
        &Spec {
            circle: Some([100.0, 20.0, 8.0]),
            ..plain(FRONT)
        },
    );
    near(total(&v, Ink::Visible), 16.0, 1e-3);
    let b = Break {
        up: false,
        from: -60.0,
        to: 60.0,
        gap: 5.0,
    };
    let v = draw(
        &m,
        &Spec {
            breaks: vec![b],
            ..plain(FRONT)
        },
    );
    near(v.hi[0] - v.lo[0], 200.0 - 120.0 + 5.0, 1e-3);
    assert_eq!(count(&v, Ink::Break), 2);
    // Its corners are drawn closer in, and remember where they truly are.
    let p = v.pins.iter().find(|p| p.real[0] > 99.9).unwrap();
    near(p.at[0], 100.0 - 115.0, 1e-3);
}

#[test]
fn corners_keep_their_names_when_the_model_changes() {
    let src = |w: f64, h: f64| {
        format!(
            "box({w}, 40, 20) - cylinder(4, 30).move({w} / 2 - 10, 0, -5) - cylinder({h}, 30).move(-{w} / 2 + 10, 0, -5)"
        )
    };
    let (a, b) = (model(&src(60.0, 4.0)), model(&src(75.0, 3.0)));
    assert_ne!(stamp(&a), stamp(&b));
    assert_eq!(stamp(&a), stamp(&model(&src(60.0, 4.0))));
    let top = plain(TOP);
    let v = draw(&a, &top);
    let find = |x: f64, y: f64| {
        v.pins
            .iter()
            .find(|p| (p.at[0] - x).hypot(p.at[1] - y) < 0.01)
            .unwrap_or_else(|| panic!("nothing at {x}, {y}"))
            .name
            .clone()
    };
    let old = [
        find(30.0, 20.0),
        find(20.0, 0.0),
        find(-20.0, 0.0),
        find(24.0, 0.0),
    ];
    let w = view(&b, &prepared(&b).unwrap(), &top, &old).unwrap();
    let now = |i: usize| w.moved[&old[i]].as_ref().unwrap().at;
    near(now(0)[0], 37.5, 1e-3);
    near(now(1)[0], 27.5, 5e-3);
    near(now(2)[0], -27.5, 5e-3);
    near(now(3)[0], 31.5, 5e-3);
    // A place that is gone says so.
    let gone = view(
        &model("box(75, 40, 20)"),
        &prepared(&model("box(75, 40, 20)")).unwrap(),
        &top,
        &old,
    )
    .unwrap();
    assert!(gone.moved[&old[1]].is_none());
    assert!(gone.moved[&old[0]].is_some());
}

#[test]
fn holes_are_read_as_they_are_drilled() {
    let m = model(
        "let p = box(100, 40, 20);
         p -= cylinder(3, 40).move(-40, 0, -10);
         p -= cylinder(3, 40).move(-15, 0, -10) + cylinder(6, 40).move(-15, 0, 14);
         p -= cylinder(3, 40).move(15, 0, 8);
         p -= cylinder(3, 40).move(40, 0, -10) + cone(3, 6, 3).move(40, 0, 17);
         p",
    );
    let v = draw(&m, &plain(TOP));
    assert_eq!(v.holes.len(), 4, "{:#?}", v.holes);
    let h = &v.holes;
    assert!(
        h.iter()
            .all(|h| (h.d - 6.0).abs() < 0.01 && h.pin.is_some() && !h.far),
        "{h:#?}"
    );
    assert!(h[0].depth.is_none() && h[0].bore.is_none() && h[0].sink.is_none());
    let (d, deep) = h[1].bore.expect("a counterbore");
    near(d, 12.0, 0.02);
    near(deep, 6.0, 0.01);
    near(h[2].depth.expect("blind"), 12.0, 0.01);
    let (d, angle) = h[3].sink.expect("a countersink");
    near(d, 12.0, 0.02);
    near(angle, 90.0, 0.3);
    assert!(h[3].depth.is_none());
}

#[test]
fn the_parts_list_counts_like_parts_and_weighs_them() {
    let m = model(
        "part(\"base\", box(100, 50, 10));
         part(\"pin\", box(10, 10, 40).move(20, 0, 10));
         part(\"pin 2\", box(10, 10, 40).move(-20, 0, 10));
         made_of(\"base\", \"6061-T6 aluminium\"); made_of(\"pin\", \"1018 steel\"); made_of(\"pin 2\", \"1018 steel\");",
    );
    let r = parts(&m);
    assert_eq!(r.len(), 2, "{r:?}");
    assert_eq!((r[1].quantity, r[1].parts.clone()), (2, vec![1, 2]));
    let density = |n: &str| tessel::engineering::material(n).unwrap().density;
    near(
        r[0].grams.unwrap(),
        50.0 * density("6061-T6 aluminium"),
        0.05,
    );
    near(r[1].grams.unwrap(), 4.0 * density("1018 steel"), 0.05);
}

#[test]
fn the_window_asks_in_plain_json() {
    let m = model("box(60, 40, 20)");
    let r = call(&m, &serde_json::json!({"do": "views", "views": [
        {"spec": {"right": [1, 0, 0], "up": [0, 0, 1], "hidden": true}},
        {"spec": {"right": [1, 0, 0], "up": [0, 0, 1], "cut": {"along": [1, 0, 0], "line": [[0, 900]]}}},
    ]}))
    .unwrap();
    assert_eq!(
        r["stamp"],
        call(&m, &serde_json::json!({"do": "stamp"})).unwrap()["stamp"]
    );
    assert_eq!(r["views"][0]["lines"].as_array().unwrap().len(), 4);
    assert_eq!(
        r["views"][0]["box"],
        serde_json::json!([-30.0, 0.0, 30.0, 20.0])
    );
    assert!(r["views"][1]["error"].as_str().unwrap().contains("misses"));
}

#[test]
fn six_hundred_thousand_triangles_are_drawn_quickly() {
    // Finely rounded balls over a plate with holes, 81 of them. They are laid
    // out here rather than in the script, which would weld them all first.
    let mut m = model(
        "let p = box(1800, 1800, 90);
         for x in 0..4 { for y in 0..4 { p -= cylinder(40, 200).move(x * 200 - 700, y * 200 - 700, -50); } }
         part(\"plate\", p);
         part(\"ball\", sphere(80).move(-800, -800, 160));",
    );
    let (ball, solid) = (m.parts[1].clone(), m.solids[1].clone());
    for i in 1..81 {
        let by = [(i % 9) as f32 * 200.0, (i / 9) as f32 * 200.0];
        let mut b = ball.clone();
        b.name = format!("ball {i}");
        for v in &mut b.mesh.verts {
            v[0] += by[0];
            v[1] += by[1];
        }
        m.parts.push(b);
        m.solids.push(solid.clone());
    }
    let n: usize = m.parts.iter().map(|p| p.mesh.tris.len()).sum();
    assert!(n > 600_000, "only {n} triangles");
    let t = Instant::now();
    let prep = prepared(&m).unwrap();
    let ready = t.elapsed();
    let mut took = Vec::new();
    let s = 0.5f64.sqrt();
    for (right, up) in [
        FRONT,
        TOP,
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        (
            [s, s, 0.0],
            [
                -(1.0 / 6.0f64).sqrt(),
                (1.0 / 6.0f64).sqrt(),
                (2.0 / 3.0f64).sqrt(),
            ],
        ),
    ] {
        let t = Instant::now();
        let v = view(&m, &prep, &Spec::looking(right, up), &[]).unwrap();
        took.push((t.elapsed(), v.lines.len()));
    }
    // Far above what it takes, so that a busy computer does not fail it.
    let slowest = took.iter().map(|t| t.0).max().unwrap();
    assert!(ready.as_secs_f64() < 5.0 && slowest.as_secs_f64() < 2.0);
    eprintln!("{n} triangles: ready in {ready:?}, views {took:?}");
}

#[test]
fn a_ball_is_one_circle_from_anywhere() {
    let m = model("sphere(80)");
    let s = 0.5f64.sqrt();
    for up in [[0.0, 0.0, 1.0], [0.0, s, s], [0.3, 0.7, 0.4]] {
        let v = draw(&m, &plain(([1.0, 0.2, 0.0], up)));
        let [l] = &v.lines[..] else {
            panic!("{:?}", v.lines)
        };
        let Shape::Arc(c, r, _, sweep) = &l.shape else {
            panic!("{l:?}")
        };
        near(*r, 80.0, 5e-3);
        near(c[0].hypot(c[1]), 0.0, 5e-3);
        near(*sweep, 2.0 * PI, 1e-6);
    }
}

#[test]
fn flats_seen_from_their_edge_and_long_bevels_keep_their_lines() {
    // Rounded at the front only: its sides run back from the curve.
    let foot = model("(rounded_rect(50, 40, 5) + rect(50, 10).move(0, 15)).extrude(6)");
    let v = draw(&foot, &plain(FRONT));
    assert!(
        has(&v, Ink::Visible, [-25.0, 0.0], [-25.0, 6.0]),
        "{:?}",
        v.lines
    );
    assert!(has(&v, Ink::Visible, [25.0, 0.0], [25.0, 6.0]));
    // The long sides of a rounded plate are straight, not a wide arc.
    let top = draw(&foot, &plain(TOP));
    assert!(
        has(&top, Ink::Visible, [-20.0, -20.0], [20.0, -20.0]),
        "{:?}",
        top.lines
    );
}

/// The drafting board keeps its own copy of the ISO 286 tables. It must say
/// what the script's `iso_fit` says.
#[test]
fn the_drawing_and_the_script_use_the_same_fit_tables() {
    let src = include_str!("../ui/src/draft/fits.ts");
    let row = |block: &str, key: &str| -> Vec<f64> {
        let body = &src[src.find(block).expect(block)..];
        let at = body.find(&format!("\n  {key}: [")).expect(key);
        let line = &body[at + 1..];
        let line = &line[line.find('[').unwrap() + 1..line.find(']').unwrap()];
        line.split(',').map(|n| n.trim().parse().unwrap()).collect()
    };
    let sizes = [
        3., 6., 10., 18., 30., 50., 80., 120., 180., 250., 315., 400., 500.,
    ];
    let mut checked = 0;
    for (i, &size) in sizes.iter().enumerate() {
        for grade in 5..=11 {
            let it = row("export const IT:", &grade.to_string())[i];
            for letter in ["d", "e", "f", "g", "h", "k", "m", "n", "p"] {
                let dev = row("export const SHAFT:", letter)[i];
                let (lo, hi) = match letter {
                    "k" if grade > 7 => (0.0, it),
                    "k" | "m" | "n" | "p" => (dev, dev + it),
                    _ => (dev - it, dev),
                };
                let z = tessel::engineering::zone(&format!("{letter}{grade}"), size).unwrap();
                assert!(
                    (z.0 - lo / 1000.0).abs() < 1e-9 && (z.1 - hi / 1000.0).abs() < 1e-9,
                    "{letter}{grade} on {size}: {z:?}, not {lo}, {hi}"
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 13 * 7 * 9);
}

/// Whether two answers say the same, to a thousandth.
fn alike(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    use serde_json::Value::{Array, Number, Object};
    match (a, b) {
        (Number(x), Number(y)) => (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 2e-3,
        (Array(x), Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| alike(x, y)),
        (Object(x), Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| alike(v, w)))
        }
        _ => a == b,
    }
}

/// The screen's tests draw from answers kept in a file. They must be what is really said here.
/// `FIXTURE=write` writes them again, for the specs the file lists.
#[test]
fn the_screen_tests_use_real_answers() {
    use serde_json::{Value, json};
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/ui/src/draft/views.fixture.json"
    );
    let kept: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let specs = kept["specs"].as_array().unwrap();
    let ask = |which: &str, pins: &[Vec<String>]| -> Value {
        let views: Vec<Value> = (0..specs.len())
            .map(|i| json!({"spec": specs[i], "pins": pins.get(i).cloned().unwrap_or_default()}))
            .collect();
        let m = model(kept["models"][which].as_str().unwrap());
        call(&m, &json!({"do": "views", "views": views})).unwrap()
    };
    let before = ask("before", &[]);
    let pins: Vec<Vec<String>> = before["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let l = v["pins"].as_array().into_iter().flatten();
            l.map(|p| p["n"].as_str().unwrap().to_string()).collect()
        })
        .collect();
    let now = json!({"models": kept["models"], "specs": specs, "before": before, "after": ask("after", &pins)});
    if std::env::var("FIXTURE").is_ok_and(|v| v == "write") {
        std::fs::write(path, format!("{now}\n")).unwrap();
        return;
    }
    // Which build wrote the stamp does not matter, only that the two models differ.
    for k in ["before", "after"] {
        assert!(alike(&now[k]["parts"], &kept[k]["parts"]), "parts {k}");
        for (i, (a, b)) in now[k]["views"]
            .as_array()
            .unwrap()
            .iter()
            .zip(kept[k]["views"].as_array().unwrap())
            .enumerate()
        {
            assert!(
                alike(a, b),
                "view {i} {k}: run with FIXTURE=write if this is meant"
            );
        }
    }
}

/// Letters for a printout come as outlines, or not at all: never a wrong word.
#[test]
fn letters_a_pdf_lacks_are_outlines_or_refused() {
    let e = tessel::drawing::letters("سلام").unwrap_err();
    assert!(e.contains("change shape"), "{e}");
    // Which fonts there are depends on the computer, so only what came is judged.
    if let Ok(v) = tessel::drawing::letters("ЖО") {
        for c in ["Ж", "О"] {
            let l = &v["letters"][c];
            let w = l["w"].as_f64().unwrap();
            assert!((0.5..1.2).contains(&w), "{c} is {w} wide");
            let lines = l["lines"].as_array().unwrap();
            assert_eq!(lines.len(), if c == "О" { 2 } else { 1 });
            let tall = lines
                .iter()
                .flat_map(|l| l.as_array().unwrap())
                .map(|p| p[1].as_f64().unwrap())
                .fold(0.0, f64::max);
            assert!((0.65..0.8).contains(&tall), "{c} is {tall} tall");
        }
    }
}
