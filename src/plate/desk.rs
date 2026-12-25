//! The Print tab's own calls, and what it adds to a plain plate: more plates,
//! several filaments, painted places, pauses and tuning prints.
use crate::api::App;
use crate::arrange::{Plate, Spot, UPRIGHT, to_solid};
use crate::export::Item as Placing;
use crate::plate::files::{self, For, Part, Thing};
use crate::plate::profile::{Own, OwnMachine, OwnMaterial, Recipe, machine, material};
use crate::plate::tune::{self, Tune};
use crate::plate::{import, infill, tower, way};
use crate::print::{Machine, Material};
use crate::slicer::{Change, Item, Job, Pause, Settings, Zone};
use manifold_rust::linalg::{Mat3x4, Vec3};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;

/// A ball put on a piece, in the model's own millimetres, so that it stays
/// where it was put when the piece is turned or copied.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Dab {
    /// The `key` of the piece.
    pub body: String,
    pub at: [f64; 3],
    /// Its size in the print, mm.
    pub r: f64,
    /// "prop", "noprop", "seam" or "inside".
    pub what: String,
    pub infill: Option<f64>,
    pub walls: Option<usize>,
    pub pattern: Option<String>,
}
impl Default for Dab {
    fn default() -> Self {
        Dab {
            body: String::new(),
            at: [0.0; 3],
            r: 5.0,
            what: "prop".into(),
            infill: None,
            walls: None,
            pattern: None,
        }
    }
}
impl Dab {
    fn change(&self) -> Change {
        match self.what.as_str() {
            "noprop" => Change::NoProp,
            "seam" => Change::Seam,
            "inside" => Change::Inside {
                infill: self.infill,
                walls: self.walls,
                pattern: self.pattern.clone(),
            },
            _ => Change::Prop,
        }
    }
    fn sound(&self) -> bool {
        self.at.iter().all(|v| v.is_finite()) && self.r.is_finite() && self.r > 0.0
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Extras {
    pub dabs: Vec<Dab>,
    pub pauses: Vec<Pause>,
    /// Which filament each part is in, by the part's name; the first if unsaid.
    pub tools: HashMap<String, usize>,
    /// The second filament and on, by name; the first is the material.
    pub more: Vec<String>,
    /// mm3 at each change; 0 is the usual amount.
    pub purge: f64,
}

pub(crate) fn arg<T: DeserializeOwned>(a: &Value, k: &str) -> Result<T, String> {
    serde_json::from_value(a[k].clone()).map_err(|e| format!("{k}: {e}"))
}
fn or<T: DeserializeOwned + Default>(a: &Value, k: &str) -> Result<T, String> {
    if a[k].is_null() {
        Ok(T::default())
    } else {
        arg(a, k)
    }
}
pub fn extras(a: &Value) -> Result<Extras, String> {
    or(a, "extras")
}

/// Plates one after the other, each with what the ones before had no room for.
const MOST: usize = 60;
fn next(p: &Plate) -> Option<Plate> {
    if p.spots.is_empty() || p.complete() {
        return None;
    }
    let mut plan = p.plan.clone();
    for b in p.bodies.iter() {
        plan.pieces.entry(b.key.clone()).or_default().copies = 0;
    }
    for (piece, left) in p.pieces.iter().zip(&p.left) {
        let c = plan
            .pieces
            .entry(p.bodies[piece.body].key.clone())
            .or_default();
        *c = piece.choice;
        c.copies = *left;
    }
    Some(Plate::new(p.bodies.clone(), &plan, &p.machine)).filter(|n| !n.spots.is_empty())
}
/// The plate `a["sheet"]` asks for, or the last there is.
pub fn sheet(first: Plate, a: &Value) -> Plate {
    let mut p = first;
    for _ in 0..a["sheet"].as_u64().unwrap_or(0).min(MOST as u64) {
        match next(&p) {
            Some(n) => p = n,
            None => break,
        }
    }
    p
}
/// How many plates it takes, and how many copies are on each.
fn sheets(first: &Plate) -> Vec<usize> {
    let mut out = vec![first.spots.len()];
    let mut p = next(first);
    while let Some(n) = p.filter(|_| out.len() < MOST) {
        out.push(n.spots.len());
        p = next(&n);
    }
    out
}

fn put(t: &[[f64; 3]; 3], m: &[f64; 3], p: &[f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| t[i][0] * p[0] + t[i][1] * p[1] + t[i][2] * p[2] + m[i])
}

/// The filaments by number: the material, then the others.
pub fn stuff(a: &Value, e: &Extras) -> Result<Vec<&'static Material>, String> {
    let mut out = vec![material(&or::<String>(a, "material")?)];
    out.extend(e.more.iter().map(|n| material(n)));
    Ok(out)
}

/// Everything on a plate as the slicer wants it.
pub fn job(p: &Plate, e: &Extras, stuff: Vec<&'static Material>) -> Result<Job<'static>, String> {
    let tool = |name: &str| e.tools.get(name).copied().unwrap_or(0).min(stuff.len() - 1);
    let used: Vec<usize> = (p.pieces.iter())
        .flat_map(|q| &p.bodies[q.body].parts)
        .map(|q| tool(&q.0))
        .collect();
    let mut items = Vec::new();
    if used.iter().all(|t| *t == used[0]) {
        items.push(Item {
            tool: used.first().copied().unwrap_or(0),
            ..Item::plain(p.solid())
        });
    } else {
        let laid = |s: &Spot, solid: &manifold_rust::manifold::Manifold| {
            let (t, m) = p.transform(s);
            let col = |k: usize| Vec3::new(t[0][k], t[1][k], t[2][k]);
            solid.transform(&Mat3x4::from_cols(
                col(0),
                col(1),
                col(2),
                Vec3::new(m[0], m[1], m[2]),
            ))
        };
        for s in &p.spots {
            let b = &p.bodies[p.pieces[s.piece].body];
            if b.parts.iter().all(|q| tool(&q.0) == tool(&b.parts[0].0)) {
                items.push(Item {
                    tool: tool(&b.parts[0].0),
                    ..Item::plain(laid(s, &b.solid))
                });
                continue;
            }
            for (name, _, mesh) in &b.parts {
                let solid = to_solid(mesh).ok_or(format!(
                    "\"{name}\" is not a closed solid, so it cannot have a filament of its own."
                ))?;
                items.push(Item {
                    tool: tool(name),
                    ..Item::plain(laid(s, &solid))
                });
            }
        }
    }
    let mut zones = Vec::new();
    for d in e.dabs.iter().filter(|d| d.sound()) {
        for s in &p.spots {
            if p.bodies[p.pieces[s.piece].body].key == d.body {
                let (t, m) = p.transform(s);
                zones.push(Zone {
                    at: put(&t, &m, &d.at),
                    r: d.r.min(500.0),
                    what: d.change(),
                });
            }
        }
    }
    Ok(Job {
        items,
        zones,
        pauses: e
            .pauses
            .iter()
            .filter(|p| p.z.is_finite())
            .cloned()
            .collect(),
        heats: Vec::new(),
        stuff,
        purge: if e.purge > 0.0 { e.purge } else { tower::PURGE },
    })
}

/// A 3MF of the plate with everything that was chosen for it.
pub fn threemf(p: &Plate, e: &Extras, s: &Settings, whom: For) -> Vec<u8> {
    let scale = p.plan.scale.max(1e-6);
    let things: Vec<Thing> = (p.pieces.iter())
        .map(|q| {
            let b = &p.bodies[q.body];
            Thing {
                name: b.name.clone(),
                parts: (b.parts.iter())
                    .map(|(name, color, mesh)| Part {
                        name: name.clone(),
                        color: *color,
                        mesh: mesh.clone(),
                        tool: e.tools.get(name).copied().unwrap_or(0).min(e.more.len()),
                    })
                    .collect(),
                balls: (e.dabs.iter())
                    .filter(|d| d.body == b.key && d.sound())
                    .map(|d| (d.at, d.r / scale, d.change()))
                    .collect(),
                flow: 1.0,
                xy: 0.0,
            }
        })
        .collect();
    let items: Vec<Placing> = (p.spots.iter())
        .map(|s| Placing {
            object: s.piece,
            place: p.transform(s),
        })
        .collect();
    let mut stops: Vec<f64> = e.pauses.iter().map(|p| p.z).filter(|z| *z > 0.0).collect();
    stops.sort_by(f64::total_cmp);
    files::write(&things, &items, &s.sane(&p.machine), whom, &stops)
}

/// Which layout suits: as asked, else by the printer on show.
pub fn whom(a: &Value, m: &Machine) -> For {
    match a["for"].as_str() {
        Some("prusa") => For::Prusa,
        Some("bambu") => For::Bambu,
        _ if m.firmware == "prusa" => For::Prusa,
        _ => For::Bambu,
    }
}

fn tuned(app: &App, a: &Value) -> Result<(Tune, &'static Machine, &'static Material), String> {
    let p = app.plate(a)?;
    let m = machine(&or::<String>(a, "machine")?);
    let mat = material(&or::<String>(a, "material")?);
    let b = match a["piece"].as_u64() {
        Some(i) => p.bodies.get(i as usize),
        None => p
            .pieces
            .first()
            .map(|q| &p.bodies[q.body])
            .or(p.bodies.first()),
    }
    .ok_or("There is no piece to make it from.")?;
    let t = match a["tune"].as_str() {
        Some("heat") if m.bambu => return Err("A Bambu printer does not take a change of heat by height from Tessel. Use Calibration in Bambu Studio for that; flow and fit work here.".into()),
        Some("heat") => tune::heat(&b.solid, m, mat)?,
        Some("flow") => tune::flow(&b.solid, m)?,
        Some("fit") => tune::fit(&b.solid, m)?,
        _ => return Err("Choose temperature, flow or fit.".into()),
    };
    Ok((t, m, mat))
}
/// The settings a sample is printed with: plain, whatever the model has.
pub fn sampled(a: &Value) -> Result<Settings, String> {
    let s: Settings = or(a, "settings")?;
    let kind = a["tune"].as_str().unwrap_or("");
    Ok(Settings {
        supports: false,
        adaptive: false,
        raft: 0,
        ironing: false,
        flow: if kind == "flow" { 1.0 } else { s.flow },
        // Solid all through, as a tested top wants something under it.
        infill: if kind == "flow" { 100.0 } else { s.infill },
        ..s
    })
}
/// What `start_slice` slices: the plate, or a tuning print.
pub fn work(app: &App, a: &Value) -> Result<(Job<'static>, Settings), String> {
    if a["tune"].is_string() {
        let (t, _, mat) = tuned(app, a)?;
        return Ok((t.job(mat), sampled(a)?));
    }
    let e = extras(a)?;
    let p = app.ready(a)?;
    Ok((job(&p, &e, stuff(a, &e)?)?, or(a, "settings")?))
}

fn lists(own: &Own) -> Value {
    json!({
        "machines": super::profile::machines(), "materials": super::profile::materials(),
        "recipes": own.recipes, "patterns": infill::PATTERNS, "purge": tower::PURGE,
    })
}

/// Lines a person reads before a Bambu print starts, and the key that says
/// these very lines were read.
pub fn summary(app: &App, a: &Value) -> Result<Value, String> {
    let (printer, link) = app.linked()?;
    let mut a = a.clone();
    a["machine"] = json!(crate::print::bambu(&printer.model).name);
    let e = extras(&a)?;
    let p = app.ready(&a)?;
    let s: Settings = or(&a, "settings")?;
    let mats = stuff(&a, &e)?;
    let slots: Vec<Option<i64>> = slots(&a, mats.len())?;
    let wants: Vec<(String, Option<i64>)> = (mats.iter())
        .zip(&slots)
        .map(|(m, s)| (m.kind.to_string(), *s))
        .collect();
    let used = used(&p, &e);
    let look = link.look(&printer, Some(0.4), &wants, &used);
    let mut lines = vec![format!(
        "{} piece{} on the {}.",
        p.spots.len(),
        if p.spots.len() == 1 { "" } else { "s" },
        if printer.name.is_empty() {
            &printer.model
        } else {
            &printer.name
        }
    )];
    for (i, m) in mats.iter().enumerate().filter(|m| used.contains(&m.0)) {
        lines.push(match slots[i] {
            Some(s) => format!(
                "{} from AMS slot {}, nozzle at {}°, bed at {}°.",
                m.name,
                s + 1,
                m.nozzle,
                m.bed
            ),
            None => format!(
                "{} from the spool holder, nozzle at {}°, bed at {}°.",
                m.name, m.nozzle, m.bed
            ),
        });
    }
    lines.push(format!(
        "{} mm layers, {} walls, {:.0}% infill{}{}.",
        s.layer,
        s.walls,
        s.infill,
        if s.supports { ", supports" } else { "" },
        if s.brim { ", a brim" } else { "" }
    ));
    lines.push(
        "It heats up, levels and starts by itself. The bed has to be empty and clean.".into(),
    );
    let mut warn = look.warn;
    if !e.pauses.is_empty() {
        warn.push("Pauses do not carry over to a Bambu printer yet. Pause it by hand, or add them in Bambu Studio.".into());
    }
    if s.adaptive {
        warn.push("Layers will all be the same: Bambu's slicer does not take the changing heights from here.".into());
    }
    let key = key(&a, &printer.serial);
    Ok(json!({"lines": lines, "warn": warn, "stop": look.stop, "key": key}))
}
/// The same only while nothing about the print has changed.
pub fn key(a: &Value, serial: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serial.hash(&mut h);
    for k in [
        "plan", "machine", "material", "settings", "extras", "slots", "slot", "sheet",
    ] {
        a[k].to_string().hash(&mut h);
    }
    format!("{:016x}", h.finish())
}
pub fn slots(a: &Value, n: usize) -> Result<Vec<Option<i64>>, String> {
    let mut s: Vec<Option<i64>> = or(a, "slots")?;
    if s.is_empty() {
        s.push(or(a, "slot")?);
    }
    s.resize(n, None);
    Ok(s)
}
/// The filaments a plate really needs.
pub fn used(p: &Plate, e: &Extras) -> Vec<usize> {
    let mut u: Vec<usize> = (p.pieces.iter())
        .flat_map(|q| &p.bodies[q.body].parts)
        .map(|q| e.tools.get(&q.0).copied().unwrap_or(0).min(e.more.len()))
        .collect();
    u.sort_unstable();
    u.dedup();
    u
}

/// The copies on each plate, for a window that shows one of them; `p` is the
/// one on show.
pub fn shared(app: &App, p: &Plate, a: &Value) -> Result<Value, String> {
    if a["sheet"].as_u64().unwrap_or(0) == 0 {
        return Ok(json!(sheets(p)));
    }
    call(app, "print_sheets", a)
}

pub fn call(app: &App, name: &str, a: &Value) -> Result<Value, String> {
    let dir = app.dir();
    match name {
        "print_profiles" => Ok(lists(&Own::load(dir))),
        // Everything a person may change about one, to start their own from.
        "print_profile" => {
            let n: String = arg(a, "name")?;
            Ok(match a["what"].as_str() {
                Some("printer") => json!(OwnMachine::of(machine(&n))),
                _ => json!(OwnMaterial::of(material(&n))),
            })
        }
        "print_keep" => {
            let mut own = Own::load(dir);
            let was: Option<String> = or(a, "was")?;
            let was = was.as_deref();
            match a["what"].as_str() {
                Some("printer") => own.keep_printer(arg::<OwnMachine>(a, "value")?, was)?,
                Some("filament") => own.keep_filament(arg::<OwnMaterial>(a, "value")?, was)?,
                Some("recipe") => own.keep_recipe(arg::<Recipe>(a, "value")?)?,
                _ => return Err("Say what to keep: a printer, a filament or settings.".into()),
            }
            own.save(dir)?;
            Ok(lists(&own))
        }
        "print_drop" => {
            let mut own = Own::load(dir);
            let n: String = arg(a, "name")?;
            match a["what"].as_str() {
                Some("printer") => own.drop_printer(&n),
                Some("filament") => own.drop_filament(&n),
                _ => own.recipes.retain(|r| r.name != n),
            }
            own.save(dir)?;
            Ok(lists(&own))
        }
        "print_import" => {
            let path: PathBuf = arg(a, "path")?;
            let size = std::fs::metadata(&path).map_or(0, |m| m.len());
            if size > 200_000_000 {
                return Err("That file is too large to be settings.".into());
            }
            let data = std::fs::read(&path).map_err(|e| {
                format!(
                    "Could not open {}: {}",
                    path.display(),
                    crate::project::disk::why(&e)
                )
            })?;
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let found = import::read(&name, &data)?;
            let mut own = Own::load(dir);
            let (mut kept, mut notes) = (Vec::new(), found.notes);
            let mut said = |n: String, r: Result<(), String>| match r {
                Ok(()) => kept.push(n),
                Err(e) => notes.push(format!("\"{n}\" was left out. {e}")),
            };
            for mut m in found.printers {
                m.name = own.free_name(&m.name);
                said(m.name.clone(), own.keep_printer(m, None));
            }
            for mut m in found.filaments {
                m.name = own.free_name(&m.name);
                said(m.name.clone(), own.keep_filament(m, None));
            }
            for mut m in found.recipes {
                m.name = own.free_name(&m.name);
                said(m.name.clone(), own.keep_recipe(m));
            }
            own.save(dir)?;
            let mut v = lists(&own);
            v["kept"] = json!(kept);
            v["notes"] = json!(notes);
            Ok(v)
        }
        "print_sheets" => {
            let mut a = a.clone();
            a["sheet"] = json!(0);
            Ok(json!(sheets(&app.plate(&a)?)))
        }
        "print_ways" => {
            let p = app.plate(a)?;
            let b = p
                .bodies
                .get(arg::<usize>(a, "piece")?)
                .ok_or("That piece is gone.")?;
            let now = p.plan.pieces.get(&b.key).map_or(UPRIGHT, |c| c.turn);
            Ok(json!(way::ways(b, &now, p.plan.scale)))
        }
        // A place on a piece as it is shown, in the model's own millimetres.
        "print_spot" => {
            let p = app.plate(a)?;
            let i: usize = arg(a, "piece")?;
            let q = (p.pieces.iter().find(|q| q.body == i)).ok_or("That piece is gone.")?;
            let at = q.unplaced(arg(a, "at")?, p.plan.scale);
            Ok(json!({"body": p.bodies[q.body].key, "at": at}))
        }
        "print_tune" => {
            let (t, ..) = tuned(app, a)?;
            Ok(json!({"how": t.how, "picks": t.picks, "samples": t.items.len()}))
        }
        "print_summary" => summary(app, a),
        "print_save" => {
            let path: PathBuf = arg(a, "path")?;
            let m = machine(&or::<String>(a, "machine")?);
            let data = if a["tune"].is_string() {
                let (t, ..) = tuned(app, a)?;
                let things = t.things();
                let items: Vec<Placing> = (0..things.len())
                    .map(|object| Placing {
                        object,
                        place: (UPRIGHT, [0.0; 3]),
                    })
                    .collect();
                files::write(&things, &items, &sampled(a)?.sane(m), whom(a, m), &[])
            } else {
                threemf(&app.ready(a)?, &extras(a)?, &or(a, "settings")?, whom(a, m))
            };
            crate::api::write(&path, &data).map(|()| Value::Null)
        }
        _ => Err(format!("unknown call {name}")),
    }
}

/// Where the painted places are on the pieces as they are shown: for each,
/// its place in the list, its piece, and its middle.
pub fn shown(p: &Plate, e: &Extras) -> Value {
    let mut out = Vec::new();
    for (i, d) in e.dabs.iter().enumerate() {
        for q in &p.pieces {
            if p.bodies[q.body].key == d.body {
                out.push(json!({"dab": i, "piece": q.body, "at": q.placed(d.at, p.plan.scale), "r": d.r, "what": d.what}));
            }
        }
    }
    json!(out)
}
