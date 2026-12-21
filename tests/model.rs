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
        println!("{} {} tris {:?}", p.display(), m.mesh.tris.len(), m.mesh.bounds());
    }
}

#[test]
fn shapes_have_the_right_volume() {
    let v = |s: &str| build_simple(s).unwrap_or_else(|e| panic!("{s}: {e}")).solid.volume();
    let pi = std::f64::consts::PI;
    close(v("box(10, 20, 5)"), 1000.0, 1e-6);
    close(v("box(10, 10, 10) - box(5, 5, 30).move(0, 0, -5)"), 750.0, 1e-6);
    close(v("sphere(10)"), 4.0 / 3.0 * pi * 1000.0, 40.0);
    close(v("circle(2).move(10, 0).revolve()"), 2.0 * pi * 10.0 * pi * 4.0, 15.0);
    close(v("cone(0, 5, 9)"), pi * 25.0 * 3.0, 1.5);
    close(v("box(7 / 2, 1, 1)"), 3.5, 1e-9);
    assert!(v("thread(8, 1.25, 20)") > 700.0);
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
    let p = |name: &str, value, whole| Param { name: name.into(), value, min: 0.0, max: 0.0, whole };
    let s = bake_param(src, &p("width", 52.5, false)).unwrap();
    let s = bake_param(&s, &p("n", 7.0, true)).unwrap();
    assert_eq!(s, "let w = param(\"width\", 52.5, 1.0, 90.0);\nlet n = count(\"n\", 7, 1, 9);");
}
