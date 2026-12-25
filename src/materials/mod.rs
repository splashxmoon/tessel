//! The materials library: every material the tests, the shop check and the
//! printer know, each figure with where it is from and how far it spreads,
//! and the person's own beside them.
//!
//! The figures the tests use are in `engineering`. Here is what a person
//! needs to trust and choose one: the spread, the source, a rough price and
//! how warm it may get. A figure without a source is not in the library, and
//! one whose spread was not found says so.
//!
//! A person's own materials are a list in `materials.json` beside the other
//! things the app keeps. The built-in ones cannot be changed, only copied, so
//! that a report naming "PLA" means the same on every computer.
use crate::engineering::{self, Fatigue, Heat, MATERIALS, Material};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{RwLock, RwLockReadGuard};

mod need;
mod sheets;
pub use need::{Found, find};

/// What a material can have a figure for.
#[derive(Clone, Copy, Serialize)]
pub struct Key {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    /// The least and most that makes sense, to catch a slip.
    pub min: f64,
    pub max: f64,
    /// Without it nothing can be reckoned.
    pub needed: bool,
}
const fn k(
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    min: f64,
    max: f64,
    needed: bool,
) -> Key {
    Key {
        key,
        label,
        unit,
        min,
        max,
        needed,
    }
}
pub const KEYS: [Key; 13] = [
    k("density", "Density", "g/cm³", 0.01, 25.0, true),
    k("e_gpa", "Stiffness", "GPa", 1e-4, 1300.0, true),
    k(
        "yield_mpa",
        "Strength before it gives",
        "MPa",
        0.01,
        10_000.0,
        true,
    ),
    k(
        "ultimate_mpa",
        "Strength before it tears",
        "MPa",
        0.01,
        10_000.0,
        false,
    ),
    k(
        "across",
        "Strength across the layers",
        "%",
        1.0,
        100.0,
        false,
    ),
    k("poisson", "Poisson's ratio", "", 0.0, 0.5, false),
    k(
        "fatigue_mpa",
        "Fatigue strength",
        "MPa",
        0.01,
        10_000.0,
        false,
    ),
    k(
        "fatigue_cycles",
        "Cycles at that strength",
        "",
        1000.0,
        1e10,
        false,
    ),
    k("most_c", "Holds up to", "°C", -200.0, 3000.0, false),
    k(
        "conductivity",
        "Conducts heat",
        "W/(m K)",
        0.001,
        3000.0,
        false,
    ),
    k(
        "capacity",
        "Heat capacity",
        "J/(kg K)",
        50.0,
        10_000.0,
        false,
    ),
    k(
        "expansion",
        "Grows with heat",
        "millionths/°C",
        0.01,
        1000.0,
        false,
    ),
    k("price", "Price", "USD/kg", 0.001, 1e6, false),
];
pub const KINDS: [&str; 5] = ["metal", "plastic", "filament", "wood", "composite"];

/// One figure: typical, how far it spreads, and who says so.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Figure {
    pub value: f64,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub source: String,
}

/// A material as a person sees it, and as their own are kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    pub name: String,
    pub kind: String,
    /// How it is made into parts.
    pub made: String,
    /// Comes as filament for a printer.
    pub printable: bool,
    pub own: bool,
    /// The one it was copied from.
    pub base: String,
    pub note: String,
    /// Why the strength tests cannot take it, if they cannot.
    pub unfit: Option<String>,
    /// The hottest its loss of strength is known for, where it is known.
    pub hot_c: Option<f64>,
    pub figures: BTreeMap<String, Figure>,
}
impl Card {
    pub fn get(&self, key: &str) -> Option<f64> {
        self.figures.get(key).map(|f| f.value)
    }
}

/// Where the figures on hot strength are from: see `engineering.rs`.
fn half_source(name: &str) -> String {
    let from = match name {
        n if n.starts_with("6061") => "EN 1999-1-2",
        n if n.starts_with("7075") => "NASA CR-123772",
        n if n.contains("stainless") => "EN 1993-1-2 Annex C",
        n if n.starts_with("1018") => "EN 1993-1-2 Annex E",
        n if n.starts_with("Ti-6Al") => "TIMET's data sheet",
        n if n.starts_with("Inconel") => "Special Metals SMC-045",
        _ => "the table the tests use",
    };
    format!("{from}: it keeps half its strength up to here. For short heating only")
}
const OWN_SOURCE: &str = "Your own figure, no source given";

// ---------------------------------------------------------------- their own

/// One of the person's own: the card, and the same for the tests. Kept for
/// good once made, since a test may still be using it when it is changed.
struct Own {
    card: Card,
    stuff: &'static Material,
}
static OWN: RwLock<Vec<Own>> = RwLock::new(Vec::new());
/// The name, in lower case, of each one that was changed or taken away.
static CHANGED: RwLock<Vec<String>> = RwLock::new(Vec::new());

fn read() -> RwLockReadGuard<'static, Vec<Own>> {
    OWN.read().unwrap_or_else(|e| e.into_inner())
}
/// One of the person's own by its name in lower case.
pub(crate) fn own(name: &str) -> Option<&'static Material> {
    read()
        .iter()
        .find(|o| o.stuff.name.to_lowercase() == name)
        .map(|o| o.stuff)
}
pub(crate) fn all_own() -> Vec<&'static Material> {
    read().iter().map(|o| o.stuff).collect()
}
/// How often one that was there has been changed or taken away.
pub fn changes() -> usize {
    CHANGED.read().unwrap_or_else(|e| e.into_inner()).len()
}
fn changed(name: &str) {
    let mut all = CHANGED.write().unwrap_or_else(|e| e.into_inner());
    all.push(name.to_lowercase());
}
/// Whether what was worked out at one count of `changes` still stands at
/// another: none of the materials named anywhere in `said` changed between.
pub(crate) fn stands(a: usize, b: usize, said: &Value) -> bool {
    if a == b {
        return true;
    }
    let said = said.to_string().to_lowercase();
    let all = CHANGED.read().unwrap_or_else(|e| e.into_inner());
    !all[a.min(b)..a.max(b)].iter().any(|n| {
        let n = json!(n).to_string();
        said.contains(n.trim_matches('"'))
    })
}

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

/// Hold a card against what makes sense, and make of it what the tests use.
fn settle(mut c: Card) -> Result<(Card, Material), String> {
    c.name = c.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if c.name.is_empty() {
        return Err("Give it a name.".into());
    }
    if c.name.chars().count() > 60 || c.name.contains(['"', '\\']) {
        return Err("A name has up to 60 letters, and no quotes or backslashes.".into());
    }
    let low = c.name.to_lowercase();
    if MATERIALS
        .iter()
        .any(|m| m.name.to_lowercase() == low || m.also.contains(&low.as_str()))
    {
        return Err(format!(
            "\"{}\" is already in the library. Give yours a name of its own.",
            c.name
        ));
    }
    if !KINDS.contains(&c.kind.as_str()) {
        return Err(format!("The kind is one of {}.", KINDS.join(", ")));
    }
    if let Some(k) = c
        .figures
        .keys()
        .find(|k| !KEYS.iter().any(|x| x.key == **k))
    {
        return Err(format!("There is no figure called \"{k}\"."));
    }
    let base = builtin(&c.base);
    let was = base.map(card);
    for k in &KEYS {
        let Some(f) = c.figures.get_mut(k.key) else {
            if k.needed {
                return Err(format!("{} is needed. No test can do without it.", k.label));
            }
            continue;
        };
        let inside = |v: f64| v.is_finite() && v >= k.min && v <= k.max;
        if !inside(f.value) {
            return Err(format!(
                "{} goes from {} to {}, not {}.",
                k.label,
                crate::script::short(k.min),
                crate::script::short(k.max),
                crate::script::short(f.value)
            ));
        }
        // A changed figure is no longer what the book says.
        let copied = was.as_ref().and_then(|w| w.figures.get(k.key));
        let still = copied.is_some_and(|w| w.source == f.source && w.value != f.value);
        if still && copied.is_some_and(|w| (w.low, w.high) == (f.low, f.high)) {
            (f.low, f.high) = (None, None);
        }
        if f.low.is_some_and(|l| !inside(l) || l > f.value)
            || f.high.is_some_and(|h| !inside(h) || h < f.value)
        {
            return Err(format!(
                "{}: the typical figure lies between the lowest and the highest.",
                k.label
            ));
        }
        if still || f.source.trim().is_empty() {
            f.source = OWN_SOURCE.into();
        }
    }
    let get = |k: &str| c.figures.get(k).map(|f| f.value);
    let need = |k: &str| get(k).unwrap_or(0.0);
    if get("ultimate_mpa").is_some_and(|u| u < need("yield_mpa")) {
        return Err("It cannot tear before it gives: check the two strengths.".into());
    }
    if get("fatigue_mpa").is_some() != get("fatigue_cycles").is_some() {
        return Err(
            "A fatigue strength needs its number of cycles, and the other way round.".into(),
        );
    }
    if get("fatigue_mpa").is_some() && get("ultimate_mpa").is_none() {
        return Err("With a fatigue strength, give the strength before it tears as well.".into());
    }
    // How it softens with heat holds for the same stuff only.
    let same = base.filter(|b| b.e_gpa == need("e_gpa") && b.yield_mpa == need("yield_mpa"));
    let unfit = match c.kind.as_str() {
        "wood" => Some(engineering::WOOD),
        "composite" => Some(engineering::PLIES),
        _ => base.filter(|b| b.kind == c.kind).and_then(|b| b.unfit),
    };
    let stuff = Material {
        name: leak(&c.name),
        also: &[],
        density: need("density"),
        e_gpa: need("e_gpa"),
        yield_mpa: need("yield_mpa"),
        made: leak(&c.made),
        ultimate_mpa: get("ultimate_mpa"),
        heat: Heat {
            conductivity: get("conductivity"),
            capacity: get("capacity"),
            expansion: get("expansion").map(|x| x * 1e-6),
        },
        hot: same.map_or(&[], |b| b.hot),
        fatigue: get("fatigue_mpa")
            .zip(get("fatigue_cycles"))
            .map(|(mpa, cycles)| Fatigue { mpa, cycles }),
        kind: KINDS.iter().find(|k| **k == c.kind).unwrap_or(&"metal"),
        poisson: get("poisson"),
        across: get("across").map_or(if c.kind == "filament" { 0.6 } else { 1.0 }, |a| a / 100.0),
        unfit,
    };
    c.own = true;
    c.unfit = unfit.map(String::from);
    c.hot_c = stuff.hot.last().map(|h| h.celsius);
    Ok((c, stuff))
}

/// Keep one of the person's own; `was` is the name it had before.
pub fn keep(c: Card, was: Option<&str>) -> Result<Card, String> {
    let (card, stuff) = settle(c)?;
    let mut all = OWN.write().unwrap_or_else(|e| e.into_inner());
    let low = card.name.to_lowercase();
    let at = |all: &Vec<Own>, n: &str| {
        let n = n.to_lowercase();
        all.iter().position(|o| o.card.name.to_lowercase() == n)
    };
    let old = was.and_then(|w| at(&all, w));
    if let Some(i) = at(&all, &low)
        && Some(i) != old
    {
        return Err(format!(
            "You already have a material called \"{}\".",
            card.name
        ));
    }
    let new = Own {
        card: card.clone(),
        stuff: Box::leak(Box::new(stuff)),
    };
    match old {
        Some(i) if all[i].card == card => {}
        Some(i) => {
            changed(&all[i].card.name);
            all[i] = new;
        }
        None => all.push(new),
    }
    Ok(card)
}

fn forget(name: &str) -> Result<(), String> {
    let mut all = OWN.write().unwrap_or_else(|e| e.into_inner());
    let i = all
        .iter()
        .position(|o| o.card.name == name)
        .ok_or("Only a material of your own can be deleted.")?;
    changed(&all.remove(i).card.name);
    Ok(())
}

const FILE: &str = "materials.json";
/// Read the person's own from where the app keeps its things.
pub fn load(dir: &Path) {
    let path = dir.join(FILE);
    let Ok(bytes) = std::fs::read(&path) else {
        return;
    };
    let Ok(list) = serde_json::from_slice::<Vec<Card>>(&bytes) else {
        // Put it aside, so that saving the next one does not wipe it.
        let _ = std::fs::rename(&path, dir.join("materials-unreadable.json"));
        return;
    };
    for c in list {
        let _ = keep(c.clone(), Some(&c.name));
    }
}
fn save(dir: &Path) -> Result<(), String> {
    let all: Vec<Card> = read().iter().map(|o| o.card.clone()).collect();
    let text = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    crate::api::write(&dir.join(FILE), text.as_bytes())
}

// ---------------------------------------------------------------- cards

fn builtin(name: &str) -> Option<&'static Material> {
    let n = name.trim().to_lowercase();
    MATERIALS
        .iter()
        .find(|m| m.name.to_lowercase() == n || m.also.contains(&n.as_str()))
}

/// The card of a built-in material: its figures with their spread and source.
fn card(m: &Material) -> Card {
    let sheet = sheets::SHEETS.iter().find(|s| s.name == m.name);
    let mut figures = BTreeMap::new();
    let mut put = |key: &str, value: Option<f64>| {
        let range = sheet.and_then(|s| s.ranges.iter().find(|r| r.key == key));
        let Some(value) = value.or(range.and_then(|r| r.typical())) else {
            return;
        };
        figures.insert(
            key.to_string(),
            Figure {
                value,
                low: range.and_then(|r| r.low),
                high: range.and_then(|r| r.high),
                source: range
                    .map_or(sheet.map_or("", |s| s.source), |r| r.source)
                    .into(),
            },
        );
    };
    put("density", Some(m.density));
    put("e_gpa", Some(m.e_gpa));
    put("yield_mpa", Some(m.yield_mpa));
    put("ultimate_mpa", m.ultimate_mpa);
    put(
        "across",
        (m.across < 1.0).then_some((m.across * 100.0).round()),
    );
    put("poisson", m.poisson);
    put("fatigue_mpa", m.fatigue.map(|f| f.mpa));
    put("fatigue_cycles", m.fatigue.map(|f| f.cycles));
    // Without a maker's figure: as hot as it keeps half its strength.
    let half = m.hot.iter().rev().find(|h| h.strength >= 0.5);
    put("most_c", None);
    put("conductivity", m.heat.conductivity);
    put("capacity", m.heat.capacity);
    put(
        "expansion",
        m.heat.expansion.map(|x| (x * 1e8).round() / 100.0),
    );
    put("price", None);
    if let Some(h) = half.filter(|_| !figures.contains_key("most_c")) {
        let f = Figure {
            value: h.celsius,
            low: None,
            high: None,
            source: half_source(m.name),
        };
        figures.insert("most_c".into(), f);
    }
    Card {
        name: m.name.into(),
        kind: m.kind.into(),
        made: m.made.into(),
        printable: m.kind == "filament" || m.made.contains("FDM"),
        own: false,
        base: String::new(),
        note: sheet.map_or("", |s| s.note).into(),
        unfit: m.unfit.map(String::from),
        hot_c: m.hot.last().map(|h| h.celsius),
        figures,
    }
}

/// Every material, the person's own first.
pub fn cards() -> Vec<Card> {
    let own: Vec<Card> = read().iter().map(|o| o.card.clone()).collect();
    own.into_iter().chain(MATERIALS.iter().map(card)).collect()
}
/// The card of one, by any of its names.
pub fn sheet(name: &str) -> Option<Card> {
    let m = crate::engineering::material(name)?;
    cards().into_iter().find(|c| c.name == m.name)
}
/// What a kilogram costs: typical, lowest and highest, USD. Where one shop's
/// price is all there is, it is taken as right to within a half either way.
pub fn price(name: &str) -> Option<(f64, f64, f64)> {
    let c = sheet(name)?;
    let f = c.figures.get("price")?;
    let slack = if c.own { 1.0 } else { 1.5 };
    Some((
        f.value,
        f.low
            .filter(|_| f.high.is_some())
            .unwrap_or(f.value / slack),
        f.high.unwrap_or(f.value * slack),
    ))
}

/// What the window asks for.
pub fn call(name: &str, a: &Value, dir: &Path) -> Result<Value, String> {
    let word = |k: &str| a[k].as_str().unwrap_or("");
    match name {
        "materials_list" => Ok(json!({"materials": cards(), "keys": KEYS, "kinds": KINDS})),
        "materials_find" => Ok(json!(find(word("words")))),
        "materials_save" => {
            let c: Card = serde_json::from_value(a["material"].clone())
                .map_err(|e| format!("That is not a material: {e}"))?;
            let was = Some(word("was")).filter(|w| !w.is_empty());
            let kept = keep(c, was)?;
            save(dir)?;
            Ok(json!(kept))
        }
        "materials_delete" => {
            forget(word("name"))?;
            save(dir).map(|_| Value::Null)
        }
        _ => Err(format!("unknown call {name}")),
    }
}

#[cfg(test)]
mod tests;
