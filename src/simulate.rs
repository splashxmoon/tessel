//! The tests beside airflow and stress, as the app and the agents run them.
//! Each is a kind: what may be asked of it, which solver answers, how the
//! answer is told in words, and what is kept for the 3D view and for other
//! tests to build on. The sums themselves are in the solvers.
use crate::script::Model;
use crate::{motion, stress, stressdata};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::fmt::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub const KINDS: [&str; 1] = ["motion"];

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
        }
        Ok(out)
    }

    /// Settle what was asked, before anything runs.
    fn job(&self, kind: &str, m: &Arc<Model>, ask: &Value, _printing: &str) -> Result<Job, String> {
        match kind {
            "motion" => move_it(m, read(ask)?),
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
        a if a == 0.0 => "0".into(),
        a if a < 0.001 => format!("{v:.1e}"),
        a if a < 1.0 => format!("{v:.4}"),
        a if a < 10.0 => format!("{v:.2}"),
        a if a < 100.0 => format!("{v:.1}"),
        _ => format!("{v:.0}"),
    }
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
    fn a_model_without_joints_says_what_to_add() {
        let m = Arc::new(build_simple("box(1, 1, 1)").unwrap());
        let e = go(&Lab::default(), "motion", &m, json!({})).unwrap_err();
        assert!(e.contains("hinge()"), "{e}");
        let e = go(&Lab::default(), "motion", &m, json!({"second": 1})).unwrap_err();
        assert!(e.contains("second"), "{e}");
    }
}
