//! The solver against answers worked out by hand or published. Each check
//! prints its error; the table in `super` is what they printed.
use super::answer::measure;
use super::build::build;
use super::parts::K;
use super::solve::{Meters, Over, Solver, Trace};
use super::sparse::Complex;
use super::text::{Circuit, Shelf};
use crate::board::{Design, Net, Part, Pin};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::{LN_2, PI};
use std::sync::atomic::AtomicBool;

static GO: AtomicBool = AtomicBool::new(false);
const VT: f64 = 1.380649e-23 * 300.15 / 1.602176634e-19;

fn no_meters(n: usize) -> Meters {
    Meters {
        part: vec![usize::MAX; n],
        nodes: vec![],
    }
}
fn read(text: &str) -> Circuit {
    let mut s = Shelf::default();
    s.add(include_str!("models.lib")).unwrap();
    Circuit::read(text, &s, 27.0).unwrap()
}
fn still(c: &Circuit) -> Solver<'_> {
    let mut s = Solver::new(c, &GO).unwrap();
    s.still(None).unwrap();
    s
}
fn volts(s: &Solver, n: &str) -> f64 {
    s.x[s.c.find(n).unwrap()]
}
fn time(c: &Circuit, seconds: f64, cold: bool, gear: bool) -> Trace {
    let mut s = Solver::new(c, &GO).unwrap();
    let o = Over {
        seconds,
        step: 0.0,
        cold,
        gear,
        from: 0.0,
    };
    s.time(&o, &no_meters(c.elems.len()), &mut |_, _| {})
        .unwrap()
}
fn curve(c: &Circuit, t: &Trace, n: &str) -> Vec<f64> {
    let i = c.find(n).unwrap();
    t.x.iter().map(|x| x[i]).collect()
}
fn gain(c: &Circuit, n: &str, hz: &[f64]) -> Vec<Complex> {
    let mut s = still(c);
    let v = c.elems.iter().position(|e| e.name == "vin").unwrap();
    let y = s
        .frequency(hz, &HashMap::from([(v, (1.0, 0.0))]), &mut |_| {})
        .unwrap();
    let i = c.find(n).unwrap();
    y.iter().map(|x| x[i]).collect()
}
fn size(v: Complex) -> f64 {
    v.re.hypot(v.im)
}
/// Prints the error in percent and holds it to `most`.
fn close(what: &str, got: f64, want: f64, most: f64) {
    let e = (got / want - 1.0) * 100.0;
    println!("| {what} | {got:.6e} | {want:.6e} | {e:+.4}% |");
    assert!(e.abs() <= most, "{what}: {got} is {e}% from {want}");
}
/// The greatest distance from a formula over the run, as a share of `full`.
fn worst(t: &Trace, y: &[f64], full: f64, f: impl Fn(f64) -> f64) -> f64 {
    t.at.iter()
        .zip(y)
        .map(|(t, y)| (y - f(*t)).abs())
        .fold(0.0, f64::max)
        / full
        * 100.0
}
fn within(what: &str, e: f64, most: f64) {
    println!("| {what}, most over the run | | | {e:.4}% |");
    assert!(e <= most, "{what}: {e}%");
}

#[test]
fn divider() {
    let c = read("V1 a 0 10\nR1 a b 1k\nR2 b 0 3k");
    close("Divider", volts(&still(&c), "b"), 7.5, 1e-6);
}

#[test]
fn rc_step_and_frequency() {
    let c = read("VIN a 0 PULSE(0 5 0 1n 1n 1)\nR1 a b 1k\nC1 b 0 1u");
    let t = time(&c, 5e-3, false, false);
    let y = curve(&c, &t, "b");
    within(
        "RC step",
        worst(&t, &y, 5.0, |t| 5.0 * (1.0 - (-t / 1e-3).exp())),
        0.1,
    );
    let f = 1.0 / (2.0 * PI * 1e-3);
    let g = gain(&c, "b", &[f]);
    close("RC gain at its corner", size(g[0]), 0.5f64.sqrt(), 1e-6);
    close(
        "RC phase at its corner",
        g[0].im.atan2(g[0].re).to_degrees(),
        -45.0,
        1e-6,
    );
}

#[test]
fn rlc_step_and_frequency() {
    // 1 mH, 1 uF, 10 ohm: damping 0.158.
    let c = read("VIN a 0 PULSE(0 1 0 1n 1n 1)\nR1 a b 10\nL1 b c 1m\nC1 c 0 1u");
    let (w0, z) = (1.0 / (1e-3f64 * 1e-6).sqrt(), 5.0 * (1e-6f64 / 1e-3).sqrt());
    let wd = w0 * (1.0 - z * z).sqrt();
    let want = |t: f64| 1.0 - (-z * w0 * t).exp() * ((wd * t).cos() + z * w0 / wd * (wd * t).sin());
    for gear in [false, true] {
        let t = time(&c, 1e-3, false, gear);
        let y = curve(&c, &t, "c");
        within(
            if gear { "RLC step (Gear)" } else { "RLC step" },
            worst(&t, &y, 1.0, want),
            if gear { 1.5 } else { 0.5 },
        );
    }
    close(
        "RLC gain at resonance",
        size(gain(&c, "c", &[w0 / 2.0 / PI])[0]),
        1.0 / (2.0 * z),
        1e-6,
    );
}

#[test]
fn coils_that_share_a_field() {
    // Tightly coupled, 1 to 4 henries: twice the volts.
    let c = read("VIN a 0 AC 1\nR1 a b 1m\nL1 b 0 1\nL2 c 0 4\nK1 L1 L2 1\nR2 c 0 1meg");
    close(
        "Transformer, 1 to 2",
        size(gain(&c, "c", &[1e3])[0]),
        2.0,
        1e-3,
    );
}

#[test]
fn diode_and_bridge() {
    let c = read("V1 a 0 5\nR1 a b 1k\nD1 b 0 dx\n.model dx d(is=1e-14 n=1)");
    let v = volts(&still(&c), "b");
    // By halves, from the formula alone.
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for _ in 0..100 {
        let m = (lo + hi) / 2.0;
        if 1e-14 * ((m / VT).exp() - 1.0) < (5.0 - m) / 1e3 {
            lo = m
        } else {
            hi = m
        }
    }
    close("Diode and resistor", v, lo, 1e-4);
    // A bridge into a big capacitor: the ripple, against the book's two-step sum.
    let c = read(
        "V1 a b SIN(0 17 50)\nD1 a p dx\nD2 b p dx\nD3 0 a dx\nD4 0 b dx\nC1 p 0 1000u IC=15\nR1 p 0 100\n.model dx d(is=1e-9 n=1.5 rs=.02)",
    );
    let mut s = Solver::new(&c, &GO).unwrap();
    let t = s
        .time(
            &Over {
                seconds: 0.2,
                step: 0.0,
                cold: false,
                gear: false,
                from: 0.16,
            },
            &no_meters(c.elems.len()),
            &mut |_, _| {},
        )
        .unwrap();
    let m = measure(&t.at, &curve(&c, &t, "p"));
    // The same sum done apart from the solver: two diodes in a row and the
    // capacitor, in steps of 0.1 us.
    let (mut v, mut i) = (15.0f64, 0.0f64);
    let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
    for k in 0..2_000_000 {
        let push = (17.0 * (2.0 * PI * 50.0 * k as f64 * 1e-7).sin()).abs() - v;
        for _ in 0..20 {
            let e = push - 2.0 * (1.5 * VT * (i / 1e-9 + 1.0).ln() + 0.02 * i);
            let step = e / (2.0 * (1.5 * VT / (i + 1e-9) + 0.02));
            i = (i + step).max(i * 0.1).max(0.0);
            if step.abs() < 1e-10 {
                break;
            }
        }
        v += (i - v / 100.0) * 1e-7 / 1e-3;
        if k > 1_600_000 {
            (lo, hi) = (lo.min(v), hi.max(v));
        }
    }
    close("Bridge, top of the ripple", m.high, hi, 0.1);
    close("Bridge, height of the ripple", m.high - m.low, hi - lo, 0.5);
    let hz = m.hz.unwrap();
    close("Bridge ripple frequency", hz, 100.0, 0.1);
}

#[test]
fn common_emitter() {
    // Early voltage, no ohms in the leads: gain = -gm (Rc || ro).
    let c = read(
        "VCC vcc 0 12\nVIN in 0 0.65 AC 1\nRC vcc c 4.7k\nQ1 c in 0 qx\n.model qx npn(is=1e-14 bf=200 vaf=100)",
    );
    let mut s = still(&c);
    let (vc, vb) = (volts(&s, "c"), 0.65);
    let ic = (12.0 - vc) / 4.7e3;
    // Ic = Is exp(Vbe/Vt) (1 + Vcb/Va), less the small part that leaks back.
    close(
        "Transistor amps",
        ic,
        1e-14 * ((vb / VT).exp() - 1.0) * (1.0 + (vc - vb) / 100.0),
        1e-3,
    );
    let ro = (100.0 + vc - vb) / ic;
    let want = ic / VT / (1.0 / 4.7e3 + 1.0 / ro);
    let g = s
        .frequency(&[1e3], &HashMap::from([(1, (1.0, 0.0))]), &mut |_| {})
        .unwrap();
    close(
        "Common emitter gain",
        size(g[0][c.find("c").unwrap()]),
        want,
        0.05,
    );
    // The usual one with four resistors and a real part: gain near Rc over Re.
    let c = read(
        "VCC vcc 0 12\nVIN in 0 0 AC 1 SIN(0 10m 1k)\nC1 in b 10u\nR1 vcc b 47k\nR2 b 0 10k\nRC vcc c 4.7k\nRE e 0 1k\nQ1 c b e 2n3904",
    );
    let s = still(&c);
    let ie = volts(&s, "e") / 1e3;
    let gm = 1.0 / (1e3 + VT / ie);
    close(
        "Amplifier with a 2N3904, gain",
        size(gain(&c, "c", &[1e4])[0]),
        4.7e3 * gm * 0.993,
        1.0,
    );
    let t = time(&c, 5e-3, false, false);
    let m = measure(&t.at, &curve(&c, &t, "c"));
    close(
        "The same over time, height",
        (m.high - m.low) / 0.02,
        size(gain(&c, "c", &[1e3])[0]),
        0.5,
    );
}

#[test]
fn mosfets() {
    let c = read(
        "V1 d 0 5\nV2 g 0 2\nM1 d g 0 0 mx W=10u L=1u\n.model mx nmos(level=1 vto=0.7 kp=100u lambda=0.02)",
    );
    let s = still(&c);
    let i = |s: &Solver| -s.x[s.c.find("i:v1").unwrap()];
    close(
        "MOSFET level 1, saturated",
        i(&s),
        0.5 * 1e-3 * 1.3 * 1.3 * 1.1,
        1e-3,
    );
    // Level 3 with its extras off is level 1 without lambda.
    let c = read(
        "V1 d 0 0.4\nV2 g 0 2\nM1 d g 0 0 mx W=10u L=1u\n.model mx nmos(level=3 vto=0.7 kp=100u gamma=0 phi=.6 tox=20n)",
    );
    close(
        "MOSFET level 3, plain",
        i(&still(&c)),
        1e-3 * (1.3 - 0.2) * 0.4,
        1e-3,
    );
    // Mobility that falls with the gate: 1 / (1 + theta (Vgs - Vt)).
    let c = read(
        "V1 d 0 0.1\nV2 g 0 3\nM1 d g 0 0 mx W=10u L=1u\n.model mx nmos(level=3 vto=0.7 kp=100u gamma=0 phi=.6 tox=20n theta=.1)",
    );
    close(
        "MOSFET level 3, theta",
        i(&still(&c)),
        1e-3 * (2.3 - 0.05) * 0.1 / 1.23,
        1e-3,
    );
    // Speed that runs out: 1 / (1 + Vds u0 / (vmax L)).
    let c = read(
        "V1 d 0 0.1\nV2 g 0 3\nM1 d g 0 0 mx W=10u L=1u\n.model mx nmos(level=3 vto=0.7 kp=100u uo=600 gamma=0 phi=.6 tox=20n vmax=1e5)",
    );
    close(
        "MOSFET level 3, vmax",
        i(&still(&c)),
        1e-3 * (2.3 - 0.05) * 0.1 / (1.0 + 0.1 * 0.06 / (1e5 * 1e-6)),
        1e-3,
    );
    // The body pulled below the source raises the threshold.
    let c = read(
        "V1 d 0 5\nV2 g 0 3\nV3 b 0 -2\nM1 d g 0 b mx W=10u L=1u\n.model mx nmos(vto=0.7 kp=100u gamma=.5 phi=.6)",
    );
    let vt = 0.7 + 0.5 * (2.6f64.sqrt() - 0.6f64.sqrt());
    close(
        "MOSFET, body effect",
        i(&still(&c)),
        0.5e-3 * (3.0 - vt) * (3.0 - vt),
        1e-3,
    );
}

#[test]
fn opamps() {
    // Sallen and Key, equal parts, unity gain: Q of a half; the op-amp is far faster.
    let c = read(
        "VIN in 0 AC 1\nR1 in a 10k\nR2 a b 10k\nC1 a o 10n\nC2 b 0 10n\nVP vp 0 15\nVN vn 0 -15\nU1 b o o vp vn oa\n.model oa opamp(gain=1e6 gbw=100meg slew=100meg)",
    );
    let f = 1.0 / (2.0 * PI * 1e-4);
    close(
        "Op-amp filter at its corner",
        size(gain(&c, "o", &[f])[0]),
        0.5,
        0.05,
    );
    close(
        "Op-amp filter, a decade up",
        size(gain(&c, "o", &[10.0 * f])[0]),
        1.0 / 101.0,
        0.5,
    );
    // Gain of 10 with 1 MHz of bandwidth: 11 times the noise gain, so 90.9 kHz.
    let c = read(
        "VIN in 0 AC 1\nR1 in m 1k\nR2 m o 10k\nVP vp 0 15\nVN vn 0 -15\nU1 0 m o vp vn oa\n.model oa opamp(gain=1e6 gbw=1meg rout=1)",
    );
    let g = gain(&c, "o", &[10.0, 1e6 / 11.0]);
    close("Inverting amplifier", size(g[0]), 10.0, 0.01);
    close(
        "Inverting amplifier at its corner",
        size(g[1]),
        10.0 / 2f64.sqrt(),
        0.1,
    );
    // A follower asked to jump: it goes at its own pace, and stops at its rails.
    let c = read(
        "VIN in 0 PULSE(-20 20 0 1n 1n 1)\nVP vp 0 15\nVN vn 0 -15\nU1 in o o vp vn oa\nRL o 0 1meg\n.model oa opamp(slew=.5meg gbw=1meg top=1.5 bottom=1.5)",
    );
    let t = time(&c, 100e-6, false, false);
    let y = curve(&c, &t, "o");
    let at = |v: f64| {
        (1..y.len())
            .find(|k| y[*k] >= v)
            .map(|k| t.at[k - 1] + (t.at[k] - t.at[k - 1]) * (v - y[k - 1]) / (y[k] - y[k - 1]))
            .unwrap()
    };
    close("Op-amp slew", 20.0 / (at(10.0) - at(-10.0)), 0.5e6, 0.5);
    close("Op-amp upper limit", y[y.len() - 1], 13.5, 0.5);
}

#[test]
fn timer_555() {
    // RA 10k, RB 100k, 10n. The formula takes a perfect discharge pin.
    let c = read(
        "V1 vcc 0 5\nRA vcc dis 10k\nRB dis cap 100k\nC1 cap 0 10n\nX1 0 cap out vcc ctrl cap dis vcc tessel_7555\nC2 ctrl 0 10n\nRL out 0 100k",
    );
    let mut s = Solver::new(&c, &GO).unwrap();
    let t = s
        .time(
            &Over {
                seconds: 5e-3 + 10.0 * LN_2 * 210e-5,
                step: 0.0,
                cold: true,
                gear: false,
                from: 5e-3,
            },
            &no_meters(c.elems.len()),
            &mut |_, _| {},
        )
        .unwrap();
    let m = measure(&t.at, &curve(&c, &t, "out"));
    close(
        "555 as an oscillator, frequency",
        m.hz.unwrap(),
        1.0 / (LN_2 * 210e3 * 10e-9),
        0.3,
    );
    // From one edge up to the next down and up again, in the middle of the run.
    let y = curve(&c, &t, "out");
    let edges: Vec<(f64, bool)> = (1..y.len())
        .filter(|k| (y[*k] > 2.5) != (y[k - 1] > 2.5))
        .map(|k| (t.at[k], y[k] > 2.5))
        .collect();
    let k = edges.iter().position(|e| e.1).unwrap();
    close(
        "555, share of the time high",
        (edges[k + 1].0 - edges[k].0) / (edges[k + 2].0 - edges[k].0),
        110.0 / 210.0,
        0.5,
    );
}

#[test]
fn ring_oscillator() {
    // Three stages: a comparator with a line at half the supply, then R and C.
    // Each delay solves the same sum, so the period is known.
    let mut text = String::from("VDD v 0 5\n");
    for i in 0..3 {
        text += &format!(
            "B{i} o{i} 0 V=if(V(c{})>2.5,0,5)\nR{i} o{i} c{i} 1k\nC{i} c{i} 0 1n{}\n",
            (i + 2) % 3,
            if i == 0 { " IC=1" } else { "" }
        );
    }
    let c = read(&text);
    let t = time(&c, 60e-6, true, false);
    let k = t.at.iter().position(|t| *t > 20e-6).unwrap();
    let hz = measure(&t.at[k..], &curve(&c, &t, "c0")[k..]).hz.unwrap();
    // With z = exp(-T/6 / RC): 1/2 = 1/(1 + z^3) * z, that is z^3 - 2z + 1 = 0.
    let z = (5f64.sqrt() - 1.0) / 2.0;
    close(
        "Ring of three, frequency",
        hz,
        1.0 / (6.0 * -z.ln() * 1e-6),
        1.0,
    );
    // The same with transistors has no formula; it must swing from rail to rail.
    let mut text = String::from(
        "VDD v 0 5\n.model n nmos(vto=.8 kp=100u lambda=.02 tox=20n)\n.model p pmos(vto=-.8 kp=40u lambda=.02 tox=20n)\n",
    );
    for i in 0..5 {
        text += &format!(
            "MN{i} o{i} o{j} 0 0 n W=2u L=1u\nMP{i} o{i} o{j} v v p W=5u L=1u\nC{i} o{i} 0 20f{}\n",
            if i == 0 { " IC=2" } else { "" },
            j = (i + 4) % 5
        );
    }
    let c = read(&text);
    let t = time(&c, 100e-9, true, false);
    let k = t.at.iter().position(|t| *t > 50e-9).unwrap();
    let m = measure(&t.at[k..], &curve(&c, &t, "o0")[k..]);
    println!(
        "| Ring of five with MOSFETs | {:.3e} Hz, {:.2} to {:.2} V | | |",
        m.hz.unwrap(),
        m.low,
        m.high
    );
    assert!(m.low < 0.5 && m.high > 4.5 && m.hz.unwrap() > 1e7);
}

#[test]
fn buck_converter() {
    // 12 V, on 5 of 10 us, an ideal switch and a diode that drops little.
    let c = read(
        "V1 in 0 12\nVG g 0 PULSE(0 5 0 10n 10n 4.99u 10u)\nS1 in sw g 0 sx\nD1 0 sw dx\nL1 sw out 100u\nC1 out 0 100u\nR1 out 0 5\n.model sx sw(ron=1m roff=10meg vt=2.5)\n.model dx d(is=1e-6 n=.1)",
    );
    let mut s = Solver::new(&c, &GO).unwrap();
    let t = s
        .time(
            &Over {
                seconds: 12e-3,
                step: 0.0,
                cold: true,
                gear: false,
                from: 11.8e-3,
            },
            &no_meters(c.elems.len()),
            &mut |_, _| {},
        )
        .unwrap();
    let out = measure(&t.at, &curve(&c, &t, "out"));
    close("Buck converter, volts out", out.mean, 6.0, 1.0);
    let coil = measure(&t.at, &curve(&c, &t, "i:l1"));
    close(
        "Buck converter, ripple in the coil",
        coil.high - coil.low,
        6.0 * 5e-6 / 100e-6,
        1.5,
    );
    close(
        "Buck converter, ripple out",
        out.high - out.low,
        0.3 * 10e-6 / (8.0 * 100e-6),
        3.0,
    );
}

#[test]
fn noise_of_resistors() {
    // 4kTR, and kT/C in all.
    let c = read("VIN a 0 0\nR1 a b 10k\nC1 b 0 1n");
    let mut s = still(&c);
    let hz: Vec<f64> = (0..=4000)
        .map(|i| 0.1 * 10f64.powf(i as f64 / 4000.0 * 9.0))
        .collect();
    let (n, _) = s.noise(&hz, c.find("b").unwrap()).unwrap();
    close(
        "Noise of 10 kΩ",
        n[0].sqrt(),
        (4.0 * K * 300.15 * 1e4).sqrt(),
        1e-3,
    );
    let sum: f64 = (1..hz.len())
        .map(|k| 0.5 * (n[k] + n[k - 1]) * (hz[k] - hz[k - 1]))
        .sum();
    close(
        "Noise of R and C in all",
        sum.sqrt(),
        (K * 300.15 / 1e-9).sqrt(),
        0.1,
    );
}

#[test]
fn circuits_that_are_hard_to_start() {
    // Two transistors that hold each other off: 1.38 RC for each round.
    let c = read(
        "VCC v 0 9\nR1 v c1 1k\nR2 v b2 47k\nR3 v b1 47k\nR4 v c2 1k\nC1 c1 b2 100n IC=1\nC2 c2 b1 100n\nQ1 c1 b1 0 2n3904\nQ2 c2 b2 0 2n3904",
    );
    let t = time(&c, 60e-3, true, false);
    let k = t.at.iter().position(|t| *t > 20e-3).unwrap();
    let hz = measure(&t.at[k..], &curve(&c, &t, "c1")[k..]).hz.unwrap();
    // The base starts Vcc - Vbe below, and climbs to Vbe through 47k.
    let half = 47e3 * 100e-9 * ((2.0 * 9.0 - 0.7 - 0.1) / (9.0 - 0.7f64)).ln();
    close(
        "Two-transistor blinker, frequency",
        hz,
        1.0 / (2.0 * half),
        5.0,
    );
    for (name, text, net, want) in [
        (
            "cross-coupled latch",
            "V1 v 0 5\nM1 a b 0 0 n W=2u L=1u\nM2 a b v v p W=5u L=1u\nM3 b a 0 0 n W=2u L=1u\nM4 b a v v p W=5u L=1u\n.model n nmos(vto=.8 kp=100u)\n.model p pmos(vto=-.8 kp=40u)",
            "a",
            None,
        ),
        (
            "push-pull stage in a loop",
            "VP p 0 12\nVN n 0 -12\nVI i 0 3\nU1 i o d p n tl071\nQ1 p d o 2n3904\nQ2 n d o 2n3906\nRL o 0 1k",
            "o",
            Some(3.0),
        ),
        (
            "ten diodes in a row",
            "V1 a 0 20\nR1 a n0 1k\nD0 n0 n1 1n4148\nD1 n1 n2 1n4148\nD2 n2 n3 1n4148\nD3 n3 n4 1n4148\nD4 n4 n5 1n4148\nD5 n5 n6 1n4148\nD6 n6 n7 1n4148\nD7 n7 n8 1n4148\nD8 n8 n9 1n4148\nD9 n9 0 1n4148",
            "n5",
            None,
        ),
        (
            "zener follower",
            "V1 a 0 15\nR1 a z 1k\nD1 0 z zz\nQ1 a z o 2n2222\nRL o 0 100\n.model zz d(bv=5.6 ibv=5m nbv=1.5)",
            "o",
            Some(4.85),
        ),
        (
            "comparator that pulls down",
            "V1 v 0 5\nVA a 0 1\nVB b 0 2\nU1 a b o v 0 lm393\nR1 v o 10k",
            "o",
            Some(0.015),
        ),
    ] {
        let v = volts(&still(&read(text)), net);
        println!("| {name} | {v:.4} | | |");
        if let Some(w) = want {
            assert!((v - w).abs() < 0.12, "{name}: {v}");
        }
    }
}

#[test]
fn regulator_and_zener() {
    let c = read(
        "V1 in 0 9\nU1 in 0 out rx\nR1 out 0 50\n.model rx regulator(vout=5 drop=1.2 imax=1 iq=5m)",
    );
    close("Regulator", volts(&still(&c), "out"), 5.0, 0.05);
    let c = read(
        "V1 in 0 5.5\nU1 in 0 out rx\nR1 out 0 50\n.model rx regulator(vout=5 drop=1.2 imax=1 iq=5m)",
    );
    close(
        "Regulator short of volts",
        volts(&still(&c), "out"),
        4.3,
        0.05,
    );
}

// The rest goes through the design, as the window does.

/// Name, kind, value and fields.
type Said<'a> = (&'a str, &'a str, &'a str, &'a [(&'a str, &'a str)]);
fn design(parts: &[Said], nets: &[(&str, &str)]) -> Design {
    let mut d = Design::default();
    for (i, (name, kind, value, fields)) in parts.iter().enumerate() {
        d.parts.push(Part {
            id: i as u32 + 1,
            name: name.to_string(),
            kind: kind.to_string(),
            value: value.to_string(),
            fields: fields
                .iter()
                .map(|f| (f.0.to_string(), f.1.to_string()))
                .collect::<BTreeMap<_, _>>(),
            ..Default::default()
        });
    }
    for (name, pins) in nets {
        let pins = pins
            .split(' ')
            .map(|p| {
                let (n, pin) = p.split_once('.').unwrap();
                Pin {
                    part: parts.iter().position(|x| x.0 == n).unwrap() as u32 + 1,
                    pin: pin.into(),
                }
            })
            .collect();
        d.nets.push(Net {
            name: name.to_string(),
            pins,
            ..Default::default()
        });
    }
    d
}
fn ask(d: &Design, a: Value) -> Value {
    super::call(d, &a, &GO).unwrap()
}

#[test]
fn a_design_runs_and_says_what_is_hot() {
    let d = design(
        &[
            ("J1", "connector", "", &[("sim.source", "1 2 V 12")]),
            ("R1", "resistor", "100", &[("power", "1/4W")]),
            ("D1", "led", "red", &[]),
        ],
        &[
            ("VIN", "J1.1 R1.1"),
            ("A", "R1.2 D1.2"),
            ("GND", "J1.2 D1.1"),
        ],
    );
    let v = ask(&d, json!({"do": "still"}));
    let r = &v["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "R1")
        .unwrap()
        .clone();
    assert!(
        r["over"] == true && (r["watts"].as_f64().unwrap() - 1.0).abs() < 0.1,
        "{r}"
    );
    assert!((r["amps"]["1"].as_f64().unwrap() - 0.1).abs() < 0.01);
    // What the parts take, the source gives.
    let sum: f64 = v["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["watts"].as_f64().unwrap())
        .sum();
    assert!(sum.abs() < 1e-5, "{sum}");
    let said = super::tell(&d, &json!({"run": "still"}), &GO).unwrap();
    println!("{said}");
    assert!(
        said.contains("VIN 12 V") && said.contains("Warning: R1 takes") && said.contains("LED"),
        "{said}"
    );
}

#[test]
fn every_run_answers_for_a_design() {
    let d = design(
        &[
            (
                "V1",
                "sim_source",
                "",
                &[("sim.source", "1 2 V SIN(0 1 1k) AC 1")],
            ),
            ("R1", "resistor", "1k", &[]),
            ("C1", "capacitor", "159.155n", &[]),
        ],
        &[
            ("IN", "V1.1 R1.1"),
            ("OUT", "R1.2 C1.1"),
            ("GND", "V1.2 C1.2"),
        ],
    );
    let t = ask(&d, json!({"do": "time", "seconds": "3m"}));
    assert!(
        t["at"].as_array().unwrap().len() > 100
            && t["volts"]["OUT"].is_array()
            && t["amps"]["2"].is_array()
    );
    let f = super::tell(
        &d,
        &json!({"run": "frequency", "from": 10, "to": 1e5, "nets": ["OUT"]}),
        &GO,
    )
    .unwrap();
    assert!(
        f.contains("3 dB down above 1 kHz") || f.contains("3 dB down above 1.00"),
        "{f}"
    );
    let s = ask(
        &d,
        json!({"do": "sweep", "source": "R1", "from": 100, "to": 1000, "points": 5}),
    );
    assert_eq!(
        (s["at"].as_array().unwrap().len(), s["unit"].as_str()),
        (5, Some("Ω"))
    );
    let n = ask(&d, json!({"do": "noise", "net": "OUT"}));
    assert_eq!(n["from"][0]["name"], "R1");
    let w = super::tell(&d, &json!({"run": "time"}), &GO).unwrap();
    assert!(w.contains("1 kHz"), "{w}");
}

#[test]
fn a_circuit_without_an_answer_says_why() {
    let src: &[(&str, &str)] = &[("sim.source", "1 2 V 5")];
    let says = |d: &Design| ask(d, json!({"do": "still"}))["problem"].clone();
    let p = says(&design(
        &[
            ("V1", "sim_source", "", src),
            ("C1", "capacitor", "1u", &[]),
            ("C2", "capacitor", "1u", &[]),
        ],
        &[
            ("A", "V1.1 C1.1"),
            ("MID", "C1.2 C2.1"),
            ("GND", "V1.2 C2.2"),
        ],
    ));
    assert!(
        p["says"].as_str().unwrap().contains("Net MID is floating"),
        "{p}"
    );
    let p = says(&design(
        &[
            ("V1", "sim_source", "", src),
            ("V2", "sim_source", "", &[("sim.source", "1 2 V 3")]),
            ("R1", "resistor", "1k", &[]),
        ],
        &[("A", "V1.1 V2.1 R1.1"), ("GND", "V1.2 V2.2 R1.2")],
    ));
    assert!(
        p["says"]
            .as_str()
            .unwrap()
            .starts_with("V1 and V2 are joined straight across"),
        "{p}"
    );
    let p = says(&design(
        &[
            ("V1", "sim_source", "", src),
            ("L1", "inductor", "10u", &[]),
        ],
        &[("A", "V1.1 L1.1"), ("GND", "V1.2 L1.2")],
    ));
    assert!(p["says"].as_str().unwrap().contains("without end"), "{p}");
    let mut d = design(
        &[
            ("V1", "sim_source", "", src),
            ("U1", "microcontroller", "ATmega328P", &[]),
            ("R1", "resistor", "1k", &[]),
        ],
        &[("A", "V1.1 U1.7 R1.1"), ("GND", "V1.2 U1.8 R1.2")],
    );
    let p = says(&d);
    assert!(p["leave"] == true && p["parts"] == json!([2]), "{p}");
    d.parts[1].fields.insert("sim.skip".into(), "yes".into());
    assert!(says(&d).is_null());
    assert!(
        says(&design(&[("R1", "resistor", "1k", &[])], &[("A", "R1.1")]))["says"]
            .as_str()
            .unwrap()
            .starts_with("Nothing drives")
    );
    assert!(
        says(&Design::default())["says"]
            .as_str()
            .unwrap()
            .starts_with("There is no circuit")
    );
}

#[test]
fn a_makers_model_is_used_and_its_mistakes_are_told() {
    let sub = ".subckt BUF in out\nE1 x 0 in 0 2\nR1 x out 1\n.ends";
    let mut d = design(
        &[
            ("V1", "sim_source", "", &[("sim.source", "1 2 V 5")]),
            (
                "U1",
                "driver",
                "BUF",
                &[("sim.model", sub), ("sim.pins", "3 5")],
            ),
            ("R1", "resistor", "1", &[]),
        ],
        &[("A", "V1.1 U1.3"), ("B", "U1.5 R1.1"), ("GND", "V1.2 R1.2")],
    );
    assert_eq!(ask(&d, json!({"do": "still"}))["volts"]["B"], 5.0);
    d.parts[1].fields.insert(
        "sim.model".into(),
        sub.replace("R1 x out 1", "J1 x out 1 jj"),
    );
    let p = ask(&d, json!({"do": "still"}))["problem"]["says"].clone();
    assert!(p.as_str().unwrap().contains("\"J\""), "{p}");
}

#[test]
fn it_stops_when_told() {
    let stop = AtomicBool::new(true);
    let d = design(
        &[("V1", "battery", "9", &[]), ("R1", "resistor", "1k", &[])],
        &[("A", "V1.1 R1.1"), ("GND", "V1.2 R1.2")],
    );
    assert_eq!(
        super::call(&d, &json!({"do": "time"}), &stop).unwrap_err(),
        "Stopped."
    );
    assert!(build(&d, 27.0, false).is_ok());
}

#[test]
fn too_many_swings_stay_true() {
    let d = design(
        &[
            (
                "V1",
                "sim_source",
                "",
                &[("sim.source", "1 2 V SIN(0 1 1k)")],
            ),
            ("R1", "resistor", "1k", &[]),
            ("C1", "capacitor", "10n", &[]),
        ],
        &[("A", "V1.1 R1.1"), ("B", "R1.2 C1.1"), ("GND", "V1.2 C1.2")],
    );
    let a = ask(&d, json!({"do": "time", "seconds": "5"}));
    let row = |v: &Value| {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect::<Vec<_>>()
    };
    let m = super::answer::measure(&row(&a["at"]), &row(&a["volts"]["B"]));
    assert!(m.hz.is_some_and(|f| (f - 1000.0).abs() < 1.0), "{:?}", m.hz);
    assert!(
        (m.rms - 0.5f64.sqrt() / (1.0f64 + 0.0628f64.powi(2)).sqrt()).abs() < 2e-3,
        "{}",
        m.rms
    );
    assert!(
        a["warnings"].to_string().contains("too many swings"),
        "{}",
        a["warnings"]
    );
}

#[test]
fn a_blinker_runs_over_time_without_being_told_how() {
    let d = json!({"area": "said", "do": "starter", "name": "LED blinker"});
    let d = crate::board::call(&d, &AtomicBool::new(false)).unwrap();
    let d: Design = serde_json::from_value(d).unwrap();
    let a = ask(&d, json!({"do": "time"}));
    let row = |v: &Value| -> Vec<f64> {
        (v.as_array().unwrap().iter())
            .map(|x| x.as_f64().unwrap())
            .collect()
    };
    let m = super::answer::measure(&row(&a["at"]), &row(&a["volts"]["OUT"]));
    assert!(m.hz.is_some_and(|f| (0.7..1.5).contains(&f)), "{:?}", m.hz);
    assert!(a["notes"].to_string().contains("power off"), "{a:.300}");
}
