//! The engine model against formulas, worked examples and published engines.
//!
//! Textbook: Cohen, Rogers and Saravanamuttoo, Gas Turbine Theory, 3rd
//! edition (Longman, 1987). It rounds as a slide rule does, so agreement to
//! half a percent is as good as can be asked.

use tessel::engine::cycle::{Report, design};
use tessel::engine::gas::{Gas, GasModel};
use tessel::engine::matching::{Built, Throttle};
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
fn look_at_engines() {
    let dry = design(&j79(), &Flight::STATIC).unwrap();
    for t in [
        Technology::From1945,
        Technology::From1965,
        Technology::From1985,
    ] {
        let r = design(&j79().of(t), &Flight::STATIC).unwrap();
        println!(
            "J79 {t:?}: {:.0} lbf of 11870, sfc {:.3} of 0.84",
            r.thrust / LBF,
            r.sfc_lb_lbf_h.unwrap()
        );
    }
    let mut wet = dry.clone();
    for t in (1300..2200).step_by(5) {
        let e = j79()
            .with("afterburner", t as f64)
            .with("diverging_nozzle", 1.0);
        wet = design(&e, &Flight::STATIC).unwrap();
        if wet.thrust / dry.thrust > 17900.0 / 11870.0 {
            println!("reheat {t} K");
            break;
        }
    }
    balanced(&wet);
    println!("J79 wet sfc {:.3} of 1.965", wet.sfc_lb_lbf_h.unwrap());
    // CFM56-7B27
    let cfm = |t4: f64, w: f64| {
        Engine::new(Kind::Turbofan)
            .with("mass_flow", w)
            .with("pressure_ratio", 28.50 / 1.013_25)
            .with("fan_pressure_ratio", 1.65)
            .with("bypass_ratio", 5.1)
            .with("turbine_inlet", t4)
            .with("intake_pressure", 1.0)
    };
    let (mut lo, mut hi) = (1300.0, 2000.0);
    for _ in 0..50 {
        let m = (lo + hi) / 2.0;
        if design(&cfm(m, 300.0), &Flight::STATIC)
            .unwrap()
            .station("4")
            .unwrap()
            .fuel_air_ratio
            < 0.026
        {
            lo = m
        } else {
            hi = m
        }
    }
    let r = design(&cfm(lo, 300.0), &Flight::STATIC).unwrap();
    let s = r.station("4").unwrap();
    let w = 300.0 * 47.47 / (s.mass_flow / 1.026);
    let r = design(&cfm(lo, w), &Flight::STATIC).unwrap();
    println!(
        "CFM56 T4 {lo:.0} air {w:.0}: {:.1} kN of 121.4, fuel {:.3} of 1.284, sfc {:.2} of {:.2}, T3 {:.0} of 795",
        r.thrust / 1e3,
        r.fuel_flow,
        r.sfc.unwrap(),
        1284.0 / 121.4,
        r.station("3").unwrap().total_temperature
    );
    // Olympus
    let ol = |t4: f64| {
        Engine::new(Kind::Turbojet)
            .of(Technology::Hobby)
            .with("mass_flow", 0.45)
            .with("pressure_ratio", 4.0)
            .with("turbine_inlet", t4)
            .with("intake_pressure", 1.0)
    };
    let (mut lo, mut hi) = (800.0, 1500.0);
    for _ in 0..50 {
        let m = (lo + hi) / 2.0;
        if design(&ol(m), &Flight::STATIC)
            .unwrap()
            .station("5")
            .unwrap()
            .total_temperature
            < 973.15
        {
            lo = m
        } else {
            hi = m
        }
    }
    let r = design(&ol(lo), &Flight::STATIC).unwrap();
    println!(
        "Olympus T4 {lo:.0}: {:.1} N of 230, fuel {:.3} g/s of 10.67",
        r.thrust,
        r.fuel_flow * 1e3
    );
    let b = Built::new(&ol(lo), &Flight::STATIC).unwrap();
    println!(
        "{:?}",
        b.run(&Flight::STATIC, Throttle::Speed(0.7), false)
            .map(|r| (r.thrust, r.station("5").unwrap().total_temperature))
    );
}
