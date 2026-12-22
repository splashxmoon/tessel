use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tessel::arrange::{Choice, Lay, Plan, Plate, bodies, lay};
use tessel::print::{check_plate, machine, material};
use tessel::script::build_simple;
use tessel::slicer::{Settings, slice_placed};

fn plate(src: &str, plan: &Plan, on: &str) -> Plate {
    let m = build_simple(src).unwrap();
    Plate::new(Arc::new(bodies(&m, plan.apart).unwrap()), plan, machine(on))
}
fn copies(key: &str, copies: u32) -> Plan {
    let mut p = Plan::default();
    p.pieces.insert(
        key.into(),
        Choice {
            copies,
            ..Default::default()
        },
    );
    p
}
/// No two overlap, and all are inside the bed.
fn sound(p: &Plate) {
    let (r, bed) = (p.rects(), p.machine.bed);
    for (i, a) in r.iter().enumerate() {
        assert!(
            a[0] > -1e-6 && a[1] > -1e-6 && a[2] < bed[0] + 1e-6 && a[3] < bed[1] + 1e-6,
            "{a:?} is off the bed"
        );
        for b in &r[i + 1..] {
            assert!(
                a[0] >= b[2] || b[0] >= a[2] || a[1] >= b[3] || b[1] >= a[3],
                "{a:?} meets {b:?}"
            );
        }
        let [w, d] = p.machine.avoid;
        assert!(a[0] >= w - 1e-6 || a[1] >= d - 1e-6 || w == 0.0);
    }
}
const TWO: &str = "part(\"a\", box(40, 20, 10), \"#d04030\"); part(\"b\", cylinder(8, 30).move(60, 0, 0), \"#3050d0\");";

#[test]
fn a_layout_that_prints_is_left_alone() {
    let p = plate(TWO, &Plan::default(), "Bambu Lab A1");
    assert_eq!(p.spots.len(), 2);
    assert!((p.spots[1].x - p.spots[0].x - 60.0).abs() < 1e-3);
    sound(&p);
}

#[test]
fn parts_in_the_air_or_too_close_are_set_side_by_side() {
    let src = "part(\"a\", box(40, 20, 10)); part(\"b\", box(20, 20, 5).move(0, 0, 40));";
    let p = plate(src, &Plan::default(), "Bambu Lab A1");
    assert_eq!(p.spots.len(), 2);
    sound(&p);
    let b = p.solid().bounding_box();
    assert!(b.min.z.abs() < 1e-4 && (b.max.z - 10.0).abs() < 1e-3);
}

#[test]
fn touching_parts_are_one_piece_until_told_otherwise() {
    // A lid lying on its box, as people draw them.
    let src = "part(\"base\", box(40, 40, 10)); part(\"lid\", box(40, 40, 2).move(0, 0, 10));";
    let p = plate(src, &Plan::default(), "Bambu Lab A1");
    assert_eq!((p.bodies.len(), p.spots.len()), (1, 1));
    let apart = Plan {
        apart: true,
        ..Default::default()
    };
    let p = plate(src, &apart, "Bambu Lab A1");
    assert_eq!((p.bodies.len(), p.spots.len()), (2, 2));
    sound(&p);
}

#[test]
fn a_small_part_inside_a_big_one_belongs_to_it() {
    let src = "part(\"shell\", box(40, 40, 40)); part(\"core\", box(5, 5, 5).move(0, 0, 10));";
    assert_eq!(plate(src, &Plan::default(), "Bambu Lab A1").bodies.len(), 1);
}

#[test]
fn copies_fill_the_bed_and_no_more() {
    for on in ["Bambu Lab A1 mini", "Bambu Lab P1S", "Prusa MK4"] {
        for n in [2, 7, 30, 200] {
            let p = plate("part(\"a\", box(38, 22, 5));", &copies("a", n), on);
            sound(&p);
            assert_eq!(p.spots.len() as u32 + p.left[0], n);
            assert!(n > 7 || p.complete(), "{n} on {on}");
        }
    }
    let p = plate(
        "part(\"a\", box(38, 22, 5));",
        &copies("a", 200),
        "Bambu Lab A1",
    );
    assert!(p.spots.len() >= 40 && !p.complete(), "{}", p.spots.len());
}

#[test]
fn a_piece_can_be_left_out() {
    let p = plate(TWO, &copies("a", 0), "Bambu Lab A1");
    assert_eq!((p.pieces.len(), p.spots.len()), (1, 1));
    assert_eq!(p.bodies[p.pieces[0].body].name, "b");
    let mut none = copies("a", 0);
    none.pieces.insert(
        "b".into(),
        Choice {
            copies: 0,
            ..Default::default()
        },
    );
    let p = plate(TWO, &none, "Bambu Lab A1");
    let c = check_plate(&p, material("PLA"), &Settings::default());
    assert!(c.blocked && c.issues[0].title == "Nothing to print");
}

#[test]
fn the_best_side_needs_no_supports() {
    let find = |src: &str| {
        let m = build_simple(src).unwrap();
        let b = bodies(&m, false).unwrap();
        let turn = lay(&b[0], &tessel::arrange::UPRIGHT, &Lay::Best).unwrap();
        let mut plan = Plan::default();
        plan.pieces
            .insert(b[0].key.clone(), Choice { copies: 1, turn });
        let p = Plate::new(Arc::new(b), &plan, machine("Bambu Lab A1"));
        let c = check_plate(&p, material("PLA"), &Settings::default());
        (turn, p.pieces[0].size, c)
    };
    // A table stands on its top.
    let (_, _, c) = find("box(60, 60, 4).move(0, 0, 30) + box(8, 8, 31)");
    assert!(c.overhang_mm2 < 1.0 && (c.bed_contact_mm2 - 3600.0).abs() < 1.0);
    // A plate on its edge, at an odd angle, lies down square to the bed.
    let (_, size, _) = find("box(60, 3, 40).rotate(20, 0, 33)");
    assert!((size[2] - 3.0).abs() < 0.01, "{size:?}");
    assert!((size[0] * size[1] - 2400.0).abs() < 3.0, "{size:?}");
    // Already good: stays.
    let (turn, _, _) = find("box(60, 60, 4) + box(8, 8, 30)");
    assert_eq!(turn, tessel::arrange::UPRIGHT);
}

#[test]
fn a_picked_face_goes_down_only_if_it_can() {
    let m = build_simple("box(30, 20, 10) + cylinder(4, 20)").unwrap();
    let b = &bodies(&m, false).unwrap()[0];
    let up = tessel::arrange::UPRIGHT;
    let t = lay(b, &up, &Lay::Down([1.0, 0.0, 0.0])).unwrap();
    // What pointed along x now points down.
    assert!((t[2][0] + 1.0).abs() < 1e-9);
    // The ring around the post is lower than the post.
    let t2 = lay(b, &up, &Lay::Turn(0, 180.0)).unwrap();
    assert_eq!(t2[2], [0.0, 0.0, -1.0]);
    let slot = build_simple("box(30, 30, 10) - box(10, 40, 5).move(0, 0, 5)").unwrap();
    let b = &bodies(&slot, false).unwrap()[0];
    assert!(lay(b, &up, &Lay::Down([0.6, 0.0, 0.8])).is_err());
    // Four quarter turns are none.
    let mut t = up;
    for _ in 0..4 {
        t = lay(b, &t, &Lay::Turn(1, 90.0)).unwrap();
    }
    assert_eq!(t, up);
}

#[test]
fn the_same_place_everywhere() {
    let mut plan = copies("a", 3);
    let m = build_simple(TWO).unwrap();
    let b = Arc::new(bodies(&m, false).unwrap());
    let turn = lay(&b[0], &tessel::arrange::UPRIGHT, &Lay::Turn(0, 90.0)).unwrap();
    plan.pieces.get_mut("a").unwrap().turn = turn;
    plan.scale = 1.5;
    let on = machine("Prusa MK4");
    let p = Plate::new(b, &plan, on);
    sound(&p);
    assert_eq!(p.spots.len(), 4);
    let solid = p.solid();
    let want = 1.5f64.powi(3) * m.solid.volume();
    let more = 1.5f64.powi(3) * 2.0 * 8000.0;
    assert!((solid.volume() - want - more).abs() < 1.0);
    let bb = solid.bounding_box();
    // The STL holds the same box, in the bed's own millimetres.
    let stl = p.stl();
    let n = u32::from_le_bytes(stl[80..84].try_into().unwrap()) as usize;
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for t in 0..n {
        for v in 1..4 {
            for k in 0..3 {
                let at = 84 + t * 50 + v * 12 + k * 4;
                let x = f32::from_le_bytes(stl[at..at + 4].try_into().unwrap());
                lo[k] = lo[k].min(x);
                hi[k] = hi[k].max(x);
            }
        }
    }
    for (a, b) in lo.iter().zip([bb.min.x, bb.min.y, bb.min.z]) {
        assert!((*a as f64 - b).abs() < 1e-3, "{lo:?}");
    }
    for (a, b) in hi.iter().zip([bb.max.x, bb.max.y, bb.max.z]) {
        assert!((*a as f64 - b).abs() < 1e-3, "{hi:?}");
    }
    // So does the 3MF, once its placements are followed as the format says.
    let text = String::from_utf8_lossy(&p.threemf()).into_owned();
    assert_eq!(text.matches("<item ").count(), 4);
    let corner = |xml: &str, k: &str| -> f64 {
        xml.split_once(&format!("{k}=\""))
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    let shapes: Vec<Vec<[f64; 3]>> = text
        .split("<vertices>")
        .skip(1)
        .map(|o| {
            o.split("</vertices>")
                .next()
                .unwrap()
                .split("<vertex ")
                .skip(1)
                .map(|v| [corner(v, "x"), corner(v, "y"), corner(v, "z")])
                .collect()
        })
        .collect();
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for item in text.split("<item ").skip(1) {
        // Parts are objects 2 and 3, the pieces that hold them 4 and 5.
        let id = corner(item, "objectid") as usize - 4;
        let t: Vec<f64> = item
            .split_once("transform=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .split(' ')
            .map(|n| n.parse().unwrap())
            .collect();
        assert_eq!(t.len(), 12);
        for v in &shapes[id] {
            for k in 0..3 {
                let x = v[0] * t[k] + v[1] * t[3 + k] + v[2] * t[6 + k] + t[9 + k];
                lo[k] = lo[k].min(x);
                hi[k] = hi[k].max(x);
            }
        }
    }
    for (a, b) in lo
        .iter()
        .chain(&hi)
        .zip([bb.min.x, bb.min.y, bb.min.z, bb.max.x, bb.max.y, bb.max.z])
    {
        assert!((a - b).abs() < 1e-3, "{lo:?} {hi:?}");
    }
    // And the outer walls of the slice.
    let s = slice_placed(
        &solid,
        &Settings::default(),
        on,
        material("PLA"),
        &AtomicBool::new(false),
    )
    .unwrap();
    let left = s.layers[5]
        .paths
        .iter()
        .flat_map(|p| &p.pts)
        .map(|q| q[0])
        .fold(f64::MAX, f64::min);
    assert!((left - s.width / 2.0 - bb.min.x).abs() < 0.03, "{left}");
}

#[test]
fn too_large_says_the_scale_that_fits() {
    let src = "box(300, 40, 20)";
    let p = plate(src, &Plan::default(), "Bambu Lab A1");
    let c = check_plate(&p, material("PLA"), &Settings::default());
    assert!(c.blocked && c.issues[0].title == "Too big for this printer");
    let scale = c.issues[0].fixes.iter().find(|f| f.act == "scale");
    let scale = scale.unwrap().value;
    assert!((scale - 0.82).abs() < 1e-9, "{scale}");
    let p = plate(
        src,
        &Plan {
            scale,
            ..Default::default()
        },
        "Bambu Lab A1",
    );
    assert!(p.complete());
    sound(&p);
}

#[test]
fn a_part_as_large_as_the_bed_still_prints() {
    let p = plate("box(256, 256, 4)", &Plan::default(), "Bambu Lab A1");
    assert!(p.complete());
    let on = machine("Bambu Lab A1");
    let stop = AtomicBool::new(false);
    let s = Settings {
        brim: true,
        ..Default::default()
    };
    let r = slice_placed(&p.solid(), &s, on, material("PLA"), &stop).unwrap();
    assert!(
        r.layers[0]
            .paths
            .iter()
            .all(|p| p.kind != tessel::slicer::Kind::Skirt)
    );
    // The corner a P1S keeps for itself is respected.
    let p = plate("box(250, 250, 4)", &Plan::default(), "Bambu Lab P1S");
    assert!(!p.complete());
    sound(&plate(
        "box(230, 220, 4)",
        &Plan::default(),
        "Bambu Lab P1S",
    ));
}

#[test]
fn problems_come_with_a_place_and_a_fix() {
    let look = |src: &str, s: &Settings, mat: &str| {
        let c = check_plate(
            &plate(src, &Plan::default(), "Bambu Lab A1"),
            material(mat),
            s,
        );
        c.issues
    };
    let plain = Settings::default();
    let table = "box(60, 60, 4).move(0, 0, 30) + box(8, 8, 31)";
    let i = look(table, &plain, "PLA");
    let i = i.iter().find(|i| i.title == "Needs supports").unwrap();
    let acts: Vec<_> = i.fixes.iter().map(|f| f.act).collect();
    assert_eq!(acts, ["lay", "supports"]);
    assert_eq!(i.mark, Some("overhang"));
    assert!(i.detail.contains("30 mm up"), "{}", i.detail);
    let props = Settings {
        supports: true,
        ..plain.clone()
    };
    assert!(
        look(table, &props, "PLA")
            .iter()
            .all(|i| i.title != "Needs supports")
    );
    // A pin too thin to print on an otherwise fine block.
    let pin = "box(30, 30, 10) + box(0.3, 3, 12).move(10, 10, 0)";
    let i = look(pin, &plain, "PLA");
    let i = i
        .iter()
        .find(|i| i.title == "Details too small to print")
        .unwrap();
    assert!(i.detail.contains("at the back right"), "{}", i.detail);
    assert!(
        look("box(30, 30, 10)", &plain, "ABS")
            .iter()
            .any(|i| i.title == "ABS in an open printer")
    );
    // A hinge gap that would fuse.
    let gap = "box(30, 30, 10) - box(0.2, 40, 20)";
    assert!(
        look(gap, &plain, "PLA")
            .iter()
            .any(|i| i.title == "A gap may close up")
    );
}

#[test]
fn the_examples_all_lie_on_a_bed() {
    for (name, src) in tessel::api::EXAMPLES {
        let p = plate(src, &Plan::default(), "Bambu Lab A1");
        assert!(p.complete(), "{name}");
        sound(&p);
    }
}

// ---- Through the calls the interface makes ----

fn app(script: &str) -> Arc<tessel::api::App> {
    use tessel::api::{App, Secrets};
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let a = App::new(
        std::env::temp_dir().join(format!("tessel-plate-{}-{n}", std::process::id())),
        Secrets {
            get: Box::new(|_| None),
            set: Box::new(|_, _| Ok(())),
        },
    );
    a.call("build", &serde_json::json!({"script": script}))
        .unwrap();
    a
}
fn ask(plan: serde_json::Value) -> serde_json::Value {
    serde_json::json!({"plan": plan, "machine": "Prusa MK4", "material": "PLA", "settings": {}})
}
fn sliced(a: &Arc<tessel::api::App>, q: &serde_json::Value) -> serde_json::Value {
    a.call("slice", q).unwrap();
    for _ in 0..600 {
        let s = a.call("poll", &serde_json::json!({"chat": 0})).unwrap()["slice"].clone();
        if s["running"] == false {
            return s;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("the slice never finished");
}

#[test]
fn the_same_plan_goes_to_the_check_the_slice_and_the_file() {
    let a = app("box(10, 20, 40)");
    let before = a.bin("mesh").unwrap();
    let fresh = ask(serde_json::json!({"pieces": {}, "scale": 1, "apart": false}));
    let p = a.call("plate", &fresh).unwrap();
    let key = p["bodies"][0]["key"].as_str().unwrap().to_string();
    let with = |more: serde_json::Value| {
        let mut q = fresh.clone();
        for (k, v) in more.as_object().unwrap() {
            q[k] = v.clone();
        }
        q
    };
    let turn = a
        .call(
            "lay",
            &with(serde_json::json!({"piece": 0, "how": {"turn": [0, 90]}})),
        )
        .unwrap();
    let plan = serde_json::json!({
        "pieces": {key: {"copies": 3, "turn": turn}}, "scale": 0.5, "apart": false
    });
    let q = ask(plan.clone());
    let p = a.call("plate", &q).unwrap();
    assert_eq!(p["spots"].as_array().unwrap().len(), 3);
    let tall = p["bodies"][0]["size"][2].as_f64().unwrap();
    assert!((tall - 10.0).abs() < 1e-3, "{tall}");
    // 10 mm at 0.2 mm a layer, not the 40 mm it was drawn.
    assert_eq!(sliced(&a, &q)["summary"]["layers"], 50);
    assert_eq!(a.call("layers", &q).unwrap().as_array().unwrap().len(), 50);
    let out = std::env::temp_dir().join(format!("tessel-plan-{}.stl", std::process::id()));
    let save = |plan: serde_json::Value| {
        let q = serde_json::json!({"path": out, "kind": "stl", "plan": plan,
            "machine": "Prusa MK4", "material": "PLA"});
        a.call("save", &q).unwrap();
        let b = std::fs::read(&out).unwrap();
        u32::from_le_bytes(b[80..84].try_into().unwrap())
    };
    assert_eq!((save(plan), save(serde_json::Value::Null)), (36, 12));
    // The design itself is never touched.
    assert_eq!(a.bin("mesh").unwrap(), before);
}

#[test]
fn what_cannot_be_printed_is_not_sliced_or_saved() {
    let a = app("box(400, 20, 5)");
    let q = ask(serde_json::json!({"pieces": {}, "scale": 1, "apart": false}));
    let p = a.call("plate", &q).unwrap();
    assert_eq!(p["check"]["blocked"], true);
    let mut save = q.clone();
    save["kind"] = "3mf".into();
    save["path"] = serde_json::json!(std::env::temp_dir().join("tessel-never.3mf"));
    assert!(a.call("save", &save).is_err());
    assert!(a.call("slice", &q).is_err() || sliced(&a, &q)["error"].is_string());
}

#[test]
fn a_round_side_is_no_side_to_stand_on() {
    let m = build_simple("cylinder(10, 30)").unwrap();
    let b = bodies(&m, false).unwrap();
    let up = Choice::default().turn;
    let e = lay(&b[0], &up, &Lay::Down([1.0, 0.0, 0.0])).unwrap_err();
    assert!(e.contains("flatter"), "{e}");
    assert!(lay(&b[0], &up, &Lay::Down([0.0, 0.0, 1.0])).is_ok());
}

#[test]
fn a_long_piece_is_offered_the_diagonal() {
    let m = build_simple("box(300, 40, 20)").unwrap();
    let list = Arc::new(bodies(&m, false).unwrap());
    let on = |bed: &str, plan: &Plan| {
        let p = Plate::new(list.clone(), plan, machine(bed));
        let c = check_plate(&p, material("PLA"), &Settings::default());
        (p, c)
    };
    let (_, c) = on("Bambu Lab A1", &Plan::default());
    let f = &c.issues[0].fixes[0];
    assert!(c.blocked && f.act == "spin");
    let up = Choice::default().turn;
    let turn = lay(&list[0], &up, &Lay::Turn(2, f.value)).unwrap();
    let mut plan = Plan::default();
    plan.pieces
        .insert(list[0].key.clone(), Choice { copies: 1, turn });
    let (p, c) = on("Bambu Lab A1", &plan);
    assert!(!c.blocked);
    sound(&p);
    // The P1S keeps a corner free, and that leaves too little room.
    let (_, c) = on("Bambu Lab P1S", &Plan::default());
    assert!(c.issues[0].fixes.iter().all(|f| f.act != "spin"));
}

#[test]
fn the_check_asks_for_supports_exactly_when_the_slicer_would_make_them() {
    let on = Settings {
        supports: true,
        ..Default::default()
    };
    let mut asked = 0;
    for f in std::fs::read_dir("examples").unwrap() {
        let f = f.unwrap().path();
        let p = plate(
            &std::fs::read_to_string(&f).unwrap(),
            &Plan::default(),
            "Bambu Lab A1",
        );
        let asks = check_plate(&p, material("PLA"), &Settings::default())
            .issues
            .iter()
            .any(|i| i.title == "Needs supports");
        let cut = slice_placed(
            &p.solid(),
            &on,
            &p.machine,
            material("PLA"),
            &AtomicBool::new(false),
        )
        .unwrap();
        // A gram or less goes under what the check calls small overhangs.
        let grams = cut.summary.kinds[tessel::slicer::Kind::Support as usize][1];
        assert!(asks || grams <= 1.0, "{f:?}: silent, but {grams} g");
        assert!(!asks || grams > 0.2, "{f:?}: asks, for only {grams} g");
        asked += u32::from(asks);
    }
    assert!(asked >= 2);
}

#[test]
fn small_overhangs_say_where_and_promise_only_real_props() {
    let on = Settings {
        supports: true,
        ..Default::default()
    };
    // Under each block: a shallow step at the bed, and a real shelf on a knob.
    let step = "box(40, 20, 20) - box(20, 8, 0.4)";
    let knob = "cylinder(10, 12) + cylinder(11.5, 5).move(0, 0, 7)";
    for (src, props) in [(step, false), (knob, true)] {
        let p = plate(src, &Plan::default(), "Bambu Lab A1");
        let find = |s: &Settings, title: &str| {
            let c = check_plate(&p, material("PLA"), s);
            c.issues.into_iter().find(|i| i.title == title)
        };
        let small = find(&Settings::default(), "Small overhangs").unwrap();
        assert_eq!(small.level, "info");
        assert!(!small.detail.contains(" 0 mm up"), "{}", small.detail);
        assert_eq!(
            small.detail.contains("at the very bottom"),
            !props,
            "{}",
            small.detail
        );
        let cut = slice_placed(
            &p.solid(),
            &on,
            &p.machine,
            material("PLA"),
            &AtomicBool::new(false),
        )
        .unwrap();
        let grams = cut.summary.kinds[tessel::slicer::Kind::Support as usize][1];
        // Silence may leave a trace, a few hundredths of a gram at most.
        assert_eq!(grams > 0.05, props, "{src}: {grams} g");
        assert_eq!(find(&on, "Supports hold the overhangs").is_some(), props);
    }
}
