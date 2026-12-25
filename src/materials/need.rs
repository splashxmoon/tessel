//! Choosing by need: "light, holds 80 C, printable".
use super::{Card, cards};
use serde::Serialize;

/// What was understood of the words, and which materials answer it.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Found {
    /// The needs as they were taken, in words.
    pub taken: Vec<String>,
    /// Words that say nothing the library has a figure for.
    pub lost: Vec<String>,
    /// Those that answer every need, best first, each with why.
    pub fits: Vec<Pick>,
    /// Those that might: the library has no figure for one of the needs.
    pub unsure: Vec<Pick>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Pick {
    pub name: String,
    pub why: Vec<String>,
}

enum Need {
    /// A figure at least, or at most, so much.
    Least(&'static str, f64, &'static str),
    Most(&'static str, f64, &'static str),
    /// As low, or as high, as can be.
    Low(&'static str, &'static str),
    High(&'static str, &'static str),
    Kind(&'static str),
    Printable,
    NotMetal,
}

/// The numbers in a phrase, each with what follows it.
fn numbers(s: &str) -> Vec<(f64, String)> {
    let b: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        // The 6 in "pa6" is part of a name.
        if !b[i].is_ascii_digit() || (i > 0 && b[i - 1].is_alphabetic()) {
            i += 1;
            continue;
        }
        let from = i;
        while i < b.len() && (b[i].is_ascii_digit() || b[i] == '.') {
            i += 1;
        }
        let below = from > 0 && b[from - 1] == '-';
        let n: f64 = b[from..i]
            .iter()
            .collect::<String>()
            .trim_end_matches('.')
            .parse()
            .unwrap_or(0.0);
        let rest: String = b[i..].iter().collect();
        let unit = rest
            .trim_start()
            .split(|c: char| c.is_whitespace())
            .next()
            .unwrap_or("")
            .to_string();
        out.push((if below { -n } else { n }, unit));
    }
    out
}

fn read(phrase: &str) -> Vec<Need> {
    let words: Vec<&str> = phrase
        .split(|c: char| !(c.is_alphanumeric() || c == '-'))
        .filter(|w| !w.is_empty())
        .collect();
    let has = |all: &[&str]| all.iter().any(|w| words.contains(w));
    let mut out = Vec::new();
    let most = has(&[
        "under", "below", "most", "max", "maximum", "less", "than", "up",
    ]) && !has(&["more", "over", "above"]);
    for (n, unit) in numbers(phrase) {
        let need = match unit.trim_matches(['.', ',', ')']) {
            "c" | "°c" | "°" | "degrees" | "celsius" | "deg" => Need::Least("most_c", n, "°C"),
            "f" | "°f" | "fahrenheit" => Need::Least("most_c", ((n - 32.0) / 1.8).round(), "°C"),
            "mpa" => Need::Least("yield_mpa", n, "MPa"),
            "ksi" => Need::Least("yield_mpa", (n * 6.894_757).round(), "MPa"),
            "gpa" => Need::Least("e_gpa", n, "GPa"),
            "g/cm3" | "g/cm³" => Need::Most("density", n, "g/cm³"),
            "w/mk" | "w/(m" | "w/m" | "w/m-k" => Need::Least("conductivity", n, "W/(m K)"),
            "$/kg" | "usd/kg" | "usd" | "dollars" | "$" => Need::Most("price", n, "USD/kg"),
            _ if phrase.contains('$') => Need::Most("price", n, "USD/kg"),
            _ => continue,
        };
        out.push(match need {
            // "under 50 MPa" is an odd wish, but it is one.
            Need::Least(k, n, u) if most && k != "most_c" => Need::Most(k, n, u),
            n => n,
        });
    }
    if !out.is_empty() {
        return out;
    }
    if has(&["light", "lightweight", "lightest"]) {
        out.push(Need::Low("density", "light"));
    }
    if has(&["heavy", "dense"]) {
        out.push(Need::High("density", "heavy"));
    }
    if has(&["strong", "strength", "strongest", "tough"]) {
        out.push(Need::High("yield_mpa", "strong"));
    }
    if has(&["stiff", "rigid", "stiffest", "stiffness"]) {
        out.push(Need::High("e_gpa", "stiff"));
    }
    if has(&["flexible", "bendy", "soft", "rubber", "rubbery"]) {
        out.push(Need::Low("e_gpa", "flexible"));
    }
    if has(&["cheap", "cheapest", "inexpensive", "budget"]) {
        out.push(Need::Low("price", "cheap"));
    }
    if has(&["insulates", "insulating", "insulator", "insulation"]) {
        out.push(Need::Low("conductivity", "keeps heat in"));
    } else if has(&["conducts", "conductive", "conductor", "heatsink"]) {
        out.push(Need::High("conductivity", "conducts heat"));
    } else if has(&["hot", "heat", "heatproof", "heat-resistant"]) {
        out.push(Need::High("most_c", "takes heat"));
    }
    if has(&[
        "print",
        "printable",
        "printed",
        "printer",
        "filament",
        "fdm",
        "3d",
    ]) {
        out.push(Need::Printable);
    }
    if words.contains(&"non-metal") || (words.contains(&"not") && has(&["metal"])) {
        out.push(Need::NotMetal);
    } else if has(&["metal", "metals", "metallic"]) {
        out.push(Need::Kind("metal"));
    }
    if has(&["plastic", "plastics"]) {
        out.push(Need::Kind("plastic"));
    }
    if has(&["wood", "wooden", "timber"]) {
        out.push(Need::Kind("wood"));
    }
    if has(&["composite", "laminate", "fibre", "fiber", "carbon"]) {
        out.push(Need::Kind("composite"));
    }
    out
}

fn say(n: &Need) -> String {
    let few = |v: f64| crate::goals::trimmed(crate::simulate::few(v));
    match n {
        Need::Least("most_c", v, u) => format!("holds {} {u}", few(*v)),
        Need::Least("yield_mpa", v, u) => format!("strength of {} {u} or more", few(*v)),
        Need::Least("e_gpa", v, u) => format!("stiffness of {} {u} or more", few(*v)),
        Need::Least(k, v, u) => format!("{} of {} {u} or more", name(k), few(*v)),
        Need::Most(k, v, u) => format!("{} of {} {u} or less", name(k), few(*v)),
        Need::Low(_, w) | Need::High(_, w) => format!("{w}, best first"),
        Need::Kind(k) => format!("a {k}"),
        Need::Printable => "printable".into(),
        Need::NotMetal => "not a metal".into(),
    }
}
fn name(key: &str) -> String {
    let k = super::KEYS.iter().find(|k| k.key == key);
    k.map_or(key.into(), |k| k.label.to_lowercase())
}

/// Whether one need is met: yes, no, or no figure to tell by.
fn meets(c: &Card, n: &Need) -> Option<bool> {
    match n {
        Need::Least(k, v, _) => c.get(k).map(|x| x >= *v),
        Need::Most(k, v, _) => c.get(k).map(|x| x <= *v),
        Need::Low(k, _) | Need::High(k, _) => c.get(k).map(|_| true),
        // A filament is a plastic too.
        Need::Kind("plastic") => Some(c.kind == "plastic" || c.kind == "filament"),
        Need::Kind(k) => Some(c.kind == *k),
        Need::Printable => Some(c.printable),
        Need::NotMetal => Some(c.kind != "metal"),
    }
}

fn why(c: &Card, n: &Need) -> Option<String> {
    let key = match n {
        Need::Least(k, ..) | Need::Most(k, ..) | Need::Low(k, _) | Need::High(k, _) => *k,
        _ => return None,
    };
    let k = super::KEYS.iter().find(|x| x.key == key)?;
    Some(match c.get(key) {
        Some(v) => {
            let v = crate::goals::trimmed(crate::simulate::few(v));
            format!("{} {v} {}", k.label, k.unit)
        }
        None => format!("{}: no figure", k.label),
    })
}

/// The materials that answer what is asked for in plain words. With nothing
/// asked, or nothing understood, there is nothing to answer.
pub fn find(words: &str) -> Found {
    let mut out = Found::default();
    let mut needs = Vec::new();
    // A comma inside a number stays one: "1,000 MPa".
    let text = words
        .to_lowercase()
        .replace(" and ", ", ")
        .replace(" but ", ", ");
    let mut phrases: Vec<String> = Vec::new();
    for p in text.split([',', ';', '\n']) {
        match phrases.last_mut() {
            Some(l)
                if l.ends_with(|c: char| c.is_ascii_digit())
                    && p.len() >= 3
                    && p.chars().take(3).all(|c| c.is_ascii_digit()) =>
            {
                l.push_str(p)
            }
            _ => phrases.push(p.into()),
        }
    }
    for p in phrases.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
        let got = read(p);
        if got.is_empty() {
            out.lost.push(p.into());
        }
        needs.extend(got);
    }
    out.taken = needs.iter().map(say).collect();
    if needs.is_empty() {
        return out;
    }
    let all = cards();
    // Each wish puts them in order; the places are added up.
    let place = |c: &Card| -> f64 {
        needs
            .iter()
            .filter_map(|n| match n {
                Need::Low(k, _) => Some((*k, true)),
                Need::High(k, _) => Some((*k, false)),
                _ => None,
            })
            .map(|(k, low)| {
                let Some(v) = c.get(k) else { return 1e6 };
                let better = |x: f64| if low { x < v } else { x > v };
                all.iter()
                    .filter_map(|o| o.get(k))
                    .filter(|x| better(*x))
                    .count() as f64
            })
            .sum()
    };
    let mut fits = Vec::new();
    let mut unsure = Vec::new();
    for c in &all {
        let each: Vec<Option<bool>> = needs.iter().map(|n| meets(c, n)).collect();
        if each.contains(&Some(false)) {
            continue;
        }
        let pick = Pick {
            name: c.name.clone(),
            why: needs.iter().filter_map(|n| why(c, n)).collect(),
        };
        // Lighter breaks a tie, then the name.
        let rank = (place(c), c.get("density").unwrap_or(99.0));
        if each.contains(&None) {
            &mut unsure
        } else {
            &mut fits
        }
        .push((rank, pick));
    }
    let sort = |mut v: Vec<((f64, f64), Pick)>| {
        v.sort_by(|a, b| {
            (a.0.0.total_cmp(&b.0.0))
                .then(a.0.1.total_cmp(&b.0.1))
                .then(a.1.name.cmp(&b.1.name))
        });
        v.into_iter().map(|p| p.1).collect::<Vec<_>>()
    };
    out.fits = sort(fits);
    out.unsure = sort(unsure);
    out
}
