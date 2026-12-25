//! A heat sink with upright flat fins in still air.
use super::{Answer, In, Sum, num, stuff};

pub const SINK: Sum = Sum {
    id: "heatsink",
    title: "Heat sink",
    about: "How warm a finned heat sink gets in still air.",
    fields: &[
        num("watts", "Heat to get rid of", "W", 10.0, 0.001, 1e5),
        num("air", "Air round it", "°C", 25.0, -40.0, 120.0),
        num(
            "tall",
            "Fins, along the rising air",
            "mm",
            100.0,
            5.0,
            2000.0,
        )
        .hint("The fins must stand upright, so that the air can rise between them."),
        num("across", "Width over all fins", "mm", 100.0, 3.0, 5000.0),
        num("deep", "How far the fins stand out", "mm", 25.0, 0.5, 500.0),
        num("thick", "Thickness of a fin", "mm", 1.5, 0.05, 50.0),
        num("fins", "Fins", "", 11.0, 2.0, 2000.0),
        stuff("material", "Material", "6061-T6 aluminium"),
    ],
    formulas: &[
        "Nu = (576 / (Ra S/L)² + 2.873 / √(Ra S/L))^−½, on the gap S between the fins",
        "Ra = g β ΔT S³ Pr / ν²",
        "Fin efficiency = tanh(m H) / (m H), m = √(2 h / (k t))",
        "Best gap = 2.714 L / Ra_L^¼, where one gap takes away the most",
    ],
    sources: &[
        "Bar-Cohen and Rohsenow, Journal of Heat Transfer 106, 1984",
        "Cengel, Heat and Mass Transfer, section 9-5",
        "Air: US Standard Atmosphere 1976, at sea level",
    ],
    run: sink,
};

/// Dry air at sea level: conductivity W/(m K), kinematic viscosity m2/s, Pr.
pub(super) fn air(celsius: f64) -> (f64, f64, f64) {
    let t = celsius + 273.15;
    let k = 2.646_38e-3 * t.powf(1.5) / (t + 245.4 * 10f64.powf(-12.0 / t));
    let mu = 1.458e-6 * t.powf(1.5) / (t + 110.4);
    let density = 101_325.0 / (287.05 * t);
    (k, mu / density, mu * 1007.0 / k)
}
/// Rayleigh's number on a length in metres.
fn rayleigh(base: f64, still: f64, size: f64) -> f64 {
    let mean = (base + still) / 2.0;
    let (_, nu, pr) = air(mean);
    9.81 / (mean + 273.15) * (base - still) * size.powi(3) / (nu * nu) * pr
}
/// The film between fins `gap` apart and `long` high, W/(m2 K); all in metres.
pub(super) fn film(base: f64, still: f64, gap: f64, long: f64) -> f64 {
    let x = rayleigh(base, still, gap) * gap / long;
    let nu = (576.0 / (x * x) + 2.873 / x.sqrt()).powf(-0.5);
    nu * air((base + still) / 2.0).0 / gap
}
/// The gap that takes away the most heat, m.
pub(super) fn best_gap(base: f64, still: f64, long: f64) -> f64 {
    2.714 * long / rayleigh(base, still, long).powf(0.25)
}

fn sink(a: &In) -> Result<Answer, String> {
    let m = a.stuff("material")?;
    let k = m.heat.conductivity.ok_or_else(|| {
        format!(
            "The library has no figure for how well {} conducts heat.",
            m.name
        )
    })?;
    let (long, wide, deep, thick) = (
        a.n("tall") / 1000.0,
        a.n("across") / 1000.0,
        a.n("deep") / 1000.0,
        a.n("thick") / 1000.0,
    );
    let n = a.n("fins");
    if n.fract() != 0.0 {
        return Err("Fins come in whole numbers.".into());
    }
    let gap = (wide - n * thick) / (n - 1.0);
    if gap <= 1e-4 {
        return Err("The fins leave no gap for the air. Use fewer or thinner ones.".into());
    }
    let still = a.n("air");
    // The heat it gives off with its base this warm.
    let gives = |base: f64| {
        let h = film(base, still, gap, long);
        let x = (2.0 * h / (k * thick)).sqrt() * deep;
        let share = x.tanh() / x;
        let area = share * 2.0 * n * long * deep + (n - 1.0) * gap * long;
        (h * area * (base - still), h, share)
    };
    let (mut lo, mut hi) = (still + 1e-6, still + 1000.0);
    for _ in 0..80 {
        let mid = (lo + hi) / 2.0;
        if gives(mid).0 < a.n("watts") {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let base = (lo + hi) / 2.0;
    let mut r = Answer::default();
    // Air's figures and the formula are for modest rises.
    if base > still + 200.0 {
        let why = "it would get more than 200 °C warmer than the air, past what the formula is for. It is much too small";
        r.hold("base", "Base", "°C", why);
        r.hold("resistance", "Thermal resistance", "°C/W", why);
    } else {
        let (_, h, share) = gives(base);
        let best = best_gap(base, still, long);
        r.put("base", "Base", "°C", base);
        r.put(
            "resistance",
            "Thermal resistance",
            "°C/W",
            (base - still) / a.n("watts"),
        );
        r.put("film", "Film of air", "W/(m² K)", h);
        r.put("efficiency", "Fin efficiency", "%", share * 100.0);
        r.put("gap", "Gap between fins", "mm", gap * 1000.0);
        r.put("best_gap", "Best gap at this heat", "mm", best * 1000.0);
        r.put(
            "best_fins",
            "Fins with that gap",
            "",
            ((wide + best) / (thick + best)).floor(),
        );
        r.note("It leaves out what the sink glows, so a dark one runs somewhat cooler. The base is taken as equally warm all over.");
        r.note(
            "Air films are easily a fifth out. Lying flat, in a box or near a wall it gets warmer.",
        );
    }
    Ok(r)
}
