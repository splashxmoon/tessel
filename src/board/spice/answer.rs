//! Runs a circuit the way the window or the agent asks, and says what came out.
use super::build::{self, Built, Trouble, list};
use super::expr::value;
use super::parts::{Kind, Shape};
use super::solve::{Over, STOPPED, Solver, Trace};
use super::text::Circuit;
use crate::board::{Design, Part};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

/// How far each source swings, and at what angle.
type Drive = HashMap<usize, (f64, f64)>;

/// How far the run the window asked for is, with the curves so far.
static PROGRESS: Mutex<Value> = Mutex::new(Value::Null);

pub fn progress() -> Value {
    PROGRESS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
fn tell_progress(v: Value) {
    *PROGRESS.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

/// A number, or text such as "10m".
fn num(a: &Value, k: &str) -> Option<f64> {
    a[k].as_f64().or_else(|| a[k].as_str().and_then(value))
}
fn celsius(a: &Value) -> f64 {
    num(a, "celsius").unwrap_or(27.0).clamp(-200.0, 300.0)
}

/// What a run found. `value` is for the window.
pub struct Found {
    pub b: Built,
    pub t: Trace,
    pub value: Value,
}

pub fn run(
    d: &Design,
    a: &Value,
    kind: &str,
    watch: bool,
    stop: &AtomicBool,
) -> Result<Found, Trouble> {
    if watch {
        tell_progress(json!({"share": 0.0}));
    }
    let r = match kind {
        "still" => still(d, a, stop),
        "time" => time(d, a, watch, stop),
        "frequency" => frequency(d, a, watch, stop),
        "sweep" => sweep(d, a, watch, stop),
        "noise" => noise(d, a, stop),
        x => Err(format!("There is no run called \"{x}\".").into()),
    };
    if watch {
        tell_progress(Value::Null);
    }
    r.map_err(|mut t| {
        // Nets go by their own names, not the solver's.
        for (i, n) in d.nets.iter().enumerate().rev() {
            t.says = t
                .says
                .replace(&format!(" n{i} "), &format!(" {} ", n.name))
                .replace(&format!(" n{i}."), &format!(" {}.", n.name));
        }
        t
    })
}

/// Significant figures enough to draw with, few enough to send.
fn trim(v: f64) -> Value {
    if v == 0.0 || !v.is_finite() {
        return json!(0.0);
    }
    let by = 10f64.powi(6 - v.abs().log10().floor() as i32);
    let r = (v * by).round() / by;
    json!(if r.is_finite() { r } else { v })
}
fn row(v: impl Iterator<Item = f64>) -> Value {
    Value::Array(v.map(trim).collect())
}

/// The curves by net and by part: volts, amps into the first pin, watts.
fn pack(b: &Built, t: &Trace, first: usize) -> Map<String, Value> {
    let pick = || first..t.at.len();
    let mut out = Map::new();
    out.insert(
        "at".into(),
        Value::Array(pick().map(|i| json!(t.at[i])).collect()),
    );
    out.insert(
        "volts".into(),
        Value::Object(
            b.nets
                .iter()
                .map(|(n, i)| (n.clone(), row(pick().map(|k| t.x[k][*i]))))
                .collect(),
        ),
    );
    let (mut amps, mut watts) = (Map::new(), Map::new());
    let mut at = 0;
    for ((id, pins), nodes) in b.parts.iter().zip(&b.meters.nodes) {
        if !pins.is_empty() {
            amps.insert(id.to_string(), row(pick().map(|k| t.amps[k][at])));
        }
        at += nodes.len();
        watts.insert(id.to_string(), row(pick().map(|k| t.amps[k][at])));
        at += 1;
    }
    out.insert("amps".into(), Value::Object(amps));
    out.insert("watts".into(), Value::Object(watts));
    out
}

/// The most watts it may take, and where that figure is from.
pub fn rating(p: &Part) -> Option<(f64, bool)> {
    let field = |names: &[&str]| {
        p.fields
            .iter()
            .find(|f| names.iter().any(|n| f.0.eq_ignore_ascii_case(n)))
            .and_then(|f| value(f.1))
    };
    if let Some(w) = field(&["power", "watts", "power rating"]).filter(|w| *w > 0.0) {
        return Some((w, true));
    }
    let kind = p.kind.to_lowercase();
    if !kind.contains("resistor") || kind.contains("thermistor") {
        return None;
    }
    // What a resistor of this size usually takes.
    [
        ("0201", 0.05),
        ("0402", 0.063),
        ("0603", 0.1),
        ("0805", 0.125),
        ("1206", 0.25),
        ("1210", 0.5),
        ("2010", 0.75),
        ("2512", 1.0),
    ]
    .iter()
    .find(|s| p.footprint.contains(s.0))
    .map(|s| (s.1, false))
}

/// Watts, amps and volts of each part, and which are over what they stand.
fn parts(d: &Design, b: &Built, t: &Trace, over_time: bool) -> (Vec<Value>, Vec<Trouble>) {
    let mut out = vec![];
    let mut warn = b.warnings.clone();
    let mut at = 0;
    let n = t.at.len();
    let span = t.at[n - 1] - t.at[0];
    let mean = |f: &dyn Fn(usize) -> f64| {
        if n < 2 || span <= 0.0 {
            f(n - 1)
        } else {
            (1..n)
                .map(|k| (f(k) + f(k - 1)) * 0.5 * (t.at[k] - t.at[k - 1]))
                .sum::<f64>()
                / span
        }
    };
    let most = |f: &dyn Fn(usize) -> f64| (0..n).map(|k| f(k).abs()).fold(0.0, f64::max);
    for ((id, pins), nodes) in b.parts.iter().zip(&b.meters.nodes) {
        let here = at;
        at += nodes.len() + 1;
        let Some(p) = d.parts.iter().find(|p| p.id == *id) else {
            continue;
        };
        let watts = |k: usize| t.amps[k][here + nodes.len()];
        let avg = mean(&watts);
        let limit = rating(p);
        let mut v =
            json!({"id": id, "name": p.name, "watts": trim(avg), "peak_watts": trim(most(&watts))});
        if !over_time {
            let amps: Map<String, Value> = pins
                .iter()
                .enumerate()
                .flat_map(|(i, l)| {
                    l.iter()
                        .take(1)
                        .map(move |q| (q.clone(), trim(t.amps[0][here + i])))
                })
                .collect();
            v["amps"] = Value::Object(amps);
        }
        if nodes.len() == 2 {
            v["volts"] = trim(mean(&|k| t.x[k][nodes[0]] - t.x[k][nodes[1]]));
        }
        let mut say = |says: String| {
            warn.push(Trouble {
                says,
                parts: vec![*id],
                ..Default::default()
            })
        };
        if let Some((w, own)) = limit {
            v["limit"] = json!(w);
            v["over"] = json!(avg > w);
            if avg > w {
                say(format!(
                    "{} takes {} and stands {}{}. Use a bigger one or let less through it.",
                    p.name,
                    eng(avg, "W"),
                    eng(w, "W"),
                    if own { "" } else { " at its size" }
                ));
            } else if avg > 0.5 * w {
                say(format!(
                    "{} takes {}, more than half of the {} it stands, so it will run hot.",
                    p.name,
                    eng(avg, "W"),
                    eng(w, "W")
                ));
            }
        }
        let field = |names: &[&str]| {
            p.fields
                .iter()
                .find(|f| names.iter().any(|n| f.0.eq_ignore_ascii_case(n)))
                .and_then(|f| value(f.1))
                .filter(|v| *v > 0.0)
        };
        let kind = p.kind.to_lowercase();
        if nodes.len() == 2 {
            let peak = most(&|k| t.x[k][nodes[0]] - t.x[k][nodes[1]]);
            if kind.contains("capacitor") {
                if let Some(r) = field(&["voltage", "volts"]).filter(|r| peak > *r) {
                    say(format!(
                        "{} has up to {} across it and stands {}.",
                        p.name,
                        eng(peak, "V"),
                        eng(r, "V")
                    ));
                }
                let low = (0..n)
                    .map(|k| t.x[k][nodes[0]] - t.x[k][nodes[1]])
                    .fold(f64::INFINITY, f64::min);
                if low < -0.5
                    && (kind.contains("polar")
                        || kind.contains("electrolytic")
                        || kind.contains("tantalum"))
                    && pins[0].iter().any(|q| q == "1")
                {
                    say(format!(
                        "{} is the wrong way round: its plus pin goes {} below its minus pin.",
                        p.name,
                        eng(-low, "V")
                    ));
                }
            }
            let amps = most(&|k| t.amps[k][here]);
            let led = kind.starts_with("led") || kind.ends_with("led");
            if let Some(r) = field(&["amps", "current"])
                .or(led.then_some(0.03))
                .filter(|r| amps > *r)
            {
                say(format!(
                    "{} carries up to {}{}.",
                    p.name,
                    eng(amps, "A"),
                    if led && field(&["amps", "current"]).is_none() {
                        "; most small LEDs stand 20 mA".into()
                    } else {
                        format!(" and stands {}", eng(r, "A"))
                    }
                ));
            }
        }
        out.push(v);
    }
    (out, warn)
}

fn finish(d: &Design, b: Built, t: Trace, over_time: bool, mut m: Map<String, Value>) -> Found {
    let (l, w) = parts(d, &b, &t, over_time);
    m.insert("parts".into(), json!(l));
    m.insert("warnings".into(), json!(w));
    m.insert("notes".into(), json!(b.notes));
    m.insert(
        "sources".into(),
        json!(b.sources.iter().map(|s| &s.0).collect::<Vec<_>>()),
    );
    Found {
        b,
        t,
        value: Value::Object(m),
    }
}

fn still(d: &Design, a: &Value, stop: &AtomicBool) -> Result<Found, Trouble> {
    let b = build::build(d, celsius(a), false)?;
    let mut s = Solver::new(&b.c, stop)?;
    s.still(None)?;
    let amps = s.loads(None, &[], &b.meters);
    let t = Trace {
        at: vec![0.0],
        x: vec![s.x.clone()],
        amps: vec![amps],
        cut: false,
    };
    let volts: Map<String, Value> = b
        .nets
        .iter()
        .map(|(n, i)| (n.clone(), trim(t.x[0][*i])))
        .collect();
    let m = Map::from_iter([("volts".to_string(), Value::Object(volts))]);
    Ok(finish(d, b, t, false, m))
}

/// How long the slowest capacitor takes to follow the resistors at it.
fn sluggish(c: &Circuit) -> f64 {
    let ohms = |n: usize| -> f64 {
        (c.elems.iter())
            .filter(|e| n != 0 && e.nodes.contains(&n))
            .filter_map(|e| match e.kind {
                Kind::R { ohms } if ohms < 1e8 => Some(ohms),
                _ => None,
            })
            .fold(0.0, f64::max)
    };
    (c.elems.iter())
        .filter_map(|e| match e.kind {
            Kind::C { farads, .. } => Some(farads * e.nodes.iter().map(|n| ohms(*n)).sum::<f64>()),
            _ => None,
        })
        .fold(0.0, f64::max)
}

/// A circuit that swings by itself has nothing to start from but the power off.
fn time(d: &Design, a: &Value, watch: bool, stop: &AtomicBool) -> Result<Found, Trouble> {
    let cold = a["cold"] == true;
    match over(d, a, cold, watch, stop) {
        Err(t) if !cold && t.says.to_lowercase().contains("no still point") => {
            let mut b = over(d, a, true, watch, stop).map_err(|_| t)?;
            let note = "This circuit never settles, so it was started with the power off.";
            if let Some(l) = b.value["notes"].as_array_mut() {
                l.push(note.into());
            }
            b.b.notes.push(note.into());
            Ok(b)
        }
        r => r,
    }
}

fn over(
    d: &Design,
    a: &Value,
    cold: bool,
    watch: bool,
    stop: &AtomicBool,
) -> Result<Found, Trouble> {
    let mut b = build::build(d, celsius(a), cold)?;
    // Left out: a few swings of the slowest source that repeats.
    let slow =
        b.c.elems
            .iter()
            .filter_map(|e| match &e.kind {
                Kind::V { wave, .. } | Kind::I { wave } => match &wave.shape {
                    Shape::Sine { hz, .. } => Some(1.0 / hz),
                    Shape::Pulse { period, .. } if *period > 0.0 => Some(*period),
                    _ => None,
                },
                _ => None,
            })
            .fold(0.0, f64::max);
    let slow = if slow > 0.0 { slow } else { sluggish(&b.c) };
    let seconds = num(a, "seconds").unwrap_or(if slow > 0.0 {
        (5.0 * slow).clamp(1e-6, 60.0)
    } else {
        0.01
    });
    let o = Over {
        seconds,
        step: num(a, "step").unwrap_or(0.0),
        cold,
        gear: a["gear"] == true,
        from: num(a, "from")
            .unwrap_or(0.0)
            .clamp(0.0, seconds.max(0.0) * 0.999),
    };
    let mut s = Solver::new(&b.c, stop)?;
    let mut last = std::time::Instant::now();
    let t = s.time(&o, &b.meters, &mut |share, t| {
        if watch && last.elapsed().as_millis() > 250 {
            last = std::time::Instant::now();
            // The newest stretch, whole: every tenth point would show swings that are not there.
            let mut v = if t.at.is_empty() {
                Map::new()
            } else {
                pack(&b, t, t.at.len().saturating_sub(4000))
            };
            v.insert("share".into(), json!(share));
            tell_progress(Value::Object(v));
        }
    })?;
    if t.cut {
        b.warnings.push(Trouble::from(format!("There are too many swings to keep them all, so only {} to {} is shown and measured. Run it for a shorter time to see the start.", eng(t.at[0], "s"), eng(t.at[t.at.len() - 1], "s"))));
    }
    let m = pack(&b, &t, 0);
    Ok(finish(d, b, t, true, m))
}

/// Evenly spaced steps, or evenly on a log scale.
fn steps(from: f64, to: f64, n: usize, log: bool) -> Vec<f64> {
    (0..n)
        .map(|i| {
            let s = i as f64 / (n - 1).max(1) as f64;
            if log {
                from * (to / from).powf(s)
            } else {
                from + (to - from) * s
            }
        })
        .collect()
}

fn hertz(a: &Value) -> Result<Vec<f64>, Trouble> {
    let (from, to) = (num(a, "from").unwrap_or(10.0), num(a, "to").unwrap_or(1e6));
    if !(from > 0.0 && to > from && to.is_finite()) {
        return Err("The frequencies must go up from more than nought."
            .to_string()
            .into());
    }
    let each = num(a, "points").unwrap_or(50.0).clamp(2.0, 2000.0);
    let n = ((to / from).log10() * each).ceil().clamp(2.0, 20_000.0) as usize + 1;
    Ok(steps(from, to, n, true))
}

/// The source that swings: the one asked for, those with AC, or the likeliest.
fn driver(b: &Built, a: &Value) -> Result<(String, Drive), Trouble> {
    let wave = |i: usize| match &b.c.elems[i].kind {
        Kind::V { wave, .. } | Kind::I { wave } => Some(wave),
        _ => None,
    };
    if let Some(n) = a["source"].as_str().filter(|n| !n.is_empty()) {
        let s = b
            .sources
            .iter()
            .find(|s| s.0.eq_ignore_ascii_case(n))
            .ok_or_else(|| {
                Trouble::from(format!(
                    "There is no source called {n}. There is {}.",
                    list(&b.sources.iter().map(|s| s.0.as_str()).collect::<Vec<_>>())
                ))
            })?;
        return Ok((s.0.clone(), HashMap::from([(s.1, (1.0, 0.0))])));
    }
    let ac: Vec<_> = b
        .sources
        .iter()
        .filter_map(|s| wave(s.1).filter(|w| w.ac.0 != 0.0).map(|w| (s, w.ac)))
        .collect();
    if !ac.is_empty() {
        return Ok((
            list(&ac.iter().map(|s| s.0.0.as_str()).collect::<Vec<_>>()),
            ac.iter().map(|(s, v)| (s.1, *v)).collect(),
        ));
    }
    let moves: Vec<_> = b
        .sources
        .iter()
        .filter(|s| wave(s.1).is_some_and(|w| w.shape != Shape::Steady))
        .collect();
    let l: Vec<_> = if moves.is_empty() {
        b.sources.iter().collect()
    } else {
        moves
    };
    match l[..] {
        [s] => Ok((s.0.clone(), HashMap::from([(s.1, (1.0, 0.0))]))),
        _ => Err(format!(
            "Say which source is the input: {}.",
            list(&b.sources.iter().map(|s| s.0.as_str()).collect::<Vec<_>>())
        )
        .into()),
    }
}

fn frequency(d: &Design, a: &Value, watch: bool, stop: &AtomicBool) -> Result<Found, Trouble> {
    let b = build::build(d, celsius(a), false)?;
    let hz = hertz(a)?;
    let (source, drive) = driver(&b, a)?;
    let mut s = Solver::new(&b.c, stop)?;
    s.still(None)?;
    let x = s.x.clone();
    let y = s.frequency(&hz, &drive, &mut |share| {
        if watch {
            tell_progress(json!({"share": share}));
        }
    })?;
    let amps = s.loads(None, &[], &b.meters);
    let t = Trace {
        at: vec![0.0],
        x: vec![x],
        amps: vec![amps],
        cut: false,
    };
    let (mut gain, mut phase) = (Map::new(), Map::new());
    for (n, i) in &b.nets {
        if *i == 0 {
            continue;
        }
        gain.insert(
            n.clone(),
            row(y
                .iter()
                .map(|v| 20.0 * v[*i].re.hypot(v[*i].im).max(1e-15).log10())),
        );
        let mut last = 0.0;
        phase.insert(
            n.clone(),
            row(y.iter().map(|v| {
                let mut p = v[*i].im.atan2(v[*i].re).to_degrees();
                p -= ((p - last) / 360.0).round() * 360.0;
                last = p;
                p
            })),
        );
    }
    let m = Map::from_iter([
        ("at".to_string(), json!(hz)),
        ("gain".into(), Value::Object(gain)),
        ("phase".into(), Value::Object(phase)),
        ("source".into(), json!(source)),
    ]);
    Ok(finish(d, b, t, false, m))
}

fn sweep(d: &Design, a: &Value, watch: bool, stop: &AtomicBool) -> Result<Found, Trouble> {
    let name = a["source"].as_str().unwrap_or("");
    let heat = name.eq_ignore_ascii_case("temperature");
    let n = num(a, "points").unwrap_or(101.0).clamp(2.0, 5000.0) as usize;
    let mut b = build::build(
        d,
        if heat {
            num(a, "from").unwrap_or(-20.0)
        } else {
            celsius(a)
        },
        false,
    )?;
    let mut unit = "°C";
    let mut which = 0;
    let (mut from, mut to) = (-20.0, 85.0);
    if !heat {
        let source = if name.is_empty() {
            b.sources.first()
        } else {
            b.sources.iter().find(|s| s.0.eq_ignore_ascii_case(name))
        };
        which = match source {
            Some(s) => s.1,
            None => {
                let p = d
                    .parts
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(name))
                    .ok_or_else(|| {
                        Trouble::from(format!("There is no part or source called {name}."))
                    })?;
                b.c.elems.iter().position(|e| ["r", "c", "l"].iter().any(|k| e.name == format!("{k}#{}", p.id))).ok_or_else(|| Trouble { says: format!("{} has no single value to sweep. Choose a source, a resistor, or the temperature.", p.name), parts: vec![p.id], ..Default::default() })?
            }
        };
        (unit, from, to) = match &b.c.elems[which].kind {
            Kind::V { .. } => ("V", 0.0, 5.0),
            Kind::I { .. } => ("A", 0.0, 1e-3),
            Kind::R { ohms } => ("Ω", ohms / 10.0, ohms * 10.0),
            Kind::C { farads, .. } => ("F", farads / 10.0, farads * 10.0),
            Kind::L { henries, .. } => ("H", henries / 10.0, henries * 10.0),
            _ => return Err("This part cannot be swept.".to_string().into()),
        };
    }
    let (from, to) = (num(a, "from").unwrap_or(from), num(a, "to").unwrap_or(to));
    let log = a["log"] == true;
    if from == to || (log || matches!(unit, "Ω" | "F" | "H")) && (from <= 0.0 || to <= 0.0) {
        return Err("The sweep needs a start and an end that differ, and both above nought for a part's value or a log scale.".to_string().into());
    }
    let mut t = Trace::default();
    let mut before: Option<Vec<f64>> = None;
    for (k, v) in steps(from, to, n, log).into_iter().enumerate() {
        if heat {
            b.c = build::build(d, v, false)?.c;
        } else {
            match &mut b.c.elems[which].kind {
                Kind::V { wave, .. } => wave.dc = Some(v),
                // Turned round when it was built: out of its first pin.
                Kind::I { wave } => wave.dc = Some(v),
                Kind::R { ohms } => *ohms = v,
                Kind::C { farads, .. } => *farads = v,
                Kind::L { henries, .. } => *henries = v,
                _ => {}
            }
        }
        let mut s = Solver::new(&b.c, stop)?;
        if let Some(x) = before.take() {
            s.x = x;
        }
        s.still(None).map_err(|e| {
            if e == STOPPED {
                e
            } else {
                format!("At {}: {e}", eng(v, unit))
            }
        })?;
        t.at.push(v);
        t.x.push(s.x.clone());
        let l = s.loads(None, &[], &b.meters);
        t.amps.push(l);
        before = Some(s.x);
        if watch && k % 10 == 0 {
            tell_progress(json!({"share": k as f64 / n as f64}));
        }
    }
    let mut m = pack(&b, &t, 0);
    m.insert("unit".into(), json!(unit));
    m.insert(
        "swept".into(),
        json!(if heat {
            "Temperature".into()
        } else if name.is_empty() {
            b.sources[0].0.clone()
        } else {
            name.to_string()
        }),
    );
    Ok(finish(d, b, t, true, m))
}

fn noise(d: &Design, a: &Value, stop: &AtomicBool) -> Result<Found, Trouble> {
    let b = build::build(d, celsius(a), false)?;
    let hz = hertz(a)?;
    let net = a["net"].as_str().or(a["nets"][0].as_str()).unwrap_or("");
    let (net, node) = b
        .nets
        .iter()
        .find(|n| n.0.eq_ignore_ascii_case(net) && n.1 != 0)
        .cloned()
        .ok_or_else(|| {
            Trouble::from("Choose the net to hear the noise on. Ground has none.".to_string())
        })?;
    let mut s = Solver::new(&b.c, stop)?;
    s.still(None)?;
    let (sum, each) = s.noise(&hz, node)?;
    // Back at the input, where the gain is known.
    let input = match driver(&b, a) {
        Ok((name, drive)) => {
            let y = s.frequency(&hz, &drive, &mut |_| {})?;
            Some((
                name,
                sum.iter()
                    .zip(&y)
                    .map(|(n, y)| n.sqrt() / y[node].re.hypot(y[node].im).max(1e-15))
                    .collect::<Vec<_>>(),
            ))
        }
        Err(_) => None,
    };
    let total = |f: &dyn Fn(usize) -> f64| {
        (1..hz.len())
            .map(|k| 0.5 * (f(k) + f(k - 1)) * (hz[k] - hz[k - 1]))
            .sum::<f64>()
    };
    let all = total(&|k| sum[k]);
    let mut by: HashMap<u32, f64> = HashMap::new();
    for (i, p) in b.meters.part.iter().enumerate() {
        if let Some(p) = b.parts.get(*p) {
            *by.entry(p.0).or_default() += total(&|k| each[k][i]);
        }
    }
    let mut by: Vec<_> = by.into_iter().filter(|e| e.1 > 0.0).collect();
    by.sort_by(|a, b| b.1.total_cmp(&a.1));
    let name = |id: u32| {
        d.parts
            .iter()
            .find(|p| p.id == id)
            .map_or("", |p| p.name.as_str())
    };
    let from: Vec<Value> = by
        .iter()
        .take(8)
        .map(|(id, v)| json!({"id": id, "name": name(*id), "share": v / all}))
        .collect();
    let mut m = Map::from_iter([
        ("at".to_string(), json!(hz)),
        ("net".into(), json!(net)),
        ("out".into(), row(sum.iter().map(|v| v.sqrt()))),
        ("total".into(), json!(all.sqrt())),
        ("from".into(), json!(from)),
    ]);
    if let Some((n, v)) = input {
        m.insert("source".into(), json!(n));
        m.insert("in".into(), row(v.into_iter()));
    }
    let amps = s.loads(None, &[], &b.meters);
    let t = Trace {
        at: vec![0.0],
        x: vec![s.x.clone()],
        amps: vec![amps],
        cut: false,
    };
    Ok(finish(d, b, t, false, m))
}

/// "4.7 mA".
pub fn eng(v: f64, unit: &str) -> String {
    let a = v.abs();
    if unit == "°C" || a == 0.0 || !v.is_finite() {
        return format!(
            "{} {unit}",
            if a == 0.0 {
                0.0
            } else {
                (v * 100.0).round() / 100.0
            }
        );
    }
    if a < 1e-15 {
        return format!("0 {unit}");
    }
    let mut e = (a.log10() / 3.0).floor() as i32;
    // 999.96 m is 1.
    if format!("{:.3e}", a / 1000f64.powi(e)).ends_with("e3") {
        e += 1;
    }
    let e = e.clamp(-5, 4);
    let m = v / 1000f64.powi(e);
    let digits = (3 - m.abs().log10().floor() as i32).clamp(0, 3) as usize;
    let s = format!("{m:.digits$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        &s
    };
    format!(
        "{s} {}{unit}",
        ["f", "p", "n", "µ", "m", "", "k", "M", "G", "T"][(e + 5) as usize]
    )
}

/// Peaks, average, RMS and frequency of a curve.
pub struct Measured {
    pub low: f64,
    pub high: f64,
    pub mean: f64,
    pub rms: f64,
    pub hz: Option<f64>,
}
pub fn measure(at: &[f64], v: &[f64]) -> Measured {
    let (low, high) = v
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(*v), b.max(*v))
        });
    let (mut area, mut square) = (0.0, 0.0);
    for k in 1..at.len() {
        let (h, a, b) = (at[k] - at[k - 1], v[k - 1], v[k]);
        area += h * (a + b) * 0.5;
        // The exact square of the straight line between two points.
        square += h * (a * a + a * b + b * b) / 3.0;
    }
    let span = (at[at.len() - 1] - at[0]).max(1e-300);
    let (mid, slack) = ((low + high) * 0.5, (high - low) * 0.1);
    let mut ups = vec![];
    let mut under = false;
    if high - low > 1e-6 * high.abs().max(low.abs()).max(1e-9) {
        for k in 1..v.len() {
            under |= v[k - 1] < mid - slack;
            if under && v[k - 1] < mid && v[k] >= mid {
                ups.push(at[k - 1] + (at[k] - at[k - 1]) * (mid - v[k - 1]) / (v[k] - v[k - 1]));
                under = false;
            }
        }
    }
    let hz = (ups.len() >= 3).then(|| (ups.len() - 1) as f64 / (ups[ups.len() - 1] - ups[0]));
    Measured {
        low,
        high,
        mean: area / span,
        rms: (square / span).sqrt(),
        hz,
    }
}

/// The same runs as text, for the agent.
pub fn tell(d: &Design, a: &Value, stop: &AtomicBool) -> Result<String, String> {
    let kind = a["run"].as_str().unwrap_or("still");
    let f = match run(d, a, kind, false, stop) {
        Ok(f) => f,
        Err(t) if t.says == STOPPED => return Err(t.says),
        Err(t) => {
            let more = if t.leave {
                " To leave a part out, set its field sim.skip to yes, once the person agrees."
            } else {
                ""
            };
            return Ok(format!("No answer. {}{more}", t.says));
        }
    };
    let mut out = vec![];
    let want: Vec<&str> = a["nets"]
        .as_array()
        .map(|l| l.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if let Some(n) = want
        .iter()
        .find(|n| !f.b.nets.iter().any(|x| x.0.eq_ignore_ascii_case(n)))
    {
        return Ok(format!(
            "There is no net called {n}. The nets are {}.",
            list(&f.b.nets.iter().map(|n| n.0.as_str()).collect::<Vec<_>>())
        ));
    }
    let mut nets: Vec<&(String, usize)> =
        f.b.nets
            .iter()
            .filter(|n| {
                n.1 != 0 && (want.is_empty() || want.iter().any(|w| w.eq_ignore_ascii_case(&n.0)))
            })
            .collect();
    let cut = nets.len().saturating_sub(40);
    nets.truncate(40);
    let v = &f.value;
    let list_of = |k: &str, n: &str| -> Vec<f64> {
        v[k][n]
            .as_array()
            .map(|l| l.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default()
    };
    match kind {
        "still" => {
            out.push("Still point (volts to ground):".to_string());
            out.push(
                nets.iter()
                    .map(|n| format!("{} {}", n.0, eng(f.t.x[0][n.1], "V")))
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
        "time" => {
            let at = &f.t.at;
            out.push(format!(
                "Over time, {} to {}:",
                eng(at[0], "s"),
                eng(at[at.len() - 1], "s")
            ));
            for n in &nets {
                let y: Vec<f64> = f.t.x.iter().map(|x| x[n.1]).collect();
                let m = measure(at, &y);
                out.push(format!(
                    "{}: {} to {}, average {}, RMS {}{}, ends at {}",
                    n.0,
                    eng(m.low, "V"),
                    eng(m.high, "V"),
                    eng(m.mean, "V"),
                    eng(m.rms, "V"),
                    m.hz.map_or(String::new(), |h| format!(", {}", eng(h, "Hz"))),
                    eng(y[y.len() - 1], "V")
                ));
            }
        }
        "frequency" => {
            let hz: Vec<f64> = v["at"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_f64)
                .collect();
            out.push(format!(
                "Over frequency, for 1 V at {}:",
                v["source"].as_str().unwrap_or("")
            ));
            for n in &nets {
                let (g, p) = (list_of("gain", &n.0), list_of("phase", &n.0));
                let top = (0..g.len())
                    .max_by(|a, b| g[*a].total_cmp(&g[*b]))
                    .unwrap_or(0);
                let cross = |k: usize| {
                    let s = (g[top] - 3.0103 - g[k - 1]) / (g[k] - g[k - 1]);
                    hz[k - 1] * (hz[k] / hz[k - 1]).powf(s)
                };
                let lo = (1..=top)
                    .rev()
                    .find(|k| g[k - 1] < g[top] - 3.0103)
                    .map(cross);
                let hi = (top + 1..g.len())
                    .find(|k| g[*k] < g[top] - 3.0103)
                    .map(cross);
                let k = g.len() - 1;
                out.push(format!(
                    "{}: {:.2} dB at {}, most {:.2} dB at {}{}{}, {:.2} dB and {:.0}° at {}",
                    n.0,
                    g[0],
                    eng(hz[0], "Hz"),
                    g[top],
                    eng(hz[top], "Hz"),
                    lo.map_or(String::new(), |f| format!(
                        ", 3 dB down below {}",
                        eng(f, "Hz")
                    )),
                    hi.map_or(String::new(), |f| format!(
                        ", 3 dB down above {}",
                        eng(f, "Hz")
                    )),
                    g[k],
                    p[k],
                    eng(hz[k], "Hz")
                ));
            }
        }
        "sweep" => {
            let unit = v["unit"].as_str().unwrap_or("");
            let n = f.t.at.len();
            let picks: Vec<usize> = (0..9).map(|k| k * (n - 1) / 8).collect();
            out.push(format!(
                "Sweep of {}: {}",
                v["swept"].as_str().unwrap_or(""),
                picks
                    .iter()
                    .map(|k| eng(f.t.at[*k], unit))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            for w in &nets {
                out.push(format!(
                    "{}: {}",
                    w.0,
                    picks
                        .iter()
                        .map(|k| eng(f.t.x[*k][w.1], "V"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
        }
        _ => {
            let o = v["out"].as_array().unwrap();
            let hz = v["at"].as_array().unwrap();
            out.push(format!("Noise on {}: {} RMS in all from {} to {}; {} for a root hertz at the start, {} at the end.", v["net"].as_str().unwrap_or(""), eng(v["total"].as_f64().unwrap_or(0.0), "V"), eng(hz[0].as_f64().unwrap_or(0.0), "Hz"), eng(hz[hz.len() - 1].as_f64().unwrap_or(0.0), "Hz"), eng(o[0].as_f64().unwrap_or(0.0), "V"), eng(o[o.len() - 1].as_f64().unwrap_or(0.0), "V")));
            out.push(format!(
                "From: {}",
                v["from"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s| format!(
                        "{} {:.0}%",
                        s["name"].as_str().unwrap_or(""),
                        s["share"].as_f64().unwrap_or(0.0) * 100.0
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    if cut > 0 {
        out.push(format!(
            "{cut} more nets are not shown. Ask for them by name in nets."
        ));
    }
    if matches!(kind, "still" | "time") {
        let mut l: Vec<&Value> = v["parts"].as_array().unwrap().iter().collect();
        l.sort_by(|a, b| {
            b["watts"]
                .as_f64()
                .unwrap_or(0.0)
                .abs()
                .total_cmp(&a["watts"].as_f64().unwrap_or(0.0).abs())
        });
        let more = l.len().saturating_sub(24);
        let l: Vec<String> = l
            .iter()
            .take(24)
            .map(|p| {
                let amps = p["amps"]
                    .as_object()
                    .filter(|o| o.len() == 2)
                    .and_then(|o| o.values().next())
                    .and_then(Value::as_f64)
                    .map_or(String::new(), |i| format!("{} ", eng(i.abs(), "A")));
                let w = p["watts"].as_f64().unwrap_or(0.0);
                format!(
                    "{} {amps}{}{}",
                    p["name"].as_str().unwrap_or(""),
                    eng(w.abs(), "W"),
                    if w < -1e-12 { " given" } else { "" }
                )
            })
            .collect();
        out.push(format!(
            "{}: {}{}",
            if kind == "time" {
                "Average power"
            } else {
                "Amps and power"
            },
            l.join(", "),
            if more > 0 {
                format!(", and {more} smaller")
            } else {
                String::new()
            }
        ));
    }
    for w in v["warnings"].as_array().unwrap() {
        out.push(format!("Warning: {}", w["says"].as_str().unwrap_or("")));
    }
    for n in f.b.notes.iter().take(8) {
        out.push(format!("Note: {n}"));
    }
    Ok(out.join("\n"))
}
