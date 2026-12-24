use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tessel::cfd::Field as Flow;
use tessel::mesh::Mesh;
use tessel::script::build_simple;
use tessel::stress::{Field, Hold, Load, Report, Settings, Wind, material, run};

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
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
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
    assert_eq!(f.dims, r.grid);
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
                worst = worst.max(off(cell(&f, i, j, k)[3], 1.0));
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
            let x = (i as f64 + 0.5) * r.cell_mm;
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
        let got = cell(&f, 1, 2, k)[3];
        println!(
            "{above} mm from the top: stress {:+.3}%",
            (got / (heaviness * above) - 1.0) * 100.0
        );
        assert!(off(got, heaviness * above) < 0.03, "{got}");
    }
    // The top sinks by the weight above each level, summed up from the cells
    // that are held: density times g times height squared over twice the
    // stiffness.
    let free = 100.0 - r.cell_mm;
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
    for j in 0..f.dims[1] {
        assert!(cell(&f, 0, j, 29)[0] > 0.9 * r.max_move_mm);
    }
    // A strip held at one end under an even load moves q L4 / 8 E I at the
    // other; a plate this wide is a little stiffer, by up to 1 - poisson2.
    let (stiffness, poisson) = (s.material.stiffness_mpa, s.material.poisson);
    let free = 60.0 - r.cell_mm;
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
    assert!(cell(&f, 0, 2, 1)[2] < 0.0 && cell(&f, 0, 2, 1)[0] < 0.0);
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
    // Every material the app knows can be checked.
    for m in tessel::engineering::MATERIALS {
        let got = material(m.name).unwrap();
        assert_eq!(got.stiffness_mpa, m.e_gpa * 1000.0);
        assert_eq!(got.strength_mpa, m.yield_mpa);
        assert!((0.25..0.4).contains(&got.poisson), "{}", m.name);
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
    assert_eq!(cell(&f, 15, 5, 15), [0.0; 4]);
    assert!(cell(&f, 5, 5, 5)[3] > 0.0);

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
    let push = Load::Force {
        at: [60.0, 0.0, 0.0],
        newtons: [0.0, 0.0, -10.0],
        spread_mm: 14.2,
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
            [(40, 0.03, 0.04), (80, 0.02, 0.02)],
        ),
        (
            "(cylinder(10, 100) - cylinder(8, 110).move(0, 0, -5)).rotate(0, 90, 0).move(-50, 0, 0)",
            ring(20.0, 16.0),
            0.53 * pi * 36.0,
            10.0,
            [(50, 0.05, 0.10), (100, 0.03, 0.05)],
        ),
        (
            "box(100, 10, 10).move(0, 0, -5).rotate(20, 0, 0)",
            10f64.powi(4) / 12.0,
            100.0 * 5.0 / 6.0,
            5.0 * (20f64.to_radians().cos() + 20f64.to_radians().sin()),
            [(40, 0.03, 0.06), (80, 0.02, 0.05)],
        ),
    ];
    for (src, inertia, sheared, far, tries) in cases {
        for (cells, move_off, stress_off) in tries {
            let s = settings(cells, vec![hold.clone()], vec![push.clone()]);
            let (r, f) = check(src, &s, None);
            let textbook = droop(&s, inertia, sheared);
            // The most stressed place halfway along.
            let half = (0..f.dims[2] * f.dims[1])
                .map(|i| cell(&f, f.dims[0] / 2, i % f.dims[1], i / f.dims[1])[3])
                .fold(0.0, f64::max);
            let x = 50.0 - 0.5 * r.cell_mm;
            let stress = 10.0 * x * far / inertia;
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
