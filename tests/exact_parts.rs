//! Models written in the language, made exact: volumes, areas and kinds of
//! face against the formulas for them, and the same again from their STEP file.
#![cfg(feature = "exact")]
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tessel::brep::Kind;
use tessel::brep::read::use_program;
use tessel::exact::run::{Built, Made, parts};
use tessel::import::{Import, Options, read_bytes};
use tessel::script::{Model, build_simple};

fn model(src: &str) -> Model {
    use_program(PathBuf::from(env!("CARGO_BIN_EXE_tessel")));
    build_simple(src).unwrap_or_else(|e| panic!("{src}: {e}"))
}
fn all(src: &str) -> Vec<Built> {
    parts(&model(src), &AtomicBool::new(false), &|_| {}).unwrap()
}
fn one(src: &str) -> Arc<Made> {
    let made = all(src).remove(0);
    made.unwrap_or_else(|e| panic!("{src}: {e}"))
}
/// How many faces of each kind, with their radius.
fn kinds(m: &Made) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for f in &m.faces {
        let r = f.r.map_or(String::new(), |r| format!(" {r:.4}"));
        *out.entry(format!("{}{r}", f.kind)).or_default() += 1;
    }
    out
}
fn has(l: &[(&str, usize)]) -> BTreeMap<String, usize> {
    l.iter().map(|(k, n)| (k.to_string(), *n)).collect()
}
#[track_caller]
fn close(a: f64, b: f64, part: f64) {
    assert!((a / b - 1.0).abs() <= part, "{a} is not {b}");
}
fn open(data: &[u8]) -> Import {
    let options = Options::default();
    read_bytes("back", data, &options, &AtomicBool::new(false), &|_| {}).unwrap()
}

/// The formulas are those of any handbook (Bronshtein and Semendyayev,
/// Handbook of Mathematics, ch. 3.3), Pappus's theorems for what is turned or
/// swept, and Archimedes' for two crossing cylinders (16 r³ / 3).
#[test]
fn plain_shapes_have_the_volume_and_area_of_their_formulas() {
    let cone = |a: f64, b: f64, h: f64| PI * h / 3.0 * (a * a + a * b + b * b);
    let table = [
        ("box(20,30,10)", 6000.0, 2200.0, has(&[("flat", 6)])),
        (
            "cylinder(5,20)",
            500.0 * PI,
            250.0 * PI,
            has(&[("cylinder 5.0000", 1), ("flat", 2)]),
        ),
        (
            "cone(5,2,10)",
            cone(5.0, 2.0, 10.0),
            PI * (29.0 + 7.0 * 109f64.sqrt()),
            has(&[("cone", 1), ("flat", 2)]),
        ),
        (
            "sphere(10)",
            4000.0 * PI / 3.0,
            400.0 * PI,
            has(&[("sphere 10.0000", 1)]),
        ),
        (
            "torus(10,3)",
            180.0 * PI * PI,
            120.0 * PI * PI,
            has(&[("torus 3.0000", 1)]),
        ),
        (
            "tube(10,8,20)",
            720.0 * PI,
            792.0 * PI,
            has(&[("cylinder 10.0000", 1), ("cylinder 8.0000", 1), ("flat", 2)]),
        ),
        (
            "cylinder(5,40).move(0,0,-20) & cylinder(5,40).move(0,0,-20).rotate(90,0,0)",
            16.0 * 125.0 / 3.0,
            16.0 * 25.0,
            has(&[("cylinder 5.0000", 4)]),
        ),
        (
            // A quarter turn of a 4 x 10 block whose middle runs at 10 mm.
            "rect(4,10).move(10,5).revolve(90)",
            40.0 * 5.0 * PI,
            28.0 * 5.0 * PI + 80.0,
            has(&[("cylinder 12.0000", 1), ("cylinder 8.0000", 1), ("flat", 4)]),
        ),
        (
            // A slot: a rectangle and two half circles.
            "slot(20,6).extrude(5)",
            5.0 * (14.0 * 6.0 + 9.0 * PI),
            2.0 * (84.0 + 9.0 * PI) + 5.0 * (28.0 + 6.0 * PI),
            has(&[("cylinder 3.0000", 2), ("flat", 4)]),
        ),
    ];
    for (src, volume, area, faces) in table {
        let m = one(src);
        close(m.volume, volume, 1e-6);
        close(m.area, area, 1e-6);
        assert_eq!(kinds(&m), faces, "{src}");
    }
}

/// Smooth curves have no exact formula in the file format either: their sums
/// come from triangles bulged to the surface, good to a few parts in 10 000.
#[test]
fn smooth_curves_keep_their_sizes() {
    let m = one("ellipse(10,5).extrude(5)");
    close(m.volume, 250.0 * PI, 1e-4);
    // Pappus: the wire's section along the length of the helix.
    let turn = (2.0 * PI * 10.0).hypot(4.0);
    let m = one("spring(10,1,4,3.5)");
    close(m.volume, PI * 3.5 * turn, 1e-3);
}

/// Each round takes (1 - π/4) r² l off a convex edge, and a corner of three of
/// them the rest of a ball: a block rounded all over is its core, six slabs,
/// twelve quarter cylinders and one ball (Steiner's formula).
#[test]
fn rounds_and_bevels_are_true_where_edges_meet() {
    let (a, r) = (16.0, 2.0);
    let m = one("box(20,20,20).round_edges(\"all\",2)");
    let steiner = a * a * a + 6.0 * a * a * r + 3.0 * PI * r * r * a + 4.0 / 3.0 * PI * r * r * r;
    close(m.volume, steiner, 1e-6);
    let want = has(&[("cylinder 2.0000", 12), ("flat", 6), ("sphere 2.0000", 8)]);
    assert_eq!(kinds(&m), want);
    // Three edges at one corner, each picked by a place on it.
    let m = one("box(20,20,20).round_edges([[10,0,20],[0,10,20],[10,10,10]],2)");
    assert_eq!(kinds(&m)["sphere 2.0000"], 1);
    assert_eq!(kinds(&m)["cylinder 2.0000"], 3);
    // An inside edge gains what an outside one loses.
    let m = one("let a=box(40,40,10)+box(40,10,30).move(0,15,0); a.round_edges([[0,10,10]],3)");
    let block = 40.0 * 40.0 * 10.0 + 40.0 * 10.0 * 20.0;
    close(m.volume, block + (1.0 - PI / 4.0) * 9.0 * 40.0, 1e-6);
    // Bevels 2 x 2 on twelve edges: each a prism, meeting in points.
    // Along two edges at a corner the prisms share d³/3, and the three d³/4.
    let m = one("box(20,20,20).bevel_edges(\"all\",2)");
    close(m.volume, 7568.0, 1e-9);
    assert_eq!(kinds(&m), has(&[("flat", 18)]));
    // Four rounds at one point have more than one way to blend.
    let m = one("pyramid(4,10,20).round_edges(\"all\",1)");
    assert!(!m.blends.is_empty(), "and that is told");
    // Its eight outer corners first, and then the edge along them.
    let m = one(
        "(rect(40,10)+rect(10,40)).extrude(8).round_edges(\"vertical\",3).round_edges(\"top\",1)",
    );
    assert_eq!(kinds(&m)["torus 1.0000"], 8);
}

#[test]
fn a_hole_smaller_than_the_round_of_its_sketch_closes() {
    let m = one("(rect(60,40) - circle(2)).fillet(3).extrude(5)");
    let area = 2400.0 - (4.0 - std::f64::consts::PI) * 9.0;
    close(m.volume, area * 5.0, 1e-6);
    assert_eq!(kinds(&m)["cylinder 3.0000"], 4, "{:?}", kinds(&m));
    assert_eq!(kinds(&m).len(), 2, "{:?}", kinds(&m));
}

#[test]
fn a_step_that_cant_be_followed_is_named() {
    for (src, why) in [
        ("hull([sphere(3), sphere(4).move(10,0,0)])", "hull()"),
        ("sphere(5).scale(1,2,3)", "stretched"),
        ("box(9,9,9) - metric_thread(\"M6\",10)", "metric thread"),
        ("rect(5,5).extrude(10, 90, 1)", "twisted"),
    ] {
        let e = all(src).remove(0).err().unwrap_or_else(|| panic!("{src}"));
        assert!(e.contains(why), "{src}: {e}");
    }
}

#[test]
fn a_stopped_build_stops_and_a_built_part_is_not_built_twice() {
    let m = model("box(10,10,10).round_edges(\"all\",1.234)");
    let stop = AtomicBool::new(true);
    assert!(parts(&m, &stop, &|_| {}).is_err());
    let a = parts(&m, &AtomicBool::new(false), &|_| {}).unwrap();
    let b = parts(&m, &AtomicBool::new(false), &|_| {}).unwrap();
    let (a, b) = (a[0].as_ref().unwrap(), b[0].as_ref().unwrap());
    assert!(Arc::ptr_eq(a, b));
}

#[test]
fn an_exported_assembly_comes_back_with_names_colours_and_true_faces() {
    let src = r##"part("base plate", box(40,40,5) - cylinder(2,9).move(10,0,-1).around(6), "#ff0000");
part("post", cylinder(6,30).move(0,0,5).round_edges("top",2), "#0000ff");
part("blob", hull([sphere(3).move(40,0,3), sphere(3).move(50,0,3)]), "#00ff00");"##;
    let m = model(src);
    let (data, whys) = tessel::step::model(&m, "stand");
    let whys: Vec<_> = whys.iter().map(|w| w.as_deref()).collect();
    assert_eq!(whys, [None, None, Some("hull()")]);
    let text = String::from_utf8(data.clone()).unwrap();
    assert!(text.contains("2 of 3 parts are exact"));
    assert!(text.contains("facets in: blob (hull())"));
    assert_eq!(
        text.matches("=PRODUCT(").count(),
        4,
        "three parts in a stand"
    );
    assert_eq!(text.matches("=NEXT_ASSEMBLY_USAGE_OCCURRENCE(").count(), 3);
    let back = open(&data);
    assert!(back.notes.is_empty(), "{:?}", back.notes);
    let names: Vec<_> = back.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["base plate", "post", "blob"]);
    let colors: Vec<_> = back.parts.iter().map(|p| p.color.unwrap()).collect();
    assert_eq!(colors, [[255, 0, 0], [0, 0, 255], [0, 255, 0]]);
    assert!(back.parts.iter().all(|p| p.within == ["stand"]));
    let plate = back.parts[0].exact.as_ref().unwrap().open().unwrap();
    close(plate.volume(), 8000.0 - 6.0 * 20.0 * PI, 1e-7);
    close(
        plate.area(),
        2.0 * (1600.0 - 24.0 * PI) + 800.0 + 6.0 * 20.0 * PI,
        1e-7,
    );
    let holes = plate.faces();
    let holes = holes
        .iter()
        .filter(|f| f.kind == Kind::Cylinder { radius: 2.0 });
    assert_eq!(holes.count(), 6);
    // A post less the ring its round takes off (Pappus: area times the way its
    // middle goes round).
    let post = back.parts[1].exact.as_ref().unwrap().open().unwrap();
    let (r, big) = (2.0, 6.0);
    let off = r * r * (1.0 - PI / 4.0);
    let middle =
        (r * r * (big - r / 2.0) - PI * r * r / 4.0 * (big - r + 4.0 * r / (3.0 * PI))) / off;
    close(
        post.volume(),
        PI * big * big * 30.0 - 2.0 * PI * middle * off,
        1e-7,
    );
    let ring = |k: Kind| matches!(k, Kind::Torus { ring, tube } if (ring - 4.0).abs() < 1e-9 && (tube - 2.0).abs() < 1e-9);
    assert_eq!(post.faces().iter().filter(|f| ring(f.kind)).count(), 1);
    // Another program reads the file whole.
    let whole = cadrum::Solid::read_step(&mut &data[..], Default::default()).unwrap();
    assert_eq!(whole.len(), 3);
    close(whole[0].volume(), plate.volume(), 1e-7);
}

/// Not a check: reads shapes, one to a line, from the file named by TABLE and
/// prints how each came out.
#[test]
#[ignore = "a table to read, not a check"]
fn table() {
    let Ok(file) = std::env::var("TABLE") else {
        return;
    };
    let list = std::fs::read_to_string(file).unwrap();
    use_program(PathBuf::from(env!("CARGO_BIN_EXE_tessel")));
    for src in list.lines().filter(|l| !l.is_empty()) {
        let t = std::time::Instant::now();
        let m = match build_simple(src) {
            Ok(m) => m,
            Err(e) => {
                println!("NOSCRIPT {src}\n    {e}");
                continue;
            }
        };
        let a = t.elapsed();
        for p in parts(&m, &AtomicBool::new(false), &|_| {}).unwrap() {
            let took = t.elapsed() - a;
            match p {
                Ok(p) => println!(
                    "ok   {src}\n    V {:.3} mesh {:.3} {:?} blends {} mesh {a:.0?} exact {took:.0?}",
                    p.volume,
                    m.solid.volume(),
                    kinds(&p),
                    p.blends.len()
                ),
                Err(e) => println!("LOST {src}\n    {e}  ({took:.0?})"),
            }
        }
    }
}
