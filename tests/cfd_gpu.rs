//! The wind tunnel on the graphics chip, by whole runs: against the CPU, by
//! itself twice, stopped, and failing. The steps are compared cell by cell in
//! `src/cfd/gpu/tests.rs`. Where there is no usable chip these print so and
//! pass.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Instant;
use tessel::cfd::{Field, Options, Report, Settings, gpu, run_with};
use tessel::mesh::Mesh;
use tessel::script::build_simple;

const WING: &str = r#"naca("2412", 80).extrude(120).rotate(90, 0, 0).rotate(0, 8, 0)"#;
const CAR: &str = "box(80, 34, 16).move(0, 0, 5)
    + cylinder(7, 44).move(0, 0, -22).rotate(90, 0, 0).move(-25, 0, 7)
    + cylinder(7, 44).move(0, 0, -22).rotate(90, 0, 0).move(25, 0, 7)";

/// The chip and the CPU's cores are for one run at a time, and so is the
/// switch that rehearses failures.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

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

fn on(device: &str) -> Options {
    Options {
        device: device.into(),
        ..Options::default()
    }
}

fn blow(src: &str, s: &Settings, o: &Options) -> (Report, Field) {
    let (r, f) = run_with(&mesh(src), s, o, &AtomicBool::new(false), &|_, _, _| {}).unwrap();
    println!(
        "{}: cd {:.4} (pressure {:.4}) cl {:.4} cs {:.4} cm {:.3?} swing {:.3}, {:.1} s, {:.0} M/s",
        r.device,
        r.cd,
        r.cd_pressure,
        r.cl,
        r.cs,
        r.cm,
        r.unsteadiness,
        r.seconds,
        r.updates_per_second
    );
    assert_eq!(f.data.len(), f.dims.iter().product::<usize>());
    assert!(f.data.iter().flatten().all(|v| v.is_finite()));
    (r, f)
}

/// The same run on both, or None where there is no chip.
fn both(src: &str, s: &Settings) -> Option<[(Report, Field); 2]> {
    let chip = blow(src, s, &on("gpu"));
    if chip.0.device != "gpu" {
        println!("skipped: {}", chip.0.notes.last().unwrap());
        return None;
    }
    // The chip has no wall model, so the CPU does without it here.
    let cpu = blow(
        src,
        s,
        &Options {
            wall: "off".into(),
            ..on("cpu")
        },
    );
    assert_eq!(cpu.0.device, "cpu");
    assert_eq!(cpu.0.cell_mm, chip.0.cell_mm);
    assert_eq!(cpu.1.dims, chip.1.dims);
    Some([chip, cpu])
}

/// How far two pictures of the flow are apart: the root of the mean square
/// of the velocity's difference, over the wind.
fn apart(a: &Field, b: &Field) -> f64 {
    let sum: f64 = a
        .data
        .iter()
        .zip(&b.data)
        .map(|(a, b)| {
            (0..3)
                .map(|k| (a[k] - b[k]) as f64)
                .map(|d| d * d)
                .sum::<f64>()
        })
        .sum();
    (sum / a.data.len() as f64).sqrt()
}

fn one() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// Smooth flow has one answer, and rounding is all that is between the two:
/// a hundredth of a percent.
#[test]
fn a_sphere_in_smooth_flow_is_the_same_on_both() {
    let _one = one();
    let Some([(a, fa), (b, fb)]) = both("sphere(5)", &settings("+x", 0.1516, 16, 1.5)) else {
        return;
    };
    assert!((a.cd / b.cd - 1.0).abs() < 1e-4, "{} {}", a.cd, b.cd);
    assert!((a.cl - b.cl).abs() < 1e-4 && (a.cs - b.cs).abs() < 1e-4);
    assert!(apart(&fa, &fb) < 1e-4, "{}", apart(&fa, &fb));
    for (x, y) in a.cp_vertex.iter().zip(&b.cp_vertex) {
        assert!((x - y).abs() < 1e-3, "{x} {y}");
    }
    assert_eq!(a.history.len(), b.history.len());
}

/// A turbulent wake never does the same thing twice: a difference in the last
/// digit grows until the eddies are others. What must agree is the average,
/// as well as each run knows its own (`cd_error`), or to 1%, the drift
/// within which `stats::settle` calls a run settled. On the machine this was
/// written on these runs are too short for that and agree to four digits.
fn alike(what: &str, a: f64, b: f64, errors: [f64; 2], size: f64) {
    let within = (4.0 * errors[0].hypot(errors[1])).max(0.01 * size);
    assert!(
        (a - b).abs() < within,
        "{what}: {a} against {b} +- {within}"
    );
}

fn averages_agree(src: &str, s: &Settings) {
    let _one = one();
    let Some([(a, fa), (b, fb)]) = both(src, s) else {
        return;
    };
    let size = b.cd.hypot(b.cl);
    alike("cd", a.cd, b.cd, [a.cd_error, b.cd_error], size);
    alike("cl", a.cl, b.cl, [a.cl_error, b.cl_error], size);
    println!("pictures apart by {:.4} of the wind", apart(&fa, &fb));
    assert!(apart(&fa, &fb) < 0.02);
}

#[test]
fn a_cube_has_the_same_drag_on_both() {
    averages_agree("box(50, 50, 50)", &settings("+x", 30.0, 20, 2.0));
}

#[test]
fn a_wing_has_the_same_lift_on_both() {
    averages_agree(WING, &settings("+x", 30.0, 60, 0.8));
}

#[test]
fn a_car_on_the_road_is_the_same_on_both() {
    let mut s = settings("-x", 30.0, 22, 2.0);
    s.ground = true;
    averages_agree(CAR, &s);
}

/// The chip does the same sums in the same order each time, so two runs give
/// the same digits, even of a turbulent wake: the band is nothing at all.
#[test]
fn a_run_can_be_repeated() {
    let _one = one();
    let s = settings("+x", 30.0, 20, 1.0);
    let (a, fa) = blow("box(50, 50, 50)", &s, &on("gpu"));
    if a.device != "gpu" {
        return println!("skipped: {}", a.notes.last().unwrap());
    }
    let (b, fb) = blow("box(50, 50, 50)", &s, &on("gpu"));
    assert_eq!((a.cd, a.cl, a.cs), (b.cd, b.cl, b.cs));
    assert_eq!(a.forces, b.forces);
    assert!(fa.data == fb.data);
}

#[test]
fn a_run_stops_within_a_fraction_of_a_second() {
    let _one = one();
    let cancel = AtomicBool::new(false);
    let pictures = AtomicU32::new(0);
    let asked = Mutex::new(None);
    // Large enough that one round of the outermost grid takes a while.
    let result = std::thread::scope(|scope| {
        scope.spawn(|| {
            while pictures.load(Ordering::Relaxed) == 0 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            std::thread::sleep(std::time::Duration::from_millis(400));
            *asked.lock().unwrap() = Some(Instant::now());
            cancel.store(true, Ordering::Relaxed);
        });
        run_with(
            &mesh("sphere(20)"),
            &settings("+x", 5.0, 64, 50.0),
            &on("gpu"),
            &cancel,
            &|p, f, _| {
                assert!((0.0..=1.0).contains(&p));
                if let Some(f) = f {
                    assert!(f.data.len() <= 700_000);
                    pictures.fetch_add(1, Ordering::Relaxed);
                }
            },
        )
    });
    let waited = asked.lock().unwrap().unwrap().elapsed();
    println!("stopped after {waited:?}");
    assert!(result.err().unwrap().contains("stopped"));
    assert!(waited.as_secs_f64() < 0.5, "took {waited:?} to stop");
}

/// Left to itself a run in fast air has the wall model, so it is the CPU's;
/// on the chip by name it goes without and says so.
#[test]
fn the_wall_model_is_never_left_out_unsaid() {
    let _one = one();
    let s = settings("+x", 30.0, 20, 0.5);
    let cube = "box(50, 50, 50)";
    let (left, _) = blow(cube, &s, &on(""));
    let (cpu, _) = blow(cube, &s, &on("cpu"));
    assert_eq!(left.device, "cpu");
    assert_eq!((left.cd, left.cl), (cpu.cd, cpu.cl));
    let without = Options {
        wall: "off".into(),
        ..on("cpu")
    };
    // On a cube the wall holds the air all over, as without the model. On a
    // rounded body it slides.
    let egg = "sphere(25).scale(3, 1, 1)";
    let (round, _) = blow(egg, &s, &on("cpu"));
    let (bare, _) = blow(egg, &s, &without);
    assert!(
        (round.cd / bare.cd - 1.0).abs() > 1e-3,
        "the wall model does nothing: {} {}",
        round.cd,
        bare.cd
    );
    let says = |r: &Report| {
        r.notes
            .iter()
            .any(|n| n.contains("next to the surface was left out"))
    };
    assert!(!says(&cpu));
    let (named, _) = blow(cube, &s, &on("gpu"));
    if named.device != "gpu" {
        return println!("skipped: {}", named.notes.last().unwrap());
    }
    assert!(says(&named));
    // Declining a run is not a fault of the chip: it is there for the next.
    assert!(!left.notes.is_empty());
}

/// Finer cells in a narrow gap are for the CPU, whoever is asked.
#[test]
fn narrow_passages_go_to_the_cpu() {
    let _one = one();
    let mut s = settings("+x", 30.0, 30, 0.2);
    s.ground = true;
    let floor = "box(90, 40, 12).move(0, 0, 9) + box(90, 4, 9).move(0, -18, 0) + box(90, 4, 9).move(0, 18, 0)";
    let (r, _) = blow(floor, &s, &on("gpu"));
    assert_eq!(r.device, "cpu");
    let said = r.notes.join(" ");
    assert!(said.contains("Narrow passages have finer cells"), "{said}");
    // Its walls are a cell or two thick, so the wall model stays out of it.
    assert!(said.contains("too thin in cells for it"), "{said}");
}

/// The chip cannot take the friction off a body, and says who did.
#[test]
fn a_wall_without_friction_goes_to_the_cpu() {
    let _one = one();
    let o = Options {
        wall: "slip".into(),
        ..on("gpu")
    };
    let (r, _) = blow("box(50, 50, 50)", &settings("+x", 30.0, 16, 0.2), &o);
    assert_eq!(r.device, "cpu");
    let said = r.notes.join(" ");
    assert!(said.contains("on the CPU"), "{said}");
}

/// Without a chip, and when a run fails on it, the CPU takes over by itself
/// and says so.
#[test]
fn the_cpu_takes_over() {
    let _one = one();
    let s = settings("+x", 0.1516, 12, 0.5);
    let had_chip = blow("sphere(5)", &s, &on("")).0.device == "gpu";
    for (rehearse, why) in [(1, "no graphics chip was found"), (2, "rehearsed")] {
        if rehearse == 2 && !had_chip {
            println!("skipped: there is no chip to fail");
            continue;
        }
        gpu::REHEARSE.store(rehearse, Ordering::Relaxed);
        let result = run_with(
            &mesh("sphere(5)"),
            &s,
            &on("gpu"),
            &AtomicBool::new(false),
            &|_, _, _| {},
        );
        gpu::REHEARSE.store(0, Ordering::Relaxed);
        let (r, _) = result.unwrap();
        assert_eq!(r.device, "cpu");
        assert!(r.cd > 0.5 && r.cd < 2.0);
        let note = r.notes.last().unwrap();
        assert!(note.contains("on the CPU") && note.contains(why), "{note}");
    }
    // And after a failure the chip is there for the next run.
    assert_eq!(
        blow("sphere(5)", &s, &on("auto")).0.device == "gpu",
        had_chip
    );
    // Asked for, the CPU says nothing about a chip.
    let (r, _) = blow("sphere(5)", &s, &on("cpu"));
    assert!(r.device == "cpu" && r.notes.iter().all(|n| !n.contains("graphics")));
    let bad = run_with(
        &mesh("sphere(5)"),
        &s,
        &on("abacus"),
        &AtomicBool::new(false),
        &|_, _, _| {},
    );
    assert!(bad.err().unwrap().contains("abacus"));
}

/// One case at the cells asked for, for the table in the description of
/// `src/cfd/gpu.rs`:
/// CASE=cube CELLS=120 BITS=32 cargo test --release --test cfd_gpu -- --ignored --nocapture finer
#[test]
#[ignore = "slow: one row of a table"]
fn finer() {
    let _one = one();
    let read = |name: &str, or: &str| std::env::var(name).unwrap_or(or.into());
    if read("BITS", "32") == "16" {
        gpu::REHEARSE.store(3, Ordering::Relaxed);
    }
    if read("CAP", "").as_str() == "cpu" {
        gpu::REHEARSE.store(4, Ordering::Relaxed);
    }
    let case = read("CASE", "cube");
    let cells: u32 = read("CELLS", "60").parse().unwrap();
    let wing = |code: &str, angle: f64| {
        format!(r#"naca("{code}", 80).extrude(120).rotate(90, 0, 0).rotate(0, {angle}, 0)"#)
    };
    let planform = Some(80.0 * 120.0);
    let (src, speed, passes, area, reference) = match case.as_str() {
        "sphere1e2" => ("sphere(50)".into(), 0.01516, 2.0, None, "cd 1.09"),
        "sphere1e3" => ("sphere(50)".into(), 0.1516, 3.0, None, "cd 0.47"),
        "sphere1e4" => ("sphere(50)".into(), 1.516, 3.0, None, "cd 0.41"),
        "sphere1e5" => ("sphere(50)".into(), 15.16, 3.0, None, "cd 0.47"),
        "cube" => ("box(50, 50, 50)".into(), 30.0, 3.0, None, "cd 1.05"),
        "plate" => ("box(4, 60, 60)".into(), 30.0, 3.0, None, "cd 1.17"),
        "spheroid" => (
            "sphere(12.5).scale(4, 1, 1)".into(),
            30.0,
            2.0,
            None,
            "cd about 0.1",
        ),
        "naca0012" => (wing("0012", 4.0), 30.0, 3.0, planform, "cl 0.15 cd 0.020"),
        "naca2412" => (wing("2412", 8.0), 30.0, 3.0, planform, "cl 0.37 cd 0.047"),
        "ahmed25" => (ahmed(25.0), 60.0, 3.0, None, "cd 0.285"),
        "ahmed35" => (ahmed(35.0), 60.0, 3.0, None, "cd 0.26"),
        c => panic!("no case {c}"),
    };
    let mut s = settings("+x", speed, cells, read("PASSES", "0").parse().unwrap());
    if s.passes == 0.0 {
        s.passes = passes;
    }
    s.ground = case.starts_with("ahmed");
    let o = Options {
        ref_area_mm2: area,
        device: read("DEVICE", "gpu"),
        ..Options::default()
    };
    let (r, _) = blow(&src, &s, &o);
    println!(
        "| {case} | {cells} | cd {:.4} = p {:.4} + f {:.4} (grid f {:.4}) +- {:.4} | cl {:.4} +- {:.4} | ({reference}) | settled {} | {:.0} s, {:.0} M/s |",
        r.cd,
        r.cd_pressure,
        r.cd_friction,
        r.cd_friction_grid,
        r.cd_error,
        r.cl,
        r.cl_error,
        r.settled,
        r.seconds,
        r.updates_per_second
    );
    for n in r.notes.iter().filter(|n| n.contains("grid")) {
        println!("    {n}");
    }
}

/// Ahmed's body, as in tests/cfd.rs.
fn ahmed(slant: f64) -> String {
    format!(
        r#"
let s = {slant};
let side = [[1044, 0], [1044, 288 - 222 * sind(s)], [1044 - 222 * cosd(s), 288]];
for i in 0..=8 {{ let t = 90 + i * 11.25; side.push([100 + 100 * cosd(t), 188 + 100 * sind(t)]); }}
for i in 0..=8 {{ let t = 180 + i * 11.25; side.push([100 + 100 * cosd(t), 100 + 100 * sind(t)]); }}
let top = [[1044, -194.5], [1044, 194.5]];
for i in 0..=8 {{ let t = 90 + i * 11.25; top.push([100 + 100 * cosd(t), 94.5 + 100 * sind(t)]); }}
for i in 0..=8 {{ let t = 180 + i * 11.25; top.push([100 + 100 * cosd(t), -94.5 + 100 * sind(t)]); }}
let body = (polygon(side).extrude(389).rotate(90, 0, 0).move(0, 194.5, 0) & polygon(top).extrude(288)).move(0, 0, 50);
for x in [202, 672] {{ for y in [-163.5, 163.5] {{ body += cylinder(15, 51).move(x, y, 0); }} }}
body"#
    )
}
