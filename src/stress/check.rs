//! The stress check itself: from what is asked to the report.
use super::cells::P;
use super::join::{self, Joined};
use super::layers::{self, Layers};
use super::quad::von_mises32;
use super::setup::{Clear, Corner, LifeSays, More, PartSays, Past, PrintSays, Repeat, Setup, Way};
use super::solid::{Answer, Guess, Made, Push, Samples, Solid};
use super::wear::Wear;
use super::{
    Field, Material, NOTHING_HOLDS, Options, Report, Settings, cross, dot, figures, length, solve,
    von_mises,
};
use crate::mesh::Mesh;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

const TOLERANCE: f64 = 1e-8;

/// The highest of a number over each cell's places, and where that is.
pub(crate) fn peaks(samples: &Samples, number: &(dyn Fn(usize) -> f64 + Sync)) -> Vec<(f64, u32)> {
    (0..samples.from.len() - 1)
        .into_par_iter()
        .map(|c| {
            let mut best = (f64::MIN, 0);
            for i in samples.from[c]..samples.from[c + 1] {
                let v = number(i as usize);
                if v > best.0 {
                    best = (v, i);
                }
            }
            best
        })
        .collect()
}

/// The highest over the cells clear of holds and pushes, and over the others.
pub(crate) fn worst(peaks: &[(f64, u32)], quirks: &[bool]) -> [Option<(f64, u32)>; 2] {
    let mut out = [None; 2];
    for (peak, quirk) in peaks.iter().zip(quirks) {
        let best: &mut Option<(f64, u32)> = &mut out[*quirk as usize];
        if best.is_none_or(|b| peak.0 > b.0) {
            *best = Some(*peak);
        }
    }
    out
}

impl Solid {
    /// The answer on a grid twice as fine as the cells: the movement in the
    /// middle of each eighth of a cell, and the highest `number` in it.
    pub fn field(
        &self,
        piece: usize,
        x: &[f64],
        samples: &Samples,
        number: &(dyn Fn(usize) -> f64 + Sync),
    ) -> Field {
        let p = &self.pieces[piece];
        let grid = &p.cells.grid;
        let n = grid.dims();
        let dims = n.map(|n| 2 * n);
        let mut data = vec![[0.0f32; 4]; dims.iter().product()];
        let slab = dims[0] * dims[1];
        data.par_chunks_mut(2 * slab)
            .enumerate()
            .for_each(|(k, out)| {
                for i in 0..n[0] * n[1] {
                    let c = p.number[grid.place(k * n[0] * n[1] + i)];
                    if c == super::cells::NONE {
                        continue;
                    }
                    let c = c as usize;
                    let mut most = [f64::MIN; 8];
                    for s in samples.from[c]..samples.from[c + 1] {
                        let e = samples.list[s as usize].eighth as usize;
                        most[e] = most[e].max(number(s as usize));
                    }
                    let seen: Vec<f64> = most.iter().copied().filter(|v| *v > f64::MIN).collect();
                    let mean = seen.iter().sum::<f64>() / seen.len().max(1) as f64;
                    let (ix, iy) = (i % n[0], i / n[0]);
                    for (a, most) in most.iter().enumerate() {
                        let at: P = [0, 1, 2].map(|j| if a >> j & 1 == 1 { 0.5 } else { -0.5 });
                        let v = self.moved(c, at, x);
                        let to =
                            (a >> 2) * slab + (2 * iy + (a >> 1 & 1)) * dims[0] + 2 * ix + (a & 1);
                        let s = if *most > f64::MIN { *most } else { mean };
                        out[to] = [v[0] as f32, v[1] as f32, v[2] as f32, s as f32];
                    }
                }
            });
        Field {
            origin: grid
                .centre(grid.corner(7))
                .map(|v| (v - grid.h / 4.0) as f32),
            cell: grid.h as f32 / 2.0,
            dims,
            data,
        }
    }
}

/// Everything known once the movements are found.
pub(crate) struct Work {
    pub solid: Solid,
    pub push: Push,
    pub answer: Answer,
    pub samples: Samples,
    pub notes: Vec<String>,
    joined: Option<Joined>,
    layers: Vec<Option<Layers>>,
}

fn printed(m: &Material) -> bool {
    m.across_layers < 1.0
}

/// One check on one grid. With no bodies in the setup it is of `mesh`, made
/// of the material in the settings.
pub(crate) fn work(
    mesh: &Mesh,
    s: &Settings,
    setup: &Setup,
    options: &Options,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<Work, String> {
    progress(0.0);
    let way = setup.print.as_ref().map(layers::up).transpose()?;
    let lay = |m: &Material| way.filter(|_| printed(m)).map(|up| (up, layers::STIFF));
    let made: Vec<Made> = if setup.bodies.is_empty() {
        vec![Made {
            name: "the part",
            mesh,
            stuff: &s.material,
            layers: lay(&s.material),
        }]
    } else {
        let bodies = setup.bodies.iter().map(|b| Made {
            name: &b.name,
            mesh: &b.mesh,
            stuff: &b.material,
            layers: lay(&b.material),
        });
        bodies.collect()
    };
    if setup.print.is_some() && !made.iter().any(|m| printed(m.stuff)) {
        return Err("None of this is made of a printing plastic, so there are no layers to look at. Choose PLA, PETG, ABS or ASA.".into());
    }
    if made.len() > 1 && (options.heat.is_some() || options.wind.is_some()) {
        return Err("Wind and heat work on one piece at a time. Check a part on its own, or take the parts as one piece.".into());
    }
    let mut solid = Solid::new(&made, s.cells, &s.holds)?;
    let mut laid = Vec::new();
    for (i, m) in made.iter().enumerate() {
        laid.push(match &setup.print {
            Some(print) if printed(m.stuff) => Some(Layers::lay(&mut solid, i, print)?),
            _ => None,
        });
    }
    if let Some(heat) = &options.heat {
        solid.warm(heat)?;
    }
    let joined = if made.len() > 1 {
        if solid.loose {
            return Err(
                "Several parts need at least one hold: say where the whole thing is held.".into(),
            );
        }
        Some(join::meet(&mut solid, setup)?)
    } else if setup.screws.is_empty() && setup.joints.is_empty() {
        None
    } else {
        return Err("Joints and screws need more than one part.".into());
    };
    let mut notes = solid.notes.clone();
    let mut push = solid.push(&s.loads, options.wind.as_ref(), &mut notes)?;
    if solid.loose {
        solid.balance(&mut push, &mut notes)?;
    }
    let own = solid.settle();
    if push.f.iter().chain(&own).all(|v| *v == 0.0) {
        if solid.loose {
            return Err(NOTHING_HOLDS.into());
        }
        return Err("Nothing pushes on the part. Give it a push, its own weight or wind.".into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(solve::STOPPED.into());
    }
    let answer = match &joined {
        Some(j) => join::balance(&mut solid, j, &push, TOLERANCE, cancel, progress)?,
        None => {
            push.f.iter_mut().zip(own).for_each(|(f, s)| *f += s);
            let guess = Guess::new(&solid);
            solid.solve(&guess, &push.f, None, TOLERANCE, cancel, progress)?
        }
    };
    let loaded: Vec<bool> = push
        .pushed
        .iter()
        .zip(&push.pressed)
        .zip(solid.gripped_cells())
        .map(|((a, b), c)| a | b | c)
        .collect();
    let samples = solid.samples(&answer.x, &loaded);
    Ok(Work {
        solid,
        push,
        answer,
        samples,
        notes,
        joined,
        layers: laid,
    })
}

/// What is asked of the judging, past the plain report.
pub(crate) struct Judge<'a> {
    pub setup: &'a Setup,
    /// Read the stress as well at least this far, mm, off everything that
    /// sharpens it.
    pub off: Option<f64>,
}

pub(crate) fn run(
    mesh: &Mesh,
    s: &Settings,
    options: &Options,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<(Report, Field), String> {
    let clock = Instant::now();
    let setup = Setup::default();
    let work = work(mesh, s, &setup, options, cancel, progress)?;
    let judge = Judge {
        setup: &setup,
        off: None,
    };
    let (mut report, field) = work.report(s, &judge)?;
    report.seconds = clock.elapsed().as_secs_f64();
    progress(1.0);
    Ok((report, field))
}

impl Work {
    fn stress(&self, i: usize) -> [f64; 6] {
        self.samples.list[i].s.map(|v| v as f64)
    }

    /// How much of its strength each place uses up: low and high, by the ends
    /// of what is known.
    fn used(&self, i: usize, up: Option<P>) -> [f64; 2] {
        let c = self.samples.list[i].cell as usize;
        let piece = self.solid.cell[c].0 as usize;
        let stuff = &self.solid.pieces[piece].stuff;
        let weak = self.solid.weak[c];
        match &self.layers[piece] {
            Some(l) => {
                let up = up.unwrap_or(l.up);
                let strength = stuff.strength_mpa * weak;
                let of = |a: f64| {
                    let [own, apart] =
                        l.used(c, self.solid.soft[c], self.stress(i), strength, up, a);
                    own.max(apart)
                };
                [of(l.across[1]), of(l.across[0])]
            }
            None => {
                let strength = stuff.strength_mpa * stuff.across_layers * weak;
                [von_mises32(&self.samples.list[i].s) / strength; 2]
            }
        }
    }

    /// The cells at least `off` mm from holds, pushes, rims of joints and
    /// sharp inside corners.
    /// Beside them, those near such a corner alone.
    fn away(&self, quirks: &[bool], off: f64) -> [Vec<bool>; 2] {
        let key = |p: P| p.map(|v| (v / off).floor() as i32);
        type Spots = HashMap<[i32; 3], Vec<P>>;
        let (mut near, mut corners) = (Spots::new(), Spots::new());
        let middle = |c: usize| {
            let grid = &self.solid.piece(c).cells.grid;
            grid.centre(self.solid.cell[c].1 as usize)
        };
        for (c, _) in quirks.iter().enumerate().filter(|q| *q.1) {
            let p = middle(c);
            near.entry(key(p)).or_default().push(p);
        }
        for p in &self.solid.pieces {
            for [a, b] in sharp(&p.cells.tris) {
                let long = length([0, 1, 2].map(|k| b[k] - a[k]));
                let n = (long / (0.4 * off)).ceil().max(1.0) as usize;
                for i in 0..=n {
                    let t = i as f64 / n as f64;
                    let p = [0, 1, 2].map(|k| a[k] + t * (b[k] - a[k]));
                    corners.entry(key(p)).or_default().push(p);
                }
            }
        }
        let beside = |spots: &Spots, c: usize| {
            let p = middle(c);
            let k = key(p);
            (0..27).any(|q| {
                let to = [k[0] + q % 3 - 1, k[1] + q / 3 % 3 - 1, k[2] + q / 9 - 1];
                spots.get(&to).is_some_and(|l| {
                    l.iter()
                        .any(|s| length([0, 1, 2].map(|k| s[k] - p[k])) < off)
                })
            })
        };
        let cells = || (0..quirks.len()).into_par_iter();
        let sharp: Vec<bool> = cells().map(|c| !quirks[c] && beside(&corners, c)).collect();
        [
            cells()
                .map(|c| !quirks[c] && !sharp[c] && !beside(&near, c))
                .collect(),
            sharp,
        ]
    }

    pub fn report(self, s: &Settings, judge: &Judge) -> Result<(Report, Field), String> {
        let (solid, samples) = (&self.solid, &self.samples);
        let mut notes = self.notes.clone();
        let x = &self.answer.x;
        let steps = self.answer.steps;
        if !self.answer.settled {
            notes.push(format!(
                "The answer had not settled after {steps} steps, so do not rely on it. Long parts with thin walls take the most steps, and fewer cells take fewer."
            ));
        }
        let (max_move, max_move_at) = solid.furthest(x, None);
        if max_move > 0.1 * solid.longest {
            notes.push(
                "The part moves by more than a tenth of its size. That is further than this check is good for: it takes every movement to be small."
                    .into(),
            );
        }
        let number = |i: usize| von_mises32(&samples.list[i].s);
        let quirks = solid.quirks(&self.push.pushed);
        let stress = peaks(samples, &number);
        let top = match worst(&stress, &quirks) {
            [Some(clear), quirk] => {
                if let Some(quirk) = quirk.filter(|q| q.0 > clear.0) {
                    notes.push(format!(
                        "Right at the holds and under the pushes the stress reads up to {} MPa. That comes from holding and pushing at exact points and is left out of the highest stress.",
                        figures(quirk.0)
                    ));
                }
                clear
            }
            [None, quirk] => {
                notes.push(
                    "Every cell touches a hold or a push, so the highest stress is read right there, where it is not to be trusted. Use more cells."
                        .into(),
                );
                quirk.unwrap_or((0.0, 0))
            }
        };
        let high = peaks(samples, &|i| self.used(i, None)[1]);
        let [clear, quirk] = worst(&high, &quirks);
        let load = clear.or(quirk).map_or(0.0, |v| v.0);
        let safe = |used: f64| 1.0 / used.max(1e-6);
        if judge.setup.print.is_none() {
            let mut told: Vec<&str> = Vec::new();
            for m in solid.pieces.iter().map(|p| &p.stuff) {
                if printed(m) && !told.contains(&m.name.as_str()) {
                    told.push(&m.name);
                    notes.push(format!(
                        "The part is taken as solid all through and as strong as {} is across its layers, {} MPa. Printed with sparse infill it is weaker and bends more.",
                        m.name,
                        figures(m.strength_mpa * m.across_layers)
                    ));
                }
            }
        }
        let held = solid.reactions(x, &self.push.f, s.holds.len());
        let field = if solid.pieces.len() == 1 {
            solid.field(0, x, samples, &number)
        } else {
            let own = (0..solid.pieces.len()).map(|p| solid.field(p, x, samples, &number));
            one_field(&own.collect::<Vec<_>>())
        };
        let mut more = More {
            holds: held.clone(),
            ..More::default()
        };
        if let Some(j) = &self.joined {
            (more.joints, more.screws) = join::says(solid, j, x);
            for (i, p) in solid.pieces.iter().enumerate() {
                let own = p.first..p.first + p.count;
                let [a, b] = worst(&stress[own.clone()], &quirks[own.clone()]);
                let best = a.or(b).unwrap_or((0.0, 0));
                let [a, b] = worst(&high[own.clone()], &quirks[own]);
                more.parts.push(PartSays {
                    name: p.name.clone(),
                    material: p.stuff.name.clone(),
                    max_stress_mpa: best.0,
                    max_stress_at: samples.list[best.1 as usize].at,
                    safety: safe(a.or(b).map_or(0.0, |v| v.0)),
                    max_move_mm: solid.furthest(x, Some(i)).0,
                });
            }
        }
        // From here on nothing counts that sharpens without end.
        let counts: Vec<bool> = match judge.off {
            Some(off) => {
                let [away, sharp] = self.away(&quirks, off);
                let rest: Vec<bool> = sharp.iter().map(|s| !s).collect();
                more.corner = worst(&stress, &rest)[0].map(|(v, at)| Corner {
                    at: samples.list[at as usize].at,
                    stress_mpa: v,
                });
                let not: Vec<bool> = away.iter().map(|a| !a).collect();
                let [clear, _] = worst(&stress, &not);
                let [used, _] = worst(&high, &not);
                more.clear = clear.zip(used).map(|(s, u)| Clear {
                    stress_mpa: s.0,
                    at: samples.list[s.1 as usize].at,
                    safety: safe(u.0),
                    off_mm: off,
                    error: None,
                });
                if more.clear.is_some() {
                    away
                } else {
                    quirks.iter().map(|q| !q).collect()
                }
            }
            None => quirks.iter().map(|q| !q).collect(),
        };
        let not: Vec<bool> = counts.iter().map(|c| !c).collect();
        if let Some((l, name)) = self
            .layers
            .iter()
            .zip(&solid.pieces)
            .find_map(|(l, p)| l.as_ref().map(|l| (l, &p.stuff.name)))
        {
            let worst_of = |up: Option<P>, end: usize| {
                let all = peaks(samples, &|i| self.used(i, up)[end]);
                let [a, b] = worst(&all, &not);
                a.or(b).unwrap_or((0.0, 0))
            };
            let both = |up: Option<P>| [safe(worst_of(up, 1).0), safe(worst_of(up, 0).0)];
            let mut ways: Vec<Way> = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
                .into_iter()
                .map(|up| Way {
                    up,
                    safety: both(Some(up)),
                })
                .collect();
            ways.sort_by(|a, b| b.safety[0].total_cmp(&a.safety[0]));
            let (_, at) = worst_of(None, 1);
            let c = samples.list[at as usize].cell as usize;
            let piece = solid.cell[c].0 as usize;
            let layers_first = self.layers[piece].as_ref().is_some_and(|l| {
                let strength = solid.pieces[piece].stuff.strength_mpa;
                let [own, apart] = l.used(
                    c,
                    solid.soft[c],
                    self.stress(at as usize),
                    strength,
                    l.up,
                    l.across[0],
                );
                apart > own
            });
            more.print = Some(PrintSays {
                safety: both(None),
                across: l.across,
                layers_first,
                ways,
                source: if l.known {
                    l.source.into()
                } else {
                    format!("{} ({name})", l.source)
                },
            });
        }
        if let Some(repeat) = &judge.setup.repeat {
            more.life = Some(self.lasts(repeat, &not, &mut notes)?);
        }
        more.past = self.past(&counts);
        let report = Report {
            max_move_mm: max_move,
            max_move_at,
            max_stress_mpa: top.0,
            max_stress_at: samples.list[top.1 as usize].at,
            safety: safe(load),
            load_n: self.push.total,
            held_n: [0, 1, 2].map(|k| held.iter().map(|h| h[k]).sum()),
            grid: solid.pieces[0].cells.grid.dims(),
            cell_mm: solid.pieces[0].cells.grid.h,
            steps,
            settled: self.answer.settled,
            seconds: 0.0,
            notes,
            move_error: None,
            stress_error: None,
            withheld: solid.withheld.clone(),
            more,
        };
        Ok((report, field))
    }

    fn lasts(
        &self,
        repeat: &Repeat,
        not: &[bool],
        notes: &mut Vec<String>,
    ) -> Result<LifeSays, String> {
        let (solid, samples) = (&self.solid, &self.samples);
        if solid.links.iter().any(|l| l.pull > 0.0) {
            notes.push("How long it lasts takes the pull of the tightened screws to come and go with the loads, which is harsher than it is.".into());
        }
        let wears: Vec<Wear> = solid
            .pieces
            .iter()
            .map(|p| {
                let tris = p.cells.tris.iter().flatten();
                let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
                for v in tris {
                    for k in 0..3 {
                        (lo[k], hi[k]) = (lo[k].min(v[k]), hi[k].max(v[k]));
                    }
                }
                let thin = (0..3).map(|k| hi[k] - lo[k]).fold(f64::MAX, f64::min);
                Wear::of(&p.stuff.name, p.stuff.strength_mpa, repeat, thin)
            })
            .collect::<Result<_, _>>()?;
        // Half the swing, and the mean as the sum of the three pulls (Sines),
        // for a stress that goes down to `low` of itself and back.
        let swing = |i: usize| {
            let c = samples.list[i].cell as usize;
            let piece = solid.cell[c].0 as usize;
            let s = self.stress(i);
            let stuff = &solid.pieces[piece].stuff;
            // Layers pulled apart wear out as much sooner as they are weaker.
            let more = match &self.layers[piece] {
                Some(_) => self.used(i, None)[1] * stuff.strength_mpa / von_mises(s).max(1e-12),
                None => 1.0 / stuff.across_layers,
            };
            let sum = s[0] + s[1] + s[2];
            (
                piece,
                (1.0 - repeat.low) / 2.0 * von_mises(s) * more,
                (1.0 + repeat.low) / 2.0 * sum * more,
            )
        };
        // Judged by how often each lasts, as the parts may differ.
        let bad = peaks(samples, &|i| {
            let (p, a, m) = swing(i);
            let strength = solid.pieces[p].stuff.strength_mpa;
            wears[p].bad(a, m) / strength
        });
        let mut best: Option<([Option<f64>; 2], usize, u32)> = None;
        let ends = |t: [Option<f64>; 2]| t.map(|v| v.unwrap_or(f64::MAX));
        for (i, piece) in solid.pieces.iter().enumerate() {
            let own = piece.first..piece.first + piece.count;
            let [a, b] = worst(&bad[own.clone()], &not[own]);
            let Some((_, at)) = a.or(b) else { continue };
            let (_, a, m) = swing(at as usize);
            let t = wears[i].times(a, m);
            if best.is_none_or(|b| ends(t) < ends(b.0)) {
                best = Some((t, i, at));
            }
        }
        let (times, piece, at) = best.ok_or("There is nothing to wear out.")?;
        let (_, amplitude, mean) = swing(at as usize);
        let wear = &wears[piece];
        notes.extend(wear.careful.iter().cloned());
        let over = |t: Option<f64>| t.unwrap_or(wear.known()) >= repeat.times;
        let enough = match times.map(over) {
            [true, true] => "yes",
            [false, false] if times[1].is_some() => "no",
            _ => "maybe",
        };
        Ok(LifeSays {
            times,
            enough: enough.into(),
            wanted: repeat.times,
            amplitude_mpa: amplitude,
            mean_mpa: mean,
            at: samples.list[at as usize].at,
            factors: wear.factors.clone(),
            source: wear.source.clone(),
        })
    }

    /// What yielding does: how much of the material is past its strength, and
    /// how far the worst spot really stretches. Neuber: stress times stretch
    /// stays what the elastic answer says, while the stress stops at yield.
    fn past(&self, counts: &[bool]) -> Option<Past> {
        let (solid, samples) = (&self.solid, &self.samples);
        let used = |i: usize| self.used(i, None)[1];
        let (mut over, mut all) = (0.0, 0.0);
        for c in 0..solid.cell.len() {
            let own = samples.from[c] as usize..samples.from[c + 1] as usize;
            let count = own.len() as f64;
            let past = own.filter(|i| used(*i) > 1.0).count() as f64;
            let bulk = solid.share(c) * solid.piece(c).cells.grid.h.powi(3);
            if counts[c] {
                all += bulk;
                over += bulk * past / count.max(1.0);
            }
        }
        let not: Vec<bool> = counts.iter().map(|c| !c).collect();
        let [worst, _] = worst(&peaks(samples, &used), &not);
        let (most, at) = worst.filter(|w| w.0 > 1.0)?;
        let stuff = &solid.piece(samples.list[at as usize].cell as usize).stuff;
        let strain = 100.0 * stuff.strength_mpa * most * most / stuff.stiffness_mpa;
        let share = over / f64::max(all, 1e-300);
        let says = if printed(stuff) {
            "The plastic breaks or its layers part here rather than stretch, so past this load the answer stops being true: count the part as broken."
        } else if share < 0.02 {
            "Only a small spot gives. In a tough metal it stretches a little, stays bent by next to nothing, and hands its load to what is around it. A load that comes back often starts a crack there."
        } else {
            "So much of the part gives that the answer stops being true: it bends further than this says, and stays bent."
        };
        Some(Past {
            share,
            strain,
            says: says.into(),
        })
    }
}

/// The edges where two faces meet in a sharp inside corner. The small turns
/// between the flats of a round hole are none.
fn sharp(tris: &[[P; 3]]) -> Vec<[P; 2]> {
    type Key = [i64; 3];
    let key = |p: P| -> Key { p.map(|v| (v * 1e4).round() as i64) };
    let mut edges: HashMap<[Key; 2], (P, P)> = HashMap::new();
    let mut out = Vec::new();
    for t in tris {
        let sub = |a: P, b: P| -> P { std::array::from_fn(|k| a[k] - b[k]) };
        let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let size = length(n);
        if size == 0.0 {
            continue;
        }
        let n = n.map(|v| v / size);
        for e in 0..3 {
            let (a, b, other) = (t[e], t[(e + 1) % 3], t[(e + 2) % 3]);
            let (ka, kb) = (key(a), key(b));
            let name = if ka < kb { [ka, kb] } else { [kb, ka] };
            if let Some((m, there)) = edges.remove(&name) {
                // More than 30 degrees, and the other face rises out of this.
                if dot(&n, &m) < 0.866 && dot(&sub(there, a), &n) > 1e-6 {
                    out.push([a, b]);
                }
            } else {
                edges.insert(name, (n, other));
            }
        }
    }
    out
}

/// The answers of several parts on one grid.
fn one_field(own: &[Field]) -> Field {
    const MOST: f64 = 2.0e6;
    let end = |f: &Field, k: usize| f.origin[k] + (f.dims[k] as f32 - 0.5) * f.cell;
    let lo: [f32; 3] = std::array::from_fn(|k| {
        let all = own.iter().map(|f| f.origin[k] - f.cell / 2.0);
        all.fold(f32::MAX, f32::min)
    });
    let hi: [f32; 3] =
        std::array::from_fn(|k| own.iter().map(|f| end(f, k)).fold(f32::MIN, f32::max));
    let size = [0, 1, 2].map(|k| f64::from(hi[k] - lo[k]));
    let fine = own.iter().map(|f| f.cell as f64).fold(f64::MAX, f64::min);
    let cell = fine.max((size.iter().product::<f64>() / MOST).cbrt());
    let dims = size.map(|s| (s / cell).ceil().max(1.0) as usize);
    let origin = lo.map(|v| v + cell as f32 / 2.0);
    let mut data = vec![[0.0f32; 4]; dims.iter().product()];
    data.par_iter_mut().enumerate().for_each(|(i, out)| {
        let at = [i % dims[0], i / dims[0] % dims[1], i / (dims[0] * dims[1])];
        for f in own {
            let to: [f32; 3] = std::array::from_fn(|k| {
                let p = origin[k] + at[k] as f32 * cell as f32;
                ((p - f.origin[k]) / f.cell).round()
            });
            if (0..3).any(|k| to[k] < 0.0 || to[k] >= f.dims[k] as f32) {
                continue;
            }
            let to = to.map(|v| v as usize);
            let v = f.data[(to[2] * f.dims[1] + to[1]) * f.dims[0] + to[0]];
            if v != [0.0; 4] && (*out == [0.0; 4] || v[3] > out[3]) {
                *out = v;
            }
        }
    });
    Field {
        origin,
        cell: cell as f32,
        dims,
        data,
    }
}
