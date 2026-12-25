//! What to saw: every length with the angles of its ends, and how the pieces
//! come out of the bars they are bought as.
use super::*;
use crate::script::short;
use serde::Serialize;

/// How bars are bought and sawn.
#[derive(Clone, Copy, Debug)]
pub struct Buy {
    pub bar: f64,
    /// The width of the saw cut.
    pub kerf: f64,
    /// Sawn off a new bar before the first piece.
    pub trim: f64,
}
impl Default for Buy {
    fn default() -> Buy {
        Buy {
            bar: 6000.0,
            kerf: 3.0,
            trim: 0.0,
        }
    }
}

/// Pieces that are all alike.
#[derive(Clone, Debug, Serialize)]
pub struct Cut {
    pub profile: String,
    pub count: usize,
    /// From one long point to the other.
    pub length: f64,
    /// How far each end is off a square cut, degrees.
    pub angles: [f64; 2],
    /// How the two slanted ends lie to each other, or which end is shaped.
    pub how: String,
    pub coped: [bool; 2],
    pub kg_each: f64,
    /// Which bars of the frame these are.
    pub members: Vec<usize>,
    /// Longer than the bars it would come from.
    pub too_long: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct Stock {
    pub profile: String,
    /// The lengths in each bar.
    pub bars: Vec<Vec<f64>>,
    pub used_mm: f64,
    pub waste_mm: f64,
    /// Of all that is bought.
    pub waste_pct: f64,
    /// No way of laying them out takes fewer bars.
    pub fewest: bool,
    pub kg: f64,
    pub listed: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct Sheets {
    pub kind: &'static str,
    pub count: usize,
    pub thickness: f64,
    pub size: [f64; 2],
}
#[derive(Clone, Debug, Serialize)]
pub struct CutList {
    pub bar_mm: f64,
    pub kerf_mm: f64,
    pub cuts: Vec<Cut>,
    pub stock: Vec<Stock>,
    pub plates: Vec<Sheets>,
    /// Of the frame itself, plates with it.
    pub kg: f64,
    pub notes: Vec<String>,
}

/// One bar, measured.
struct Piece {
    long: f64,
    /// The way out of each end, in the bar's own directions.
    out: [Vec3; 2],
    coped: [bool; 2],
    volume: f64,
}
const SQUARE: f64 = 0.02;

fn measure(f: &Frame, m: &Made, i: usize) -> Piece {
    let b = &f.members[i];
    let d = b.way();
    let mesh = m.bars[i].get_mesh_gl64(0);
    let n = mesh.num_prop as usize;
    let (lo, hi) = (mesh.vert_properties.chunks_exact(n))
        .map(|v| dot(Vec3::new(v[0], v[1], v[2]), d))
        .fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
    let own = |v: Vec3| Vec3::new(dot(v, b.x), dot(v, b.y), dot(v, d));
    // A bar in a mirrored frame is the same bar seen from its other end.
    let turned = dot(cross(b.x, b.y), d) < 0.0;
    let ends = if turned { [1, 0] } else { [0, 1] };
    let square = [Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 0.0, 1.0)];
    Piece {
        long: hi - lo,
        out: ends.map(|e| match &m.ends[i][e].planes[..] {
            [] => square[e],
            // The one that is there in the end; further ones trim a corner.
            l => own(l[0].1),
        }),
        coped: ends.map(|e| {
            let c = &m.ends[i][e];
            !c.copes.is_empty() || c.planes.len() > 1
        }),
        volume: m.bars[i].volume(),
    }
}

/// The same piece however it is turned or whichever way round it lies: the
/// smallest of all the ways to write it down. Mirrored pieces differ.
fn key(p: &Profile, c: &Piece) -> Vec<i64> {
    let r = |v: f64| (v * 200.0).round() as i64;
    let mut ways: Vec<Vec<i64>> = Vec::new();
    let mut put = |o: [Vec3; 2], k: [bool; 2]| {
        let mut l = vec![r(c.long / 10.0), i64::from(k[0]), i64::from(k[1])];
        l.extend(o.iter().flat_map(|v| [r(v.x), r(v.y), r(v.z.abs())]));
        ways.push(l);
    };
    let swap = |o: [Vec3; 2]| [o[1], o[0]];
    if p.is_round() {
        // Turned so that the first slanted end looks along x.
        for (o, k) in [
            (c.out, c.coped),
            (
                swap(c.out).map(|v| Vec3::new(v.x, -v.y, -v.z)),
                [c.coped[1], c.coped[0]],
            ),
        ] {
            let from = if o[0].x.hypot(o[0].y) > 1e-3 {
                o[0]
            } else {
                o[1]
            };
            let s = from.x.hypot(from.y);
            let (x, y) = if s > 1e-3 {
                (from.x / s, from.y / s)
            } else {
                (1.0, 0.0)
            };
            put(
                o.map(|v| Vec3::new(v.x * x + v.y * y, v.y * x - v.x * y, v.z)),
                k,
            );
        }
    } else {
        for g in p.alike() {
            let [a, b, e, d] = g.map(f64::from);
            let o = c
                .out
                .map(|v| Vec3::new(a * v.x + b * v.y, e * v.x + d * v.y, v.z));
            // A mirrored outline fits only with the bar turned end for end.
            if a * d - b * e < 0.0 {
                put(swap(o), [c.coped[1], c.coped[0]]);
            } else {
                put(o, c.coped);
            }
        }
    }
    let mut l = ways.into_iter().min().unwrap_or_default();
    if c.coped != [false; 2] {
        l.push((c.volume / 10.0).round() as i64);
    }
    l
}

fn angle(v: Vec3) -> f64 {
    let a = v.z.abs().clamp(0.0, 1.0).acos().to_degrees();
    if a < SQUARE {
        0.0
    } else {
        (a * 100.0).round() / 100.0
    }
}
fn lie(c: &Piece) -> String {
    let [a, b] = c.out.map(angle);
    let mut s = String::new();
    if a > 0.0 && b > 0.0 {
        let (p, q) = (c.out[0], c.out[1]);
        let turn = (p.x * q.y - p.y * q.x)
            .atan2(p.x * q.x + p.y * q.y)
            .abs()
            .to_degrees();
        s = match turn {
            t if t < 0.5 => "ends lean to each other".into(),
            t if t > 179.5 => "ends lean the same way".into(),
            t => format!(
                "ends turned {} degrees to each other",
                short((t * 10.0).round() / 10.0)
            ),
        };
    }
    let n = c.coped.iter().filter(|c| **c).count();
    if n > 0 {
        if !s.is_empty() {
            s += ", ";
        }
        s += if n == 1 {
            "one end cut to fit the bar it meets"
        } else {
            "both ends cut to fit the bars they meet"
        };
    }
    s
}

/// Pieces into bars, the longest first, each where it leaves the least.
fn nest(l: &[f64], buy: &Buy) -> Vec<Vec<f64>> {
    let room = buy.bar - buy.trim;
    let mut l = l.to_vec();
    l.sort_by(|a, b| b.total_cmp(a));
    let run = |best: bool| {
        let mut bars: Vec<(f64, Vec<f64>)> = Vec::new();
        for p in &l {
            // The last piece needs no cut after it when the bar just fits.
            let fits = |b: &(f64, Vec<f64>)| b.0 >= p - 1e-6;
            let at = if best {
                (0..bars.len())
                    .filter(|i| fits(&bars[*i]))
                    .min_by(|a, b| bars[*a].0.total_cmp(&bars[*b].0))
            } else {
                bars.iter().position(fits)
            };
            match at {
                Some(i) => {
                    bars[i].0 -= p + buy.kerf;
                    bars[i].1.push(*p);
                }
                None => bars.push((room - p - buy.kerf, vec![*p])),
            }
        }
        bars.into_iter().map(|b| b.1).collect::<Vec<_>>()
    };
    let (a, b) = (run(false), run(true));
    if b.len() < a.len() { b } else { a }
}

impl Frame {
    /// `density` in g/cm3 when the material of the part is known.
    pub fn cut_list(&self, m: &Made, buy: &Buy, density: Option<f64>) -> Result<CutList, String> {
        if !(buy.bar > 0.0 && buy.kerf >= 0.0 && buy.trim >= 0.0 && buy.trim < buy.bar) {
            return Err("a bar is longer than nothing, and a saw cut no less than 0 mm".into());
        }
        let mut out = CutList {
            bar_mm: buy.bar,
            kerf_mm: buy.kerf,
            cuts: Vec::new(),
            stock: Vec::new(),
            plates: Vec::new(),
            kg: 0.0,
            notes: m.notes.clone(),
        };
        let mut keys: Vec<Vec<i64>> = Vec::new();
        let mut names: Vec<Arc<Profile>> = Vec::new();
        for i in 0..self.members.len() {
            let p = &self.members[i].profile;
            if !names.iter().any(|n| n.name == p.name) {
                names.push(p.clone());
            }
            let c = measure(self, m, i);
            let kg_m = density.map_or(p.kg_m, |d| p.outline.area() * d * 1e-3);
            let kg = c.volume / p.outline.area() * kg_m / 1000.0;
            out.kg += kg;
            let k = key(p, &c);
            let same = (0..keys.len()).find(|j| keys[*j] == k && out.cuts[*j].profile == p.name);
            if let Some(j) = same {
                out.cuts[j].count += 1;
                out.cuts[j].members.push(i);
                continue;
            }
            keys.push(k);
            let mut angles = c.out.map(angle);
            let mut coped = c.coped;
            if angles[0] < angles[1] {
                angles.reverse();
                coped.reverse();
            }
            out.cuts.push(Cut {
                profile: p.name.clone(),
                count: 1,
                length: (c.long * 100.0).round() / 100.0,
                angles,
                how: lie(&c),
                coped,
                kg_each: kg,
                members: vec![i],
                too_long: c.long > buy.bar - buy.trim + 1e-6,
            });
        }
        for p in &names {
            let mut l = Vec::new();
            for c in out
                .cuts
                .iter()
                .filter(|c| c.profile == p.name && !c.too_long)
            {
                l.extend(std::iter::repeat_n(c.length, c.count));
            }
            let bars = nest(&l, buy);
            let used: f64 = l.iter().sum();
            let bought = bars.len() as f64 * buy.bar;
            // Every piece but the last of a bar takes a cut with it.
            let least = ((used + l.len() as f64 * buy.kerf) / (buy.bar - buy.trim + buy.kerf)
                - 1e-9)
                .ceil() as usize;
            // Pieces over half a bar can't share one either.
            let big = l
                .iter()
                .filter(|p| **p * 2.0 + buy.kerf > buy.bar - buy.trim + 1e-6);
            let kg_m = density.map_or(p.kg_m, |d| p.outline.area() * d * 1e-3);
            out.stock.push(Stock {
                profile: p.name.clone(),
                fewest: bars.len() <= least.max(big.count()),
                used_mm: used,
                waste_mm: bought - used,
                waste_pct: if bought > 0.0 {
                    100.0 * (bought - used) / bought
                } else {
                    0.0
                },
                kg: bought * kg_m / 1000.0,
                bars,
                listed: p.listed,
            });
            if !p.listed {
                out.notes.push(format!(
                    "{} is not in the size tables here. Its weight is worked out from its outline, and it may not be sold.",
                    p.name
                ));
            }
        }
        out.cuts
            .sort_by(|a, b| (a.profile.cmp(&b.profile)).then(b.length.total_cmp(&a.length)));
        for c in out.cuts.iter().filter(|c| c.too_long) {
            out.notes.push(format!(
                "{} x {} of {} mm is longer than a bar, so it is not in the bars below. Join it from two or buy longer bars.",
                c.count,
                c.profile,
                short((c.length * 10.0).round() / 10.0)
            ));
        }
        for (p, s) in &m.plates {
            let b = p.outline.bounds();
            let size = [b.max.x - b.min.x, b.max.y - b.min.y].map(|v| (v * 100.0).round() / 100.0);
            let d = density.unwrap_or(7.85);
            out.kg += s.volume() * d * 1e-6;
            match (out.plates.iter_mut())
                .find(|x| x.kind == p.kind && x.thickness == p.t && x.size == size)
            {
                Some(x) => x.count += 1,
                None => out.plates.push(Sheets {
                    kind: p.kind,
                    count: 1,
                    thickness: p.t,
                    size,
                }),
            }
        }
        if self.drilled {
            out.notes.push(
                "Holes and other cuts made in the frame afterwards are not in this list.".into(),
            );
        }
        Ok(out)
    }
}

/// The list as a table that opens in a spreadsheet.
pub fn csv(l: &CutList) -> String {
    let mut s = String::from("Profile,Count,Length mm,End 1 degrees,End 2 degrees,Ends,kg each\n");
    for c in &l.cuts {
        s += &format!(
            "{},{},{},{},{},\"{}\",{:.2}\n",
            c.profile, c.count, c.length, c.angles[0], c.angles[1], c.how, c.kg_each
        );
    }
    for p in &l.plates {
        s += &format!(
            "{} {} mm,{},{},,,\"plate {} x {} mm\",\n",
            p.kind, p.thickness, p.count, p.size[0], p.size[0], p.size[1]
        );
    }
    s += &format!("\nBars of {} mm,Bars,Waste mm,Waste %,Pieces\n", l.bar_mm);
    for b in &l.stock {
        s += &format!(
            "{},{},{:.0},{:.0},\n",
            b.profile,
            b.bars.len(),
            b.waste_mm,
            b.waste_pct
        );
        for (i, bar) in b.bars.iter().enumerate() {
            let p: Vec<String> = bar.iter().map(|v| short(*v)).collect();
            s += &format!(",bar {},,,\"{}\"\n", i + 1, p.join(" + "));
        }
    }
    s
}

/// The list in words, for an agent.
pub fn told(l: &CutList) -> String {
    let r = |v: f64| short((v * 10.0).round() / 10.0);
    let mut s = format!(
        "Cut list, {} kg. Lengths from long point to long point, angles off a square cut.\n",
        r(l.kg)
    );
    for c in &l.cuts {
        s += &format!(
            "  {} x {}: {} mm, ends {} and {} degrees{}{}\n",
            c.count,
            c.profile,
            short(c.length),
            short(c.angles[0]),
            short(c.angles[1]),
            if c.how.is_empty() { "" } else { ", " },
            c.how
        );
    }
    for p in &l.plates {
        s += &format!(
            "  {} x {}, {} mm plate {} x {} mm\n",
            p.count,
            p.kind,
            short(p.thickness),
            r(p.size[0]),
            r(p.size[1])
        );
    }
    for b in &l.stock {
        s += &format!(
            "  buy {} bars of {} mm {}, {} % left over{}\n",
            b.bars.len(),
            short(l.bar_mm),
            b.profile,
            r(b.waste_pct),
            if b.fewest {
                ", the fewest that will do"
            } else {
                ""
            }
        );
    }
    for n in &l.notes {
        s += &format!("  {n}\n");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_are_shared_out_without_going_over() {
        let buy = Buy {
            bar: 1000.0,
            kerf: 5.0,
            trim: 0.0,
        };
        // Two halves less half a cut just fit.
        let b = nest(&[497.5, 497.5], &buy);
        assert_eq!(b.len(), 1);
        assert_eq!(nest(&[498.0, 498.0], &buy).len(), 2);
        assert_eq!(nest(&[1000.0], &buy).len(), 1);
        let l: Vec<f64> = (0..60)
            .map(|i| 90.0 + f64::from(i * 37 % 53) * 9.0)
            .collect();
        let b = nest(&l, &buy);
        assert_eq!(b.iter().flatten().count(), 60);
        for x in &b {
            let long = x.iter().sum::<f64>() + 5.0 * (x.len() - 1) as f64;
            assert!(long <= 1000.0 + 1e-6);
        }
    }
}
