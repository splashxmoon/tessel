//! Finding a component by what a person types: "4k7 0603", "100n 50V",
//! "SOT-23 mosfet", "header 1x5", "555".
use super::{Symbol, footprint, lands::plain, own, parts, symbol, symbols, value};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// One that can be put in the design as it stands.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Found {
    pub kind: String,
    /// What it is called in the list: its number, or what it is.
    pub name: String,
    pub label: String,
    pub value: String,
    pub footprint: String,
    /// All it comes in, the usual one first.
    pub footprints: Vec<String>,
    /// For the part's own fields: maker, number, what it stands.
    pub fields: BTreeMap<String, String>,
    /// The person's own.
    pub own: bool,
    /// Its datasheet.
    pub source: String,
    /// Other words for it, only for looking.
    #[serde(skip)]
    words: &'static str,
}

/// Other words people use.
const WORDS: &[(&str, &str)] = &[
    ("resistor", "ohm"),
    ("capacitor", "ceramic cap"),
    ("capacitor_polarised", "electrolytic tantalum polarized cap"),
    ("inductor", "coil choke"),
    ("diode", "rectifier"),
    ("led", "light lamp"),
    ("npn", "bjt"),
    ("pnp", "bjt"),
    ("nmos", "fet transistor"),
    ("pmos", "fet transistor"),
    ("npn_cbe", "bjt"),
    ("pnp_cbe", "bjt"),
    ("npn_ebc", "bjt"),
    ("nmos_gds", "fet transistor"),
    ("opamp", "operational amplifier"),
    ("opamp_dual", "operational amplifier"),
    ("regulator", "ldo voltage"),
    ("regulator_gov", "ldo voltage"),
    ("regulator_adj", "adjustable voltage"),
    ("regulator_en", "ldo voltage"),
    ("crystal", "quartz xtal oscillator"),
    ("crystal_4pin", "quartz xtal oscillator"),
    ("switch", "push button tactile"),
    ("battery", "coin cell holder"),
    ("usb_c", "type connector socket plug"),
    ("barrel_jack", "dc power connector socket plug"),
    ("mounting_hole", "screw"),
];

fn generic(s: Symbol, own: bool) -> Found {
    let words = WORDS.iter().find(|w| w.0 == s.kind).map_or("", |w| w.1);
    let pins = s.kind.starts_with("connector_");
    Found {
        name: if own { s.kind.clone() } else { s.label.clone() },
        label: if own { s.label } else { String::new() },
        kind: s.kind,
        footprint: s.footprints.first().cloned().unwrap_or_default(),
        footprints: s.footprints,
        own,
        words: if pins { "pins plug socket" } else { words },
        ..Found::default()
    }
}
fn real(p: &parts::Real) -> Found {
    let kind = p.kind();
    Found {
        name: p.number.into(),
        label: p.label.into(),
        value: p.value.into(),
        footprint: p.footprint.into(),
        footprints: vec![p.footprint.into()],
        fields: p.fields(),
        source: p.source.into(),
        words: WORDS.iter().find(|w| w.0 == kind).map_or("", |w| w.1),
        kind,
        own: false,
    }
}
/// The person's own, what every kind looks like without a number, then real parts.
pub fn all() -> Vec<Found> {
    (own::all().symbols.into_iter().map(|s| generic(s, true)))
        .chain((symbols::KINDS.iter()).filter_map(|k| Some(generic(symbol(k)?, false))))
        .chain(parts::PARTS.iter().map(real))
        .collect()
}

/// Whether the word can be the value of a part of this kind. Reading alone is
/// not enough: "100n" is a number of ohms too, but nobody means that.
fn is_value(kind: &str, word: &str) -> bool {
    let unit = value::unit_of(kind);
    let Ok(v) = value::read(word, unit) else {
        return false;
    };
    let letter = word.contains(|c: char| c.is_alphabetic());
    match unit {
        "ohm" => letter && (v == 0.0 || (1e-3..=1e9).contains(&v)),
        "F" => letter && (1e-13..=1.0).contains(&v),
        "H" => letter && (1e-10..=1.0).contains(&v),
        "Hz" => letter && (3e4..=1e9).contains(&v),
        "A" => word.ends_with(['A', 'a']),
        "V" => word.ends_with(['V', 'v']),
        _ => false,
    }
}
/// What a word says a plain part has to stand: "50V", "1/4W", "1%", "X7R".
fn rating(kind: &str, word: &str) -> Option<&'static str> {
    let unit = value::unit_of(kind);
    let w = word.to_uppercase();
    if !["ohm", "F", "H"].contains(&unit) {
        return None;
    }
    if w.strip_suffix('%')
        .is_some_and(|n| n.parse::<f64>().is_ok())
    {
        return Some("tolerance");
    }
    if unit == "F" && ["X7R", "X5R", "C0G", "NP0", "Y5V", "X7S", "X6S"].contains(&w.as_str()) {
        return Some("dielectric");
    }
    match w.chars().last() {
        Some('V') if unit == "F" && value::read(word, "V").is_ok() => Some("voltage"),
        Some('W') if unit == "ohm" && value::read(word, "W").is_ok() => Some("power"),
        Some('A') if unit == "H" && value::read(word, "A").is_ok() => Some("current"),
        _ => None,
    }
}

/// How well the words fit, less is better, with what they say put in.
fn fit(mut f: Found, words: &[&str]) -> Option<(usize, Found)> {
    let mut score = 0;
    let (kind, name) = (plain(&f.kind), plain(&f.name));
    let rest = plain(&format!(
        "{} {} {}",
        f.label,
        f.value,
        f.fields.get("maker").map_or("", |m| m)
    ));
    let mut said = false;
    for &w in words {
        let one = plain(w);
        if one.is_empty() {
            continue;
        }
        let single = one
            .strip_suffix('s')
            .filter(|s| s.len() > 2)
            .unwrap_or(&one);
        if let Some(k) = f.footprints.iter().find(|n| plain(n) == one).cloned() {
            f.footprint = k;
        } else if f.source.is_empty() && !said && is_value(&f.kind, w) {
            f.value = w.into();
            said = true;
        } else if let Some(key) = rating(&f.kind, w).filter(|_| f.source.is_empty()) {
            f.fields.insert(key.into(), w.into());
        } else if name == one || kind == one || plain(&f.value) == one {
        } else if name.starts_with(single) || kind.starts_with(single) {
            score += 1;
        } else if name.contains(single) || kind.contains(single) {
            score += 2;
        } else if rest.contains(single) || f.words.split(' ').any(|k| k.starts_with(single)) {
            score += 3;
        } else {
            // "JST", "SOIC", "TO-220": the first of that family it comes in.
            let of =
                |n: &&String| one.contains(|c: char| c.is_alphabetic()) && plain(n).contains(&one);
            f.footprint = f.footprints.iter().find(of)?.clone();
            score += 4;
        }
    }
    Some((score, f))
}

/// A connector made for the footprint the whole text names: "header 1x5".
fn made(text: &str) -> Option<Found> {
    if let Some(s) = symbol(text) {
        let counted = s.kind.starts_with(char::is_alphabetic)
            && plain(text).starts_with("connector")
            || plain(text).starts_with("ic") && plain(text)[2..].parse::<u32>().is_ok();
        if counted {
            let n: String = plain(text).chars().filter(char::is_ascii_digit).collect();
            let kind = if plain(text).starts_with("ic") {
                "ic"
            } else {
                "connector"
            };
            return Some(generic(symbol(&format!("{kind}_{n}"))?, false));
        }
    }
    let f = footprint(text)?;
    let fits = ["Header", "JST", "Screw"]
        .iter()
        .any(|s| f.name.starts_with(s));
    let pins: BTreeSet<&str> = (f.pads.iter().map(|p| p.pin.as_str()))
        .filter(|p| *p != "MP")
        .collect();
    let mut one = generic(
        symbol(&format!("connector_{}", pins.len())).filter(|_| fits)?,
        false,
    );
    one.footprint = f.name;
    Some(one)
}

/// Best first. Everything there is when nothing is typed.
pub fn search(text: &str) -> Vec<Found> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return all();
    }
    let mut found: Vec<(usize, Found)> = all().into_iter().filter_map(|f| fit(f, &words)).collect();
    // A sort that keeps the order of equals: a person's own stay in front.
    found.sort_by_key(|f| f.0);
    let mut out: Vec<Found> = found.into_iter().map(|f| f.1).collect();
    if let Some(m) = made(text) {
        out.retain(|f| f.kind != m.kind);
        out.insert(0, m);
    }
    // A bare number is a resistor when nothing is called that.
    if out.is_empty()
        && let Some(n) = words
            .iter()
            .find(|w| footprint(w).is_none() && value::read(w, "ohm").is_ok())
    {
        let others: Vec<&str> = words.iter().filter(|w| *w != n).copied().collect();
        let one = symbol("resistor").and_then(|s| fit(generic(s, false), &others));
        out.extend(one.map(|(_, f)| Found {
            value: n.to_string(),
            ..f
        }));
    }
    out
}
