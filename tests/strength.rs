//! The whole stress check: several parts, screws, prints, wear, yielding and
//! how far off it is, against sums that can be done by hand.
use std::sync::atomic::AtomicBool;
use tessel::mesh::Mesh;
use tessel::script::build_simple;
use tessel::stress::setup::{Body, Fit, Joint, Print, Repeat, Screw, Setup};
use tessel::stress::{Hold, Load, Options, Report, Settings, deep, material};

fn mesh(src: &str) -> Mesh {
    build_simple(src)
        .unwrap_or_else(|e| panic!("{src}: {e}"))
        .mesh
}

fn bodies(list: &[(&str, &str, &str)]) -> Vec<Body> {
    list.iter()
        .map(|(name, stuff, src)| Body {
            name: (*name).into(),
            mesh: mesh(src),
            material: material(stuff).unwrap(),
        })
        .collect()
}

fn go(
    setup: Setup,
    one: &str,
    stuff: &str,
    cells: u32,
    holds: Vec<Hold>,
    loads: Vec<Load>,
) -> Result<Report, String> {
    let s = Settings {
        cells,
        material: material(stuff).unwrap(),
        holds,
        loads,
    };
    let m = if one.is_empty() {
        Mesh::default()
    } else {
        mesh(one)
    };
    let r = deep(
        &m,
        &s,
        &setup,
        &Options::default(),
        &AtomicBool::new(false),
        &|_| {},
    );
    if let Ok((r, f)) = &r {
        println!(
            "moves {:.5}, stress {:.4}, safety {:.3}, errors {:?} {:?}, {} steps, {:.1} s\n  {:?}\n  {:?}\n  {:?}",
            r.max_move_mm,
            r.max_stress_mpa,
            r.safety,
            r.move_error,
            r.stress_error,
            r.steps,
            r.seconds,
            r.more,
            r.notes,
            r.withheld
        );
        assert!(r.settled);
        assert!(f.data.iter().flatten().all(|v| v.is_finite()));
        for k in 0..3 {
            let off = (r.load_n[k] + r.held_n[k]).abs();
            let all: f64 = r.more.holds.iter().flatten().map(|v| v.abs()).sum();
            assert!(off < 1e-3 * all, "{off} of {all}");
        }
    }
    r.map(|r| r.0)
}

fn near(what: &str, got: f64, textbook: f64, allowed: f64) {
    let off = got / textbook - 1.0;
    println!(
        "NEAR {what}: {got:.5} against {textbook:.5}, {:+.2}%",
        off * 100.0
    );
    assert!(off.abs() < allowed, "{what}: {got} not {textbook}");
}

/// The side of everything that looks this way at this place along it.
fn side(axis: usize, at: f32, out: f32) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let (mut lo, mut hi, mut facing) = ([-500.0; 3], [500.0; 3], [0.0; 3]);
    (lo[axis], hi[axis], facing[axis]) = (at - 0.01, at + 0.01, out);
    (lo, hi, facing)
}
fn held(axis: usize, at: f32, out: f32) -> Hold {
    let (lo, hi, facing) = side(axis, at, out);
    Hold::Face { lo, hi, facing }
}
fn slid(axis: usize, at: f32, out: f32) -> Hold {
    let (lo, hi, facing) = side(axis, at, out);
    Hold::Slide {
        lo,
        hi,
        facing: Some(facing),
    }
}
fn carried(axis: usize, at: f32, out: f32, newtons: [f32; 3]) -> Load {
    let (lo, hi, facing) = side(axis, at, out);
    Load::Carry {
        lo,
        hi,
        facing: Some(facing),
        at: None,
        newtons,
        newton_metres: [0.0; 3],
    }
}

#[test]
fn two_bars_glued_end_to_end_stretch_as_one_after_the_other() {
    let setup = Setup {
        bodies: bodies(&[
            ("steel", "steel", "box(50, 10, 10)"),
            ("alu", "6061", "box(50, 10, 10).move(50, 0, 0)"),
        ]),
        ..Setup::default()
    };
    let r = go(
        setup,
        "",
        "steel",
        30,
        vec![
            slid(0, -25.0, -1.0),
            slid(1, -5.0, -1.0),
            slid(2, 0.0, -1.0),
        ],
        vec![carried(0, 75.0, 1.0, [1000.0, 0.0, 0.0])],
    )
    .unwrap();
    let e = |n: &str| material(n).unwrap().stiffness_mpa;
    // Only as they pull along x: the ends thin by different amounts, which
    // changes it by next to nothing.
    let x = 1000.0 * 50.0 / 100.0 * (1.0 / e("steel") + 1.0 / e("6061"));
    near("two bars", r.max_move_mm, x, 0.02);
    near("through the glue", -r.more.joints[0].press_n, 1000.0, 1e-3);
    assert_eq!(r.more.parts.len(), 2);
}

#[test]
fn a_block_that_only_stands_presses_and_comes_off_when_pulled() {
    let make = || Setup {
        bodies: bodies(&[
            ("foot", "steel", "box(40, 40, 10)"),
            ("block", "steel", "box(20, 20, 20).move(0, 0, 10)"),
        ]),
        usual: Fit::Touch,
        friction: 0.3,
        ..Setup::default()
    };
    let push = |f: [f32; 3]| vec![carried(2, 30.0, 1.0, f)];
    let r = go(
        make(),
        "",
        "steel",
        16,
        vec![held(2, 0.0, -1.0)],
        push([0.0, 0.0, -400.0]),
    )
    .unwrap();
    near("pressed", r.more.joints[0].press_n, 400.0, 0.01);
    assert!(r.more.joints[0].closed > 0.9);
    // Pushed along with 0.1 of that it stays, and the push goes through.
    let r = go(
        make(),
        "",
        "steel",
        16,
        vec![held(2, 0.0, -1.0)],
        push([40.0, 0.0, -400.0]),
    )
    .unwrap();
    near("rubbed", r.more.joints[0].along_n, 40.0, 0.02);
    // With half of it, it slides away; pulled up, it lifts off.
    for f in [[200.0, 0.0, -400.0], [0.0, 0.0, 100.0]] {
        let e = go(make(), "", "steel", 16, vec![held(2, 0.0, -1.0)], push(f))
            .err()
            .unwrap();
        assert!(e.contains("Nothing keeps block in place"), "{e}");
    }
}

#[test]
fn a_tightened_screw_holds_two_plates_together() {
    let plates = |lift: f32| Setup {
        bodies: bodies(&[
            (
                "lid",
                "steel",
                "box(30, 30, 8).move(0, 0, 8) - cylinder(2.75, 40).move(0, 0, -5)",
            ),
            (
                "base",
                "steel",
                "box(30, 30, 8) - cylinder(2.5, 40).move(0, 0, -5)",
            ),
        ]),
        usual: Fit::Touch,
        friction: 0.2,
        screws: vec![Screw {
            size: "M5".into(),
            from: [0.0, 0.0, 16.0],
            to: [0.0, 0.0, 1.0],
            preload_n: Some(lift as f64),
            torque_nm: None,
            class: "8.8".into(),
        }],
        ..Setup::default()
    };
    let r = go(
        plates(5000.0),
        "",
        "steel",
        20,
        vec![held(2, 0.0, -1.0)],
        vec![carried(2, 16.0, 1.0, [0.0, 0.0, 1000.0])],
    )
    .unwrap();
    let (s, j) = (&r.more.screws[0], &r.more.joints[0]);
    // What pulls the lid up comes off the press between the plates first; the
    // screw feels a small share of it, as every handbook has it.
    near("lid", s.pull_n - j.press_n, 1000.0, 0.02);
    assert!(s.pull_n > 5000.0 && s.pull_n < 5500.0, "{}", s.pull_n);
    near("screw's stress", s.safety, 580.0 * 14.2 / s.pull_n, 0.05);
    assert!(j.press_n > 4000.0);
}

#[test]
fn a_print_is_as_strong_as_its_layers_when_they_are_pulled_apart() {
    let bar = "box(60, 10, 10)";
    let pull = || vec![carried(0, 30.0, 1.0, [1000.0, 0.0, 0.0])];
    let hold = || {
        vec![
            slid(0, -30.0, -1.0),
            slid(1, -5.0, -1.0),
            slid(2, 0.0, -1.0),
        ]
    };
    let print = |up: [f64; 3], infill: f64| Setup {
        print: Some(Print {
            up,
            infill,
            ..Print::default()
        }),
        ..Setup::default()
    };
    let own = material("pla").unwrap().strength_mpa / 10.0;
    let r = go(print([0.0, 0.0, 1.0], 1.0), bar, "pla", 24, hold(), pull()).unwrap();
    near("along the layers", r.safety, own, 0.03);
    let p = r.more.print.unwrap();
    assert!(p.ways[2].up == [1.0, 0.0, 0.0] && !p.layers_first);
    let r = go(print([1.0, 0.0, 0.0], 1.0), bar, "pla", 24, hold(), pull()).unwrap();
    let p = r.more.print.unwrap();
    near(
        "across them, at worst",
        p.safety[0],
        own * p.across[0],
        0.03,
    );
    near("across them, at best", p.safety[1], own * p.across[1], 0.03);
    assert!(p.layers_first && p.ways[0].up != [1.0, 0.0, 0.0]);
    // Three walls of 0.42 mm all round a bar 10 by 10, and a fifth inside.
    let r = go(print([0.0, 0.0, 1.0], 0.2), bar, "pla", 48, hold(), pull()).unwrap();
    // The walls take 44 of its 100 mm2 and the rest an eighth as much. Where
    // the solid ends pass the pull on to the walls it is worked harder.
    let inner = (10.0f64 - 2.0 * 1.26).powi(2);
    let taut = 100.0 - inner + 0.125 * inner;
    let long = 1000.0 * 60.0 / (material("pla").unwrap().stiffness_mpa * taut);
    near("hollow bar", r.max_move_mm, long, 0.12);
    let clear = r.more.clear.unwrap().safety;
    assert!(
        clear < own * taut / 100.0 && clear > 0.7 * own * taut / 100.0,
        "{clear}"
    );
}

#[test]
fn wear_goes_by_the_swing_and_the_mean() {
    // 6061, 120 MPa off and on: 60 either way about 60, 67 to and fro.
    let setup = Setup {
        repeat: Some(Repeat {
            times: 1e5,
            ..Repeat::default()
        }),
        ..Setup::default()
    };
    let r = go(
        setup,
        "box(60, 10, 10)",
        "6061",
        24,
        vec![
            slid(0, -30.0, -1.0),
            slid(1, -5.0, -1.0),
            slid(2, 0.0, -1.0),
        ],
        vec![carried(0, 30.0, 1.0, [12000.0, 0.0, 0.0])],
    )
    .unwrap();
    let life = r.more.life.unwrap();
    near("swing", life.amplitude_mpa, 60.0, 0.03);
    near("mean", life.mean_mpa, 60.0, 0.03);
    assert_eq!(life.enough, "yes");
    assert!(life.times[1].is_none());
}

#[test]
fn past_yield_it_says_so_and_how_far_it_stretches() {
    let m = material("6061").unwrap();
    let twice = (2.0 * m.strength_mpa * 100.0) as f32;
    let r = go(
        Setup::default(),
        "box(60, 10, 10)",
        "6061",
        16,
        vec![
            slid(0, -30.0, -1.0),
            slid(1, -5.0, -1.0),
            slid(2, 0.0, -1.0),
        ],
        vec![carried(0, 30.0, 1.0, [twice, 0.0, 0.0])],
    )
    .unwrap();
    let past = r.more.past.unwrap();
    near(
        "Neuber",
        past.strain,
        400.0 * m.strength_mpa / m.stiffness_mpa,
        0.05,
    );
    assert!(past.share > 0.9 && past.says.contains("stops being true"));
}

#[test]
fn a_sharp_inside_corner_is_withheld_and_a_little_way_off_it_settles() {
    let bracket = "box(40, 10, 5) + box(5, 10, 40).move(-17.5, 0, 0)";
    let r = go(
        Setup::default(),
        bracket,
        "6061",
        40,
        vec![held(2, 40.0, 1.0)],
        vec![carried(0, 20.0, 1.0, [0.0, 0.0, -50.0])],
    )
    .unwrap();
    assert_eq!(r.more.grids.len(), 3);
    assert!(r.move_error.unwrap() < 3.0);
    assert!(r.withheld.iter().any(|w| w.starts_with("max_stress_mpa")));
    let clear = r.more.clear.unwrap();
    // The upright takes 50 N at an arm of 35 mm to its own middle, and the
    // pull itself.
    let textbook = 50.0 * 37.5 / (10.0 * 25.0 / 6.0) + 1.0;
    assert!(clear.error.unwrap() < 15.0);
    assert!(
        clear.stress_mpa > 0.9 * textbook && clear.stress_mpa < 1.5 * textbook,
        "{} {textbook}",
        clear.stress_mpa
    );
}

#[test]
fn a_rounded_corner_has_a_true_highest_stress_and_it_is_told() {
    // Worked hardest in the rounding, well off the hole and the wall. It still
    // climbs a little from grid to grid, but there is a value to climb to.
    let hook = "let a = box(60, 20, 8) + box(8, 20, 40).move(-26, 0, 0);
        a.round_edges([[-22, 0, 8]], 5) - cylinder(3, 60).rotate(0, 90, 0).move(-60, 0, 30)";
    let r = go(
        Setup::default(),
        hook,
        "PLA",
        60,
        vec![
            Hold::Box {
                lo: [-29.98, -3.02, 26.98],
                hi: [-22.02, 3.02, 33.02],
            },
            slid(0, -30.0, -1.0),
        ],
        vec![Load::Force {
            at: [25.0, 0.0, 8.0],
            newtons: [0.0, 0.0, -40.0],
            spread_mm: 4.0,
        }],
    )
    .unwrap();
    assert!(r.withheld.is_empty(), "{:?}", r.withheld);
    let clear = r.more.clear.unwrap();
    assert!((clear.stress_mpa / r.max_stress_mpa - 1.0).abs() < 1e-9);
    // Above the plain beam's bending there, as in any corner, and not by much
    // in one this round.
    let beam = 40.0 * 43.0 / (20.0 * 64.0 / 6.0);
    assert!(
        r.max_stress_mpa > beam && r.max_stress_mpa < 2.0 * beam,
        "{} {beam}",
        r.max_stress_mpa
    );
}

#[test]
fn every_new_hold_and_load_does_what_it_says() {
    let bar = "box(60, 10, 10)";
    let m = material("6061").unwrap();
    let rest = || vec![slid(1, -5.0, -1.0), slid(2, 0.0, -1.0)];
    let one = |hold: Hold, loads: Vec<Load>| {
        let mut holds = rest();
        holds.push(hold);
        go(Setup::default(), bar, "6061", 16, holds, loads)
    };
    // Pulled 0.05 mm longer by hand.
    let (lo, hi, facing) = side(0, 30.0, 1.0);
    let moved = Hold::Moved {
        lo,
        hi,
        facing: Some(facing),
        mm: [0.05, 0.0, 0.0],
    };
    let mut holds = rest();
    holds.extend([slid(0, -30.0, -1.0), moved]);
    let r = go(Setup::default(), bar, "6061", 24, holds, vec![]);
    let r = r.unwrap();
    near(
        "given movement",
        r.held_n[0].abs().max(r.more.holds[3][0].abs()),
        0.05 / 60.0 * m.stiffness_mpa * 100.0,
        0.05,
    );
    // On a spring of 1000 N/mm.
    let (lo, hi, facing) = side(0, -30.0, -1.0);
    let spring = Hold::Spring {
        lo,
        hi,
        facing: Some(facing),
        n_per_mm: 1000.0,
    };
    let r = one(spring, vec![carried(0, 30.0, 1.0, [500.0, 0.0, 0.0])]).unwrap();
    near(
        "spring",
        r.max_move_mm,
        0.5 + 500.0 * 60.0 / (100.0 * m.stiffness_mpa),
        0.01,
    );
    // Pressure on one side, and a push that acts far off the part.
    let (lo, hi, facing) = side(0, 30.0, 1.0);
    let press = Load::Press {
        lo,
        hi,
        facing: Some(facing),
        pascals: 2e6,
    };
    let r = one(slid(0, -30.0, -1.0), vec![press]).unwrap();
    near("pressure", r.max_stress_mpa, 2.0, 0.02);
    let far = Load::Carry {
        lo,
        hi,
        facing: Some(facing),
        at: Some([130.0, 0.0, 5.0]),
        newtons: [0.0, 0.0, -10.0],
        newton_metres: [0.0; 3],
    };
    let r = go(
        Setup::default(),
        bar,
        "6061",
        24,
        vec![held(0, -30.0, -1.0)],
        vec![far],
    )
    .unwrap();
    // An arm of 160 mm at the wall, 100 at the near end.
    let i = 1e4 / 12.0;
    let bend = 10.0 * 60f64.powi(3) / (3.0 * m.stiffness_mpa * i)
        + 1000.0 * 3600.0 / (2.0 * m.stiffness_mpa * i);
    near("push from afar", r.max_move_mm, bend, 0.03);
    // A pin pushed against one half of a hole: all of it arrives.
    let pin = Load::Bearing {
        lo: [-6.0, -6.0, -1.0],
        hi: [6.0, 6.0, 6.0],
        newtons: [300.0, 0.0, 0.0],
    };
    let r = go(
        Setup::default(),
        "box(60, 30, 5) - cylinder(4, 20).move(0, 0, -5)",
        "6061",
        24,
        vec![held(0, -30.0, -1.0)],
        vec![pin],
    )
    .unwrap();
    near("pin", r.load_n[0], 300.0, 1e-3);
}

#[test]
fn odd_setups_are_refused_in_plain_words() {
    let two = bodies(&[
        ("a", "pla", "box(10, 10, 10)"),
        ("b", "pla", "box(10, 10, 10).move(0, 0, 30)"),
    ]);
    let load = || vec![carried(2, 10.0, 1.0, [0.0, 0.0, -1.0])];
    let hold = || vec![held(2, 0.0, -1.0)];
    let joint = |b: &str| Setup {
        bodies: two.clone(),
        joints: vec![Joint {
            a: "a".into(),
            b: b.into(),
            fit: Fit::Bonded,
            friction: 0.0,
        }],
        ..Setup::default()
    };
    let e = go(joint("c"), "", "pla", 12, hold(), load()).err().unwrap();
    assert!(e.contains("no such part"), "{e}");
    let e = go(joint("b"), "", "pla", 12, hold(), load()).err().unwrap();
    assert!(e.contains("do not meet anywhere"), "{e}");
    let print = Setup {
        print: Some(Print::default()),
        ..Setup::default()
    };
    let e = go(print, "box(10, 10, 10)", "6061", 8, hold(), load())
        .err()
        .unwrap();
    assert!(e.contains("no layers"), "{e}");
    let wear = Setup {
        repeat: Some(Repeat::default()),
        ..Setup::default()
    };
    let e = go(wear, "box(10, 10, 10)", "abs", 8, hold(), load())
        .err()
        .unwrap();
    assert!(e.contains("cannot be said"), "{e}");
}
