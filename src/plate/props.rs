//! What holds up plastic that would hang in the air: where it is needed, and
//! straight or branching props that carry it down.
use super::flat::{Edges, P, circle, dist, grow, nothing, open};
use manifold_rust::cross_section::CrossSection;
use manifold_rust::types::OpType;
use rayon::prelude::*;

/// Props stay this far from the side of the model, mm.
const CLEAR: f64 = 0.6;
/// A flat stretch held at both ends may be this long without props, mm.
/// (Bambu Studio and OrcaSlicer both allow 10 before they prop a bridge.)
pub const BRIDGE: f64 = 10.0;

/// The layers of what is printed: outlines and the height of each.
pub struct Stack<'a> {
    pub all: &'a [CrossSection],
    /// Top of each layer.
    pub top: &'a [f64],
}
impl Stack<'_> {
    pub fn high(&self, i: usize) -> f64 {
        self.top[i] - if i == 0 { 0.0 } else { self.top[i - 1] }
    }
    fn middle(&self, i: usize) -> f64 {
        self.top[i] - self.high(i) / 2.0
    }
}

pub fn lean(angle: f64) -> f64 {
    angle.clamp(5.0, 85.0).to_radians().tan()
}

/// The way to run lines across a gap so that both ends rest on `below`: the
/// angle in degrees and the longest free stretch. None when they cannot.
pub fn across(gap: &CrossSection, below: &Edges) -> Option<(f64, f64)> {
    const REST: f64 = 0.8;
    let wide = grow(gap, REST);
    let polys = gap.to_polygons();
    // Straight up and across, every 15 degrees, and along its longest sides.
    let mut sides: Vec<(f64, f64)> = (polys.iter())
        .flat_map(|p| (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])))
        .map(|(a, b)| {
            let l = (b.x - a.x).hypot(b.y - a.y);
            (l, (b.y - a.y).atan2(b.x - a.x).to_degrees())
        })
        .collect();
    sides.sort_by(|a, b| b.0.total_cmp(&a.0));
    let tries = (0..12).map(|k| k as f64 * 15.0).chain(
        sides
            .iter()
            .take(4)
            .flat_map(|s| [s.1, s.1 + 90.0])
            .map(|a| a.rem_euclid(180.0)),
    );
    let mut best: Option<(f64, f64, f64)> = None;
    for angle in tries {
        let turned = wide.rotate(-angle);
        let b = turned.bounds();
        let step = ((b.max.y - b.min.y) / 60.0).max(0.6);
        let edges = Edges::new(&turned);
        let (s, c) = angle.to_radians().sin_cos();
        let back = |p: P| [p[0] * c - p[1] * s, p[0] * s + p[1] * c];
        let (mut all, mut held, mut longest) = (0.0, 0.0, 0.0f64);
        let mut y = b.min.y + step / 2.0;
        while y < b.max.y {
            for l in edges.clip(&[[b.min.x - 1.0, y], [b.max.x + 1.0, y]], true) {
                let (p, q) = (l[0], l[l.len() - 1]);
                let free = dist(p, q) - 2.0 * REST;
                if free <= 0.0 {
                    continue; // only the rim
                }
                all += free;
                if below.holds(back(p)) && below.holds(back(q)) {
                    held += free;
                    longest = longest.max(free);
                }
            }
            y += step;
        }
        if all <= 0.0 {
            continue;
        }
        let share = held / all;
        if best.is_none_or(|b| share > b.0 + 0.02 || (share > b.0 - 0.02 && longest < b.2 - 0.05)) {
            best = Some((share, angle, longest));
        }
    }
    best.filter(|b| b.0 > 0.9).map(|b| (b.1, b.2))
}

/// The flat gaps of a layer that lines can cross, with their way and length.
pub fn bridges(here: &CrossSection, below: &CrossSection) -> Vec<(CrossSection, f64, f64)> {
    let loose = open(&here.difference(below), 0.8);
    if loose.is_empty() {
        return Vec::new();
    }
    let edges = Edges::new(below);
    (loose.decompose().into_iter())
        .filter_map(|g| across(&g, &edges).map(|(a, l)| (g, a, l)))
        .collect()
}

/// What layer `i` has that nothing holds up. `middle` is the height of a
/// layer's middle.
pub fn hanging(
    layer: &(dyn Fn(usize) -> CrossSection + Sync),
    middle: &(dyn Fn(usize) -> f64 + Sync),
    i: usize,
    lean: f64,
    bridge: f64,
) -> CrossSection {
    let here = layer(i);
    let z = middle(i);
    let past = |k: usize| here.difference(&grow(&layer(k), lean * (z - middle(k))));
    // One layer finds what hangs in the air; a slope only shows over a few.
    // What the layers in between hold up drops out further down.
    let mut far = i - 1;
    while far > 0 && z - middle(far) < 2.0 - 1e-6 {
        far -= 1;
    }
    let mut hang = open(&past(i - 1), 0.6);
    if far + 1 < i {
        hang = hang.union(&open(&past(far), 0.3));
    }
    if hang.is_empty() || bridge <= 0.0 {
        return hang;
    }
    for (gap, _, long) in bridges(&here, &layer(i - 1)) {
        if long <= bridge {
            hang = hang.difference(&grow(&gap, 1.2));
        }
    }
    hang
}

/// Whether props would go anywhere under a shape standing on zero, given its
/// overhanging faces as height and area. Lattices lean a lot and still hold
/// themselves up.
pub fn needed(
    layer: &(dyn Fn(usize) -> CrossSection + Sync),
    faces: &[(f64, f64)],
    h: f64,
    lean: f64,
    bridge: f64,
) -> bool {
    let mut at = std::collections::BTreeMap::<usize, f64>::new();
    for (z, area) in faces {
        *at.entry((z / h - 0.5).ceil().max(2.0) as usize)
            .or_default() += area;
    }
    // Where most of it hangs says enough.
    let mut at: Vec<_> = at.into_iter().collect();
    at.sort_by(|a, b| b.1.total_cmp(&a.1));
    at.truncate(60);
    let middle = |i: usize| (i as f64 + 0.5) * h;
    let volume: f64 = at
        .into_par_iter()
        .map(|(i, _)| {
            let hang = grow(&hanging(layer, &middle, i, lean, bridge), 0.8);
            let free = open(&hang.difference(&grow(&layer(i - 2), CLEAR)), 0.5);
            free.area() * i as f64 * h
        })
        .sum();
    // The first millimetre of a lattice gets a few scraps: not worth asking.
    volume > 200.0
}

/// Props, layer by layer.
#[derive(Default)]
pub struct Props {
    /// Filled loosely.
    pub body: Vec<Option<CrossSection>>,
    /// Right under the model: filled closely, so its underside comes out flat.
    pub roof: Vec<Option<CrossSection>>,
    /// Branches, printed as rings.
    pub tree: Vec<Option<CrossSection>>,
    /// Places a branch had to stand on the model itself, or could not start.
    pub on_model: usize,
}

pub struct Ask {
    pub lean: f64,
    pub bridge: f64,
    pub everywhere: bool,
    pub tree: bool,
    pub bed_only: bool,
}

/// Balls painted on the model: a middle and a radius on the bed.
pub type Ball = ([f64; 3], f64);

pub fn disc(balls: &[Ball], z: f64) -> CrossSection {
    let all: Vec<CrossSection> = balls
        .iter()
        .filter_map(|(c, r)| {
            let q = r * r - (z - c[2]).powi(2);
            (q > 0.01).then(|| circle([c[0], c[1]], q.sqrt()))
        })
        .collect();
    match all.len() {
        0 => nothing(),
        1 => all.into_iter().next().unwrap(),
        _ => CrossSection::batch_boolean(&all, OpType::Add),
    }
}

/// Where props have to start, for every layer.
fn starts(
    s: &Stack,
    ask: &Ask,
    force: &[Ball],
    block: &[Ball],
    stopped: &(dyn Fn() -> bool + Sync),
) -> Vec<CrossSection> {
    let n = s.all.len();
    let mut out: Vec<CrossSection> = (1..n)
        .into_par_iter()
        .map(|i| {
            if stopped() {
                return nothing();
            }
            let mut hang = if ask.everywhere {
                hanging(
                    &|k| s.all[k].clone(),
                    &|k| s.middle(k),
                    i,
                    ask.lean,
                    ask.bridge,
                )
            } else {
                nothing()
            };
            // The underside of layer i is what a ball was put on.
            let z = s.top[i - 1];
            if !block.is_empty() && !hang.is_empty() {
                hang = hang.difference(&disc(block, z));
            }
            if !force.is_empty() {
                let near = disc(force, z);
                if !near.is_empty() {
                    let under = open(&s.all[i].difference(&s.all[i - 1]), 0.05);
                    hang = hang.union(&under.intersection(&near));
                }
            }
            hang
        })
        .collect();
    out.insert(0, nothing());
    out
}

pub fn build(
    s: &Stack,
    ask: &Ask,
    force: &[Ball],
    block: &[Ball],
    stopped: &(dyn Fn() -> bool + Sync),
) -> Props {
    let hang = starts(s, ask, force, block, stopped);
    if hang.iter().all(CrossSection::is_empty) {
        return Props::default();
    }
    if ask.tree {
        branches(s, ask, &hang, stopped)
    } else {
        columns(s, ask, &hang, stopped)
    }
}

/// Never right against the model above: one empty layer lets it snap off.
fn under(s: &Stack, i: usize, c: &CrossSection) -> CrossSection {
    match s.all.get(i + 1) {
        Some(up) if !up.is_empty() => c.difference(up),
        _ => c.clone(),
    }
}

/// Straight down to the bed, or to the part of the model below.
fn columns(
    s: &Stack,
    ask: &Ask,
    hang: &[CrossSection],
    stopped: &(dyn Fn() -> bool + Sync),
) -> Props {
    let n = s.all.len();
    let mut area: Vec<Option<CrossSection>> = vec![None; n];
    let mut carry: Option<CrossSection> = None;
    let mut waiting: Option<CrossSection> = None;
    for i in (1..n).rev() {
        if stopped() {
            break;
        }
        if let Some(c) = &carry {
            let free = c.difference(&grow(&s.all[i], CLEAR));
            let kept = open(&under(s, i, &free), 0.5);
            area[i] = (!kept.is_empty()).then_some(kept);
            carry = Some(free.simplify(0.005));
        }
        // Each overhang waits one layer, which leaves a gap that snaps off.
        if let Some(w) = waiting.take() {
            carry = Some(carry.map_or(w.clone(), |c| c.union(&w)));
        }
        waiting = (!hang[i].is_empty()).then(|| grow(&hang[i], 0.8));
    }
    if let Some(c) = carry {
        let foot = open(&c.difference(&grow(&s.all[0], CLEAR)), 0.5);
        area[0] = (!foot.is_empty()).then_some(foot);
    }
    let mut on_model = 0;
    if ask.bed_only {
        // Only what stands on something that stands on the bed.
        for i in 1..n {
            let Some(a) = area[i].take() else { continue };
            let kept = area[i - 1]
                .as_ref()
                .map(|b| open(&a.intersection(&grow(b, 0.3)), 0.5));
            let lost = a.area() - kept.as_ref().map_or(0.0, CrossSection::area);
            on_model += usize::from(lost > 1.0);
            area[i] = kept.filter(|k| !k.is_empty());
        }
    }
    let split: Vec<_> = (0..n)
        .into_par_iter()
        .map(|i| {
            let Some(a) = &area[i] else {
                return (None, None);
            };
            // Closed in the last two layers under the model.
            let roof = match area.get(i + 2) {
                Some(Some(up)) => open(&a.difference(&grow(up, 0.1)), 0.9),
                _ => a.clone(),
            };
            if roof.is_empty() || i == 0 {
                return (Some(a.clone()), None);
            }
            let body = open(&a.difference(&roof), 0.5);
            ((!body.is_empty()).then_some(body), Some(roof))
        })
        .collect();
    let (body, roof) = split.into_iter().unzip();
    Props {
        body,
        roof,
        tree: Vec::new(),
        on_model,
    }
}

// ---------------------------------------------------------------- branches

/// Radii a branch may have, mm: thin at the tip, thicker as it goes down.
const THICK: [f64; 6] = [0.8, 1.1, 1.5, 2.0, 2.6, 3.4];
/// A branch grows to the next radius after this much height, mm.
const RISE: f64 = 7.0;

#[derive(Clone)]
struct Tip {
    at: P,
    /// How far down it has come, which makes it thicker.
    down: f64,
    size: usize,
    /// It can still reach the bed.
    free: bool,
}

/// Branches that lean at most 40 degrees, keep clear of the model and join on
/// the way down. Working out from the bed up where a branch may be, so that
/// one never walks into a dead end, is the idea of T. Vanek et al., "Clever
/// Support" (Computer Graphics Forum 33, 2014) as Cura's tree supports use it.
fn branches(
    s: &Stack,
    ask: &Ask,
    hang: &[CrossSection],
    stopped: &(dyn Fn() -> bool + Sync),
) -> Props {
    let n = s.all.len();
    let walk = |i: usize| s.high(i) * 40f64.to_radians().tan();
    // For each thickness: what is in the way, and from where no way leads down.
    let maps: Vec<(Vec<Edges>, Vec<Edges>)> = THICK
        .par_iter()
        .map(|r| {
            let solid: Vec<CrossSection> = (s.all.par_iter())
                .map(|o| {
                    if stopped() {
                        nothing()
                    } else {
                        grow(o, r + CLEAR)
                    }
                })
                .collect();
            let mut dead: Vec<CrossSection> = Vec::with_capacity(n);
            for i in 0..n {
                let up = match dead.last() {
                    Some(d) if !d.is_empty() && !stopped() => {
                        let left = grow(d, -walk(i) * 0.98);
                        if left.is_empty() {
                            solid[i].clone()
                        } else {
                            solid[i].union(&left)
                        }
                    }
                    _ => solid[i].clone(),
                };
                // Each step adds points to every round corner: keep only the ones
                // that matter, or the last layers take for ever.
                dead.push(up.simplify(0.02));
            }
            (
                solid.par_iter().map(Edges::new).collect(),
                dead.par_iter().map(Edges::new).collect(),
            )
        })
        .collect();
    let mut tips: Vec<Tip> = Vec::new();
    let mut tree: Vec<Option<CrossSection>> = vec![None; n];
    let mut on_model = 0;
    for i in (0..n).rev() {
        if stopped() {
            break;
        }
        // New ones under what hangs two layers up: a gap that snaps off.
        if i + 2 < n && !hang[i + 2].is_empty() {
            for p in spread(&hang[i + 2], 2.6) {
                if tips.iter().any(|t| dist(t.at, p) < 2.0) {
                    continue;
                }
                let (solid, dead) = (&maps[0].0[i], &maps[0].1[i]);
                let at = if solid.holds(p) {
                    // Close beside the wall: stand off from it.
                    match away(solid, p, 1.6) {
                        Some(q) => q,
                        None => {
                            on_model += 1;
                            continue;
                        }
                    }
                } else {
                    p
                };
                let free = !dead.holds(at);
                if !free && ask.bed_only {
                    on_model += 1;
                    continue;
                }
                tips.push(Tip {
                    at,
                    down: 0.0,
                    size: 0,
                    free,
                });
            }
        }
        if tips.is_empty() {
            continue;
        }
        // Close ones become one.
        let mut k = 0;
        while k < tips.len() {
            let mut j = k + 1;
            while j < tips.len() {
                // Not sooner, or the one that goes has nothing under it.
                let near = dist(tips[k].at, tips[j].at) < 0.3;
                if near && tips[k].free == tips[j].free {
                    let t = tips.swap_remove(j);
                    tips[k].size = tips[k].size.max(t.size);
                    if t.down > tips[k].down {
                        tips[k] = Tip {
                            size: tips[k].size,
                            ..t
                        };
                    }
                } else {
                    j += 1;
                }
            }
            k += 1;
        }
        let rings: Vec<CrossSection> = tips
            .iter()
            .map(|t| {
                // A wide foot holds on to the bed.
                let foot = (2.0 - s.top[i]).max(0.0);
                circle(t.at, THICK[t.size] + foot)
            })
            .collect();
        let all = CrossSection::batch_boolean(&rings, OpType::Add)
            .difference(&grow(&s.all[i], CLEAR * 0.8));
        let all = under(s, i, &all);
        tree[i] = (!all.is_empty()).then_some(all);
        if i == 0 {
            break;
        }
        // One layer down: towards the nearest other, as far as there is room.
        let (h, step) = (s.high(i), walk(i));
        let was = tips.clone();
        let moved: Vec<Option<Tip>> = was
            .par_iter()
            .enumerate()
            .map(|(k, t)| {
                let mut t = t.clone();
                t.down += h;
                if t.size + 1 < THICK.len() && t.down > RISE * (t.size + 1) as f64 {
                    let up = &maps[t.size + 1];
                    let bar = if t.free { &up.1[i - 1] } else { &up.0[i - 1] };
                    if !bar.holds(t.at) {
                        t.size += 1;
                    }
                }
                let map = &maps[t.size];
                let bar = if t.free { &map.1[i - 1] } else { &map.0[i - 1] };
                let to = was
                    .iter()
                    .enumerate()
                    .filter(|(j, o)| *j != k && o.free == t.free)
                    .map(|(_, o)| (dist(o.at, t.at), o.at))
                    .filter(|o| o.0 < 25.0)
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    // They have to meet before the bed to be worth it.
                    .filter(|o| o.0 < 1.7 * s.top[i]);
                if let Some((d, q)) = to {
                    let go = (step / d).min(0.5);
                    let p = super::flat::mix(t.at, q, go);
                    if !bar.holds(p) {
                        t.at = p;
                        return Some(t);
                    }
                }
                if !bar.holds(t.at) {
                    return Some(t);
                }
                if let Some(p) = away(bar, t.at, step * 1.05 + 0.05) {
                    t.at = p;
                    return Some(t);
                }
                // Nowhere to go: it stands on the model here.
                None
            })
            .collect();
        on_model += moved.iter().filter(|t| t.is_none()).count();
        tips = moved.into_iter().flatten().collect();
    }
    Props {
        body: Vec::new(),
        roof: Vec::new(),
        tree,
        on_model,
    }
}

/// Just outside the nearest edge, if that is within `far`.
fn away(bar: &Edges, p: P, far: f64) -> Option<P> {
    let q = bar.nearest(p, far)?;
    let d = dist(p, q);
    if d < 1e-9 {
        return None;
    }
    let k = (d + 0.02) / d;
    let out = [p[0] + (q[0] - p[0]) * k, p[1] + (q[1] - p[1]) * k];
    (!bar.holds(out)).then_some(out)
}

/// Points over an area, no further apart than `step`, narrow bits included.
fn spread(c: &CrossSection, step: f64) -> Vec<P> {
    let mut out: Vec<P> = Vec::new();
    for part in c.decompose() {
        let e = Edges::new(&part);
        let before = out.len();
        let (nx, ny) = (
            ((e.max[0] - e.min[0]) / step).ceil().max(1.0) as usize,
            ((e.max[1] - e.min[1]) / step).ceil().max(1.0) as usize,
        );
        for y in 0..ny {
            for x in 0..nx {
                let p = [
                    e.min[0] + (e.max[0] - e.min[0]) * (x as f64 + 0.5) / nx as f64,
                    e.min[1] + (e.max[1] - e.min[1]) * (y as f64 + 0.5) / ny as f64,
                ];
                if e.holds(p) {
                    out.push(p);
                }
            }
        }
        // The rim, where the grid missed it.
        for ring in grow(&part, -0.3).to_polygons() {
            let mut since = step;
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                let (a, b) = ([a.x, a.y], [b.x, b.y]);
                let l = dist(a, b);
                let mut at = step - since;
                while at < l {
                    let p = super::flat::mix(a, b, at / l);
                    if out[before..].iter().all(|q| dist(*q, p) > step * 0.7) {
                        out.push(p);
                    }
                    at += step;
                }
                since = l - (at - step);
            }
        }
        if out.len() == before
            && let Some(p) = part.to_polygons().first().and_then(|r| r.first())
        {
            out.push([p.x, p.y]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plate::flat::rect;

    #[test]
    fn a_gap_between_two_walls_is_crossed_the_short_way() {
        let walls = rect([0.0, 0.0], [5.0, 30.0]).union(&rect([13.0, 0.0], [18.0, 30.0]));
        let roof = rect([0.0, 0.0], [18.0, 30.0]);
        let b = bridges(&roof, &walls);
        assert_eq!(b.len(), 1);
        assert!(b[0].1.rem_euclid(180.0) < 1.0, "{}", b[0].1);
        assert!((b[0].2 - 8.0).abs() < 0.2, "{}", b[0].2);
        // A shelf held on one side only is no bridge.
        assert!(bridges(&roof, &rect([0.0, 0.0], [5.0, 30.0])).is_empty());
    }

    #[test]
    fn branches_reach_the_bed_and_never_touch_the_model() {
        // A plate 30 mm up on a post, with a block under one side.
        let n = 160;
        let post = rect([-4.0, -4.0], [4.0, 4.0]);
        let low = post.union(&rect([10.0, -10.0], [20.0, 10.0]));
        let table = rect([-25.0, -25.0], [25.0, 25.0]);
        let all: Vec<_> = (0..n)
            .map(|i| match i {
                0..60 => low.clone(),
                60..150 => post.clone(),
                _ => table.clone(),
            })
            .collect();
        let top: Vec<f64> = (0..n).map(|i| (i + 1) as f64 * 0.2).collect();
        let s = Stack {
            all: &all,
            top: &top,
        };
        let ask = Ask {
            lean: 1.2,
            bridge: BRIDGE,
            everywhere: true,
            tree: true,
            bed_only: true,
        };
        let p = build(&s, &ask, &[], &[], &|| false);
        for i in 0..149 {
            let t = p.tree[i]
                .as_ref()
                .unwrap_or_else(|| panic!("nothing at {i}"));
            let hit = t.intersection(&grow(&all[i], 0.4)).area();
            assert!(hit < 1e-6, "layer {i} touches the model: {hit}");
            if i > 0 {
                // Every bit stands on the layer below, leaning no more than it may.
                let loose = t.difference(&grow(p.tree[i - 1].as_ref().unwrap(), 0.25));
                let loose = open(&loose, 0.3);
                assert!(loose.is_empty(), "loose at {i}: {:?}", loose.bounds());
            }
        }
        // It joins on the way: far less plastic at the bed than at the top.
        let tips = p.tree[148].as_ref().unwrap().decompose().len();
        let feet = p.tree[12].as_ref().unwrap().decompose().len();
        assert!(feet * 3 < tips, "{tips} tips, {feet} feet");
        assert!(p.tree[149].is_none(), "no gap under the table");
    }

    #[test]
    fn paint_adds_props_and_takes_them_away() {
        let n = 60;
        let post = rect([-4.0, -4.0], [4.0, 4.0]);
        let table = rect([-20.0, -4.0], [20.0, 4.0]);
        let all: Vec<_> = (0..n)
            .map(|i| if i < 50 { post.clone() } else { table.clone() })
            .collect();
        let top: Vec<f64> = (0..n).map(|i| (i + 1) as f64 * 0.2).collect();
        let s = Stack {
            all: &all,
            top: &top,
        };
        let ask = |everywhere| Ask {
            lean: 1.2,
            bridge: BRIDGE,
            everywhere,
            tree: false,
            bed_only: false,
        };
        let left: Ball = ([-14.0, 0.0, 10.0], 6.0);
        let area = |p: &Props, x0: f64, x1: f64| {
            p.body.get(20).cloned().flatten().map_or(0.0, |a| {
                a.intersection(&rect([x0, -50.0], [x1, 50.0])).area()
            })
        };
        let only = build(&s, &ask(false), &[left], &[], &|| false);
        assert!(area(&only, -50.0, 0.0) > 30.0 && area(&only, 0.0, 50.0) == 0.0);
        let but = build(&s, &ask(true), &[], &[left], &|| false);
        assert!(area(&but, 0.0, 50.0) > 80.0);
        assert!(area(&but, -17.0, -11.0) < 1.0);
    }
}
