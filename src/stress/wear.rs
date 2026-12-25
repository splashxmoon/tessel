//! How often a load that comes and goes is taken, as a low and a high end:
//! two equal bars seldom last equally long.
//!
//! Metals go by Shigley, "Mechanical Engineering Design": a straight line in
//! the logarithms from 0.9 of the tensile strength at a thousand times to the
//! endurance limit, which is lowered for the finish (ka = a Sut^b) and the
//! size (kb = 1.24 d^-0.107), and a mean pull counted by Goodman's line. The
//! limits of like bars scatter by 8% (one standard deviation), and the band
//! takes two either way. The size counts at the low end alone, as a plain
//! pull has no such effect. The stress is the full one at the notch: some
//! materials are kinder than that, none is worse.
//!
//! Prints go by tests, and there are few:
//! - PLA: Ezeh and Susmel, "Fatigue strength of additively manufactured
//!   polylactide (PLA)", Int. J. Fatigue 126 (2019): the highest stress, a
//!   tenth of the strength at 2 million, slope 5.5, for more than 90% of
//!   bars, all through solid. Their high end is Martins and others 2024 (PMC
//!   11243948): 20% of the strength for 525 thousand.
//! - PETG: Martins and others 2024: 60% for 12 to 15 thousand, 45% for 17 to
//!   41 and 30% for 79 to 193.
//! - ASA: Rodrigues and others 2026 (PMC 12845617): 40% for 30 thousand, 30%
//!   for 91 to 123, 25% for more than a million.
//!
//! None of them pulled the layers apart: that is taken to go down with the
//! strength across the layers.
use super::life::endurance;
use super::setup::Repeat;

enum Kind {
    Metal {
        limit: [f64; 2],
        cycles: f64,
        ultimate: f64,
    },
    /// Straight lines through the share of the strength the highest stress
    /// is, and how often: one at the low end, one at the high.
    Print {
        strength: f64,
        line: [(f64, f64, f64); 2],
        most: f64,
    },
}

pub(crate) struct Wear {
    kind: Kind,
    pub factors: Vec<(String, f64)>,
    pub source: String,
    pub careful: Vec<String>,
}

impl Wear {
    /// `thin` is the part's least size, mm, `strength` a print's own.
    pub fn of(name: &str, strength: f64, repeat: &Repeat, thin: f64) -> Result<Wear, String> {
        if !(repeat.low.is_finite() && (-1.0..1.0).contains(&repeat.low)) {
            return Err("What is left of the load in between must be from -1, turned round, to just below 1.".into());
        }
        if !(repeat.times.is_finite() && repeat.times >= 1.0) {
            return Err("How often the load comes must be 1 or more.".into());
        }
        let kind = name.to_lowercase();
        let print = |line: [(f64, f64, f64); 2], most: f64, source: &str| {
            Ok(Wear {
                kind: Kind::Print {
                    strength,
                    line,
                    most,
                },
                factors: Vec::new(),
                source: source.into(),
                careful: vec!["The figures for prints come from a few test bars printed flat. Your filament and printer may well do worse.".into()],
            })
        };
        if kind.contains("pla") && !kind.contains("plate") {
            return print(
                [(0.10, 2e6, 5.5), (0.20, 5.25e5, 5.5)],
                2e6,
                "Ezeh and Susmel 2019, Martins and others 2024",
            );
        }
        if kind.contains("petg") {
            return print(
                [(0.30, 7.9e4, 2.7), (0.30, 1.93e5, 3.7)],
                1e6,
                "Martins and others 2024",
            );
        }
        if kind.contains("asa") {
            return print(
                [(0.30, 9.1e4, 3.9), (0.25, 1e6, 7.5)],
                1e6,
                "Rodrigues and others 2026",
            );
        }
        let m = crate::engineering::material(name)
            .ok_or_else(|| format!("There is no material called \"{name}\"."))?;
        let mut careful = Vec::new();
        let (limit, cycles, ultimate, source) = match (endurance(name), m.ultimate_mpa) {
            (Ok(e), _) => (e.mpa, e.cycles, e.ultimate_mpa, "The material's data sheet"),
            (_, Some(u)) if kind.contains("steel") => {
                careful.push("There is no test of this very steel to and fro here: its limit is taken as half of its tensile strength.".into());
                (
                    0.5 * u.min(1400.0),
                    1e6,
                    u,
                    "Half of the tensile strength, as Shigley has it for steel",
                )
            }
            _ => {
                return Err(format!(
                    "There are no figures for how {} stands up to a load that comes and goes, so how long it lasts cannot be said.",
                    m.name
                ));
            }
        };
        let (a, b) = match repeat.finish.as_str() {
            "polished" => (1.0, 0.0),
            "ground" => (1.58, -0.085),
            "" | "machined" => (4.51, -0.265),
            "rolled" => (57.7, -0.718),
            "cast" => (272.0, -0.995),
            f => {
                return Err(format!(
                    "\"{f}\" is no finish. Use polished, ground, machined, rolled or cast."
                ));
            }
        };
        let finish = (a * ultimate.powf(b)).min(1.0);
        let d = thin.clamp(2.79, 254.0);
        let size = if d <= 51.0 {
            1.24 * d.powf(-0.107)
        } else {
            1.51 * d.powf(-0.157)
        }
        .min(1.0);
        Ok(Wear {
            kind: Kind::Metal {
                limit: [limit * finish * size * 0.84, limit * finish * 1.16],
                cycles,
                ultimate,
            },
            factors: vec![
                ("Finish".into(), finish),
                ("Size, at the low end".into(), size),
                ("Scatter, two standard deviations either way".into(), 0.16),
            ],
            source: format!("{source}. Factors: Shigley, Mechanical Engineering Design"),
            careful,
        })
    }

    /// How often, low and high, for a swing of `amplitude` either way about
    /// `mean`, MPa. None: more often than the figures go.
    pub fn times(&self, amplitude: f64, mean: f64) -> [Option<f64>; 2] {
        match &self.kind {
            Kind::Metal {
                limit,
                cycles,
                ultimate,
            } => limit.map(|limit| {
                let left = 1.0 - mean.max(0.0) / ultimate;
                if left <= 0.0 {
                    return Some(1.0);
                }
                let even = amplitude / left;
                if even <= limit {
                    return None;
                }
                let top = 0.9 * ultimate;
                let slope = (limit / top).ln() / (cycles / 1e3).ln();
                Some((1e3 * (even / top).powf(1.0 / slope)).max(1.0))
            }),
            Kind::Print {
                strength,
                line,
                most,
            } => {
                let share = (amplitude + mean.max(0.0)) / strength;
                line.map(|(at, times, slope)| {
                    let n = times * (share / at).powf(-slope);
                    if share >= 1.0 {
                        Some(1.0)
                    } else if n > *most {
                        None
                    } else {
                        Some(n)
                    }
                })
            }
        }
    }

    /// The end of the figures: past this nobody has looked.
    pub fn known(&self) -> f64 {
        match &self.kind {
            Kind::Metal { cycles, .. } => *cycles,
            Kind::Print { most, .. } => *most,
        }
    }

    /// One number to find the worst spot by: higher wears sooner.
    pub fn bad(&self, amplitude: f64, mean: f64) -> f64 {
        match &self.kind {
            Kind::Metal { ultimate, .. } => amplitude / (1.0 - mean.max(0.0) / ultimate).max(1e-6),
            Kind::Print { .. } => amplitude + mean.max(0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wear(name: &str, finish: &str) -> Wear {
        let repeat = Repeat {
            finish: finish.into(),
            ..Repeat::default()
        };
        Wear::of(name, 50.0, &repeat, 10.0).unwrap()
    }

    #[test]
    fn aluminium_at_its_own_figure_lies_inside_the_band() {
        // 6061-T6 takes 96.5 MPa to and fro 5e8 times, polished.
        let w = wear("6061", "polished");
        let [low, high] = w.times(96.5, 0.0);
        assert!(low.unwrap() < 5e8 && high.is_none());
        // Worse with a rough skin, and with a pull that stays on.
        let more = wear("6061", "rolled").times(120.0, 0.0)[0].unwrap();
        assert!(more <= w.times(120.0, 0.0)[0].unwrap());
        assert!(w.times(120.0, 60.0)[0] < w.times(120.0, 0.0)[0]);
        // A press that stays on earns nothing.
        assert_eq!(w.times(120.0, -60.0), w.times(120.0, 0.0));
    }

    #[test]
    fn pla_follows_the_published_curve() {
        // Ezeh and Susmel: 0.26 of the strength at 1e4 and 0.17 at 1e5.
        let w = wear("PLA", "");
        for (share, times) in [(0.26, 1e4), (0.17, 1e5)] {
            let got = w.times(share * 25.0, share * 25.0)[0].unwrap();
            assert!((got / times).ln().abs() < 0.25, "{got} not {times}");
        }
        assert!(Wear::of("ABS", 40.0, &Repeat::default(), 5.0).is_err());
    }

    #[test]
    fn odd_asks_are_refused() {
        let low = Repeat {
            low: 1.0,
            ..Repeat::default()
        };
        assert!(Wear::of("PLA", 50.0, &low, 5.0).is_err());
        let finish = Repeat {
            finish: "shiny".into(),
            ..Repeat::default()
        };
        assert!(Wear::of("6061", 50.0, &finish, 5.0).is_err());
    }
}
