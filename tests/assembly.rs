//! Assemblies: the catalogue, what fits a hole, mates that hold and move, the
//! bill of materials, screw checks, and the order things go together in.
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Instant;
use tessel::assembly::{self, bill, fasten, order, touches};
use tessel::catalogue::{self, FAMILIES};
use tessel::script::{Model, build_simple};

fn build(s: &str) -> Model {
    build_simple(s).unwrap_or_else(|e| panic!("{e}\n{s}"))
}
fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b} within {by}");
}
fn at(m: &Model, name: &str) -> usize {
    let i = m.parts.iter().position(|p| p.name == name);
    i.unwrap_or_else(|| panic!("no {name}"))
}
fn wish(v: Value) -> fasten::Wish {
    serde_json::from_value(v).unwrap()
}
const Z: [f64; 3] = [0.0, 0.0, 1.0];
/// Two plates with a hole of 4.5 mm through both, the lower one 6 mm.
const PLATES: &str = r#"
part("base", box(40, 40, 6) - cylinder(2.25, 20).move(0, 0, -10));
part("lid", box(40, 40, 4).move(0, 0, 6) - cylinder(2.25, 40).move(0, 0, -10));
"#;

#[test]
fn every_catalogue_item_can_be_made() {
    for f in FAMILIES {
        for r in f.rows {
            let l = f.lengths(r);
            let size = match l.get(l.len() / 2) {
                None => r.0.to_string(),
                Some(l) if f.inch() => format!("{}x{}", r.0, l / 25.4),
                Some(l) => format!("{}x{l}", r.0),
            };
            let it = catalogue::find(f.id, &size).unwrap_or_else(|e| panic!("{e}"));
            assert!(it.stocked(), "{}", it.code());
            assert_eq!(r.1.len(), f.cols.len(), "{} {}", f.id, r.0);
            let s = it.build().unwrap_or_else(|e| panic!("{}: {e}", it.code()));
            assert!(s.volume() > 0.5, "{} is empty", it.code());
            // The same item is found again by the size it says it has.
            let again = catalogue::find(f.id, &it.size()).unwrap();
            assert_eq!(again.code(), it.code());
            if !f.stuff.is_empty() {
                assert!(tessel::engineering::material(f.stuff).is_some());
            }
        }
    }
}

#[test]
fn stock_has_the_sizes_of_its_standard() {
    // ISO 4762 M4: head 7 wide and 4 high.
    let m = build(r#"part("s", stock("ISO 4762", "M4x16"));"#);
    let (lo, hi) = m.mesh.bounds();
    near(f64::from(hi[0] - lo[0]), 7.0, 0.05);
    near(f64::from(hi[2]), 4.0, 1e-3);
    near(f64::from(lo[2]), -16.0, 1e-3);
    assert!(m.parts[0].aid, "a bought screw is not printed");
    let m = build(r#"part("b", stock("ISO 15", "608"));"#);
    let (lo, hi) = m.mesh.bounds();
    near(f64::from(hi[0] - lo[0]), 22.0, 0.05);
    near(f64::from(hi[2] - lo[2]), 7.0, 1e-3);
    // Sold by the inch, kept in millimetres.
    let m = build(r##"part("s", stock("ASME B18.3", "1/4-20x3/4"));"##);
    near(f64::from(m.mesh.bounds().0[2]), -19.05, 1e-3);
    for (s, say) in [
        (r#"stock("ISO 4762", "M7x16")"#, "M8"),
        (r#"stock("ISO 4762", "M4")"#, "needs a length"),
        (r#"stock("ISO 9999", "M4")"#, "has no"),
        (r#"stock("ISO 4762", "M4x-3")"#, "not a length"),
    ] {
        let e = build_simple(s).err().unwrap();
        assert!(e.contains(say), "{e}");
    }
    // An odd length is made, and said to be one.
    let m = build(r#"part("s", stock("ISO 4762", "M4x17"));"#);
    assert!(
        m.log.iter().any(|l| l.contains("not a usual length")),
        "{:?}",
        m.log
    );
}

#[test]
fn a_clicked_hole_gets_the_screw_that_fits() {
    let m = build(PLATES);
    let lid = at(&m, "lid");
    // On the flat beside the mouth, and on the wall: the same.
    for (p, n) in [([3.0, 0.0, 10.0], Z), ([2.25, 0.0, 9.0], [-1.0, 0.0, 0.0])] {
        let f = fasten::fit(&m, "ISO 4762", wish(json!({"washer": true})), lid, p, n).unwrap();
        let sizes: Vec<&str> = f.put.iter().map(|p| p.size.as_str()).collect();
        // 10 mm of plates, two washers of 0.8, a 3.2 nut and one 0.7 thread: 15.5.
        assert_eq!(sizes, ["M4", "M4x16", "M4", "M4"], "{f:?}");
        assert_eq!(f.put[1].on_item, Some(0));
        assert_eq!(f.put[2].on, Some(at(&m, "base")));
        near(f.put[2].q[2], 0.0, 1e-3);
        assert!(f.cut.is_empty());
    }
    // The empty holes like it come along; the one with a screw in it does not.
    let four = r#"let h = cylinder(2.25, 9).move(0, 0, -2);
        part("plate", box(60, 40, 5) - h.move(20, 9, 0) - h.move(-20, 9, 0) - h.move(20, -9, 0) - cylinder(3, 9).move(0, 0, -2));
        part("screw", stock("ISO 4762", "M4x10").move(20, -9, 5));"#;
    let f = fasten::fit(
        &build(four),
        "ISO 4762",
        wish(json!({})),
        0,
        [-17.0, 9.0, 5.0],
        Z,
    )
    .unwrap();
    assert_eq!(f.alike.len(), 1, "{:?}", f.alike);
    near(f.alike[0].p[0], 20.0, 1e-3);
    near(f.alike[0].p[1], 9.0, 1e-3);
    // A threaded hole below takes no nut, and the screw stops before its floor.
    let m = build(
        r#"part("block", box(30, 30, 20) - cylinder(1.65, 12).move(0, 0, 8.01));
           part("lid", box(30, 30, 4).move(0, 0, 20) - cylinder(2.25, 10).move(0, 0, 18));"#,
    );
    let f = fasten::fit(&m, "ISO 4762", wish(json!({})), 1, [3.0, 0.0, 24.0], Z).unwrap();
    assert_eq!(f.put.len(), 1);
    assert_eq!(f.put[0].size, "M4x12", "{f:?}");
    // Too small a hole for any: told, not guessed.
    let m = build("part(\"p\", box(20, 20, 5) - cylinder(0.3, 20).move(0, 0, -5));");
    assert!(fasten::fit(&m, "ISO 4762", wish(json!({})), 0, [0.5, 0.0, 5.0], Z).is_err());
}

#[test]
fn a_flat_face_gets_its_holes_too() {
    let m = build(r#"part("a", box(40, 40, 5)); part("b", box(40, 40, 5).move(0, 0, 5));"#);
    let w = json!({"size": "M5", "how": "nut"});
    let f = fasten::fit(&m, "ISO 4762", wish(w), 1, [5.0, 5.0, 10.0], Z).unwrap();
    assert_eq!(f.cut.len(), 2);
    // ISO 273 medium for M5.
    assert!(
        f.cut
            .iter()
            .all(|c| (c.d - 5.5).abs() < 1e-9 && c.depth == 0.0)
    );
    // 10 + 4.7 + 0.8 = 15.5.
    assert_eq!(f.put[0].size, "M5x16");
    let w = json!({"size": "M3", "how": "insert"});
    let f = fasten::fit(&m, "ISO 4762", wish(w), 1, [5.0, 5.0, 10.0], Z).unwrap();
    assert_eq!(f.put.iter().filter(|p| p.family == "RX").count(), 1);
    // An O-ring brings its groove: AS568-018 is 18.77 x 1.78.
    let w = json!({"size": "018"});
    let f = fasten::fit(&m, "AS568", wish(w), 1, [0.0, 0.0, 10.0], Z).unwrap();
    near(f.cut[0].d, 18.77 + 2.0 * 1.78, 1e-6);
    near(f.cut[0].depth, 1.32, 1e-6);
    // A motor brings its pilot hole and four for its screws.
    let f = fasten::fit(
        &m,
        "NEMA",
        wish(json!({"size": "NEMA 17"})),
        1,
        [0.0, 0.0, 10.0],
        Z,
    );
    let f = f.unwrap();
    assert_eq!(f.cut.len(), 5);
    assert!(f.put[0].rest.is_some());
}

fn screwed(size: &str, nut: &str, more: &str) -> Model {
    build(&format!(
        r#"{PLATES}
        part("screw", stock("ISO 4762", "{size}"));
        mate("seated", "screw", [0,0,0], [0,0,1], "lid", [0,0,10], [0,0,1]);
        {nut}
        {more}"#
    ))
}
const NUT: &str = r#"part("nut", stock("ISO 4032", "M4"));
    mate("seated", "nut", [0,0,0], [0,0,1], "base", [0,0,0], [0,0,-1]);"#;

#[test]
fn screws_are_checked_for_length_hold_and_reach() {
    let one = |m: &Model| fasten::check(m).remove(0);
    let r = one(&screwed("M4x16", NUT, ""));
    assert_eq!((r.state, r.held), ("good", "nut"), "{r:?}");
    near(r.engaged, 3.2, 0.02);
    assert!(r.before.is_empty());
    let r = one(&screwed("M4x12", NUT, ""));
    assert_eq!(r.state, "bad", "{r:?}");
    assert_eq!(r.better.as_deref(), Some("M4x16"));
    let r = one(&screwed("M4x16", "", ""));
    assert_eq!((r.state, r.held), ("bad", ""), "{r:?}");
    // The wrong nut.
    let r = one(&screwed("M4x16", &NUT.replace("M4", "M5"), ""));
    assert!(r.says[0].contains("does not go into"), "{r:?}");
    // A roof 10 mm above the head leaves no room for a key.
    let m = screwed(
        "M4x16",
        NUT,
        r#"part("roof", box(40, 40, 3).move(0, 0, 24));"#,
    );
    let r = one(&m);
    assert_eq!(r.before, [at(&m, "roof")]);
    // So the screw goes in before the roof.
    let plan = order::steps(&m);
    let when = |n: &str| {
        plan.steps
            .iter()
            .position(|s| s.parts.contains(&at(&m, n)))
            .unwrap()
    };
    assert!(
        when("screw") < when("roof") && when("lid") < when("screw"),
        "{plan:?}"
    );
    assert!(plan.steps.iter().all(|s| s.warn.is_empty()), "{plan:?}");
    // Asked for the other way round, it says what is in the way.
    let m = screwed(
        "M4x16",
        NUT,
        r#"part("roof", box(40, 40, 3).move(0, 0, 24));
        build_step(["base", "lid", "roof"]); build_step(["screw"], "Try the screw");"#,
    );
    let plan = order::steps(&m);
    assert!(
        plan.given && plan.steps[1].warn.contains("roof"),
        "{plan:?}"
    );
    // A blind hole that ends too soon.
    let m = build(
        r#"part("block", box(30, 30, 20) - cylinder(1.65, 8).move(0, 0, 12.01));
        part("screw", stock("ISO 4762", "M4x20"));
        mate("seated", "screw", [0,0,0], [0,0,1], "block", [0,0,20], [0,0,1]);"#,
    );
    let r = one(&m);
    assert!(r.says.iter().any(|s| s.contains("Too long")), "{r:?}");
    assert_eq!(r.better.as_deref(), Some("M4x6"), "{r:?}");
}

#[test]
fn a_thread_in_its_hole_is_no_clash() {
    let m = build(
        r#"part("block", box(30, 30, 20) - cylinder(1.65, 12).move(0, 0, 8.01));
        part("screw", stock("ISO 4762", "M4x10"));
        part("wall", box(4, 30, 30).move(14, 0, 0));
        mate("seated", "screw", [0,0,0], [0,0,1], "block", [0,0,20], [0,0,1]);"#,
    );
    let l = touches(&m, 0.2);
    let pair = |a: &str, b: &str| {
        let (a, b) = (at(&m, a), at(&m, b));
        l.iter().find(|t| (t.a, t.b) == (a, b)).unwrap()
    };
    assert_eq!(pair("block", "screw").meant, "thread");
    let c = pair("block", "wall");
    assert_eq!(c.meant, "");
    // From x = 12 to 15, 30 wide and 20 high.
    near(c.clash_mm3, 1800.0, 1.0);
    near(c.lo[0], 12.0, 1e-3);
    // What was not meant comes first.
    assert_eq!((l[0].a, l[0].b), (c.a, c.b));
}

#[test]
fn the_bill_counts_what_is_the_same() {
    let m = build(
        r#"let foot = box(10, 20, 5) - cylinder(2, 20).move(2, 5, -5);
        part("foot 1", foot); part("foot 2", foot.rotate(30, 40, 50).move(50, 0, 0));
        part("hand", foot.mirror_x().move(100, 0, 0));
        part("s1", stock("ISO 4762", "M4x16")); part("s2", stock("ISO 4762", "M4x16").rotate(90, 0, 0));
        part("s3", stock("ISO 4762", "M4x20"));
        part("fan", box(40, 40, 10).move(0, 90, 0));
        bought("fan", "Noctua NF-A4x10"); remark("s1", "Use thread lock"); made_of("foot 1", "PLA"); made_of("foot 2", "PLA");"#,
    );
    let b = bill(&m);
    let row = |n: &str| {
        b.iter()
            .find(|r| r.name == n || r.code == n)
            .unwrap_or_else(|| panic!("{n} in {b:#?}"))
    };
    assert_eq!(row("foot").count, 2);
    // Its mirror image is another part.
    assert_eq!(row("hand").count, 1);
    let s = row("ISO 4762 M4x16");
    assert_eq!(
        (s.count, s.kind, s.note.as_str()),
        (2, "bought", "Use thread lock")
    );
    assert_eq!(row("ISO 4762 M4x20").count, 1);
    // What is bought by name has no weight that can be known.
    assert_eq!(row("Noctua NF-A4x10").grams, None);
    // PLA 1.24 g/cm3 on 1000 less pi 4 5.
    near(
        row("foot").grams.unwrap(),
        1.24 * (1000.0 - 62.83) / 1000.0,
        0.01,
    );
    assert!(m.parts[at(&m, "fan")].aid);
    let m = build("part(\"a\", box(9, 9, 9)); remark(\"b\", \"x\");");
    assert!(
        m.log.iter().any(|l| l.contains("no part is called")),
        "{:?}",
        m.log
    );
}

#[test]
fn a_drawing_lists_what_the_bill_does() {
    let m = build(
        r#"part("foot 1", box(10, 20, 5)); part("foot 2", box(10, 20, 5).move(50, 0, 0));
        part("s1", stock("ISO 4762", "M4x16")); part("s2", stock("ISO 4762", "M4x16").rotate(90, 0, 0));"#,
    );
    let l = tessel::drawing::table::parts(&m);
    assert_eq!(l.len(), 2, "{l:#?}");
    assert_eq!(
        (l[0].name.as_str(), l[0].quantity, l[0].aid),
        ("foot 1", 2, false)
    );
    assert!(l[1].name.contains("ISO 4762 M4x16"), "{}", l[1].name);
    assert_eq!((l[1].quantity, l[1].aid), (2, true));
}

#[test]
fn linked_files_are_read_and_nothing_else_is() {
    let d = std::env::temp_dir().join(format!("tessel-linked-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let (a, b) = (d.join("a.rhai"), d.join("b.txt"));
    std::fs::write(&a, "box(1, 2, 3)").unwrap();
    std::fs::write(&b, "secret").unwrap();
    let ask = json!({"do": "linked", "paths": [a, b, d.join("gone.rhai")]});
    let v = assembly::call(|| Err("".into()), &ask);
    std::fs::remove_dir_all(&d).unwrap();
    assert_eq!(v.unwrap(), json!(["box(1, 2, 3)", null, null]));
}

#[test]
fn quarrelling_mates_are_named_by_line() {
    let s = "part(\"a\", box(10, 10, 10));\npart(\"b\", box(10, 10, 10).move(30, 0, 0));\npart(\"c\", box(10, 10, 10).move(60, 0, 0));
mate(\"flush\", \"c\", [60, 0, 10], [0, 0, 1], \"a\", [0, 0, 10], [0, 0, 1]);
mate(\"distance\", \"b\", [30, 0, 10], [0, 0, 1], \"a\", [0, 0, 10], [0, 0, 1], 5);
mate(\"flush\", \"b\", [30, 0, 10], [0, 0, 1], \"a\", [0, 0, 10], [0, 0, 1]);";
    let v = assembly::call(|| Err("".into()), &json!({"do": "faults", "script": s})).unwrap();
    let mut l: Vec<u64> = v["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_u64().unwrap())
        .collect();
    l.sort_unstable();
    assert_eq!(l, [5, 6], "{v}");
    assert!(
        v["error"]
            .as_str()
            .unwrap()
            .contains("cannot hold together"),
        "{v}"
    );
}

#[test]
fn a_part_is_dragged_only_as_its_mates_let_it() {
    let s = r#"part("base", box(100, 40, 10)); part("car", box(20, 20, 10).move(0, 0, 30));
        mate("coincident", "car", [0, 0, 30], [0, 0, -1], "base", [0, 0, 10], [0, 0, 1]);
        mate("flush", "car", [0, -10, 35], [0, -1, 0], "base", [0, -20, 5], [0, -1, 0]);"#;
    let m = Arc::new(build(s));
    let car = at(&m, "car");
    let ask = |v: Value| assembly::call(|| Ok(m.clone()), &v).unwrap();
    // Pulled up and sideways as well, it only goes along x.
    let v = ask(
        json!({"do": "drag", "part": car, "grab": [0, -10, 15], "to": [25, 8, 60], "fresh": true}),
    );
    let d: Vec<f64> = v[0]["at"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect();
    near(d[0], 25.0, 1e-3);
    near(d[1], 0.0, 1e-6);
    near(d[2], 0.0, 1e-6);
    // Written down, it is there again after the next build.
    let r = &ask(json!({"do": "rest"}))[0];
    let m2 = build(&format!(
        "{s} rests_at(\"car\", {}, {});",
        r["at"], r["turn"]
    ));
    near(m2.solids[car].bounding_box().min.x, 15.0, 1e-3);
    let base = at(&m, "base");
    let e = assembly::call(
        || Ok(m.clone()),
        &json!({"do": "drag", "part": base, "grab": [0,0,0], "to": [1,1,1], "fresh": true}),
    );
    assert!(e.unwrap_err().contains("stands still"));
}

#[test]
fn subassemblies_are_built_first() {
    let m = build(&format!(
        r#"{PLATES}
        part("wheel", cylinder(8, 4).move(60, 0, 0)); part("axle", cylinder(3, 20).move(60, 0, 4));
        assembly("wheel set", ["wheel", "axle"]);"#
    ));
    let p = order::steps(&m);
    assert_eq!(p.steps[0].group, "wheel set", "{p:?}");
    assert!(
        p.steps
            .iter()
            .any(|s| s.say == "Put in the wheel set built before" && s.parts.len() == 2)
    );
    let e = build_simple(r#"part("a", box(1,1,1)); assembly("x", ["a"]); assembly("y", ["a"]);"#);
    assert!(e.err().unwrap().contains("a part belongs to one"));
}

/// A frame of plates, each with four screws, washers and nuts, all mated.
fn machine(plates: usize) -> String {
    let mut s = String::from(
        "let hole = cylinder(2.25, 60).move(0, 0, -20);
let plate = box(60, 60, 5) - hole.move(20, 20, 0) - hole.move(-20, 20, 0) - hole.move(20, -20, 0) - hole.move(-20, -20, 0);
part(\"plate 0\", plate);\n",
    );
    for i in 1..plates {
        // Along a row, each beside the last, 10 mm apart on the side it stands.
        let (x, was) = (i * 71, i as i64 * 71 - 71);
        s += &format!(
            "part(\"plate {i}\", plate.move({x}, 0, 0));\nmate(\"flush\", \"plate {i}\", [{x}, 0, 5], [0, 0, 1], \"plate {0}\", [{was}, 0, 5], [0, 0, 1]);\nmate(\"flush\", \"plate {i}\", [{x}, -30, 2], [0, -1, 0], \"plate {0}\", [{was}, -30, 2], [0, -1, 0]);\nmate(\"distance\", \"plate {i}\", [{1}, 0, 2], [-1, 0, 0], \"plate {0}\", [{2}, 0, 2], [1, 0, 0], 10);\n",
            i - 1,
            x - 30,
            was + 30
        );
    }
    for i in 0..plates {
        for (k, (x, y)) in [(20, 20), (-20, 20), (20, -20), (-20, -20)]
            .iter()
            .enumerate()
        {
            let x = x + i as i64 * 71;
            s += &format!(
                "part(\"washer {i} {k}\", stock(\"ISO 7089\", \"M4\"));\nmate(\"seated\", \"washer {i} {k}\", [0, 0, 0], [0, 0, 1], \"plate {i}\", [{x}, {y}, 5], [0, 0, 1]);\npart(\"screw {i} {k}\", stock(\"ISO 4762\", \"M4x10\"));\nmate(\"seated\", \"screw {i} {k}\", [0, 0, 0], [0, 0, 1], \"washer {i} {k}\", [0, 0, 0.8], [0, 0, 1]);\npart(\"nut {i} {k}\", stock(\"ISO 4032\", \"M4\"));\nmate(\"seated\", \"nut {i} {k}\", [0, 0, 0], [0, 0, 1], \"plate {i}\", [{x}, {y}, 0], [0, 0, -1]);\n"
            );
        }
    }
    s
}

#[test]
fn hundreds_of_parts_stay_quick() {
    let s = machine(40);
    let t = Instant::now();
    let m = Arc::new(build(&s));
    let built = t.elapsed();
    let quarter = {
        let t = Instant::now();
        build(&machine(10));
        t.elapsed()
    };
    println!("130 parts, build: {quarter:?}");
    assert_eq!(m.parts.len(), 40 * 13);
    let time = |what: &str, f: &dyn Fn()| {
        let t = Instant::now();
        f();
        let e = t.elapsed();
        println!("{what}: {e:?}");
        e
    };
    println!("{} parts, build: {built:?}", m.parts.len());
    let a = time("bill", &|| {
        let b = bill(&m);
        assert_eq!(b.len(), 4);
        assert_eq!(b.iter().map(|r| r.count).sum::<usize>(), 520);
    });
    let b = time("clashes", &|| {
        let bad: Vec<_> = touches(&m, 0.2)
            .into_iter()
            .filter(|t| t.clash_mm3 > 0.0 && t.meant != "thread")
            .collect();
        assert!(bad.is_empty(), "{} of them, first {:?}", bad.len(), bad[0]);
    });
    let c = time("screws", &|| {
        let l = fasten::check(&m);
        assert_eq!(l.len(), 160);
        assert!(l.iter().all(|r| r.state == "good"), "{:?}", l[0]);
    });
    let d = time("order", &|| assert!(order::steps(&m).steps.len() > 40));
    let e = time("apart", &|| assert_eq!(assembly::apart(&m).len(), 520));
    let last = at(&m, "screw 39 3");
    let g = m.solids[last].bounding_box().max;
    let f = time("one drag", &|| {
        let v = json!({"do": "drag", "part": last, "grab": [g.x, g.y, g.z], "to": [g.x, g.y + 2.0, g.z], "fresh": true});
        assembly::call(|| Ok(m.clone()), &v).unwrap();
    });
    // Wide limits: this also runs on slow and busy machines.
    assert!(built.as_secs() < 60, "{built:?}");
    assert!([a, b, c, d, e, f].iter().all(|t| t.as_secs() < 20));
}

#[test]
fn an_agent_is_told_what_is_wrong() {
    let say = |m: &Model| assembly::said::told(m, "").unwrap();
    let good = say(&screwed("M4x16", NUT, ""));
    assert!(good.contains("SCREWS: all 1 hold"), "{good}");
    assert!(good.contains("CLASHES: none."), "{good}");
    assert!(good.contains("ISO 4762 M4x16"), "{good}");
    assert!(good.contains("weight not known"), "{good}");
    let bad = say(&screwed("M4x12", NUT, ""));
    assert!(
        bad.contains("WRONG") && bad.contains("The size that fits: M4x16."),
        "{bad}"
    );
    let two = build("part(\"a\", box(9, 9, 9)); part(\"b\", box(9, 9, 9).move(5, 0, 0));");
    assert!(
        say(&two).contains("\"a\" and \"b\" share 324.00 mm3"),
        "{}",
        say(&two)
    );
    for ask in ["{", "{\"least\": -1}", "{\"least\": \"x\"}"] {
        assert!(assembly::said::told(&two, ask).is_err(), "{ask}");
    }
    assert!(assembly::said::told(&build("part(\"a\", box(9, 9, 9));"), "").is_err());
}
