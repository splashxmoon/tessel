//! Bought parts by their standard: what there is, how large it is, what it
//! looks like, and which size fits a hole. `stock("ISO 4762", "M4x16")` in a
//! script is one of these. Each is made with its own place at the origin and
//! z out of the hole it goes in, so that a "seated" mate puts it there.
use crate::mesh::facets;
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::{Vec2, Vec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::OpType;
use serde_json::{Value, json};
use std::f64::consts::PI;

mod sizes;
pub use sizes::{BOARDS, CLEAR, FAMILIES};

/// What each family is made as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub enum Make {
    Socket, Button, Sunk, Hex, Pan, Grub, Nut, Lock, Washer, Insert, Pin, Clip, Oring, Bearing, Tube,
    Profile, Corner, Rail, Wagon, Rod, Gear, Pulley, Belt, Spring, Stepper, Servo, Board,
}
/// How it goes with a round hole or a shaft. The number is the column that
/// has to match its diameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fits {
    /// Through a clearance hole, or into a thread or an insert.
    Screw,
    /// Only into a thread.
    Thread,
    /// On the face around a screw's hole.
    Over,
    Bore(usize),
    Shaft(usize),
    No,
}
pub struct Family {
    /// What a script calls it.
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    /// Other words people look for it by.
    pub words: &'static str,
    /// Where the numbers come from.
    pub source: &'static str,
    pub cols: &'static [&'static str],
    pub rows: &'static [Row],
    /// Lengths to choose from, for what comes in lengths.
    pub lengths: &'static [f64],
    /// What it is made of, where its weight can be worked out from its shape.
    pub stuff: &'static str,
    /// What is only approximate, in words; empty when nothing is.
    pub rough: &'static str,
    pub make: Make,
    pub fits: Fits,
}
type Row = (&'static str, &'static [f64]);

impl Family {
    pub fn inch(&self) -> bool {
        self.id.starts_with("ASME")
    }
    pub fn screw(&self) -> bool {
        matches!(self.fits, Fits::Screw | Fits::Thread)
    }
    /// Sold by the metre and sawn to any length.
    pub fn sawn(&self) -> bool {
        matches!(self.make, Make::Profile | Make::Rail | Make::Rod)
    }
    /// The lengths a size comes in, mm.
    pub fn lengths(&self, r: &Row) -> Vec<f64> {
        let k = if self.inch() { 25.4 } else { 1.0 };
        let all = self.lengths.iter().map(|l| l * k);
        if self.sawn() {
            return all.collect();
        }
        let [.., lo, hi] = r.1 else { return Vec::new() };
        all.filter(|l| *l >= lo - 0.01 && *l <= hi + 0.01).collect()
    }
}

/// One item: a family, a size, and a length for what has one.
#[derive(Clone)]
pub struct Item {
    pub family: &'static Family,
    pub row: &'static Row,
    pub length: f64,
}
fn plain(s: &str) -> String {
    s.to_lowercase()
        .replace('×', "x")
        .replace(|c: char| c.is_whitespace(), "")
}
pub fn family(id: &str) -> Result<&'static Family, String> {
    let q = plain(id);
    let found = FAMILIES.iter().find(|f| plain(f.id) == q);
    found.ok_or_else(|| {
        let l: Vec<_> = FAMILIES.iter().map(|f| f.id).collect();
        format!("the catalogue has no \"{id}\". It has {}", l.join(", "))
    })
}
/// `3/4` or `1 1/4` or `0.75`, in inches.
fn inches(s: &str) -> Option<f64> {
    let s = s.trim().trim_end_matches(['"', '\'']);
    if let Some((a, b)) = s.split_once('/') {
        let (w, a) = a.trim().rsplit_once([' ', '-']).unwrap_or(("0", a.trim()));
        let b: f64 = b.trim().parse().ok()?;
        return Some(w.trim().parse::<f64>().ok()? + a.parse::<f64>().ok()? / b);
    }
    s.parse().ok()
}
/// The item a script asks for: `("ISO 4762", "M4x16")`.
pub fn find(id: &str, size: &str) -> Result<Item, String> {
    let f = family(id)?;
    let named = |s: &str| f.rows.iter().find(|r| plain(r.0) == plain(s));
    let sizes = || f.rows.iter().map(|r| r.0).collect::<Vec<_>>().join(", ");
    if f.lengths.is_empty() {
        return match named(size) {
            Some(row) => Ok(Item {
                family: f,
                row,
                length: 0.0,
            }),
            None => Err(format!(
                "there is no {} \"{size}\" in the catalogue. There are {}",
                f.name.to_lowercase(),
                sizes()
            )),
        };
    }
    let low = size.to_lowercase().replace('×', "x");
    let split = low.rsplit_once('x').and_then(|(a, l)| Some((named(a)?, l)));
    let Some((row, l)) = split else {
        let one = f.rows[f.rows.len() / 2].0;
        return Err(match named(size) {
            Some(_) => format!("{} \"{size}\" needs a length, such as \"{size}x20\"", f.id),
            None => format!(
                "\"{size}\" is not a size of {}. Write it as \"{one}x20\"; there are {}",
                f.id,
                sizes()
            ),
        });
    };
    let l = l.trim().trim_end_matches("mm");
    let length = if f.inch() {
        inches(l).map(|v| v * 25.4)
    } else {
        l.trim().parse().ok()
    };
    match length {
        Some(v) if v > 0.0 && v <= 6000.0 => Ok(Item {
            family: f,
            row,
            length: v,
        }),
        _ => Err(format!("\"{l}\" is not a length, in \"{size}\"")),
    }
}
/// A length in inches the way a drawer of screws is marked.
fn fraction(mm: f64) -> String {
    let n = (mm / 25.4 * 16.0).round() as i64;
    let (w, mut a, mut b) = (n / 16, n % 16, 16);
    while a > 0 && a % 2 == 0 {
        (a, b) = (a / 2, b / 2);
    }
    if (n as f64 / 16.0 * 25.4 - mm).abs() > 0.02 {
        return format!("{:.3}", mm / 25.4);
    }
    match (w, a) {
        (w, 0) => format!("{w}"),
        (0, a) => format!("{a}/{b}"),
        (w, a) => format!("{w} {a}/{b}"),
    }
}

impl Item {
    pub fn size(&self) -> String {
        if self.length <= 0.0 {
            self.row.0.into()
        } else if self.family.inch() {
            format!("{}x{}", self.row.0, fraction(self.length))
        } else {
            format!("{}x{}", self.row.0, crate::script::short(self.length))
        }
    }
    /// What to order: "ISO 4762 M4x16".
    pub fn code(&self) -> String {
        let (id, s) = (self.family.id, self.size());
        if s.starts_with(id) || self.family.make == Make::Board {
            s
        } else {
            format!("{id} {s}")
        }
    }
    /// What a person calls it: "M4x16 socket head screw".
    pub fn name(&self) -> String {
        let s = self.size();
        match self.family.make {
            Make::Board => s,
            _ => format!("{s} {}", self.family.name.to_lowercase()),
        }
    }
    pub fn dim(&self, col: &str) -> Option<f64> {
        let i = self.family.cols.iter().position(|c| *c == col)?;
        self.row.1.get(i).copied()
    }
    /// Whether this length is one the item is sold in.
    pub fn stocked(&self) -> bool {
        self.length <= 0.0
            || self.family.sawn()
            || (self.family.lengths(self.row).iter()).any(|l| (l - self.length).abs() < 0.05)
    }
    pub fn build(&self) -> Result<Manifold, String> {
        shape(self)
    }
    pub fn json(&self) -> Value {
        json!({"family": self.family.id, "size": self.size(), "code": self.code(), "name": self.name(),
            "row": self.row.0, "length": self.length, "rough": self.family.rough, "source": self.family.source})
    }
}

// ---------------------------------------------------------------- Shapes

fn at(z: f64) -> Vec3 {
    Vec3::new(0.0, 0.0, z)
}
fn rod(r: f64, from: f64, to: f64) -> Manifold {
    Manifold::cylinder(to - from, r, r, facets(r)).translate(at(from))
}
fn cone(low: f64, high: f64, from: f64, to: f64) -> Manifold {
    Manifold::cylinder(to - from, low, high, facets(low.max(high))).translate(at(from))
}
fn pipe(inner: f64, outer: f64, from: f64, to: f64) -> Manifold {
    rod(outer, from, to).difference(&rod(inner, from - 1.0, to + 1.0))
}
fn block(x: f64, y: f64, from: f64, to: f64) -> Manifold {
    Manifold::cube(Vec3::new(x, y, to - from), false).translate(Vec3::new(-x / 2.0, -y / 2.0, from))
}
fn join(l: &[Manifold]) -> Manifold {
    Manifold::batch_boolean(l, OpType::Add)
}
fn raised(c: &CrossSection, from: f64, to: f64) -> Manifold {
    Manifold::extrude(&c.to_polygons(), to - from, 0, 0.0, Vec2::new(1.0, 1.0)).translate(at(from))
}
fn hex(flats: f64, from: f64, to: f64) -> Manifold {
    raised(&CrossSection::circle(flats / 3f64.sqrt(), 6), from, to)
}
/// Four corners of a rectangle.
fn four(x: f64, y: f64) -> [Vec3; 4] {
    let (x, y) = (x / 2.0, y / 2.0);
    [(-x, -y), (x, -y), (x, y), (-x, y)].map(|(x, y)| Vec3::new(x, y, 0.0))
}
/// A nut's corners are turned off at 30 degrees.
fn turned_off(m: &Manifold, flats: f64, h: f64, both: bool) -> Manifold {
    let (r, tip) = (flats / 2.0 * 0.97, flats / 3f64.sqrt());
    let drop = (tip - r) * 30f64.to_radians().tan();
    let mut l = vec![
        cone(tip, r, h - drop, h),
        rod(tip + 0.01, if both { drop } else { 0.0 }, h - drop),
    ];
    if both {
        l.push(cone(r, tip, 0.0, drop));
    }
    m.intersection(&join(&l))
}

fn shape(it: &Item) -> Result<Manifold, String> {
    let (v, l) = (it.row.1, it.length);
    let r = v[0] / 2.0;
    let made = match it.family.make {
        Make::Socket => join(&[rod(r, -l, 0.01), rod(v[2] / 2.0, 0.0, v[3])]).difference(&hex(
            v[4],
            v[3] - v[0] * 0.5,
            v[3] + 1.0,
        )),
        Make::Button => {
            // A dome that meets the head's rim and its flat top.
            let (big, h) = (v[2] / 2.0, v[3]);
            let top = big * 0.55;
            let step = |k: f64| big + (top - big) * (1.0 - (1.0 - k * k).sqrt());
            let n = 8;
            let mut all = vec![rod(r, -l, 0.01)];
            for i in 0..n {
                let (a, b) = (f64::from(i) / f64::from(n), f64::from(i + 1) / f64::from(n));
                all.push(cone(step(a), step(b), a * h, b * h));
            }
            join(&all).difference(&hex(v[4], h * 0.4, h + 1.0))
        }
        Make::Sunk => {
            let w = v[2] / 2.0;
            join(&[rod(r, -l, r - w + 0.01), cone(r, w, r - w, 0.0)]).difference(&hex(
                v[4],
                -(w - r) * 0.7,
                1.0,
            ))
        }
        Make::Hex => join(&[
            rod(r, -l, 0.01),
            turned_off(&hex(v[2], 0.0, v[3]), v[2], v[3], false),
        ]),
        Make::Pan => {
            let (w, h) = (v[2] / 2.0, v[3]);
            let arm = (w * 1.1, w * 0.26);
            let cross = join(&[
                block(arm.0, arm.1, h * 0.35, h + 1.0),
                block(arm.1, arm.0, h * 0.35, h + 1.0),
            ]);
            join(&[
                rod(r, -l, 0.01),
                rod(w, 0.0, h * 0.5),
                cone(w, w * 0.72, h * 0.5, h),
            ])
            .difference(&cross)
        }
        Make::Grub => rod(r, -l, 0.0).difference(&hex(v[4], -(l * 0.5).min(v[0] * 0.6), 1.0)),
        Make::Nut => turned_off(&hex(v[1], 0.0, v[2]), v[1], v[2], true).difference(&rod(
            r,
            -1.0,
            v[2] + 1.0,
        )),
        Make::Lock => {
            let h = v[2] * 0.7;
            join(&[
                turned_off(&hex(v[1], 0.0, h), v[1], h, true),
                rod(v[1] / 2.0 * 0.92, h * 0.5, v[2]),
            ])
            .difference(&rod(r, -1.0, v[2] + 1.0))
        }
        Make::Washer => pipe(v[1] / 2.0, v[2] / 2.0, 0.0, v[3]),
        Make::Insert => {
            let (o, h) = (v[2] / 2.0, v[3]);
            // Two knurled bands with a waist between them.
            join(&[
                rod(o * 0.9, -h, 0.0),
                rod(o, -h * 0.4, 0.0),
                rod(o * 0.96, -h * 0.85, -h * 0.55),
            ])
            .difference(&rod(r, -h - 1.0, 1.0))
        }
        Make::Pin => {
            let c = (v[0] * 0.12).min(l / 4.0);
            join(&[
                cone(r - c, r, -l / 2.0, c - l / 2.0),
                rod(r, c - l / 2.0, l / 2.0 - c),
                cone(r, r - c, l / 2.0 - c, l / 2.0),
            ])
        }
        Make::Clip => {
            let (g, b) = (v[2] / 2.0, v[4]);
            let bore = it.family.id == "DIN 472";
            let (i, o) = if bore { (g - b, g) } else { (g, g + b) };
            let gap = block(b * 1.2, 2.0 * o, -1.0, v[1] + 1.0).translate(Vec3::new(0.0, o, 0.0));
            pipe(i, o, 0.0, v[1]).difference(&gap)
        }
        Make::Oring => {
            let c = v[1] / 2.0;
            let n = 24;
            let ring: Vec<Vec2> = (0..n)
                .map(|i| {
                    let a = 2.0 * PI * f64::from(i) / f64::from(n);
                    Vec2::new(v[0] / 2.0 + c + c * a.cos(), c + c * a.sin())
                })
                .collect();
            // It lies on the floor of its groove and stands out a little.
            Manifold::revolve(&vec![ring], facets(v[0] / 2.0 + c), 360.0).translate(at(-v[2]))
        }
        Make::Bearing => {
            let (o, w) = (v[1] / 2.0, v[2]);
            let race = (o - r) * 0.28;
            join(&[
                pipe(r, r + race, -w, 0.0),
                pipe(o - race, o, -w, 0.0),
                pipe(r + race - 0.01, o - race + 0.01, -w * 0.9, -w * 0.1),
            ])
        }
        Make::Tube => pipe(r, v[1] / 2.0, -v[2], 0.0),
        Make::Profile => {
            let (x, y, slot, deep) = (v[0], v[1], v[2], v[3]);
            let cell = x.min(y);
            let lip = cell * 0.09;
            let mut c = crate::script::rounded_flat(x, y, 1.0);
            let slab = |cx: f64, cy: f64, w: f64, h: f64| {
                CrossSection::square_vec2(Vec2::new(w, h), true).translate(Vec2::new(cx, cy))
            };
            let wide = cell * 0.55;
            // One slot, seen with its mouth at the origin going down.
            let cut = |c: CrossSection, to: Vec2, deg: f64| {
                let taper = CrossSection::hull_cross_sections(&[
                    slab(0.0, -lip - 0.5, wide, 1.0),
                    slab(0.0, -deep + 0.5, slot, 1.0),
                ]);
                let one = slab(0.0, -deep / 2.0 + 0.5, slot, deep + 1.0).union(&taper);
                c.difference(&one.rotate(deg).translate(to))
            };
            let (nx, ny) = ((x / cell).round() as i32, (y / cell).round() as i32);
            for i in 0..nx {
                let cx = (f64::from(i) + 0.5) * cell - x / 2.0;
                c = cut(c, Vec2::new(cx, y / 2.0), 0.0);
                c = cut(c, Vec2::new(cx, -y / 2.0), 180.0);
            }
            for j in 0..ny {
                let cy = (f64::from(j) + 0.5) * cell - y / 2.0;
                c = cut(c, Vec2::new(x / 2.0, cy), -90.0);
                c = cut(c, Vec2::new(-x / 2.0, cy), 90.0);
                c = c.difference(
                    &CrossSection::circle(v[4] / 2.0, facets(v[4] / 2.0))
                        .translate(Vec2::new(0.0, cy)),
                );
            }
            raised(&c, 0.0, l)
        }
        Make::Corner => {
            let (leg, wide, wall, hole) = (v[0], v[1], v[2], v[3] / 2.0);
            // Its corner is at the origin; the legs run along x and z.
            let foot = block(leg, wide, 0.0, wall).translate(Vec3::new(leg / 2.0, 0.0, 0.0));
            let back = block(wall, wide, 0.0, leg).translate(Vec3::new(wall / 2.0, 0.0, 0.0));
            let side = Manifold::extrude(
                &vec![vec![
                    Vec2::new(0.0, 0.0),
                    Vec2::new(leg, 0.0),
                    Vec2::new(0.0, leg),
                ]],
                wall * 0.7,
                0,
                0.0,
                Vec2::new(1.0, 1.0),
            )
            .rotate(90.0, 0.0, 0.0);
            let off = |y: f64| side.translate(Vec3::new(0.0, y, 0.0));
            let drill = rod(hole, -1.0, wall + 1.0).translate(Vec3::new(leg * 0.58, 0.0, 0.0));
            let up = rod(hole, -1.0, wall + 1.0)
                .rotate(0.0, 90.0, 0.0)
                .translate(at(leg * 0.58));
            join(&[foot, back, off(wide / 2.0), off(-wide / 2.0 + wall * 0.7)])
                .difference(&join(&[drill, up]))
        }
        Make::Rail => {
            let (w, h, step) = (v[0], v[1], v[2]);
            let n = (l / step).floor().max(1.0);
            let first = -(n - 1.0) * step / 2.0;
            let holes: Vec<Manifold> = (0..n as i32)
                .flat_map(|i| {
                    let d = Vec3::new(first + f64::from(i) * step, 0.0, 0.0);
                    [
                        rod(v[3] / 2.0, -1.0, h + 1.0).translate(d),
                        rod(v[4] / 2.0, h - v[5], h + 1.0).translate(d),
                    ]
                })
                .collect();
            block(l, w, 0.0, h).difference(&join(&holes))
        }
        Make::Wagon => {
            let (w, long, top, rail) = (v[0], v[1], v[2], v[6]);
            // Clear of the rail by a hair all round.
            let run = block(long + 2.0, rail + 0.4, -1.0, v[7] + 0.2);
            let holes: Vec<Manifold> = four(v[4], v[3])
                .iter()
                .map(|p| rod(v[5] / 2.0, top - (top - v[7]) * 0.8, top + 1.0).translate(*p))
                .collect();
            block(long, w, top * 0.17, top).difference(&join(&[run, join(&holes)]))
        }
        Make::Rod => rod(r, 0.0, l),
        Make::Gear => raised(&crate::script::gear_flat(v[0], v[1] as i64)?, 0.0, v[3])
            .difference(&rod(v[2] / 2.0, -1.0, v[3] + 1.0)),
        Make::Pulley => {
            let (tooth, f, h) = (v[5] / 2.0 - 0.254, v[3] / 2.0, v[4]);
            // Flange, belt, flange, and a hub for the grub screws.
            let belt = v[2] + 1.0;
            join(&[
                rod(f, 0.0, h - belt - 1.0),
                rod(tooth, 0.0, h),
                rod(f, h - 1.0, h),
            ])
            .difference(&rod(v[1] / 2.0, -1.0, h + 1.0))
        }
        Make::Belt => {
            let (c, pitch) = (v[2], 20.0 * 2.0 / (2.0 * PI));
            // The pitch line runs 0.254 mm outside the teeth's tips.
            let (i, o) = (pitch - 0.254, pitch - 0.254 + 0.63);
            let loop_of = |r: f64| {
                let one = CrossSection::circle(r, facets(r));
                CrossSection::hull_cross_sections(&[one.clone(), one.translate(Vec2::new(c, 0.0))])
            };
            raised(&loop_of(o).difference(&loop_of(i)), 0.0, v[1])
        }
        Make::Spring => {
            let src = format!(
                "spring({:?}, {:?}, {:?}, {:?})",
                (v[1] - v[0]) / 2.0,
                r,
                (v[2] - v[0]) / v[3],
                v[3]
            );
            let m = crate::script::build_simple(&src)?;
            let low = m.solid.bounding_box().min.z;
            m.solid.translate(at(-low))
        }
        Make::Stepper => {
            let (face, body) = (v[0], v[7]);
            let c = face * 0.1;
            let q = raised(&crate::script::rounded_flat(face, face, c), -body, 0.0);
            let holes: Vec<Manifold> = four(v[1], v[1])
                .iter()
                .map(|p| rod(v[6] / 2.0, -4.5, 1.0).translate(*p))
                .collect();
            let shaft = rod(v[2] / 2.0, -0.01, v[3]);
            let flat =
                block(v[2], v[2], 5.0, v[3] + 1.0).translate(Vec3::new(v[2] * 0.9, 0.0, 0.0));
            join(&[
                q.difference(&join(&holes)),
                rod(v[4] / 2.0, -0.01, v[5]),
                shaft.difference(&flat),
            ])
        }
        Make::Servo => {
            let (long, wide, high, span, tab) = (v[0], v[1], v[2], v[3], v[4]);
            // The shaft stands on the z axis, the tabs lie on z = 0.
            let mid = long / 2.0 - v[7];
            let t = wide * 0.2;
            let ear = block(span, wide, 0.0, t).difference(&join(&[
                rod(v[6] / 2.0, -1.0, t + 1.0).translate(Vec3::new(v[5] / 2.0, 0.0, 0.0)),
                rod(v[6] / 2.0, -1.0, t + 1.0).translate(Vec3::new(-v[5] / 2.0, 0.0, 0.0)),
            ]));
            join(&[block(long, wide, -tab, high - tab), ear])
                .translate(Vec3::new(-mid, 0.0, 0.0))
                .boolean(&rod(wide * 0.2, 0.0, high - tab + 4.0), OpType::Add)
        }
        Make::Board => {
            let (x, y) = (v[0], v[1]);
            let list = BOARDS.iter().find(|b| b.0 == it.row.0);
            let holes: Vec<Manifold> = list
                .map_or(&[][..], |b| b.1)
                .iter()
                .map(|p| {
                    rod(v[3] / 2.0, -1.0, 3.0).translate(Vec3::new(
                        p[0] - x / 2.0,
                        p[1] - y / 2.0,
                        0.0,
                    ))
                })
                .collect();
            let plate = block(x, y, 0.0, 1.6);
            let plate = if holes.is_empty() {
                plate
            } else {
                plate.difference(&join(&holes))
            };
            // Room for what stands on it, clear of the screws.
            join(&[plate, block(x * 0.78, y * 0.62, 1.59, 1.6 + v[2])])
        }
    };
    if made.is_empty() {
        return Err(format!("{} could not be made", it.code()));
    }
    Ok(made)
}

// ---------------------------------------------------------------- Finding

/// The families as the window shows them, with every size.
pub fn list() -> Value {
    json!(
        FAMILIES
            .iter()
            .map(|f| json!({"id": f.id, "name": f.name, "group": f.group, "words": f.words, "source": f.source,
                "cols": f.cols, "rough": f.rough, "inch": f.inch(), "screw": f.screw(), "sawn": f.sawn(),
                "fits": match f.fits { Fits::Screw => "screw", Fits::Thread => "thread", Fits::Over => "over", Fits::Bore(_) => "bore", Fits::Shaft(_) => "shaft", Fits::No => "" },
                "rows": f.rows.iter().map(|r| json!({"size": r.0, "dims": r.1, "lengths": f.lengths(r).iter()
                    .map(|l| if f.inch() { fraction(*l) } else { crate::script::short(*l) }).collect::<Vec<_>>()})).collect::<Vec<_>>()}))
            .collect::<Vec<_>>()
    )
}

/// What a round hole is to a screw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The screw goes through.
    Clear,
    /// It holds an insert the screw goes into.
    Insert,
    /// It is drilled for a thread, or cut by the screw itself.
    Thread,
}
/// The holes a thread of diameter `d` and `pitch` goes with: what for, and the
/// least and most diameter that counts as it.
fn holes(d: f64, pitch: f64) -> Vec<(Role, f64, f64)> {
    let mut out = Vec::new();
    if let Some(c) = CLEAR.iter().find(|c| (c.0 - d).abs() < 0.01) {
        // Coarser than normal is still a clearance hole.
        out.push((Role::Clear, c.1 - 0.06, c.2 + 0.07 * d + 0.15));
    }
    // From the drill for a cut thread (d - pitch) to what plastic takes.
    out.push((Role::Thread, d - pitch - 0.08, d * 0.88 + 0.05));
    let rx = FAMILIES.iter().find(|f| f.id == "RX");
    let own = rx.and_then(|f| f.rows.iter().find(|r| (r.1[0] - d).abs() < 0.01));
    if let Some(r) = own {
        out.push((Role::Insert, r.1[1] - 0.06, r.1[1] + 0.15));
    }
    out
}
/// The screw size of a family that a hole was most likely made for.
pub fn screw_for(f: &'static Family, hole: f64) -> Option<(&'static Row, Role)> {
    let mut best: Option<(f64, &'static Row, Role)> = None;
    for r in f.rows {
        for (role, lo, hi) in holes(r.1[0], r.1[1]) {
            if hole < lo || hole > hi || (f.fits == Fits::Thread && role == Role::Clear) {
                continue;
            }
            // Of two that could be, a clearance hole first, then the closer.
            let off = match role {
                Role::Clear => (hole - r.1[0]) / r.1[0],
                Role::Insert => 0.35,
                Role::Thread => 0.5,
            };
            if best.is_none_or(|b| off < b.0) {
                best = Some((off, r, role));
            }
        }
    }
    best.map(|b| (b.1, b.2))
}
/// Whether a hole of this size lets the screw through, holds it, or neither.
pub fn role_of(d: f64, pitch: f64, hole: f64) -> Option<Role> {
    holes(d, pitch)
        .into_iter()
        .find(|h| hole >= h.1 && hole <= h.2)
        .map(|h| h.0)
}
/// The size of any other family for a hole or a shaft of this diameter, and by
/// how much the hole is larger (or the shaft smaller).
pub fn size_for(f: &'static Family, d: f64, hole: bool) -> Option<(&'static Row, f64)> {
    let col = match f.fits {
        Fits::Bore(c) if hole => c,
        Fits::Shaft(c) if !hole => c,
        // A bearing goes on a shaft as well as in a bore.
        Fits::Bore(1) if !hole && f.make != Make::Insert => 0,
        Fits::Over if hole => {
            let screws = family("ISO 4762").ok()?;
            let inch = family("ASME B18.3").ok()?;
            let r = screw_for(if f.inch() { inch } else { screws }, d)?.0;
            let own = f.rows.iter().find(|x| (x.1[0] - r.1[0]).abs() < 0.01)?;
            return Some((own, d - own.1[0]));
        }
        _ => return None,
    };
    let play = |r: &Row| if hole { d - r.1[col] } else { r.1[col] - d };
    f.rows
        .iter()
        .map(|r| (r, play(r)))
        // Press fits are a little under size, printed ones a little over.
        .filter(|(r, p)| *p > -0.03 * r.1[col].sqrt() - 0.02 && *p < 0.35 + 0.01 * r.1[col])
        .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
}
