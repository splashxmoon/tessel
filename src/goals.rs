//! What a design must do, as lines in its script that pass or fail:
//! `goal("bend < 1 mm", #{ holds: ["Floor"], loads: [...] })`. Here they are
//! read, checked with the solvers that are there, and told in plain words. A
//! figure a solver holds back, or one that did not settle, is never a pass:
//! nobody knows it, and the goal says why.
use crate::mesh::Mesh;
use crate::script::{self, Model};
use crate::simulate::{self, Lab, few, why};
use crate::{cfd, materials, print, stress, stressdata};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

// ---- What may be asked ----

/// One figure a goal can be about.
struct Figure {
    word: &'static str,
    /// The test that finds it; none for what is measured on the spot.
    test: Option<&'static str>,
    units: &'static [(&'static str, f64)],
    /// The only way round that makes sense, where there is one: true for
    /// "more is better".
    more: Option<bool>,
    /// How it is told, before the limit.
    says: &'static str,
}

const LENGTH: &[(&str, f64)] = &[("mm", 1.0), ("cm", 10.0), ("m", 1000.0)];
const RATIO: &[(&str, f64)] = &[];
const NEWTONS: &[(&str, f64)] = &[("N", 1.0), ("kN", 1000.0)];
const CELSIUS: &[(&str, f64)] = &[("C", 1.0)];

#[rustfmt::skip]
const FIGURES: &[Figure] = &[
    Figure { word: "size", test: None, units: LENGTH, more: Some(false), says: "Fits in" },
    Figure { word: "width", test: None, units: LENGTH, more: None, says: "Width" },
    Figure { word: "depth", test: None, units: LENGTH, more: None, says: "Depth" },
    Figure { word: "height", test: None, units: LENGTH, more: None, says: "Height" },
    Figure { word: "weight", test: None, units: &[("g", 1.0), ("kg", 1000.0)], more: None, says: "Weighs" },
    Figure { word: "wall", test: None, units: LENGTH, more: Some(true), says: "Thinnest wall" },
    Figure { word: "cost", test: None, units: &[("$", 1.0), ("USD", 1.0)], more: Some(false), says: "Material costs" },
    Figure { word: "safety", test: Some("stress"), units: RATIO, more: Some(true), says: "Safety factor" },
    Figure { word: "bend", test: Some("stress"), units: LENGTH, more: Some(false), says: "Bends" },
    Figure { word: "stress", test: Some("stress"), units: &[("MPa", 1.0)], more: Some(false), says: "Highest stress" },
    Figure { word: "hottest", test: Some("heat"), units: CELSIUS, more: Some(false), says: "Hottest spot" },
    Figure { word: "coldest", test: Some("heat"), units: CELSIUS, more: Some(true), says: "Coldest spot" },
    Figure { word: "ringing", test: Some("shake"), units: &[("Hz", 1.0), ("kHz", 1000.0)], more: None, says: "Lowest ringing speed" },
    Figure { word: MARGIN, test: Some("shake"), units: &[("%", 1.0)], more: Some(true), says: "Rings away from" },
    Figure { word: "folding", test: Some("buckle"), units: RATIO, more: Some(true), says: "Folds only" },
    Figure { word: "drag", test: Some("flow"), units: NEWTONS, more: None, says: "Drag" },
    Figure { word: "lift", test: Some("flow"), units: NEWTONS, more: None, says: "Lift" },
    Figure { word: "downforce", test: Some("flow"), units: NEWTONS, more: None, says: "Downforce" },
    Figure { word: COLLISIONS, test: Some("motion"), units: RATIO, more: Some(false), says: "Nothing collides as it moves" },
];
const COLLISIONS: &str = "collisions";
/// How far the speeds it rings at keep from the ones it is shaken at.
const MARGIN: &str = "ringing margin";
/// How many of those speeds are looked for: the most the test gives.
const MODES: usize = 12;

/// One line of what the design must do.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Goal {
    /// The person's own words for it, if any were given.
    pub title: String,
    /// The figure, by its word.
    pub figure: &'static str,
    /// Whether the figure must be above the limit, or below it.
    pub above: bool,
    /// Whether the limit itself will do.
    pub level: bool,
    /// In mm, g, MPa, C or Hz. Three for a size.
    pub limit: Vec<f64>,
    /// The unit it was written in, and what one of it is.
    pub unit: (&'static str, f64),
    /// The test's own settings, as the Simulate tab would send them.
    pub ask: Value,
    /// The heat its stress check is to be added to.
    pub warm: Option<Value>,
    /// The speeds to keep clear of, Hz, for a ringing margin.
    pub avoid: Vec<f64>,
}

impl Goal {
    /// Read `text`, such as "bend < 1 mm", with the settings of its test.
    pub fn read(title: &str, text: &str, ask: Value) -> Result<Goal, String> {
        let wrong = |why: String| format!("goal(\"{text}\"): {why}");
        let example = "Write it like \"bend < 1 mm\" or \"safety >= 2\"";
        let mut ask = match ask {
            Value::Null => json!({}),
            a => a,
        };
        let t = text.trim();
        let (word, sign, rest) = if t == "no collisions" {
            (COLLISIONS, "<=", "0")
        } else {
            let at = t
                .find(['<', '>'])
                .ok_or_else(|| wrong(format!("there is no < or > in it. {example}")))?;
            let end = at + 1 + usize::from(t[at + 1..].starts_with('='));
            (t[..at].trim(), &t[at..end], t[end..].trim())
        };
        let f = FIGURES.iter().find(|f| f.word == word).ok_or_else(|| {
            let all: Vec<_> = FIGURES.iter().map(|f| f.word).collect();
            wrong(format!(
                "\"{word}\" is not a figure Tessel can check. It knows {}",
                all.join(", ")
            ))
        })?;
        if f.word == COLLISIONS && t != "no collisions" {
            return Err(wrong("write it as \"no collisions\"".into()));
        }
        let above = sign.starts_with('>');
        if f.more.is_some_and(|m| m != above) {
            return Err(wrong(format!(
                "that is the wrong way round. {} must be {} its limit",
                f.word,
                if above { "below" } else { "above" }
            )));
        }
        // A price is written with its sign in front as often as behind.
        let turned = rest.strip_prefix('$').map(|n| format!("{} $", n.trim()));
        let rest = turned.as_deref().unwrap_or(rest);
        // The number ends where the unit begins.
        let cut = rest
            .find(|c: char| (c.is_alphabetic() && c != 'x' && c != 'e') || "°%$\"".contains(c))
            .unwrap_or(rest.len());
        let (numbers, unit) = (
            rest[..cut].trim(),
            rest[cut..].trim().trim_start_matches('°'),
        );
        let units: Vec<_> = f.units.iter().map(|u| u.0).collect();
        let unit = match f.units {
            [] if unit.is_empty() => ("", 1.0),
            [] => {
                return Err(wrong(format!(
                    "{} has no unit, it is only a number",
                    f.word
                )));
            }
            l => *l
                .iter()
                .find(|u| u.0.eq_ignore_ascii_case(unit))
                .ok_or_else(|| {
                    let given = if unit.is_empty() {
                        "its unit is missing".into()
                    } else {
                        format!("\"{unit}\" is not a unit of it")
                    };
                    wrong(format!("{given}. {} takes {}", f.word, units.join(", ")))
                })?,
        };
        let limit = (numbers.split('x'))
            .map(|n| n.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
            .collect::<Option<Vec<f64>>>()
            .ok_or_else(|| wrong(format!("\"{numbers}\" is not a number. {example}")))?;
        let want = if f.word == "size" { 3 } else { 1 };
        if limit.len() != want {
            return Err(wrong(if want == 3 {
                "a size is three numbers along x, y and z: \"size <= 120 x 80 x 40 mm\"".into()
            } else {
                format!("{} takes one number", f.word)
            }));
        }
        if f.units[..] != *CELSIUS && f.word != COLLISIONS && limit.iter().any(|v| *v <= 0.0) {
            return Err(wrong("the limit must be above zero".into()));
        }
        let avoid = if f.word == MARGIN {
            shaken(&mut ask).map_err(wrong)?
        } else {
            Vec::new()
        };
        proper(f, &mut ask).map_err(wrong)?;
        if f.word == MARGIN {
            ask["count"] = json!(MODES);
        }
        Ok(Goal {
            title: title.trim().into(),
            figure: f.word,
            above,
            level: sign.len() == 2,
            limit: limit.iter().map(|v| v * unit.1).collect(),
            unit,
            ask,
            warm: None,
            avoid,
        })
    }

    fn about(&self) -> &'static Figure {
        FIGURES
            .iter()
            .find(|f| f.word == self.figure)
            .unwrap_or(&FIGURES[0])
    }
    pub fn part(&self) -> &str {
        self.ask["part"].as_str().unwrap_or("")
    }
    /// A figure in the unit the goal was written in. Told against another, it
    /// gets as many digits as it takes to tell the two apart.
    fn show(&self, v: f64, beside: Option<f64>) -> String {
        let (v, beside) = (v / self.unit.1, beside.map(|b| b / self.unit.1));
        // Three figures are plenty for a person.
        let three = |v: f64| match v.abs() {
            a if (0.1..1.0).contains(&a) => trimmed(format!("{v:.3}")),
            _ => trimmed(few(v)),
        };
        let mut s = three(v);
        let same = |s: &str| beside.is_some_and(|b| b != v && three(b) == *s);
        for digits in 1..=5 {
            if !same(&s) {
                break;
            }
            s = trimmed(format!("{v:.digits$}"));
        }
        s
    }
    fn with_unit(&self, s: String) -> String {
        match self.unit.0 {
            "" => s,
            "C" => format!("{s} °C"),
            "$" => format!("${s}"),
            u => format!("{s} {u}"),
        }
    }
    /// The limit in plain words, without the person's own.
    pub fn limits(&self) -> String {
        let says = self.about().says;
        if self.figure == COLLISIONS {
            return says.into();
        }
        let l: Vec<_> = self.limit.iter().map(|v| self.show(*v, None)).collect();
        let l = self.with_unit(l.join(" x "));
        match (self.figure, self.above, self.level) {
            ("size", ..) => format!("{says} {l}"),
            (MARGIN, _, level) => {
                let hz: Vec<_> = self.avoid.iter().map(|v| trimmed(few(*v))).collect();
                let over = if level { "at least" } else { "over" };
                format!("{says} {} Hz by {over} {l}", hz.join(" and "))
            }
            ("folding", _, true) => format!("{says} at {l} times this load or more"),
            ("folding", ..) => format!("{says} over {l} times this load"),
            (_, true, true) => format!("{says} {l} or more"),
            (_, true, false) => format!("{says} over {l}"),
            (_, false, true) => format!("{says} {l} at most"),
            (_, false, false) => format!("{says} under {l}"),
        }
    }
    /// What it is called: the person's words, or the limit.
    pub fn name(&self) -> String {
        match (self.title.as_str(), self.part()) {
            ("", "") => self.limits(),
            ("", p) => format!("{}, {p}", self.limits()),
            (t, _) => t.into(),
        }
    }
    /// The test it reads, told apart from others by all that goes into it.
    fn key(&self) -> Option<Key> {
        self.about().test.map(|t| Key {
            test: t,
            ask: self.ask.clone(),
            warm: self.warm.clone(),
        })
    }
    /// Whether another asks less than this one.
    fn eased(&self, other: &Goal) -> bool {
        let looser = |a: f64, b: f64| if self.above { b < a } else { b > a };
        self.limit
            .iter()
            .zip(&other.limit)
            .any(|(a, b)| looser(*a, *b))
            || (self.limit == other.limit && other.level && !self.level)
    }
}

pub(crate) fn trimmed(s: String) -> String {
    if s.contains('.') && !s.contains('e') {
        s.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        s
    }
}

/// The speeds a ringing margin keeps clear of, taken out of its settings.
fn shaken(ask: &mut Value) -> Result<Vec<f64>, String> {
    let given = (ask.as_object_mut().ok_or("its settings must be a map")?).remove("avoid");
    let all = match given {
        Some(Value::Array(l)) => l,
        Some(v) => vec![v],
        None => Vec::new(),
    };
    let hz = all
        .iter()
        .map(|v| v.as_f64().filter(|v| *v > 0.0 && v.is_finite()));
    match hz.collect::<Option<Vec<f64>>>() {
        Some(l) if !l.is_empty() => Ok(l),
        _ => Err("say what shakes the part, in Hz: avoid: 50, or avoid: [25, 50]. A motor's speed in rpm divided by 60 is its Hz".into()),
    }
}

/// The settings of an airflow goal: those of the wind tunnel, with as many
/// cells as the shape needs where none are given.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Wind {
    speed: f64,
    #[serde(default = "Wind::along")]
    direction: String,
    #[serde(default = "Wind::air")]
    fluid: String,
    #[serde(default)]
    ground: bool,
    cells: Option<u32>,
}
impl Wind {
    fn along() -> String {
        "+x".into()
    }
    fn air() -> String {
        "air".into()
    }
    fn read(ask: &Value) -> Result<Wind, String> {
        let w: Wind = serde_json::from_value(ask.clone()).map_err(|e| {
            format!("an airflow goal takes speed (m/s), direction, fluid, ground and cells: {e}")
        })?;
        if !(w.speed > 0.0 && w.speed.is_finite()) {
            return Err("the speed of the wind must be above nought, in m/s".into());
        }
        if !["+x", "-x", "+y", "-y", "+z", "-z"].contains(&w.direction.as_str()) {
            return Err(format!(
                "direction is where the air goes, one of +x, -x, +y, -y, +z and -z, not \"{}\"",
                w.direction
            ));
        }
        if crate::flowdata::fluid(&w.fluid).is_none() {
            return Err(format!("the fluid is air or water, not \"{}\"", w.fluid));
        }
        if w.cells.is_some_and(|c| !(8..=160).contains(&c)) {
            return Err("cells goes from 8 to 160".into());
        }
        Ok(w)
    }
    fn settings(&self, mesh: &Mesh) -> cfd::Settings {
        cfd::Settings {
            cells: (self.cells).unwrap_or_else(|| cfd::suggested_cells(mesh, &self.direction)),
            direction: self.direction.clone(),
            speed: self.speed,
            fluid: self.fluid.clone(),
            ground: self.ground,
            passes: 2.0,
        }
    }
}

/// Whether a test's settings make sense, before any model is there.
fn proper(f: &Figure, ask: &mut Value) -> Result<(), String> {
    let Some(test) = f.test else {
        let known = ask
            .as_object()
            .is_some_and(|o| o.iter().all(|(k, v)| k == "part" && v.is_string()));
        return if known {
            Ok(())
        } else {
            Err(format!(
                "{} is measured, not tested, so its only setting is part, as in #{{ part: \"lid\" }}",
                f.word
            ))
        };
    };
    if test == "flow" {
        return Wind::read(ask).map(|_| ());
    }
    if test == "shake" {
        let o = ask.as_object_mut().ok_or("its settings must be a map")?;
        if ["turning", "count"].iter().any(|k| o.contains_key(*k)) {
            return Err("ringing is the lowest speed at which the part rings at rest, so it takes no turning or count".into());
        }
    }
    simulate::proper(test, ask)?;
    let given = |k: &str| ask[k].as_array().is_some_and(|l| !l.is_empty());
    if let Some(m) = ask["material"].as_str().filter(|m| !m.is_empty())
        && let Err(why) = stressdata::stuff(m)
    {
        return Err(why.trim_end_matches('.').into());
    }
    if let Some(d) = ask["detail"].as_str()
        && !["", "quick", "normal", "fine"].contains(&d)
    {
        return Err(format!("detail is quick, normal or fine, not \"{d}\""));
    }
    if ask["wind"] == true {
        return Err(
            "a goal cannot take the wind from the wind tunnel. Put a Force where it pushes".into(),
        );
    }
    let from_motion = !ask["moment"].is_null();
    if from_motion && ask["part"].as_str().unwrap_or("").is_empty() {
        return Err(
            "moment takes the loads of one part out of the movement: say which part".into(),
        );
    }
    match test {
        "stress" | "buckle" if !from_motion => {
            if !given("holds") {
                return Err("it does not say where the part is held. Add holds, such as holds: [\"Floor\"] or a Box".into());
            }
            if !given("loads") && ask["heat"] != true {
                return Err(
                    "nothing pushes on the part. Add loads, such as a Force or Weight".into(),
                );
            }
            let idle = |l: &Value| {
                (l["Force"]["newtons"].as_array())
                    .is_some_and(|n| n.iter().all(|v| *v == 0.0 || *v == 0))
            };
            if ask["loads"].as_array().is_some_and(|l| l.iter().any(idle)) {
                return Err("one of its Forces pushes with 0 N".into());
            }
        }
        "heat" => {
            let warms = |l: &Value| !l["Flux"].is_null() || !l["Fixed"].is_null();
            let on = (ask["surfaces"].as_array()).is_some_and(|l| l.iter().any(warms));
            if ask["watts"].as_f64().unwrap_or(0.0) == 0.0 && !given("sources") && !on {
                return Err("it does not say what warms the part. Add watts, sources, or a surface that is Fixed or has a Flux".into());
            }
        }
        _ => {}
    }
    Ok(())
}

/// Hold the goals against the parts that were made, once the script is done.
pub fn settle(goals: &mut [Goal], parts: &[&str], moves: bool) -> Result<(), String> {
    let heats: Vec<(String, Value)> = (goals.iter())
        .filter(|g| g.about().test == Some("heat"))
        .map(|g| (g.part().to_lowercase(), g.ask.clone()))
        .collect();
    for g in goals {
        let bad = |why: String| Err(format!("The goal \"{}\" {why}", g.name()));
        let part = g.part().trim().to_lowercase();
        let count = (parts.iter()).filter(|p| p.to_lowercase() == part).count();
        if !part.is_empty() && count == 0 {
            return bad(format!(
                "names \"{}\", but no part is called that. The parts are: {}.",
                g.part(),
                parts.join(", ")
            ));
        }
        if !part.is_empty() && count > 1 {
            return bad(format!(
                "names \"{}\", but {count} parts are called that. Give each its own name.",
                g.part()
            ));
        }
        if !moves && (g.figure == COLLISIONS || !g.ask["moment"].is_null()) {
            return bad("is about movement, but nothing in this model is joined to move. Add joints such as hinge() first.".into());
        }
        if g.ask["heat"] == true {
            let mut of: Vec<&Value> = (heats.iter())
                .filter(|h| h.0 == part)
                .map(|h| &h.1)
                .collect();
            of.dedup();
            match of[..] {
                [one] => g.warm = Some(one.clone()),
                [] => return bad("adds the heat, so it needs a goal about \"hottest\" on the same part that says what warms it.".into()),
                _ => return bad("adds the heat, but there are several different heats for that part. Leave one.".into()),
            }
        }
    }
    Ok(())
}

/// What became weaker, different or lost between two lists, a line each.
pub fn changed(before: &[Goal], after: &[Goal]) -> Vec<String> {
    let mut left: Vec<&Goal> = after.iter().collect();
    let mut open = Vec::new();
    for b in before {
        match left.iter().position(|a| *a == b) {
            Some(i) => {
                left.remove(i);
            }
            None => open.push(b),
        }
    }
    let mut out = Vec::new();
    for b in open {
        let name = b.name();
        let near = |a: &Goal| {
            u8::from(!b.title.is_empty() && a.title == b.title) * 2
                + u8::from(a.part().eq_ignore_ascii_case(b.part()))
        };
        let same = (0..left.len()).filter(|i| left[*i].figure == b.figure);
        let Some(i) = same.max_by_key(|i| near(left[*i])) else {
            out.push(format!("\"{name}\" was taken out."));
            continue;
        };
        let a = left.remove(i);
        if a.above != b.above || b.eased(a) {
            out.push(format!(
                "\"{name}\" was made weaker: from \"{}\" to \"{}\".",
                b.limits(),
                a.limits()
            ));
        }
        let keys = |v: &Value| v.as_object().cloned().unwrap_or_default();
        let (x, y): (Map<_, _>, Map<_, _>) = (keys(&b.ask), keys(&a.ask));
        let mut differ: Vec<&str> = (x.keys().chain(y.keys()))
            .filter(|k| x.get(*k) != y.get(*k))
            .map(String::as_str)
            .collect();
        differ.sort_unstable();
        differ.dedup();
        if a.avoid != b.avoid {
            differ.push("avoid");
        }
        if !differ.is_empty() {
            out.push(format!(
                "\"{name}\" is now tested differently: its {} changed.",
                differ.join(", ")
            ));
        }
    }
    out
}

/// The goals in a script, to hold a later one against. None when it does not
/// build, so that nobody can tell.
pub fn of(src: &str) -> Option<Vec<Goal>> {
    if !src.contains("goal(") {
        return Some(Vec::new());
    }
    script::build_simple(src).ok().map(|m| m.goals)
}

// ---- Finding the figures ----

/// A test to run: what it is, and all that was asked of it.
#[derive(Clone, PartialEq)]
struct Key {
    test: &'static str,
    ask: Value,
    warm: Option<Value>,
}

/// A figure as a test found it.
#[derive(Clone)]
struct Reading {
    value: Vec<f64>,
    /// How far off it may be, either way, in the figure's own unit.
    error: f64,
    /// What it leans on that may be wrong.
    doubt: Option<String>,
    /// Where or when, as a sentence.
    place: String,
}
impl Reading {
    fn exact(value: Vec<f64>) -> Reading {
        Reading {
            value,
            error: 0.0,
            doubt: None,
            place: String::new(),
        }
    }
}
type Read = Result<Reading, String>;

/// All one test found.
#[derive(Clone, Default)]
struct Found {
    figures: BTreeMap<&'static str, Read>,
    notes: Vec<String>,
    /// What the test itself reported, and the settings it ran with, for a
    /// report of the design.
    whole: Value,
    /// What it found over the part, and which parts those are.
    shown: Option<(Arc<stressdata::Shown>, Vec<usize>)>,
}

/// The stress check, vibration and folding are never taken for better than
/// this share, which is what they hold on plain bars.
const LEAST: f64 = 0.03;
/// How far off a stress check may be on slanted, curved or thin walls when no
/// second grid can tell.
const BLIND: f64 = 0.3;
/// A film figure for air is easily this far out.
const FILM: f64 = 1.0 / 3.0;

fn at(p: [f32; 3]) -> String {
    // No minus before a nought.
    let p = p.map(|v| (v * 10.0).round() / 10.0 + 0.0);
    format!("({:.1}, {:.1}, {:.1})", p[0], p[1], p[2])
}

fn strained(r: &stress::Report, job: &stressdata::Job) -> Found {
    let held = stressdata::withheld(r, job);
    let doubt = (!job.careful.is_empty()).then(|| job.careful.join(" "));
    let out = |e: Option<f64>| e.map_or(BLIND, |p| (p / 100.0).max(LEAST));
    let one = |names: &[&str], value: f64, share: f64, place: String| -> Read {
        match names.iter().find_map(|n| why(&held, n)) {
            Some(w) => Err(w.into()),
            None if !r.settled || !value.is_finite() => {
                Err("the calculation had not settled by the end".into())
            }
            None => Ok(Reading {
                value: vec![value],
                error: value.abs() * share,
                doubt: doubt.clone(),
                place,
            }),
        }
    };
    let worst = format!("The most worked spot is at {}.", at(r.max_stress_at));
    Found {
        figures: BTreeMap::from([
            // It is worked out from the highest stress, so it goes when that goes.
            (
                "safety",
                one(
                    &["safety", "max_stress_mpa"],
                    r.safety,
                    out(r.stress_error),
                    worst.clone(),
                ),
            ),
            (
                "stress",
                one(
                    &["max_stress_mpa"],
                    r.max_stress_mpa,
                    out(r.stress_error),
                    worst,
                ),
            ),
            (
                "bend",
                one(
                    &["max_move_mm"],
                    r.max_move_mm,
                    out(r.move_error),
                    format!("It moves most at {}.", at(r.max_move_at)),
                ),
            ),
        ]),
        notes: [job.notes.clone(), r.notes.clone()].concat(),
        ..Found::default()
    }
}

fn list(r: &Value) -> Vec<String> {
    let all = r.as_array().into_iter().flatten();
    all.filter_map(|v| v.as_str().map(String::from)).collect()
}

fn warmed(r: &Value, ask: &Value) -> Found {
    let held = list(&r["withheld"]);
    // What it is measured from: the coolest thing round it, or how it began.
    let on = ask["surfaces"].as_array().cloned().unwrap_or_default();
    let round = on.iter().filter_map(|s| {
        let s = s.as_object()?.values().next()?;
        s["celsius"].as_f64()
    });
    let start = ask["start_c"].as_f64().unwrap_or(20.0);
    let round = round.fold(None::<f64>, |a, v| Some(a.map_or(v, |a| a.min(v))));
    let from = if ask["seconds"].is_null() {
        round.unwrap_or(start)
    } else {
        round.map_or(start, |r| r.min(start))
    };
    let film = on.iter().any(|s| !s["Film"].is_null());
    let share = if film { FILM } else { 0.01 };
    let one = |name: &str, place: &str, says: &str| -> Read {
        if let Some(w) = why(&held, name) {
            return Err(w.into());
        }
        let v = r[name].as_f64().filter(|_| r["settled"] == true);
        let v = v.ok_or("the calculation had not settled by the end")?;
        let p = [0, 1, 2].map(|k| r[place][k].as_f64().unwrap_or(0.0) as f32);
        Ok(Reading {
            value: vec![v],
            error: (v - from).abs() * share,
            doubt: None,
            place: format!("{says} at {}.", at(p)),
        })
    };
    let mut notes = list(&r["notes"]);
    if film {
        notes.insert(0, "How much heat the air or water takes away is a middling figure that is easily a third out, and so is the rise in temperature.".into());
    }
    Found {
        figures: BTreeMap::from([
            ("hottest", one("max_c", "max_at", "It is hottest")),
            ("coldest", one("min_c", "min_at", "It is coldest")),
        ]),
        notes,
        ..Found::default()
    }
}

fn moved(r: &Value) -> Found {
    let held = list(&r["withheld"]);
    let mut notes = list(&r["notes"]);
    let hits = r["hits"].as_array().cloned().unwrap_or_default();
    let still = (r["joints"].as_array().into_iter().flatten()).all(|j| {
        let far = |k: &str| {
            let l = j[k].as_array().into_iter().flatten();
            l.filter_map(Value::as_f64)
                .fold(0.0f64, |m, v| m.max(v.abs()))
        };
        far("angle_or_mm") < 1e-3 && far("slide_mm") < 1e-3
    });
    let deep = |h: &Value| h["depth_mm"].as_f64().unwrap_or(0.0);
    let read = if let Some(h) = hits.iter().max_by(|a, b| deep(a).total_cmp(&deep(b))) {
        let name = |k: &str| h[k].as_str().unwrap_or("").to_string();
        Ok(Reading {
            value: vec![hits.len() as f64],
            error: 0.0,
            doubt: None,
            place: format!(
                "{} runs {} mm into {} at {:.2} s.",
                name("a"),
                trimmed(few(deep(h))),
                name("b"),
                h["time"].as_f64().unwrap_or(0.0)
            ),
        })
    } else if still {
        Err("no joint moved in that run, so it shows nothing. Give one a motor or a push".into())
    } else if let Some(w) = why(&held, "hits").or(why(&held, "energy_drift")) {
        Err(w.into())
    } else {
        // Parts that sit in each other from the start are not counted as hits.
        let within = notes
            .iter()
            .find(|n| n.contains("into each other as built"));
        Ok(Reading {
            doubt: within.cloned(),
            ..Reading::exact(vec![0.0])
        })
    };
    notes.push("It looks at the parts picture by picture, so quick or thin ones could slip through each other between two. More frames in motion_time() look closer.".into());
    Found {
        figures: BTreeMap::from([(COLLISIONS, read)]),
        notes,
        ..Found::default()
    }
}

/// How the goals of one of many versions of a design stand, and what the
/// tests behind them found, by the names a search has for the figures. Each
/// test runs once, at quick detail, and the wind tunnel, which takes minutes,
/// is left out unless `full`, where every test runs as the script asks.
pub struct Trial {
    pub all: Vec<Verdict>,
    /// The first stress check's and heat run's, or why there is none.
    pub figures: BTreeMap<&'static str, Result<f64, String>>,
}
pub fn trial(
    m: &Arc<Model>,
    printing: &str,
    full: bool,
    stop: &Arc<AtomicBool>,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<Trial, String> {
    let mut q = (**m).clone();
    if !full {
        for g in &mut q.goals {
            let rough = |a: &mut Value| a["detail"] = json!("quick");
            if matches!(g.about().test, Some("stress" | "heat" | "shake" | "buckle")) {
                rough(&mut g.ask);
            }
            g.warm.as_mut().map(rough).unwrap_or_default();
        }
    }
    let q = Arc::new(q);
    let c = Checks::default();
    *lock(&c.stop) = stop.clone();
    let only: Vec<usize> = (q.goals.iter().enumerate())
        .filter(|(_, g)| full || !slow(g))
        .map(|(i, _)| i + 1)
        .collect();
    if !only.is_empty() {
        // Someone else watches how far it is, as the run itself is busy.
        let done = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    progress(c.poll()["progress"].as_f64().unwrap_or(0.0) as f32);
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            });
            let r = c.run(&q, printing, Some(&only), stop);
            done.store(true, Ordering::Relaxed);
            r
        })?;
    }
    let mut figures = BTreeMap::new();
    let state = lock(&c.state);
    for (word, name) in [
        ("stress", "stress"),
        ("bend", "bend"),
        ("safety", "safety"),
        ("hottest", "temperature"),
    ] {
        let test = FIGURES.iter().find(|f| f.word == word).and_then(|f| f.test);
        let first = q.goals.iter().find(|g| g.about().test == test);
        let ran = first
            .and_then(|g| g.key())
            .and_then(|k| state.ran.iter().find(|r| r.key == k));
        let Some(ran) = ran else { continue };
        let read = match &ran.found {
            Ok(f) => match f.figures.get(word) {
                Some(Ok(r)) => Ok(r.value[0]),
                Some(Err(e)) => Err(e.clone()),
                None => Err("the test did not give this figure".into()),
            },
            Err(e) => Err(e.clone()),
        };
        figures.insert(name, read);
    }
    drop(state);
    let all = c.list(&q, printing);
    Ok(Trial { all, figures })
}
/// Too slow to be tested for each of many versions.
pub fn slow(g: &Goal) -> bool {
    g.about().test == Some("flow")
}
/// Whether the goals bring a test of their own, "stress" or "heat".
pub fn brings(goals: &[Goal], test: &str) -> bool {
    goals.iter().any(|g| g.about().test == Some(test))
}

/// The thinnest wall of each part of a model, kept since a large one takes a
/// moment and the goals are listed often.
#[derive(Default)]
struct Walls(Mutex<Option<Measured>>);
type Measured = (Arc<Model>, Arc<Vec<f64>>);
impl Walls {
    fn of(&self, m: &Arc<Model>) -> Arc<Vec<f64>> {
        let kept = lock(&self.0).clone().filter(|k| Arc::ptr_eq(&k.0, m));
        kept.map(|k| k.1).unwrap_or_else(|| {
            use rayon::prelude::*;
            let all = m.parts.par_iter().map(|p| print::thinnest(&p.mesh).0);
            let all: Arc<Vec<f64>> = Arc::new(all.collect());
            *lock(&self.0) = Some((m.clone(), all.clone()));
            all
        })
    }
}

/// The rough price of the material in some parts: typical, lowest, highest.
pub(crate) fn price(parts: &[&script::Part], printing: &str) -> Result<(f64, f64, f64), String> {
    let mut sum = (0.0, 0.0, 0.0);
    for p in parts {
        let name = if p.material.is_empty() {
            print::material(printing).name
        } else {
            &p.material
        };
        let known = crate::engineering::material(name).zip(materials::price(name));
        let (m, (typical, low, high)) =
            known.ok_or_else(|| format!("the library has no price for {name}"))?;
        let kg = p.mesh.volume().abs() / 1e6 * m.density;
        sum = (sum.0 + kg * typical, sum.1 + kg * low, sum.2 + kg * high);
    }
    Ok(sum)
}

/// What the material of some parts costs: the figure is the typical price,
/// and how far off it may be the spread between the cheapest and dearest.
fn cost(parts: &[&script::Part], printing: &str) -> (Read, Vec<String>) {
    let (sum, low, high) = match price(parts, printing) {
        Ok(p) => p,
        Err(e) => return (Err(e), Vec::new()),
    };
    let mut notes = vec!["Only the material in the finished part, at a rough price by the kilogram for small amounts. Waste, machine time, work and shipping often cost more.".to_string()];
    if parts.iter().any(|p| p.material.is_empty()) {
        notes.push(format!(
            "What has no material of its own is counted as solid {}.",
            print::material(printing).name
        ));
    }
    let r = Reading {
        error: (sum - low).max(high - sum),
        ..Reading::exact(vec![sum])
    };
    (Ok(r), notes)
}

/// How near the speeds it rings at come to those it is shaken at, in percent
/// of the latter. Nobody knows what lies beyond the last speed that was
/// looked for, so that one must be past them all.
fn margin(g: &Goal, found: &Reading) -> Read {
    let hz = &found.value;
    let top = hz.iter().copied().fold(0.0, f64::max);
    let near = (g.avoid.iter())
        .flat_map(|a| hz.iter().map(move |f| (100.0 * (f - a).abs() / a, *a, *f)))
        .min_by(|x, y| x.0.total_cmp(&y.0));
    let (off, a, f) = near.ok_or("the test found no speed at which it rings")?;
    let limit = g.limit.first().copied().unwrap_or(0.0);
    if let Some(past) = g.avoid.iter().find(|a| top <= **a)
        && off >= limit
    {
        return Err(format!(
            "it rings at more speeds than the {} that were looked for, the highest of them {} Hz, so the ones near {} Hz are not known",
            hz.len(),
            trimmed(few(top)),
            trimmed(few(*past))
        ));
    }
    let share = found.error;
    Ok(Reading {
        value: vec![off],
        error: 100.0 * share * f / a,
        doubt: found.doubt.clone(),
        place: format!(
            "It rings at {} Hz, nearest to {} Hz.",
            trimmed(few(f)),
            trimmed(few(a))
        ),
    })
}

/// What the wind tunnel found, with how far off it came out in its own tests
/// against experiments (the report's note "How far to trust this").
fn blown(r: &cfd::Report) -> Found {
    let trust = (r.notes.iter()).find(|n| n.starts_with("How far to trust this"));
    let says = |w: &str| trust.is_some_and(|t| t.contains(w));
    let slow = says("Reynolds numbers this low");
    // Where the tests came out far off, that is a doubt and not a spread.
    let far = says("car shapes") || says("round body this fast");
    let wing = says("thin wings");
    let doubt = |on: bool| trust.filter(|_| on).cloned();
    let one = |held: &str, value: f64, share: f64, wobble: f64, doubt: Option<String>| -> Read {
        if let Some(w) = why(&r.withheld, held) {
            return Err(w.into());
        }
        if !r.settled || !value.is_finite() {
            return Err("the flow had not settled by the end".into());
        }
        Ok(Reading {
            value: vec![value],
            error: value.abs() * share + 2.0 * wobble,
            doubt,
            place: String::new(),
        })
    };
    // Newtons for one unit of a coefficient.
    let unit = if r.cd.abs() > 1e-9 {
        (r.drag_n / r.cd).abs()
    } else {
        0.0
    };
    let drag = one(
        "cd",
        r.drag_n,
        if slow { 0.05 } else { 0.2 },
        unit * r.cd_error,
        doubt(far || wing),
    );
    let lift = |value: f64| {
        let unsure = doubt(far).or_else(|| {
            (!wing).then(|| "The tunnel's lift was held against experiments on wings only, not on a body like this.".into())
        });
        one("cl", value, 0.25, unit * r.cl_error, unsure)
    };
    Found {
        figures: BTreeMap::from([
            ("drag", drag),
            ("lift", lift(r.lift_n)),
            ("downforce", lift(-r.lift_n)),
        ]),
        notes: r.notes.clone(),
        ..Found::default()
    }
}

fn places(r: &Value) -> Vec<usize> {
    serde_json::from_value(r["parts"].clone()).unwrap_or_default()
}

/// What is measured on the model as it stands.
fn measured(g: &Goal, m: &Arc<Model>, printing: &str, walls: &Walls) -> (Read, Vec<String>) {
    let part = g.part().trim().to_lowercase();
    let one = m.parts.iter().position(|p| p.name.to_lowercase() == part);
    let whole = m.printed();
    let mut notes = Vec::new();
    let (mesh, parts): (&Mesh, Vec<&script::Part>) = match one {
        Some(i) => (&m.parts[i].mesh, vec![&m.parts[i]]),
        None => (&whole.mesh, whole.parts.iter().collect()),
    };
    if one.is_none() && whole.parts.len() < m.parts.len() {
        let out: Vec<_> = (m.parts.iter().filter(|p| p.aid))
            .map(|p| p.name.as_str())
            .collect();
        notes.push(format!("Without what is not made: {}.", out.join(", ")));
    }
    if g.figure == "weight" {
        let mut solid = false;
        let grams = parts.iter().map(|p| {
            let known = crate::engineering::material(&p.material);
            solid |= known.is_none();
            let density = known.map_or_else(|| print::material(printing).density, |k| k.density);
            p.mesh.volume().abs() / 1000.0 * density
        });
        let grams = grams.sum();
        let mut r = Reading::exact(vec![grams]);
        if solid {
            let what = print::material(printing).name;
            notes.push(format!(
                "Weighed as solid {what}. Printed with sparse infill it is lighter."
            ));
            if g.above {
                r.doubt = notes.last().cloned();
            }
        }
        return (Ok(r), notes);
    }
    if g.figure == "cost" {
        let (r, more) = cost(&parts, printing);
        notes.extend(more);
        return (r, notes);
    }
    if g.figure == "wall" {
        let all = walls.of(m);
        let of = (0..m.parts.len()).filter(|i| match one {
            Some(o) => o == *i,
            None => !m.parts[*i].aid || whole.parts.len() == m.parts.len(),
        });
        let thin = of.min_by(|a, b| all[*a].total_cmp(&all[*b]));
        let Some(i) = thin.filter(|i| all[*i] > 0.0) else {
            return (Err("there is no wall to measure".into()), notes);
        };
        notes.push("Measured straight in from points all over the surface. A spot that is less than 3% of it, such as a knife edge, does not count.".into());
        let mut r = Reading::exact(vec![all[i]]);
        if one.is_none() && m.parts.len() > 1 {
            r.place = format!("It is in {}.", m.parts[i].name);
        }
        return (Ok(r), notes);
    }
    let (lo, hi) = mesh.bounds();
    let size = [0, 1, 2].map(|k| f64::from(hi[k] - lo[k]));
    let value = match g.figure {
        "width" => vec![size[0]],
        "depth" => vec![size[1]],
        "height" => vec![size[2]],
        _ => {
            let sorted = |mut l: Vec<f64>| {
                l.sort_by(f64::total_cmp);
                l
            };
            let fits = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(a, b)| a <= b);
            if !fits(&size, &g.limit) && fits(&sorted(size.to_vec()), &sorted(g.limit.clone())) {
                notes.push("It would fit if it were turned: a size is held against x, y and z as the model stands.".into());
            }
            size.to_vec()
        }
    };
    (Ok(Reading::exact(value)), notes)
}

// ---- How a goal stands ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    Pass,
    Fail,
    /// It was tested, and nobody can tell.
    Unknown,
    /// It was tested on a model that has changed since.
    Stale,
    /// It was never tested.
    Unchecked,
}

/// How one goal stands, in words.
#[derive(Clone, Debug, Serialize)]
pub struct Verdict {
    /// Counted from 1, as in the script.
    pub n: usize,
    pub title: String,
    /// The limit in plain words.
    pub limit: String,
    pub part: String,
    /// The test that finds it; none when it is measured on the spot.
    pub test: Option<&'static str>,
    pub state: Standing,
    /// Nearer to its limit than the test can tell, or leaning on a guess.
    pub close: bool,
    /// Empty while there is none to show.
    pub figure: String,
    pub why: String,
    pub notes: Vec<String>,
    /// The figure and its limit as numbers, where there is one of each, for
    /// a search to learn from.
    #[serde(skip)]
    pub at: Option<(f64, f64)>,
}

impl Verdict {
    fn says(&self) -> String {
        let state = match (self.state, self.close) {
            (Standing::Pass, false) => "PASS",
            (Standing::Pass, true) => "PASS, BUT TOO CLOSE TO BE SURE",
            (Standing::Fail, _) => "FAIL",
            (Standing::Unknown, _) => "UNKNOWN",
            (Standing::Stale, _) => "STALE",
            (Standing::Unchecked, _) => "NOT CHECKED",
        };
        let limit = if self.title.starts_with(&self.limit) {
            String::new()
        } else {
            format!(" ({})", self.limit)
        };
        let figure = if self.figure.is_empty() || self.state == Standing::Stale {
            String::new()
        } else {
            format!(" {}.", self.figure)
        };
        let part = if limit.is_empty() || self.part.is_empty() {
            String::new()
        } else {
            format!(", on {}", self.part)
        };
        format!(
            "{}. {state}: {}{limit}{part}.{figure} {}",
            self.n, self.title, self.why
        )
    }
}

/// What a reading makes of a goal: how it stands, whether that is too close
/// to call, the figure, and why.
fn judge(g: &Goal, r: &Reading) -> (Standing, bool, String, String) {
    if g.figure == COLLISIONS {
        let hit = r.value[0] > 0.0;
        let state = if hit { Standing::Fail } else { Standing::Pass };
        let figure = match r.value[0] {
            0.0 => "No collisions".into(),
            1.0 => "1 collision".into(),
            n => format!("{n:.0} collisions"),
        };
        let why = match &r.doubt {
            Some(d) => d.clone(),
            None if hit => r.place.clone(),
            None => "No part runs into another.".into(),
        };
        return (state, r.doubt.is_some(), figure, why);
    }
    // How much is left before the limit: below nought it is past it.
    let room = |v: f64, l: f64| if g.above { v - l } else { l - v };
    let pairs = r.value.iter().zip(&g.limit);
    let (v, l) = pairs
        .map(|(v, l)| (*v, *l))
        .min_by(|a, b| {
            (room(a.0, a.1) / a.1.abs().max(1e-9))
                .total_cmp(&(room(b.0, b.1) / b.1.abs().max(1e-9)))
        })
        .unwrap_or((f64::NAN, 0.0));
    let left = room(v, l);
    // Sizes come out of single-precision meshes.
    let hair = 1e-6 * l.abs().max(1.0);
    let pass = if g.level { left >= -hair } else { left > hair };
    let near = left.abs() < r.error;
    let shown: Vec<_> = (r.value.iter().zip(&g.limit))
        .map(|(v, l)| g.show(*v, Some(*l)))
        .collect();
    let mut figure = g.with_unit(shown.join(" x "));
    let ratio = g.unit.0.is_empty();
    if ratio && v >= 1000.0 {
        figure = "Over 1000".into();
    }
    if g.figure == "folding" {
        figure.push_str(" times");
    }
    let gap = {
        let d = g.with_unit(g.show(left.abs(), None));
        let share = 100.0 * left.abs() / l;
        // Past twice the limit a share says nothing any more.
        if g.unit.0 == "C" || share >= 100.0 {
            d
        } else if share < 10.0 {
            format!("{d} ({}%)", trimmed(format!("{share:.1}")))
        } else {
            format!("{d} ({share:.0}%)")
        }
    };
    let mut why = if left.abs() <= hair {
        format!(
            "Right at its limit{}",
            if pass { "" } else { ", which is not enough" }
        )
    } else if pass && ratio && v >= 1000.0 {
        "Far more than it needs".into()
    } else if pass {
        format!("{gap} to spare")
    } else if g.above {
        format!("{gap} short")
    } else {
        format!("{gap} too much")
    };
    if near {
        let out = g.with_unit(g.show(r.error, None));
        why.push_str(&format!(
            ", but the test can be {out} out either way, so it is too close to be sure"
        ));
    }
    why.push('.');
    for s in [r.doubt.as_deref(), Some(&*r.place)].into_iter().flatten() {
        if !s.is_empty() {
            why.push(' ');
            why.push_str(s);
        }
    }
    let state = if pass { Standing::Pass } else { Standing::Fail };
    (state, near || r.doubt.is_some(), figure, why)
}

// ---- Checking them ----

/// A test that was run, and the model it was run on.
struct Ran {
    key: Key,
    of: Arc<Model>,
    printing: String,
    found: Result<Found, String>,
}

#[derive(Default)]
struct State {
    running: bool,
    error: Option<String>,
    /// How many tests are done, of how many, and the one at work.
    done: usize,
    total: usize,
    doing: &'static str,
    /// How far that one is, or the share of it that a run in the lab makes up.
    progress: f32,
    lab: Option<(&'static str, f32, f32)>,
    /// Goes up with every answer.
    rev: u64,
    ran: Vec<Ran>,
}

/// The goals of the model, and what the tests said of them. Their runs are
/// their own: what a person sees in the other panels stays as they left it.
#[derive(Default)]
pub struct Checks {
    state: Mutex<State>,
    pub stop: Mutex<Arc<AtomicBool>>,
    lab: Lab,
    walls: Walls,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether a test would say the same of both models.
fn same(a: &Arc<Model>, b: &Arc<Model>, said: &Value) -> bool {
    Arc::ptr_eq(a, b)
        || (simulate::same(a, b, said) && a.parts.iter().zip(&b.parts).all(|(p, q)| p.aid == q.aid))
}

impl Ran {
    fn fits(&self, m: &Arc<Model>, printing: &str) -> bool {
        // The printing material counts only where nothing else says one.
        let said = |k: &Value| k["material"].as_str().is_some_and(|s| !s.is_empty());
        let part = self.key.ask["part"].as_str().unwrap_or("").to_lowercase();
        let own = (m.parts.iter())
            .filter(|p| part.is_empty() || p.name.to_lowercase() == part)
            .all(|p| !p.material.is_empty());
        let kept = self.printing == printing || self.key.test == "motion" || said(&self.key.ask);
        (kept || own)
            && same(
                &self.of,
                m,
                &json!([self.key.ask, self.key.warm, self.printing]),
            )
    }
}

const STOPPED: &str = "Stopped.";

impl Checks {
    /// How every goal of a model stands. Sizes and weights are measured here
    /// and now, as they cost nothing.
    pub fn list(&self, m: &Arc<Model>, printing: &str) -> Vec<Verdict> {
        let st = lock(&self.state);
        (m.goals.iter().enumerate())
            .map(|(i, g)| {
                let mut v = Verdict {
                    n: i + 1,
                    title: g.name(),
                    limit: g.limits(),
                    part: g.part().into(),
                    test: g.about().test,
                    state: Standing::Unchecked,
                    close: false,
                    figure: String::new(),
                    why: "Not checked yet.".into(),
                    notes: Vec::new(),
                    at: None,
                };
                let put = |v: &mut Verdict, r: &Read| match r {
                    Ok(r) => {
                        (v.state, v.close, v.figure, v.why) = judge(g, r);
                        v.at = match (&r.value[..], &g.limit[..]) {
                            ([a], [b]) if g.figure != COLLISIONS => Some((*a, *b)),
                            _ => None,
                        };
                    }
                    Err(e) => {
                        v.state = Standing::Unknown;
                        v.why = sentence(e);
                    }
                };
                let Some(key) = g.key() else {
                    let (r, notes) = measured(g, m, printing, &self.walls);
                    put(&mut v, &r);
                    v.notes = notes;
                    return v;
                };
                let exact = st.ran.iter().find(|r| r.key == key);
                // Its holds or loads may have moved along with the model.
                let alike = || {
                    st.ran
                        .iter()
                        .find(|r| r.key.test == key.test && r.key.ask["part"] == key.ask["part"])
                };
                let Some(ran) = exact.or_else(alike) else {
                    return v;
                };
                match &ran.found {
                    Ok(f) => {
                        let none = Err("the test did not give this figure".to_string());
                        let read = f.figures.get(g.figure).unwrap_or(&none);
                        match read {
                            Ok(r) if g.figure == MARGIN => put(&mut v, &margin(g, r)),
                            r => put(&mut v, r),
                        }
                        v.notes = f.notes.clone();
                    }
                    Err(e) => put(&mut v, &Err(e.clone())),
                }
                if exact.is_none() || !ran.fits(m, printing) {
                    let was = match v.state {
                        Standing::Unknown => "Nobody could tell then either.".into(),
                        _ => format!("It was {} then.", lower(&v.figure)),
                    };
                    (v.state, v.close, v.notes) = (Standing::Stale, false, Vec::new());
                    v.why = format!("The model or the test changed after this was checked. {was}");
                }
                v
            })
            .collect()
    }

    /// The tests behind the goals that were run on this very model, for a
    /// report: each with the settings it had and the goals it answers.
    pub(crate) fn tests(&self, m: &Arc<Model>, printing: &str) -> Vec<crate::report::Ran> {
        let st = lock(&self.state);
        let ours = |r: &&Ran| {
            r.fits(m, printing) && m.goals.iter().any(|g| g.key().as_ref() == Some(&r.key))
        };
        let one = |r: &Ran| {
            let of = m.goals.iter().filter(|g| g.key().as_ref() == Some(&r.key));
            let (report, shown) = match &r.found {
                Ok(f) => (f.whole.clone(), f.shown.clone()),
                Err(_) => Default::default(),
            };
            let mut ask = r.key.ask.clone();
            if let Some(w) = &r.key.warm {
                ask["heat"] = w.clone();
            }
            if let Some(made) = report["material"].as_str() {
                ask["material"] = json!(made);
            }
            crate::report::Ran {
                kind: r.key.test.into(),
                running: false,
                fits: true,
                error: r.found.as_ref().err().cloned(),
                report,
                ask,
                what: String::new(),
                shown,
                goals: of.map(Goal::name).collect(),
            }
        };
        st.ran.iter().filter(ours).map(one).collect()
    }

    /// For the window, often: how far a check is.
    pub fn poll(&self) -> Value {
        let s = lock(&self.state);
        let part = match s.lab {
            Some((kind, from, share)) => from + share * self.lab.progress(kind),
            None => s.progress,
        };
        let progress = (s.done as f32 + part.clamp(0.0, 1.0)) / s.total.max(1) as f32;
        json!({"running": s.running, "progress": progress, "doing": s.doing, "error": s.error, "rev": s.rev})
    }

    /// Say that a check is on its way, so that the window sees no gap.
    pub fn begin(&self) {
        let mut s = lock(&self.state);
        (s.running, s.error, s.doing) = (true, None, "");
        (s.done, s.total, s.progress, s.lab) = (0, 0, 0.0, None);
    }

    /// Run what the goals need, each test once however many read it. `only`
    /// picks goals by their numbers, counted from 1. `stop` is in place as
    /// the current switch; when another takes its place this one keeps quiet.
    pub fn run(
        &self,
        m: &Arc<Model>,
        printing: &str,
        only: Option<&[usize]>,
        stop: &Arc<AtomicBool>,
    ) -> Result<(), String> {
        self.begin();
        let r = self.all(m, printing, only, stop);
        if Arc::ptr_eq(stop, &lock(&self.stop)) {
            let mut s = lock(&self.state);
            (s.running, s.lab) = (false, None);
            s.error = r.as_ref().err().filter(|e| *e != STOPPED).cloned();
            s.rev += 1;
        }
        r
    }

    fn all(
        &self,
        m: &Arc<Model>,
        printing: &str,
        only: Option<&[usize]>,
        stop: &Arc<AtomicBool>,
    ) -> Result<(), String> {
        if m.goals.is_empty() {
            return Err(
                "This model has no goals yet. Write them in the script with goal().".into(),
            );
        }
        if let Some(n) = only
            .unwrap_or(&[])
            .iter()
            .find(|n| !(1..=m.goals.len()).contains(n))
        {
            return Err(format!(
                "There is no goal {n}. They are counted from 1 to {}.",
                m.goals.len()
            ));
        }
        let mut keys: Vec<Key> = Vec::new();
        for (i, g) in m.goals.iter().enumerate() {
            let asked = only.is_none_or(|o| o.contains(&(i + 1)));
            if let Some(k) = g.key().filter(|k| asked && !keys.contains(k)) {
                keys.push(k);
            }
        }
        // What others build on comes first.
        let order = ["motion", "heat", "stress", "shake", "buckle", "flow"];
        keys.sort_by_key(|k| order.iter().position(|o| *o == k.test));
        lock(&self.state).total = keys.len();
        let mut fresh = Fresh::new();
        for (i, key) in keys.iter().enumerate() {
            if self.mine(stop) {
                let mut s = lock(&self.state);
                (s.done, s.doing, s.progress, s.lab) = (i, key.test, 0.0, None);
            }
            let found = crate::api::guard(|| self.find(m, key, printing, &mut fresh, stop));
            if stop.load(Ordering::Relaxed) || !self.mine(stop) {
                return Err(STOPPED.into());
            }
            let mut s = lock(&self.state);
            // One answer for each test, and none of goals that are gone.
            let live = |k: &Key| m.goals.iter().any(|g| g.key().as_ref() == Some(k));
            s.ran.retain(|r| r.key != *key && live(&r.key));
            s.ran.push(Ran {
                key: key.clone(),
                of: m.clone(),
                printing: printing.into(),
                found,
            });
            s.rev += 1;
        }
        Ok(())
    }

    fn mine(&self, stop: &Arc<AtomicBool>) -> bool {
        Arc::ptr_eq(stop, &lock(&self.stop))
    }

    /// Run a test in the lab, unless its last run there was this very one.
    #[allow(clippy::too_many_arguments)]
    fn lab(
        &self,
        m: &Arc<Model>,
        kind: &'static str,
        ask: &Value,
        printing: &str,
        fresh: &mut Fresh,
        stop: &Arc<AtomicBool>,
        (from, share): (f32, f32),
    ) -> Result<Value, String> {
        if fresh.get(kind) != Some(ask) {
            fresh.remove(kind);
            *lock(self.lab.switch(kind)?) = stop.clone();
            if self.mine(stop) {
                lock(&self.state).lab = Some((kind, from, share));
            }
            let r = self.lab.run(kind, m, ask, printing, stop);
            if self.mine(stop) {
                let mut s = lock(&self.state);
                (s.lab, s.progress) = (None, from + share);
            }
            r?;
            fresh.insert(kind, ask.clone());
        }
        self.lab.report(kind)
    }

    fn find(
        &self,
        m: &Arc<Model>,
        key: &Key,
        printing: &str,
        fresh: &mut Fresh,
        stop: &Arc<AtomicBool>,
    ) -> Result<Found, String> {
        // What its loads or its warmth come from.
        let mut from = 0.0;
        if !key.ask["moment"].is_null() {
            self.lab(m, "motion", &json!({}), printing, fresh, stop, (0.0, 0.2))?;
            from = 0.2;
        }
        if let Some(warm) = &key.warm {
            self.lab(m, "heat", warm, printing, fresh, stop, (from, 0.2))?;
            from += 0.2;
        }
        let rest = 1.0 - from;
        match key.test {
            "stress" => self.strain(m, &key.ask, printing, stop, (from, rest)),
            "heat" => self
                .lab(m, "heat", &key.ask, printing, fresh, stop, (from, rest))
                .map(|r| Found {
                    shown: self.lab.shown("heat").map(|f| (f, places(&r))),
                    whole: r.clone(),
                    ..warmed(&r, &key.ask)
                }),
            "motion" => self
                .lab(m, "motion", &key.ask, printing, fresh, stop, (from, rest))
                .map(|r| Found {
                    whole: r.clone(),
                    ..moved(&r)
                }),
            "flow" => {
                let s = Wind::read(&key.ask)?.settings(&m.mesh);
                let tell = |p: f32, _: Option<cfd::Field>, _: &[[f32; 2]]| {
                    if self.mine(stop) {
                        lock(&self.state).progress = p;
                    }
                };
                simulate::blow(m, &s, &simulate::Blow::default(), stop, &tell).map(|r| Found {
                    whole: json!(r.0),
                    ..blown(&r.0)
                })
            }
            kind => self.twice(m, kind, &key.ask, printing, fresh, stop, (from, rest)),
        }
    }

    /// The stress check on three grids, which tells how far off it may be.
    fn strain(
        &self,
        m: &Arc<Model>,
        ask: &Value,
        printing: &str,
        stop: &Arc<AtomicBool>,
        (from, share): (f32, f32),
    ) -> Result<Found, String> {
        let ask: stressdata::Ask =
            serde_json::from_value(ask.clone()).map_err(|e| e.to_string())?;
        let mut job = stressdata::job(m, &ask, printing)?;
        self.lab.moving_loads(m, &ask, &mut job)?;
        let warm = self.lab.warmth(m, &ask, &job)?;
        let options = stress::Options {
            wind: None,
            heat: warm.as_ref().map(simulate::Warmth::on),
        };
        let tell = |p: f32| {
            if self.mine(stop) {
                lock(&self.state).progress = from + share * p;
            }
        };
        let r = match stress::grid_study(&job.mesh, &job.settings, &options, stop, &tell) {
            // A coarser grid may fail where the one asked for does not.
            Err(_) if !stop.load(Ordering::Relaxed) => {
                stress::run_with(&job.mesh, &job.settings, &options, stop, &tell)?
            }
            r => r?,
        };
        let (r, field) = r;
        let mut found = strained(&r, &job);
        found.whole = json!(r);
        found.whole["withheld"] = json!(stressdata::withheld(&r, &job));
        found.whole["notes"] = json!([&job.careful[..], &job.notes, &r.notes].concat());
        found.whole["material"] = json!(job.settings.material.name);
        found.shown = Some((Arc::new(stressdata::shown(&field)), job.parts.clone()));
        Ok(found)
    }

    /// Vibration and folding have no grid study of their own: a coarser run
    /// beside the real one tells how far off that may be.
    #[allow(clippy::too_many_arguments)]
    fn twice(
        &self,
        m: &Arc<Model>,
        kind: &'static str,
        ask: &Value,
        printing: &str,
        fresh: &mut Fresh,
        stop: &Arc<AtomicBool>,
        (from, share): (f32, f32),
    ) -> Result<Found, String> {
        let (report, name, figure) = match kind {
            "shake" => ("modes", "hz", "ringing"),
            _ => ("buckling", "factor", "folding"),
        };
        let value = |r: &Value| match kind {
            "shake" => r[report][name][0].as_f64(),
            _ => r[report][name].as_f64(),
        };
        let cells = |detail: &str| {
            let mut a = ask.clone();
            a["detail"] = json!(detail);
            let a: stressdata::Ask = serde_json::from_value(a).ok()?;
            Some(f64::from(
                stressdata::job(m, &a, printing).ok()?.settings.cells,
            ))
        };
        let detail = match ask["detail"].as_str() {
            None | Some("") => "normal",
            Some(d) => d,
        };
        let coarser = match detail {
            "fine" => Some("normal"),
            "normal" => Some("quick"),
            _ => None,
        };
        let ratio = coarser.and_then(|c| Some((c, cells(detail)? / cells(c)?)));
        // Thin parts get the same cells either way, and then it tells nothing.
        let (mut rough, mut done) = (None, 0.0);
        if let Some((c, r)) = ratio.filter(|r| r.1 > 1.2) {
            done = 0.2;
            let at = (from, share * done);
            let coarse = self.lab(m, kind, &ask_at(ask, kind, c), printing, fresh, stop, at);
            rough = coarse.ok().and_then(|v| value(&v)).map(|v| (v, r));
            if stop.load(Ordering::Relaxed) {
                return Err(STOPPED.into());
            }
        }
        let place = (from + share * done, share * (1.0 - done));
        let r = self.lab(
            m,
            kind,
            &ask_at(ask, kind, detail),
            printing,
            fresh,
            stop,
            place,
        )?;
        let held = list(&r[report]["withheld"]);
        let read = if let Some(w) = why(&held, name) {
            Err(w.into())
        } else {
            let v = value(&r).ok_or("the test found no such figure")?;
            // Stiffness goes into the speed it rings at by its root.
            let blind = if kind == "shake" { BLIND / 2.0 } else { BLIND };
            // Closing in with the size of the cells, with Roache's margin.
            let share = rough.map_or(blind, |(c, r)| {
                (1.25 * (v - c).abs() / v.abs().max(1e-9) / (r - 1.0)).max(LEAST)
            });
            let guess = list(&r["careful"]);
            // For a margin all of them, with the share they may be off by.
            if ask["count"].is_u64() {
                let all = r[report][name].as_array().into_iter().flatten();
                let all: Vec<f64> = all.filter_map(Value::as_f64).collect();
                let read = Ok(Reading {
                    value: all,
                    error: share,
                    doubt: (!guess.is_empty()).then(|| guess.join(" ")),
                    place: String::new(),
                });
                let notes = list(&r[report]["notes"]);
                return Ok(Found {
                    figures: BTreeMap::from([(MARGIN, read)]),
                    notes,
                    whole: r,
                    shown: None,
                });
            }
            Ok(Reading {
                value: vec![v],
                error: v.abs() * share,
                doubt: (!guess.is_empty()).then(|| guess.join(" ")),
                place: String::new(),
            })
        };
        let mut notes = list(&r[report]["notes"]);
        notes.insert(0, match kind {
            "shake" => "Real holds give a little, so a real part rings somewhat lower.",
            _ => "This is for a perfectly straight part pushed perfectly straight. Real ones fold sooner.",
        }.into());
        Ok(Found {
            figures: BTreeMap::from([(figure, read)]),
            notes,
            whole: r,
            shown: None,
        })
    }

    /// Check what an agent asks for and tell it how all goals stand.
    pub fn answer(
        &self,
        m: &Arc<Model>,
        printing: &str,
        ask: &str,
        stop: &Arc<AtomicBool>,
    ) -> Result<String, String> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Ask {
            only: Option<Vec<usize>>,
        }
        let a: Ask =
            serde_json::from_str(ask).map_err(|e| format!("those settings are not right: {e}"))?;
        self.run(m, printing, a.only.as_deref(), stop)?;
        Ok(told(&self.list(m, printing), true))
    }
}

type Fresh = BTreeMap<&'static str, Value>;

/// A vibration or folding ask at another detail, for the lowest answer only.
fn ask_at(ask: &Value, kind: &str, detail: &str) -> Value {
    let mut a = ask.clone();
    a["detail"] = json!(detail);
    if kind == "shake" && a["count"].is_null() {
        a["count"] = json!(1);
    }
    a
}

/// How many stand how, then a line for each.
pub fn told(all: &[Verdict], notes: bool) -> String {
    let mut s = format!("{}.", count(all));
    for v in all {
        s.push('\n');
        s.push_str(&v.says());
        for n in v.notes.iter().filter(|_| notes) {
            s.push_str("\n   - ");
            s.push_str(n);
        }
    }
    s
}

pub(crate) fn count(all: &[Verdict]) -> String {
    let sure = (all.iter()).filter(|v| v.state == Standing::Pass && !v.close);
    let mut s = format!("{} of {} goals met", sure.count(), all.len());
    let close = |v: &&Verdict| v.state == Standing::Pass && v.close;
    let rest = [
        (all.iter().filter(close).count(), "too close to be sure"),
        (tally(all, Standing::Fail), "not met"),
        (tally(all, Standing::Unknown), "unknown"),
        (tally(all, Standing::Stale), "out of date"),
        (tally(all, Standing::Unchecked), "not checked"),
    ];
    for (n, what) in rest.iter().filter(|r| r.0 > 0) {
        s.push_str(&format!(", {n} {what}"));
    }
    s
}
fn tally(all: &[Verdict], s: Standing) -> usize {
    all.iter().filter(|v| v.state == s).count()
}

/// What a person must hear at the end of an agent's work, whatever it says
/// itself: goals that changed, and goals that are not clearly met.
pub fn closing(changed: &[String], all: &[Verdict]) -> Option<String> {
    let open: Vec<_> = (all.iter())
        .filter(|v| v.state != Standing::Pass || v.close)
        .map(Verdict::says)
        .collect();
    let mut s = Vec::new();
    if !changed.is_empty() {
        s.push(format!(
            "Goals you had were changed:\n{}",
            changed.join("\n")
        ));
    }
    if !open.is_empty() {
        s.push(format!("{}:\n{}", count(all), open.join("\n")));
    }
    (!s.is_empty()).then(|| s.join("\n\n"))
}

fn sentence(s: &str) -> String {
    let mut c = s.chars();
    let first: String = c
        .next()
        .map(|f| f.to_uppercase().collect())
        .unwrap_or_default();
    let end = if s.ends_with(['.', '!', '?']) {
        ""
    } else {
        "."
    };
    format!("{first}{}{end}", c.as_str())
}
fn lower(s: &str) -> String {
    if s.starts_with("No ") || s.starts_with("Over ") {
        s.to_lowercase()
    } else {
        s.into()
    }
}
