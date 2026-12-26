//! Lists for fitting the parts and for testing the bare board.
use super::super::check::{footprints, room};
use super::super::{Design, P, Part};
use super::art::Art;
use super::shape::bounds;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;

fn cell(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.into()
    }
}
fn row(l: &[String]) -> String {
    let mut s = l.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",");
    s.push_str("\r\n");
    s
}

/// R2 before R10.
fn order(name: &str) -> (String, u64, String) {
    let from = name
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(name.len());
    let end = name[from..]
        .find(|c: char| !c.is_ascii_digit())
        .map_or(name.len(), |i| from + i);
    (
        name[..from].into(),
        name[from..end].parse().unwrap_or(0),
        name[end..].into(),
    )
}

fn fitted(d: &Design) -> Vec<&Part> {
    let mut l: Vec<&Part> = d
        .parts
        .iter()
        .filter(|p| !p.skip && p.place.is_some())
        .collect();
    l.sort_by_key(|p| order(&p.name));
    l
}

/// Where each part goes. Angles turn left as seen from the front, on both
/// sides, as in the Gerber specification 5.6.16; places share the origin of
/// the other files.
pub fn places(d: &Design) -> String {
    let mut o = row(&[
        "Designator",
        "Mid X",
        "Mid Y",
        "Layer",
        "Rotation",
        "Comment",
        "Footprint",
    ]
    .map(String::from));
    let feet = footprints(d);
    for p in fitted(d) {
        let (Some(at), Some(f)) = (&p.place, feet.get(p.footprint.as_str())) else {
            continue;
        };
        // Parts for the surface are drawn about the middle a machine picks
        // them up by. Parts with legs from other programs are often drawn
        // about pin 1, so theirs is the middle of the room they take.
        let surface = f.pads.iter().any(|p| p.drill == 0.0 && !p.bare);
        let mid: P = if surface {
            at.at
        } else {
            bounds(&room(p, f)).map_or(at.at, |(a, b)| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0])
        };
        let n = |x: f64| format!("{:.4}", (x * 1e4).round() / 1e4 + 0.0);
        let turn = (at.turn.rem_euclid(360.0) * 100.0).round() / 100.0 % 360.0;
        o.push_str(&row(&[
            p.name.clone(),
            n(mid[0]),
            n(mid[1]),
            if at.back { "Bottom" } else { "Top" }.into(),
            turn.to_string(),
            p.value.clone(),
            p.footprint.clone(),
        ]));
    }
    o
}

/// What to buy: parts that are the same on one line.
pub fn parts(d: &Design) -> String {
    let l = fitted(d);
    let keys: BTreeSet<&String> = l.iter().flat_map(|p| p.fields.keys()).collect();
    let mut o = vec![
        "Comment".to_string(),
        "Designator".into(),
        "Footprint".into(),
        "Quantity".into(),
    ];
    o.extend(keys.iter().map(|k| k.to_string()));
    let mut o = row(&o);
    let mut same: Vec<(&Part, Vec<&str>)> = Vec::new();
    for p in l {
        let alike = |q: &Part| {
            q.value == p.value
                && q.footprint == p.footprint
                && q.kind == p.kind
                && q.fields == p.fields
        };
        match same.iter_mut().find(|s| alike(s.0)) {
            Some(s) => s.1.push(&p.name),
            None => same.push((p, vec![&p.name])),
        }
    }
    for (p, names) in same {
        let what = if p.value.is_empty() {
            &p.kind
        } else {
            &p.value
        };
        let mut l = vec![
            what.clone(),
            names.join(","),
            p.footprint.clone(),
            names.len().to_string(),
        ];
        l.extend(
            keys.iter()
                .map(|k| p.fields.get(*k).cloned().unwrap_or_default()),
        );
        o.push_str(&row(&l));
    }
    o
}

/// The nets as places to put a test probe, after IPC-D-356A. The standard
/// itself is sold, so this follows two open descriptions of its columns:
/// kondner.com/files/IPCD356_Simplified.pdf and KiCad's export_d356.cpp.
/// Lengths are in 0.0001 inch, which every reader takes.
pub fn probes(d: &Design, a: &Art) -> String {
    let mut o = String::from("C  Made by Tessel\n");
    let plain = |s: &str| -> String {
        s.chars()
            .map(|c| if c.is_ascii_graphic() { c } else { '_' })
            .collect()
    };
    writeln!(
        o,
        "P  JOB   {}",
        if d.name.is_empty() {
            "board".into()
        } else {
            plain(&d.name)
        }
    )
    .unwrap();
    o.push_str("P  CODE  00\nP  UNITS CUST 0\nP  VER   IPC-D-356A\nP  IMAGE PRIMARY\n");
    // There is room for 14 letters; longer names, and names that would come
    // out the same as another, get a short one.
    let mut short: HashMap<&str, String> = HashMap::new();
    let mut taken = BTreeSet::new();
    for n in d.nets.iter().filter(|n| !n.name.is_empty()) {
        let own = plain(&n.name);
        let name = if own.len() <= 14 && !own.starts_with("NNAME") && taken.insert(own.clone()) {
            own
        } else {
            let s = format!("NNAME{}", short.len() + 1);
            writeln!(o, "P  {s:<11}{own}").unwrap();
            s
        };
        short.insert(&n.name, name);
    }
    let unit = |x: f64| (x / 0.00254).round() as i64;
    let size = |x: f64| unit(x).clamp(0, 9999);
    let last = d.board.layers.max(1);
    let mut line = |code: &str,
                    net: &str,
                    who: (&str, &str),
                    mid: bool,
                    hole: Option<(f64, bool)>,
                    access: u8,
                    at: P,
                    s: P,
                    turn: f64,
                    mask: u8| {
        let net = short.get(net).map_or("N/C", |s| s.as_str());
        let hole = hole.map_or(" ".repeat(6), |(w, plated)| {
            format!("D{:04}{}", size(w), if plated { 'P' } else { 'U' })
        });
        let who = format!(
            "{:<6.6}{}{:<4.4}",
            who.0,
            if who.1.is_empty() { ' ' } else { '-' },
            who.1
        );
        // A round one has no second size.
        let round = (s[0] - s[1]).abs() < 1e-6;
        let deg = turn.rem_euclid(360.0).round() as i64 % 360;
        writeln!(
            o,
            "{code}{net:<14}   {who}{}{hole}A{access:02}X{:+07}Y{:+07}X{:04}Y{:04}R{deg:03} S{mask}",
            if mid { 'M' } else { ' ' },
            unit(at[0]),
            unit(at[1]),
            size(s[0]),
            if round { 0 } else { size(s[1]) },
        )
        .unwrap();
    };
    let names: BTreeMap<u32, String> = d.parts.iter().map(|p| (p.id, plain(&p.name))).collect();
    for p in &a.pads {
        let name = names.get(&p.part).map_or("", |s| s.as_str());
        let who = (name, plain(&p.pin));
        let who = (who.0, who.1.as_str());
        if p.bare {
            line(
                "367",
                "",
                who,
                false,
                Some((p.drill, false)),
                0,
                p.at,
                [p.drill; 2],
                0.0,
                0,
            );
        } else if p.drill > 0.0 {
            line(
                "317",
                &p.net,
                who,
                false,
                Some((p.drill, true)),
                0,
                p.at,
                p.size,
                p.turn,
                0,
            );
        } else {
            let access = if p.layers.0 == 0 { 1 } else { last };
            line(
                "327", &p.net, who, false, None, access, p.at, p.size, p.turn, 0,
            );
        }
    }
    // The mask covers the vias on both sides.
    for v in &d.board.vias {
        line(
            "317",
            &v.net,
            ("VIA", ""),
            true,
            Some((v.drill, true)),
            0,
            v.at,
            [v.size; 2],
            0.0,
            3,
        );
    }
    o.push_str("999\n");
    o
}
