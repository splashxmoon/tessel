//! The motion engine against answers known from mechanics. Each test says
//! what it is held to; run with --nocapture to see what was measured.
use std::f64::consts::PI;
use std::sync::atomic::AtomicBool;
use tessel::motion::{self, Report, Track};
use tessel::script::{Model, build_simple};
use tessel::stress::{self, Load};

const G: f64 = 9.80665;
/// 6061 in kg per mm3.
const ALU: f64 = 2.70e-6;

fn run(src: &str) -> (Model, Report, Track) {
    let m = build_simple(src).unwrap();
    let setup = m.motion.clone().expect("the script says how it moves");
    let (r, t) = motion::run(&m, &setup, &AtomicBool::new(false), &|_| {}).unwrap();
    assert_eq!(t.times.len(), t.poses.len());
    for j in &r.joints {
        for l in [
            &j.angle_or_mm,
            &j.speed,
            &j.force_n,
            &j.torque_nm,
            &j.power_w,
        ] {
            assert_eq!(l.len(), t.times.len());
            assert!(l.iter().all(|v| v.is_finite()));
        }
    }
    (m, r, t)
}
fn fails(src: &str) -> String {
    match build_simple(src) {
        Err(e) => e,
        Ok(m) => {
            let r = motion::run(
                &m,
                &m.motion.clone().unwrap(),
                &AtomicBool::new(false),
                &|_| {},
            );
            r.expect_err("this should not work")
        }
    }
}
/// Within a share of the reference, which is told.
fn near(what: &str, got: f64, want: f64, share: f64) {
    let off = (got - want).abs() / want.abs();
    println!("{what}: {got:.7} against {want:.7}, off by {off:.2e} (allowed {share:.0e})");
    assert!(off <= share, "{what}: {got} against {want}");
}
fn within(what: &str, got: f64, want: f64, most: f64) {
    let off = (got - want).abs();
    println!("{what}: {got:.7} against {want:.7}, off by {off:.2e} (allowed {most:.0e})");
    assert!(off <= most, "{what}: {got} against {want}");
}
/// Where a point of a part as built is at a frame.
fn at(t: &Track, frame: usize, part: &str, p: [f64; 3]) -> [f64; 3] {
    let i = t.parts.iter().position(|n| n == part).unwrap();
    let [x, y, z, a, b, c, w] = t.poses[frame][i].map(f64::from);
    let u = [a, b, c];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let s = cross(u, p);
    let s = [0, 1, 2].map(|k| s[k] + w * p[k]);
    let s = cross(u, s);
    [0, 1, 2].map(|k| p[k] + 2.0 * s[k] + [x, y, z][k])
}
fn joint<'a>(r: &'a Report, n: &str) -> &'a motion::JointReport {
    r.joints.iter().find(|j| j.name == n).unwrap()
}
fn last(l: &[f32]) -> f64 {
    f64::from(*l.last().unwrap())
}

/// A bar swinging 60 degrees each way. Its period is known for any swing
/// from the arithmetic-geometric mean, and the pull on the pivot at the
/// bottom from its speed there.
#[test]
fn pendulum_period() {
    let (l, w) = (0.2, 0.01);
    let (_, r, t) = run(
        r#"part("bar", box(10, 10, 200).move(0, 0, -200).rotate(0, -60, 0)); made_of("bar", "6061");
           hinge("pivot", "ground", "bar", [0, 0, 0], [0, 1, 0]); motion_time(8, 250);"#,
    );
    let k2: f64 = (l * l + w * w) / 12.0 + l * l / 4.0;
    let slow = (G * l / 2.0 / k2).sqrt();
    let (mut a, mut b) = (1.0, 30f64.to_radians().cos());
    for _ in 0..20 {
        (a, b) = ((a + b) / 2.0, f64::sqrt(a * b));
    }
    let want = 2.0 * PI / slow / a;
    let j = joint(&r, "pivot");
    // It hangs straight 60 degrees from where it was built.
    let way = f64::from(j.angle_or_mm[20]).signum();
    let far: Vec<f64> = j
        .angle_or_mm
        .iter()
        .map(|v| f64::from(*v) * way - 60.0)
        .collect();
    let mut hits = Vec::new();
    for i in 1..far.len() {
        if far[i - 1] < 0.0 && far[i] >= 0.0 {
            let k = -far[i - 1] / (far[i] - far[i - 1]);
            hits.push(f64::from(t.times[i - 1]) * (1.0 - k) + f64::from(t.times[i]) * k);
        }
    }
    let swings = hits.len() - 1;
    assert!(swings >= 8);
    near(
        "pendulum period, s",
        (hits[swings] - hits[0]) / swings as f64,
        want,
        2e-6,
    );
    let kg = l * w * w * 1e9 * ALU;
    let pull = kg * G * (1.0 + (l / 2.0).powi(2) / k2);
    let most = j.force_n.iter().copied().fold(0.0, f32::max);
    near("pull at the bottom, N", f64::from(most), pull, 1e-3);
    println!("pendulum energy drift {:.1e}", r.energy_drift);
    assert!(r.energy_drift < 1e-5);
}

/// A square block on a point, 50 mm along its axis, leaning 30 degrees and
/// spinning at 3000 rpm: started at the steady rate it must go round at that
/// rate without nodding.
#[test]
fn spinning_top_precession() {
    let (a, h, l) = (0.04, 0.02, 0.05);
    let lean = 30f64.to_radians();
    let kg = a * a * h * 1e9 * ALU;
    let i3 = kg * a * a / 6.0;
    let i1 = kg * ((a * a + h * h) / 12.0 + l * l);
    let spin = 3000.0 * PI / 30.0;
    // I3 w3 p - I1 p^2 cos(lean) = m g l
    let (p, q) = (
        i3 * spin / (i1 * lean.cos()),
        kg * G * l / (i1 * lean.cos()),
    );
    let round = p / 2.0 - (p * p / 4.0 - q).sqrt();
    let e = [lean.sin(), 0.0, lean.cos()];
    let own = spin - round * lean.cos();
    let w = [own * e[0], 0.0, own * e[2] + round];
    let c = e.map(|x| x * l * 1e3);
    let v = w[2] * c[0] - w[0] * c[2];
    let rpm = w.map(|x| x * 30.0 / PI);
    let (_, r, t) = run(&format!(
        r#"part("top", box(40, 40, 20).move(0, 0, 40).rotate(0, 30, 0)); made_of("top", "6061");
           ball("tip", "ground", "top", [0, 0, 0]);
           launch("top", [0, {v}, 0], [{}, 0, {}]); motion_time(2, 200);"#,
        rpm[0], rpm[2]
    ));
    let (mut angle, mut before) = (0.0, 0.0f64);
    let mut nod = 0.0f64;
    for i in 0..t.times.len() {
        let p = at(&t, i, "top", c);
        let now = p[1].atan2(p[0]);
        angle += (now - before + PI).rem_euclid(2.0 * PI) - PI;
        before = now;
        nod = nod.max((p[2].clamp(-50.0, 50.0) / 50.0).acos().to_degrees() - 30.0);
    }
    near("top precession, rad/s", angle / 2.0, round, 2e-4);
    println!(
        "nods by {nod:.1e} degrees, energy drift {:.1e}",
        r.energy_drift
    );
    assert!(nod < 0.01);
}

/// The guide's own example: the piston against the formula at every frame,
/// and the crank's motor against the energy it puts in.
#[test]
fn crank_and_piston_follow_the_formula() {
    let guide = tessel::script::LANGUAGE;
    let from = guide.find("MOTION EXAMPLE").unwrap();
    let to = from + guide[from..].find("\n\n").unwrap();
    let src: Vec<&str> = guide[from..to].lines().skip(1).collect();
    let (_, r, t) = run(&src.join("\n"));
    let (shaft, bore) = (joint(&r, "shaft"), joint(&r, "bore"));
    let (mut worst, mut turned, mut open) = (0.0f64, 0.0f64, 0.0f64);
    for i in 0..t.times.len() {
        let s = f64::from(t.times[i]);
        let turn = if s < 0.1 {
            1800.0 * s * s / 0.2
        } else {
            1800.0 * (s - 0.05)
        };
        turned = turned.max((f64::from(shaft.angle_or_mm[i]) - turn).abs());
        let (y, x) = turn.to_radians().sin_cos();
        let want = 20.0 * x + (3600.0 - 400.0 * y * y).sqrt() - 80.0;
        worst = worst.max((f64::from(bore.angle_or_mm[i]) - want).abs());
        for (a, b, p) in [
            ("crank", "rod", [20.0, 0.0, 4.0]),
            ("rod", "piston", [80.0, 0.0, 8.0]),
        ] {
            let (p, q) = (at(&t, i, a, p), at(&t, i, b, p));
            open = open.max((0..3).map(|k| (p[k] - q[k]).abs()).fold(0.0, f64::max));
        }
    }
    within("piston position, worst of all frames, mm", worst, 0.0, 1e-4);
    within("crank angle, worst, degrees", turned, 0.0, 2e-4);
    within("gap in the joints, worst, mm", open, 0.0, 2e-5);
    // Turning steadily, the motor's work over whole turns is nothing.
    let whole: f64 = (0..60)
        .map(|k| f64::from(shaft.power_w[20 + k]))
        .sum::<f64>()
        / 60.0;
    let most = shaft.power_w[20..]
        .iter()
        .fold(0.0f32, |a, v| a.max(v.abs()));
    println!(
        "mean power {whole:.1e} W beside a peak of {most:.3} W, drift {:.1e}",
        r.energy_drift
    );
    assert!(whole.abs() < 1e-3 * f64::from(most));
    assert!(r.energy_drift < 1e-3, "{}", r.energy_drift);
    assert!(
        r.withheld.iter().any(|w| w.starts_with("force_n")),
        "{:?}",
        r.withheld
    );
    assert_eq!(r.hits.len(), 0, "{:?}", r.hits);
}

/// 20 teeth on 40, then 15 on 45: 6 to 1, turning the same way.
#[test]
fn gear_train_ratio_and_torque() {
    let train = r#"
        part("in", cylinder(10, 5)); part("mid", cylinder(20, 5).move(30, 0, 0)); part("out", cylinder(30, 5).move(80, 0, 0));
        for p in ["in", "mid", "out"] { made_of(p, "steel"); }
        hinge("a", "ground", "in", [0, 0, 0], [0, 0, 1]);
        hinge("b", "ground", "mid", [30, 0, 0], [0, 0, 1]);
        hinge("c", "ground", "out", [80, 0, 0], [0, 0, 1]);
        gear_pair("a", "b", 20, 40); gear_pair("b", "c", 15, 45); motion_time(1);"#;
    let (_, r, _) = run(&format!(
        r#"{train} motor_speed("a", 600, 0.2, 5); twist_on("out", [0, 0, -1.2]);"#
    ));
    let (a, b, c) = (joint(&r, "a"), joint(&r, "b"), joint(&r, "c"));
    near(
        "middle gear",
        last(&b.angle_or_mm) / last(&a.angle_or_mm),
        -0.5,
        1e-6,
    );
    near(
        "last gear",
        last(&c.angle_or_mm) / last(&a.angle_or_mm),
        1.0 / 6.0,
        1e-6,
    );
    near("input speed, rpm", last(&a.speed), 600.0, 1e-6);
    near(
        "input torque for 1.2 N m out, N m",
        last(&a.motor),
        0.2,
        1e-6,
    );
    near("input power, W", last(&a.power_w), 0.2 * 20.0 * PI, 1e-6);
    // Balanced it stays; unbalanced it speeds up as the gears' inertia says.
    let (_, r, _) = run(&format!(
        r#"{train} motor_torque("a", 0.2); motor_torque("c", -1.2);"#
    ));
    within(
        "balanced train turns, degrees",
        last(&joint(&r, "a").angle_or_mm),
        0.0,
        1e-6,
    );
    let (m, r, _) = run(&format!(r#"{train} motor_torque("a", 0.01);"#));
    let i = |k: usize| spin_inertia(&m, k);
    let want = 0.01 / (i(0) + i(1) / 4.0 + i(2) / 36.0) * 30.0 / PI;
    near(
        "train speeds up, rpm in 1 s",
        last(&joint(&r, "a").speed),
        want,
        1e-6,
    );
}
/// kg m2 of a steel cylinder standing on z, from its many-sided outline: a
/// prism of n triangles, worked out here from its corners alone.
fn spin_inertia(m: &Model, part: usize) -> f64 {
    let (lo, hi) = m.parts[part].mesh.bounds();
    let r = f64::from(hi[0] - lo[0]) / 2.0;
    let sides = m.parts[part]
        .mesh
        .verts
        .iter()
        .filter(|v| v[2] == lo[2])
        .count() as f64;
    let a = 2.0 * PI / sides;
    let area = sides * r * r * a.sin() / 2.0;
    let kg = area * f64::from(hi[2] - lo[2]) * 7.87e-6;
    kg * r * r * (2.0 + a.cos()) / 6.0 * 1e-6
}

/// A block let go on a 30 degree slope: with friction 0.2 it slides as the
/// formula says, with 0.7 it stays.
#[test]
fn block_on_a_slope() {
    let slope = |mu: f64| {
        run(&format!(
            r#"part("slope", box(900, 100, 20).move(0, 0, -20).rotate(0, 30, 0)); fix("slope");
               part("block", box(40, 40, 20).move(-300, 0, 0).rotate(0, 30, 0)); made_of("block", "6061");
               contact("block", "slope", {mu}); motion_time(0.5, 200);"#
        ))
    };
    let far = |t: &Track| {
        let c = [-300.0 * 30f64.to_radians().cos(), 0.0, 150.0];
        let (p, q) = (at(t, 0, "block", c), at(t, t.times.len() - 1, "block", c));
        let d = [0, 1, 2].map(|k| q[k] - p[k]);
        let (s, c) = 30f64.to_radians().sin_cos();
        (d[0] * c - d[2] * s, d[0] * s + d[2] * c)
    };
    let (m, r, t) = slope(0.2);
    let a = G * (0.5 - 0.2 * 30f64.to_radians().cos());
    let (along, off) = far(&t);
    near("slides, mm", along, 0.5 * a * 0.25 * 1e3, 1e-4);
    within("lifts off the slope, mm", off, 0.0, 0.01);
    println!("slope energy drift {:.1e}", r.energy_drift);
    assert!(r.energy_drift < 1e-3);
    let (along, _) = far(&slope(0.7).2);
    within("creeps when it should hold, mm", along, 0.0, 1e-3);
    // For the stress check: what the slope pushes with holds up the weight.
    let mut sum = [0.0f64; 3];
    for l in motion::loads_at(&m, &t, &r, "block", 0.25) {
        match l {
            Load::Force { newtons, .. } => (0..3).for_each(|k| sum[k] += f64::from(newtons[k])),
            Load::Accelerate { m_s2 } => {
                (0..3).for_each(|k| sum[k] -= m_s2[k] * 40.0 * 40.0 * 20.0 * ALU)
            }
            Load::Spin { rpm, .. } => within("turns, rpm", rpm, 0.0, 1e-2),
            Load::Torque { .. } => {}
            _ => panic!("a load the motion does not make"),
        }
    }
    for s in sum {
        within("loads for the stress check add up to, N", s, 0.0, 1e-3);
    }
}

/// A bar whirled round by a motor: the pin pulls it in with m r w^2, holds up
/// its weight and carries the moment of it, and the bar is told to spin. That
/// is all in balance, so the stress check takes it with nothing holding it,
/// and finds the pull the formula gives halfway along.
#[test]
fn a_whirled_bar_hands_its_loads_to_the_stress_check() {
    let (m, r, t) = run(r#"
        part("bar", box(100, 10, 10).move(50, 0, 0)); made_of("bar", "6061");
        hinge("pin", "ground", "bar", [0, 0, 5], [0, 0, 1]); motor_speed("pin", 3000); start_speed("pin", 3000);
        motion_time(0.05, 200);"#);
    let (kg, w) = (100.0 * 10.0 * 10.0 * ALU, 3000.0 * PI / 30.0);
    let loads = motion::loads_at(&m, &t, &r, "bar", 0.02);
    let mut sum = [0.0f64; 3];
    for l in &loads {
        match l {
            Load::Force { newtons, .. } => {
                near(
                    "pin pulls in, N",
                    -newtons[0] as f64,
                    kg * 0.05 * w * w,
                    1e-3,
                );
                (0..3).for_each(|k| sum[k] += f64::from(newtons[k]));
            }
            Load::Torque { newton_metres, .. } => {
                near(
                    "pin carries the droop, N m",
                    -newton_metres[1] as f64,
                    kg * G * 0.05,
                    1e-2,
                );
            }
            Load::Accelerate { m_s2 } => (0..3).for_each(|k| sum[k] -= m_s2[k] * kg),
            Load::Spin { axis, rpm, centre } => {
                near("spins at, rpm", *rpm, 3000.0, 1e-4);
                assert!(axis[2] > 0.999 * w as f32 && centre[0] == 50.0);
            }
            _ => panic!("a load the motion does not make"),
        }
    }
    assert_eq!(loads.len(), 4);
    for s in sum {
        within("out of balance, N", s, 0.0, 0.05);
    }
    let s = stress::Settings {
        cells: 40,
        material: stress::material("6061").unwrap(),
        holds: Vec::new(),
        loads,
    };
    let (_, f) = stress::run(&m.parts[0].mesh, &s, None, &AtomicBool::new(false), &|_| {}).unwrap();
    // Halfway along: density w^2 (L^2 - x^2) / 2 pulls, and a little bending.
    let want = 2700.0 * w * w * (0.01 - 0.0025) / 2.0 * 1e-6;
    let i = |k: usize, mm: f32| ((mm - f.origin[k]) / f.cell).round() as usize;
    let at = (i(2, 5.0) * f.dims[1] + i(1, 0.0)) * f.dims[0] + i(0, 50.0);
    near("stress halfway, MPa", f.data[at][3] as f64, want, 0.05);
}

/// A four-bar linkage swinging freely for 10 s keeps its energy and its joints.
#[test]
fn free_linkage_keeps_its_energy() {
    let bar = |n: &str, a: [f64; 2], b: [f64; 2], y: f64| {
        format!(
            r#"part("{n}", hull([cylinder(5, 4).rotate(90, 0, 0).move({}, {y}, {}), cylinder(5, 4).rotate(90, 0, 0).move({}, {y}, {})])); made_of("{n}", "steel");"#,
            a[0], a[1], b[0], b[1]
        )
    };
    let (_, r, t) = run(&format!(
        r#"{}{}{}
           hinge("A", "ground", "crank", [0, 0, 0], [0, 1, 0]); hinge("B", "crank", "link", [0, 0, 40], [0, 1, 0]);
           hinge("C", "link", "rocker", [100, 0, 80], [0, 1, 0]); hinge("D", "ground", "rocker", [100, 0, 0], [0, 1, 0]);
           start_speed("A", 200); motion_time(10);"#,
        bar("crank", [0.0, 0.0], [0.0, 40.0], 0.0),
        bar("link", [0.0, 40.0], [100.0, 80.0], 5.0),
        bar("rocker", [100.0, 80.0], [100.0, 0.0], 10.0),
    ));
    within("linkage energy drift in 10 s", r.energy_drift, 0.0, 1e-3);
    let mut open = 0.0f64;
    for i in 0..t.times.len() {
        let (p, q) = (
            at(&t, i, "link", [100.0, 0.0, 80.0]),
            at(&t, i, "rocker", [100.0, 0.0, 80.0]),
        );
        open = open.max((0..3).map(|k| (p[k] - q[k]).abs()).fold(0.0, f64::max));
    }
    within("linkage gap after 10 s, mm", open, 0.0, 5e-5);
    println!(
        "turned {:.0} degrees; {:?}",
        last(&joint(&r, "A").angle_or_mm),
        r.notes
    );
}

/// A motor with a falling torque line brings a disc up to speed along an
/// exponential; one with steady torque along a straight line.
#[test]
fn motor_spins_up_an_inertia() {
    let disc = r#"part("disc", cylinder(40, 10)); made_of("disc", "steel");
        hinge("j", "ground", "disc", [0, 0, 0], [0, 0, 1]);"#;
    let (m, r, t) = run(&format!(
        r#"{disc} motor_curve("j", [[0, 0.5], [3000, 0]]); motion_time(1);"#
    ));
    let i = spin_inertia(&m, 0);
    let top = 100.0 * PI;
    let slow = i * top / 0.5;
    let j = joint(&r, "j");
    let mut worst = 0.0f64;
    for (s, v) in t.times.iter().zip(&j.speed) {
        let want = 3000.0 * (1.0 - (-f64::from(*s) / slow).exp());
        worst = worst.max((f64::from(*v) - want).abs());
    }
    within("speed on the way up, worst, rpm", worst, 0.0, 0.03);
    let (_, r, _) = run(&format!(
        r#"{disc} motor_torque("j", 0.1); motion_time(1);"#
    ));
    near(
        "steady torque, rpm after 1 s",
        last(&joint(&r, "j").speed),
        0.1 / i * 30.0 / PI,
        1e-5,
    );
    assert!(r.energy_drift < 1e-6, "{}", r.energy_drift);
    // Friction eats a known share of a driven joint's torque.
    let (_, r, _) = run(&format!(
        r#"{disc} motor_speed("j", 500, 0.2); joint_friction("j", 0.05); motion_time(0.5);"#
    ));
    near(
        "motor against friction, N m",
        last(&joint(&r, "j").motor),
        0.05,
        1e-6,
    );
}

/// A weight on a spring with a damper, and one that hangs between points.
#[test]
fn springs_swing_and_settle() {
    let (_, r, t) = run(
        r#"part("w", box(20, 20, 20)); made_of("w", "steel"); gravity([0, 0, 0]);
           slider("s", "ground", "w", [0, 0, 10], [0, 0, 1]); joint_spring("s", 0.5, 10, 0.001); motion_time(1, 500);"#,
    );
    let kg = 8000.0 * 7.87e-6;
    let (k, c) = (500.0f64, 1.0);
    let half = c / (2.0 * kg);
    let w = (k / kg - half * half).sqrt();
    let mut worst = 0.0f64;
    for (s, v) in t.times.iter().zip(&joint(&r, "s").angle_or_mm) {
        let s = f64::from(*s);
        let want = 10.0 - 10.0 * (-half * s).exp() * ((w * s).cos() + half / w * (w * s).sin());
        worst = worst.max((f64::from(*v) - want).abs());
    }
    within("damped spring, worst, mm of 10", worst, 0.0, 0.02);
    let (_, r, t) = run(
        r#"part("w", box(20, 20, 20).move(0, 0, -100)); made_of("w", "steel");
           spring_between("ground", [0, 0, 0], "w", [0, 0, -80], 0.1, 80, 0.01); motion_time(5);"#,
    );
    let p = at(&t, t.times.len() - 1, "w", [0.0, 0.0, -90.0]);
    near("hangs at, mm", p[2], -90.0 - kg * G / 100.0 * 1e3, 1e-4);
    println!("spring drift {:.1e}", r.energy_drift);
}

/// Parts that land: flat on a part of the same size, on crossed edges, and
/// bouncing back.
#[test]
fn contact_holds_and_bounces() {
    let (_, r, t) = run(
        r#"part("floor", box(40, 40, 10).move(0, 0, -10)); fix("floor"); part("low", box(40, 40, 10));
           part("high", box(40, 40, 10).move(0, 0, 12)); contact("low", "floor", 0.3); contact("high", "low", 0.3); motion_time(1);"#,
    );
    for (n, z, down) in [("low", 0.0, 0.0), ("high", 12.0, 2.0)] {
        for c in [[-20.0, -20.0, z], [20.0, 20.0, z]] {
            let p = at(&t, 100, n, c);
            within("a corner of the stack, down, mm", c[2] - p[2], down, 0.02);
            within(
                "a corner of the stack, sideways, mm",
                p[0] - c[0],
                0.0,
                0.02,
            );
        }
    }
    assert!(r.hits.is_empty(), "{:?}", r.hits);
    // Two square bars turned onto their edges and laid across each other.
    let (_, _, t) = run(
        r#"part("lies", box(100, 10, 10).move(0, 0, -5).rotate(45, 0, 0)); fix("lies");
           part("lands", box(10, 100, 10).move(0, 0, -5).rotate(0, 45, 0).move(0, 0, 20));
           slider("guide", "ground", "lands", [0, 0, 20], [0, 0, 1]); contact("lands", "lies", 0.3); motion_time(0.5);"#,
    );
    let p = at(&t, 50, "lands", [0.0, 0.0, 20.0]);
    within("edge resting on edge, mm", p[2], 200f64.sqrt(), 0.02);
    // Let fall 100 mm with a bounce of 0.8 it comes back to 64 mm.
    let (_, r, t) = run(
        r#"part("floor", box(90, 90, 10).move(0, 0, -10)); fix("floor"); part("cube", box(20, 20, 20).move(0, 0, 100));
           contact("cube", "floor", 0, 0.8); motion_time(0.41, 1000);"#,
    );
    let fall = (0.2 / G).sqrt();
    let from = ((fall + 0.01) * 1000.0) as usize;
    let top = (from..t.times.len())
        .map(|i| at(&t, i, "cube", [0.0, 0.0, 100.0])[2])
        .fold(0.0, f64::max);
    near("comes back to, mm", top, 64.0, 5e-3);
    println!("bounce drift {:.1e}", r.energy_drift);
}

/// Stops hold, a screw advances, and a rack runs with its pinion.
#[test]
fn stops_screws_and_racks() {
    let (_, r, _) = run(
        r#"part("flap", box(100, 10, 4).move(50, 0, 0)); hinge("h", "ground", "flap", [0, 0, 0], [0, 1, 0]);
           joint_limits("h", 0, 30); motion_time(1);
           part("nut", box(10, 10, 5).move(0, 90, 0)); cylindrical("c", "ground", "nut", [0, 90, 0], [0, 0, 1]);
           screw_pair("c", 2); motor_speed("c", 120);
           part("pinion", cylinder(10, 5).move(0, 200, 0)); part("rack", box(200, 5, 5).move(0, 187, 0));
           hinge("p", "ground", "pinion", [0, 200, 0], [0, 0, 1]); slider("r", "ground", "rack", [0, 187, 0], [1, 0, 0]);
           rack_pair("p", "r", 10); motor_speed("p", 30);"#,
    );
    let h = joint(&r, "h");
    let most = h.angle_or_mm.iter().copied().fold(0.0, f32::max);
    within(
        "flap on its stop, degrees",
        last(&h.angle_or_mm),
        30.0,
        0.01,
    );
    within("flap at most, degrees", f64::from(most), 30.0, 0.02);
    near(
        "nut after two turns, mm",
        last(&joint(&r, "c").slide_mm),
        4.0,
        1e-6,
    );
    near(
        "rack after half a turn, mm",
        last(&joint(&r, "r").angle_or_mm),
        10.0 * PI,
        1e-6,
    );
}

/// Real teeth clear each other when they are in step and hit when not.
#[test]
fn parts_that_run_together_are_found() {
    let pair = |turn: f64| {
        run(&format!(
            r#"part("a", gear(2, 20).extrude(6)); part("b", gear(2, 20).rotate({turn}).extrude(6).move(40, 0, 0));
               hinge("ja", "ground", "a", [0, 0, 0], [0, 0, 1]); hinge("jb", "ground", "b", [40, 0, 0], [0, 0, 1]);
               gear_pair("ja", "jb", 20, 20); motor_speed("ja", 60); motion_time(0.2, 200);"#
        ))
        .1
    };
    let good = pair(9.0);
    assert!(good.hits.is_empty(), "{:?}", good.hits);
    let bad = pair(0.0);
    assert!(
        bad.notes.iter().any(|n| n.contains("as built")),
        "{:?}",
        bad.notes
    );
    // An arm swung at 60 rpm into a post: when and how deep follow from the
    // sizes. Its near face, 5 mm ahead of its middle, meets the post's corner.
    let (_, r, _) = run(
        r#"part("arm", box(100, 10, 10).move(50, 0, 0)); part("post", box(10, 10, 30).move(0, 60, 0));
           hinge("j", "ground", "arm", [0, 0, 0], [0, 0, 1]); motor_speed("j", 60); motion_time(0.5, 1000);"#,
    );
    assert_eq!(r.hits.len(), 1, "{:?}", r.hits);
    let meet = (0..90_000)
        .map(|i| f64::from(i) * 1e-3)
        .find(|a| {
            let (s, c) = a.to_radians().sin_cos();
            // The post's corner at (5, 55) in the arm's axes, TOUCHING deep.
            -5.0 * s + 55.0 * c < 4.95
        })
        .unwrap();
    within(
        "first touch, s",
        f64::from(r.hits[0].time),
        meet / 360.0,
        1.1e-3,
    );
    within("deepest, mm", f64::from(r.hits[0].depth_mm), 5.0, 0.6);
}

/// Wrong names and impossible machines are told, and a script without motion
/// is as it always was.
#[test]
fn mistakes_are_told() {
    let e =
        fails(r#"part("arm", box(9, 9, 9)); hinge("h", "ground", "amr", [0, 0, 0], [0, 0, 1]);"#);
    assert!(
        e.contains("\"amr\"") && e.contains("arm") && e.contains("\"h\""),
        "{e}"
    );
    let e = fails(
        r#"part("arm", box(9, 9, 9)); hinge("h", "ground", "arm", [0, 0, 0], [0, 0, 1]); motor_speed("x", 5);"#,
    );
    assert!(e.contains("no joint called \"x\""), "{e}");
    let e = fails(
        r#"part("arm", box(9, 9, 9)); part("arm", box(9, 9, 9)); push_on("arm", [0, 0, 0], [1, 0, 0]);"#,
    );
    assert!(e.contains("2 parts are called that"), "{e}");
    // A linkage driven past its reach.
    let e = fails(
        r#"part("a", box(50, 4, 4).move(25, 0, 0)); part("b", box(20, 4, 4).move(60, 0, 0)); part("c", box(4, 30, 4).move(70, 15, 0));
           hinge("1", "ground", "a", [0, 0, 0], [0, 0, 1]); hinge("2", "a", "b", [50, 0, 0], [0, 0, 1]);
           hinge("3", "b", "c", [70, 0, 0], [0, 0, 1]); hinge("4", "ground", "c", [70, 30, 0], [0, 0, 1]); motor_speed("1", 60, 0.1);"#,
    );
    assert!(e.contains("past its reach"), "{e}");
    let m = build_simple(r#"part("a", box(9, 9, 9)); part("b", box(5, 5, 5).move(20, 0, 0));"#)
        .unwrap();
    assert!(m.motion.is_none());
    let m = build_simple(
        r#"part("a", box(9, 9, 9)); hinge("h", "ground", "a", [0, 0, 0], [0, 0, 1]); rename_part("a", 1, "arm");"#,
    )
    .unwrap();
    let setup = m.motion.clone().unwrap();
    assert_eq!(setup.joints[0].b, "arm");
    let stop = AtomicBool::new(true);
    assert!(motion::run(&m, &setup, &stop, &|_| {}).is_err());
    // It goes to the app and back as JSON.
    let text = serde_json::to_string(&setup).unwrap();
    let back: motion::Setup = serde_json::from_str(&text).unwrap();
    assert_eq!(back.joints.len(), 1);
}

/// The force on the piston's pin, in a linkage held more often than it needs
/// to be, is still the piston's mass times the acceleration of the formula.
#[test]
fn forces_in_a_flat_linkage() {
    let (m, r, t) = run(
        r#"part("crank", box(30, 8, 4).move(10, 0, 0)); part("rod", box(70, 8, 4).move(50, 0, 5)); part("piston", box(20, 16, 4).move(80, 0, 10));
           for p in ["crank", "rod", "piston"] { made_of(p, "6061"); }
           hinge("shaft", "ground", "crank", [0, 0, 0], [0, 0, 1]); hinge("big", "crank", "rod", [20, 0, 4], [0, 0, 1]);
           hinge("small", "rod", "piston", [80, 0, 8], [0, 0, 1]); slider("bore", "ground", "piston", [80, 0, 8], [1, 0, 0]);
           motor_speed("shaft", 600); motion_time(0.2, 500);"#,
    );
    assert_eq!(m.parts.len(), 3);
    let push = (r.pushes.iter())
        .find(|p| p.part == "piston" && p.from == "small")
        .unwrap();
    let kg = 20.0 * 16.0 * 4.0 * ALU;
    let w = 20.0 * PI;
    let x = |s: f64| {
        let (y, x) = (w * s).sin_cos();
        0.02 * x + (0.0036 - 0.0004 * y * y).sqrt()
    };
    let (mut worst, mut most) = (0.0f64, 0.0f64);
    for i in 1..t.times.len() - 1 {
        let (s, d) = (f64::from(t.times[i]), 1e-4);
        let want = kg * (x(s + d) - 2.0 * x(s) + x(s - d)) / (d * d);
        worst = worst.max((f64::from(push.newtons[i][0]) - want).abs());
        most = most.max(want.abs());
    }
    within(
        "piston pin force, worst, as a share of its peak",
        worst / most,
        0.0,
        1e-3,
    );
}

/// Planet gears hinged to their carrier: with the ring held, the sun turns
/// 1 + ring / sun times as fast as the carrier.
#[test]
fn planet_gears() {
    let (_, r, _) = run(
        r#"part("sun", cylinder(10, 5)); part("ring", tube(35, 30, 5)); part("planet", cylinder(10, 5).move(20, 0, 0)); part("carrier", box(50, 5, 3).move(0, 0, 6));
           fix("ring"); hinge("c", "ground", "carrier", [0, 0, 0], [0, 0, 1]);
           hinge("s", "carrier", "sun", [0, 0, 0], [0, 0, 1]); hinge("r", "carrier", "ring", [0, 0, 0], [0, 0, 1]); hinge("p", "carrier", "planet", [20, 0, 0], [0, 0, 1]);
           gear_pair("s", "p", 20, 20); gear_pair("p", "r", 20, -60); motor_speed("c", 60);"#,
    );
    let (c, s) = (last(&joint(&r, "c").speed), last(&joint(&r, "s").speed));
    near("sun against carrier", (c + s) / c, 4.0, 1e-6);
}

/// A tumbling block with three different moments, thrown free of gravity.
#[test]
fn free_tumbling_keeps_its_energy() {
    let (_, r, _) = run(
        r#"part("b", box(80, 40, 10)); made_of("b", "steel"); gravity([0, 0, 0]); launch("b", [0, 0, 0], [3, 600, 0]); motion_time(10);"#,
    );
    within("tumbling energy drift in 10 s", r.energy_drift, 0.0, 1e-3);
}

/// Real teeth pushing real teeth, with nothing else tying the gears together.
#[test]
fn teeth_drive_teeth() {
    let (_, r, _) = run(
        r#"part("a", gear(2, 12).extrude(6)); part("b", gear(2, 24).rotate(7.5).extrude(6).move(36, 0, 0));
           for p in ["a", "b"] { made_of(p, "steel"); }
           hinge("ja", "ground", "a", [0, 0, 0], [0, 0, 1]); hinge("jb", "ground", "b", [36, 0, 0], [0, 0, 1]);
           contact("a", "b", 0.1); motor_speed("ja", 60, 0.1); joint_friction("jb", 0.1); motion_time(1);"#,
    );
    let (a, b) = (joint(&r, "ja"), joint(&r, "jb"));
    let turned = last(&b.angle_or_mm) / last(&a.angle_or_mm);
    near("ratio through the teeth", turned, -0.5, 0.005);
    let torque: f64 = a.motor[50..].iter().map(|v| f64::from(*v)).sum::<f64>() / 51.0;
    println!(
        "took {:.2} s; mean torque {torque:.4}; hits {:?}; drift {}; {:?} {:?}",
        r.seconds,
        r.hits.len(),
        r.energy_drift,
        r.notes,
        r.withheld
    );
}
