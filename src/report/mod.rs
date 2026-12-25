//! A report of a design, from one button: what it is, what it must do and
//! whether it does, every test with its settings, its mesh and what was held
//! back, what is taken for granted, where the material figures are from, and
//! all it takes to run it again. As a web page in one file, or a PDF.
//!
//! It only tells what is known of the model as it stands. A test done on an
//! earlier shape is named and left out, and so is one that was never run. No
//! figure is worked out here: each comes from the test that found it.
use crate::goals::{Standing, Verdict, count, trimmed};
use crate::materials::{Card, KEYS};
use crate::raster::{self, Image};
use crate::script::Model;
use crate::simulate::{few, why};
use crate::stressdata::Shown;
use crate::{inspect, materials, print};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

mod html;
pub(crate) use html::base64;
mod pdf;
pub mod picture;
#[cfg(test)]
mod tests;

/// What a person writes on it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Paper {
    pub title: String,
    pub by: String,
    /// Who it is for.
    pub to: String,
    pub notes: String,
    /// The date, as the person writes dates.
    pub when: String,
    /// US letter instead of A4.
    pub letter: bool,
    /// Lengths in inches beside millimetres.
    pub inches: bool,
}

/// One test, as it was last run.
pub struct Ran {
    /// "stress", "flow", or a kind of the lab.
    pub kind: String,
    pub running: bool,
    /// Whether it was run on the model as it stands.
    pub fits: bool,
    pub error: Option<String>,
    /// Null when it never ran.
    pub report: Value,
    pub ask: Value,
    /// What was tested, in words.
    pub what: String,
    /// What it found over the part, and which parts those are.
    pub shown: Option<(Arc<Shown>, Vec<usize>)>,
    /// The goals it was run for, when it was not run by hand.
    pub goals: Vec<String>,
}

/// All a report is made from.
pub struct Have<'a> {
    pub model: &'a Arc<Model>,
    pub script: &'a str,
    /// The material chosen for printing.
    pub printing: &'a str,
    pub goals: Vec<Verdict>,
    pub tests: Vec<Ran>,
}

/// One piece of the page.
pub enum Block {
    Heading(String),
    Under(String),
    Text(String),
    /// The word up front, and how good it is: "good", "warn", "bad" or "".
    Verdict(&'static str, String),
    List(Vec<String>),
    /// The share of the width each column gets, its head, and its rows.
    Table(Vec<f64>, Vec<&'static str>, Vec<Vec<String>>),
    Picture(Image, String),
    Code(String),
}
use Block::*;

pub struct Doc {
    pub title: String,
    /// Under the title: for whom, by whom, when.
    pub about: Vec<(&'static str, String)>,
    pub blocks: Vec<Block>,
    pub letter: bool,
    /// Files to run it again, for the page: name and what is in it.
    pub files: Vec<(String, String)>,
}
impl Doc {
    pub fn html(&self) -> String {
        html::page(self)
    }
    /// The PDF, and whether some letters are not in its fonts.
    pub fn pdf(&self) -> (Vec<u8>, bool) {
        pdf::write(self)
    }
}

/// Today in UTC, where the window gave no date.
fn today() -> String {
    // Days to a date (Howard Hinnant, "chrono-compatible low-level date
    // algorithms").
    let z = (crate::api::now_ms() / 86_400_000) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y}-{m:02}-{:02}", doy - (153 * mp + 2) / 5 + 1)
}

/// A short mark that is the same for the same script (FNV-1a), to tell
/// whether two reports are about one version.
pub fn mark(script: &str) -> String {
    let h = script
        .trim()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{:08x}", h >> 32)
}

fn number(v: f64) -> String {
    let s = trimmed(few(v));
    if v.abs() < 1e5 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return s;
    }
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}
fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}
fn list(v: &Value) -> Vec<String> {
    let all = v.as_array().into_iter().flatten();
    all.filter_map(|v| v.as_str().map(String::from)).collect()
}

/// A test's name, and what it takes for granted.
fn about(kind: &str) -> (&'static str, &'static [&'static str]) {
    match kind {
        "stress" => (
            "Strength",
            &[
                "The part is solid, one piece, and the same all through. Joints between parts are taken as one with them.",
                "It gives in proportion to its load and moves little beside its size. Past its yield it is not followed.",
                "The holds do not give at all, and the load is steady.",
            ],
        ),
        "heat" => (
            "Heat",
            &[
                "The part is solid and its parts touch without a gap.",
                "What air or water takes away is a middling figure along each surface, easily a third out. The flow itself is not worked out.",
            ],
        ),
        "shake" => (
            "Vibration",
            &[
                "Nothing damps it, so it says at which speeds the part rings and not how hard.",
                "The holds do not give at all. Real ones do, so a real part rings somewhat lower.",
            ],
        ),
        "buckle" => (
            "Folding",
            &[
                "The part is perfectly straight and pushed perfectly straight. Real ones fold sooner, thin shells at a quarter to a half of the load.",
            ],
        ),
        "motion" => (
            "Movement",
            &[
                "The parts do not bend. Contact is looked at picture by picture, so quick or thin parts could slip through each other between two.",
            ],
        ),
        "flow" => (
            "Airflow",
            &[
                "The wind is even and steady, and the surface is smooth.",
                "The drag was held against experiments: the notes say how close a body like this came.",
            ],
        ),
        "gas" => (
            "Fast gas",
            &["The gas does not rub along the walls unless the notes say so."],
        ),
        _ => (
            "Engine",
            &["It is a sum over whole stages, not a test of the shape."],
        ),
    }
}

/// The figures a report has at its top, by its own names: said, and in what.
const NAMES: &[(&str, &str, &str)] = &[
    ("max_stress_mpa", "Highest stress (von Mises)", "MPa"),
    ("max_move_mm", "Furthest it moves", "mm"),
    ("safety", "Safety factor against yield", ""),
    ("max_c", "Hottest spot", "°C"),
    ("min_c", "Coldest spot", "°C"),
    ("in_w", "Heat put in", "W"),
    ("out_w", "Heat that leaves", "W"),
    ("drag_n", "Drag", "N"),
    ("lift_n", "Lift", "N"),
    ("side_n", "Side force", "N"),
    ("cd", "Drag coefficient", ""),
    ("cl", "Lift coefficient", ""),
    ("frontal_area_mm2", "Frontal area", "mm²"),
    ("reynolds", "Reynolds number", ""),
    ("shedding_hz", "Beat of the wake", "Hz"),
    ("mach_max", "Highest Mach number", ""),
    ("exit_mach", "Mach number at the exit", ""),
    ("exit_temperature_k", "Temperature at the exit", "K"),
    ("mass_flow_kg_s", "Mass flow", "kg/s"),
    ("thrust_n", "Thrust", "N"),
    ("isp_s", "Specific impulse", "s"),
    ("power_w", "Power", "W"),
    ("energy_drift", "Energy lost or won by the sums", ""),
];
/// The reason a figure is withheld may be filed under another name.
fn filed(key: &str) -> &str {
    match key {
        "drag_n" => "cd",
        "lift_n" => "cl",
        "side_n" => "cs",
        k => k,
    }
}

fn figures(t: &Ran, inches: bool) -> Vec<Vec<String>> {
    let r = &t.report;
    let mut out = Vec::new();
    let mut put =
        |held: &[String], key: &str, name: &str, unit: &str, v: Option<f64>, off: Option<f64>| {
            let said = match (why(held, filed(key)), v) {
                (Some(w), _) => ("Withheld".into(), cap(w)),
                (None, Some(v)) => {
                    let mut s = format!("{} {unit}", number(v)).trim_end().to_string();
                    if key == "safety" && v >= 1000.0 {
                        s = "Over 1000".into();
                    }
                    if unit == "mm" && inches {
                        s.push_str(&format!(" ({} in)", number(v / 25.4)));
                    }
                    let off = off.map_or(String::new(), |o| {
                        format!(
                            "Within about {}% for the size of its cells",
                            number(o.max(3.0))
                        )
                    });
                    (s, off)
                }
                _ => return,
            };
            out.push(vec![name.to_string(), said.0, said.1]);
        };
    let held = list(&r["withheld"]);
    for (key, name, unit) in NAMES {
        let off = match *key {
            "max_stress_mpa" | "safety" => r["stress_error"].as_f64(),
            "max_move_mm" => r["move_error"].as_f64(),
            _ => None,
        };
        put(&held, key, name, unit, r[*key].as_f64(), off);
    }
    if t.kind == "shake" {
        let held = list(&r["modes"]["withheld"]);
        let all: Vec<f64> = (r["modes"]["hz"].as_array().into_iter().flatten())
            .filter_map(Value::as_f64)
            .collect();
        if all.is_empty() || why(&held, "hz").is_some() {
            put(&held, "hz", "Rings at", "Hz", None, None);
        }
        for (i, hz) in all
            .iter()
            .enumerate()
            .filter(|_| why(&held, "hz").is_none())
        {
            put(
                &held,
                "hz",
                &format!("Rings at, {}", i + 1),
                "Hz",
                Some(*hz),
                None,
            );
        }
    }
    if t.kind == "buckle" {
        let b = &r["buckling"];
        let v = b["factor"].as_f64();
        put(
            &list(&b["withheld"]),
            "factor",
            "Folds at, times this load",
            "",
            v,
            None,
        );
    }
    if t.kind == "motion" {
        let hits = r["hits"].as_array().map_or(0, Vec::len);
        let v = Some(hits as f64);
        put(&held, "hits", "Parts that run into each other", "", v, None);
    }
    out
}

/// How fine the sums were, in a line.
fn mesh(r: &Value) -> Option<String> {
    let grid: Vec<u64> = r["grid"]
        .as_array()?
        .iter()
        .filter_map(Value::as_u64)
        .collect();
    let [x, y, z] = grid[..] else { return None };
    let mut s = format!("{x} x {y} x {z} cells");
    if let Some(c) = r["cell_mm"].as_f64() {
        s.push_str(&format!(" of {} mm", number(c)));
    }
    if let Some(n) = r["steps"].as_u64() {
        s.push_str(&format!(", {n} steps"));
    }
    if let Some(ok) = r["settled"].as_bool() {
        s.push_str(if ok { ", settled" } else { ", NOT settled" });
    }
    Some(s + ".")
}

/// The settings of a test, one a row: what a person can read without knowing
/// how the app writes them.
fn settings(ask: &Value) -> Vec<Vec<String>> {
    fn say(v: &Value) -> String {
        match v {
            Value::String(s) => s.clone(),
            Value::Bool(b) => if *b { "yes" } else { "no" }.into(),
            Value::Number(n) => n
                .as_f64()
                .map_or(n.to_string(), |v| trimmed(format!("{v:.4}"))),
            Value::Array(l) if l.iter().all(Value::is_number) => {
                format!("({})", l.iter().map(say).collect::<Vec<_>>().join(", "))
            }
            Value::Array(l) => l.iter().map(say).collect::<Vec<_>>().join("; "),
            Value::Object(o) => {
                let one = |(k, v): (&String, &Value)| match v {
                    Value::Object(_) => format!("{} {}", k.replace('_', " "), say(v)),
                    _ => format!("{} {}", k.replace('_', " "), say(v)),
                };
                let kept = o.iter().filter(|(_, v)| !empty(v));
                kept.map(one).collect::<Vec<_>>().join(", ")
            }
            Value::Null => "none".into(),
        }
    }
    fn empty(v: &Value) -> bool {
        v.is_null() || v == "" || v == &json!([]) || v == &json!(false)
    }
    let all = ask.as_object().into_iter().flatten();
    all.filter(|(_, v)| !empty(v))
        .map(|(k, v)| vec![cap(&k.replace('_', " ")), say(v)])
        .collect()
}

fn whole(m: &Model, printing: &str, inches: bool) -> Vec<Vec<String>> {
    let p = m.printed();
    let (lo, hi) = p.mesh.bounds();
    let size = [0, 1, 2].map(|k| f64::from(hi[k] - lo[k]));
    let join = |by: f64| size.map(|v| trimmed(format!("{:.3}", v / by))).join(" x ");
    let mut said = format!("{} mm", join(1.0));
    if inches {
        said.push_str(&format!(" ({} in)", join(25.4)));
    }
    let mut out = vec![
        vec!["Size".into(), said],
        vec![
            "Volume".into(),
            format!("{} cm³", number(p.solid.volume() / 1000.0)),
        ],
    ];
    let grams: f64 = (p.parts.iter())
        .map(|q| {
            let known = crate::engineering::material(&q.material);
            let d = known.map_or_else(|| print::material(printing).density, |k| k.density);
            q.mesh.volume().abs() / 1000.0 * d
        })
        .sum();
    out.push(vec!["Weight, solid".into(), format!("{} g", number(grams))]);
    let aids: Vec<_> = (m.parts.iter().filter(|q| q.aid))
        .map(|q| q.name.as_str())
        .collect();
    if !aids.is_empty() && p.parts.len() < m.parts.len() {
        out.push(vec![
            "Not counted, bought or a stand-in".into(),
            aids.join(", "),
        ]);
    }
    out
}

fn stuff(c: &Card) -> Vec<Vec<String>> {
    let one = |k: &materials::Key| {
        let f = c.figures.get(k.key)?;
        let spread = match (f.low, f.high) {
            (Some(l), Some(h)) => format!("{} to {}", number(l), number(h)),
            (Some(l), None) if l < f.value => format!("{} or more", number(l)),
            (None, Some(h)) if h > f.value => format!("up to {}", number(h)),
            _ => "not known".into(),
        };
        Some(vec![
            k.label.to_string(),
            format!("{} {}", number(f.value), k.unit).trim_end().into(),
            spread,
            f.source.clone(),
        ])
    };
    KEYS.iter().filter_map(one).collect()
}

/// Everything about the design as it stands.
pub fn make(h: &Have, p: &Paper) -> Doc {
    let m = h.model;
    let mut b = Vec::new();
    let title = Some(p.title.trim()).filter(|t| !t.is_empty());
    let mut about_it: Vec<(&'static str, String)> = vec![];
    for (k, v) in [("For", &p.to), ("By", &p.by)] {
        if !v.trim().is_empty() {
            about_it.push((k, v.trim().into()));
        }
    }
    let when = Some(p.when.trim()).filter(|w| !w.is_empty());
    about_it.push(("Date", when.map_or_else(today, String::from)));
    about_it.push(("Version", mark(h.script)));

    // ---- in short
    b.push(Heading("In short".into()));
    if h.goals.is_empty() {
        b.push(Text("This design has no goals written down, so this report says what was found and not whether it is enough.".into()));
    } else {
        let all = h.goals.iter();
        let met = |v: &Verdict| v.state == Standing::Pass && !v.close;
        let level = if h.goals.iter().all(met) {
            "good"
        } else if all.clone().any(|v| v.state == Standing::Fail) {
            "bad"
        } else {
            "warn"
        };
        b.push(Verdict(level, format!("{}.", count(&h.goals))));
    }
    if !p.notes.trim().is_empty() {
        b.push(Text(p.notes.trim().into()));
    }
    b.push(Picture(
        raster::sheet(&m.parts, &m.mesh, 520),
        "From the front left above, from the front, from the right and from the top.".into(),
    ));
    b.push(Table(
        vec![0.32, 0.68],
        vec![],
        whole(m, h.printing, p.inches),
    ));
    if m.parts.len() > 1 {
        let facts = inspect::facts(m);
        let rows = facts.parts.iter().zip(&m.parts).map(|(f, q)| {
            let size = [0, 1, 2].map(|k| trimmed(format!("{:.2}", f.hi[k] - f.lo[k])));
            let made = if f.material.is_empty() {
                format!("{}, chosen for printing", h.printing)
            } else {
                f.material.clone()
            };
            let made = if q.aid && f.material.is_empty() {
                "not made here".into()
            } else {
                made
            };
            vec![f.name.clone(), size.join(" x "), made]
        });
        b.push(Under("Parts".into()));
        b.push(Table(
            vec![0.34, 0.3, 0.36],
            vec!["Part", "Size, mm", "Made of"],
            rows.collect(),
        ));
    }

    // ---- goals
    if !h.goals.is_empty() {
        b.push(Heading("What it must do".into()));
        let rows = h.goals.iter().map(|v| {
            let state = match (v.state, v.close) {
                (Standing::Pass, false) => "Met",
                (Standing::Pass, true) => "Too close to be sure",
                (Standing::Fail, _) => "Not met",
                (Standing::Unknown, _) => "Not known",
                (Standing::Stale, _) => "Out of date",
                (Standing::Unchecked, _) => "Not checked",
            };
            let name = if v.title.starts_with(&v.limit) {
                v.title.clone()
            } else {
                format!("{} ({})", v.title, v.limit)
            };
            let figure = if v.state == Standing::Stale {
                ""
            } else {
                &v.figure
            };
            vec![name, state.into(), figure.into(), v.why.clone()]
        });
        b.push(Table(
            vec![0.3, 0.14, 0.14, 0.42],
            vec!["Goal", "", "Found", "Why"],
            rows.collect(),
        ));
        // Those of a test are with the test, further down.
        let mut notes: Vec<String> = Vec::new();
        for n in h
            .goals
            .iter()
            .filter(|v| v.test.is_none())
            .flat_map(|v| &v.notes)
        {
            if !notes.contains(n) {
                notes.push(n.clone());
            }
        }
        if !notes.is_empty() {
            b.push(Under("How these were measured".into()));
            b.push(List(notes));
        }
    }

    // ---- tests
    b.push(Heading("Tests".into()));
    let shown = |t: &&Ran| t.fits && !t.running && t.error.is_none() && !t.report.is_null();
    if !h.tests.iter().any(|t| shown(&t)) {
        b.push(Text(
            if h.goals.iter().any(|v| {
                v.test.is_some() && v.state != Standing::Unchecked && v.state != Standing::Stale
            }) {
                "No test that ran to its end is about this version."
            } else {
                "No test was run on this version."
            }
            .into(),
        ));
    }
    for t in h.tests.iter().filter(shown) {
        let (name, _) = about(&t.kind);
        b.push(Under(if t.what.is_empty() {
            name.into()
        } else {
            format!("{name}: {}", t.what)
        }));
        if !t.goals.is_empty() {
            b.push(Text(format!("Run for: {}.", t.goals.join("; "))));
        }
        let r = &t.report;
        let rows = figures(t, p.inches);
        if rows.is_empty() {
            b.push(Text(
                "This test gives no single figures. Its settings and notes are below.".into(),
            ));
        } else {
            b.push(Table(
                vec![0.36, 0.24, 0.4],
                vec!["Figure", "Found", ""],
                rows,
            ));
        }
        let held = list(&r["withheld"]);
        let (key, unit) = if t.kind == "heat" {
            ("max_c", "°C")
        } else {
            ("max_stress_mpa", "MPa")
        };
        if let (Some((f, parts)), None, Some(top)) = (&t.shown, why(&held, key), r[key].as_f64()) {
            let low = if t.kind == "heat" {
                r["min_c"].as_f64().unwrap_or(0.0)
            } else {
                0.0
            };
            let all: Vec<_> = parts
                .iter()
                .filter_map(|i| Some(&m.parts.get(*i)?.mesh))
                .collect();
            let what = if t.kind == "heat" {
                "Temperature"
            } else {
                "Stress"
            };
            b.push(Picture(
                picture::paint(&all, f, (low as f32, top as f32), 520),
                format!(
                    "{what} on the surface, from {} {unit} in blue to {} {unit} in red.",
                    number(low),
                    number(top)
                ),
            ));
        }
        b.push(Table(vec![0.24, 0.76], vec!["Setting", ""], {
            let mut l = settings(&t.ask);
            if let Some(s) = mesh(r) {
                l.push(vec!["Mesh".into(), s]);
            }
            l
        }));
        let notes = [&r["notes"], &r["modes"]["notes"], &r["buckling"]["notes"]]
            .into_iter()
            .flat_map(list)
            .collect::<Vec<_>>();
        if !notes.is_empty() {
            b.push(List(notes));
        }
    }
    let mut open: Vec<String> = Vec::new();
    let mut never: Vec<&str> = Vec::new();
    for t in &h.tests {
        let name = about(&t.kind).0;
        // The same kind of test was run for a goal.
        let done = h.tests.iter().any(|o| o.kind == t.kind && shown(&o));
        if t.running {
            open.push(format!("{name}: still at work when this was written."));
        } else if let Some(e) = &t.error {
            open.push(format!("{name}: it stopped with \"{e}\""));
        } else if t.report.is_null() {
            if !done && !never.contains(&name) {
                never.push(name);
            }
        } else if !t.fits {
            open.push(format!(
                "{name}: run on an earlier version. The design has changed since, so its figures are left out."
            ));
        }
    }
    if !never.is_empty() {
        open.push(format!(
            "Never run on this design: {}.",
            never.join(", ").to_lowercase()
        ));
    }
    if !open.is_empty() {
        b.push(Under("Not in this report".into()));
        b.push(List(open));
    }

    // ---- taken for granted
    let mut kinds: Vec<&str> = h
        .tests
        .iter()
        .filter(shown)
        .map(|t| t.kind.as_str())
        .collect();
    for v in &h.goals {
        if let (Some(t), false) = (
            v.test,
            v.state == Standing::Unchecked || v.state == Standing::Stale,
        ) && !kinds.contains(&t)
        {
            kinds.push(t);
        }
    }
    b.push(Heading("Taken for granted".into()));
    let mut l = vec![
        "The shape is as drawn: no tolerances, no wear and no flaws in the material.".to_string(),
        "Weights and prices are for solid parts of the material named, unless it says otherwise."
            .into(),
    ];
    for k in &kinds {
        let (name, all) = about(k);
        l.extend(all.iter().map(|s| format!("{name}: {s}")));
    }
    b.push(List(l));
    b.push(Text(
        "A calculation is no proof. Test a real part before anyone's safety rests on it.".into(),
    ));

    // ---- materials
    let mut names: Vec<String> = Vec::new();
    let given = h
        .tests
        .iter()
        .filter(shown)
        .map(|t| t.ask["material"].as_str().unwrap_or(""));
    let asked = m
        .goals
        .iter()
        .map(|g| g.ask["material"].as_str().unwrap_or(""));
    let plain = m.parts.iter().any(|q| q.material.is_empty() && !q.aid);
    for n in (m.parts.iter().map(|q| q.material.as_str()))
        .chain(given)
        .chain(asked)
        .chain(plain.then_some(h.printing))
    {
        if let Some(k) = crate::engineering::material(n)
            && !names.iter().any(|o| o == k.name)
        {
            names.push(k.name.into());
        }
    }
    let cards: Vec<Card> = names.iter().filter_map(|n| materials::sheet(n)).collect();
    if !cards.is_empty() {
        b.push(Heading("Materials".into()));
        b.push(Text("Typical figures at room temperature. A test uses the figure, not its spread, so hold the spread against the margin that is left.".into()));
    }
    for c in &cards {
        b.push(Under(if c.own {
            format!("{}, the maker's own entry", c.name)
        } else {
            c.name.clone()
        }));
        if !c.note.is_empty() {
            b.push(Text(c.note.clone()));
        }
        b.push(Table(
            vec![0.25, 0.17, 0.17, 0.41],
            vec!["Figure", "Typical", "Spread", "Source"],
            stuff(c),
        ));
    }

    // ---- again
    let version = env!("CARGO_PKG_VERSION");
    b.push(Heading("To run it again".into()));
    b.push(Text(format!(
        "Made with Tessel {version}, free and open source. Open the script below in it, set the sizes if they differ, and give each test its settings. The mark {} is the same for the same script.",
        mark(h.script)
    )));
    if !m.params.is_empty() {
        let rows = m
            .params
            .iter()
            .map(|q| vec![q.name.clone(), trimmed(format!("{:.4}", q.value))]);
        b.push(Table(vec![0.5, 0.5], vec!["Size", "Value"], rows.collect()));
    }
    let tests: Vec<Value> = (h.tests.iter().filter(shown))
        .map(|t| json!({"test": t.kind, "settings": t.ask, "goals": t.goals}))
        .collect();
    let own: Vec<&Card> = cards.iter().filter(|c| c.own).collect();
    let again = json!({
        "tessel": version, "version": mark(h.script), "printing_material": h.printing,
        "sizes": m.params.iter().map(|q| (q.name.clone(), json!(q.value))).collect::<serde_json::Map<_, _>>(),
        "tests": tests, "own_materials": own,
    });
    let again = tidy(&again, 0);
    b.push(Under("Script".into()));
    b.push(Code(h.script.trim_end().into()));
    b.push(Under("Settings".into()));
    b.push(Code(again.clone()));

    Doc {
        title: title.unwrap_or("Design report").into(),
        about: about_it,
        blocks: b,
        letter: p.letter,
        files: vec![
            ("design.rhai".into(), h.script.into()),
            ("settings.json".into(), again),
        ],
    }
}

/// JSON to read and to paste: what fits on a line stays on one, so a point is
/// not spread over five.
fn tidy(v: &Value, depth: usize) -> String {
    let flat = v.to_string();
    if flat.len() + 2 * depth <= 80 {
        return flat;
    }
    let (pad, end) = ("  ".repeat(depth + 1), "  ".repeat(depth));
    match v {
        Value::Array(l) => {
            let l: Vec<_> = l
                .iter()
                .map(|v| format!("{pad}{}", tidy(v, depth + 1)))
                .collect();
            format!("[\n{}\n{end}]", l.join(",\n"))
        }
        Value::Object(o) => {
            let l: Vec<_> = o
                .iter()
                .map(|(k, v)| format!("{pad}{}: {}", json!(k), tidy(v, depth + 1)))
                .collect();
            format!("{{\n{}\n{end}}}", l.join(",\n"))
        }
        _ => flat,
    }
}

/// What the window asks for: "report_page" gives the page to look at, and
/// "report_save" writes it, as "html" or "pdf".
pub fn call(name: &str, a: &Value, h: &Have) -> Result<Value, String> {
    let paper: Paper = serde_json::from_value(a["paper"].clone())
        .map_err(|e| format!("That report is not right: {e}"))?;
    let doc = make(h, &paper);
    match name {
        "report_page" => Ok(json!({"html": doc.html(), "lost": doc.pdf().1})),
        "report_save" => {
            let to = a["path"]
                .as_str()
                .ok_or("There is no place to save it to.")?;
            let (data, lost) = match a["kind"].as_str() {
                Some("pdf") => doc.pdf(),
                Some("html") => (doc.html().into_bytes(), false),
                _ => return Err("A report is html or pdf.".into()),
            };
            crate::api::write(std::path::Path::new(to), &data)?;
            Ok(json!({"path": to, "lost": lost}))
        }
        _ => Err(format!("unknown call {name}")),
    }
}
