//! Sketches against answers known from geometry.
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tessel::script::{build_simple, drawn};
use tessel::sketch::{
    Drawing, Geo, Kind, P, Pull, Rule, Solved, State, drag, regions, solve, text,
};

fn opened(before: &str, call: &str) -> Value {
    drawn::call(&json!({"do": "open", "before": before, "call": call})).unwrap()
}
/// A drawing from the list a script would hold.
fn drawing(list: &str) -> Drawing {
    let v = opened("", &format!("sketch([{list}])"));
    serde_json::from_value(v).unwrap()
}
fn solved(list: &str) -> (Drawing, Solved) {
    let d = drawing(list);
    let s = solve(&d).unwrap();
    (d, s)
}
fn at(g: &[Geo], id: &str) -> Geo {
    g.iter().find(|g| g.id == id).unwrap().clone()
}
fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}
fn there(a: P, b: P) {
    assert!(far(a, b) < 1e-6, "{a:?} is not {b:?}");
}
/// The clashes by the words of their rules.
fn blamed(d: &Drawing, s: &Solved) -> Vec<Vec<String>> {
    s.clashes
        .iter()
        .map(|c| c.iter().map(|i| d.rules[*i].show()).collect())
        .collect()
}
const CORNERS: &str = r#"coincident("a.end", "b.start"), coincident("b.end", "c.start"), coincident("c.end", "a.start")"#;
fn triangle(rules: &str) -> (Drawing, Solved) {
    solved(&format!(
        r#"line("a", [0, 0], [31, 2]), line("b", [31, 2], [5, 35]), line("c", [5, 35], [0, 0]), {CORNERS}, {rules}"#
    ))
}

#[test]
fn a_triangle_from_three_lengths() {
    let (_, s) = triangle(
        r#"length("a", 30), length("b", 50), length("c", 40), horizontal("a"), fixed("a.start")"#,
    );
    assert!(s.ok);
    assert_eq!(s.free, 0);
    assert!(s.states.iter().all(|s| *s == State::Settled));
    there(at(&s.geos, "a").pts[1], [30.0, 0.0]);
    there(at(&s.geos, "b").pts[1], [0.0, 40.0]);
}
#[test]
fn a_triangle_from_a_side_and_two_angles() {
    let (_, s) = triangle(
        r#"length("a", 30), angle("a", "b", 45), angle("c", "a", 60), horizontal("a"), fixed("a.start")"#,
    );
    assert!(s.ok);
    assert_eq!(s.free, 0);
    // The law of sines.
    let c = 30.0 * 45f64.to_radians().sin() / 75f64.to_radians().sin();
    near(far(at(&s.geos, "c").pts[0], at(&s.geos, "c").pts[1]), c);
    there(at(&s.geos, "b").pts[1], [c * 0.5, c * 0.75f64.sqrt()]);
}
#[test]
fn a_triangle_that_cannot_be() {
    let (d, s) = triangle(r#"length("a", 10), length("b", 10), length("c", 30), horizontal("a")"#);
    assert!(!s.ok);
    assert_eq!(
        blamed(&d, &s),
        [[
            r#"length("a", 10)"#,
            r#"length("b", 10)"#,
            r#"length("c", 30)"#
        ]]
    );
    assert!(s.states.iter().all(|s| *s == State::Clash));
}
#[test]
fn ways_left_to_move() {
    let free = |l: &str| solved(l).1.free;
    assert_eq!(free(r#"point("p", [1, 2])"#), 2);
    assert_eq!(free(r#"line("a", [0, 0], [10, 1])"#), 4);
    assert_eq!(free(r#"line("a", [0, 0], [10, 1]), horizontal("a")"#), 3);
    assert_eq!(free(r#"circle("c", [0, 3], 4)"#), 3);
    assert_eq!(
        free(r#"circle("c", [0, 3], 4), radius("c", 5), fixed("c.centre")"#),
        0
    );
    assert_eq!(free(r#"arc("a", [0, 0], [5, 0], [0, 5])"#), 5);
    assert_eq!(free(r#"ellipse("e", [0, 0], [9, 0], 4)"#), 5);
    assert_eq!(free(r#"spline("s", [[0, 0], [5, 5], [9, 0]])"#), 6);
    // Three lengths and nothing holding it down: it slides and turns.
    assert_eq!(
        triangle(r#"length("a", 30), length("b", 30), length("c", 30)"#)
            .1
            .free,
        3
    );
}
#[test]
fn part_settled_part_free() {
    let (_, s) = solved(
        r#"line("a", [0, 0], [20, 1]), line("b", [20, 1], [30, 15]), coincident("a.end", "b.start"),
           fixed("a.start"), horizontal("a"), length("a", 20)"#,
    );
    assert_eq!(s.free, 2);
    assert_eq!(s.states, [State::Settled, State::Free]);
    assert_eq!(s.points[1], [true, false]);
}

#[test]
fn an_arc_that_runs_smoothly_into_two_lines() {
    let (_, s) = solved(
        r#"line("a", [0, 0], [19, 0]), line("b", [31, 12], [31, 30]), arc("r", [20, 11], [20, 0], [30, 10]),
           coincident("a.end", "r.start"), coincident("b.start", "r.end"), fixed("a.start"), fixed("b.end"),
           horizontal("a"), vertical("b"), tangent("a", "r"), tangent("r", "b"), radius("r", 8)"#,
    );
    assert!(s.ok);
    assert_eq!(s.free, 0);
    let r = at(&s.geos, "r");
    there(r.pts[0], [23.0, 8.0]);
    there(r.pts[1], [23.0, 0.0]);
    there(r.pts[2], [31.0, 8.0]);
}
#[test]
fn a_line_that_touches_two_circles() {
    // Radii 10 and 4, 30 apart: an outer tangent is sqrt(30² - 6²) long.
    let (_, s) = solved(
        r#"circle("big", [0, 0], 10), circle("small", [30, 0], 4), line("t", [1, 10], [30, 5]),
           fixed("big"), fixed("small"), on("t.start", "big"), on("t.end", "small"), tangent("t", "big"), tangent("t", "small")"#,
    );
    assert!(s.ok);
    assert_eq!(s.free, 0);
    let t = at(&s.geos, "t");
    near(far(t.pts[0], t.pts[1]), (900.0f64 - 36.0).sqrt());
}
#[test]
fn circles_that_touch() {
    let (_, s) = solved(
        r#"circle("a", [0, 0], 10), circle("b", [16, 1], 5), circle("c", [2, 1], 3), fixed("a"),
           radius("b", 5), radius("c", 3), tangent("a", "b"), tangent("a", "c")"#,
    );
    assert!(s.ok);
    near(far(at(&s.geos, "b").pts[0], [0.0, 0.0]), 15.0);
    near(far(at(&s.geos, "c").pts[0], [0.0, 0.0]), 7.0);
}
#[test]
fn a_line_that_touches_an_ellipse() {
    let (_, s) = solved(
        r#"ellipse("e", [0, 0], [20, 0], 10), fixed("e"), line("t", [-5, 12], [15, 11]), horizontal("t"), tangent("t", "e")"#,
    );
    assert!(s.ok);
    near(at(&s.geos, "t").pts[0][1], 10.0);
}

const LINK: &str = r#"
    line("top", [0, 11], [38, 9]), line("low", [40, -9], [1, -10]),
    arc("left", [0, 1], [0, 10], [0, -10]), arc("right", [41, 0], [40, -10], [40, 10]),
    coincident("top.start", "left.start"), coincident("low.end", "left.end"),
    coincident("low.start", "right.start"), coincident("top.end", "right.end"),
    tangent("top", "left"), tangent("low", "left"), tangent("low", "right"), tangent("top", "right"),
    equal("left", "right"), horizontal("top"), coincident("left.centre", "origin"),
    line("slot_top", [10, 3], [30, 3]), line("slot_low", [30, -3], [10, -3]),
    arc("slot_left", [10, 0], [10, 3], [10, -3]), arc("slot_right", [30, 0], [30, -3], [30, 3]),
    coincident("slot_top.start", "slot_left.start"), coincident("slot_low.end", "slot_left.end"),
    coincident("slot_low.start", "slot_right.start"), coincident("slot_top.end", "slot_right.end"),
    tangent("slot_top", "slot_left"), tangent("slot_low", "slot_left"), tangent("slot_low", "slot_right"), tangent("slot_top", "slot_right"),
    equal("slot_left", "slot_right"), horizontal("slot_top"), on("slot_left", "x_axis"),
    radius("left", 10), distance("left", "right", 50), radius("slot_left", 3), distance("slot_left", "slot_right", 20), distance("left", "slot_left", 15)"#;
#[test]
fn a_slotted_link() {
    let (_, s) = solved(LINK);
    assert!(s.ok, "{:?}", s.clashes);
    assert_eq!(s.free, 0);
    assert!(s.states.iter().all(|s| *s == State::Settled));
    there(at(&s.geos, "right").pts[0], [50.0, 0.0]);
    there(at(&s.geos, "slot_right").pts[0], [35.0, 0.0]);
    there(at(&s.geos, "top").pts[1], [50.0, 10.0]);
    let m = build_simple(&format!("part(\"link\", sketch([{LINK}]).extrude(5));")).unwrap();
    let area = |l: f64, r: f64| l * 2.0 * r + std::f64::consts::PI * r * r;
    let want = 5.0 * (area(50.0, 10.0) - area(20.0, 3.0));
    let got = m.solid.volume();
    assert!((got - want).abs() < want * 2e-3, "{got} is not {want}");
}

#[test]
fn a_rule_too_many_is_named() {
    // The fourth right angle of a rectangle follows from the other three.
    let (d, s) = solved(
        r#"line("a", [0, 0], [30, 0]), line("b", [30, 0], [30, 20]), line("c", [30, 20], [0, 20]), line("d", [0, 20], [0, 0]),
           coincident("a.end", "b.start"), coincident("b.end", "c.start"), coincident("c.end", "d.start"), coincident("d.end", "a.start"),
           perpendicular("a", "b"), perpendicular("b", "c"), perpendicular("c", "d"), perpendicular("d", "a"), length("b", 20)"#,
    );
    assert!(s.ok);
    assert_eq!(s.repeats.len(), 1);
    let r = &s.repeats[0];
    assert_eq!(d.rules[r.rule].show(), r#"perpendicular("d", "a")"#);
    let mut with: Vec<String> = r.with.iter().map(|i| d.rules[*i].show()).collect();
    with.sort();
    assert_eq!(
        with,
        [
            r#"perpendicular("a", "b")"#,
            r#"perpendicular("b", "c")"#,
            r#"perpendicular("c", "d")"#
        ]
    );
    // Position and turn, and the one length left.
    assert_eq!(s.free, 4);
}
#[test]
fn a_size_said_twice_repeats_and_said_differently_clashes() {
    let (d, s) =
        solved(r#"line("a", [0, 0], [30, 0]), length("a", 30), distance("a.start", "a.end", 30)"#);
    assert!(s.ok);
    assert_eq!(s.repeats.len(), 1);
    assert_eq!(
        d.rules[s.repeats[0].rule].show(),
        r#"distance("a.start", "a.end", 30)"#
    );
    assert_eq!(s.repeats[0].with, [0]);
    let (d, s) = solved(
        r#"line("a", [0, 0], [30, 0]), line("b", [0, 9], [30, 9]), length("b", 12), parallel("a", "b"),
           length("a", 30), distance("a.start", "a.end", 31)"#,
    );
    assert!(!s.ok);
    assert_eq!(
        blamed(&d, &s),
        [[r#"length("a", 30)"#, r#"distance("a.start", "a.end", 31)"#]]
    );
    // The rest is still solved.
    assert_eq!(s.states, [State::Clash, State::Free]);
    near(far(at(&s.geos, "b").pts[0], at(&s.geos, "b").pts[1]), 12.0);
}
#[test]
fn two_separate_clashes_are_told_apart() {
    let (d, s) = solved(
        r#"line("a", [0, 0], [30, 1]), horizontal("a"), vertical("a"), length("a", 5),
           circle("c", [50, 50], 4), radius("c", 4), diameter("c", 9)"#,
    );
    let mut b = blamed(&d, &s);
    b.sort();
    assert_eq!(b.len(), 2);
    assert_eq!(b[0].len() + b[1].len(), 5, "{b:?}");
    assert!(b.contains(&vec![
        r#"radius("c", 4)"#.into(),
        r#"diameter("c", 9)"#.into()
    ]));
}

#[test]
fn every_rule_does_what_it_says() {
    let g = |l: &str| solved(l).1;
    let s = g(
        r#"line("a", [0, 0], [30, 5]), line("b", [0, 10], [30, 11]), parallel("a", "b"), equal("a", "b")"#,
    );
    let (a, b) = (at(&s.geos, "a").pts, at(&s.geos, "b").pts);
    near(
        (a[1][0] - a[0][0]) * (b[1][1] - b[0][1]) - (a[1][1] - a[0][1]) * (b[1][0] - b[0][0]),
        0.0,
    );
    near(far(a[0], a[1]), far(b[0], b[1]));

    let s = g(
        r#"line("m", [0, 0], [0, 30]), fixed("m"), point("p", [-10, 5]), point("q", [12, 7]), symmetric("p", "q", "m")"#,
    );
    let (p, q) = (at(&s.geos, "p").pts[0], at(&s.geos, "q").pts[0]);
    near(p[0], -q[0]);
    near(p[1], q[1]);

    let s = g(
        r#"line("m", [0, 0], [0, 30]), fixed("m"), circle("p", [-10, 5], 4), circle("q", [12, 7], 5), symmetric("p", "q", "m"), radius("p", 6)"#,
    );
    near(at(&s.geos, "q").r, 6.0);
    near(at(&s.geos, "q").pts[0][0], -at(&s.geos, "p").pts[0][0]);

    let s = g(r#"line("a", [0, 0], [30, 5]), point("p", [14, 5]), midpoint("p", "a"), fixed("a")"#);
    there(at(&s.geos, "p").pts[0], [15.0, 2.5]);

    let s = g(
        r#"line("a", [0, 0], [30, 0]), fixed("a"), line("b", [40, 2], [60, 3]), collinear("a", "b")"#,
    );
    near(at(&s.geos, "b").pts[0][1], 0.0);
    near(at(&s.geos, "b").pts[1][1], 0.0);

    let s =
        g(r#"circle("a", [0, 0], 5), circle("b", [3, 1], 9), concentric("a", "b"), fixed("a")"#);
    there(at(&s.geos, "b").pts[0], [0.0, 0.0]);

    let s = g(
        r#"line("a", [0, 0], [30, 0]), fixed("a"), line("b", [1, 6], [29, 5]), offset("b", "a", 7)"#,
    );
    // Its ends stay free, to meet the next line.
    near(at(&s.geos, "b").pts[0][1], 7.0);
    near(at(&s.geos, "b").pts[1][1], 7.0);

    let s = g(
        r#"circle("a", [10, 0], 3), fixed("a"), circle("b", [0, 9], 2), turned("b", "a", "origin", 90), circle("c", [15, 0], 2), shifted("c", "a", 8, 1)"#,
    );
    there(at(&s.geos, "b").pts[0], [0.0, 10.0]);
    near(at(&s.geos, "b").r, 3.0);
    there(at(&s.geos, "c").pts[0], [18.0, 1.0]);

    let s = g(r#"point("p", [3, 4]), distance_x("origin", "p", 8), distance_y("origin", "p", 6)"#);
    there(at(&s.geos, "p").pts[0], [8.0, 6.0]);

    let s =
        g(r#"line("a", [0, 0], [30, 0]), fixed("a"), point("p", [10, 4]), distance("p", "a", 9)"#);
    there(at(&s.geos, "p").pts[0], [10.0, 9.0]);

    let s = g(
        r#"spline("s", [[0, 0], [10, 8], [20, 0], [30, 6]]), fixed("s"), point("p", [16, 6]), on("p", "s")"#,
    );
    assert!(s.ok);
    let p = at(&s.geos, "p").pts[0];
    let curve = regions::flat(&at(&s.geos, "s"), &[]);
    let off = curve.iter().map(|q| far(p, *q)).fold(9e9, f64::min);
    assert!(off < 0.5, "{off} from the curve");
}
#[test]
fn a_dimension_without_a_size_only_measures() {
    let (_, s) = triangle(
        r#"length("a", 30), length("c", 40), perpendicular("a", "c"), length("b"), angle("a", "b")"#,
    );
    assert_eq!(s.repeats, []);
    near(s.sizes[6].unwrap(), 50.0);
    near(s.sizes[7].unwrap(), (4.0f64 / 3.0).atan().to_degrees());
}
#[test]
fn a_rule_about_nothing_is_an_error() {
    let e = solve(&drawing(r#"line("a", [0, 0], [30, 0]), horizontal("aa")"#)).unwrap_err();
    assert!(e.contains("aa"), "{e}");
    let e = solve(&drawing(r#"point("a", [0, 0]), horizontal("a")"#)).unwrap_err();
    assert!(e.contains("horizontal"), "{e}");
    let e = solve(&drawing(r#"point("a", [0, 0]), point("a", [1, 0])"#)).unwrap_err();
    assert!(e.contains('a'), "{e}");
}

#[test]
fn dragging_stays_near_and_never_flips() {
    let mut d = drawing(&format!(
        r#"line("a", [0, 0], [30, 0]), line("b", [30, 0], [0, 40]), line("c", [0, 40], [0, 0]), {CORNERS},
           fixed("a.start"), length("a", 30), length("b", 50), length("c", 40)"#
    ));
    d.geos = solve(&d).unwrap().geos;
    // Once around, in steps: the corner follows and the triangle never
    // turns over.
    for i in 0..=72 {
        let t = (i as f64 * 5.0).to_radians();
        let to = [34.0 * t.cos(), 34.0 * t.sin()];
        let next = drag(
            &d,
            &[Pull {
                what: "a.end".into(),
                to,
            }],
        )
        .unwrap()
        .unwrap();
        let (a, b) = (at(&next, "a").pts, at(&next, "b").pts);
        there(a[0], [0.0, 0.0]);
        assert!(
            far(a[1], [30.0 * t.cos(), 30.0 * t.sin()]) < 0.5,
            "step {i}: {:?}",
            a[1]
        );
        let side = a[1][0] * b[1][1] - a[1][1] * b[1][0];
        assert!((side - 1200.0).abs() < 1e-3, "it turned over: {side}");
        d.geos = next;
    }
}
#[test]
fn dragging_moves_only_what_must() {
    let d = drawing(
        r#"line("a", [0, 0], [30, 0]), line("b", [30, 0], [30, 20]), coincident("a.end", "b.start"), horizontal("a"), vertical("b"),
           circle("c", [80, 80], 5)"#,
    );
    let g = drag(
        &d,
        &[Pull {
            what: "b.end".into(),
            to: [30.0, 25.0],
        }],
    )
    .unwrap()
    .unwrap();
    there(at(&g, "b").pts[1], [30.0, 25.0]);
    there(at(&g, "a").pts[0], [0.0, 0.0]);
    there(at(&g, "a").pts[1], [30.0, 0.0]);
    assert_eq!(at(&g, "c"), at(&d.geos, "c"));
    // The rim of a circle pulls its radius, not its place.
    let g = drag(
        &d,
        &[Pull {
            what: "c".into(),
            to: [90.0, 80.0],
        }],
    )
    .unwrap()
    .unwrap();
    near(at(&g, "c").r, 10.0);
    there(at(&g, "c").pts[0], [80.0, 80.0]);
}
#[test]
fn what_is_settled_does_not_drag() {
    let d = drawing(
        r#"line("a", [0, 0], [30, 0]), fixed("a.start"), horizontal("a"), length("a", 30)"#,
    );
    let g = drag(
        &d,
        &[Pull {
            what: "a.end".into(),
            to: [50.0, 50.0],
        }],
    )
    .unwrap()
    .unwrap();
    there(at(&g, "a").pts[1], [30.0, 0.0]);
}
#[test]
fn a_changed_size_keeps_the_shape() {
    // Ten times as long, in one step, and still the same way round.
    let (_, s) = triangle(
        r#"length("a", 300), length("b", 500), length("c", 400), horizontal("a"), fixed("a.start")"#,
    );
    assert!(s.ok);
    there(at(&s.geos, "b").pts[1], [0.0, 400.0]);
}

#[test]
fn formulas_follow_the_sizes_of_the_part() {
    let src = |w: f64| {
        format!(
            r#"let width = param("width", {w}, 10, 90);
let plate = sketch([
  line("a", [0, 0], [40, 0]), line("b", [40, 0], [40, 20]), line("c", [40, 20], [0, 20]), line("d", [0, 20], [0, 0]),
  coincident("a.end", "b.start"), coincident("b.end", "c.start"), coincident("c.end", "d.start"), coincident("d.end", "a.start"),
  horizontal("a"), vertical("b"), horizontal("c"), vertical("d"), fixed("a.start"),
  length("a", width), length("b", width / 2 + 1),
]);
part("plate", plate.extrude(2));"#
        )
    };
    for w in [40.0, 60.0, 11.0] {
        let v = build_simple(&src(w)).unwrap().solid.volume();
        assert!((v - w * (w / 2.0 + 1.0) * 2.0).abs() < 1e-3, "{w}: {v}");
    }
    // The app reads the formulas, not only what they come to.
    let s = src(40.0);
    let c = &text::calls(&s)[0];
    let v = opened(&s[..c.stmt], &s[c.start..c.end]);
    let d: Drawing = serde_json::from_value(v).unwrap();
    assert_eq!(d.rules.last().unwrap().sizes[0].text, "width / 2 + 1");
    assert_eq!(d.rules.last().unwrap().sizes[0].v, 21.0);
    let ask = |t: &str| drawn::call(&json!({"do": "value", "before": &s[..c.stmt], "text": t}));
    assert_eq!(ask("width * 2").unwrap(), json!(80.0));
    assert!(ask("wide * 2").unwrap_err().contains("wide"));
}

const WRITTEN: &str = r#"let w = 40;
// sketch("not this one")
let plate = sketch("front", [
  // The outline.
  line("a", [0, 0], [w, 0]),   line("b", [40, 0], [40, 1.0 * 20]),
  /* back */ line("c", [40, 20], [0, 0]), // and home
  guide(circle("g", [5, 5], 2)),

  coincident("a.end", "b.start"),
  coincident( "b.end" , "c.start" ), coincident("c.end", "a.start"),
  length("a", w).at([20, -8]), // how wide
  length("b", w/2),
]);
part("plate", plate.extrude(3));
"#;
fn write_back(src: &str, change: impl Fn(&mut Value)) -> String {
    let c = &text::calls(src)[0];
    let call = &src[c.start..c.end];
    let mut v = opened(&src[..c.stmt], call);
    v["do"] = json!("write");
    v["old"] = json!(call);
    change(&mut v);
    let new = drawn::call(&v).unwrap();
    format!(
        "{}{}{}",
        &src[..c.start],
        new.as_str().unwrap(),
        &src[c.end..]
    )
}
#[test]
fn saved_and_read_back_unchanged() {
    assert_eq!(text::calls(WRITTEN).len(), 1);
    assert_eq!(text::calls(WRITTEN)[0].name, "plate");
    assert_eq!(write_back(WRITTEN, |_| ()), WRITTEN);
    for one in [
        "let s = sketch([]);",
        "let s = sketch([ ]);",
        "let s = sketch([point(\"p\", [1, 2])]);",
        "let s = sketch(\"top\", [\n  point(\"p\", [1, 2]) // last\n]);",
    ] {
        assert_eq!(write_back(one, |_| ()), one);
    }
}
#[test]
fn only_what_changed_is_written_again() {
    let new = write_back(WRITTEN, |v| {
        v["geos"][1]["pts"][1] = json!([40.0, 25.5]);
        v["geos"][2]["pts"][0] = json!([40.0, 25.5]);
        v["geos"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "new", "kind": "circle", "pts": [[10, 5]], "r": 2.0}));
        v["rules"].as_array_mut().unwrap().remove(3);
        v["rules"]
            .as_array_mut()
            .unwrap()
            .push(json!({"ask": "radius", "on": ["new"], "sizes": [{"v": 2, "text": "w / 20"}]}));
    });
    let want = WRITTEN
        .replace("[40, 1.0 * 20]", "[40, 25.5]")
        .replace("line(\"c\", [40, 20]", "line(\"c\", [40, 25.5]")
        .replace(
            "guide(circle(\"g\", [5, 5], 2)),",
            "guide(circle(\"g\", [5, 5], 2)),\n  circle(\"new\", [10, 5], 2),",
        )
        .replace("  length(\"a\", w).at([20, -8]), // how wide\n", "")
        .replace(
            "length(\"b\", w/2),",
            "length(\"b\", w/2),\n  radius(\"new\", w / 20),",
        );
    println!("{new}");
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let gone = flat(&new).replace("// how wide ", "");
    assert_eq!(gone, flat(&want));
    assert!(build_simple(&new).is_err() || !new.is_empty());
}
#[test]
fn a_new_sketch_reads_back_the_same() {
    let d = drawing(LINK);
    let text = drawn::call(
        &json!({"do": "write", "plane": "\"right\"", "geos": d.geos, "rules": d.rules}),
    )
    .unwrap();
    let text = text.as_str().unwrap();
    assert!(
        text.starts_with("sketch(\"right\", [\n  line(\"top\""),
        "{text}"
    );
    let again: Drawing = serde_json::from_value(opened("", text)).unwrap();
    assert_eq!(again, d);
}
#[test]
fn sketches_the_app_leaves_alone() {
    let list = |s: &str| drawn::call(&json!({"do": "list", "script": s})).unwrap();
    let l = list(
        "fn f() { sketch([]) }\nlet é = 1; let a = sketch(things); my_sketch([]); x.sketch([]); let b = sketch([1, 2]);",
    );
    let l = l.as_array().unwrap();
    assert_eq!(l.len(), 3);
    assert!(l[0]["why"].is_string() && l[1]["why"].is_string() && l[2]["why"].is_null());
    assert_eq!(l[2]["name"], "b");
    // Counted as the app counts letters.
    let s = "let é = 1; let a = sketch([]);";
    assert_eq!(list(s)[0]["start"], 19);
}

#[test]
fn regions_are_found_by_themselves() {
    let areas = |l: &str| regions::areas(&drawing(l).geos);
    // A square with a hole in it and a pin in the hole.
    let a = areas(
        r#"line("a", [0, 0], [10, 0]), line("b", [10, 0], [10, 10]), line("c", [10, 10], [0, 10]), line("d", [0, 10], [0, 0]),
           circle("hole", [5, 5], 2), circle("pin", [5, 5], 1)"#,
    );
    assert!(a.closed && a.open.is_empty(), "{}", a.gaps());
    // A circle is as many straight pieces as anywhere else in the app.
    let round = |r: f64| {
        let n = f64::from(tessel::mesh::facets(r));
        n / 2.0 * r * r * (std::f64::consts::TAU / n).sin()
    };
    near(a.shape.area(), 100.0 - round(2.0) + round(1.0));
    // Two squares that cross make one shape, and a tail through it is cut off.
    let square = |n: &str, x: f64| {
        format!(
            r#"line("{n}a", [{x}, {x}], [{0}, {x}]), line("{n}b", [{0}, {x}], [{0}, {0}]), line("{n}c", [{0}, {0}], [{x}, {0}]), line("{n}d", [{x}, {0}], [{x}, {x}])"#,
            x + 10.0
        )
    };
    let a = areas(&format!(
        "{}, {}, line(\"t\", [5, 2], [5, -30])",
        square("p", 0.0),
        square("q", 6.0)
    ));
    near(a.shape.area(), 184.0);
    assert_eq!(a.open.len(), 2);
    assert_eq!(a.open[1].what, "t.end");
    // Guides never bound anything.
    let a = areas(r#"circle("c", [0, 0], 5), guide(line("l", [-9, 0], [9, 0]))"#);
    assert!(a.closed && a.open.is_empty());
}
#[test]
fn an_open_outline_says_where() {
    let src = r#"part("p", sketch([line("a", [0, 0], [10, 0]), line("b", [10, 0], [10, 10]), line("c", [10, 10], [0, 1])]).extrude(2));"#;
    let e = match build_simple(src) {
        Ok(_) => panic!("it built"),
        Err(e) => e,
    };
    assert!(
        e.contains(r#""a.start" at [0, 0] ends 1 mm from "c.end""#),
        "{e}"
    );
}
#[test]
fn a_clash_in_a_script_names_the_rules() {
    let src = r#"part("p", sketch([circle("c", [0, 0], 5), radius("c", 5), diameter("c", 12)]).extrude(2));"#;
    let e = match build_simple(src) {
        Ok(_) => panic!("it built"),
        Err(e) => e,
    };
    assert!(e.contains(r#"radius("c", 5), diameter("c", 12)"#), "{e}");
}

const BOX: &str = r#"[line("a", [0, 0], [10, 0]), line("b", [10, 0], [10, 6]), line("c", [10, 6], [0, 6]), line("d", [0, 6], [0, 0])]"#;
fn bounds(src: &str) -> ([f64; 3], [f64; 3], f64) {
    let m = build_simple(src).unwrap();
    let s = &m.solid;
    let b = s.bounding_box();
    (
        [b.min.x, b.min.y, b.min.z],
        [b.max.x, b.max.y, b.max.z],
        s.volume(),
    )
}
#[test]
fn a_sketch_stands_on_its_plane() {
    let is = |src: &str, lo: [f64; 3], hi: [f64; 3]| {
        let (a, b, v) = bounds(src);
        for k in 0..3 {
            assert!(
                (a[k] - lo[k]).abs() < 1e-6 && (b[k] - hi[k]).abs() < 1e-6,
                "{src}: {a:?} {b:?}"
            );
        }
        v
    };
    is(
        &format!("part(\"p\", sketch({BOX}).extrude(3));"),
        [0., 0., 0.],
        [10., 6., 3.],
    );
    is(
        &format!("part(\"p\", sketch(\"top\", {BOX}).extrude(-3));"),
        [0., 0., -3.],
        [10., 6., 0.],
    );
    is(
        &format!("part(\"p\", sketch(\"front\", {BOX}).extrude(3));"),
        [0., -3., 0.],
        [10., 0., 6.],
    );
    is(
        &format!("part(\"p\", sketch(\"right\", {BOX}).extrude(3));"),
        [0., 0., 0.],
        [3., 10., 6.],
    );
    is(
        &format!("part(\"p\", sketch([1, 2, 5], [0, 0, 1], {BOX}).extrude(3));"),
        [1., 2., 5.],
        [11., 8., 8.],
    );
    // Moved and grown, it is still on its plane.
    is(
        &format!("part(\"p\", sketch(\"front\", {BOX}).move(5, 1).offset(-1).extrude(3));"),
        [6., -3., 2.],
        [14., 0., 6.],
    );
}
#[test]
fn sketches_feed_every_way_of_making_a_solid() {
    // Pappus: area times the way its middle goes.
    let ring = r#"[line("a", [10, 0], [14, 0]), line("b", [14, 0], [14, 6]), line("c", [14, 6], [10, 6]), line("d", [10, 6], [10, 0])]"#;
    let (lo, hi, v) = bounds(&format!(
        "part(\"p\", sketch(\"front\", {ring}).revolve());"
    ));
    let want = 24.0 * 12.0 * std::f64::consts::TAU;
    assert!((v - want).abs() < want * 2e-3, "{v} is not {want}");
    assert!((lo[2]).abs() < 1e-6 && (hi[2] - 6.0).abs() < 1e-6 && (hi[0] - 14.0).abs() < 0.05);
    let (_, _, v) = bounds(&format!(
        "part(\"p\", sketch({BOX}).sweep([[0, 0, 0], [0, 0, 20]]));"
    ));
    assert!((v - 1200.0).abs() < 1.0, "{v}");
    let (_, hi, v) = bounds(&format!(
        "part(\"p\", loft([sketch({BOX}), sketch({BOX})], [0, 5]));"
    ));
    assert!((v - 300.0).abs() < 1.0 && (hi[2] - 5.0).abs() < 1e-6, "{v}");
}

/// A chain of boxes, each on the last, all of it one connected problem.
fn ladder(steps: usize) -> Drawing {
    let mut d = Drawing::default();
    let line = |id: String, a: P, b: P| Geo {
        id,
        kind: Kind::Line,
        pts: vec![a, b],
        r: 0.0,
        guide: false,
        closed: false,
    };
    let rule = |name: &str, on: &[String], v: Option<f64>| {
        serde_json::from_value::<Rule>(json!({"ask": name, "on": on, "sizes": v.map(|v| json!({"v": v})).into_iter().collect::<Vec<_>>()})).unwrap()
    };
    let o = |s: &str| s.to_string();
    for i in 0..steps {
        let x = i as f64 * 10.0;
        d.geos.push(line(format!("a{i}"), [x, 0.1], [x + 9.8, 0.0]));
        d.geos
            .push(line(format!("b{i}"), [x + 10.0, 0.0], [x + 10.1, 7.0]));
        d.rules.push(rule(
            "coincident",
            &[format!("a{i}.end"), format!("b{i}.start")],
            None,
        ));
        d.rules.push(rule(
            "perpendicular",
            &[format!("a{i}"), format!("b{i}")],
            None,
        ));
        d.rules.push(rule("length", &[format!("a{i}")], Some(10.0)));
        if i == 0 {
            d.rules.push(rule("fixed", &[o("a0.start")], None));
            d.rules.push(rule("length", &[o("b0")], Some(7.0)));
        } else {
            d.rules.push(rule(
                "coincident",
                &[format!("b{}.start", i - 1), format!("a{i}.start")],
                None,
            ));
            d.rules.push(rule(
                "equal",
                &[format!("b{}", i - 1), format!("b{i}")],
                None,
            ));
        }
    }
    d
}
/// Run with --nocapture to read the times.
#[test]
fn two_hundred_rules_in_time() {
    let mut d = ladder(40);
    assert_eq!(d.rules.len(), 200);
    let quick = |f: &mut dyn FnMut()| {
        let mut all: Vec<Duration> = (0..15)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed()
            })
            .collect();
        all.sort();
        (all[7], all[14])
    };
    let full = quick(&mut || assert!(solve(&d).unwrap().ok));
    d.geos = solve(&d).unwrap().geos;
    let again = quick(&mut || assert!(solve(&d).unwrap().ok));
    let mut step = 0.0;
    let pull = quick(&mut || {
        step += 1.0;
        let to = [400.0 - step, step * 2.0];
        d.geos = drag(
            &d,
            &[Pull {
                what: "a39.end".into(),
                to,
            }],
        )
        .unwrap()
        .unwrap();
    });
    // The same number of rules, as slotted links side by side: arcs, tangents
    // and all; and the time to find what clashes among them.
    let mut many = Drawing::default();
    for i in 0..6 {
        let mut one = drawing(LINK);
        let name = |n: &String| {
            if n.contains("axis") || n == "origin" {
                n.clone()
            } else {
                format!("n{i}_{n}")
            }
        };
        one.geos.iter_mut().for_each(|g| g.id = name(&g.id));
        for r in &mut one.rules {
            r.on = r.on.iter().map(name).collect();
        }
        many.geos.extend(one.geos);
        many.rules.extend(one.rules);
    }
    let links = quick(&mut || assert!(solve(&many).unwrap().ok));
    many.geos = solve(&many).unwrap().geos;
    let radius = many
        .rules
        .iter()
        .position(|r| r.show().starts_with("radius"))
        .unwrap();
    many.rules[radius].sizes[0].v = 12.0;
    let grown = quick(&mut || assert!(solve(&many).unwrap().ok));
    let mut twice = many.rules[radius].clone();
    twice.sizes[0].v = 13.0;
    many.rules.push(twice);
    let clash = quick(&mut || assert_eq!(solve(&many).unwrap().clashes.len(), 1));
    println!(
        "{} rules in 6 links: first {links:?}, a size changed {grown:?}, a clash found {clash:?}",
        many.rules.len() - 1
    );
    println!(
        "200 rules in one piece, middle and worst of 15: first solve {full:?}, solve again {again:?}, one step of a drag {pull:?}"
    );
    // The aim is 16 ms; a busy machine or an unoptimised build gets some room.
    let most = Duration::from_millis(if cfg!(debug_assertions) { 160 } else { 16 });
    assert!(pull.0 < most, "a drag took {:?}", pull.0);
}
#[test]
fn the_example_in_the_language_notes_builds() {
    let notes = include_str!("../src/language.md");
    let from = notes.find("  let plate = sketch(").unwrap();
    let to = from + notes[from..].find("extrude(5));").unwrap() + 12;
    let m = build_simple(&format!("let width = 40;\n{}", &notes[from..to])).unwrap();
    assert!((m.solid.volume() - 5.0 * (400.0 - 28.1)).abs() < 5.0);
}
