//! The board as a solid, the case round it, how it fits, and how warm it gets.
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use tessel::board::library::{Footprint, Pad};
use tessel::board::physical::{self, fit, shape, warm};
use tessel::board::{Design, Finding, Net, P, Part, Pin, Place, Track, Via, Zone};
use tessel::heat;
use tessel::script::{Model, build_simple};

/// A script sees one open design at a time, so these take turns.
static TURN: Mutex<()> = Mutex::new(());
fn open(d: &Design) -> MutexGuard<'static, ()> {
    let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    physical::hand(Some(Arc::new(d.clone())));
    turn
}
fn build(s: &str) -> Model {
    build_simple(s).unwrap_or_else(|e| panic!("{e}\n{s}"))
}
fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b} within {by}");
}
fn part(id: u32, name: &str, footprint: &str, at: P, turn: f64) -> Part {
    let place = Place {
        at,
        turn,
        ..Place::default()
    };
    Part {
        id,
        name: name.into(),
        footprint: footprint.into(),
        place: Some(place),
        ..Part::default()
    }
}
fn plate(w: f64, h: f64) -> Design {
    let mut d = Design::default();
    d.board.outline = vec![vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]];
    d
}
/// A board with a USB socket at its front edge, a chip, a can and screw holes.
fn demo() -> Design {
    let mut d = plate(60.0, 40.0);
    let deep = d.footprint("USB-C").unwrap().body[1];
    d.parts = vec![
        part(1, "J1", "USB-C", [30.0, deep / 2.0], 0.0),
        part(2, "U1", "SOIC-8", [30.0, 22.0], 0.0),
        part(3, "C1", "Radial 6.3 mm", [45.0, 25.0], 0.0),
        part(4, "R1", "0603", [20.0, 22.0], 90.0),
    ];
    for (i, at) in [[4.0, 4.0], [56.0, 4.0], [56.0, 36.0], [4.0, 36.0]]
        .into_iter()
        .enumerate()
    {
        let i = i as u32 + 1;
        d.parts
            .push(part(10 + i, &format!("H{i}"), "Mounting hole M3", at, 0.0));
    }
    d
}
fn case(d: &Design) -> String {
    let a = json!({"do": "case"});
    let v = physical::call(d, &a, &AtomicBool::new(false)).unwrap();
    v["script"].as_str().unwrap().into()
}
fn fits(d: &Design, script: &str) -> Vec<Finding> {
    let _turn = open(d);
    fit::check(d, Some(&build(script))).unwrap().findings
}
fn rules(l: &[Finding]) -> Vec<&str> {
    l.iter().map(|f| f.rule.as_str()).collect()
}
fn has(l: &[Finding], bad: bool, rule: &str, id: u32) {
    let any = l
        .iter()
        .any(|f| f.bad == bad && f.rule == rule && f.parts.contains(&id));
    assert!(any, "no {rule} for {id} in {l:#?}");
}

#[test]
fn the_board_is_as_large_and_as_thick_as_drawn_with_its_holes() {
    let mut d = plate(60.0, 40.0);
    d.board
        .outline
        .push(vec![[10.0, 10.0], [20.0, 10.0], [20.0, 20.0], [10.0, 20.0]]);
    let b = shape::built(&d).unwrap();
    near(b.board().volume(), (60.0 * 40.0 - 100.0) * 1.6, 1e-6);
    // The screw holes are found, with the screw that passes.
    let b = shape::built(&demo()).unwrap();
    assert_eq!(b.holes.len(), 4);
    assert!(
        b.holes.iter().all(|h| h.screw == "M3" && h.d > 3.0),
        "{:?}",
        b.holes
    );
}

#[test]
fn every_footprint_of_the_library_stands_on_the_board() {
    use rayon::prelude::*;
    tessel::board::library::footprints()
        .par_iter()
        .for_each(|name| {
            for back in [false, true] {
                let mut d = plate(120.0, 120.0);
                let mut p = part(1, "X1", name, [60.0, 60.0], 30.0);
                p.place.as_mut().unwrap().back = back;
                d.parts = vec![p];
                let b = shape::built(&d).unwrap();
                for c in &b.comps {
                    let s = shape::seat(&c.solid(), &c.place, b.thickness);
                    assert!(s.volume() > 0.0, "{name}");
                    let z = s.bounding_box();
                    let (out, legs) = if back {
                        (-z.min.z, z.max.z)
                    } else {
                        (z.max.z - b.thickness, b.thickness - z.min.z)
                    };
                    assert!(
                        (out - c.height).abs() < 0.03,
                        "{name}: {out} not {}",
                        c.height
                    );
                    assert!(legs < b.thickness + 1.51, "{name}: legs {legs}");
                    // Its legs go through their holes and touch nothing.
                    let hit = s.intersection(&b.board()).volume();
                    assert!(hit < 1e-6, "{name} cuts {hit} mm3 of the board");
                }
            }
        });
}

#[test]
fn a_script_gets_the_board_and_follows_it() {
    let mut d = demo();
    let s = r#"let b = board([0, 0, 10]);
        part("frame", b.outline.offset(2).extrude(3));
        part("copy", b.solid);
        print(`${b.width} ${b.top} ${b.holes.len()} ${b.openings[0].name} ${b.parts.len()}`);"#;
    let _turn = open(&d);
    let m = build(s);
    assert!(m.log.iter().any(|l| l == "60.0 11.6 4 J1 4"), "{:?}", m.log);
    assert!(m.extra.placed.is_none());
    d.board.outline[0][1][0] = 70.0;
    d.board.outline[0][2][0] = 70.0;
    physical::hand(Some(Arc::new(d)));
    near(build(s).solids[0].bounding_box().max.x, 72.0, 1e-6);
    physical::hand(None);
    let e = build_simple(s).err().unwrap();
    assert!(e.contains("no board yet"), "{e}");
}

#[test]
fn a_turned_board_puts_its_points_where_its_solid_is() {
    let d = demo();
    let _turn = open(&d);
    let m = build("place_board([5, 6, 7], [90, 0, 30]);");
    let pose = m.extra.placed.clone().unwrap();
    let hole = &shape::built(&d).unwrap().holes[1];
    let s = "let b = place_board([5, 6, 7], [90, 0, 30]); let h = b.holes[1];
         print(`${h.at[0]} ${h.at[1]} ${h.at[2]}`);";
    let said = &build(s).log[0];
    let want = pose.point([hole.at[0], hole.at[1], 0.0]);
    let got: Vec<f64> = said.split(' ').map(|v| v.parse().unwrap()).collect();
    (0..3).for_each(|k| near(got[k], want[k], 1e-9));
    assert!(
        m.bodies[0].why().is_none(),
        "the board keeps its true circles"
    );
    let mid = pose.point([30.0, 20.0, 0.8]);
    let b = m.solids[0].bounding_box();
    near((b.min.x + b.max.x) / 2.0, mid[0], 1e-6);
    near((b.min.y + b.max.y) / 2.0, mid[1], 1e-6);
    near((b.min.z + b.max.z) / 2.0, mid[2], 1e-6);
}

#[test]
fn the_case_to_start_from_fits_its_board() {
    let d = demo();
    let l = fits(&d, &case(&d));
    assert!(l.is_empty(), "{l:#?}");
    // Without holes the board rests on a ledge.
    let mut d = demo();
    d.parts.truncate(4);
    let l = fits(&d, &case(&d));
    assert!(l.is_empty(), "{l:#?}");
    assert!(shape::built(&d).unwrap().holes.is_empty());
}

#[test]
fn what_does_not_fit_is_found() {
    let d = demo();
    let good = case(&d);
    // No opening for the socket.
    let shut = good.replace("base -= o.cut; lid -= o.cut;", "");
    has(&fits(&d, &shut), true, "opening", 1);
    // An opening 1.5 mm too high.
    let off = good.replace(
        "base -= o.cut; lid -= o.cut;",
        "base -= o.cut.move(0, 0, 1.5);",
    );
    let l = fits(&d, &off);
    has(&l, true, "opening", 1);
    assert!(l.iter().any(|f| f.says.contains("at the bottom")), "{l:#?}");
    // A lid that comes down on the tall can, and one that leaves a hair.
    let can = shape::built(&d).unwrap().comps[2].height;
    let over = |gap: f64| {
        format!(
            "let b = place_board([0, 0, 5]); part(\"lid\", box(60, 40, 2).move(30, 20, b.top + {}));",
            can + gap
        )
    };
    has(&fits(&d, &over(-1.0)), true, "clash", 3);
    has(&fits(&d, &over(0.4)), false, "room", 3);
    let l = fits(&d, &over(3.0));
    assert!(
        !rules(&l).contains(&"room") && !rules(&l).contains(&"clash"),
        "{l:#?}"
    );
    // Nothing under the holes.
    assert_eq!(
        rules(&l).iter().filter(|r| **r == "held").count(),
        4,
        "{l:#?}"
    );
}

#[test]
fn a_screw_on_copper_is_found() {
    let mut d = demo();
    d.board.tracks.push(Track {
        net: "5V".into(),
        width: 0.5,
        path: vec![[1.8, 0.0], [1.8, 20.0]],
        ..Track::default()
    });
    // By itself: where the head would lie.
    let r = fit::check(&d, None).unwrap();
    assert!(
        !r.placed && rules(&r.findings) == ["screw"],
        "{:#?}",
        r.findings
    );
    // With a screw in the model it is said once, and for sure.
    let s = "let b = place_board([0, 0, 5]);
        part(\"screw\", cylinder(2.75, 3).move(4, 4, b.top)); made_of(\"screw\", \"steel\");
        part(\"post\", cylinder(3, 5).move(4, 4, 0));";
    let l = fits(&d, s);
    let metal: Vec<_> = l.iter().filter(|f| f.rule == "metal").collect();
    assert!(
        metal.len() == 1 && metal[0].bad && metal[0].nets == ["5V"],
        "{l:#?}"
    );
    assert!(!rules(&l).contains(&"screw"), "{l:#?}");
    d.board.tracks.clear();
    assert!(!rules(&fits(&d, s)).contains(&"metal"));
}

#[test]
fn a_socket_away_from_the_edge_is_found_and_an_old_model_is_refused() {
    let mut d = demo();
    d.parts[0].place.as_mut().unwrap().at[1] += 8.0;
    let r = fit::check(&d, None).unwrap();
    has(&r.findings, false, "facing", 1);
    // A wire may bend down to its terminal from 2 mm further out.
    let mut wired = plate(60.0, 40.0);
    let deep = wired.footprint("Screw terminal 2").unwrap().body[1];
    wired.parts = vec![part(
        1,
        "J2",
        "Screw terminal 2",
        [30.0, deep / 2.0 + 2.0],
        0.0,
    )];
    assert!(fit::check(&wired, None).unwrap().findings.is_empty());
    let _turn = open(&demo());
    let m = build("place_board();");
    assert!(
        fit::check(&d, Some(&m))
            .unwrap_err()
            .contains("Build the model again")
    );
}

/// A board with one square pad on the front that takes the heat.
fn heated(w: f64, h: f64, at: P, size: P) -> Design {
    let mut d = plate(w, h);
    d.footprints = vec![Footprint {
        name: "slab".into(),
        pads: vec![Pad {
            pin: "1".into(),
            size,
            ..Pad::default()
        }],
        body: [1.0, 1.0, 1.0],
        ..Footprint::default()
    }];
    d.parts = vec![part(1, "Q1", "slab", at, 0.0)];
    d.nets = vec![Net {
        name: "GND".into(),
        pins: vec![Pin {
            part: 1,
            pin: "1".into(),
        }],
        ..Net::default()
    }];
    d
}
fn asked(watts: f64, film: Option<f64>) -> warm::Ask {
    warm::Ask {
        watts: [(1, watts)].into(),
        film,
        ..warm::Ask::default()
    }
}
fn warmth(d: &Design, a: &warm::Ask) -> warm::Report {
    warm::run(d, a, &AtomicBool::new(false)).unwrap()
}

#[test]
fn heat_spread_evenly_warms_the_board_by_the_sum_of_its_film() {
    let d = heated(50.0, 40.0, [25.0, 20.0], [50.0, 40.0]);
    let mut a = asked(1.0, Some(10.0));
    a.stuff.through = 1e4;
    let r = warmth(&d, &a);
    // P / (h A) with both faces: 1 / (10 * 2 * 0.002).
    near(r.parts[0].board - 25.0, 25.0, 0.02);
    near(r.out, 1.0, 1e-6);
}

#[test]
fn a_copper_strip_heated_at_one_end_is_the_textbook_fin() {
    let (l, w) = (60.0, 6.0);
    let mut d = heated(l, w, [0.25, 3.0], [0.5, w]);
    d.board.tracks = [0, 1]
        .map(|layer| Track {
            layer,
            width: w,
            path: vec![[0.0, 3.0], [l, 3.0]],
            ..Track::default()
        })
        .to_vec();
    let mut a = asked(0.2, Some(20.0));
    a.stuff.through = 1e4;
    a.cells = 240;
    let r = warmth(&d, &a);
    // θ = P / (√(h p k A) tanh(m L)), Incropera table 3.4, tip closed.
    let kt: f64 = 390.0 * 2.0 * 35e-6 + 0.81 * 1.6e-3;
    let m = (2.0 * 20.0 / kt).sqrt();
    let want = 0.2 / (w * 1e-3 * (2.0 * 20.0 * kt).sqrt() * (m * l * 1e-3).tanh());
    near((r.hottest - 25.0) / want, 1.0, 0.01);
    let tip = f64::from(r.front[r.nx - 1].unwrap()) - 25.0;
    near(tip * (m * l * 1e-3).cosh() / want, 1.0, 0.01);
}

#[test]
fn a_plain_plate_gets_as_warm_as_in_the_heat_check() {
    let mut d = heated(40.0, 24.0, [20.0, 12.0], [8.0, 8.0]);
    d.board.copper = 0.0;
    let mut a = asked(0.5, Some(15.0));
    a.stuff = warm::Stuff {
        along: 3.0,
        through: 3.0,
        copper: 0.0,
    };
    let ours = warmth(&d, &a);
    let _turn = open(&d);
    let mesh = build("part(\"plate\", box(40, 24, 1.6).move(20, 12, 0));").mesh;
    let film = |z: f32| heat::Surface::Film {
        on: heat::Place::Box {
            lo: [-1.0, -1.0, z - 0.01],
            hi: [41.0, 25.0, z + 0.01],
        },
        w_m2k: 15.0,
        celsius: 25.0,
    };
    let s = heat::Settings {
        cells: 100,
        material: heat::Material {
            conductivity: vec![[20.0, 3.0]],
            ..heat::material("PLA").unwrap()
        },
        surfaces: vec![film(0.0), film(1.6)],
        sources: vec![heat::Source {
            lo: [16.0, 8.0, 1.2],
            hi: [24.0, 16.0, 1.6],
            watts: 0.5,
        }],
        start_c: 25.0,
        seconds: None,
        steps: 1,
    };
    let (r, f) = heat::run(&mesh, &s, &AtomicBool::new(false), &|_| {}).unwrap();
    near((ours.hottest - 25.0) / (r.max_c - 25.0), 1.0, 0.03);
    // Out at the corner, far from where the heat goes in.
    let theirs = f.at([1.0, 1.0, 1.6]) - 25.0;
    let i = (1.0 / ours.cell) as usize * (ours.nx + 1);
    near(
        (f64::from(ours.front[i].unwrap()) - 25.0) / theirs,
        1.0,
        0.03,
    );
}

#[test]
fn copper_and_vias_cool_a_part_and_too_much_heat_is_said() {
    let mut d = heated(40.0, 40.0, [20.0, 20.0], [3.0, 3.0]);
    let say = |d: &mut Design, k: &str, v: &str| {
        d.parts[0].fields.insert(k.into(), v.into());
    };
    say(&mut d, "heat", "800 mW");
    say(&mut d, "theta_jb", "20 °C/W");
    say(&mut d, "max_temp", "125 °C");
    say(&mut d, "power", "1/2 W");
    let call = |d: &Design, a: Value| {
        let a = warm::Ask::read(d, &a).unwrap();
        warmth(d, &a)
    };
    let alone = call(&d, json!({}));
    near(alone.watts, 0.8, 1e-9);
    near(alone.out, 0.8, 1e-4);
    near(
        alone.parts[0].inside.unwrap() - alone.parts[0].board,
        16.0,
        1e-6,
    );
    let bad = |r: &warm::Report| r.findings.iter().filter(|f| f.bad).count();
    assert!(rules(&alone.findings).contains(&"hot") && rules(&alone.findings).contains(&"power"));
    let line = d.board.outline[0].clone();
    for layer in [0, 1] {
        let outline = line.clone();
        d.board.zones.push(Zone {
            net: "GND".into(),
            layer,
            outline,
        });
    }
    let poured = call(&d, json!({}));
    assert!(
        poured.hottest < alone.hottest - 30.0,
        "{} {}",
        poured.hottest,
        alone.hottest
    );
    assert_eq!(bad(&poured), 1, "{:#?}", poured.findings);
    // Vias under it bring the heat to copper on the back alone.
    d.board.zones.remove(0);
    let apart = call(&d, json!({}));
    d.board.vias = (0..9)
        .map(|i| Via {
            net: "GND".into(),
            at: [19.0 + f64::from(i % 3), 19.0 + f64::from(i / 3)],
            drill: 0.3,
            size: 0.6,
            ..Via::default()
        })
        .collect();
    let joined = call(&d, json!({}));
    assert!(
        joined.hottest < apart.hottest - 5.0,
        "{} {}",
        joined.hottest,
        apart.hottest
    );
    // What the circuit's own sums give goes before what is written.
    let cool = call(&d, json!({"watts": {"1": 0.1}, "air": 40}));
    near(cool.watts, 0.1, 1e-9);
    assert!(
        cool.hottest > 40.0 && cool.findings.is_empty(),
        "{:#?}",
        cool.findings
    );
}

#[test]
fn the_view_gets_each_shape_once() {
    let mut d = demo();
    d.parts.push(part(5, "R2", "0603", [15.0, 22.0], 0.0));
    let v = physical::call(&d, &json!({"do": "view"}), &AtomicBool::new(false)).unwrap();
    assert_eq!(v["comps"].as_array().unwrap().len(), 5);
    assert_eq!(v["shapes"].as_array().unwrap().len(), 4);
    for s in v["shapes"].as_array().unwrap() {
        let n: u64 = s["runs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r[1].as_u64().unwrap())
            .sum();
        assert_eq!(s["at"].as_array().unwrap().len() as u64, 9 * n);
    }
}
