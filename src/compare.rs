//! Two to four versions of a design side by side: how each looks, what it
//! weighs and costs, how its goals stand, and what was changed in the script
//! to get from the first to each of the others.
//!
//! The pictures are all to one scale. What can be measured on the spot is
//! there at once; goals that need a test are only judged when asked for, and
//! until then they say so.
use crate::goals::{Standing, Verdict};
use crate::mesh::norm;
use crate::script::{self, Model};
use crate::{goals, print, raster};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub const MOST: usize = 4;

#[derive(Clone, Debug, Deserialize)]
pub struct Given {
    pub name: String,
    pub script: String,
}

/// One version and all that is known of it.
#[derive(Clone, Default, Serialize)]
pub struct Column {
    pub name: String,
    /// Why there is nothing else, when it does not build.
    pub error: Option<String>,
    /// A PNG as a data address, to the same scale as the others.
    pub picture: String,
    pub parts: usize,
    pub size: [f64; 3],
    pub volume_cm3: f64,
    /// Solid, in the materials the parts say they are made of.
    pub grams: f64,
    /// Of the material alone: typical, lowest, highest. None without a price.
    pub cost: Option<(f64, f64, f64)>,
    pub materials: Vec<String>,
    pub sizes: Vec<(String, f64)>,
    pub goals: Vec<Verdict>,
    /// Every goal was tested in full, as the script asks.
    pub tested: bool,
    /// Lines taken from the first version and put in instead.
    pub gone: Vec<String>,
    pub new: Vec<String>,
    /// More was changed than is worth listing.
    pub more: usize,
    /// Goals that were eased, changed or taken out since the first version.
    pub eased: Vec<String>,
}

/// The lines only one of two scripts has, in order (the longest common
/// subsequence, Hunt and McIlroy 1976, worked out in full).
pub fn differ(a: &str, b: &str) -> (Vec<String>, Vec<String>) {
    let tidy = |s: &str| -> Vec<String> {
        let all = s.lines().map(|l| l.trim().to_string());
        all.filter(|l| !l.is_empty()).collect()
    };
    let (a, b) = (tidy(a), tidy(b));
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[head..], &b[head..]);
    let tail = (a.iter().rev().zip(b.iter().rev()))
        .take_while(|(x, y)| x == y)
        .count();
    let (a, b) = (&a[..a.len() - tail], &b[..b.len() - tail]);
    // Two long scripts with nothing in common would take too much room.
    if a.len() * b.len() > 4_000_000 {
        return (a.to_vec(), b.to_vec());
    }
    let w = b.len() + 1;
    let mut long = vec![0u32; (a.len() + 1) * w];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            long[i * w + j] = if a[i] == b[j] {
                long[(i + 1) * w + j + 1] + 1
            } else {
                long[(i + 1) * w + j].max(long[i * w + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let (mut gone, mut new) = (Vec::new(), Vec::new());
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            (i, j) = (i + 1, j + 1);
        } else if j == b.len() || (i < a.len() && long[(i + 1) * w + j] >= long[i * w + j + 1]) {
            gone.push(a[i].clone());
            i += 1;
        } else {
            new.push(b[j].clone());
            j += 1;
        }
    }
    (gone, new)
}

/// What can be said of a model without testing it.
fn measure(name: &str, m: &Arc<Model>, printing: &str) -> Column {
    let whole = m.printed();
    let (lo, hi) = whole.mesh.bounds();
    let mut grams = 0.0;
    let mut materials: Vec<String> = Vec::new();
    for p in &whole.parts {
        let known = crate::engineering::material(&p.material);
        let (stuff, density) = known.map_or_else(
            || {
                let k = print::material(printing);
                (k.name, k.density)
            },
            |k| (k.name, k.density),
        );
        grams += p.mesh.volume().abs() / 1000.0 * density;
        if !materials.iter().any(|n| n == stuff) {
            materials.push(stuff.into());
        }
    }
    Column {
        name: name.into(),
        parts: whole.parts.len(),
        size: [0, 1, 2].map(|k| f64::from(hi[k] - lo[k])),
        volume_cm3: whole.solid.volume() / 1000.0,
        grams,
        cost: goals::price(&whole.parts.iter().collect::<Vec<_>>(), printing).ok(),
        materials,
        sizes: (m.params.iter().map(|p| (p.name.clone(), p.value))).collect(),
        goals: goals::Checks::default().list(m, printing),
        ..Column::default()
    }
}

fn pictures(all: &mut [Column], models: &[Option<Arc<Model>>]) {
    let shot = |m: &Arc<Model>| raster::Shot {
        parts: m.parts.clone(),
        right: norm([0.78, 0.62, 0.0]),
        up: norm([-0.32, 0.40, 0.86]),
        at: None,
        size: None,
        cut: None,
    };
    let mut shots: Vec<Option<raster::Shot>> =
        models.iter().map(|m| m.as_ref().map(shot)).collect();
    let span = (shots.iter().flatten())
        .map(raster::Shot::span)
        .fold(0.0, f32::max);
    for (c, s) in all.iter_mut().zip(&mut shots) {
        if let Some(s) = s {
            s.size = Some(span);
            let png = raster::shots(std::slice::from_ref(s), 420).png();
            c.picture = format!("data:image/png;base64,{}", crate::report::base64(&png));
        }
    }
}

#[derive(Default)]
struct State {
    running: bool,
    doing: String,
    progress: f32,
    error: Option<String>,
    rev: u64,
    all: Vec<Column>,
}
#[derive(Default)]
pub struct Table {
    state: Mutex<State>,
    stop: Mutex<Arc<AtomicBool>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Hears what it is at, how far that is, and the columns when they change.
pub type Seen<'a> = dyn Fn(&str, f32, Option<&[Column]>) + Sync + 'a;

/// Sets them side by side. `test` runs every test the goals ask for as well.
pub fn run(
    given: &[Given],
    printing: &str,
    test: bool,
    stop: &Arc<AtomicBool>,
    seen: &Seen<'_>,
) -> Result<Vec<Column>, String> {
    if !(2..=MOST).contains(&given.len()) {
        return Err(format!("Choose two to {MOST} versions to compare."));
    }
    let halted = || stop.load(Ordering::Relaxed);
    let mut models: Vec<Option<Arc<Model>>> = Vec::new();
    let mut all = Vec::new();
    for (i, g) in given.iter().enumerate() {
        seen(
            &format!("Building {}", g.name),
            i as f32 / given.len() as f32,
            None,
        );
        let built = script::build(&g.script, &HashMap::new(), stop.clone());
        if halted() {
            return Err("Stopped.".into());
        }
        let mut c = match &built {
            Ok(_) => Column::default(),
            Err(e) => Column {
                name: g.name.clone(),
                error: Some(e.clone()),
                ..Column::default()
            },
        };
        let m = built.ok().map(Arc::new);
        if let Some(m) = &m {
            c = measure(&g.name, m, printing);
        }
        if i > 0 {
            let (gone, new) = differ(&given[0].script, &g.script);
            const ROOM: usize = 40;
            c.more = gone.len().saturating_sub(ROOM) + new.len().saturating_sub(ROOM);
            c.gone = gone.into_iter().take(ROOM).collect();
            c.new = new.into_iter().take(ROOM).collect();
            if let (Some(Some(a)), Some(b)) = (models.first(), &m) {
                c.eased = goals::changed(&a.goals, &b.goals);
            }
        }
        models.push(m);
        all.push(c);
    }
    pictures(&mut all, &models);
    seen("", 0.0, Some(&all));
    if test {
        let n = models.iter().flatten().count().max(1) as f32;
        let mut k = 0.0;
        for i in 0..all.len() {
            let Some(m) = &models[i] else { continue };
            let doing = format!("Testing {}", given[i].name);
            seen(&doing, k / n, None);
            let t = goals::trial(m, printing, true, stop, &|p| {
                seen(&doing, (k + p) / n, None);
            })?;
            if halted() {
                return Err("Stopped.".into());
            }
            all[i].goals = t.all;
            all[i].tested = true;
            k += 1.0;
            seen(&doing, k / n, Some(&all));
        }
    }
    Ok(all)
}

impl Table {
    /// "compare_start" {versions, material, test}, "compare_poll" and
    /// "compare_stop". The poll holds the columns only when their number is
    /// not `rev`.
    pub fn call(self: &Arc<Self>, name: &str, a: &Value) -> Result<Value, String> {
        match name {
            "compare_start" => {
                let given: Vec<Given> = serde_json::from_value(a["versions"].clone())
                    .map_err(|e| format!("Those versions cannot be read: {e}"))?;
                let printing = a["material"].as_str().unwrap_or("").to_string();
                let test = a["test"] == true;
                if !(2..=MOST).contains(&given.len()) {
                    return Err(format!("Choose two to {MOST} versions to compare."));
                }
                let stop = crate::api::renew(&self.stop);
                {
                    let mut s = lock(&self.state);
                    *s = State {
                        running: true,
                        rev: s.rev + 1,
                        // The same ones, now with their tests: what is there stays.
                        all: if test {
                            std::mem::take(&mut s.all)
                        } else {
                            Vec::new()
                        },
                        ..State::default()
                    };
                }
                let me = self.clone();
                std::thread::spawn(move || {
                    // A later one has taken its place: it says nothing more.
                    let ours = |f: &dyn Fn(&mut State)| {
                        let mut s = lock(&me.state);
                        if Arc::ptr_eq(&stop, &lock(&me.stop)) {
                            f(&mut s);
                        }
                    };
                    let r = run(&given, &printing, test, &stop, &|doing, far, all| {
                        ours(&|s| {
                            s.doing = doing.into();
                            s.progress = far;
                            if let Some(all) = all {
                                s.all = all.to_vec();
                                s.rev += 1;
                            }
                        });
                    });
                    ours(&|s| {
                        s.running = false;
                        match &r {
                            Ok(all) => s.all = all.clone(),
                            Err(e) if e == "Stopped." => {}
                            Err(e) => s.error = Some(e.clone()),
                        }
                        s.rev += 1;
                    });
                });
                Ok(Value::Null)
            }
            "compare_poll" => {
                let s = lock(&self.state);
                let mut v = json!({"running": s.running, "doing": s.doing, "progress": s.progress, "error": s.error, "rev": s.rev});
                if a["rev"].as_u64() != Some(s.rev) {
                    v["all"] = json!(s.all);
                }
                Ok(v)
            }
            "compare_stop" => {
                lock(&self.stop).store(true, Ordering::Relaxed);
                Ok(Value::Null)
            }
            _ => Err(format!("unknown call {name}")),
        }
    }
}

/// The same for an agent, in words.
pub fn tell(all: &[Column]) -> String {
    let mut s = String::new();
    for (i, c) in all.iter().enumerate() {
        s.push_str(&format!("{}. {}: ", i + 1, c.name));
        if let Some(e) = &c.error {
            s.push_str(&format!("it does not build: {e}\n"));
            continue;
        }
        let [x, y, z] = c.size;
        s.push_str(&format!(
            "{x:.1} x {y:.1} x {z:.1} mm, {:.1} g in {}",
            c.grams,
            c.materials.join(", ")
        ));
        if let Some((v, l, h)) = c.cost {
            s.push_str(&format!(", material about ${v:.2} (${l:.2} to ${h:.2})"));
        }
        let met = |v: &&Verdict| v.state == Standing::Pass && !v.close;
        if !c.goals.is_empty() {
            let open = (c.goals.iter())
                .filter(|v| v.state == Standing::Unchecked)
                .count();
            s.push_str(&format!(
                ", {} of {} goals met",
                c.goals.iter().filter(met).count(),
                c.goals.len()
            ));
            if open > 0 {
                s.push_str(&format!(", {open} not tested"));
            }
        }
        s.push('\n');
        for v in c.goals.iter().filter(|v| !met(v)) {
            s.push_str(&format!("   - {}: {} {}\n", v.title, v.figure, v.why));
        }
        for e in &c.eased {
            s.push_str(&format!("   - Against the first, the goal {e}\n"));
        }
        for (mark, l) in (c.gone.iter().map(|l| ("-", l))).chain(c.new.iter().map(|l| ("+", l))) {
            s.push_str(&format!("   {mark} {l}\n"));
        }
        if c.more > 0 {
            s.push_str(&format!("   and {} more lines\n", c.more));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn both(b: &str) -> Vec<Given> {
        let one = |name: &str, script: &str| Given {
            name: name.into(),
            script: script.into(),
        };
        vec![one("First", A), one("Second", b)]
    }
    const A: &str = "let wide = param(\"wide\", 20.0, 10.0, 40.0);\npart(\"block\", box(wide, 10, 10)); made_of(\"block\", \"6061\");\ngoal(\"weight < 6 g\");\ngoal(\"bend < 1 mm\", #{ detail: \"quick\", holds: [#{ Box: #{ lo: [-30, -6, -1], hi: [-9.9, 6, 11] } }], loads: [#{ Force: #{ at: [10, 0, 5], newtons: [0, 0, -10], spread_mm: 4 } }] });";

    #[test]
    fn versions_stand_side_by_side_with_what_changed() {
        let b = A
            .replace("20.0, 10.0", "30.0, 10.0")
            .replace("< 6 g", "< 7 g");
        let go = Arc::new(AtomicBool::new(false));
        let all = run(&both(&b), "PLA", false, &go, &|_, _, _| {}).unwrap();
        // 2 and 3 cm3 of 2.7.
        assert!((all[0].grams - 5.4).abs() < 0.01 && (all[1].grams - 8.1).abs() < 0.01);
        assert_eq!(all[0].goals[0].state, Standing::Pass);
        assert_eq!(all[1].goals[0].state, Standing::Fail);
        // Not tested is not met.
        assert_eq!(all[1].goals[1].state, Standing::Unchecked);
        assert!(all[1].gone.len() == 2 && all[1].new.len() == 2 && all[0].gone.is_empty());
        assert!(all[1].eased[0].contains("weaker"), "{:?}", all[1].eased);
        let (v, l, h) = all[1].cost.unwrap();
        assert!(l < v && v < h);
        assert!(all[0].picture.starts_with("data:image/png;base64,iVBOR"));
        // And in full.
        let all = run(&both(&b), "PLA", true, &go, &|_, _, _| {}).unwrap();
        assert!(all.iter().all(|c| c.tested));
        assert_eq!(all[1].goals[1].state, Standing::Pass, "{}", tell(&all));
        assert!(tell(&all).contains("+ goal(\"weight < 7 g\");"));
    }

    #[test]
    fn one_that_does_not_build_says_so_beside_the_others() {
        let go = Arc::new(AtomicBool::new(false));
        let all = run(&both("box(1, 2"), "PLA", false, &go, &|_, _, _| {}).unwrap();
        assert!(all[0].error.is_none() && all[1].error.is_some());
        assert!(run(&both(A)[..1], "PLA", false, &go, &|_, _, _| {}).is_err());
        go.store(true, Ordering::Relaxed);
        assert!(run(&both(A), "PLA", false, &go, &|_, _, _| {}).is_err());
    }

    #[test]
    fn only_the_lines_that_differ_are_listed() {
        let (gone, new) = differ("a\nb\n\nc\nd", "a\n  c\nx\nd\ne");
        assert_eq!(
            (gone, new),
            (vec!["b".into()], vec!["x".into(), "e".into()])
        );
        assert_eq!(differ("a\nb", "a\nb").0.len(), 0);
    }
}
