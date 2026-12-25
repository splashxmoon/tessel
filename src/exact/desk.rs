//! The exact shapes of the model on show, as the window asks for them: made in
//! the background when something first needs them, stopped when the model
//! changes, and asked what a picked face, edge or corner truly is.
use super::V;
use crate::script::Model;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;

/// Why there is none, in a build without the engine.
pub const NONE: &str = "this copy of Tessel has no exact shapes";

/// A face, edge or corner picked on the mesh.
#[derive(Deserialize)]
pub struct Spot {
    pub part: usize,
    /// face, edge or corner.
    pub kind: String,
    /// Some places on it, the one that was clicked first.
    pub on: Vec<V>,
    /// Its area or length on the mesh.
    #[serde(default)]
    pub size: f64,
}

/// What a picked thing truly is. Lengths in mm.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Truth {
    /// flat, cylinder, cone, sphere, torus, line, circle, corner, free (a
    /// smooth surface or curve with no radius).
    pub kind: String,
    /// The mesh runs several into one, and this is the one that was clicked.
    pub among: bool,
    pub at: V,
    pub axis: V,
    pub r: Option<f64>,
    pub other: Option<f64>,
    /// Area or length. None where the mesh has it cut up another way.
    pub size: Option<f64>,
}

#[cfg(not(feature = "exact"))]
#[derive(Default)]
pub struct Desk;

#[cfg(not(feature = "exact"))]
impl Desk {
    pub fn call(&self, m: &Arc<Model>, _: &Value) -> Result<Value, String> {
        let parts = m.parts.iter().map(|p| json!({"name": p.name, "why": NONE}));
        Ok(json!({"on": false, "ready": true, "done": 0, "of": 0,
            "parts": parts.collect::<Vec<_>>()}))
    }
    pub fn stop(&self) {}
    pub fn step(&self, m: &Arc<Model>, name: &str) -> Result<Vec<u8>, String> {
        Ok(crate::step::model(m, name).0)
    }
}

#[cfg(feature = "exact")]
pub use with::Desk;

#[cfg(feature = "exact")]
mod with {
    use super::*;
    use crate::exact::near::Skin;
    use crate::exact::run::{Built, Made, parts};
    use crate::import::CANCELLED;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
    use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};

    type All = Result<Arc<Vec<Built>>, String>;

    struct Job {
        model: Arc<Model>,
        stop: AtomicBool,
        done: AtomicUsize,
        out: Mutex<Option<All>>,
        ready: Condvar,
        /// What a STEP file could not be given after all, by part.
        whys: Mutex<Vec<Option<String>>>,
        /// The triangles of each part, sorted when first asked about.
        skins: Vec<OnceLock<Skin>>,
    }

    #[derive(Default)]
    pub struct Desk(Mutex<Option<Arc<Job>>>);

    fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }

    impl Desk {
        /// The build for this model, started if it isn't yet. One for another
        /// model stops.
        fn job(&self, m: &Arc<Model>) -> Arc<Job> {
            let mut now = lock(&self.0);
            if let Some(j) = &*now {
                if Arc::ptr_eq(&j.model, m) && !j.stop.load(Relaxed) {
                    return j.clone();
                }
                j.stop.store(true, Relaxed);
            }
            let j = Arc::new(Job {
                model: m.clone(),
                stop: AtomicBool::new(false),
                done: AtomicUsize::new(0),
                out: Mutex::new(None),
                ready: Condvar::new(),
                whys: Mutex::default(),
                skins: m.parts.iter().map(|_| OnceLock::new()).collect(),
            });
            *now = Some(j.clone());
            let at = j.clone();
            std::thread::spawn(move || {
                let made = crate::api::guard(|| {
                    parts(&at.model, &at.stop, &|n| at.done.store(n, Relaxed))
                });
                *lock(&at.out) = Some(made.map(Arc::new));
                at.ready.notify_all();
            });
            j
        }

        /// Stops a build that is going, and lets go of what was made.
        pub fn stop(&self) {
            if let Some(j) = lock(&self.0).take() {
                j.stop.store(true, Relaxed);
            }
        }

        /// `do` is state (which starts the build), peek, stop, or spots.
        pub fn call(&self, m: &Arc<Model>, a: &Value) -> Result<Value, String> {
            match a["do"].as_str().unwrap_or("state") {
                "stop" => {
                    self.stop();
                    Ok(Value::Null)
                }
                "state" => Ok(self.job(m).state()),
                // The same without starting anything.
                "peek" => {
                    let now = lock(&self.0).clone();
                    let now = now.filter(|j| Arc::ptr_eq(&j.model, m));
                    Ok(now.map_or(Value::Null, |j| j.state()))
                }
                "spots" => {
                    let spots: Vec<Spot> = serde_json::from_value(a["spots"].clone())
                        .map_err(|e| format!("spots: {e}"))?;
                    let j = self.job(m);
                    let all = j.wait()?;
                    let one = |s: &Spot| match j.truth(&all, s) {
                        Ok(t) => json!(t),
                        Err(e) => json!({ "why": e }),
                    };
                    Ok(spots.iter().map(one).collect())
                }
                k => Err(format!("exact can't do \"{k}\"")),
            }
        }

        /// The model as a STEP file, once its exact shapes are made.
        pub fn step(&self, m: &Arc<Model>, name: &str) -> Result<Vec<u8>, String> {
            let j = self.job(m);
            let all = j.wait();
            let all = all.map_err(|e| match e.as_str() {
                CANCELLED => "Stopped, and no file was saved.".to_string(),
                _ => e,
            })?;
            let (data, whys) = crate::step::with(m, name, &all);
            *lock(&j.whys) = whys;
            Ok(data)
        }
    }

    impl Job {
        fn wait(&self) -> All {
            let mut out = lock(&self.out);
            loop {
                if let Some(o) = &*out {
                    return o.clone();
                }
                out = self.ready.wait(out).unwrap_or_else(|e| e.into_inner());
            }
        }

        fn state(&self) -> Value {
            let out = lock(&self.out).clone();
            let m = &self.model;
            let whys = lock(&self.whys).clone();
            let part = |i: usize| {
                let p = &m.parts[i];
                if let Some(Some(e)) = whys.get(i) {
                    return json!({"name": p.name, "why": e});
                }
                match &out {
                    Some(Ok(all)) => match &all[i] {
                        Ok(b) => json!({"name": p.name, "exact": true,
                            "blends": b.blends, "pieces": m.bodies[i].pieces()}),
                        Err(e) => json!({"name": p.name, "why": e}),
                    },
                    Some(Err(e)) => json!({"name": p.name, "why": e}),
                    None => json!({"name": p.name, "why": m.bodies[i].why()}),
                }
            };
            json!({"on": true, "ready": out.is_some(),
                "done": self.done.load(Relaxed), "of": m.parts.len(),
                "parts": (0..m.parts.len()).map(part).collect::<Vec<_>>()})
        }

        fn truth(&self, all: &[Built], s: &Spot) -> Result<Truth, String> {
            let made = all.get(s.part).ok_or("there is no such part")?;
            let made = made.as_ref().map_err(String::clone)?;
            let skin = || self.skins[s.part].get_or_init(|| Skin::new(&made.verts, &made.tris));
            truth(made, &skin, s)
        }
    }

    fn sub(a: V, b: V) -> V {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }
    fn dot(a: V, b: V) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }
    fn len(a: V) -> f64 {
        dot(a, a).sqrt()
    }

    /// How far a picked place on the mesh may lie from the true surface.
    fn reach(m: &Made) -> f64 {
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for v in &m.verts {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        0.1 + 1e-3 * len(sub(hi, lo))
    }

    /// The same endless surface or curve, so that its pieces are one thing.
    fn same(a: &Truth, b: &Truth) -> bool {
        let size = |x: Option<f64>, y: Option<f64>| match (x, y) {
            (Some(x), Some(y)) => (x - y).abs() < 1e-6 * x.abs().max(1.0),
            (x, y) => x == y,
        };
        let along = 1.0 - dot(a.axis, b.axis).abs() < 1e-10;
        let d = sub(a.at, b.at);
        let up = dot(d, a.axis);
        let beside = len(sub(d, a.axis.map(|x| x * up)));
        a.kind == b.kind
            && size(a.r, b.r)
            && size(a.other, b.other)
            && match a.kind.as_str() {
                "flat" => along && up.abs() < 1e-6,
                "cylinder" | "line" => along && beside < 1e-6,
                "sphere" => len(d) < 1e-6,
                "cone" | "torus" | "circle" => along && len(d) < 1e-6,
                _ => false,
            }
    }

    fn truth<'a>(made: &Made, skin: &dyn Fn() -> &'a Skin, s: &Spot) -> Result<Truth, String> {
        const ODD: &str = "the exact shape has nothing there";
        let reach = reach(made);
        if s.kind == "corner" {
            let p = *s.on.first().ok_or(ODD)?;
            let ends = made.edges.iter().filter(|e| !e.whole);
            let ends = ends.flat_map(|e| [e.pts.first(), e.pts.last()]).flatten();
            let at = ends.min_by(|a, b| len(sub(**a, p)).total_cmp(&len(sub(**b, p))));
            let at = at.filter(|a| len(sub(**a, p)) <= reach);
            return Ok(Truth {
                kind: "corner".into(),
                at: *at.ok_or("the exact shape has no corner there, only a smooth curve")?,
                ..Default::default()
            });
        }
        let mut hit: Vec<usize> = Vec::new();
        let mut missed = 0;
        for p in &s.on {
            let i = if s.kind == "face" {
                skin().nearest(*p, reach).map(|(t, _)| made.of[t] as usize)
            } else {
                let far = |i: usize| {
                    let l = made.edges[i].pts.windows(2);
                    l.map(|w| crate::exact::near::to_side(*p, w[0], w[1]))
                        .fold(f64::MAX, f64::min)
                };
                let near = (0..made.edges.len()).map(|i| (i, far(i)));
                let near = near.min_by(|a, b| a.1.total_cmp(&b.1));
                near.filter(|n| n.1 <= reach).map(|n| n.0)
            };
            match i {
                Some(i) if !hit.contains(&i) => hit.push(i),
                Some(_) => {}
                None => missed += 1,
            }
        }
        if missed * 5 > s.on.len() {
            return Err(ODD.into());
        }
        let all: Vec<Truth> = hit
            .iter()
            .map(|i| {
                if s.kind == "face" {
                    let f = &made.faces[*i];
                    Truth {
                        kind: f.kind.clone(),
                        at: f.at,
                        axis: f.axis,
                        r: f.r,
                        other: f.other,
                        size: Some(f.area),
                        among: false,
                    }
                } else {
                    let e = &made.edges[*i];
                    Truth {
                        kind: e.kind.clone(),
                        at: e.at,
                        axis: e.axis,
                        r: e.r,
                        other: None,
                        size: Some(e.length),
                        among: false,
                    }
                }
            })
            .collect();
        let first = all.first().ok_or(ODD)?;
        let mut out = first.clone();
        out.among = !all.iter().skip(1).all(|t| same(first, t));
        let sum: f64 = all.iter().filter_map(|t| t.size).sum();
        // The mesh can have a face in one piece that is two here, or the other
        // way round. Then neither size is that of what was picked.
        out.size = (s.size > 0.0 && (sum / s.size - 1.0).abs() < 0.03).then_some(sum);
        Ok(out)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn on(m: &str) -> (Desk, Arc<Model>) {
            (
                Desk::default(),
                Arc::new(crate::script::build_simple(m).unwrap()),
            )
        }
        fn ask(d: &Desk, m: &Arc<Model>, spots: Value) -> Value {
            d.call(m, &json!({"do": "spots", "spots": spots})).unwrap()
        }

        #[test]
        fn picked_things_have_their_true_sizes() {
            let (d, m) = on("box(40, 30, 10) - cylinder(6, 40).move(5, 0, -5)");
            let r = 6.0;
            let side = 2.0 * std::f64::consts::PI * r * 10.0;
            // A little off the true hole, as a mesh is.
            let ring: Vec<V> = (0..9)
                .map(|i| f64::from(i) * 0.7)
                .map(|a| [5.0 + 5.99 * a.cos(), 5.99 * a.sin(), 4.0])
                .collect();
            let rim: Vec<V> = ring.iter().map(|p| [p[0], p[1], 10.0]).collect();
            let l = ask(
                &d,
                &m,
                json!([
                    {"part": 0, "kind": "face", "on": ring, "size": side * 0.998},
                    {"part": 0, "kind": "edge", "on": rim, "size": 37.6},
                    {"part": 0, "kind": "corner", "on": [[19.99, 15.0, 10.0]]},
                    {"part": 0, "kind": "face", "on": [[-10.0, 3.0, 10.0]], "size": 5.0},
                    {"part": 0, "kind": "corner", "on": [[11.0, 0.0, 10.0]]},
                    {"part": 0, "kind": "face", "on": [[-10.0, 3.0, 5.0]], "size": 5.0},
                ]),
            );
            assert_eq!(l[0]["kind"], "cylinder");
            assert!((l[0]["r"].as_f64().unwrap() - r).abs() < 1e-9);
            assert!((l[0]["size"].as_f64().unwrap() - side).abs() < 1e-6);
            let at = |k: usize| l[0]["at"][k].as_f64().unwrap();
            assert!((at(0) - 5.0).abs() < 1e-9 && at(1).abs() < 1e-9);
            assert_eq!(l[1]["kind"], "circle");
            assert!((l[1]["size"].as_f64().unwrap() - 12.0 * std::f64::consts::PI).abs() < 1e-6);
            assert_eq!(l[2]["at"], json!([20.0, 15.0, 10.0]));
            assert_eq!(l[3]["kind"], "flat");
            assert!(l[3]["size"].is_null(), "not the size of what was picked");
            assert!(l[4]["why"].as_str().unwrap().contains("no corner"));
            assert!(l[5]["why"].is_string(), "inside, on no face");
        }

        #[test]
        fn a_lost_step_is_told_and_another_model_stops_the_build() {
            let (d, m) = on(
                "part(\"a\", box(5,5,5)); part(\"b\", hull([sphere(2), sphere(3).move(9,0,0)]));",
            );
            d.job(&m).wait().unwrap();
            let s = d.call(&m, &json!({"do": "state"})).unwrap();
            assert_eq!((&s["on"], &s["ready"]), (&json!(true), &json!(true)));
            assert_eq!(s["parts"][0]["exact"], true);
            assert_eq!(s["parts"][1]["why"], "hull()");
            let old = d.job(&m);
            let next = Arc::new(crate::script::build_simple("box(1, 2, 3)").unwrap());
            d.job(&next);
            assert!(old.stop.load(Relaxed));
            d.stop();
            assert!(lock(&d.0).is_none());
        }
    }
}
