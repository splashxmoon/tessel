//! What the copper on a board really does: which pads it joins and where it
//! comes too close. It reads the finished design, not what the router meant.
use super::geo::*;
use super::grid::Grid;
use crate::board::{Design, P, check};

/// A piece of copper, or something copper must keep away from.
#[derive(Clone, Debug)]
pub struct Item {
    pub shape: Shape,
    pub net: Option<usize>,
    pub layers: (usize, usize),
    /// The room it asks for itself.
    pub clear: f64,
    /// The board's edge or a bare hole: no copper of its own.
    pub gap: bool,
}

impl Item {
    /// The room these two must have between them; none if they may touch.
    pub fn room(&self, o: &Item) -> Option<f64> {
        if (self.gap && o.gap)
            || (self.net.is_some() && self.net == o.net)
            || self.layers.0 > o.layers.1
            || o.layers.0 > self.layers.1
        {
            return None;
        }
        Some(if self.gap {
            self.clear
        } else if o.gap {
            o.clear
        } else {
            self.clear.max(o.clear)
        })
    }

    pub fn clash(&self, o: &Item) -> bool {
        self.room(o)
            .is_some_and(|r| self.shape.to(&o.shape) < r - EPS)
    }
}

pub fn net_of(d: &Design, name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    d.nets.iter().position(|n| n.name == name)
}

pub fn pad_item(d: &Design, p: &PadOn) -> Item {
    Item {
        shape: p.shape,
        net: p.net,
        layers: p.layers,
        clear: if p.bare {
            d.rules.edge.max(d.rules.clearance)
        } else {
            need(d, p.net).clear
        },
        gap: p.bare,
    }
}

pub fn edge_items(d: &Design) -> Vec<Item> {
    outline_lines(&d.board.outline)
        .into_iter()
        .map(|(a, b)| Item {
            shape: Shape::line(a, b, 0.0),
            net: None,
            layers: (0, 7),
            clear: d.rules.edge,
            gap: true,
        })
        .collect()
}

pub fn track_items(d: &Design, i: usize) -> Vec<Item> {
    let t = &d.board.tracks[i];
    let net = net_of(d, &t.net);
    let l = t.layer as usize;
    let item = |a: P, b: P| Item {
        shape: Shape::line(a, b, t.width / 2.0),
        net,
        layers: (l, l),
        clear: need(d, net).clear,
        gap: false,
    };
    t.path.windows(2).map(|w| item(w[0], w[1])).collect()
}

pub fn via_item(d: &Design, i: usize) -> Item {
    let v = &d.board.vias[i];
    let net = net_of(d, &v.net);
    Item {
        shape: Shape::dot(v.at, v.size / 2.0),
        net,
        layers: (0, layers(d) - 1),
        clear: need(d, net).clear,
        gap: false,
    }
}

/// Items by the square they are in, so near ones are found at once.
pub struct Index {
    items: Vec<Option<Item>>,
    cells: std::collections::HashMap<(i32, i32), Vec<u32>>,
    reach: f64,
}

const CELL: f64 = 2.0;

impl Index {
    pub fn new(d: &Design) -> Index {
        let c = (d.rules.classes.values())
            .filter_map(|c| c.clearance)
            .fold(d.rules.clearance.max(d.rules.edge), f64::max);
        Index {
            items: vec![],
            cells: Default::default(),
            reach: c,
        }
    }

    fn squares(s: &Shape, grow: f64) -> impl Iterator<Item = (i32, i32)> + use<> {
        let (lo, hi) = s.bounds();
        let c = |v: f64| (v / CELL).floor() as i32;
        let (x0, x1) = (c(lo[0] - grow), c(hi[0] + grow));
        let (y0, y1) = (c(lo[1] - grow), c(hi[1] + grow));
        (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (x, y)))
    }

    pub fn add(&mut self, i: Item) -> u32 {
        let id = self.items.len() as u32;
        for c in Self::squares(&i.shape, 0.0) {
            self.cells.entry(c).or_default().push(id);
        }
        self.items.push(Some(i));
        id
    }

    pub fn take(&mut self, id: u32) {
        self.items[id as usize] = None;
    }

    pub fn clash(&self, i: &Item) -> bool {
        Self::squares(&i.shape, self.reach).any(|c| {
            (self.cells.get(&c).into_iter().flatten())
                .any(|&o| self.items[o as usize].as_ref().is_some_and(|o| i.clash(o)))
        })
    }
}

/// Whether each track and each via keeps its distance from everything.
pub struct Kept {
    pub tracks: Vec<bool>,
    pub vias: Vec<bool>,
}

pub fn kept(d: &Design, pads: &[PadOn]) -> Kept {
    let mut all = Index::new(d);
    for p in pads {
        all.add(pad_item(d, p));
    }
    for e in edge_items(d) {
        all.add(e);
    }
    let n = layers(d);
    let tracks: Vec<_> = (0..d.board.tracks.len())
        .map(|i| track_items(d, i))
        .collect();
    let vias: Vec<_> = (0..d.board.vias.len()).map(|i| via_item(d, i)).collect();
    // Copper with no net would find itself, so it is looked at without itself in.
    let mut ids = vec![];
    for t in &tracks {
        ids.push(t.iter().map(|i| all.add(i.clone())).collect::<Vec<_>>());
    }
    let vids: Vec<_> = vias.iter().map(|v| all.add(v.clone())).collect();
    let mut good = |items: &[Item], ids: &[u32]| {
        if items.iter().any(|i| i.net.is_none()) {
            ids.iter().for_each(|&i| all.take(i));
            let ok = !items.iter().any(|i| all.clash(i));
            for (i, &id) in items.iter().zip(ids) {
                all.items[id as usize] = Some(i.clone());
            }
            return ok;
        }
        !items.iter().any(|i| all.clash(i))
    };
    let on = |p: P| on_board(&d.board.outline, p);
    Kept {
        tracks: (0..tracks.len())
            .map(|i| {
                let t = &d.board.tracks[i];
                (t.layer as usize) < n && t.path.iter().all(|&p| on(p)) && good(&tracks[i], &ids[i])
            })
            .collect(),
        vias: (0..vias.len())
            .map(|i| on(d.board.vias[i].at) && good(&vias[i..=i], &vids[i..=i]))
            .collect(),
    }
}

/// Groups that grow together.
pub struct Groups(Vec<usize>);

impl Groups {
    pub fn new(n: usize) -> Groups {
        Groups((0..n).collect())
    }
    pub fn of(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// A join that is not there, between the two nearest pads of two groups.
pub struct Gap {
    pub net: usize,
    /// Places in the list of pads.
    pub a: usize,
    pub b: usize,
}

/// Joins the nets need between these pads, and those that are missing.
pub fn gaps(d: &Design, pads: &[PadOn]) -> (usize, Vec<Gap>) {
    let mut wanted = 0;
    let mut out = vec![];
    let mut poured = Poured::new(d, pads);
    for net in 0..d.nets.len() {
        let own: Vec<usize> = (0..pads.len())
            .filter(|&i| pads[i].net == Some(net))
            .collect();
        if own.len() < 2 {
            continue;
        }
        wanted += own.len() - 1;
        let mut items: Vec<(Shape, (usize, usize))> = own
            .iter()
            .map(|&i| (pads[i].shape, pads[i].layers))
            .collect();
        let name = &d.nets[net].name;
        for (i, _) in (d.board.tracks.iter().enumerate()).filter(|(_, t)| &t.net == name) {
            items.extend(track_items(d, i).into_iter().map(|i| (i.shape, i.layers)));
        }
        for (i, _) in (d.board.vias.iter().enumerate()).filter(|(_, v)| &v.net == name) {
            let v = via_item(d, i);
            items.push((v.shape, v.layers));
        }
        let mut g = Groups::new(items.len());
        for i in 0..items.len() {
            for j in 0..i {
                let ((a, la), (b, lb)) = (&items[i], &items[j]);
                if la.0 <= lb.1 && lb.0 <= la.1 && g.of(i) != g.of(j) && a.to(b) <= EPS {
                    g.join(i, j);
                }
            }
        }
        poured.join(net, &items, &mut g);
        spans(net, pads, &own, |i| g.of(i), &mut out);
    }
    (wanted, out)
}

/// The nearest pads of what is left apart in a net, one join at a time.
/// `group` tells what the pad at a place in `own` hangs together with.
fn spans(
    net: usize,
    pads: &[PadOn],
    own: &[usize],
    mut group: impl FnMut(usize) -> usize,
    out: &mut Vec<Gap>,
) {
    let mut of: Vec<usize> = (0..own.len()).map(&mut group).collect();
    loop {
        let mut best: Option<(f64, usize, usize)> = None;
        for i in 0..own.len() {
            for j in (0..i).filter(|&j| of[i] != of[j]) {
                let l = far(pads[own[i]].at, pads[own[j]].at);
                if best.is_none_or(|b| l < b.0) {
                    best = Some((l, j, i));
                }
            }
        }
        let Some((_, a, b)) = best else { return };
        let (to, from) = (of[a], of[b]);
        of.iter_mut().filter(|g| **g == from).for_each(|g| *g = to);
        out.push(Gap {
            net,
            a: own[a],
            b: own[b],
        });
    }
}

/// The same, as the board check sees it: with the copper areas really poured.
/// It takes longer, so it has the last word but is not asked on the way.
pub fn gaps_for_certain(d: &Design, pads: &[PadOn]) -> (usize, Vec<Gap>) {
    let all = check::pads_on_board(d);
    let copper = check::copper(d, &all);
    let group = check::joined(d, &all, &copper);
    let mut of = vec![usize::MAX; pads.len()];
    for (c, g) in copper.iter().zip(&group) {
        if let check::Owner::Pad(i) = c.owner {
            of[i] = *g;
        }
    }
    let (mut wanted, mut out) = (0, vec![]);
    for net in 0..d.nets.len() {
        let own: Vec<usize> = (0..pads.len())
            .filter(|&i| pads[i].net == Some(net))
            .collect();
        wanted += own.len().saturating_sub(1);
        spans(net, pads, &own, |i| of[own[i]], &mut out);
    }
    (wanted, out)
}

/// Copper areas, as far as a track of their net could run in them.
struct Poured<'a> {
    d: &'a Design,
    grid: Option<Grid>,
}

impl Poured<'_> {
    fn new<'a>(d: &'a Design, pads: &'a [PadOn]) -> Poured<'a> {
        let some = d.board.zones.iter().any(|z| net_of(d, &z.net).is_some());
        Poured {
            d,
            grid: (some && !d.board.outline.is_empty()).then(|| {
                let mut g = Grid::new(d, pads, 1.0);
                for i in 0..d.board.tracks.len() {
                    track_items(d, i).iter().for_each(|t| g.wall(t));
                }
                for i in 0..d.board.vias.len() {
                    g.wall(&via_item(d, i));
                }
                g
            }),
        }
    }

    fn join(&mut self, net: usize, items: &[(Shape, (usize, usize))], g: &mut Groups) {
        let Some(grid) = &self.grid else { return };
        if !self
            .d
            .board
            .zones
            .iter()
            .any(|z| net_of(self.d, &z.net) == Some(net))
        {
            return;
        }
        let pieces = grid.pour(net);
        let mut first = std::collections::HashMap::new();
        for (i, (s, l)) in items.iter().enumerate() {
            for layer in l.0..=l.1 {
                for n in grid.under(s, layer) {
                    let piece = pieces[n as usize];
                    if piece > 0 {
                        let j = *first.entry(piece).or_insert(i);
                        g.join(i, j);
                    }
                }
            }
        }
    }
}
