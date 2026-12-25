//! Frames of standard bars: lengths and angles worked out by hand, and bars
//! that really meet without running into each other.
use tessel::frame::list::{Buy, CutList, csv};
use tessel::frame::{Frame, find};
use tessel::making::{answer, check};
use tessel::script::{Model, build_simple};
use tessel::sheet::Kept;

fn build(src: &str) -> Model {
    build_simple(src).unwrap_or_else(|e| panic!("{src}\n{e}"))
}
fn fails(src: &str) -> String {
    match build_simple(src) {
        Ok(_) => panic!("this should not build:\n{src}"),
        Err(e) => e.to_string(),
    }
}
fn frame(m: &Model) -> Frame {
    match m.extra.work.of(0) {
        Some(Kept::Frame(f)) => (**f).clone(),
        _ => panic!("not kept as a frame"),
    }
}
/// Its cut list, once it is sure that no two bars are in the same place and
/// that they all hang together.
fn list(src: &str) -> CutList {
    let m = build(src);
    let f = frame(&m);
    let made = f.made().unwrap();
    let c = f.clashes(&made);
    assert!(c.is_empty(), "{src}\nrun into each other: {c:?}");
    // The hollow of a closed ring is a skin of its own, so the outer one holds
    // more than the whole; of loose pieces each holds less.
    let most = (m.solid.decompose().iter()).fold(0.0, |s: f64, p| s.max(p.volume()));
    assert!(most > m.solid.volume() * (1.0 - 1e-6), "{src}\nin pieces");
    f.cut_list(&made, &Buy::default(), None).unwrap()
}
#[track_caller]
fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}
fn short(l: &CutList) -> Vec<(usize, f64, [f64; 2])> {
    l.cuts
        .iter()
        .map(|c| (c.count, c.length, c.angles))
        .collect()
}

const RING: &str = "[[0, 0, 0], [1000, 0, 0], [1000, 600, 0], [0, 600, 0], [0, 0, 0]]";

#[test]
fn a_mitred_ring_is_two_pairs_sawn_at_45_degrees() {
    let src = format!(r#"frame("SHS 40x40x3", {RING})"#);
    let l = list(&src);
    assert_eq!(short(&l), [(2, 1040.0, [45.0; 2]), (2, 640.0, [45.0; 2])]);
    assert!(l.cuts.iter().all(|c| c.how == "ends lean to each other"));
    // A mitred bar holds as much as its middle line is long.
    let a = find("SHS 40x40x3").unwrap().outline.area();
    near(build(&src).solid.volume(), 3200.0 * a, 1.0);
    near(l.kg, 3.2 * 3.30, 1e-3);
    // 1040, 1040, 640, 640 and four cuts from one bar.
    assert_eq!(l.stock[0].bars.len(), 1);
    near(l.stock[0].waste_mm, 6000.0 - 3360.0, 1e-6);
    assert!(l.stock[0].fewest);
}

#[test]
fn butted_bars_run_on_and_stop_short() {
    let l = list(&format!(
        r#"frame("SHS 40x40x3", {RING}, #{{joint: "butt"}})"#
    ));
    assert_eq!(
        short(&l),
        [
            (1, 1040.0, [0.0; 2]),
            (1, 1000.0, [0.0; 2]),
            (1, 600.0, [0.0; 2]),
            (1, 560.0, [0.0; 2])
        ]
    );
    // A gap for the weld comes off the one that stops.
    let l = list_apart(
        r#"frame("SHS 40x40x3", [[0, 0, 0], [500, 0, 0], [500, 500, 0]], #{joint: "butt", gap: 2})"#,
    );
    assert_eq!(short(&l), [(1, 520.0, [0.0; 2]), (1, 478.0, [0.0; 2])]);
}
fn list_apart(src: &str) -> CutList {
    let f = frame(&build(src));
    f.cut_list(&f.made().unwrap(), &Buy::default(), None)
        .unwrap()
}

#[test]
fn which_bar_runs_on_can_be_chosen() {
    let src =
        |j: &str| format!(r#"frame("SHS 40x40x3", [[0, 0, 0], [500, 0, 0], [500, 300, 0]]){j}"#);
    let l = list(&src(r#".joint([500, 0, 0], "butt", [500, 200, 0])"#));
    assert_eq!(short(&l), [(1, 480.0, [0.0; 2]), (1, 320.0, [0.0; 2])]);
    let l = list(&src(r#".joint([500, 0, 0], "butt")"#));
    assert_eq!(short(&l), [(1, 520.0, [0.0; 2]), (1, 280.0, [0.0; 2])]);
}

#[test]
fn a_round_branch_is_coped_to_the_pipe_it_meets() {
    let l = list(
        r#"frame("CHS 60.3x3.2", [[-500, 0, 0], [500, 0, 0]]).bars("CHS 33.7x3.2", [[0, 0, 0], [0, 0, 500]])"#,
    );
    let c = l.cuts.iter().find(|c| c.profile == "CHS 33.7x3.2").unwrap();
    assert!(c.coped.contains(&true) && c.how.contains("cut to fit"));
    // The long point is where the branch is widest: 500 - sqrt(30.15^2 - 16.85^2).
    near(
        c.length,
        500.0 - (30.15f64.powi(2) - 16.85f64.powi(2)).sqrt(),
        0.1,
    );
}

#[test]
fn a_beam_between_flanges_is_cut_to_the_web() {
    // Across the open side of the other beam, whose web is 4.1 thick.
    let l = list(
        r#"frame("IPE 200", [[0, -500, 0], [0, 500, 0]]).bars("SHS 40x40x3", [[0, 0, 0], [600, 0, 0]])"#,
    );
    let c = l.cuts.iter().find(|c| c.profile == "SHS 40x40x3").unwrap();
    near(c.length, 600.0 - 2.8, 0.01);
    // On top of the flange it is a plain square cut.
    let l = list(
        r#"frame("IPE 200", [[0, -500, 0], [0, 500, 0]]).bars("SHS 40x40x3", [[0, 0, 0], [0, 0, 600]])"#,
    );
    let c = l.cuts.iter().find(|c| c.profile == "SHS 40x40x3").unwrap();
    assert_eq!((c.length, c.coped), (500.0, [false; 2]));
}

const BENCH: &str = r#"let w = 1200; let d = 600; let h = 800;
let top = [[0, 0, h], [w, 0, h], [w, d, h], [0, d, h], [0, 0, h]];
let legs = [[[0, 0, 0], [0, 0, h]], [[w, 0, 0], [w, 0, h]], [[w, d, 0], [w, d, h]], [[0, d, 0], [0, d, h]]];
"#;

#[test]
fn legs_stop_under_a_mitred_top() {
    let src = format!(
        r#"{BENCH} let f = frame("SHS 40x40x3", top); f = f.bars("SHS 40x40x3", legs);
f = f.bars("SHS 40x40x3", [[[0, 0, 200], [0, d, 200]], [[w, 0, 200], [w, d, 200]], [[0, 300, 200], [w, 300, 200]]]);
f"#
    );
    let l = list(&src);
    assert_eq!(
        short(&l),
        [
            (2, 1240.0, [45.0; 2]),
            (1, 1160.0, [0.0; 2]),
            (4, 780.0, [0.0; 2]),
            (2, 640.0, [45.0; 2]),
            (2, 560.0, [0.0; 2]),
        ]
    );
    // Turned about and carried off it is the same list.
    let l2 = list(&format!("{} .rotate(20, 30, 40).move(9, 8, 7)", src));
    assert_eq!(short(&l), short(&l2));
}

#[test]
fn every_family_makes_a_cube_whose_bars_only_touch() {
    for p in [
        "SHS 40x40x3",
        "RHS 60x40x3",
        "CHS 48.3x3.2",
        "L 50x50x5",
        "UPE 100",
        "IPE 100",
        "T-slot 40x40",
        "flat 40x10",
        "rod 20",
    ] {
        for j in ["mitre", "butt", "cope"] {
            let src = format!(
                r#"let s = 700;
let ring = |z| [[0, 0, z], [s, 0, z], [s, s, z], [0, s, z], [0, 0, z]];
frame("{p}", [[[0, 0, 0], [s, 0, 0], [s, s, 0], [0, s, 0], [0, 0, 0]], [[0, 0, s], [s, 0, s], [s, s, s], [0, s, s], [0, 0, s]],
[[0, 0, 0], [0, 0, s]], [[s, 0, 0], [s, 0, s]], [[s, s, 0], [s, s, s]], [[0, s, 0], [0, s, s]], [[0, 0, 0], [s, s, 0]]], #{{joint: "{j}"}})"#
            );
            let f = frame(&build(&src));
            let m = f.made().unwrap_or_else(|e| panic!("{p} {j}: {e}"));
            let c = f.clashes(&m);
            assert!(c.is_empty(), "{p} {j}: {c:?}");
            let l = f.cut_list(&m, &Buy::default(), None).unwrap();
            assert_eq!(l.cuts.iter().map(|c| c.count).sum::<usize>(), 13);
            assert!(
                l.cuts.iter().all(|c| c.length > 550.0),
                "{p} {j}: {:?}",
                short(&l)
            );
        }
    }
}

#[test]
fn a_slanted_brace_is_cut_at_its_own_angle() {
    // 3-4-5: the brace leans 36.87 degrees.
    let l = list(
        r#"frame("SHS 40x40x3", [[[0, 0, 0], [900, 0, 0]], [[0, 0, 0], [0, 0, 700]]], #{joint: "butt"})
.bars("SHS 40x40x3", [[100, 0, 0], [500, 0, 300]])"#,
    );
    let c = l.cuts.iter().find(|c| c.angles[0] > 0.0).unwrap();
    near(c.angles[0], 53.13, 0.01);
}

#[test]
fn mirrored_pieces_of_an_angle_are_not_mixed_up() {
    // The ends of an angle bar can't be swapped by turning it.
    let l = list(&format!(r#"frame("L 60x40x5", {RING})"#));
    assert_eq!(l.cuts.len(), 2, "{:?}", short(&l));
    // Two bars with one mitred end each, a left and a right one. In a mirror
    // they change places.
    let m = build(
        r#"let f = frame("L 60x40x5", [[0, 0, 0], [900, 0, 0], [900, 900, 0]]);
part("a", f); part("b", f.mirror_x().move(-500, 0, 0));"#,
    );
    let both: Vec<Frame> = (m.extra.work.0.iter())
        .map(|(_, k)| match k {
            Kept::Frame(f) => (**f).clone(),
            Kept::Sheet(_) => panic!(),
        })
        .collect();
    assert_eq!(both.len(), 2);
    let mut one = both[0].clone();
    one.members.extend(both[1].members.iter().cloned());
    let l = one
        .cut_list(&one.made().unwrap(), &Buy::default(), None)
        .unwrap();
    let who: Vec<Vec<usize>> = l.cuts.iter().map(|c| c.members.clone()).collect();
    assert_eq!(who, [[0, 3], [1, 2]], "{:?}", short(&l));
}

#[test]
fn gussets_and_caps() {
    let src = format!(
        r#"{BENCH} frame("SHS 40x40x3", [[0, 0, 0], [0, 0, h], [w, 0, h], [w, 0, 0]]).gusset([0, 0, h], 80, 5).gusset([w, 0, h], 80, 5).caps(3)"#
    );
    let l = list(&src);
    let p: Vec<_> = l
        .plates
        .iter()
        .map(|p| (p.kind, p.count, p.thickness, p.size))
        .collect();
    assert_eq!(
        p,
        [
            ("cap", 2, 3.0, [40.0, 40.0]),
            ("gusset", 2, 5.0, [80.0, 80.0])
        ]
    );
    // The caps are within the height, so the legs give way.
    let b = build(&src).solid.bounding_box();
    near(b.min.z, 0.0, 1e-6);
    near(b.max.z, 820.0, 2e-3);
    let leg = l.cuts.iter().find(|c| c.count == 2).unwrap();
    near(leg.length, 817.0, 1e-6);
}

/// Two clicks on the outside of two legs make a level rail between their middles.
#[test]
fn a_bar_between_two_that_were_pointed_at() {
    let two = r#"frame("SHS 40x40x3", [[[0, 0, 0], [0, 0, 800]], [[600, 0, 0], [600, 0, 800]]])"#;
    let m = |how: &str| {
        let src = format!(
            r#"{two}.bars("SHS 30x30x3", [[20, 5, 203.5], [580, -20, 240]], #{{ between: "{how}" }})"#
        );
        frame(&build(&src)).members.last().unwrap().clone()
    };
    let (a, b) = (m("square"), m("points"));
    assert_eq!((a.a, a.b), ([0.0, 0.0, 203.5], [600.0, 0.0, 203.5]));
    assert_eq!((b.a, b.b), ([0.0, 0.0, 203.5], [600.0, 0.0, 240.0]));
    // Near an end it goes to the end.
    let src = format!(
        r#"{two}.bars("SHS 30x30x3", [[0, 20, 790], [600, 20, 700]], #{{ between: "square" }})"#
    );
    let c = frame(&build(&src)).members.last().unwrap().clone();
    assert_eq!((c.a, c.b), ([0.0, 0.0, 800.0], [600.0, 0.0, 800.0]));
    let e = fails(&format!(
        r#"{two}.bars("SHS 30x30x3", [[20, 0, 100], [20, 0, 500]], #{{ between: "square" }})"#
    ));
    assert!(e.contains("same bar"), "{e}");
}

/// Every size the window offers is one the tables have.
#[test]
fn the_window_offers_sizes_that_exist() {
    let ts = include_str!("../ui/src/lib/sheet.ts");
    let l = ts
        .split("PROFILES = [")
        .nth(1)
        .unwrap()
        .split(']')
        .next()
        .unwrap();
    let names: Vec<_> = l.split('"').skip(1).step_by(2).collect();
    assert!(names.len() > 20);
    for n in names {
        let p = find(n).unwrap();
        assert!(p.listed && p.name == n, "{n}: {}", p.name);
    }
}

#[test]
fn long_pieces_and_odd_sizes_are_said() {
    let l = list(r#"frame("SHS 35x35x3", [[0, 0, 0], [6500, 0, 0]])"#);
    assert!(l.cuts[0].too_long && l.stock[0].bars.is_empty());
    assert!(l.notes.iter().any(|n| n.contains("longer than a bar")));
    assert!(l.notes.iter().any(|n| n.contains("not in the size tables")));
    let l = list(&format!(r#"frame("SHS 40x40x3", {RING})"#));
    let t = csv(&l);
    assert!(t.contains("SHS 40x40x3,2,1040,45,45"), "{t}");
}

#[test]
fn a_frame_stays_one_when_drilled_and_ends_when_joined() {
    let src = format!(r#"let f = frame("SHS 40x40x3", {RING}); "#);
    let m = build(&format!("{src} f - cylinder(4, 100).move(500, 0, -50)"));
    let f = frame(&m);
    assert!(f.drilled);
    let l = f
        .cut_list(&f.made().unwrap(), &Buy::default(), None)
        .unwrap();
    assert!(l.notes.iter().any(|n| n.contains("Holes")));
    let e = fails(&format!(
        "{src} (f - cylinder(4, 100).move(500, 0, -50)).caps(3)"
    ));
    assert!(e.contains("before holes"), "{e}");
    let e = fails(&format!("{src} (f + box(9, 9, 900)).caps(3)"));
    assert!(e.contains("frame()"), "{e}");
}

#[test]
fn the_example_in_the_guide_builds_and_the_shop_takes_it() {
    let text = tessel::script::LANGUAGE;
    let text = &text[text.find("FRAME EXAMPLE").unwrap()..];
    let src = &text[text.find('\n').unwrap()..text.find("\nMOTION").unwrap()];
    let m = build(src);
    let r = check(&m);
    let p = &r.pieces[0];
    let w = &p.ways[0];
    assert_eq!((p.best, w.verdict), (Some("frame"), "suits"), "{w:?}");
    let b = w.basis.as_ref().unwrap();
    // Four corners where three bars meet, and six ends on another bar.
    assert_eq!(
        (b.saws, b.joints, b.plates, b.bolted),
        (11, 4 * 2 + 6, 4, false)
    );
    let t = answer(
        &m,
        &serde_json::json!({"process": "frame", "quantity": 5, "bar": 3000}),
    )
    .unwrap();
    for say in [
        "Cut list",
        "bars of 3000 mm",
        "rough cost of 5",
        "never a quote",
    ] {
        assert!(t.contains(say), "{say}: {t}");
    }
}

#[test]
fn the_shop_check_finds_what_was_drawn_wrong() {
    let find = |src: &str, kind: &str| {
        let r = check(&build(src));
        let w = r.pieces[0].ways[0].clone();
        let f = w.findings.iter().find(|f| f.kind == kind);
        let f = f.unwrap_or_else(|| panic!("no {kind} in {w:?}")).clone();
        assert!(!f.tris.is_empty());
        (f.level, w.basis.is_some())
    };
    let two = |z: f64, y: f64| {
        format!(
            r#"frame("SHS 40x40x3", [[[0, 0, 0], [900, 0, 0]], [[450, {y:?}, {z:?}], [450, 500, {z:?}]]])"#
        )
    };
    assert_eq!(find(&two(10.0, -300.0), "bars clash"), ("stop", false));
    assert_eq!(find(&two(0.0, 25.0), "bar misses"), ("look", true));
    assert_eq!(find(&two(0.0, 300.0), "frame loose"), ("look", true));
    assert_eq!(
        find(
            r#"frame("SHS 40x40x3", [[0, 0, 0], [7000, 0, 0]])"#,
            "bar long"
        ),
        ("cost", true)
    );
    assert_eq!(
        find(
            r#"frame("SHS 40x40x3", [[0, 0, 0], [900, 0, 0], [100, 300, 0]])"#,
            "saw angle"
        ),
        ("cost", true)
    );
}

#[test]
fn mistakes_are_told_plainly() {
    for (src, say) in [
        (r#"frame("SHS 40x40x3", [])"#, "at least one line"),
        (r#"frame("SHS 40x40x3", [[0, 0, 0]])"#, "two points"),
        (r#"frame("SHS 40x40x3", [[0, 0, 0], [0, 0, 0]])"#, "same"),
        (r#"frame("wood", [[0, 0, 0], [0, 0, 9]])"#, "no size"),
        (
            r#"frame("SHS 40x40x3", [[0, 0, 0], [500, 0, 0]], #{joint: "glue"})"#,
            "\"mitre\"",
        ),
        (
            r#"frame("SHS 40x40x3", [[0, 0, 0], [500, 0, 0]]).joint([200, 90, 0], "butt")"#,
            "no bars meet",
        ),
        (
            r#"frame("SHS 40x40x3", [[0, 0, 0], [500, 0, 0]]).gusset([0, 0, 0], 50, 5)"#,
            "no corner",
        ),
        (
            r#"frame("SHS 40x40x3", [[0, 0, 0], [500, 0, 0]]).bars("rod 8", [[500, 0, 0], [0, 0, 0]])"#,
            "two bars",
        ),
        (
            r#"frame("SHS 100x100x5", [[0, 0, 0], [500, 0, 0]]).bars("rod 8", [[250, 0, 0], [250, 0, 30]])"#,
            "too short",
        ),
    ] {
        let e = fails(src);
        assert!(e.contains(say), "{src}: {e}");
        assert!(!e.contains('\u{2014}'), "{e}");
    }
}
