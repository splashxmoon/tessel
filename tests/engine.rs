//! The engine model against formulas, worked examples and published engines.
//!
//! Textbook: Cohen, Rogers and Saravanamuttoo, Gas Turbine Theory, 3rd
//! edition (Longman, 1987). It rounds as a slide rule does, so agreement to
//! half a percent is as good as can be asked.

use tessel::engine::cycle::{Report, design};
use tessel::engine::gas::{Gas, GasModel};
use tessel::engine::{Engine, Flight, Kind, Technology};

const LBF: f64 = 4.448_221_6;

#[track_caller]
fn near(what: &str, got: f64, want: f64, within: f64) {
    let off = got / want - 1.0;
    println!("{what}: {got:.5} against {want:.5} ({:+.2} %)", off * 100.0);
    assert!(off.abs() <= within, "{what}: {got} against {want}");
}

/// Every mass and power in must come out again, part by part and for the
/// whole engine, whose sum is made from the jets and the free air alone.
#[track_caller]
fn balanced(r: &Report) {
    assert!(r.balance.iter().any(|b| b.part == "whole engine"));
    for b in &r.balance {
        assert!((b.mass_in - b.mass_out).abs() < 1e-9 * b.mass_in, "{b:?}");
        let scale = b.power_in.abs().max(b.power_out.abs()).max(1e4 * b.mass_in);
        assert!((b.power_in - b.power_out).abs() < 1e-6 * scale, "{b:?}");
    }
    for s in &r.stations {
        assert!(s.total_temperature > 0.0 && s.total_pressure > 0.0, "{s:?}");
        assert!(s.total_temperature >= s.temperature - 1e-6, "{s:?}");
    }
}

fn lossless(kind: Kind) -> Engine {
    let mut e = Engine::new(kind);
    for k in [
        "intake_pressure",
        "fan_efficiency",
        "compressor_efficiency",
        "turbine_efficiency",
        "power_turbine_efficiency",
        "shaft_efficiency",
        "burner_efficiency",
        "burner_pressure",
        "nozzle_pressure",
        "diverging_nozzle",
    ] {
        e = e.with(k, 1.0);
    }
    e.with("vane_cooling", 0.0).with("rotor_cooling", 0.0)
}

#[test]
fn heat_capacity_of_air_matches_tables() {
    // Air tables (Keenan and Kaye, as in Cengel, table A-2): cp in J/kg K.
    let air = Gas::new(GasModel::Real, 0.0);
    for (t, cp) in [
        (300.0, 1005.0),
        (500.0, 1029.0),
        (800.0, 1099.0),
        (1000.0, 1142.0),
    ] {
        near(&format!("cp of air at {t} K"), air.cp(t), cp, 0.005);
    }
    near("R of air", air.r(), 287.05, 0.001);
    // The two fits meet at 1000 K, and heat and temperature undo each other.
    for f in [0.0, 0.03] {
        let g = Gas::new(GasModel::Real, f);
        assert!((g.h(1000.001) - g.h(999.999)).abs() < 20.0);
        assert!((g.phi(1000.001) - g.phi(999.999)).abs() < 0.02);
        for t in [220.0, 700.0, 1400.0] {
            assert!((g.t_of_h(g.h(t)) - t).abs() < 1e-4);
        }
    }
}

#[test]
fn an_ideal_turbojet_has_the_brayton_efficiency() {
    for (r, t4) in [(4.0, 1100.0), (12.0, 1400.0), (30.0, 1700.0)] {
        let mut e = lossless(Kind::Turbojet)
            .with("mass_flow", 10.0)
            .with("pressure_ratio", r)
            .with("turbine_inlet", t4);
        e.gas = GasModel::AirStandard;
        let d = design(&e, &Flight::STATIC).unwrap();
        near(
            &format!("ideal efficiency at {r}:1"),
            d.thermal_efficiency,
            1.0 - r.powf(-1.0 / 3.5),
            1e-6,
        );
    }
}

#[test]
fn an_ideal_ramjet_has_the_ram_efficiency() {
    let mut e = lossless(Kind::Ramjet)
        .with("mass_flow", 10.0)
        .with("turbine_inlet", 2000.0);
    e.gas = GasModel::AirStandard;
    // Below the speed of sound, where no shock takes its share.
    let f = Flight::at(5000.0, 0.95, 0.0).unwrap();
    let d = design(&e, &f).unwrap();
    let ram = 1.0 + 0.2 * 0.95 * 0.95;
    near("ideal ramjet", d.thermal_efficiency, 1.0 - 1.0 / ram, 1e-6);
    // And its jet leaves at the Mach number it flies at.
    near("ideal ramjet's jet", d.jets[0].mach, 0.95, 1e-6);
}

#[test]
fn textbook_turbojet() {
    let mut e = Engine::new(Kind::Turbojet);
    e.gas = GasModel::Textbook;
    for (k, v) in [
        ("mass_flow", 1.0),
        ("pressure_ratio", 8.0),
        ("turbine_inlet", 1200.0),
        ("compressor_efficiency", 0.87),
        ("turbine_efficiency", 0.90),
        ("polytropic", 0.0),
        ("intake_efficiency", 0.93),
        ("intake_pressure", 1.0),
        ("nozzle_efficiency", 0.95),
        ("nozzle_pressure", 1.0),
        ("shaft_efficiency", 0.99),
        ("burner_efficiency", 0.98),
        ("burner_pressure", 0.96),
        ("vane_cooling", 0.0),
        ("rotor_cooling", 0.0),
    ] {
        e = e.with(k, v);
    }
    let f = Flight {
        pressure: 54_050.0,
        temperature: 255.7,
        mach: 270.0 / (1.4f64 * 1005.0 / 3.5 * 255.7).sqrt(),
    };
    let r = design(&e, &f).unwrap();
    near(
        "T02",
        r.station("3").unwrap().total_temperature,
        564.5,
        0.002,
    );
    near(
        "T04",
        r.station("5").unwrap().total_temperature,
        959.0,
        0.002,
    );
    near(
        "P04",
        r.station("5").unwrap().total_pressure,
        2.327e5,
        0.005,
    );
    near("jet speed", r.jets[0].speed, 560.8, 0.003);
    assert!(r.jets[0].choked);
    near("specific thrust", r.specific_thrust, 525.0, 0.005);
    near("sfc, kg/h N", r.fuel_flow / r.thrust * 3600.0, 0.122, 0.015);
}

#[test]
fn textbook_turbofan() {
    let mut e = Engine::new(Kind::Turbofan);
    e.gas = GasModel::Textbook;
    for (k, v) in [
        ("mass_flow", 115.0),
        ("pressure_ratio", 19.0),
        ("fan_pressure_ratio", 1.65),
        ("bypass_ratio", 3.0),
        ("turbine_inlet", 1300.0),
        ("fan_efficiency", 0.90),
        ("compressor_efficiency", 0.90),
        ("turbine_efficiency", 0.90),
        ("power_turbine_efficiency", 0.90),
        ("intake_pressure", 1.0),
        ("nozzle_efficiency", 0.95),
        ("nozzle_pressure", 1.0),
        ("shaft_efficiency", 0.99),
        ("burner_efficiency", 0.99),
        ("burner_pressure", 17.75 / 19.0),
        ("vane_cooling", 0.0),
        ("rotor_cooling", 0.0),
    ] {
        e = e.with(k, v);
    }
    let f = Flight {
        pressure: 1e5,
        temperature: 288.0,
        mach: 0.0,
    };
    let r = design(&e, &f).unwrap();
    near(
        "T03",
        r.station("3").unwrap().total_temperature,
        734.0,
        0.002,
    );
    near(
        "T06",
        r.station("5").unwrap().total_temperature,
        773.7,
        0.002,
    );
    near("P06", r.station("5").unwrap().total_pressure, 1.78e5, 0.005);
    near("cold thrust", r.jets[1].gross_thrust, 25_300.0, 0.005);
    near("hot thrust", r.jets[0].gross_thrust, 13_700.0, 0.01);
    near("thrust", r.thrust, 39_000.0, 0.005);
    near("fuel, kg/h", r.fuel_flow * 3600.0, 1683.2, 0.015);
}

/// Jane's 1974-75: 170 lb/s, 13.5:1, 1710 F, 11,870 lbf at 0.84 lb/lbf h dry
/// and 17,900 lbf at 1.965 with the afterburner. The -17 is a mid-1960s
/// engine, so its parts are taken from the 1965-85 column.
fn j79() -> Engine {
    Engine::new(Kind::Turbojet)
        .of(Technology::From1965)
        .with("mass_flow", 170.0 * 0.453_592)
        .with("pressure_ratio", 13.5)
        .with("turbine_inlet", 1205.4)
        // Ratings are taken on a test bed, behind a bellmouth.
        .with("intake_pressure", 1.0)
}

#[test]
fn j79_against_janes() {
    let dry = design(&j79(), &Flight::STATIC).unwrap();
    balanced(&dry);
    near("J79 dry thrust, lbf", dry.thrust / LBF, 11_870.0, 0.12);
    near("J79 dry sfc", dry.sfc_lb_lbf_h.unwrap(), 0.84, 0.12);
    // Its afterburner temperature is not published: burn to the published
    // gain in thrust, and see whether the fuel is right.
    let wet = |t: f64| {
        let e = j79().with("afterburner", t).with("diverging_nozzle", 1.0);
        design(&e, &Flight::STATIC).unwrap()
    };
    let t = solve(1300.0, 2200.0, |t| {
        wet(t).thrust / dry.thrust - 17_900.0 / 11_870.0
    });
    println!("J79 afterburner: {t:.0} K");
    balanced(&wet(t));
    near("J79 lit sfc", wet(t).sfc_lb_lbf_h.unwrap(), 1.965, 0.12);
}

/// Where a rising `f` crosses zero.
fn solve(mut lo: f64, mut hi: f64, f: impl Fn(f64) -> f64) -> f64 {
    for _ in 0..50 {
        let m = (lo + hi) / 2.0;
        if f(m) < 0.0 {
            lo = m;
        } else {
            hi = m;
        }
    }
    (lo + hi) / 2.0
}

/// Take-off at sea level. Combustor entry (28.50 bar, 47.47 kg/s, fuel to air
/// 0.026) from Aerospace 2024, 11, 22, table A1; bypass ratio 5.1 and
/// 27,300 lbf from CFM's ratings; fuel 1.284 kg/s from the ICAO emissions
/// databank as quoted in KTH diva2:1932163, table 2. The fan's pressure ratio
/// is not published: 1.65 is assumed, as for other engines of its bypass.
#[test]
fn cfm56_against_its_ratings() {
    let engine = |t4: f64, w: f64| {
        let e = Engine::new(Kind::Turbofan)
            .of(Technology::From1985)
            .with("mass_flow", w)
            .with("pressure_ratio", 28.50 / 1.013_25)
            .with("fan_pressure_ratio", 1.65)
            .with("bypass_ratio", 5.1)
            .with("turbine_inlet", t4)
            .with("intake_pressure", 1.0);
        design(&e, &Flight::STATIC).unwrap()
    };
    let ratio = |r: &Report| r.station("4").unwrap().fuel_air_ratio;
    let t4 = solve(1300.0, 2000.0, |t| ratio(&engine(t, 300.0)) - 0.026);
    let burner = |r: &Report| r.station("4").unwrap().mass_flow / (1.0 + ratio(r));
    let w = solve(100.0, 600.0, |w| burner(&engine(t4, w)) - 47.47);
    let r = engine(t4, w);
    println!("CFM56-7B27: {t4:.0} K, {w:.0} kg/s");
    balanced(&r);
    near(
        "CFM56 combustor entry, K",
        r.station("3").unwrap().total_temperature,
        795.0,
        0.05,
    );
    near("CFM56 thrust", r.thrust, 27_300.0 * LBF, 0.12);
    near("CFM56 fuel", r.fuel_flow, 1.284, 0.12);
    near("CFM56 sfc, g/kN s", r.sfc.unwrap(), 1284.0 / 121.44, 0.12);
}

/// AMT Netherlands' manual: 230 N, 4:1, 450 g/s, 700 C exhaust, 640 g/min.
/// Its fuel comes out a fifth low, which is a known gap, not a pass: the test
/// holds it to a quarter so that it cannot quietly grow.
#[test]
fn amt_olympus_against_its_manual() {
    let engine = |t4: f64| {
        let e = Engine::new(Kind::Turbojet)
            .of(Technology::Hobby)
            .with("mass_flow", 0.45)
            .with("pressure_ratio", 4.0)
            .with("turbine_inlet", t4)
            .with("intake_pressure", 1.0);
        design(&e, &Flight::STATIC).unwrap()
    };
    let exhaust = |r: &Report| r.station("5").unwrap().total_temperature;
    let t4 = solve(800.0, 1500.0, |t| exhaust(&engine(t)) - 973.15);
    let r = engine(t4);
    println!("Olympus HP: {t4:.0} K");
    balanced(&r);
    near("Olympus thrust", r.thrust, 230.0, 0.12);
    near("Olympus fuel, g/min", r.fuel_flow * 6e4, 640.0, 0.25);
}

mod rows {
    use super::*;
    use tessel::engine::rows::{Blades, Impeller, Inflow, Stage};

    fn air(flow: f64, t: f64, p: f64, model: GasModel, burnt: f64) -> Inflow {
        Inflow {
            gas: Gas::new(model, burnt),
            flow,
            temperature: t,
            pressure: p,
            whirl: 0.0,
        }
    }

    #[test]
    fn textbook_axial_compressor_stage() {
        let mut b = Blades {
            blades: 37.0,
            hub_in: 113.1,
            tip_in: 226.2,
            hub_out: 116.0,
            tip_out: 223.4,
            angle_in: 60.64,
            angle_out: 51.67,
            chord: 38.0,
            gap: 0.0,
            flow_angles: true,
            loss: None,
        };
        // The book holds the axial speed at 150 m/s; find the exit that does.
        let i = air(20.0, 288.0, 1.01e5, GasModel::Textbook, 0.0);
        let run = |b: Blades| {
            Stage::Axial {
                rotor: b,
                stator: None,
            }
            .run("first", &i, 15_000.0, 0.98)
            .unwrap()
        };
        for k in 0..400 {
            let half = 56.6 - f64::from(k) * 0.05;
            (b.hub_out, b.tip_out) = (169.65 - half, 169.65 + half);
            if run(b).exit.axial > 150.0 {
                break;
            }
        }
        let r = run(b);
        near("axial speed", r.entry.axial, 150.0, 0.005);
        near("relative angle in", r.entry.relative_angle, 60.64, 0.003);
        // The book prints 1.165 from a speed of sound of 331.0 m/s, but the
        // root it takes, of 1.4 x 287 x 276.8, is 333.5.
        near("tip Mach number", r.tip_mach, 385.7 / 333.5, 0.005);
        near("temperature rise", r.temperature_out - 288.0, 20.0, 0.01);
        near("angle out", r.exit.flow_angle, 27.14, 0.01);
        near("de Haller", r.de_haller.unwrap(), 0.790, 0.005);
        near("pressure ratio", r.pressure_ratio, 1.236, 0.02);
    }

    #[test]
    fn textbook_centrifugal_compressor() {
        let s = Stage::Centrifugal(Impeller {
            blades: 17.0,
            hub: 75.0,
            eye: 150.0,
            rim: 250.0,
            width: 17.6,
            angle_in: 62.0,
            backsweep: 0.0,
            gap: 0.0,
            slip: Some(0.9),
            power_input: Some(1.04),
            efficiency: Some(0.78),
        });
        let i = air(9.0, 295.0, 1.1e5, GasModel::Textbook, 0.0);
        let r = s.run("impeller", &i, 290.0 * 60.0, 1.0).unwrap();
        near("speed into the eye", r.entry.axial, 143.0, 0.01);
        near("temperature rise", r.temperature_out - 295.0, 193.0, 0.003);
        near("pressure ratio", r.pressure_ratio, 4.23, 0.005);
        near("power", 9.0 * r.work, 1746e3, 0.003);
        near("eye Mach number", r.tip_mach, 0.91, 0.01);
        near("whirl at the rim", r.exit.whirl, 410.0, 0.003);
        let mut own = s;
        if let Stage::Centrifugal(m) = &mut own {
            m.slip = None;
            m.power_input = None;
            m.efficiency = None;
            m.gap = 0.4;
        }
        // From geometry alone, with none of the book's own figures: the
        // book's slip and power input stand in for losses put in by hand.
        let r = own.run("impeller", &i, 290.0 * 60.0, 1.0).unwrap();
        near("impeller by itself, ratio", r.pressure_ratio, 4.23, 0.12);
    }

    #[test]
    fn textbook_turbine_stage() {
        let ring = |a: f64| {
            let h = a / (2.0 * std::f64::consts::PI * 0.21645) * 500.0;
            (216.45 - h, 216.45 + h)
        };
        let stage = |two: f64, three: f64| {
            let ((h1, t1), (h2, t2), (h3, t3)) = (ring(0.0626), ring(two), ring(three));
            let vanes = Blades {
                blades: 40.0,
                hub_in: h1,
                tip_in: t1,
                hub_out: h2,
                tip_out: t2,
                angle_in: 0.0,
                angle_out: 58.38,
                chord: 30.0,
                gap: 0.0,
                flow_angles: true,
                loss: Some(0.05),
            };
            let rotor = Blades {
                blades: 71.0,
                hub_in: h2,
                tip_in: t2,
                hub_out: h3,
                tip_out: t3,
                angle_in: 20.48,
                angle_out: 54.95,
                chord: 23.0,
                gap: 0.0,
                flow_angles: true,
                loss: Some(0.092),
            };
            (vanes, rotor)
        };
        let i = air(20.0, 1100.0, 4e5, GasModel::Textbook, 0.02);
        let run = |two: f64, three: f64| {
            let (vanes, rotor) = stage(two, three);
            Stage::Turbine { vanes, rotor }
                .run("turbine", &i, 15_000.0, 1.0)
                .unwrap()
        };
        // The book sets 272 m/s along the axis and works out the areas; near
        // the speed of sound its rounded areas would not give 272 back.
        let find = |slow: &dyn Fn(f64) -> bool| {
            let (mut lo, mut hi) = (0.07, 0.14);
            for _ in 0..40 {
                let m = (lo + hi) / 2.0;
                if slow(m) { hi = m } else { lo = m }
            }
            lo
        };
        let two = find(&|a| run(a, 0.14).entry.axial < 272.0);
        let three = find(&|a| run(two, a).exit.axial < 272.0);
        near("area behind the vanes", two, 0.0833, 0.01);
        near("area behind the rotor", three, 0.1047, 0.01);
        let (vanes, rotor) = stage(two, three);
        let r = run(two, three);
        near("vane exit speed", r.entry.absolute, 519.0, 0.01);
        near("blade entry angle", r.entry.relative_angle, 20.48, 0.03);
        near("temperature drop", 1100.0 - r.temperature_out, 145.0, 0.015);
        near("pressure ratio", r.pressure_ratio, 1.873, 0.015);
        near("efficiency", r.efficiency, 0.90, 0.015);
        near("reaction", r.reaction, 0.421, 0.03);
        near("swirl left", r.exit.flow_angle, 10.0, 0.1);
        let own = Stage::Turbine {
            vanes: Blades {
                loss: None,
                ..vanes
            },
            rotor: Blades {
                loss: None,
                gap: 0.6,
                ..rotor
            },
        };
        let o = own.run("turbine", &i, 15_000.0, 1.0).unwrap();
        println!("own: {:.3} {:?} {:?}", o.efficiency, o.losses, o.warnings);
    }
}

mod reading {
    use super::*;
    use std::fmt::Write;
    use tessel::engine::rows::{Impeller, Stage};
    use tessel::engine::{From, Point, read, run};
    use tessel::mesh::Mesh;
    use tessel::script::{Model, build_simple};

    fn build(src: &str) -> Model {
        build_simple(src).unwrap_or_else(|e| panic!("{src}: {e}"))
    }
    fn parts(m: &Model) -> Vec<(String, &Mesh)> {
        m.parts.iter().map(|p| (p.name.clone(), &p.mesh)).collect()
    }
    #[track_caller]
    fn close(what: &str, got: f64, want: f64, within: f64) {
        println!("{what}: {got:.3} against {want:.3}");
        assert!((got - want).abs() <= within, "{what}: {got} against {want}");
    }

    /// A blade standing out along x from `root` to `tip`: its middle line
    /// starts at `inn` degrees from the z axis and ends at `out`, both
    /// positive towards +y.
    fn blade(inn: f64, out: f64, deep: f64, thick: f64, root: f64, tip: f64) -> String {
        let (a, b) = (inn.to_radians().tan(), out.to_radians().tan());
        let mut sides = [Vec::new(), Vec::new()];
        for k in 0..=24 {
            let t = f64::from(k) / 24.0;
            let z = t * deep;
            let u = deep * (a * t + (b - a) * t * t / 2.0);
            let lean = a + (b - a) * t;
            let l = lean.hypot(1.0);
            // Thin at both ends, thickest in the middle.
            let half = thick * (0.15 + 0.85 * 4.0 * t * (1.0 - t)) / 2.0;
            sides[0].push([u + half / l, z - half * lean / l]);
            sides[1].push([u - half / l, z + half * lean / l]);
        }
        sides[1].reverse();
        let mut s = String::from("polygon([");
        for p in sides.concat() {
            write!(s, "[{:.5}, {:.5}],", p[0], p[1]).unwrap();
        }
        write!(
            s,
            "]).extrude({}).rotate(90, 0, 90).move({root}, 0, 0)",
            tip - root
        )
        .unwrap();
        s
    }

    /// The angle a flat blade shows on the cylinder of radius `r` that cuts
    /// it, where it stands `u` to the side: y = r sin(t), so r dt = dy / cos(t).
    fn unrolled(angle: f64, u: f64, r: f64) -> f64 {
        let slope = angle.to_radians().tan() / (1.0 - (u / r).powi(2)).sqrt();
        slope.atan().to_degrees()
    }

    #[test]
    fn a_propeller_gives_back_its_own_numbers() {
        // Blows down, so the air goes to -z. The angle at half height is
        // from the plane of rotation; the blade's own is from the axis.
        for (code, inn, out) in [("0010", 0.0, 0.0), ("4412", 11.31, -7.59)] {
            let m = build(&format!(
                r#"part("fan", propeller([[10, 20, 35], [15, 20, 35], [60, 20, 35]], 7, 15, 30, "{code}") & cylinder(60, 60).move(0, 0, -30));"#
            ));
            let e = read(&parts(&m), [0.0, 0.0, -1.0], [0.0; 3]).unwrap();
            assert_eq!(e.kind, Kind::ElectricFan);
            let Stage::Axial { rotor: b, .. } = &e.rows[0].stage else {
                panic!()
            };
            assert_eq!(b.blades, 7.0);
            close("hub", b.hub_in, 15.0, 0.3);
            close("tip", b.tip_in, 60.0, 0.3);
            close("tip out", b.tip_out, 60.0, 0.3);
            close("chord", b.chord, 20.0, 0.3);
            // A quarter of the chord lies ahead of the line the blade stands on.
            let side = 20.0 * 55.0f64.to_radians().sin();
            let (ahead, behind) = (0.25 * side, 0.75 * side);
            close(
                "angle in",
                b.angle_in,
                unrolled(55.0 + inn, ahead, 37.5),
                1.0,
            );
            close(
                "angle out",
                b.angle_out,
                unrolled(55.0 + out, behind, 37.5),
                1.0,
            );
            assert!(e.rows[0].from == From::Measured && !e.rows[0].assumed.is_empty());
        }
    }

    #[test]
    fn both_ways_along_the_axis_and_off_centre() {
        let m = build(&format!(
            r#"part("fan", (cylinder(20, 12) + {}.move(0, 0, 2).around(11) & cylinder(45, 12)).rotate(0, 90, 0).move(5, 40, -30));"#,
            blade(-60.0, -45.0, 8.0, 1.2, 18.0, 45.0)
        ));
        let e = read(&parts(&m), [2.0, 0.0, 0.0], [0.0, 40.0, -30.0]).unwrap();
        let Stage::Axial { rotor: b, .. } = &e.rows[0].stage else {
            panic!()
        };
        assert_eq!(b.blades, 11.0);
        close("hub", b.hub_in, 20.0, 0.1);
        close("tip", b.tip_out, 45.0, 0.15);
        // The middle line moves this far sideways from front to back.
        let u = 8.0 * (60.0f64.to_radians().tan() + 1.0) / 2.0;
        let out = unrolled(45.0, u, 32.5);
        close("angle in", b.angle_in, 60.0, 1.0);
        close("angle out", b.angle_out, out, 1.0);
        // Backwards, front and back change places.
        let e = read(&parts(&m), [-1.0, 0.0, 0.0], [0.0, 40.0, -30.0]).unwrap();
        let Stage::Axial { rotor: b, .. } = &e.rows[0].stage else {
            panic!()
        };
        close("angle in, backwards", b.angle_in, out, 1.0);
        close("angle out, backwards", b.angle_out, 60.0, 1.0);
    }

    #[test]
    fn a_ducted_fan_is_read_and_run() {
        // Blades set for air at 60 degrees, turning it to 48; vanes behind.
        let m = build(&format!(
            r#"
part("fan", cylinder(16, 14) + ({rotor}.move(0, 0, 2).around(9) & cylinder(34.6, 14)));
part("stator", cylinder(16, 14).move(0, 0, 18) + {vanes}.move(0, 0, 20).around(7) + tube(38, 35, 14).move(0, 0, 18));
part("duct", tube(38, 35, 18));
"#,
            // The blades lead with their front edge, so lean against the turn.
            rotor = blade(-62.0, -50.0, 9.0, 1.2, 14.0, 37.0),
            vanes = blade(28.0, 0.0, 10.0, 1.0, 14.0, 36.0),
        ));
        let e = read(&parts(&m), [0.0, 0.0, 1.0], [0.0; 3]).unwrap();
        assert_eq!(e.kind, Kind::ElectricFan);
        let r = run(&e, &Point::default()).unwrap();
        assert_eq!(r.rows.len(), 1);
        assert!(r.fuel_kg_s.is_none() && r.electric_power_w.unwrap() > 0.0);
        assert!(r.thrust_n > 1.0 && r.thrust_n < 60.0);
        for k in ["fan_pressure_ratio", "mass_flow"] {
            assert!(r.assumed.iter().any(|a| a.starts_with(k)), "{k}");
        }
    }

    #[test]
    fn what_is_no_engine_is_refused_with_a_reason() {
        let up = [0.0, 0.0, 1.0];
        let no = |src: &str, axis: [f64; 3], centre: [f64; 3]| {
            let m = build(src);
            match read(&parts(&m), axis, centre) {
                Err(why) => println!("{src}: {why}"),
                Ok(e) => {
                    let why = run(&e, &Point::default()).expect_err(src);
                    println!("{src}: read, but: {why}");
                }
            }
        };
        assert!(read(&[], up, [0.0; 3]).is_err());
        no(r#"part("compressor", cylinder(10, 20));"#, up, [0.0; 3]);
        no(r#"part("turbine", box(10, 10, 10));"#, up, [0.0; 3]);
        no(r#"part("bracket", box(10, 10, 10));"#, up, [0.0; 3]);
        no(r#"part("fan", sphere(9));"#, up, [0.0; 3]);
        let fan = r#"part("fan", propeller([[10, 20, 35], [60, 20, 35]], 7, 15, 30, "0010"));"#;
        no(fan, [0.0; 3], [0.0; 3]);
        no(fan, [f64::NAN, 0.0, 1.0], [0.0; 3]);
        no(fan, [1.0, 0.0, 0.0], [0.0; 3]);
        no(fan, up, [500.0, 0.0, 0.0]);
        // One blade is not a ring.
        no(
            r#"part("fan", cylinder(10, 20) + box(40, 2, 10).move(20, 0, 5));"#,
            up,
            [0.0; 3],
        );
    }

    const LEAN: f64 = 60.0;
    const SWEEP: f64 = 30.0;

    /// A hobby turbojet about z, the air going up: impeller of 12 blades,
    /// vanes, turbine, nozzle with a cone in it.
    fn turbojet() -> String {
        let deep = 26.0;
        let twist = (LEAN.to_radians().tan() / 24.0 * deep).to_degrees();
        let mut spiral = [Vec::new(), Vec::new()];
        for k in 0..=40 {
            let r = 4.0 + 40.0 * f64::from(k) / 40.0;
            let at = SWEEP.to_radians().tan() * (r / 4.0f64).ln();
            for (side, s) in [(0, 0.5), (1, -0.5)] {
                let a = at + s / r;
                spiral[side].push(format!("[{:.5}, {:.5}]", r * a.cos(), r * a.sin()));
            }
        }
        spiral[0].reverse();
        let outline = spiral.concat().join(",");
        format!(
            r#"
let passage = polygon([[5, 0], [24, 0], [24, 5], [26, 11], [31, 16], [36, 17.6], [42, 18], [42, 22], [30, 21], [18, 17], [10, 9], [8, 0]]).revolve();
let body = polygon([[0, 0], [8, 0], [10, 9], [18, 17], [30, 21], [42, 22], [42, 25], [0, 25]]).revolve();
part("impeller", body + (polygon([{outline}]).extrude({deep}, {twist}, 1).around(12) & passage));
part("combustor", tube(44, 42, 60).move(0, 0, 30));
part("turbine vanes", tube(42, 36, 9).move(0, 0, 99) + cylinder(22, 9).move(0, 0, 99) + {vanes}.move(0, 0, 100).around(15));
part("turbine", cylinder(23, 9).move(0, 0, 111) + ({rotor}.move(0, 0, 112).around(23) & cylinder(35, 9).move(0, 0, 111)));
part("casing", tube(42, 35.5, 12).move(0, 0, 109));
part("nozzle", polygon([[35, 0], [36, 0], [30, 40], [29, 40]]).revolve().move(0, 0, 125));
part("tail cone", cone(20, 5, 45).move(0, 0, 125));
"#,
            vanes = blade(0.0, -62.0, 7.0, 1.0, 21.0, 37.0),
            // Hollow towards the gas it is hit by, leaving against its turn.
            rotor = blade(-25.0, 57.0, 7.0, 1.0, 22.0, 35.0),
        )
    }

    #[test]
    fn a_whole_turbojet_is_read_and_run() {
        let m = build(&turbojet());
        // Even when told the axis the wrong way round.
        let e = read(&parts(&m), [0.0, 0.0, -1.0], [0.0; 3]).unwrap();
        assert_eq!(e.kind, Kind::Turbojet);
        assert_eq!(e.technology, Technology::Hobby);
        let Stage::Centrifugal(i) = &e.rows[0].stage else {
            panic!()
        };
        let i: &Impeller = i;
        assert_eq!(i.blades, 12.0);
        close("eye hub", i.hub, 8.0, 0.5);
        close("eye", i.eye, 24.0, 0.2);
        close("rim", i.rim, 42.0, 0.1);
        close("rim width", i.width, 4.0, 0.25);
        close("lean at the eye", i.angle_in, LEAN, 2.0);
        close("backsweep", i.backsweep, SWEEP, 2.0);
        let Stage::Turbine { vanes, rotor } = &e.rows[1].stage else {
            panic!()
        };
        assert_eq!((vanes.blades, rotor.blades), (15.0, 23.0));
        close("vane angle in", vanes.angle_in, 0.0, 2.0);
        let u = 7.0 * 62.0f64.to_radians().tan() / 2.0;
        close(
            "vane angle out",
            vanes.angle_out,
            unrolled(62.0, u, 29.0),
            2.0,
        );
        close("vane hub", vanes.hub_out, 22.0, 0.2);
        close("vane tip", vanes.tip_out, 36.0, 0.2);
        close("blade angle in", rotor.angle_in, 25.0, 2.0);
        let u = 7.0 * (57.0f64.to_radians().tan() - 25.0f64.to_radians().tan()) / 2.0;
        close(
            "blade angle out",
            rotor.angle_out,
            unrolled(57.0, u, 29.0),
            2.0,
        );
        close("blade hub", rotor.hub_in, 23.0, 0.2);
        close("tip gap", rotor.gap, 0.5, 0.1);
        // The nozzle's smallest opening, with the cone in it.
        let tight = (0..=400)
            .map(|k| {
                let z = f64::from(k) / 10.0;
                std::f64::consts::PI * ((35.0 - 0.15 * z).powi(2) - (20.0 - z / 3.0).powi(2))
            })
            .fold(f64::MAX, f64::min);
        near("nozzle opening", e.inputs["area_9"].value, tight, 0.02);
        assert!(e.inputs["area_9"].from == From::Measured);
        // The impeller and the turbine are drawn turning the same way.
        assert!(e.notes.is_empty(), "{:?}", e.notes);
        for k in ["mass_flow", "pressure_ratio", "rpm"] {
            assert!(e.inputs[k].from == From::Assumed, "{k}");
        }
        let r = run(&e, &Point::default()).unwrap();
        assert!(r.thrust_n > 0.0 && r.rows.len() == 2);
        assert!(r.assumed.iter().any(|a| a.starts_with("rpm ")));
        assert!(r.assumed.iter().any(|a| a.starts_with("turbine_inlet ")));
        assert!(r.assumed.contains(&"turbine: made of Inconel 713C".into()));
        // A person who knows the speed changes what follows from it.
        let slow = e.clone().with("rpm", 0.7 * e.inputs["rpm"].value);
        let s = run(&slow, &Point::default()).unwrap();
        assert!(s.mass_flow_kg_s < 0.8 * r.mass_flow_kg_s);
        assert!(!s.assumed.iter().any(|a| a.starts_with("rpm ")));
    }
}

mod running {
    use super::*;
    use tessel::engine::matching::{Built, Throttle};
    use tessel::engine::rows::{Blades, Fitted, Role, Stage};
    use tessel::engine::{From, Point, line, run};

    /// One ordinary engine of every kind, with where it flies.
    fn each() -> Vec<(&'static str, Engine, Flight)> {
        let still = Flight::STATIC;
        let e = |k: Kind, inputs: &[(&str, f64)]| {
            inputs
                .iter()
                .fold(Engine::new(k), |e, (n, v)| e.with(n, *v))
        };
        let core = [
            ("mass_flow", 60.0),
            ("pressure_ratio", 14.0),
            ("turbine_inlet", 1450.0),
            ("rpm", 9000.0),
        ];
        let jet = e(Kind::Turbojet, &core);
        let fan = [
            ("fan_pressure_ratio", 1.7),
            ("bypass_ratio", 5.0),
            ("mass_flow", 300.0),
            ("fan_rpm", 5000.0),
        ];
        let mut turbofan = e(Kind::Turbofan, &core);
        for (k, v) in fan {
            turbofan = turbofan.with(k, v);
        }
        let mixed = e(Kind::MixedTurbofan, &core)
            .with("pressure_ratio", 24.0)
            .with("turbine_inlet", 1650.0)
            .with("fan_pressure_ratio", 3.6)
            .with("bypass_ratio", 0.6);
        vec![
            ("turbojet", jet.clone(), still),
            ("afterburner", jet.with("afterburner", 1900.0), still),
            ("turbofan", turbofan, still),
            ("mixed turbofan", mixed.clone(), still),
            (
                "mixed turbofan, afterburner",
                mixed
                    .with("afterburner", 2000.0)
                    .with("fan_pressure_ratio", 3.2)
                    .with("bypass_ratio", 0.4),
                Flight::at(9000.0, 1.6, 0.0).unwrap(),
            ),
            (
                "turboprop",
                e(Kind::Turboprop, &core)
                    .with("mass_flow", 8.0)
                    .with("propeller_diameter", 3.6),
                Flight::at(5000.0, 0.45, 0.0).unwrap(),
            ),
            (
                "turboshaft",
                e(Kind::Turboprop, &core).with("mass_flow", 5.0),
                still,
            ),
            (
                "ramjet",
                Engine::new(Kind::Ramjet)
                    .with("mass_flow", 20.0)
                    .with("turbine_inlet", 2000.0),
                Flight::at(12_000.0, 2.5, 0.0).unwrap(),
            ),
            (
                "electric fan",
                Engine::new(Kind::ElectricFan)
                    .of(Technology::Hobby)
                    .with("mass_flow", 0.5)
                    .with("fan_power", 2000.0)
                    .with("rpm", 35_000.0),
                still,
            ),
        ]
    }

    #[test]
    fn mass_and_power_balance_in_every_kind() {
        for (name, e, f) in each() {
            let r = design(&e, &f).unwrap_or_else(|x| panic!("{name}: {x}"));
            println!(
                "{name}: {:.0} N, {:.1} kW, {:.4} kg/s, {:?} lb/lbf h, thermal {:.3}, propulsive {:.3}",
                r.thrust,
                r.shaft_power / 1000.0,
                r.fuel_flow,
                r.sfc_lb_lbf_h,
                r.thermal_efficiency,
                r.propulsive_efficiency
            );
            balanced(&r);
            assert!(r.thrust > 0.0, "{name}");
            assert!((0.0..1.0).contains(&r.thermal_efficiency), "{name}");
            assert!((0.0..=1.0).contains(&r.propulsive_efficiency), "{name}");
        }
    }

    #[test]
    fn at_its_design_point_the_matched_engine_is_the_design() {
        for (name, e, f) in each() {
            let b = Built::new(&e, &f).unwrap_or_else(|x| panic!("{name}: {x}"));
            let hold = if e.kind == Kind::ElectricFan {
                Throttle::Speed(1.0)
            } else {
                Throttle::TurbineInlet(e.value("turbine_inlet").unwrap())
            };
            let lit = e.known("afterburner").is_some();
            let r = b
                .run(&f, hold, lit)
                .unwrap_or_else(|x| panic!("{name}: {x}"));
            balanced(&r);
            near(name, r.thrust, b.design.thrust, 1e-4);
            near(name, r.fuel_flow + 1.0, b.design.fuel_flow + 1.0, 1e-5);
        }
    }

    #[test]
    fn every_kind_throttles_down_an_operating_line() {
        for (name, e, f) in each() {
            let b = Built::new(&e, &f).unwrap();
            let l = b.operating_line(&f, 0.7, 7);
            let push: Vec<f64> = l
                .points
                .iter()
                .map(|r| {
                    balanced(r);
                    if e.kind == Kind::Turboprop {
                        r.shaft_power
                    } else {
                        r.thrust
                    }
                })
                .collect();
            let margins: Vec<f64> = l
                .points
                .iter()
                .filter_map(|r| r.matched?.compressor.map(|c| c.surge_margin.round()))
                .collect();
            println!("{name}: {push:.0?} margins {margins:?} {:?}", l.ended);
            assert!(push.len() >= 4, "{name}: {:?}", l.ended);
            assert!(push.windows(2).all(|w| w[1] < w[0]), "{name}: {push:?}");
            // An engine that stops short says why.
            assert!(push.len() == 7 || l.ended.is_some());
        }
    }

    #[test]
    fn a_turbofan_climbs() {
        let (_, e, _) = each().remove(2);
        let at = |altitude_m, mach, throttle| Point {
            altitude_m,
            mach,
            throttle,
        };
        let all = line(
            &e,
            &[at(0.0, 0.0, 1.0), at(0.0, 0.0, 0.3), at(10_668.0, 0.8, 1.0)],
        );
        let r: Vec<_> = all.into_iter().map(|r| r.unwrap()).collect();
        println!(
            "{:.0} N, {:.0} N, {:.0} N; sfc {:?} {:?}",
            r[0].thrust_n, r[1].thrust_n, r[2].thrust_n, r[0].sfc_kg_n_h, r[2].sfc_kg_n_h
        );
        near("throttled", r[1].thrust_n, 0.3 * r[0].thrust_n, 1e-4);
        assert!(r[1].rpm.unwrap() < r[0].rpm.unwrap());
        assert!(r[1].fan_rpm.unwrap() < r[0].fan_rpm.unwrap());
        // Big fans keep a fifth or so of their static thrust at cruise, and
        // burn more for each newton of it.
        let keeps = r[2].thrust_n / r[0].thrust_n;
        assert!((0.12..0.35).contains(&keeps), "{keeps}");
        assert!(r[2].sfc_kg_n_h > r[0].sfc_kg_n_h);
        assert!(r.iter().all(|r| r.surge_margin.is_some()));
    }

    #[test]
    fn it_says_why_when_nothing_balances() {
        let (_, jet, f) = each().remove(0);
        let b = Built::new(&jet, &f).unwrap();
        for hold in [
            Throttle::Speed(1.9),
            Throttle::Speed(0.05),
            Throttle::Thrust(b.design.thrust * 4.0),
            Throttle::TurbineInlet(500.0),
        ] {
            let why = b.run(&f, hold, false).unwrap_err();
            println!("{hold:?}: {why}");
            assert!(why.len() > 30);
        }
        // Throttled back at speed, the bypass air chokes where it meets the core.
        let mixed = Engine::new(Kind::MixedTurbofan)
            .with("mass_flow", 60.0)
            .with("pressure_ratio", 24.0)
            .with("turbine_inlet", 1650.0)
            .with("fan_pressure_ratio", 3.6)
            .with("bypass_ratio", 0.6);
        let fast = Flight::at(9000.0, 1.6, 0.0).unwrap();
        let b = Built::new(&mixed, &fast).unwrap();
        let why = b.run(&fast, Throttle::Speed(0.9), false).unwrap_err();
        println!("{why}");
        assert!(why.contains("mixer"), "{why}");
        // At a third of its speed a fan on a fixed nozzle still runs, and its
        // thrust goes with speed squared.
        let (_, fan, still) = each().remove(8);
        let b = Built::new(&fan, &still).unwrap();
        let slow = b.run(&still, Throttle::Speed(0.3), false).unwrap();
        near(
            "fan at 0.3 speed",
            slow.thrust,
            0.09 * b.design.thrust,
            0.15,
        );
        // Too cool to drive its own compressor.
        let why = design(&jet.clone().with("turbine_inlet", 750.0), &f).unwrap_err();
        println!("{why}");
        assert!(why.contains("nothing is left"), "{why}");
        let why = run(&Engine::new(Kind::Ramjet), &Point::default()).unwrap_err();
        println!("{why}");
        assert!(
            run(
                &jet,
                &Point {
                    throttle: 1.2,
                    ..Point::default()
                }
            )
            .is_err()
        );
        assert!(
            run(
                &jet,
                &Point {
                    mach: -1.0,
                    ..Point::default()
                }
            )
            .is_err()
        );
        assert!(
            run(
                &jet,
                &Point {
                    mach: f64::NAN,
                    ..Point::default()
                }
            )
            .is_err()
        );
        assert!(run(&Engine::new(Kind::Turbojet), &Point::default()).is_err());
    }

    /// A small compressor stage and turbine on one shaft, given by hand.
    fn small() -> Engine {
        let ring = |blades, hub, tip, angle_in, angle_out, chord| Blades {
            blades,
            hub_in: hub,
            tip_in: tip,
            hub_out: hub,
            tip_out: tip,
            angle_in,
            angle_out,
            chord,
            gap: 0.3,
            flow_angles: false,
            loss: None,
        };
        let fitted = |name: &str, role, stage| Fitted {
            name: name.into(),
            role,
            stage,
            material: String::new(),
            from: From::Given,
            assumed: Vec::new(),
        };
        let mut e = Engine::new(Kind::Turbojet)
            .of(Technology::Hobby)
            .with("mass_flow", 1.7)
            .with("pressure_ratio", 1.25)
            .with("turbine_inlet", 1000.0)
            .with("rpm", 38_000.0);
        e.rows = vec![
            fitted(
                "stage 1",
                Role::Compressor,
                Stage::Axial {
                    rotor: ring(21.0, 40.0, 70.0, 57.0, 42.0, 22.0),
                    stator: Some(ring(23.0, 40.0, 70.0, 33.0, 2.0, 20.0)),
                },
            ),
            fitted(
                "turbine 1",
                Role::Turbine,
                Stage::Turbine {
                    vanes: ring(24.0, 50.0, 105.0, 0.0, 48.0, 28.0),
                    rotor: ring(37.0, 50.0, 105.0, -37.0, 50.0, 18.0),
                },
            ),
        ];
        e
    }

    #[test]
    fn blades_in_trouble_are_flagged() {
        let says = |e: &Engine, what: &str| {
            let r = run(e, &Point::default()).unwrap();
            println!("{what}? {:#?} {:?}", r.warnings, r.withheld);
            r.warnings.iter().any(|w| w.contains(what))
        };
        let ok = small();
        assert!(!says(&ok, "stall") && !says(&ok, "choked") && !says(&ok, "too hot"));
        // Too little air for the speed: it meets the blades too steeply.
        assert!(says(&ok.clone().with("mass_flow", 1.0), "stall"));
        // More than the ring can pass.
        assert!(says(&ok.clone().with("mass_flow", 2.6), "choked"));
        // Turned far too much.
        let mut bent = ok.clone();
        if let Stage::Axial { rotor, .. } = &mut bent.rows[0].stage {
            rotor.angle_out = 5.0;
        }
        assert!(says(&bent, "too much"));
        assert!(says(&ok.clone().with("turbine_inlet", 1500.0), "too hot"));
        let mut soft = ok.clone();
        soft.rows[1].material = "6061".into();
        assert!(says(&soft, "too hot"));
    }

    #[test]
    fn an_engine_travels_as_json() {
        let e = small();
        let s = serde_json::to_string(&e).unwrap();
        let back: Engine = serde_json::from_str(&s).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), s);
        // A bare number is given; what an agent may write by hand.
        let e: Engine = serde_json::from_str(
            r#"{"kind": "turbojet", "inputs": {"mass_flow": 20, "pressure_ratio": 8, "turbine_inlet": 1200}}"#,
        )
        .unwrap();
        assert_eq!(e.inputs["mass_flow"].from, From::Given);
        assert_eq!(e.inputs["mass_flow"].unit, "kg/s");
        let celsius: Engine = serde_json::from_str(
            r#"{"kind": "turbojet", "inputs": {"turbine_inlet": {"value": 900, "unit": "C", "from": "given"}}}"#,
        )
        .unwrap();
        assert!(celsius.check().unwrap_err().contains("taken in K"));
        let p: Point = serde_json::from_str(r#"{"altitude_m": 3000, "mach": 0.5}"#).unwrap();
        let r = serde_json::to_value(run(&e, &p).unwrap()).unwrap();
        for k in [
            "thrust_n",
            "fuel_kg_s",
            "sfc_kg_n_h",
            "shaft_power_w",
            "rpm",
            "thermal_efficiency",
            "propulsive_efficiency",
            "stations",
            "rows",
            "surge_margin",
            "warnings",
            "assumed",
            "notes",
            "withheld",
        ] {
            assert!(r.get(k).is_some(), "{k}");
        }
        for k in ["name", "total_kpa", "total_k", "speed_m_s", "kg_s"] {
            assert!(r["stations"][0].get(k).is_some(), "{k}");
        }
        let assumed = r["assumed"].as_array().unwrap();
        assert!(
            !assumed
                .iter()
                .any(|a| a.as_str().unwrap().starts_with("mass_flow"))
        );
        assert!(assumed.len() > 10);
    }
}
