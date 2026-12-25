//! Published answers, on shapes that are slanted, curved and thin.
use super::check::{Work, work};
use super::*;
use crate::mesh::Mesh;

type P2 = [f64; 2];

/// A closed solid from a strip between two lines of points, set in space by
/// `to` at each of `steps` + 1 places along it.
pub(super) fn strip(inner: &[P2], outer: &[P2], steps: usize, to: impl Fn(P2, usize) -> P) -> Mesh {
    let n = inner.len();
    let mut m = Mesh::default();
    for s in 0..=steps {
        for p in inner.iter().chain(outer) {
            m.verts.push(to(*p, s).map(|v| v as f32));
        }
    }
    let at = |s: usize, line: usize, i: usize| (s * 2 * n + line * n + i) as u32;
    let mut quad = |a: u32, b: u32, c: u32, d: u32| m.tris.extend([[a, b, c], [a, c, d]]);
    for s in 0..steps {
        for i in 0..n - 1 {
            quad(
                at(s, 0, i),
                at(s, 0, i + 1),
                at(s + 1, 0, i + 1),
                at(s + 1, 0, i),
            );
            quad(
                at(s, 1, i),
                at(s + 1, 1, i),
                at(s + 1, 1, i + 1),
                at(s, 1, i + 1),
            );
        }
        quad(at(s, 0, 0), at(s + 1, 0, 0), at(s + 1, 1, 0), at(s, 1, 0));
        let e = n - 1;
        quad(at(s, 0, e), at(s, 1, e), at(s + 1, 1, e), at(s + 1, 0, e));
    }
    for i in 0..n - 1 {
        quad(at(0, 0, i), at(0, 1, i), at(0, 1, i + 1), at(0, 0, i + 1));
        let s = steps;
        quad(at(s, 0, i), at(s, 0, i + 1), at(s, 1, i + 1), at(s, 1, i));
    }
    if m.volume() < 0.0 {
        m.tris.iter_mut().for_each(|t| t.swap(1, 2));
    }
    m
}

fn stuff(e: f64, poisson: f64) -> Material {
    Material {
        name: "test".into(),
        stiffness_mpa: e,
        poisson,
        strength_mpa: 100.0,
        across_layers: 1.0,
        density_g_cm3: 1.0,
    }
}

fn go(mesh: &Mesh, cells: u32, material: Material, holds: Vec<Hold>, loads: Vec<Load>) -> Work {
    go_with(mesh, cells, material, holds, loads, &Options::default())
}

fn go_with(
    mesh: &Mesh,
    cells: u32,
    material: Material,
    holds: Vec<Hold>,
    loads: Vec<Load>,
    options: &Options,
) -> Work {
    let s = Settings {
        cells,
        material,
        holds,
        loads,
    };
    let clock = std::time::Instant::now();
    let w = work(
        mesh,
        &s,
        &setup::Setup::default(),
        options,
        &AtomicBool::new(false),
        &|_| {},
    )
    .unwrap();
    println!(
        "   {cells}: {} cells, {} places, {} steps, {:.1} s",
        w.solid.cell.len(),
        w.solid.place.len(),
        w.answer.steps,
        clock.elapsed().as_secs_f64()
    );
    assert!(w.answer.settled);
    w
}

/// The stress at the read place nearest to a point.
fn at(w: &Work, p: P) -> Six {
    let off = |s: &solid::Sample| (0..3).map(|k| (s.at[k] as f64 - p[k]).powi(2)).sum::<f64>();
    let best = w
        .samples
        .list
        .iter()
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .unwrap();
    best.s.map(|v| v as f64)
}

fn peak(w: &Work) -> f64 {
    let quirks = w.solid.quirks(&w.push.pushed);
    let all = w.samples.list.iter().filter(|s| !quirks[s.cell as usize]);
    let all = all.map(|s| quad::von_mises32(&s.s));
    all.fold(0.0, f64::max)
}

fn near(what: &str, got: f64, target: f64, allowed: f64) {
    let off = (got / target - 1.0) * 100.0;
    println!("NEAR {what}: {got:.4} against {target:.4}, {off:+.2}%");
    assert!(off.abs() < 100.0 * allowed, "{what}: {got} not {target}");
}

const FAR: f32 = 1e4;
/// The side of the part that lies on the plane axis = 0, free to slide on it.
fn mirror(axis: usize) -> Hold {
    let (mut lo, mut hi) = ([-FAR; 3], [FAR; 3]);
    (lo[axis], hi[axis]) = (-0.01, 0.01);
    let mut facing = [0.0; 3];
    facing[axis] = -1.0;
    Hold::Slide {
        lo,
        hi,
        facing: Some(facing),
    }
}

/// The quarter plate of NAFEMS LE1 and LE10, 1 m drawn as 40 mm.
const M: f64 = 40.0;
fn ellipses(tall: f64, up: usize) -> (Mesh, Vec<P2>) {
    let line = |a: f64, b: f64| -> Vec<P2> {
        (0..=120)
            .map(|i| {
                let t = i as f64 / 120.0 * std::f64::consts::FRAC_PI_2;
                [a * M * t.cos(), b * M * t.sin()]
            })
            .collect()
    };
    let (inner, outer) = (line(2.0, 1.0), line(3.25, 2.75));
    let mesh = strip(&inner, &outer, up, |p, s| {
        [p[0], p[1], tall * M * s as f64 / up as f64]
    });
    (mesh, outer)
}

#[test]
fn nafems_le1_elliptic_membrane() {
    // "The Standard NAFEMS Benchmarks", TNSB rev. 3, 1990: 92.7 MPa.
    let (mesh, outer) = ellipses(0.1, 1);
    let loads: Vec<Load> = outer
        .windows(6)
        .step_by(5)
        .map(|w| {
            let (a, b) = (w[0], w[5]);
            let n = [b[1] - a[1], a[0] - b[0]];
            Load::Press {
                lo: [b[0] as f32, a[1] as f32, -1.0],
                hi: [a[0] as f32, b[1] as f32, FAR],
                facing: Some([n[0] as f32, n[1] as f32, 0.0]),
                pascals: -1e7,
            }
        })
        .collect();
    for (cells, allowed) in [(33, 0.03), (66, 0.015)] {
        let w = go(
            &mesh,
            cells,
            stuff(210_000.0, 0.3),
            vec![mirror(0), mirror(1), mirror(2)],
            loads.clone(),
        );
        near("LE1", at(&w, [2.0 * M, 0.0, 0.05 * M])[1], 92.7, allowed);
    }
}

#[test]
fn nafems_le10_thick_plate() {
    // The same source: -5.38 MPa under 1 MPa on the top.
    let (mesh, outer) = ellipses(0.6, 2);
    let tall = (0.6 * M) as f32;
    // The rim cannot move straight out, and is held up along its middle
    // line. NAFEMS stops it from sliding round as well, which matters little.
    let mut holds = vec![mirror(0), mirror(1)];
    for w in outer.windows(6).step_by(5) {
        let (a, b) = (w[0], w[5]);
        let n = [(b[1] - a[1]) as f32, (a[0] - b[0]) as f32, 0.0];
        for (low, high, way) in [(-1.0, FAR, false), (0.49 * tall, 0.51 * tall, true)] {
            let lo = [b[0] as f32, a[1] as f32, low];
            let hi = [a[0] as f32, b[1] as f32, high];
            holds.push(if way {
                Hold::Face { lo, hi, facing: n }
            } else {
                Hold::Slide {
                    lo,
                    hi,
                    facing: Some(n),
                }
            });
        }
    }
    let load = Load::Press {
        lo: [-FAR, -FAR, tall - 0.01],
        hi: [FAR, FAR, tall + 0.01],
        facing: Some([0.0, 0.0, 1.0]),
        pascals: 1e6,
    };
    for (cells, allowed) in [(16, 0.05), (32, 0.04)] {
        let w = go(
            &mesh,
            cells,
            stuff(210_000.0, 0.3),
            holds.clone(),
            vec![load.clone()],
        );
        near("LE10", at(&w, [2.0 * M, 0.0, 0.6 * M])[1], -5.38, allowed);
    }
}

#[test]
fn nafems_le11_cylinder_taper_sphere() {
    // The same source: -105 MPa at the foot of the inner wall, from heat
    // alone. 1 m drawn as 40 mm.
    let (r, half) = (M, 0.5f64.sqrt() * M);
    let arc = |r: f64, top: f64| -> Vec<P2> {
        (0..=60)
            .map(|i| {
                let z = top * i as f64 / 60.0;
                [(r * r - z * z).sqrt(), z]
            })
            .collect()
    };
    let mut inner = arc(r, half);
    let mut outer = arc(1.4 * M, half);
    outer[60] = [(1.4f64.powi(2) - 0.5).sqrt() * M, half];
    for (z, out) in [(half + 0.69 * M, r), (half + 1.09 * M, r)] {
        inner.push([half, z]);
        outer.push([out, z]);
    }
    let turns = 60;
    let mesh = strip(&inner, &outer, turns, |p, s| {
        let (sin, cos) = (s as f64 / turns as f64 * std::f64::consts::FRAC_PI_2).sin_cos();
        [p[0] * cos, p[0] * sin, p[1]]
    });
    let top = (half + 1.09 * M) as f32;
    let lid = Hold::Slide {
        lo: [-FAR, -FAR, top - 0.01],
        hi: [FAR, FAR, top + 0.01],
        facing: Some([0.0, 0.0, 1.0]),
    };
    let field = heat::Field::of([-1.0; 3], [60.0, 60.0, 75.0], 160, |p| {
        (p[0].hypot(p[1]) + p[2]) / M
    });
    let hot = Hot {
        rest_c: 0.0,
        table: vec![Warm {
            celsius: 20.0,
            stiffness: 1.0,
            strength: 1.0,
            expansion: 2.3e-4,
        }],
        limit_c: 500.0,
    };
    let options = Options {
        wind: None,
        heat: Some(Heat { field: &field, hot }),
    };
    for (cells, allowed) in [(16, 0.03), (32, 0.03)] {
        let w = go_with(
            &mesh,
            cells,
            stuff(210_000.0, 0.3),
            vec![mirror(0), mirror(1), mirror(2), lid.clone()],
            vec![],
            &options,
        );
        near("LE11", at(&w, [r, 0.0, 0.0])[2], -105.0, allowed);
        near(
            "LE11 on the slant",
            at(&w, [half, half, 0.0])[2],
            -105.0,
            1.5 * allowed,
        );
    }
}

#[test]
fn cooks_membrane() {
    // Cook 1974; 23.96 at the middle of the free edge (Bergan and Felippa
    // 1985 and many since).
    let mesh = strip(
        &[[0.0, 0.0], [48.0, 44.0]],
        &[[0.0, 44.0], [48.0, 60.0]],
        1,
        |p, s| [p[0], p[1], 4.0 * s as f64],
    );
    let hold = Hold::Box {
        lo: [-1.0, -1.0, -1.0],
        hi: [0.001, 45.0, 5.0],
    };
    let push = Load::Carry {
        lo: [47.999, 0.0, -1.0],
        hi: [49.0, 61.0, 5.0],
        facing: Some([1.0, 0.0, 0.0]),
        at: None,
        newtons: [0.0, 4.0, 0.0],
        newton_metres: [0.0; 3],
    };
    for (cells, allowed) in [(17, 0.01), (33, 0.01)] {
        let w = go(
            &mesh,
            cells,
            stuff(1.0, 1.0 / 3.0),
            vec![hold.clone()],
            vec![push.clone()],
        );
        // The mean over the edge is where its middle goes, near enough.
        let (mut best, mut to) = (f64::MAX, 0.0);
        for (n, p) in w.solid.place.iter().enumerate() {
            let off = (p[0] - 48.0).powi(2) + (p[1] - 52.0).powi(2) + (p[2] - 2.0).powi(2);
            if off < best {
                (best, to) = (off, w.answer.x[3 * n + 1]);
            }
        }
        println!("   read {:.2} mm off", best.sqrt());
        near("Cook", to, 23.96, allowed + 0.01 * best.sqrt());
    }
}

#[test]
fn a_curved_beam_bends_as_golovin_says() {
    // Timoshenko and Goodier, "Theory of Elasticity", article 29: a half ring
    // from 10 to 20 mm, bent by its ends. It is tilted, so that no side of it
    // lies along the cells.
    let (a, b, thick) = (10.0f64, 20.0f64, 4.0);
    let arc = |r: f64| -> Vec<P2> {
        (0..=180)
            .map(|i| {
                let (s, c) = (i as f64).to_radians().sin_cos();
                [r * c, r * s]
            })
            .collect()
    };
    let turn = |p: P| {
        let (s, c) = 25f64.to_radians().sin_cos();
        [p[0], c * p[1] - s * p[2], s * p[1] + c * p[2]]
    };
    let mesh = strip(&arc(a), &arc(b), 1, |p, s| {
        turn([p[0], p[1], thick * s as f64])
    });
    let down = turn([0.0, -1.0, 0.0]).map(|v| v as f32);
    let axis = turn([0.0, 0.0, 1.0]);
    let face = |x: f32| ([x - 6.0, -9.0, -9.0], [x + 6.0, 9.0, 9.0]);
    let (lo, hi) = face(-15.0);
    let hold = Hold::Face {
        lo,
        hi,
        facing: down,
    };
    let (lo, hi) = face(15.0);
    let moment = 1000.0;
    let load = Load::Carry {
        lo,
        hi,
        facing: Some(down),
        at: None,
        newtons: [0.0; 3],
        newton_metres: axis.map(|v| (v * moment / 1000.0) as f32),
    };
    let ln = (b / a).ln();
    let n = (b * b - a * a).powi(2) - 4.0 * a * a * b * b * ln * ln;
    let round = |r: f64| {
        4.0 * moment / (n * thick)
            * (-a * a * b * b / (r * r) * ln + b * b * (r / b).ln() + a * a * (a / r).ln() + b * b
                - a * a)
    };
    for (cells, allowed) in [(16, 0.05), (32, 0.02)] {
        let w = go(
            &mesh,
            cells,
            stuff(200_000.0, 0.3),
            vec![hold.clone()],
            vec![load.clone()],
        );
        for r in [a, b] {
            let s = at(&w, turn([0.0, r, thick / 2.0]));
            near(
                &format!("curved beam at {r}"),
                von_mises(s),
                round(r).abs(),
                allowed,
            );
        }
    }
}

fn ring(a: f64, b: f64, long: f64, tilt: f64) -> Mesh {
    let round = |r: f64| -> Vec<P2> {
        (0..=360)
            .map(|i| {
                let (s, c) = (i as f64).to_radians().sin_cos();
                [r * c, r * s]
            })
            .collect()
    };
    let (sin, cos) = tilt.to_radians().sin_cos();
    strip(&round(a), &round(b), 1, |p, s| {
        let z = long * s as f64 - long / 2.0;
        [cos * p[0] + sin * z, p[1], cos * z - sin * p[0]]
    })
}

#[test]
fn a_thin_cylinder_under_pressure_is_as_lame_says() {
    // A quarter of a pipe 100 mm across with walls of 2.5 mm, 1 MPa inside.
    // Lame: round the bore p (b2 + a2) / (b2 - a2).
    let (a, b) = (47.5f64, 50.0f64);
    let arc = |r: f64| -> Vec<P2> {
        (0..=90)
            .map(|i| {
                let (s, c) = (i as f64).to_radians().sin_cos();
                [r * c, r * s]
            })
            .collect()
    };
    let inner = arc(a);
    let mesh = strip(&inner, &arc(b), 1, |p, s| [p[0], p[1], 10.0 * s as f64]);
    let loads: Vec<Load> = inner
        .windows(6)
        .step_by(5)
        .map(|w| {
            let (a, b) = (w[0], w[5]);
            Load::Press {
                lo: [b[0] as f32, a[1] as f32, -1.0],
                hi: [a[0] as f32, b[1] as f32, FAR],
                facing: Some([(a[1] - b[1]) as f32, (b[0] - a[0]) as f32, 0.0]),
                pascals: 1e6,
            }
        })
        .collect();
    let hoop = (b * b + a * a) / (b * b - a * a);
    for (cells, allowed) in [(20, 0.08), (40, 0.02)] {
        let w = go(
            &mesh,
            cells,
            stuff(200_000.0, 0.3),
            vec![mirror(0), mirror(1), mirror(2)],
            loads.clone(),
        );
        near(
            "thin cylinder, peak",
            peak(&w),
            (hoop * hoop + 1.0 + hoop).sqrt(),
            allowed,
        );
        near(
            "thin cylinder, at 0",
            at(&w, [a, 0.0, 5.0])[1],
            hoop,
            allowed,
        );
        let d = 45f64.to_radians().cos() * a;
        let s = at(&w, [d, d, 5.0]);
        near(
            "thin cylinder, at 45",
            (s[0] + s[1]) / 2.0 - s[3],
            hoop,
            allowed,
        );
    }
}

#[test]
fn a_thin_tilted_ring_spins_as_timoshenko_says() {
    // Timoshenko, "Strength of Materials" part 2: a turning ring, most at the
    // bore. Nothing holds it, and no side of it lies along the cells.
    let (a, b) = (47.5f64, 50.0f64);
    let mesh = ring(a, b, 10.0, 30.0);
    let rpm = 10_000.0;
    let spin = Load::Spin {
        axis: [0.5, 0.0, 30f32.to_radians().cos()],
        centre: [0.0; 3],
        rpm,
    };
    let fast = (rpm * std::f64::consts::PI / 30.0).powi(2) * 1e-9;
    let round = fast / 4.0 * ((3.0 + 0.3) * b * b + (1.0 - 0.3) * a * a);
    for (cells, allowed) in [(30, 0.03), (60, 0.02)] {
        let w = go(
            &mesh,
            cells,
            stuff(200_000.0, 0.3),
            vec![],
            vec![spin.clone()],
        );
        near("thin ring, peak", peak(&w), round, allowed);
        near(
            "thin ring, at the side",
            von_mises(at(&w, [0.0, a, 0.0])),
            round,
            allowed,
        );
    }
}

#[test]
fn a_hole_in_a_plate_as_howland_says() {
    // Tilted 20 degrees in its plane. 3.14 times the pull far off.
    let mesh = crate::script::build_simple(
        "(box(100, 40, 4) - cylinder(4, 10).move(0, 0, -3)).rotate(0, 0, 20)",
    )
    .unwrap()
    .mesh;
    let (s, c) = 20f32.to_radians().sin_cos();
    let end = |side: f32| {
        let mid = [50.0 * c * side, 50.0 * s * side];
        (
            [mid[0] - 8.0, mid[1] - 21.0, -1.0],
            [mid[0] + 8.0, mid[1] + 21.0, 5.0],
            [c * side, s * side, 0.0],
        )
    };
    let (lo, hi, facing) = end(-1.0);
    let hold = Hold::Face { lo, hi, facing };
    let (lo, hi, facing) = end(1.0);
    let load = Load::Carry {
        lo,
        hi,
        facing: Some(facing),
        at: None,
        newtons: [400.0 * c, 400.0 * s, 0.0],
        newton_metres: [0.0; 3],
    };
    for (cells, allowed) in [(100, 0.04)] {
        let w = go(
            &mesh,
            cells,
            stuff(3500.0, 0.3),
            vec![hold.clone()],
            vec![load.clone()],
        );
        let hole = w
            .samples
            .list
            .iter()
            .filter(|s| s.at[0].hypot(s.at[1]) < 8.0);
        let top = hole.map(|s| quad::von_mises32(&s.s)).fold(0.0, f64::max);
        near("hole", top / 2.5, 3.14, allowed);
    }
}
