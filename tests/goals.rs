//! What a design must do: read from the script, checked, and told honestly.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tessel::goals::{self, Checks, Standing, Verdict};
use tessel::script::{LANGUAGE, Model, build_simple};

fn model(src: &str) -> Arc<Model> {
    Arc::new(build_simple(src).unwrap_or_else(|e| panic!("{e}\n{src}")))
}
fn refused(src: &str) -> String {
    build_simple(src)
        .err()
        .unwrap_or_else(|| panic!("it built: {src}"))
}
fn run(c: &Checks, m: &Arc<Model>) -> Vec<Verdict> {
    let stop = Arc::new(AtomicBool::new(false));
    *c.stop.lock().unwrap() = stop.clone();
    c.run(m, "PLA", None, &stop).unwrap();
    let l = c.list(m, "PLA");
    println!("{}", goals::told(&l, true));
    l
}
fn stands(l: &[Verdict]) -> Vec<Standing> {
    l.iter().map(|v| v.state).collect()
}

/// 100 x 10 x 10 mm in aluminium, held at one end, 100 N down at the other:
/// F L^3 / (3 E I) is 0.58 mm, and 60 MPa at the hold against 276.
fn bar(goals: &str) -> String {
    format!(
        r#"let long = 100.0;
        part("bar", box(long, 10, 10)); made_of("bar", "6061");
        let held = #{{ part: "bar", detail: "quick",
            holds: [#{{ Box: #{{ lo: [-long / 2 - 1, -6, -1], hi: [-long / 2, 6, 11] }} }}],
            loads: [#{{ Force: #{{ at: [long / 2, 0, 5], newtons: [0, 0, -100], spread_mm: 4 }} }}] }};
        {goals}"#
    )
}

#[test]
fn goals_pass_and_fail_by_the_figure_and_share_one_test() {
    let m = model(&bar(
        r#"goal("bend < 1 mm", held); goal("Holds 10 kg", "safety >= 2", held);
        goal("bend < 0.2 mm", held); goal("weight < 30 g"); goal("weight < 20 g", #{ part: "bar" });
        goal("size <= 100 x 10 x 10 mm"); goal("size <= 10 x 100 x 10 mm"); goal("width < 100 mm");"#,
    ));
    let c = Checks::default();
    // What costs nothing is there at once.
    use Standing::*;
    assert_eq!(
        stands(&c.list(&m, "PLA")),
        [
            Unchecked, Unchecked, Unchecked, Pass, Fail, Pass, Fail, Fail
        ]
    );
    let l = run(&c, &m);
    assert_eq!(stands(&l), [Pass, Pass, Fail, Pass, Fail, Pass, Fail, Fail]);
    assert!(!l[0].close && !l[1].close, "{l:?}");
    assert_eq!(l[0].title, "Bends under 1 mm, bar");
    assert!(
        l[0].figure.starts_with("0.5") && l[0].figure.ends_with(" mm"),
        "{l:?}"
    );
    assert!(l[0].why.contains("%) to spare."), "{}", l[0].why);
    assert_eq!(
        (l[1].title.as_str(), l[1].limit.as_str()),
        ("Holds 10 kg", "Safety factor 2 or more")
    );
    assert!(l[2].why.contains("too much"), "{}", l[2].why);
    // 10 cm3 at 2.7 g/cm3.
    assert_eq!(
        (l[3].figure.as_str(), l[3].why.as_str()),
        ("27 g", "3 g (10%) to spare.")
    );
    assert!(l[5].why.starts_with("Right at its limit."), "{}", l[5].why);
    assert!(l[6].notes[0].contains("if it were turned"));
    assert!(l[7].why.contains("not enough"));
    // Three goals, one test: it went up once for the test and once for the end.
    assert_eq!(c.poll()["rev"], 2);
}

#[test]
fn a_margin_the_check_cannot_see_is_said_to_be_too_close() {
    let c = Checks::default();
    let found = run(&c, &model(&bar(r#"goal("bend < 1 mm", held);"#)))[0]
        .figure
        .clone();
    let mm: f64 = found.trim_end_matches(" mm").parse().unwrap();
    // The limit may move without another run.
    let m = model(&bar(&format!(
        "goal(\"bend < {} mm\", held); goal(\"bend < {} mm\", held);",
        mm * 1.01,
        mm * 0.99
    )));
    let l = c.list(&m, "PLA");
    assert_eq!(stands(&l), [Standing::Pass, Standing::Fail], "{l:?}");
    assert!(
        l.iter()
            .all(|v| v.close && v.why.contains("too close to be sure")),
        "{l:?}"
    );
    let said = goals::told(&l, false);
    assert!(
        said.starts_with("0 of 2 goals met, 1 too close to be sure, 1 not met."),
        "{said}"
    );
    assert!(said.contains("PASS, BUT TOO CLOSE TO BE SURE"), "{said}");
    assert!(goals::closing(&[], &l).unwrap().contains("TOO CLOSE"));
}

#[test]
fn what_nobody_can_tell_is_unknown_and_never_a_pass() {
    // It would move by more than a tenth of its size, which is withheld. A
    // hold beside the part is an error of the solver.
    let m = model(
        r#"part("strip", box(100, 10, 2));
        let push = [#{ Force: #{ at: [50, 0, 2], newtons: [0, 0, -40], spread_mm: 4 } }];
        let soft = #{ detail: "quick", holds: [#{ Box: #{ lo: [-51, -6, -1], hi: [-50, 6, 3] } }], loads: push };
        goal("bend < 1000 mm", soft); goal("safety >= 0.001", soft);
        goal("bend < 5 mm", #{ detail: "quick", holds: [#{ Box: #{ lo: [70, 0, 0], hi: [80, 1, 1] } }], loads: push });"#,
    );
    let l = run(&Checks::default(), &m);
    assert_eq!(stands(&l), [Standing::Unknown; 3], "{l:?}");
    assert!(
        l[0].figure.is_empty() && l[0].why.contains("a tenth of its own size"),
        "{l:?}"
    );
    assert!(l[2].why.contains("touches no part"), "{l:?}");
}

#[test]
fn a_changed_model_makes_the_slow_goals_stale_and_measures_the_others_again() {
    let goals = r#"goal("bend < 1 mm", held); goal("weight < 30 g");"#;
    let c = Checks::default();
    let m = model(&bar(goals));
    assert_eq!(stands(&run(&c, &m)), [Standing::Pass; 2]);
    // Built again from the same words it is the same model.
    assert_eq!(
        stands(&c.list(&model(&bar(goals)), "PLA")),
        [Standing::Pass; 2]
    );
    // Its hold and load move with it, so the test itself is another too.
    let longer = model(&bar(goals).replace("long = 100.0", "long = 120.0"));
    let l = c.list(&longer, "PLA");
    assert_eq!(stands(&l), [Standing::Stale, Standing::Fail], "{l:?}");
    assert!(
        l[0].why
            .contains("changed after this was checked. It was 0.5"),
        "{}",
        l[0].why
    );
    // The same words and another material.
    let steel = model(&bar(goals).replace("6061", "1018"));
    assert_eq!(c.list(&steel, "PLA")[0].state, Standing::Stale);
    assert_eq!(c.list(&m, "PLA")[0].state, Standing::Pass);
}

#[test]
fn heat_ringing_and_folding_are_read_from_their_own_tests() {
    // The bar rings at 1.875^2 / (2 pi L^2) sqrt(E h^2 / (12 rho)): 817 Hz.
    // 5 W into 44 cm2 at 8 W/m2K ends 142 degrees above the room.
    let m = model(&bar(
        r#"let ends = #{ part: "bar", detail: "normal", holds: held.holds };
        goal("ringing > 120 Hz", ends); goal("ringing > 1 kHz", ends);
        let warm = #{ part: "bar", watts: 5, detail: "quick", surfaces: [#{ Film: #{ on: "All", w_m2k: 8, celsius: 25 } }] };
        goal("hottest < 60 C", warm); goal("hottest < 200 °C", warm);
        let post = #{ part: "bar", detail: "quick", holds: held.holds,
            loads: [#{ Force: #{ at: [50, 0, 5], newtons: [-100, 0, 0], spread_mm: 4 } }] };
        goal("folding >= 3", post);
        goal("safety >= 1", #{ part: "bar", heat: true, detail: "quick", holds: held.holds, loads: held.loads });"#,
    ));
    use Standing::*;
    let l = run(&Checks::default(), &m);
    assert_eq!(stands(&l)[..5], [Pass, Fail, Fail, Pass, Pass], "{l:?}");
    let hz: f64 = l[0].figure.trim_end_matches(" Hz").parse().unwrap();
    assert!((hz / 817.0 - 1.0).abs() < 0.05, "{hz}");
    assert!(
        l[1].figure.starts_with("0.8") && l[1].figure.ends_with("kHz"),
        "{l:?}"
    );
    // The film figure is a guess, and that shows.
    assert!(l[3].close && l[3].why.contains("too close"), "{l:?}");
    assert!(l[2].why.contains("too much"), "{l:?}");
    assert!(matches!(l[5].state, Pass | Unknown), "{l:?}");
}

const ARM: &str = r#"part("arm", box(40, 6, 5).move(20, 0, 0)); part("stop", box(6, 6, 5).move(0, 30, 0));
    hinge("pin", "ground", "arm", [0, 0, 0], [0, 0, 1]); fix("stop");"#;

#[test]
fn a_collision_fails_and_a_run_in_which_nothing_moved_is_no_pass() {
    let go = |more: &str| {
        let m = model(&format!("{ARM} {more} goal(\"no collisions\");"));
        run(&Checks::default(), &m).remove(0)
    };
    let hit = go(r#"motor_speed("pin", 60); motion_time(0.5);"#);
    assert_eq!(hit.state, Standing::Fail);
    assert!(
        hit.why.contains("arm runs") && hit.why.contains("stop"),
        "{hit:?}"
    );
    let clear = go(r#"motor_speed("pin", -60); motion_time(0.3);"#);
    assert_eq!(
        (clear.state, clear.close),
        (Standing::Pass, false),
        "{clear:?}"
    );
    let still = go("motion_time(0.1);");
    assert_eq!(still.state, Standing::Unknown, "{still:?}");
    assert!(still.why.starts_with("No joint moved"), "{still:?}");
}

#[test]
fn a_goal_that_makes_no_sense_stops_the_build_and_says_why() {
    let on = |g: &str| refused(&bar(g));
    for (goal, says) in [
        (
            r#"goal("bend < 1 kg", held);"#,
            "\"kg\" is not a unit of it. bend takes mm, cm, m",
        ),
        (r#"goal("bend < 1", held);"#, "unit is missing"),
        (r#"goal("safety >= 2 mm", held);"#, "has no unit"),
        (r#"goal("safety < 2", held);"#, "wrong way round"),
        (r#"goal("bend 1 mm", held);"#, "no < or >"),
        (r#"goal("wobble < 1 mm", held);"#, "It knows size, width"),
        (r#"goal("bend < one mm", held);"#, "bend takes mm"),
        (r#"goal("size < 10 mm");"#, "three numbers"),
        (r#"goal("weight < 0 g");"#, "above zero"),
        (r#"goal("bend < 1 mm");"#, "where the part is held"),
        (
            r#"goal("bend < 1 mm", #{ holds: ["Floor"] });"#,
            "nothing pushes",
        ),
        (
            r#"goal("bend < 1 mm", #{ holds: ["Floor"], load: [] });"#,
            "unknown field `load`",
        ),
        (
            r#"goal("bend < 1 mm", #{ part: "leg", holds: held.holds, loads: held.loads });"#,
            "The parts are: bar.",
        ),
        (
            r#"goal("weight < 1 g", #{ part: "leg" });"#,
            "no part is called that",
        ),
        (r#"goal("weight < 1 g", held);"#, "its only setting is part"),
        (
            r#"goal("hottest < 60 C", #{ part: "bar" });"#,
            "what warms the part",
        ),
        (
            r#"goal("safety >= 2", #{ part: "bar", heat: true, holds: held.holds });"#,
            "needs a goal about \"hottest\"",
        ),
        (
            r#"goal("safety >= 2", #{ material: "cheese", holds: held.holds, loads: held.loads });"#,
            "\"cheese\"",
        ),
        (
            r#"goal("safety >= 2", #{ wind: true, holds: held.holds });"#,
            "wind",
        ),
        (r#"goal("no collisions");"#, "joined to move"),
        (
            r#"part("bar", box(1, 1, 1)); goal("weight < 1 g", #{ part: "bar" });"#,
            "2 parts are called that",
        ),
    ] {
        let e = on(goal);
        assert!(e.contains(says), "{goal}\n  said {e}\n  not {says}");
    }
    // A part that is given another name takes its goals along.
    let m = model(&bar(
        r#"goal("weight < 30 g", #{ part: "bar" }); rename_part("bar", 1, "beam");"#,
    ));
    assert_eq!(m.goals[0].part(), "beam");
}

#[test]
fn a_goal_that_was_eased_changed_or_dropped_is_named() {
    let of = |g: &str| goals::of(&bar(g)).unwrap();
    let was = of(
        r#"goal("Stiff", "bend < 1 mm", held); goal("weight < 30 g"); goal("safety >= 2", held);"#,
    );
    assert!(goals::changed(&was, &was).is_empty());
    // Stricter, in another order, and one more: nothing to say.
    let more = of(
        r#"goal("safety >= 3", held); goal("weight < 25 g"); goal("Stiff", "bend < 1 mm", held); goal("height < 20 mm");"#,
    );
    assert!(goals::changed(&was, &more).is_empty());
    let less = of(r#"let light = held; light.loads = [#{ Weight: #{ g: 1 } }];
        goal("Stiff", "bend < 2 mm", held); goal("safety >= 2", light);"#);
    let said = goals::changed(&was, &less).join("\n");
    assert!(
        said.contains(
            "\"Stiff\" was made weaker: from \"Bends under 1 mm\" to \"Bends under 2 mm\"."
        ),
        "{said}"
    );
    assert!(
        said.contains("\"Weighs under 30 g\" was taken out."),
        "{said}"
    );
    assert!(said.contains("its loads changed"), "{said}");
    assert!(
        goals::closing(&goals::changed(&was, &less), &[])
            .unwrap()
            .starts_with("Goals you had were changed")
    );
    assert!(goals::of("goal(\"weight < 1 g\"); this is no script").is_none());
}

#[test]
fn a_check_can_be_stopped_and_leaves_no_answer() {
    let m = model(&bar(r#"goal("bend < 1 mm", held);"#));
    let c = Checks::default();
    let stop = Arc::new(AtomicBool::new(false));
    *c.stop.lock().unwrap() = stop.clone();
    stop.store(true, Ordering::Relaxed);
    assert_eq!(c.run(&m, "PLA", None, &stop).unwrap_err(), "Stopped.");
    let p = c.poll();
    assert!(p["running"] == false && p["error"].is_null(), "{p}");
    assert_eq!(c.list(&m, "PLA")[0].state, Standing::Unchecked);
}

#[test]
fn the_example_in_the_guide_builds_and_meets_its_goals() {
    let from = LANGUAGE.find("GOALS EXAMPLE").unwrap();
    let text = &LANGUAGE[from..];
    let src = &text[text.find('\n').unwrap()..text.find("\nLANGUAGE").unwrap()];
    let m = model(src);
    assert_eq!(m.goals.len(), 4);
    let l = run(&Checks::default(), &m);
    assert!(
        l.iter().all(|v| v.state == Standing::Pass && !v.close),
        "{l:?}"
    );
}

#[test]
fn walls_and_prices_are_measured_at_once() {
    // A tube with a wall of 2 mm, and a block of 10 cm3.
    let m = model(
        r#"part("tube", cylinder(10, 40) - cylinder(8, 60).move(0, 0, -10));
        part("block", box(20, 20, 25).move(50, 0, 0)); made_of("block", "PETG"); made_of("tube", "PLA");
        goal("wall >= 1.5 mm"); goal("wall >= 3 mm"); goal("wall >= 3 mm", #{ part: "block" });
        goal("cost < $1", #{ part: "block" }); goal("cost < 0.25 USD", #{ part: "block" }); goal("cost < 0.1 $", #{ part: "block" });"#,
    );
    let l = Checks::default().list(&m, "PLA");
    println!("{}", goals::told(&l, true));
    use Standing::*;
    assert_eq!(stands(&l), [Pass, Fail, Pass, Pass, Pass, Fail]);
    assert!(
        l[0].figure.starts_with('2') || l[0].figure.starts_with("1.9"),
        "{l:?}"
    );
    assert!(l[1].why.contains("in tube"), "{l:?}");
    // 12.7 g at 12 to 26 dollars a kilogram, so 22 cents is not sure to be
    // under 25.
    assert_eq!(
        (l[3].limit.as_str(), l[3].close),
        ("Material costs under $1", false)
    );
    assert!(l[3].figure.starts_with("$0.22") && l[4].close, "{l:?}");
    assert!(l[3].notes.iter().any(|n| n.contains("Only the material")));
}

#[test]
fn a_ringing_margin_looks_at_every_speed_it_found() {
    // The bar rings first at 0.1615 h / L^2 sqrt(E / rho) = 816 Hz.
    let m = model(&bar(
        r#"let near = held; near.avoid = 800; let far = held; far.avoid = [50, 100];
        let past = held; past.avoid = 900000;
        goal("ringing margin >= 20 %", near); goal("ringing margin >= 20 %", far); goal("ringing margin >= 20 %", past);"#,
    ));
    let l = run(&Checks::default(), &m);
    use Standing::*;
    assert_eq!(stands(&l), [Fail, Pass, Unknown], "{l:?}");
    assert_eq!(
        l[1].title,
        "Rings away from 50 and 100 Hz by at least 20 %, bar"
    );
    assert!(l[1].why.contains("nearest to 100 Hz"), "{l:?}");
    assert!(l[2].why.contains("not known"), "{l:?}");
}

#[test]
fn the_wind_tunnel_answers_a_goal_and_says_how_far_to_trust_it() {
    let m = model(
        r#"let wind = #{ speed: 0.1, cells: 16 };
        goal("drag < 0.001 N", wind); goal("drag < 0.000001 N", wind); goal("lift < 5 N", wind); sphere(20)"#,
    );
    let c = Checks::default();
    let l = run(&c, &m);
    use Standing::*;
    // One run for all three. Its lift was only held against wings.
    assert_eq!(c.poll()["rev"], 2);
    assert_eq!(l[1].state, Fail, "{l:?}");
    assert!(l[0].state == Pass && !l[0].close, "{l:?}");
    assert!(l[2].state != Pass || l[2].close, "{l:?}");
    assert!(
        l[0].notes
            .iter()
            .any(|n| n.contains("How far to trust this"))
    );
    for (goal, why) in [
        (r#"goal("drag < 1 N");"#, "speed"),
        (r#"goal("drag < 1 N", #{ speed: 0 });"#, "above nought"),
        (
            r#"goal("drag < 1 N", #{ speed: 5, direction: "x" });"#,
            "one of +x",
        ),
        (
            r#"goal("ringing margin >= 20 %", #{ holds: ["Floor"] });"#,
            "avoid",
        ),
        (r#"goal("cost > $5");"#, "wrong way round"),
    ] {
        let e = refused(&format!("{goal} box(5, 5, 5)"));
        assert!(e.contains(why), "{e}");
    }
}
