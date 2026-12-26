//! Small sums for a circuit: an LED's resistor, a divider, a filter, how long
//! a battery lasts and how warm a regulator gets.
use super::{Answer, In, Sum, maybe, num, pick};
use std::f64::consts::PI;

const E24: [f64; 24] = [
    1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6,
    6.2, 6.8, 7.5, 8.2, 9.1,
];
const SERIES: &[(&str, &str)] = &[
    ("e12", "E12, 10 %"),
    ("e24", "E24, 5 %"),
    ("e96", "E96, 1 %"),
];

/// The values of a series between 1 and 10 (IEC 60063).
fn series(name: &str) -> Vec<f64> {
    match name {
        "e12" => E24.iter().step_by(2).copied().collect(),
        "e96" => (0..96)
            .map(|i| (100.0 * 10f64.powf(f64::from(i) / 96.0)).round() / 100.0)
            .collect(),
        _ => E24.to_vec(),
    }
}
/// The values from below `v` to above it, a decade each way.
fn around(name: &str, v: f64) -> Vec<f64> {
    let ten = v.log10().floor() as i32;
    let one = series(name);
    (ten - 1..=ten + 1)
        .flat_map(|t| one.iter().map(move |x| x * 10f64.powi(t)))
        .collect()
}
/// The nearest value there is, by ratio.
#[cfg(test)]
pub(super) fn nearest(name: &str, v: f64) -> f64 {
    let off = |x: &f64| (x / v).ln().abs();
    let all = around(name, v);
    all.into_iter()
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .unwrap_or(v)
}
/// The smallest that is not under `v`.
fn above(name: &str, v: f64) -> f64 {
    let all = around(name, v).into_iter();
    all.filter(|x| *x >= v * (1.0 - 1e-9))
        .fold(f64::MAX, f64::min)
}

pub const LED: Sum = Sum {
    id: "led",
    title: "LED resistor",
    about: "The resistor in front of an LED, or of several in a row.",
    fields: &[
        num("supply", "Supply", "V", 5.0, 0.5, 400.0),
        num("forward", "Voltage of one LED", "V", 2.0, 0.5, 60.0)
            .hint("About 1.8 to 2.2 for red and yellow, 2.8 to 3.4 for blue and white."),
        num("current", "Current", "mA", 10.0, 0.01, 5000.0),
        num("leds", "LEDs in a row", "", 1.0, 1.0, 100.0),
        pick("series", "Resistors to choose from", "e24", SERIES),
    ],
    formulas: &["R = (supply − n × LED) / I", "Heat = I² R"],
    sources: &["Ohm's law", "Values: IEC 60063"],
    run: led,
};

fn led(a: &In) -> Result<Answer, String> {
    let n = a.n("leds");
    if n.fract() != 0.0 {
        return Err("LEDs come in whole numbers.".into());
    }
    let left = a.n("supply") - n * a.n("forward");
    if left <= 0.0 {
        return Err(
            "The LEDs need more than the supply gives. Use fewer in a row or a higher voltage."
                .into(),
        );
    }
    let amps = a.n("current") / 1000.0;
    let exact = left / amps;
    let real = above(a.w("series"), exact);
    let flows = left / real;
    let heat = flows * flows * real;
    let mut r = Answer::default();
    r.put("exact", "Resistor, exactly", "Ω", exact);
    r.put("resistor", "Next value there is", "Ω", real);
    r.put("flows", "Current with it", "mA", flows * 1000.0);
    r.put("heat", "Heat in the resistor", "W", heat);
    let rated = [0.0625, 0.1, 0.125, 0.25, 0.5, 1.0, 2.0, 5.0];
    match rated.iter().find(|w| **w >= 2.0 * heat) {
        Some(w) => r.put("rating", "Take one rated for", "W", *w),
        None => r.hold(
            "rating",
            "Take one rated for",
            "W",
            "that is a lot of heat for a resistor. Use a driver for a constant current",
        ),
    }
    r.put(
        "useful",
        "Of the power, in the LEDs",
        "%",
        n * a.n("forward") / a.n("supply") * 100.0,
    );
    if left < 0.15 * a.n("supply") {
        r.note("Little voltage is left for the resistor, so a small change in the supply or the LED changes the current a lot. Use fewer LEDs in a row or a higher supply.");
    }
    r.note("The LED's voltage is taken as fixed. It differs from one to the next and falls as it warms. The rating is twice the heat.");
    Ok(r)
}

pub const DIVIDER: Sum = Sum {
    id: "divider",
    title: "Voltage divider",
    about: "Two resistors that make a lower voltage, from values that are sold.",
    fields: &[
        num("supply", "Voltage in", "V", 5.0, 0.001, 1000.0),
        num("wanted", "Voltage out", "V", 3.3, 0.001, 1000.0),
        num("total", "Both together, about", "Ω", 10_000.0, 1.0, 1e8)
            .hint("Larger wastes less current, smaller holds the voltage better."),
        pick("series", "Resistors to choose from", "e24", SERIES),
        maybe(
            "load",
            "What hangs on it",
            "Ω",
            1.0,
            1e12,
            "The input it feeds. Left out, nothing draws from it.",
        ),
    ],
    formulas: &[
        "Out = in × R2 / (R1 + R2), R2 being the one to ground",
        "With a load, R2 and the load count side by side",
    ],
    sources: &[
        "Horowitz and Hill, The Art of Electronics, section 1.2.3",
        "Values: IEC 60063",
    ],
    run: divider,
};

fn divider(a: &In) -> Result<Answer, String> {
    let (vin, want, total) = (a.n("supply"), a.n("wanted"), a.n("total"));
    if want >= vin {
        return Err(
            "A divider only makes a voltage lower. Use a boost converter to raise it.".into(),
        );
    }
    let name = a.w("series");
    let share = want / vin;
    let load = a.maybe("load").unwrap_or(f64::INFINITY);
    let gives = |top: f64, low: f64| {
        let low = 1.0 / (1.0 / low + 1.0 / load);
        vin * low / (top + low)
    };
    // The best pair within a factor of two of the total asked for.
    let mut best = (f64::MAX, 0.0, 0.0);
    for low in around(name, total * share) {
        // What the upper one has to be with this one and the load below it.
        let real = 1.0 / (1.0 / low + 1.0 / load);
        for top in around(name, real * (1.0 / share - 1.0)) {
            let sum = top + low;
            if sum < total / 2.0 || sum > total * 2.0 {
                continue;
            }
            let off = (gives(top, low) / want).ln().abs() + 1e-4 * (sum / total).ln().abs();
            if off < best.0 {
                best = (off, top, low);
            }
        }
    }
    let (_, top, low) = best;
    if low == 0.0 {
        return Err("No two values near that total give it. The load may be too heavy for a divider: lower the total.".into());
    }
    let out = gives(top, low);
    let mut r = Answer::default();
    r.put("top", "R1, to the voltage in", "Ω", top);
    r.put("low", "R2, to ground", "Ω", low);
    r.put("out", "Voltage out", "V", out);
    r.put("off", "Off by", "%", (out / want - 1.0) * 100.0);
    let real = 1.0 / (1.0 / low + 1.0 / load);
    let amps = vin / (top + real);
    r.put("current", "Current it draws", "mA", amps * 1000.0);
    r.put("heat", "Heat, both together", "mW", amps * vin * 1000.0);
    r.put(
        "source",
        "Resistance as seen from the output",
        "Ω",
        1.0 / (1.0 / top + 1.0 / low),
    );
    let part = match name {
        "e12" => 10.0,
        "e96" => 1.0,
        _ => 5.0,
    };
    r.put(
        "spread",
        "Resistors' tolerance adds up to",
        "%",
        2.0 * part * (1.0 - share),
    );
    r.note("It is for a reference or an input that draws next to nothing, not to supply a circuit: what draws from it pulls it down. Keep what hangs on it at ten times R2 or more.");
    Ok(r)
}

pub const FILTER: Sum = Sum {
    id: "filter",
    title: "RC or LC filter",
    about: "Where a simple filter starts to hold back, and by how much.",
    fields: &[
        pick(
            "kind",
            "Made of",
            "rc",
            &[
                ("rc", "Resistor and capacitor"),
                ("lc", "Coil and capacitor"),
            ],
        ),
        pick(
            "passes",
            "Lets through",
            "low",
            &[("low", "Low frequencies"), ("high", "High frequencies")],
        ),
        num("resistor", "Resistor", "Ω", 1000.0, 0.001, 1e9).when("kind", &["rc"]),
        num("coil", "Coil", "µH", 10.0, 1e-4, 1e8).when("kind", &["lc"]),
        num("capacitor", "Capacitor", "nF", 100.0, 1e-4, 1e9),
        num("load", "Load after it", "Ω", 50.0, 0.001, 1e9).when("kind", &["lc"]),
        maybe(
            "at",
            "Look at",
            "Hz",
            1e-3,
            1e11,
            "A frequency to know the loss at.",
        ),
    ],
    formulas: &[
        "RC: f = 1 / (2π R C), 3 dB down there and 20 dB more for each tenfold",
        "LC: f = 1 / (2π √(L C)), Q = R √(C / L), 40 dB more for each tenfold",
        "LC, low: |H| = 1 / √((1 − x²)² + (x / Q)²), x = f / f0; high: the same with 1/x",
    ],
    sources: &["Horowitz and Hill, The Art of Electronics, sections 1.7 and 6.2"],
    run: filter,
};

fn filter(a: &In) -> Result<Answer, String> {
    let c = a.n("capacitor") * 1e-9;
    let high = a.w("passes") == "high";
    let mut r = Answer::default();
    let from = |f: f64, f0: f64| if high { f0 / f } else { f / f0 };
    if a.w("kind") == "rc" {
        let f0 = 1.0 / (2.0 * PI * a.n("resistor") * c);
        r.put("corner", "3 dB down at", "Hz", f0);
        r.put("time", "Time constant", "µs", a.n("resistor") * c * 1e6);
        if let Some(f) = a.maybe("at") {
            let x = from(f, f0);
            r.put(
                "loss",
                "Held back there by",
                "dB",
                10.0 * (1.0 + x * x).log10(),
            );
            let turn = x.atan().to_degrees();
            r.put(
                "phase",
                "Turned there by",
                "°",
                if high { turn } else { -turn },
            );
        }
        r.note("What feeds it must have far less resistance than the resistor, and what follows far more. Otherwise the corner moves.");
    } else {
        let l = a.n("coil") * 1e-6;
        let f0 = 1.0 / (2.0 * PI * (l * c).sqrt());
        let q = a.n("load") * (c / l).sqrt();
        r.put("corner", "Resonance", "Hz", f0);
        r.put("own", "√(L / C)", "Ω", (l / c).sqrt());
        r.judge("q", "Q", "", q, if q > 1.0 { "warn" } else { "good" });
        if q > 1.0 / 2f64.sqrt() {
            // The top of 1 / |H|², at x² = 1 − 1 / 2Q².
            let peak = q / (1.0 - 1.0 / (4.0 * q * q)).sqrt();
            r.put("peak", "Raises, near resonance", "dB", 20.0 * peak.log10());
        }
        if let Some(f) = a.maybe("at") {
            let x = from(f, f0);
            let h = (1.0 - x * x).powi(2) + (x / q).powi(2);
            r.put("loss", "Held back there by", "dB", 10.0 * h.log10());
        }
        if q > 1.0 {
            r.note("With this load it rings: near resonance it makes a signal larger instead of smaller. A resistor in a row with a second, larger capacitor calms it.");
        }
        r.note("The coil and the capacitor are taken as ideal. A real coil has resistance and stops being one above its own resonance, and a ceramic capacitor loses much of its value under voltage.");
    }
    Ok(r)
}

pub const BATTERY: Sum = Sum {
    id: "battery",
    title: "Battery life",
    about: "How long a battery lasts when a device sleeps most of the time, or never.",
    fields: &[
        num("capacity", "Battery", "mAh", 1000.0, 0.1, 1e7),
        num("usable", "Of that, usable", "%", 85.0, 1.0, 100.0)
            .hint("Cold, age and a high current leave less. 85 is a common allowance."),
        num("active", "Current awake", "mA", 50.0, 0.0, 1e6),
        num("sleep", "Current asleep", "mA", 0.01, 0.0, 1e6),
        num("wakes", "Wakes, each hour", "", 60.0, 0.0, 1e7),
        num("awake", "Stays awake for", "s", 1.0, 0.0, 3600.0)
            .hint("3600 with one waking an hour is always on."),
        num("fades", "Loses by itself, each month", "%", 2.0, 0.0, 50.0)
            .hint("About 2 for lithium-ion, 0.1 for lithium coin cells, 0.2 for alkaline."),
    ],
    formulas: &[
        "Mean current = (awake × share awake) + (asleep × share asleep)",
        "Life = capacity × usable / (mean current + what it loses by itself)",
    ],
    sources: &[
        "Plain arithmetic, as in Oregon Embedded's battery life calculator, with the loss by itself put in as a current",
    ],
    run: battery,
};

fn battery(a: &In) -> Result<Answer, String> {
    let share = a.n("wakes") * a.n("awake") / 3600.0;
    if share > 1.0 + 1e-9 {
        return Err("It would be awake for more than the whole hour.".into());
    }
    let awake = a.n("active") * share;
    let mean = awake + a.n("sleep") * (1.0 - share);
    let usable = a.n("capacity") * a.n("usable") / 100.0;
    let fades = a.n("capacity") * a.n("fades") / 100.0 / (365.25 / 12.0 * 24.0);
    let hours = usable / (mean + fades);
    let mut r = Answer::default();
    r.put("mean", "Mean current", "mA", mean);
    r.put("hours", "Lasts", "h", hours);
    r.put("days", "Or", "days", hours / 24.0);
    r.put("years", "Or", "years", hours / 24.0 / 365.25);
    if mean > 0.0 {
        r.put("waking", "Used while awake", "%", awake / mean * 100.0);
    }
    if hours > 24.0 * 365.25 * 10.0 {
        r.note("Ten years is about as long as any battery keeps, whatever it feeds.");
    }
    r.note("A regulator in between draws its own current asleep as well: add it. Small coin cells give far less than their capacity at more than a few milliamps.");
    Ok(r)
}

pub const REGULATOR: Sum = Sum {
    id: "regulator",
    title: "Regulator heat",
    about: "How warm a voltage regulator gets.",
    fields: &[
        pick(
            "kind",
            "Kind",
            "linear",
            &[("linear", "Linear"), ("switching", "Switching")],
        ),
        num("supply", "Voltage in", "V", 5.0, 0.1, 1000.0),
        num("out", "Voltage out", "V", 3.3, 0.1, 1000.0),
        num("amps", "Current out", "A", 0.2, 0.0, 200.0),
        num("own", "Its own current", "mA", 0.0, 0.0, 1000.0).when("kind", &["linear"]),
        num("efficiency", "Efficiency", "%", 90.0, 1.0, 100.0)
            .hint("From its data sheet, at this current.")
            .when("kind", &["switching"]),
        num("theta", "Chip to air", "°C/W", 100.0, 0.1, 2000.0)
            .hint("θJA in the data sheet. Some: SOT-23-5 200, SOIC-8 150, SOT-223 60, with little copper."),
        num("air", "Air round it", "°C", 25.0, -40.0, 150.0),
        num("limit", "Chip may reach", "°C", 125.0, 30.0, 250.0),
    ],
    formulas: &[
        "Linear: P = (in − out) I + in × its own current",
        "Switching: P = out × I (1 / efficiency − 1)",
        "Chip = air + P θJA",
    ],
    sources: &["Texas Instruments SLVA118A, Linear Regulator Design Guide for LDOs"],
    run: regulator,
};

fn regulator(a: &In) -> Result<Answer, String> {
    let (vin, out, amps) = (a.n("supply"), a.n("out"), a.n("amps"));
    let linear = a.w("kind") == "linear";
    let own = a.n("own") / 1000.0 * vin;
    let heat = if linear {
        if vin <= out {
            return Err("A linear regulator needs more voltage in than out.".into());
        }
        (vin - out) * amps + own
    } else {
        out * amps * (100.0 / a.n("efficiency") - 1.0)
    };
    let (air, limit) = (a.n("air"), a.n("limit"));
    let chip = air + heat * a.n("theta");
    let mut r = Answer::default();
    r.put("heat", "Heat it makes", "W", heat);
    let level = match limit - chip {
        d if d < 0.0 => "bad",
        d if d < 15.0 => "warn",
        _ => "good",
    };
    r.judge("chip", "Chip", "°C", chip, level);
    if limit > air && heat > 0.0 {
        r.put(
            "needed",
            "θJA needed, at most",
            "°C/W",
            (limit - air) / heat,
        );
    }
    let given = out * amps;
    if given + heat > 0.0 {
        r.put(
            "efficiency",
            "Efficiency",
            "%",
            given / (given + heat) * 100.0,
        );
    }
    if linear {
        r.note("Check its dropout too: the least that must be left between in and out, from the data sheet.");
    } else {
        r.note("The coil and the diode take a share of this heat, so the chip itself runs somewhat cooler.");
    }
    r.note("θJA is measured on a test board and depends mostly on the copper round the part: it is easily half as much again on a small board. In a closed case, use the air inside it.");
    Ok(r)
}
