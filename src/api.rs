//! Everything the interface can ask for, as named calls with JSON in and out.
//! Long work runs on its own thread; the interface polls for progress.
use crate::agent::{self, Account, Event, Who, Workshop};
use crate::arrange::{self, Body, Lay, Plan, Plate};
use crate::attach::{self, Attachment};
use crate::board::{Design, said};
use crate::chats::Chats;
use crate::files;
use crate::goals;
use crate::live::Live;
use crate::mesh::Mesh;
use crate::plate::desk;
use crate::print::{self, Check, MACHINES, MATERIALS, machine, material};
use crate::script::{self, Model, Param};
use crate::skills;
use crate::{
    bambu, cfd, explore, export, flowdata, inspect, raster, simulate, slicer, stress, stressdata,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Projects, versions and unsaved work.
#[path = "project/app.rs"]
mod keeping;

pub const EXAMPLES: &[(&str, &str)] = &[
    ("Phone stand", include_str!("../examples/phone_stand.rhai")),
    (
        "Shelf bracket",
        include_str!("../examples/shelf_bracket.rhai"),
    ),
    (
        "Headphone hook",
        include_str!("../examples/headphone_hook.rhai"),
    ),
    (
        "Raspberry Pi case",
        include_str!("../examples/pi_case.rhai"),
    ),
    ("Drawer bin", include_str!("../examples/storage_bin.rhai")),
    (
        "Vacuum hose adapter",
        include_str!("../examples/hose_adapter.rhai"),
    ),
    (
        "Bike light clamp",
        include_str!("../examples/handlebar_clamp.rhai"),
    ),
    (
        "LED heat sink",
        include_str!("../examples/led_heat_sink.rhai"),
    ),
    ("Crank press", include_str!("../examples/crank_press.rhai")),
    (
        "Electronics box",
        include_str!("../examples/enclosure.rhai"),
    ),
    ("Gear pair", include_str!("../examples/gears.rhai")),
    (
        "Gyroid heat exchanger",
        include_str!("../examples/heat_exchanger.rhai"),
    ),
    (
        "Motor bracket",
        include_str!("../examples/motor_bracket.rhai"),
    ),
    (
        "Bearing block",
        include_str!("../examples/bearing_block.rhai"),
    ),
    (
        "Flanged pipe bend",
        include_str!("../examples/flanged_elbow.rhai"),
    ),
    ("Propeller", include_str!("../examples/propeller.rhai")),
    (
        "Aircraft wing",
        include_str!("../examples/aircraft_wing.rhai"),
    ),
    ("Wing section", include_str!("../examples/wing.rhai")),
    ("Car body", include_str!("../examples/car.rhai")),
];

/// Where secrets are kept: the system keychain in the app.
#[allow(clippy::type_complexity)]
pub struct Secrets {
    pub get: Box<dyn Fn(&str) -> Option<String> + Send + Sync>,
    pub set: Box<dyn Fn(&str, &str) -> Result<(), String> + Send + Sync>,
}

#[derive(Default)]
struct Slice {
    running: bool,
    print: Option<Arc<slicer::Print>>,
    machine: String,
    error: Option<String>,
}
#[derive(Default)]
struct Flow {
    running: bool,
    progress: f32,
    history: Vec<[f32; 2]>,
    field: Option<Arc<cfd::Field>>,
    field_rev: u64,
    direction: String,
    report: Option<cfd::Report>,
    error: Option<String>,
    /// What was asked of the tunnel, and the shape it was asked about.
    settings: Option<cfd::Settings>,
    blow: simulate::Blow,
    mesh: Option<Arc<Mesh>>,
    /// Whether that is still the shape on show, by the model's number.
    fits: Option<(u64, bool)>,
    /// A series of runs for a polar, which a single run leaves alone.
    sweep: flowdata::Sweeping,
}
/// The last stress check, or the one at work.
#[derive(Default)]
struct Strain {
    running: bool,
    progress: f32,
    report: Option<stress::Report>,
    /// Figures of the report that must not be shown as numbers, "name: why".
    withheld: Vec<String>,
    error: Option<String>,
    ask: Option<stressdata::Ask>,
    /// What was checked: in words, and as places in the model's list of parts.
    what: String,
    parts: Vec<usize>,
    material: Option<stress::Material>,
    notes: Vec<String>,
    /// What the answer leans on that is a guess, to be read beside it.
    careful: Vec<String>,
    shown: Option<Arc<stressdata::Shown>>,
    rev: u64,
    /// The model that was checked, and whether the model of that number on
    /// show still has the same parts.
    of: Option<Arc<Model>>,
    fits: Option<(u64, bool)>,
}
#[derive(Clone, Default)]
struct Turn {
    level: agent::Level,
    base: String,
    /// The circuit it started from, when it was asked about one.
    circuit: Option<String>,
    doc: String,
    name: String,
    asked: String,
    /// The suggestion it made, if it did.
    made: u64,
}
#[derive(Default)]
struct Chat {
    running: bool,
    /// What the current run was asked, and how much it may do.
    turn: Turn,
    /// The chat its last model belongs to.
    script_of: String,
    /// Which run is the current one: a stopped run may still be finishing a
    /// step, and nothing it says after that counts.
    run: u64,
    status: String,
    /// How long the agent has been at its status, and how much it has thought.
    clock: String,
    chats: Chats,
    /// Bumped with each model an agent makes, so the editor picks it up.
    script_rev: u64,
    script: String,
    /// What the agent is writing just now, and the kind of block it is in.
    typing: String,
    kind: &'static str,
    sketching: String,
    /// Commands waiting for the drawing window, and its answer to them.
    draw: Option<(u64, String)>,
    drawn: Option<Result<(String, String), String>>,
}
#[derive(Default)]
struct Machine {
    printer: Option<bambu::Printer>,
    link: Option<Arc<bambu::Link>>,
    busy: String,
    error: Option<String>,
    /// Minutes and grams of the last file made for it, by Bambu's own slicer.
    made: Option<[f64; 2]>,
}
/// The pieces of the model on the bed, and what made them.
type Pieces = (Arc<Model>, bool, Arc<Vec<Body>>);

pub struct App {
    dir: PathBuf,
    secrets: Secrets,
    model: Mutex<Option<Arc<Model>>>,
    bodies: Mutex<Option<Pieces>>,
    plate: Mutex<Option<(Arc<Plate>, Arc<Check>)>>,
    pieces: Mutex<Arc<Vec<Mesh>>>,
    /// What a tool in hand would make, shown before it is kept.
    tried: Mutex<Option<Arc<Model>>>,
    try_stop: Mutex<Arc<AtomicBool>>,
    pieces_stop: Mutex<Arc<AtomicBool>>,
    rev: AtomicU64,
    build_stop: Mutex<Arc<AtomicBool>>,
    /// One switch for each area of the electronics, so that work in one leaves the others alone.
    board_stop: Mutex<std::collections::BTreeMap<String, Arc<AtomicBool>>>,
    slice: Mutex<Slice>,
    slice_stop: Mutex<Arc<AtomicBool>>,
    flow: Mutex<Flow>,
    flow_stop: Mutex<Arc<AtomicBool>>,
    stress: Mutex<Strain>,
    stress_stop: Mutex<Arc<AtomicBool>>,
    /// Every other test.
    lab: simulate::Lab,
    /// What the design must do, and how it does.
    goals: goals::Checks,
    chat: Mutex<Chat>,
    chat_stop: Mutex<Arc<AtomicBool>>,
    /// The switch of the test an agent is running, which is not the person's.
    agent_test: Mutex<Option<Arc<AtomicBool>>>,
    /// What a suggestion would add and take away.
    compared: crate::differ::Desk,
    hints_stop: Mutex<Arc<AtomicBool>>,
    /// The model an agent is writing, while one is at work.
    live: Mutex<Option<Arc<Live>>>,
    printer: Mutex<Machine>,
    /// The search through versions.
    explore: explore::Desk,
    /// Versions side by side.
    compare: Arc<crate::compare::Table>,
    /// The model on show with its true curves, once something needs them.
    exact: crate::exact::desk::Desk,
    /// The project that is open.
    desk: Mutex<keeping::Desk>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn arg<T: DeserializeOwned>(a: &Value, k: &str) -> Result<T, String> {
    serde_json::from_value(a[k].clone()).map_err(|e| format!("{k}: {e}"))
}
/// A fresh stop switch, after pressing the previous one.
pub(crate) fn renew(m: &Mutex<Arc<AtomicBool>>) -> Arc<AtomicBool> {
    let mut g = lock(m);
    g.store(true, Ordering::Relaxed);
    *g = Arc::new(AtomicBool::new(false));
    g.clone()
}
pub(crate) fn write(path: &Path, data: &[u8]) -> Result<(), String> {
    // Whole or not at all: never leave half a project behind.
    crate::project::disk::write(path, data)
}

pub fn describe_check(c: &Check) -> String {
    let mut s = format!(
        "Size {:.1} x {:.1} x {:.1} mm, {:.1} cm³, {} piece(s), thinnest wall about {:.2} mm, {:.0} mm² on the bed.",
        c.size[0], c.size[1], c.size[2], c.volume_cm3, c.bodies, c.thinnest_mm, c.bed_contact_mm2
    );
    for i in &c.issues {
        s.push_str(&format!("\n- {}: {}", i.title, i.detail));
    }
    s
}

/// Why a figure of a wind tunnel run is withheld, if it is.
fn held_back<'a>(r: &'a cfd::Report, field: &str) -> Option<&'a str> {
    simulate::why(&r.withheld, field)
}

pub fn describe_flow(r: &cfd::Report) -> String {
    // A figure the run cannot support is told with the reason, not the number.
    let one = |name: &str, field: &str, told: String| match held_back(r, field) {
        Some(why) => format!("{name} withheld ({why})"),
        None => told,
    };
    let mut s = format!(
        "{}, {}, {}.\nFrontal area {:.1} cm², Reynolds number {:.0} (simulated at {:.0}), drag varies by {:.0}%, {}.",
        one(
            "Drag",
            "cd",
            format!("Drag {:.4} N (Cd {:.2})", r.drag_n, r.cd)
        ),
        one(
            "lift",
            "cl",
            format!("lift {:.4} N (Cl {:.2})", r.lift_n, r.cl)
        ),
        one("side force", "cs", format!("side force {:.4} N", r.side_n)),
        r.frontal_area_mm2 / 100.0,
        r.reynolds,
        r.reynolds_simulated,
        r.unsteadiness * 100.0,
        if r.settled {
            "settled"
        } else {
            "not fully settled"
        }
    );
    for n in &r.notes {
        s.push_str(&format!("\n- {n}"));
    }
    s
}

impl App {
    pub fn new(dir: PathBuf, secrets: Secrets) -> Arc<App> {
        let _ = std::fs::create_dir_all(&dir);
        files::look_in(files::folder(&dir));
        crate::materials::load(&dir);
        crate::board::library::load(&dir);
        crate::plate::profile::Own::load(&dir);
        let mut printer: Option<bambu::Printer> = std::fs::read(dir.join("printer.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        if let Some(p) = &mut printer {
            p.access_code = (secrets.get)(&p.serial).unwrap_or_default();
        }
        // The conversation goes on where it was left.
        let chat = Chat {
            chats: Chats::start(&dir),
            ..Default::default()
        };
        Arc::new(App {
            dir,
            secrets,
            model: Default::default(),
            bodies: Default::default(),
            plate: Default::default(),
            pieces: Default::default(),
            tried: Default::default(),
            try_stop: Default::default(),
            pieces_stop: Default::default(),
            rev: Default::default(),
            build_stop: Default::default(),
            board_stop: Default::default(),
            slice: Default::default(),
            slice_stop: Default::default(),
            flow: Default::default(),
            flow_stop: Default::default(),
            stress: Default::default(),
            stress_stop: Default::default(),
            lab: Default::default(),
            goals: Default::default(),
            chat: Mutex::new(chat),
            chat_stop: Default::default(),
            agent_test: Default::default(),
            compared: Default::default(),
            hints_stop: Default::default(),
            live: Default::default(),
            printer: Mutex::new(Machine {
                printer,
                ..Default::default()
            }),
            explore: Default::default(),
            compare: Default::default(),
            exact: Default::default(),
            desk: Default::default(),
        })
    }

    /// No heavy test is at work, so the search may start its next one.
    fn at_rest(&self) -> bool {
        let f = lock(&self.flow);
        let flow = f.running || f.sweep.running;
        drop(f);
        !(flow || lock(&self.stress).running || lock(&self.slice).running || self.lab.busy())
    }

    fn model(&self) -> Result<Arc<Model>, String> {
        lock(&self.model)
            .clone()
            .ok_or("There is no model yet.".into())
    }

    /// The model laid out for printing as `a["plan"]` asks, on `a["machine"]`.
    /// Everything about printing goes through here, so it all agrees.
    pub(crate) fn plate(&self, a: &Value) -> Result<Plate, String> {
        let m = self.model()?;
        let plan: Plan = arg::<Option<Plan>>(a, "plan")?.unwrap_or_default();
        let name: String = arg::<Option<String>>(a, "machine")?.unwrap_or_default();
        let kept = lock(&self.bodies)
            .as_ref()
            .filter(|p| Arc::ptr_eq(&p.0, &m) && p.1 == plan.apart)
            .map(|p| p.2.clone());
        let bodies = match kept {
            Some(b) => b,
            None => {
                let b = Arc::new(arrange::bodies(&m, plan.apart)?);
                *lock(&self.bodies) = Some((m.clone(), plan.apart, b.clone()));
                b
            }
        };
        Ok(desk::sheet(Plate::new(bodies, &plan, machine(&name)), a))
    }

    /// The same, but only if it can be printed.
    pub(crate) fn ready(&self, a: &Value) -> Result<Plate, String> {
        let p = self.plate(a)?;
        if p.spots.is_empty() {
            return Err("There is nothing on the bed that fits. Choose a piece to print, or make it smaller.".into());
        }
        if !p.complete() && a["sheet"].is_null() {
            return Err("Not everything fits on the bed. Print fewer pieces at once.".into());
        }
        Ok(p)
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }
    /// The printer that is set up and the link to it.
    pub(crate) fn linked(&self) -> Result<(bambu::Printer, Arc<bambu::Link>), String> {
        let g = lock(&self.printer);
        Ok((
            g.printer.clone().ok_or("Add a printer first.")?,
            g.link.clone().ok_or("The printer is not connected.")?,
        ))
    }

    fn show(&self, m: Model) -> u64 {
        self.exact.stop();
        *lock(&self.model) = Some(Arc::new(m));
        self.rev.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Stop everything: called when the app closes.
    pub fn stop_all(&self) {
        for s in [
            &self.build_stop,
            &self.pieces_stop,
            &self.try_stop,
            &self.slice_stop,
            &self.flow_stop,
            &self.stress_stop,
            &self.goals.stop,
            &self.chat_stop,
        ] {
            lock(s).store(true, Ordering::Relaxed);
        }
        self.lab.stop_all();
        self.explore.stop_all();
        self.exact.stop();
        self.put_away();
    }

    pub fn call(self: &Arc<Self>, name: &str, a: &Value) -> Result<Value, String> {
        let id = || arg::<String>(a, "id");
        match name {
            "start" => {
                let saved = std::fs::read_to_string(self.dir.join("session.rhai")).ok();
                let prefs: Value = std::fs::read(self.dir.join("prefs.json"))
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or_default();
                Ok(json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "script": saved.filter(|s| !s.trim().is_empty()),
                    "prefs": prefs,
                    "drawing": std::fs::read(self.dir.join("drawing.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()),
                    "examples": EXAMPLES.iter().map(|(n, s)| json!({"name": n, "script": s})).collect::<Vec<_>>(),
                    "language": script::LANGUAGE,
                    "machines": print::machines(),
                    "materials": print::materials(),
                    "slicer": bambu::slicer().map(|p| p.display().to_string()),
                    "printer": self.printer_json(),
                }))
            }
            "prefs" => write(
                &self.dir.join("prefs.json"),
                a["prefs"].to_string().as_bytes(),
            )
            .map(|_| Value::Null),
            "keep_drawing" => self.keep_drawing(&a["doc"]),
            "drawn" => {
                let mut c = lock(&self.chat);
                if c.draw.as_ref().is_some_and(|d| a["id"] == d.0) {
                    let text: String = arg(a, "text")?;
                    c.draw = None;
                    c.drawn = Some(if a["ok"] == true {
                        Ok((text, arg(a, "picture")?))
                    } else {
                        Err(text)
                    });
                }
                Ok(Value::Null)
            }
            "build" => {
                let src: String = arg(a, "script")?;
                let set: HashMap<String, f64> = arg(a, "set").unwrap_or_default();
                let stop = renew(&self.build_stop);
                let m = self.ended(script::build_upto(&src, upto(a), &set, stop.clone()));
                // Cut short is no fault of the script, so this goes first.
                if stop.load(Ordering::Relaxed) {
                    return Err("superseded".into());
                }
                let m = m?;
                self.built(&src, upto(a), !set.is_empty());
                let info = model_json(&m);
                let rev = self.show(m);
                Ok(json!({"rev": rev, "model": info}))
            }
            // The same without keeping it: the model and its file stay as they are.
            "try" => {
                let src: String = arg(a, "script")?;
                let stop = renew(&self.try_stop);
                let m = script::build_upto(&src, upto(a), &HashMap::new(), stop.clone());
                if stop.load(Ordering::Relaxed) {
                    return Err("superseded".into());
                }
                let m = m?;
                let info = model_json(&m);
                *lock(&self.tried) = Some(Arc::new(m));
                Ok(info)
            }
            // Where each marked piece of a script ended up in the model.
            "pieces" => {
                let src: String = arg(a, "script")?;
                let set: HashMap<String, f64> = arg(a, "set").unwrap_or_default();
                let stop = renew(&self.pieces_stop);
                let list = script::pieces_upto(&src, upto(a), &set, stop.clone())?;
                if stop.load(Ordering::Relaxed) {
                    return Err("superseded".into());
                }
                let meshes: Vec<Mesh> = list.iter().map(|p| Mesh::from_solid(&p.1.shape)).collect();
                let info: Vec<Value> = list
                    .iter()
                    .zip(&meshes)
                    .map(|((part, p), m)| {
                        let (lo, hi) = m.bounds();
                        json!({"id": p.id, "part": part, "within": p.within, "cut": p.cut,
                            "min": lo, "max": hi, "volume": m.volume(), "lin": p.lin, "at": p.at})
                    })
                    .collect();
                *lock(&self.pieces) = Arc::new(meshes);
                Ok(json!(info))
            }
            // Mass, middle, clashes, fits and round holes of the model on show.
            "facts" => {
                let m = self.model()?;
                Ok(json!(inspect::facts(&m)))
            }
            // The model's exact shapes: whether each part has one, or why not,
            // and what picked faces, edges and corners truly are.
            "exact" => self.exact.call(&self.model()?, a),
            // How far parts keep from each other: every pair closer than
            // "least", or just the two in "pair".
            "clearance" => {
                let m = self.model()?;
                let pair: Option<[usize; 2]> = arg(a, "pair")?;
                Ok(json!(inspect::clearance(&m, arg(a, "least")?, pair)?))
            }
            n if n.starts_with("materials_") => crate::materials::call(n, a, &self.dir),
            n if n.starts_with("compare_") => self.compare.call(n, a),
            n if n.starts_with("report_") => {
                let m = self.model()?;
                let printing = a["material"].as_str().unwrap_or("");
                let have = crate::report::Have {
                    model: &m,
                    script: a["script"].as_str().unwrap_or(""),
                    printing,
                    goals: self.goals.list(&m, printing),
                    tests: [self.goals.tests(&m, printing), self.tested(&m)]
                        .into_iter()
                        .flatten()
                        .collect(),
                };
                crate::report::call(n, a, &have)
            }
            n if n.starts_with("calc_") => {
                let m = self.model().ok();
                crate::calc::call(n, a, m.as_deref(), a["printing"].as_str().unwrap_or(""))
            }
            // The catalogue, the bill of materials, dragging, build order.
            "assembly" => crate::assembly::call(|| self.model(), a),
            // Everything about a sketch, asked by the window it is drawn in.
            "sketch" => script::drawn::call(a),
            // Views, corners and tables for the drawing window.
            // Letters for a printout need no model.
            "drawing" if a["do"] == "letters" => {
                crate::drawing::letters(a["text"].as_str().unwrap_or(""))
            }
            "drawing" => crate::drawing::call(&*self.model()?, a),
            "bake" => {
                let src: String = arg(a, "script")?;
                let p = Param {
                    name: arg(a, "name")?,
                    value: arg(a, "value")?,
                    min: 0.0,
                    max: 0.0,
                    whole: arg(a, "whole")?,
                };
                Ok(json!(script::bake_param(&src, &p)))
            }
            "check" => {
                let m = self.model()?;
                let mut c = print::check(
                    &m,
                    machine(&arg::<String>(a, "machine")?),
                    material(&arg::<String>(a, "material")?),
                );
                rolled(&m, &mut c);
                Ok(json!(c))
            }
            "plate" => {
                let p = Arc::new(self.plate(a)?);
                let mut c = print::check_plate(
                    &p,
                    material(&arg::<String>(a, "material")?),
                    &arg::<slicer::Settings>(a, "settings")?,
                );
                rolled(&*self.model()?, &mut c);
                let c = Arc::new(c);
                let mut v = plate_json(&p, &c);
                v["dabs"] = desk::shown(&p, &desk::extras(a)?);
                v["sheets"] = desk::shared(self, &p, a)?;
                *lock(&self.plate) = Some((p, c));
                Ok(v)
            }
            // Turn one piece; gives back its new turn for the plan.
            "lay" => {
                let p = self.plate(a)?;
                let i: usize = arg(a, "piece")?;
                let b = p.bodies.get(i).ok_or("That piece is gone.")?;
                let now = p.plan.pieces.get(&b.key).copied().unwrap_or_default();
                arrange::lay(b, &now.turn, &arg::<Lay>(a, "how")?).map(|t| json!(t))
            }
            // Seconds and grams of each sliced layer.
            "layers" => Ok(json!(
                lock(&self.slice).print.as_ref().map(|p| p.each.clone())
            )),
            "open" => {
                let p: PathBuf = arg(a, "path")?;
                if std::fs::metadata(&p).is_ok_and(|m| m.len() > 80_000_000) {
                    return Err("That file is too large to open here.".into());
                }
                // Older drawings are not always UTF-8.
                let b = std::fs::read(&p).map_err(|e| {
                    format!(
                        "Could not open {}: {}",
                        p.display(),
                        crate::project::disk::why(&e)
                    )
                })?;
                let text = String::from_utf8_lossy(&b);
                files::opened(&p, &text, &self.dir);
                Ok(json!(text))
            }
            "save" => {
                let (p, kind): (PathBuf, String) = (arg(a, "path")?, arg(a, "kind")?);
                let data = match kind.as_str() {
                    "script" => arg::<String>(a, "script")?.into_bytes(),
                    "text" => arg::<String>(a, "text")?.into_bytes(),
                    // One character per byte, as a PDF is written.
                    "bytes" => arg::<String>(a, "text")?.chars().map(|c| c as u8).collect(),
                    // From the Print tab: as it lies on the bed.
                    "stl" if a["plan"].is_object() => self.ready(a)?.stl(),
                    "3mf" if a["plan"].is_object() && a["settings"].is_object() => {
                        let p = self.ready(a)?;
                        let whom = desk::whom(a, &p.machine);
                        desk::threemf(&p, &desk::extras(a)?, &arg(a, "settings")?, whom)
                    }
                    "3mf" if a["plan"].is_object() => self.ready(a)?.threemf(),
                    "stl" => export::stl(&self.model()?.printed().mesh),
                    "3mf" => export::threemf(&self.model()?.printed().parts),
                    // For other CAD programs: every part, bought ones too.
                    "step" => {
                        let name = p.file_stem().and_then(|s| s.to_str());
                        self.exact
                            .step(&self.model()?, name.unwrap_or("Tessel model"))?
                    }
                    "png" => {
                        let m = self.model()?;
                        raster::sheet(&m.parts, &m.mesh, 700).png()
                    }
                    "gcode" => match &lock(&self.slice).print {
                        Some(p) => p.gcode.clone().into_bytes(),
                        None => return Err("Slice the model first.".into()),
                    },
                    k => return Err(format!("unknown file kind {k}")),
                };
                write(&p, &data)?;
                if kind == "script" {
                    files::saved(&p, &String::from_utf8_lossy(&data))?;
                }
                Ok(json!(p))
            }
            // STEP, STL and 3MF files from other programs.
            n if n.starts_with("import_") => files::call(n, a, &self.dir),
            "slice" => self.start_slice(a),
            "slice_stop" => Ok(json!(lock(&self.slice_stop).store(true, Ordering::Relaxed))),
            "flow" => {
                let s: cfd::Settings = arg(a, "settings")?;
                self.start_flow(
                    s,
                    serde_json::from_value(a.clone()).map_err(|e| e.to_string())?,
                )
            }
            // How many times as long narrow gaps make a run, before it.
            "flow_ahead" => Ok(json!(cfd::gap_work(
                &self.model()?.mesh,
                &arg(a, "settings")?
            )?)),
            "flow_stop" => Ok(json!(lock(&self.flow_stop).store(true, Ordering::Relaxed))),
            "flow_sweep" => self.start_sweep(arg(a, "settings")?, arg(a, "sweep")?),
            // Probes, the wake, the surface and files: all read the last run.
            n if n.starts_with("flow_") => {
                let (field, mesh, report, settings, table) = {
                    let f = lock(&self.flow);
                    (
                        f.field.clone(),
                        f.mesh.clone(),
                        f.report.clone(),
                        f.settings.clone(),
                        f.sweep.table.clone(),
                    )
                };
                flowdata::call(
                    n,
                    a,
                    &flowdata::Have {
                        field: field.as_deref(),
                        report: report.as_ref(),
                        settings: settings.as_ref(),
                        mesh: mesh.as_deref(),
                        table: table.as_ref(),
                    },
                )
            }
            "stress" => self.start_stress(a),
            // The circuit and its board. Work with "long" stops what its area did before.
            "board" => {
                let area = a["area"].as_str().unwrap_or("").to_string();
                let stop = Arc::new(AtomicBool::new(false));
                if a["long"] == true
                    && let Some(old) = lock(&self.board_stop).insert(area, stop.clone())
                {
                    old.store(true, Ordering::Relaxed);
                }
                // How it sits in the case needs the model as it is built now.
                if a["area"] == "physical" && a["do"] == "fit" {
                    let d = crate::board::read(a)?;
                    return crate::board::physical::fit(&d, self.model().ok().as_deref());
                }
                crate::board::call(a, &stop)
            }
            "board_stop" => Ok(json!(
                (lock(&self.board_stop).get(a["area"].as_str().unwrap_or("")))
                    .map(|s| s.store(true, Ordering::Relaxed))
                    .is_some()
            )),
            "build_stop" => Ok(json!(lock(&self.build_stop).store(true, Ordering::Relaxed))),
            "stress_stop" => Ok(json!(
                lock(&self.stress_stop).store(true, Ordering::Relaxed)
            )),
            "making" => Ok(json!(crate::making::check(&*self.model()?))),
            "flat_pattern" => {
                crate::making::flat_pattern(&*self.model()?, arg(a, "part")?).map(|s| json!(s))
            }
            "making_flat" => Ok(json!(crate::making::flat(
                &*self.model()?,
                arg(a, "part")?
            )?)),
            "making_cost" => crate::making::cost::ask(a),
            "cut_list" => crate::making::cuts(&*self.model()?, arg(a, "part")?, a),
            "making_bars" => Ok(json!(crate::frame::profiles::all())),
            "stress_materials" => Ok(json!(stressdata::materials())),
            "sim_run" => {
                let kind: String = arg(a, "kind")?;
                let printing: String = arg::<Option<String>>(a, "material")?.unwrap_or_default();
                let ask = a["settings"].clone();
                simulate::Lab::start(self, |s| &s.lab, &kind, self.model()?, ask, &printing)
                    .map(|_| Value::Null)
            }
            "sim_stop" => {
                lock(self.lab.switch(&arg::<String>(a, "kind")?)?).store(true, Ordering::Relaxed);
                Ok(Value::Null)
            }
            // The whole report, fetched once: "poll" only says there is one.
            "sim_report" => match self.kept_report(&arg::<String>(a, "kind")?) {
                Some(r) => Ok(r),
                None => self.lab.report(&arg::<String>(a, "kind")?),
            },
            // How each goal stands. "poll" says when to ask again.
            "goals" => {
                let printing: String = arg::<Option<String>>(a, "material")?.unwrap_or_default();
                Ok(self.kept_goals(json!(self.goals.list(&self.model()?, &printing))))
            }
            "goals_run" => {
                let printing: String = arg::<Option<String>>(a, "material")?.unwrap_or_default();
                let only: Option<Vec<usize>> = arg(a, "only")?;
                let (m, app) = (self.model()?, self.clone());
                let stop = renew(&self.goals.stop);
                self.goals.begin();
                std::thread::spawn(move || {
                    let _ = app.goals.run(&m, &printing, only.as_deref(), &stop);
                });
                Ok(Value::Null)
            }
            "goals_stop" => Ok(json!(lock(&self.goals.stop).store(true, Ordering::Relaxed))),
            "accounts" => Ok(json!(agent::accounts())),
            "skills" => Ok(json!(skills::all(&arg::<String>(a, "dir")?))),
            "sign_in" => agent::sign_in(&arg::<String>(a, "tool")?, &arg::<String>(a, "dir")?)
                .map(|_| Value::Null),
            "ask" => self.start_chat(a),
            "ask_stop" => {
                self.stop_chat();
                Ok(Value::Null)
            }
            "attach" => {
                let data = from_base64(&arg::<String>(a, "data")?);
                let kept = attach::keep(&self.attachments(), &arg::<String>(a, "name")?, &data)?;
                Ok(json!(kept))
            }
            "chats" => Ok(lock(&self.chat)
                .chats
                .list(a["find"].as_str().unwrap_or(""))),
            "chat_new" => Ok(json!(lock(&self.chat).chats.fresh())),
            "chat_open" => lock(&self.chat).chats.open(&id()?).map(|_| Value::Null),
            "chat_rename" => (lock(&self.chat).chats)
                .rename(&id()?, &arg::<String>(a, "title")?)
                .map(|_| Value::Null),
            "chat_delete" => lock(&self.chat).chats.delete(&id()?).map(|_| Value::Null),
            "chat_restore" => lock(&self.chat).chats.restore(&id()?).map(|_| Value::Null),
            "offer" => (lock(&self.chat).chats.offer(&id()?, a["board"] == true)).map(|o| json!(o)),
            "offer_set" => {
                let done = serde_json::from_value(a.clone()).map_err(|e| e.to_string())?;
                (lock(&self.chat).chats)
                    .settle_offer(&id()?, arg(a, "rev")?, &done, a["board"] == true)
                    .map(|b| json!(b))
            }
            "compare" => {
                let printing: String = arg(a, "material").unwrap_or_default();
                let (m, src) = (self.model()?, arg::<String>(a, "script")?);
                (self.compared).run(&m, &src, material(&printing).density, &|m| {
                    self.goals.list(m, &printing)
                })
            }
            "hints" => {
                let (mach, mat): (String, String) = (arg(a, "machine")?, arg(a, "material")?);
                let (m, stop) = (self.model()?, renew(&self.hints_stop));
                let goals = self.goals.list(&m, &mat);
                crate::hints::find(&m, machine(&mach), material(&mat), &goals, &stop)
                    .map(|l| json!(l))
            }
            "chat_model" => lock(&self.chat).chats.model(&id()?).map(|s| json!(s)),
            "poll" => Ok(self.poll(a["chat"].as_u64().unwrap_or(0) as usize, a["of"].as_str())),
            "printer_find" => bambu::discover(4.0).map(|l| json!(l)),
            "printer_connect" => self.printer_connect(a),
            "printer_forget" => {
                *lock(&self.printer) = Machine::default();
                let _ = std::fs::remove_file(self.dir.join("printer.json"));
                Ok(Value::Null)
            }
            "printer_do" => {
                let link = lock(&self.printer)
                    .link
                    .clone()
                    .ok_or("The printer is not connected.")?;
                match a["what"].as_str() {
                    Some("pause") => link.pause(),
                    Some("resume") => link.resume(),
                    Some("stop") => link.stop(),
                    _ => Err("unknown printer command".into()),
                }
                .map(|_| Value::Null)
            }
            "printer_send" => self.printer_send(a),
            // Give the model to Bambu Studio to finish by hand.
            "handoff" => {
                let tool = bambu::slicer().ok_or("Bambu Studio is not installed.")?;
                let file = self.dir.join("prints").join("tessel.3mf");
                std::fs::create_dir_all(self.dir.join("prints")).map_err(|e| e.to_string())?;
                let quality: slicer::Settings =
                    arg::<Option<_>>(a, "settings")?.unwrap_or_default();
                let whom = crate::plate::files::For::Bambu;
                let data = desk::threemf(&self.ready(a)?, &desk::extras(a)?, &quality, whom);
                write(&file, &data)?;
                let bundle = tool
                    .ancestors()
                    .find(|p| p.extension().is_some_and(|e| e == "app"));
                let r = match bundle {
                    Some(app) => std::process::Command::new("open")
                        .arg("-a")
                        .arg(app)
                        .arg(&file)
                        .spawn(),
                    None => std::process::Command::new(&tool).arg(&file).spawn(),
                };
                r.map(|_| Value::Null)
                    .map_err(|e| format!("Bambu Studio did not open: {e}"))
            }
            n if n.starts_with("explore_") => {
                explore::Desk::call(self, |s| &s.explore, App::at_rest, &self.dir, n, a)
            }
            n if n.starts_with("print_") => desk::call(self, n, a),
            n if n.starts_with("work_") => self.work(n, a),
            _ => Err(format!("unknown call {name}")),
        }
    }

    /// Bulk numbers for the 3D view, little-endian.
    pub fn bin(&self, name: &str) -> Result<Vec<u8>, String> {
        if let Some(id) = name.strip_prefix("file:") {
            let p = attach::file(&self.attachments(), id).ok_or("That file is gone.")?;
            return std::fs::read(p).map_err(|e| e.to_string());
        }
        if let Some(b) = self.kept_bin(name) {
            return Ok(b);
        }
        let mut out = Vec::new();
        // "rake:" and its two ends and line count: the lines through it, kept
        // to the real surface, as "streamlines" sends them.
        if let Some(r) = name.strip_prefix("rake:") {
            let v: Vec<f32> = r.split(',').filter_map(|v| v.parse().ok()).collect();
            let [ax, ay, az, bx, by, bz, n] = v[..] else {
                return Err("A rake needs two ends and a count.".into());
            };
            let (f, mesh) = {
                let s = lock(&self.flow);
                (s.field.clone().ok_or("No airflow yet.")?, s.mesh.clone())
            };
            let n = (n as usize).clamp(1, 400);
            let seeds: Vec<[f32; 3]> = (0..n)
                .map(|i| {
                    let t = if n > 1 {
                        i as f32 / (n - 1) as f32
                    } else {
                        0.5
                    };
                    [ax + (bx - ax) * t, ay + (by - ay) * t, az + (bz - az) * t]
                })
                .collect();
            let wall = mesh.map(|m| crate::wall::Wall::new(&m, f.cell));
            let lines: Vec<_> = cfd::paths_through(&f, wall.as_ref(), &seeds)
                .into_iter()
                .filter(|l| l.len() >= 2)
                .collect();
            out.extend((lines.len() as u32).to_le_bytes());
            for l in lines {
                out.extend((l.len() as u32).to_le_bytes());
                floats(&mut out, l.into_iter().flatten());
            }
            return Ok(out);
        }
        if simulate::KINDS.contains(&name.split('.').next().unwrap_or(name)) {
            return self.lab.bin(name);
        }
        match name {
            // parts, then each as put() writes it
            "mesh" | "live" => {
                // The model an agent is in the middle of, or the finished one.
                let live = if name == "live" {
                    self.live().and_then(|l| l.frame())
                } else {
                    None
                };
                let model = if name == "live" {
                    None
                } else {
                    Some(self.model()?)
                };
                let parts = match (&live, &model) {
                    (Some(f), _) => &f.parts,
                    (_, Some(m)) => &m.parts,
                    _ => return Err("nothing is being built".into()),
                };
                // A live frame says what it is itself, as the next may be here
                // already: its number, the active part, then colours and names.
                if let Some(f) = &live {
                    let active = f.active.map_or(u32::MAX, |a| a as u32);
                    out.extend(
                        [f.rev as u32, active, parts.len() as u32]
                            .map(u32::to_le_bytes)
                            .concat(),
                    );
                    for p in parts {
                        let name = p
                            .name
                            .bytes()
                            .fold(5381u32, |h, b| h.wrapping_mul(33) ^ u32::from(b));
                        let [r, g, b] = p.color.map(u32::from);
                        out.extend([r, g, b, name].map(u32::to_le_bytes).concat());
                    }
                }
                out.extend((parts.len() as u32).to_le_bytes());
                for p in parts {
                    put(&mut out, &p.mesh);
                }
            }
            // The pieces of the last "plate", each centred and standing on zero:
            // piece count; per piece its body, part count and mark count; per
            // part r g b, then as put() writes it; per mark 0 overhang or
            // 1 thin wall, corner count and corners
            "plate" => {
                let (p, c) = lock(&self.plate)
                    .clone()
                    .ok_or("Nothing is laid out yet.")?;
                let int = |out: &mut Vec<u8>, n: usize| out.extend((n as u32).to_le_bytes());
                int(&mut out, p.pieces.len());
                for piece in &p.pieces {
                    let b = &p.bodies[piece.body];
                    let marks: Vec<_> = c.marks.iter().filter(|m| m.body == piece.body).collect();
                    int(&mut out, piece.body);
                    int(&mut out, b.parts.len());
                    int(&mut out, marks.len());
                    for (_, color, mesh) in &b.parts {
                        color.iter().for_each(|v| int(&mut out, *v as usize));
                        put(&mut out, &piece.part(mesh, p.plan.scale));
                    }
                    for m in marks {
                        int(&mut out, usize::from(m.kind == "thin"));
                        int(&mut out, m.tris.len() * 3);
                        floats(&mut out, m.tris.iter().flatten().flatten().copied());
                    }
                }
            }
            "compare" => out = self.compared.bin(put),
            "try" => {
                let m = lock(&self.tried).clone().ok_or("Nothing is being tried.")?;
                out.extend((m.parts.len() as u32).to_le_bytes());
                m.parts.iter().for_each(|p| put(&mut out, &p.mesh));
            }
            // How thick the wall is at every triangle, in the order of "mesh":
            // per part its triangle count, then mm
            "thickness" => {
                let all = inspect::thickness(&*self.model()?);
                out.extend((all.len() as u32).to_le_bytes());
                for l in all {
                    out.extend((l.len() as u32).to_le_bytes());
                    floats(&mut out, l);
                }
            }
            // The marked pieces, in the order the "pieces" call listed them.
            "pieces" => {
                let list = lock(&self.pieces).clone();
                out.extend((list.len() as u32).to_le_bytes());
                list.iter().for_each(|m| put(&mut out, m));
            }
            // layers, segments, bead width, then layer ends, heights, segments
            "toolpaths" => {
                let s = lock(&self.slice);
                let p = s.print.clone().ok_or("Nothing is sliced yet.")?;
                let bed = machine(&s.machine).bed;
                drop(s);
                let (mut ends, mut segs) = (Vec::new(), Vec::new());
                for l in &p.layers {
                    for path in &l.paths {
                        for w in path.pts.windows(2) {
                            segs.extend(
                                [
                                    w[0][0] - bed[0] / 2.0,
                                    w[0][1] - bed[1] / 2.0,
                                    w[1][0] - bed[0] / 2.0,
                                    w[1][1] - bed[1] / 2.0,
                                ]
                                .map(|v| v as f32),
                            );
                            segs.push((path.kind as usize + 16 * path.tool) as f32);
                        }
                    }
                    ends.push((segs.len() / 5) as u32);
                }
                out.extend((p.layers.len() as u32).to_le_bytes());
                out.extend(((segs.len() / 5) as u32).to_le_bytes());
                floats(&mut out, [p.width as f32]);
                ends.iter().for_each(|e| out.extend(e.to_le_bytes()));
                floats(&mut out, p.layers.iter().map(|l| l.z as f32));
                floats(&mut out, segs);
            }
            // dims, origin, cell, then vx vy vz cp per cell
            "field" => {
                let f = lock(&self.flow).field.clone().ok_or("No airflow yet.")?;
                f.dims
                    .iter()
                    .for_each(|d| out.extend((*d as u32).to_le_bytes()));
                floats(&mut out, f.origin);
                floats(&mut out, [f.cell]);
                floats(&mut out, f.data.iter().flatten().copied());
            }
            // dims, origin, cell, then movement (mm) and stress (MPa) per cell
            "stress" => {
                let f = (lock(&self.stress).shown.clone()).ok_or("No stress check yet.")?;
                out = f.bytes();
            }
            // lines, then per line: point count, x y z speed per point
            "streamlines" => {
                let (f, dir, mesh) = {
                    let s = lock(&self.flow);
                    (
                        s.field.clone().ok_or("No airflow yet.")?,
                        s.direction.clone(),
                        s.mesh.clone(),
                    )
                };
                // Along the real surface, not the grid's cubes of it.
                let wall = mesh.map(|m| crate::wall::Wall::new(&m, f.cell));
                let lines = cfd::streamlines_along(&f, wall.as_ref(), &dir, 150);
                out.extend((lines.len() as u32).to_le_bytes());
                for l in lines {
                    out.extend((l.len() as u32).to_le_bytes());
                    floats(&mut out, l.into_iter().flatten());
                }
            }
            _ => return Err(format!("unknown data {name}")),
        }
        Ok(out)
    }

    fn start_slice(self: &Arc<Self>, a: &Value) -> Result<Value, String> {
        let (job, s) = desk::work(self, a)?;
        let mach: String = arg(a, "machine")?;
        let stop = renew(&self.slice_stop);
        *lock(&self.slice) = Slice {
            running: true,
            machine: mach.clone(),
            ..Default::default()
        };
        let app = self.clone();
        std::thread::spawn(move || {
            let r = guard(|| slicer::slice_job(&job, &s, machine(&mach), &stop));
            if !Arc::ptr_eq(&stop, &lock(&app.slice_stop)) {
                return; // a newer slice took over
            }
            let mut st = lock(&app.slice);
            st.running = false;
            match r {
                Ok(p) => st.print = Some(Arc::new(p)),
                Err(e) => st.error = Some(e),
            }
        });
        Ok(Value::Null)
    }

    fn run_flow(
        &self,
        m: &Model,
        s: &cfd::Settings,
        blow: &simulate::Blow,
        stop: &Arc<AtomicBool>,
    ) -> Result<cfd::Report, String> {
        {
            let mut f = lock(&self.flow);
            let (rev, sweep) = (f.field_rev, std::mem::take(&mut f.sweep));
            *f = Flow {
                running: true,
                field_rev: rev,
                direction: s.direction.clone(),
                settings: Some(s.clone()),
                blow: blow.clone(),
                mesh: Some(Arc::new(m.mesh.clone())),
                sweep,
                ..Default::default()
            };
        }
        let mine = || Arc::ptr_eq(stop, &lock(&self.flow_stop));
        let r = guard(|| {
            simulate::blow(m, s, blow, stop, &|p, field, history| {
                if !mine() {
                    return;
                }
                let mut f = lock(&self.flow);
                f.progress = p;
                f.history = history.to_vec();
                if let Some(x) = field {
                    f.field = Some(Arc::new(x));
                    f.field_rev += 1;
                }
            })
        });
        if !mine() {
            return Err("Stopped.".into());
        }
        let mut f = lock(&self.flow);
        f.running = false;
        match r {
            Ok((report, field)) => {
                f.progress = 1.0;
                f.history = report.history.clone();
                f.field = Some(Arc::new(field));
                f.field_rev += 1;
                f.report = Some(report.clone());
                Ok(report)
            }
            Err(e) => {
                f.error = Some(e.clone());
                Err(e)
            }
        }
    }

    fn start_flow(
        self: &Arc<Self>,
        s: cfd::Settings,
        blow: simulate::Blow,
    ) -> Result<Value, String> {
        let m = self.model()?;
        let stop = renew(&self.flow_stop);
        lock(&self.flow).running = true;
        let app = self.clone();
        std::thread::spawn(move || {
            let _ = app.run_flow(&m, &s, &blow, &stop);
        });
        Ok(Value::Null)
    }

    /// The wind of the last tunnel run, to push on the model with.
    fn wind(&self, m: &Model, job: &stressdata::Job) -> Result<(Arc<cfd::Field>, f64), String> {
        if !job.whole {
            return Err(
                "The wind can only push on the whole model, as the tunnel saw it. Check all parts at once, or leave the wind out."
                    .into(),
            );
        }
        let f = lock(&self.flow);
        if !f.blow.spinners.is_empty() {
            return Err("The last wind tunnel run had parts turning in it, and their pressures cannot be added here. Run it once with nothing turning.".into());
        }
        let same = f.mesh.as_ref().is_some_and(|k| k.verts == m.mesh.verts);
        match (&f.field, &f.report, &f.settings) {
            (Some(field), Some(r), Some(s)) if same && !f.running => {
                if let Some(w) = r.withheld.iter().find(|w| w.starts_with("cp_vertex")) {
                    let why = w.split_once(": ").map_or("", |w| w.1);
                    return Err(format!(
                        "The wind tunnel holds its pressures back for that run: {why}."
                    ));
                }
                let (density, _) = flowdata::fluid(&s.fluid).ok_or("unknown fluid")?;
                Ok((field.clone(), 0.5 * density * s.speed * s.speed))
            }
            _ => Err("Run the wind tunnel on this model first, then add its wind.".into()),
        }
    }

    /// Check a part and keep the answer for the window. `stop` is in place as
    /// the current switch; when another takes its place this one keeps quiet.
    fn run_stress(
        &self,
        m: &Arc<Model>,
        ask: &stressdata::Ask,
        job: &stressdata::Job,
        stop: &Arc<AtomicBool>,
    ) -> Result<String, String> {
        let wind = ask.wind.then(|| self.wind(m, job)).transpose()?;
        let mut job = job.clone();
        self.lab.moving_loads(m, ask, &mut job)?;
        let warm = self.lab.warmth(m, ask, &job)?;
        let job = &job;
        {
            let mut st = lock(&self.stress);
            *st = Strain {
                running: true,
                rev: st.rev,
                ask: Some(ask.clone()),
                what: job.what.clone(),
                parts: job.parts.clone(),
                material: Some(job.settings.material.clone()),
                of: Some(m.clone()),
                ..Default::default()
            };
        }
        let mine = || Arc::ptr_eq(stop, &lock(&self.stress_stop));
        let r = guard(|| {
            let wind = wind.as_ref().map(|(field, pascals)| stress::Wind {
                field,
                pascals: *pascals,
            });
            let options = stress::Options {
                wind,
                heat: warm.as_ref().map(simulate::Warmth::on),
            };
            job.run(&options, stop, &|p| {
                if mine() {
                    lock(&self.stress).progress = p;
                }
            })
            .map(|(r, f)| (r, stressdata::shown(&f)))
        });
        if !mine() {
            return Err("Stopped.".into());
        }
        let mut st = lock(&self.stress);
        st.running = false;
        match r {
            Ok((report, shown)) => {
                let withheld = stressdata::withheld(&report, job);
                let said = stressdata::describe(&report, job, &withheld);
                st.progress = 1.0;
                st.notes = [job.notes.clone(), report.notes.clone()].concat();
                st.withheld = withheld;
                st.careful = job.careful.clone();
                st.report = Some(report);
                st.shown = Some(Arc::new(shown));
                st.rev += 1;
                Ok(said)
            }
            Err(e) => {
                // The solver has its own words for this; the window knows ours.
                let e = if stop.load(Ordering::Relaxed) {
                    "Stopped.".into()
                } else {
                    e
                };
                st.error = Some(e.clone());
                Err(e)
            }
        }
    }

    fn start_stress(self: &Arc<Self>, a: &Value) -> Result<Value, String> {
        let m = self.model()?;
        let ask: stressdata::Ask = arg(a, "settings")?;
        let printing: String = arg::<Option<String>>(a, "material")?.unwrap_or_default();
        let job = stressdata::job(&m, &ask, &printing)?;
        // Said now, not by a run that ends at once.
        if ask.wind {
            self.wind(&m, &job)?;
        }
        self.lab.moving_loads(&m, &ask, &mut job.clone())?;
        self.lab.warmth(&m, &ask, &job)?;
        let stop = renew(&self.stress_stop);
        lock(&self.stress).running = true;
        let app = self.clone();
        std::thread::spawn(move || {
            let _ = app.run_stress(&m, &ask, &job, &stop);
        });
        Ok(Value::Null)
    }

    /// One run after another for a polar. It shares the tunnel's stop switch,
    /// so a sweep and a single run never fight over the processor.
    fn start_sweep(
        self: &Arc<Self>,
        s: cfd::Settings,
        sw: flowdata::Sweep,
    ) -> Result<Value, String> {
        let m = self.model()?;
        sw.values()?;
        let stop = renew(&self.flow_stop);
        {
            let mut f = lock(&self.flow);
            f.running = false;
            f.sweep = flowdata::Sweeping {
                running: true,
                ..Default::default()
            };
        }
        let app = self.clone();
        std::thread::spawn(move || {
            let mine = || Arc::ptr_eq(&stop, &lock(&app.flow_stop));
            let r = guard(|| {
                flowdata::sweep(&m.mesh, &s, &sw, &stop, &|p, table| {
                    if mine() {
                        let mut f = lock(&app.flow);
                        f.sweep.progress = p;
                        if f.sweep.table.as_ref().map(|t| t.rows.len()) != Some(table.rows.len()) {
                            f.sweep.table = Some(table.clone());
                        }
                    }
                })
            });
            // Stopped by hand it keeps the rows it has; a newer job owns the rest.
            let mut f = lock(&app.flow);
            if !mine() && !f.sweep.running {
                return;
            }
            f.sweep.running = false;
            match r {
                Ok(t) => f.sweep.table = Some(t),
                Err(e) if e == "Stopped." => {}
                Err(e) => f.sweep.error = Some(e),
            }
        });
        Ok(Value::Null)
    }

    fn attachments(&self) -> PathBuf {
        self.dir.join("attachments")
    }

    fn start_chat(self: &Arc<Self>, a: &Value) -> Result<Value, String> {
        let request: String = arg(a, "text")?;
        // What the person has chosen on screen, for "this" and "here".
        let about: Option<String> = arg(a, "about").unwrap_or(None);
        let script: String = arg(a, "script")?;
        let drawing: Option<String> = arg(a, "drawing").unwrap_or(None);
        let circuit: Option<Design> = match &a["circuit"] {
            Value::Null => None,
            v => Some(
                serde_json::from_value(v.clone())
                    .map_err(|e| format!("The circuit could not be read: {e}."))?,
            ),
        };
        let level: agent::Level = arg(a, "level").unwrap_or_default();
        let offer: Option<String> = arg(a, "offer").unwrap_or(None);
        let account: Account = arg(a, "account")?;
        let model: String = arg(a, "model").unwrap_or_default();
        let effort: String = arg(a, "effort").unwrap_or_default();
        let review: bool = arg(a, "review").unwrap_or(false);
        let (mach, mat): (String, String) = (arg(a, "machine")?, arg(a, "material")?);
        let web: bool = arg(a, "web").unwrap_or(false);
        let off: Option<Vec<String>> = arg(a, "skillsOff").ok();
        let fresh: Vec<Attachment> = arg(a, "files").unwrap_or_default();
        let folder = self.attachments();
        if let Some(f) = fresh.iter().find(|f| f.path(&folder).is_none()) {
            return Err(format!("{} is gone. Attach it again.", f.name));
        }
        if account.tool != "claude" && fresh.iter().any(|f| f.kind == "pdf") {
            return Err(
                "Codex cannot open PDFs here. Attach a picture of the page instead.".into(),
            );
        }
        let asked = match &about {
            Some(what) => format!("{request}\n\n(Chosen on screen as they asked: {what}.)"),
            None => request.clone(),
        };
        let (history, files, run, wired) = {
            let mut c = lock(&self.chat);
            if c.running {
                return Err("The agent is still working on the last request.".into());
            }
            c.chats.begin(a["chat"].as_str().unwrap_or(""))?;
            c.turn = Turn {
                level,
                base: script.clone(),
                circuit: circuit.as_ref().map(|d| json!(d).to_string()),
                doc: arg(a, "doc").unwrap_or_default(),
                name: arg(a, "name").unwrap_or_default(),
                asked: request.lines().next().unwrap_or("").into(),
                made: 0,
            };
            let k = c.chats.work();
            k.script = script.clone();
            let old = k.talk.clone();
            // The circuit in words, with what it suggested and still stands.
            let wired = circuit.as_ref().map(|d| {
                let last = k.circuit.as_ref().filter(|o| {
                    o.state == "open"
                        && o.level == agent::Level::Suggest
                        && a["doc"] == json!(o.doc)
                });
                let last = last.and_then(|o| serde_json::from_str::<Design>(&o.script).ok());
                let last = last.map_or(String::new(), |l| said::news(d, &l));
                (said::write(d), last)
            });
            // What came with earlier messages can still be asked about.
            let mut files: Vec<_> = k
                .files()
                .into_iter()
                .filter(|f| !fresh.iter().any(|n| n.id == f.id))
                .collect();
            files.drain(..files.len().saturating_sub(6));
            let files: Vec<agent::File> = (files.into_iter().map(|f| (f, false)))
                .chain(fresh.iter().cloned().map(|f| (f, true)))
                .filter_map(|(f, fresh)| {
                    let path = f.path(&folder)?;
                    Some(agent::File {
                        path,
                        fresh,
                        what: f,
                    })
                })
                .collect();
            k.items
                .push(json!({"kind": "say", "who": "You", "text": request, "files": a["files"], "about": a["pointed"]}));
            let mut said = asked.clone();
            for f in &fresh {
                said.push_str(&format!("\n(attached {})", f.name));
            }
            k.talk.push((Who::You, said));
            let _ = c.chats.keep();
            c.running = true;
            c.run += 1;
            c.status = "Starting".into();
            let run = c.run;
            (old, files, run, wired)
        };
        let stop = renew(&self.chat_stop);
        let app = self.clone();
        // It talks about the model as it was when it was asked.
        let shape = self.model().ok();
        let mut skills = skills::all(&account.dir);
        match &off {
            Some(off) => skills.retain(|s| !off.contains(&s.name)),
            None => skills.clear(),
        }
        std::thread::spawn(move || {
            let shop = Shop {
                app: &app,
                machine: mach,
                material: mat,
                cancel: &stop,
                built: Mutex::new(shape),
                wired: Mutex::new(circuit.unwrap_or_default()),
            };
            let job = agent::Job {
                account: &account,
                model: &model,
                effort: &effort,
                request: &asked,
                script: &script,
                level,
                offer: offer.as_deref(),
                drawing: drawing.as_deref(),
                circuit: wired
                    .as_ref()
                    .map(|(now, last)| (now.as_str(), last.as_str())),
                history: &history,
                files: &files,
                web,
                skills: &skills,
                review,
                cancel: &stop,
            };
            let live = Arc::new(Live::default());
            *lock(&app.live) = Some(live.clone());
            let r = std::thread::scope(|t| {
                t.spawn(|| {
                    guard(|| {
                        live.run(&stop);
                        Ok(())
                    })
                });
                let r = guard(|| {
                    agent::run(&job, &shop, &|e| {
                        // Let the person see the last pieces go in first.
                        if let Event::Script(_) = e {
                            live.settle(std::time::Duration::from_secs(8), &stop);
                        }
                        app.hear(e, &live, run)
                    })
                });
                live.close();
                r
            });
            {
                let mut l = lock(&app.live);
                if l.as_ref().is_some_and(|l| Arc::ptr_eq(l, &live)) {
                    *l = None;
                }
            }
            let mut c = lock(&app.chat);
            // Stopped: the chat was closed then, and may have moved on since.
            if c.run != run || !c.running {
                return;
            }
            c.running = false;
            c.draw = None;
            c.typing.clear();
            c.sketching.clear();
            c.kind = "";
            c.status.clear();
            c.clock.clear();
            let made = c.turn.made;
            let k = c.chats.work();
            for o in [&mut k.offer, &mut k.circuit].into_iter().flatten() {
                o.whole |= r.is_ok() && o.rev == made;
            }
            match r {
                Ok(text) => {
                    k.talk.push((Who::Designer, text.clone()));
                    k.items
                        .push(json!({"kind": "say", "who": Who::Designer, "text": text}));
                }
                Err(e) => k.items.push(json!({"kind": "error", "text": e})),
            }
            c.chats.end();
        });
        Ok(Value::Null)
    }

    /// Stop the agent and close its turn at once. Its tools may take a few
    /// seconds to notice (a long build step cannot be cut short), but the
    /// chat is free again straight away and the run's late words are dropped.
    fn stop_chat(&self) {
        let mut c = lock(&self.chat);
        lock(&self.chat_stop).store(true, Ordering::Relaxed);
        if let Some(t) = &*lock(&self.agent_test) {
            t.store(true, Ordering::Relaxed);
        }
        if !c.running {
            return;
        }
        c.running = false;
        c.draw = None;
        c.typing.clear();
        c.sketching.clear();
        c.kind = "";
        c.status.clear();
        c.clock.clear();
        c.chats
            .work()
            .items
            .push(json!({"kind": "error", "text": "Stopped."}));
        c.chats.end();
        drop(c);
        // The model it was writing stops showing too.
        if let Some(l) = lock(&self.live).take() {
            l.close();
        }
    }

    fn live(&self) -> Option<Arc<Live>> {
        lock(&self.live).clone()
    }

    fn hear(&self, e: Event, live: &Live, run: u64) {
        let mut c = lock(&self.chat);
        // A stopped run finishing its step says nothing more, and least of
        // all puts its model in place of the one on show.
        if c.run != run || !c.running {
            return;
        }
        match e {
            Event::Status(s) => {
                // A new turn: nothing is being written yet.
                (c.status, c.kind) = (s, "");
                c.clock.clear();
                c.typing.clear();
                c.sketching.clear();
            }
            Event::Clock(s, t) => (c.status, c.clock) = (s, t),
            Event::Typing(s) => c.typing = s,
            Event::Live(kind, body) => {
                if c.kind != kind {
                    c.kind = kind;
                    live.clear();
                }
                match kind {
                    "rhai" => live.write(&body),
                    "draft" | "circuit" => c.sketching = body,
                    _ => {}
                }
            }
            Event::Say(who, text) => {
                c.typing.clear();
                let k = c.chats.work();
                k.talk.push((who, text.clone()));
                k.items
                    .push(json!({"kind": "say", "who": who, "text": text}));
            }
            Event::Step(id, name, summary, input) => c.chats.work().items.push(json!({
                "kind": "step", "id": id, "name": name, "summary": summary, "input": input,
                "state": "running", "at": now_ms(),
            })),
            Event::StepDone(id, ok, summary, output) => {
                if let Some(i) = (c.chats.work())
                    .items
                    .iter_mut()
                    .rev()
                    .find(|i| i["kind"] == "step" && i["id"] == id)
                {
                    i["state"] = json!(if ok { "success" } else { "error" });
                    i["summary"] = json!(summary);
                    i[if ok { "output" } else { "error" }] = json!(output);
                    i["took"] = json!(now_ms().saturating_sub(i["at"].as_u64().unwrap_or(0)));
                }
            }
            // The agent's own part refuses this already; nothing gets by here either.
            Event::Script(_) | Event::Circuit(_) if c.turn.level == agent::Level::Advise => {}
            Event::Circuit(s) => {
                let rev = now_ms().max(c.turn.made + 1);
                c.turn.made = rev;
                let t = c.turn.clone();
                c.chats.work().circuit = Some(crate::chats::Offer {
                    rev,
                    base: t.circuit.unwrap_or_default(),
                    script: s,
                    doc: t.doc,
                    name: t.name,
                    level: t.level,
                    state: "open".into(),
                    asked: t.asked,
                    ..Default::default()
                });
                let _ = c.chats.keep();
            }
            Event::Script(s) => {
                let rev = now_ms().max(c.turn.made + 1);
                c.turn.made = rev;
                let t = c.turn.clone();
                let k = c.chats.work();
                // What the person has not taken is not this chat's model yet.
                if t.level == agent::Level::Do {
                    k.script = s.clone();
                }
                k.offer = Some(crate::chats::Offer {
                    rev,
                    base: t.base,
                    script: s.clone(),
                    doc: t.doc,
                    name: t.name,
                    level: t.level,
                    state: "open".into(),
                    asked: t.asked,
                    ..Default::default()
                });
                let of = k.id.clone();
                let _ = c.chats.keep();
                c.script_of = of;
                c.script = s;
                c.script_rev += 1;
            }
        }
    }

    fn poll(&self, seen: usize, of: Option<&str>) -> Value {
        let slice = {
            let s = lock(&self.slice);
            json!({"running": s.running, "error": s.error, "summary": s.print.as_ref().map(|p| p.summary.clone())})
        };
        let flow = {
            let now = (self.rev.load(Ordering::SeqCst), lock(&self.model).clone());
            let mut f = lock(&self.flow);
            if f.fits.is_none_or(|x| x.0 != now.0) {
                let same =
                    (f.mesh.as_ref().zip(now.1)).is_some_and(|(a, m)| a.verts == m.mesh.verts);
                f.fits = Some((now.0, same));
            }
            // The same figures the agent is told and the files carry.
            let numbers =
                (f.report.as_ref().zip(f.settings.as_ref())).map(|(r, s)| flowdata::numbers(r, s));
            json!({"fits": f.fits.is_some_and(|x| x.1), "running": f.running, "progress": f.progress, "history": f.history, "field": f.field_rev,
                   "report": f.report, "error": f.error, "direction": f.direction,
                   "settings": f.settings, "spinners": f.blow.spinners, "device": f.blow.device, "numbers": numbers, "sweep": f.sweep})
        };
        let stress = {
            let now = (
                self.rev.load(Ordering::SeqCst),
                lock(&self.model).as_ref().cloned(),
            );
            let mut s = lock(&self.stress);
            // Whole meshes are held against each other, so once a model.
            if s.fits.is_none_or(|f| f.0 != now.0) {
                let same = s.of.as_ref().zip(now.1).is_some_and(|(of, m)| {
                    let asked = s.ask.as_ref().is_some_and(|a| !a.material.is_empty());
                    of.parts.len() == m.parts.len()
                        && crate::materials::stands(
                            of.extra.stuff,
                            m.extra.stuff,
                            &json!(s.material.as_ref().map(|k| &k.name)),
                        )
                        && (s.parts.iter())
                            .all(|i| of.parts[*i].mesh.verts == m.parts[*i].mesh.verts)
                        && (s.parts.iter())
                            .all(|i| asked || of.parts[*i].material == m.parts[*i].material)
                });
                s.fits = Some((now.0, same));
            }
            json!({"model": now.0, "fits": s.fits.is_some_and(|f| f.1), "running": s.running, "progress": s.progress, "field": s.rev, "report": s.report,
                   "withheld": s.withheld, "error": s.error, "settings": s.ask, "what": s.what,
                   "parts": s.parts, "material": s.material, "notes": s.notes, "careful": s.careful})
        };
        let chat = {
            let c = lock(&self.chat);
            // Steps change after they appear, so resend from the oldest live one.
            let here = c.chats.here();
            // Counted in another chat: that one is no longer on show.
            let seen = if of.is_some_and(|id| id != here.id) {
                0
            } else {
                seen
            };
            let changing = here
                .items
                .iter()
                .position(|i| i["state"] == "running")
                .unwrap_or(here.items.len());
            let from = seen.min(changing).min(here.items.len());
            json!({"level": c.turn.level, "scriptOf": c.script_of, "offer": here.offer.as_ref().map(|o| json!({"rev": o.rev, "state": o.state, "whole": o.whole})),
                   "circuit": here.circuit.as_ref().map(|o| json!({"rev": o.rev, "state": o.state, "whole": o.whole, "level": o.level, "doc": o.doc})),
                   "running": c.running, "status": c.status, "clock": c.clock, "from": from, "items": here.items[from..],
                   "id": here.id, "title": here.name(), "work": c.chats.working(), "news": c.chats.news(),
                   "rev": c.script_rev, "script": if c.script_rev > 0 { Some(&c.script) } else { None },
                   "draw": c.draw.as_ref().map(|(id, s)| json!({"id": id, "script": s})),
                   "typing": c.typing, "kind": c.kind, "sketching": c.sketching,
                   "live": if c.kind == "rhai" { self.live().map(|l| live_json(&l)) } else { None }})
        };
        let sims = {
            let now = (self.rev.load(Ordering::SeqCst), lock(&self.model).clone());
            self.lab.poll((now.0, now.1.as_ref()))
        };
        let mut all = json!({"slice": slice, "flow": flow, "stress": stress, "sims": sims, "goals": self.goals.poll(), "chat": chat, "printer": self.printer_json(), "explore": self.explore.poll(&self.dir)});
        self.fill(&mut all);
        all
    }

    /// Every test as it was last run, for a report.
    fn tested(&self, m: &Arc<Model>) -> Vec<crate::report::Ran> {
        // Asking how things stand holds each against the model on show.
        let now = self.poll(0, None);
        let mut out = Vec::new();
        {
            let s = lock(&self.stress);
            let mut report = json!(s.report);
            if s.report.is_some() {
                report["withheld"] = json!(s.withheld);
                let notes = [&s.careful[..], &s.notes].concat();
                report["notes"] = json!(notes);
            }
            let mut ask = json!(s.ask);
            if let Some(made) = s.material.as_ref().filter(|_| ask.is_object()) {
                ask["material"] = json!(made.name);
            }
            out.push(crate::report::Ran {
                kind: "stress".into(),
                running: s.running,
                fits: now["stress"]["fits"] == true,
                error: s.error.clone(),
                report,
                ask,
                what: s.what.clone(),
                shown: s.shown.clone().map(|f| (f, s.parts.clone())),
                goals: Vec::new(),
            });
        }
        for kind in simulate::KINDS {
            let (s, report) = (
                &now["sims"][kind],
                self.lab.report(kind).unwrap_or_default(),
            );
            let parts: Vec<usize> =
                serde_json::from_value(report["parts"].clone()).unwrap_or_default();
            let mut ask = s["ask"].clone();
            if let Some(made) = report["material"].as_str().filter(|_| ask.is_object()) {
                ask["material"] = json!(made);
            }
            out.push(crate::report::Ran {
                kind: kind.into(),
                running: s["running"] == true,
                fits: s["fits"] == true,
                error: s["error"].as_str().map(String::from),
                what: report["what"].as_str().unwrap_or("").into(),
                shown: self.lab.shown(kind).map(|f| (f, parts)),
                report,
                ask,
                goals: Vec::new(),
            });
        }
        let f = lock(&self.flow);
        out.push(crate::report::Ran {
            kind: "flow".into(),
            running: f.running,
            fits: (f.mesh.as_ref()).is_some_and(|k| k.verts == m.mesh.verts),
            error: f.error.clone(),
            report: json!(f.report),
            ask: json!(f.settings),
            what: String::new(),
            shown: None,
            goals: Vec::new(),
        });
        out
    }

    fn printer_json(&self) -> Value {
        let g = lock(&self.printer);
        let link = g.link.clone();
        let mut v = json!({
            // The access code never goes back to the interface.
            "printer": g.printer.as_ref().map(|p| json!({
                "name": p.name, "ip": p.ip, "serial": p.serial, "model": p.model, "has_code": !p.access_code.is_empty()
            })),
            "busy": g.busy, "error": g.error, "made": g.made,
        });
        drop(g);
        v["status"] = json!(link.map(|l| l.status()));
        v
    }

    fn printer_connect(self: &Arc<Self>, a: &Value) -> Result<Value, String> {
        let old = lock(&self.printer).printer.clone();
        let mut p: bambu::Printer = match a.get("printer").filter(|v| v.is_object()) {
            Some(v) => bambu::Printer {
                name: arg(v, "name").unwrap_or_default(),
                ip: arg::<String>(v, "ip")?.trim().into(),
                serial: arg::<String>(v, "serial")?.trim().to_uppercase(),
                model: arg(v, "model")?,
                access_code: arg::<String>(v, "access_code")
                    .unwrap_or_default()
                    .trim()
                    .into(),
                mqtt_port: arg(v, "mqtt_port").unwrap_or(None),
                ftps_port: arg(v, "ftps_port").unwrap_or(None),
                fingerprint: None,
            },
            None => old.clone().ok_or("Add a printer first.")?,
        };
        if p.ip.is_empty() || p.serial.is_empty() {
            return Err("The printer's IP address and serial number are both needed.".into());
        }
        if let Some(o) = old.filter(|o| o.serial == p.serial) {
            // The same machine keeps the certificate it was first seen with,
            // unless the person says to trust it afresh.
            if a["trust_again"] != true {
                p.fingerprint = o.fingerprint;
            }
            if p.access_code.is_empty() {
                p.access_code = o.access_code;
            }
        }
        if p.access_code.is_empty() {
            return Err("Enter the access code from the printer's network screen.".into());
        }
        let link = bambu::Link::connect(&p)?;
        p.fingerprint = Some(link.fingerprint());
        (self.secrets.set)(&p.serial, &p.access_code)?;
        let public = bambu::Printer {
            access_code: String::new(),
            ..p.clone()
        };
        write(
            &self.dir.join("printer.json"),
            json!(public).to_string().as_bytes(),
        )?;
        *lock(&self.printer) = Machine {
            printer: Some(p),
            link: Some(Arc::new(link)),
            ..Default::default()
        };
        Ok(self.printer_json())
    }

    fn printer_send(self: &Arc<Self>, a: &Value) -> Result<Value, String> {
        let mat: String = arg(a, "material")?;
        let quality: slicer::Settings = arg::<Option<_>>(a, "settings")?.unwrap_or_default();
        let start: bool = arg(a, "start")?;
        let extras = desk::extras(a)?;
        let slots = desk::slots(a, 1 + extras.more.len())?;
        let name: String = arg::<String>(a, "name").unwrap_or_default();
        let name: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || "-_".contains(*c))
            .take(40)
            .collect();
        let name = if name.is_empty() {
            "tessel".into()
        } else {
            name
        };
        let a = a.clone();
        let pair = {
            let mut g = lock(&self.printer);
            if !g.busy.is_empty() {
                return Err("The printer is already being sent a file.".into());
            }
            let pair = (
                g.printer.clone().ok_or("Add a printer first.")?,
                g.link.clone().ok_or("The printer is not connected.")?,
            );
            g.busy = "Slicing with Bambu's own profile".into();
            g.error = None;
            g.made = None;
            pair
        };
        // A person has to have seen what will happen, as it is now.
        let seen = {
            let mut b = a.clone();
            b["machine"] = json!(print::bambu(&pair.0.model).name);
            a["confirm"] == json!(desk::key(&b, &pair.0.serial))
        };
        if start && !seen {
            let mut g = lock(&self.printer);
            g.busy.clear();
            return Err("Look at the summary first, then start the print from there.".into());
        }
        let (p, link) = pair;
        let app = self.clone();
        std::thread::spawn(move || {
            let r = guard(|| {
                // The bed of the printer it goes to, not of the one on show.
                let mut a = a;
                a["machine"] = json!(print::bambu(&p.model).name);
                let plate = app.ready(&a)?;
                let dir = app.dir.join("prints");
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let (src, out) = (
                    dir.join(format!("{name}.3mf")),
                    dir.join(format!("{name}.gcode.3mf")),
                );
                let whom = crate::plate::files::For::Bambu;
                write(&src, &desk::threemf(&plate, &extras, &quality, whom))?;
                // Bambu has settings for kinds of filament, not for our copies.
                let mut kinds = vec![material(&mat).kind];
                kinds.extend(extras.more.iter().map(|m| material(m).kind));
                bambu::slice_for(&src, &p.model, &kinds, Some(&quality), &out)?;
                lock(&app.printer).made = bambu::estimate(&out);
                lock(&app.printer).busy = if start {
                    "Sending and starting"
                } else {
                    "Sending"
                }
                .into();
                bambu::send_from(&p, &link, &out, start, &slots)
            });
            let mut g = lock(&app.printer);
            g.busy.clear();
            g.error = r.err();
        });
        Ok(Value::Null)
    }
}

/// One mesh for the view: corner count, edge count, corners, their normals,
/// edges, then a face number per triangle and a run number per edge.
fn put(out: &mut Vec<u8>, m: &Mesh) {
    let d = m.draw_data();
    out.extend((d.corners.len() as u32).to_le_bytes());
    out.extend((d.edges.len() as u32).to_le_bytes());
    floats(out, d.corners.iter().flat_map(|c| c.pos));
    floats(out, d.corners.iter().flat_map(|c| c.normal));
    floats(out, d.edges.iter().flatten().flatten().copied());
    for n in d.faces.iter().chain(&d.chains) {
        out.extend(n.to_le_bytes());
    }
}
fn floats(out: &mut Vec<u8>, v: impl IntoIterator<Item = f32>) {
    v.into_iter().for_each(|x| out.extend(x.to_le_bytes()));
}
pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
/// A bug in one job must end that job, not leave it "running" for ever.
pub(crate) fn guard<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err("Something went wrong inside Tessel while doing this.".into()))
}

/// The model in the making: its text, the step on show and what is in view.
fn live_json(live: &Live) -> Value {
    let (script, line, row) = live.text();
    let rev = live
        .frame()
        .filter(|f| !f.parts.is_empty())
        .map_or(0, |f| f.rev);
    let (step, steps, took) = live.progress();
    json!({"script": script, "line": line, "row": row, "rev": rev,
        "step": step, "steps": steps, "took": took.as_millis() as u64})
}

fn model_json(m: &Model) -> Value {
    let (lo, hi) = m.mesh.bounds();
    json!({
        "parts": m.parts.iter().zip(&m.bodies).map(|(p, b)| json!({"name": p.name, "color": p.color, "aid": p.aid, "triangles": p.mesh.tris.len(),
            "exact": cfg!(feature = "exact") && b.why().is_none(), "lost": b.why().filter(|_| cfg!(feature = "exact"))})).collect::<Vec<_>>(),
        "params": m.params.iter().map(|p| json!({"name": p.name, "value": p.value, "min": p.min, "max": p.max, "whole": p.whole})).collect::<Vec<_>>(),
        "extra": m.extra, "joints": m.motion.as_ref().map(|s| s.joints.len()), "explode": crate::assembly::apart(m),
        "log": m.log, "min": lo, "max": hi, "volume": m.solid.volume(),
    })
}

/// Printing half a model is worth a word.
fn rolled(m: &Model, c: &mut Check) {
    if let Some(why) = &m.extra.rolled {
        c.issues.insert(
            0,
            print::Issue {
                level: "warn",
                title: "Rolled back".into(),
                detail: format!(
                    "T{}. Roll forward in Design to work with all of it.",
                    why.trim_start_matches("Rolled back: t")
                ),
                piece: None,
                mark: None,
                fixes: Vec::new(),
            },
        );
    }
}

/// How far a rolled-back script is to be built, in bytes.
fn upto(a: &Value) -> Option<usize> {
    a["upto"].as_u64().map(|n| n as usize)
}

fn plate_json(p: &Plate, c: &Check) -> Value {
    let bodies: Vec<Value> = p
        .bodies
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let on = p.pieces.iter().position(|q| q.body == i);
            json!({
                "key": b.key, "name": b.name, "colors": b.parts.iter().map(|q| q.1).collect::<Vec<_>>(),
                "size": on.map(|k| p.pieces[k].size),
                "parts": b.parts.iter().map(|q| &q.0).collect::<Vec<_>>(),
                "left": on.map_or(0, |k| p.left[k]),
            })
        })
        .collect();
    json!({
        "bodies": bodies, "check": c, "fits_at": p.fits_at,
        "spots": p.spots.iter().map(|s| json!({"body": p.pieces[s.piece].body, "x": s.x, "y": s.y, "quarter": s.quarter})).collect::<Vec<_>>(),
    })
}

struct Shop<'a> {
    app: &'a Arc<App>,
    machine: String,
    material: String,
    cancel: &'a Arc<AtomicBool>,
    built: Mutex<Option<Arc<Model>>>,
    /// The circuit as the agent has it so far.
    wired: Mutex<Design>,
}

impl Shop<'_> {
    /// One test of the agent's, with a switch of its own. The person's test of
    /// that kind goes first, and one they start or stop meanwhile ends this
    /// test, not the agent. Stopping the agent ends it too.
    fn test<T>(
        &self,
        switch: &Mutex<Arc<AtomicBool>>,
        busy: &dyn Fn() -> bool,
        run: impl FnOnce(&Arc<AtomicBool>) -> Result<T, String>,
    ) -> Result<T, String> {
        while busy() {
            if self.cancel.load(Ordering::Relaxed) {
                return Err("Stopped.".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let own = renew(switch);
        *lock(&self.app.agent_test) = Some(own.clone());
        if self.cancel.load(Ordering::Relaxed) {
            own.store(true, Ordering::Relaxed);
        }
        let r = run(&own);
        *lock(&self.app.agent_test) = None;
        if r.is_err() && own.load(Ordering::Relaxed) && !self.cancel.load(Ordering::Relaxed) {
            return Err("The person stopped this test or started one of their own. Go on without it, and say that it was not run.".into());
        }
        r
    }
}

impl Workshop for Shop<'_> {
    fn build(&self, src: &str, picture: &Path) -> Result<String, String> {
        let m = Arc::new(script::build(src, &HashMap::new(), self.cancel.clone())?);
        std::fs::write(picture, raster::sheet(&m.parts, &m.mesh, 520).png())
            .map_err(|e| e.to_string())?;
        let mut s = describe_check(&print::check(
            &m,
            machine(&self.machine),
            material(&self.material),
        ));
        s.push_str(&measured(&m, material(&self.material).density));
        s.push_str(&swept(src, &m, self.cancel));
        s.push_str(&aimed(&self.app.goals.list(&m, &self.material)));
        *lock(&self.built) = Some(m);
        Ok(s)
    }

    fn look(&self, ask: &str, picture: &Path) -> Result<(bool, String), String> {
        let m = lock(&self.built)
            .clone()
            .map_or_else(|| self.app.model(), Ok)?;
        looked(&m, ask, picture)
    }

    fn act(&self, script: &str, ask: &str) -> Result<String, String> {
        let m = lock(&self.built)
            .clone()
            .map_or_else(|| self.app.model(), Ok)?;
        act(
            &m,
            script,
            ask,
            machine(&self.machine),
            material(&self.material),
            self.cancel,
            &made_dir()?,
        )
    }

    fn flow(&self, settings: &str) -> Result<String, String> {
        let m = lock(&self.built)
            .clone()
            .map_or_else(|| self.app.model(), Ok)?;
        let (s, blow, sweep) = air_test(settings, &m.mesh)?;
        let busy = || {
            let f = lock(&self.app.flow);
            f.running || f.sweep.running
        };
        self.test(&self.app.flow_stop, &busy, |stop| {
            if let Some(sw) = sweep {
                let mine = || Arc::ptr_eq(stop, &lock(&self.app.flow_stop));
                let done = flowdata::sweep(&m.mesh, &s, &sw, stop, &|p, table| {
                    if !mine() {
                        return;
                    }
                    let mut f = lock(&self.app.flow);
                    f.sweep = flowdata::Sweeping {
                        running: p < 1.0,
                        progress: p,
                        table: Some(table.clone()),
                        error: None,
                    };
                });
                // Stopped or failed half way, it no longer runs either. A sweep
                // the person started meanwhile is theirs.
                let own = mine();
                let mut f = lock(&self.app.flow);
                if own || f.running {
                    f.sweep.running = false;
                }
                drop(f);
                return done.map(|t| flowdata::describe_table(&t));
            }
            self.app
                .run_flow(&m, &s, &blow, stop)
                .map(|r| told_flow(&r, &s))
        })
    }

    fn stress(&self, settings: &str) -> Result<String, String> {
        let m = lock(&self.built)
            .clone()
            .map_or_else(|| self.app.model(), Ok)?;
        let ask = stress_ask(settings)?;
        let job = stressdata::job(&m, &ask, &self.material)?;
        let busy = || lock(&self.app.stress).running;
        self.test(&self.app.stress_stop, &busy, |stop| {
            self.app.run_stress(&m, &ask, &job, stop)
        })
    }

    fn simulate(&self, kind: &str, ask: &str) -> Result<String, String> {
        let m = lock(&self.built)
            .clone()
            .map_or_else(|| self.app.model(), Ok)?;
        let lab = &self.app.lab;
        let ask = sim_ask(ask)?;
        self.test(lab.switch(kind)?, &|| lab.running(kind), |stop| {
            lab.run(kind, &m, &ask, &self.material, stop)
        })
    }

    fn making(&self, ask: &str) -> Result<String, String> {
        let m = lock(&self.built)
            .clone()
            .map_or_else(|| self.app.model(), Ok)?;
        shop_says(&m, ask)
    }
    fn assembly(&self, ask: &str) -> Result<String, String> {
        let m = lock(&self.built)
            .clone()
            .map_or_else(|| self.app.model(), Ok)?;
        crate::assembly::said::told(&m, ask)
    }

    fn explore(&self, script: &str, ask: &str) -> Result<String, String> {
        let (app, rest) = (self.app, || self.app.at_rest());
        app.explore
            .ask(&app.dir, script, ask, &self.material, self.cancel, &rest)
    }

    fn goals(&self, ask: &str) -> Result<String, String> {
        let m = lock(&self.built)
            .clone()
            .map_or_else(|| self.app.model(), Ok)?;
        let busy = || self.app.goals.poll()["running"] == true;
        self.test(&self.app.goals.stop, &busy, |stop| {
            (self.app.goals).answer(&m, &self.material, ask, stop)
        })
    }

    fn standing(&self) -> (Vec<goals::Goal>, Vec<goals::Verdict>) {
        lock(&self.built)
            .as_ref()
            .map_or_else(Default::default, |m| {
                (m.goals.clone(), self.app.goals.list(m, &self.material))
            })
    }

    fn wire(&self, lines: &str, picture: &Path) -> Result<(String, String, bool), String> {
        let now = lock(&self.wired).clone();
        let (d, told, shown) = said::work(&now, lines, picture, self.cancel)?;
        let text = json!(d).to_string();
        *lock(&self.wired) = d;
        Ok((text, told, shown))
    }
    fn measure(&self, ask: &str) -> Result<String, String> {
        let d = lock(&self.wired).clone();
        said::simulate(&d, ask, self.cancel)
    }
    fn caution(&self, said: &str) -> Option<&'static str> {
        said::caution(&lock(&self.wired), said)
    }

    /// The drawing lives in the window, so leave the commands there and wait.
    fn draw(&self, commands: &str, picture: &Path) -> Result<String, String> {
        {
            let mut c = lock(&self.app.chat);
            c.drawn = None;
            c.draw = Some((now_ms(), commands.into()));
        }
        for _ in 0..600 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if let Some(r) = lock(&self.app.chat).drawn.take() {
                let (text, png) = r?;
                std::fs::write(picture, from_base64(png.rsplit(',').next().unwrap_or("")))
                    .map_err(|e| e.to_string())?;
                return Ok(text);
            }
            if self.cancel.load(Ordering::Relaxed) {
                return Err("Stopped.".into());
            }
        }
        lock(&self.app.chat).draw = None;
        Err("The drawing window did not answer.".into())
    }
}

pub(crate) fn from_base64(s: &str) -> Vec<u8> {
    let (mut out, mut bits, mut have) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0);
    for b in s.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        bits = bits << 6 | u32::from(v);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
        }
    }
    out
}

/// What an agent hears about a model beyond whether it prints.
fn measured(m: &Model, density: f64) -> String {
    let mut s = format!("\n{}", inspect::facts(m).tell(density));
    for l in &m.log {
        s.push_str(&format!("\nprinted: {l}"));
    }
    s
}

/// How a new model's goals stand, for the agent that built it.
fn aimed(all: &[goals::Verdict]) -> String {
    if all.is_empty() {
        return String::new();
    }
    format!("\nGOALS: {}", goals::told(all, false))
}

/// Build at both ends of every slider, so a design that only works as it
/// stands is caught. Stops after a while: slow models are not worth the wait.
fn swept(src: &str, m: &Model, cancel: &Arc<AtomicBool>) -> String {
    let start = std::time::Instant::now();
    let loose = |m: &Model| -> usize {
        let f = inspect::facts(m);
        f.parts.iter().map(|p| p.loose.len()).sum::<usize>() + 100 * f.clashes.len()
    };
    let usual = loose(m);
    let (mut tried, mut bad) = (0, Vec::new());
    let ends = m.params.iter().flat_map(|p| [(p, p.min), (p, p.max)]);
    let ends: Vec<_> = ends.filter(|(p, v)| *v != p.value).collect();
    for (p, v) in &ends {
        if start.elapsed().as_secs() >= 8 || cancel.load(Ordering::Relaxed) {
            break;
        }
        tried += 1;
        let at = format!("{} = {}", p.name, script::short(*v));
        let set = HashMap::from([(p.name.clone(), *v)]);
        match script::build(src, &set, cancel.clone()) {
            Err(e) => bad.push(format!("{at}: does not build: {e}")),
            Ok(n) => {
                let now = loose(&n);
                if now / 100 > usual / 100 {
                    bad.push(format!("{at}: parts run into each other"));
                } else if now % 100 > usual % 100 {
                    bad.push(format!("{at}: falls apart into loose pieces"));
                } else if let Some(l) = n
                    .log
                    .iter()
                    .find(|l| l.starts_with("Careful") && !m.log.contains(l))
                {
                    bad.push(format!("{at}: {l}"));
                }
            }
        }
    }
    if ends.is_empty() {
        return String::new();
    }
    if bad.is_empty() {
        return format!(
            "\nSLIDERS: fine at both ends ({tried} of {} tried)",
            ends.len()
        );
    }
    format!("\nSLIDERS: trouble at\n  {}", bad.join("\n  "))
}

/// Where the agent puts what it makes: ~/Documents/Tessel.
fn made_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").ok_or("There is no home folder.")?;
    Ok(PathBuf::from(home).join("Documents").join("Tessel"))
}

/// A file name of its own in `dir`: never one that is there already.
fn free_name(dir: &Path, name: &str, ext: &str) -> PathBuf {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    let clean = clean.trim();
    let base = if clean.is_empty() {
        "Tessel model"
    } else {
        clean
    };
    (1..)
        .map(|n| {
            let stem = if n == 1 {
                base.to_string()
            } else {
                format!("{base} {n}")
            };
            dir.join(format!("{stem}.{ext}"))
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("{base}.{ext}")))
}

/// What the agent asks the app to do with the last model: save and export
/// files, estimate a print, list what it saved. Never prints or deletes.
fn act(
    m: &Model,
    script: &str,
    ask: &str,
    mach: &'static print::Machine,
    mat: &'static print::Material,
    cancel: &AtomicBool,
    dir: &Path,
) -> Result<String, String> {
    let v: Value =
        serde_json::from_str(ask).map_err(|e| format!("That is not JSON Tessel can read: {e}"))?;
    let mut out = Vec::new();
    let name = v["name"].as_str().unwrap_or("Tessel model");
    let kinds: Vec<String> = match &v["export"] {
        Value::String(k) => vec![k.clone()],
        Value::Array(l) => l
            .iter()
            .filter_map(|k| k.as_str().map(String::from))
            .collect(),
        _ => Vec::new(),
    };
    if !kinds.is_empty() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Could not make {}: {e}", dir.display()))?;
        for k in kinds {
            let k = k.to_lowercase();
            let (ext, data) = match k.as_str() {
                "step" | "stp" => {
                    let (data, whys) = crate::step::model(m, name);
                    out.push(crate::step::told(m, &whys));
                    ("step", data)
                }
                "stl" => ("stl", export::stl(&m.printed().mesh)),
                "3mf" => ("3mf", export::threemf(&m.printed().parts)),
                "png" | "picture" => ("png", raster::sheet(&m.parts, &m.mesh, 900).png()),
                "script" | "rhai" => ("rhai", script.as_bytes().to_vec()),
                other => {
                    out.push(format!(
                        "Not saved: \"{other}\" is not step, stl, 3mf, png or script."
                    ));
                    continue;
                }
            };
            let to = free_name(dir, name, ext);
            std::fs::write(&to, &data)
                .map_err(|e| format!("Could not save {}: {e}", to.display()))?;
            out.push(format!(
                "Saved {} ({} KB)",
                to.display(),
                data.len().div_ceil(1024)
            ));
        }
    }
    if let Some(e) = v.get("estimate") {
        // Any setting of the Print tab by its own name; the usual ones are kept
        // within reason below.
        let mut s: slicer::Settings =
            serde_json::from_value(e.clone()).map_err(|x| format!("estimate: {x}"))?;
        if let Some(x) = e["layer"].as_f64() {
            s.layer = x.clamp(0.05, 0.6);
        }
        if let Some(x) = e["infill"].as_f64() {
            s.infill = x.clamp(0.0, 100.0);
        }
        if let Some(x) = e["walls"].as_u64() {
            s.walls = (x as usize).clamp(1, 10);
        }
        s.supports = e["supports"].as_bool().unwrap_or(false);
        s.brim = e["brim"].as_bool().unwrap_or(false);
        let mach = e["printer"].as_str().map_or(mach, machine);
        let mat = e["material"].as_str().map_or(mat, material);
        let p = slicer::slice(&m.printed().solid, &s, mach, mat, cancel)?;
        let su = &p.summary;
        out.push(format!(
            "Print estimate on a {} in {}: {} layers of {} mm, about {:.0} min and {:.1} g ({:.2} m of filament){}, {}% infill, {} walls.",
            mach.name,
            mat.name,
            su.layers,
            su.height,
            su.minutes,
            su.grams,
            su.metres,
            if s.supports { ", with supports" } else { "" },
            s.infill,
            s.walls
        ));
        out.extend(su.notes.iter().cloned());
    }
    if v["files"].as_bool() == Some(true) {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect();
        names.sort();
        out.push(if names.is_empty() {
            format!("{} is empty.", dir.display())
        } else {
            format!("In {}: {}", dir.display(), names.join(", "))
        });
    }
    if out.is_empty() {
        return Err("Nothing to do: give export, estimate or files.".into());
    }
    Ok(out.join("\n"))
}

fn looked(m: &Model, ask: &str, picture: &Path) -> Result<(bool, String), String> {
    let (sheet, said) = inspect::look(m, ask)?;
    if let Some(s) = &sheet {
        std::fs::write(picture, s.png()).map_err(|e| e.to_string())?;
    }
    Ok((sheet.is_some(), said))
}

/// The same workshop without an app around it, for the command line.
#[derive(Default)]
pub struct Bench(Mutex<Option<Arc<Model>>>, simulate::Lab, goals::Checks);

impl Workshop for Bench {
    fn build(&self, src: &str, picture: &Path) -> Result<String, String> {
        let m = script::build_simple(src)?;
        std::fs::write(picture, raster::sheet(&m.parts, &m.mesh, 520).png())
            .map_err(|e| e.to_string())?;
        let mut s = describe_check(&print::check(&m, &MACHINES[0], &MATERIALS[0]));
        s.push_str(&measured(&m, MATERIALS[0].density));
        s.push_str(&swept(src, &m, &Arc::default()));
        let m = Arc::new(m);
        s.push_str(&aimed(&self.2.list(&m, MATERIALS[0].name)));
        *lock(&self.0) = Some(m);
        Ok(s)
    }
    fn look(&self, ask: &str, picture: &Path) -> Result<(bool, String), String> {
        let g = lock(&self.0);
        looked(g.as_ref().ok_or("Build a model first.")?, ask, picture)
    }
    fn act(&self, script: &str, ask: &str) -> Result<String, String> {
        let g = lock(&self.0);
        let m = g.as_ref().ok_or("Build a model first.")?;
        act(
            m,
            script,
            ask,
            &MACHINES[0],
            &MATERIALS[0],
            &AtomicBool::new(false),
            &made_dir()?,
        )
    }
    fn flow(&self, settings: &str) -> Result<String, String> {
        let g = lock(&self.0);
        let m = g.as_ref().ok_or("Build a model first.")?;
        let (ask, blow, sweep) = air_test(settings, &m.mesh)?;
        let stop = AtomicBool::new(false);
        if let Some(sw) = sweep {
            return flowdata::sweep(&m.mesh, &ask, &sw, &stop, &|_, _| {})
                .map(|t| flowdata::describe_table(&t));
        }
        simulate::blow(m, &ask, &blow, &stop, &|_, _, _| {}).map(|(r, _)| told_flow(&r, &ask))
    }
    fn stress(&self, settings: &str) -> Result<String, String> {
        let g = lock(&self.0);
        let m = g.as_ref().ok_or("Build a model first.")?;
        let ask = stress_ask(settings)?;
        if ask.wind {
            return Err("The wind can only be added inside the app.".into());
        }
        let mut job = stressdata::job(m, &ask, MATERIALS[0].name)?;
        self.1.moving_loads(m, &ask, &mut job)?;
        let warm = self.1.warmth(m, &ask, &job)?;
        let options = stress::Options {
            wind: None,
            heat: warm.as_ref().map(simulate::Warmth::on),
        };
        let (r, _) = job.run(&options, &AtomicBool::new(false), &|_| {})?;
        let withheld = stressdata::withheld(&r, &job);
        Ok(stressdata::describe(&r, &job, &withheld))
    }
    fn simulate(&self, kind: &str, ask: &str) -> Result<String, String> {
        let m = lock(&self.0).clone().ok_or("Build a model first.")?;
        let stop = renew(self.1.switch(kind)?);
        self.1
            .run(kind, &m, &sim_ask(ask)?, MATERIALS[0].name, &stop)
    }
    fn making(&self, ask: &str) -> Result<String, String> {
        let m = lock(&self.0).clone().ok_or("Build a model first.")?;
        shop_says(&m, ask)
    }
    fn assembly(&self, ask: &str) -> Result<String, String> {
        let m = lock(&self.0).clone().ok_or("Build a model first.")?;
        crate::assembly::said::told(&m, ask)
    }
    fn goals(&self, ask: &str) -> Result<String, String> {
        let m = lock(&self.0).clone().ok_or("Build a model first.")?;
        let stop = renew(&self.2.stop);
        self.2.answer(&m, MATERIALS[0].name, ask, &stop)
    }
    fn standing(&self) -> (Vec<goals::Goal>, Vec<goals::Verdict>) {
        lock(&self.0).as_ref().map_or_else(Default::default, |m| {
            (m.goals.clone(), self.2.list(m, MATERIALS[0].name))
        })
    }
}

/// What a shop would say, for an agent.
fn shop_says(m: &Model, ask: &str) -> Result<String, String> {
    let a = sim_ask(ask)?;
    crate::making::answer(m, &a)
}

/// What an agent asks of any other test, as it wrote it.
fn sim_ask(ask: &str) -> Result<Value, String> {
    serde_json::from_str(ask).map_err(|e| format!("those settings are not right: {e}"))
}

/// An agent's stress check, as it wrote it.
fn stress_ask(settings: &str) -> Result<stressdata::Ask, String> {
    serde_json::from_str(settings).map_err(|e| format!("those settings are not right: {e}"))
}

/// What an agent is told about a run: the figures the window shows.
fn told_flow(r: &cfd::Report, s: &cfd::Settings) -> String {
    let spun = simulate::told_spun(r);
    // The second lot is worked out from the first, so it goes when any of it does.
    if ["cd", "cl", "cs", "cm", "ld"]
        .iter()
        .any(|f| held_back(r, f).is_some())
    {
        return format!(
            "{}\nThe coefficients and forces worked out from the withheld figures are withheld too.{spun}",
            describe_flow(r)
        );
    }
    format!("{}\n{}{spun}", describe_flow(r), flowdata::describe(r, s))
}

/// An agent's wind-tunnel request, with as many cells as this shape needs,
/// and the sweep it asked for, if any: {"sweep": {"kind": "angle", "from":
/// -4, "to": 12, "steps": 5}}.
fn air_test(
    settings: &str,
    mesh: &Mesh,
) -> Result<(cfd::Settings, simulate::Blow, Option<flowdata::Sweep>), String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Ask {
        direction: String,
        speed: f64,
        #[serde(default)]
        fluid: String,
        #[serde(default)]
        ground: bool,
        #[serde(default)]
        sweep: Option<flowdata::Sweep>,
        #[serde(default)]
        spinners: Vec<cfd::Spinner>,
        /// Cells along the longest side, instead of what suits the shape.
        cells: Option<u32>,
        #[serde(default)]
        fast: bool,
    }
    let a: Ask =
        serde_json::from_str(settings).map_err(|e| format!("those settings are not right: {e}"))?;
    let sweep = a.sweep;
    if sweep.is_some() && (a.fast || !a.spinners.is_empty()) {
        return Err("A sweep runs with nothing turning and without fast. Ask for one run at a time instead.".into());
    }
    let blow = simulate::Blow {
        spinners: a.spinners,
        device: if a.fast { "gpu" } else { "" }.into(),
    };
    let s = cfd::Settings {
        cells: if cfg!(test) {
            12
        } else {
            a.cells
                .unwrap_or_else(|| cfd::suggested_cells(mesh, &a.direction))
                .clamp(8, 160)
        },
        direction: a.direction,
        speed: a.speed,
        fluid: if a.fluid == "water" {
            a.fluid
        } else {
            "air".into()
        },
        ground: a.ground,
        passes: 2.0,
    };
    Ok((s, blow, sweep))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_saves_files_and_estimates_a_print() {
        let dir = std::env::temp_dir().join(format!("tessel-act-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let m = script::build_simple("box(20, 20, 10)").unwrap();
        let go = |ask: &str| {
            act(
                &m,
                "box(20, 20, 10)",
                ask,
                &MACHINES[0],
                &MATERIALS[0],
                &AtomicBool::new(false),
                &dir,
            )
        };
        let said =
            go(r#"{"export": ["step", "stl", "script", "obj"], "name": "a/b plate"}"#).unwrap();
        assert!(
            said.contains("a-b plate.step")
                && said.contains("a-b plate.stl")
                && said.contains("a-b plate.rhai"),
            "{said}"
        );
        assert!(said.contains("\"obj\" is not"), "{said}");
        // A second save never overwrites the first.
        assert!(
            go(r#"{"export": "step", "name": "a/b plate"}"#)
                .unwrap()
                .contains("a-b plate 2.step")
        );
        let est = go(r#"{"estimate": {"layer": 0.2, "infill": 20}}"#).unwrap();
        assert!(est.contains("min") && est.contains(" g "), "{est}");
        let more = go(r#"{"estimate": {"pattern": "gyroid", "raft": 3, "support_style": "tree"}}"#);
        assert_ne!(more.unwrap(), est);
        assert!(go(r#"{"estimate": {"raft": "thick"}}"#).is_err());
        assert!(
            go(r#"{"files": true}"#)
                .unwrap()
                .contains("a-b plate 2.step")
        );
        assert!(go("{}").is_err() && go("not json").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn app() -> Arc<App> {
        let dir = {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            std::env::temp_dir().join(format!(
                "tessel-test-{}-{}-{n}",
                std::process::id(),
                now_ms()
            ))
        };
        App::new(
            dir,
            Secrets {
                get: Box::new(|_| None),
                set: Box::new(|_, _| Ok(())),
            },
        )
    }
    fn wait(a: &Arc<App>, what: &str) -> Value {
        for _ in 0..600 {
            let p = a.call("poll", &json!({"chat": 0})).unwrap();
            if p[what]["running"] == false {
                return p[what].clone();
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("{what} never finished");
    }

    #[test]
    fn a_movement_is_run_polled_fetched_and_stopped() {
        let a = app();
        let sim = |a: &Arc<App>| {
            for _ in 0..600 {
                let p = a.call("poll", &json!({"chat": 0})).unwrap();
                if p["sims"]["motion"]["running"] == false {
                    return p["sims"]["motion"].clone();
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            panic!("it never finished");
        };
        let script = |s: &str| {
            json!({"script": format!(
                r#"part("arm", box(40, 10, 5)); hinge("pin", "ground", "arm", [0, 0, 0], [0, 0, 1]);
                motor_speed("pin", 60); motion_time({s});"#
            )})
        };
        let m = a.call("build", &script("0.5")).unwrap();
        assert_eq!(m["model"]["joints"], 1);
        a.call("sim_run", &json!({"kind": "motion", "settings": {}}))
            .unwrap();
        let p = sim(&a);
        assert!(
            p["error"].is_null() && p["fits"] == true && p["rev"] == 1,
            "{p}"
        );
        // The long lists are fetched, not polled.
        assert!(p.get("report").is_none());
        let r = a.call("sim_report", &json!({"kind": "motion"})).unwrap();
        assert_eq!(r["joints"][0]["name"], "pin");
        assert!(!a.bin("motion").unwrap().is_empty());
        // Another movement of the same shapes is another model.
        a.call("build", &script("200")).unwrap();
        assert_eq!(sim(&a)["fits"], false);
        a.call("sim_run", &json!({"kind": "motion"})).unwrap();
        a.call("sim_stop", &json!({"kind": "motion"})).unwrap();
        assert_eq!(sim(&a)["error"], "Stopped.");
        let e = a.call("sim_run", &json!({"kind": "magic"})).unwrap_err();
        assert!(e.contains("magic"));
    }

    #[test]
    fn a_stopped_sweep_of_the_agents_does_not_keep_the_air_busy() {
        let a = app();
        a.call("build", &json!({"script": "sphere(10)"})).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let shop = Shop {
            app: &a,
            machine: String::new(),
            material: String::new(),
            cancel: &cancel,
            built: Mutex::new(None),
            wired: Mutex::default(),
        };
        let ask = r#"{"direction": "+x", "speed": 10, "cells": 60000, "sweep": {"kind": "speed", "from": 5, "to": 40, "steps": 12}}"#;
        let said = std::thread::scope(|s| {
            let t = s.spawn(|| shop.flow(ask).unwrap_err());
            while !lock(&a.flow).sweep.running && !t.is_finished() {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            lock(&a.flow_stop).store(true, Ordering::Relaxed);
            t.join().unwrap()
        });
        assert!(said.starts_with("The person stopped"), "{said}");
        assert!(!lock(&a.flow).sweep.running);
    }

    #[test]
    fn stopping_the_agents_test_does_not_stop_the_agent() {
        let a = app();
        a.call("build", &json!({"script": "sphere(10)"})).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let shop = Shop {
            app: &a,
            machine: String::new(),
            material: String::new(),
            cancel: &cancel,
            built: Mutex::new(None),
            wired: Mutex::default(),
        };
        let (idle, going) = (
            || false,
            |stop: &Arc<AtomicBool>| {
                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err::<(), _>("Stopped.".to_string())
            },
        );
        let during = |f: &(dyn Fn() + Sync)| {
            std::thread::scope(|s| {
                let t = s.spawn(|| shop.test(&a.flow_stop, &idle, going).unwrap_err());
                while lock(&a.agent_test).is_none() {
                    std::thread::yield_now();
                }
                f();
                t.join().unwrap()
            })
        };
        // The person stops it, or starts their own: the agent goes on.
        let said = during(&|| lock(&a.flow_stop).store(true, Ordering::Relaxed));
        assert!(said.starts_with("The person stopped"), "{said}");
        let said = during(&|| drop(renew(&a.flow_stop)));
        assert!(said.starts_with("The person stopped"), "{said}");
        assert!(!cancel.load(Ordering::Relaxed));
        // Stopping the agent leaves what the person started alone.
        *lock(&a.chat_stop) = cancel.clone();
        lock(&a.chat).running = true;
        let theirs = Mutex::new(None);
        let said = during(&|| {
            *lock(&theirs) = Some(renew(&a.flow_stop));
            a.stop_chat();
        });
        assert_eq!(said, "Stopped.");
        assert!(!lock(&theirs).take().unwrap().load(Ordering::Relaxed));
        // It waits for a test of the person's, and Stop ends the waiting.
        let r = shop.test(&a.flow_stop, &|| true, |_| Ok(()));
        assert_eq!(r.unwrap_err(), "Stopped.");
    }

    #[test]
    fn the_window_knows_whether_the_air_ran_over_this_model() {
        let a = app();
        let fits = || a.call("poll", &json!({"chat": 0})).unwrap()["flow"]["fits"] == true;
        a.call("build", &json!({"script": "sphere(10)"})).unwrap();
        assert!(!fits());
        let m = a.model().unwrap();
        let (s, blow, _) = air_test(
            r#"{"direction": "+x", "speed": 0.1, "fluid": "air"}"#,
            &m.mesh,
        )
        .unwrap();
        let stop = renew(&a.flow_stop);
        a.run_flow(&m, &s, &blow, &stop).unwrap();
        assert!(fits());
        a.call("build", &json!({"script": "sphere(11)"})).unwrap();
        assert!(!fits());
        a.call("build", &json!({"script": "sphere(10)"})).unwrap();
        assert!(fits());
    }

    #[test]
    fn advice_never_reaches_the_model_even_if_the_agent_sends_one() {
        let a = app();
        let run = {
            let mut c = lock(&a.chat);
            (c.running, c.turn.level) = (true, agent::Level::Advise);
            c.run += 1;
            c.run
        };
        a.hear(Event::Script("box(9, 9, 9)".into()), &Live::default(), run);
        let mut c = lock(&a.chat);
        assert_eq!(c.script_rev, 0);
        assert!(c.chats.work().offer.is_none() && c.chats.work().script.is_empty());
    }

    #[test]
    fn an_agent_can_test_airflow_twice_in_one_job() {
        let a = app();
        a.call("build", &json!({"script": "sphere(10)"})).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let shop = Shop {
            app: &a,
            machine: String::new(),
            material: String::new(),
            cancel: &cancel,
            built: Mutex::new(None),
            wired: Mutex::default(),
        };
        for _ in 0..2 {
            let r = shop
                .flow(r#"{"direction": "+x", "speed": 0.1, "fluid": "air"}"#)
                .unwrap();
            assert!(r.starts_with("Drag"), "{r}");
        }
        // Its switch must still stop it afterwards.
        cancel.store(true, Ordering::Relaxed);
        assert!(shop.flow(r#"{"direction": "+x", "speed": 0.1}"#).is_err());
    }

    const HELD_BAR: &str = r#"{"detail": "quick", "holds": [{"Box": {"lo": [-31, -6, -1], "hi": [-30, 6, 11]}}],
        "loads": [{"Force": {"at": [30, 0, 5], "newtons": [0, 0, -5], "spread_mm": 4}}]}"#;

    #[test]
    fn a_stress_check_runs_reports_and_is_drawn() {
        let a = app();
        let ask: Value = serde_json::from_str(HELD_BAR).unwrap();
        let go = json!({"settings": ask, "material": "PETG"});
        assert!(a.call("stress", &go).is_err(), "there is no model yet");
        a.call("build", &json!({"script": "box(60, 10, 10)"}))
            .unwrap();
        assert!(a.bin("stress").is_err());
        a.call("stress", &go).unwrap();
        let s = wait(&a, "stress");
        assert_eq!(
            (&s["error"], &s["field"], &s["withheld"]),
            (&Value::Null, &json!(1), &json!([]))
        );
        assert_eq!(
            (&s["material"]["name"], &s["parts"]),
            (&json!("PETG"), &json!([0]))
        );
        assert!(s["report"]["safety"].as_f64().unwrap() > 1.0);
        let b = a.bin("stress").unwrap();
        let dims: Vec<usize> = (0..3)
            .map(|i| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap()) as usize)
            .collect();
        assert_eq!(b.len(), 28 + dims.iter().product::<usize>() * 16);
        // It goes with the model while the model is that one, and again after an undo.
        let fits = |script: &str| {
            a.call("build", &json!({"script": script})).unwrap();
            a.call("poll", &json!({"chat": 0})).unwrap()["stress"]["fits"].clone()
        };
        assert_eq!(s["fits"], true);
        assert_eq!(fits("box(60, 10, 12)"), false);
        assert_eq!(fits("box(60, 10, 10)"), true);
        // What cannot be checked says why, and leaves nothing running.
        let none = json!({"settings": {"loads": ask["loads"]}, "material": "PLA"});
        a.call("stress", &none).unwrap();
        assert!(
            wait(&a, "stress")["error"]
                .as_str()
                .unwrap()
                .contains("holds the part")
        );
        let rubber = json!({"settings": ask, "material": "TPU"});
        assert!(
            a.call("stress", &rubber)
                .unwrap_err()
                .contains("no strength figures")
        );
    }

    #[test]
    fn the_wind_pushes_only_on_the_model_that_was_in_the_tunnel() {
        let a = app();
        a.call("build", &json!({"script": "box(10, 40, 40)"}))
            .unwrap();
        let go = json!({"settings": {"holds": ["Floor"], "wind": true, "detail": "quick"}, "material": "PLA"});
        assert!(a.call("stress", &go).unwrap_err().contains("wind tunnel"));
        a.call("flow", &json!({"settings": {"direction": "+x", "speed": 10.0, "fluid": "air", "cells": 12, "ground": false, "passes": 1.0}})).unwrap();
        wait(&a, "flow");
        a.call("stress", &go).unwrap();
        let s = wait(&a, "stress");
        assert!(s["report"]["load_n"][0].as_f64().unwrap() > 0.0, "{s}");
        a.call("build", &json!({"script": "box(10, 40, 50)"}))
            .unwrap();
        assert!(a.call("stress", &go).unwrap_err().contains("wind tunnel"));
    }

    #[test]
    fn an_agent_checks_stress_and_stopping_it_stops_the_check() {
        let a = app();
        a.call("build", &json!({"script": "box(60, 10, 10)"}))
            .unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let shop = Shop {
            app: &a,
            machine: String::new(),
            material: "PLA".into(),
            cancel: &cancel,
            built: Mutex::new(None),
            wired: Mutex::default(),
        };
        for _ in 0..2 {
            let r = shop.stress(HELD_BAR).unwrap();
            assert!(r.starts_with("Safety factor against yield"), "{r}");
        }
        assert!(
            shop.stress(r#"{"hold": []}"#)
                .unwrap_err()
                .contains("not right")
        );
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(shop.stress(HELD_BAR).unwrap_err(), "Stopped.");
        assert_eq!(wait(&a, "stress")["running"], false);
    }

    #[test]
    fn goals_are_checked_for_the_window_and_for_an_agent() {
        let a = app();
        let held = r#"let held = #{ detail: "quick", holds: ["Floor"], loads: [#{ Force: #{ at: [0, 0, 40], newtons: [20, 0, 0], spread_mm: 5 } }] };"#;
        let script = |g: &str| format!("box(10, 10, 40); {held} {g} box(10, 10, 40)");
        let first = script(r#"goal("bend < 1 mm", held); goal("weight < 10 g");"#);
        a.call("build", &json!({"script": first})).unwrap();
        let states = || {
            let l = a.call("goals", &json!({"material": "PLA"})).unwrap();
            let l = l.as_array().unwrap().clone();
            l.iter().map(|g| g["state"].clone()).collect::<Vec<_>>()
        };
        assert_eq!(states(), ["unchecked", "pass"]);
        a.call("goals_run", &json!({"material": "PLA"})).unwrap();
        let p = wait(&a, "goals");
        assert!(p["error"].is_null() && p["rev"] == 2, "{p}");
        assert_eq!(states(), ["pass", "pass"]);
        // The Stress tab still shows what the person left there: nothing.
        assert!(a.call("poll", &json!({"chat": 0})).unwrap()["stress"]["report"].is_null());
        // An agent hears of them with every build, and its check shows in the window.
        let cancel = Arc::new(AtomicBool::new(false));
        let shop = Shop {
            app: &a,
            machine: String::new(),
            material: "PLA".into(),
            cancel: &cancel,
            built: Mutex::new(None),
            wired: Mutex::default(),
        };
        let picture = a.dir.join("view.png");
        let next =
            script(r#"goal("bend < 1 mm", held); goal("weight < 2 g");"#).replace("40)", "41)");
        let said = shop.build(&next, &picture).unwrap();
        assert!(
            said.contains("GOALS: 0 of 2 goals met, 1 not met, 1 out of date.")
                && said.contains("2. FAIL: Weighs under 2 g."),
            "{said}"
        );
        assert!(
            shop.goals(r#"{"only": [3]}"#)
                .unwrap_err()
                .contains("no goal 3")
        );
        assert!(
            shop.goals(r#"{"all": true}"#)
                .unwrap_err()
                .contains("not right")
        );
        let said = shop.goals("{}").unwrap();
        assert!(said.starts_with("1 of 2 goals met, 1 not met."), "{said}");
        let (goals, stand) = shop.standing();
        assert_eq!((goals.len(), stand[0].state), (2, goals::Standing::Pass));
        a.call("build", &json!({"script": next})).unwrap();
        assert_eq!(states(), ["pass", "fail"]);
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(shop.goals("{}").unwrap_err(), "Stopped.");
    }

    #[test]
    fn withheld_airflow_figures_are_told_with_the_reason_not_the_number() {
        let m = script::build_simple("sphere(10)").unwrap();
        let s = cfd::Settings {
            direction: "+x".into(),
            speed: 10.0,
            fluid: "air".into(),
            cells: 12,
            ground: false,
            passes: 1.0,
        };
        let (mut r, _) = cfd::run(&m.mesh, &s, &AtomicBool::new(false), &|_, _, _| {}).unwrap();
        (r.drag_n, r.cd, r.withheld) = (7.1234, 7.77, vec!["cd: shock waves".into()]);
        let t = told_flow(&r, &s);
        assert!(t.starts_with("Drag withheld (shock waves), lift"), "{t}");
        assert!(!t.contains("7.12") && !t.contains("7.77"), "{t}");
        assert!(!t.contains("Lift over drag"), "{t}");
        r.withheld.clear();
        assert!(told_flow(&r, &s).starts_with("Drag 7.1234 N (Cd 7.77)"));
    }

    #[test]
    fn files_stay_with_the_message_they_came_with() {
        let a = app();
        let send = |name: &str| {
            a.call("attach", &json!({"name": name, "data": "aGk="}))
                .unwrap()
        };
        let (sent, unsent) = (send("a.txt"), send("b.txt"));
        let id = |v: &Value| format!("file:{}", v["id"].as_str().unwrap());
        assert_eq!(a.bin(&id(&sent)).unwrap(), b"hi");
        assert!(a.bin("file:../chat.json").is_err());
        {
            let mut c = lock(&a.chat);
            c.chats
                .work()
                .items
                .push(json!({"kind": "say", "who": "You", "text": "", "files": [sent]}));
            c.chats.keep().unwrap();
        }
        let none = Secrets {
            get: Box::new(|_| None),
            set: Box::new(|_, _| Ok(())),
        };
        let b = App::new(a.dir.clone(), none);
        assert!(b.bin(&id(&sent)).is_ok() && b.bin(&id(&unsent)).is_err());
        let gone = json!({"text": "x", "script": "", "machine": "", "material": "", "files": [unsent],
            "account": {"id": "x", "tool": "claude", "label": "", "dir": "", "ready": true, "detail": ""}});
        assert!(b.call("ask", &gone).unwrap_err().contains("b.txt is gone"));
    }

    #[test]
    fn many_parts_are_joined_into_the_same_solid() {
        // 100 boxes of 8 mm, 12 mm apart, and then 7 mm apart in a row so that each overlaps the next by 1 mm.
        let volume = |step: &str| {
            let s = format!(
                "for i in 0..100 {{ part(\"p\" + i, box(8, 8, 8).move(i * {step}, 0, 0)); }}"
            );
            script::build_simple(&s).unwrap().solid.volume()
        };
        assert!((volume("12.0") - 100.0 * 512.0).abs() < 1e-3);
        assert!((volume("7.0") - (99.0 * 7.0 + 8.0) * 64.0).abs() < 1e-3);
    }
    #[test]
    fn a_long_build_can_be_stopped_and_the_model_stays() {
        let a = app();
        a.call("build", &json!({"script": "box(9, 9, 9)"})).unwrap();
        let parts = a.model().unwrap().parts.len();
        let long = "for i in 0..100000 { part(\"p\" + i, sphere(5).cut(box(3, 3, 30)).move(i * 12.0, 0, 0)); }";
        let told = std::thread::scope(|s| {
            let run = s.spawn(|| a.call("build", &json!({"script": long})));
            // Until it has begun, there is nothing to stop.
            while !run.is_finished() {
                a.call("build_stop", &json!({})).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            run.join().unwrap()
        });
        assert!(told.is_err());
        assert_eq!(a.model().unwrap().parts.len(), parts);
        assert!(a.call("build", &json!({"script": "box(9, 9, 9)"})).is_ok());
    }
    #[test]
    fn stop_frees_the_chat_at_once_and_drops_what_the_run_says_after() {
        let a = app();
        let run = {
            let mut c = lock(&a.chat);
            c.running = true;
            c.run += 1;
            c.status = "Building".into();
            c.run
        };
        let live = Live::default();
        a.call("ask_stop", &json!({})).unwrap();
        let (rev, items) = {
            let mut c = lock(&a.chat);
            assert!(!c.running && c.status.is_empty());
            let items = c.chats.work().items.clone();
            assert_eq!(items.last().unwrap()["text"], "Stopped.");
            (c.script_rev, items.len())
        };
        // The run was in the middle of a long build; it ends and speaks up.
        a.hear(Event::Script("box(9, 9, 9)".into()), &live, run);
        a.hear(Event::Say(Who::Designer, "Here it is.".into()), &live, run);
        a.hear(Event::Status("Round 2".into()), &live, run);
        let mut c = lock(&a.chat);
        assert_eq!(
            c.script_rev, rev,
            "a stopped run must not replace the model"
        );
        assert_eq!(c.chats.work().items.len(), items);
        assert!(c.status.is_empty() && !c.running);
    }

    #[test]
    fn the_window_follows_a_script_being_written() {
        let a = app();
        let live = Arc::new(Live::default());
        *lock(&a.live) = Some(live.clone());
        let run = {
            let mut c = lock(&a.chat);
            c.running = true;
            c.run += 1;
            c.run
        };
        assert!(a.bin("live").is_err());
        let stop = Arc::new(AtomicBool::new(false));
        std::thread::scope(|t| {
            t.spawn(|| live.run(&stop));
            a.hear(Event::Typing("A box.".into()), &live, run);
            a.hear(
                Event::Live("rhai", "let a = box(9, 9, 9);\nlet b = sph".into()),
                &live,
                run,
            );
            live.settle(std::time::Duration::from_secs(9), &stop);
            let c = a.call("poll", &json!({"chat": 0})).unwrap()["chat"].clone();
            assert_eq!(
                (
                    &c["typing"],
                    &c["kind"],
                    &c["live"]["rev"],
                    &c["live"]["row"]
                ),
                (&json!("A box."), &json!("rhai"), &json!(1), &json!(1))
            );
            assert_eq!(c["live"]["line"], "let a = box(9, 9, 9);");
            let b = a.bin("live").unwrap();
            let u = |i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
            // Frame 1, part 0 active, one part; its mesh follows its colour and name.
            assert_eq!([u(0), u(1), u(2), u(7)], [1, 0, 1, 1]);
            assert_eq!(u(8), 36, "corners of a box");
            a.hear(Event::Status("Looking".into()), &live, run);
            assert!(a.call("poll", &json!({"chat": 0})).unwrap()["chat"]["live"].is_null());
            live.close();
        });
    }

    #[test]
    fn an_agent_draws_in_the_window_and_hears_back() {
        assert_eq!(from_base64("VGVzc2Vs"), b"Tessel");
        assert_eq!(from_base64("aGk="), b"hi");
        let a = app();
        let cancel = Arc::new(AtomicBool::new(false));
        let shop = Shop {
            app: &a,
            machine: String::new(),
            material: String::new(),
            cancel: &cancel,
            built: Mutex::new(None),
            wired: Mutex::default(),
        };
        let file = std::env::temp_dir().join("tessel-test-draw.png");
        std::thread::scope(|s| {
            let t = s.spawn(|| shop.draw("C 0,0 5", &file));
            let ask = loop {
                let p = a.call("poll", &json!({"chat": 0})).unwrap();
                if p["chat"]["draw"].is_object() {
                    break p["chat"]["draw"].clone();
                }
            };
            assert_eq!(ask["script"], "C 0,0 5");
            a.call(
                "drawn",
                &json!({"id": 1, "ok": true, "text": "stale", "picture": ""}),
            )
            .unwrap();
            a.call("drawn", &json!({"id": ask["id"], "ok": true, "text": "1 objects", "picture": "data:image/png;base64,aGk="})).unwrap();
            assert_eq!(t.join().unwrap().unwrap(), "1 objects");
        });
        assert_eq!(std::fs::read(&file).unwrap(), b"hi");
    }

    #[test]
    fn slicing_from_the_interface_gives_toolpaths_and_a_file() {
        let a = app();
        assert!(a.bin("mesh").is_err());
        a.call("build", &json!({"script": "box(20, 20, 4)"}))
            .unwrap();
        a.call(
            "slice",
            &json!({"settings": {}, "machine": "Prusa MK4", "material": "PLA"}),
        )
        .unwrap();
        assert_eq!(wait(&a, "slice")["summary"]["layers"], 20);
        let b = a.bin("toolpaths").unwrap();
        let n = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!(b.len(), 12 + n(0) * 8 + n(4) * 20);
        let out = std::env::temp_dir().join("tessel-test.gcode");
        a.call("save", &json!({"path": out, "kind": "gcode"}))
            .unwrap();
        assert!(std::fs::read_to_string(&out).unwrap().contains(";LAYER:19"));
    }

    #[test]
    fn a_failed_build_keeps_the_last_good_model() {
        let a = app();
        a.call("build", &json!({"script": "box(20, 20, 4)"}))
            .unwrap();
        let before = a.bin("mesh").unwrap();
        assert!(a.call("build", &json!({"script": "box(20,"})).is_err());
        assert_eq!(a.bin("mesh").unwrap(), before);
    }
}
