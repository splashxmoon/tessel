//! What the slicer lays down, against figures from a published slicer and
//! against the shape it was given.
use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use tessel::print::{Machine, machine, material};
use tessel::script::build_simple;
use tessel::slicer::{Change, Item, Job, Kind, Print, Settings, Zone, slice, slice_job};

fn cut(src: &str, s: &Settings, m: &Machine) -> Print {
    let solid = &build_simple(src).unwrap().solid;
    slice(solid, s, m, material("PLA"), &AtomicBool::new(false)).unwrap()
}

/// PrusaSlicer 2.9.8, run on 24 December 2026 on the same shapes with a 0.4 mm
/// nozzle, 0.45 mm lines, 0.2 mm layers, 3 walls, 4 + 4 solid layers, 15%
/// infill and PLA at 1.24 g/cm3; 80 mm/s for walls and solid layers, 50
/// outside, 100 inside, 150 between lines, 2000 mm/s2, jerk 8. Its own
/// "estimated printing time" and "filament used [g]", skirt of two lines
/// included: name, shape, grams and minutes with straight lines, then gyroid.
///
/// Where they differ: ours is 0.1 to 1.5% lighter with straight lines and 5% on
/// the ball, where PrusaSlicer adds solid strips behind the slope; 1.5 to 8.5%
/// lighter with a gyroid, whose ends it joins along the walls and we do not.
/// Time is within 7.5% either way.
const PRUSA: &[(&str, &str, [f64; 2], [f64; 2])] = &[
    ("cube", "box(20,20,20)", [4.28, 13.93], [4.17, 14.93]),
    (
        "block",
        "box(60,40,20) - cylinder(8,60)",
        [19.07, 50.88],
        [18.80, 62.95],
    ),
    (
        "case",
        "box(80,50,30) - box(76,46,30).move(0,0,2)",
        [26.03, 85.28],
        [26.03, 85.83],
    ),
    (
        "ball",
        "sphere(20) & box(60,60,60).move(0,0,-12)",
        [11.65, 30.63],
        [11.55, 39.43],
    ),
    (
        "bridge",
        "box(40,20,20) - box(9,30,12)",
        [7.50, 22.50],
        [7.40, 25.47],
    ),
];

/// The same pace as in that comparison.
fn like_prusa() -> Machine {
    Machine {
        accel: 2000.0,
        travel: 150.0,
        retract: 0.8,
        ..*machine("Prusa MK4")
    }
}

#[test]
fn grams_and_minutes_are_close_to_prusaslicer() {
    let m = like_prusa();
    let mut worst = [0.0f64; 2];
    let mut said = String::new();
    for (name, src, lines, gyroid) in PRUSA {
        for (pattern, want) in [("lines", lines), ("gyroid", gyroid)] {
            let s = Settings {
                speed: 100.0,
                pattern: pattern.into(),
                ..Default::default()
            };
            let p = cut(src, &s, &m).summary;
            // Heating up is left out of its figure, so out of ours too.
            let ours = [p.grams, p.minutes - tessel::plate::gcode::WARM_UP];
            let off = [0, 1].map(|k| (ours[k] / want[k] - 1.0) * 100.0);
            said += &format!(
                "{name} {pattern}: {:.2} g ({:+.1}%), {:.1} min ({:+.1}%) {:?}\n",
                ours[0],
                off[0],
                ours[1],
                off[1],
                p.kinds.map(|k| (k[1] * 100.0).round() / 100.0)
            );
            worst = [0, 1].map(|k| worst[k].max(off[k].abs()));
        }
    }
    println!("{said}");
    assert!(worst[0] < 9.0 && worst[1] < 9.0, "{worst:?}\n{said}");
}

/// How much of a layer its lines cover, and how much they cover beside it:
/// each line as wide as it is laid.
fn cover(p: &Print, i: usize, solid: &manifold_rust::manifold::Manifold, m: &Machine) -> [f64; 2] {
    use manifold_rust::cross_section::CrossSection;
    use manifold_rust::types::OpType;
    let b = solid.bounding_box();
    let l = &p.layers[i];
    let want = solid
        .slice(l.z - l.h / 2.0 + b.min.z)
        .translate(manifold_rust::linalg::Vec2::new(
            m.bed[0] / 2.0 - (b.min.x + b.max.x) / 2.0,
            m.bed[1] / 2.0 - (b.min.y + b.max.y) / 2.0,
        ));
    let bars: Vec<CrossSection> = (l.paths.iter())
        .filter(|p| !matches!(p.kind, Kind::Skirt | Kind::Support | Kind::Roof))
        .flat_map(|p| p.pts.windows(2).map(|w| (w[0], w[1], p.width / 2.0)))
        .map(|(a, b, r)| {
            let k = |q: [f64; 2]| {
                CrossSection::circle(r, 12).translate(manifold_rust::linalg::Vec2::new(q[0], q[1]))
            };
            CrossSection::hull_cross_sections(&[k(a), k(b)])
        })
        .collect();
    let laid = CrossSection::batch_boolean(&bars, OpType::Add);
    [
        1.0 - want.difference(&laid).area() / want.area(),
        laid.difference(&want).area() / want.area(),
    ]
}

#[test]
fn a_sliced_part_is_watertight() {
    // Every wall goes all the way round and every skin is closed: with the
    // inside solid, the lines cover the whole outline and nothing else.
    let m = machine("Prusa MK4");
    let s = Settings {
        infill: 100.0,
        foot: 0.0,
        ..Default::default()
    };
    for src in [
        "box(20, 20, 6) - cylinder(4, 30)",
        "sphere(9) & box(40, 40, 14)",
        "box(24, 16, 6) - box(22.8, 14.8, 20).move(0, 0, 1)",
    ] {
        let solid = &build_simple(src).unwrap().solid;
        let p = cut(src, &s, m);
        for i in (0..p.layers.len()).step_by(5) {
            let [on, off] = cover(&p, i, solid, m);
            assert!(
                on > 0.97 && off < 0.02,
                "{src}, layer {i}: {on:.4} {off:.4}"
            );
        }
        // And each outer wall is a closed ring.
        for path in p.layers.iter().flat_map(|l| &l.paths) {
            assert!(path.kind != Kind::Outer || path.closed(), "{src}");
        }
    }
}

/// Every place a move goes to, in millimetres.
fn moves(gcode: &str) -> Vec<[f64; 3]> {
    let mut at = [0.0; 3];
    let mut out = Vec::new();
    for l in gcode.lines() {
        let l = l.split(';').next().unwrap();
        if !(l.starts_with("G0 ") || l.starts_with("G1 ")) {
            continue;
        }
        for w in l.split_whitespace().skip(1) {
            if let Some(k) = "XYZ".find(&w[..1]) {
                at[k] = w[1..].parse().unwrap();
            }
        }
        out.push(at);
    }
    out
}

#[test]
fn no_move_leaves_the_bed_whatever_is_asked_for() {
    let m = machine("Prusa MINI+");
    // As large as the bed, hanging over, and right in a corner.
    let all = |s: Settings, src: &str, by: [f64; 2]| {
        let solid = &build_simple(src).unwrap().solid;
        let placed = solid.translate(manifold_rust::linalg::Vec3::new(by[0], by[1], 0.0));
        let job = Job::one(placed, material("PLA"));
        let p = slice_job(&job, &s, m, &AtomicBool::new(false));
        let Ok(p) = p else { return false };
        for q in moves(&p.gcode) {
            assert!(
                (0..3).all(|k| q[k] >= -0.001 && q[k] <= m.bed[k] + 0.001),
                "{src}: {q:?}"
            );
        }
        true
    };
    let table = "box(10, 10, 12) + box(60, 60, 2).move(0, 0, 12)";
    let mut done = 0;
    for style in ["normal", "tree"] {
        for (raft, brim) in [(0, true), (3, false), (0, false)] {
            let s = || Settings {
                supports: true,
                support_style: style.into(),
                raft,
                brim,
                brim_width: 12.0,
                ..Default::default()
            };
            done += usize::from(all(s(), table, [30.0, 30.0]));
            done += usize::from(all(s(), table, [150.0, 150.0]));
        }
    }
    assert_eq!(done, 12);
    assert!(all(Settings::default(), "box(180, 180, 1)", [90.0, 90.0]));
    // One that lies over the edge is refused, not cut off.
    assert!(!all(Settings::default(), "box(20, 20, 5)", [5.0, 90.0]));
}

fn grams(p: &Print, k: Kind) -> f64 {
    p.summary.kinds[k as usize][1]
}

#[test]
fn supports_in_both_styles_and_only_where_they_are_wanted() {
    let m = machine("Prusa MK4");
    let table = "box(10, 10, 20) + box(50, 50, 3).move(0, 0, 20)";
    let go = |s: Settings, zones: Vec<Zone>| {
        let solid = &build_simple(table).unwrap().solid;
        let placed = solid.translate(manifold_rust::linalg::Vec3::new(125.0, 105.0, 0.0));
        let job = Job {
            zones,
            ..Job::one(placed, material("PLA"))
        };
        slice_job(&job, &s, m, &AtomicBool::new(false)).unwrap()
    };
    let on = |style: &str| Settings {
        supports: true,
        support_style: style.into(),
        ..Default::default()
    };
    let ball = |x: f64, what| Zone {
        at: [x, 105.0, 20.0],
        r: 8.0,
        what,
    };
    let held = |p: &Print| grams(p, Kind::Support) + grams(p, Kind::Roof);
    let normal = go(on("normal"), vec![]);
    let tree = go(on("tree"), vec![]);
    assert!(
        held(&tree) > 0.5 && held(&tree) < held(&normal) * 0.7,
        "{} {}",
        held(&tree),
        held(&normal)
    );
    let less = go(on("normal"), vec![ball(140.0, Change::NoProp)]);
    assert!(held(&less) < held(&normal) * 0.95);
    let only = go(Settings::default(), vec![ball(140.0, Change::Prop)]);
    assert!(held(&only) > 0.1 && held(&only) < held(&normal) * 0.3);
    // The lines painted for are all by the ball.
    for l in &only.layers {
        for p in l.paths.iter().filter(|p| p.kind == Kind::Support) {
            assert!(p.pts.iter().all(|q| (q[0] - 140.0).abs() < 11.0));
        }
    }
}

#[test]
fn a_ball_changes_what_is_inside_it() {
    let m = machine("Prusa MK4");
    let solid = &build_simple("box(40, 40, 20)").unwrap().solid;
    let go = |zones| {
        let placed = solid.translate(manifold_rust::linalg::Vec3::new(125.0, 105.0, 0.0));
        let job = Job {
            zones,
            ..Job::one(placed, material("PLA"))
        };
        slice_job(&job, &Settings::default(), m, &AtomicBool::new(false)).unwrap()
    };
    let ball = |infill, walls| Zone {
        at: [125.0, 105.0, 10.0],
        r: 8.0,
        what: Change::Inside {
            infill,
            walls,
            pattern: None,
        },
    };
    let (plain, full) = (go(vec![]), go(vec![ball(Some(100.0), None)]));
    // A ball of 8 mm holds 2.14 cm3; 85% of it was air: 2.26 g more, with
    // solid layers a little less where it is cut off.
    let more = full.summary.grams - plain.summary.grams;
    assert!((more - 2.26).abs() < 0.35, "{more}");
    let side = Zone {
        at: [105.0, 105.0, 10.0],
        ..ball(None, Some(7))
    };
    let thick = go(vec![side]);
    assert!(grams(&thick, Kind::Inner) > grams(&plain, Kind::Inner) + 0.3);
    // The outside stays as it was.
    let outer = |p: &Print| grams(p, Kind::Outer);
    assert!((outer(&thick) - outer(&plain)).abs() < 1e-6);
}

#[test]
fn adaptive_layers_are_fine_on_slopes_and_thick_on_walls() {
    let m = machine("Prusa MK4");
    let s = Settings {
        adaptive: true,
        ..Default::default()
    };
    let wall = cut("box(20, 20, 20)", &s, m);
    assert!(wall.layers.len() < 75, "{}", wall.layers.len());
    let dome = cut("sphere(15) & box(40, 40, 15).move(0, 0, 0)", &s, m);
    let (low, high) = (&dome.layers[5], &dome.layers[dome.layers.len() - 3]);
    assert!(high.h < low.h * 0.7, "{} {}", high.h, low.h);
    // It ends where the model ends.
    assert!((wall.layers.last().unwrap().z - 20.0).abs() < 0.02);
    for p in [&wall, &dome] {
        for w in p.layers.windows(2) {
            assert!((w[1].z - w[0].z - w[1].h).abs() < 1e-9);
            assert!((0.08..=0.32).contains(&w[1].h));
        }
    }
}

#[test]
fn seams_line_up_or_go_to_the_painted_place() {
    let m = machine("Prusa MK4");
    let starts = |seam: &str, zones: Vec<Zone>| -> HashSet<[i64; 2]> {
        let solid = &build_simple("cylinder(10, 12)").unwrap().solid;
        let b = solid.bounding_box().min.z;
        let placed = solid.translate(manifold_rust::linalg::Vec3::new(125.0, 105.0, -b));
        let job = Job {
            zones,
            ..Job::one(placed, material("PLA"))
        };
        let s = Settings {
            seam: seam.into(),
            foot: 0.0,
            ..Default::default()
        };
        let p = slice_job(&job, &s, m, &AtomicBool::new(false)).unwrap();
        (p.layers.iter().skip(1).flat_map(|l| &l.paths))
            .filter(|p| p.kind == Kind::Outer)
            .map(|p| p.pts[0].map(|v| (v * 5.0).round() as i64))
            .collect()
    };
    assert!(starts("aligned", vec![]).len() <= 2);
    assert!(starts("random", vec![]).len() > 10);
    let back = starts("back", vec![]);
    assert!(back.iter().all(|p| p[1] > 113 * 5), "{back:?}");
    let ball = Zone {
        at: [115.0, 105.0, 6.0],
        r: 9.0,
        what: Change::Seam,
    };
    let there = starts("back", vec![ball]);
    assert!(there.iter().all(|p| p[0] < 117 * 5), "{there:?}");
}

#[test]
fn a_raft_ironing_and_solid_layers_are_there_when_asked_for() {
    let m = machine("Prusa MK4");
    let raft = cut(
        "box(20, 20, 4)",
        &Settings {
            raft: 3,
            ..Default::default()
        },
        m,
    );
    assert!(grams(&raft, Kind::Raft) > 0.3);
    assert!(raft.layers[3].paths.iter().all(|p| p.kind != Kind::Raft));
    let iron = cut(
        "box(20, 20, 4)",
        &Settings {
            ironing: true,
            top: Some(6),
            bottom: Some(2),
            ..Default::default()
        },
        m,
    );
    let has = |i: usize, k: Kind| iron.layers[i].paths.iter().any(|p| p.kind == k);
    let n = iron.layers.len();
    assert!(has(n - 1, Kind::Ironing) && !has(n - 2, Kind::Ironing));
    assert!(has(1, Kind::Solid) && !has(2, Kind::Solid) && has(2, Kind::Infill));
    assert!(has(n - 6, Kind::Solid) && !has(n - 7, Kind::Solid));
}

#[test]
fn two_filaments_change_over_a_block_and_the_waste_is_told() {
    let m = machine("Bambu Lab A1");
    let at = |src: &str| {
        let s = &build_simple(src).unwrap().solid;
        s.translate(manifold_rust::linalg::Vec3::new(128.0, 128.0, 0.0))
    };
    let item = |src: &str, tool| Item {
        tool,
        ..Item::plain(at(src))
    };
    let job = Job {
        items: vec![
            item("box(20, 20, 4)", 0),
            item("box(10, 20, 4).move(15, 0, 0)", 1),
        ],
        stuff: vec![material("PLA"), material("PETG")],
        ..Job::one(at("box(1, 1, 1)"), material("PLA"))
    };
    let p = slice_job(&job, &Settings::default(), m, &AtomicBool::new(false)).unwrap();
    let s = &p.summary;
    // One change a layer: each layer ends in the colour the next begins with.
    assert_eq!(s.changes, p.layers.len());
    assert!(
        s.waste > 140.0 * 1.24e-3 * (s.changes - 1) as f64,
        "{}",
        s.waste
    );
    assert!((s.tools.iter().sum::<f64>() - s.grams).abs() < 1e-9);
    assert!((s.waste - grams(&p, Kind::Purge)).abs() < 1e-9);
    // Nothing is printed in a new colour before the block has seen it.
    let mut tool = 0;
    for path in p.layers.iter().flat_map(|l| &l.paths) {
        if path.tool != tool {
            assert!(path.kind == Kind::Purge, "{:?}", path.kind);
            tool = path.tool;
        }
    }
    // Without a changer someone does every change, back to the first one too.
    let one = slice_job(
        &job,
        &Settings::default(),
        machine("Prusa MK4"),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(one.gcode.matches("M600\n").count(), one.summary.changes);
    assert!(!one.gcode.contains("\nT0\n") && !one.gcode.contains("\nT1\n"));
    // By height, only the layers up to the change need the block.
    let job = Job {
        items: vec![
            item("box(20, 20, 2)", 0),
            item("box(20, 20, 2).move(0, 0, 2)", 1),
        ],
        stuff: vec![material("PLA"), material("PLA")],
        ..Job::one(at("box(1, 1, 1)"), material("PLA"))
    };
    let p = slice_job(&job, &Settings::default(), m, &AtomicBool::new(false)).unwrap();
    assert_eq!(p.summary.changes, 1);
    assert!(
        p.layers
            .last()
            .unwrap()
            .paths
            .iter()
            .all(|p| p.kind != Kind::Purge)
    );
}

#[test]
fn a_gap_is_bridged_with_threads_the_short_way() {
    let m = machine("Prusa MK4");
    let p = cut("box(30, 20, 10) - box(8, 30, 6)", &Settings::default(), m);
    let i = (p.layers.iter())
        .position(|l| l.paths.iter().any(|p| p.kind == Kind::Bridge))
        .expect("no bridge");
    assert!((p.layers[i].z - 6.2).abs() < 0.11, "{}", p.layers[i].z);
    for path in p.layers[i].paths.iter().filter(|p| p.kind == Kind::Bridge) {
        for w in path.pts.windows(2) {
            let long = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            assert!(long < 2.0 || (w[1][1] - w[0][1]).abs() < 0.01, "{w:?}");
        }
    }
}

#[test]
fn pauses_and_heat_come_at_their_height() {
    let solid = build_simple("box(20, 20, 10)").unwrap().solid;
    let go = |name: &str| {
        let m = machine(name);
        let placed = solid.translate(manifold_rust::linalg::Vec3::new(90.0, 90.0, 0.0));
        let job = Job {
            pauses: vec![tessel::slicer::Pause {
                z: 5.0,
                what: "pause".into(),
            }],
            heats: vec![(0.0, 220), (6.0, 205)],
            ..Job::one(placed, material("PLA"))
        };
        slice_job(&job, &Settings::default(), m, &AtomicBool::new(false))
            .unwrap()
            .gcode
    };
    for (name, word) in [
        ("Prusa MK4", "M601"),
        ("Creality Ender 3", "M0"),
        ("Creality K1", "PAUSE"),
    ] {
        let g = go(name);
        assert_eq!(g.lines().filter(|l| *l == word).count(), 1, "{name}");
        let at = g.find(&format!("\n{word}\n")).unwrap();
        // Five millimetres are down: the next layer is the first above them.
        let next = g[at..].lines().find(|l| l.starts_with("G1 Z")).unwrap();
        assert!(next.starts_with("G1 Z5.2"), "{name}: {next}");
        let cool = g.find("M104 S205").unwrap();
        let z = g[..cool].rfind("G1 Z").unwrap();
        assert!(g[z..].starts_with("G1 Z6.2"), "{}", &g[z..z + 9]);
    }
}
