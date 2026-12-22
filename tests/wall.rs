use std::sync::atomic::AtomicBool;
use tessel::cfd::{Settings, paths_through, run, streamlines, streamlines_along};
use tessel::script::build_simple;
use tessel::wall::Wall;

#[test]
fn the_wall_knows_inside_from_outside() {
    let mesh = build_simple("box(20, 20, 20).move(0, 0, -10)")
        .unwrap()
        .mesh;
    let wall = Wall::new(&mesh, 4.0);
    let n = wall.near([0.0, 0.0, 12.0]).unwrap();
    assert!((n.dist - 2.0).abs() < 1e-4 && n.out[2] > 0.99, "{n:?}");
    let n = wall.near([0.0, 9.0, 0.0]).unwrap();
    assert!((n.dist + 1.0).abs() < 1e-4 && n.out[1] > 0.99, "{n:?}");
    // Off a corner, out along the diagonal.
    let n = wall.near([11.0, 11.0, 11.0]).unwrap();
    assert!((n.dist - 3f32.sqrt()).abs() < 1e-3, "{n:?}");
    assert!(wall.near([0.0, 0.0, 30.0]).is_none());
    let p = wall.outside([0.0, 0.0, 9.5], 0.5);
    assert!((p[2] - 10.5).abs() < 1e-4, "{p:?}");
}

/// On a coarse grid the tunnel sees a ball as a heap of cubes. Paths traced
/// in its flow alone cut into the real ball; along the wall they do not.
#[test]
fn smoke_goes_round_the_real_body_not_the_grid() {
    let mesh = build_simple("sphere(20)").unwrap().mesh;
    let s = Settings {
        direction: "+x".into(),
        speed: 10.0,
        fluid: "air".into(),
        cells: 12,
        ground: false,
        passes: 1.0,
    };
    let (_, f) = run(&mesh, &s, &AtomicBool::new(false), &|_, _, _| {}).unwrap();
    assert!(f.cell > 2.5, "the grid should be coarse, cell {}", f.cell);
    let r = mesh
        .verts
        .iter()
        .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
        .fold(f32::MAX, f32::min);
    // Deepest point of any path inside the faceted ball.
    let deepest = |lines: &[Vec<[f32; 4]>]| {
        lines
            .iter()
            .flatten()
            .map(|p| r - (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt())
            .fold(f32::MIN, f32::max)
    };
    let plain = streamlines(&f, "+x", 120);
    let wall = Wall::new(&mesh, f.cell);
    let kept = streamlines_along(&f, Some(&wall), "+x", 120);
    println!(
        "deepest: grid alone {:.2} mm, along the wall {:.2} mm",
        deepest(&plain),
        deepest(&kept)
    );
    assert!(
        kept.len() >= plain.len() * 9 / 10,
        "{} of {}",
        kept.len(),
        plain.len()
    );
    assert!(
        deepest(&kept) < 0.05,
        "a path went {} mm into the ball",
        deepest(&kept)
    );
    // Some paths pass close by, so the test means something.
    let close = kept
        .iter()
        .filter(|l| {
            l.iter()
                .any(|p| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() < r + f.cell)
        })
        .count();
    assert!(close >= 5, "only {close} paths came near the ball");

    // A rake straight at the ball: its lines part round it, none through it.
    let seeds: Vec<[f32; 3]> = (0..21)
        .map(|i| [-40.0, 0.0, -20.0 + 2.0 * i as f32])
        .collect();
    let rake = paths_through(&f, Some(&wall), &seeds);
    assert_eq!(rake.len(), seeds.len());
    assert!(rake.iter().filter(|l| l.len() > 3).count() >= 18);
    assert!(
        deepest(&rake) < 0.05,
        "a rake line went {} mm into the ball",
        deepest(&rake)
    );
    assert!(
        rake.iter().any(|l| l.iter().any(|p| p[0] > 30.0)),
        "no rake line got past the ball"
    );
}
