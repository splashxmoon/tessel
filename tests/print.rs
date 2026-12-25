use std::sync::atomic::AtomicBool;
use tessel::print::{check, machine, material};
use tessel::script::build_simple;
use tessel::slicer::{Kind, Settings, slice};

fn cut(src: &str, s: &Settings) -> tessel::slicer::Print {
    let m = build_simple(src).unwrap();
    slice(
        &m.solid,
        s,
        machine("Prusa MK4"),
        material("PLA"),
        &AtomicBool::new(false),
    )
    .unwrap()
}

#[test]
fn solid_block_uses_its_own_volume_of_plastic() {
    let s = Settings {
        infill: 100.0,
        ..Default::default()
    };
    let p = cut("box(30, 30, 10)", &s);
    assert_eq!(p.summary.layers, 50);
    // 9 cm3 of PLA is 11.16 g; the skirt adds a little.
    assert!(
        (p.summary.grams / 11.16 - 1.0).abs() < 0.06,
        "{} g",
        p.summary.grams
    );
}

#[test]
fn sparse_infill_saves_plastic_and_keeps_solid_skins() {
    let p = cut("box(30, 30, 10)", &Settings::default());
    assert!(p.summary.grams < 6.5, "{} g", p.summary.grams);
    let has = |l: usize, k: Kind| p.layers[l].paths.iter().any(|p| p.kind == k);
    assert!(has(0, Kind::Solid) && !has(0, Kind::Infill));
    assert!(has(25, Kind::Infill) && !has(25, Kind::Solid));
    assert!(has(49, Kind::Top) && !has(49, Kind::Infill));
}

#[test]
fn outer_wall_lands_on_the_true_size() {
    let p = cut("box(30, 20, 4)", &Settings::default());
    let xs: Vec<f64> = p.layers[8]
        .paths
        .iter()
        .filter(|p| p.kind == Kind::Outer)
        .flat_map(|p| p.pts.iter().map(|q| q[0]))
        .collect();
    let (lo, hi) = xs
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
    assert!(
        (hi - lo + p.width - 30.0).abs() < 0.02,
        "{}",
        hi - lo + p.width
    );
    assert!(((hi + lo) / 2.0 - 125.0).abs() < 0.02);
}

#[test]
fn gcode_is_safe_and_adds_up() {
    let p = cut("box(20, 20, 20) - cylinder(5, 30)", &Settings::default());
    let (mut e, mut z) = (0.0, 0.0);
    for l in p.gcode.lines() {
        let l = l.split(';').next().unwrap();
        assert!(!l.contains("NaN") && !l.contains("inf"), "{l}");
        for w in l.split_whitespace() {
            let v = w[1..].parse::<f64>().unwrap_or(0.0);
            match &w[..1] {
                "X" => assert!((0.0..=250.0).contains(&v), "{l}"),
                "Y" => assert!((0.0..=210.0).contains(&v), "{l}"),
                "Z" => {
                    assert!(v >= z && v <= 220.0, "{l}");
                    z = v
                }
                "E" => e += v,
                _ => {}
            }
        }
    }
    assert!(
        (e / 1000.0 - p.summary.metres).abs() < 0.02,
        "{e} vs {}",
        p.summary.metres
    );
    let heat = p.gcode.find("M109").unwrap();
    assert!(heat < p.gcode.find(";LAYER:0").unwrap());
    assert!(p.gcode.contains("M104 S0") && p.gcode.contains("M140 S0"));
}

#[test]
fn supports_appear_only_under_overhangs() {
    let t = "box(10, 10, 20) + box(40, 10, 4).move(0, 0, 20)";
    let s = Settings {
        supports: true,
        ..Default::default()
    };
    let sup = |src: &str| {
        cut(src, &s)
            .layers
            .iter()
            .flat_map(|l| &l.paths)
            .filter(|p| p.kind == Kind::Support)
            .count()
    };
    assert!(sup(t) > 100);
    assert_eq!(sup("box(10, 10, 20)"), 0);
}

#[test]
fn checks_find_real_problems() {
    let c = |src: &str| {
        let m = build_simple(src).unwrap();
        let c = check(&m, machine("Bambu Lab A1"), material("PLA"));
        (
            c.thinnest_mm,
            c.issues.iter().map(|i| i.title.clone()).collect::<Vec<_>>(),
        )
    };
    assert_eq!(c("box(20, 20, 10)").1, ["Ready to print"]);
    assert_eq!(c("box(300, 20, 10)").1[0], "Too big for this printer");
    assert!((c("box(40, 0.3, 20)").0 - 0.3).abs() < 0.01);
    assert!(
        c("box(10, 10, 20) + box(40, 10, 4).move(0, 0, 20)")
            .1
            .contains(&"Needs supports".into())
    );
    assert!(
        c("sphere(20)")
            .1
            .contains(&"Little contact with the bed".into())
    );
    assert!(
        c("box(9, 9, 9) + box(9, 9, 9).move(30, 0, 0)")
            .1
            .contains(&"Loose pieces".into())
    );
}

#[test]
fn time_and_plastic_add_up_by_kind_and_by_layer() {
    let p = cut("box(30, 30, 10)", &Settings::default());
    let (kinds, layers) = (&p.summary.kinds, &p.each);
    let grams: f64 = kinds.iter().map(|k| k[1]).sum();
    assert!((grams - p.summary.grams).abs() < 1e-6);
    assert!((layers.iter().map(|l| l[1]).sum::<f64>() - p.summary.grams).abs() < 1e-6);
    let minutes = layers.iter().map(|l| l[0]).sum::<f64>() / 60.0;
    assert!((minutes + 4.0 - p.summary.minutes).abs() < 1e-6);
    assert!(kinds.iter().map(|k| k[0]).sum::<f64>() < minutes);
    assert_eq!(kinds[Kind::Support as usize], [0.0, 0.0]);
    assert!(kinds[Kind::Outer as usize][0] > 0.0);
}

#[test]
fn a_small_layer_gets_time_to_cool() {
    let p = cut("box(4, 4, 20)", &Settings::default());
    assert!(p.each[60][0] > 5.0, "{:?}", p.each[60]);
}

#[test]
fn only_a_gap_between_loose_pieces_is_worth_a_warning() {
    let gap = |src: &str| {
        let c = check(
            &build_simple(src).unwrap(),
            machine("Prusa MK4"),
            material("PLA"),
        );
        c.issues.iter().any(|i| i.title == "A gap may close up")
    };
    assert!(gap(
        "box(20, 20, 10) - (cylinder(5.2, 30) - cylinder(5, 30))"
    ));
    // The sliver where a round post meets a wall fills in, and does no harm.
    assert!(!gap(
        "(box(40, 40, 20) - box(36, 36, 30)) + cylinder(4, 20).move(14.05, 0, 0)"
    ));
}

#[test]
fn a_slanted_block_has_no_small_details() {
    for deg in [1, 17, 30, 45, 61] {
        let c = check(
            &build_simple(&format!("box(200, 40, 20).rotate(0, 0, {deg})")).unwrap(),
            machine("Bambu Lab A1"),
            material("PLA"),
        );
        assert_eq!(c.issues.len(), 1, "{deg}: {:?}", c.issues[0].title);
    }
}

#[test]
fn a_long_slope_gets_props_when_the_check_asks_for_them() {
    // A slab leaning `deg` from upright.
    let leaning = |deg: i32| {
        let src = format!(
            "(box(30, 6, 60).rotate({deg}, 0, 0).move(0, 0, 10)) & box(200, 200, 40).move(0, 0, 0)"
        );
        let on = Settings {
            supports: true,
            ..Default::default()
        };
        let c = check(
            &build_simple(&src).unwrap(),
            machine("Prusa MK4"),
            material("PLA"),
        );
        let asks = c.issues.iter().any(|i| i.title == "Needs supports");
        (
            asks,
            cut(&src, &on).summary.kinds[Kind::Support as usize][1],
        )
    };
    let (asks, grams) = leaning(60);
    assert!(asks && grams > 1.0, "{asks} {grams} g");
    let (asks, grams) = leaning(40);
    assert!(!asks && grams == 0.0, "{asks} {grams} g");
}

#[test]
fn a_closed_hollow_is_not_a_loose_piece() {
    let c = check(
        &build_simple("box(20, 20, 20).shell(2)").unwrap(),
        machine("Prusa MK4"),
        material("PLA"),
    );
    assert_eq!(c.bodies, 1);
    assert!(c.issues.iter().all(|i| i.title != "Loose pieces"));
}
