//! A rough range for what a part costs and how long it takes, never one
//! figure. Every number it leans on is shown, and can be changed for a shop's
//! own.
//!
//! Only the hourly rate is published: shops in the United States charge about
//! 75 to 200 dollars an hour (thepricer.org/metal-fabrication-cost), 80 to 200
//! (fabcon.com/articles/?p=794), read on 24 December 2026. All the rest are our
//! own rough guesses, wide on purpose, and say so.
use super::*;
use serde::Deserialize;
use std::collections::HashMap;

type Range = [f64; 2];

/// What was measured on the part that work and material follow from.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Basis {
    pub process: String,
    pub material: String,
    /// It is bolted together, not welded.
    pub bolted: bool,
    /// Bought for one part.
    pub kg: f64,
    pub thickness: f64,
    pub cut_mm: f64,
    pub starts: usize,
    pub bends: usize,
    pub setups: usize,
    pub chips_cm3: f64,
    pub skin_cm2: f64,
    pub curved_cm2: f64,
    pub saws: usize,
    pub copes: usize,
    pub joints: usize,
    pub plates: usize,
}

/// One number the estimate leans on.
#[derive(Clone, Debug, Serialize)]
pub struct Assume {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub lo: f64,
    pub hi: f64,
    /// Where it is from: a page, or empty for a guess of ours.
    pub source: &'static str,
    /// Somebody put it in.
    pub own: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub label: &'static str,
    /// For the whole batch.
    pub minutes: Option<Range>,
    pub money: Range,
}
#[derive(Clone, Debug, Serialize)]
pub struct Estimate {
    pub quantity: usize,
    /// Money, for one and for all of them.
    pub each: Range,
    pub total: Range,
    /// Work in the shop for all of them. Not when they arrive.
    pub hours: Range,
    pub lines: Vec<Line>,
    pub assumes: Vec<Assume>,
    pub left_out: Vec<&'static str>,
}

const RATE: &str = "https://www.thepricer.org/metal-fabrication-cost/";

/// To two figures, downwards or upwards.
fn rough(v: f64, up: bool) -> f64 {
    if v <= 0.0 {
        return 0.0;
    }
    let e = 10f64.powf(v.log10().floor() - 1.0);
    let n = v / e;
    let n = if up {
        (n - 1e-9).ceil()
    } else {
        (n + 1e-9).floor()
    };
    // Whole tenths and hundredths come out clean.
    (n * e * 1e6).round() / 1e6
}

/// Money per kilogram, and how fast it is milled, cm3 a minute.
fn stuff(name: &str) -> (Range, Range) {
    let n = name.to_lowercase();
    let has = |l: &[&str]| l.iter().any(|w| n.contains(w));
    if has(&["titan"]) {
        ([30.0, 80.0], [2.0, 10.0])
    } else if has(&["stainless", "304", "316"]) {
        ([4.0, 9.0], [5.0, 25.0])
    } else if has(&["alumin"]) {
        ([4.0, 10.0], [40.0, 200.0])
    } else if has(&["brass", "copper", "bronze"]) {
        ([9.0, 18.0], [20.0, 100.0])
    } else if engineering::material(name).is_some_and(|m| m.e_gpa < 20.0) {
        ([3.0, 20.0], [50.0, 200.0])
    } else {
        ([1.0, 3.0], [10.0, 40.0])
    }
}

fn asked(b: &Basis) -> Result<Vec<Assume>, String> {
    let (price, chips) = stuff(&b.material);
    let mut l = Vec::new();
    let mut put = |key, label, unit, r: Range| {
        l.push(Assume {
            key,
            label,
            unit,
            lo: r[0],
            hi: r[1],
            source: if key == "rate" { RATE } else { "" },
            own: false,
        });
    };
    put("rate", "Shop time", "per hour", [75.0, 200.0]);
    put("price", "Material", "per kg", price);
    match b.process.as_str() {
        "plate" | "sheet" => {
            // Thick sheet cuts slower, about in step with its thickness.
            let t = b.thickness.max(0.5);
            put("offcut", "Sheet lost between parts", "%", [10.0, 40.0]);
            put(
                "speed",
                "Cutting speed",
                "mm per minute",
                [rough(5000.0 / t, false), rough(15000.0 / t, true)],
            );
            put("pierce", "Starting each cut", "seconds", [1.0, 5.0]);
            put(
                "handle",
                "Loading and cleaning up",
                "minutes a part",
                [0.5, 3.0],
            );
            put(
                "setup",
                "Setting up the cutting",
                "minutes a batch",
                [15.0, 45.0],
            );
            if b.process == "sheet" {
                put("bend", "Making a bend", "minutes", [0.5, 2.0]);
                put(
                    "brake",
                    "Setting up the press brake",
                    "minutes a batch",
                    [20.0, 60.0],
                );
            }
        }
        "mill" | "turn" => {
            put("chips", "Rough cutting", "cm³ per minute", chips);
            put(
                "finish",
                "Finishing the faces",
                "cm² per minute",
                [10.0, 50.0],
            );
            if b.curved_cm2 > 0.0 {
                put(
                    "fine",
                    "Finishing curved faces",
                    "cm² per minute",
                    [2.0, 10.0],
                );
            }
            put("clamp", "Clamping", "minutes a setup and part", [2.0, 10.0]);
            put(
                "setup",
                "Preparing a setup",
                "minutes a batch",
                [20.0, 60.0],
            );
            put("program", "Programming", "minutes a batch", [30.0, 180.0]);
        }
        "frame" => {
            put("saw", "Sawing a piece", "minutes", [1.0, 4.0]);
            if b.copes > 0 {
                put("cope", "Shaping an end to a bar", "minutes", [5.0, 20.0]);
            }
            if b.bolted {
                put("joint", "Bolting a joint", "minutes", [3.0, 10.0]);
            } else {
                put(
                    "joint",
                    "Fitting and welding a joint",
                    "minutes",
                    [5.0, 20.0],
                );
            }
            if b.plates > 0 {
                put(
                    "plate",
                    "Making and fitting a plate",
                    "minutes",
                    [4.0, 12.0],
                );
            }
            put(
                "square",
                "Squaring up and cleaning",
                "minutes a frame",
                [15.0, 60.0],
            );
            put("setup", "Setting up", "minutes a batch", [15.0, 60.0]);
        }
        "print" => return Err("Slice it for the time and the plastic it takes.".into()),
        p => return Err(format!("There is no way to make it called \"{p}\".")),
    }
    Ok(l)
}

/// `set` holds the numbers somebody put in for their own shop.
pub fn estimate(
    b: &Basis,
    quantity: usize,
    set: &HashMap<String, Range>,
) -> Result<Estimate, String> {
    if !(1..=1_000_000).contains(&quantity) {
        return Err("Between 1 and 1,000,000 parts can be reckoned.".into());
    }
    let mut assumes = asked(b)?;
    for (k, v) in set {
        let Some(a) = assumes.iter_mut().find(|a| a.key == k) else {
            continue;
        };
        let speed = a.unit.ends_with("per minute");
        if !v.iter().all(|x| x.is_finite() && *x >= 0.0 && *x < 1e9)
            || (speed && v[0].min(v[1]) <= 0.0)
        {
            return Err(format!(
                "\"{}\" needs a number {} 0.",
                a.label,
                if speed { "above" } else { "of at least" }
            ));
        }
        (a.lo, a.hi, a.own, a.source) = (v[0].min(v[1]), v[0].max(v[1]), true, "");
    }
    let n = quantity as f64;
    let get = |k: &str| -> Range {
        assumes
            .iter()
            .find(|a| a.key == k)
            .map_or([0.0; 2], |a| [a.lo, a.hi])
    };
    let times = |r: Range, by: f64| [r[0] * by, r[1] * by];
    // The faster it goes the less time it takes.
    let over = |what: f64, r: Range| [what / r[1].max(1e-9), what / r[0].max(1e-9)];
    let sum = |l: &[Range]| l.iter().fold([0.0; 2], |s, r| [s[0] + r[0], s[1] + r[1]]);
    let mut work: Vec<(&'static str, Range)> = Vec::new();
    let mut left_out = vec![
        "Paint, plating, heat treatment, inspection, packing, delivery and tax",
        "The smallest order a shop takes, which often decides the price of a few parts",
    ];
    let mut kg = [b.kg; 2];
    match b.process.as_str() {
        "plate" | "sheet" => {
            let o = get("offcut");
            kg = [b.kg * (1.0 + o[0] / 100.0), b.kg * (1.0 + o[1] / 100.0)];
            let each = sum(&[
                over(b.cut_mm, get("speed")),
                times(get("pierce"), b.starts as f64 / 60.0),
                get("handle"),
            ]);
            work.push(("Cutting", sum(&[times(each, n), get("setup")])));
            if b.process == "sheet" {
                let all = times(get("bend"), b.bends as f64 * n);
                work.push(("Bending", sum(&[all, get("brake")])));
            }
            left_out.push("Threads, countersinks and pressed-in nuts");
        }
        "mill" | "turn" => {
            let s = b.setups.max(1) as f64;
            let each = sum(&[
                over(b.chips_cm3, get("chips")),
                over((b.skin_cm2 - b.curved_cm2).max(0.0), get("finish")),
                over(
                    b.curved_cm2,
                    if b.curved_cm2 > 0.0 {
                        get("fine")
                    } else {
                        [1.0; 2]
                    },
                ),
            ]);
            work.push(("Cutting", times(each, n)));
            work.push(("Clamping", times(get("clamp"), s * n)));
            work.push(("Preparing", sum(&[times(get("setup"), s), get("program")])));
            left_out.push(
                "Close tolerances, threads and fine surfaces, which can cost more than the rest",
            );
        }
        _ => {
            let cut = sum(&[
                times(get("saw"), b.saws as f64),
                times(get("cope"), b.copes as f64),
            ]);
            work.push(("Sawing", sum(&[times(cut, n), get("setup")])));
            let join = sum(&[
                times(get("joint"), b.joints as f64),
                times(get("plate"), b.plates as f64),
                get("square"),
            ]);
            work.push(("Putting together", times(join, n)));
            left_out.push(if b.bolted {
                "Brackets, bolts, nuts and feet"
            } else {
                "Welding rod and gas, and straightening what the heat pulled"
            });
        }
    }
    let rate = get("rate");
    let material = [kg[0] * get("price")[0] * n, kg[1] * get("price")[1] * n];
    let mut lines = vec![Line {
        label: "Material",
        minutes: None,
        money: material,
    }];
    lines.extend(work.iter().map(|(label, m)| Line {
        label,
        minutes: Some(*m),
        money: [m[0] / 60.0 * rate[0], m[1] / 60.0 * rate[1]],
    }));
    let all = sum(&lines.iter().map(|l| l.money).collect::<Vec<_>>());
    let minutes = sum(&work.iter().map(|w| w.1).collect::<Vec<_>>());
    let wide = |r: Range| [rough(r[0], false), rough(r[1], true)];
    for l in &mut lines {
        l.money = wide(l.money);
        l.minutes = l.minutes.map(wide);
    }
    Ok(Estimate {
        quantity,
        each: wide(times(all, 1.0 / n)),
        total: wide(all),
        hours: wide(times(minutes, 1.0 / 60.0)),
        lines,
        assumes,
        left_out,
    })
}

/// The estimate for `quantity` and `set` as they were sent.
pub fn from(b: &Basis, a: &Value) -> Result<Estimate, String> {
    let n = match &a["quantity"] {
        Value::Null => 1,
        v => (v.as_u64()).ok_or("The number of parts is a whole number above 0.")? as usize,
    };
    let set = match &a["set"] {
        Value::Null => HashMap::new(),
        v => serde_json::from_value(v.clone())
            .map_err(|_| "Each number of your own is a range, {\"rate\": [60, 90]}.")?,
    };
    estimate(b, n, &set)
}
/// For the window, which sends back what was measured.
pub fn ask(a: &Value) -> Result<Value, String> {
    let b: Basis = serde_json::from_value(a["basis"].clone())
        .map_err(|e| format!("That can't be reckoned: {e}"))?;
    Ok(json!(from(&b, a)?))
}

/// The range in words, for an agent.
pub fn told(b: &Basis, e: &Estimate) -> String {
    let r = |v: Range| format!("{} to {}", short(v[0]), short(v[1]));
    let mut s = format!(
        "    rough cost of {}: {} dollars each, {} hours of shop work in all. This is a range from guesses, never a quote. Say so, and give both ends\n",
        e.quantity,
        r(e.each),
        r(e.hours)
    );
    let l: Vec<String> = (e.assumes.iter())
        .map(|a| {
            format!(
                "{} {} {} ({})",
                a.label.to_lowercase(),
                r([a.lo, a.hi]),
                a.unit,
                a.key
            )
        })
        .collect();
    s += &format!("    it assumes: {}\n", l.join("; "));
    s += &format!(
        "    it leaves out: {}\n",
        e.left_out.join("; ").to_lowercase()
    );
    if b.material.is_empty() {
        s += "    no material is named, so plain steel was taken\n";
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bracket() -> Basis {
        Basis {
            process: "sheet".into(),
            kg: 1.0,
            thickness: 2.0,
            cut_mm: 1000.0,
            starts: 5,
            bends: 2,
            ..Basis::default()
        }
    }

    #[test]
    fn worked_by_hand_with_a_shops_own_numbers() {
        // One figure each, so the range closes and can be checked.
        let set: HashMap<String, Range> = [
            ("rate", 60.0),
            ("price", 2.0),
            ("offcut", 50.0),
            ("speed", 500.0),
            ("pierce", 12.0),
            ("handle", 1.0),
            ("setup", 20.0),
            ("bend", 3.0),
            ("brake", 30.0),
        ]
        .map(|(k, v)| (k.to_string(), [v, v]))
        .into();
        let e = estimate(&bracket(), 10, &set).unwrap();
        // Each: 2 + 1 + 1 minutes cut, 6 bent; 50 once: 150 minutes at 1 a
        // minute, and 10 x 1.5 kg x 2.
        assert_eq!(e.total, [180.0, 180.0]);
        assert_eq!(e.each, [18.0, 18.0]);
        assert_eq!(e.hours, [2.5, 2.5]);
        assert!(e.assumes.iter().all(|a| a.own));
    }

    #[test]
    fn always_a_range_and_never_finer_than_two_figures() {
        let none = HashMap::new();
        for p in ["plate", "sheet", "mill", "turn", "frame"] {
            let b = Basis {
                process: p.into(),
                setups: 2,
                chips_cm3: 80.0,
                skin_cm2: 150.0,
                saws: 4,
                joints: 4,
                ..bracket()
            };
            let one = estimate(&b, 1, &none).unwrap();
            assert!(
                one.each[1] > 1.5 * one.each[0] && one.each[0] > 0.0,
                "{p} {:?}",
                one.each
            );
            let many = estimate(&b, 100, &none).unwrap();
            assert!(many.each[0] < one.each[0], "setting up is shared out");
            for v in [one.each, one.total, one.hours, many.each].concat() {
                assert!((rough(v, true) - v).abs() < 1e-6 * v, "{v}");
            }
        }
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        let b = bracket();
        assert!(estimate(&b, 0, &HashMap::new()).is_err());
        let set = HashMap::from([("speed".to_string(), [0.0, 10.0])]);
        assert!(estimate(&b, 1, &set).unwrap_err().contains("above 0"));
        let print = Basis {
            process: "print".into(),
            ..b
        };
        assert!(estimate(&print, 1, &HashMap::new()).is_err());
    }
}
