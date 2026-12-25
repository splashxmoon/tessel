//! Can a shop make it? Reads the finished solid the way someone quoting the
//! job would, and says what they would object to: milled, turned, bent from
//! sheet, cut from plate, or printed.
//!
//! Every limit is a constant with the guide it comes from beside it, read on
//! 24 December 2026. The guides are shops' general advice. A given shop may do
//! better or worse. `cost` turns what was measured into a wide range, with all
//! that it assumes.
//!
//! What it cannot see it says in `Way::unknown`. The part is a mesh: a curve
//! is a row of flat facets, within 0.02 mm for shapes Tessel makes. Radii are
//! read back from the facets' corners, which lie on the true curve, so they
//! come out right to a few hundredths of a millimetre. A coarser imported mesh
//! gives coarser figures.
//!
//! How bad a finding is, is our own reading of the guides: past what they
//! recommend is worth a look, past what they call usual costs more, and past
//! what they call feasible can't be made.
use crate::engineering;
use crate::frame::list::{Buy, CutList};
use crate::print::{self, MACHINES, MATERIALS};
use crate::script::{Model, short};
use crate::sheet::flat::{Flat, dxf};
use crate::sheet::{Kept, Sheet};
use manifold_rust::linalg::Vec3;
use manifold_rust::manifold::Manifold;
use rayon::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

pub mod cost;
mod frame;
mod mill;
mod shape;
mod sheet;
mod turn;
use cost::Basis;
use shape::{Shape, arr};

/// A published limit and where it is published.
#[derive(Clone, Copy, Debug)]
pub struct Limit {
    pub v: f64,
    pub from: &'static str,
}
const fn limit(v: f64, from: &'static str) -> Limit {
    Limit { v, from }
}

/// "How to design parts for CNC machining".
const HUBS: &str = "https://www.hubs.com/knowledge-base/how-design-parts-cnc-machining/";
/// "CNC machining: the complete engineering guide".
const HUBS_GUIDE: &str = "https://www.hubs.com/guides/cnc-machining/";
const HUBS_SHEET: &str = "https://www.hubs.com/guides/sheet-metal-fabrication/";
const PROTO_TURN: &str =
    "https://www.protolabs.com/services/cnc-machining/cnc-turning/design-guidelines/";
const PROTO_SHEET: &str =
    "https://www.protolabs.com/services/sheet-metal-fabrication/design-guidelines/";
const GEOMIQ_SHEET: &str = "https://geomiq.com/sheet-metal-design-guide/";
const DRILLS: &str = "https://en.wikipedia.org/wiki/Drill_bit_sizes";
const SANDVIK: &str = "https://www.sandvik.coromant.com/en-us/knowledge/general-turning/how-to-achieve-good-component-quality-in-turning";
const LATHE: &str = "https://jonilsson.github.io/lathe-mastery-wikibook/04-fundamental-operations/04-supporting-work";

/// One thing a shop would object to.
#[derive(Clone, Debug, Serialize)]
pub struct Finding {
    /// "stop" (can't be made as drawn), "cost" (costs more) or "look".
    pub level: &'static str,
    /// Which rule it is, the same for every part: "corner", "deep"...
    pub kind: &'static str,
    pub title: String,
    pub detail: String,
    /// What to change.
    pub fix: String,
    /// The figure measured on the part and the one it is held against, in
    /// `unit`; none where it is not a matter of size.
    pub measured: Option<f64>,
    pub limit: Option<f64>,
    pub unit: &'static str,
    /// Where the limit is published; empty when it follows from the shape.
    pub source: &'static str,
    /// How many places it is true of; `at` is the worst of them.
    pub count: usize,
    pub at: [f64; 3],
    /// Triangles to light up, nine numbers each.
    pub tris: Vec<f32>,
}

/// One way to make a part.
#[derive(Clone, Debug, Serialize)]
pub struct Way {
    /// "mill", "turn", "sheet", "plate", "frame" or "print".
    pub process: &'static str,
    /// "suits", "extra" (it can be done, at a cost), "changes" (not as it is
    /// drawn), "no" (it is not that kind of part) or "unknown".
    pub verdict: &'static str,
    pub why: String,
    /// What was measured on the way, good or bad.
    pub facts: Vec<(String, String)>,
    /// Worst first.
    pub findings: Vec<Finding>,
    /// What this check could not judge. Never empty.
    pub unknown: Vec<String>,
    /// The flat pattern, for a sheet or a plate that has one.
    #[serde(skip)]
    pub pattern: Option<Flat>,
    /// There is one to save.
    pub flat: bool,
    /// What a rough cost is worked out from; none where it would mislead.
    pub basis: Option<Basis>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Piece {
    /// Its place in the model's list of parts.
    pub part: usize,
    pub name: String,
    pub size: [f64; 3],
    pub material: String,
    /// "metal", "plastic", or "" when the model does not say.
    pub family: &'static str,
    /// The process that suits it best, if one does.
    pub best: Option<&'static str>,
    pub ways: Vec<Way>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub pieces: Vec<Piece>,
    /// Bought parts and stand-ins, which nobody makes here.
    pub skipped: Vec<String>,
    pub seconds: f64,
}

/// The most triangles lit up for one finding.
const LIT: usize = 4000;

/// What is known about the stuff a part is made of.
#[derive(Clone, Copy)]
struct Stuff {
    plastic: bool,
    soft: bool,
}

/// One place a rule is broken; places of one kind make up one finding.
struct Place {
    level: &'static str,
    /// Larger is worse, to pick the one that is told about.
    bad: f64,
    measured: Option<f64>,
    limit: Option<f64>,
    at: Vec3,
    tris: Vec<usize>,
    detail: String,
    fix: String,
}

#[derive(Default)]
struct Found(
    Vec<(
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        Place,
    )>,
);
impl Found {
    /// `one` is the title for a single place; "s" is added for several.
    fn add(
        &mut self,
        kind: &'static str,
        one: &'static str,
        unit: &'static str,
        source: &'static str,
        p: Place,
    ) {
        self.0.push((kind, one, unit, source, p));
    }

    fn done(self, s: &Shape) -> Vec<Finding> {
        let mut out: Vec<Finding> = Vec::new();
        let mut left = self.0;
        while !left.is_empty() {
            let (kind, one, level) = (left[0].0, left[0].1, left[0].4.level);
            let (mut same, rest): (Vec<_>, Vec<_>) =
                (left.into_iter()).partition(|l| l.0 == kind && l.1 == one && l.4.level == level);
            left = rest;
            same.sort_by(|a, b| b.4.bad.total_cmp(&a.4.bad));
            let mut tris: Vec<usize> = same.iter().flat_map(|l| l.4.tris.iter().copied()).collect();
            let mut seen = vec![false; s.skin.tris.len()];
            tris.retain(|t| !std::mem::replace(&mut seen[*t], true));
            tris.truncate(LIT);
            let count = same.len();
            let (_, _, unit, source, w) = same.swap_remove(0);
            out.push(Finding {
                level,
                kind,
                title: one.into(),
                detail: if count > 1 {
                    format!(
                        "{} {count} places are like this; these are the figures of the worst.",
                        w.detail
                    )
                } else {
                    w.detail
                },
                fix: w.fix,
                measured: w.measured.map(tidy),
                limit: w.limit.map(tidy),
                unit,
                source,
                count,
                at: arr(w.at).map(tidy),
                tris: (tris.iter())
                    .flat_map(|t| s.skin.tris[*t])
                    .flat_map(|v| arr(s.skin.verts[v]).map(|x| (x * 1e3).round() as f32 / 1e3))
                    .collect(),
            });
        }
        let rank = |f: &Finding| ["stop", "cost", "look"].iter().position(|l| *l == f.level);
        out.sort_by_key(rank);
        out
    }
}

fn tidy(v: f64) -> f64 {
    (v * 100.0).round() / 100.0 + 0.0
}
/// A length in words, to a tenth or a hundredth of a millimetre.
fn mm(v: f64) -> String {
    short(if v.abs() < 10.0 {
        (v * 100.0).round() / 100.0
    } else {
        (v * 10.0).round() / 10.0
    })
}
fn times(v: f64) -> String {
    if v < 9.95 {
        format!("{v:.1}")
    } else {
        format!("{v:.0}")
    }
}

impl Way {
    fn new(process: &'static str) -> Way {
        Way {
            process,
            verdict: "suits",
            why: String::new(),
            facts: Vec::new(),
            findings: Vec::new(),
            unknown: Vec::new(),
            pattern: None,
            flat: false,
            basis: None,
        }
    }
    fn not(process: &'static str, why: String) -> Way {
        Way {
            verdict: "no",
            unknown: vec![
                "Nothing else was checked for this process, as the part is not of its kind.".into(),
            ],
            why,
            ..Way::new(process)
        }
    }
    fn fact(&mut self, what: &str, v: String) {
        self.facts.push((what.into(), v));
    }
    /// The verdict that follows from the findings.
    fn judge(&mut self, good: &str) {
        let n = |l: &str| self.findings.iter().filter(|f| f.level == l).count();
        let (stop, cost, look) = (n("stop"), n("cost"), n("look"));
        let is = |n: usize| if n == 1 { "thing" } else { "things" };
        (self.verdict, self.why) = if stop > 0 {
            (
                "changes",
                format!("{stop} {} can't be made as drawn.", is(stop)),
            )
        } else if cost > 0 {
            (
                "extra",
                format!("It can be done, but {cost} {} will cost more.", is(cost)),
            )
        } else if look > 0 {
            ("suits", format!("{good} {look} {} worth a look.", is(look)))
        } else {
            ("suits", good.to_string())
        };
    }
}

/// Checks every part of a model, bought ones left out.
pub fn check(model: &Model) -> Report {
    let began = std::time::Instant::now();
    let made: Vec<usize> = (0..model.parts.len())
        .filter(|i| !model.parts[*i].aid && !model.solids[*i].is_empty())
        .collect();
    let mut pieces: Vec<Piece> = made.par_iter().map(|i| piece(model, *i)).collect();
    if model.extra.rolled.is_some() {
        let note = "The model is rolled back, so later steps are not in this check.";
        for w in pieces.iter_mut().flat_map(|p| &mut p.ways) {
            w.unknown.push(note.into());
        }
    }
    Report {
        pieces,
        skipped: (model.parts.iter().filter(|p| p.aid))
            .map(|p| p.name.clone())
            .collect(),
        seconds: began.elapsed().as_secs_f64(),
    }
}

fn piece(model: &Model, i: usize) -> Piece {
    let part = &model.parts[i];
    let known = engineering::material(&part.material);
    let family = known.map_or("", |m| {
        // Wood and laminates are cut much as plastics are.
        if m.kind == "metal" {
            "metal"
        } else {
            "plastic"
        }
    });
    let stuff = Stuff {
        plastic: family == "plastic",
        // Aluminium and brass, which take narrower grooves.
        soft: known.is_some_and(|m| (60.0..115.0).contains(&m.e_gpa) && m.density != 7.2),
    };
    let solid: &Manifold = &model.solids[i];
    let s = Shape::new(solid);
    if let Some(Kept::Frame(f)) = model.extra.work.of(i) {
        let b = solid.bounding_box();
        let w = frame::check(f, known.map(|m| m.density), &part.material);
        return Piece {
            part: i,
            name: part.name.clone(),
            size: arr(b.max - b.min).map(tidy),
            material: part.material.clone(),
            family,
            best: ["suits", "extra"].contains(&w.verdict).then_some("frame"),
            ways: priced(vec![w, printing(model, i)]),
        };
    }
    let own = own_sheet(model, i);
    let mut ways = loose(solid).unwrap_or_else(|| {
        let bent = sheet::read(&s);
        vec![
            mill::check(&s, stuff),
            turn::check(&s, stuff),
            sheet::check(&s, &bent, own),
            sheet::plate(&s, &bent),
        ]
    });
    let density = known.map_or(7.85, |m| m.density);
    for w in &mut ways {
        if let Some(f) = &w.pattern {
            let d = [0, 1].map(|k| f.hi[k] - f.lo[k]);
            w.basis = Some(Basis {
                process: w.process.into(),
                kg: d[0] * d[1] * f.thickness * density * 1e-6,
                thickness: f.thickness,
                cut_mm: f.cut_mm,
                starts: f.starts,
                bends: f.lines.len(),
                ..Basis::default()
            });
        }
        if let Some(b) = &mut w.basis {
            b.material.clone_from(&part.material);
            if b.kg == 0.0 {
                // The block or bar it is cut from.
                b.kg = (b.chips_cm3 + s.volume / 1000.0) * density / 1000.0;
            }
        }
    }
    ways.push(printing(model, i));
    let mut ways = priced(ways);
    if family.is_empty() {
        for w in &mut ways {
            if w.process != "print" && w.verdict != "no" {
                w.unknown.push("The model does not say what this part is made of, so the limits for metal were used. Plastic walls must be thicker. Name it with made_of().".into());
            }
        }
    }
    let order = |v: &str| ["suits", "extra", "changes"].iter().position(|x| *x == v);
    // Where two suit alike, the one with the least work in it.
    let first = |p: &str| {
        ["plate", "sheet", "turn", "mill", "print"]
            .iter()
            .position(|x| *x == p)
    };
    let best = (ways.iter())
        .filter(|w| order(w.verdict).is_some_and(|o| o < 2))
        .min_by_key(|w| {
            // What was designed as bent sheet is meant to be bent.
            let meant =
                w.process == "sheet" && own_sheet(model, i).is_some_and(|s| !s.bends.is_empty());
            (!meant, order(w.verdict), first(w.process))
        })
        .map(|w| w.process);
    let d = s.hi - s.lo;
    Piece {
        part: i,
        name: part.name.clone(),
        size: arr(d).map(tidy),
        material: part.material.clone(),
        family,
        best,
        ways,
    }
}

/// No cost for what can't be made as it is drawn: the figure would be of some
/// other part.
fn priced(mut ways: Vec<Way>) -> Vec<Way> {
    for w in &mut ways {
        if !["suits", "extra"].contains(&w.verdict) {
            w.basis = None;
        }
    }
    ways
}

/// A part that is several pieces cannot be judged as one.
fn loose(solid: &Manifold) -> Option<Vec<Way>> {
    let l = solid.decompose();
    let sum: f64 = l.iter().map(|d| d.volume()).sum();
    // The skin of a void comes apart too, and adds to the sum.
    let voids = sum > solid.volume() * (1.0 + 1e-6) + 1e-3;
    if l.len() < 2 || voids {
        return None;
    }
    let why = format!(
        "This part is {} separate pieces, so it can't be judged as one.",
        l.len()
    );
    Some(
        ["mill", "turn", "sheet", "plate"]
            .map(|p| Way {
                verdict: "unknown",
                why: why.clone(),
                unknown: vec!["Give each piece its own part() to have it checked.".into()],
                ..Way::new(p)
            })
            .to_vec(),
    )
}

/// The print check has its own rules; here only what it came to.
fn printing(model: &Model, i: usize) -> Way {
    let mut one = model.clone();
    one.parts = vec![model.parts[i].clone()];
    one.solids = vec![model.solids[i].clone()];
    one.curves = vec![None];
    one.bodies = vec![model.bodies[i].clone()];
    one.solid = model.solids[i].clone();
    one.mesh = model.parts[i].mesh.clone();
    let c = print::check(&one, &MACHINES[0], &MATERIALS[0]);
    let mut w = Way::new("print");
    for (level, to) in [("stop", "stop"), ("warn", "look")] {
        for x in c.issues.iter().filter(|x| x.level == level) {
            w.findings.push(Finding {
                level: to,
                kind: "print",
                title: x.title.clone(),
                detail: x.detail.clone(),
                fix: "See the print check for what can be done about it.".into(),
                measured: None,
                limit: None,
                unit: "",
                source: "",
                count: 1,
                at: [0.0; 3],
                tris: Vec::new(),
            });
        }
    }
    w.judge("Nothing stands in the way of printing it.");
    w.unknown.push(format!(
        "Checked for a {} in {} only. A printed part is weaker across its layers and rougher than a machined one.",
        MACHINES[0].name, MATERIALS[0].name
    ));
    w
}

/// The sheet a part was made as in the script, if it was.
fn own_sheet(model: &Model, i: usize) -> Option<&Sheet> {
    match model.extra.work.of(i) {
        Some(Kept::Sheet(s)) => Some(s),
        _ => None,
    }
}

/// The flat pattern of a bent part or a plate.
pub fn flat(model: &Model, part: usize) -> Result<Flat, String> {
    let solid = model.solids.get(part).ok_or("That part is gone.")?;
    if let Some(own) = own_sheet(model, part) {
        return Ok(own.flat());
    }
    let s = Shape::new(solid);
    let read = sheet::read(&s);
    let w = sheet::check(&s, &read, None);
    w.pattern
        .or_else(|| sheet::plate(&s, &read).pattern)
        .ok_or_else(|| "This part does not unfold into a flat pattern.".into())
}
/// The same as a DXF file in millimetres.
pub fn flat_pattern(model: &Model, part: usize) -> Result<String, String> {
    Ok(dxf(&flat(model, part)?))
}

/// An ordinary solid as sheet metal, with what had to be changed for it.
/// `like` has the rule for the bends; its radius and gap are not numbers when
/// they are to be the usual ones.
pub fn as_sheet(solid: &Manifold, like: &Sheet) -> Result<(Sheet, Vec<String>), String> {
    sheet::convert(solid, like)
}

/// What to saw for a part that is a frame, and how it comes out of the bars.
pub fn cut_list(model: &Model, part: usize, buy: &Buy) -> Result<CutList, String> {
    let p = model.parts.get(part).ok_or("That part is gone.")?;
    let Some(Kept::Frame(f)) = model.extra.work.of(part) else {
        return Err("This part is not a frame, so there is no cut list.".into());
    };
    let density = engineering::material(&p.material).map(|m| m.density);
    f.cut_list(&f.made()?, buy, density)
}

/// How bars are bought, from what a window or an agent sent.
fn buying(a: &Value) -> Result<Buy, String> {
    let usual = Buy::default();
    let num = |k: &str, or: f64| match &a[k] {
        Value::Null => Ok(or),
        v => v.as_f64().ok_or(format!("{k} is a number of millimetres")),
    };
    Ok(Buy {
        bar: num("bar", usual.bar)?,
        kerf: num("kerf", usual.kerf)?,
        trim: num("trim", usual.trim)?,
    })
}
/// The cut list for the window, with the same as a table to save.
pub fn cuts(model: &Model, part: usize, a: &Value) -> Result<Value, String> {
    let l = cut_list(model, part, &buying(a)?)?;
    Ok(json!({"list": l, "csv": crate::frame::list::csv(&l)}))
}

/// What a shop would say, for an agent. `process` keeps one way; `quantity`
/// and `set` go to the cost, `bar`, `kerf` and `trim` to the cut list.
pub fn answer(model: &Model, a: &Value) -> Result<String, String> {
    let r = check(model);
    let only = a["process"].as_str();
    let mut out = told(&r, only);
    for p in &r.pieces {
        let kept = model.extra.work.of(p.part);
        if let Some(Kept::Frame(_)) = kept
            && only.is_none_or(|o| o == "frame")
        {
            let l = cut_list(model, p.part, &buying(a)?)?;
            out += &format!("\"{}\": {}", p.name, crate::frame::list::told(&l));
        }
        for w in p.ways.iter().filter(|w| match only {
            Some(o) => o == w.process,
            None => p.best == Some(w.process),
        }) {
            if let Some(f) = &w.pattern {
                out += &format!("\"{}\": {}", p.name, crate::sheet::flat::told(f));
            }
            if let Some(b) = &w.basis {
                let e = cost::from(b, a)?;
                out += &format!(
                    "\"{}\", {}:\n{}",
                    p.name,
                    named(w.process).to_lowercase(),
                    cost::told(b, &e)
                );
            }
        }
    }
    Ok(out)
}

pub fn named(process: &str) -> &'static str {
    match process {
        "mill" => "Milled",
        "turn" => "Turned",
        "sheet" => "Bent from sheet",
        "plate" => "Cut from plate",
        "frame" => "Built from bars",
        _ => "3D printed",
    }
}
fn verdict(v: &str) -> &'static str {
    match v {
        "suits" => "suits it",
        "extra" => "possible, costs more",
        "changes" => "not as drawn",
        "no" => "not that kind of part",
        _ => "could not be judged",
    }
}
fn level(l: &str) -> &'static str {
    match l {
        "stop" => "CAN'T BE MADE",
        "cost" => "costs more",
        _ => "worth a look",
    }
}

/// The report in words, for an agent. `only` keeps one process.
pub fn told(r: &Report, only: Option<&str>) -> String {
    let mut out = String::new();
    for p in &r.pieces {
        out += &format!(
            "MAKING \"{}\" ({} x {} x {} mm, {}): {}\n",
            p.name,
            short(p.size[0]),
            short(p.size[1]),
            short(p.size[2]),
            if p.material.is_empty() {
                "material not said"
            } else {
                &p.material
            },
            p.best
                .map_or("no process takes it as drawn".into(), |b| format!(
                    "best {}",
                    named(b).to_lowercase()
                ))
        );
        for w in p
            .ways
            .iter()
            .filter(|w| only.is_none_or(|o| o == w.process))
        {
            out += &format!(
                "- {}: {}. {}\n",
                named(w.process),
                verdict(w.verdict),
                w.why
            );
            // The print check says its own part elsewhere.
            if w.process == "print" {
                continue;
            }
            for (a, b) in &w.facts {
                out += &format!("    {a}: {b}\n");
            }
            for f in &w.findings {
                let at = f.at.map(short).join(", ");
                out += &format!(
                    "    {}: {} at [{at}]. {} {}{}\n",
                    level(f.level),
                    f.title,
                    f.detail,
                    f.fix,
                    if f.source.is_empty() {
                        String::new()
                    } else {
                        format!(" (limit from {})", f.source)
                    }
                );
            }
            if w.verdict != "no" {
                for u in &w.unknown {
                    out += &format!("    not judged: {u}\n");
                }
            }
        }
    }
    if !r.skipped.is_empty() {
        out += &format!("Left out as bought or stand-in: {}\n", r.skipped.join(", "));
    }
    out
}
