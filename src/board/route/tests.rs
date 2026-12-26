use super::boards::*;
use super::geo::*;
use super::{judge, lay, place};
use crate::board::*;
use serde_json::json;
use std::sync::atomic::AtomicBool;

fn go() -> AtomicBool {
    AtomicBool::new(false)
}

fn both(d: &Design) -> (Design, place::Report, lay::Report) {
    let (d, p) = place::place(d, false, &go()).unwrap();
    let (d, r) = lay::route(&d, false, &go()).unwrap();
    (d, p, r)
}

/// Everything the rules ask, looked at pair by pair without the router's own
/// index or grid.
fn sound(d: &Design) {
    let pads = pads(d);
    let mut all: Vec<judge::Item> = pads.iter().map(|p| judge::pad_item(d, p)).collect();
    let still = all.len();
    all.extend((0..d.board.tracks.len()).flat_map(|i| judge::track_items(d, i)));
    all.extend((0..d.board.vias.len()).map(|i| judge::via_item(d, i)));
    let made = all.len();
    all.extend(judge::edge_items(d));
    for i in still..made {
        for j in 0..all.len() {
            assert!(
                !all[i].clash(&all[j]),
                "{}: {:?}\n{:?}",
                d.name,
                all[i],
                all[j]
            );
        }
    }
    for t in &d.board.tracks {
        let net = judge::net_of(d, &t.net);
        assert!(t.width >= need(d, net).width - 1e-9);
        for w in t.path.windows(2) {
            let v = sub(w[1], w[0]);
            let (x, y) = (v[0].abs(), v[1].abs());
            assert!(x.min(y).min((x - y).abs()) < 1e-6, "{}: {v:?}", d.name);
        }
        assert!(t.path.iter().all(|p| on_board(&d.board.outline, *p)));
    }
    let v = &d.board.vias;
    for i in 0..v.len() {
        for j in 0..i {
            assert!(far(v[i].at, v[j].at) >= v[i].drill + 0.25 - 1e-6);
        }
    }
}

fn apart(d: &Design) {
    let mut boxes = vec![];
    for p in &d.parts {
        let f = d.footprint(&p.footprint).unwrap();
        let at = p.place.as_ref().unwrap();
        let s = Shape::rect(f.court[0], f.court[2], at);
        for c in s.corners() {
            assert!(
                on_board(&d.board.outline, *c),
                "{} is off the board",
                p.name
            );
        }
        boxes.push((p, s));
    }
    for i in 0..boxes.len() {
        for j in 0..i {
            let l = boxes[i].1.to(&boxes[j].1);
            assert!(l > -1e-9, "{} on {}", boxes[i].0.name, boxes[j].0.name);
        }
    }
}

/// What the board check says.
fn finds(d: &Design) -> Vec<Finding> {
    let a = json!({"area": "check", "do": "board", "design": d});
    let v = call(&a, &go()).unwrap();
    serde_json::from_value(v["findings"].clone()).unwrap()
}

#[test]
fn small_boards_are_finished() {
    for d in [led(), blinker(), regulator()] {
        let (out, p, r) = both(&d);
        assert!(p.left.is_empty(), "{p:?}");
        apart(&out);
        sound(&out);
        assert!(r.finished, "{}: {r:?}", d.name);
        assert_eq!(r.done, r.joins);
        let f = finds(&out);
        assert!(f.is_empty(), "{}: {f:?}", d.name);
    }
}

#[test]
fn a_controller_with_sixty_parts() {
    let (d, p) = place::place(&controller(), false, &go()).unwrap();
    assert!(p.left.is_empty(), "{p:?}");
    apart(&d);
    let (o, r) = lay::route(&poured(d, "GND", 1), false, &go()).unwrap();
    sound(&o);
    assert_eq!(r.joins, 151);
    assert!(r.finished, "{r:?}");
    let f = finds(&o);
    assert!(f.is_empty(), "{f:?}");
    // And the check does see it when a track goes.
    let mut less = o.clone();
    less.board.tracks.remove(0);
    assert!(!finds(&less).is_empty());
}

#[test]
fn a_current_gets_the_width_it_needs() {
    let mut d = regulator();
    let c = Class {
        amps: Some(2.0),
        ..Default::default()
    };
    d.rules.classes.insert("power".into(), c);
    let (o, _, r) = both(&d);
    assert!(r.finished, "{r:?}");
    let t = o.board.tracks.iter().find(|t| t.net == "VIN").unwrap();
    assert!(t.width > 0.7, "{}", t.width);
    let f = finds(&o);
    assert!(f.is_empty(), "{f:?}");
}

#[test]
fn the_same_design_is_placed_the_same() {
    let a = place::place(&regulator(), false, &go()).unwrap().0;
    let b = place::place(&regulator(), false, &go()).unwrap().0;
    assert_eq!(a, b);
    let a = lay::route(&a, false, &go()).unwrap().0;
    let b = lay::route(&b, false, &go()).unwrap().0;
    assert_eq!(a, b);
}

#[test]
fn parts_go_where_they_belong() {
    let (d, r) = place::place(&regulator(), false, &go()).unwrap();
    let at = |name: &str| {
        let p = d.parts.iter().find(|p| p.name == name).unwrap();
        p.place.as_ref().unwrap().at
    };
    // A capacitor for each side of the regulator, close to it.
    assert!(far(at("C2"), at("U1")) < 9.0);
    assert!(far(at("C4"), at("U1")) < 9.0);
    let [w, h] = r.board.unwrap();
    let edge = |p: P| p[0].min(p[1]).min(w - p[0]).min(h - p[1]);
    for j in ["J1", "J2"] {
        assert!(edge(at(j)) < 3.0, "{j} at {:?} of {w} x {h}", at(j));
    }
}

#[test]
fn what_is_held_stays() {
    let mut d = edged(regulator(), "Held", 34.0, 26.0, 2);
    let held = Place {
        at: [20.0, 13.0],
        turn: 30.0,
        back: false,
        fixed: true,
    };
    d.parts[4].place = Some(held.clone());
    let (mut d, p) = place::place(&d, false, &go()).unwrap();
    assert!(p.left.is_empty() && p.board.is_none());
    assert_eq!(d.parts[4].place, Some(held));
    apart(&d);
    // A track across the middle of the back, of a net that must live with it.
    let wall = Track {
        net: "SENSE".into(),
        layer: 1,
        width: 0.5,
        path: vec![[2.0, 13.0], [32.0, 13.0]],
        fixed: true,
    };
    let hole = pads(&d).iter().any(|p| {
        p.layers.1 == 1 && p.shape.to(&Shape::line(wall.path[0], wall.path[1], 0.25)) < 0.3
    });
    assert!(!hole, "the test needs a line without pads");
    d.board.tracks.push(wall.clone());
    let (o, r) = lay::route(&d, true, &go()).unwrap();
    assert!(o.board.tracks.contains(&wall));
    sound(&o);
    assert!(r.finished, "{r:?}");
}

#[test]
fn tracks_that_are_there_are_kept_and_routing_again_changes_nothing() {
    let (d, _, r) = both(&regulator());
    assert!(r.finished);
    let (o, r) = lay::route(&d, false, &go()).unwrap();
    assert_eq!((o, r.finished), (d.clone(), true));
    // One of them gone: only that one is drawn.
    let mut less = d.clone();
    let gone = less.board.tracks.remove(0);
    let (o, r) = lay::route(&less, false, &go()).unwrap();
    assert!(r.finished, "{r:?}");
    let same = |t: &&Track| o.board.tracks.contains(t);
    assert_eq!(
        less.board.tracks.iter().filter(same).count(),
        less.board.tracks.len()
    );
    assert!(o.board.tracks.iter().any(|t| t.net == gone.net));
}

#[test]
fn a_ground_area_does_the_ground() {
    let (d, _) = place::place(&regulator(), false, &go()).unwrap();
    let (o, r) = lay::route(&poured(d, "GND", 1), false, &go()).unwrap();
    assert!(r.finished, "{r:?}");
    sound(&o);
    let long: f64 = (o.board.tracks.iter().filter(|t| t.net == "GND"))
        .flat_map(|t| t.path.windows(2).map(|w| far(w[0], w[1])))
        .sum();
    assert!(long < 25.0, "{long} mm of ground track beside the area");
}

#[test]
fn a_missing_join_is_never_called_done() {
    // Two pads on either side of a slot that cuts the board in two.
    let mut d = edged(led(), "Cut", 30.0, 12.0, 2);
    let slot = vec![[14.0, -1.0], [16.0, -1.0], [16.0, 13.0], [14.0, 13.0]];
    d.board.outline.push(slot);
    for (p, x) in d.parts.iter_mut().zip([4.0, 10.0, 22.0]) {
        p.place = Some(Place {
            at: [x, 6.0],
            ..Default::default()
        });
    }
    let (o, r) = lay::route(&d, false, &go()).unwrap();
    assert!(!r.finished);
    assert_eq!((r.joins, r.done, r.missing.len()), (3, 1, 2), "{r:?}");
    assert!(r.says.contains("not finished"), "{}", r.says);
    assert!(r.missing[0].why.contains("no way"), "{}", r.missing[0].why);
    sound(&o);
    // A part that is not on the board, one without a footprint, one track too wide.
    d.parts[1].place = None;
    let r = lay::route(&d, false, &go()).unwrap().1;
    assert!(
        r.missing
            .iter()
            .any(|m| m.why == "R1 is not on the board yet.")
    );
    d.parts[1].footprint = "nothing".into();
    let r = lay::route(&d, false, &go()).unwrap().1;
    assert!(
        r.missing
            .iter()
            .any(|m| m.why.contains("no known footprint"))
    );
    let (_, p) = place::place(&d, false, &go()).unwrap();
    assert_eq!(p.left[0].name, "R1");
}

#[test]
fn stopping_gives_what_there_is() {
    let stop = AtomicBool::new(true);
    let (d, p) = place::place(&regulator(), false, &stop).unwrap();
    assert!(p.stopped && p.says.starts_with("Stopped early."));
    let (o, r) = lay::route(&d, false, &stop).unwrap();
    assert!(r.stopped && !r.finished);
    assert_eq!(r.done + r.missing.len(), r.joins);
    sound(&o);
}

#[test]
fn a_board_too_small_says_which_parts_are_left() {
    let d = edged(regulator(), "Small", 20.0, 12.0, 2);
    let (d, p) = place::place(&d, false, &go()).unwrap();
    assert!(!p.left.is_empty());
    assert_eq!(p.placed + p.left.len(), d.parts.len());
    assert_eq!(
        d.parts.iter().filter(|x| x.place.is_none()).count(),
        p.left.len()
    );
}

#[test]
fn both_sides_are_used_as_the_person_put_them() {
    let mut d = edged(blinker(), "Two sides", 18.0, 14.0, 2);
    // The timer goes on the back.
    d.parts[1].place = Some(Place {
        at: [9.0, 7.0],
        back: true,
        ..Default::default()
    });
    let (o, _, r) = both(&d);
    assert!(o.parts[1].place.as_ref().unwrap().back);
    assert!(r.finished, "{r:?}");
    sound(&o);
}

#[test]
fn the_calls_answer_as_agreed() {
    let ask = |a: serde_json::Value| call(&a, &go()).unwrap();
    let v = ask(json!({"area": "route", "do": "place", "design": led()}));
    assert!(v["says"].is_string());
    let v = ask(json!({"area": "route", "do": "route", "design": v["design"]}));
    assert_eq!(v["report"]["finished"], true, "{}", v["report"]);
    // The names the window reads.
    let r = &v["report"];
    assert_eq!(r["joined"], r["total"], "{r}");
    assert!(r["length"].as_f64().unwrap() > 0.0 && r["vias"].is_u64() && r["missing"].is_array());
    assert_eq!(v["says"], v["report"]["says"]);
    let v = ask(json!({"area": "route", "do": "progress"}));
    assert!(v["running"].is_boolean() && v["done"].is_number() && v["says"].is_string());
    assert!(
        call(
            &json!({"area": "route", "do": "route", "design": led()}),
            &go()
        )
        .is_err()
    );
}

/// Run by hand: cargo test --release --lib route::tests::measure -- --ignored --nocapture
/// BOARD picks one by name, POUR=true or false one kind, BOARDS a folder to keep them in.
#[test]
#[ignore]
fn measure() {
    let small = edged(controller(), "Tight, 2 layers", 44.0, 34.0, 2);
    let four = edged(controller(), "Tight, 4 layers", 41.0, 32.0, 4);
    for d in [led(), blinker(), regulator(), controller(), small, four] {
        if std::env::var("BOARD").is_ok_and(|b| !d.name.contains(&b)) {
            continue;
        }
        for poured_back in [false, true] {
            if poured_back && d.board.layers < 2
                || std::env::var("POUR").is_ok_and(|p| p != poured_back.to_string())
            {
                continue;
            }
            let (mut p, a) = place::place(&d, false, &go()).unwrap();
            if poured_back {
                // The back of two layers, or the first one inside.
                let back = 1;
                p = poured(p, "GND", back);
            }
            let (o, r) = lay::route(&p, false, &go()).unwrap();
            println!(
                "{:14} pour {:5} parts {:2} board {:?} place {:.2} s, {} of {} joins in {:.2} s, {:.0} mm (least {:.0}), {} vias",
                d.name,
                poured_back,
                d.parts.len() - a.left.len(),
                p.board.outline[0][2],
                a.seconds,
                r.done,
                r.joins,
                r.seconds,
                r.length_mm,
                a.wire_mm,
                r.vias
            );
            r.missing.iter().for_each(|m| println!("  {m:?}"));
            if a.left.is_empty() {
                apart(&o);
            }
            sound(&o);
            finds(&o).iter().for_each(|f| println!("  {f:?}"));
            let name = format!("{}-{poured_back}.json", d.name.replace(' ', "-"));
            if let Ok(dir) = std::env::var("BOARDS") {
                std::fs::write(format!("{dir}/{name}"), serde_json::to_string(&o).unwrap())
                    .unwrap();
            }
        }
    }
}
