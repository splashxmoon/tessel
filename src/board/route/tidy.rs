//! From paths on the grid to tracks: loose ends cut off, ends drawn to the
//! middle of their pads, and corners taken out wherever the rules allow.
use super::geo::*;
use super::grid::Grid;
use super::judge::*;
use crate::board::{Design, P, Track, Via};
use std::collections::{BTreeMap, BTreeSet};

/// What a corner is worth in millimetres of track, by how sharp it is.
fn corner(a: P, b: P, c: P) -> f64 {
    let (u, v) = (sub(b, a), sub(c, b));
    let cos = (u[0] * v[0] + u[1] * v[1]) / (far(a, b) * far(b, c)).max(1e-12);
    match cos {
        c if c > 0.999 => 0.0,
        c if c > 0.7 => 0.15,
        c if c > -0.01 => 0.6,
        _ => 6.0,
    }
}

fn price(p: &[P]) -> f64 {
    let l: f64 = p.windows(2).map(|w| far(w[0], w[1])).sum();
    l + p.windows(3).map(|w| corner(w[0], w[1], w[2])).sum::<f64>()
}

/// The ways from one point to another in straight and 45 degree pieces.
fn ways(a: P, b: P) -> Vec<Vec<P>> {
    let d = sub(b, a);
    let (x, y) = (d[0].abs(), d[1].abs());
    if x < 1e-9 || y < 1e-9 || (x - y).abs() < 1e-9 {
        return vec![vec![a, b]];
    }
    let m = x.min(y);
    let s = [m * d[0].signum(), m * d[1].signum()];
    vec![
        vec![a, [a[0] + s[0], a[1] + s[1]], b],
        vec![a, [b[0] - s[0], b[1] - s[1]], b],
    ]
}

fn clean(p: &mut Vec<P>) {
    p.dedup_by(|a, b| far(*a, *b) < 1e-9);
    let mut i = 1;
    while i + 1 < p.len() {
        if corner(p[i - 1], p[i], p[i + 1]) == 0.0 {
            p.remove(i);
        } else {
            i += 1;
        }
    }
}

struct Chain {
    net: usize,
    layer: usize,
    path: Vec<P>,
    ids: Vec<u32>,
}

struct Pen<'a> {
    d: &'a Design,
    all: Index,
}

impl Pen<'_> {
    fn items(&self, net: usize, layer: usize, path: &[P]) -> Vec<Item> {
        let n = need(self.d, Some(net));
        (path.windows(2))
            .map(|w| Item {
                shape: Shape::line(w[0], w[1], n.width / 2.0),
                net: Some(net),
                layers: (layer, layer),
                clear: n.clear,
                gap: false,
            })
            .collect()
    }

    fn fits(&self, net: usize, layer: usize, path: &[P]) -> bool {
        !(self.items(net, layer, path).iter()).any(|i| self.all.clash(i))
    }

    fn put(&mut self, c: &mut Chain) {
        let items = self.items(c.net, c.layer, &c.path);
        c.ids = items.into_iter().map(|i| self.all.add(i)).collect();
    }

    fn shorten(&mut self, c: &mut Chain) -> bool {
        c.ids.drain(..).for_each(|i| self.all.take(i));
        let was = price(&c.path);
        clean(&mut c.path);
        let mut again = true;
        while again {
            again = false;
            'look: for i in 0..c.path.len().saturating_sub(2) {
                for j in (i + 2..c.path.len()).rev() {
                    let now = price(&c.path);
                    for w in ways(c.path[i], c.path[j]) {
                        let mut p = c.path[..i].to_vec();
                        p.extend_from_slice(&w);
                        p.extend_from_slice(&c.path[j + 1..]);
                        clean(&mut p);
                        if price(&p) < now - 1e-6 && self.fits(c.net, c.layer, &w) {
                            c.path = p;
                            again = true;
                            break 'look;
                        }
                    }
                }
            }
        }
        self.put(c);
        price(&c.path) < was - 1e-6
    }
}

type Near = BTreeMap<u32, BTreeSet<u32>>;

/// Cuts off ends that lead nowhere, and gives the vias that are needed.
fn prune(grid: &Grid, paths: &[Vec<u32>], held: impl Fn(u32) -> bool) -> (Near, BTreeSet<u32>) {
    let mut next: Near = BTreeMap::new();
    let mut vias = BTreeSet::new();
    for w in paths.iter().flat_map(|p| p.windows(2)) {
        if grid.flat(w[0]) == grid.flat(w[1]) {
            vias.insert(grid.flat(w[0]));
        } else {
            next.entry(w[0]).or_default().insert(w[1]);
            next.entry(w[1]).or_default().insert(w[0]);
        }
    }
    loop {
        // A via is of use when at least two layers have something at it.
        let used = |v: u32, next: &Near| {
            (0..grid.layers)
                .filter(|&l| next.contains_key(&grid.on(v, l)) || held(grid.on(v, l)))
                .count()
        };
        let idle: Vec<u32> = (vias.iter().copied())
            .filter(|&v| used(v, &next) < 2)
            .collect();
        let ends: Vec<u32> = (next.iter())
            .filter(|(i, n)| n.len() == 1 && !held(**i))
            .filter(|(i, _)| !vias.contains(&grid.flat(**i)) || idle.contains(&grid.flat(**i)))
            .map(|(i, _)| *i)
            .collect();
        if idle.is_empty() && ends.is_empty() {
            return (next, vias);
        }
        idle.iter().for_each(|v| {
            vias.remove(v);
        });
        for e in ends {
            let Some(n) = next.remove(&e) else { continue };
            for o in n {
                if let Some(s) = next.get_mut(&o) {
                    s.remove(&e);
                    if s.is_empty() {
                        next.remove(&o);
                    }
                }
            }
        }
    }
}

/// The design with the paths drawn on it as tracks and vias.
pub fn draw(
    d: &Design,
    pads: &[PadOn],
    grid: &Grid,
    nets: &[(usize, Vec<Vec<u32>>)],
    neat: bool,
) -> Design {
    let mut out = d.clone();
    let mut pen = Pen {
        d,
        all: Index::new(d),
    };
    for p in pads {
        pen.all.add(pad_item(d, p));
    }
    edge_items(d).into_iter().for_each(|e| {
        pen.all.add(e);
    });
    let mut old = vec![];
    for i in 0..d.board.tracks.len() {
        old.extend(track_items(d, i));
    }
    old.extend((0..d.board.vias.len()).map(|i| via_item(d, i)));
    old.iter().for_each(|i| {
        pen.all.add(i.clone());
    });
    let mut chains: Vec<Chain> = vec![];
    for (net, paths) in nets.iter().filter(|n| !n.1.is_empty()) {
        let own: Vec<&PadOn> = pads.iter().filter(|p| p.net == Some(*net)).collect();
        let kept: Vec<&Item> = old.iter().filter(|i| i.net == Some(*net)).collect();
        let pad_at = |i: u32| {
            let (at, l) = (grid.at(i), grid.layer(i));
            (own.iter())
                .find(|p| p.layers.0 <= l && l <= p.layers.1 && p.shape.point_gap(at) <= EPS)
        };
        let held = |i: u32| {
            let (at, l) = (grid.at(i), grid.layer(i));
            let on = |k: &&&Item| k.layers.0 <= l && l <= k.layers.1;
            pad_at(i).is_some()
                || grid.in_zone(*net, i)
                || kept.iter().filter(on).any(|k| k.shape.point_gap(at) <= EPS)
        };
        let (next, vias) = prune(grid, paths, held);
        for &v in &vias {
            let via = Via {
                net: d.nets[*net].name.clone(),
                at: grid.at(v),
                drill: grid.drill,
                size: grid.via,
                fixed: false,
            };
            out.board.vias.push(via);
            pen.all.add(via_item(&out, out.board.vias.len() - 1));
        }
        // From each fork, end or via to the next.
        // Each pad holds on to one point of what crosses it, and where two paths
        // met stays too, or straightening would take the join away.
        let mut pins: BTreeSet<u32> = (paths.iter())
            .flat_map(|p| [p[0], p[p.len() - 1]])
            .collect();
        for p in &own {
            let inside: Vec<u32> = (p.layers.0..=p.layers.1)
                .flat_map(|l| grid.under(&p.shape, l))
                .filter(|i| next.contains_key(i))
                .collect();
            if !inside.iter().any(|i| pins.contains(i)) {
                let near = |a: &&u32, b: &&u32| {
                    far(grid.at(**a), p.at).total_cmp(&far(grid.at(**b), p.at))
                };
                pins.extend(inside.iter().min_by(near));
            }
        }
        let knot =
            |i: u32| next[&i].len() != 2 || vias.contains(&grid.flat(i)) || pins.contains(&i);
        let mut done: BTreeSet<(u32, u32)> = BTreeSet::new();
        let knots: Vec<u32> = next.keys().copied().filter(|&i| knot(i)).collect();
        // A ring has no knot, so every point gets its turn after those.
        for s in knots.into_iter().chain(next.keys().copied()) {
            for &t in &next[&s] {
                if done.contains(&(s, t)) {
                    continue;
                }
                let mut line = vec![s, t];
                done.extend([(s, t), (t, s)]);
                while !knot(line[line.len() - 1]) && line[line.len() - 1] != s {
                    let (a, b) = (line[line.len() - 2], line[line.len() - 1]);
                    let Some(&c) = next[&b].iter().find(|&&c| c != a) else {
                        break;
                    };
                    if !done.insert((b, c)) {
                        break;
                    }
                    done.insert((c, b));
                    line.push(c);
                }
                let mut path: Vec<P> = line.iter().map(|&i| grid.at(i)).collect();
                let layer = grid.layer(s);
                for _ in 0..2 {
                    path.reverse();
                    line.reverse();
                    // An end in a pad goes on to its middle, where that fits.
                    let e = line[line.len() - 1];
                    if next[&e].len() == 1
                        && !vias.contains(&grid.flat(e))
                        && let Some(p) = pad_at(e)
                    {
                        let mut to = ways(path[path.len() - 1], p.at);
                        to.retain(|w| pen.fits(*net, layer, w));
                        if let Some(w) = to.first() {
                            path.extend_from_slice(&w[1..]);
                        }
                    }
                }
                clean(&mut path);
                if path.len() < 2 {
                    continue;
                }
                let mut c = Chain {
                    net: *net,
                    layer,
                    path,
                    ids: vec![],
                };
                pen.put(&mut c);
                chains.push(c);
            }
        }
    }
    if neat {
        for _ in 0..4 {
            let mut better = false;
            for c in &mut chains {
                better |= pen.shorten(c);
            }
            if !better {
                break;
            }
        }
    }
    for c in chains {
        out.board.tracks.push(Track {
            net: d.nets[c.net].name.clone(),
            layer: c.layer as u8,
            width: need(d, Some(c.net)).width,
            path: c.path,
            fixed: false,
        });
    }
    out
}
