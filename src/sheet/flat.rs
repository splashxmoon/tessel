//! The flat pattern: the outline to cut, the lines to bend along, and a table
//! of the bends, as a DXF file and as figures for the window.
use super::*;
use crate::drawing::fit::{Kind, segment_loop};
use crate::script::short;
use serde::Serialize;

/// One bend as the person at the press reads it.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    /// Its number on the pattern, from 1.
    pub n: usize,
    /// Where it runs, broken where a hole takes the metal away.
    pub at: Vec<[P2; 2]>,
    /// Degrees, always above zero.
    pub angle: f64,
    /// Towards the side the pattern is seen from.
    pub up: bool,
    pub radius: f64,
    pub allowance: f64,
    pub deduction: f64,
    pub k: f64,
    pub kind: &'static str,
}

#[derive(Clone, Serialize)]
pub struct Flat {
    #[serde(skip)]
    pub shape: CrossSection,
    /// The outline and its holes, for drawing.
    pub rings: Vec<Vec<P2>>,
    pub lines: Vec<Line>,
    pub lo: P2,
    pub hi: P2,
    pub thickness: f64,
    pub area_mm2: f64,
    /// All that has to be cut, and in how many separate cuts.
    pub cut_mm: f64,
    pub starts: usize,
    /// Metal that would have to be in two places at once, mm2.
    pub overlap_mm2: f64,
    /// How the bends were worked out.
    pub rule: String,
    pub notes: Vec<String>,
}

impl std::fmt::Debug for Flat {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&told(self))
    }
}

impl Sheet {
    pub fn flat(&self) -> Flat {
        let t = self.t;
        let mut sum = 0.0;
        let mut all: Vec<CrossSection> = Vec::new();
        for c in (self.panels.iter().map(|p| &p.region)).chain(self.bends.iter().map(|b| &b.region))
        {
            if !c.is_empty() {
                sum += c.area();
                // A hair over the seams, so that neighbours become one.
                all.push(c.offset_with_params(0.002, 2, 2.0, 24));
            }
        }
        let shape = CrossSection::batch_boolean(&all, OpType::Add)
            .offset_with_params(-0.002, 2, 2.0, 24)
            .simplify(1e-4);
        let overlap = sum - shape.area();
        // A mirrored part is cut from a mirrored pattern.
        let flip = self.mirrored();
        let put = |p: P2| if flip { [-p[0], p[1]] } else { p };
        let shape = if flip {
            shape.mirror(Vec2::new(1.0, 0.0))
        } else {
            shape
        };
        let lines = (self.bends.iter().enumerate())
            .map(|(i, b)| {
                let mid = b.spot(0.0, b.ba / 2.0);
                Line {
                    n: i + 1,
                    at: (crossings(&b.region, mid, b.u).iter())
                        .map(|(x, y)| [put(add(mid, b.u, *x)), put(add(mid, b.u, *y))])
                        .collect(),
                    angle: b.angle.abs().to_degrees(),
                    up: b.angle > 0.0,
                    radius: b.r,
                    allowance: b.ba,
                    deduction: bend::deduction(b.angle, b.r, t, b.ba),
                    k: b.k(t),
                    kind: b.kind,
                }
            })
            .collect();
        let b = shape.bounds();
        let rings: Vec<Vec<P2>> = (shape.to_polygons().iter())
            .map(|r| r.iter().map(|p| [p.x, p.y]).collect())
            .collect();
        Flat {
            lines,
            lo: [b.min.x, b.min.y],
            hi: [b.max.x, b.max.y],
            thickness: t,
            area_mm2: shape.area(),
            cut_mm: (rings.iter().flat_map(|r| {
                (0..r.len()).map(|i| {
                    let d = from(r[(i + 1) % r.len()], r[i]);
                    d[0].hypot(d[1])
                })
            }))
            .sum(),
            starts: rings.len(),
            overlap_mm2: if overlap > 0.05 + 1e-5 * sum {
                overlap
            } else {
                0.0
            },
            rule: self.rule.told(),
            notes: self.notes.clone(),
            rings,
            shape,
        }
    }
}

/// A closed run of corners with how much each stretch bulges: 0 is straight,
/// else the tangent of a quarter of the angle it goes round.
enum Loop {
    Circle(P2, f64),
    Poly(Vec<(P2, f64)>),
}
fn curves(ring: &[P2]) -> Loop {
    let mut p: Vec<[f64; 3]> = ring.iter().map(|p| [p[0], p[1], 0.0]).collect();
    p.push(p[0]);
    let (l, _) = segment_loop(&mut p, 2e-3, 0.03);
    if let [one] = &l[..]
        && let Kind::Arc(c) = &one.kind
    {
        return Loop::Circle([c.c[0], c.c[1]], c.r);
    }
    let mut out = Vec::new();
    for s in &l {
        match &s.kind {
            Kind::Arc(c) => {
                // In halves, so that none goes further than half way round.
                let m = (s.from + s.to) / 2;
                for (a, b) in [(s.from, m), (m, s.to)] {
                    if a == b {
                        continue;
                    }
                    let mut w = c.angle(p[b]) - c.angle(p[a]);
                    if w < 0.0 {
                        w += TAU;
                    }
                    // Seen from below the circle runs the other way.
                    let bulge = (w / 4.0).tan() * c.n[2].signum();
                    out.push(([p[a][0], p[a][1]], bulge));
                }
            }
            Kind::Line => out.push(([p[s.from][0], p[s.from][1]], 0.0)),
            Kind::Free => {
                out.extend((s.from..s.to).map(|i| ([p[i][0], p[i][1]], 0.0)));
            }
        }
    }
    Loop::Poly(out)
}

/// The pattern as a DXF file in millimetres: outlines on the layer CUT with
/// true arcs and circles, bend lines on BEND_UP and BEND_DOWN.
pub fn dxf(f: &Flat) -> String {
    let mut s = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLTYPE\n70\n2\n0\nLTYPE\n2\nCONTINUOUS\n70\n0\n3\nSolid\n72\n65\n73\n0\n40\n0\n0\nLTYPE\n2\nDASHED\n70\n0\n3\n__ __ __\n72\n65\n73\n2\n40\n6\n49\n4\n49\n-2\n0\nENDTAB\n0\nTABLE\n2\nLAYER\n70\n4\n",
    );
    for (name, colour, line) in [
        ("CUT", 7, "CONTINUOUS"),
        ("BEND_UP", 5, "DASHED"),
        ("BEND_DOWN", 1, "DASHED"),
        ("BEND_TEXT", 3, "CONTINUOUS"),
    ] {
        s += &format!("0\nLAYER\n2\n{name}\n70\n0\n62\n{colour}\n6\n{line}\n");
    }
    s += "0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n";
    for r in &f.rings {
        match curves(r) {
            Loop::Circle(c, r) => {
                s += &format!(
                    "0\nCIRCLE\n8\nCUT\n10\n{:.4}\n20\n{:.4}\n30\n0\n40\n{r:.4}\n",
                    c[0], c[1]
                );
            }
            Loop::Poly(l) => {
                s += "0\nPOLYLINE\n8\nCUT\n66\n1\n70\n1\n10\n0\n20\n0\n30\n0\n";
                for (p, bulge) in l {
                    s += &format!(
                        "0\nVERTEX\n8\nCUT\n10\n{:.4}\n20\n{:.4}\n30\n0\n",
                        p[0], p[1]
                    );
                    if bulge != 0.0 {
                        s += &format!("42\n{bulge:.6}\n");
                    }
                }
                s += "0\nSEQEND\n8\nCUT\n";
            }
        }
    }
    for l in &f.lines {
        for [a, b] in &l.at {
            s += &format!(
                "0\nLINE\n8\nBEND_{}\n10\n{:.4}\n20\n{:.4}\n30\n0\n11\n{:.4}\n21\n{:.4}\n31\n0\n",
                if l.up { "UP" } else { "DOWN" },
                a[0],
                a[1],
                b[0],
                b[1]
            );
        }
        // Along its longest stretch, on a layer of its own that a shop turns off.
        let long = |p: &&[P2; 2]| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]);
        if let Some(at @ [a, b]) = l.at.iter().max_by(|a, b| long(a).total_cmp(&long(b))) {
            let turn = (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees();
            // Never upside down.
            let turn = if turn > 90.0 {
                turn - 180.0
            } else if turn <= -90.0 {
                turn + 180.0
            } else {
                turn
            };
            let r = |v: f64| short((v * 100.0).round() / 100.0);
            let high = (long(&at) / 14.0).clamp(1.0, 5.0);
            let off = [
                -turn.to_radians().sin() * high / 2.0,
                turn.to_radians().cos() * high / 2.0,
            ];
            let [x, y] = [0, 1].map(|k| (a[k] + b[k]) / 2.0 + off[k]);
            s += &format!(
                "0\nTEXT\n8\nBEND_TEXT\n10\n{x:.4}\n20\n{y:.4}\n30\n0\n40\n{high:.2}\n1\n{} {} {}%%d R{}\n50\n{turn:.3}\n72\n1\n11\n{x:.4}\n21\n{y:.4}\n31\n0\n",
                l.n,
                if l.up { "UP" } else { "DOWN" },
                r(l.angle),
                r(l.radius)
            );
        }
    }
    s + "0\nENDSEC\n0\nEOF\n"
}

/// The pattern in words, for an agent.
pub fn told(f: &Flat) -> String {
    let r = |v: f64| short((v * 100.0).round() / 100.0);
    let mut s = format!(
        "Flat pattern {} x {} mm, {} mm sheet, {} mm to cut in {} cuts, worked out with {}.\n",
        r(f.hi[0] - f.lo[0]),
        r(f.hi[1] - f.lo[1]),
        r(f.thickness),
        r(f.cut_mm),
        f.starts,
        f.rule
    );
    for l in &f.lines {
        s += &format!(
            "  bend {}: {} {} degrees, inside radius {}, allowance {}, deduction {}\n",
            l.n,
            if l.up { "up" } else { "down" },
            r(l.angle),
            r(l.radius),
            r(l.allowance),
            r(l.deduction)
        );
    }
    if f.overlap_mm2 > 0.0 {
        s += &format!(
            "  It overlaps itself by {} mm2 when flat, so it can't be cut from one sheet.\n",
            r(f.overlap_mm2)
        );
    }
    for n in &f.notes {
        s += &format!("  {n}\n");
    }
    s
}
