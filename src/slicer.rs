//! Turns solids into toolpaths: heights, walls, skins, infill, supports and
//! the order they are laid in. `plate/gcode.rs` writes them down and times them.
use crate::plate::flat::{self, Edges, P, dist, middles, nothing, rect};
use crate::plate::props::{self, Props, Stack};
use crate::plate::{gcode, infill, loops, tower};
use crate::print::{Machine, Material};
pub(crate) use flat::{grow, open, touch};
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::{Vec2, Vec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::OpType;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub layer: f64,
    pub walls: usize,
    /// 0 to 100
    pub infill: f64,
    pub shells: usize,
    pub supports: bool,
    pub brim: bool,
    /// mm/s, or 0 for the printer's own pace.
    pub speed: f64,
    /// Solid layers on top and underneath, where they differ from `shells`.
    pub top: Option<usize>,
    pub bottom: Option<usize>,
    /// One of `infill::PATTERNS`.
    pub pattern: String,
    /// Thinner layers on shallow slopes, thicker ones on upright walls.
    pub adaptive: bool,
    /// The first layer, mm; 0 picks one that sticks.
    pub first: f64,
    /// Where loops start: "aligned", "back", "nearest" or "random".
    pub seam: String,
    /// Go over flat tops again with a hot nozzle and hardly any plastic.
    pub ironing: bool,
    /// Fill places too narrow for two walls with one line of their width.
    pub thin: bool,
    /// "normal" columns or "tree" branches.
    pub support_style: String,
    /// The lean from upright that still holds itself up, degrees.
    pub support_angle: f64,
    /// Never stand a support on the model.
    pub support_bed_only: bool,
    /// The longest gap crossed without supports, mm.
    pub bridge: f64,
    /// How far a brim reaches, mm.
    pub brim_width: f64,
    /// Layers of a raft, or 0.
    pub raft: usize,
    /// How much the first layer is drawn in, where it squashes out, mm.
    pub foot: f64,
    /// Outlines moved out (or in, below 0) to correct the size, mm.
    pub xy: f64,
    /// Plastic pushed out, as a share of the exact amount.
    pub flow: f64,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            layer: 0.2,
            walls: 3,
            infill: 15.0,
            shells: 4,
            supports: false,
            brim: false,
            speed: 0.0,
            top: None,
            bottom: None,
            pattern: "lines".into(),
            adaptive: false,
            first: 0.0,
            seam: "aligned".into(),
            ironing: false,
            thin: true,
            support_style: "normal".into(),
            support_angle: 50.0,
            support_bed_only: false,
            bridge: props::BRIDGE,
            brim_width: 5.0,
            raft: 0,
            foot: 0.1,
            xy: 0.0,
            flow: 1.0,
        }
    }
}
impl Settings {
    /// Whatever a file or a slip of the hand says, as numbers a printer can do.
    pub fn sane(&self, m: &Machine) -> Settings {
        let [thin, thick] = m.layers();
        let num = |v: f64, lo: f64, hi: f64, or: f64| {
            if v.is_finite() { v.clamp(lo, hi) } else { or }
        };
        let layer = num(self.layer, thin, thick, 0.2);
        Settings {
            layer,
            walls: self.walls.clamp(1, 20),
            infill: num(self.infill, 0.0, 100.0, 15.0),
            shells: self.shells.min(100),
            top: self.top.map(|n| n.min(100)),
            bottom: self.bottom.map(|n| n.min(100)),
            speed: if self.speed > 0.0 && self.speed.is_finite() {
                self.speed.clamp(5.0, 1000.0)
            } else {
                m.speed
            },
            first: if self.first > 0.0 && self.first.is_finite() {
                self.first.clamp(thin, thick)
            } else {
                // Thin first layers want a flatter bed than most have.
                layer.max((m.nozzle * 0.5).min(thick))
            },
            support_angle: num(self.support_angle, 10.0, 85.0, 50.0),
            bridge: num(self.bridge, 0.0, 100.0, props::BRIDGE),
            brim_width: num(self.brim_width, 1.0, 30.0, 5.0),
            raft: self.raft.min(10),
            foot: num(self.foot, 0.0, 0.5, 0.0),
            xy: num(self.xy, -2.0, 2.0, 0.0),
            flow: num(self.flow, 0.5, 1.5, 1.0),
            ..self.clone()
        }
    }
    /// The lean in layer heights per layer; the default stays the round 1.2.
    pub fn lean(&self) -> f64 {
        if (self.support_angle - 50.0).abs() < 1e-9 {
            LEAN
        } else {
            props::lean(self.support_angle)
        }
    }
}
/// How far each layer may stick out past the one below, in layer heights,
/// before it needs a support: 50 degrees from upright.
pub(crate) const LEAN: f64 = 1.2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Outer = 0,
    Inner = 1,
    Solid = 2,
    Infill = 3,
    Support = 4,
    Skirt = 5,
    /// Across a gap, in the air.
    Bridge = 6,
    /// A single line where two walls have no room.
    Thin = 7,
    /// The last solid layer, which is seen.
    Top = 8,
    Ironing = 9,
    /// The closed layers of a support, right under the model.
    Roof = 10,
    Raft = 11,
    /// Thrown away when the colour changes.
    Purge = 12,
}
pub const KINDS: usize = 13;

#[derive(Clone)]
pub struct Path {
    pub kind: Kind,
    /// Closed loops repeat their first point at the end.
    pub pts: Vec<[f64; 2]>,
    /// Of the line, mm.
    pub width: f64,
    /// Which filament.
    pub tool: usize,
    /// Plastic, as a share of what the width asks for.
    pub flow: f64,
}
impl Path {
    pub fn new(kind: Kind, pts: Vec<[f64; 2]>, width: f64) -> Path {
        Path {
            kind,
            pts,
            width,
            tool: 0,
            flow: 1.0,
        }
    }
    pub fn closed(&self) -> bool {
        self.pts.len() > 3 && self.pts.first() == self.pts.last()
    }
}
pub struct Layer {
    /// Top of the layer.
    pub z: f64,
    /// How thick it is.
    pub h: f64,
    pub paths: Vec<Path>,
}

#[derive(Clone, Serialize)]
pub struct Summary {
    pub layers: usize,
    /// Layer height, as sliced.
    pub height: f64,
    pub minutes: f64,
    pub grams: f64,
    pub metres: f64,
    /// Minutes and grams of each `Kind`, in its order; moves between lines are
    /// not in here.
    pub kinds: [[f64; 2]; KINDS],
    /// Grams of each filament, purged plastic included.
    pub tools: Vec<f64>,
    /// How often the filament changes, and what that throws away in grams.
    pub changes: usize,
    pub waste: f64,
    /// Things to know about this slice, in plain words.
    pub notes: Vec<String>,
}
pub struct Print {
    pub layers: Vec<Layer>,
    /// Seconds and grams of each layer.
    pub each: Vec<[f64; 2]>,
    pub gcode: String,
    pub summary: Summary,
    pub width: f64,
}

/// Whether a support would go anywhere under a shape standing on zero, given
/// its overhanging faces as height and area.
pub(crate) fn needs_props(solid: &Manifold, faces: &[(f64, f64)], s: &Settings) -> bool {
    let h = s.layer.clamp(0.08, 0.6);
    let layer = |i: usize| solid.slice((i as f64 + 0.5) * h);
    props::needed(&layer, faces, h, s.lean(), s.bridge)
}

/// One thing on the bed that is printed in one filament.
pub struct Item {
    pub solid: Manifold,
    pub tool: usize,
    /// On top of the settings: for tuning prints, where copies differ.
    pub flow: f64,
    pub xy: f64,
}
impl Item {
    pub fn plain(solid: Manifold) -> Item {
        Item {
            solid,
            tool: 0,
            flow: 1.0,
            xy: 0.0,
        }
    }
}

/// A ball on the bed within which something is different.
#[derive(Clone, Debug)]
pub struct Zone {
    pub at: [f64; 3],
    pub r: f64,
    pub what: Change,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Prop,
    NoProp,
    Seam,
    Inside {
        infill: Option<f64>,
        walls: Option<usize>,
        pattern: Option<String>,
    },
}

/// A stop at a height, for a person to do something.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Pause {
    pub z: f64,
    /// "pause", or "filament" to change it by hand.
    pub what: String,
}
impl Default for Pause {
    fn default() -> Self {
        Pause {
            z: 0.0,
            what: "pause".into(),
        }
    }
}

/// Everything for one plate.
pub struct Job<'a> {
    pub items: Vec<Item>,
    pub zones: Vec<Zone>,
    pub pauses: Vec<Pause>,
    /// From this height on, this nozzle temperature.
    pub heats: Vec<(f64, u32)>,
    /// One for each tool.
    pub stuff: Vec<&'a Material>,
    /// Plastic pushed through at a change of filament, mm3.
    pub purge: f64,
}
impl<'a> Job<'a> {
    pub fn one(solid: Manifold, mat: &'a Material) -> Job<'a> {
        Job {
            items: vec![Item::plain(solid)],
            zones: Vec::new(),
            pauses: Vec::new(),
            heats: Vec::new(),
            stuff: vec![mat],
            purge: tower::PURGE,
        }
    }
}

/// Slices one solid, standing in the middle of the bed.
pub fn slice(
    solid: &Manifold,
    s: &Settings,
    m: &Machine,
    mat: &Material,
    cancel: &AtomicBool,
) -> Result<Print, String> {
    let b = solid.bounding_box();
    let placed = solid.translate(Vec3::new(
        m.bed[0] / 2.0 - (b.min.x + b.max.x) / 2.0,
        m.bed[1] / 2.0 - (b.min.y + b.max.y) / 2.0,
        -b.min.z,
    ));
    slice_placed(&placed, s, m, mat, cancel)
}

/// Slices what lies on the bed, where it lies: x and y from the front left
/// corner, standing on z = 0.
pub fn slice_placed(
    placed: &Manifold,
    s: &Settings,
    m: &Machine,
    mat: &Material,
    cancel: &AtomicBool,
) -> Result<Print, String> {
    slice_job(&Job::one(placed.clone(), mat), s, m, cancel)
}

/// The tops of the layers up to `high`.
fn heights(items: &[Item], high: f64, s: &Settings, m: &Machine) -> Vec<f64> {
    let (first, h) = (s.first.min(high.max(0.05)), s.layer);
    if !s.adaptive {
        let n = 1 + ((high - first) / h).round().max(0.0) as usize;
        return (0..n).map(|i| first + i as f64 * h).collect();
    }
    // The stairs on a slope stand out by the layer height times how level the
    // slope is: allow half a normal layer of that everywhere.
    let [thin, thick] = m.layers();
    let (lo, hi) = ((h * 0.4).max(thin), (h * 1.5).min(thick));
    const BIN: f64 = 0.05;
    let mut most = vec![hi; (high / BIN).ceil() as usize + 1];
    for it in items {
        let mesh = crate::mesh::Mesh::from_solid(&it.solid);
        for t in 0..mesh.tris.len() {
            let n = mesh.face_normal(t);
            let level = (n[2] / crate::mesh::len(n).max(1e-12)).abs() as f64;
            // Flat faces have no stairs, and upright ones neither.
            if !(0.02..=0.999).contains(&level) {
                continue;
            }
            let c = mesh.corners(t).map(|p| p[2] as f64);
            let (a, b) = (
                c.iter().fold(f64::MAX, |x, y| x.min(*y)),
                c.iter().fold(f64::MIN, |x, y| x.max(*y)),
            );
            let may = (0.5 * h / level).clamp(lo, hi);
            let end = most.len() - 1;
            let at = |z: f64| ((z / BIN).max(0.0) as usize).min(end);
            for v in &mut most[at(a)..=at(b)] {
                *v = v.min(may);
            }
        }
    }
    let least = |z: f64, d: f64| {
        let at = |z: f64| ((z / BIN).max(0.0) as usize).min(most.len() - 1);
        most[at(z)..=at(z + d)].iter().fold(hi, |a, b| a.min(*b))
    };
    let mut out = vec![first];
    let mut was = h;
    loop {
        let z = out[out.len() - 1];
        let left = high - z;
        if left < lo * 0.5 {
            return out;
        }
        // Slowly thicker and thinner, so that no edge shows on the wall.
        let mut d = least(z, hi).clamp(was - 0.06, was + 0.04).clamp(lo, hi);
        d = d.min(least(z, d).max(lo));
        // The last ones come out even.
        if left < 2.0 * d {
            d = if left <= hi { left } else { left / 2.0 };
        }
        out.push(z + d);
        was = d;
    }
}

/// What the walls of an outline come to.
struct Walls {
    /// Rings of each wall, from the outside in.
    rings: Vec<CrossSection>,
    thin: Vec<(Vec<P>, f64)>,
    inside: CrossSection,
}
fn walls(o: &CrossSection, count: usize, w: f64, step: f64, thin: bool) -> Walls {
    let mut out = Walls {
        rings: Vec::new(),
        thin: Vec::new(),
        inside: nothing(),
    };
    let mut left = o.clone();
    for k in 0..count {
        if left.is_empty() {
            break;
        }
        // Only where two lines side by side have room.
        let wide = open(&left, 1.8 * step);
        // Back out into the corners that rounding cut off.
        let mut whole = left.intersection(&grow(&wide, 0.25 * w));
        if left.area() - whole.area() < 0.02 {
            whole = left.clone();
        }
        let narrow = open(&left.difference(&grow(&whole, 0.02)), 0.4 * w);
        if thin {
            out.thin.extend(middles(&narrow, 0.45 * w, 1.9 * w));
        } else if k == 0 && !narrow.is_empty() {
            // At least one wall, as wide as ever.
            whole = left.clone();
        }
        let ring = grow(&whole, -w / 2.0);
        if ring.is_empty() {
            left = nothing();
            break;
        }
        out.rings.push(ring);
        left = grow(&whole, -step);
    }
    out.inside = left;
    out
}

fn same(a: &CrossSection, b: &CrossSection) -> bool {
    if a.num_vert() != b.num_vert() || a.num_contour() != b.num_contour() {
        return false;
    }
    let (a, b) = (a.to_polygons(), b.to_polygons());
    a.iter().zip(&b).all(|(a, b)| {
        a.len() == b.len()
            && (a.iter().zip(b)).all(|(p, q)| (p.x - q.x).abs() < 1e-9 && (p.y - q.y).abs() < 1e-9)
    })
}

/// The outlines of everything in one filament with the same corrections.
struct Region {
    tool: usize,
    flow: f64,
    own: Vec<CrossSection>,
}

pub fn slice_job(
    job: &Job,
    s: &Settings,
    m: &Machine,
    cancel: &AtomicBool,
) -> Result<Print, String> {
    let s = &s.sane(m);
    if job.items.iter().all(|i| i.solid.is_empty()) {
        return Err("There is nothing on the bed. Choose at least one piece to print.".into());
    }
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN, f64::MIN];
    for i in job.items.iter().filter(|i| !i.solid.is_empty()) {
        let q = i.solid.bounding_box();
        b = [
            b[0].min(q.min.x),
            b[1].min(q.min.y),
            b[2].max(q.max.x),
            b[3].max(q.max.y),
            b[4].max(q.max.z),
        ];
    }
    let slack = 1e-3;
    let under = raft_high(s, m);
    if b[0] < -slack
        || b[1] < -slack
        || b[2] > m.bed[0] + slack
        || b[3] > m.bed[1] + slack
        || b[4] + under > m.bed[2] + slack
    {
        return Err(format!(
            "The model does not fit the {} ({:.0} x {:.0} x {:.0} mm).",
            m.name, m.bed[0], m.bed[1], m.bed[2]
        ));
    }
    if let Some(i) = job.items.iter().find(|i| i.tool >= job.stuff.len()) {
        return Err(format!("Filament {} is not set up.", i.tool + 1));
    }
    let top = heights(&job.items, b[4], s, m);
    let n = top.len();
    if n > 6000 {
        return Err("That is more than 6000 layers; use a thicker layer.".into());
    }
    let stopped = || cancel.load(Ordering::Relaxed);
    let high = |i: usize| top[i] - if i == 0 { 0.0 } else { top[i - 1] };
    let w = m.line();

    // Outlines of each filament; where parts overlap the earlier one wins.
    let mut keys: Vec<(usize, u64, u64)> = Vec::new();
    let mut groups: Vec<Vec<&Item>> = Vec::new();
    for i in &job.items {
        let k = (i.tool, i.flow.to_bits(), i.xy.to_bits());
        match keys.iter().position(|x| *x == k) {
            Some(g) => groups[g].push(i),
            None => {
                keys.push(k);
                groups.push(vec![i]);
            }
        }
    }
    let layers_of = |f: &(dyn Fn(usize) -> CrossSection + Sync)| -> Vec<CrossSection> {
        (0..n)
            .into_par_iter()
            .map(|i| if stopped() { nothing() } else { f(i) })
            .collect()
    };
    let mut regions: Vec<Region> = groups
        .iter()
        .map(|g| {
            let own = layers_of(&|i| {
                let z = top[i] - high(i) / 2.0;
                let all: Vec<CrossSection> = (g.iter())
                    .map(|it| it.solid.slice(z))
                    .filter(|c| !c.is_empty())
                    .collect();
                let c = match all.len() {
                    0 => return nothing(),
                    1 => all.into_iter().next().unwrap(),
                    _ => CrossSection::batch_boolean(&all, OpType::Add),
                };
                let by = s.xy + g[0].xy;
                if by == 0.0 { c } else { grow(&c, by) }
            });
            Region {
                tool: g[0].tool,
                flow: s.flow * g[0].flow,
                own,
            }
        })
        .collect();
    for k in 1..regions.len() {
        let (before, rest) = regions.split_at_mut(k);
        rest[0].own.par_iter_mut().enumerate().for_each(|(i, c)| {
            for r in before.iter() {
                // Parts standing apart keep their outline to the point, so
                // layers alike are still found to be alike.
                if !c.is_empty() && !r.own[i].is_empty() && touch(c, &r.own[i]) {
                    *c = open(&c.difference(&r.own[i]), 0.02);
                }
            }
        });
    }
    let all: Vec<CrossSection> = if regions.len() == 1 {
        regions[0].own.clone()
    } else {
        layers_of(&|i| {
            let l: Vec<_> = regions.iter().map(|r| r.own[i].clone()).collect();
            // Closed over the hair's breadth between neighbours.
            grow(
                &grow(&CrossSection::batch_boolean(&l, OpType::Add), 0.02),
                -0.02,
            )
        })
    };
    if stopped() {
        return Err("Stopped.".into());
    }
    // Layers just like the one below share their work.
    let twin: Vec<usize> = {
        let like: Vec<bool> = (0..n)
            .into_par_iter()
            .map(|i| {
                i > 0
                    && same(&all[i], &all[i - 1])
                    && regions.iter().all(|r| same(&r.own[i], &r.own[i - 1]))
            })
            .collect();
        let mut at = 0;
        (0..n)
            .map(|i| {
                if !like[i] {
                    at = i;
                }
                at
            })
            .collect()
    };

    let mut notes: Vec<String> = Vec::new();
    let balls = |what: &Change| -> Vec<props::Ball> {
        (job.zones.iter())
            .filter(|z| z.what == *what)
            .map(|z| (z.at, z.r))
            .collect()
    };
    let (force, block) = (balls(&Change::Prop), balls(&Change::NoProp));
    let mut held: Props = if s.supports || !force.is_empty() {
        let stack = Stack {
            all: &all,
            top: &top,
        };
        let ask = props::Ask {
            lean: s.lean(),
            bridge: s.bridge,
            everywhere: s.supports,
            tree: s.support_style == "tree",
            bed_only: s.support_bed_only,
        };
        props::build(&stack, &ask, &force, &block, &stopped)
    } else {
        Props::default()
    };
    // Props reach a little past what they hold; not past the bed, though.
    let bed = rect([0.05, 0.05], [m.bed[0] - 0.05, m.bed[1] - 0.05]);
    for c in [&mut held.body, &mut held.roof, &mut held.tree] {
        c.par_iter_mut().flatten().for_each(|c| {
            let b = c.bounds();
            if b.min.x < 0.05
                || b.min.y < 0.05
                || b.max.x > m.bed[0] - 0.05
                || b.max.y > m.bed[1] - 0.05
            {
                *c = c.intersection(&bed);
            }
        });
    }
    let any = [&held.body, &held.tree]
        .iter()
        .any(|l| l.iter().flatten().any(|c| !c.is_empty()));
    if held.on_model > 0 && (any || s.support_bed_only) {
        notes.push(if s.support_bed_only {
            "Some overhangs cannot be reached from the bed, so nothing holds them. Allow supports on the model, or turn the piece.".into()
        } else {
            "Some branches stand on the model itself and may leave a mark there.".into()
        });
    }

    let count = [s.bottom.unwrap_or(s.shells), s.top.unwrap_or(s.shells)];
    let insides: Vec<&Zone> = (job.zones.iter())
        .filter(|z| matches!(z.what, Change::Inside { .. }))
        .collect();
    let mut layers: Vec<Layer> = Vec::with_capacity(n);
    // Walls by layer shape: worked out once for each.
    let mut wall_sets: Vec<HashMap<(usize, usize), Walls>> = Vec::new();
    for r in &regions {
        let mut want: Vec<(usize, usize)> = Vec::new();
        for i in 0..n {
            // The first layer is drawn in, so it is never like another.
            let key = if i == 0 { usize::MAX } else { twin[i].max(1) };
            let mut counts = vec![s.walls];
            counts.extend(insides.iter().filter_map(|z| match &z.what {
                Change::Inside { walls: Some(k), .. } => Some((*k).clamp(1, 20)),
                _ => None,
            }));
            for c in counts {
                want.push((key, c));
            }
        }
        want.sort_unstable();
        want.dedup();
        wall_sets.push(
            want.into_par_iter()
                .map(|(key, c)| {
                    if stopped() {
                        return ((key, c), walls(&nothing(), 0, w, w, false));
                    }
                    let i = if key == usize::MAX { 0 } else { key };
                    let o = if i == 0 && key == usize::MAX && s.foot > 0.0 && s.raft == 0 {
                        let drawn = grow(&r.own[0], -s.foot);
                        if drawn.area() < r.own[0].area() * 0.5 {
                            r.own[0].clone()
                        } else {
                            drawn
                        }
                    } else {
                        r.own[i].clone()
                    };
                    let step = w - high(i) * (1.0 - std::f64::consts::FRAC_PI_4);
                    ((key, c), walls(&o, c, w, step, s.thin))
                })
                .collect(),
        );
    }
    if stopped() {
        return Err("Stopped.".into());
    }
    layers.par_extend((0..n).into_par_iter().map(|i| {
        let h = high(i);
        let mut paths = Vec::new();
        let layer = |paths| Layer {
            z: top[i],
            h,
            paths,
        };
        if stopped() {
            return layer(paths);
        }
        support_lines(&held, i, w, h, &mut paths);
        // Solid model above and below for this many layers: not a skin.
        let mut deep = [nothing(), nothing()];
        for (side, c) in deep.iter_mut().enumerate() {
            *c = all[i].clone();
            for k in 1..=count[side] {
                let j = if side == 0 {
                    i.checked_sub(k)
                } else {
                    Some(i + k).filter(|j| *j < n)
                };
                match j {
                    None => {
                        *c = nothing();
                        break;
                    }
                    Some(j) if twin[j] == twin[i] => {}
                    Some(j) => *c = c.intersection(&all[j]),
                }
            }
        }
        let deep = deep[0].intersection(&deep[1]);
        let seen = match all.get(i + 1) {
            None => all[i].clone(),
            Some(_) if twin[i + 1] == twin[i] => nothing(),
            Some(up) => all[i].difference(up),
        };
        let gaps = if i == 0 || twin[i] == twin[i - 1] || held_up(&held, i) {
            Vec::new()
        } else {
            props::bridges(&all[i], &all[i - 1])
        };
        for (r, sets) in regions.iter().zip(&wall_sets) {
            let key = if i == 0 { usize::MAX } else { twin[i].max(1) };
            let from = paths.len();
            let base = &sets[&(key, s.walls)];
            let mut area = base.inside.clone();
            // Rings, cut where a ball asks for more or fewer of them.
            let mut cut: Vec<(CrossSection, usize)> = Vec::new();
            for z in &insides {
                if let Change::Inside { walls: Some(k), .. } = &z.what {
                    let d = props::disc(&[(z.at, z.r)], top[i] - h / 2.0);
                    if !d.is_empty() {
                        for c in &mut cut {
                            c.0 = c.0.difference(&d);
                        }
                        cut.push((d, (*k).clamp(1, 20)));
                    }
                }
            }
            let zone = cut.iter().fold(nothing(), |a, c| a.union(&c.0));
            let least = cut
                .iter()
                .map(|c| c.1)
                .min()
                .unwrap_or(s.walls)
                .min(s.walls);
            let kind = |k: usize| if k == 0 { Kind::Outer } else { Kind::Inner };
            let edges = (!cut.is_empty()).then(|| Edges::new(&zone));
            let most = base.rings.len();
            for k in (0..most).rev() {
                match &edges {
                    Some(e) if k >= least => {
                        clipped(&base.rings[k], e, false, kind(k), w, &mut paths)
                    }
                    _ => loops(&base.rings[k], kind(k), w, &mut paths),
                }
            }
            for (l, width) in &base.thin {
                paths.push(Path::new(Kind::Thin, l.clone(), *width));
            }
            for (d, k) in &cut {
                let set = &sets[&(key, *k)];
                let e = Edges::new(d);
                for (j, ring) in set.rings.iter().enumerate().skip(least).rev() {
                    clipped(ring, &e, true, kind(j), w, &mut paths);
                }
                area = area.difference(d).union(&set.inside.intersection(d));
            }
            if !area.is_empty() {
                fill_inside(
                    &Inside {
                        s,
                        i,
                        z: top[i],
                        h,
                        w,
                        nozzle: m.nozzle,
                    },
                    &area,
                    &deep,
                    &seen,
                    &gaps,
                    &insides,
                    &mut paths,
                );
            }
            for p in &mut paths[from..] {
                p.tool = r.tool;
                p.flow *= r.flow;
            }
        }
        layer(paths)
    }));
    if stopped() {
        return Err("Stopped.".into());
    }

    let mut foot = all[0].clone();
    for p in [&held.body, &held.roof, &held.tree] {
        if let Some(Some(c)) = p.first() {
            foot = foot.union(c);
        }
    }
    let fits = |p: &[f64; 2]| {
        p[0] >= 0.0
            && p[1] >= 0.0
            && p[0] <= m.bed[0]
            && p[1] <= m.bed[1]
            && !(p[0] < m.avoid[0] && p[1] < m.avoid[1])
    };
    if s.raft > 0 {
        let below = raft(&foot, s, m, w);
        for l in &mut layers {
            l.z += under;
        }
        layers.splice(0..0, below);
        for l in &mut layers[..s.raft] {
            // A raft goes as far as the bed does.
            l.paths.retain(|p| p.pts.iter().all(fits));
        }
    }

    // More than one filament: put a block to push the old one out into.
    let shift = if s.raft > 0 { under } else { 0.0 };
    if let Some(c) = tower::add(&mut layers, job, &foot, m, w, &mut notes)? {
        foot = foot.union(&c);
    }

    // A brim holds the part down; a skirt primes the nozzle.
    let step = w - layers[0].h * (1.0 - std::f64::consts::FRAC_PI_4);
    let mut around = Vec::new();
    let brim = s.brim && s.raft == 0;
    let rings: Vec<f64> = if brim {
        let k = (s.brim_width / step).ceil().max(1.0) as usize;
        (0..k)
            .rev()
            .map(|k| 0.1 + w / 2.0 + k as f64 * step)
            .collect()
    } else if s.raft > 0 {
        vec![]
    } else {
        vec![4.0 + step, 4.0]
    };
    for d in rings {
        let filled: Vec<Vec<Vec2>> = grow(&foot, d)
            .to_polygons()
            .into_iter()
            .filter(|p| ring_area(p) > 0.0)
            .collect();
        let mut ring = Vec::new();
        loops(
            &CrossSection::from_polygons_fill(filled),
            Kind::Skirt,
            w,
            &mut ring,
        );
        // Close to the edge of the bed a brim is cut off, and a skirt left out.
        if ring.iter().flat_map(|p| &p.pts).all(fits) {
            around.append(&mut ring);
        } else if brim {
            let mut free = rect([0.0, 0.0], [m.bed[0], m.bed[1]]);
            if m.avoid[0] > 0.0 {
                free = free.difference(&rect([-1.0, -1.0], m.avoid));
            }
            let e = Edges::new(&free);
            for p in ring {
                let bits = e.clip(&p.pts, true).into_iter();
                let bits = bits.filter(|l| flat::long(l) > 2.0);
                around.extend(bits.map(|l| Path::new(Kind::Skirt, l, w)));
            }
        }
    }
    let tool = layers[0].paths.first().map_or(0, |p| p.tool);
    for p in &mut around {
        p.tool = tool;
    }
    around.append(&mut layers[0].paths);
    layers[0].paths = around;

    let seams: Vec<props::Ball> = (balls(&Change::Seam).into_iter())
        .map(|(c, r)| ([c[0], c[1], c[2] + shift], r))
        .collect();
    let mut at = Start {
        nozzle: [0.0, 0.0],
        seam: s.seam.as_str(),
        last: Vec::new(),
        next: Vec::new(),
        seams: &seams,
        middle: 0.0,
        count: 0,
    };
    for l in &mut layers {
        at.middle = l.z - l.h / 2.0;
        l.paths = order(std::mem::take(&mut l.paths), &mut at);
        at.last = std::mem::take(&mut at.next);
    }
    // Never leave the bed, whatever went before.
    if let Some(p) = layers
        .iter()
        .flat_map(|l| &l.paths)
        .flat_map(|p| &p.pts)
        .find(|p| {
            !(p[0] >= -slack
                && p[1] >= -slack
                && p[0] <= m.bed[0] + slack
                && p[1] <= m.bed[1] + slack)
        })
    {
        return Err(format!(
            "A line would leave the bed at {:.1}, {:.1} mm, so this was not sliced. Give the supports more room: move the piece in, or turn it.",
            p[0], p[1]
        ));
    }
    let pauses: Vec<Pause> = (job.pauses.iter().cloned())
        .map(|mut p| {
            p.z += shift;
            p
        })
        .collect();
    let heats: Vec<(f64, u32)> = job.heats.iter().map(|x| (x.0 + shift, x.1)).collect();
    let (gcode, mut summary, each) = gcode::write(&layers, &pauses, &heats, s, m, &job.stuff);
    summary.notes.splice(0..0, notes);
    Ok(Print {
        layers,
        each,
        gcode,
        summary,
        width: w,
    })
}

/// Whether supports end right under this layer, so that it does not bridge.
fn held_up(p: &Props, i: usize) -> bool {
    [&p.body, &p.roof, &p.tree]
        .iter()
        .any(|l| i >= 2 && matches!(l.get(i - 2), Some(Some(_))))
}

fn support_lines(p: &Props, i: usize, w: f64, h: f64, out: &mut Vec<Path>) {
    let step = w - h * (1.0 - std::f64::consts::FRAC_PI_4);
    if let Some(Some(c)) = p.body.get(i) {
        let c = grow(c, -w / 2.0);
        infill::lines(&c, 2.4, 0.0, 0.0, Kind::Support, w, true, out);
    }
    if let Some(Some(c)) = p.roof.get(i) {
        let c = grow(c, -w / 2.0);
        infill::lines(&c, 2.0 * w, 90.0, 0.0, Kind::Roof, w, true, out);
    }
    if let Some(Some(c)) = p.tree.get(i) {
        let mut ring = grow(c, -w / 2.0);
        // Thin tips are solid; thick branches have two walls and are hollow.
        for _ in 0..2 {
            if ring.is_empty() {
                break;
            }
            loops(&ring, Kind::Support, w, out);
            ring = grow(&ring, -step);
        }
    }
}

struct Inside<'a> {
    s: &'a Settings,
    i: usize,
    z: f64,
    h: f64,
    w: f64,
    nozzle: f64,
}

#[allow(clippy::too_many_arguments)]
fn fill_inside(
    at: &Inside,
    area: &CrossSection,
    deep: &CrossSection,
    seen: &CrossSection,
    gaps: &[(CrossSection, f64, f64)],
    balls: &[&Zone],
    paths: &mut Vec<Path>,
) {
    let (s, w) = (at.s, at.w);
    let step = w - at.h * (1.0 - std::f64::consts::FRAC_PI_4);
    // Sparse only where there is solid model above and below, share by share.
    let mut rest = area.clone();
    let mut parts: Vec<(CrossSection, f64, &str)> = Vec::new();
    for z in balls.iter().rev() {
        if let Change::Inside {
            infill, pattern, ..
        } = &z.what
        {
            let d = props::disc(&[(z.at, z.r)], at.z - at.h / 2.0);
            if !d.is_empty() && (infill.is_some() || pattern.is_some()) {
                parts.push((
                    rest.intersection(&d),
                    infill.unwrap_or(s.infill).clamp(0.0, 100.0),
                    pattern.as_deref().unwrap_or(&s.pattern),
                ));
                rest = rest.difference(&d);
            }
        }
    }
    parts.push((rest, s.infill, s.pattern.as_str()));
    let mut solid = nothing();
    let mut sparse: Vec<(CrossSection, f64, &str)> = Vec::new();
    for (a, share, pattern) in parts {
        if a.is_empty() {
            continue;
        }
        if share >= 99.0 {
            solid = solid.union(&a);
            continue;
        }
        let loose = open(&a.intersection(deep), 1.6);
        solid = solid.union(&a.difference(&loose));
        if share > 0.5 {
            sparse.push((loose, share / 100.0, pattern));
        }
    }
    let mut skin = open(&solid, 0.3);
    let turn = if at.i.is_multiple_of(2) { 45.0 } else { -45.0 };
    // Across gaps in the air, the way that has something to rest on.
    for (gap, angle, _) in gaps {
        let over = grow(gap, 1.2).intersection(&skin);
        if over.area() > 1.0 {
            // A round thread in the air, not a flat bead.
            let d = at.nozzle;
            let from = paths.len();
            infill::lines(
                &grow(&over, -0.05),
                d * 1.02,
                *angle,
                0.0,
                Kind::Bridge,
                d,
                true,
                paths,
            );
            let thread = std::f64::consts::PI * d * d / 4.0;
            for p in &mut paths[from..] {
                p.flow = thread / gcode::bead(at.h, d);
            }
            skin = open(&skin.difference(&over), 0.3);
        }
    }
    let shown = open(&skin.intersection(seen), 0.8);
    let hidden = if shown.is_empty() {
        skin
    } else {
        open(&skin.difference(&shown), 0.3)
    };
    infill::lines(
        &grow(&hidden, -0.05),
        step,
        turn,
        0.0,
        Kind::Solid,
        w,
        true,
        paths,
    );
    infill::lines(
        &grow(&shown, -0.05),
        step,
        turn,
        0.0,
        Kind::Top,
        w,
        true,
        paths,
    );
    for (c, share, pattern) in &sparse {
        // Into the wall a little, to hold on to it.
        let c = grow(c, 0.15 * w).intersection(&grow(area, 0.15 * w));
        infill::sparse(
            &c,
            pattern,
            *share,
            at.i,
            at.z,
            Kind::Infill,
            w,
            step,
            paths,
        );
    }
    if s.ironing && !shown.is_empty() {
        let from = paths.len();
        let c = grow(&shown, -0.1);
        infill::lines(&c, 0.1, turn + 90.0, 0.0, Kind::Ironing, w, true, paths);
        // A tenth of the plastic, over lines that sit five times as close.
        for p in &mut paths[from..] {
            p.flow = 0.1 * 0.1 / step;
        }
    }
}

/// The parts of some rings inside or outside a zone.
fn clipped(c: &CrossSection, e: &Edges, inside: bool, kind: Kind, w: f64, out: &mut Vec<Path>) {
    let mut whole = Vec::new();
    loops(c, kind, w, &mut whole);
    for p in whole {
        for l in e.clip(&p.pts, inside) {
            if flat::long(&l) > w {
                out.push(Path::new(kind, l, w));
            }
        }
    }
}

const RAFT_GAP: f64 = 0.15;
fn raft_layers(s: &Settings, m: &Machine) -> Vec<f64> {
    // Thick ones that even out the bed, then two fine ones to print on.
    let thick = (m.nozzle * 0.7).max(0.1);
    (0..s.raft)
        .map(|k| {
            if k + 2 >= s.raft && k > 0 {
                (m.nozzle * 0.5).max(0.08)
            } else {
                thick
            }
        })
        .collect()
}
fn raft_high(s: &Settings, m: &Machine) -> f64 {
    if s.raft == 0 {
        0.0
    } else {
        raft_layers(s, m).iter().sum::<f64>() + RAFT_GAP
    }
}
fn raft(foot: &CrossSection, s: &Settings, m: &Machine, w: f64) -> Vec<Layer> {
    let mut z = 0.0;
    // Close together feet share one raft.
    let wide = grow(&grow(foot, 6.0), -3.0);
    (raft_layers(s, m).into_iter().enumerate())
        .map(|(k, h)| {
            z += h;
            let top = k + 2 >= s.raft && k > 0;
            let c = grow(&wide, if k == 0 { 1.5 } else { 0.0 });
            let mut paths = Vec::new();
            loops(&grow(&c, -w / 2.0), Kind::Raft, w, &mut paths);
            let step = if top { 1.05 * w } else { 2.2 * w };
            let angle = if k % 2 == 0 { 0.0 } else { 90.0 };
            infill::lines(
                &grow(&c, -w),
                step,
                angle,
                0.0,
                Kind::Raft,
                w,
                true,
                &mut paths,
            );
            Layer { z, h, paths }
        })
        .collect()
}

pub(crate) fn ring_area(p: &[Vec2]) -> f64 {
    (0..p.len())
        .map(|i| p[i].x * p[(i + 1) % p.len()].y - p[(i + 1) % p.len()].x * p[i].y)
        .sum()
}

// ---------------------------------------------------------------- order

/// Where the nozzle is, and where loops like to start.
struct Start<'a> {
    nozzle: P,
    seam: &'a str,
    /// Seams of the layer below, and of this one.
    last: Vec<P>,
    next: Vec<P>,
    seams: &'a [props::Ball],
    middle: f64,
    count: u64,
}

impl Start<'_> {
    /// Where to start an outer loop: a point of it, by its place in the list,
    /// adding one in the middle of a side if need be.
    fn seam(&mut self, pts: &mut Vec<P>) -> usize {
        // `pts` has no repeated end here.
        let n = pts.len();
        let best = |cost: &dyn Fn(usize) -> f64| {
            (0..n)
                .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
                .unwrap_or(0)
        };
        // Painted: as near as it goes to the middle of the ball.
        for (c, r) in self.seams {
            let q = r * r - (self.middle - c[2]).powi(2);
            if q <= 0.0 {
                continue;
            }
            let mut found: Option<(f64, usize, P)> = None;
            for i in 0..n {
                let (a, b) = (pts[i], pts[(i + 1) % n]);
                let d = [b[0] - a[0], b[1] - a[1]];
                let l = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
                let t = (((c[0] - a[0]) * d[0] + (c[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0);
                let p = flat::mix(a, b, t);
                let off = dist(p, [c[0], c[1]]);
                if off * off < q && found.is_none_or(|f| off < f.0) {
                    found = Some((off, i, p));
                }
            }
            if let Some((_, i, p)) = found {
                if dist(p, pts[i]) < 0.05 {
                    return i;
                }
                if dist(p, pts[(i + 1) % n]) < 0.05 {
                    return (i + 1) % n;
                }
                pts.insert(i + 1, p);
                return i + 1;
            }
        }
        // How much a corner hides a seam: folds in most, sticks out some.
        let ring: f64 = (0..n)
            .map(|i| pts[i][0] * pts[(i + 1) % n][1] - pts[(i + 1) % n][0] * pts[i][1])
            .sum::<f64>()
            .signum();
        let bend = |i: usize| {
            let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            let t = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
            let t = t * ring;
            if t < -0.3 { 2.0 * -t } else { t.max(0.0) }
        };
        match self.seam {
            "back" => best(&|i| -pts[i][1] - 0.5 * bend(i)),
            "nearest" => best(&|i| dist(pts[i], self.nozzle)),
            "random" => {
                self.count = self
                    .count
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                (self.count >> 33) as usize % n
            }
            _ => {
                // Over the seam below when there is one, else in a corner.
                let near = |i: usize| {
                    self.last
                        .iter()
                        .map(|p| dist(*p, pts[i]))
                        .fold(f64::MAX, f64::min)
                };
                let over = best(&near);
                if near(over) < 1.5 {
                    over
                } else {
                    best(&|i| -10.0 * bend(i) - 0.05 * pts[i][1])
                }
            }
        }
    }
}

/// Shorten the travel inside runs of the same kind: always go to the nearest
/// next path, starting loops at their closest point or at their seam.
fn order(paths: Vec<Path>, at: &mut Start) -> Vec<Path> {
    let mut out: Vec<Path> = Vec::with_capacity(paths.len());
    let mut i = 0;
    while i < paths.len() {
        let (kind, tool) = (paths[i].kind, paths[i].tool);
        let mut j = i;
        while j < paths.len() && paths[j].kind == kind && paths[j].tool == tool {
            j += 1;
        }
        let mut left: Vec<Path> = paths[i..j].to_vec();
        while !left.is_empty() {
            let (mut best, mut bd, mut bk) = (0, f64::MAX, 0);
            for (n, p) in left.iter().enumerate() {
                let closed = p.closed();
                for (k, q) in p.pts.iter().enumerate() {
                    if (closed || k == 0 || k + 1 == p.pts.len()) && dist(*q, at.nozzle) < bd {
                        (best, bd, bk) = (n, dist(*q, at.nozzle), k);
                    }
                }
            }
            let mut p = left.swap_remove(best);
            if p.closed() {
                p.pts.pop();
                if kind == Kind::Outer {
                    bk = at.seam(&mut p.pts);
                    at.next.push(p.pts[bk]);
                }
                let n = p.pts.len();
                p.pts.rotate_left(bk % n);
                p.pts.push(p.pts[0]);
            } else if bk > 0 {
                p.pts.reverse();
            }
            at.nozzle = *p.pts.last().unwrap();
            out.push(p);
        }
        i = j;
    }
    out
}

/// A free rectangle on the bed, for the block colours are changed over.
pub(crate) fn free_spot(taken: &CrossSection, size: P, m: &Machine) -> Option<P> {
    let near = grow(taken, 6.0);
    let mut best: Option<(f64, P)> = None;
    let b = taken.bounds();
    let mid = [(b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0];
    let (nx, ny) = (24, 24);
    for x in 0..=nx {
        for y in 0..=ny {
            let lo = [
                2.0 + (m.bed[0] - 4.0 - size[0]) * x as f64 / nx as f64,
                2.0 + (m.bed[1] - 4.0 - size[1]) * y as f64 / ny as f64,
            ];
            let hi = [lo[0] + size[0], lo[1] + size[1]];
            if lo[0] < 0.0
                || lo[1] < 0.0
                || (lo[0] < m.avoid[0] && lo[1] < m.avoid[1])
                || !rect(lo, hi).intersection(&near).is_empty()
            {
                continue;
            }
            let d = dist([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0], mid);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, lo));
            }
        }
    }
    best.map(|b| b.1)
}
