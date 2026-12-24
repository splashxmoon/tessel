use std::f64::consts::PI;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use tessel::heat::{Field, Material, Place, Report, Settings, Source, Surface, material, run};
use tessel::script::build_simple;

fn plain(conductivity: f64) -> Material {
    Material {
        name: "test metal".into(),
        conductivity: vec![[20.0, conductivity]],
        capacity: Some(500.0),
        density_g_cm3: 8.0,
    }
}

fn settings(cells: u32, material: Material, surfaces: Vec<Surface>) -> Settings {
    Settings {
        cells,
        material,
        surfaces,
        sources: vec![],
        start_c: 20.0,
        seconds: None,
        steps: 0,
    }
}

fn check(src: &str, s: &Settings) -> Result<(Report, Field), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mesh = build_simple(src)
        .unwrap_or_else(|e| panic!("{src}: {e}"))
        .mesh;
    let (r, f) = run(&mesh, s, &AtomicBool::new(false), &|_| {})?;
    println!(
        "{src}, {} cells: {:.3} to {:.3} C, {:.4} W in, {:.4} W out, {:?}, {:.2} s, {:?}",
        s.cells, r.min_c, r.max_c, r.in_w, r.out_w, r.grid, r.seconds, r.notes
    );
    assert!(r.settled);
    assert!(f.data.iter().chain(&f.corners).all(|v| v.is_finite()));
    if s.seconds.is_none() {
        assert!((r.in_w - r.out_w).abs() < 1e-5 * r.in_w.abs().max(20.0));
    }
    Ok((r, f))
}

fn near(what: &str, got: f64, textbook: f64, allowed: f64) {
    let off = got / textbook - 1.0;
    println!(
        "NEAR {what}: {got:.5} against {textbook:.5}, {:+.2}%, allowed {:.1}%",
        off * 100.0,
        allowed * 100.0
    );
    assert!(off.abs() < allowed, "{what}: {got} not {textbook}");
}

fn end(x: f32, w: f32) -> Place {
    Place::Box {
        lo: [x - 0.001, -w, -w],
        hi: [x + 0.001, w, w],
    }
}

#[test]
fn a_wall_between_two_airs() {
    // 10 mm of 20 W/(m K) with 100 C behind a film of 1000 and 0 C behind one
    // of 500 W/(m2 K). In cells that do not fit, turned 30 degrees, as well.
    let pass = 100.0 / (1.0 / 1000.0 + 0.01 / 20.0 + 1.0 / 500.0);
    let side = |x: f32, w_m2k: f64, celsius: f64| Surface::Film {
        on: end(x, 50.0),
        w_m2k,
        celsius,
    };
    let s = settings(
        40,
        plain(20.0),
        vec![side(-5.0, 1000.0, 100.0), side(5.0, 500.0, 0.0)],
    );
    let (r, _) = check("box(10, 40, 40)", &s).unwrap();
    near("wall, hot side", r.max_c, 100.0 - pass / 1000.0, 2e-4);
    near("wall, cold side", r.min_c, pass / 500.0, 2e-4);
    // 45 W put in at one end of a bar and out at the other, kept at 10 C.
    let s = settings(
        37,
        plain(20.0),
        vec![
            Surface::Flux {
                on: end(-20.0, 11.0),
                w_m2: 45.0 / 1e-4,
            },
            Surface::Fixed {
                on: end(20.0, 11.0),
                celsius: 10.0,
            },
        ],
    );
    let (r, _) = check("box(40, 10, 10)", &s).unwrap();
    near("bar, put in", r.in_w, 45.0, 1e-3);
    near(
        "bar, warm end",
        r.max_c - 10.0,
        45.0 * 0.04 / (20.0 * 1e-4),
        2e-3,
    );
}

#[test]
fn a_rod_that_makes_heat() {
    // 20 mm across, 1000 W/m through its length, cooled all round to 50 C:
    // the middle is warmer by q / 4 pi k, whatever its size.
    let mut s = settings(24, plain(20.0), vec![]);
    s.surfaces = vec![Surface::Fixed {
        on: Place::Box {
            lo: [-11.0, -11.0, 0.001],
            hi: [11.0, 11.0, 9.999],
        },
        celsius: 50.0,
    }];
    s.sources = vec![Source {
        lo: [-11.0, -11.0, -1.0],
        hi: [11.0, 11.0, 11.0],
        watts: 10.0,
    }];
    let (r, _) = check("cylinder(10, 10)", &s).unwrap();
    near(
        "rod, middle",
        r.max_c - 50.0,
        1000.0 / (4.0 * PI * 20.0),
        0.01,
    );
    // With air round it: q / 2 pi r h more.
    s.surfaces = vec![Surface::Film {
        on: Place::Box {
            lo: [-11.0, -11.0, 0.001],
            hi: [11.0, 11.0, 9.999],
        },
        w_m2k: 2000.0,
        celsius: 50.0,
    }];
    let (r, _) = check("cylinder(10, 10)", &s).unwrap();
    let film = 1000.0 / (2.0 * PI * 0.01 * 2000.0);
    near(
        "rod in air, middle",
        r.max_c - 50.0,
        film + 1000.0 / (4.0 * PI * 20.0),
        0.01,
    );
    near("rod in air, skin", r.min_c - 50.0, film, 0.01);
}

#[test]
fn a_fin_cools_along_its_length() {
    // A pin 5 mm across and 50 long at 100 C at its foot, in air of 20 C with
    // a film of 50: cosh m(L - x) / cosh mL, the tip closed.
    let (k, h) = (50.0, 50.0);
    let s = settings(
        80,
        plain(k),
        vec![
            Surface::Fixed {
                on: Place::Box {
                    lo: [-9.0, -9.0, -0.001],
                    hi: [9.0, 9.0, 0.001],
                },
                celsius: 100.0,
            },
            Surface::Film {
                on: Place::Box {
                    lo: [-9.0, -9.0, 0.001],
                    hi: [9.0, 9.0, 49.999],
                },
                w_m2k: h,
                celsius: 20.0,
            },
        ],
    );
    let (r, f) = check("cylinder(2.5, 50)", &s).unwrap();
    let m = (4.0 * h / (k * 0.005)).sqrt();
    let at = |z: f64| 80.0 * (m * (0.05 - z)).cosh() / (m * 0.05).cosh();
    near("fin, tip", r.min_c - 20.0, at(0.05), 0.01);
    near(
        "fin, halfway",
        f.at([0.0, 0.0, 25.0]) - 20.0,
        at(0.025),
        0.01,
    );
    let lost = 80.0 * (h * PI * 0.005 * k * PI * 0.0025f64.powi(2)).sqrt() * (m * 0.05).tanh();
    let given: f64 = r.out_w;
    assert!(
        given.abs() < 1e-3,
        "what comes in at the foot leaves again: {given}"
    );
    println!("fin loses {lost:.3} W");
}

#[test]
fn a_slab_cools_in_time() {
    // 20 mm thick, 200 C, dropped in a fluid of 0 C with a film that makes
    // its Biot number 1 on half the thickness. Heisler: the first terms of
    // the series, z tan z = 1.
    let k = 20.0;
    let mut s = settings(
        20,
        plain(k),
        vec![
            Surface::Film {
                on: end(-10.0, 9.0),
                w_m2k: k / 0.01,
                celsius: 0.0,
            },
            Surface::Film {
                on: end(10.0, 9.0),
                w_m2k: k / 0.01,
                celsius: 0.0,
            },
        ],
    );
    s.start_c = 200.0;
    let spread = k / (8000.0 * 500.0);
    let series = |time: f64, x: f64| -> f64 {
        (0..40)
            .map(|n| {
                let (mut lo, mut hi) = (n as f64 * PI, n as f64 * PI + PI / 2.0 - 1e-12);
                for _ in 0..80 {
                    let mid = (lo + hi) / 2.0;
                    if mid * mid.tan() < 1.0 {
                        lo = mid
                    } else {
                        hi = mid
                    }
                }
                let z = lo;
                4.0 * z.sin() / (2.0 * z + (2.0 * z).sin())
                    * (-z * z * spread * time / 1e-4).exp()
                    * (z * x).cos()
            })
            .sum()
    };
    let mut before = f64::MAX;
    for steps in [10, 20, 40] {
        s.seconds = Some(20.0);
        s.steps = steps;
        let (r, _) = check("box(20, 4, 4)", &s).unwrap();
        assert_eq!(r.history.len(), steps as usize + 1);
        let last = r.history[steps as usize];
        near(
            "slab, skin",
            last[1] as f64,
            200.0 * series(20.0, 1.0),
            0.01,
        );
        let middle = 200.0 * series(20.0, 0.0);
        near("slab, middle", r.max_c, middle, 0.01);
        // Halfway there.
        let half = r.history[steps as usize / 2];
        near(
            "slab, middle at 10 s",
            half[3] as f64,
            200.0 * series(10.0, 0.0),
            0.02,
        );
        before = before.min((r.max_c / middle - 1.0).abs());
    }
    assert!(before < 5e-3);
}

#[test]
fn a_ball_glows_its_heat_away() {
    // 20 mm across, 50 W inside, black, in the dark at -273 C: the fourth
    // root of what each m2 has to lose.
    let mut s = settings(
        24,
        plain(400.0),
        vec![Surface::Radiate {
            on: Place::All,
            emissivity: 0.8,
            celsius: 20.0,
        }],
    );
    s.sources = vec![Source {
        lo: [-11.0; 3],
        hi: [11.0; 3],
        watts: 50.0,
    }];
    let (r, _) = check("sphere(10)", &s).unwrap();
    let area = 4.0 * PI * 1e-4;
    let kelvin = (50.0 / (area * 0.8 * 5.670374e-8) + 293.15f64.powi(4)).powf(0.25);
    near("ball, skin", r.min_c + 273.15, kelvin, 0.01);
    // By an energy count while it warms: heat in, less heat out, is in it.
    s.surfaces.clear();
    s.seconds = Some(10.0);
    s.steps = 5;
    let (r, _) = check("sphere(10)", &s).unwrap();
    let ball = build_simple("sphere(10)").unwrap().mesh;
    let kilos = ball.volume().abs() * 1e-9 * 8000.0;
    near(
        "ball, warmed",
        r.history[5][2] as f64 - 20.0,
        500.0 / (kilos * 500.0),
        0.01,
    );
}

#[test]
fn conductivity_that_changes_with_heat() {
    // From 10 W/(m K) at 0 C to 30 at 1000 C, one end at each: what goes
    // through is that of the mean, and halfway along it is warmer than half.
    let stuff = Material {
        conductivity: vec![[0.0, 10.0], [1000.0, 30.0]],
        ..plain(1.0)
    };
    let s = settings(
        40,
        stuff,
        vec![
            Surface::Fixed {
                on: end(-20.0, 11.0),
                celsius: 1000.0,
            },
            Surface::Fixed {
                on: end(20.0, 11.0),
                celsius: 0.0,
            },
        ],
    );
    let (_, f) = check("box(40, 4, 4)", &s).unwrap();
    // 10 T + 0.01 T2 falls in a straight line from 20000 to 0.
    let half = (-10.0 + (100.0f64 + 4.0 * 0.01 * 10_000.0).sqrt()) / 0.02;
    near("halfway", f.at([0.0, 0.0, 2.0]), half, 0.002);
}

#[test]
fn says_what_is_missing() {
    assert!(material("PA12").unwrap_err().contains("no figure"));
    assert!(material("unobtainium").is_err());
    assert_eq!(material("inconel").unwrap().conductivity.len(), 9);
    let mut s = settings(20, material("PLA").unwrap(), vec![]);
    assert!(
        check("box(10, 10, 10)", &s)
            .err()
            .unwrap()
            .contains("Nothing carries heat away")
    );
    s.seconds = Some(5.0);
    s.steps = 5;
    let e = check("box(10, 10, 10)", &s).err().unwrap();
    assert!(e.contains("how much heat PLA holds"), "{e}");
    s.material = plain(1.0);
    s.surfaces = vec![Surface::Film {
        on: end(90.0, 1.0),
        w_m2k: 5.0,
        celsius: 0.0,
    }];
    assert!(
        check("box(10, 10, 10)", &s)
            .err()
            .unwrap()
            .contains("none of the part's surface")
    );
}
