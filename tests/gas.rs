//! The gas solver against exact solutions and published measurements.
use std::sync::atomic::AtomicBool;
use tessel::gas::air::{Air, R};
use tessel::gas::{Disc, Field, Heat, Inlet, Report, Settings, Tube, Zone, run};
use tessel::mesh::Mesh;
use tessel::script::build_simple;

const G: f64 = 1.4;

fn mesh(src: &str) -> Mesh {
    build_simple(src)
        .unwrap_or_else(|e| panic!("{src}: {e}"))
        .mesh
}

fn go(name: &str, src: &str, s: &Settings) -> (Report, Field) {
    let (r, f) = run(&mesh(src), s, &AtomicBool::new(false), &|_, _, _| {}).unwrap();
    println!(
        "{name}: {} cells, {} steps, {:.1} s, converged {}, drop {:.1}, cd {:.4}, mass {:.6} in, error {:.1e}, {:?} {:?}",
        r.cells,
        r.steps,
        r.seconds,
        r.converged,
        r.residual_drop,
        r.cd,
        r.mass_in_kg_s,
        r.mass_error,
        r.notes,
        r.withheld
    );
    assert_eq!(f.flow.data.len(), f.flow.dims.iter().product::<usize>());
    assert!(f.flow.data.iter().flatten().all(|v| v.is_finite()));
    assert!(f.temperature_k.iter().all(|t| *t > 0.0) && f.mach.iter().all(|m| *m >= 0.0));
    (r, f)
}

/// `a` against `b`, with the allowed relative error.
fn near(what: &str, a: f64, b: f64, allowed: f64) {
    let off = a / b - 1.0;
    println!("  {what}: {a:.5} against {b:.5}, {:+.2}%", off * 100.0);
    assert!(off.abs() < allowed, "{what}: {a} against {b}");
}

/// Constant heat capacities, as the textbook formulas have it.
fn textbook() -> Settings {
    Settings {
        gamma: Some(G),
        ..Settings::default()
    }
}

/// Finds where `f` crosses zero between `a` and `b`.
fn solve(mut a: f64, mut b: f64, f: impl Fn(f64) -> f64) -> f64 {
    let s = f(a) > 0.0;
    for _ in 0..200 {
        let m = 0.5 * (a + b);
        if (f(m) > 0.0) == s { a = m } else { b = m }
    }
    0.5 * (a + b)
}

/// Area over throat area at a Mach number.
fn area_ratio(m: f64) -> f64 {
    ((2.0 / (G + 1.0)) * (1.0 + 0.2 * m * m)).powf(3.0) / m
}
/// Total pressure behind a normal shock over that ahead.
fn shock_loss(m: f64) -> f64 {
    let a = (6.0 * m * m / (m * m + 5.0)).powf(3.5);
    a * (6.0 / (7.0 * m * m - 1.0)).powf(2.5)
}

/// Sod's tube, 1978: exact pressure and speed between the waves are 0.30313
/// of the high pressure and 0.92745 of sqrt(p/rho) there.
#[test]
fn sods_shock_tube() {
    let (p, t) = (1e5, 300.0);
    let unit = (R * t).sqrt();
    let s = Settings {
        kind: "duct".into(),
        cells: 400,
        tube: Some(Tube {
            at_mm: 0.0,
            first: [p, t],
            // An eighth of the density at a tenth of the pressure.
            second: [0.1 * p, 0.8 * t],
            seconds: 0.2 / unit,
        }),
        ..textbook()
    };
    let (r, _) = go("sod", "box(1000, 10, 10)", &s);
    let at = |x: f64| {
        r.stations
            .iter()
            .min_by(|a, b| (a.at_mm - x).abs().total_cmp(&(b.at_mm - x).abs()))
            .unwrap()
    };
    // At time 0.2: contact at x = 0.185, shock at 0.350.
    for x in [50.0, 120.0, 250.0, 320.0] {
        near("pressure", at(x).pressure_pa / p, 0.30313, 0.01);
        near("speed", at(x).velocity_m_s / unit, 0.92745, 0.01);
    }
    let rho = |x: f64| at(x).pressure_pa / at(x).temperature_k * t / p;
    near("density left of the contact", rho(100.0), 0.42632, 0.01);
    near("density right of it", rho(270.0), 0.26557, 0.01);
    // The shock stands where the pressure is halfway up.
    let half = 0.5 * (0.30313 + 0.1) * p;
    let shock = r.stations.iter().rfind(|s| s.pressure_pa > half).unwrap();
    near("shock position", shock.at_mm, 350.4, 0.02);
    assert!(r.mass_error.abs() < 1e-12, "{}", r.mass_error);
}

/// A bore of three times the throat's area at both ends, turned about x.
const NOZZLE: &str = r#"
let out = [];
for i in 0..=80 {
    let x = i * 2.5;
    let a = if x < 60.0 { 1.0 + 1.0 * (1.0 + cos(PI * x / 60.0)) } else { 1.0 + 0.5 * (1.0 - cos(PI * (x - 60.0) / 140.0)) * 1.0 };
    out.push([10.0 * sqrt(a), x]);
}
out.push([0.0, 200.0]);
out.push([0.0, 0.0]);
polygon(out).revolve().rotate(0, 90, 0)
"#;

fn nozzle(outlet: f64, cells: u32) -> Settings {
    Settings {
        kind: "duct".into(),
        cells,
        inlet: Inlet {
            total_pressure_pa: 5e5,
            total_temperature_k: 500.0,
            ..Inlet::default()
        },
        outlet_pressure_pa: outlet,
        ..textbook()
    }
}

#[test]
fn a_nozzle_chokes_and_goes_supersonic() {
    let (r, _) = go("nozzle", NOZZLE, &nozzle(2e4, 160));
    let throat = std::f64::consts::PI * 1e-4;
    let choked = 5e5 * throat / (500.0f64 * R).sqrt() * G.sqrt() * (1.2f64).powf(-3.0);
    let m = solve(1.0, 5.0, |m| 2.0 - area_ratio(m));
    near("mass flow", r.mass_in_kg_s, choked, 0.02);
    near("exit Mach", r.exit_mach, m, 0.02);
    near("total pressure", r.total_pressure_out_pa, 5e5, 0.02);
    assert!(r.converged && r.withheld.is_empty());
}
