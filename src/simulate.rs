//! The tests beside airflow and stress, as the app and the agents run them.
//! Each is a kind: what may be asked of it, which solver answers, how the
//! answer is told in words, and what is kept for the 3D view and for other
//! tests to build on. The sums themselves are in the solvers.
use crate::cfd::{self, Spinner};
use crate::engine::{self, Engine};
use crate::mesh::Mesh;
use crate::script::Model;
use crate::{heat, inspect, motion, stress, stressdata};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::OpType;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub const KINDS: [&str; 5] = ["motion", "engine", "heat", "shake", "buckle"];

type Progress<'a> = &'a (dyn Fn(f32) + Sync);
/// A test ready to run: what was asked made sense for this model.
type Job = Box<dyn FnOnce(&Arc<AtomicBool>, Progress) -> Result<Done, String> + Send>;

/// What a run leaves behind.
struct Done {
    /// For the window: the solver's own report.
    report: Value,
    /// For an agent.
    said: String,
    kept: Kept,
}

/// What the 3D view and other tests need of a run.
#[derive(Clone)]
enum Kept {
    Motion(Arc<(motion::Report, motion::Track)>),
    Heat(Arc<Warmed>),
    /// Shapes the part moves in, one picture each.
    Shapes(Arc<Vec<stressdata::Shown>>),
    /// The report says it all.
    Nothing,
}

#[derive(Default)]
struct State {
    running: bool,
    progress: f32,
    error: Option<String>,
    ask: Value,
    report: Option<Arc<Value>>,
    kept: Option<Kept>,
    /// Goes up with every answer.
    rev: u64,
    /// The model it is about, and whether the model of that number on show
    /// is still the same.
    of: Option<Arc<Model>>,
    fits: Option<(u64, bool)>,
}

#[derive(Default)]
struct Run {
    state: Mutex<State>,
    stop: Mutex<Arc<AtomicBool>>,
}

/// All the tests, each with its last answer or the run at work.
#[derive(Default)]
pub struct Lab([Run; KINDS.len()]);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Why a figure must not be read as a number, if so. Reports say it as
/// "name: why" or "name, name: why"; "all" stands for every figure.
pub fn why<'a>(withheld: &'a [String], name: &str) -> Option<&'a str> {
    withheld.iter().find_map(|w| {
        let (names, why) = w.split_once(": ")?;
        (names.split(", ").any(|n| n == name || n == "all")).then_some(why)
    })
}

/// Whether two models would give a test the same answer.
fn same(a: &Model, b: &Model) -> bool {
    a.parts.len() == b.parts.len()
        && (a.parts.iter().zip(&b.parts)).all(|(p, q)| {
            p.name == q.name && p.material == q.material && p.mesh.verts == q.mesh.verts
        })
        && json!(a.motion) == json!(b.motion)
}

impl Lab {
    fn at(&self, kind: &str) -> Result<&Run, String> {
        let i = KINDS.iter().position(|k| *k == kind);
        i.map(|i| &self.0[i])
            .ok_or_else(|| format!("There is no test called \"{kind}\"."))
    }

    /// The stop switch of a kind, for whoever starts a run or presses it.
    pub fn switch(&self, kind: &str) -> Result<&Mutex<Arc<AtomicBool>>, String> {
        self.at(kind).map(|r| &r.stop)
    }

    pub fn stop_all(&self) {
        for r in &self.0 {
            lock(&r.stop).store(true, Ordering::Relaxed);
        }
    }

    /// Take a job on: it counts as running from now, so that the window never
    /// sees a gap between asking and starting.
    pub fn begin(&self, kind: &str, m: &Arc<Model>, ask: &Value) -> Result<(), String> {
        let mut s = lock(&self.at(kind)?.state);
        *s = State {
            running: true,
            ask: ask.clone(),
            rev: s.rev,
            of: Some(m.clone()),
            ..Default::default()
        };
        Ok(())
    }

    /// Run a test and keep the answer for the window. `stop` is in place as
    /// the current switch; when another takes its place this one keeps quiet.
    pub fn run(
        &self,
        kind: &str,
        m: &Arc<Model>,
        ask: &Value,
        printing: &str,
        stop: &Arc<AtomicBool>,
    ) -> Result<String, String> {
        let job = self.job(kind, m, ask, printing)?;
        self.begin(kind, m, ask)?;
        self.finish(kind, job, stop)
    }

    fn finish(&self, kind: &str, job: Job, stop: &Arc<AtomicBool>) -> Result<String, String> {
        let run = self.at(kind)?;
        let mine = || Arc::ptr_eq(stop, &lock(&run.stop));
        let r = crate::api::guard(|| {
            job(stop, &|p| {
                if mine() {
                    lock(&run.state).progress = p;
                }
            })
        });
        if !mine() {
            return Err("Stopped.".into());
        }
        let mut s = lock(&run.state);
        s.running = false;
        match r {
            Ok(d) => {
                s.progress = 1.0;
                s.report = Some(Arc::new(d.report));
                s.kept = Some(d.kept);
                s.rev += 1;
                Ok(d.said)
            }
            Err(e) => {
                // Each solver has its own words for this; the window knows ours.
                let e = if stop.load(Ordering::Relaxed) {
                    "Stopped.".into()
                } else {
                    e
                };
                s.error = Some(e.clone());
                Err(e)
            }
        }
    }

    /// Start a run for the window, on a thread of its own. `lab` finds this
    /// lab again from there.
    pub fn start<T: Send + Sync + 'static>(
        owner: &Arc<T>,
        lab: fn(&T) -> &Lab,
        kind: &str,
        m: Arc<Model>,
        ask: Value,
        printing: &str,
    ) -> Result<(), String> {
        let here = lab(owner);
        let job = here.job(kind, &m, &ask, printing)?;
        let stop = crate::api::renew(here.switch(kind)?);
        here.begin(kind, &m, &ask)?;
        let (owner, kind) = (owner.clone(), kind.to_string());
        std::thread::spawn(move || {
            let _ = lab(&owner).finish(&kind, job, &stop);
        });
        Ok(())
    }

    /// How each test stands, without the long lists: those are fetched once.
    pub fn poll(&self, now: (u64, Option<&Arc<Model>>)) -> Value {
        let one = |r: &Run| {
            let mut s = lock(&r.state);
            // Whole meshes are held against each other, so once a model.
            if s.fits.is_none_or(|f| f.0 != now.0) {
                let fits = s.of.as_ref().zip(now.1).is_some_and(|(a, b)| same(a, b));
                s.fits = Some((now.0, fits));
            }
            json!({"running": s.running, "progress": s.progress, "error": s.error, "rev": s.rev,
                "done": s.report.is_some(), "fits": s.fits.is_some_and(|f| f.1), "ask": s.ask})
        };
        (KINDS.iter().zip(&self.0))
            .map(|(k, r)| (k.to_string(), one(r)))
            .collect::<serde_json::Map<_, _>>()
            .into()
    }

    /// The whole last report of a test.
    pub fn report(&self, kind: &str) -> Result<Value, String> {
        Ok(lock(&self.at(kind)?.state)
            .report
            .as_ref()
            .map_or(Value::Null, |r| (**r).clone()))
    }

    /// What was kept of a kind's last run, if it is about this model.
    fn kept(&self, kind: &str, m: &Arc<Model>) -> Option<Kept> {
        let s = lock(&self.at(kind).ok()?.state);
        let of = s.of.as_ref()?;
        (Arc::ptr_eq(of, m) || same(of, m))
            .then(|| s.kept.clone())
            .flatten()
    }

    /// Bulk numbers for the 3D view, little-endian. "motion": how many
    /// moments and parts, then the times, then x y z and a quaternion for
    /// each part at each moment. "heat", and "shake.2" for the third shape:
    /// a grid as the stress check packs it.
    pub fn bin(&self, name: &str) -> Result<Vec<u8>, String> {
        let (kind, nth) = name.split_once('.').unwrap_or((name, "0"));
        let kept = lock(&self.at(kind)?.state).kept.clone();
        let mut out = Vec::new();
        match kept.ok_or("That test has not run yet.")? {
            Kept::Motion(k) => {
                let t = &k.1;
                for n in [t.times.len(), t.parts.len()] {
                    out.extend((n as u32).to_le_bytes());
                }
                let all = t.times.iter().chain(t.poses.iter().flatten().flatten());
                all.for_each(|v| out.extend(v.to_le_bytes()));
            }
            Kept::Heat(k) => out = k.shown.bytes(),
            Kept::Shapes(l) => {
                let l = nth.parse::<usize>().ok().and_then(|i| l.get(i));
                out = l.ok_or("There is no such shape.")?.bytes();
            }
            Kept::Nothing => return Err("There is nothing to draw of that test.".into()),
        }
        Ok(out)
    }

    /// Settle what was asked, before anything runs.
    fn job(&self, kind: &str, m: &Arc<Model>, ask: &Value, printing: &str) -> Result<Job, String> {
        match kind {
            "motion" => move_it(m, read(ask)?),
            "engine" => fire(m, read(ask)?),
            "heat" => warm_up(m, read(ask)?, printing),
            "shake" => self.shake(m, ask, printing),
            "buckle" => self.buckle(m, ask, printing),
            _ => Err(format!("There is no test called \"{kind}\".")),
        }
    }

    /// What the last heat run does to the part a check is about, if asked for.
    pub fn warmth(
        &self,
        m: &Arc<Model>,
        ask: &stressdata::Ask,
        job: &stressdata::Job,
    ) -> Result<Option<Warmth>, String> {
        if !ask.heat {
            return Ok(None);
        }
        let Some(Kept::Heat(run)) = self.kept("heat", m) else {
            return Err("Run the heat on this model first, then add what it does.".into());
        };
        if let Some(why) = &run.held_back {
            return Err(format!("That heat run cannot be built on: {why}"));
        }
        let made = &job.settings.material.name;
        if run.parts != job.parts || &run.material != made {
            return Err(format!(
                "The heat was worked out for {} in {}. Run it again for {} in {made}.",
                run.what, run.material, job.what
            ));
        }
        let hot = stress::hot(made, run.start_c)?;
        Ok(Some(Warmth { run, hot }))
    }

    /// A stress check's ask, settled for a sum that builds on the same holds
    /// and loads.
    fn strained(
        &self,
        m: &Arc<Model>,
        ask: &Value,
        printing: &str,
    ) -> Result<(stressdata::Job, Option<Warmth>), String> {
        let ask: stressdata::Ask = read(ask)?;
        if ask.wind {
            return Err(
                "The wind can be added to the stress check only. Put a Force where it pushes."
                    .into(),
            );
        }
        let mut job = stressdata::job(m, &ask, printing)?;
        self.moving_loads(m, &ask, &mut job)?;
        let warm = self.warmth(m, &ask, &job)?;
        Ok((job, warm))
    }

    /// The speeds a part rings at, and with "turning" how they change as it
    /// turns.
    fn shake(&self, m: &Arc<Model>, ask: &Value, printing: &str) -> Result<Job, String> {
        let mut ask = ask.clone();
        let mut take = |name: &str| ask.as_object_mut().and_then(|o| o.remove(name));
        let count = take("count").map_or(Ok(6), |v| read::<usize>(&v))?;
        if !(1..=12).contains(&count) {
            return Err("count is how many ways of shaking to find, from 1 to 12.".into());
        }
        let turning = take("turning").filter(|v| !v.is_null());
        let turning: Option<Turning> = turning.map(|v| read(&v)).transpose()?;
        if turning
            .as_ref()
            .is_some_and(|t| t.rpm.is_nan() || t.rpm <= 0.0)
        {
            return Err("turning needs an rpm above nought: the fastest it runs.".into());
        }
        let (job, warm) = self.strained(m, &ask, printing)?;
        Ok(Box::new(move |stop, progress| {
            let options = stress::Options {
                wind: None,
                heat: warm.as_ref().map(Warmth::on),
            };
            let share = if turning.is_some() { 0.3 } else { 1.0 };
            let (mut modes, shapes) =
                stress::vibrate(&job.mesh, &job.settings, &options, count, stop, &|p| {
                    progress(p * share)
                })?;
            let spin = turning.map(|t| {
                let mut orders = vec![1, 2];
                orders.extend(t.nudges.filter(|n| *n > 2));
                // Some way past the top speed: a crossing just above it is
                // felt below it too.
                let rotor = stress::Rotor {
                    axis: t.axis,
                    centre: t.centre_mm,
                    rpms: (0..=6).map(|i| t.rpm * 1.3 * f64::from(i) / 6.0).collect(),
                    orders,
                    modes: count.min(4),
                };
                stress::campbell(&job.mesh, &job.settings, &options, &rotor, stop, &|p| {
                    progress(share + p * (1.0 - share))
                })
            });
            let spin = spin.transpose()?;
            for w in &job.withheld {
                let why = w.split_once(": ").map_or("", |w| w.1);
                modes.withheld.push(format!("hz: {why}"));
            }
            modes.notes.splice(0..0, job.notes.iter().cloned());
            let shapes: Vec<_> = shapes.iter().map(stressdata::shown).collect();
            Ok(Done {
                said: shaken(&modes, spin.as_ref(), &job),
                report: json!({"modes": modes, "spin": spin, "most": shapes.iter().map(furthest).collect::<Vec<_>>(),
                    "what": job.what, "parts": job.parts, "material": job.settings.material.name, "careful": job.careful}),
                kept: Kept::Shapes(Arc::new(shapes)),
            })
        }))
    }

    /// How far the loads are from folding the part sideways.
    fn buckle(&self, m: &Arc<Model>, ask: &Value, printing: &str) -> Result<Job, String> {
        let (job, warm) = self.strained(m, ask, printing)?;
        Ok(Box::new(move |stop, progress| {
            let options = stress::Options {
                wind: None,
                heat: warm.as_ref().map(Warmth::on),
            };
            let (mut b, shape) =
                stress::buckling(&job.mesh, &job.settings, &options, stop, progress)?;
            for w in &job.withheld {
                let why = w.split_once(": ").map_or("", |w| w.1);
                b.withheld.push(format!("factor: {why}"));
            }
            b.withheld.dedup();
            b.notes.splice(0..0, job.notes.iter().cloned());
            let shown = stressdata::shown(&shape);
            Ok(Done {
                said: folded(&b, &job),
                report: json!({"buckling": b, "most": [furthest(&shown)],
                    "what": job.what, "parts": job.parts, "material": job.settings.material.name, "careful": job.careful}),
                kept: Kept::Shapes(Arc::new(vec![shown])),
            })
        }))
    }

    /// Add what a moving part bears at the moment asked for to a stress check.
    pub fn moving_loads(
        &self,
        m: &Arc<Model>,
        ask: &stressdata::Ask,
        job: &mut stressdata::Job,
    ) -> Result<(), String> {
        let Some(at) = ask.moment else { return Ok(()) };
        let [part] = job.parts[..] else {
            return Err("Choose the one part whose loads to take from the movement.".into());
        };
        if (ask.loads.iter()).any(|l| {
            matches!(
                l,
                stress::Load::Weight { .. }
                    | stress::Load::Accelerate { .. }
                    | stress::Load::Spin { .. }
            )
        }) {
            return Err("The loads of the movement have the part's weight and how it speeds up and turns in them already. Leave those out.".into());
        }
        let Some(Kept::Motion(run)) = self.kept("motion", m) else {
            return Err("Run the movement of this model first, then take its loads.".into());
        };
        let (report, track) = &*run;
        let end = track.times.last().copied().unwrap_or(0.0);
        if !(0.0..=end + 1e-4).contains(&at) {
            return Err(format!("The movement runs from 0 to {end:.2} s."));
        }
        let name = &m.parts[part].name;
        if !report.parts.iter().any(|p| &p.name == name) {
            return Err(format!("\"{name}\" does not move in that run."));
        }
        if m.parts.iter().filter(|p| &p.name == name).count() > 1 {
            return Err(format!(
                "Several parts are called \"{name}\". Give them names of their own first."
            ));
        }
        job.settings
            .loads
            .extend(motion::loads_at(m, track, report, name, at));
        job.notes.push(format!(
            "The loads are what the joints, springs and contacts put on \"{name}\" {at:.3} s into the movement, with its weight and how it speeds up and turns."
        ));
        for (list, why) in report.withheld.iter().filter_map(|w| w.split_once(": ")) {
            if !list.split(", ").any(|n| n == "force_n" || n == "all") {
                continue;
            }
            // A share between joints is a fair guess, told beside the answer.
            // A push that is left out would make the part look stronger.
            if list.contains("torque_nm") {
                job.careful
                    .push(format!("The joints' loads are a guess: {why}"));
            } else {
                job.withheld
                    .extend(["max_move_mm", "max_stress_mpa", "safety"].map(|n| {
                        format!("{n}: the joints' loads are not known well enough, as {why}")
                    }));
            }
        }
        Ok(())
    }
}

/// What was asked, or what is wrong with it.
fn read<T: DeserializeOwned>(ask: &Value) -> Result<T, String> {
    let ask = if ask.is_null() { &json!({}) } else { ask };
    serde_json::from_value(ask.clone()).map_err(|e| format!("those settings are not right: {e}"))
}

/// The number, or that it is withheld and why.
fn or_why(withheld: &[String], name: &str, told: String) -> String {
    match why(withheld, name) {
        Some(_) => "withheld".into(),
        None => told,
    }
}

/// The reasons and the notes, a line each.
fn told(s: &mut String, withheld: &[String], notes: &[String]) {
    for w in withheld {
        let _ = write!(s, "\n- WITHHELD {w}");
    }
    for n in notes {
        let _ = write!(s, "\n- {n}");
    }
}

/// About three figures, whatever the size.
fn few(v: f64) -> String {
    match v.abs() {
        0.0 => "0".into(),
        a if a < 0.001 => format!("{v:.1e}"),
        a if a < 1.0 => format!("{v:.4}"),
        a if a < 10.0 => format!("{v:.2}"),
        a if a < 100.0 => format!("{v:.1}"),
        _ => format!("{v:.0}"),
    }
}

// ---- Heat, vibration and folding ----

/// What a heat run leaves for the stress check.
pub struct Warmed {
    field: heat::Field,
    parts: Vec<usize>,
    what: String,
    material: String,
    start_c: f64,
    /// Why its temperatures are not to be built on.
    held_back: Option<String>,
    shown: stressdata::Shown,
}

/// That, with what the heat does to the material.
pub struct Warmth {
    run: Arc<Warmed>,
    hot: stress::Hot,
}

impl Warmth {
    pub fn on(&self) -> stress::Heat<'_> {
        stress::Heat {
            field: &self.run.field,
            hot: self.hot.clone(),
        }
    }
}

/// How it turns, for the speeds that set it ringing.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Turning {
    axis: [f32; 3],
    #[serde(default)]
    centre_mm: [f32; 3],
    /// The fastest it runs.
    rpm: f64,
    /// How many times a turn something nudges it, such as vanes it passes.
    #[serde(default)]
    nudges: Option<u32>,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct HeatAsk {
    part: String,
    material: String,
    /// Heat made in it, spread evenly through all of it.
    watts: f64,
    sources: Vec<heat::Source>,
    surfaces: Vec<heat::Surface>,
    start_c: f64,
    seconds: Option<f64>,
    steps: u32,
    detail: String,
}

impl Default for HeatAsk {
    fn default() -> Self {
        HeatAsk {
            part: String::new(),
            material: String::new(),
            watts: 0.0,
            sources: Vec::new(),
            surfaces: Vec::new(),
            start_c: 20.0,
            seconds: None,
            steps: 40,
            detail: String::new(),
        }
    }
}

fn warm_up(m: &Arc<Model>, ask: HeatAsk, printing: &str) -> Result<Job, String> {
    if !(1..=400).contains(&ask.steps) {
        return Err("steps goes from 1 to 400.".into());
    }
    let which = stressdata::Ask {
        part: ask.part,
        material: ask.material,
        detail: ask.detail,
        ..Default::default()
    };
    let mut job = stressdata::job(m, &which, printing)?;
    if job.parts.len() > 1 {
        job.notes = vec![format!(
            "The {} parts were taken as one solid piece, so heat crosses from one to the next as if there were no joint. Real joints hold some of it back.",
            job.parts.len()
        )];
    }
    let mut sources = ask.sources;
    if ask.watts != 0.0 {
        let (lo, hi) = job.mesh.bounds();
        sources.push(heat::Source {
            lo: lo.map(|v| v - 1.0),
            hi: hi.map(|v| v + 1.0),
            watts: ask.watts,
        });
    }
    let settings = heat::Settings {
        cells: job.settings.cells,
        material: heat::material(&job.settings.material.name)?,
        surfaces: ask.surfaces,
        sources,
        start_c: ask.start_c,
        seconds: ask.seconds,
        steps: ask.steps,
    };
    Ok(Box::new(move |stop, progress| {
        let (mut r, field) = heat::run(&job.mesh, &settings, stop, progress)?;
        // It says "temperatures" for all it found.
        for w in &mut r.withheld {
            if let Some(why) = w.strip_prefix("temperatures: ") {
                *w = format!("all: {why}");
            }
        }
        r.notes.splice(0..0, job.notes.iter().cloned());
        let shown = stressdata::shown(&stress::Field {
            origin: field.origin,
            cell: field.cell,
            dims: field.dims,
            data: (field.data.iter())
                .map(|t| [0.0, 0.0, 0.0, warmth_of(*t, &r)])
                .collect(),
        });
        let mut report = json!(r);
        report["what"] = json!(job.what);
        report["parts"] = json!(job.parts);
        report["material"] = json!(settings.material.name);
        // "seconds" is how long the sums took.
        report["after_s"] = json!(settings.seconds);
        Ok(Done {
            said: warmed(&r, &job, settings.seconds),
            report,
            kept: Kept::Heat(Arc::new(Warmed {
                field,
                held_back: why(&r.withheld, "max_c").map(String::from),
                parts: job.parts,
                what: job.what,
                material: settings.material.name,
                start_c: settings.start_c,
                shown,
            })),
        })
    }))
}

/// How far a cell is from the coolest to the hottest, for the colours. Never
/// quite nought, which stands for no material.
fn warmth_of(t: f32, r: &heat::Report) -> f32 {
    if t == 0.0 {
        return 0.0;
    }
    let share = (f64::from(t) - r.min_c) / (r.max_c - r.min_c).max(1e-9);
    share.clamp(1e-4, 1.0) as f32
}

/// The furthest any cell of a picture moves.
fn furthest(s: &stressdata::Shown) -> f32 {
    let far = |v: &[f32; 4]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    s.data.iter().map(far).fold(0.0, f32::max)
}

fn warmed(r: &heat::Report, job: &stressdata::Job, after: Option<f64>) -> String {
    let when = after.map_or("once nothing changes any more".into(), |s| {
        format!("after {} s", few(s))
    });
    let at = |p: [f32; 3]| format!("({:.1}, {:.1}, {:.1})", p[0], p[1], p[2]);
    let mut s = format!(
        "Heat in {}, in {}, {when}: hottest {}, coolest {}. Heat put in {}, heat given off {}.",
        job.what,
        job.settings.material.name,
        or_why(
            &r.withheld,
            "max_c",
            format!("{:.1} C at {}", r.max_c, at(r.max_at))
        ),
        or_why(
            &r.withheld,
            "min_c",
            format!("{:.1} C at {}", r.min_c, at(r.min_at))
        ),
        or_why(&r.withheld, "in_w", format!("{} W", few(r.in_w))),
        or_why(&r.withheld, "out_w", format!("{} W", few(r.out_w))),
    );
    told(&mut s, &r.withheld, &r.notes);
    s
}

fn shaken(m: &stress::Modes, spin: Option<&stress::Campbell>, job: &stressdata::Job) -> String {
    let list: Vec<String> = m.hz.iter().map(|h| few(*h)).collect();
    let mut s = format!(
        "{} in {} rings at {}.",
        job.what,
        job.settings.material.name,
        or_why(&m.withheld, "hz", format!("{} Hz", list.join(", ")))
    );
    for c in &job.careful {
        let _ = write!(s, "\nCAREFUL: {c}");
    }
    told(&mut s, &m.withheld, &m.notes);
    let Some(c) = spin else { return s };
    let top = c.rpm.last().copied().unwrap_or(0.0);
    if why(&c.withheld, "hz").is_some() {
        s.push_str("\nThe speeds to avoid are withheld.");
    } else if c.crossings.is_empty() {
        let _ = write!(s, "\nTurning does not set it ringing up to {top:.0} rpm.");
    } else {
        let _ = write!(s, "\nSpeeds to avoid, looked at up to {top:.0} rpm:");
        for x in &c.crossings {
            let _ = write!(
                s,
                " {:.0} rpm ({} nudges a turn meet {} Hz);",
                x.rpm,
                x.order,
                few(x.hz)
            );
        }
    }
    told(&mut s, &c.withheld, &c.notes);
    s
}

fn folded(b: &stress::Buckling, job: &stressdata::Job) -> String {
    let mut s = match why(&b.withheld, "factor") {
        Some(_) => "How much load would fold it sideways is withheld.".into(),
        None if b.factor >= 1000.0 => format!(
            "{} folds sideways only at over 1000 times this load.",
            job.what
        ),
        None => format!(
            "{} in {} folds sideways at {:.2} times this load{}.",
            job.what,
            job.settings.material.name,
            b.factor,
            if b.factor < 1.0 {
                ": it FOLDS under it"
            } else {
                ""
            }
        ),
    };
    for c in &job.careful {
        let _ = write!(s, "\nCAREFUL: {c}");
    }
    told(&mut s, &b.withheld, &b.notes);
    s
}

// ---- Airflow ----

/// What a wind tunnel run takes beside its settings.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Blow {
    /// Parts of the model that turn, by name. The rest stands still.
    pub spinners: Vec<Spinner>,
    /// "gpu" for a fast preview without the model of the air next to the
    /// surface; empty for whatever suits the run.
    pub device: String,
}

const NOTHING_STILL: &str =
    "every part turns, so nothing stands still whose drag or lift this could be";

/// Run the wind tunnel on a model, with the parts that turn turning.
pub fn blow(
    m: &Model,
    s: &cfd::Settings,
    how: &Blow,
    stop: &AtomicBool,
    progress: &cfd::Progress,
) -> Result<(cfd::Report, cfd::Field), String> {
    let options = cfd::Options {
        device: how.device.clone(),
        ..Default::default()
    };
    if how.spinners.is_empty() {
        return cfd::run_with(&m.mesh, s, &options, stop, progress);
    }
    let (still, turning) = apart(m, &how.spinners)?;
    let (mut r, f) = cfd::run_moving(still.as_ref(), &turning, s, &options, stop, progress)?;
    if still.is_none() {
        r.withheld.retain(|w| w.contains(" of "));
        for name in ["cd", "cl", "cs", "cm", "ld"] {
            r.withheld.push(format!("{name}: {NOTHING_STILL}"));
        }
    }
    // One reason quotes the very thrust it holds back.
    for w in &mut r.withheld {
        if let Some((head, _)) = w.split_once(" it may be ")
            && w.contains(", which is much beside ")
        {
            *w = format!("{head} the cells rob it of too much of its lift; use more cells");
        }
    }
    // The solver sums each turning part up in a note. A figure that is held
    // back must not come out there.
    let held = |name: &str| {
        let tail = format!(" of {name}: ");
        r.withheld.iter().any(|w| w.contains(&tail))
    };
    let hush: Vec<String> = (r.spinners.iter())
        .filter(|p| held(&p.name))
        .map(|p| format!("{}: ", p.name))
        .collect();
    r.notes
        .retain(|n| !(n.contains(" Thrust ") && hush.iter().any(|h| n.starts_with(h))));
    Ok((r, f))
}

/// What stands still, if anything does, and each part that turns.
type Apart = (Option<Mesh>, Vec<(Mesh, Spinner)>);

/// The parts that turn, each with its mesh, and all the others as one body.
fn apart(m: &Model, spinners: &[Spinner]) -> Result<Apart, String> {
    let mut turning = Vec::new();
    let mut taken = Vec::new();
    for s in spinners {
        let mut of = (0..m.parts.len()).filter(|i| m.parts[*i].name == s.name);
        let i = of.next().ok_or_else(|| {
            let names: Vec<_> = m.parts.iter().map(|p| p.name.as_str()).collect();
            format!(
                "There is no part called \"{}\" to turn. The parts are: {}.",
                s.name,
                names.join(", ")
            )
        })?;
        if of.next().is_some() || taken.contains(&i) {
            return Err(format!(
                "Several parts that turn are called \"{}\". Give each a name of its own.",
                s.name
            ));
        }
        taken.push(i);
        turning.push((m.parts[i].mesh.clone(), s.clone()));
    }
    let rest: Vec<Manifold> = (0..m.parts.len())
        .filter(|i| !taken.contains(i))
        .map(|i| (*m.solids[i]).clone())
        .collect();
    let still =
        (!rest.is_empty()).then(|| Mesh::from_solid(&Manifold::batch_boolean(&rest, OpType::Add)));
    Ok((still, turning))
}

/// What the air did to each part that turned, for an agent.
pub fn told_spun(r: &cfd::Report) -> String {
    let mut s = String::new();
    for p in &r.spinners {
        let one =
            |what: &str, told: String| match why(&r.withheld, &format!("{what} of {}", p.name)) {
                Some(why) => format!("withheld ({why})"),
                None => told,
            };
        let f = p.force_n.map(few);
        let _ = write!(
            s,
            "\nTURNING {} at {:.0} rpm, tips at Mach {:.2}: thrust along its axis {}, torque of the air {}, shaft power {}, whole force on it along x, y, z {}.",
            p.name,
            p.rpm,
            p.tip_mach,
            one("thrust_n", format!("{} N", few(p.thrust_n))),
            one("torque_nm", format!("{} N m", few(p.torque_nm))),
            one("power_w", format!("{} W", few(p.power_w))),
            // The thrust is part of it.
            one("thrust_n", format!("({}, {}, {}) N", f[0], f[1], f[2])),
        );
    }
    s
}

// ---- Motion ----

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct MotionAsk {
    /// Instead of the script's own motion_time().
    seconds: Option<f64>,
}

fn move_it(m: &Arc<Model>, ask: MotionAsk) -> Result<Job, String> {
    let mut setup = m.motion.clone().ok_or(
        "Nothing in this model is joined to move. Add joints to the script first, such as hinge() and motor_speed().",
    )?;
    if let Some(s) = ask.seconds {
        setup.seconds = s;
    }
    let names: Vec<&str> = m.parts.iter().map(|p| p.name.as_str()).collect();
    setup.check(&names)?;
    let m = m.clone();
    Ok(Box::new(move |stop, progress| {
        let (r, t) = motion::run(&m, &setup, stop, progress)?;
        let mut report = json!(r);
        report["track"] = json!(t.parts);
        report["motors"] = json!(setup.motors.iter().map(|m| &m.joint).collect::<Vec<_>>());
        Ok(Done {
            said: moved(&r, &t, &setup),
            report,
            kept: Kept::Motion(Arc::new((r, t))),
        })
    }))
}

/// The value furthest from nought, and when.
fn peak(l: &[f32], times: &[f32]) -> (f64, f32) {
    let top = l.iter().zip(times).fold((0.0f32, 0.0), |m, (v, t)| {
        if v.abs() > m.0.abs() { (*v, *t) } else { m }
    });
    (f64::from(top.0), top.1)
}

fn moved(r: &motion::Report, t: &motion::Track, setup: &motion::Setup) -> String {
    let w = &r.withheld;
    let end = t.times.last().copied().unwrap_or(0.0);
    let mut s = format!(
        "{end:.2} s of movement, {} moving part(s), {} collision(s).",
        r.parts.len(),
        r.hits.len()
    );
    for j in &r.joints {
        if j.kind == "fixed" {
            continue;
        }
        let turns = j.kind != "slider";
        let (place, speed) = if turns {
            ("deg", "rpm")
        } else {
            ("mm", "mm/s")
        };
        let (lo, hi) =
            (j.angle_or_mm.iter()).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        let most = |name: &str, l: &[f32], unit: &str| {
            let (v, at) = peak(l, &t.times);
            or_why(w, name, format!("{} {unit} at {at:.2} s", few(v)))
        };
        let _ = write!(
            s,
            "\n{} ({}, {} to {}): goes from {} to {} {place}, fastest {}, most force through it {}, most torque {}",
            j.name,
            j.kind,
            j.a,
            j.b,
            few(lo.into()),
            few(hi.into()),
            most("speed", &j.speed, speed),
            most("force_n", &j.force_n, "N"),
            most("torque_nm", &j.torque_nm, "N m"),
        );
        if setup.motors.iter().any(|m| m.joint == j.name) {
            let _ = write!(
                s,
                "; its motor gives at most {} and {}",
                most("motor", &j.motor, if turns { "N m" } else { "N" }),
                most("power_w", &j.power_w, "W")
            );
        }
    }
    // The same two parts may touch over and over: tell each pair once.
    let mut pairs: Vec<(&str, &str, f32, f32, usize)> = Vec::new();
    for h in &r.hits {
        match pairs.iter_mut().find(|p| (p.0, p.1) == (&h.a, &h.b)) {
            Some(p) => {
                p.3 = p.3.max(h.depth_mm);
                p.4 += 1;
            }
            None => pairs.push((&h.a, &h.b, h.time, h.depth_mm, 1)),
        }
    }
    for (a, b, time, depth, n) in pairs {
        let _ = write!(
            s,
            "\nCOLLISION: {a} runs into {b} first at {time:.2} s, {depth:.2} mm deep at most, {n} time(s)"
        );
    }
    told(&mut s, w, &r.notes);
    s
}

// ---- Engine ----

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct EngineAsk {
    /// The shaft, from the intake to the exhaust, and a point on it. Left
    /// out, whichever way the parts read best, through their middle.
    axis: Option<[f64; 3]>,
    centre_mm: Option<[f64; 3]>,
    /// Instead of what the parts look like.
    kind: Option<engine::Kind>,
    technology: Option<engine::Technology>,
    /// What is known of the real engine, by the names of `engine::INPUTS`.
    inputs: BTreeMap<String, f64>,
    altitude_m: f64,
    mach: f64,
    throttle: Option<f64>,
}

/// What must be said beside every answer: how it did against real engines.
pub const ENGINE_LIMITS: [&str; 3] = [
    "Fuel burn came out 21% too low for the one small engine it was held against, an AMT Olympus HP. Expect a real one to burn more than this says.",
    "Away from full throttle at the height and speed it is designed for, nothing here has ever been compared with a real engine. Read those as trends, not as figures.",
    "This is an estimate on paper. No engine should be built, run or stood beside on the strength of it.",
];

fn fire(m: &Arc<Model>, ask: EngineAsk) -> Result<Job, String> {
    let at = engine::Point {
        altitude_m: ask.altitude_m,
        mach: ask.mach,
        throttle: ask.throttle.unwrap_or(1.0),
    };
    if !(0.0..=1.0).contains(&at.throttle) {
        return Err("throttle goes from 0 to 1.".into());
    }
    let m = m.clone();
    Ok(Box::new(move |stop, progress| {
        let e = read_engine(&m, &ask)?;
        progress(0.3);
        let r = engine::run(&e, &at)?;
        progress(0.5);
        let points: Vec<engine::Point> = [0.2, 0.4, 0.6, 0.8, 1.0]
            .map(|throttle| engine::Point { throttle, ..at })
            .into();
        let mut line = Vec::new();
        for p in &points {
            if stop.load(Ordering::Relaxed) {
                return Err("Stopped.".into());
            }
            line.extend(engine::line(&e, std::slice::from_ref(p)));
        }
        let away = at != e.design;
        Ok(Done {
            said: fired(&e, &r, &at, away),
            report: json!({"at": at, "report": r, "line": {"points": points, "reports": line},
                "kind": e.kind, "technology": e.technology, "away": away, "limits": ENGINE_LIMITS,
                "takes": engine::INPUTS.iter().map(|i| json!({"name": i.0, "unit": i.1, "lo": i.2, "hi": i.3, "what": i.4})).collect::<Vec<_>>()}),
            kept: Kept::Nothing,
        })
    }))
}

/// The engine measured on the parts, with what is known put in.
fn read_engine(m: &Model, ask: &EngineAsk) -> Result<Engine, String> {
    let parts: Vec<(String, &Mesh)> = (m.parts.iter())
        .map(|p| (p.name.clone(), &p.mesh))
        .collect();
    // Everything round a shaft balances on it.
    let centre = ask.centre_mm.unwrap_or_else(|| inspect::facts(m).centre);
    let mut e = match ask.axis {
        Some(axis) => engine::read(&parts, axis, centre)?,
        None => {
            // Only cut across the shaft do blades show as rings of aerofoils.
            let mut best: Result<Engine, String> = Err(String::new());
            for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
                let e = engine::read(&parts, axis, centre);
                let better = match (&best, &e) {
                    (Err(b), Err(_)) => b.is_empty(),
                    (Err(_), Ok(_)) => true,
                    (Ok(b), Ok(e)) => e.rows.len() > b.rows.len(),
                    _ => false,
                };
                if better {
                    best = e;
                }
            }
            best.map_err(|why| {
                format!("No engine could be read off this model: {why}. Its parts are told apart by their names, such as impeller, compressor, combustor, turbine, stator, nozzle, fan, duct and casing.")
            })?
        }
    };
    if let Some(k) = ask.kind {
        e.kind = k;
    }
    if let Some(t) = ask.technology {
        e.technology = t;
    }
    for (name, v) in &ask.inputs {
        e.set(name, *v, engine::From::Given);
    }
    e.check()?;
    Ok(e)
}

fn fired(e: &Engine, r: &engine::Report, at: &engine::Point, away: bool) -> String {
    let w = &r.withheld;
    let one = |name: &str, v: Option<f64>, by: f64, unit: &str| {
        v.map(|v| or_why(w, name, format!("{} {unit}", few(v * by))))
            .unwrap_or("none".into())
    };
    let name = |v: Value| v.as_str().unwrap_or("").replace('_', " ");
    let mut s = format!(
        "Read as a {} of {} technology, at {:.0}% throttle, {:.0} m, Mach {:.2}.\nThrust {}, fuel {}, fuel for its thrust {}, electric power {}, shaft power {}, speed {}, air {} kg/s.\nThermal efficiency {}, room before the compressor stalls {}.",
        name(json!(e.kind)),
        name(json!(e.technology)),
        100.0 * at.throttle,
        at.altitude_m,
        at.mach,
        one("thrust_n", Some(r.thrust_n), 1.0, "N"),
        one("fuel_kg_s", r.fuel_kg_s, 1000.0, "g/s"),
        one("sfc_kg_n_h", r.sfc_kg_n_h, 1.0, "kg/N h"),
        one("electric_power_w", r.electric_power_w, 1.0, "W"),
        one("shaft_power_w", r.shaft_power_w, 1.0, "W"),
        one("rpm", r.rpm, 1.0, "rpm"),
        few(r.mass_flow_kg_s),
        one("thermal_efficiency", Some(r.thermal_efficiency), 100.0, "%"),
        one("surge_margin", r.surge_margin, 1.0, "%"),
    );
    for p in &r.stations {
        let _ = write!(
            s,
            "\n  {} {}: {} kPa, {:.0} K, {} m/s",
            p.id,
            p.name,
            or_why(w, "total_kpa", few(p.total_kpa)),
            p.total_k,
            few(p.speed_m_s)
        );
    }
    for x in &r.warnings {
        let _ = write!(s, "\nWARNING: {x}");
    }
    let from = |f: engine::From| {
        let l: Vec<String> = (r.inputs.iter().filter(|i| i.from == f))
            .map(|i| {
                format!("{} {} {}", i.name, few(i.value), i.unit)
                    .trim()
                    .to_string()
            })
            .collect();
        if l.is_empty() {
            "none".into()
        } else {
            l.join(", ")
        }
    };
    let _ = write!(
        s,
        "\nMeasured on the parts: {}.\nGiven: {}.\nASSUMED, as nobody said: {}.",
        from(engine::From::Measured),
        from(engine::From::Given),
        from(engine::From::Assumed)
    );
    told(&mut s, w, &r.notes);
    let _ = write!(
        s,
        "\nLIMITS, to be told with the figures: {}",
        ENGINE_LIMITS[0]
    );
    if away {
        let _ = write!(s, " {}", ENGINE_LIMITS[1]);
    }
    let _ = write!(s, " {}", ENGINE_LIMITS[2]);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::build_simple;

    /// The crank and piston of the language's own example.
    pub fn crank() -> Arc<Model> {
        let text = include_str!("language.md");
        let from = text.find("MOTION EXAMPLE").unwrap();
        let body = &text[from + text[from..].find('\n').unwrap()..];
        let body = &body[..body.find("\n\n").unwrap()];
        Arc::new(build_simple(body).unwrap())
    }
    fn go(lab: &Lab, kind: &str, m: &Arc<Model>, ask: Value) -> Result<String, String> {
        let stop = crate::api::renew(lab.switch(kind).unwrap());
        lab.run(kind, m, &ask, "PLA", &stop)
    }

    #[test]
    fn a_reason_covers_every_figure_it_names() {
        let w = [
            "force_n, torque_nm: shared".into(),
            "all: it flew apart".into(),
        ];
        assert_eq!(why(&w[..1], "torque_nm"), Some("shared"));
        assert_eq!(why(&w[..1], "power_w"), None);
        assert_eq!(why(&w, "power_w"), Some("it flew apart"));
    }

    #[test]
    fn a_crank_is_run_told_and_hands_its_loads_to_the_stress_check() {
        let (lab, m) = (Lab::default(), crank());
        let mut ask: stressdata::Ask =
            serde_json::from_value(json!({"part": "rod", "moment": 0.5})).unwrap();
        let job = |ask: &stressdata::Ask| {
            let mut j = stressdata::job(&m, ask, "PLA")?;
            lab.moving_loads(&m, ask, &mut j).map(|_| j)
        };
        assert!(job(&ask).err().unwrap().contains("Run the movement"));
        let said = go(&lab, "motion", &m, json!({"seconds": 0.6})).unwrap();
        assert!(said.contains("0.60 s of movement"), "{said}");
        // The bore goes twice the crank's radius.
        assert!(said.contains("bore (slider"), "{said}");
        assert!(said.contains("its motor gives at most"), "{said}");
        // A flat linkage shares its forces by a guess, so no force is told.
        assert!(said.contains("most force through it withheld"), "{said}");

        let r = lab.report("motion").unwrap();
        assert_eq!(r["track"], json!(["crank", "rod", "piston"]));
        let bore = r["joints"].as_array().unwrap().iter();
        let bore = bore.clone().find(|j| j["name"] == "bore").unwrap();
        let far = bore["angle_or_mm"].as_array().unwrap().iter();
        let far = far.map(|v| v.as_f64().unwrap()).fold(0.0, f64::min);
        assert!((far + 40.0).abs() < 0.05, "{far}");
        let n = r["joints"][0]["speed"].as_array().unwrap().len();
        assert_eq!(lab.bin("motion").unwrap().len(), 8 + 4 * n + 4 * 7 * 3 * n);

        let j = job(&ask).unwrap();
        assert!(j.settings.loads.len() >= 3 && j.withheld.is_empty());
        assert!(j.careful[0].contains("guess"), "{:?}", j.careful);
        // Its weight is in there already, and other parts or times are not.
        ask.loads = vec![stress::Load::Weight { g: 1.0 }];
        assert!(job(&ask).err().unwrap().contains("already"));
        ask.loads.clear();
        ask.moment = Some(3.0);
        assert!(job(&ask).err().unwrap().contains("from 0 to 0.60"));
        ask = serde_json::from_value(json!({"material": "PLA", "moment": 0.1})).unwrap();
        assert!(job(&ask).err().unwrap().contains("one part"));
    }

    #[test]
    fn a_ducted_fan_is_read_whichever_way_it_lies_and_says_its_limits() {
        // It lies along y, and nobody says so.
        let m = Arc::new(build_simple(
            r#"part("fan", (propeller([[10, 20, 35], [15, 20, 35], [60, 20, 35]], 7, 15, 30, "4412") & cylinder(60, 60).move(0, 0, -30)).rotate(90, 0, 0).move(30, 0, 20));"#,
        ).unwrap());
        let lab = Lab::default();
        let said = go(
            &lab,
            "engine",
            &m,
            json!({"inputs": {"rpm": 12000}, "throttle": 0.8}),
        )
        .unwrap();
        assert!(said.contains("electric fan"), "{said}");
        assert!(said.contains("Given: rpm 12000"), "{said}");
        assert!(said.contains("21% too low") && said.contains("ever been compared"));
        let r = lab.report("engine").unwrap();
        assert_eq!(r["away"], true);
        assert_eq!(r["limits"].as_array().unwrap().len(), 3);
        assert_eq!(r["report"]["rows"].as_array().unwrap().len(), 1);
        assert_eq!(r["line"]["reports"].as_array().unwrap().len(), 5);
        let e = go(&lab, "engine", &m, json!({"inputs": {"rmp": 1}})).unwrap_err();
        assert!(e.contains("rmp"), "{e}");
        let bracket = Arc::new(build_simple(r#"part("bracket", box(10, 10, 10))"#).unwrap());
        let e = go(&lab, "engine", &bracket, json!({})).unwrap_err();
        assert!(e.contains("told apart by their names"), "{e}");
    }

    #[test]
    fn heat_warms_a_bar_and_the_stress_check_takes_it() {
        let m = Arc::new(
            build_simple(
                r#"part("bar", box(100, 10, 10).move(50, 0, 5)); made_of("bar", "6061");"#,
            )
            .unwrap(),
        );
        let lab = Lab::default();
        let check = |heat: bool| {
            let ask = stressdata::Ask {
                heat,
                holds: vec![stress::Hold::Box {
                    lo: [-1.0, -6.0, -1.0],
                    hi: [0.1, 6.0, 11.0],
                }],
                ..Default::default()
            };
            let job = stressdata::job(&m, &ask, "PLA").unwrap();
            lab.warmth(&m, &ask, &job).map(|w| (job, w))
        };
        assert!(check(false).unwrap().1.is_none());
        assert!(check(true).err().unwrap().contains("Run the heat"));
        // 10 W in at one end, the other kept at 20 C: they differ by P L / (k A).
        let ask = json!({"detail": "quick",
            "surfaces": [{"Fixed": {"on": {"Box": {"lo": [-1, -9, -9], "hi": [0.01, 9, 19]}}, "celsius": 20}},
                {"Flux": {"on": {"Box": {"lo": [99.99, -9, -9], "hi": [101, 9, 19]}}, "w_m2": 100000}}]});
        let said = go(&lab, "heat", &m, ask).unwrap();
        let r = lab.report("heat").unwrap();
        let k = heat::material("6061").unwrap().conductivity[0][1];
        let rise = 10.0 * 0.1 / (k * 1e-4);
        let got = r["max_c"].as_f64().unwrap() - 20.0;
        assert!((got / rise - 1.0).abs() < 0.05, "{got} for {rise}");
        assert!(
            said.contains("hottest") && said.contains("once nothing"),
            "{said}"
        );
        assert!(lab.bin("heat").unwrap().len() > 28);
        // It swells by the mean rise.
        let (job, warm) = check(true).unwrap();
        let options = stress::Options {
            wind: None,
            heat: warm.as_ref().map(Warmth::on),
        };
        let stop = AtomicBool::new(false);
        let (s, _) = stress::run_with(&job.mesh, &job.settings, &options, &stop, &|_| {}).unwrap();
        let swell = 23.6e-6 * rise / 2.0 * 100.0;
        assert!(
            (s.max_move_mm / swell - 1.0).abs() < 0.1,
            "{} {swell}",
            s.max_move_mm
        );
        // Nothing for the heat to leave by is an error, not a number.
        assert!(go(&lab, "heat", &m, json!({"watts": 5})).is_err());
        assert!(go(&lab, "heat", &m, json!({"wats": 5})).is_err());
    }

    #[test]
    fn a_strut_rings_and_folds_as_the_textbook_says() {
        let m = Arc::new(
            build_simple(r#"part("strut", box(6, 10, 200)); made_of("strut", "6061");"#).unwrap(),
        );
        let lab = Lab::default();
        let mat = stress::material("6061").unwrap();
        let (e, rho) = (mat.stiffness_mpa * 1e6, mat.density_g_cm3 * 1000.0);
        let (w, t, l) = (0.010, 0.006, 0.2f64);
        let i = w * t * t * t / 12.0;
        let said = go(
            &lab,
            "shake",
            &m,
            json!({"detail": "quick", "holds": ["Floor"], "count": 2,
                "turning": {"axis": [0, 0, 1], "rpm": 5000}}),
        )
        .unwrap();
        let r = lab.report("shake").unwrap();
        let hz = r["modes"]["hz"][0].as_f64().unwrap();
        let book = 1.8751f64.powi(2) / (2.0 * std::f64::consts::PI)
            * (e * i / (rho * w * t * l.powi(4))).sqrt();
        assert!((hz / book - 1.0).abs() < 0.05, "{hz} for {book}");
        assert!(said.contains("Speeds to avoid"), "{said}");
        assert_eq!(r["most"].as_array().unwrap().len(), 2);
        assert!(lab.bin("shake.1").is_ok() && lab.bin("shake.2").is_err());

        // Past where it runs away with itself nothing is told as a number.
        let fast = json!({"detail": "quick", "holds": ["Floor"], "count": 1,
            "turning": {"axis": [0, 0, 1], "rpm": 9000}});
        let said = go(&lab, "shake", &m, fast).unwrap();
        assert!(said.contains("speeds to avoid are withheld"), "{said}");

        let ask = json!({"detail": "quick", "holds": ["Floor"],
            "loads": [{"Force": {"at": [0, 0, 200], "newtons": [0, 0, -500], "spread_mm": 9}}]});
        go(&lab, "buckle", &m, ask.clone()).unwrap();
        let r = lab.report("buckle").unwrap();
        let factor = r["buckling"]["factor"].as_f64().unwrap();
        let book = std::f64::consts::PI.powi(2) * e * i / (4.0 * l * l) / 500.0;
        assert!((factor / book - 1.0).abs() < 0.05, "{factor} for {book}");
        let mut windy = ask;
        windy["wind"] = json!(true);
        assert!(go(&lab, "buckle", &m, windy).unwrap_err().contains("wind"));
    }

    #[test]
    fn a_fan_turns_beside_what_stands_still() {
        let m = build_simple(
            r#"part("fan", box(40, 6, 3) + cylinder(4, 5)); part("post", box(6, 6, 20).move(0, 0, -30))"#,
        )
        .unwrap();
        let s = cfd::Settings {
            direction: "+z".into(),
            speed: 5.0,
            cells: 16,
            fluid: "air".into(),
            ground: false,
            passes: 0.2,
        };
        let fan = json!({"name": "fan", "axis": [0, 0, 1], "centre_mm": [0, 0, 0], "rpm": 6000});
        let go = |m: &Model, names: Value| {
            let how: Blow = serde_json::from_value(json!({"spinners": names})).unwrap();
            blow(m, &s, &how, &AtomicBool::new(false), &|_, _, _| {})
        };
        let (r, _) = go(&m, json!([fan])).unwrap();
        assert_eq!(r.spinners.len(), 1);
        assert!(why(&r.withheld, "cl").is_none_or(|w| w != NOTHING_STILL));
        // A fifth of a pass is not a whole run: its figures are held back,
        // and not told by a note either.
        assert!(why(&r.withheld, "torque_nm of fan").is_some());
        assert!(
            !r.notes.iter().any(|n| n.contains("Thrust ")),
            "{:?}",
            r.notes
        );
        assert!(!r.withheld.iter().any(|w| w.contains("beside")));
        let said = told_spun(&r);
        assert!(said.contains("torque of the air withheld"), "{said}");

        let alone = build_simple(r#"part("fan", box(40, 6, 3))"#).unwrap();
        let (r, _) = go(&alone, json!([fan])).unwrap();
        assert_eq!(why(&r.withheld, "cd"), Some(NOTHING_STILL));
        let e = go(
            &m,
            json!([{"name": "fun", "axis": [0, 0, 1], "centre_mm": [0, 0, 0], "rpm": 1}]),
        );
        assert!(e.err().unwrap().contains("fan, post"));
    }

    #[test]
    fn a_narrow_gap_is_told_before_the_run() {
        let s = cfd::Settings {
            direction: "+x".into(),
            speed: 30.0,
            cells: 20,
            fluid: "air".into(),
            ground: true,
            passes: 1.0,
        };
        let slow = |src: &str| cfd::gap_work(&build_simple(src).unwrap().mesh, &s).unwrap();
        assert_eq!(slow("sphere(10).move(0, 0, 60)"), 1.0);
        let slab = slow(
            "box(40, 30, 6).move(0, 0, 2) + box(40, 2, 2).move(0, -14, 0) + box(40, 2, 2).move(0, 14, 0)",
        );
        assert!((1.5..=8.0).contains(&slab), "{slab}");
    }

    #[test]
    fn a_model_without_joints_says_what_to_add() {
        let m = Arc::new(build_simple("box(1, 1, 1)").unwrap());
        let e = go(&Lab::default(), "motion", &m, json!({})).unwrap_err();
        assert!(e.contains("hinge()"), "{e}");
        let e = go(&Lab::default(), "motion", &m, json!({"second": 1})).unwrap_err();
        assert!(e.contains("second"), "{e}");
    }
}
