use std::path::Path;
use tessel::script::{Param, bake_param, build_simple};

fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} is not within {tol} of {b}");
}

#[test]
fn examples_build_closed_solids() {
    for f in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples")).unwrap() {
        let p = f.unwrap().path();
        let m = build_simple(&std::fs::read_to_string(&p).unwrap())
            .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        assert!(m.solid.volume() > 1000.0, "{}", p.display());
        // The exported triangles must enclose the same volume as the solid.
        close(m.mesh.volume() / m.solid.volume(), 1.0, 1e-3);
        println!(
            "{} {} tris {:?}",
            p.display(),
            m.mesh.tris.len(),
            m.mesh.bounds()
        );
    }
}

#[test]
fn shapes_have_the_right_volume() {
    let v = |s: &str| {
        build_simple(s)
            .unwrap_or_else(|e| panic!("{s}: {e}"))
            .solid
            .volume()
    };
    let pi = std::f64::consts::PI;
    close(v("box(10, 20, 5)"), 1000.0, 1e-6);
    close(
        v("box(10, 10, 10) - box(5, 5, 30).move(0, 0, -5)"),
        750.0,
        1e-6,
    );
    close(v("sphere(10)"), 4.0 / 3.0 * pi * 1000.0, 40.0);
    close(
        v("circle(2).move(10, 0).revolve()"),
        2.0 * pi * 10.0 * pi * 4.0,
        15.0,
    );
    close(v("cone(0, 5, 9)"), pi * 25.0 * 3.0, 1.5);
    close(v("box(7 / 2, 1, 1)"), 3.5, 1e-9);
    assert!(v("screw_thread(8, 1.25, 20)") > 700.0);
    assert!(v("soft_box(20, 20, 20, 4)") < 8000.0);
}

#[test]
fn bad_scripts_explain_themselves() {
    let e = |s: &str| build_simple(s).err().unwrap();
    assert!(e("box(1, 2").contains("line 1"));
    assert!(e("let a = 1;\nbox(0, 2, 3)").contains("above zero"));
    assert!(e("let a = 1;").contains("no solid"));
    assert!(!e("loop { }").is_empty());
}

#[test]
fn sliders_write_back_into_the_script() {
    let src = "let w = param(\"width\", 40.0, 1.0, 90.0);\nlet n = count(\"n\", 3, 1, 9);";
    let p = |name: &str, value, whole| Param {
        name: name.into(),
        value,
        min: 0.0,
        max: 0.0,
        whole,
    };
    let s = bake_param(src, &p("width", 52.5, false)).unwrap();
    let s = bake_param(&s, &p("n", 7.0, true)).unwrap();
    assert_eq!(
        s,
        "let w = param(\"width\", 52.5, 1.0, 90.0);\nlet n = count(\"n\", 7, 1, 9);"
    );
}

#[test]
fn sweeps_lofts_and_shells() {
    let volume = |src: &str| build_simple(src).map(|m| m.solid.volume());
    let near = |src: &str, want: f64, off: f64| {
        let v = volume(src).unwrap_or_else(|e| panic!("{src}: {e}"));
        assert!((v / want - 1.0).abs() < off, "{src}: {v} is not {want}");
    };
    use std::f64::consts::PI;
    near(
        "circle(3).sweep([[0, 0, 0], [0, 0, 50]])",
        PI * 9.0 * 50.0,
        0.01,
    );
    near(
        "(circle(3) - circle(2)).sweep([[0, 0, 0], [40, 0, 0]])",
        PI * 5.0 * 40.0,
        0.01,
    );
    // A quarter turn of radius 30, given by its points.
    near(
        "let p = []; for i in 0..7 { p.push([30 * sind(i * 15), 0, 30 - 30 * cosd(i * 15)]); } circle(4).sweep(p)",
        PI * 16.0 * PI * 15.0,
        0.02,
    );
    near("loft([rect(20, 20), rect(20, 20)], [0, 10])", 4000.0, 0.001);
    near(
        "loft([rect(20, 20), rect(10, 10)], [0, 30])",
        30.0 / 3.0 * (400.0 + 100.0 + 200.0),
        0.01,
    );
    near(
        "loft([circle(10), circle(10), circle(5)], [0, 10, 20])",
        PI * 1000.0 + PI * 10.0 / 3.0 * 175.0,
        0.01,
    );
    near(
        "loft([naca(\"4412\", 60), naca(\"2412\", 30)], [0, 100])",
        17270.0,
        0.01,
    );
    assert!(volume("loft([rect(20, 20), circle(8)], [0, 25])").unwrap() > 5000.0);
    near("box(30, 30, 30).shell(2)", 27000.0 - 26f64.powi(3), 0.01);
    assert!(
        volume("circle(10).sweep([[0, 0, 0], [5, 0, 0], [5, 5, 0]])")
            .unwrap_err()
            .contains("sharply")
    );
    assert!(
        volume("box(3, 3, 3).shell(2)")
            .unwrap_err()
            .contains("thinner")
    );
    assert!(
        volume("loft([circle(9) - circle(3), circle(9)], [0, 5])")
            .unwrap_err()
            .contains("no holes")
    );
}

#[test]
fn a_logo_keeps_its_holes_and_its_place() {
    let vol = |s: &str| build_simple(s).unwrap().mesh.volume().abs();
    // A square with a hole, drawn both ways round, 20 mm wide.
    for d in ["M0 0h10v10h-10zM2 2v6h6v-6z", "M0 0v10h10v-10zM2 2h6v6h-6z"] {
        let v = vol(&format!("svg(\"{d}\", 20).extrude(1)"));
        assert!((v - 256.0).abs() < 0.1, "{v}");
    }
    let v = vol(
        r#"(svg("M0 0h10v10h-10z", 20, [0, 0, 10, 10]) - svg("M0 0h5v5h-5z", 20, [0, 0, 10, 10])).extrude(1)"#,
    );
    assert!((v - 300.0).abs() < 0.1, "{v}");
    // What is at the top of the drawing is at +y.
    let m = build_simple(r#"svg("M4 0h2v2h-2z", 20, [0, 0, 10, 10]).extrude(1)"#).unwrap();
    assert!((m.mesh.bounds().1[1] - 10.0).abs() < 1e-3);
    assert!(build_simple(r#"svg("nope", 20).extrude(1)"#).is_err());
}
