use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Instant;
use tessel::cfd::{Field, Report, Settings, run, streamlines, suggested_cells};
use tessel::mesh::Mesh;
use tessel::script::build_simple;

const WING: &str = r#"naca("2412", 80).extrude(120).rotate(90, 0, 0).rotate(0, 8, 0)"#;

fn mesh(src: &str) -> Mesh {
    build_simple(src)
        .unwrap_or_else(|e| panic!("{src}: {e}"))
        .mesh
}

fn settings(direction: &str, speed: f64, cells: u32, passes: f64) -> Settings {
    Settings {
        direction: direction.into(),
        speed,
        fluid: "air".into(),
        cells,
        ground: false,
        passes,
    }
}

/// The solver uses every core, so run one tunnel at a time.
fn blow(src: &str, s: &Settings) -> (Report, Field) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (r, f) = run(&mesh(src), s, &AtomicBool::new(false), &|_, _, _| {}).unwrap();
    println!(
        "{src} {}: cd {:.3} (pressure {:.3}, friction {:.3}, from {:.1} lengths) cl {:.3} side {:.3}, Re {:.0} of {:.0}, unsteady {:.3}, {:?}, {:.1} s",
        s.direction,
        r.cd,
        r.cd_pressure,
        r.cd_friction,
        r.averaged_from,
        r.cl,
        r.side_n / r.drag_n * r.cd,
        r.reynolds_simulated,
        r.reynolds,
        r.unsteadiness,
        r.grid,
        r.seconds
    );
    assert_eq!(f.data.len(), f.dims.iter().product::<usize>());
    assert_eq!(f.dims, r.grid);
    assert!(f.data.iter().flatten().all(|v| v.is_finite()));
    assert!(r.history.iter().flatten().all(|v| v.is_finite()));
    (r, f)
}

/// Speed at which a 10 mm body sees Reynolds number 100 in air.
const RE100: f64 = 0.1516;

#[test]
fn sphere_drag_matches_experiment_at_re_100() {
    let (r, _) = blow("sphere(5)", &settings("+x", RE100, 16, 1.5));
    let schiller_naumann = 24.0 / 100.0 * (1.0 + 0.15 * 100f64.powf(0.687));
    assert!((r.reynolds - 100.0).abs() < 1.0 && r.reynolds_simulated == r.reynolds);
    // The tunnel is wide enough to leave the sphere alone, which the first
    // version of this engine, at 12%, was not.
    assert!(
        r.notes
            .iter()
            .any(|n| n.contains("grids inside each other"))
    );
    assert!((r.cd / schiller_naumann - 1.0).abs() < 0.05, "cd {}", r.cd);
    // A sphere is the same from above, below and either side.
    assert!(
        r.cl.abs() < 0.01 && (r.side_n / r.drag_n).abs() < 0.01,
        "cl {}",
        r.cl
    );
    assert!((r.frontal_area_mm2 / 78.54 - 1.0).abs() < 0.02);
    // And nothing tries to turn it: under a hundredth of drag times diameter.
    assert!(
        r.moment_nmm
            .iter()
            .all(|m| m.abs() < 0.01 * r.drag_n * 10.0),
        "{:?}",
        r.moment_nmm
    );
    // Newtons follow from the coefficient.
    let q = 0.5 * 1.204 * RE100 * RE100 * r.frontal_area_mm2 * 1e-6;
    assert!((r.drag_n / (q * r.cd) - 1.0).abs() < 1e-6);
    assert!(r.settled);
}

#[test]
fn cambered_wing_lifts() {
    let (r, _) = blow(WING, &settings("+x", 30.0, 60, 0.8));
    // The wind tunnel runs at the real Reynolds number here.
    assert!(r.reynolds_simulated == r.reynolds && r.reynolds > 1e5);
    // Lift over drag is about 7 in a real tunnel. Cells of 2 mm on a wing
    // 10 mm thick cannot give that, but must give a wing and not a brick.
    assert!(
        r.lift_n > 0.0 && r.cl > 1.0 && r.cl / r.cd > 2.0,
        "cl {} cd {}",
        r.cl,
        r.cd
    );
    // The wing is the same on both halves of its span.
    assert!(r.side_n.abs() < 0.05 * r.lift_n);
}

#[test]
fn creeping_flow_runs_and_is_owned_up_to() {
    let mut s = settings("+x", 1e-5, 8, 1.0);
    s.fluid = "water".into();
    let (r, _) = blow("sphere(1)", &s);
    assert!(r.reynolds < 0.05 && r.reynolds_simulated > r.reynolds);
    assert!(r.notes.iter().any(|n| n.contains("sticky")));
    // Stokes: 24 / Re, and a tunnel this tight adds to it.
    let stokes = 24.0 / r.reynolds_simulated;
    assert!(
        r.cd > 0.8 * stokes && r.cd < 3.0 * stokes,
        "cd {} against {stokes}",
        r.cd
    );
}

#[test]
fn results_come_back_in_model_axes_for_every_direction() {
    // Lopsided: long in x, and a fin on the +y, +z corner of the +x end.
    let body = "box(20, 10, 8) + box(4, 4, 8).move(8, 3, 6)";
    for d in ["+x", "-x", "+y", "-y", "+z", "-z"] {
        let (r, f) = blow(body, &settings(d, 1.0, 16, 1.0));
        assert!(
            r.drag_n > 0.0 && r.cd > 0.4 && r.cd < 3.0,
            "{d}: cd {}",
            r.cd
        );
        let axis = "xyz".find(&d[1..]).unwrap();
        let sign = if d.starts_with('-') { -1.0 } else { 1.0 };
        let at = |p: [f32; 3]| {
            let i = [0, 1, 2].map(|k| ((p[k] - f.origin[k]) / f.cell).round() as usize);
            f.data[(i[2] * f.dims[1] + i[1]) * f.dims[0] + i[0]]
        };
        // Still air in the body and in its fin, moving air where the fin's
        // mirror images would be.
        let still = |p| at(p)[..3] == [0.0; 3];
        assert!(still([0.0, 0.0, 4.0]) && still([8.0, 3.0, 12.0]), "{d}");
        assert!(
            !still([-8.0, 3.0, 12.0]) && !still([8.0, -3.0, 12.0]),
            "{d}"
        );
        // Wind along the axis asked for, pressure ahead, a slow wake behind.
        let mut ahead = [0.0, 0.0, 4.0];
        let mut behind = ahead;
        let reach = [10.0, 5.0, 4.0][axis];
        ahead[axis] -= sign * (reach + 1.5);
        behind[axis] += sign * (reach + if axis == 2 { 9.0 } else { 3.0 });
        assert!(at(ahead)[3] > 0.3, "{d}: pressure ahead {:?}", at(ahead));
        assert!(at(behind)[axis] * sign < 0.5, "{d}: wake {:?}", at(behind));
        let edge = f.data[0];
        assert!((edge[axis] * sign - 1.0).abs() < 0.1, "{d}: edge {edge:?}");

        // The force as a vector says the same as drag, lift and side force.
        assert!((r.force_n[axis] * sign as f64 / r.drag_n - 1.0).abs() < 1e-9);
        // Where it acts: below the middle of the bounding box, because most
        // of the body is, and off to the side the fin is on when the fin is
        // in the wind (x 8, y 3; the middle is at 0, 0, 7).
        let at = r.centre_of_pressure_mm;
        assert_eq!(r.moment_about_mm.map(|v| v.abs()), [0.0, 0.0, 7.0]);
        match d {
            "+x" | "-x" => assert!(at[1] > 0.2 && at[2] > 4.0 && at[2] < 6.5, "{d}: {at:?}"),
            "+y" | "-y" => assert!(at[0] > 0.3 && at[2] > 4.0 && at[2] < 6.5, "{d}: {at:?}"),
            "-z" => assert!(at[0] > 0.3 && at[1] > 0.2, "{d}: {at:?}"),
            _ => assert!(at[0].abs() < 1.5 && at[1].abs() < 1.5, "{d}: {at:?}"),
        }
        // The moment is that lever times the force, plus any twist about
        // the force's own line.
        let arm: [f64; 3] = std::array::from_fn(|k| at[k] - r.moment_about_mm[k]);
        let pull = r.force_n.iter().map(|f| f * f).sum::<f64>();
        let twist = (0..3).map(|k| r.moment_nmm[k] * r.force_n[k]).sum::<f64>() / pull;
        for a in 0..3 {
            let (b, c) = ((a + 1) % 3, (a + 2) % 3);
            let lever = arm[b] * r.force_n[c] - arm[c] * r.force_n[b];
            let rest = r.moment_nmm[a] - twist * r.force_n[a];
            assert!(
                (lever - rest).abs() < 1e-6 * pull.sqrt() * 20.0,
                "{d}: {lever} against {rest}"
            );
        }
        let lines = streamlines(&f, d, 40);
        assert!(lines.len() >= 36, "{d}: {} trails", lines.len());
        let far = lines
            .iter()
            .filter(|l| (l[l.len() - 1][axis] - l[0][axis]) * sign > 20.0)
            .count();
        assert!(far >= 30, "{d}: only {far} trails cross the tunnel");
        // Smooth enough to draw as they are: no kinks, no long straight jumps.
        let middle = [0.0, 0.0, 7.0];
        let half = [10.0, 5.0, 7.0];
        let (mut joints, mut sharp, mut wake) = (0, 0, 0);
        for l in &lines {
            // In the shadow of the body, within 12 mm behind it.
            wake += l.iter().any(|p| {
                let behind = (p[axis] - middle[axis]) * sign - half[axis];
                behind > 0.0
                    && behind < 12.0
                    && (0..3).all(|k| k == axis || (p[k] - middle[k]).abs() < half[k])
            }) as usize;
            for w in l.windows(3) {
                let a: [f32; 3] = std::array::from_fn(|k| w[1][k] - w[0][k]);
                let b: [f32; 3] = std::array::from_fn(|k| w[2][k] - w[1][k]);
                let size = |v: [f32; 3]| v.iter().map(|c| c * c).sum::<f32>().sqrt();
                assert!(
                    size(a).max(size(b)) < 2.1 * f.cell,
                    "{d}: a jump of {} mm",
                    size(b)
                );
                let cos =
                    (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) / (size(a) * size(b)).max(1e-12);
                let turn = cos.clamp(-1.0, 1.0).acos().to_degrees();
                // Eddies a few cells across turn a trail sharply now and then.
                assert!(turn < 40.0, "{d}: a kink of {turn} degrees");
                joints += 1;
                sharp += (turn > 10.0) as usize;
            }
        }
        assert!(
            sharp * 100 <= joints,
            "{d}: {sharp} of {joints} bends over 10 degrees"
        );
        // The eddies behind the body are drawn, not left empty.
        assert!(wake >= 8, "{d}: only {wake} trails through the wake");
    }
}

#[test]
fn high_reynolds_number_stays_finite_and_is_owned_up_to() {
    let mut s = settings("+x", 60.0, 20, 2.0);
    s.fluid = "water".into();
    let (r, _) = blow("box(50, 50, 50)", &s);
    assert!(r.reynolds > 2e6 && r.reynolds_simulated < 0.5 * r.reynolds);
    assert!(r.notes.iter().any(|n| n.contains("Reynolds")));
    assert!(r.cd > 0.7 && r.cd < 1.3, "cd {}", r.cd);
}

#[test]
fn a_body_on_the_moving_floor_is_stable() {
    // Wheels make narrow wedges with the floor, the hardest place in the grid.
    let car = "box(80, 34, 16).move(0, 0, 5)
        + cylinder(7, 44).move(0, 0, -22).rotate(90, 0, 0).move(-25, 0, 7)
        + cylinder(7, 44).move(0, 0, -22).rotate(90, 0, 0).move(25, 0, 7)";
    let mut s = settings("-x", 30.0, 22, 2.0);
    s.ground = true;
    let (r, f) = blow(car, &s);
    assert!(r.cd > 0.3 && r.cd < 1.5, "cd {}", r.cd);
    // Cell 0 is the floor: half a cell under the model, moving with the wind.
    assert!((f.origin[2] + f.cell / 2.0).abs() < 1e-3);
    assert!((f.data[f.dims[0] / 2][0] + 1.0).abs() < 1e-3);
}

#[test]
fn cancel_stops_promptly_and_progress_is_reported() {
    let cancel = AtomicBool::new(false);
    let (calls, pictures) = (AtomicU32::new(0), AtomicU32::new(0));
    let asked = Mutex::new(None);
    let r = run(
        &mesh("sphere(20)"),
        &settings("+x", 5.0, 40, 50.0),
        &cancel,
        &|p, f, _| {
            assert!((0.0..=1.0).contains(&p));
            if let Some(f) = f {
                assert!(f.data.len() <= 700_000);
                pictures.fetch_add(1, Ordering::Relaxed);
            }
            if calls.fetch_add(1, Ordering::Relaxed) == 4 {
                cancel.store(true, Ordering::Relaxed);
                *asked.lock().unwrap() = Some(Instant::now());
            }
        },
    );
    let waited = asked
        .lock()
        .unwrap()
        .expect("progress was never reported")
        .elapsed();
    assert!(r.err().unwrap().contains("stopped"));
    assert!(waited.as_secs_f64() < 1.0, "took {waited:?} to stop");
    assert!(pictures.load(Ordering::Relaxed) > 0);
}

#[test]
fn bad_input_is_explained() {
    let try_it = |m: &Mesh, s: &Settings| {
        run(m, s, &AtomicBool::new(false), &|_, _, _| {})
            .err()
            .unwrap()
    };
    let ball = mesh("sphere(5)");
    assert!(try_it(&ball, &settings("up", 1.0, 16, 1.0)).contains("direction"));
    assert!(try_it(&ball, &settings("+x", 0.0, 16, 1.0)).contains("above zero"));
    assert!(try_it(&ball, &settings("+x", 1.0, 16, f64::NAN)).contains("above zero"));
    assert!(try_it(&Mesh::default(), &settings("+x", 1.0, 16, 1.0)).contains("no solid"));
    assert!(
        try_it(
            &mesh("box(100, 100, 0.01).rotate(20, 35, 0)"),
            &settings("+x", 1.0, 16, 1.0)
        )
        .contains("thinner")
    );
}

#[test]
fn cells_are_suggested_by_shape() {
    // A wing 15 mm thick and 120 mm wide needs about a cell per millimetre.
    let wing = suggested_cells(&mesh(WING), "+x");
    assert!((100..=160).contains(&wing), "{wing}");
    // Blunt bodies cannot use more than the tunnel has room for.
    assert_eq!(suggested_cells(&mesh("box(50, 50, 50)"), "+x"), 32);
    assert_eq!(suggested_cells(&mesh("sphere(10)"), "-z"), 32);
    // The same wing met side on is a wall, not a wing.
    assert_eq!(suggested_cells(&mesh(WING), "+z"), 32);
    assert_eq!(suggested_cells(&mesh(WING), "sideways"), 32);
    assert_eq!(suggested_cells(&Mesh::default(), "+x"), 32);
}

/// Published figures the engine is held to. Coefficients on the frontal
/// area. Slow, so run them on their own:
/// cargo test --release --test cfd -- --ignored --nocapture --test-threads 1 validate
struct Case {
    name: &'static str,
    src: &'static str,
    speed: f64,
    cells: u32,
    passes: f64,
}

const SPHERE: Case = Case {
    name: "Sphere, Re 100,000",
    src: "sphere(25)",
    speed: 30.0,
    cells: 30,
    passes: 3.0,
};
const CUBE: Case = Case {
    name: "Cube, face on",
    src: "box(50, 50, 50)",
    speed: 30.0,
    cells: 30,
    passes: 3.0,
};
const PLATE: Case = Case {
    name: "Square plate, face on",
    src: "box(4, 60, 60)",
    speed: 30.0,
    cells: 30,
    passes: 3.0,
};
const WING_120: Case = Case {
    name: "Wing NACA 2412, 8 degrees",
    src: WING,
    speed: 30.0,
    cells: 120,
    passes: 2.0,
};
const SPHEROID: Case = Case {
    name: "Spheroid 4 to 1, nose on",
    src: "sphere(12.5).scale(4, 1, 1)",
    speed: 30.0,
    cells: 96,
    passes: 2.0,
};

fn measure(c: &Case) -> Report {
    let cells = std::env::var("TESSEL_CFD_CELLS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(c.cells);
    let (r, _) = blow(c.src, &settings("+x", c.speed, cells, c.passes));
    println!(
        "| {} | {} | cd {:.3} = p {:.3} + f {:.3} (grid f {:.3}) +- {:.3} | cl {:.3} | St {:?} | y+ {:.0} | settled {} from {:.1} | {:.0} M/s |",
        c.name,
        cells,
        r.cd,
        r.cd_pressure,
        r.cd_friction,
        r.cd_friction_grid,
        r.cd_error,
        r.cl,
        r.strouhal,
        r.y_plus,
        r.settled,
        r.averaged_from,
        r.updates_per_second
    );
    println!("    withheld {:?}", r.withheld);
    for n in &r.notes {
        println!("    {n}");
    }
    r
}

#[test]
#[ignore = "slow"]
fn validate_sphere_at_re_100000() {
    // Achenbach 1972: 0.47 below the drag crisis.
    let r = measure(&SPHERE);
    assert!((r.cd / 0.47 - 1.0).abs() < 0.12, "cd {}", r.cd);
}

#[test]
#[ignore = "slow"]
fn validate_cube() {
    // Hoerner: 1.05.
    let r = measure(&CUBE);
    assert!((r.cd / 1.05 - 1.0).abs() < 0.1, "cd {}", r.cd);
}

#[test]
#[ignore = "slow"]
fn validate_square_plate() {
    // Hoerner: 1.17.
    let r = measure(&PLATE);
    assert!((r.cd / 1.17 - 1.0).abs() < 0.12, "cd {}", r.cd);
}

#[test]
#[ignore = "slow"]
fn validate_wing() {
    let r = measure(&WING_120);
    assert!((r.cl / 2.0 - 1.0).abs() < 0.12, "cl {}", r.cl);
}

#[test]
#[ignore = "slow"]
fn validate_spheroid() {
    let r = measure(&SPHEROID);
    assert!(r.cd < 0.15, "cd {}", r.cd);
}

/// TESSEL_CFD_SPEED=1 cargo test --release --test cfd -- --ignored --nocapture
#[test]
#[ignore = "a speed measurement, not a check"]
fn speed() {
    blow("sphere(20)", &settings("+x", 5.0, 64, 0.5));
}

#[test]
#[ignore = "diagnostic"]
fn probe_spheroid() {
    let cells = std::env::var("TESSEL_CFD_CELLS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(96);
    let (r, f) = blow(SPHEROID.src, &settings("+x", 30.0, cells, 2.0));
    for n in &r.notes {
        println!("    {n}");
    }
    let at = |p: [f32; 3]| {
        let i = [0, 1, 2].map(|k| {
            (((p[k] - f.origin[k]) / f.cell).round().max(0.0) as usize).min(f.dims[k] - 1)
        });
        f.data[(i[2] * f.dims[1] + i[1]) * f.dims[0] + i[0]]
    };
    println!("field cell {} dims {:?}", f.cell, f.dims);
    for x in [-25.0f32, 0.0, 25.0, 40.0] {
        let rad = 12.5 * (1.0 - (x / 50.0).powi(2)).sqrt();
        print!("x {x:5.1} r {rad:5.2}: ");
        for k in 0..10 {
            let z = rad + (k as f32 - 1.0) * f.cell;
            let v = at([x, 0.0, z]);
            print!("{:.2}/{:.2} ", v[0], v[3]);
        }
        println!();
    }
    print!("axis behind: ");
    for k in 0..16 {
        let x = 50.0 + k as f32 * 2.0 * f.cell;
        let v = at([x, 0.0, 0.0]);
        print!("{:.2}/{:.2} ", v[0], v[3]);
    }
    println!();
    print!("surface cp along top: ");
    for k in -10..=10 {
        let x = k as f32 * 4.9;
        let rad = 12.5 * (1.0 - (x / 50.0).powi(2)).sqrt();
        print!("{:.2} ", at([x, 0.0, rad + 1.5 * f.cell])[3]);
    }
    println!();
}
