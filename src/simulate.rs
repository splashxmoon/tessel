//! The tests beside airflow and stress, as the app and the agents run them.
//! Each is a kind: what may be asked of it, which solver answers, how the
//! answer is told in words, and what is kept for the 3D view and for other
//! tests to build on. The sums themselves are in the solvers.
use crate::cfd::{self, Spinner};
use crate::engine::{self, Engine};
use crate::mesh::Mesh;
use crate::script::Model;
use crate::{inspect, motion, stress, stressdata};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::OpType;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub const KINDS: [&str; 2] = ["motion", "engine"];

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
    /// each part at each moment.
    pub fn bin(&self, kind: &str) -> Result<Vec<u8>, String> {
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
            Kept::Nothing => return Err("There is nothing to draw of that test.".into()),
        }
        Ok(out)
    }

    /// Settle what was asked, before anything runs.
    fn job(&self, kind: &str, m: &Arc<Model>, ask: &Value, _printing: &str) -> Result<Job, String> {
        match kind {
            "motion" => move_it(m, read(ask)?),
            "engine" => fire(m, read(ask)?),
            _ => Err(format!("There is no test called \"{kind}\".")),
        }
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
