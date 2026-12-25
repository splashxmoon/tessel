//! Each sum against a worked example from a book or a standard. "SH10" is
//! Shigley's Mechanical Engineering Design, 10th edition.
use super::*;

fn go(id: &str, v: Value) -> Answer {
    run(id, v.as_object().unwrap()).unwrap_or_else(|e| panic!("{id}: {e}"))
}
#[track_caller]
fn near(got: Option<f64>, want: f64, share: f64) {
    let got = got.expect("a figure");
    assert!(
        (got - want).abs() <= share * want.abs(),
        "{got} is not {want}"
    );
}
const LBF: f64 = 4.448_222;
const IN: f64 = 25.4;
const PSI: f64 = 0.006_894_757;

#[test]
fn a_beam_bends_as_the_table_says() {
    // By hand from Shigley Table A-9: 100 N at the end of 200 mm of 20 x 10
    // in 68.9 GPa. I = 20 10^3 / 12 = 1666.7, F L^3 / (3 E I) = 2.322 mm,
    // M c / I = 20000 * 5 / 1666.7 = 60 MPa.
    let a = go("beam", json!({}));
    near(a.get("bend"), 2.322, 0.001);
    near(a.get("stress"), 60.0, 0.001);
    near(a.get("safety"), 276.0 / 60.0, 0.001);
    // D. J. Dunn, beam tutorial 3, worked example 1: 5 kN on 4 m, 2 mm, with
    // E I = 53.3 MN m2. In 205 GPa that is a square bar 236.35 mm wide.
    let side = (12.0 * 53.333e12f64 / 205_000.0).powf(0.25);
    let bar = |held: &str, load: f64, ei: f64| {
        let side = side * (ei / 53.333e12).powf(0.25);
        go(
            "beam",
            json!({"held": held, "load": load, "length": 4000, "width": side, "height": side, "material": "1018"}),
        )
    };
    near(bar("cantilever", 5000.0, 53.333e12).get("bend"), 2.0, 0.002);
    // Example 2: 300 N/m on 4 m, E I = 60 MN m2, 0.16 mm.
    near(
        bar("cantilever spread", 1200.0, 60e12).get("bend"),
        0.16,
        0.002,
    );
    // Exercise 3.1: rests on both ends, 200 kN, E I = 300 MN m2, 0.89 mm.
    near(bar("supported", 200e3, 300e12).get("bend"), 0.89, 0.002);
    // Lord and others, Strength of Materials, example 11.1: 20 kN/m over
    // 10 m, E I = 70 MN m2, 37.2 mm. Here in millimetres of a tenth the
    // length: the bend goes with w L^4, so it is 1/10,000 of that.
    let side = (12.0 * 70e12f64 / 205_000.0).powf(0.25) / 10.0;
    let a = go(
        "beam",
        json!({"held": "supported spread", "load": 200.0, "length": 1000, "width": side, "height": side, "material": "1018"}),
    );
    near(a.get("bend"), 0.372, 0.002);
    // A bar that would bend by more than a tenth has no figure.
    let a = go("beam", json!({"load": 5000}));
    assert!(a.get("bend").is_none() && a.out[0].why.contains("a tenth of its length"));
    // The same bar fixed at both ends bends a quarter as much.
    let of = |held: &str| go("beam", json!({"held": held})).get("bend").unwrap();
    near(Some(of("supported") / of("fixed")), 4.0, 1e-9);
    near(Some(of("supported spread") / of("fixed spread")), 5.0, 1e-9);
}

#[test]
fn a_bolted_joint_is_as_stiff_as_in_shigley_8_4() {
    // SH10 example 8-4: 5/8 in bolt, grip 1.5 in, 0.75 in of it plain, in
    // grey iron: 5.21 and 8.95 million lbf/in.
    let (d, at) = (0.625 * IN, 0.226 * IN * IN);
    let (kb, km) = joint::bolt_stiffness(d, at, 0.75 * IN, 0.75 * IN, 30e6 * PSI, 14e6 * PSI);
    let to = LBF / IN * 1e6;
    near(Some(kb / to), 5.21, 0.003);
    near(Some(km / to), 8.95, 0.003);
    near(Some(kb / (kb + km)), 0.368, 0.003);
    // ISO 898-1 (1988), tables 3 and 7: stress areas, and M10 8.8 proves
    // at 33.7 kN, M24 10.9 at 293 kN.
    for (size, area) in [
        ("M3", 5.03),
        ("M6", 20.1),
        ("M10", 58.0),
        ("M16", 157.0),
        ("M24", 353.0),
    ] {
        near(go("bolt", json!({"size": size})).get("area"), area, 0.005);
    }
    let proof =
        |size: &str, class: &str| go("bolt", json!({"size": size, "class": class})).get("proof");
    near(proof("M10", "8.8"), 33_700.0, 0.005);
    near(proof("M24", "8.8"), 212_000.0, 0.005);
    near(proof("M24", "10.9"), 293_000.0, 0.005);
    // Torque T = K F d, with 75 % of the proof load.
    let a = go("bolt", json!({"size": "M10"}));
    near(a.get("torque"), 0.2 * 0.75 * 33.64 * 10.0, 0.005);
}

#[test]
fn a_shaft_lasts_as_in_shigley_7_1() {
    // SH10 example 7-1: 1.1 in, 1260 lbf in of bending turning with the
    // shaft, 1100 of steady torque, Kf 1.58, Kfs 1.37, Se 29.3 of steel with
    // 105 and 82 kpsi: 1.63 by DE-Goodman, 4.50 before it yields.
    let mut own = crate::materials::sheet("4140").unwrap();
    (own.name, own.base) = ("Shigley 1050 steel".into(), String::new());
    own.figures.retain(|k, _| !k.starts_with("fatigue"));
    let mut set = |k: &str, v: f64| {
        let f = own.figures.entry(k.into()).or_default();
        (f.value, f.low, f.high) = (v, None, None);
    };
    set("yield_mpa", 82_000.0 * PSI);
    set("ultimate_mpa", 105_000.0 * PSI);
    crate::materials::keep(own, None).unwrap();
    let nm = LBF * IN / 1000.0;
    let v = json!({"diameter": 1.1 * IN, "moment": 1260.0 * nm, "torque": 1100.0 * nm,
        "material": "Shigley 1050 steel", "kf": 1.58, "kfs": 1.37});
    let mut given = v.clone();
    given["endurance"] = json!(29_300.0 * PSI);
    let a = go("shaft", given);
    near(a.get("fatigue"), 1.63, 0.005);
    near(a.get("yields"), 4.50, 0.005);
    // Worked out here it comes to the same: ka 0.787, kb 0.870, ke 0.814.
    let a = go("shaft", v);
    near(a.get("endurance"), 29_300.0 * PSI, 0.005);
    // The rule is for steel.
    let a = go("shaft", json!({"material": "6061"}));
    assert!(a.get("fatigue").is_none() && a.get("yields").is_some());
}

#[test]
fn a_bearing_lasts_as_in_shigley_11_1_and_11_4() {
    // SH10 example 11-1: 400 lbf for 5000 h at 1725 rpm needs 14.3 kN.
    let a = go(
        "bearing",
        json!({"radial": 400.0 * LBF, "rpm": 1725, "hours": 5000, "c": 14.3}),
    );
    near(a.get("needed"), 14.3, 0.002);
    near(a.get("life"), 5000.0, 0.005);
    // Example 11-4: C 7900, C0 4450, 500 across, 400 along: it counts as
    // 890.8 lbf, and 720 rpm lasts 16,150 h.
    let a = go(
        "bearing",
        json!({"c": 7.9 * LBF, "c0": 4.45 * LBF, "radial": 500.0 * LBF, "axial": 400.0 * LBF, "rpm": 720}),
    );
    near(a.get("load"), 890.8 * LBF, 0.002);
    near(a.get("life"), 16_150.0, 0.005);
}

#[test]
fn gears_are_worked_as_in_shigley_14_1_and_14_3() {
    // SH10 example 14-1: 8 teeth an inch, 16 teeth, 1.5 in wide, 1200 rpm:
    // 365 lbf works the root at 10 kpsi. Its pinion turns in cut teeth.
    let v = json!({"module": IN / 8.0, "teeth1": 16, "teeth2": 50, "face": 1.5 * IN,
        "torque": 365.0 * LBF * IN / 1000.0, "rpm": 1200});
    let a = go("gears", v.clone());
    near(a.get("stress1"), 10_000.0 * PSI, 0.005);
    near(a.get("speed"), 628.0 * 0.00508, 0.002);
    // Example 14-3: the same with 380 lbf on a cast iron gear of 50 teeth
    // presses with 72.4 kpsi, for 30 and 14.5 million psi.
    let mut iron = crate::materials::sheet("Grey cast iron").unwrap();
    (iron.name, iron.base) = ("Shigley No. 50 iron".into(), String::new());
    iron.figures.get_mut("e_gpa").unwrap().value = 14.5e3 * PSI;
    iron.figures.get_mut("poisson").unwrap().value = 0.211;
    let mut steel = crate::materials::sheet("1018").unwrap();
    (steel.name, steel.base) = ("Shigley 1020 steel".into(), String::new());
    steel.figures.get_mut("e_gpa").unwrap().value = 30e3 * PSI;
    steel.figures.get_mut("poisson").unwrap().value = 0.292;
    for m in [iron, steel] {
        let mut m = m;
        for f in m.figures.values_mut() {
            (f.low, f.high) = (None, None);
        }
        crate::materials::keep(m, None).unwrap();
    }
    let mut v = v;
    v["torque"] = json!(380.0 * LBF * IN / 1000.0);
    v["material1"] = json!("Shigley 1020 steel");
    v["material2"] = json!("Shigley No. 50 iron");
    near(go("gears", v).get("contact"), 72_400.0 * PSI, 0.005);
    // Table 14-2, on its lines, between them and past them.
    near(Some(contact::lewis(50.0)), 0.409, 1e-9);
    near(Some(contact::lewis(22.0)), 0.331, 1e-9);
    near(Some(contact::lewis(12.0)), 0.245, 1e-9);
    near(Some(contact::lewis(32.0)), 0.365, 1e-9);
}

#[test]
fn a_spring_is_as_stiff_as_in_shigley_10_1() {
    // SH10 example 10-1: 0.037 in music wire, 7/16 in outside, 12.5 turns
    // with squared ends: 4.13 lbf/in, 0.500 in solid, 6.46 lbf at yield.
    let v = json!({"wire": 0.037 * IN, "coil": 0.4375 * IN, "turns": 12.5, "free": 2.1 * IN,
        "load": 6.46 * LBF, "ends": "closed"});
    let a = go("spring", v);
    near(a.get("rate"), 4.13 * LBF / IN, 0.005);
    near(a.get("solid"), 0.5 * IN, 0.002);
    near(a.get("safety"), 1.0, 0.005);
    near(a.get("press"), 1.56 * IN, 0.01);
    // Pushed past flat there is no more to give.
    let a = go("spring", json!({"load": 5000}));
    assert!(a.get("press").is_none());
    // Wire nobody measured has no strength.
    let a = go(
        "spring",
        json!({"wire": 8, "coil": 60, "free": 200, "metal": "music"}),
    );
    assert!(a.get("safety").is_none() && a.get("rate").is_some());
}

#[test]
fn a_press_fit_holds_as_in_shigley() {
    // McGraw-Hill tutorial 4-17 (Shigley, 7th edition), example T4.17.1: a
    // 1 in shaft in a 2 in hub, both steel, 0.0005 in on the radius presses
    // with 11,250 psi.
    let steel = [30e6, 0.292];
    let p = joint::pressure(0.001, [0.0, 1.0, 2.0], steel, steel);
    near(Some(p), 11_250.0, 0.002);
    // SH10 problem 7-42: 35 mm in 60 mm, 0.018 and 0.059 mm, 35.1 and 115 MPa.
    let steel = [207e3, 0.292];
    let at = |t: f64| joint::pressure(t, [0.0, 35.0, 60.0], steel, steel);
    near(Some(at(0.018)), 35.1, 0.005);
    near(Some(at(0.059)), 115.0, 0.005);
    // The sum itself on that fit: 234 MPa round the hub and 2700 N m.
    let a = go(
        "press",
        json!({"diameter": 35, "hub": 60, "length": 50, "fit": "own", "tight_min": 0.018, "tight_max": 0.059,
            "shaft_material": "1018", "hub_material": "1018", "friction": 0.8}),
    );
    near(a.get("hoop"), 234.0, 0.012);
    near(a.get("torque"), 2700.0, 0.012);
    // A fit that may come out loose holds nothing for certain.
    let a = go("press", json!({"fit": "H7/n6"}));
    assert!(a.get("torque").is_none() && a.get("pressure").is_some());
}

#[test]
fn a_belt_is_pulled_as_in_shigley_17_1() {
    // SH10 example 17-1: 6 and 18 in pulleys 96 in apart, 15 hp at 1750 rpm
    // with 1.25 and 1.1 over, 0.393 lbf a foot, 420 lbf at most: 270.6 lbf to
    // set it to, and 0.328 of friction.
    let a = go(
        "belt",
        json!({"kind": "flat", "small": 6.0 * IN, "large": 18.0 * IN, "centres": 96.0 * IN, "rpm": 1750,
            "watts": 15.0 * 745.7, "service": 1.375, "friction": 0.8,
            "mass": 0.393 * 453.592 / 0.3048, "tight": 420.0 * LBF}),
    );
    near(a.get("wrap"), 3.0165f64.to_degrees(), 0.001);
    near(a.get("own"), 25.6 * LBF, 0.005);
    near(a.get("pull"), 247.6 * LBF, 0.005);
    near(a.get("friction_needed"), 0.328, 0.005);
    near(a.get("start_most"), 270.6 * LBF, 0.005);
    // A crossed check of the length: two half circles and the straights.
    let a = go("belt", json!({"small": 100, "large": 100, "centres": 500}));
    near(a.get("length"), 1000.0 + 100.0 * std::f64::consts::PI, 1e-9);
    assert!(
        go("belt", json!({"kind": "toothed"}))
            .get("tight_side")
            .is_none()
    );
}

#[test]
fn an_o_ring_is_squeezed_as_parker_says() {
    // Parker ORD 5700, design chart 4-2: cord, its tolerance, the depth of
    // the gland, and the squeeze in percent.
    for (w, dw, h, dh, least, most) in [
        (0.070, 0.003, 0.051, 0.001, 22.0, 32.0),
        (0.103, 0.003, 0.082, 0.001, 17.0, 24.0),
        (0.139, 0.004, 0.112, 0.001, 16.0, 23.0),
        (0.210, 0.005, 0.1715, 0.0015, 15.0, 21.0),
        (0.275, 0.006, 0.2275, 0.0015, 15.0, 20.0),
    ] {
        let a = go(
            "oring",
            json!({"cord": w * IN, "spread": dw * IN, "deep": h * IN, "deep_spread": dh * IN, "wide": 1.36 * w * IN}),
        );
        // The chart is in whole percent.
        assert!((a.get("squeeze_least").unwrap() - least).abs() < 0.9);
        assert!((a.get("squeeze_most").unwrap() - most).abs() < 0.9);
    }
    // The one the panel starts with is a good groove.
    let a = go("oring", json!({}));
    assert!(a.out.iter().all(|o| o.level == "good"), "{a:?}");
    let a = go("oring", json!({"deep": 2.7}));
    assert!(a.out[0].level == "bad" && a.notes[0].contains("leaks"));
}

#[test]
fn a_heat_sink_is_as_warm_as_in_cengel() {
    // Cengel, Heat Transfer, 2nd edition, example 9-3: fins 18 cm high at
    // 80 C in air of 30 C are best 7.45 mm apart. (The film it prints there
    // is wrong; 1.307 k / S is 4.86.)
    near(Some(heat::best_gap(80.0, 30.0, 0.18) * 1000.0), 7.45, 0.01);
    near(Some(heat::film(80.0, 30.0, 0.00745, 0.18)), 4.86, 0.02);
    // The same sink in air of 25 C, Bahrami, SFU ENSC 388, example 2: 7.2 mm,
    // 15 fins, 36.2 W off fins 24 mm deep. It leaves out the base between the
    // fins, which here gives off 15 % more: with that much the base is at 80.
    near(Some(heat::best_gap(80.0, 25.0, 0.18) * 1000.0), 7.2, 0.01);
    let a = go(
        "heatsink",
        json!({"watts": 36.2 * 1.146, "air": 25, "tall": 180, "across": 120, "deep": 24, "thick": 1, "fins": 15}),
    );
    near(a.get("base"), 80.0, 0.02);
    // Air at 55 C in the book: 0.02772, 1.846e-5 and 0.7215. Its conductivity
    // is an older figure, some 2 % under the standard atmosphere's.
    let (k, nu, pr) = heat::air(55.0);
    near(Some(k), 0.02772, 0.03);
    near(Some(nu), 1.846e-5, 0.01);
    near(Some(pr), 0.7215, 0.03);
}

#[test]
fn a_slip_is_named_and_every_sum_starts_with_an_answer() {
    for s in SUMS {
        let a = go(s.id, json!({}));
        assert!(!a.out.is_empty(), "{}", s.id);
        assert!(a.out.iter().all(|o| o.value.is_some() || !o.why.is_empty()));
        // No key twice, and nothing asked for that is not there.
        for (i, f) in s.fields.iter().enumerate() {
            assert!(s.fields[..i].iter().all(|g| g.key != f.key));
            if let Some((k, of)) = f.when {
                let Some(Kind::Choice { of: all, .. }) =
                    s.fields.iter().find(|g| g.key == k).map(|g| g.kind)
                else {
                    panic!("{} {}", s.id, f.key)
                };
                assert!(of.iter().all(|o| all.iter().any(|a| a.0 == *o)));
            }
        }
        for t in s.formulas.iter().chain(s.sources).chain(&[s.about]) {
            assert!(!t.contains('—') && !t.contains('–'), "{t}");
        }
    }
    let bad = |id: &str, v: Value| run(id, v.as_object().unwrap()).unwrap_err();
    assert!(bad("beam", json!({"lenght": 5})).contains("has no \"lenght\""));
    assert!(bad("beam", json!({"length": -5})).contains("goes from"));
    assert!(bad("beam", json!({"section": "star"})).contains("one of"));
    assert!(bad("beam", json!({"material": "unobtainium"})).contains("library"));
    assert!(bad("lever", json!({})).contains("beam, bolt"));
    // In a script, by name.
    let m = crate::script::build_simple(
        r#"let b = calc("beam", #{ load: 100, length: 200, width: 20, height: 10, material: "6061" });
        print(b.withheld); box(10, 10, b.stress)"#,
    )
    .unwrap();
    let (lo, hi) = m.mesh.bounds();
    near(Some(f64::from(hi[2] - lo[2])), 60.0, 1e-3);
}

#[test]
fn the_model_fills_in_what_it_can() {
    let m = crate::script::build_simple(
        r#"let load = param("load", 150.0, 10.0, 500.0);
        part("arm", box(120, 20, 8)); made_of("arm", "7075");
        part("plate", box(60, 60, 12) - cylinder(3.3, 40).move(0, 0, -10)); made_of("plate", "6061");
        part("pin", cylinder(5, 40)); made_of("pin", "4140");"#,
    )
    .unwrap();
    let of = |id: &str, part: usize| {
        let f = fill(find(id).unwrap(), &m, Some(part), "PLA").unwrap();
        // What was read is something the sum takes.
        let given: Map<String, Value> = (f.values.iter())
            .map(|(k, r)| (k.to_string(), r.value.clone()))
            .collect();
        run(id, &given).unwrap();
        f
    };
    let b = of("beam", 0);
    let v = |k: &str| b.values[k].value.clone();
    assert_eq!(
        [v("length"), v("width"), v("height"), v("load")],
        [json!(120.0), json!(20.0), json!(8.0), json!(150.0)]
    );
    assert_eq!(v("material"), "7075-T6 aluminium");
    assert!(b.values["length"].from.contains("arm"));
    let b = of("bolt", 1);
    assert_eq!(b.values["size"].value, "M6");
    assert_eq!(b.values["grip"].value, json!(12.0));
    let b = of("shaft", 2);
    assert_eq!(b.values["diameter"].value, json!(10.0));
    let b = of("beam", 2);
    assert_eq!(b.values["section"].value, "round");
    // A plate with a hole is no plain bar, and it says so.
    assert!(!of("bolt", 0).notes.is_empty());
}
