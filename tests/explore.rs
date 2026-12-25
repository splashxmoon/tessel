//! The search through versions, held against problems whose answers are known.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tessel::api::{App, Secrets};
use tessel::explore::{Aim, Ask, Desk, Judged, Met, Search, Span, plan};

fn span(name: &str, min: f64, max: f64, whole: bool) -> Span {
    let now = if whole {
        ((min + max) / 2.0).round()
    } else {
        (min + max) / 2.0
    };
    Span {
        name: name.into(),
        min,
        max,
        whole,
        now,
    }
}
fn small(l: &[&str]) -> Vec<Aim> {
    let aim = |w: &&str| Aim {
        what: w.to_string(),
        large: false,
    };
    l.iter().map(aim).collect()
}
fn search(sizes: Vec<Span>, aims: Vec<Aim>, runs: usize) -> Search {
    Search {
        id: "1".into(),
        script: String::new(),
        printing: String::new(),
        ask: Ask {
            aims,
            runs: Some(runs),
            ..Default::default()
        },
        sizes,
        versions: Vec::new(),
        best: Vec::new(),
        seconds: 0.0,
        ended: None,
    }
}
fn figures<const N: usize>(l: [(&str, f64); N]) -> Judged {
    Judged {
        figures: l.map(|(k, v)| (k.to_string(), v)).into(),
        ..Default::default()
    }
}
fn most(name: &str, value: f64, most: f64) -> Met {
    Met {
        name: name.into(),
        met: Some(value <= most),
        value: Some(value),
        most: Some(most),
        least: None,
        ..Default::default()
    }
}
type Test = dyn Fn(&[f64]) -> Result<Judged, String>;
fn go(mut s: Search, test: &Test) -> Search {
    let off = AtomicBool::new(false);
    s.run(&mut |p| test(p), &off, &mut |_| {});
    s
}
/// How many runs it took to come within `share` of the answer.
fn runs_to(s: &Search, what: &str, answer: f64, share: f64) -> Option<usize> {
    s.versions
        .iter()
        .position(|v| v.good(&s.ask.aims) && v.judged.figures[what] <= answer * (1.0 + share))
        .map(|i| i + 1)
}

/// A cantilever 500 mm long with 1000 N at its end, b wide and h high. The
/// stress is 6 F L / (b h2), at most 100 MPa, so b h2 is 30,000 mm3 or more;
/// and h may be 4 b at most, so that it does not tip over sideways. The
/// lightest has both at their limits: b = (30000 / 16)^(1/3) = 12.33 mm.
fn cantilever(p: &[f64]) -> Result<Judged, String> {
    let (b, h) = (p[0], p[1]);
    let stress = 6.0 * 1000.0 * 500.0 / (b * h * h);
    let mut j = figures([("weight", b * h), ("stress", stress)]);
    j.goals = vec![most("stress", stress, 100.0), most("slender", h / b, 4.0)];
    Ok(j)
}
fn section() -> Vec<Span> {
    vec![span("b", 5.0, 40.0, false), span("h", 10.0, 80.0, false)]
}

#[test]
fn a_cantilevers_lightest_section_is_found_in_few_runs() {
    let b = (30_000.0f64 / 16.0).cbrt();
    let answer = 4.0 * b * b;
    let s = go(search(section(), small(&["weight"]), 40), &cantilever);
    let v = &s.versions[s.best[0]];
    let (two, one) = (
        runs_to(&s, "weight", answer, 0.02),
        runs_to(&s, "weight", answer, 0.005),
    );
    println!(
        "answer {answer:.2} mm2 at b {b:.2}; found {:.2} at {:?}; within 2% in {two:?} runs, 0.5% in {one:?}",
        v.judged.figures["weight"], v.sizes
    );
    assert!(two.unwrap() <= 20 && one.unwrap() <= 30);
    // No version that breaks a goal is ever called good.
    assert!(v.sizes[0] * v.sizes[1].powi(2) >= 30_000.0 - 1e-6);
}

#[test]
fn whole_number_sizes_stay_whole_and_the_best_of_all_is_found() {
    // Bolts: n of size d carry the load together. Fewer grams are better.
    let test = |p: &[f64]| {
        let (n, d, t) = (p[0], p[1], p[2]);
        assert!(p.iter().all(|v| v.fract() == 0.0), "{p:?}");
        let grams = n * 0.02 * d.powi(3) + 3.0 * t * (20.0 + n * d);
        let shear = 40_000.0 / (n * 0.785 * d * d);
        let crush = 40_000.0 / (n * d * t);
        let mut j = figures([("weight", grams)]);
        j.goals = vec![most("shear", shear, 120.0), most("crush", crush, 150.0)];
        Ok(j)
    };
    let space = vec![
        span("n", 2.0, 12.0, true),
        span("d", 3.0, 16.0, true),
        span("t", 2.0, 12.0, true),
    ];
    let mut answer = f64::MAX;
    for n in 2..=12 {
        for d in 3..=16 {
            for t in 2..=12 {
                let j = test(&[f64::from(n), f64::from(d), f64::from(t)]).unwrap();
                if j.goals.iter().all(|g| g.met == Some(true)) {
                    answer = answer.min(j.figures["weight"]);
                }
            }
        }
    }
    let s = go(search(space, small(&["weight"]), 60), &test);
    let took = runs_to(&s, "weight", answer, 1e-9);
    println!("best of 1694 is {answer:.1} g, found in {took:?} runs");
    assert!(runs_to(&s, "weight", answer, 0.02).unwrap() <= 40);
    let mut seen: Vec<_> = s
        .versions
        .iter()
        .map(|v| format!("{:?}", v.sizes))
        .collect();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 60, "none is tested twice");
}

#[test]
fn it_ends_when_every_version_has_been_tested() {
    let s = go(
        search(vec![span("n", 1.0, 5.0, true)], small(&["weight"]), 99),
        &|p| Ok(figures([("weight", (p[0] - 4.0).powi(2))])),
    );
    assert_eq!(s.versions.len(), 5);
    assert_eq!(s.versions[s.best[0]].sizes, [4.0]);
    assert!(s.ended.unwrap().contains("Every version"));
}

/// The area below and left of a corner that a front has won.
fn won(front: &mut [[f64; 2]], corner: [f64; 2]) -> f64 {
    front.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let (mut top, mut sum) = (corner[1], 0.0);
    for p in front.iter().filter(|p| p[0] < corner[0]) {
        sum += (corner[0] - p[0]) * (top - p[1]).max(0.0);
        top = top.min(p[1]);
    }
    sum
}

/// Binh and Korn's problem with two aims and two limits, whose best trade-offs
/// are known: x = y from 0 to 3, then y = 3 and x from 3 to 5.
fn binh_korn(p: &[f64]) -> Result<Judged, String> {
    let (x, y) = (p[0], p[1]);
    let mut j = figures([
        ("weight", 4.0 * x * x + 4.0 * y * y),
        ("stress", (x - 5.0).powi(2) + (y - 5.0).powi(2)),
    ]);
    j.goals = vec![
        most("one", (x - 5.0).powi(2) + y * y, 25.0),
        most("two", -(x - 8.0).powi(2) - (y + 3.0).powi(2), -7.7),
    ];
    Ok(j)
}

#[test]
fn two_aims_give_the_whole_set_of_best_trade_offs() {
    let space = vec![span("x", 0.0, 5.0, false), span("y", 0.0, 3.0, false)];
    let s = go(search(space, small(&["weight", "stress"]), 40), &binh_korn);
    let corner = [140.0, 50.0];
    let mut truth: Vec<[f64; 2]> = (0..=5000)
        .map(|i| {
            let x = f64::from(i) / 1000.0;
            let j = binh_korn(&[x, x.min(3.0)]).unwrap();
            [j.figures["weight"], j.figures["stress"]]
        })
        .collect();
    let mut found: Vec<[f64; 2]> = s
        .best
        .iter()
        .map(|i| ["weight", "stress"].map(|n| s.versions[*i].judged.figures[n]))
        .collect();
    // Along the front one goes up as the other comes down.
    assert!(
        found
            .windows(2)
            .all(|w| w[0][0] < w[1][0] && w[0][1] > w[1][1])
    );
    let share = won(&mut found, corner) / won(&mut truth, corner);
    println!(
        "{} trade-offs in 40 runs cover {:.1}% of the known ones",
        found.len(),
        100.0 * share
    );
    assert!(share > 0.95 && share <= 1.0 + 1e-9 && found.len() >= 12);
}

#[test]
fn what_does_not_build_or_is_not_known_is_never_a_goal_met() {
    // The lightest would be at x = 0.2, but nothing below 0.4 builds; and
    // between 0.4 and 0.5 the stress is not known, which is not a pass.
    let test = |p: &[f64]| {
        let x = p[0];
        if x < 0.4 {
            return Err("the walls run into each other".to_string());
        }
        let mut j = figures([("weight", 1.0 + (x - 0.2).powi(2) + (p[1] - 0.7).powi(2))]);
        let known = x >= 0.5;
        j.goals = vec![Met {
            name: "stress".into(),
            met: known.then_some(true),
            ..Default::default()
        }];
        Ok(j)
    };
    let space = vec![span("x", 0.0, 1.0, false), span("y", 0.0, 1.0, false)];
    let s = go(search(space, small(&["weight"]), 40), &test);
    let v = &s.versions[s.best[0]];
    println!(
        "best {:?}, {} did not build",
        v.sizes,
        s.versions.iter().filter(|v| v.error.is_some()).count()
    );
    assert!(v.sizes[0] >= 0.5 && v.judged.figures["weight"] < 1.09 * 1.01);
    // It learns to keep away from where nothing builds.
    let late = &s.versions[20..];
    assert!(late.iter().filter(|v| v.error.is_some()).count() <= 7);
    // A figure that is no number is not known either.
    let odd = go(search(section(), small(&["weight"]), 30), &|_| {
        Ok(figures([("weight", f64::NAN)]))
    });
    assert!(odd.best.is_empty() && odd.versions.len() == 8);
    assert!(odd.ended.unwrap().contains("None of the first 8"));
}

#[test]
fn stopped_and_gone_on_with_it_is_the_same_search() {
    let whole = go(search(section(), small(&["weight"]), 24), &cantilever);
    // Pressed in the middle of the tenth: that one leaves no trace.
    let off = AtomicBool::new(false);
    let mut s = search(section(), small(&["weight"]), 24);
    let mut n = 0;
    let mut kept = 0;
    s.run(
        &mut |p| {
            n += 1;
            if n == 10 {
                off.store(true, Ordering::Relaxed);
                return Err("Stopped.".into());
            }
            cantilever(p)
        },
        &off,
        &mut |s| kept = s.versions.len(),
    );
    assert_eq!((s.versions.len(), kept), (9, 9));
    assert_eq!(s.ended.as_deref(), Some("Stopped."));
    // Through a file and back, as after a restart.
    let s: Search = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    let s = go(s, &cantilever);
    assert_eq!(s.versions.len(), 24);
    assert!(s.ended.is_none());
    for (a, b) in s.versions.iter().zip(&whole.versions) {
        assert_eq!(a.sizes, b.sizes);
    }
}

#[test]
fn a_long_night_stays_quick_between_tests() {
    let mut s = search(section(), small(&["weight", "stress"]), 300);
    s = go(s, &cantilever);
    let clock = Instant::now();
    tessel::explore::next(&s.sizes, &s.ask.aims, &s.versions).unwrap();
    let took = clock.elapsed();
    println!("choosing the next of 300 took {took:?}");
    assert!(took < Duration::from_secs(5));
}

// ------------------------------------------------------- with the real solver

/// A bar 100 mm long, held at one end and pushed down at the other. By the
/// textbook it bends F L^3 / (3 E I).
const BAR: &str = "let b = param(\"wide\", 12, 6, 20);\nlet h = param(\"high\", 12, 6, 24);\nlet spare = param(\"spare\", 1, 0, 2);\nbox(100, b, h).move(50, 0, 0)";
fn bar_ask(runs: usize) -> Value {
    json!({
        "sizes": [{"name": "wide"}, {"name": "high", "max": 20}],
        "aims": [{"what": "weight"}],
        "goals": [{"what": "bend", "most": 0.5}],
        "stress": {"material": "PLA", "detail": "quick",
            "holds": [{"Box": {"lo": [0, -6, 0], "hi": [0, 6, 12]}}],
            "loads": [{"Force": {"at": [100, 0, 6], "newtons": [0, 0, -40], "spread_mm": 3}}]},
        "runs": runs
    })
}
fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tessel-explore-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn app(dir: &Path) -> Arc<App> {
    App::new(
        dir.to_path_buf(),
        Secrets {
            get: Box::new(|_| None),
            set: Box::new(|_, _| Ok(())),
        },
    )
}
fn wait(app: &Arc<App>, until: impl Fn(&Value) -> bool) -> Value {
    let clock = Instant::now();
    loop {
        let p = app.call("poll", &json!({})).unwrap()["explore"].clone();
        if until(&p) {
            return p;
        }
        assert!(clock.elapsed() < Duration::from_secs(100), "{p}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_real_solver_finds_the_lightest_bar_and_the_night_survives_a_restart() {
    let dir = scratch("bar");
    let one = app(&dir);
    let start = json!({"script": BAR, "ask": bar_ask(22), "material": "PLA"});
    one.call("explore_start", &start).unwrap();
    wait(&one, |p| p["tested"].as_u64() >= Some(5));
    one.call("explore_stop", &json!({})).unwrap();
    let p = wait(&one, |p| p["running"] == false);
    let before = p["tested"].as_u64().unwrap();
    assert!((5..22).contains(&before));
    drop(one);

    // A new app on the same folder has it, and goes on with it.
    let two = app(&dir);
    assert_eq!(
        wait(&two, |_| true)["tested"].as_u64(),
        Some(before),
        "kept through a restart"
    );
    two.call("explore_go", &json!({})).unwrap();
    wait(&two, |p| p["running"] == false);
    let s: Search =
        serde_json::from_value(two.call("explore_report", &json!({})).unwrap()).unwrap();
    assert_eq!(s.versions.len(), 22);
    let v = &s.versions[s.best[0]];
    // Bending goes with b h3, weight with b h: as high as it may be, then as
    // wide as it must.
    let e = tessel::stress::material("PLA").unwrap().stiffness_mpa;
    let b = 4.0 * 40.0 * 100f64.powi(3) / (e * 0.5 * 20f64.powi(3));
    let answer = (b.max(6.0) * 20.0 * 100.0) / 1000.0 * 1.24;
    let grams = v.judged.figures["weight"];
    println!(
        "textbook b {b:.2}, {answer:.2} g; found {:?}, {grams:.2} g, bends {:.3} mm, {:.1} s",
        v.sizes, v.judged.figures["bend"], s.seconds
    );
    assert!((grams / answer - 1.0).abs() < 0.06);
    // Spent; it takes a new budget to go on.
    assert!(two.call("explore_go", &json!({})).is_err());
    let past = two.call("explore_past", &json!({})).unwrap();
    assert_eq!(past[0]["tested"], 22);
    let odd = json!({"id": "../../prefs"});
    assert!(two.call("explore_open", &odd).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_agent_is_told_the_best_the_unknown_and_the_design_as_it_was() {
    let dir = scratch("agent");
    let mut ask = bar_ask(9);
    ask["aims"] = json!([{"what": "weight"}, {"what": "stress"}]);
    // The hold sits on the end face in the middle, which every version has.
    let stop = Arc::new(AtomicBool::new(false));
    let desk = Desk::default();
    let said = desk
        .ask(&dir, BAR, &ask.to_string(), "PLA", &stop, &|| true)
        .unwrap();
    println!("{said}");
    for s in [
        "best trade-offs between weight and stress",
        "Tested 9 versions",
        "wide = ",
        "The design as it was: wide = 12, high = 12",
        "never counted as met",
    ] {
        assert!(said.contains(s), "{s}");
    }
    // Again with the same switch, as an agent does, and then stopped.
    assert!(
        desk.ask(&dir, BAR, &ask.to_string(), "PLA", &stop, &|| true)
            .is_ok()
    );
    stop.store(true, Ordering::Relaxed);
    assert_eq!(
        desk.ask(&dir, BAR, &ask.to_string(), "PLA", &stop, &|| true),
        Err("Stopped.".into())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_held_face_that_moved_away_is_unknown_and_not_a_pass() {
    // The step the part is held on goes down to nothing as "step" does.
    let src = "let s = param(\"step\", 10, 0, 10);\nlet w = param(\"wide\", 10, 8, 12);\nlet a = box(60, w, 10);\nif s > 0.5 { a += box(20, w, s).move(0, 0, 10); }\na";
    let ask = json!({
        "sizes": [{"name": "step"}, {"name": "wide"}], "aims": [{"what": "weight"}],
        "goals": [{"what": "safety", "least": 1}],
        "stress": {"material": "PLA", "detail": "quick",
            "holds": [{"Box": {"lo": [-8, -4, 10], "hi": [-8, 4, 19]}}, {"Box": {"lo": [-10, -5, 12], "hi": [-10, 5, 20]}}],
            "loads": [{"Force": {"at": [30, 0, 5], "newtons": [0, 0, -5], "spread_mm": 4}}]},
        "runs": 7
    });
    let dir = scratch("gone");
    let stop = Arc::new(AtomicBool::new(false));
    let desk = Desk::default();
    let said = desk
        .ask(&dir, src, &ask.to_string(), "PLA", &stop, &|| true)
        .unwrap();
    println!("{said}");
    let id = std::fs::read_dir(dir.join("explore"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    let s: Search = serde_json::from_slice(&std::fs::read(id.path()).unwrap()).unwrap();
    let flat = |v: &&tessel::explore::Version| v.sizes[0] <= 0.5;
    for v in s.versions.iter().filter(flat) {
        assert!(!v.good(&s.ask.aims) && !v.judged.withheld.is_empty());
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn what_cannot_be_searched_is_said_before_it_starts() {
    let with = |k: &str, v: Value| {
        let mut a = bar_ask(5);
        a[k] = v;
        let a: Ask = serde_json::from_value(a).unwrap();
        plan(BAR, a, "PLA").err().unwrap_or_default()
    };
    for (k, v, why) in [
        (
            "sizes",
            json!([{"name": "depth"}]),
            "The sizes are: wide, high, spare",
        ),
        ("sizes", json!([]), "one to twelve"),
        (
            "sizes",
            json!([{"name": "wide", "min": 9, "max": 9}]),
            "no room",
        ),
        ("aims", json!([{"what": "beauty"}]), "Choose from weight"),
        ("aims", json!([{"what": "temperature"}]), "what warms"),
        ("stress", Value::Null, "Say where the part is held"),
        ("goals", json!([{"what": "bend"}]), "needs a"),
        ("runs", Value::Null, "how many runs or minutes"),
    ] {
        let said = with(k, v);
        assert!(said.contains(why), "{k}: {said}");
    }
}

/// The bar again, with what it must do written in its script.
fn scripted(goals: &str) -> String {
    format!(
        "{}\nlet held = #{{ material: \"PLA\", detail: \"quick\", holds: [#{{ Box: #{{ lo: [0, -b / 2, 0], hi: [0, b / 2, h] }} }}], loads: [#{{ Force: #{{ at: [100, 0, h / 2], newtons: [0, 0, -40], spread_mm: 3 }} }}] }};\n{goals}\nbar",
        BAR.replace("box(100", "let bar = box(100") + ";"
    )
}

#[test]
fn the_goals_of_the_script_steer_the_search_and_the_best_is_checked_in_full() {
    let dir = scratch("goals");
    let one = app(&dir);
    // No holds or loads but those of the goal, and an aim it answers too.
    let src = scripted(
        "goal(\"bend < 0.5 mm\", held); goal(\"wall >= 5 mm\"); goal(\"drag < 50 N\", #{ direction: \"+y\", speed: 0.05, cells: 72 });",
    );
    let ask = json!({"sizes": [{"name": "wide"}, {"name": "high", "max": 20}], "aims": [{"what": "weight"}], "runs": 14});
    one.call(
        "explore_start",
        &json!({"script": src, "ask": ask, "material": "PLA"}),
    )
    .unwrap();
    wait(&one, |p| p["running"] == false);
    let s: Search =
        serde_json::from_value(one.call("explore_report", &json!({})).unwrap()).unwrap();
    println!("{}", tessel::explore::tell(&s));
    let v = &s.versions[s.best[0]];
    // The figure behind a goal is there, though nobody asked for it.
    assert!(v.judged.figures["bend"] < 0.5);
    let [bend, wall, drag] = &v.judged.goals[..] else {
        panic!("{:?}", v.judged.goals)
    };
    assert!(bend.script && bend.most == Some(0.5) && bend.value.is_some());
    assert_eq!(wall.met, Some(true));
    // The tunnel is left out of the search, and says so.
    assert!(drag.skipped && drag.met.is_none() && drag.why.contains("minutes"));
    // In the full check it is not.
    let full = v.checked.as_ref().expect("checked in full");
    assert!(full.goals.iter().all(|g| !g.skipped));
    assert!(v.good(&s.ask.aims) && full.goals[2].met == Some(true));
    let said = tessel::explore::tell(&s);
    assert!(said.contains("[checked in full]") && said.contains("NOT TESTED"));
    // Any other version can be checked in full too.
    let i = (0..s.versions.len())
        .find(|i| s.versions[*i].checked.is_none())
        .unwrap();
    one.call("explore_check", &json!({"version": i})).unwrap();
    wait(&one, |p| p["running"] == false);
    let s: Search =
        serde_json::from_value(one.call("explore_report", &json!({})).unwrap()).unwrap();
    assert!(s.versions[i].checked.is_some() && s.versions.len() == 14);
    // The goals can be left out.
    let ask = json!({"sizes": [{"name": "wide"}], "aims": [{"what": "cost"}], "runs": 3, "script_goals": false});
    one.call(
        "explore_start",
        &json!({"script": src, "ask": ask, "material": "PLA"}),
    )
    .unwrap();
    wait(&one, |p| p["running"] == false);
    let s: Search =
        serde_json::from_value(one.call("explore_report", &json!({})).unwrap()).unwrap();
    let v = &s.versions[s.best[0]];
    assert!(v.judged.goals.is_empty());
    // Its grams of PLA at the typical price of a kilogram.
    assert!(
        (v.judged.figures["cost"] - v.judged.figures["weight"] / 1000.0 * 16.6).abs() < 1e-3,
        "{v:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}
