//! Exact shapes against the formulas for them.
#![cfg(feature = "exact")]
use std::f64::consts::PI;
use tessel::brep::{Kind, Outline, Path, Profile, Shape};
use tessel::import::faults;

fn close(what: &str, a: f64, b: f64) {
    let tol = 1e-6 * b.abs().max(1.0);
    assert!((a - b).abs() <= tol, "{what}: {a} is not {b}");
}
fn at(what: &str, s: &Shape, c: [f64; 3]) {
    let got = s.centre();
    (0..3).for_each(|k| close(what, got[k], c[k]));
}
/// The volume, and that the triangles made from it are closed and near it.
fn holds(what: &str, s: &Shape, volume: f64) {
    close(what, s.volume(), volume);
    let m = s.mesh(0.01).unwrap();
    let f = faults(&m);
    assert!(f.sound(), "{what}: {:?}", f.list());
    let of_mesh: f64 = m
        .tris
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| m.verts[i as usize].map(f64::from));
            (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0
        })
        .sum();
    assert!(
        (of_mesh - volume).abs() <= 0.011 * s.area(),
        "{what}: {of_mesh} in triangles, not {volume}"
    );
}
fn refused(s: Result<Shape, String>, why: &str) {
    match s {
        Ok(s) => panic!("it was made, with {} mm³, not refused: {why}", s.volume()),
        Err(e) => assert!(e.contains(why), "\"{e}\" does not say \"{why}\""),
    }
}
fn cylinders(s: &Shape) -> Vec<f64> {
    let radius = |f: &tessel::brep::Face| match f.kind {
        Kind::Cylinder { radius } => Some(radius),
        _ => None,
    };
    s.faces().iter().filter_map(radius).collect()
}
fn cube() -> Shape {
    Shape::cuboid(20.0, 20.0, 20.0).unwrap()
}

#[test]
fn simple_solids_match_their_formulas() {
    let s = Shape::cuboid(20.0, 30.0, 10.0).unwrap();
    holds("box", &s, 6000.0);
    close("box", s.area(), 2200.0);
    at("box", &s, [0.0, 0.0, 5.0]);

    let s = Shape::cylinder(5.0, 12.0).unwrap();
    holds("cylinder", &s, PI * 25.0 * 12.0);
    close(
        "cylinder",
        s.area(),
        2.0 * PI * 5.0 * 12.0 + 2.0 * PI * 25.0,
    );
    at("cylinder", &s, [0.0, 0.0, 6.0]);
    assert_eq!(cylinders(&s), [5.0]);

    let (a, b, h) = (6.0f64, 2.0f64, 9.0f64);
    let s = Shape::cone(a, b, h).unwrap();
    let sum = a * a + a * b + b * b;
    holds("cone", &s, PI * h / 3.0 * sum);
    let side = (h * h + (a - b).powi(2)).sqrt();
    close("cone", s.area(), PI * (a + b) * side + PI * (a * a + b * b));
    at(
        "cone",
        &s,
        [
            0.0,
            0.0,
            h / 4.0 * (a * a + 2.0 * a * b + 3.0 * b * b) / sum,
        ],
    );
    let s = Shape::cone(6.0, 0.0, 9.0).unwrap();
    holds("pointed cone", &s, PI * 36.0 * 3.0);

    let s = Shape::sphere(7.0).unwrap();
    holds("sphere", &s, 4.0 / 3.0 * PI * 343.0);
    close("sphere", s.area(), 4.0 * PI * 49.0);
    at("sphere", &s, [0.0; 3]);

    let s = Shape::torus(10.0, 3.0).unwrap();
    holds("torus", &s, 2.0 * PI * PI * 10.0 * 9.0);
    close("torus", s.area(), 4.0 * PI * PI * 30.0);
}

#[test]
fn outlines_become_solids() {
    let holes = vec![
        Outline::circle([5.0, 0.0], 2.0),
        Outline::circle([-5.0, 0.0], 3.0),
    ];
    let p = Profile::new(Outline::rounded_rect(30.0, 20.0, 4.0).unwrap(), holes);
    let flat = 600.0 - (4.0 - PI) * 16.0 - PI * 4.0 - PI * 9.0;
    let s = Shape::extrude(&p, 7.0).unwrap();
    holds("extrude", &s, flat * 7.0);
    let mut r = cylinders(&s);
    r.sort_by(f64::total_cmp);
    let want = [2.0, 3.0, 4.0, 4.0, 4.0, 4.0];
    assert_eq!(r.len(), want.len(), "arcs stay true");
    assert!(
        r.iter().zip(want).all(|(r, w)| (r - w).abs() < 1e-9),
        "{r:?}"
    );
    assert!(Outline::rounded_rect(30.0, 20.0, 11.0).is_err());

    // Area times the way its centre goes.
    let p = Outline::polygon(&[[10.0, 0.0], [14.0, 0.0], [14.0, 3.0], [10.0, 3.0]]);
    let s = Shape::revolve(&p.clone().into(), 90.0).unwrap();
    holds("quarter turn", &s, 12.0 * 12.0 * PI / 2.0);
    let s = Shape::revolve(&p.into(), 360.0).unwrap();
    holds("whole turn", &s, 12.0 * 12.0 * PI * 2.0);
    at("whole turn", &s, [0.0, 0.0, 1.5]);
}

#[test]
fn outlines_follow_a_path() {
    // Straight up, then a quarter circle of 20 mm, then level.
    let c = 20.0 * (1.0 - 0.5f64.sqrt());
    let path = Path::from([0.0; 3])
        .line([0.0, 0.0, 15.0])
        .arc([c, 0.0, 15.0 + 20.0 - c], [20.0, 0.0, 35.0])
        .line([30.0, 0.0, 35.0]);
    let long = 15.0 + 10.0 * PI + 10.0;
    let rod = Profile::from(Outline::circle([0.0; 2], 3.0));
    holds("rod", &Shape::sweep(&rod, &path).unwrap(), PI * 9.0 * long);
    let pipe = Profile::new(
        Outline::circle([0.0; 2], 3.0),
        vec![Outline::circle([0.0; 2], 2.0)],
    );
    holds(
        "pipe",
        &Shape::sweep(&pipe, &path).unwrap(),
        PI * 5.0 * long,
    );

    let bent = Path::from([0.0; 3])
        .line([0.0, 0.0, 15.0])
        .line([9.0, 0.0, 15.0]);
    refused(Shape::sweep(&rod, &bent), "sharp corner");
}

#[test]
fn outlines_blend_into_each_other() {
    let square = |a| Outline::rect(a, a).unwrap();
    let s = Shape::loft(&[(square(20.0), 0.0), (square(10.0), 12.0)], true).unwrap();
    holds("loft", &s, 12.0 / 3.0 * (400.0 + 100.0 + 200.0));
    let round = |r| Outline::circle([0.0; 2], r);
    let s = Shape::loft(
        &[(round(5.0), 0.0), (round(5.0), 4.0), (round(5.0), 9.0)],
        false,
    );
    holds("smooth loft", &s.unwrap(), PI * 25.0 * 9.0);
    refused(Shape::loft(&[(square(1.0), 0.0)], true), "two outlines");
    refused(
        Shape::loft(&[(square(1.0), 5.0), (square(1.0), 0.0)], true),
        "upwards",
    );
}

#[test]
fn shapes_combine() {
    let hole = Shape::cylinder(4.0, 40.0)
        .unwrap()
        .moved([0.0, 0.0, -10.0])
        .unwrap();
    let s = cube().subtract(&hole).unwrap();
    holds("cut", &s, 8000.0 - PI * 16.0 * 20.0);
    assert_eq!(cylinders(&s), [4.0]);

    let s = cube()
        .union(&cube().moved([10.0, 0.0, 0.0]).unwrap())
        .unwrap();
    holds("join", &s, 12000.0);
    assert_eq!(s.faces().len(), 6, "faces in one plane become one");
    let s = cube()
        .union(&cube().moved([50.0, 0.0, 0.0]).unwrap())
        .unwrap();
    assert_eq!(s.pieces(), 2);
    holds("apart", &s, 16000.0);

    // Two crossed cylinders share 16/3 r³.
    let one = Shape::cylinder(5.0, 30.0)
        .unwrap()
        .moved([0.0, 0.0, -15.0])
        .unwrap();
    let s = one
        .intersect(&one.rotated([90.0, 0.0, 0.0]).unwrap())
        .unwrap();
    holds("overlap", &s, 16.0 / 3.0 * 125.0);

    let big = Shape::cuboid(50.0, 50.0, 50.0).unwrap();
    refused(cube().subtract(&big), "leaves nothing");
}

#[test]
fn edges_are_rounded_and_bevelled() {
    let edge = [10.0, 10.0, 10.0];
    let s = cube().fillet(&[edge], 3.0).unwrap();
    holds("one round", &s, 8000.0 - 20.0 * (9.0 - PI * 9.0 / 4.0));
    assert_eq!(cylinders(&s), [3.0]);
    let (a, r) = (14.0, 3.0f64);
    let all = a * a * a + 6.0 * a * a * r + 3.0 * PI * a * r * r + 4.0 / 3.0 * PI * r.powi(3);
    holds("all round", &cube().fillet_all(r).unwrap(), all);
    let s = cube().chamfer(&[edge], 2.0).unwrap();
    holds("one bevel", &s, 8000.0 - 20.0 * 2.0);

    // The seam of a cylinder is no edge; its two rims are.
    let s = Shape::cylinder(10.0, 20.0)
        .unwrap()
        .chamfer_all(1.0)
        .unwrap();
    // Each rim loses a ring with a triangle of 1/2 mm² for its section.
    holds(
        "rims",
        &s,
        PI * 2000.0 - 2.0 * PI * 2.0 * (10.0 - 1.0 / 3.0) * 0.5,
    );

    refused(cube().fillet(&[[0.0, 0.0, 10.0]], 1.0), "no edge at");
    refused(cube().fillet(&[edge], 0.0), "above 0");
}

/// The engine calls these a success and gives back a broken shape.
#[test]
fn a_round_that_does_not_fit_is_refused() {
    for r in [10.5, 15.0, 25.0] {
        assert!(cube().fillet_all(r).is_err(), "{r} mm on a 20 mm cube");
    }
    assert!(cube().chamfer_all(15.0).is_err());
}

#[test]
fn shapes_are_hollowed() {
    let s = cube().shell(2.0, &[[0.0, 0.0, 20.0]]).unwrap();
    holds("open box", &s, 8000.0 - 16.0 * 16.0 * 18.0);
    let s = cube().shell(2.0, &[]).unwrap();
    close("closed box", s.volume(), 8000.0 - 16.0f64.powi(3));
    let s = Shape::cylinder(10.0, 20.0).unwrap();
    let s = s.shell(1.5, &[[0.0, 0.0, 20.0]]).unwrap();
    holds("cup", &s, PI * (2000.0 - 8.5 * 8.5 * 18.5));
    assert!(cube().shell(11.0, &[[0.0, 0.0, 20.0]]).is_err());
    refused(cube().shell(1.0, &[[0.0, 0.0, 10.0]]), "no face at");
}

#[test]
fn shapes_are_placed_and_kept() {
    let s = Shape::cuboid(10.0, 20.0, 30.0).unwrap();
    let t = s.moved([5.0, 0.0, 0.0]).unwrap();
    let t = t.rotated([0.0, 0.0, 90.0]).unwrap().scaled(2.0).unwrap();
    close("placed", t.volume(), 48000.0);
    at("placed", &t, [0.0, 10.0, 30.0]);
    at(
        "mirrored",
        &t.mirrored([0.0, 1.0, 0.0]).unwrap(),
        [0.0, -10.0, 30.0],
    );
    holds("mirrored", &t.mirrored([0.0, 1.0, 0.0]).unwrap(), 48000.0);

    let kept = t.store().unwrap();
    let back = std::thread::spawn(move || kept.open().map(|s| (s.volume(), s.centre())));
    let (volume, centre) = back.join().unwrap().unwrap();
    close("kept", volume, 48000.0);
    close("kept", centre[1], 10.0);
}

#[test]
fn nonsense_is_refused_and_not_a_crash() {
    for x in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e300] {
        assert!(Shape::cuboid(x, 1.0, 1.0).is_err(), "{x}");
        assert!(Shape::cylinder(1.0, x).is_err(), "{x}");
        assert!(Shape::sphere(x).is_err(), "{x}");
        assert!(cube().fillet_all(x).is_err(), "{x}");
        assert!(cube().shell(x, &[]).is_err(), "{x}");
        assert!(cube().scaled(x).is_err(), "{x}");
        assert!(cube().mesh(x).is_err(), "{x}");
        assert!(Outline::rect(x, 5.0).is_err(), "{x}");
        let round = Outline::circle([0.0; 2], x);
        assert!(Shape::extrude(&round.into(), 1.0).is_err(), "{x}");
    }
    assert!(cube().moved([f64::NAN, 0.0, 0.0]).is_err());
    assert!(Shape::torus(3.0, 4.0).is_err());
    let line = Outline::polygon(&[[0.0, 0.0], [5.0, 0.0]]);
    assert!(Shape::extrude(&line.into(), 5.0).is_err());
    let bow = Outline::polygon(&[[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 10.0]]);
    assert!(
        Shape::extrude(&bow.into(), 5.0).is_err(),
        "it crosses itself"
    );
    let over = Outline::rect(10.0, 10.0).unwrap();
    assert!(
        Shape::revolve(&over.into(), 360.0).is_err(),
        "it crosses the axis"
    );
}
