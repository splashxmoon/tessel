//! Copper on a board: how wide a track has to be, what a track or a plated
//! hole loses, and the same for a wire.
use super::{Answer, In, Sum, maybe, num, pick};
use std::f64::consts::PI;

/// Annealed copper at 20 °C, Ω m, and how much of that it gains a degree.
const RHO: f64 = 1.7241e-8;
const GAIN: f64 = 0.00393;
/// Copper's conductivity, W/(m K).
const CONDUCTS: f64 = 390.0;
/// Square millimetres in a square mil.
const MIL2: f64 = 0.0254 * 0.0254;

/// Ω of a copper bar: length in mm, section in mm2, at a temperature.
fn ohms(length: f64, section: f64, celsius: f64) -> f64 {
    RHO * (1.0 + GAIN * (celsius - 20.0)) * length / section * 1e3
}
fn k(outside: bool) -> f64 {
    if outside { 0.048 } else { 0.024 }
}
/// IPC-2221: the section in mm2 that gets `rise` warmer with this current.
pub(super) fn section(amps: f64, rise: f64, outside: bool) -> f64 {
    (amps / (k(outside) * rise.powf(0.44))).powf(1.0 / 0.725) * MIL2
}
/// The other way round: how much warmer it gets.
pub(super) fn warmer(amps: f64, section: f64, outside: bool) -> f64 {
    (amps / (k(outside) * (section / MIL2).powf(0.725))).powf(1.0 / 0.44)
}

pub const TRACK: Sum = Sum {
    id: "track",
    title: "Track width",
    about: "How wide a copper track must be for its current, and what it loses on the way.",
    fields: &[
        num("amps", "Current", "A", 1.0, 0.001, 200.0),
        num("rise", "May get warmer by", "°C", 10.0, 1.0, 100.0),
        pick(
            "where",
            "Layer",
            "outside",
            &[
                ("outside", "Outside, in the air"),
                ("inside", "Inside the board"),
            ],
        ),
        num("copper", "Copper thickness", "mm", 0.035, 0.005, 0.5)
            .hint("0.035 mm is 1 oz. Inner layers are often 0.0175."),
        num("length", "Length", "mm", 50.0, 0.1, 10_000.0),
        maybe(
            "width",
            "Width",
            "mm",
            0.02,
            200.0,
            "Left out, the narrowest that will do is used.",
        ),
        num("air", "Air round it", "°C", 25.0, -40.0, 120.0),
    ],
    formulas: &[
        "I = k ΔT^0.44 A^0.725, A in square mils; k = 0.048 outside, 0.024 inside",
        "R = ρ L / A, ρ = 1.724 × 10⁻⁸ Ω m at 20 °C and 0.393 % more for each degree",
    ],
    sources: &[
        "IPC-2221, Generic Standard on Printed Board Design, section 6.2",
        "Copper: IEC 60028, 100 % IACS",
    ],
    run: track,
};

fn track(a: &In) -> Result<Answer, String> {
    let (amps, rise, thick) = (a.n("amps"), a.n("rise"), a.n("copper"));
    let outside = a.w("where") == "outside";
    let least = section(amps, rise, outside) / thick;
    let wide = a.maybe("width").unwrap_or(least);
    let warm = warmer(amps, wide * thick, outside);
    let mut r = Answer::default();
    // The chart behind the formula ends here.
    let beyond = if amps > 35.0 {
        "the chart behind the formula ends at 35 A"
    } else if least > 10.16 {
        "the chart behind the formula ends at a track 10 mm wide. Use thicker copper, more layers or a bar"
    } else {
        ""
    };
    if beyond.is_empty() {
        r.put("least", "Width needed", "mm", least);
    } else {
        r.hold("least", "Width needed", "mm", beyond);
    }
    if a.maybe("width").is_some() {
        if warm > 100.0 || amps > 35.0 || wide > 10.16 {
            r.hold(
                "warmer",
                "Gets warmer by",
                "°C",
                "it is past what the chart behind the formula covers: 35 A, 10 mm and 100 °C",
            );
        } else {
            let level = if warm > rise * 1.001 { "bad" } else { "good" };
            r.judge("warmer", "Gets warmer by", "°C", warm, level);
        }
    }
    if a.maybe("width").is_none() && !beyond.is_empty() {
        return Ok(r);
    }
    let hot = a.n("air") + warm.min(100.0);
    let all = ohms(a.n("length"), wide * thick, hot);
    r.put("resistance", "Resistance, warm", "mΩ", all * 1e3);
    r.put("drop", "Voltage lost", "mV", all * amps * 1e3);
    r.put("loss", "Heat it makes", "W", all * amps * amps);
    r.note("IPC-2221 goes back to a chart from the 1950s. It takes a track inside the board to carry half as much as one outside, which was a guess.");
    r.note("IPC-2152 (2009) was measured anew and has charts, no formula. It finds that tracks inside run about as cool as those outside, so inside this asks for more copper than is needed. Outside, on a thin board or one without a copper plane, IPC-2152 asks for somewhat more than this; a plane close by lets a track carry more.");
    r.note("It is for one track on its own. Tracks side by side, or a warm part near by, make it warmer. Etching takes away some width too.");
    Ok(r)
}

pub const VIA: Sum = Sum {
    id: "via",
    title: "Plated hole",
    about: "What the copper wall of a via lets through: current and heat.",
    fields: &[
        num("amps", "Current, all together", "A", 1.0, 0.0, 200.0),
        num("drill", "Hole as drilled", "mm", 0.3, 0.05, 10.0),
        num("plating", "Copper on its wall", "mm", 0.025, 0.005, 0.2)
            .hint("Shops promise 0.018 to 0.025 mm."),
        num("length", "Length", "mm", 1.6, 0.05, 10.0)
            .hint("From layer to layer; the board's thickness from front to back."),
        num("count", "Vias side by side", "", 1.0, 1.0, 1000.0),
        num("rise", "May get warmer by", "°C", 10.0, 1.0, 100.0),
    ],
    formulas: &[
        "A = π (drill − plating) plating",
        "R = ρ L / A;  thermal resistance = L / (k A), k = 390 W/(m K)",
        "Current for that warming: I = 0.024 ΔT^0.44 A^0.725, A in square mils",
    ],
    sources: &[
        "Section and resistance: plain geometry, as in the Pulsonix via calculator",
        "IPC-2221, section 6.2, with the figure for inner tracks",
    ],
    run: via,
};

fn via(a: &In) -> Result<Answer, String> {
    let (drill, wall, long, n) = (a.n("drill"), a.n("plating"), a.n("length"), a.n("count"));
    if n.fract() != 0.0 {
        return Err("Vias come in whole numbers.".into());
    }
    if wall * 2.0 >= drill {
        return Err("The copper would fill the hole. Give the hole as it is drilled.".into());
    }
    let area = PI * (drill - wall) * wall;
    let amps = a.n("amps");
    let one = ohms(long, area, 20.0);
    let most = k(false) * a.n("rise").powf(0.44) * (area / MIL2).powf(0.725) * n;
    let mut r = Answer::default();
    r.judge(
        "most",
        "Carries, for that warming",
        "A",
        most,
        if amps > most { "bad" } else { "good" },
    );
    r.put("resistance", "Resistance", "mΩ", one / n * 1e3);
    r.put("drop", "Voltage lost", "mV", one / n * amps * 1e3);
    r.put(
        "thermal",
        "Thermal resistance",
        "°C/W",
        long * 1e3 / (CONDUCTS * area) / n,
    );
    r.note("The current is the formula for a track inside the board, used on the wall of the hole. IPC gives none for vias, and the copper at both ends cools a short one, so it usually carries more.");
    r.note("Several vias do not share evenly: those nearest the current take most of it. Solder or copper filling is not counted. The resistance is at 20 °C.");
    Ok(r)
}

pub const WIRE: Sum = Sum {
    id: "wire",
    title: "Wire",
    about: "The size of a wire, and what a run of it loses.",
    fields: &[
        pick(
            "by",
            "Size given as",
            "awg",
            &[("awg", "AWG number"), ("area", "Section in mm²")],
        ),
        num("awg", "AWG", "", 24.0, -3.0, 40.0)
            .hint("0 is 1/0, -1 is 2/0, -2 is 3/0 and -3 is 4/0.")
            .when("by", &["awg"]),
        num("area", "Section", "mm²", 0.25, 0.001, 200.0).when("by", &["area"]),
        num("amps", "Current", "A", 1.0, 0.0, 500.0),
        num("length", "Length, one way", "mm", 1000.0, 1.0, 1e6),
        pick(
            "back",
            "Current comes back",
            "wire",
            &[
                ("wire", "Through a second wire like it"),
                ("other", "Another way"),
            ],
        ),
        num("volts", "Voltage at the start", "V", 5.0, 0.1, 1000.0),
        num(
            "celsius",
            "Temperature of the wire",
            "°C",
            20.0,
            -40.0,
            200.0,
        ),
    ],
    formulas: &[
        "d = 0.127 mm × 92^((36 − AWG) / 39)",
        "R = ρ L / A, ρ = 1.724 × 10⁻⁸ Ω m at 20 °C and 0.393 % more for each degree",
    ],
    sources: &[
        "ASTM B258, standard diameters of round wire",
        "Copper: IEC 60028, 100 % IACS",
    ],
    run: wire,
};

fn wire(a: &In) -> Result<Answer, String> {
    let awg = a.n("awg");
    let area = if a.w("by") == "awg" {
        if awg.fract() != 0.0 {
            return Err("AWG sizes are whole numbers.".into());
        }
        PI / 4.0 * (0.127 * 92f64.powf((36.0 - awg) / 39.0)).powi(2)
    } else {
        a.n("area")
    };
    let mut r = Answer::default();
    let d = (4.0 * area / PI).sqrt();
    r.put("diameter", "Diameter of the copper", "mm", d);
    r.put("section", "Section", "mm²", area);
    if a.w("by") == "area" {
        // The next size up, so that the copper is never less than asked for.
        let n = 36.0 - 39.0 * (d / 0.127).ln() / 92f64.ln();
        r.put("size", "AWG that has at least that", "", (n + 1e-6).floor());
    }
    let each = ohms(1000.0, area, a.n("celsius"));
    r.put("each", "Resistance of a metre", "mΩ", each * 1e3);
    let ways = if a.w("back") == "wire" { 2.0 } else { 1.0 };
    let lost = each * a.n("length") / 1000.0 * ways * a.n("amps");
    let share = lost / a.n("volts") * 100.0;
    r.put("drop", "Voltage lost", "V", lost);
    let level = match share {
        s if s > 10.0 => "bad",
        s if s > 3.0 => "warn",
        _ => "good",
    };
    r.judge("share", "Of the voltage", "%", share, level);
    r.put(
        "density",
        "Current for its section",
        "A/mm²",
        a.n("amps") / area,
    );
    r.hold("most", "Most current", "A", "it depends on the insulation, on how many wires lie together and on the rules where it is used. Take it from the maker's table, or from the wiring code for mains");
    r.note("For a solid copper wire. A stranded one of the same AWG has nearly the same copper and up to a few percent more resistance.");
    Ok(r)
}
