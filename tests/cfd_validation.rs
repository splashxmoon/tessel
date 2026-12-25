//! The wind tunnel against published experiments, each case on three grids.
//!
//! All slow, so ignored. Run all of them, on a quiet machine:
//! cargo test --release --locked -p tessel --test cfd_validation -- --ignored --nocapture --test-threads 1
//! TESSEL_CFD_SCALE=0.5 halves every grid for a quick look; the checks are
//! then left out and only the table is printed. TESSEL_CFD_ONE=1 runs only
//! the finest of the three grids: the same drag, a quarter less waiting, and no
//! grid convergence index. The checks stay.
//!
//! Two kinds of case, marked in the table:
//! - "seen": a choice was made with it in view while the wall model was being
//!   built, so agreement there proves less. All but one of the model's
//!   constants are published ones; WAKE was picked, see wallmodel.rs.
//! - "blind": no choice was made because of it.
//!
//! What a check asserts is where the engine stands, not where it ought to
//! be: a test fails when the engine gets worse than the figure in its line.
//! The gap to the experiment is what is printed.
//!
//! Sources, and how well each figure is known:
//! - Ahmed: Ahmed, Ramm and Faltin, SAE 840300 (1984), Reynolds number 4.3
//!   million on the length, floor at rest: 0.285 at 25 degrees, 0.260 at 35,
//!   0.250 square-backed, quoted from the literature at large. At 25 degrees
//!   Meile and others (2011) measured 0.299, as given in table 1 of the
//!   AhmedML paper (arXiv 2407.20801), where OpenFOAM's 10 to 31 million
//!   cells gave 0.280 to 0.293.
//! - Wings of aspect ratio 2, free and near the ground: Fink and Lastinger,
//!   NASA TN D-926 (1961), Reynolds number 490,000, a 22% thick section, the
//!   ground made by a mirror wing. Read off figure 5(b): lift to about 0.01,
//!   drag to about 0.004.
//! - NACA 0012 section: Ladson, NASA TM 4074 (1988), Reynolds number 6
//!   million, tripped: drag 0.0081 at no lift, lift slope 0.107 per degree.
//!   Pressures: Gregory and O'Reilly, ARC R&M 3726 (1970), 2.88 million.
//!   Both from the tables of NASA's Turbulence Modeling Resource. The wings
//!   here are finite, so their lift is that slope through Helmbold's formula
//!   and their drag the section's plus the drag of the lift: a sum, not a
//!   measurement, good to about 5% in lift and 10% in drag.
//! - NACA 2412: Abbott and von Doenhoff, NACA Report 824 (1945), 3.1
//!   million: no lift at -2.1 degrees, drag about 0.0065 smooth and 0.010
//!   rough. Used in the same way.
//! - Sphere: Morrison's fit (2013) to the standard curve and Achenbach
//!   (JFM 54, 1972). Below the crisis experiments scatter by 5%; in the
//!   crisis (Reynolds number 250,000 to 400,000) by a factor of two, and
//!   from 0.08 to 0.2 beyond it.
//! - Cylinders with two free ends: Wieselsberger (1922) as given by Hoerner,
//!   Reynolds number 88,000: 0.74 for a length of 5 diameters. Strouhal
//!   number at low Reynolds number: Williamson (1996), 0.183 at 150 for an
//!   endless cylinder. Quoted from the literature at large.
//! - Cube on a floor: Hoerner, 1.05; tests in thin floor layers range from
//!   about 1.0 to 1.2.
//! - Flat plate: Blasius (smooth), and Prandtl and Schlichting (turbulent)
//!   with 1700 taken off for the smooth start. Good to about 3%.
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use tessel::cfd::{Options, Report, Settings, grid_study, run_with};
use tessel::mesh::Mesh;
use tessel::script::build_simple;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Seen,
    Blind,
}

struct Case<'a> {
    name: &'a str,
    kind: Kind,
    src: String,
    speed: f64,
    ground: bool,
    cells: u32,
    passes: f64,
    options: Options,
    /// The experiment: the figure, and how far experiments differ.
    cd: (f64, f64),
    cl: Option<(f64, f64)>,
}

impl<'a> Case<'a> {
    fn new(name: &'a str, kind: Kind, src: impl Into<String>, speed: f64, cells: u32) -> Case<'a> {
        Case {
            name,
            kind,
            src: src.into(),
            speed,
            ground: false,
            cells,
            passes: 2.0,
            options: Options::default(),
            cd: (0.0, 0.0),
            cl: None,
        }
    }
}

fn scale() -> f64 {
    std::env::var("TESSEL_CFD_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0)
}

/// Every triangle into four, so that there are corners to read pressures at.
fn finer(m: &Mesh) -> Mesh {
    let mut out = Mesh {
        verts: m.verts.clone(),
        ..Mesh::default()
    };
    let mut middles = std::collections::HashMap::new();
    for t in &m.tris {
        let half = [(0, 1), (1, 2), (2, 0)].map(|(a, b)| {
            let (a, b) = (t[a].min(t[b]), t[a].max(t[b]));
            *middles.entry((a, b)).or_insert_with(|| {
                let (p, q) = (m.verts[a as usize], m.verts[b as usize]);
                out.verts.push([0, 1, 2].map(|k| (p[k] + q[k]) / 2.0));
                out.verts.len() as u32 - 1
            })
        });
        out.tris.push([t[0], half[0], half[2]]);
        out.tris.push([half[0], t[1], half[1]]);
        out.tris.push([half[2], half[1], t[2]]);
        out.tris.push(half);
    }
    out
}

fn study(c: &Case, mesh: &Mesh) -> Report {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let s = Settings {
        direction: "+x".into(),
        speed: c.speed,
        fluid: "air".into(),
        cells: (c.cells as f64 * scale()).round() as u32,
        ground: c.ground,
        passes: c.passes,
    };
    let cancel = AtomicBool::new(false);
    let (r, _) = if std::env::var("TESSEL_CFD_ONE").is_ok() {
        run_with(mesh, &s, &c.options, &cancel, &|_, _, _| {}).unwrap()
    } else {
        grid_study(mesh, &s, &c.options, &cancel, &|_, _, _| {}).unwrap()
    };
    let kind = if c.kind == Kind::Seen {
        "seen"
    } else {
        "blind"
    };
    let off = |v: f64, (reference, scatter): (f64, f64)| {
        format!(
            "{v:.4} against {reference:.4} +-{scatter:.4} ({:+.0}%)",
            100.0 * (v / reference - 1.0)
        )
    };
    println!(
        "| {} | {kind} | Re {:.2e} | {} cells | cd {} +-{:.4} | cl {} | pressure {:.4} friction {:.4} | GCI {:.0}% | St {:.3?} | settled {} | {:.0} s at {:.0} M/s |",
        c.name,
        r.reynolds,
        s.cells,
        off(r.cd, c.cd),
        r.cd_error,
        c.cl.map_or(format!("{:.3}", r.cl), |cl| off(r.cl, cl)),
        r.cd_pressure,
        r.cd_friction,
        r.gci.unwrap_or(f64::NAN),
        r.strouhal,
        r.settled,
        r.seconds,
        r.updates_per_second,
    );
    for n in r.notes.iter().filter(|n| n.starts_with("Three grids")) {
        println!("    {n}");
    }
    r
}

fn run(c: &Case) -> Report {
    let mesh = build_simple(&c.src)
        .unwrap_or_else(|e| panic!("{}: {e}", c.name))
        .mesh;
    study(c, &mesh)
}

/// Hold a figure to within a share of the experiment, on full grids only.
fn hold(what: &str, value: f64, reference: f64, within: f64) {
    assert!(
        scale() < 1.0 || (value / reference - 1.0).abs() < within,
        "{what}: {value:.4} against {reference:.4}"
    );
}

/// Ahmed's body: 1044 long, 389 wide, 288 high, a nose rounded at 100 mm, a
/// slanted back 222 mm long, 50 mm off the road on four stilts.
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

fn ahmed_case(name: &str, kind: Kind, slant: f64, cd: (f64, f64)) -> Report {
    run(&Case {
        ground: true,
        cd,
        ..Case::new(name, kind, ahmed(slant), 60.0, 96)
    })
}

#[test]
#[ignore = "slow"]
fn ahmed_25() {
    let r = ahmed_case(
        "Ahmed body, 25 degree slant",
        Kind::Seen,
        25.0,
        (0.285, 0.015),
    );
    hold("cd", r.cd, 0.285, 0.15);
}

#[test]
#[ignore = "slow"]
fn ahmed_35() {
    // The flow has let go of the whole slant, as it should, but the pressure
    // behind the body is too low: 37% too much drag.
    let r = ahmed_case(
        "Ahmed body, 35 degree slant",
        Kind::Seen,
        35.0,
        (0.26, 0.015),
    );
    hold("cd", r.cd, 0.26, 0.4);
}

#[test]
#[ignore = "slow"]
fn ahmed_square_back() {
    // 39% too much, for the same reason.
    let r = ahmed_case("Ahmed body, square back", Kind::Blind, 0.001, (0.25, 0.02));
    hold("cd", r.cd, 0.25, 0.42);
}

/// The section of NASA TN D-926, figure 1: station, upper, lower, percent.
const THICK_WING: [[f64; 3]; 17] = [
    [0.0, 8.86, 8.86],
    [1.25, 12.21, 6.03],
    [2.5, 13.81, 4.79],
    [5.0, 15.98, 3.33],
    [7.5, 17.65, 2.35],
    [10.0, 18.92, 1.72],
    [15.0, 20.72, 0.75],
    [20.0, 21.68, 0.28],
    [30.0, 22.13, 0.0],
    [40.0, 21.13, 0.0],
    [50.0, 19.2, 0.0],
    [60.0, 16.64, 0.0],
    [70.0, 13.35, 0.0],
    [80.0, 9.43, 0.0],
    [90.0, 5.0, 0.0],
    [95.0, 2.57, 0.0],
    [100.0, 0.0, 0.0],
];

/// That wing, chord 100 and span 200, at an angle, its quarter chord point
/// `height` chords over the road.
fn thick_wing(name: &str, angle: f64, height: Option<f64>, cl: f64, cd: f64) -> Report {
    let mut points = Vec::new();
    for [x, _, lower] in THICK_WING {
        points.push(format!("[{x}, {lower}]"));
    }
    for [x, upper, _] in THICK_WING[1..16].iter().rev() {
        points.push(format!("[{x}, {upper}]"));
    }
    let src = format!(
        "polygon([{}]).extrude(200).rotate(90, 0, 0).move(-25, 100, 0).rotate(0, {angle}, 0).move(0, 0, {})",
        points.join(", "),
        100.0 * height.unwrap_or(2.0)
    );
    run(&Case {
        ground: height.is_some(),
        options: Options {
            ref_area_mm2: Some(20_000.0),
            ref_length_mm: Some(100.0),
            ..Options::default()
        },
        cd: (cd, 0.004),
        cl: Some((cl, 0.01)),
        // Reynolds number 490,000 on the chord.
        ..Case::new(name, Kind::Blind, src, 74.3, 128)
    })
}

#[test]
#[ignore = "slow"]
fn thick_wing_free() {
    for (angle, cl, cd) in [(0.0, 0.54, 0.065), (8.0, 0.95, 0.145)] {
        let name = format!("Wing TN D-926, {angle} degrees");
        let r = thick_wing(&name, angle, None, cl, cd);
        hold("cl", r.cl, cl, 0.12);
        hold("cd", r.cd, cd, 0.22);
    }
}

#[test]
#[ignore = "slow"]
fn thick_wing_near_the_ground() {
    for (height, cl, cd) in [(0.333, 0.82, 0.093), (0.167, 0.915, 0.087)] {
        let name = format!("The same at 4 degrees, {height} chords up");
        let r = thick_wing(&name, 4.0, Some(height), cl, cd);
        hold("cl", r.cl, cl, 0.08);
        hold("cd", r.cd, cd, 0.08);
    }
}

/// Lift and drag of a rectangular wing of aspect ratio 1.5 from its section:
/// Helmbold's formula for the lift, and the drag of the lift.
fn finite(angle_from_no_lift: f64, section_drag: f64) -> (f64, f64) {
    let ar: f64 = 1.5;
    let section = 0.107f64.to_degrees();
    let k = section / (std::f64::consts::PI * ar);
    let slope = section / ((1.0 + k * k).sqrt() + k);
    let cl = slope * angle_from_no_lift.to_radians();
    (
        cl,
        section_drag + cl * cl / (std::f64::consts::PI * ar * 0.9),
    )
}

fn naca(code: &str, angle: f64, no_lift: f64, section_drag: f64, kind: Kind) {
    let (cl, cd) = finite(angle - no_lift, section_drag);
    // Chord 1 m, span 1.5 m, at 45 m/s: Reynolds number 3 million.
    let src =
        format!(r#"naca("{code}", 1000).extrude(1500).rotate(90, 0, 0).rotate(0, {angle}, 0)"#);
    let r = run(&Case {
        options: Options {
            ref_area_mm2: Some(1.5e6),
            ref_length_mm: Some(1000.0),
            // The tests were tripped near the nose.
            transition_reynolds: Some(1.5e5),
            ..Options::default()
        },
        cd: (cd, 0.1 * cd),
        cl: (cl > 0.0).then_some((cl, 0.05 * cl)),
        ..Case::new(
            &format!("Wing NACA {code}, {angle} degrees"),
            kind,
            src,
            45.0,
            140,
        )
    });
    // Lift comes out up to a third above Helmbold's formula, and at no lift
    // the drag is a third to a half of the reference. The cells miss by up to
    // 0.007 of the planform, so the drag is held in those terms.
    assert!(
        scale() < 1.0 || (r.cl - cl).abs() < 0.02 + 0.26 * cl,
        "cl {:.4} against {cl:.4}",
        r.cl
    );
    assert!(
        scale() < 1.0 || (r.cd - cd).abs() < 0.007,
        "cd {:.4} against {cd:.4}",
        r.cd
    );
}

#[test]
#[ignore = "slow"]
fn naca_0012() {
    for (angle, section) in [(0.0, 0.0081), (4.0, 0.0085), (8.0, 0.0098)] {
        naca("0012", angle, 0.0, section, Kind::Seen);
    }
}

#[test]
#[ignore = "slow"]
fn naca_2412() {
    for (angle, section) in [(0.0, 0.01), (4.0, 0.0105), (8.0, 0.013)] {
        naca("2412", angle, -2.1, section, Kind::Seen);
    }
}

/// Pressure along the chord at no lift, where a finite wing's middle is the
/// same as a section's.
#[test]
#[ignore = "slow"]
fn naca_0012_pressures() {
    const GREGORY: [[f64; 2]; 11] = [
        [0.047, -0.373],
        [0.098, -0.419],
        [0.15, -0.411],
        [0.29, -0.367],
        [0.388, -0.308],
        [0.514, -0.229],
        [0.639, -0.159],
        [0.704, -0.115],
        [0.768, -0.065],
        [0.835, -0.026],
        [0.896, 0.035],
    ];
    let c = Case {
        cd: (0.0081, 0.0008),
        options: Options {
            ref_area_mm2: Some(1.5e6),
            ..Options::default()
        },
        ..Case::new(
            "Wing NACA 0012, 0 degrees, pressures",
            Kind::Seen,
            r#"naca("0012", 1000).extrude(1500).rotate(90, 0, 0)"#,
            45.0,
            140,
        )
    };
    let mut mesh = build_simple(&c.src).unwrap().mesh;
    for _ in 0..3 {
        mesh = finer(&mesh);
    }
    let r = study(&c, &mesh);
    let mut squares = 0.0;
    for [x, cp] in GREGORY {
        // The mean over the corners of the middle third near that station.
        let near: Vec<f64> = mesh
            .verts
            .iter()
            .zip(&r.cp_vertex)
            .filter(|(v, _)| {
                (v[0] as f64 / 1000.0 - x).abs() < 0.03 && (v[1] as f64 + 750.0).abs() < 250.0
            })
            .map(|(_, cp)| *cp as f64)
            .collect();
        let here = near.iter().sum::<f64>() / near.len().max(1) as f64;
        println!(
            "    x/c {x:.3}: cp {here:.3} against {cp:.3} ({} corners)",
            near.len()
        );
        squares += (here - cp).powi(2);
    }
    let rms = (squares / GREGORY.len() as f64).sqrt();
    println!("    root mean square difference {rms:.3}");
    assert!(scale() < 1.0 || rms < 0.07, "{rms:.3}");
}

fn sphere(re: f64, reference: f64, scatter: f64, kind: Kind) -> Report {
    // A 100 mm sphere in air.
    run(&Case {
        passes: 3.0,
        cd: (reference, scatter),
        ..Case::new(
            &format!("Sphere, Re {re:.0}"),
            kind,
            "sphere(50)",
            re * 1.516e-5 / 0.1,
            40,
        )
    })
}

#[test]
#[ignore = "slow"]
fn sphere_below_the_drag_crisis() {
    let r = sphere(1e4, 0.41, 0.02, Kind::Blind);
    hold("cd", r.cd, 0.41, 0.2);
    let r = sphere(1e5, 0.47, 0.03, Kind::Seen);
    hold("cd", r.cd, 0.47, 0.2);
}

#[test]
#[ignore = "slow"]
fn sphere_beyond_the_drag_crisis() {
    // Inside the crisis: experiments go from 0.1 to 0.4, and here the drag
    // has not fallen yet.
    let r = sphere(3e5, 0.25, 0.15, Kind::Blind);
    hold("cd", r.cd, 0.25, 0.9);
    // Beyond it they give 0.08 to 0.2.
    let r = sphere(5e5, 0.1, 0.05, Kind::Blind);
    hold("cd", r.cd, 0.1, 0.25);
    let r = sphere(1e6, 0.13, 0.05, Kind::Blind);
    hold("cd", r.cd, 0.13, 0.38);
}

#[test]
#[ignore = "slow"]
fn cylinder_drag() {
    // Five diameters long, both ends free.
    let r = run(&Case {
        passes: 3.0,
        cd: (0.74, 0.05),
        ..Case::new(
            "Cylinder, 5 diameters long, Re 88,000",
            Kind::Blind,
            "cylinder(10, 100)",
            66.7,
            100,
        )
    });
    hold("cd", r.cd, 0.74, 0.25);
}

#[test]
#[ignore = "slow"]
fn cylinder_strouhal_number() {
    let r = run(&Case {
        passes: 6.0,
        cd: (1.1, 0.2),
        ..Case::new(
            "Cylinder, 8 diameters long, Re 150 (St 0.13 to 0.18)",
            Kind::Blind,
            "cylinder(5, 80)",
            0.2274,
            80,
        )
    });
    assert!(scale() < 1.0 || r.strouhal.is_some_and(|s| (0.12..=0.19).contains(&s)));
}

#[test]
#[ignore = "slow"]
fn cube_on_the_floor() {
    let r = run(&Case {
        ground: true,
        passes: 3.0,
        cd: (1.05, 0.1),
        ..Case::new(
            "Cube on the floor",
            Kind::Blind,
            "box(50, 50, 50)",
            30.0,
            40,
        )
    });
    hold("cd", r.cd, 1.05, 0.2);
}

#[test]
#[ignore = "slow"]
fn flat_plate_friction() {
    for speed in [10.0, 100.0] {
        // One metre long, 20 mm thick, and wide enough for its edges not to
        // matter much.
        let re: f64 = speed / 1.516e-5;
        // Turbulent from 500,000 on: 660,000 and 6.6 million at the end.
        let one_side = 0.455 / re.log10().powf(2.58) - 1700.0 / re;
        let r = run(&Case {
            options: Options {
                ref_area_mm2: Some(1e6),
                ..Options::default()
            },
            cd: (2.0 * one_side, 0.06 * one_side),
            ..Case::new(
                &format!(
                    "Flat plate, Re {re:.0} (reference: friction only, the drag has the blunt front too)"
                ),
                Kind::Blind,
                "box(1000, 1000, 20)",
                speed,
                100,
            )
        });
        println!(
            "    friction alone {:.5} against {:.5} ({:+.0}%), as the flow felt it {:.5}",
            r.cd_friction,
            2.0 * one_side,
            100.0 * (r.cd_friction / (2.0 * one_side) - 1.0),
            r.cd_friction_grid
        );
        hold("friction", r.cd_friction, 2.0 * one_side, 0.2);
    }
}
