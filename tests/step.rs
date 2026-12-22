use std::collections::HashMap;
use tessel::script::build_simple;
use tessel::step::step;

fn file(src: &str) -> String {
    let m = build_simple(src).unwrap();
    String::from_utf8(step(&m.parts, "test")).unwrap()
}

fn count(f: &str, what: &str) -> usize {
    f.matches(&format!("={what}(")).count()
}

/// Every edge is used by exactly two faces, once each way: a closed solid.
fn closed(f: &str) {
    let mut uses: HashMap<String, (u32, u32)> = HashMap::new();
    for l in f.lines().filter(|l| l.contains("=ORIENTED_EDGE(")) {
        let inner = &l[l.find("*,*,").unwrap() + 4..];
        let (edge, way) = inner.split_once(',').unwrap();
        let e = uses.entry(edge.to_string()).or_default();
        if way.starts_with(".T.") {
            e.0 += 1;
        } else {
            e.1 += 1;
        }
    }
    assert_eq!(uses.len(), count(f, "EDGE_CURVE"));
    assert!(
        uses.values().all(|&u| u == (1, 1)),
        "an edge is not shared by two faces"
    );
}

#[test]
fn a_box_is_six_flat_faces() {
    let f = file("box(20, 30, 10)");
    assert!(f.starts_with("ISO-10303-21;") && f.trim_end().ends_with("END-ISO-10303-21;"));
    assert!(f.contains("AUTOMOTIVE_DESIGN") && f.contains("SI_UNIT(.MILLI.,.METRE.)"));
    assert_eq!(count(&f, "MANIFOLD_SOLID_BREP"), 1);
    assert_eq!(count(&f, "ADVANCED_FACE"), 6);
    assert_eq!(count(&f, "EDGE_CURVE"), 12);
    assert_eq!(count(&f, "VERTEX_POINT"), 8);
    closed(&f);
}

#[test]
fn a_plate_with_a_hole_keeps_the_hole_as_an_inner_loop() {
    let f = file("box(40, 40, 5) - cylinder(5, 20).move(0, 0, -5)");
    assert_eq!(
        count(&f, "FACE_BOUND"),
        2,
        "top and bottom each have a hole"
    );
    closed(&f);
}

#[test]
fn parts_keep_their_names_and_colours_and_hollows_become_voids() {
    let f = file(
        r##"part("base", box(30, 30, 30).shell(2), "#ff0000");
            part("pin", cylinder(2, 10).move(40, 0, 0), "#0000ff");"##,
    );
    assert!(f.contains("BREP_WITH_VOIDS('base'") && f.contains("ORIENTED_CLOSED_SHELL"));
    assert!(f.contains("MANIFOLD_SOLID_BREP('pin'"));
    assert!(f.contains("COLOUR_RGB('',1.,0.,0.)") && f.contains("COLOUR_RGB('',0.,0.,1.)"));
    assert_eq!(count(&f, "STYLED_ITEM"), 2);
    closed(&f);
}
