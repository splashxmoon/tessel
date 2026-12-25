use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tessel::cfd::Field as Flow;
use tessel::heat;
use tessel::mesh::Mesh;
use tessel::script::build_simple;
use tessel::stress::{
    Endurance, Field, Heat, Hold, Hot, Load, Options, Report, Rotor, Settings, Warm, Wind,
    buckling, burst, campbell, endurance, fatigue, grid_study, hot, lasts, material, run, run_with,
    vibrate,
};

/// A bar 100 mm long and 10 mm square, lying along x on z = 0.
const BAR: &str = "box(100, 10, 10)";

fn mesh(src: &str) -> Mesh {
    build_simple(src)
        .unwrap_or_else(|e| panic!("{src}: {e}"))
        .mesh
}

fn settings(cells: u32, holds: Vec<Hold>, loads: Vec<Load>) -> Settings {
    Settings {
        cells,
        material: material("pla").unwrap(),
        holds,
        loads,
    }
}

fn try_check(src: &str, s: &Settings, wind: Option<Wind>) -> Result<(Report, Field), String> {
    run(&mesh(src), s, wind, &AtomicBool::new(false), &|_| {})
}

/// The solver uses every core, so run one check at a time.
fn check(src: &str, s: &Settings, wind: Option<Wind>) -> (Report, Field) {
    let _one = alone();
    let (r, f) = try_check(src, s, wind).unwrap();
    println!(
        "{src}, {} cells: moves {:.5} mm at {:?}, stress {:.5} MPa at {:?}, safety {:.1}, load {:?} N, held {:?} N, {:?} cells of {:.3} mm, {} steps, {:.2} s, {:?}",
        s.cells,
        r.max_move_mm,
        r.max_move_at,
        r.max_stress_mpa,
        r.max_stress_at,
        r.safety,
        r.load_n,
        r.held_n,
        r.grid,
        r.cell_mm,
        r.steps,
        r.seconds,
        r.notes
    );
    assert!(r.settled);
    assert_eq!(f.data.len(), f.dims.iter().product::<usize>());
    assert_eq!(f.dims, r.grid.map(|n| 2 * n));
    assert!(f.data.iter().flatten().all(|v| v.is_finite()));
    // What the holds push back with balances what was put on, to a millionth
    // of it (or of the pushes, where those cancel each other).
    let size = |v: [f64; 3]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let pushes: f64 = s
        .loads
        .iter()
        .map(|load| match load {
            Load::Force { newtons, .. } => size(newtons.map(|v| v as f64)),
            _ => 0.0,
        })
        .sum();
    let off = size([0, 1, 2].map(|k| r.held_n[k] + r.load_n[k]));
    assert!(
        off < 1e-6 * size(r.load_n).max(pushes),
        "balance off by {off} N"
    );
    let weakest = s.material.strength_mpa * s.material.across_layers;
    assert!((r.safety * r.max_stress_mpa / weakest - 1.0).abs() < 1e-9);
    (r, f)
}

fn cell(f: &Field, i: usize, j: usize, k: usize) -> [f64; 4] {
    f.data[(k * f.dims[1] + j) * f.dims[0] + i].map(|v| v as f64)
}

/// The mean over the eight halves of one cell of the check.
fn whole(f: &Field, i: usize, j: usize, k: usize) -> [f64; 4] {
    let mut sum = [0.0; 4];
    for a in 0..8 {
        let own = cell(f, 2 * i + (a & 1), 2 * j + (a >> 1 & 1), 2 * k + (a >> 2));
        (0..4).for_each(|v| sum[v] += own[v] / 8.0);
    }
    sum
}

/// How far from 1 a ratio is.
fn off(got: f64, textbook: f64) -> f64 {
    (got / textbook - 1.0).abs()
}

/// The end of the bar at x = -50.
fn left_end() -> Hold {
    Hold::Box {
        lo: [-51.0, -6.0, -1.0],
        hi: [-49.9, 6.0, 11.0],
    }
}

#[test]
fn a_pulled_bar_stretches_as_the_textbook_says() {
    // The pull is centred a little beyond the end, so that its reach takes in
    // the whole end face and none of the sides.
    let pull = Load::Force {
        at: [55.0, 0.0, 5.0],
        newtons: [100.0, 0.0, 0.0],
        spread_mm: 7.7,
    };
    let s = settings(40, vec![left_end()], vec![pull]);
    let (r, f) = check(BAR, &s, None);
    // Force times length over stiffness times area.
    let stretch = 100.0 * 100.0 / (s.material.stiffness_mpa * 100.0);
    println!("stretch {:+.3}%", (r.max_move_mm / stretch - 1.0) * 100.0);
    assert!(off(r.max_move_mm, stretch) < 0.02, "{}", r.max_move_mm);
    assert_eq!(r.max_move_at[0], 50.0);
    // Away from the ends the stress is force over area: 1 MPa.
    let mut worst = 0f64;
    for i in 10..30 {
        for k in 0..4 {
            for j in 0..4 {
                worst = worst.max(off(whole(&f, i, j, k)[3], 1.0));
            }
        }
    }
    println!("stress off by {:.4}%", worst * 100.0);
    assert!(worst < 0.03);
    assert!(off(r.load_n[0], 100.0) < 1e-9);
}

#[test]
fn a_cantilever_bends_as_the_textbook_says() {
    // One, four and eight cells through the thickness. Plain eight-cornered
    // cells would be 37%, 4.5% and 1.6% too stiff here.
    for (cells, allowed) in [(10, 0.05), (40, 0.05), (80, 0.02)] {
        let push = Load::Force {
            at: [50.0, 0.0, 5.0],
            newtons: [0.0, 0.0, -10.0],
            spread_mm: 3.0,
        };
        let s = settings(cells, vec![left_end()], vec![push]);
        let (r, f) = check(BAR, &s, None);
        let stiffness = s.material.stiffness_mpa;
        let shear = stiffness / (2.0 * (1.0 + s.material.poisson));
        let inertia = 10.0 * 10f64.powi(3) / 12.0;
        // Bending, and the little that shear adds: F L3 / 3 E I + F L / k G A.
        let droop = 10.0 * 100f64.powi(3) / (3.0 * stiffness * inertia)
            + 10.0 * 100.0 / (5.0 / 6.0 * shear * 100.0);
        println!(
            "{cells} cells: tip {:+.3}%",
            (r.max_move_mm / droop - 1.0) * 100.0
        );
        assert!(off(r.max_move_mm, droop) < allowed, "{}", r.max_move_mm);
        assert_eq!(r.max_move_at[0], 50.0);
        if cells == 10 {
            continue;
        }
        // On top, one thickness and more from the hold, the stress is the
        // bending moment times half the thickness over I.
        let top = f.dims[2] - 1;
        for i in [f.dims[0] / 10, f.dims[0] / 4, f.dims[0] / 2] {
            let x = (i as f64 + 0.5) * f.cell as f64;
            let textbook = 10.0 * (100.0 - x) * 5.0 / inertia;
            let got = cell(&f, i, f.dims[1] / 2, top)[3];
            println!(
                "  {x:.1} mm from the hold: stress {:+.3}%",
                (got / textbook - 1.0) * 100.0
            );
            assert!(off(got, textbook) < 0.1, "{got} of {textbook}");
        }
        // The highest of all is next to the hold, top or bottom.
        let root = 10.0 * 100.0 * 5.0 / inertia;
        println!("  peak {:+.3}%", (r.max_stress_mpa / root - 1.0) * 100.0);
        assert!(off(r.max_stress_mpa, root) < 0.1, "{}", r.max_stress_mpa);
        assert!(r.max_stress_at[0] < -40.0);
    }
}

#[test]
fn a_twisted_bar_turns_as_the_textbook_says() {
    // A turning couple of 100 N mm, 5 mm from the free end: each push lands
    // on the four cell faces round the middle of a side, 5 mm from the axis.
    let push = |at: [f32; 3], newtons: [f32; 3]| Load::Force {
        at,
        newtons,
        spread_mm: 0.0,
    };
    for (cells, allowed) in [(40, 0.07), (80, 0.03)] {
        let loads = vec![
            push([45.0, 5.0, 5.0], [0.0, 0.0, 5.0]),
            push([45.0, -5.0, 5.0], [0.0, 0.0, -5.0]),
            push([45.0, 0.0, 10.0], [0.0, -5.0, 0.0]),
            push([45.0, 0.0, 0.0], [0.0, 5.0, 0.0]),
        ];
        let s = settings(cells, vec![left_end()], loads);
        let (r, f) = check(BAR, &s, None);
        // Torque times length over G J, and J of a square is 0.1406 a4. The
        // end turns as one, so its corners move the angle times their
        // distance from the axis.
        let shear = s.material.stiffness_mpa / (2.0 * (1.0 + s.material.poisson));
        let angle = 100.0 * 95.0 / (shear * 0.1406 * 10f64.powi(4));
        let textbook = angle * 5.0 * 2f64.sqrt();
        println!(
            "{cells} cells: corner {:+.3}%",
            (r.max_move_mm / textbook - 1.0) * 100.0
        );
        assert!(off(r.max_move_mm, textbook) < allowed, "{}", r.max_move_mm);
        assert_eq!(r.max_move_at[0], 50.0);
        // The stress is highest in the middle of each side: 4.81 T / a3 of
        // shear, which counts the square root of 3 times in von Mises.
        let stress = 4.81 * 100.0 / 10f64.powi(3) * 3f64.sqrt();
        let got = cell(&f, f.dims[0] / 2, f.dims[1] / 2, f.dims[2] - 1)[3];
        println!("  stress {:+.3}%", (got / stress - 1.0) * 100.0);
        assert!(off(got, stress) < 0.1, "{got} of {stress}");
    }
}

#[test]
fn the_axes_are_all_alike() {
    // The same bar along x, y and z, pushed across each of the two other
    // ways, bends and is stressed the same to the last digit that counts.
    let mut seen: Vec<[f64; 2]> = Vec::new();
    for along in 0..3 {
        for way in (0..3).filter(|w| *w != along) {
            let mut size = [10.0; 3];
            size[along] = 100.0;
            // Boxes sit on z = 0 and are centred in x and y.
            let low = |k: usize| if k == 2 { 0.0 } else { -size[k] / 2.0 };
            let mut lo = [0, 1, 2].map(|k| low(k) - 1.0);
            let mut hi = [0, 1, 2].map(|k| low(k) + size[k] + 1.0);
            lo[along] = low(along) - 1.0;
            hi[along] = low(along) + 0.1;
            let mut at = [0, 1, 2].map(|k| low(k) + size[k] / 2.0);
            at[along] = low(along) + 100.0;
            let mut newtons = [0.0; 3];
            newtons[way] = 10.0;
            let push = Load::Force {
                at,
                newtons,
                spread_mm: 3.0,
            };
            let s = settings(40, vec![Hold::Box { lo, hi }], vec![push]);
            let src = format!("box({}, {}, {})", size[0], size[1], size[2]);
            let (r, _) = check(&src, &s, None);
            seen.push([r.max_move_mm, r.max_stress_mpa]);
        }
    }
    for s in &seen {
        assert!(off(s[0], seen[0][0]) < 1e-6 && off(s[1], seen[0][1]) < 1e-6);
    }
}

#[test]
fn a_column_carries_its_own_weight() {
    let s = settings(40, vec![Hold::Floor], vec![Load::Weight { g: 1.0 }]);
    let (r, f) = check("box(10, 10, 100)", &s, None);
    // Newtons per mm3: grams per cm3 are millionths of a kilogram per mm3.
    let heaviness = s.material.density_g_cm3 * 1e-6 * 9.80665;
    assert!(off(r.load_n[2], -heaviness * 10.0 * 10.0 * 100.0) < 1e-9);
    // The floor carries density times g times height on every mm2.
    let base = r.held_n[2] / 100.0;
    println!("base {:+.5}%", (base / (heaviness * 100.0) - 1.0) * 100.0);
    assert!(off(base, heaviness * 100.0) < 0.03);
    // Higher up, each cell carries what is above its middle.
    for k in [8, 20, 32] {
        let above = 100.0 - (k as f64 + 0.5) * r.cell_mm;
        let got = whole(&f, 1, 2, k)[3];
        println!(
            "{above} mm from the top: stress {:+.3}%",
            (got / (heaviness * above) - 1.0) * 100.0
        );
        assert!(off(got, heaviness * above) < 0.03, "{got}");
    }
    // The top sinks by the weight above each level, summed up from the cells
    // that are held: density times g times height squared over twice the
    // stiffness.
    let free = 100.0f64;
    let sink = heaviness * free * free / (2.0 * s.material.stiffness_mpa);
    println!("top {:+.3}%", (r.max_move_mm / sink - 1.0) * 100.0);
    assert!(off(r.max_move_mm, sink) < 0.02, "{}", r.max_move_mm);
    assert!(r.max_stress_mpa < heaviness * 100.0);
}

#[test]
fn wind_pushes_a_plate_over() {
    // A plate 4 mm thick, 40 wide and 60 high, standing face on to a wind
    // along +x. The flow is made by hand: full pressure in the cells right
    // in front of the plate, none anywhere else.
    let dims = [10, 26, 36];
    let origin = [-9.0, -25.0, -5.0];
    let mut data = Vec::new();
    for k in 0..dims[2] {
        for j in 0..dims[1] {
            for i in 0..dims[0] {
                let p = [i, j, k].map(|v| v as f32 * 2.0);
                let (x, y, z) = (origin[0] + p[0], origin[1] + p[1], origin[2] + p[2]);
                let front = x < -2.0 && y.abs() < 20.0 && z > 0.0 && z < 60.0;
                data.push([0.0, 0.0, 0.0, if front { 1.0 } else { 0.0 }]);
            }
        }
    }
    let flow = Flow {
        origin,
        cell: 2.0,
        dims,
        data,
    };
    let wind = Wind {
        field: &flow,
        pascals: 100.0,
    };
    let s = settings(30, vec![Hold::Floor], vec![]);
    let (r, f) = check("box(4, 40, 60)", &s, Some(wind));
    // Pascals times square metres.
    let force = 100.0 * 0.04 * 0.06;
    assert!(off(r.load_n[0], force) < 0.02, "{:?}", r.load_n);
    assert!(r.load_n[1].abs() < 1e-9 && r.load_n[2].abs() < 1e-9);
    // It leans downwind, most at the top.
    assert!(r.max_move_at[2] == 60.0);
    for j in 0..f.dims[1] / 2 {
        assert!(whole(&f, 0, j, 29)[0] > 0.9 * r.max_move_mm);
    }
    // A strip held at one end under an even load moves q L4 / 8 E I at the
    // other; a plate this wide is a little stiffer, by up to 1 - poisson2.
    let (stiffness, poisson) = (s.material.stiffness_mpa, s.material.poisson);
    let free = 60f64;
    let strip = 100e-6 * free.powi(4) / (8.0 * stiffness * 4f64.powi(3) / 12.0);
    println!(
        "top moves {} mm, a strip {strip}, a wide plate {}",
        r.max_move_mm,
        strip * (1.0 - poisson * poisson)
    );
    assert!(r.max_move_mm < 1.03 * strip);
    assert!(r.max_move_mm > 0.97 * strip * (1.0 - poisson * poisson));

    // A flow that is somewhere else altogether is an error, not a calm day.
    let elsewhere = Flow {
        origin: [500.0, 0.0, 0.0],
        ..flow.clone()
    };
    let wind = Wind {
        field: &elsewhere,
        pascals: 100.0,
    };
    let e = try_check("box(4, 40, 60)", &s, Some(wind)).err().unwrap();
    assert!(e.contains("does not reach the part"), "{e}");
}

#[test]
fn a_symmetric_part_moves_symmetrically() {
    // A strip held in the middle, sagging under its weight and a push on
    // each end.
    let push = |x: f32| Load::Force {
        at: [x, 0.0, 2.0],
        newtons: [0.0, 0.0, -1.0],
        spread_mm: 2.5,
    };
    let middle = Hold::Box {
        lo: [-4.0, -6.0, -1.0],
        hi: [4.0, 6.0, 5.0],
    };
    let loads = vec![Load::Weight { g: 1.0 }, push(-40.0), push(40.0)];
    let s = settings(40, vec![middle], loads);
    let (r, f) = check("box(80, 10, 4)", &s, None);
    let [nx, ny, nz] = f.dims;
    let mut worst = 0f64;
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let here = cell(&f, i, j, k);
                let across = cell(&f, nx - 1 - i, j, k);
                let beside = cell(&f, i, ny - 1 - j, k);
                for (other, flip) in [(across, 0), (beside, 1)] {
                    for v in 0..3 {
                        let sign = if v == flip { -1.0 } else { 1.0 };
                        worst = worst.max((here[v] - sign * other[v]).abs() / r.max_move_mm);
                    }
                    worst = worst.max((here[3] - other[3]).abs() / r.max_stress_mpa);
                }
            }
        }
    }
    println!("mirror images differ by {worst:e}");
    assert!(worst < 1e-6);
    assert!(r.load_n[0].abs() < 1e-12 && r.load_n[1].abs() < 1e-12);
    assert!(whole(&f, 0, 2, 1)[2] < 0.0 && whole(&f, 0, 2, 1)[0] < 0.0);
}

#[test]
fn says_in_plain_words_what_is_wrong() {
    let weight = || vec![Load::Weight { g: 1.0 }];
    let error = |src: &str, s: Settings| try_check(src, &s, None).err().unwrap();

    let e = error(BAR, settings(40, vec![], weight()));
    assert!(e.contains("Nothing holds the part"), "{e}");

    let empty = run(
        &Mesh::default(),
        &settings(40, vec![Hold::Floor], weight()),
        None,
        &AtomicBool::new(false),
        &|_| {},
    );
    assert_eq!(empty.err().unwrap(), "There is no solid to check.");

    // 2 mm thick, in cells of 5 mm.
    let e = error(
        "box(100, 100, 2)",
        settings(20, vec![Hold::Floor], weight()),
    );
    assert!(
        e.contains("thinner than one cell") && e.contains("at least 50 cells"),
        "{e}"
    );

    let far = Hold::Box {
        lo: [200.0, 0.0, 0.0],
        hi: [210.0, 10.0, 10.0],
    };
    let e = error(BAR, settings(40, vec![Hold::Floor, far], weight()));
    assert!(e.contains("Hold 2 touches no part"), "{e}");

    let e = error(BAR, settings(40, vec![Hold::Floor], vec![]));
    assert!(e.contains("Nothing pushes on the part"), "{e}");

    // Held along one edge only, the bar could swing about it.
    let edge = Hold::Box {
        lo: [-50.0, -5.0, 0.0],
        hi: [-50.0, 5.0, 0.0],
    };
    let e = error(BAR, settings(40, vec![edge], weight()));
    assert!(e.contains("along one line"), "{e}");

    let mut s = settings(40, vec![Hold::Floor], weight());
    s.material.poisson = 0.5;
    assert!(error(BAR, s).contains("Poisson"));

    assert!(material("unobtainium").is_none());
    // Every material the app knows can be checked, but for wood, laminates
    // and rubber.
    for m in tessel::engineering::MATERIALS {
        if m.unfit.is_some() {
            assert!(material(m.name).is_none());
            continue;
        }
        let got = material(m.name).unwrap();
        assert_eq!(got.stiffness_mpa, m.e_gpa * 1000.0);
        assert_eq!(got.strength_mpa, m.yield_mpa);
        assert!((0.25..0.47).contains(&got.poisson), "{}", m.name);
        // Only what a filament printer lays down is weaker across its layers.
        assert_eq!(
            got.across_layers < 1.0,
            m.made.contains("FDM"),
            "{}",
            m.name
        );
    }
    assert_eq!(material("steel").unwrap().poisson, 0.29);
    assert_eq!(material("stainless").unwrap().poisson, 0.29);
    assert_eq!(material("6061").unwrap().poisson, 0.33);
    assert_eq!(material("PLA").unwrap().across_layers, 0.6);
}

#[test]
fn a_loose_piece_is_left_out_and_said_so() {
    // Two cubes that touch along one edge only: the upper one would swing.
    let s = settings(20, vec![Hold::Floor], vec![Load::Weight { g: 1.0 }]);
    let (r, f) = check(
        "box(10, 10, 10) + box(10, 10, 10).move(10, 0, 10)",
        &s,
        None,
    );
    assert!(r.notes.iter().any(|n| n.contains("50.0% of the part")));
    // Only the lower cube's weight is carried, and the upper one is blank.
    let heaviness = s.material.density_g_cm3 * 1e-6 * 9.80665;
    assert!(off(r.load_n[2], -heaviness * 1000.0) < 1e-9);
    assert_eq!(whole(&f, 15, 5, 15), [0.0; 4]);
    assert!(whole(&f, 5, 5, 5)[3] > 0.0);

    // A second cube off to one side, held by one corner only, would spin.
    let corner = Hold::Box {
        lo: [35.0, 5.0, 15.0],
        hi: [35.0, 5.0, 15.0],
    };
    let s = settings(20, vec![Hold::Floor, corner], vec![Load::Weight { g: 1.0 }]);
    let (r, _) = check("box(10, 10, 10) + box(10, 10, 10).move(30, 0, 5)", &s, None);
    assert!(r.notes.iter().any(|n| n.contains("50.0% of the part")));
    assert!(off(r.load_n[2], -heaviness * 1000.0) < 1e-9);
}

#[test]
fn stops_when_asked() {
    let s = settings(80, vec![left_end()], vec![Load::Weight { g: 1.0 }]);
    let m = mesh(BAR);
    // Asked before it starts, and asked once it is under way.
    let cancel = AtomicBool::new(true);
    let r = run(&m, &s, None, &cancel, &|_| {});
    assert_eq!(r.err().unwrap(), "The stress check was stopped.");
    let cancel = AtomicBool::new(false);
    let calls = Mutex::new(Vec::new());
    let r = run(&m, &s, None, &cancel, &|done| {
        let mut calls = calls.lock().unwrap();
        calls.push(done);
        cancel.store(calls.len() == 5, Ordering::Relaxed);
    });
    assert_eq!(r.err().unwrap(), "The stress check was stopped.");
    let calls = calls.into_inner().unwrap();
    assert_eq!(calls.len(), 5);
    assert!(calls.iter().all(|c| (0.0..1.0).contains(c)));
    assert!(calls.windows(2).all(|c| c[0] <= c[1]));
}

#[test]
fn a_hole_raises_the_stress_threefold() {
    // A plate 100 x 40 x 4 mm with a hole 8 mm across, pulled along its
    // length. Beside the hole the stress is 3 times the stress far from it in
    // a wide plate, and 3.14 times in one five holes wide (Howland's figures,
    // by Heywood's rule: 2 + (1 - d/w)^3 on what is left of the width).
    let narrow: f64 = 8.0 / 40.0;
    let textbook = (2.0 + (1.0 - narrow).powi(3)) / (1.0 - narrow);
    let hold = Hold::Box {
        lo: [-51.0, -21.0, -1.0],
        hi: [-49.9, 21.0, 5.0],
    };
    // From far enough off that its reach takes in the end and no side.
    let pull = Load::Force {
        at: [150.0, 0.0, 2.0],
        newtons: [400.0, 0.0, 0.0],
        spread_mm: 102.1,
    };
    let far = 400.0 / (40.0 * 4.0);
    let mut before = 0.0;
    // 8 and 24 cells across the hole. The stress is read on the hole's true
    // edge, from a straight-line fit through the cells about it: 2.66 and
    // 3.15 times.
    for (cells, allowed) in [(100, 0.18), (300, 0.03)] {
        let s = settings(cells, vec![hold.clone()], vec![pull.clone()]);
        let (r, _) = check("box(100, 40, 4) - cylinder(4, 10).move(0, 0, -3)", &s, None);
        let raised = r.max_stress_mpa / far;
        println!(
            "{cells} cells: {raised:.3} times, {:+.1}%",
            (raised / textbook - 1.0) * 100.0
        );
        assert!(off(raised, textbook) < allowed, "{raised}");
        assert!(raised > before);
        before = raised;
        // It is at the side of the hole, not at its front or back.
        let at = r.max_stress_at;
        assert!(
            at[0].abs() < 1.5 && (at[1].abs() - 4.0).abs() < 1.0,
            "{at:?}"
        );
        // The plate is PLA, which gives at 30 MPa across its layers.
        assert!(off(r.safety, 30.0 / r.max_stress_mpa) < 1e-9);
    }
}

/// How far the end of a bar 100 mm long goes down for 10 N, by bending and by
/// shear.
fn droop(s: &Settings, inertia: f64, sheared: f64) -> f64 {
    let stiffness = s.material.stiffness_mpa;
    let shear = stiffness / (2.0 * (1.0 + s.material.poisson));
    10.0 * 100f64.powi(3) / (3.0 * stiffness * inertia) + 10.0 * 100.0 / (shear * sheared)
}

#[test]
fn curved_and_slanted_bars_bend_as_the_textbook_says() {
    let pi = std::f64::consts::PI;
    // A round bar 10 mm across and a tube 20 mm across with walls of 2 mm,
    // both lying along x; and the square bar turned 20 degrees about its own
    // line, so that every side is slanted.
    let ring = |out: f64, inn: f64| pi / 64.0 * (out.powi(4) - inn.powi(4));
    // From far off, so that its reach takes in the end and next to nothing of
    // the sides.
    let push = |far: f32| Load::Force {
        at: [150.0, 0.0, 0.0],
        newtons: [0.0, 0.0, -10.0],
        spread_mm: 100.02 + far * far / 200.0,
    };
    let hold = Hold::Box {
        lo: [-51.0, -20.0, -20.0],
        hi: [-49.9, 20.0, 20.0],
    };
    let cases = [
        (
            "cylinder(5, 100).rotate(0, 90, 0).move(-50, 0, 0)",
            ring(10.0, 0.0),
            0.9 * pi * 25.0,
            5.0,
            [(40, 0.02, 0.03), (80, 0.02, 0.02)],
        ),
        (
            "(cylinder(10, 100) - cylinder(8, 110).move(0, 0, -5)).rotate(0, 90, 0).move(-50, 0, 0)",
            ring(20.0, 16.0),
            0.53 * pi * 36.0,
            10.0,
            [(50, 0.03, 0.04), (100, 0.02, 0.03)],
        ),
        (
            "box(100, 10, 10).move(0, 0, -5).rotate(20, 0, 0)",
            10f64.powi(4) / 12.0,
            100.0 * 5.0 / 6.0,
            5.0 * (20f64.to_radians().cos() + 20f64.to_radians().sin()),
            // The textbook's stress is right at the bar's edge, and with 4
            // cells through it the nearest place read is a little inside.
            [(40, 0.02, 0.08), (80, 0.02, 0.01)],
        ),
    ];
    for (src, inertia, sheared, far, tries) in cases {
        for (cells, move_off, stress_off) in tries {
            let s = settings(
                cells,
                vec![hold.clone()],
                vec![push(if far < 10.0 { 7.1 } else { 10.0 })],
            );
            let (r, f) = check(src, &s, None);
            let textbook = droop(&s, inertia, sheared);
            // The most stressed place halfway along.
            let half = (0..f.dims[2] * f.dims[1])
                .map(|i| cell(&f, f.dims[0] / 2, i % f.dims[1], i / f.dims[1])[3])
                .fold(0.0, f64::max);
            // It is read on the side of that cell that is nearer the hold.
            let stress = 10.0 * 50.0 * far / inertia;
            println!(
                "CURVED {cells}: moves {:+.2}%, stress {:+.2}%, {} steps {:.1} s",
                (r.max_move_mm / textbook - 1.0) * 100.0,
                (half / stress - 1.0) * 100.0,
                r.steps,
                r.seconds
            );
            assert!(off(r.max_move_mm, textbook) < move_off);
            assert!(off(half, stress) < stress_off);
        }
    }
}

/// One at a time, like `check`.
fn alone() -> std::sync::MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Print how far off something is, and make sure it is near enough.
fn near(what: &str, got: f64, textbook: f64, allowed: f64) {
    println!(
        "NEAR {what}: {got:.5} against {textbook:.5}, {:+.2}%, allowed {:.1}%",
        (got / textbook - 1.0) * 100.0,
        allowed * 100.0
    );
    assert!(off(got, textbook) < allowed, "{what}: {got} not {textbook}");
}

fn steel(cells: u32, holds: Vec<Hold>, loads: Vec<Load>) -> Settings {
    Settings {
        cells,
        material: material("4140").unwrap(),
        holds,
        loads,
    }
}

static NO: AtomicBool = AtomicBool::new(false);

fn spin(rpm: f64) -> Load {
    Load::Spin {
        axis: [0.0, 0.0, 1.0],
        centre: [0.0; 3],
        rpm,
    }
}

/// Density in tonnes per mm3 times the speed in rad/s squared.
fn whirl(s: &Settings, rpm: f64) -> f64 {
    s.material.density_g_cm3 * 1e-9 * (rpm * std::f64::consts::PI / 30.0).powi(2)
}

#[test]
fn a_spinning_disc_pulls_on_itself_as_the_textbook_says() {
    let _one = alone();
    // Discs 100 mm across and 4 thick at 20 000 rpm, held by nothing.
    let s = steel(75, vec![], vec![spin(20_000.0)]);
    let nu = s.material.poisson;
    let w = whirl(&s, 20_000.0);
    let (r, f) = try_check("cylinder(50, 4)", &s, None).unwrap();
    assert!(r.settled, "{:?}", r.notes);
    // Most in the middle, the same every way round.
    let middle = (3.0 + nu) / 8.0 * w * 2500.0;
    let got = cell(&f, f.dims[0] / 2, f.dims[1] / 2, f.dims[2] / 2)[3];
    near("disc, middle", got, middle, 0.02);
    near("disc, highest", r.max_stress_mpa, middle, 0.03);
    // The rim moves out by (1 - nu) rho w2 R3 / 4 E.
    let rim = (1.0 - nu) * w * 125_000.0 / (4.0 * s.material.stiffness_mpa);
    near("disc, rim", r.max_move_mm, rim, 0.02);
    // With a hole 20 mm across, twice as much and a little more, at its edge.
    let (r, _) = try_check(
        "cylinder(50, 4) - cylinder(10, 10).move(0, 0, -3)",
        &s,
        None,
    )
    .unwrap();
    let edge = (3.0 + nu) / 4.0 * w * (2500.0 + (1.0 - nu) / (3.0 + nu) * 100.0);
    near("disc with a hole, its edge", r.max_stress_mpa, edge, 0.08);
}

#[test]
fn a_disc_bursts_when_its_section_does() {
    let _one = alone();
    let s = steel(75, vec![], vec![spin(20_000.0)]);
    let w = whirl(&s, 20_000.0);
    let part = mesh("cylinder(50, 4)");
    let b = burst(&part, &s, &Options::default(), 850.0, &NO, &|_| {}).unwrap();
    // Half the disc's pull on the other half, over the section between.
    let mean = w * 2500.0 / 3.0;
    near("disc, mean stress round", b.mean_hoop_mpa, mean, 0.01);
    near(
        "disc, burst rpm",
        b.burst_rpm,
        20_000.0 * (0.85 * 850.0 / mean).sqrt(),
        0.01,
    );
    assert!(b.yield_rpm > 0.0 && (b.margin * b.rpm / b.burst_rpm - 1.0).abs() < 1e-9);
    // A thin ring: density times the square of its speed.
    let s = steel(100, vec![], vec![spin(10_000.0)]);
    let ring = mesh("cylinder(50, 4) - cylinder(47, 10).move(0, 0, -3)");
    let b = burst(&ring, &s, &Options::default(), 850.0, &NO, &|_| {}).unwrap();
    let w = whirl(&s, 10_000.0);
    let mean = w * (50f64.powi(3) - 47f64.powi(3)) / 9.0;
    near("ring, mean stress round", b.mean_hoop_mpa, mean, 0.02);
    near(
        "ring, as a thin one",
        b.mean_hoop_mpa,
        w * 48.5 * 48.5,
        0.02,
    );
    let still = steel(40, vec![], vec![Load::Weight { g: 1.0 }]);
    assert!(burst(&ring, &still, &Options::default(), 850.0, &NO, &|_| {}).is_err());
}

#[test]
fn pressure_in_a_thick_tube_is_as_lame_says() {
    let _one = alone();
    // Bore 200 mm, outside 400 mm, 10 MPa inside; nothing holds it. It is this
    // large so that the bore has 160 flat sides: a small one has 52, and once
    // the cells are finer than those the check finds the stress at the
    // corners between them, truly 2 to 5% above that of a round bore.
    let load = Load::Pressure {
        lo: [-100.1, -100.1, 0.1],
        hi: [100.1, 100.1, 99.9],
        pascals: 1e7,
    };
    let s = steel(64, vec![], vec![load]);
    let (r, _) = try_check(
        "cylinder(200, 100) - cylinder(100, 200).move(0, 0, -50)",
        &s,
        None,
    )
    .unwrap();
    // Round the bore 5/3 of the pressure, and the pressure itself inwards.
    let round: f64 = 10.0 * 500.0 / 300.0;
    let worked = (round * round + 100.0 + round * 10.0).sqrt();
    near("tube, bore", r.max_stress_mpa, worked, 0.02);
    assert!(r.load_n.iter().all(|v| v.abs() < 100.0), "{:?}", r.load_n);
}

#[test]
fn a_torque_twists_a_bar_as_the_textbook_says() {
    let _one = alone();
    let twist = Load::Torque {
        at: [150.0, 0.0, 5.0],
        newton_metres: [1.0, 0.0, 0.0],
        spread_mm: 100.3,
    };
    let s = steel(80, vec![left_end()], vec![twist]);
    let (r, _) = try_check(BAR, &s, None).unwrap();
    let shear = s.material.stiffness_mpa / (2.0 * (1.0 + s.material.poisson));
    let corner = 1000.0 * 100.0 / (shear * 0.1406 * 1e4) * 50f64.sqrt();
    near("bar, twisted", r.max_move_mm, corner, 0.03);
    assert!(r.load_n.iter().all(|v| v.abs() < 1e-6), "{:?}", r.load_n);
}

#[test]
fn speeding_up_is_weight_the_other_way() {
    let _one = alone();
    let up = Load::Accelerate {
        m_s2: [0.0, 0.0, 9.80665],
    };
    let a = try_check(BAR, &steel(40, vec![left_end()], vec![up]), None)
        .unwrap()
        .0;
    let g = steel(40, vec![left_end()], vec![Load::Weight { g: 1.0 }]);
    let b = try_check(BAR, &g, None).unwrap().0;
    assert!(off(a.max_move_mm, b.max_move_mm) < 1e-9 && off(a.load_n[2], b.load_n[2]) < 1e-9);
    // A thrown bar: pushed at one end, and speeding up just as much as that
    // push makes it. Halfway along the pull is half of what it is there.
    let s = steel(40, vec![], vec![]);
    let kilos = s.material.density_g_cm3 * 1e-6 * 1e4;
    let loads = vec![
        Load::Force {
            at: [150.0, 0.0, 5.0],
            newtons: [1000.0, 0.0, 0.0],
            spread_mm: 100.3,
        },
        Load::Accelerate {
            m_s2: [1000.0 / kilos, 0.0, 0.0],
        },
    ];
    let (r, f) = try_check(BAR, &Settings { loads, ..s }, None).unwrap();
    assert!(
        r.settled && r.load_n[0].abs() < 0.1,
        "{:?} {:?}",
        r.load_n,
        r.notes
    );
    near("thrown bar, halfway", whole(&f, 20, 2, 2)[3], 5.125, 0.01);
}

/// The same temperature all over, or one that changes along z.
fn warm(low: f64, high: f64, tall: f64) -> heat::Field {
    heat::Field::of([-60.0; 3], [60.0; 3], 60, move |p| {
        low + (high - low) * p[2] / tall
    })
}

/// Expands by 12 millionths a degree and is as strong hot as cold.
fn even() -> Hot {
    Hot {
        rest_c: 20.0,
        table: vec![Warm {
            celsius: 20.0,
            stiffness: 1.0,
            strength: 1.0,
            expansion: 12e-6,
        }],
        limit_c: 500.0,
    }
}

#[test]
fn a_bar_held_at_both_ends_pushes_when_it_warms() {
    let _one = alone();
    let field = warm(120.0, 120.0, 10.0);
    let options = Options {
        wind: None,
        heat: Some(Heat {
            field: &field,
            hot: even(),
        }),
    };
    // Stiffness times expansion times degrees. The held ends cannot thicken
    // either, which pushes a stocky bar a little harder: less so the more
    // slender it is.
    let push = steel(4, vec![], vec![]).material.stiffness_mpa * 12e-6 * 100.0;
    let mut before = 1.0;
    for (wide, allowed) in [(10.0, 0.035), (5.0, 0.018), (2.5, 0.01)] {
        let ends = [-1.0, 1.0].map(|side| Hold::Box {
            lo: [side * 50.0 - 0.1, -9.0, -1.0],
            hi: [side * 50.0 + 0.1, 9.0, 11.0],
        });
        let s = steel((400.0 / wide) as u32, ends.to_vec(), vec![]);
        let bar = mesh(&format!("box(100, {wide}, {wide})"));
        let (r, f) = run_with(&bar, &s, &options, &NO, &|_| {}).unwrap();
        assert!(r.settled);
        let got = cell(&f, f.dims[0] / 2, 1, 1)[3];
        near("held bar, warmed", got, push, allowed);
        assert!(off(got, push) < 0.6 * before);
        before = off(got, push);
    }

    // Free, it only grows.
    let s = steel(40, vec![], vec![]);
    let (r, _) = run_with(&mesh(BAR), &s, &options, &NO, &|_| {}).unwrap();
    assert!(r.max_stress_mpa < 1e-3 * push, "{}", r.max_stress_mpa);
    near(
        "free bar, grown",
        r.max_move_mm,
        12e-4 * (2500f64 + 50.0).sqrt(),
        0.01,
    );

    // Warmer on top than below, it bows without any stress: by the change
    // for each mm times half its length squared over 2. A round bar as well.
    for (src, tall, low) in [
        (BAR, 10.0, 0.0),
        (
            "cylinder(5, 100).rotate(0, 90, 0).move(-50, 0, 5)",
            10.0,
            0.0,
        ),
    ] {
        let field = warm(20.0 + low, 120.0, tall);
        let options = Options {
            wind: None,
            heat: Some(Heat {
                field: &field,
                hot: even(),
            }),
        };
        let s = steel(40, vec![], vec![]);
        let (r, f) = run_with(&mesh(src), &s, &options, &NO, &|_| {}).unwrap();
        println!("NEAR bowed bar: {} MPa left of {push}", r.max_stress_mpa);
        // Cells that the surface cuts leave a little: a hundredth.
        assert!(r.max_stress_mpa < 0.01 * push, "{}", r.max_stress_mpa);
        let [nx, ny, nz] = f.dims;
        let sag = cell(&f, nx / 2, ny / 2, nz / 2)[2] - cell(&f, 0, ny / 2, nz / 2)[2];
        let at = |i: usize| f.origin[0] as f64 + i as f64 * f.cell as f64;
        let x2 = at(0).powi(2) - at(nx / 2).powi(2);
        near("bowed bar", sag, 12e-6 * 10.0 * x2 / 2.0, 0.02);
    }
}

#[test]
fn heat_softens_and_weakens() {
    let _one = alone();
    // Inconel at 700 C keeps 0.795 of its stiffness and 0.829 of its
    // strength.
    let field = warm(700.0, 700.0, 10.0);
    let pull = Load::Force {
        at: [150.0, 0.0, 5.0],
        newtons: [1000.0, 0.0, 0.0],
        spread_mm: 100.3,
    };
    let s = Settings {
        material: material("inconel 718").unwrap(),
        ..steel(40, vec![left_end()], vec![pull])
    };
    let at = |hot: Hot| {
        let options = Options {
            wind: None,
            heat: Some(Heat { field: &field, hot }),
        };
        run_with(&mesh(BAR), &s, &options, &NO, &|_| {}).unwrap()
    };
    let cold = run(&mesh(BAR), &s, None, &NO, &|_| {}).unwrap().0;
    // At rest at 700 C, so that only the softening shows.
    let warm = at(hot("inconel 718", 700.0).unwrap()).0;
    near("soft bar", warm.max_move_mm, cold.max_move_mm / 0.795, 1e-6);
    near("weak bar", warm.safety, cold.safety * 0.829, 1e-6);
    assert!(warm.withheld.is_empty());
    // Aluminium has no figures that far up, and it is said.
    let odd = at(hot("6061", 20.0).unwrap()).0;
    assert!(odd.withheld[0].contains("no figures"), "{:?}", odd.withheld);
    // Nothing is made up for a material without them.
    assert!(hot("PLA", 20.0).unwrap_err().contains("no figure"));
}

/// The first bend of a bar 100 x 10 x 10 mm held at one end, Hz.
fn ring_of(s: &Settings, root: f64, length: f64, inertia: f64, area: f64) -> f64 {
    let mass = s.material.density_g_cm3 * 1e-9 * area;
    root * root / (2.0 * std::f64::consts::PI)
        * (s.material.stiffness_mpa * inertia / (mass * length.powi(4))).sqrt()
}

#[test]
fn a_bar_rings_as_the_textbook_says() {
    let _one = alone();
    // 200 x 10 x 5 mm, held at one end: bends flat, edgeways, and each again.
    let s = steel(
        80,
        vec![Hold::Box {
            lo: [-101.0, -6.0, -1.0],
            hi: [-99.9, 6.0, 6.0],
        }],
        vec![],
    );
    let (m, shapes) = vibrate(
        &mesh("box(200, 10, 5)"),
        &s,
        &Options::default(),
        4,
        &NO,
        &|_| {},
    )
    .unwrap();
    println!("{:?} {:?} {:.1} s", m.hz, m.notes, m.seconds);
    assert_eq!(shapes.len(), 4);
    let flat = 10.0 * 125.0 / 12.0;
    let edge = 5.0 * 1000.0 / 12.0;
    near(
        "bar, 1st flat",
        m.hz[0],
        ring_of(&s, 1.87510, 200.0, flat, 50.0),
        0.02,
    );
    near(
        "bar, 1st edgeways",
        m.hz[1],
        ring_of(&s, 1.87510, 200.0, edge, 50.0),
        0.02,
    );
    near(
        "bar, 2nd flat",
        m.hz[2],
        ring_of(&s, 4.69409, 200.0, flat, 50.0),
        0.02,
    );
    near(
        "bar, 2nd edgeways",
        m.hz[3],
        ring_of(&s, 4.69409, 200.0, edge, 50.0),
        0.02,
    );
    // Hanging free, in the middle and at both ends at once.
    let s = steel(80, vec![], vec![]);
    let (m, _) = vibrate(
        &mesh("box(200, 10, 5)"),
        &s,
        &Options::default(),
        1,
        &NO,
        &|_| {},
    )
    .unwrap();
    near(
        "free bar",
        m.hz[0],
        ring_of(&s, 4.73004, 200.0, flat, 50.0),
        0.02,
    );
    // A round one: both ways alike, and both are found.
    let (m, _) = vibrate(
        &mesh("cylinder(5, 200)"),
        &s,
        &Options::default(),
        2,
        &NO,
        &|_| {},
    )
    .unwrap();
    let round = std::f64::consts::PI / 64.0 * 1e4;
    let area = std::f64::consts::PI * 25.0;
    near(
        "round bar",
        m.hz[0],
        ring_of(&s, 4.73004, 200.0, round, area),
        0.02,
    );
    near("round bar, the other way", m.hz[1], m.hz[0], 0.002);
}

/// A square plate 100 mm wide, 2 thick, in Hz for a figure of its table.
fn plate_hz(s: &Settings, figure: f64) -> f64 {
    let nu = s.material.poisson;
    let stiff = s.material.stiffness_mpa * 8.0 / (12.0 * (1.0 - nu * nu));
    let mass = s.material.density_g_cm3 * 1e-9 * 2.0;
    figure / (2.0 * std::f64::consts::PI * 1e4) * (stiff / mass).sqrt()
}

#[test]
fn a_plate_rings_as_the_tables_say() {
    let _one = alone();
    // Clamped all round by gripping a rim 6 mm wide: 35.99, 73.39 twice and
    // 108.2 (Leissa), which do not depend on Poisson's ratio.
    let rim = |lo: [f32; 2], hi: [f32; 2]| Hold::Box {
        lo: [lo[0], lo[1], -1.0],
        hi: [hi[0], hi[1], 3.0],
    };
    let holds = vec![
        rim([-57.0, -57.0], [-50.0, 57.0]),
        rim([50.0, -57.0], [57.0, 57.0]),
        rim([-57.0, -57.0], [57.0, -50.0]),
        rim([-57.0, 50.0], [57.0, 57.0]),
    ];
    // A single cell through the thickness.
    let s = steel(56, holds, vec![]);
    let (m, _) = vibrate(
        &mesh("box(112, 112, 2)"),
        &s,
        &Options::default(),
        4,
        &NO,
        &|_| {},
    )
    .unwrap();
    println!("{:?} {:?} {:.1} s", m.hz, m.notes, m.seconds);
    for (got, figure) in m.hz.iter().zip([35.99, 73.39, 73.39, 108.2]) {
        near("clamped plate", *got, plate_hz(&s, figure), 0.02);
    }
    // Free all round, for a Poisson's ratio of 0.3: 13.47, 19.60, 24.27.
    let mut s = steel(50, vec![], vec![]);
    s.material.poisson = 0.3;
    let (m, _) = vibrate(
        &mesh("box(100, 100, 2)"),
        &s,
        &Options::default(),
        3,
        &NO,
        &|_| {},
    )
    .unwrap();
    for (got, figure) in m.hz.iter().zip([13.47, 19.60, 24.27]) {
        near("free plate", *got, plate_hz(&s, figure), 0.02);
    }
}

#[test]
fn spinning_stiffens_a_blade_and_splits_a_shaft() {
    let _one = alone();
    // A blade 200 x 10 x 5 mm standing out from the axis at x = 0. Flapwise,
    // the frequency over that of 1 / sqrt(E I / m L4) goes from 3.516 at rest
    // to 6.4495 when it turns at 5 of those (Wright and others, 1982).
    let blade = mesh("box(200, 10, 5).move(100, 0, -2.5)");
    let hold = Hold::Box {
        lo: [-1.0, -6.0, -4.0],
        hi: [0.1, 6.0, 4.0],
    };
    let s = steel(80, vec![hold], vec![]);
    let flat = 10.0 * 125.0 / 12.0;
    let unit = ring_of(&s, 1.0, 200.0, flat, 50.0);
    let rotor = Rotor {
        axis: [0.0, 0.0, 1.0],
        centre: [0.0; 3],
        rpms: [0.0, 1.0, 3.0, 5.0].map(|v| v * unit * 60.0).to_vec(),
        orders: vec![1, 2],
        modes: 3,
    };
    let c = campbell(&blade, &s, &Options::default(), &rotor, &NO, &|_| {}).unwrap();
    println!(
        "{:?} {:?} {:?} {:.1} s",
        c.hz, c.crossings, c.notes, c.seconds
    );
    for (hz, figure) in c.hz.iter().zip([3.5160, 3.6817, 4.7973, 6.4495]) {
        near("blade, flapwise", hz[0], figure * unit, 0.02);
    }
    // Twice a turn meets it where 2 v is its figure at v. That goes as the
    // root of 3.516^2 + 1.193 v^2, so v is 2.099.
    let hit = c
        .crossings
        .iter()
        .find(|c| c.mode == 0 && c.order == 2)
        .unwrap();
    near("blade, crossing", hit.rpm / 60.0 / unit, 2.099, 0.01);
    assert!(off(hit.hz, 2.0 * hit.rpm / 60.0) < 1e-9);

    // The same at one speed by way of `vibrate`.
    let mut s = s;
    s.loads = vec![spin(3.0 * unit * 60.0)];
    let (m, _) = vibrate(&blade, &s, &Options::default(), 1, &NO, &|_| {}).unwrap();
    near("blade, by itself", m.hz[0], c.hz[2][0], 0.002);

    // A round shaft standing on its axis: seen from outside it shakes as
    // slowly as at rest, so the shaft itself feels that less and that more
    // the turns a second.
    let shaft = mesh("cylinder(5, 200)");
    let foot = Hold::Box {
        lo: [-6.0, -6.0, -1.0],
        hi: [6.0, 6.0, 0.1],
    };
    let s = steel(80, vec![foot], vec![]);
    let rotor = Rotor {
        axis: [0.0, 0.0, 1.0],
        centre: [0.0; 3],
        rpms: vec![0.0, 6000.0, 12_000.0],
        orders: vec![],
        modes: 2,
    };
    let c = campbell(&shaft, &s, &Options::default(), &rotor, &NO, &|_| {}).unwrap();
    println!("{:?} {:?} {:?}", c.hz, c.notes, c.withheld);
    let rest = c.hz[0][0];
    for (hz, turns) in c.hz.iter().zip([0.0f64, 100.0, 200.0]) {
        near("shaft, slower", hz[0], (rest - turns).abs(), 0.01);
        near("shaft, faster", hz[1], rest + turns, 0.01);
    }
}

#[test]
fn a_column_buckles_when_euler_says() {
    let _one = alone();
    // 100 x 5 x 5 mm standing on the floor, pressed on top: pi2 E I / 4 L2.
    let press = |n: f32| Load::Force {
        at: [0.0, 0.0, 200.0],
        newtons: [0.0, 0.0, -n],
        spread_mm: 100.1,
    };
    let foot = Hold::Box {
        lo: [-6.0, -6.0, -1.0],
        hi: [6.0, 6.0, 0.1],
    };
    let s = steel(80, vec![foot.clone()], vec![press(100.0)]);
    let pi = std::f64::consts::PI;
    let euler = |inertia: f64| pi * pi * s.material.stiffness_mpa * inertia / (4.0 * 1e4);
    let (b, shape) = buckling(
        &mesh("box(5, 5, 100)"),
        &s,
        &Options::default(),
        &NO,
        &|_| {},
    )
    .unwrap();
    println!("{:?} {:.1} s", b.notes, b.seconds);
    near("column", b.factor * 100.0, euler(5f64.powi(4) / 12.0), 0.02);
    assert!(shape.data.iter().all(|d| d.iter().all(|v| v.abs() < 1.01)));
    let (b, _) = buckling(
        &mesh("cylinder(2.5, 100)"),
        &s,
        &Options::default(),
        &NO,
        &|_| {},
    )
    .unwrap();
    near(
        "round column",
        b.factor * 100.0,
        euler(pi / 64.0 * 625.0),
        0.02,
    );
    // Pulled, it never does.
    let s = steel(80, vec![foot], vec![press(-100.0)]);
    let (b, _) = buckling(
        &mesh("box(5, 5, 100)"),
        &s,
        &Options::default(),
        &NO,
        &|_| {},
    )
    .unwrap();
    println!("pulled {}", b.factor);
    assert!(b.factor > 100.0);
}

#[test]
fn repeated_loads_wear_a_bar_out() {
    let _one = alone();
    let e = Endurance {
        mpa: 100.0,
        cycles: 1e7,
        ultimate_mpa: 500.0,
    };
    // By hand: on the line from 450 MPa at 1e3 to 100 at 1e7, halfway in the
    // logarithms at the root of the two.
    let half = (450.0f64 * 100.0).sqrt();
    near("halfway", lasts(&e, half, 0.0).unwrap(), 1e5, 1e-9);
    // A mean of 250 halves what is left (Goodman); one that presses does not
    // help.
    near(
        "with a mean",
        lasts(&e, half / 2.0, 250.0).unwrap(),
        1e5,
        1e-9,
    );
    near("pressed", lasts(&e, half, -250.0).unwrap(), 1e5, 1e-9);
    assert!(lasts(&e, 99.0, 0.0).is_none() && lasts(&e, 60.0, 250.0).is_some());

    // A bar pulled with 15 kN again and again: 150 MPa, so 75 about 75.
    let pull = |n: f32| Load::Force {
        at: [150.0, 0.0, 5.0],
        newtons: [n, 0.0, 0.0],
        spread_mm: 100.3,
    };
    let s = steel(40, vec![left_end()], vec![pull(20_000.0)]);
    let bar = mesh(BAR);
    let none = Options::default();
    let (l, f) = fatigue(&bar, &s, &[], &none, &e, &NO, &|_| {}).unwrap();
    let middle = cell(&f, 20, 1, 1)[3];
    near(
        "pulled bar, as bad as",
        middle,
        100.0 / (1.0 - 100.0 / 500.0),
        0.005,
    );
    assert!(l.cycles.is_some() && l.mean_mpa > 90.0 && l.safety < 1.0);
    // To and fro there is no mean.
    let (l, f) = fatigue(&bar, &s, &[pull(-20_000.0)], &none, &e, &NO, &|_| {}).unwrap();
    near("to and fro", cell(&f, 20, 1, 1)[3], 200.0, 0.005);
    assert!(l.mean_mpa.abs() < 1e-3);
    assert_eq!(endurance("inconel").unwrap().mpa, 621.0);
    assert!(endurance("PLA").is_err());
}

#[test]
fn three_grids_say_how_far_off_it_is() {
    let _one = alone();
    // The bar twisted, which the cells get wrong by a known amount.
    let twist = Load::Torque {
        at: [150.0, 0.0, 5.0],
        newton_metres: [1.0, 0.0, 0.0],
        spread_mm: 100.3,
    };
    let s = steel(90, vec![left_end()], vec![twist]);
    let (r, _) = grid_study(&mesh(BAR), &s, &Options::default(), &NO, &|_| {}).unwrap();
    let shear = s.material.stiffness_mpa / (2.0 * (1.0 + s.material.poisson));
    let corner = 1000.0 * 100.0 / (shear * 0.1406 * 1e4) * 50f64.sqrt();
    let truly = off(r.max_move_mm, corner) * 100.0;
    let said = r.move_error.unwrap();
    println!(
        "NEAR grid study: said {said:.2}%, is {truly:.2}%, stress {:?}",
        r.stress_error
    );
    // The hold keeps the end from warping, which the textbook leaves out.
    assert!(truly < 1.0 && said < 1.0);
    // A sharp inside corner: the stress there grows without end.
    let step = "box(40, 10, 10) + box(10, 10, 30).move(-15, 0, 0)";
    let s = steel(
        72,
        vec![Hold::Box {
            lo: [-21.0, -6.0, 29.9],
            hi: [-9.0, 6.0, 31.0],
        }],
        vec![Load::Force {
            at: [20.0, 0.0, 5.0],
            newtons: [0.0, 0.0, -100.0],
            spread_mm: 4.0,
        }],
    );
    let (r, _) = grid_study(&mesh(step), &s, &Options::default(), &NO, &|_| {}).unwrap();
    println!(
        "NEAR corner: {:?} {:?} {:?}",
        r.move_error, r.stress_error, r.withheld
    );
    assert!(r.move_error.unwrap() < 5.0 && r.stress_error.unwrap() > 5.0);
}

/// The figures in the header of `src/stress.rs`: run it to see them again.
#[test]
#[ignore = "prints the measured table, a few minutes"]
fn measured_bars() {
    let _one = alone();
    let end = |far: f32| Load::Force {
        at: [150.0, 0.0, 0.0],
        newtons: [0.0, 0.0, -10.0],
        spread_mm: 100.02 + far * far / 200.0,
    };
    let hold = Hold::Box {
        lo: [-51.0, -20.0, -20.0],
        hi: [-49.99, 20.0, 20.0],
    };
    let pi = std::f64::consts::PI;
    let ring = |out: f64, inn: f64| pi / 64.0 * (out.powi(4) - inn.powi(4));
    let turned = |deg: f64| {
        let (s, c) = deg.to_radians().sin_cos();
        (
            format!("box(100, 10, 10).move(0, 0, -5).rotate({deg}, 0, 0)"),
            1e4 / 12.0,
            83.33,
            5.0 * (s + c),
            7.1,
        )
    };
    let cases = [
        turned(0.0),
        turned(20.0),
        turned(45.0),
        ("cylinder(5, 100).rotate(0, 90, 0).move(-50, 0, 0)".into(), ring(10.0, 0.0), 0.9 * pi * 25.0, 5.0, 5.0),
        ("(cylinder(20, 100) - cylinder(17, 110).move(0, 0, -5)).rotate(0, 90, 0).move(-50, 0, 0)".into(), ring(40.0, 34.0), 0.53 * pi * 111.0, 20.0, 20.0),
    ];
    for (src, inertia, sheared, far, reach) in cases {
        for cells in [20, 40, 80, 160] {
            let s = settings(cells, vec![hold.clone()], vec![end(reach)]);
            let (r, f) = try_check(&src, &s, None).unwrap();
            let half = (0..f.dims[2] * f.dims[1])
                .map(|i| cell(&f, f.dims[0] / 2, i % f.dims[1], i / f.dims[1])[3])
                .fold(0.0, f64::max);
            println!(
                "TABLE {src} cell {:.2}: moves {:+.1}%, stress {:+.1}%, {} steps, {:.1} s",
                r.cell_mm,
                (r.max_move_mm / droop(&s, inertia, sheared) - 1.0) * 100.0,
                (half / (500.0 * far / inertia) - 1.0) * 100.0,
                r.steps,
                r.seconds
            );
        }
    }
}

#[test]
#[ignore = "prints the measured table, a few minutes"]
fn measured_holes_and_rims() {
    let _one = alone();
    let hold = Hold::Box {
        lo: [-51.0, -21.0, -1.0],
        hi: [-49.9, 21.0, 5.0],
    };
    let pull = Load::Force {
        at: [150.0, 0.0, 2.0],
        newtons: [400.0, 0.0, 0.0],
        spread_mm: 102.1,
    };
    for cells in [50, 100, 200, 300, 400] {
        let s = settings(cells, vec![hold.clone()], vec![pull.clone()]);
        let (r, _) =
            try_check("box(100, 40, 4) - cylinder(4, 10).move(0, 0, -3)", &s, None).unwrap();
        println!(
            "TABLE hole {:.0} cells across: {:.3} times, {} steps, {:.1} s",
            8.0 / r.cell_mm,
            r.max_stress_mpa / 2.5,
            r.steps,
            r.seconds
        );
    }
    // A tube 20 mm across and 20 long with walls of 1 mm, standing, its rim
    // pushed in at one side.
    for cells in [20, 40, 80, 160] {
        let push = Load::Force {
            at: [10.0, 0.0, 19.0],
            newtons: [-1.0, 0.0, 0.0],
            spread_mm: 1.5,
        };
        let s = settings(
            cells,
            vec![Hold::Box {
                lo: [-11.0, -11.0, -1.0],
                hi: [11.0, 11.0, 0.01],
            }],
            vec![push],
        );
        let (r, _) = try_check(
            "cylinder(10, 20) - cylinder(9, 30).move(0, 0, -5)",
            &s,
            None,
        )
        .unwrap();
        println!(
            "TABLE rim, wall {:.0} cells: moves {:.5} mm, stress {:.4}, {} steps, {:.1} s, {:?}",
            1.0 / r.cell_mm,
            r.max_move_mm,
            r.max_stress_mpa,
            r.steps,
            r.seconds,
            r.notes
        );
    }
}

#[test]
#[ignore = "two million cells"]
fn measured_speed() {
    let _one = alone();
    for (src, cells) in [
        ("box(120, 120, 120)", 126),
        ("cylinder(50, 100) - cylinder(45, 110).move(0, 0, 5)", 160),
    ] {
        let s = steel(
            cells,
            vec![Hold::Floor],
            vec![Load::Accelerate {
                m_s2: [100.0, 0.0, 0.0],
            }],
        );
        let (r, _) = try_check(src, &s, None).unwrap();
        println!(
            "TABLE speed {src}: {:?}, {} steps, {:.1} s, {:?}",
            r.grid, r.steps, r.seconds, r.notes
        );
    }
}
