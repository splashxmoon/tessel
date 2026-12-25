//! A frame of bars: can it be sawn and put together as it is drawn?
use super::cost::Basis;
use super::*;
use crate::faces::{dot, size};
use crate::frame::{Family, Frame, Made, list};
use crate::sheet::v3;

/// Mitre saws usually swing this far. Our own reading of common saws.
const SAW: f64 = 60.0;

fn lit(m: &Made, l: &[usize]) -> Vec<f32> {
    let mut out = Vec::new();
    for i in l {
        let g = m.bars[*i].get_mesh_gl64(-1);
        let n = g.num_prop as usize;
        for v in &g.tri_verts {
            let p = &g.vert_properties[*v as usize * n..][..3];
            out.extend(p.iter().map(|x| (x * 1e3).round() as f32 / 1e3));
        }
    }
    out.truncate(LIT * 9);
    out
}

pub fn check(f: &Frame, density: Option<f64>, material: &str) -> Way {
    let mut w = Way::new("frame");
    let (m, l) = match f.made().and_then(|m| {
        let l = f.cut_list(&m, &list::Buy::default(), density)?;
        Ok((m, l))
    }) {
        Ok(x) => x,
        Err(e) => {
            w.verdict = "unknown";
            w.why = e;
            w.unknown.push("Nothing else was checked.".into());
            return w;
        }
    };
    let mid = |i: usize| arr((v3(f.members[i].a) + v3(f.members[i].b)) * 0.5).map(tidy);
    let mut add = |level,
                   kind,
                   title: &str,
                   detail: String,
                   fix: &str,
                   figures: Option<(f64, f64, &'static str)>,
                   at: Vec<[f64; 3]>,
                   bars: &[usize]| {
        w.findings.push(Finding {
            level,
            kind,
            title: title.into(),
            detail,
            fix: fix.into(),
            measured: figures.map(|f| tidy(f.0)),
            limit: figures.map(|f| tidy(f.1)),
            unit: figures.map_or("", |f| f.2),
            source: "",
            count: at.len(),
            at: at[0],
            tris: lit(&m, bars),
        });
    };

    let c = f.clashes(&m);
    if let Some(worst) = c.iter().max_by(|a, b| a.2.total_cmp(&b.2)) {
        let bars: Vec<usize> = c.iter().flat_map(|c| [c.0, c.1]).collect();
        add(
            "stop",
            "bars clash",
            "Bars that run through each other",
            format!(
                "Two bars are in the same place, over {} mm³ at the worst.",
                mm(worst.2)
            ),
            "End one bar on the line of the other so that they are joined, or move one aside by the width of a bar.",
            None,
            c.iter().map(|c| mid(c.0)).collect(),
            &bars,
        );
    }
    // Ends that stop just short of another bar, most likely by mistake.
    let mut near: Vec<(f64, [f64; 3], usize)> = Vec::new();
    for n in m
        .nodes
        .iter()
        .filter(|n| n.ends.len() == 1 && n.past.is_empty())
    {
        let i = n.ends[0].0;
        for (j, o) in f.members.iter().enumerate().filter(|(j, _)| *j != i) {
            let d = v3(o.b) - v3(o.a);
            let s = (dot(v3(n.at) - v3(o.a), d) / dot(d, d)).clamp(0.0, 1.0);
            let off = size(v3(n.at) - v3(o.a) - d * s);
            let wide = |k: usize| f.members[k].profile.w.max(f.members[k].profile.h);
            if off < (wide(i) + wide(j)) * 0.75 {
                near.push((off, n.at.map(tidy), i));
                break;
            }
        }
    }
    if let Some(worst) = near.iter().max_by(|a, b| a.0.total_cmp(&b.0)) {
        add(
            "look",
            "bar misses",
            "Bar that ends beside another without meeting it",
            format!(
                "Its line stops {} mm from the line of the next bar, so no joint was made there.",
                mm(worst.0)
            ),
            "Bring its end onto the line that runs through the middle of the other bar.",
            None,
            near.iter().map(|n| n.1).collect(),
            &near.iter().map(|n| n.2).collect::<Vec<_>>(),
        );
    }
    let long: Vec<usize> = (l.cuts.iter().filter(|c| c.too_long))
        .flat_map(|c| c.members.iter().copied())
        .collect();
    if !long.is_empty() {
        let most = l.cuts.iter().map(|c| c.length).fold(0.0, f64::max);
        add(
            "cost",
            "bar long",
            "Longer than a bar comes",
            format!(
                "It is {} mm long, and bars are reckoned at {} mm.",
                mm(most),
                mm(l.bar_mm)
            ),
            "Join it from two, where it carries the least, or order longer bars.",
            Some((most, l.bar_mm, "mm")),
            long.iter().map(|i| mid(*i)).collect(),
            &long,
        );
    }
    let steep: Vec<usize> = (l.cuts.iter().filter(|c| c.angles[0] > SAW + 0.05))
        .flat_map(|c| c.members.iter().copied())
        .collect();
    if !steep.is_empty() {
        let most = l.cuts.iter().map(|c| c.angles[0]).fold(0.0, f64::max);
        add(
            "cost",
            "saw angle",
            "Sawn very slanted",
            format!(
                "One end is cut {} degrees off square. Many saws swing no further than {SAW} degrees.",
                mm(most)
            ),
            "Let the bars meet less sharply, or butt this one and close the end with a plate.",
            Some((most, SAW, "degrees")),
            steep.iter().map(|i| mid(*i)).collect(),
            &steep,
        );
    }
    // Bars that hang together by way of the places where they meet.
    let mut of: Vec<usize> = (0..f.members.len()).collect();
    for n in &m.nodes {
        let l: Vec<usize> = (n.ends.iter().map(|e| of[e.0]))
            .chain(n.past.iter().map(|i| of[*i]))
            .collect();
        for x in &mut of {
            if l.contains(x) {
                *x = l[0];
            }
        }
    }
    let first = of[0];
    if let Some(i) = of.iter().position(|x| *x != first) {
        let apart: Vec<usize> = (0..of.len()).filter(|i| of[*i] != first).collect();
        add(
            "look",
            "frame loose",
            "Not all bars are joined",
            "Some bars do not hang together with the rest.".into(),
            "Add a bar between them, or give each frame a part() of its own.",
            None,
            vec![mid(i)],
            &apart,
        );
    }
    let rank = |f: &Finding| ["stop", "cost", "look"].iter().position(|l| *l == f.level);
    w.findings.sort_by_key(rank);

    let copes: usize = l
        .cuts
        .iter()
        .map(|c| c.count * c.coped.iter().filter(|c| **c).count())
        .sum();
    let bars: usize = l.stock.iter().map(|s| s.bars.len()).sum();
    w.fact(
        "Bars",
        format!("{} pieces, {} different", f.members.len(), l.cuts.len()),
    );
    w.fact("To buy", format!("{bars} of {} mm", mm(l.bar_mm)));
    w.fact("Weight", format!("{} kg", mm(l.kg)));
    let profiles: Vec<&str> = l.stock.iter().map(|s| s.profile.as_str()).collect();
    w.fact("Profiles", profiles.join(", "));
    let slots = f.members.iter().all(|m| m.profile.family == Family::Slot);
    w.basis = Some(Basis {
        process: "frame".into(),
        material: if material.is_empty() {
            f.members[0].profile.stuff().into()
        } else {
            material.into()
        },
        bolted: slots,
        kg: l.stock.iter().map(|s| s.kg).sum(),
        saws: f.members.len(),
        copes,
        joints: (m.nodes.iter())
            .map(|n| (n.ends.len() + n.past.len()).saturating_sub(1))
            .sum(),
        plates: m.plates.len(),
        ..Basis::default()
    });
    w.judge("It is made of standard bars, sawn and joined.");
    if material.is_empty() {
        w.unknown.push(format!(
            "The model does not say what it is made of, so {} was taken. Name it with made_of().",
            f.members[0].profile.stuff()
        ));
    }
    w.unknown.push(
        "Whether the joints and the bars are strong enough is not judged here. Run a stress check."
            .into(),
    );
    w.unknown.push("The size and place of the welds or brackets, and how far heat pulls the frame, are not in the shape.".into());
    w.unknown.extend(l.notes);
    w
}
