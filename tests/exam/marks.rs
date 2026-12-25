//! Measures an answer. Everything here is worked out from the finished solid:
//! by pushing pins and boxes through it, by laying it over the right answer,
//! or by a test of its strength or movement. Nothing reads what the agent
//! said, and nothing reads how its script was written.
use manifold_rust::linalg::Vec3;
use manifold_rust::manifold::Manifold;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tessel::goals::{Checks, Goal, Standing};
use tessel::script::{self, Model};

pub type P3 = [f64; 3];

#[derive(Debug, Clone, serde::Serialize)]
pub struct Mark {
    pub name: String,
    pub ok: bool,
    pub got: String,
    pub want: String,
}

/// One answer, and the marks it has earned so far.
pub struct Sheet {
    pub m: Arc<Model>,
    pub src: String,
    pub marks: Vec<Mark>,
}

/// A solid to measure with, written in the language the parts are written in.
pub fn tool(src: &str) -> Arc<Manifold> {
    let m = script::build_simple(src).unwrap_or_else(|e| panic!("a measuring tool: {e}\n{src}"));
    m.solid.clone()
}
/// A round pin from `p`, `long` along `way`.
pub fn pin(p: P3, way: P3, d: f64, long: f64) -> Arc<Manifold> {
    tool(&format!(
        "cylinder({:?}, {long:?}).at({p:?}, {way:?})",
        d / 2.0
    ))
}
pub fn block(lo: P3, hi: P3) -> Arc<Manifold> {
    let [x, y, z] = [0, 1, 2].map(|k| hi[k] - lo[k]);
    let [a, b] = [0, 1].map(|k| (hi[k] + lo[k]) / 2.0);
    tool(&format!(
        "box({x:?}, {y:?}, {z:?}).move({a:?}, {b:?}, {:?})",
        lo[2]
    ))
}
pub fn shared(a: &Manifold, b: &Manifold) -> f64 {
    a.intersection(b).volume()
}
pub fn moved(a: &Manifold, by: P3) -> Manifold {
    a.translate(Vec3::new(by[0], by[1], by[2]))
}

impl Sheet {
    pub fn new(src: &str) -> Result<Sheet, String> {
        Ok(Sheet {
            m: Arc::new(script::build_simple(src)?),
            src: src.into(),
            marks: Vec::new(),
        })
    }
    pub fn yes(&mut self, name: &str, ok: bool, got: impl Into<String>, want: &str) {
        self.marks.push(Mark {
            name: name.into(),
            ok,
            got: got.into(),
            want: want.into(),
        });
    }
    pub fn near(&mut self, name: &str, got: f64, want: f64, give: f64) {
        let ok = (got - want).abs() <= give;
        self.yes(name, ok, format!("{got:.3}"), &format!("{want} ± {give}"));
    }
    /// The three sizes, and where the part lies.
    pub fn sits(&mut self, lo: P3, hi: P3, give: f64) {
        let (a, b) = self.m.mesh.bounds();
        let off = (0..3)
            .map(|k| {
                (f64::from(a[k]) - lo[k])
                    .abs()
                    .max((f64::from(b[k]) - hi[k]).abs())
            })
            .fold(0.0, f64::max);
        let got = format!("{a:.2?} to {b:.2?}");
        let want = format!("{lo:?} to {hi:?} ± {give}");
        self.yes("size and place", off <= give, got, &want);
    }
    /// Nothing of the model is inside this space.
    pub fn free(&mut self, name: &str, space: &Manifold) {
        let v = shared(&self.m.solid, space);
        self.yes(name, v < 0.5, format!("{v:.2} mm³ in the way"), "nothing");
    }
    /// The width of the round hole through `p`, from how much is missing there.
    pub fn bore(&mut self, name: &str, p: P3, way: P3, d: f64, give: f64) {
        let (reach, thin) = (d * 1.2, 0.5);
        let start = [0, 1, 2].map(|k| p[k] - way[k] * thin / 2.0);
        let plug = pin(start, way, reach, thin);
        let left = shared(&self.m.solid, &plug);
        // Both are cut into flats alike, so compare areas, not radii.
        let gone = (1.0 - left / plug.volume()).max(0.0);
        self.near(name, reach * gone.sqrt(), d, give);
        // The same area could be missing beside it.
        let v = shared(&self.m.solid, &pin(start, way, d - 2.0 * give, thin));
        self.yes(
            &format!("{name}, round and in place"),
            v < 0.05,
            format!("{v:.2} mm³ in the way"),
            "a pin fits",
        );
    }
    pub fn volume(&mut self, want: f64, share: f64) {
        self.near("volume", self.m.solid.volume(), want, want * share);
    }
    pub fn volume_of(&mut self, part: &str, m: &Manifold, want: f64, share: f64) {
        self.near(
            &format!("volume of the {part}"),
            m.volume(),
            want,
            want * share,
        );
    }
    /// Laid over the right answer, what one has and the other has not.
    pub fn same_as(&mut self, right: &str, mm3: f64) {
        let (a, b) = (self.m.solid.clone(), tool(right));
        let off = a.volume() + b.volume() - 2.0 * shared(&a, &b);
        let got = format!("{off:.1} mm³ differ");
        self.yes(
            "the same as the right answer",
            off <= mm3,
            got,
            &format!("under {mm3}"),
        );
    }
    /// The first part with this word in its name.
    pub fn part(&mut self, word: &str) -> Option<Arc<Manifold>> {
        let at = (self.m.parts.iter()).position(|p| p.name.to_lowercase().contains(word));
        if at.is_none() {
            let names: Vec<_> = self.m.parts.iter().map(|p| p.name.as_str()).collect();
            let got = names.join(", ");
            self.yes(
                &format!("a part called {word}"),
                false,
                got,
                "asked for by name",
            );
        }
        at.map(|i| self.m.solids[i].clone())
    }
    /// The same script at another setting of a slider.
    pub fn at(&mut self, slider: &str, value: f64) -> Option<Sheet> {
        let set = HashMap::from([(slider.to_string(), value)]);
        match script::build(&self.src, &set, Arc::new(AtomicBool::new(false))) {
            Ok(m) => Some(Sheet {
                m: Arc::new(m),
                src: self.src.clone(),
                marks: Vec::new(),
            }),
            Err(e) => {
                self.yes(&format!("builds with {slider} at {value}"), false, e, "yes");
                None
            }
        }
    }
    /// The exam's own goals, whatever goals the answer came with.
    pub fn goals(&mut self, list: &[(&str, Value)]) {
        let mut m = (*self.m).clone();
        m.goals = (list.iter())
            .map(|(text, ask)| Goal::read("", text, ask.clone()).expect("a goal of the exam"))
            .collect();
        let (m, c) = (Arc::new(m), Checks::default());
        let stop = Arc::new(AtomicBool::new(false));
        *c.stop.lock().unwrap() = stop.clone();
        let ran = c.run(&m, "PLA", None, &stop);
        for (v, (text, _)) in c.list(&m, "PLA").iter().zip(list) {
            let got = match &ran {
                Err(e) => e.clone(),
                Ok(()) if v.figure.is_empty() => v.why.clone(),
                Ok(()) => v.figure.clone(),
            };
            // Unknown is not a pass.
            self.yes(text, v.state == Standing::Pass, got, "pass");
        }
    }
}
