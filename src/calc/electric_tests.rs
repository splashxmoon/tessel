//! The sums for circuits, each against figures printed somewhere else where
//! there are any, and against a field worked out cell by cell for the tracks.
use super::line::{Line, inner_pair, microstrip, pair, stripline};
use super::*;

fn go(id: &str, v: Value) -> Answer {
    run(id, v.as_object().unwrap()).unwrap_or_else(|e| panic!("{id}: {e}"))
}
#[track_caller]
fn near(got: f64, want: f64, share: f64) {
    assert!(
        (got - want).abs() <= share * want.abs(),
        "{got} is not {want}"
    );
}
#[track_caller]
fn of(a: &Answer, key: &str) -> f64 {
    a.get(key)
        .unwrap_or_else(|| panic!("no {key}: {:?}", a.out))
}

#[test]
fn a_track_is_as_wide_as_ipc_2221_says() {
    // By hand from the formula: 1 A, 10 °C, 1 oz (1.378 mil) needs 11.8 mil
    // outside and 30.8 mil inside.
    let a = |w: &str, i: f64| {
        let v = json!({"amps": i, "where": w, "copper": 1.378 * 0.0254});
        of(&go("track", v), "least") / 0.0254
    };
    near(a("outside", 1.0), 11.8, 0.005);
    near(a("inside", 1.0), 30.8, 0.005);
    // Altium's table for 1 oz and 10 °C, printed to the nearest 10 mil and
    // read from the chart: 2 A 30, 5 A 110, 10 A 300.
    for (i, mil) in [(2.0, 30.0), (5.0, 110.0), (10.0, 300.0)] {
        near(a("outside", i), mil, 0.07);
    }
    // The other way round it comes back.
    let least = of(&go("track", json!({"amps": 3, "rise": 20})), "least");
    let b = go("track", json!({"amps": 3, "rise": 20, "width": least}));
    near(of(&b, "warmer"), 20.0, 1e-6);
    // 1 mm of 35 µm, 100 mm long, at 20 °C: 1.7241e-8 * 0.1 / 3.5e-8 = 49.3 mΩ.
    let c = go(
        "track",
        json!({"amps": 0.001, "width": 1, "length": 100, "air": 20}),
    );
    near(of(&c, "resistance"), 49.26, 0.001);
    let far = go("track", json!({"amps": 60}));
    assert!(far.get("least").is_none() && far.out[0].why.contains("35 A"));
}

#[test]
fn a_via_and_a_wire() {
    // The Pulsonix form: π (0.3 − 0.025) 0.025 = 0.0216 mm².
    let a = go("via", json!({}));
    near(
        of(&a, "resistance"),
        1.7241e-8 * 1.6e-3 / 2.1598e-8 * 1e3,
        1e-3,
    );
    near(of(&a, "thermal"), 1.6e-3 / (390.0 * 2.1598e-8), 1e-3);
    let four = go("via", json!({"count": 4}));
    near(of(&four, "resistance") * 4.0, of(&a, "resistance"), 1e-9);
    // The AWG table: diameter mm, mm², mΩ/m.
    for (n, d, area, r) in [
        (10, 2.588, 5.26, 3.277),
        (18, 1.024, 0.823, 20.95),
        (24, 0.511, 0.205, 84.22),
        (30, 0.255, 0.0509, 338.6),
    ] {
        let a = go("wire", json!({"awg": n}));
        near(of(&a, "diameter"), d, 0.003);
        near(of(&a, "section"), area, 0.003);
        near(of(&a, "each"), r, 0.003);
    }
    let back = go("wire", json!({"by": "area", "area": 0.823}));
    assert_eq!(of(&back, "size"), 18.0);
}

/// Impedance from the field itself: the charge on the strip, with the board
/// and without it, on a grid of squares. Half of the picture; the middle is
/// a wall at 0 V for the odd mode and a mirror for the even one or for one
/// track. `top` is the lid's height, or none.
fn field(l: Line, top: Option<f64>, odd: bool, two: bool, h: f64) -> f64 {
    let n = |v: f64| (v / h).round() as usize;
    let wide = n(l.gap / 2.0 + l.width + 6.0 * l.height);
    let high = n(top.unwrap_or(9.0 * l.height));
    // From the plane: the bottom of the strip.
    let base = match top {
        Some(b) => n((b - l.thick) / 2.0),
        None => n(l.height),
    };
    let (from, to) = if two {
        (n(l.gap / 2.0), n(l.gap / 2.0 + l.width))
    } else {
        (0, n(l.width / 2.0))
    };
    let up = base + n(l.thick);
    let w = wide + 1;
    let strip = |i: usize, j: usize| i >= from && i <= to && j >= base && j <= up;
    let charge = |er: f64| {
        // The constant of the square whose lower left corner is (i, j).
        let e = |j: usize| if top.is_some() || j < base { er } else { 1.0 };
        let mut v = vec![0.0f64; w * (high + 1)];
        for j in 0..=high {
            for i in 0..w {
                if strip(i, j) {
                    v[j * w + i] = 1.0;
                }
            }
        }
        let mut last = 0.0;
        for round in 0..200_000 {
            for j in 1..high {
                let (lo, hi) = (e(j - 1), e(j));
                for i in 0..wide {
                    if strip(i, j) || (i == 0 && two && odd) {
                        continue;
                    }
                    let l = v[j * w + if i == 0 { 1 } else { i - 1 }];
                    let side = (lo + hi) / 2.0 * (l + v[j * w + i + 1]);
                    let all = side + lo * v[(j - 1) * w + i] + hi * v[(j + 1) * w + i];
                    let k = j * w + i;
                    v[k] += 1.96 * (all / (2.0 * (lo + hi)) - v[k]);
                }
            }
            if round % 100 != 0 {
                continue;
            }
            // Twice the energy at 1 V is the charge.
            let mut sum = 0.0;
            for j in 0..high {
                for i in 0..wide {
                    let k = j * w + i;
                    let d = |a: usize, b: usize| (v[a] - v[b]).powi(2);
                    sum += e(j) / 2.0
                        * (d(k, k + 1) + d(k + w, k + w + 1) + d(k, k + w) + d(k + 1, k + w + 1));
                }
            }
            if (sum - last).abs() < 1e-6 * sum {
                last = sum;
                break;
            }
            last = sum;
        }
        // One track is only half in the picture.
        if two { last } else { 2.0 * last }
    };
    376.730 / (charge(l.er) * charge(1.0)).sqrt()
}
/// The error goes with the size of the squares, so two sizes give the end.
fn true_ohms(l: Line, top: Option<f64>, odd: bool, two: bool, h: f64) -> f64 {
    2.0 * field(l, top, odd, two, h) - field(l, top, odd, two, 2.0 * h)
}

#[test]
fn tracks_have_the_impedance_of_the_books() {
    let thin = |width: f64, height: f64, er: f64| Line {
        width,
        gap: 1.0,
        height,
        thick: 0.0,
        er,
    };
    // Steer, Microwave and RF Design II, table 1 and example 2 of section 3.5.
    for (er, u, z, e) in [
        (2.0, 1.0, 98.64, 1.645),
        (10.0, 1.0, 48.86, 6.705),
        (20.0, 10.0, 7.06, 16.93),
        (4.1, 600.0 / 635.0, 75.3, 2.967),
    ] {
        let got = microstrip(thin(u, 1.0, er));
        near(got.0, z, 0.01);
        near(got.1, e, 0.01);
    }
    // Section 3.7, example 1, by the formula printed there: 42.3 Ω. (The
    // answer printed, 42.77, does not follow from it.)
    near(stripline(thin(0.5, 1.0, 5.6)), 42.32, 0.01);
    // Pairs far apart are two single ones; close, the odd one is lower.
    let far = pair(Line {
        gap: 10.0,
        ..thin(1.0, 1.0, 4.3)
    });
    near(far.0, microstrip(thin(1.0, 1.0, 4.3)).0, 0.02);
    let far = inner_pair(Line {
        gap: 10.0,
        ..thin(1.0, 2.0, 4.3)
    });
    near(far.0, stripline(thin(1.0, 2.0, 4.3)), 0.005);
    // What is wanted comes back as a width.
    let a = go("impedance", json!({"ohms": 50}));
    let w = of(&a, "wanted");
    near(
        of(&go("impedance", json!({"width": w})), "impedance"),
        50.0,
        1e-4,
    );
}

#[test]
fn tracks_have_the_impedance_of_the_field_itself() {
    let l = |width: f64, gap: f64, height: f64, thick: f64| Line {
        width,
        gap,
        height,
        thick,
        er: 4.3,
    };
    let one = l(0.4, 0.2, 0.2, 0.04);
    near(
        microstrip(one).0,
        true_ohms(one, None, false, false, 0.01),
        0.02,
    );
    for p in [l(0.2, 0.2, 0.2, 0.04), l(0.32, 0.16, 0.2, 0.04)] {
        let (odd, even, _) = pair(p);
        near(odd, true_ohms(p, None, true, true, 0.01), 0.03);
        near(even, true_ohms(p, None, false, true, 0.01), 0.03);
    }
    let s = l(0.2, 0.2, 0.52, 0.04);
    near(
        stripline(s),
        true_ohms(s, Some(0.52), false, false, 0.01),
        0.02,
    );
    let (odd, even) = inner_pair(s);
    near(odd, true_ohms(s, Some(0.52), true, true, 0.01), 0.03);
    near(even, true_ohms(s, Some(0.52), false, true, 0.01), 0.03);
}

#[test]
fn small_circuits_add_up() {
    // By hand: (5 − 2) V / 10 mA = 300 Ω, 30 mW.
    let a = go("led", json!({}));
    assert_eq!((of(&a, "exact"), of(&a, "resistor")), (300.0, 300.0));
    near(of(&a, "heat"), 0.03, 1e-9);
    assert_eq!(of(&go("led", json!({"current": 20})), "resistor"), 150.0);
    // Never more current than asked for.
    let b = go(
        "led",
        json!({"supply": 12, "forward": 3.1, "leds": 3, "current": 20}),
    );
    assert!(of(&b, "flows") <= 20.0 && of(&b, "resistor") == 150.0);
    assert!(run("led", json!({"leds": 3}).as_object().unwrap()).is_err());

    // The series as IEC 60063 prints them.
    near(circuit::nearest("e96", 1.29), 1.30, 1e-9);
    near(circuit::nearest("e24", 9700.0), 10_000.0, 1e-9);
    near(circuit::nearest("e12", 0.047), 0.047, 1e-9);
    let d = go("divider", json!({}));
    near(of(&d, "out"), 3.3, 0.01);
    near(
        of(&d, "out"),
        5.0 * of(&d, "low") / (of(&d, "low") + of(&d, "top")),
        1e-9,
    );
    // With a load it is allowed for.
    let e = go(
        "divider",
        json!({"load": 10_000, "series": "e96", "total": 5000}),
    );
    let low = 1.0 / (1.0 / of(&e, "low") + 1e-4);
    near(5.0 * low / (low + of(&e, "top")), 3.3, 0.005);

    // By hand: 1 / (2π 4700 × 47 nF) = 720.5 Hz.
    let f = go(
        "filter",
        json!({"resistor": 4700, "capacitor": 47, "at": 7205.0}),
    );
    near(of(&f, "corner"), 720.5, 0.001);
    near(of(&f, "loss"), 20.04, 0.001);
    // 10 µH and 100 nF: 159.15 kHz, √(L/C) = 10 Ω, 40 dB a decade up.
    let g = go(
        "filter",
        json!({"kind": "lc", "load": 7.071, "at": 1.5915e6}),
    );
    near(of(&g, "corner"), 159_155.0, 1e-4);
    near(of(&g, "loss"), 40.0, 0.001);
    let h = json!({"kind": "lc", "passes": "high", "load": 7.071, "at": 1.5915e4});
    near(of(&go("filter", h), "loss"), 40.0, 0.001);
}

#[test]
fn a_battery_lasts_and_a_regulator_gets_warm() {
    // Oregon Embedded's sum by hand: 1000 mAh × 0.85, 50 mA for 1 s each
    // minute and 10 µA between: 0.8432 mA, 1008 h, 42 days.
    let a = go("battery", json!({"fades": 0}));
    near(of(&a, "mean"), 0.84317, 1e-4);
    near(of(&a, "days"), 42.0, 0.001);
    assert!(run("battery", json!({"awake": 100}).as_object().unwrap()).is_err());
    // TI SLVA118A, example 1: 5 V to 1.8 V at 100 mA in 70 °C is 0.32 W and
    // asks for 171 °C/W; at 150 mA they print 95 from a slip in the power.
    let r = go(
        "regulator",
        json!({"supply": 5, "out": 1.8, "amps": 0.1, "air": 70, "theta": 150}),
    );
    near(of(&r, "heat"), 0.32, 1e-9);
    near(of(&r, "needed"), 171.0, 0.01);
    near(of(&r, "efficiency"), 36.0, 1e-6);
    // Example 2: 5.25 V to 3.234 V at 0.95 A, 50 °C, at most 115 °C.
    let r = go(
        "regulator",
        json!({"supply": 5.25, "out": 3.234, "amps": 0.95, "air": 50, "limit": 115, "theta": 32.6}),
    );
    near(of(&r, "heat"), 1.915, 0.001);
    near(of(&r, "needed"), 33.9, 0.002);
    assert!(of(&r, "chip") < 115.0);
}

#[test]
fn a_mechanical_part_fills_in_nothing_for_a_circuit() {
    let m = crate::script::build_simple(
        "let w = param(\"width\", 5.0, 1.0, 9.0); part(\"a\", box(w, 3, 3));",
    )
    .unwrap();
    let f = fill(find("track").unwrap(), &m, Some(0), "PLA").unwrap();
    assert!(f.values.is_empty());
}
