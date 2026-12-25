//! Can a shop make it? Reads the finished solid the way someone quoting the
//! job would, and says what they would object to: milled, turned, bent from
//! sheet, cut from plate, or printed.
//!
//! Every limit is a constant with the guide it comes from beside it, read on
//! 24 December 2026. The guides are shops' general advice. A given shop may do
//! better or worse, and none of this is a price.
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
use crate::print::{self, MACHINES, MATERIALS};
use crate::script::{Model, short};
use manifold_rust::linalg::Vec3;
use manifold_rust::manifold::Manifold;
use rayon::prelude::*;
use serde::Serialize;

mod mill;
mod shape;
mod sheet;
mod turn;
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
    /// "mill", "turn", "sheet", "plate" or "print".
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
    /// The flat pattern as a DXF file, for a bent part that unfolds.
    #[serde(skip)]
    pub dxf: Option<String>,
    /// There is one to save.
    pub flat: bool,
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
            dxf: None,
            flat: false,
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
        // Plastics are the ones that melt out of a nozzle or bend easily:
        // nothing metal in the table is under 40 GPa, no plastic over 10.
        if m.e_gpa < 20.0 { "plastic" } else { "metal" }
    });
    let stuff = Stuff {
        plastic: family == "plastic",
        // Aluminium and brass, which take narrower grooves.
        soft: known.is_some_and(|m| (60.0..115.0).contains(&m.e_gpa) && m.density != 7.2),
    };
    let solid: &Manifold = &model.solids[i];
    let s = Shape::new(solid);
    let mut ways = loose(solid).unwrap_or_else(|| {
        let bent = sheet::read(&s);
        vec![
            mill::check(&s, stuff),
            turn::check(&s, stuff),
            sheet::check(&s, &bent),
            sheet::plate(&s, &bent),
        ]
    });
    ways.push(printing(model, i));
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
        .min_by_key(|w| (order(w.verdict), first(w.process)))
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

/// The flat pattern of a bent part, as a DXF file in millimetres.
pub fn flat_pattern(model: &Model, part: usize) -> Result<String, String> {
    let solid = model.solids.get(part).ok_or("That part is gone.")?;
    let s = Shape::new(solid);
    let read = sheet::read(&s);
    let w = sheet::check(&s, &read);
    w.dxf
        .or_else(|| sheet::plate(&s, &read).dxf)
        .ok_or_else(|| "This part does not unfold into a flat pattern.".into())
}

pub fn named(process: &str) -> &'static str {
    match process {
        "mill" => "Milled",
        "turn" => "Turned",
        "sheet" => "Bent from sheet",
        "plate" => "Cut from plate",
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
