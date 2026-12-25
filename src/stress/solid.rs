//! One or more parts cut into second order cells (`quad`), each on a lattice
//! of its own, held, pushed and tied to each other, and the movements at which
//! everything balances.
//!
//! Finding those is conjugate gradients helped by four guesses added up:
//! - each place's leftover force over its own stiffness;
//! - for every cell the surface cuts, holds or ties, the exact answer for its
//!   twenty places with the rest held still. A cell with a sliver of material
//!   in it would otherwise take hundreds of steps by itself (de Prenter and
//!   others, "Condition number analysis and preconditioning of the finite
//!   cell method", 2017);
//! - the plain eight-cornered shapes over the same cells;
//! - a few hundred blocks of the parts moving and turning as wholes.
use super::cells::{Cells, FULL, NONE, P, Patch, Room};
use super::loads::{self, Grip, Pull, Spot};
use super::quad::{self, Bent, FREE, HALF, NODES, Quad, Stuff};
use super::solve::{STOPPED, dot_all, flip};
use super::{Heat, Hold, Load, Material, Wind, dot, length, small};
use crate::mesh::Mesh;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// The most cells, lattice points and cut cells of all parts together: a cut
/// cell takes some 15 kB.
const ROOM: Room = Room {
    solid: 150_000,
    lattice: 16_000_000,
    shapes: 60_000,
    rich: true,
};
/// How much stiffer than the material a firm hold is, for each
/// cell's size. A face held every way gives by a fiftieth of what a cell does,
/// which moves no answer by a thousandth; at 1000 it takes eight times the
/// steps. One that may slide costs little, so it is held harder.
const FIRM: f64 = 50.0;
const FIRM_SLIDE: f64 = 200.0;
/// The share of a cell's stiffness left where it is empty. Without it a cell
/// with a sliver in it is lost in rounding.
const GHOST: f64 = 1e-4;
const MAX_STEPS: usize = 20_000;
const MAX_BLOCKS: usize = 400;
const CHUNK: usize = 512;

pub(crate) type Six = [f64; 6];
type Half = Box<[f32]>;
type Moves = [f64; FREE];

/// One part of what is checked.
pub(crate) struct Made<'a> {
    pub name: &'a str,
    pub mesh: &'a Mesh,
    pub stuff: &'a Material,
    /// The way its layers are stacked and how much of its stiffness it keeps
    /// across them.
    pub layers: Option<(P, f64)>,
}

pub(crate) struct Piece {
    pub name: String,
    pub cells: Cells,
    pub stuff: Material,
    pub first: usize,
    pub count: usize,
    pub hard: Stuff,
    /// For each lattice number, the cell's, among all, or NONE.
    pub number: Vec<u32>,
    /// How each shape of cell shares a pull through it, and how it swells.
    shares: Vec<[[f64; 4]; NODES]>,
    leans: Vec<Vec<[[f64; 4]; 3]>>,
}

/// A bit of surface that is held, in its cell.
struct Held {
    cell: u32,
    w: [f64; NODES],
    way: Option<P>,
    /// N/mm.
    k: f64,
    to: P,
    hold: usize,
    at: P,
    area: f64,
}

/// Two bits of surface that face each other on two parts.
#[derive(Clone)]
pub(crate) struct Tie {
    pub cell: [u32; 2],
    pub w: [[f64; NODES]; 2],
    /// Out of the first part, into the second.
    pub n: P,
    pub area: f64,
    /// How far apart they are to begin with, mm.
    pub gap: f64,
    /// N/mm for each mm2: straight in, and along.
    pub hard: [f64; 2],
}

/// Something long that pulls on many places at once, such as a screw.
#[derive(Clone)]
pub(crate) struct Link {
    pub on: Vec<(u32, P)>,
    pub k: f64,
    /// The pull in it when it is not stretched, N.
    pub pull: f64,
}

pub(crate) struct Solid {
    pub quad: Quad,
    pub pieces: Vec<Piece>,
    /// For each cell: its part, its lattice number, its twenty places.
    pub cell: Vec<(u32, u32)>,
    pub nodes: Vec<[u32; NODES]>,
    pub place: Vec<P>,
    /// The cells round each place, as cell * 20 + which of its places.
    from: Vec<u32>,
    round: Vec<u32>,
    stiff: Vec<Half>,
    shape: Vec<u32>,
    /// The share of its stiffness and strength each cell has.
    pub soft: Vec<f64>,
    pub weak: Vec<f64>,
    pub swell: Vec<[f64; 4]>,
    /// The hold each place is pinned by, or NONE.
    pub pinned: Vec<u32>,
    held: Vec<Held>,
    grip_of: Vec<u32>,
    grips: Vec<Half>,
    pub ties: Vec<Tie>,
    tie_from: Vec<u32>,
    tie_round: Vec<u32>,
    pub links: Vec<Link>,
    /// A trace of stiffness to the ground for each part, N/mm on each place.
    pub ground: Vec<f64>,
    pub loose: bool,
    pub longest: f64,
    pub notes: Vec<String>,
    pub withheld: Vec<String>,
}

pub(crate) struct Push {
    pub f: Vec<f64>,
    pub total: P,
    /// Cells with a push put on by hand, and with any force on the surface.
    pub pushed: Vec<bool>,
    pub pressed: Vec<bool>,
}

pub(crate) struct Answer {
    pub x: Vec<f64>,
    pub steps: usize,
    pub settled: bool,
}

/// The stress at one place, MPa.
#[derive(Clone, Copy)]
pub(crate) struct Sample {
    pub cell: u32,
    /// The eighth of the cell it is in, bit k for the upper half along axis k.
    pub eighth: u8,
    pub at: [f32; 3],
    pub s: [f32; 6],
}

pub(crate) struct Samples {
    pub list: Vec<Sample>,
    /// Where each cell's begin.
    pub from: Vec<u32>,
}

fn wide(v: [f32; 3]) -> P {
    v.map(|v| v as f64)
}

/// Stress from the changes of movement less the swelling.
fn stress(hard: &Stuff, mut g: [f64; 9], swell: f64) -> Six {
    (0..3).for_each(|k| g[4 * k] -= swell);
    [0, 4, 8, 1, 5, 6].map(|i| dot(&hard[i], &g))
}

/// Cells, each with its neighbours' numbers, from any of its places.
fn index(l: usize, a: usize, cells: &Cells) -> (usize, usize) {
    if a < 8 {
        return (0, l + cells.grid.corner(a));
    }
    (1 + (a - 8) / 4, l + cells.grid.corner(quad::ends(a)[0]))
}

impl Solid {
    /// `cells` is how many go along the longest side of everything.
    pub fn new(made: &[Made], cells: u32, holds: &[Hold]) -> Result<Solid, String> {
        let mut notes = Vec::new();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        let mut solid = 0.0;
        for m in made {
            m.stuff.check()?;
            if m.mesh.tris.is_empty() {
                return Err("There is no solid to check.".into());
            }
            let (l, h) = m.mesh.bounds();
            solid += m.mesh.volume().abs();
            for k in 0..3 {
                lo[k] = lo[k].min(l[k]);
                hi[k] = hi[k].max(h[k]);
            }
        }
        let longest = (0..3).map(|k| (hi[k] - lo[k]) as f64).fold(0.0, f64::max);
        let mut size = longest / cells.clamp(4, 2000) as f64;
        // Room for all of them together.
        let most = 0.9 * ROOM.solid as f64;
        if made.len() > 1 && solid / size.powi(3) > most {
            size = (solid / most).cbrt();
        }
        let quad = Quad::new();
        let mut pieces: Vec<Piece> = Vec::new();
        for m in made {
            let (l, h) = m.mesh.bounds();
            let side = [0, 1, 2].map(|k| (h[k] - l[k]) as f64);
            let own = side.iter().copied().fold(0.0, f64::max);
            let thin = side.iter().copied().fold(f64::MAX, f64::min);
            let mut asked = (own / size).ceil().max(4.0);
            if made.len() > 1 && thin > 0.0 {
                asked = asked.max((own / thin).ceil()).min(2000.0);
            } else {
                asked = cells as f64;
            }
            let share = |all: usize| all / made.len();
            let room = Room {
                solid: share(ROOM.solid).max(8_000),
                lattice: share(ROOM.lattice),
                shapes: share(ROOM.shapes).max(4_000),
                rich: true,
            };
            let mut own_notes = Vec::new();
            let cells = Cells::within(m.mesh, asked as u32, room, &mut own_notes).map_err(|e| {
                if made.len() > 1 {
                    format!("{}: {e}", m.name)
                } else {
                    e
                }
            })?;
            for n in own_notes {
                notes.push(if made.len() > 1 {
                    format!("{}: {n}", m.name)
                } else {
                    n
                });
            }
            pieces.push(Piece {
                name: m.name.into(),
                number: vec![NONE; cells.grid.points()],
                cells,
                stuff: m.stuff.clone(),
                first: 0,
                count: 0,
                hard: quad::stuff(m.stuff.stiffness_mpa, m.stuff.poisson, m.layers),
                shares: Vec::new(),
                leans: Vec::new(),
            });
        }
        let mut s = Solid {
            quad,
            pieces,
            cell: Vec::new(),
            nodes: Vec::new(),
            place: Vec::new(),
            from: Vec::new(),
            round: Vec::new(),
            stiff: Vec::new(),
            shape: Vec::new(),
            soft: Vec::new(),
            weak: Vec::new(),
            swell: Vec::new(),
            pinned: Vec::new(),
            held: Vec::new(),
            grip_of: Vec::new(),
            grips: Vec::new(),
            ties: Vec::new(),
            tie_from: Vec::new(),
            tie_round: Vec::new(),
            links: Vec::new(),
            ground: vec![0.0; made.len()],
            loose: holds.is_empty(),
            longest,
            notes,
            withheld: Vec::new(),
        };
        s.trim(holds)?;
        s.join();
        s.hold(holds)?;
        Ok(s)
    }

    /// Leave out what hangs loose of a single part: pieces that nothing holds
    /// firmly, or all but the largest when nothing holds it at all.
    fn trim(&mut self, holds: &[Hold]) -> Result<(), String> {
        if self.pieces.len() > 1 {
            return Ok(());
        }
        let grips = self.gripped(holds, true)?;
        let part = &mut self.pieces[0];
        let bits = super::pieces(&part.cells);
        let grid = &part.cells.grid;
        let mut kept = vec![false; grid.points()];
        if holds.is_empty() {
            let largest = bits.iter().max_by_key(|p| p.len());
            largest.into_iter().flatten().for_each(|l| kept[*l] = true);
        } else {
            let mut own = vec![NONE; grid.points()];
            for (i, bit) in bits.iter().enumerate() {
                bit.iter().for_each(|l| own[*l] = i as u32);
            }
            let mut firm = vec![Firm::default(); bits.len()];
            for g in &grips[0] {
                let i = own[g.patch.cell as usize] as usize;
                firm[i].add(wide(g.patch.at), g.way);
            }
            for (bit, firm) in bits.iter().zip(&firm) {
                if firm.holds(1e-3 * grid.h) {
                    bit.iter().for_each(|l| kept[*l] = true);
                }
            }
        }
        let before = part.cells.volume;
        part.cells.keep(&kept);
        if part.cells.volume == 0.0 {
            return Err(if holds.iter().any(|h| matches!(h, Hold::Slide { .. })) {
                "The part can still slide or turn: the places it is held at do not stop every way it can go. Hold one more face."
            } else {
                "The part is only held at one spot or along one line, so it could still swing about it. Hold a wider patch."
            }
            .into());
        }
        if part.cells.volume < 0.9999 * before {
            let out = (1.0 - part.cells.volume / before) * 100.0;
            self.notes.push(if holds.is_empty() {
                format!("{out:.1}% of the part is not joined face to face to its largest piece, and was left out.")
            } else {
                format!("{out:.1}% of the part is not joined face to face to anything that is held firmly, and was left out.")
            });
        }
        Ok(())
    }

    /// The surface each hold takes, part by part. `all`: every hold must have
    /// some.
    fn gripped(&self, holds: &[Hold], all: bool) -> Result<Vec<Vec<Grip>>, String> {
        let bottom = |p: &Piece| {
            let z = p.cells.tris.iter().flatten().map(|v| v[2]);
            z.fold(f64::MAX, f64::min)
        };
        let lowest = self.pieces.iter().map(bottom).fold(f64::MAX, f64::min);
        let mut out: Vec<Vec<Grip>> = self.pieces.iter().map(|_| Vec::new()).collect();
        for (i, hold) in holds.iter().enumerate() {
            // What it stands on is flat, or else a cell's depth of it.
            let mut deep = lowest + 1e-3 * self.longest;
            let mut found: Vec<Vec<Grip>> = Vec::new();
            for _ in 0..2 {
                found = self
                    .pieces
                    .iter()
                    .map(|p| loads::grip(&p.cells, i, hold, deep))
                    .collect::<Result<_, _>>()?;
                let h = self
                    .pieces
                    .iter()
                    .map(|p| p.cells.grid.h)
                    .fold(0.0, f64::max);
                let down = found.iter().flatten().filter(|g| g.patch.normal[2] < -0.5);
                let flat: f64 = down.map(|g| g.patch.area as f64).sum();
                if !matches!(hold, Hold::Floor) || flat > 0.1 * h * h {
                    break;
                }
                deep = lowest + h;
            }
            let area: f64 = found.iter().flatten().map(|g| g.patch.area as f64).sum();
            if area == 0.0 {
                found = self.points(i, hold);
                if all && found.iter().all(|f| f.is_empty()) {
                    return Err(format!(
                        "Hold {} touches no part of the model. Move it onto the part.",
                        i + 1
                    ));
                }
            }
            for (out, found) in out.iter_mut().zip(found) {
                out.extend(found.into_iter().map(|mut g| {
                    g.hard = g.hard.map(|k| k / area.max(1e-9));
                    g
                }));
            }
        }
        Ok(out)
    }

    /// A hold whose box has no surface in it: an edge, a corner or a spot
    /// inside. The nearest surface to its middle and corners stands in, with
    /// next to no area.
    fn points(&self, i: usize, hold: &Hold) -> Vec<Vec<Grip>> {
        let mut out: Vec<Vec<Grip>> = self.pieces.iter().map(|_| Vec::new()).collect();
        let Hold::Box { lo, hi } = hold else {
            return out;
        };
        for (p, out) in self.pieces.iter().zip(&mut out) {
            for a in 0..9 {
                let at = [0, 1, 2].map(|k| match a {
                    8 => (lo[k] + hi[k]) as f64 / 2.0,
                    _ if a >> k & 1 == 1 => hi[k] as f64,
                    _ => lo[k] as f64,
                });
                let (on, off) = p.cells.nearest(at);
                if off > 0.5 * p.cells.grid.h {
                    continue;
                }
                let near = p.cells.near(on, 0.3 * p.cells.grid.h);
                if let Some(patch) = near.first() {
                    out.push(Grip {
                        patch: Patch {
                            at: on.map(|v| v as f32),
                            area: (0.01 * p.cells.grid.h.powi(2)) as f32,
                            ..*patch
                        },
                        hold: i,
                        way: None,
                        hard: None,
                        to: [0.0; 3],
                    });
                }
            }
        }
        out
    }

    /// Number the cells and their places, and work out each shape of cell.
    fn join(&mut self) {
        for (p, piece) in self.pieces.iter_mut().enumerate() {
            let cells = &mut piece.cells;
            let list = cells.list();
            piece.first = self.cell.len();
            piece.count = list.len();
            let points = cells.grid.points();
            let mut id = vec![vec![NONE; points]; 4];
            for l in &list {
                piece.number[*l as usize] = self.cell.len() as u32;
                self.cell.push((p as u32, *l));
                let (l, h) = (*l as usize, cells.grid.h);
                let nodes = std::array::from_fn(|a| {
                    let (kind, at) = index(l, a, cells);
                    let id = &mut id[kind][at];
                    if *id == NONE {
                        *id = self.place.len() as u32;
                        let c = cells.grid.centre(l);
                        let p = quad::place(a);
                        self.place.push([0, 1, 2].map(|k| c[k] + p[k] * h / 2.0));
                    }
                    *id
                });
                self.nodes.push(nodes);
            }
            let base = self.stiff.len() as u32;
            let h = cells.grid.h;
            // Only the shapes still in use.
            let mut used = vec![false; cells.rich.len()];
            used[0] = true;
            list.iter()
                .for_each(|l| used[cells.shape[*l as usize] as usize] = true);
            let quad = &self.quad;
            let made: Vec<Half> = cells
                .rich
                .par_iter()
                .zip(&used)
                .map(|(m, used)| match used {
                    true => {
                        let full = &cells.rich[0];
                        let m = std::array::from_fn(|i| m[i] + GHOST * (full[i] - m[i]));
                        let k = quad.stiff(&m, &piece.hard, h);
                        k.iter().map(|v| *v as f32).collect()
                    }
                    false => Box::default(),
                })
                .collect();
            self.stiff.extend(made);
            piece.shares = cells.rich.par_iter().map(|m| quad.shares(m)).collect();
            piece.leans = cells.rich.par_iter().map(|m| quad.leans(m)).collect();
            cells.rich = Vec::new();
            self.shape
                .extend(list.iter().map(|l| base + cells.shape[*l as usize]));
        }
        self.soft = vec![1.0; self.cell.len()];
        self.weak = vec![1.0; self.cell.len()];
        self.grip_of = vec![NONE; self.cell.len()];
        self.pinned = vec![NONE; self.place.len()];
        let mut from = vec![0u32; self.place.len() + 1];
        self.nodes
            .iter()
            .flatten()
            .for_each(|n| from[*n as usize + 1] += 1);
        (0..self.place.len()).for_each(|n| from[n + 1] += from[n]);
        let mut next = from.clone();
        self.round = vec![0; NODES * self.nodes.len()];
        for (c, nodes) in self.nodes.iter().enumerate() {
            for (a, n) in nodes.iter().enumerate() {
                self.round[next[*n as usize] as usize] = (c * NODES + a) as u32;
                next[*n as usize] += 1;
            }
        }
        self.from = from;
        self.tie_from = vec![0; self.cell.len() + 1];
    }

    fn about(&self, n: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let list = &self.round[self.from[n] as usize..self.from[n + 1] as usize];
        list.iter()
            .map(|r| (*r as usize / NODES, *r as usize % NODES))
    }

    pub fn whole(&self, c: usize) -> bool {
        let (p, l) = self.cell[c];
        self.pieces[p as usize].cells.shape[l as usize] == FULL
    }

    pub fn piece(&self, c: usize) -> &Piece {
        &self.pieces[self.cell[c].0 as usize]
    }

    pub fn share(&self, c: usize) -> f64 {
        let (p, l) = self.cell[c];
        self.pieces[p as usize].cells.share(l as usize)
    }

    /// The cell a bit of surface is on, and how its places share what is put
    /// there.
    pub fn on(&self, piece: usize, patch: &Patch) -> Option<(usize, [f64; NODES])> {
        let p = &self.pieces[piece];
        let c = p.number[patch.cell as usize];
        (c != NONE).then(|| {
            let at = p.cells.grid.local(patch.cell as usize, wide(patch.at));
            (c as usize, self.quad.weights(at))
        })
    }

    /// Pin the places that lie in a hold and tie down the surface in it.
    fn hold(&mut self, holds: &[Hold]) -> Result<(), String> {
        if holds.is_empty() {
            return Ok(());
        }
        // Inside a box everything is still, not only the surface.
        for (i, hold) in holds.iter().enumerate() {
            let Hold::Box { lo, hi } = hold else { continue };
            for n in 0..self.place.len() {
                let p = self.place[n];
                let slack = 1e-3 * self.longest / 100.0;
                let inside =
                    (0..3).all(|k| p[k] >= lo[k] as f64 - slack && p[k] <= hi[k] as f64 + slack);
                if inside && self.about(n).all(|(c, _)| self.whole(c)) {
                    self.pinned[n] = i as u32;
                }
            }
        }
        let grips = self.gripped(holds, false)?;
        let mut mats: HashMap<u32, Box<[f64; HALF]>> = HashMap::new();
        for (p, grips) in grips.iter().enumerate() {
            for g in grips {
                let Some((c, w)) = self.on(p, &g.patch) else {
                    continue;
                };
                let still = |a: usize| self.pinned[self.nodes[c][a] as usize] != NONE;
                if (0..NODES).all(|a| w[a].abs() < 1e-6 || still(a)) {
                    continue;
                }
                let part = &self.pieces[p];
                let firm = if g.way.is_some() { FIRM_SLIDE } else { FIRM };
                let firm = firm * part.stuff.stiffness_mpa / part.cells.grid.h;
                let k = g.hard.unwrap_or(firm) * g.patch.area as f64;
                let m = mats
                    .entry(c as u32)
                    .or_insert_with(|| Box::new([0.0; HALF]));
                spring(&w, &w, g.way, k, m);
                self.held.push(Held {
                    cell: c as u32,
                    w,
                    way: g.way,
                    k,
                    to: g.to,
                    hold: g.hold,
                    at: wide(g.patch.at),
                    area: g.patch.area as f64,
                });
            }
        }
        for (c, m) in mats {
            self.grip_of[c as usize] = self.grips.len() as u32;
            self.grips.push(m.iter().map(|v| *v as f32).collect());
        }
        Ok(())
    }

    /// Whether each part is held well enough by itself, and where it is not.
    pub fn firm(&self) -> Vec<bool> {
        let mut firm = vec![Firm::default(); self.pieces.len()];
        for h in &self.held {
            firm[self.cell[h.cell as usize].0 as usize].add(h.at, h.way);
        }
        for (n, pin) in self.pinned.iter().enumerate() {
            if *pin != NONE
                && let Some((c, _)) = self.about(n).next()
            {
                firm[self.cell[c].0 as usize].add(self.place[n], None);
            }
        }
        firm.iter().map(|f| f.holds(1e-4 * self.longest)).collect()
    }

    /// Take the part's temperatures in.
    pub fn warm(&mut self, heat: &Heat) -> Result<(), String> {
        heat.hot.check()?;
        let mut hottest = f64::MIN;
        for c in 0..self.cell.len() {
            let (p, l) = self.cell[c];
            let grid = &self.pieces[p as usize].cells.grid;
            let t: [f64; 8] =
                std::array::from_fn(|a| heat.field.at(grid.point(l as usize + grid.corner(a))));
            let mean = t.iter().sum::<f64>() / 8.0;
            if !mean.is_finite() {
                return Err("The part's temperatures are not proper numbers.".into());
            }
            hottest = hottest.max(mean);
            let warm = heat.hot.at(mean);
            self.soft[c] *= warm.stiffness;
            self.weak[c] *= warm.strength;
            // What holds a cell stays as much stiffer than the cell.
            let grip = self.grip_of[c];
            if grip != NONE {
                let by = warm.stiffness as f32;
                self.grips[grip as usize].iter_mut().for_each(|v| *v *= by);
            }
            let e = t.map(|t| heat.hot.swell(t));
            let mut swell = [e.iter().sum::<f64>() / 8.0, 0.0, 0.0, 0.0];
            for (a, e) in e.iter().enumerate() {
                for k in 0..3 {
                    swell[k + 1] += if a >> k & 1 == 1 { e / 8.0 } else { -e / 8.0 };
                }
            }
            self.swell.push(swell);
        }
        for h in &mut self.held {
            h.k *= heat.hot.at(heat.field.at(h.at)).stiffness;
        }
        if hottest > heat.hot.limit_c {
            self.withheld.push(format!(
                "safety: the part reaches {hottest:.0} C, and there are no figures for {} above {:.0} C. It is weaker than this says.",
                self.pieces[0].stuff.name, heat.hot.limit_c
            ));
        }
        Ok(())
    }

    /// Put the ties in place of those there were.
    pub fn tie(&mut self, ties: Vec<Tie>) {
        let mut from = vec![0u32; self.cell.len() + 1];
        let ends = |t: &Tie| t.cell;
        ties.iter()
            .flat_map(ends)
            .for_each(|c| from[c as usize + 1] += 1);
        (0..self.cell.len()).for_each(|c| from[c + 1] += from[c]);
        let mut next = from.clone();
        self.tie_round = vec![0; 2 * ties.len()];
        for (t, tie) in ties.iter().enumerate() {
            for (side, c) in tie.cell.iter().enumerate() {
                self.tie_round[next[*c as usize] as usize] = (2 * t + side) as u32;
                next[*c as usize] += 1;
            }
        }
        self.tie_from = from;
        self.ties = ties;
    }

    /// How far apart the two sides of a tie have moved.
    pub fn apart(&self, t: &Tie, x: &[f64]) -> P {
        let mut d = [0.0; 3];
        for (side, sign) in [(0, -1.0), (1, 1.0)] {
            for (w, n) in t.w[side].iter().zip(&self.nodes[t.cell[side] as usize]) {
                (0..3).for_each(|k| d[k] += sign * w * x[3 * *n as usize + k]);
            }
        }
        d
    }

    fn moves(&self, c: usize, x: &[f64]) -> Moves {
        let mut u = [0.0; FREE];
        for (a, n) in self.nodes[c].iter().enumerate() {
            let n = 3 * *n as usize;
            u[3 * a..3 * a + 3].copy_from_slice(&x[n..n + 3]);
        }
        u
    }

    /// The forces a cell puts up by itself.
    fn answers(&self, c: usize, mut u: Moves) -> Moves {
        let mut f = [0.0; FREE];
        let grip = self.grip_of[c];
        let mut more = [0.0; FREE];
        if grip != NONE {
            quad::half_times(&self.grips[grip as usize], &u, 1.0, &mut more);
        }
        self.quad.still(&mut u);
        quad::half_times(
            &self.stiff[self.shape[c] as usize],
            &u,
            self.soft[c],
            &mut f,
        );
        self.quad.still(&mut f);
        if grip != NONE {
            f.iter_mut().zip(more).for_each(|(f, m)| *f += m);
        }
        f
    }

    /// The forces that go with the movements `x`, nothing where it is pinned.
    pub fn apply(&self, x: &[f64], room: &mut Vec<Moves>, out: &mut [f64], pins: bool) {
        let pulls: Vec<P> = self
            .ties
            .par_iter()
            .with_min_len(256)
            .map(|t| {
                let d = self.apart(t, x);
                let along = dot(&d, &t.n);
                [0, 1, 2].map(|k| {
                    t.area * (t.hard[0] * along * t.n[k] + t.hard[1] * (d[k] - along * t.n[k]))
                })
            })
            .collect();
        room.resize(self.cell.len(), [0.0; FREE]);
        room.par_iter_mut()
            .with_min_len(16)
            .enumerate()
            .for_each(|(c, f)| {
                *f = self.answers(c, self.moves(c, x));
                for r in &self.tie_round[self.tie_from[c] as usize..self.tie_from[c + 1] as usize] {
                    let (t, side) = (*r as usize / 2, *r as usize % 2);
                    let sign = if side == 0 { -1.0 } else { 1.0 };
                    for (a, w) in self.ties[t].w[side].iter().enumerate() {
                        (0..3).for_each(|k| f[3 * a + k] += sign * w * pulls[t][k]);
                    }
                }
            });
        let room = &*room;
        out.par_chunks_mut(3 * CHUNK)
            .enumerate()
            .for_each(|(chunk, out)| {
                for (i, out) in out.chunks_exact_mut(3).enumerate() {
                    let n = chunk * CHUNK + i;
                    let mut sum = [0.0; 3];
                    if !pins || self.pinned[n] == NONE {
                        for (c, a) in self.about(n) {
                            (0..3).for_each(|k| sum[k] += room[c][3 * a + k]);
                        }
                    }
                    out.copy_from_slice(&sum);
                }
            });
        for l in &self.links {
            let far: f64 = l.on.iter().map(|(n, w)| self.along(*n, w, x)).sum();
            for (n, w) in &l.on {
                (0..3).for_each(|k| out[3 * *n as usize + k] += l.k * far * w[k]);
            }
        }
        if self.ground.iter().any(|g| *g > 0.0) {
            for p in &self.pieces {
                let g = self.ground[self.cell[p.first].0 as usize];
                for n in self.own(p) {
                    (0..3).for_each(|k| out[3 * n + k] += g * x[3 * n + k]);
                }
            }
        }
        if pins && (!self.links.is_empty()) {
            for (n, pin) in self.pinned.iter().enumerate() {
                if *pin != NONE {
                    out[3 * n..3 * n + 3].fill(0.0);
                }
            }
        }
    }

    fn along(&self, n: u32, w: &P, x: &[f64]) -> f64 {
        dot(w, &x[3 * n as usize..3 * n as usize + 3])
    }

    /// The places of a part: they are numbered part by part.
    pub fn own(&self, p: &Piece) -> std::ops::Range<usize> {
        let first = self.nodes[p.first][0] as usize;
        let end = self
            .nodes
            .get(p.first + p.count)
            .map_or(self.place.len(), |n| n[0] as usize);
        first..end
    }

    /// The forces with which something that pulls all through the parts pulls
    /// on their places: `at` gives it anywhere, per tonne, and changes along
    /// straight lines.
    pub fn weigh(&self, at: &(dyn Fn(P) -> P + Sync)) -> Vec<f64> {
        let mut f = vec![0.0; 3 * self.place.len()];
        for (c, (p, l)) in self.cell.iter().enumerate() {
            let p = &self.pieces[*p as usize];
            let (grid, l) = (&p.cells.grid, *l as usize);
            let by = p.stuff.density_g_cm3 * 1e-9 * grid.h.powi(3);
            let mid = grid.centre(l);
            let here = at(mid);
            let more: [P; 3] = std::array::from_fn(|k| {
                let mut q = mid;
                q[k] += grid.h / 2.0;
                let there = at(q);
                [0, 1, 2].map(|j| there[j] - here[j])
            });
            let shares = &p.shares[p.cells.shape[l] as usize];
            for (n, w) in self.nodes[c].iter().zip(shares) {
                for k in 0..3 {
                    let own = here[k] * w[0] + (0..3).map(|j| more[j][k] * w[j + 1]).sum::<f64>();
                    f[3 * *n as usize + k] += by * own;
                }
            }
        }
        f
    }

    fn weighty(&self) -> Result<(), String> {
        let fine = |p: &Piece| p.stuff.density_g_cm3.is_finite() && p.stuff.density_g_cm3 > 0.0;
        if self.pieces.iter().all(fine) {
            return Ok(());
        }
        Err("Weight, spinning, speeding up and vibration need a material with a density above zero.".into())
    }

    /// Everything that pushes, as forces on the places.
    pub fn push(
        &self,
        list: &[Load],
        wind: Option<&Wind>,
        notes: &mut Vec<String>,
    ) -> Result<Push, String> {
        let all: Vec<&Cells> = self.pieces.iter().map(|p| &p.cells).collect();
        loads::check(&all, list)?;
        // Which part takes a load that is for one alone.
        let owner: Vec<usize> = list
            .iter()
            .map(|l| {
                if all.len() == 1 {
                    return 0;
                }
                let best = |key: &dyn Fn(&Cells) -> f64| {
                    let mut best = (f64::MAX, 0);
                    for (i, c) in all.iter().enumerate() {
                        let v = key(c);
                        if v < best.0 {
                            best = (v, i);
                        }
                    }
                    best.1
                };
                match l {
                    Load::Force { at, .. } | Load::Torque { at, .. } => {
                        best(&|c| c.nearest(wide(*at)).1)
                    }
                    Load::Carry { lo, hi, facing, .. } => best(&|c| {
                        let found = loads::chosen(c, *lo, *hi, *facing);
                        -found.iter().map(|p| p.area as f64).sum::<f64>()
                    }),
                    Load::Bearing { lo, hi, .. } => best(&|c| {
                        let found = loads::chosen(c, *lo, *hi, None);
                        -found.iter().map(|p| p.area as f64).sum::<f64>()
                    }),
                    _ => 0,
                }
            })
            .collect();
        let mut push = Push {
            f: vec![0.0; 3 * self.place.len()],
            total: [0.0; 3],
            pushed: vec![false; self.cell.len()],
            pressed: vec![false; self.cell.len()],
        };
        for p in 0..self.pieces.len() {
            let cells = &self.pieces[p].cells;
            let mut spots = loads::surface(cells, list, &|i| owner[i] == p, notes)?;
            if let Some(wind) = wind {
                spots.extend(super::blown(cells, wind)?);
            }
            for s in &spots {
                self.put(p, s, &mut push);
            }
        }
        let pull: Pull = loads::pull(list)?;
        if pull.any {
            self.weighty()?;
            let body = self.weigh(&|p| pull.at(p));
            push.f.iter_mut().zip(body).for_each(|(f, b)| *f += b);
        }
        for v in push.f.chunks_exact(3) {
            (0..3).for_each(|k| push.total[k] += v[k]);
        }
        Ok(push)
    }

    fn put(&self, piece: usize, s: &Spot, push: &mut Push) {
        let Some((c, w)) = self.on(piece, &s.patch) else {
            return;
        };
        for (n, w) in self.nodes[c].iter().zip(w) {
            (0..3).for_each(|k| push.f[3 * *n as usize + k] += w * s.force[k]);
        }
        let touched = if s.pushed {
            &mut push.pushed
        } else {
            &mut push.pressed
        };
        touched[c] = true;
    }

    /// The forces that come with how the parts are set up and not from
    /// outside: swelling, holds that are moved, gaps and screws.
    pub fn settle(&self) -> Vec<f64> {
        let mut f = vec![0.0; 3 * self.place.len()];
        for (c, swell) in self.swell.iter().enumerate() {
            let (p, l) = self.cell[c];
            let p = &self.pieces[p as usize];
            let by = self.soft[c] * 2.0 * p.cells.grid.h.powi(2);
            // What an even swelling of 1 would push back with, both ways.
            let push: [[f64; 3]; 3] = std::array::from_fn(|i| {
                std::array::from_fn(|q| (0..3).map(|k| p.hard[3 * i + q][4 * k]).sum())
            });
            let leans = &p.leans[p.cells.shape[l as usize] as usize];
            for (n, lean) in self.nodes[c].iter().zip(leans) {
                for i in 0..3 {
                    for q in 0..3 {
                        let own: f64 = (0..4).map(|j| lean[q][j] * swell[j]).sum();
                        f[3 * *n as usize + i] += by * push[i][q] * own;
                    }
                }
            }
        }
        for h in self.held.iter().filter(|h| h.to != [0.0; 3]) {
            let to = match h.way {
                Some(n) => n.map(|v| v * dot(&h.to, &n)),
                None => h.to,
            };
            for (n, w) in self.nodes[h.cell as usize].iter().zip(&h.w) {
                (0..3).for_each(|k| f[3 * *n as usize + k] += h.k * w * to[k]);
            }
        }
        for t in self.ties.iter().filter(|t| t.gap != 0.0) {
            let by = t.area * t.hard[0] * t.gap;
            for (side, sign) in [(0, 1.0), (1, -1.0)] {
                for (n, w) in self.nodes[t.cell[side] as usize].iter().zip(&t.w[side]) {
                    (0..3).for_each(|k| f[3 * *n as usize + k] += sign * by * w * t.n[k]);
                }
            }
        }
        for l in &self.links {
            for (n, w) in &l.on {
                (0..3).for_each(|k| f[3 * *n as usize + k] -= l.pull * w[k]);
            }
        }
        f
    }

    /// The six ways to move as a whole.
    fn rigid(&self) -> [Vec<f64>; 6] {
        let mid = self.middle();
        std::array::from_fn(|w| self.place.iter().flat_map(|p| way(w, *p, mid)).collect())
    }

    fn middle(&self) -> P {
        let mut mid = [0.0; 3];
        for p in &self.place {
            (0..3).for_each(|k| mid[k] += p[k] / self.place.len() as f64);
        }
        mid
    }

    /// Make the forces on a part that nothing holds balance, by letting it
    /// speed up a little as a whole. They must nearly do so already.
    pub fn balance(&self, push: &mut Push, notes: &mut Vec<String>) -> Result<(), String> {
        self.weighty()?;
        let ways = self.rigid();
        let mid = self.middle();
        let heavy: Vec<Vec<f64>> = (0..6).map(|w| self.weigh(&|p| way(w, p, mid))).collect();
        let inertia: [[f64; 6]; 6] =
            std::array::from_fn(|a| std::array::from_fn(|b| dot(&ways[a], &heavy[b])));
        let off: [[f64; 1]; 6] = std::array::from_fn(|a| [dot(&ways[a], &push.f)]);
        let size: f64 = push.f.chunks_exact(3).map(|f| dot(f, f).sqrt()).sum();
        let arm = self.longest / 2.0;
        let worst = (0..6)
            .map(|a| off[a][0].abs() / if a < 3 { 1.0 } else { arm })
            .fold(0.0, f64::max)
            / size.max(1e-300);
        if worst > 0.05 {
            return Err(super::NOTHING_HOLDS.into());
        }
        if worst > 0.001 {
            notes.push(format!(
                "Nothing holds the part and the loads are {:.1}% out of balance. The rest was taken up by letting the whole part speed up a little.",
                worst * 100.0
            ));
        }
        for (heavy, speed) in heavy.iter().zip(small(inertia, off)) {
            for (f, h) in push.f.iter_mut().zip(heavy) {
                *f -= speed[0] * h;
            }
        }
        Ok(())
    }

    /// Where a loose part ends up means nothing: take off how it moved and
    /// turned as a whole.
    fn centre(&self, x: &mut [f64]) {
        let ways = self.rigid();
        let own = std::array::from_fn(|a| std::array::from_fn(|b| dot(&ways[a], &ways[b])));
        let off: [[f64; 1]; 6] = std::array::from_fn(|a| [dot(&ways[a], x)]);
        for (way, by) in ways.iter().zip(small(own, off)) {
            for (x, w) in x.iter_mut().zip(way) {
                *x -= by[0] * w;
            }
        }
    }

    /// Find the movements at which everything balances the forces `f`.
    pub fn solve(
        &self,
        guess: &Guess,
        f: &[f64],
        start: Option<&[f64]>,
        tolerance: f64,
        cancel: &AtomicBool,
        progress: &(dyn Fn(f32) + Sync),
    ) -> Result<Answer, String> {
        const SPAN: usize = 3 * CHUNK;
        let mut left = f.to_vec();
        let mut room = Vec::new();
        for (left, pin) in left.chunks_exact_mut(3).zip(&self.pinned) {
            if *pin != NONE {
                left.fill(0.0);
            }
        }
        let size = dot_all(&left, &left).sqrt();
        let mut x = vec![0.0; f.len()];
        if size == 0.0 {
            return Ok(Answer {
                x,
                steps: 0,
                settled: true,
            });
        }
        let mut pulled = vec![0.0; f.len()];
        if let Some(start) = start {
            x.copy_from_slice(start);
            self.apply(&x, &mut room, &mut pulled, true);
            left.iter_mut().zip(&pulled).for_each(|(l, p)| *l -= p);
        }
        let mut eased = vec![0.0; f.len()];
        guess.at(self, &left, &mut eased);
        let mut way = eased.clone();
        let mut power = dot_all(&left, &eased);
        let mut done = 0f32;
        let mut settled = dot_all(&left, &left).sqrt() <= tolerance * size;
        let mut steps = 0;
        while !settled && steps < MAX_STEPS {
            if steps % 4 == 0 {
                if cancel.load(Ordering::Relaxed) {
                    return Err(STOPPED.into());
                }
                progress(done);
            }
            self.apply(&way, &mut room, &mut pulled, true);
            let bend = dot_all(&pulled, &way);
            if bend.is_nan() || bend <= 0.0 {
                break;
            }
            let far = power / bend;
            steps += 1;
            x.par_chunks_mut(SPAN)
                .zip(left.par_chunks_mut(SPAN))
                .zip(way.par_chunks(SPAN).zip(pulled.par_chunks(SPAN)))
                .for_each(|((x, left), (way, pulled))| {
                    for ((x, way), (left, pulled)) in
                        x.iter_mut().zip(way).zip(left.iter_mut().zip(pulled))
                    {
                        *x += far * way;
                        *left -= far * pulled;
                    }
                });
            let now = dot_all(&left, &left).sqrt();
            settled = now <= tolerance * size;
            let near = (size / now.max(1e-300)).log10() / -tolerance.log10();
            done = done.max(near as f32).min(0.99);
            guess.at(self, &left, &mut eased);
            let next = dot_all(&left, &eased);
            let keep = next / power;
            power = next;
            way.par_chunks_mut(SPAN)
                .zip(eased.par_chunks(SPAN))
                .for_each(|(way, eased)| {
                    for (way, eased) in way.iter_mut().zip(eased) {
                        *way = eased + keep * *way;
                    }
                });
        }
        if settled && steps > 0 {
            // The solver's own tally is not taken on trust.
            self.apply(&x, &mut room, &mut pulled, true);
            let off = pulled.iter().zip(f).zip(0..).map(|((p, f), i)| {
                if self.pinned[i / 3] == NONE {
                    (p - f).powi(2)
                } else {
                    0.0
                }
            });
            settled = off.sum::<f64>().sqrt() <= 100.0 * tolerance * size;
        }
        if self.loose {
            self.centre(&mut x);
        }
        Ok(Answer { x, steps, settled })
    }

    /// What each hold pushes back with, N.
    pub fn reactions(&self, x: &[f64], f: &[f64], holds: usize) -> Vec<P> {
        let mut out = vec![[0.0; 3]; holds];
        let mut pulled = vec![0.0; x.len()];
        self.apply(x, &mut Vec::new(), &mut pulled, false);
        for (n, pin) in self.pinned.iter().enumerate().filter(|p| *p.1 != NONE) {
            (0..3).for_each(|k| out[*pin as usize][k] += pulled[3 * n + k] - f[3 * n + k]);
        }
        for h in &self.held {
            let mut d = h.to.map(|v| -v);
            for (n, w) in self.nodes[h.cell as usize].iter().zip(&h.w) {
                (0..3).for_each(|k| d[k] += w * x[3 * *n as usize + k]);
            }
            if let Some(n) = h.way {
                d = n.map(|v| v * dot(&d, &n));
            }
            (0..3).for_each(|k| out[h.hold][k] -= h.k * d[k]);
        }
        out
    }

    // ---- Stress ----

    fn bent(&self, c: usize, x: &[f64]) -> Bent {
        self.quad
            .bent(&self.moves(c, x), self.piece(c).cells.grid.h)
    }

    fn stress_in(&self, c: usize, bent: &Bent, p: P) -> Six {
        let swell = self
            .swell
            .get(c)
            .map_or(0.0, |s| s[0] + (0..3).map(|k| s[k + 1] * p[k]).sum::<f64>());
        stress(&self.piece(c).hard, bent.at(p), swell).map(|v| v * self.soft[c])
    }

    /// Eight places in a cell's material, as far from its middle as that
    /// spreads: where the stress in it is truest.
    fn best(&self, c: usize) -> [P; 8] {
        let (p, l) = self.cell[c];
        let cells = &self.pieces[p as usize].cells;
        let m = &cells.moments[cells.shape[l as usize] as usize];
        let heart = cells.heart(l as usize);
        let wide: P = std::array::from_fn(|k| {
            let second = m[2 * 3usize.pow(k as u32)] / m[0];
            (second - heart[k] * heart[k]).max(1e-6).sqrt()
        });
        std::array::from_fn(|a| {
            [0, 1, 2].map(|k| {
                let side = if a >> k & 1 == 1 { 1.0 } else { -1.0 };
                (heart[k] + side * wide[k]).clamp(-1.0, 1.0)
            })
        })
    }

    /// The stress about a cell as the smooth curve that fits it and its
    /// neighbours best, from its centre in half cells: the constant, three
    /// slopes and six squares.
    fn fitted(&self, c: usize, bents: &[Bent]) -> [Six; 10] {
        let (p, l) = self.cell[c];
        let piece = &self.pieces[p as usize];
        let grid = &piece.cells.grid;
        let steps = [1, grid.m[0], grid.m[0] * grid.m[1]];
        let mut a = [[0.0; 10]; 10];
        let mut b = [[0.0; 6]; 10];
        // What is close counts for most: a peak must not be ironed out.
        let heart = piece.cells.heart(l as usize);
        let wide = 1.5f64.powi(2);
        for q in 0..27usize {
            let i = [q % 3, q / 3 % 3, q / 9];
            let to = l as usize + (0..3).map(|k| i[k] * steps[k]).sum::<usize>()
                - steps.iter().sum::<usize>();
            let n = piece.number[to];
            if n == NONE {
                continue;
            }
            let much = self.share(n as usize).powi(2);
            for spot in self.best(n as usize) {
                let s = self
                    .stress_in(n as usize, &bents[n as usize], spot)
                    .map(|v| v / self.soft[n as usize]);
                let at = [0, 1, 2].map(|k| 2.0 * (i[k] as f64 - 1.0) + spot[k]);
                let off: f64 = (0..3).map(|k| (at[k] - heart[k]).powi(2)).sum();
                let by = much * (-off / wide).exp();
                let at = curve(at);
                for r in 0..10 {
                    (0..10).for_each(|c| a[r][c] += by * at[r] * at[c]);
                    (0..6).for_each(|j| b[r][j] += by * at[r] * s[j]);
                }
            }
        }
        let hold = 1e-3 * a[0][0];
        (4..10).for_each(|k| a[k][k] += hold);
        small(a, b)
    }

    /// The stress at the places in each cell that matter: the middle of each
    /// eighth, the sides open to the air, and the true surface. `loaded` are
    /// the cells where something presses on the surface; elsewhere nothing can
    /// pull or rub across it.
    pub fn samples(&self, x: &[f64], loaded: &[bool]) -> Samples {
        let bents: Vec<Bent> = (0..self.cell.len())
            .into_par_iter()
            .map(|c| self.bent(c, x))
            .collect();
        let fits: Vec<[Six; 10]> = (0..self.cell.len())
            .into_par_iter()
            .map(|c| self.fitted(c, &bents))
            .collect();
        let lists: Vec<Vec<Sample>> = (0..self.cell.len())
            .into_par_iter()
            .map(|c| self.sample(c, &fits, loaded))
            .collect();
        let mut from = vec![0u32];
        let mut sum = 0;
        for l in &lists {
            sum += l.len() as u32;
            from.push(sum);
        }
        Samples {
            list: lists.into_iter().flatten().collect(),
            from,
        }
    }

    /// A cell and those round it, and how far off each is in half cells.
    fn beside(&self, c: usize) -> Vec<(usize, P)> {
        let (p, l) = self.cell[c];
        let piece = &self.pieces[p as usize];
        let m = piece.cells.grid.m;
        let steps = [1, m[0], m[0] * m[1]];
        let to = |q: usize| {
            let i = [q % 3, q / 3 % 3, q / 9];
            let at = l as usize + (0..3).map(|k| i[k] * steps[k]).sum::<usize>()
                - steps.iter().sum::<usize>();
            let n = piece.number[at];
            (n != NONE).then(|| (n as usize, i.map(|i| 2.0 * (i as f64 - 1.0))))
        };
        (0..27).filter_map(to).collect()
    }

    fn sample(&self, c: usize, fits: &[[Six; 10]], loaded: &[bool]) -> Vec<Sample> {
        let (p, l) = (self.cell[c].0, self.cell[c].1 as usize);
        let cells = &self.pieces[p as usize].cells;
        let grid = &cells.grid;
        let mid = grid.centre(l);
        let mut out = Vec::new();
        let mut keep = |p: P, s: Six| {
            out.push(Sample {
                cell: c as u32,
                eighth: (0..3).map(|k| ((p[k] > 0.0) as u8) << k).sum(),
                at: [0, 1, 2].map(|k| (mid[k] + p[k] * grid.h / 2.0) as f32),
                s: s.map(|v| v as f32),
            });
        };
        let whole = cells.shape[l] == FULL;
        let near = self.beside(c);
        // Each curve is a little off in its own way. Where cells meet their
        // curves count alike, and most of that cancels out.
        let read = |p: P| -> Six {
            let (mut sum, mut all) = ([0.0; 6], 0.0);
            for (to, off) in &near {
                let own = [0, 1, 2].map(|k| p[k] - off[k]);
                let by: f64 = own.iter().map(|v| (1.0 - v.abs() / 2.0).max(0.0)).product();
                if by == 0.0 {
                    continue;
                }
                let (at, fit) = (curve(own), &fits[*to]);
                all += by;
                (0..6).for_each(|i| sum[i] += by * (0..10).map(|k| at[k] * fit[k][i]).sum::<f64>());
            }
            sum.map(|v| self.soft[c] * v / all)
        };
        if whole {
            for a in 0..8 {
                let p = [0, 1, 2].map(|k| if a >> k & 1 == 1 { 0.5 } else { -0.5 });
                keep(p, read(p));
            }
            // Next to a sharp inside corner the stress means nothing.
            let stepped = |side: usize| {
                let out = grid.beyond(l, side);
                (0..6)
                    .filter(|other| other / 2 != side / 2)
                    .any(|other| cells.solid(grid.beyond(out, other)))
            };
            for side in 0..6 {
                if cells.solid(grid.beyond(l, side)) || stepped(side) {
                    continue;
                }
                for a in 0..4 {
                    let mut p = [0.0; 3];
                    p[side / 2] = if side % 2 == 1 { 1.0 } else { -1.0 };
                    p[(side / 2 + 1) % 3] = if a & 1 == 1 { 0.5 } else { -0.5 };
                    p[(side / 2 + 2) % 3] = if a & 2 == 2 { 0.5 } else { -0.5 };
                    let mut s = read(p);
                    if !loaded[c] {
                        let mut n = [0.0; 3];
                        n[side / 2] = 1.0;
                        s = super::bared(s, n);
                    }
                    keep(p, s);
                }
            }
        } else {
            let heart = cells.heart(l);
            keep(heart, read(heart));
            let from = cells.skin.partition_point(|p| (p.cell as usize) < l);
            let own: Vec<&Patch> = cells.skin[from..]
                .iter()
                .take_while(|p| p.cell as usize == l)
                .collect();
            for patch in own.iter().step_by(own.len() / 48 + 1) {
                let p = grid.local(l, wide(patch.at));
                let mut s = read(p);
                if !loaded[c] {
                    s = super::bared(s, patch.normal);
                }
                keep(p, s);
            }
        }
        out
    }

    /// How much of each cell of a part is within `thick` mm of its surface.
    pub fn shell(&self, piece: usize, thick: f64) -> Vec<f64> {
        let p = &self.pieces[piece];
        let (grid, skin) = (&p.cells.grid, &p.cells.skin);
        let h = grid.h;
        let reach = (thick / h).ceil() as i64 + 1;
        (p.first..p.first + p.count)
            .into_par_iter()
            .map(|c| {
                let l = self.cell[c].1 as usize;
                let (i, mid) = (grid.index(l), grid.centre(l));
                let mut least = f64::MAX;
                let range = |k: usize| {
                    let i = i[k] as i64;
                    (i - reach).max(0)..=(i + reach).min(grid.m[k] as i64 - 1)
                };
                for z in range(2) {
                    for y in range(1) {
                        let row = (z as usize * grid.m[1] + y as usize) * grid.m[0];
                        let x = range(0);
                        let from = row + *x.start() as usize;
                        let to = (row + *x.end() as usize) as u32;
                        let at = skin.partition_point(|p| (p.cell as usize) < from);
                        for patch in skin[at..].iter().take_while(|p| p.cell <= to) {
                            let d: P = std::array::from_fn(|k| mid[k] - patch.at[k] as f64);
                            let out = dot(&d, &wide(patch.normal));
                            let side = (dot(&d, &d) - out * out).max(0.0).sqrt();
                            // Between the spots the surface goes on.
                            let past = (side - 0.5 * h).max(0.0);
                            least = least.min((out * out + past * past).sqrt());
                        }
                    }
                }
                ((thick - least) / h + 0.5).clamp(0.0, 1.0)
            })
            .collect()
    }

    /// Whether something holds the surface in each cell, so that it may be
    /// pulled there.
    pub fn gripped_cells(&self) -> Vec<bool> {
        self.grip_of
            .iter()
            .zip(&self.nodes)
            .enumerate()
            .map(|(c, (g, n))| {
                *g != NONE
                    || self.tie_from[c] != self.tie_from[c + 1]
                    || n.iter().any(|n| self.pinned[*n as usize] != NONE)
            })
            .collect()
    }

    /// Cells that touch a hold, a push at a place or another part, where the
    /// stress is a quirk of how those are put on. A whole side that may slide
    /// is none: that is what a cut through the middle of a part does.
    pub fn quirks(&self, pushed: &[bool]) -> Vec<bool> {
        let mut slid: HashMap<u32, (bool, Vec<(P, f64)>)> = HashMap::new();
        for h in &self.held {
            let own = slid.entry(h.cell).or_insert((true, Vec::new()));
            match h.way {
                Some(n) if own.0 => match own.1.iter_mut().find(|v| dot(&v.0, &n) > 0.999) {
                    Some(v) => v.1 += h.area,
                    None => own.1.push((n, h.area)),
                },
                _ => own.0 = false,
            }
        }
        for t in &self.ties {
            for (c, sign) in t.cell.iter().zip([1.0, -1.0]) {
                let own = slid.entry(*c).or_insert((true, Vec::new()));
                let n = t.n.map(|v| v * sign);
                match own.1.iter_mut().find(|v| dot(&v.0, &n) > 0.999) {
                    Some(v) => v.1 += t.area,
                    None => own.1.push((n, t.area)),
                }
            }
        }
        let smooth = |c: usize| {
            let Some((true, sides)) = slid.get(&(c as u32)) else {
                return false;
            };
            let l = self.cell[c].1;
            let skin = &self.piece(c).cells.skin;
            let from = skin.partition_point(|p| p.cell < l);
            sides.iter().all(|(n, held)| {
                let all = skin[from..].iter().take_while(|p| p.cell == l);
                let same = all.filter(|p| dot(&wide(p.normal), n) > 0.97);
                *held > 0.98 * same.map(|p| p.area as f64).sum::<f64>()
            })
        };
        let mut at = vec![false; self.place.len()];
        for c in 0..self.cell.len() {
            let tied = self.tie_from[c] != self.tie_from[c + 1];
            if pushed[c] || ((tied || self.grip_of[c] != NONE) && !smooth(c)) {
                self.nodes[c].iter().for_each(|n| at[*n as usize] = true);
            }
        }
        for l in &self.links {
            l.on.iter().for_each(|(n, _)| at[*n as usize] = true);
        }
        let quirk = |n: &u32| at[*n as usize] || self.pinned[*n as usize] != NONE;
        self.nodes.iter().map(|n| n.iter().any(quirk)).collect()
    }

    /// How a place in a cell moves.
    pub fn moved(&self, c: usize, p: P, x: &[f64]) -> P {
        let mut v = [0.0; 3];
        for (n, w) in self.nodes[c].iter().zip(self.quad.weights(p)) {
            (0..3).for_each(|k| v[k] += w * x[3 * *n as usize + k]);
        }
        v
    }

    /// The furthest any point moves, and where that is.
    pub fn furthest(&self, x: &[f64], piece: Option<usize>) -> (f64, [f32; 3]) {
        let mut best = (0.0, [0.0; 3]);
        let wanted = |c: usize| piece.is_none_or(|p| self.cell[c].0 as usize == p);
        for (n, v) in x.chunks_exact(3).enumerate() {
            let moved = length([v[0], v[1], v[2]]);
            if moved > best.0 && self.about(n).any(|(c, _)| self.whole(c) && wanted(c)) {
                best = (moved, self.place[n].map(|v| v as f32));
            }
        }
        for (i, p) in self.pieces.iter().enumerate() {
            if piece.is_some_and(|p| p != i) {
                continue;
            }
            for patch in &p.cells.skin {
                let c = p.number[patch.cell as usize];
                if c == NONE || self.whole(c as usize) {
                    continue;
                }
                let at = p.cells.grid.local(patch.cell as usize, wide(patch.at));
                let moved = length(self.moved(c as usize, at, x));
                if moved > best.0 {
                    best = (moved, patch.at);
                }
            }
        }
        best
    }
}

fn curve(p: P) -> [f64; 10] {
    let [x, y, z] = p;
    [1.0, x, y, z, x * x, y * y, z * z, x * y, y * z, z * x]
}

/// How a point moves in one of the six ways to go without changing shape.
fn way(w: usize, p: P, mid: P) -> P {
    let mut unit = [0.0; 3];
    unit[w % 3] = 1.0;
    if w < 3 {
        unit
    } else {
        super::cross(unit, [0, 1, 2].map(|k| p[k] - mid[k]))
    }
}

/// Add a spring between places that share a spot by `a` and `b`.
fn spring(a: &[f64; NODES], b: &[f64; NODES], way: Option<P>, k: f64, m: &mut [f64; HALF]) {
    for i in 0..NODES {
        for j in 0..=i {
            let by = k * a[i] * b[j];
            for r in 0..3 {
                for c in 0..3 {
                    let (row, col) = (3 * i + r, 3 * j + c);
                    let share = match way {
                        Some(n) => n[r] * n[c],
                        None => (r == c) as u8 as f64,
                    };
                    if col <= row {
                        m[row * (row + 1) / 2 + col] += by * share;
                    }
                }
            }
        }
    }
}

/// Whether what is held stops a part from going anywhere.
#[derive(Clone, Default)]
struct Firm {
    points: Vec<(P, Option<P>)>,
}

impl Firm {
    fn add(&mut self, at: P, way: Option<P>) {
        self.points.push((at, way));
    }

    /// `least` is how far off a line, in mm, counts as being on it.
    fn holds(&self, least: f64) -> bool {
        let count = self.points.len() as f64;
        if self.points.is_empty() {
            return false;
        }
        let mut mid = [0.0; 3];
        for (p, _) in &self.points {
            (0..3).for_each(|k| mid[k] += p[k] / count);
        }
        let size = self
            .points
            .iter()
            .map(|(p, _)| length([0, 1, 2].map(|k| p[k] - mid[k])))
            .fold(0.0, f64::max);
        if size == 0.0 {
            return false;
        }
        let mut m = [[0.0; 6]; 6];
        for (p, n) in &self.points {
            let ways: [P; 6] = std::array::from_fn(|w| {
                let v = way(w, *p, mid);
                v.map(|v| if w < 3 { v } else { v / size })
            });
            for a in 0..6 {
                for b in 0..6 {
                    m[a][b] += match n {
                        Some(n) => dot(&ways[a], n) * dot(&ways[b], n),
                        None => dot(&ways[a], &ways[b]),
                    } / count;
                }
            }
        }
        // Take out one way after another, the stiffest first: what is left of
        // the last says how firmly that is held.
        let mut left: Vec<usize> = (0..6).collect();
        let mut last = f64::MAX;
        while let Some((i, p)) = left
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| m[a.1][a.1].total_cmp(&m[b.1][b.1]))
        {
            last = m[p][p];
            if last <= 0.0 {
                break;
            }
            left.remove(i);
            for r in &left {
                let by = m[*r][p] / last;
                for c in 0..6 {
                    m[*r][c] -= by * m[p][c];
                }
            }
        }
        last > (least / size).powi(2).max(1e-9)
    }
}

// ---- The guesses ----

struct Blocks {
    of: Vec<u32>,
    list: Vec<Vec<u32>>,
    middle: Vec<P>,
    shrink: f64,
    answer: Vec<f64>,
}

pub(crate) struct Guess {
    ease: Vec<[f64; 9]>,
    /// The eight-cornered shapes: each corner's own stiffness turned round,
    /// and for each edge place the two corners beside it.
    hats: Vec<[f64; 9]>,
    between: Vec<[u32; 2]>,
    /// The cells solved by themselves, and the share each place gives them.
    cut: Vec<u32>,
    cut_of: Vec<u32>,
    solved: Vec<Half>,
    part: Vec<f64>,
    blocks: Blocks,
}

impl Blocks {
    fn ways(&self, s: &Solid, n: usize) -> [[f64; 6]; 3] {
        let b = self.of[n];
        if b == NONE {
            return [[0.0; 6]; 3];
        }
        let (p, mid) = (s.place[n], self.middle[b as usize]);
        let [x, y, z] = [0, 1, 2].map(|k| (p[k] - mid[k]) * self.shrink);
        [
            [1.0, 0.0, 0.0, 0.0, z, -y],
            [0.0, 1.0, 0.0, -z, 0.0, x],
            [0.0, 0.0, 1.0, y, -x, 0.0],
        ]
    }
}

fn entry(k: &[f32], r: usize, c: usize) -> f64 {
    let (r, c) = if r >= c { (r, c) } else { (c, r) };
    k[r * (r + 1) / 2 + c] as f64
}

/// How far a tie pulls along `j` when its sides are moved apart along `i`.
fn pulls(t: &Tie, i: usize, j: usize) -> f64 {
    let own = if i == j { t.hard[1] } else { 0.0 };
    t.area * (own + (t.hard[0] - t.hard[1]) * t.n[i] * t.n[j])
}

impl Guess {
    pub fn new(s: &Solid) -> Guess {
        let count = s.place.len();
        let tied = |c: usize| s.tie_from[c] != s.tie_from[c + 1];
        let mut linked = vec![[[0.0; 3]; 3]; 0];
        if !s.links.is_empty() {
            linked = vec![[[0.0; 3]; 3]; count];
            for l in &s.links {
                for (n, w) in &l.on {
                    for i in 0..3 {
                        (0..3).for_each(|j| linked[*n as usize][i][j] += l.k * w[i] * w[j]);
                    }
                }
            }
        }
        let ground =
            |n: usize| s.ground[s.cell[s.round[s.from[n] as usize] as usize / NODES].0 as usize];
        // The full matrix between two places of one cell.
        let link = |c: usize, a: usize, b: usize| -> [[f64; 3]; 3] {
            let k = &s.stiff[s.shape[c] as usize];
            let grip = s.grip_of[c];
            std::array::from_fn(|i| {
                std::array::from_fn(|j| {
                    let mut v = s.soft[c] * entry(k, 3 * a + i, 3 * b + j);
                    if grip != NONE {
                        v += entry(&s.grips[grip as usize], 3 * a + i, 3 * b + j);
                    }
                    v
                })
            })
        };
        // What the ties of a cell add between its own places.
        let ties = |c: usize| -> Vec<(&Tie, usize)> {
            s.tie_round[s.tie_from[c] as usize..s.tie_from[c + 1] as usize]
                .iter()
                .map(|r| (&s.ties[*r as usize / 2], *r as usize % 2))
                .collect()
        };
        let ease: Vec<[f64; 9]> = (0..count)
            .into_par_iter()
            .map(|n| {
                if s.pinned[n] != NONE {
                    return [0.0; 9];
                }
                let mut k = [[0.0; 3]; 3];
                for (c, a) in s.about(n) {
                    let own = link(c, a, a);
                    (0..9).for_each(|v| k[v / 3][v % 3] += own[v / 3][v % 3]);
                    for (t, side) in ties(c) {
                        let w = t.w[side][a].powi(2);
                        (0..9).for_each(|v| k[v / 3][v % 3] += w * pulls(t, v / 3, v % 3));
                    }
                }
                (0..3).for_each(|i| k[i][i] += ground(n));
                if let Some(l) = linked.get(n) {
                    (0..9).for_each(|v| k[v / 3][v % 3] += l[v / 3][v % 3]);
                }
                super::solve::invert(k)
            })
            .collect();
        // The eight-cornered shapes: a corner's is one there and a half at
        // the places halfway along its edges.
        let mut between = vec![[NONE; 2]; count];
        for nodes in &s.nodes {
            for e in 8..NODES {
                between[nodes[e] as usize] = quad::ends(e).map(|a| nodes[a]);
            }
        }
        let shares: Vec<[f64; NODES]> = (0..8)
            .map(|a| {
                let mut w = [0.0; NODES];
                w[a] = 1.0;
                (8..NODES)
                    .filter(|e| quad::ends(*e).contains(&a))
                    .for_each(|e| w[e] = 0.5);
                w
            })
            .collect();
        let hats = (0..count)
            .into_par_iter()
            .map(|n| {
                if s.pinned[n] != NONE || between[n][0] != NONE {
                    return [0.0; 9];
                }
                let mut k = [[0.0; 3]; 3];
                for (c, a) in s.about(n) {
                    let w = &shares[a];
                    let free = |i: usize| w[i] != 0.0 && s.pinned[s.nodes[c][i] as usize] == NONE;
                    for i in (0..NODES).filter(|i| free(*i)) {
                        for j in (0..NODES).filter(|j| free(*j)) {
                            let own = link(c, i, j);
                            let by = w[i] * w[j];
                            (0..9).for_each(|v| k[v / 3][v % 3] += by * own[v / 3][v % 3]);
                        }
                    }
                    for (t, side) in ties(c) {
                        let at: f64 = (0..NODES).map(|i| w[i] * t.w[side][i]).sum();
                        (0..9).for_each(|v| k[v / 3][v % 3] += at * at * pulls(t, v / 3, v % 3));
                    }
                }
                super::solve::invert(k)
            })
            .collect();
        // The cells that are solved by themselves.
        let cut: Vec<u32> = (0..s.cell.len())
            .filter(|c| !s.whole(*c) || s.grip_of[*c] != NONE || tied(*c))
            .map(|c| c as u32)
            .collect();
        let mut cut_of = vec![NONE; s.cell.len()];
        let mut times = vec![0.0; count];
        for (i, c) in cut.iter().enumerate() {
            cut_of[*c as usize] = i as u32;
            for n in &s.nodes[*c as usize] {
                times[*n as usize] += 1.0;
            }
        }
        let solved = cut
            .par_iter()
            .map(|c| {
                let c = *c as usize;
                let mut m = Box::new([0.0; HALF]);
                let own = &s.nodes[c];
                let mut near: Vec<usize> = own
                    .iter()
                    .flat_map(|n| s.about(*n as usize).map(|v| v.0))
                    .collect();
                near.sort_unstable();
                near.dedup();
                for d in near {
                    let to: [Option<usize>; NODES] =
                        std::array::from_fn(|b| own.iter().position(|n| *n == s.nodes[d][b]));
                    let list = ties(d);
                    for (a, i) in to.iter().enumerate().filter_map(|(a, i)| i.map(|i| (a, i))) {
                        for (b, j) in to.iter().enumerate().filter_map(|(b, j)| j.map(|j| (b, j))) {
                            if j > i {
                                continue;
                            }
                            let mut k = link(d, a, b);
                            for (t, side) in &list {
                                let w = t.w[*side][a] * t.w[*side][b];
                                (0..9).for_each(|v| k[v / 3][v % 3] += w * pulls(t, v / 3, v % 3));
                            }
                            for v in 0..9 {
                                let (r, q) = (3 * i + v / 3, 3 * j + v % 3);
                                if q <= r {
                                    m[r * (r + 1) / 2 + q] += k[v / 3][v % 3];
                                }
                            }
                        }
                    }
                }
                for (a, n) in own.iter().enumerate() {
                    let n = *n as usize;
                    for i in 0..3 {
                        let r = 3 * a + i;
                        m[r * (r + 1) / 2 + r] += ground(n);
                        if s.pinned[n] != NONE {
                            (0..=r).for_each(|q| m[r * (r + 1) / 2 + q] = 0.0);
                            (r..FREE).for_each(|q| m[q * (q + 1) / 2 + r] = 0.0);
                            m[r * (r + 1) / 2 + r] = 1.0;
                        }
                        if let Some(l) = linked.get(n) {
                            (0..=i).for_each(|j| m[r * (r + 1) / 2 + 3 * a + j] += l[i][j]);
                        }
                    }
                }
                quad::inverse(m).iter().map(|v| *v as f32).collect()
            })
            .collect();
        Guess {
            ease,
            hats,
            between,
            cut,
            cut_of,
            solved,
            part: times
                .iter()
                .map(|t: &f64| if *t > 0.0 { t.sqrt().recip() } else { 0.0 })
                .collect(),
            blocks: divide(s),
        }
    }

    fn at(&self, s: &Solid, left: &[f64], out: &mut [f64]) {
        let own: Vec<Moves> = self
            .cut
            .par_iter()
            .zip(&self.solved)
            .with_min_len(16)
            .map(|(c, k)| {
                let mut r = [0.0; FREE];
                for (a, n) in s.nodes[*c as usize].iter().enumerate() {
                    let n = *n as usize;
                    if s.pinned[n] == NONE {
                        (0..3).for_each(|i| r[3 * a + i] = self.part[n] * left[3 * n + i]);
                    }
                }
                let mut z = [0.0; FREE];
                quad::half_times(k, &r, 1.0, &mut z);
                z
            })
            .collect();
        let mut hat = vec![[0.0; 3]; s.place.len()];
        for (n, ends) in self.between.iter().enumerate() {
            let r = [left[3 * n], left[3 * n + 1], left[3 * n + 2]];
            if ends[0] == NONE {
                (0..3).for_each(|k| hat[n][k] += r[k]);
            } else {
                for e in ends {
                    (0..3).for_each(|k| hat[*e as usize][k] += 0.5 * r[k]);
                }
            }
        }
        hat.par_iter_mut()
            .zip(&self.hats)
            .with_min_len(CHUNK)
            .for_each(|(h, k)| {
                let r = *h;
                *h = [0, 1, 2].map(|i| dot(&k[3 * i..3 * i + 3], &r));
            });
        let b = &self.blocks;
        let size = 6 * b.list.len();
        let push: Vec<f64> = b
            .list
            .par_iter()
            .flat_map_iter(|list| {
                let mut sum = [0.0; 6];
                for n in list {
                    let n = *n as usize;
                    let ways = b.ways(s, n);
                    for j in 0..3 {
                        (0..6).for_each(|w| sum[w] += ways[j][w] * left[3 * n + j]);
                    }
                }
                sum
            })
            .collect();
        let shift: Vec<f64> = (0..size)
            .into_par_iter()
            .with_min_len(64)
            .map(|r| {
                let row = &b.answer[r * size..(r + 1) * size];
                let mut sum = [0.0; 8];
                for (r, p) in row.chunks_exact(8).zip(push.chunks_exact(8)) {
                    (0..8).for_each(|k| sum[k] += r[k] * p[k]);
                }
                let rest = size / 8 * 8;
                sum.iter().sum::<f64>() + dot(&row[rest..], &push[rest..])
            })
            .collect();
        out.par_chunks_mut(3 * CHUNK)
            .enumerate()
            .for_each(|(chunk, out)| {
                for (i, out) in out.chunks_exact_mut(3).enumerate() {
                    let n = chunk * CHUNK + i;
                    if s.pinned[n] != NONE {
                        out.fill(0.0);
                        continue;
                    }
                    let mut z = [0.0; 3];
                    if self.part[n] > 0.0 {
                        for (c, a) in s.about(n) {
                            let own_c = self.cut_of[c];
                            if own_c != NONE {
                                let v = &own[own_c as usize];
                                (0..3).for_each(|k| z[k] += self.part[n] * v[3 * a + k]);
                            }
                        }
                    } else {
                        let (e, r) = (&self.ease[n], &left[3 * n..3 * n + 3]);
                        (0..3).for_each(|k| z[k] += dot(&e[3 * k..3 * k + 3], r));
                    }
                    let ends = self.between[n];
                    if ends[0] == NONE {
                        (0..3).for_each(|k| z[k] += hat[n][k]);
                    } else {
                        for e in ends {
                            (0..3).for_each(|k| z[k] += 0.5 * hat[e as usize][k]);
                        }
                    }
                    let of = b.of[n];
                    if of != NONE {
                        let ways = b.ways(s, n);
                        let by = &shift[6 * of as usize..6 * of as usize + 6];
                        (0..3).for_each(|k| z[k] += dot(&ways[k], by));
                    }
                    out.copy_from_slice(&z);
                }
            });
    }
}

/// Cut the parts into blocks and work out how they move for any force.
fn divide(s: &Solid) -> Blocks {
    let count = s.place.len();
    let most = ((60.0 * count as f64).sqrt() / 6.0) as usize;
    let most = most.clamp(8, MAX_BLOCKS);
    let mut low = [f64::MAX; 3];
    for p in &s.place {
        (0..3).for_each(|k| low[k] = low[k].min(p[k]));
    }
    let mut own = vec![0u8; count];
    for (i, p) in s.pieces.iter().enumerate() {
        s.own(p).for_each(|n| own[n] = (i % 256) as u8);
    }
    let key = |n: usize, side: f64| -> [i32; 4] {
        let p = s.place[n];
        let at = |k: usize| ((p[k] - low[k]) / side + 1e-6) as i32;
        [own[n] as i32, at(0), at(1), at(2)]
    };
    let tally = |side: f64| {
        let mut seen: Vec<[i32; 4]> = (0..count).into_par_iter().map(|n| key(n, side)).collect();
        seen.par_sort_unstable();
        seen.dedup();
        seen.len()
    };
    let least = s
        .pieces
        .iter()
        .map(|p| p.cells.grid.h)
        .fold(f64::MAX, f64::min);
    let mut side = 1.01 * s.longest;
    while side > least && tally(0.8 * side) <= most {
        side *= 0.8;
    }
    // What hangs together within a block: two walls that pass through the
    // same one are blocks of their own.
    let keys: Vec<[i32; 4]> = (0..count).into_par_iter().map(|n| key(n, side)).collect();
    let mut up: Vec<u32> = (0..count as u32).collect();
    fn top(up: &mut [u32], mut n: u32) -> u32 {
        while up[n as usize] != n {
            up[n as usize] = up[up[n as usize] as usize];
            n = up[n as usize];
        }
        n
    }
    for nodes in &s.nodes {
        for e in 8..NODES {
            for a in quad::ends(e) {
                if keys[nodes[e] as usize] == keys[nodes[a] as usize] {
                    let (x, y) = (top(&mut up, nodes[e]), top(&mut up, nodes[a]));
                    up[x.max(y) as usize] = x.min(y);
                }
            }
        }
    }
    let roots = (0..count).filter(|n| up[*n] == *n as u32).count();
    let split = roots <= 2 * most;
    let mut names: HashMap<([i32; 4], u32), u32> = HashMap::new();
    let mut of = vec![NONE; count];
    let mut list: Vec<Vec<u32>> = Vec::new();
    for n in (0..count).filter(|n| s.pinned[*n] == NONE) {
        let root = if split { top(&mut up, n as u32) } else { 0 };
        let b = *names.entry((keys[n], root)).or_insert_with(|| {
            list.push(Vec::new());
            list.len() as u32 - 1
        });
        of[n] = b;
        list[b as usize].push(n as u32);
    }
    let middle = list
        .iter()
        .map(|list| {
            let mut sum = [0.0; 3];
            for n in list {
                (0..3).for_each(|k| sum[k] += s.place[*n as usize][k] / list.len() as f64);
            }
            sum
        })
        .collect();
    let mut blocks = Blocks {
        of,
        list,
        middle,
        shrink: 1.0 / side,
        answer: Vec::new(),
    };
    let b = &blocks;
    type Pairs = HashMap<(u32, u32), [[f64; 6]; 6]>;
    let add = |pairs: &mut Pairs, a: u32, c: u32, m: [[f64; 6]; 6]| {
        let to = pairs.entry((a, c)).or_insert([[0.0; 6]; 6]);
        (0..36).for_each(|v| to[v / 6][v % 6] += m[v / 6][v % 6]);
    };
    let in_cells: Vec<Pairs> = (0..s.cell.len())
        .into_par_iter()
        .with_min_len(256)
        .fold(Pairs::new, |mut pairs, c| {
            let nodes = &s.nodes[c];
            let mine = nodes.map(|n| b.of[n as usize]);
            let same = mine.iter().all(|m| *m == mine[0]);
            if same && s.grip_of[c] == NONE {
                return pairs;
            }
            let ways = nodes.map(|n| b.ways(s, n as usize));
            let mut kinds: Vec<u32> = mine.iter().copied().filter(|m| *m != NONE).collect();
            kinds.sort_unstable();
            kinds.dedup();
            for from in &kinds {
                for w in 0..6 {
                    let mut u = [0.0; FREE];
                    for a in (0..NODES).filter(|a| mine[*a] == *from) {
                        (0..3).for_each(|j| u[3 * a + j] = ways[a][j][w]);
                    }
                    let f = s.answers(c, u);
                    for to in &kinds {
                        let mut m = [[0.0; 6]; 6];
                        for a in (0..NODES).filter(|a| mine[*a] == *to) {
                            for v in 0..6 {
                                m[v][w] +=
                                    (0..3).map(|j| ways[a][j][v] * f[3 * a + j]).sum::<f64>();
                            }
                        }
                        add(&mut pairs, *to, *from, m);
                    }
                }
            }
            pairs
        })
        .collect();
    let mut more = Pairs::new();
    for t in &s.ties {
        // How each block near it moves its two sides apart.
        let mut near: Vec<(u32, [[f64; 6]; 3])> = Vec::new();
        for (side, sign) in [(0, -1.0), (1, 1.0)] {
            for (n, w) in s.nodes[t.cell[side] as usize].iter().zip(&t.w[side]) {
                let of = b.of[*n as usize];
                if of == NONE || *w == 0.0 {
                    continue;
                }
                let ways = b.ways(s, *n as usize);
                let i = near.iter().position(|v| v.0 == of).unwrap_or_else(|| {
                    near.push((of, [[0.0; 6]; 3]));
                    near.len() - 1
                });
                for j in 0..3 {
                    (0..6).for_each(|v| near[i].1[j][v] += sign * w * ways[j][v]);
                }
            }
        }
        for (a, wa) in &near {
            for (c, wc) in &near {
                let mut m = [[0.0; 6]; 6];
                for i in 0..3 {
                    for j in 0..3 {
                        let k = pulls(t, i, j);
                        for v in 0..6 {
                            (0..6).for_each(|w| m[v][w] += wa[i][v] * k * wc[j][w]);
                        }
                    }
                }
                add(&mut more, *a, *c, m);
            }
        }
    }
    for l in &s.links {
        let mut near: HashMap<u32, [f64; 6]> = HashMap::new();
        for (n, w) in &l.on {
            let of = b.of[*n as usize];
            if of != NONE {
                let ways = b.ways(s, *n as usize);
                let to = near.entry(of).or_insert([0.0; 6]);
                for v in 0..6 {
                    to[v] += (0..3).map(|j| w[j] * ways[j][v]).sum::<f64>();
                }
            }
        }
        for (a, wa) in &near {
            for (c, wc) in &near {
                let m = std::array::from_fn(|v| std::array::from_fn(|w| l.k * wa[v] * wc[w]));
                add(&mut more, *a, *c, m);
            }
        }
    }
    for (i, nodes) in b.list.iter().enumerate() {
        let g = s.ground[own[nodes[0] as usize] as usize];
        if g > 0.0 {
            let mut m = [[0.0; 6]; 6];
            for n in nodes {
                let ways = b.ways(s, *n as usize);
                for v in 0..6 {
                    for w in 0..6 {
                        m[v][w] += g * (0..3).map(|j| ways[j][v] * ways[j][w]).sum::<f64>();
                    }
                }
            }
            add(&mut more, i as u32, i as u32, m);
        }
    }
    let size = 6 * blocks.list.len();
    let mut m = vec![0.0; size * size];
    // In one order whatever the threads did, so that the same part always
    // gives the same answer.
    let mut all: Vec<_> = in_cells.into_iter().flatten().chain(more).collect();
    all.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1[0][0].total_cmp(&b.1[0][0]))
            .then(a.1[1][1].total_cmp(&b.1[1][1]))
    });
    for ((a, c), k) in all {
        for v in 0..6 {
            for w in 0..6 {
                m[(6 * a as usize + v) * size + 6 * c as usize + w] += k[v][w];
            }
        }
    }
    if s.loose {
        // A part that nothing holds can go anywhere: keep its largest block
        // still, and the others move beside it.
        let still = (0..blocks.list.len()).max_by_key(|b| blocks.list[*b].len());
        for p in still.into_iter().flat_map(|b| 6 * b..6 * b + 6) {
            for i in 0..size {
                (m[p * size + i], m[i * size + p]) = (0.0, 0.0);
            }
        }
    }
    flip(&mut m, size);
    blocks.answer = m;
    blocks
}
