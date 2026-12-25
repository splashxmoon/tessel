//! Trying many versions of one design: which sizes may change, what should be
//! small or large, and which goals must be met. Every version is built and
//! tested; the best ones are kept with what they trade against each other.
//!
//! The method is efficient global optimization: test a well spread set first
//! (a Latin hypercube: McKay, Beckman and Conover, Technometrics 21, 1979),
//! fit a smooth guess through the answers (`guess`), and test next where that
//! guess promises the most gain, counting how unsure it is (Jones, Schonlau
//! and Welch, "Efficient Global Optimization of Expensive Black-Box
//! Functions", Journal of Global Optimization 13, 1998). A goal weighs in by
//! the chance that it is met (Schonlau, Welch and Jones, 1998). With two aims
//! the gain is the area won on the chart of one against the other (expected
//! hypervolume improvement: Emmerich, Giannakoglou and Naujoks, IEEE
//! Transactions on Evolutionary Computation 10, 2006). It is known for
//! needing few runs, which is what counts when one takes up to a minute.
//!
//! `next` leans on nothing but the versions so far, so a search that was
//! stopped goes on exactly as if it had not been.
use crate::script::{self, Model, Param};
use crate::{engineering, goals, mesh::Mesh, print, simulate, stress, stressdata};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[path = "explore/guess.rs"]
mod guess;
use guess::{Guess, gain, log_chance};

/// What can be asked to be small or large, or kept within a limit: its name,
/// its unit, and how it is said.
pub const FIGURES: [(&str, &str, &str); 6] = [
    ("weight", "g", "weight"),
    ("stress", "MPa", "highest stress"),
    ("bend", "mm", "bend"),
    ("safety", "", "safety factor"),
    ("temperature", "°C", "highest temperature"),
    ("cost", "$", "material cost"),
];
const STRESSED: [&str; 3] = ["stress", "bend", "safety"];

/// A size that may change. Without its own limits it takes the script's.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Size {
    pub name: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
}
/// A figure to make small, or large.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Aim {
    pub what: String,
    pub large: bool,
}
/// A figure that must stay within a limit.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Goal {
    pub what: String,
    pub most: Option<f64>,
    pub least: Option<f64>,
}

/// What to search for. The window and the agents send the same thing.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ask {
    pub sizes: Vec<Size>,
    /// One, or two to see what they cost each other.
    pub aims: Vec<Aim>,
    pub goals: Vec<Goal>,
    /// How each version is held and pushed, as the stress check takes it.
    pub stress: Option<Value>,
    /// What warms and cools it, as the heat test takes it.
    pub heat: Option<Value>,
    /// Whether the goals in the script are checked for each version too. Left
    /// out, they are.
    pub script_goals: Option<bool>,
    /// Stop after this many versions or minutes, whichever is first.
    pub runs: Option<usize>,
    pub minutes: Option<f64>,
}

/// A size as it is searched.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub whole: bool,
    /// Where the design stood when the search began.
    pub now: f64,
}

/// How one goal came out. None when it is not known, which never counts as
/// met. With a value and its limit the search learns how near it was.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Met {
    pub name: String,
    pub met: Option<bool>,
    pub value: Option<f64>,
    pub most: Option<f64>,
    pub least: Option<f64>,
    /// From the script's goal() lines.
    #[serde(default)]
    pub script: bool,
    /// Met, but nearer to its limit than the test can tell.
    #[serde(default)]
    pub close: bool,
    /// Its test takes too long to run for every version, so nobody knows. It
    /// does not count against a version, and is told with every one.
    #[serde(default)]
    pub skipped: bool,
    #[serde(default)]
    pub why: String,
}
/// What the tests say of one version.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Judged {
    /// By name, as in `FIGURES`. One that is not known is left out.
    pub figures: BTreeMap<String, f64>,
    /// Why some are not known, each "name: why" or "name, name: why".
    pub withheld: Vec<String>,
    pub goals: Vec<Met>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Version {
    /// In the order of the search's sizes.
    pub sizes: Vec<f64>,
    #[serde(flatten)]
    pub judged: Judged,
    /// Why it could not be built.
    pub error: Option<String>,
    pub seconds: f64,
    /// The same tests in full, once it was chosen: these goals count then.
    #[serde(default)]
    pub checked: Option<Judged>,
}

/// A search, whole: what was asked and every version so far.
#[derive(Clone, Serialize, Deserialize)]
pub struct Search {
    /// When it began, in milliseconds, which is also its file's name.
    pub id: String,
    pub script: String,
    /// The material chosen for printing, for parts that do not say theirs.
    pub printing: String,
    pub ask: Ask,
    pub sizes: Vec<Span>,
    pub versions: Vec<Version>,
    /// The best, by their places in `versions`: one for one aim, and for two
    /// every version that no other beats in both, by the first aim.
    pub best: Vec<usize>,
    /// How long it has been at work.
    pub seconds: f64,
    /// Why it ended, when that was not the budget.
    pub ended: Option<String>,
}

// ---------------------------------------------------------------- the search

/// Numbers that look random and are the same each time.
struct Dice(u64);
impl Dice {
    /// From 0 up to 1 (splitmix64).
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Around nought, one wide.
    fn bell(&mut self) -> f64 {
        let (a, b) = (1.0 - self.roll(), self.roll());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    }
}

impl Span {
    /// Steps worth telling apart: about a thousandth of the range, and no
    /// finer than the script is written.
    fn step(&self) -> f64 {
        if self.whole {
            return 1.0;
        }
        let raw = ((self.max - self.min) / 1000.0).max(1e-3);
        let ten = 10f64.powf(raw.log10().floor());
        let k = [1.0, 2.0, 5.0, 10.0];
        ten * k
            .into_iter()
            .find(|k| k * ten >= raw * 0.999)
            .unwrap_or(10.0)
    }
    /// The size at `t` of the way from the least to the most, on a step.
    fn size(&self, t: f64) -> f64 {
        let v = self.min + t.clamp(0.0, 1.0) * (self.max - self.min);
        let v = (v / self.step()).round() * self.step();
        // As written with three decimals, so it is the same size everywhere.
        let v = (v * 1000.0).round() / 1000.0;
        v.clamp(self.min, self.max)
    }
    fn share(&self, v: f64) -> f64 {
        (v - self.min) / (self.max - self.min)
    }
    /// How many sizes there are to choose from.
    fn count(&self) -> f64 {
        ((self.max - self.min) / self.step()).floor() + 1.0
    }
}
fn placed(space: &[Span], sizes: &[f64]) -> Vec<f64> {
    space.iter().zip(sizes).map(|(s, v)| s.share(*v)).collect()
}
fn far(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum()
}

/// `n` places that cover the box: every size takes each of its n steps once,
/// and of many such sets the one whose nearest two are furthest apart.
fn cover(d: usize, n: usize) -> Vec<Vec<f64>> {
    let mut dice = Dice(7);
    let mut best = (-1.0, Vec::new());
    for _ in 0..300 {
        let mut set = vec![vec![0.0; d]; n];
        for k in 0..d {
            let mut order: Vec<usize> = (0..n).collect();
            for i in (1..n).rev() {
                order.swap(i, (dice.roll() * (i + 1) as f64) as usize);
            }
            for (p, o) in set.iter_mut().zip(order) {
                p[k] = (o as f64 + 0.5) / n as f64;
            }
        }
        let near = (0..n)
            .flat_map(|i| (0..i).map(move |j| (i, j)))
            .map(|(i, j)| far(&set[i], &set[j]))
            .fold(f64::MAX, f64::min);
        if near > best.0 {
            best = (near, set);
        }
    }
    best.1
}

impl Version {
    /// An aim's figure, turned so that less is better.
    fn cost(&self, a: &Aim) -> Option<f64> {
        let v = self.judged.figures.get(&a.what)?;
        Some(if a.large { -v } else { *v })
    }
    /// Every aim is known.
    fn known(&self, aims: &[Aim]) -> bool {
        self.error.is_none() && aims.iter().all(|a| self.cost(a).is_some())
    }
    /// It was built, every aim is known and every goal is known to be met.
    pub fn good(&self, aims: &[Aim]) -> bool {
        self.known(aims)
            && self
                .goals()
                .iter()
                .all(|g| g.met == Some(true) || g.skipped)
    }
    /// Its goals, from the check in full where there was one.
    pub fn goals(&self) -> &[Met] {
        &self.checked.as_ref().unwrap_or(&self.judged).goals
    }
}

/// The best versions, by their places in the list: the one that does best on
/// the only aim, or all that no other beats in both, by the first aim.
pub fn best(aims: &[Aim], tried: &[Version]) -> Vec<usize> {
    let costs = |v: &Version| -> Vec<f64> { aims.iter().filter_map(|a| v.cost(a)).collect() };
    let good: Vec<(usize, Vec<f64>)> = (tried.iter().enumerate())
        .filter(|(_, v)| v.good(aims))
        .map(|(i, v)| (i, costs(v)))
        .collect();
    let beaten = |i: usize, c: &[f64]| {
        good.iter().any(|(j, o)| {
            let as_good = o.iter().zip(c).all(|(o, c)| o <= c);
            // Of two that are the same, the first stays.
            as_good && (o != c || *j < i)
        })
    };
    let mut l: Vec<&(usize, Vec<f64>)> = good.iter().filter(|(i, c)| !beaten(*i, c)).collect();
    l.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    l.into_iter().map(|v| v.0).collect()
}

/// The most versions a guess is fitted through; its cost grows steeply.
const MOST_FITTED: usize = 160;

/// One figure over all sizes, as far as the versions tell.
struct Curve {
    guess: Guess,
    middle: f64,
    width: f64,
    /// Fitted to the logarithm: weights and stresses go with powers of sizes.
    log: bool,
}
impl Curve {
    fn new(at: &[Vec<f64>], y: &[f64], log: bool) -> Option<Curve> {
        let y: Vec<f64> = y.iter().map(|v| if log { v.ln() } else { *v }).collect();
        let n = y.len() as f64;
        let middle = y.iter().sum::<f64>() / n;
        let width = (y.iter().map(|v| (v - middle).powi(2)).sum::<f64>() / n).sqrt();
        let width = width.max(1e-9 * middle.abs().max(1.0));
        let flat: Vec<f64> = y.iter().map(|v| (v - middle) / width).collect();
        Some(Curve {
            guess: Guess::new(at, &flat)?,
            middle,
            width,
            log,
        })
    }
    fn at(&self, p: &[f64]) -> (f64, f64) {
        let (m, s) = self.guess.at(p);
        (self.middle + m * self.width, s * self.width)
    }
    /// The log of the chance to be at most, or at least, `limit`.
    fn within(&self, p: &[f64], limit: f64, least: bool) -> f64 {
        let (m, s) = self.at(p);
        let limit = if self.log { limit.ln() } else { limit };
        let z = (limit - m) / s;
        log_chance(if least { -z } else { z }.clamp(-1e6, 1e6))
    }
}

enum Rule {
    Limit(Curve, Option<f64>, Option<f64>),
    /// Only known to be so or not: a curve from 0 to 1.
    Yes(Curve),
}
impl Rule {
    fn chance(&self, p: &[f64]) -> f64 {
        match self {
            Rule::Limit(c, most, least) => {
                most.map_or(0.0, |v| c.within(p, v, false))
                    + least.map_or(0.0, |v| c.within(p, v, true))
            }
            Rule::Yes(c) => {
                let l = c.within(p, 0.5, true);
                // A large gain at hardly any chance would be tried over and
                // over where versions fail. Below one in ten it is left be.
                if l < 0.1f64.ln() { l - 100.0 } else { l }
            }
        }
    }
}

/// What the versions so far say of all the others.
struct Sense {
    aims: Vec<Curve>,
    rules: Vec<Rule>,
    /// The costs of the best versions as the curves have them, by the first.
    front: Vec<Vec<f64>>,
    /// Beyond this nothing is won.
    edge: Vec<f64>,
    /// A gain too small to be worth a test.
    little: f64,
}

/// Whether a goal can be followed as a number, and as its logarithm.
fn numbers(goals: &[(usize, &Met)]) -> Option<bool> {
    let limits: Vec<f64> = goals
        .iter()
        .flat_map(|g| g.1.most.into_iter().chain(g.1.least))
        .collect();
    let steady = goals
        .windows(2)
        .all(|w| (w[0].1.most, w[0].1.least) == (w[1].1.most, w[1].1.least));
    (goals.len() >= 3 && !limits.is_empty() && steady)
        .then(|| limits.iter().all(|v| *v > 0.0) && goals.iter().all(|g| g.1.value > Some(0.0)))
}

impl Sense {
    fn new(space: &[Span], aims: &[Aim], tried: &[Version]) -> Option<Sense> {
        let first = best(aims, tried);
        let at: Vec<Vec<f64>> = tried.iter().map(|v| placed(space, &v.sizes)).collect();
        // All of a long night does not fit: half are the nearest to the best,
        // half are spread evenly over the rest.
        let mut use_ = vec![true; tried.len()];
        if tried.len() > MOST_FITTED {
            let near = |i: usize| {
                first
                    .iter()
                    .map(|b| far(&at[i], &at[*b]))
                    .fold(f64::MAX, f64::min)
            };
            let mut order: Vec<usize> = (0..tried.len()).collect();
            order.sort_by(|a, b| near(*a).total_cmp(&near(*b)));
            let rest = tried.len() - MOST_FITTED / 2;
            for (k, i) in order.iter().enumerate().skip(MOST_FITTED / 2) {
                let k = k - MOST_FITTED / 2;
                let half = MOST_FITTED / 2;
                use_[*i] = (k + 1) * half / rest > k * half / rest;
            }
        }
        let of = |l: &[usize]| -> Vec<Vec<f64>> { l.iter().map(|i| at[*i].clone()).collect() };
        let used: Vec<usize> = (0..tried.len()).filter(|i| use_[*i]).collect();
        let known: Vec<usize> = used
            .iter()
            .copied()
            .filter(|i| tried[*i].known(aims))
            .collect();
        if known.len() < 3 {
            return None;
        }
        let logs: Vec<bool> = (aims.iter())
            .map(|a| {
                tried
                    .iter()
                    .all(|v| v.judged.figures.get(&a.what).is_none_or(|f| *f > 0.0))
            })
            .collect();
        let curves: Vec<Option<Curve>> = (aims.par_iter().zip(&logs))
            .map(|(a, log)| {
                let y: Vec<f64> = known
                    .iter()
                    .map(|i| tried[*i].judged.figures[&a.what])
                    .collect();
                Curve::new(&of(&known), &y, *log)
            })
            .collect();
        let curves: Vec<Curve> = curves.into_iter().collect::<Option<_>>()?;

        let mut names: Vec<&str> = Vec::new();
        for g in (tried.iter().flat_map(|v| &v.judged.goals)).filter(|g| !g.skipped) {
            if !names.contains(&g.name.as_str()) {
                names.push(&g.name);
            }
        }
        let mut rules: Vec<Rule> = (names.par_iter())
            .filter_map(|n| {
                let told: Vec<(usize, &Met)> = (used.iter())
                    .filter_map(|i| {
                        Some((*i, tried[*i].judged.goals.iter().find(|g| g.name == *n)?))
                    })
                    .collect();
                let valued: Vec<_> = told
                    .iter()
                    .filter(|g| g.1.value.is_some())
                    .copied()
                    .collect();
                if let Some(log) = numbers(&valued) {
                    let (l, y): (Vec<_>, Vec<_>) = valued
                        .iter()
                        .map(|g| (g.0, g.1.value.unwrap_or_default()))
                        .unzip();
                    let c = Curve::new(&of(&l), &y, log)?;
                    return Some(Rule::Limit(c, valued[0].1.most, valued[0].1.least));
                }
                let (l, y): (Vec<_>, Vec<_>) = (told.iter())
                    .filter_map(|g| Some((g.0, f64::from(u8::from(g.1.met?)))))
                    .unzip();
                (y.contains(&0.0) && y.contains(&1.0))
                    .then(|| Curve::new(&of(&l), &y, false).map(Rule::Yes))
                    .flatten()
            })
            .collect();
        // Where versions do not build, or their tests give no answer.
        let answered = |v: &Version| {
            v.known(aims) && v.judged.goals.iter().all(|g| g.met.is_some() || g.skipped)
        };
        let y: Vec<f64> = used
            .iter()
            .map(|i| f64::from(u8::from(answered(&tried[*i]))))
            .collect();
        if y.contains(&0.0) && y.contains(&1.0) {
            rules.extend(Curve::new(&of(&used), &y, false).map(Rule::Yes));
        }

        let cost = |i: usize| -> Vec<f64> {
            (aims.iter().zip(&logs))
                .map(|(a, log)| {
                    let v = tried[i].judged.figures[&a.what];
                    let v = if *log { v.ln() } else { v };
                    if a.large { -v } else { v }
                })
                .collect()
        };
        let good: Vec<Vec<f64>> = (0..tried.len())
            .filter(|i| tried[*i].good(aims))
            .map(cost)
            .collect();
        let (mut edge, mut little) = (Vec::new(), 1e-4);
        for k in 0..aims.len() {
            let (lo, hi) = good
                .iter()
                .fold((f64::MAX, f64::MIN), |(l, h), c| (l.min(c[k]), h.max(c[k])));
            let wide = if hi > lo { hi - lo } else { curves[k].width };
            edge.push(hi + 0.1 * wide);
            little *= wide.min(1.0);
        }
        Some(Sense {
            aims: curves,
            rules,
            front: first.into_iter().map(cost).collect(),
            edge,
            little,
        })
    }

    /// The log of the chance that a version is built, tested and meets all.
    fn chance(&self, p: &[f64]) -> f64 {
        self.rules.iter().map(|r| r.chance(p)).sum()
    }
    fn costs(&self, aims: &[Aim], p: &[f64]) -> Vec<(f64, f64)> {
        (self.aims.iter().zip(aims))
            .map(|(c, a)| {
                let (m, s) = c.at(p);
                (if a.large { -m } else { m }, s)
            })
            .collect()
    }
    /// What a version there is expected to win over the best so far.
    fn gain(&self, aims: &[Aim], p: &[f64]) -> f64 {
        let c = self.costs(aims, p);
        let (x, sx) = c[0];
        let Some(&(y, sy)) = c.get(1) else {
            return gain(self.front[0][0], x, sx);
        };
        // The room under the steps of the front, one strip at a time.
        let n = self.front.len();
        (0..=n)
            .map(|i| {
                let from = if i == 0 {
                    0.0
                } else {
                    gain(self.front[i - 1][0], x, sx)
                };
                let to = gain(
                    if i == n {
                        self.edge[0]
                    } else {
                        self.front[i][0]
                    },
                    x,
                    sx,
                );
                let top = if i == 0 {
                    self.edge[1]
                } else {
                    self.front[i - 1][1]
                };
                (to - from).max(0.0) * gain(top, y, sy)
            })
            .sum()
    }
}

/// Which version to test next: the sizes, in the order of `space`. None when
/// every one there is has been tested. The first in the list of the tried
/// ones is meant to be the design as it is.
pub fn next(space: &[Span], aims: &[Aim], tried: &[Version]) -> Option<Vec<f64>> {
    let d = space.len();
    let sized = |p: &[f64]| -> Vec<f64> { space.iter().zip(p).map(|(s, t)| s.size(*t)).collect() };
    let fresh = |v: &[f64]| {
        !(tried.iter()).any(|t| t.sizes.iter().zip(v).all(|(a, b)| (a - b).abs() < 1e-9))
    };
    let mut dice = Dice(1 + tried.len() as u64);
    let first = 2 * d + 2;
    if let Some(k) = tried.len().checked_sub(1).filter(|k| *k < first) {
        let v = sized(&cover(d, first)[k]);
        if fresh(&v) {
            return Some(v);
        }
    }
    // When there are few to choose from, all of them; or else many, some of
    // them close to the best.
    let mut found: Vec<Vec<f64>> = Vec::new();
    let all: f64 = space.iter().map(Span::count).product();
    if all <= 3000.0 {
        for i in 0..all as usize {
            let mut left = i;
            found.push(
                (space.iter())
                    .map(|s| {
                        let n = s.count() as usize;
                        let k = left % n;
                        left /= n;
                        s.size(k as f64 / (n - 1).max(1) as f64)
                    })
                    .collect(),
            );
        }
    } else {
        for _ in 0..1500 {
            found.push(sized(&(0..d).map(|_| dice.roll()).collect::<Vec<_>>()));
        }
    }
    let near = |dice: &mut Dice, c: &[f64], wide: f64| {
        let only = (dice.roll() * 2.0 * d as f64) as usize;
        let p: Vec<f64> = (c.iter().enumerate())
            .map(|(k, t)| {
                if only < d && only != k {
                    *t
                } else {
                    t + wide * dice.bell()
                }
            })
            .collect();
        sized(&p)
    };
    let sense = Sense::new(space, aims, tried);
    if sense.is_some() && all > 3000.0 {
        for b in best(aims, tried).iter().take(12) {
            let c = placed(space, &tried[*b].sizes);
            for wide in [0.2, 0.05, 0.01] {
                found.extend((0..30).map(|_| near(&mut dice, &c, wide)));
            }
        }
    }
    found.retain(|v| fresh(v));
    let Some(sense) = sense else {
        // Nothing to go by yet: as far from the others as can be.
        let gap = |v: &Vec<f64>| {
            let p = placed(space, v);
            (tried.iter())
                .map(|t| far(&p, &placed(space, &t.sizes)))
                .fold(f64::MAX, f64::min)
        };
        return found.into_iter().max_by(|a, b| gap(a).total_cmp(&gap(b)));
    };
    let hunt = |score: &(dyn Fn(&[f64]) -> f64 + Sync), dice: &mut Dice| {
        let rate = |l: Vec<Vec<f64>>| -> Vec<(f64, Vec<f64>)> {
            l.into_par_iter()
                .map(|v| (score(&placed(space, &v)), v))
                .collect()
        };
        let mut l = rate(found.clone());
        l.sort_by(|a, b| b.0.total_cmp(&a.0));
        if all > 3000.0 {
            for wide in [0.05, 0.015, 0.004] {
                l.truncate(6);
                let more: Vec<_> = (l.iter())
                    .flat_map(|(_, v)| {
                        let c = placed(space, v);
                        (0..40).map(|_| near(dice, &c, wide)).collect::<Vec<_>>()
                    })
                    .filter(|v| fresh(v))
                    .collect();
                l.extend(rate(more));
                l.sort_by(|a, b| b.0.total_cmp(&a.0));
            }
        }
        l.into_iter().next().map(|v| v.1)
    };
    if sense.front.is_empty() {
        // First of all one that meets every goal.
        return hunt(&|p| sense.chance(p), &mut dice);
    }
    let v = hunt(
        &|p| sense.gain(aims, p).max(1e-300).ln() + sense.chance(p),
        &mut dice,
    )?;
    if sense.gain(aims, &placed(space, &v)) > sense.little {
        return Some(v);
    }
    // No gain in sight: look where the guess is least sure instead, in case
    // it is wrong there.
    let unsure = |p: &[f64]| {
        let s: f64 = sense.costs(aims, p).iter().map(|c| c.1.ln()).sum();
        let chance = sense.chance(p);
        // It is least sure where nothing builds, and that is no place to look.
        if chance < -std::f64::consts::LN_2 {
            chance - 1000.0
        } else {
            s + chance
        }
    };
    hunt(&unsure, &mut dice)
}

impl Search {
    /// Where it is in its budget, from 0 to 1.
    pub fn share(&self) -> f64 {
        let runs = (self.ask.runs).map_or(0.0, |n| self.versions.len() as f64 / n.max(1) as f64);
        let time = (self.ask.minutes).map_or(0.0, |m| self.seconds / (60.0 * m).max(1e-9));
        runs.max(time).min(1.0)
    }
    /// Test versions until the budget is spent, nothing is left to try or
    /// `cancel` is pressed. `test` builds and judges one; `keep` is told after
    /// each. One that is stopped half way leaves no trace.
    pub fn run(
        &mut self,
        test: &mut dyn FnMut(&[f64]) -> Result<Judged, String>,
        cancel: &AtomicBool,
        keep: &mut dyn FnMut(&Search),
    ) {
        self.ended = None;
        let pressed = || cancel.load(Ordering::Relaxed);
        while self.share() < 1.0 {
            let clock = Instant::now();
            let v = if self.versions.is_empty() {
                Some(self.sizes.iter().map(|s| s.now).collect())
            } else {
                next(&self.sizes, &self.ask.aims, &self.versions)
            };
            let Some(sizes) = v else {
                self.ended = Some("Every version there is has been tested.".into());
                break;
            };
            let r = if pressed() {
                Err(String::new())
            } else {
                test(&sizes)
            };
            if r.is_err() && pressed() {
                self.ended = Some("Stopped.".into());
                break;
            }
            let seconds = clock.elapsed().as_secs_f64();
            let (mut judged, error) = match r {
                Ok(j) => (j, None),
                Err(e) => (Judged::default(), Some(e)),
            };
            // No number at all is not a number to go by.
            judged.figures.retain(|_, v| v.is_finite());
            for g in &mut judged.goals {
                if g.value.is_some_and(|v| !v.is_finite()) {
                    (g.value, g.met) = (None, None);
                }
            }
            self.versions.push(Version {
                sizes,
                judged,
                error,
                seconds,
                checked: None,
            });
            self.seconds += seconds;
            self.best = best(&self.ask.aims, &self.versions);
            if self.versions.len() >= 8 && !self.versions.iter().any(|v| v.known(&self.ask.aims)) {
                let v = &self.versions[0];
                let why = v.error.as_ref().or(v.judged.withheld.first());
                self.ended = Some(format!(
                    "None of the first {} versions gave an answer. The design as it is: {}",
                    self.versions.len(),
                    why.map_or("no reason was given", |w| w)
                ));
            }
            keep(self);
            if self.ended.is_some() {
                return;
            }
        }
        keep(self);
    }
}

// ---------------------------------------------------------------- the judge

/// How a test says how far it is.
pub type Progress<'a> = &'a (dyn Fn(f32) + Sync);
/// Says what a built version is like and which goals it meets.
pub type Judge =
    dyn Fn(&Arc<Model>, &Arc<AtomicBool>, Progress) -> Result<Judged, String> + Send + Sync;

/// The part a test is about, to hold others against.
struct Ground {
    lo: [f64; 3],
    hi: [f64; 3],
    mesh: Mesh,
}
impl Ground {
    fn new(mesh: Mesh) -> Ground {
        let (lo, hi) = mesh.bounds();
        Ground {
            lo: lo.map(f64::from),
            hi: hi.map(f64::from),
            mesh,
        }
    }
    /// How much surface in a box faces along -x, +x, -y, +y, -z and +z, mm2.
    fn faces(&self, lo: [f64; 3], hi: [f64; 3]) -> [f64; 6] {
        let mut sum = [0.0; 6];
        for t in 0..self.mesh.tris.len() {
            let mut shape: Vec<[f64; 3]> = self.mesh.corners(t).map(|c| c.map(f64::from)).to_vec();
            for k in 0..3 {
                for (side, at) in [(1.0, lo[k] - 0.02), (-1.0, hi[k] + 0.02)] {
                    let out = |p: &[f64; 3]| side * (p[k] - at);
                    let mut kept = Vec::with_capacity(shape.len() + 1);
                    for i in 0..shape.len() {
                        let (p, q) = (shape[i], shape[(i + 1) % shape.len()]);
                        let (a, b) = (out(&p), out(&q));
                        if a >= 0.0 {
                            kept.push(p);
                        }
                        if (a >= 0.0) != (b >= 0.0) {
                            let t = a / (a - b);
                            kept.push([0, 1, 2].map(|k| p[k] + t * (q[k] - p[k])));
                        }
                    }
                    shape = kept;
                }
            }
            for i in 2..shape.len() {
                let [a, b, c] = [shape[0], shape[i - 1], shape[i]];
                let (u, v) = (
                    [0, 1, 2].map(|k| b[k] - a[k]),
                    [0, 1, 2].map(|k| c[k] - a[k]),
                );
                for k in 0..3 {
                    let (m, n) = ((k + 1) % 3, (k + 2) % 3);
                    let n = 0.5 * (u[m] * v[n] - u[n] * v[m]);
                    sum[2 * k + usize::from(n > 0.0)] += n.abs();
                }
            }
        }
        sum
    }
}

/// Where a stretch of the old part along one axis is on the new one: what
/// reaches a side stays at it, anything else keeps its distance to the
/// nearest side or the middle.
fn along(from: [f64; 2], to: [f64; 2], lo: f64, hi: f64) -> [f64; 2] {
    let (a, b) = (to[0] - from[0], to[1] - from[1]);
    let near = 0.02;
    let by = match (lo <= from[0] + near, hi >= from[1] - near) {
        (true, true) => [a, b],
        (true, false) => [a, a],
        (false, true) => [b, b],
        _ => {
            let (c, middle) = ((lo + hi) / 2.0, (from[0] + from[1]) / 2.0);
            let off = [c - from[0], (c - middle).abs(), from[1] - c];
            let m = if off[1] <= off[0].min(off[2]) {
                (a + b) / 2.0
            } else if off[0] < off[2] {
                a
            } else {
                b
            };
            [m, m]
        }
    };
    [lo + by[0], hi + by[1]]
}

/// Move the holds, pushes and warm spots of a test with the part's sides, and
/// see that each still has the face it was on. An error says which has not.
fn follow(ask: &mut Value, old: &Ground, new: &Ground) -> Result<(), String> {
    let point = |v: &Value| serde_json::from_value::<[f64; 3]>(v.clone()).ok();
    match ask {
        Value::Array(l) => l.iter_mut().try_for_each(|v| follow(v, old, new)),
        Value::Object(o) => {
            let spread = o.get("spread_mm").and_then(Value::as_f64);
            let (mut was, mut now) = (None, None);
            let moved = |lo: [f64; 3], hi: [f64; 3]| {
                let l = [0, 1, 2]
                    .map(|k| along([old.lo[k], old.hi[k]], [new.lo[k], new.hi[k]], lo[k], hi[k]));
                (l.map(|v| v[0]), l.map(|v| v[1]))
            };
            if let Some((lo, hi)) = o.get("lo").and_then(point).zip(o.get("hi").and_then(point)) {
                let (a, b) = moved(lo, hi);
                o.insert("lo".into(), json!(a));
                o.insert("hi".into(), json!(b));
                // Heat made inside a box needs no face.
                if !o.contains_key("watts") {
                    (was, now) = (Some((lo, hi)), Some((a, b)));
                }
            }
            for name in ["at", "centre", "centre_mm"] {
                let Some(p) = o.get(name).and_then(point) else {
                    continue;
                };
                let (a, _) = moved(p, p);
                o.insert(name.into(), json!(a));
                if let (Some(r), "at") = (spread, name) {
                    let round = |p: [f64; 3]| (p.map(|v| v - r), p.map(|v| v + r));
                    (was, now) = (Some(round(p)), Some(round(a)));
                }
            }
            if let (Some(was), Some(now)) = (was, now) {
                let (was, now) = (old.faces(was.0, was.1), new.faces(now.0, now.1));
                let k = (0..6)
                    .max_by(|a, b| was[*a].total_cmp(&was[*b]))
                    .unwrap_or(0);
                if now[k] < was[k] / 4.0 {
                    return Err(
                        "a face that is held, pushed or warmed is no longer where it was".into(),
                    );
                }
            }
            o.values_mut().try_for_each(|v| follow(v, old, new))?;
            // Heat given in watts stays that much, however large its face is.
            if let Some(w) = o.get("w_m2").and(o.get("watts")).and_then(Value::as_f64) {
                let on = &o["on"]["Box"];
                let (lo, hi) = (point(&on["lo"]).zip(point(&on["hi"])))
                    .ok_or("heat in watts needs a Box to go in through")?;
                let area = new.faces(lo, hi).into_iter().fold(0.0, f64::max);
                o.insert("w_m2".into(), json!(w / (area.max(1e-6) * 1e-6)));
                o.remove("watts");
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// What a figure is, for the parts of an ask that name one.
fn unit(what: &str) -> Result<&'static str, String> {
    let f = FIGURES.iter().find(|f| f.0 == what);
    f.map(|f| f.1).ok_or_else(|| {
        let l: Vec<_> = FIGURES.iter().map(|f| f.0).collect();
        format!(
            "\"{what}\" cannot be searched for. Choose from {}.",
            l.join(", ")
        )
    })
}
/// A number as it is said: three figures that count, and no loose noughts.
fn said(v: f64) -> String {
    let places = (2.0 - v.abs().max(1e-9).log10().floor()).clamp(0.0, 6.0) as usize;
    let s = format!("{v:.places$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        s
    }
}
fn with_unit(what: &str, v: f64) -> String {
    let u = unit(what).unwrap_or("");
    if u == "$" {
        return format!("${}", said(v));
    }
    format!("{}{}{u}", said(v), if u.is_empty() { "" } else { " " })
}
impl Goal {
    fn name(&self) -> String {
        let mut s = self.what.clone();
        let _ = self
            .least
            .map(|v| write!(s, " at least {}", with_unit(&self.what, v)));
        let and = if self.least.is_some() { " and" } else { "" };
        let _ = self
            .most
            .map(|v| write!(s, "{and} at most {}", with_unit(&self.what, v)));
        s
    }
    fn met(&self, figures: &BTreeMap<String, f64>) -> Met {
        let value = figures.get(&self.what).copied();
        Met {
            name: self.name(),
            met: value
                .map(|v| self.most.is_none_or(|m| v <= m) && self.least.is_none_or(|m| v >= m)),
            value,
            most: self.most,
            least: self.least,
            ..Default::default()
        }
    }
}

/// What everything that is made weighs, in grams, taken as solid.
fn weight(m: &Model, printing: &str, made: Option<(&[usize], f64)>) -> f64 {
    let any = m.parts.iter().any(|p| !p.aid);
    (m.parts.iter().zip(&m.solids).enumerate())
        .filter(|(_, (p, _))| !p.aid || !any)
        .map(|(i, (p, s))| {
            let density = match made {
                Some((parts, d)) if parts.contains(&i) => d,
                _ => engineering::material(if p.material.is_empty() {
                    printing
                } else {
                    &p.material
                })
                .map_or(print::material(printing).density, |m| m.density),
            };
            s.volume().abs() / 1000.0 * density
        })
        .sum()
}

/// What the material of everything that is made costs, USD, at the typical
/// price, or the material that has none.
fn cost(m: &Model, printing: &str, made: Option<(&[usize], &str)>) -> Result<f64, String> {
    let any = m.parts.iter().any(|p| !p.aid);
    let each = (m.parts.iter().zip(&m.solids).enumerate()).filter(|(_, (p, _))| !p.aid || !any);
    each.map(|(i, (p, s))| {
        let name = match made {
            Some((parts, n)) if parts.contains(&i) => n,
            _ if p.material.is_empty() => printing,
            _ => &p.material,
        };
        let known = engineering::material(name).zip(crate::materials::price(name));
        let (m, price) = known.ok_or_else(|| format!("the library has no price for {name}"))?;
        Ok(s.volume().abs() / 1e6 * m.density * price.0)
    })
    .sum()
}

/// How a goal of the script came out, as a search takes it.
fn met(v: &goals::Verdict, g: &goals::Goal, full: bool) -> Met {
    use goals::Standing;
    let skipped = !full && goals::slow(g);
    Met {
        // Two may go by one name.
        name: format!("{}. {}", v.n, v.title),
        met: match v.state {
            Standing::Pass => Some(true),
            Standing::Fail => Some(false),
            _ => None,
        },
        value: v.at.map(|a| a.0),
        most: v.at.filter(|_| !g.above).map(|a| a.1),
        least: v.at.filter(|_| g.above).map(|a| a.1),
        script: true,
        close: v.close,
        skipped,
        why: if skipped {
            "Its test takes minutes, so it is only run on the version you choose.".into()
        } else if v.figure.is_empty() {
            v.why.clone()
        } else {
            format!("{}. {}", v.figure, v.why)
        },
    }
}

/// The tests a search asks for, run on one version after another. `base` is
/// the design as it is, which the holds and pushes were chosen on.
///
/// With `full` the tests run as finely as they do by themselves, and none is
/// left out: for a version that was chosen.
fn judge(base: &Arc<Model>, ask: &Ask, printing: &str, full: bool) -> Result<Box<Judge>, String> {
    let named: Vec<&str> = (ask.aims.iter().map(|a| a.what.as_str()))
        .chain(ask.goals.iter().map(|g| g.what.as_str()))
        .collect();
    named.iter().try_for_each(|n| unit(n).map(|_| ()))?;
    let part = |v: &Value| -> Result<Ground, String> {
        let which = stressdata::Ask {
            part: v["part"].as_str().unwrap_or("").into(),
            material: v["material"].as_str().unwrap_or("").into(),
            ..Default::default()
        };
        stressdata::job(base, &which, printing).map(|j| Ground::new(j.mesh))
    };
    let scripted = ask.script_goals != Some(false) && !base.goals.is_empty();
    let from_script = |test: &str| scripted && goals::brings(&base.goals, test);
    let load = match &ask.stress {
        Some(v) => {
            let s: stressdata::Ask =
                serde_json::from_value(v.clone()).map_err(|e| format!("stress: {e}"))?;
            if s.wind || s.moment.is_some() {
                return Err("The wind and the loads of a movement change with the shape, so a search cannot take them along. Put a Force where they push.".into());
            }
            if s.heat && ask.heat.is_none() {
                return Err(
                    "The stress takes in the heat, so say what warms and cools the part too."
                        .into(),
                );
            }
            let mut v = v.clone();
            if full && matches!(v["detail"].as_str(), None | Some("" | "quick")) {
                v["detail"] = json!("normal");
            }
            let on = part(&v)?;
            Some((v, on))
        }
        // A goal in the script brings its own holds and loads.
        None if from_script("stress") => None,
        None if named.iter().any(|n| STRESSED.contains(n)) => {
            return Err("Say where the part is held and what pushes on it first.".into());
        }
        None => None,
    };
    let warm = match &ask.heat {
        Some(v) => Some((v.clone(), part(v)?)),
        None if from_script("heat") => None,
        None if named.contains(&"temperature") => {
            return Err("Say what warms the part and what cools it first.".into());
        }
        None => None,
    };
    let hot = load.as_ref().is_some_and(|l| l.0["heat"] == true);
    let warm = warm.filter(|_| hot || named.contains(&"temperature"));
    let load = load.filter(|_| named.iter().any(|n| STRESSED.contains(n)));
    let (goals, printing) = (ask.goals.clone(), printing.to_string());
    let priced = named.contains(&"cost");
    Ok(Box::new(move |m, cancel, progress| {
        let mut j = Judged::default();
        let mut made = None;
        // Its own bench, so that the answers in the Stress tab stay.
        let lab = simulate::Lab::default();
        let part_way = if warm.is_some() && load.is_some() {
            0.5
        } else {
            0.0
        };
        if let Some((ask, old)) = &warm {
            let r = (|| {
                let which: stressdata::Ask = stressdata::Ask {
                    part: ask["part"].as_str().unwrap_or("").into(),
                    material: ask["material"].as_str().unwrap_or("").into(),
                    ..Default::default()
                };
                let new = Ground::new(stressdata::job(m, &which, &printing)?.mesh);
                let mut ask = ask.clone();
                follow(&mut ask, old, &new)?;
                *lock(lab.switch("heat")?) = cancel.clone();
                lab.run("heat", m, &ask, &printing, cancel)?;
                let r = lab.report("heat")?;
                let held: Vec<String> =
                    serde_json::from_value(r["withheld"].clone()).unwrap_or_default();
                match (simulate::why(&held, "max_c"), r["max_c"].as_f64()) {
                    (None, Some(t)) => Ok(t),
                    (why, _) => Err(why.unwrap_or("the heat test gave no answer").to_string()),
                }
            })();
            match r {
                Ok(t) => drop(j.figures.insert("temperature".into(), t)),
                Err(e) => j.withheld.push(format!("temperature: {e}")),
            }
            progress(part_way);
        }
        if let Some((ask, old)) = &load {
            let r = (|| {
                let read = |v: &Value| {
                    serde_json::from_value::<stressdata::Ask>(v.clone()).map_err(|e| e.to_string())
                };
                let job = stressdata::job(m, &read(ask)?, &printing)?;
                made = Some((
                    job.parts.clone(),
                    job.settings.material.density_g_cm3,
                    job.settings.material.name.clone(),
                ));
                let mut ask = ask.clone();
                follow(&mut ask, old, &Ground::new(job.mesh.clone()))?;
                let ask = read(&ask)?;
                let job = stressdata::job(m, &ask, &printing)?;
                let warmth = lab.warmth(m, &ask, &job)?;
                let options = stress::Options {
                    wind: None,
                    heat: warmth.as_ref().map(simulate::Warmth::on),
                };
                let on = |p: f32| progress(part_way + (1.0 - part_way) * p);
                let (r, _) = stress::run_with(&job.mesh, &job.settings, &options, cancel, &on)?;
                Ok::<_, String>((stressdata::withheld(&r, &job), r))
            })();
            match r {
                Ok((held, r)) => {
                    for (name, field, v) in [
                        ("stress", "max_stress_mpa", r.max_stress_mpa),
                        ("bend", "max_move_mm", r.max_move_mm),
                        ("safety", "safety", r.safety),
                    ] {
                        match simulate::why(&held, field) {
                            Some(why) => j.withheld.push(format!("{name}: {why}")),
                            None => drop(j.figures.insert(name.into(), v)),
                        }
                    }
                }
                Err(e) => j.withheld.push(format!("{}: {e}", STRESSED.join(", "))),
            }
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        if priced {
            let made = made.as_ref().map(|(p, _, n)| (&p[..], n.as_str()));
            match cost(m, &printing, made) {
                Ok(v) => drop(j.figures.insert("cost".into(), v)),
                Err(e) => j.withheld.push(format!("cost: {e}")),
            }
        }
        let made = made.as_ref().map(|(p, d, _)| (&p[..], *d));
        j.figures
            .insert("weight".into(), weight(m, &printing, made));
        if scripted {
            let t = goals::trial(m, &printing, full, cancel, progress)?;
            // The setup of the window counts before that of the script.
            for (name, v) in t.figures {
                let own = if name == "temperature" {
                    warm.is_some()
                } else {
                    load.is_some()
                };
                match v {
                    _ if own => {}
                    Ok(v) => drop(j.figures.insert(name.into(), v)),
                    Err(e) => j.withheld.push(format!("{name}: {e}")),
                }
            }
            j.goals = (t.all.iter().zip(&m.goals))
                .map(|(v, g)| met(v, g, full))
                .collect();
        }
        j.goals
            .splice(0..0, goals.iter().map(|g| g.met(&j.figures)));
        Ok(j)
    }))
}

// ---------------------------------------------------------------- at the desk

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A search about to begin: what was asked, held against the script.
pub fn plan(src: &str, ask: Ask, printing: &str) -> Result<Search, String> {
    if ask.aims.is_empty() || ask.aims.len() > 2 {
        return Err("Choose one or two things to make small or large.".into());
    }
    if ask.aims.len() == 2 && ask.aims[0].what == ask.aims[1].what {
        return Err("The two aims are the same. Choose two different ones.".into());
    }
    if let Some(g) = ask
        .goals
        .iter()
        .find(|g| g.most.is_none() && g.least.is_none())
    {
        return Err(format!(
            "The goal for the {} needs a \"most\" or a \"least\".",
            g.what
        ));
    }
    if ask.runs.is_none() && ask.minutes.is_none() {
        return Err("Say how many runs or minutes the search may take.".into());
    }
    if ask.runs == Some(0) || ask.minutes.is_some_and(|m| m.is_nan() || m <= 0.0) {
        return Err("The search needs at least one run or some time.".into());
    }
    let base = script::build_simple(src)?;
    let mut sizes: Vec<Span> = Vec::new();
    for s in &ask.sizes {
        let p: &Param = (base.params.iter().find(|p| p.name == s.name)).ok_or_else(|| {
            let l: Vec<_> = base.params.iter().map(|p| p.name.as_str()).collect();
            format!(
                "There is no size called \"{}\". The sizes are: {}.",
                s.name,
                l.join(", ")
            )
        })?;
        let (min, max) = (
            s.min.unwrap_or(p.min).max(p.min),
            s.max.unwrap_or(p.max).min(p.max),
        );
        let (min, max) = if p.whole {
            (min.ceil(), max.floor())
        } else {
            (min, max)
        };
        if min.is_nan() || max.is_nan() || min >= max {
            return Err(format!(
                "\"{}\" has no room to change between {} and {}.",
                s.name,
                said(min),
                said(max)
            ));
        }
        if sizes.iter().any(|o| o.name == s.name) {
            return Err(format!("\"{}\" is in the list twice.", s.name));
        }
        sizes.push(Span {
            name: s.name.clone(),
            min,
            max,
            whole: p.whole,
            now: p.value,
        });
    }
    if sizes.is_empty() || sizes.len() > 12 {
        return Err("Choose from one to twelve sizes that may change.".into());
    }
    // Said now, not by a search that ends at once.
    let _ = judge(&Arc::new(base), &ask, printing, false)?;
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    Ok(Search {
        id: id.to_string(),
        script: src.into(),
        printing: printing.into(),
        ask,
        sizes,
        versions: Vec::new(),
        best: Vec::new(),
        seconds: 0.0,
        ended: None,
    })
}

/// How it stands, for whoever looks on.
#[derive(Default)]
struct State {
    running: bool,
    /// How far the version at work is.
    part: f32,
    /// It waits for another test, as two at once would both crawl.
    waiting: bool,
    /// The version that is being checked in full.
    checking: Option<usize>,
    error: Option<String>,
    rev: u64,
    search: Option<Arc<Search>>,
    /// The folder was looked in for an earlier search.
    looked: bool,
}
/// The search on show, or the one at work.
#[derive(Default)]
pub struct Desk {
    state: Mutex<State>,
    stop: Mutex<Arc<AtomicBool>>,
}

/// One file for each search, named by when it began.
fn file(dir: &Path, id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("There is no such search.".into());
    }
    Ok(dir.join("explore").join(format!("{id}.json")))
}
fn read(dir: &Path, id: &str) -> Result<Search, String> {
    let b = std::fs::read(file(dir, id)?).map_err(|_| "That search is gone.".to_string())?;
    serde_json::from_slice(&b).map_err(|_| "That search cannot be read.".into())
}
fn save(dir: &Path, s: &Search) -> Result<(), String> {
    let to = file(dir, &s.id)?;
    std::fs::create_dir_all(dir.join("explore"))
        .map_err(|e| format!("Could not keep the search: {e}"))?;
    crate::api::write(&to, json!(s).to_string().as_bytes())
}
/// The numbers of the kept searches, the newest first.
fn kept(dir: &Path) -> Vec<String> {
    let l = std::fs::read_dir(dir.join("explore"))
        .into_iter()
        .flatten()
        .flatten();
    let mut l: Vec<String> = l
        .filter_map(|f| Some(f.file_name().to_str()?.strip_suffix(".json")?.to_string()))
        .filter(|n| file(dir, n).is_ok())
        .collect();
    l.sort_by_key(|n| std::cmp::Reverse(n.parse::<u64>().unwrap_or(0)));
    l
}

impl Desk {
    pub fn stop_all(&self) {
        lock(&self.stop).store(true, Ordering::Relaxed);
    }

    /// The last search is back after a restart.
    fn look(&self, dir: &Path) {
        let mut s = lock(&self.state);
        if !s.looked {
            s.looked = true;
            if s.search.is_none() {
                s.search = kept(dir)
                    .iter()
                    .find_map(|id| read(dir, id).ok())
                    .map(Arc::new);
                s.rev += u64::from(s.search.is_some());
            }
        }
    }

    /// How it stands, without the versions: those are fetched for every `rev`.
    pub fn poll(&self, dir: &Path) -> Value {
        self.look(dir);
        let s = lock(&self.state);
        json!({"running": s.running, "waiting": s.waiting, "checking": s.checking, "part": s.part, "error": s.error, "rev": s.rev,
            "tested": s.search.as_ref().map_or(0, |s| s.versions.len()),
            "progress": s.search.as_ref().map_or(0.0, |s| s.share())})
    }

    /// What the window asks for: "explore_start", "_go", "_stop", "_report",
    /// "_past" and "_open". `rest` says whether no other test is at work.
    pub fn call<T: Send + Sync + 'static>(
        owner: &Arc<T>,
        desk: fn(&T) -> &Desk,
        rest: fn(&T) -> bool,
        dir: &Path,
        name: &str,
        a: &Value,
    ) -> Result<Value, String> {
        let here = desk(owner);
        here.look(dir);
        let begin = |s: Search, chosen: Option<usize>| {
            let stop = crate::api::renew(&here.stop);
            here.begin(&s);
            let (owner, dir) = (owner.clone(), dir.to_path_buf());
            std::thread::spawn(move || desk(&owner).work(s, &dir, &stop, &|| rest(&owner), chosen));
            Ok(Value::Null)
        };
        match name {
            "explore_start" => {
                let src = a["script"]
                    .as_str()
                    .ok_or("There is no script to search.")?;
                let ask = serde_json::from_value(a["ask"].clone())
                    .map_err(|e| format!("That search is not right: {e}"))?;
                begin(plan(src, ask, a["material"].as_str().unwrap_or(""))?, None)
            }
            // On with the one on show, for as long again or as told.
            "explore_go" => {
                if lock(&here.state).running {
                    return Err("The search is still at work.".into());
                }
                let mut s = (**lock(&here.state)
                    .search
                    .as_ref()
                    .ok_or("There is no search to go on with.")?)
                .clone();
                let (runs, minutes) = (a["runs"].as_u64(), a["minutes"].as_f64());
                if runs.is_some() || minutes.is_some() {
                    s.ask.runs = runs.map(|n| s.versions.len() + n as usize);
                    s.ask.minutes = minutes.map(|m| s.seconds / 60.0 + m);
                }
                if s.share() >= 1.0 {
                    return Err(
                        "The search has used what it was given. Say how much longer it may go on."
                            .into(),
                    );
                }
                begin(s, None)
            }
            // Every test in full on one version, those left out before too.
            "explore_check" => {
                if lock(&here.state).running {
                    return Err("The search is still at work.".into());
                }
                let s = lock(&here.state).search.clone();
                let s = (*s.ok_or("There is no search yet.")?).clone();
                let i = a["version"].as_u64().map_or(usize::MAX, |i| i as usize);
                if s.versions.get(i).is_none_or(|v| v.error.is_some()) {
                    return Err("That version cannot be checked.".into());
                }
                begin(s, Some(i))
            }
            "explore_stop" => {
                here.stop_all();
                Ok(Value::Null)
            }
            "explore_report" => Ok(lock(&here.state)
                .search
                .as_ref()
                .map_or(Value::Null, |s| json!(**s))),
            "explore_past" => {
                let one = |id: &String| {
                    let s = read(dir, id).ok()?;
                    Some(
                        json!({"id": s.id, "aims": s.ask.aims, "sizes": s.sizes.iter().map(|s| &s.name).collect::<Vec<_>>(),
                        "tested": s.versions.len(), "best": s.best.len()}),
                    )
                };
                Ok(kept(dir).iter().take(30).filter_map(one).collect())
            }
            "explore_open" => {
                let s = read(dir, a["id"].as_str().unwrap_or(""))?;
                let mut now = lock(&here.state);
                if now.running {
                    return Err("Stop the search at work first.".into());
                }
                (now.search, now.error) = (Some(Arc::new(s)), None);
                now.rev += 1;
                Ok(Value::Null)
            }
            _ => Err(format!("unknown call {name}")),
        }
    }

    /// For an agent: search, wait for the end and say what came of it. The
    /// window shows it all the while. `stop` is the agent's own switch.
    pub fn ask(
        &self,
        dir: &Path,
        src: &str,
        ask: &str,
        printing: &str,
        stop: &Arc<AtomicBool>,
        rest: &(dyn Fn() -> bool + Sync),
    ) -> Result<String, String> {
        self.look(dir);
        let mut ask: Ask =
            serde_json::from_str(ask).map_err(|e| format!("those settings are not right: {e}"))?;
        if ask.runs.is_none() && ask.minutes.is_none() {
            ask.runs = Some(30);
        }
        let s = plan(src, ask, printing)?;
        // Pressing stop in the window or on the agent is the same. The switch
        // may still be in place from the agent's last search.
        {
            let mut g = lock(&self.stop);
            if !Arc::ptr_eq(&g, stop) {
                g.store(true, Ordering::Relaxed);
                *g = stop.clone();
            }
        }
        self.begin(&s);
        let s = self.work(s, dir, stop, rest, None);
        if stop.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        Ok(tell(&s?))
    }

    /// It counts as running from now, so the window sees no gap.
    fn begin(&self, s: &Search) {
        let mut now = lock(&self.state);
        *now = State {
            running: true,
            looked: true,
            rev: now.rev + 1,
            search: Some(Arc::new(s.clone())),
            ..Default::default()
        };
    }

    fn work(
        &self,
        mut s: Search,
        dir: &Path,
        stop: &Arc<AtomicBool>,
        rest: &(dyn Fn() -> bool + Sync),
        chosen: Option<usize>,
    ) -> Result<Search, String> {
        // When another search has taken its place this one keeps quiet.
        let mine = || Arc::ptr_eq(stop, &lock(&self.stop));
        let put = |f: &dyn Fn(&mut State)| {
            if mine() {
                f(&mut lock(&self.state));
            }
        };
        let r = crate::api::guard(|| {
            let base = Arc::new(script::build(&s.script, &HashMap::new(), stop.clone())?);
            let quick = judge(&base, &s.ask, &s.printing, false)?;
            let whole = judge(&base, &s.ask, &s.printing, true)?;
            // The solvers take every core they are given. Two are left, so
            // that the computer stays quick to answer.
            let cores = std::thread::available_parallelism().map_or(4, usize::from);
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(cores.saturating_sub(2).max(1))
                .build()
                .map_err(|e| e.to_string())?;
            let (src, names) = (s.script.clone(), s.sizes.clone());
            let mut test = |sizes: &[f64]| {
                while !rest() && !stop.load(Ordering::Relaxed) {
                    put(&|n| n.waiting = true);
                    std::thread::sleep(Duration::from_millis(200));
                }
                put(&|n| (n.waiting, n.part) = (false, 0.0));
                let tell = |p: f32| put(&|n| n.part = p);
                crate::api::guard(|| {
                    pool.install(|| one(&src, &names, sizes, &*quick, stop, &tell))
                })
            };
            let mut show = |s: &Search| {
                let kept = save(dir, s);
                put(&|n| {
                    n.search = Some(Arc::new(s.clone()));
                    n.error = kept.clone().err();
                    n.rev += 1;
                });
            };
            if chosen.is_none() {
                s.run(&mut test, stop, &mut show);
            }
            // The best was found with rough tests: it must pass them in full.
            // One that does not makes room for the next, a few times over.
            let one_aim = s.ask.aims.len() == 1;
            for _ in 0..3 {
                let next = match chosen {
                    Some(i) => Some(i),
                    None => s.best.first().copied().filter(|_| one_aim),
                };
                let open = |i: &usize| chosen.is_some() || s.versions[*i].checked.is_none();
                let Some(i) = next.filter(open) else { break };
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                put(&|n| (n.checking, n.part) = (Some(i), 0.0));
                let sizes = s.versions[i].sizes.clone();
                let tell = |p: f32| put(&|n| n.part = p);
                let r = crate::api::guard(|| {
                    pool.install(|| one(&src, &names, &sizes, &*whole, stop, &tell))
                });
                put(&|n| n.checking = None);
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let mut j = r?;
                j.figures.retain(|_, v| v.is_finite());
                s.versions[i].checked = Some(j);
                s.best = best(&s.ask.aims, &s.versions);
                show(&s);
                // What nobody can tell of this one is likely as dark for the
                // next, and that check may take minutes.
                let dark = s.versions[i].goals().iter().any(|g| g.met.is_none());
                if chosen.is_some() || dark {
                    break;
                }
            }
            Ok(())
        });
        put(&|n| {
            n.running = false;
            n.waiting = false;
            n.checking = None;
            if let Err(e) = &r
                && !stop.load(Ordering::Relaxed)
            {
                n.error = Some(e.clone());
            }
        });
        r.map(|()| s)
    }
}

/// Build one version and judge it. An error is about building it; what a test
/// cannot tell is withheld in the answer.
fn one(
    src: &str,
    space: &[Span],
    sizes: &[f64],
    judge: &Judge,
    stop: &Arc<AtomicBool>,
    progress: Progress,
) -> Result<Judged, String> {
    let set: HashMap<String, f64> = (space.iter().zip(sizes))
        .map(|(s, v)| (s.name.clone(), *v))
        .collect();
    let m = script::build(src, &set, stop.clone())?;
    for (s, v) in space.iter().zip(sizes) {
        // A limit that hangs on another size may be narrower here.
        let got = m.params.iter().find(|p| p.name == s.name).map(|p| p.value);
        if got.is_none_or(|g| (g - v).abs() > 1e-6) {
            return Err(format!(
                "\"{}\" cannot be {} with these other sizes.",
                s.name,
                said(*v)
            ));
        }
    }
    judge(&Arc::new(m), stop, progress)
}

/// What an agent is told about a search.
pub fn tell(s: &Search) -> String {
    let aims = &s.ask.aims;
    let count = |f: &dyn Fn(&Version) -> bool| s.versions.iter().filter(|v| f(v)).count();
    let built = count(&|v| v.error.is_none());
    let unknown = count(&|v| {
        v.error.is_none()
            && (!v.known(aims) || v.goals().iter().any(|g| g.met.is_none() && !g.skipped))
    });
    let good = count(&|v| v.good(aims));
    let one = |v: &Version| {
        let sizes: Vec<_> = s
            .sizes
            .iter()
            .zip(&v.sizes)
            .map(|(s, v)| format!("{} = {}", s.name, said(*v)))
            .collect();
        let figures: Vec<_> = (FIGURES.iter())
            .filter_map(|f| {
                Some(format!(
                    "{} {}",
                    f.2,
                    with_unit(f.0, *v.judged.figures.get(f.0)?)
                ))
            })
            .collect();
        let missed: Vec<_> = (v.goals().iter())
            .filter(|g| g.met != Some(true) || g.close)
            .map(|g| {
                let how = match (g.met, g.skipped) {
                    (Some(true), _) => "met, but too close to be sure",
                    (Some(false), _) => "NOT met",
                    (None, true) => "NOT TESTED, too slow for every version",
                    (None, false) => "UNKNOWN",
                };
                format!("{}: {how}", g.name)
            })
            .collect();
        let mut t = format!("{}: {}", sizes.join(", "), figures.join(", "));
        if let Some(e) = &v.error {
            let _ = write!(t, "does not build: {e}");
        }
        if !missed.is_empty() {
            let _ = write!(t, " ({})", missed.join("; "));
        }
        if v.checked.is_some() {
            t.push_str(" [checked in full]");
        }
        for w in &v.judged.withheld {
            let _ = write!(t, " (not known, {w})");
        }
        t
    };
    let mut t = match (s.best.len(), aims.len()) {
        (0, _) => "No version met every goal.".to_string(),
        (_, 1) => format!(
            "Best version found by {} {}.",
            if aims[0].large { "highest" } else { "lowest" },
            aims[0].what
        ),
        (n, _) => format!(
            "{n} best trade-offs between {} and {}: each is beaten by no other in both.",
            aims[0].what, aims[1].what
        ),
    };
    let _ = write!(
        t,
        " Tested {} versions in {:.0} s: {good} met every goal, {unknown} had figures that are not known (never counted as met), {} did not build.",
        s.versions.len(),
        s.seconds,
        s.versions.len() - built
    );
    // A long front is told by a few, evenly along it.
    let few = s.best.len().min(8);
    for k in 0..few {
        let i = if few > 1 {
            k * (s.best.len() - 1) / (few - 1)
        } else {
            0
        };
        let _ = write!(t, "\n- {}", one(&s.versions[s.best[i]]));
    }
    if few < s.best.len() {
        let _ = write!(t, "\n({} more lie between these.)", s.best.len() - few);
    }
    if let Some(v) = s.versions.first() {
        let _ = write!(t, "\nThe design as it was: {}", one(v));
    }
    if let Some(e) = &s.ended {
        let _ = write!(t, "\n{e}");
    }
    let out = count(&|v| v.checked.is_some() && !v.good(aims));
    if out > 0 {
        let _ = write!(
            t,
            "\n{out} that did well in quick tests did not pass when every test was run in full:"
        );
        let all = s.versions.iter();
        for v in all.filter(|v| v.checked.is_some() && !v.good(aims)).take(3) {
            let _ = write!(t, "\n- {}", one(v));
            for g in v.goals().iter().filter(|g| g.met != Some(true)) {
                let _ = write!(t, " {}: {}", g.name, g.why);
            }
        }
    }
    let sure = s
        .best
        .first()
        .is_some_and(|i| s.versions[*i].checked.is_some());
    t.push_str(if sure {
        "\nWeights are for solid parts. The best version was checked again with every test in full; the others with quick ones."
    } else {
        "\nWeights are for solid parts. The search only knows what it tested: put the chosen sizes in the script, and check that version once more at normal or fine detail."
    });
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ground(src: &str) -> Ground {
        Ground::new(script::build_simple(src).unwrap().mesh)
    }

    #[test]
    fn holds_and_pushes_go_along_with_the_sides() {
        let (old, new) = (ground("box(100, 20, 10)"), ground("box(140, 30, 6)"));
        // An end face whole, a patch near one end, and a push in the middle.
        let mut ask = json!({"holds": ["Floor", {"Box": {"lo": [-50, -10, 0], "hi": [-50, 10, 10]}}, {"Box": {"lo": [35, -5, 10], "hi": [45, 5, 10]}}],
            "loads": [{"Force": {"at": [0, 0, 10], "newtons": [0, 0, -5], "spread_mm": 4}}, {"Weight": {"g": 1}}]});
        follow(&mut ask, &old, &new).unwrap();
        assert_eq!(
            ask["holds"][1]["Box"],
            json!({"lo": [-70.0, -15.0, 0.0], "hi": [-70.0, 15.0, 6.0]})
        );
        assert_eq!(
            ask["holds"][2]["Box"],
            json!({"lo": [55.0, -5.0, 6.0], "hi": [65.0, 5.0, 6.0]})
        );
        assert_eq!(ask["loads"][0]["Force"]["at"], json!([0.0, 0.0, 6.0]));
        assert_eq!(ask["loads"][0]["Force"]["newtons"], json!([0, 0, -5]));
        // The patch is a hole now.
        let mut gone = json!({"Box": {"lo": [35, -5, 10], "hi": [45, 5, 10]}});
        let holed = ground("box(100, 20, 10) - box(14, 14, 30).move(40, 0, -5)");
        assert!(
            follow(&mut gone, &old, &holed)
                .unwrap_err()
                .contains("no longer")
        );
    }

    #[test]
    fn heat_in_watts_stays_the_same_on_a_larger_face() {
        let (old, new) = (ground("box(10, 10, 10)"), ground("box(20, 20, 10)"));
        let mut ask = json!({"Flux": {"on": {"Box": {"lo": [-5, -5, 10], "hi": [5, 5, 10]}}, "w_m2": 1, "watts": 8}});
        follow(&mut ask, &old, &new).unwrap();
        let w = ask["Flux"]["w_m2"].as_f64().unwrap();
        assert!((w - 8.0 / 400e-6).abs() < 1.0, "{w}");
        assert!(ask["Flux"].get("watts").is_none());
    }
}
