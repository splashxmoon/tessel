//! Which copper is joined, and what is still missing.
use super::pour::{Poured, pour_with};
use super::shapes::*;
use crate::board::{Design, P};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

/// A connection the circuit asks for that no copper makes yet: from one pad,
/// via or track end to the nearest one it should reach.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Unjoined {
    pub net: String,
    pub from: P,
    pub to: P,
}

/// For every piece of copper, the number of the group it is in. Pieces in the
/// same group are joined by copper of their own net, zones included; copper
/// that touches another net's joins nothing here and is a fault of its own.
pub fn joined(d: &Design, pads: &[PadOnBoard], copper: &[Copper]) -> Vec<usize> {
    let poured = pour_with(d, pads, copper, &AtomicBool::new(false));
    let boxes: Vec<_> = copper.iter().map(|c| c.shape.bounds()).collect();
    let mut links = near(&boxes, HAIR);
    links.retain(|(a, b)| {
        same_net(&copper[*a], &copper[*b])
            && copper[*a].gap(&copper[*b]).is_some_and(|g| g.0 <= HAIR)
    });
    groups(copper.len(), &links, &poured)
}

/// The connections still to be made, each net joined up by its shortest ways.
pub fn unjoined(d: &Design) -> Vec<Unjoined> {
    let pads = pads_on_board(d);
    let copper = copper(d, &pads);
    let group = joined(d, &pads, &copper);
    missing(&pads, &copper, &group)
}

pub(super) fn same_net(a: &Copper, b: &Copper) -> bool {
    a.net == b.net && !a.net.is_empty()
}

pub(super) fn groups(count: usize, links: &[(usize, usize)], poured: &Poured) -> Vec<usize> {
    let mut up: Vec<usize> = (0..count).collect();
    let mut shape = BTreeMap::new();
    for f in &poured.fills {
        for i in 0..f.shapes.len() {
            shape.insert((f.zone, i), up.len());
            up.push(up.len());
        }
    }
    fn top(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut join = |a: usize, b: usize| {
        let (a, b) = (top(&mut up, a), top(&mut up, b));
        up[a.max(b)] = a.min(b);
    };
    for (a, b) in links {
        join(*a, *b);
    }
    for f in &poured.fills {
        for (i, t) in f.touches.iter().enumerate() {
            for c in t {
                join(*c, shape[&(f.zone, i)]);
            }
        }
    }
    for [a, b] in &poured.meets {
        join(shape[a], shape[b]);
    }
    (0..count).map(|i| top(&mut up, i)).collect()
}

pub(super) fn missing(pads: &[PadOnBoard], copper: &[Copper], group: &[usize]) -> Vec<Unjoined> {
    let mut nets: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, c) in copper.iter().enumerate().filter(|(_, c)| !c.net.is_empty()) {
        nets.entry(&c.net).or_default().push(i);
    }
    let mut out = Vec::new();
    for (net, items) in nets {
        // Copper with no pad on it needs no joining.
        let mut with_pad: Vec<usize> = items
            .iter()
            .filter(|i| matches!(copper[**i].owner, Owner::Pad(_)))
            .map(|i| group[*i])
            .collect();
        with_pad.sort();
        with_pad.dedup();
        if with_pad.len() < 2 {
            continue;
        }
        let mut ends: Vec<(P, usize)> = Vec::new();
        for i in items {
            if with_pad.binary_search(&group[i]).is_err() {
                continue;
            }
            match copper[i].owner {
                Owner::Pad(p) => ends.push((pads[p].at, group[i])),
                _ => ends.extend(copper[i].shape.core.iter().map(|p| (*p, group[i]))),
            }
        }
        // The nearest end not yet reached, over and over.
        let mut best = vec![(f64::MAX, [0.0; 2]); ends.len()];
        let mut left: Vec<usize> = (0..ends.len()).collect();
        let mut at = ends[0].1;
        loop {
            let (new, rest): (Vec<usize>, Vec<usize>) =
                left.into_iter().partition(|i| ends[*i].1 == at);
            left = rest;
            let mut next: Option<usize> = None;
            for &i in &left {
                for &j in &new {
                    let l = dist(ends[i].0, ends[j].0);
                    if l < best[i].0 {
                        best[i] = (l, ends[j].0);
                    }
                }
                if next.is_none_or(|n| best[i].0 < best[n].0) {
                    next = Some(i);
                }
            }
            let Some(n) = next else { break };
            out.push(Unjoined {
                net: net.to_string(),
                from: best[n].1,
                to: ends[n].0,
            });
            at = ends[n].1;
        }
    }
    out
}
