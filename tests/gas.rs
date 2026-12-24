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

/// Mass flow of the choked throat, 10 mm in radius.
fn choked() -> f64 {
    let throat = std::f64::consts::PI * 1e-4;
    5e5 * throat / (500.0f64 * R).sqrt() * G.sqrt() * (1.2f64).powf(-3.0)
}

/// Whether the report stands behind a figure.
fn stands(r: &Report, name: &str) -> bool {
    !r.withheld
        .iter()
        .any(|w| w.starts_with(&format!("{name}:")))
}

fn settled(r: &Report) {
    let asked = if r.stations.is_empty() {
        "cl"
    } else {
        "mass_in_kg_s"
    };
    assert!(r.converged && stands(r, asked), "{:?}", r.withheld);
    assert!(r.mass_error.abs() < 1e-3, "mass {}", r.mass_error);
}

#[test]
fn a_nozzle_chokes_and_goes_supersonic() {
    let (r, _) = go("nozzle", NOZZLE, &nozzle(2e4, 160));
    let m = solve(1.0, 5.0, |m| 2.0 - area_ratio(m));
    near("mass flow", r.mass_in_kg_s, choked(), 0.02);
    near("exit Mach", r.exit_mach, m, 0.02);
    near("total pressure kept", r.total_pressure_out_pa, 5e5, 0.02);
    // Gross thrust from the exact exit state.
    let t = 500.0 / (1.0 + 0.2 * m * m);
    let p = 5e5 * (t / 500.0f64).powf(3.5);
    let area = 2.0 * std::f64::consts::PI * 1e-4;
    let thrust = choked() * m * (G * R * t).sqrt() + (p - 101_325.0) * area;
    near("thrust", r.thrust_n, thrust, 0.02);
    settled(&r);
}

/// The back pressure that puts a shock where the area is 1.5 times the
/// throat's, in the widening part.
#[test]
fn a_shock_stands_in_the_nozzle() {
    let before = solve(1.0, 5.0, |m| 1.5 - area_ratio(m));
    let loss = shock_loss(before);
    // Behind the shock the throat that would choke the flow is larger.
    let m = solve(0.01, 1.0, |m| area_ratio(m) - 2.0 * loss);
    let back = 5e5 * loss * (1.0 + 0.2 * m * m).powf(-3.5);
    let (r, _) = go("nozzle with shock", NOZZLE, &nozzle(back, 160));
    near("mass flow", r.mass_in_kg_s, choked(), 0.02);
    near("exit Mach", r.exit_mach, m, 0.03);
    near(
        "total pressure left",
        r.total_pressure_out_pa / 5e5,
        loss,
        0.02,
    );
    // The shape reaches 1.5 throats halfway along the widening, x = 130.
    let peak = r
        .stations
        .iter()
        .max_by(|a, b| a.mach.total_cmp(&b.mach))
        .unwrap();
    let place = r
        .stations
        .iter()
        .find(|s| s.at_mm > peak.at_mm && s.mach < 1.0)
        .unwrap();
    near("shock position", place.at_mm, 130.0, 0.03);
    settled(&r);
}

/// Heat added to subsonic flow in a straight duct, by Rayleigh's relations.
#[test]
fn heat_speeds_up_flow_in_a_duct() {
    let power = 40e3;
    let s = Settings {
        kind: "duct".into(),
        cells: 80,
        inlet: Inlet {
            total_pressure_pa: 2e5,
            total_temperature_k: 400.0,
            ..Inlet::default()
        },
        outlet_pressure_pa: 1.7e5,
        heat: vec![Heat {
            zone: Zone {
                centre_mm: [0.0, 0.0, 10.0],
                axis: [1.0, 0.0, 0.0],
                radius_mm: 30.0,
                hub_mm: 0.0,
                length_mm: 60.0,
            },
            power_w: power,
        }],
        ..textbook()
    };
    let (r, _) = go("rayleigh", "box(200, 20, 20)", &s);
    let cp = 3.5 * R;
    let m1 = r.stations[2].mach;
    let t2 = 400.0 + power / (r.mass_in_kg_s * cp);
    near("total temperature", r.total_temperature_out_k, t2, 0.005);
    let k = |m: f64| 1.0 + G * m * m;
    let heat = |m: f64| 2.4 * m * m * (2.0 + 0.4 * m * m) / (k(m) * k(m));
    let m2 = solve(m1, 1.0, |m| t2 / 400.0 * heat(m1) - heat(m));
    println!("  inlet Mach {m1:.3}");
    near("exit Mach", r.exit_mach, m2, 0.01);
    near(
        "inlet pressure",
        r.stations[2].pressure_pa,
        1.7e5 * k(m2) / k(m1),
        0.01,
    );
    let total = |m: f64| (1.0 + 0.2 * m * m).powf(3.5);
    let ratio = k(m1) / k(m2) * total(m2) / total(m1);
    near("total pressure", r.total_pressure_out_pa / 2e5, ratio, 0.01);
    near("heat", r.heat_w, power, 1e-9);
    settled(&r);
}

/// A compressor stage: the work asked for turns up as total temperature, and
/// the pressure ratio and efficiency hold together.
#[test]
fn a_disc_does_its_work() {
    let zone = Zone {
        centre_mm: [0.0, 0.0, 10.0],
        axis: [1.0, 0.0, 0.0],
        radius_mm: 30.0,
        hub_mm: 0.0,
        length_mm: 20.0,
    };
    let mut s = Settings {
        kind: "duct".into(),
        cells: 80,
        inlet: Inlet {
            total_pressure_pa: 1e5,
            total_temperature_k: 300.0,
            ..Inlet::default()
        },
        outlet_pressure_pa: 1.4e5,
        discs: vec![Disc {
            zone,
            pressure_ratio: Some(1.5),
            efficiency: 0.9,
            ..Disc::default()
        }],
        ..textbook()
    };
    let (r, _) = go("compressor", "box(200, 20, 20)", &s);
    let t2 = 300.0 * 1.5f64.powf(1.0 / 3.5 / 0.9);
    near("total temperature", r.total_temperature_out_k, t2, 0.005);
    near(
        "pressure ratio",
        r.total_pressure_out_pa / r.total_pressure_in_pa,
        1.5,
        0.01,
    );
    let work = r.mass_in_kg_s * 3.5 * R * (r.total_temperature_out_k - 300.0);
    near("power", r.disc_power_w, work, 0.005);
    settled(&r);

    // A turbine taking 40 kJ/kg at 85%.
    s.inlet.total_pressure_pa = 2e5;
    s.inlet.total_temperature_k = 900.0;
    s.outlet_pressure_pa = 1.3e5;
    s.discs[0].pressure_ratio = None;
    s.discs[0].work_j_kg = Some(-40e3);
    s.discs[0].efficiency = 0.85;
    let (r, _) = go("turbine", "box(200, 20, 20)", &s);
    let t2 = 900.0 - 40e3 / (3.5 * R);
    near("total temperature", r.total_temperature_out_k, t2, 0.005);
    let ratio = (t2 / 900.0).powf(3.5 / 0.85);
    near("pressure ratio", r.total_pressure_out_pa / 2e5, ratio, 0.01);
    settled(&r);
}

/// Real air heated hard: the temperature must follow the tables, not a
/// constant heat capacity.
#[test]
fn hot_air_takes_more_heat() {
    let s = Settings {
        kind: "duct".into(),
        cells: 80,
        inlet: Inlet {
            total_pressure_pa: 10e5,
            total_temperature_k: 700.0,
            mass_flow_kg_s: Some(0.3),
            ..Inlet::default()
        },
        outlet_pressure_pa: 9e5,
        heat: vec![Heat {
            zone: Zone {
                centre_mm: [0.0, 0.0, 10.0],
                radius_mm: 30.0,
                length_mm: 60.0,
                ..Zone::default()
            },
            power_w: 285e3,
        }],
        ..Settings::default()
    };
    let (r, _) = go("burner", "box(200, 20, 20)", &s);
    near("mass flow", r.mass_in_kg_s, 0.3, 1e-3);
    // Enthalpy of air in the ideal-gas tables (Keenan and Kaye, as in
    // Cengel, A-17): 713.27 kJ/kg at 700 K, 1635.97 at 1500, 1757.57 at 1600.
    let h: f64 = 713.27 + 950.0;
    let t = 1500.0 + 100.0 * (h - 1635.97) / (1757.57 - 1635.97);
    near("temperature", r.total_temperature_out_k, t, 0.005);
    settled(&r);
}

/// The value of the pressure over that ahead on a line across the field.
fn sample(f: &Field, x: [f64; 3]) -> usize {
    let g = &f.flow;
    let i: [usize; 3] = std::array::from_fn(|k| {
        (((x[k] - g.origin[k] as f64) / g.cell as f64)
            .round()
            .max(0.0) as usize)
            .min(g.dims[k] - 1)
    });
    i[0] + g.dims[0] * (i[1] + g.dims[1] * i[2])
}

/// Mach 2 up a ramp of 15 degrees: shock at 45.34 degrees, pressure 2.195
/// times that ahead and Mach 1.446 behind (NACA report 1135).
#[test]
fn an_oblique_shock_on_a_wedge() {
    let s = Settings {
        kind: "duct".into(),
        cells: 110,
        inlet: Inlet {
            total_pressure_pa: 1e5 * 7.824,
            total_temperature_k: 300.0 * 1.8,
            mach: Some(2.0),
            ..Inlet::default()
        },
        outlet_pressure_pa: 1e4,
        ..textbook()
    };
    // Short enough for the shock to leave through the outlet: thrown back by
    // the roof it would turn into a normal shock that walks up the duct.
    let ramp = "polygon([[0, 0], [30, 0], [110, 21.4359], [110, 100], [0, 100]]).extrude(6)";
    let (r, f) = go("wedge", ramp, &s);
    for x in [60.0, 80.0, 100.0] {
        let floor = (x - 30.0) * 15f64.to_radians().tan();
        let on = sample(&f, [x, floor + 4.0, 3.0]);
        near(
            "pressure on the ramp",
            f.pressure_pa[on] as f64 / 1e5,
            2.1947,
            0.01,
        );
        near("Mach on the ramp", f.mach[on] as f64, 1.4457, 0.01);
    }
    // Where the pressure is halfway up, at two places along the shock.
    let shock = |x: f64| {
        let p = |y: f64| f.pressure_pa[sample(&f, [x, y, 3.0])] as f64;
        let mut y = 99.0;
        while p(y) < 1.6e5 {
            y -= 0.05;
        }
        y
    };
    let angle = ((shock(100.0) - shock(50.0)) / 50.0).atan().to_degrees();
    near("shock angle", angle, 45.344, 0.02);
    settled(&r);
}

/// Pressure coefficient on a cone and the angle of its shock, by integrating
/// the equation of Taylor and Maccoll from the shock to the surface.
fn cone(mach: f64, half_angle: f64) -> (f64, f64) {
    let shoot = |b: f64| -> (f64, f64, f64) {
        // Behind an oblique shock at angle b, speeds over the largest.
        let mn = mach * b.sin();
        let turn =
            (2.0 / b.tan() * (mn * mn - 1.0) / (mach * mach * (G + (2.0 * b).cos()) + 2.0)).atan();
        let m2 = ((1.0 + 0.2 * mn * mn) / (G * mn * mn - 0.2)).sqrt() / (b - turn).sin();
        let v = (1.0 + 5.0 / (m2 * m2)).powf(-0.5);
        let (mut r, mut t) = (v * (b - turn).cos(), -v * (b - turn).sin());
        let mut a = b;
        let d = -1e-5;
        let slope = |a: f64, r: f64, t: f64| {
            let k = 0.2 * (1.0 - r * r - t * t);
            (t, (t * t * r - k * (2.0 * r + t / a.tan())) / (k - t * t))
        };
        while t < 0.0 && a > 0.01 {
            let (r1, t1) = slope(a, r, t);
            let (r2, t2) = slope(a + 0.5 * d, r + 0.5 * d * r1, t + 0.5 * d * t1);
            r += d * r2;
            t += d * t2;
            a += d;
        }
        (a, r, mn)
    };
    let b = solve((1.0 / mach).asin() + 1e-4, 1.2, |b| half_angle - shoot(b).0);
    let (_, v, mn) = shoot(b);
    let m2 = 5.0 * v * v / (1.0 - v * v);
    let total = shock_loss(mn);
    let p = total * ((1.0 + 0.2 * mach * mach) / (1.0 + 0.2 * m2)).powf(3.5);
    ((p - 1.0) / (0.7 * mach * mach), b)
}

fn supersonic(mach: f64, cells: u32) -> Settings {
    Settings {
        speed: mach * (G * R * 288.15).sqrt(),
        cells,
        ..textbook()
    }
}

/// A cone of 15 degrees half angle at Mach 2, against Taylor and Maccoll.
#[test]
#[ignore = "about a minute"]
fn a_supersonic_cone() {
    let (cp, wave) = cone(2.0, 15f64.to_radians());
    println!(
        "Taylor and Maccoll: cp {cp:.4}, shock {:.2} degrees",
        wave.to_degrees()
    );
    let (r, f) = go(
        "cone",
        "cone(26.795, 0, 100).rotate(0, -90, 0)",
        &Settings {
            adapt: 1,
            ..supersonic(2.0, 64)
        },
    );
    // The point is at x = -100, the base at x = 0.
    let mut sum = 0.0;
    let mut n = 0.0;
    for x in [-60.0, -50.0, -40.0, -30.0] {
        for a in 0..8 {
            let a = a as f64 * 0.785 + 0.2;
            let d = (x + 100.0) * 15f64.to_radians().tan() + 1.5;
            sum += f.flow.data[sample(&f, [x, d * a.cos(), d * a.sin()])][3] as f64;
            n += 1.0;
        }
    }
    near("pressure on the cone", sum / n, cp, 0.03);
    // The strongest slope along a line outwards marks the shock.
    let shock = |x: f64| {
        let p = |y: f64| f.flow.data[sample(&f, [x, y, 0.3])][3] as f64;
        (100..700)
            .map(|i| i as f64 * 0.1)
            .max_by(|a, b| (p(a - 1.5) - p(a + 1.5)).total_cmp(&(p(b - 1.5) - p(b + 1.5))))
            .unwrap()
    };
    // Seen from the point, over several places: the picture's grid is 2 mm.
    let places = [-50.0, -40.0, -30.0, -20.0, -10.0];
    let angle = places
        .iter()
        .map(|x| (shock(*x) / (x + 100.0)).atan())
        .sum::<f64>()
        / places.len() as f64;
    near("shock angle", angle, wave, 0.06);
    settled(&r);
}

/// Distance of the bow shock from a sphere, against Billig's fit to
/// measurements, 0.143 radii times exp(3.24 / M^2).
#[test]
#[ignore = "about a minute"]
fn a_bow_shock_stands_off_a_sphere() {
    for mach in [2.0, 3.0] {
        let (r, f) = go(
            "sphere",
            "sphere(10)",
            &Settings {
                adapt: 2,
                picture: 8_000_000,
                ..supersonic(mach, 64)
            },
        );
        // The picture's points are the solver's own cells: the shock lies
        // where the pressure has made half its jump, between two of them.
        let g = &f.flow;
        assert!((g.cell as f64 - r.cell_mm).abs() < 1e-6, "{}", g.cell);
        let p = |x: f64| f.pressure_pa[sample(&f, [x, 0.0, 0.0])] as f64 / 101_325.0;
        let at = |i: usize| g.origin[0] as f64 + i as f64 * g.cell as f64;
        let half = 1.0 + 7.0 / 12.0 * (mach * mach - 1.0);
        let i = (0..).find(|i| p(at(i + 1)) > half).unwrap();
        let (a, b) = (p(at(i)), p(at(i + 1)));
        let nose = at(i) + (half - a) / (b - a) * g.cell as f64;
        near(
            "stand-off over radius",
            -(nose + 10.0) / 10.0,
            0.143 * (3.24 / (mach * mach)).exp(),
            0.1,
        );
        // The pressure where the air stops (Rayleigh's Pitot formula).
        let pitot = shock_loss(mach) * (1.0 + 0.2 * mach * mach).powf(3.5);
        near("stagnation pressure", p(-10.3), pitot, 0.03);
        println!("  drag {:.3}", r.cd);
    }
}

/// Slow oil-like flow in a narrow round pipe: friction factor times Reynolds
/// number is 64 (Hagen and Poiseuille).
#[test]
#[ignore = "about half a minute"]
fn laminar_flow_in_a_pipe() {
    // 0.05 mm across, so that air is viscous enough at a good speed.
    let mut pipe = mesh("cylinder(10, 200).rotate(0, 90, 0)");
    for v in &mut pipe.verts {
        *v = v.map(|x| x * 0.0025);
    }
    let s = Settings {
        kind: "duct".into(),
        cells: 160,
        inlet: Inlet {
            total_pressure_pa: 108e3,
            total_temperature_k: 300.0,
            ..Inlet::default()
        },
        outlet_pressure_pa: 101e3,
        friction: "laminar".into(),
        ..textbook()
    };
    let (r, _) = run(&pipe, &s, &AtomicBool::new(false), &|_, _, _| {}).unwrap();
    println!(
        "pipe: {} cells, {} steps, drop {:.1}, {:.1} s, y+ {:.1}",
        r.cells, r.steps, r.residual_drop, r.seconds, r.y_plus
    );
    let (f, re) = pipe_friction(&r, 0.05e-3);
    println!(
        "  Reynolds {re:.0} mach {:.3} {:.3} {} {:.4e} err {:.1e} {:?}",
        r.stations[80].mach,
        r.exit_mach,
        r.converged,
        r.mass_in_kg_s,
        r.mass_error,
        r.stations
            .iter()
            .step_by(16)
            .map(|s| s.pressure_pa as i32)
            .collect::<Vec<_>>()
    );
    near("friction factor times Re", f * re, 64.0, 0.05);
    settled(&r);
}

/// Darcy's friction factor over the last third of a round pipe, from the
/// momentum lost there, and the Reynolds number.
fn pipe_friction(r: &Report, d: f64) -> (f64, f64) {
    let n = r.stations.len();
    let (a, b) = (&r.stations[2 * n / 3], &r.stations[n - 6]);
    let area = std::f64::consts::FRAC_PI_4 * d * d;
    let m = r.mass_in_kg_s;
    let push = |s: &tessel::gas::Station| s.pressure_pa * area + s.mass_flow_kg_s * s.velocity_m_s;
    let mid = &r.stations[(2 * n / 3 + n - 6) / 2];
    let speed = m / area / (mid.pressure_pa / (R * mid.temperature_k));
    let length = (b.at_mm - a.at_mm).abs() * 1e-3;
    let stress = (push(a) - push(b)) / (std::f64::consts::PI * d * length);
    (
        8.0 * stress / (m / area * speed),
        m / area * d / Air::viscosity(mid.temperature_k),
    )
}

/// Turbulent flow in a smooth pipe at a Reynolds number near 300,000 against
/// Prandtl's friction law.
#[test]
#[ignore = "about a minute"]
fn turbulent_flow_in_a_pipe() {
    let s = Settings {
        kind: "duct".into(),
        cells: 600,
        inlet: Inlet {
            total_pressure_pa: 108e3,
            total_temperature_k: 300.0,
            ..Inlet::default()
        },
        outlet_pressure_pa: 101e3,
        friction: "turbulent".into(),
        ..textbook()
    };
    let (r, _) = go("rough", "cylinder(25, 1500).rotate(0, 90, 0)", &s);
    let (f, re) = pipe_friction(&r, 50e-3);
    let law = solve(0.005, 0.05, |f| {
        1.0 / f64::sqrt(f) - 2.0 * (re * f64::sqrt(f)).log10() + 0.8
    });
    println!("  Reynolds {re:.0}, y+ {:.0}", r.y_plus);
    near("friction factor", f, law, 0.1);
    settled(&r);
}

/// Friction of a turbulent layer at Mach 2 along the walls of a duct, on
/// average over the first metre, against the law of Prandtl and Schlichting
/// taken at Eckert's reference temperature.
#[test]
#[ignore = "about half a minute"]
fn friction_at_mach_2() {
    let feed = Inlet {
        total_pressure_pa: 1e5 * 7.824,
        total_temperature_k: 300.0 * 1.8,
        mach: Some(2.0),
        ..Inlet::default()
    };
    let s = Settings {
        kind: "duct".into(),
        cells: 200,
        inlet: feed,
        outlet_pressure_pa: 1e4,
        friction: "turbulent".into(),
        ..textbook()
    };
    let (r, _) = go("plate", "box(1000, 120, 120)", &s);
    // Straight walls: only friction pushes them along.
    let speed = 2.0 * (G * R * 300.0).sqrt();
    let (q, rho) = (0.7 * 1e5 * 4.0, 1e5 / (R * 300.0));
    let here = r.force_n[0] / (q * 0.48);
    // Reference temperature for a wall that takes no heat, recovery 0.89.
    let wall = 1.0 + 0.89 * 0.8;
    let t = 0.5 * (1.0 + wall) + 0.22 * 0.89 * 0.8;
    let re = rho / t * speed / Air::viscosity(300.0 * t);
    let law = 0.455 / re.log10().powf(2.58) / t;
    println!(
        "  Reynolds {re:.2e} at the reference temperature, y+ {:.0}",
        r.y_plus
    );
    near("friction coefficient", here, law, 0.15);
    settled(&r);
}

/// Drag of a sphere at high Reynolds number: Loth's fit to measurements (AIAA
/// Journal 46, 2008), as printed by Singh et al., arXiv 2012.04813. Its
/// constant in the first logarithm is 0.1, which makes it 1 for slow air.
fn loth(m: f64, re: f64) -> f64 {
    let c = if m <= 1.45 {
        5.0 / 3.0 + 2.0 / 3.0 * (3.0 * (m + 0.1).ln()).tanh()
    } else {
        2.044 + 0.2 * (-1.8 * (m / 1.5).ln().powi(2)).exp()
    };
    let g = if m < 0.89 {
        1.0 - 1.525 * m.powi(4)
    } else {
        0.0002 + 0.0008 * (12.77 * (m - 2.02)).tanh()
    };
    let h = 1.0 - 0.258 * c / (1.0 + 514.0 * g);
    24.0 / re * (1.0 + 0.15 * re.powf(0.687)) * h + 0.42 * c / (1.0 + 42500.0 * g / re.powf(1.16))
}

/// The drag of a sphere across the speed of sound. Below Mach 2 the air comes
/// off the real sphere where this solver does not see it, so there the drag is
/// 14 to 39% off, and the test is that the report knows not to stand behind it.
#[test]
#[ignore = "about three minutes"]
fn sphere_drag_across_the_speed_of_sound() {
    for mach in [0.8, 1.0, 1.2, 1.5, 2.0] {
        let mut s = supersonic(mach, 48);
        s.adapt = 1;
        s.friction = "turbulent".into();
        // Ten centimetres across: a Reynolds number of 2 to 5 million.
        let (r, _) = go("sphere", "sphere(50)", &s);
        let want = loth(mach, 1e5);
        println!(
            "  Mach {mach}: {:.3} against {want:.3}, {:+.0}%, {:.3} of it behind",
            r.cd,
            (r.cd / want - 1.0) * 100.0,
            r.cd_rear
        );
        assert!(r.converged);
        if stands(&r, "cd") {
            near("drag", r.cd, want, 0.1);
        } else {
            assert!(mach < 2.0, "{:?}", r.withheld);
        }
    }
}

/// A propeller as a disc in open air, against the momentum theory of Rankine
/// and Froude: half of the speed it adds is there already at the disc.
#[test]
#[ignore = "about half a minute"]
fn a_disc_in_the_open_makes_a_slipstream() {
    let push = 2000.0;
    let s = Settings {
        speed: 100.0,
        cells: 24,
        discs: vec![Disc {
            zone: Zone {
                radius_mm: 40.0,
                hub_mm: 10.0,
                length_mm: 6.0,
                ..Zone::default()
            },
            pressure_pa: Some(push),
            ..Disc::default()
        }],
        adapt: 0,
        ..textbook()
    };
    let (r, f) = go(
        "propeller",
        "cylinder(10, 60).rotate(0, 90, 0).move(-30, 0, 0)",
        &s,
    );
    let rho = 101_325.0 / (R * 288.15);
    let behind = (100.0f64.powi(2) + 2.0 * push / rho).sqrt();
    let at = f.flow.data[sample(&f, [60.0, 0.0, 24.0])][0] as f64 * 100.0;
    near("speed in the slipstream", at, behind, 0.02);
    let area = std::f64::consts::PI * (0.04f64.powi(2) - 0.01f64.powi(2));
    near(
        "power",
        r.disc_power_w,
        push * area * 0.5 * (100.0 + behind),
        0.03,
    );
    near("push", r.disc_force_n, push * area, 0.03);
    near("thrust", r.thrust_n, r.disc_force_n - r.drag_n, 1e-9);
    assert!(r.converged && !stands(&r, "exit_mach") && stands(&r, "disc_power_w"));
}

/// The same nozzle pointing down gives the same figures.
#[test]
fn every_direction_is_alike() {
    let along = go("nozzle, +x", NOZZLE, &nozzle(2e4, 80)).0;
    let turned = format!("let n = {{ {} }}; n.rotate(0, 90, 0)", NOZZLE.trim());
    let s = Settings {
        direction: "-z".into(),
        ..nozzle(2e4, 80)
    };
    let down = go("nozzle, -z", &turned, &s).0;
    near("mass flow", down.mass_in_kg_s, along.mass_in_kg_s, 1e-3);
    near("thrust", down.thrust_n, along.thrust_n, 1e-3);
    near("wall force", down.force_n[2], -along.force_n[0], 1e-2);
    near(
        "exit Mach",
        down.stations.last().unwrap().mach,
        along.stations.last().unwrap().mach,
        1e-3,
    );
}

/// Figures a run cannot stand behind, or does not have, are named.
#[test]
fn doubtful_figures_are_withheld() {
    // Far too few steps.
    let s = Settings {
        steps: 30,
        ..nozzle(2e4, 80)
    };
    let (r, _) = go("cut short", NOZZLE, &s);
    assert!(!r.converged && !r.settled);
    for name in [
        "thrust_n",
        "mass_in_kg_s",
        "exit_mach",
        "total_pressure_loss",
        "cd",
        "heat_w",
    ] {
        assert!(!stands(&r, name), "{name}: {:?}", r.withheld);
    }
    // Too few cells across the throat.
    let (r, _) = go("coarse", NOZZLE, &nozzle(2e4, 40));
    assert!(!stands(&r, "thrust_n"));
    // Nonsense is refused in words.
    let cube = mesh("box(10, 10, 10)");
    let refuse = |s: &Settings| {
        run(&cube, s, &AtomicBool::new(false), &|_, _, _| {})
            .err()
            .expect("refused")
    };
    for s in [
        Settings {
            direction: "up".into(),
            ..Settings::default()
        },
        Settings {
            speed: 0.0,
            ..Settings::default()
        },
        Settings {
            speed: 9000.0,
            ..Settings::default()
        },
        Settings {
            kind: "duct".into(),
            outlet_pressure_pa: 9e5,
            ..Settings::default()
        },
        Settings {
            discs: vec![Disc::default()],
            ..Settings::default()
        },
    ] {
        println!("  {}", refuse(&s));
    }
    // A ball has no flat ends.
    let ball = Settings {
        kind: "duct".into(),
        ..Settings::default()
    };
    assert!(
        run(
            &mesh("sphere(5)"),
            &ball,
            &AtomicBool::new(false),
            &|_, _, _| {}
        )
        .is_err()
    );
    // And a cancelled run ends.
    let e = run(
        &cube,
        &Settings::default(),
        &AtomicBool::new(true),
        &|_, _, _| {},
    );
    assert_eq!(e.err().unwrap(), "Cancelled.");
}

#[test]
fn settings_may_be_left_out() {
    let s: Settings = serde_json::from_str(
        r#"{"kind": "duct", "heat": [{"power_w": 5, "zone": {"radius_mm": 3}}]}"#,
    )
    .unwrap();
    assert_eq!((s.cells, s.heat[0].zone.length_mm), (64, 5.0));
}
