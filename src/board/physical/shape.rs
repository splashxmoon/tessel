//! What a board and its components look like as solids: simple shapes one
//! knows a part by, made from the size of its body and where its pads are.
//!
//! A part is made about its own middle, standing on z = 0 with the board
//! under it. `seat` says where that is on the board. The board lies with its
//! underside on z = 0 and its front at its thickness.
use crate::board::check::{Shape, area, dist, footprints, on_board};
use crate::board::library::Footprint;
use crate::board::{Design, P, Part, Place};
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::{Vec2, Vec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::OpType;
use serde::Serialize;

/// How far the legs of a part stick out on the other side.
pub const TAIL: f64 = 1.5;

#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    /// Two corners.
    Box([f64; 3], [f64; 3]),
    /// Upright: middle, radius, from and to.
    Rod(P, f64, f64, f64),
    /// The upper half of a ball: middle, radius and the height it starts at.
    Dome(P, f64, f64),
    /// A box with round ends along x: half its length and depth, from and to.
    Pill(f64, f64, f64, f64),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub form: Form,
    pub color: &'static str,
}

const BLACK: &str = "#2b2c30";
const METAL: &str = "#c9ccd1";
const GOLD: &str = "#d8b45a";
const WHITE: &str = "#ebe8df";
const GREEN: &str = "#2f7d4f";

/// What a part is, as far as its shape goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Chip,
    /// Two metal ends and a colour between them.
    Capped(&'static str),
    Can,
    Bulb,
    Crystal,
    /// A metal, black or white shell that a plug enters from the side.
    Socket(&'static str),
    /// The same, entered from above.
    Upright,
    Terminal,
    Header,
    Button,
    Coin,
    Module,
}

/// From its names, since a footprint is only pads and a box.
pub fn look(part: &Part, f: &Footprint) -> Look {
    let name = format!("{} {}", part.footprint, part.kind).to_lowercase();
    let has = |l: &[&str]| l.iter().any(|w| name.contains(w));
    let through = f.pads.iter().any(|p| p.drill > 0.0 && !p.bare);
    let ends = f.pads.len() == 2 && !through;
    if has(&["usb", "hdmi", "rj45", "sd card", "microsd"]) {
        Look::Socket(METAL)
    } else if has(&["barrel", "jack"]) {
        Look::Socket(BLACK)
    } else if has(&["screw terminal", "terminal block"]) {
        Look::Terminal
    } else if has(&["jst ph", "jst xh", "jst_ph", "jst_xh"]) && !has(&["horizontal"]) {
        Look::Upright
    } else if has(&["jst"]) {
        Look::Socket(WHITE)
    } else if has(&["header", "pinheader"]) {
        Look::Header
    } else if has(&["wroom", "wrover", "pico", "module"]) {
        Look::Module
    } else if has(&["radial", "elec", "cp_"]) {
        Look::Can
    } else if has(&["hc-49", "hc49"]) {
        Look::Crystal
    } else if has(&["led"]) && through {
        Look::Bulb
    } else if has(&["button", "switch", "sw_push"]) {
        Look::Button
    } else if has(&["cr2032", "coin"]) {
        Look::Coin
    } else if ends && !has(&["sod", "sma", "smb", "smc", "diode"]) {
        Look::Capped(if has(&["led"]) {
            WHITE
        } else if has(&["cap"]) {
            "#b8906a"
        } else if has(&["induct", "coil", "ferrite"]) {
            "#4a4d55"
        } else {
            BLACK
        })
    } else {
        Look::Chip
    }
}

/// A shell round a hollow that opens towards -y, with the tongue in it.
fn shell(b: [f64; 3], color: &'static str, wall: f64) -> Vec<Piece> {
    let (x, y, z) = (b[0] / 2.0, b[1] / 2.0, b[2]);
    let w = wall.min(x / 2.0).min(z / 4.0);
    let bx = |lo: [f64; 3], hi: [f64; 3], color| Piece {
        form: Form::Box(lo, hi),
        color,
    };
    let deep = y - (b[1] * 0.75).min(b[1] - w);
    vec![
        bx([-x, -y, 0.0], [x, y, w], color),
        bx([-x, -y, z - w], [x, y, z], color),
        bx([-x, -y, 0.0], [-x + w, y, z], color),
        bx([x - w, -y, 0.0], [x, y, z], color),
        bx([-x, -deep, 0.0], [x, y, z], color),
        bx(
            [-x * 0.6, -y + w, z * 0.4],
            [x * 0.6, -deep + 0.01, z * 0.6],
            if color == BLACK { METAL } else { BLACK },
        ),
    ]
}

/// A component's pieces. Nothing for one that is left out or has no body.
pub fn body(part: &Part, f: &Footprint, thickness: f64) -> Vec<Piece> {
    let b = f.body;
    if part.skip || b.iter().any(|v| *v <= 0.0) {
        return vec![];
    }
    let (x, y, z) = (b[0] / 2.0, b[1] / 2.0, b[2]);
    let r = x.min(y);
    let bx = |lo: [f64; 3], hi: [f64; 3], color| Piece {
        form: Form::Box(lo, hi),
        color,
    };
    let rod = |at: P, r: f64, lo: f64, hi: f64, color| Piece {
        form: Form::Rod(at, r, lo, hi),
        color,
    };
    let look = look(part, f);
    let mut out = match look {
        Look::Chip => {
            let mut l = vec![bx([-x, -y, (z * 0.06).min(0.1)], [x, y, z], BLACK)];
            // The dot at pin 1.
            if let Some(p) = f.pads.iter().find(|p| p.pin == "1" || p.pin == "A1")
                && f.pads.len() > 3
            {
                let s = (r * 0.18).clamp(0.05, 0.5);
                let at = [
                    p.at[0].clamp(-x + 2.0 * s, x - 2.0 * s),
                    p.at[1].clamp(-y + 2.0 * s, y - 2.0 * s),
                ];
                l.push(rod(at, s, z - 0.05, z + 0.01, METAL));
            }
            l
        }
        Look::Capped(color) => {
            // The ends are on the axis the two pads lie on.
            let d = [0, 1].map(|k| (f.pads[0].at[k] - f.pads[1].at[k]).abs());
            let k = usize::from(d[1] > d[0]);
            let half = [x, y][k];
            let cap = half * 0.4;
            let end = |lo: f64, hi: f64, low: f64, high: f64, color| {
                let (mut a, mut b) = ([-x, -y, low], [x, y, high]);
                (a[k], b[k]) = (lo, hi);
                bx(a, b, color)
            };
            vec![
                end(-half, -half + cap, 0.0, z, METAL),
                end(half - cap, half, 0.0, z, METAL),
                end(
                    -half + cap - 0.01,
                    half - cap + 0.01,
                    z * 0.04,
                    z * 0.97,
                    color,
                ),
            ]
        }
        Look::Can => vec![
            rod([0.0; 2], r, 0.0, z - 0.3f64.min(z / 4.0), "#2c3f66"),
            rod([0.0; 2], r * 0.9, z / 2.0, z, METAL),
        ],
        Look::Bulb => {
            let own = (r * 0.92).min(z / 2.0);
            let tint = tint(&format!("{} {:?}", part.value, part.fields));
            vec![
                rod([0.0; 2], r, 0.0, (z * 0.12).min(1.0), tint),
                rod([0.0; 2], own, 0.0, z - own + 0.01, tint),
                Piece {
                    form: Form::Dome([0.0; 2], own, z - own),
                    color: tint,
                },
            ]
        }
        Look::Crystal => vec![
            Piece {
                form: Form::Pill(x, y, 0.0, (z * 0.12).min(0.5)),
                color: METAL,
            },
            Piece {
                form: Form::Pill(x * 0.94, y * 0.88, 0.0, z),
                color: METAL,
            },
        ],
        Look::Socket(color) => shell(b, color, if color == METAL { 0.3 } else { 1.0 }),
        Look::Upright => {
            let w = 0.7f64.min(r / 3.0);
            vec![
                bx([-x, -y, 0.0], [x, y, z * 0.25], WHITE),
                bx([-x, -y, 0.0], [-x + w, y, z], WHITE),
                bx([x - w, -y, 0.0], [x, y, z], WHITE),
                bx([-x, -y, 0.0], [x, -y + w, z], WHITE),
                bx([-x, y - w, 0.0], [x, y, z], WHITE),
            ]
        }
        Look::Terminal => {
            let mut l = vec![
                bx([-x, -y, 0.0], [x, y, z * 0.55], GREEN),
                bx([-x, -y * 0.45, 0.0], [x, y, z - 0.3], GREEN),
            ];
            for p in &f.pads {
                let at = [p.at[0], (y - y * 0.45) / 2.0];
                l.push(rod(at, (y * 0.36).min(1.9), z / 2.0, z, METAL));
                let s = 1.4f64.min(z * 0.15);
                l.push(bx(
                    [p.at[0] - s, -y - 0.01, z * 0.2],
                    [p.at[0] + s, -y + 0.1, z * 0.2 + 2.0 * s],
                    BLACK,
                ));
            }
            l
        }
        Look::Header => {
            let base = z.min(2.54);
            let mut l = vec![bx([-x, -y, 0.0], [x, y, base], BLACK)];
            for p in &f.pads {
                let [a, b] = p.at;
                l.push(bx(
                    [a - 0.32, b - 0.32, base / 2.0],
                    [a + 0.32, b + 0.32, z],
                    GOLD,
                ));
            }
            l
        }
        Look::Button => vec![
            bx([-x, -y, 0.0], [x, y, z * 0.7], METAL),
            rod([0.0; 2], r * 0.58, z / 2.0, z, BLACK),
        ],
        Look::Coin => vec![
            bx([-x, -y, 0.0], [x, y, z * 0.45], BLACK),
            rod([0.0; 2], (r * 0.98).min(10.0), z * 0.2, z, METAL),
        ],
        Look::Module => {
            let slab = z.min(1.0) * 0.8;
            vec![
                bx([-x, -y, 0.0], [x, y, slab], GREEN),
                bx(
                    [-x * 0.86, -y * 0.92, slab / 2.0],
                    [x * 0.86, y * 0.55, z],
                    METAL,
                ),
            ]
        }
    };
    let plain = matches!(look, Look::Chip | Look::Button | Look::Crystal);
    for p in f.pads.iter().filter(|p| !p.bare) {
        let color = if look == Look::Header { GOLD } else { METAL };
        if p.drill > 0.0 {
            let s = p.drill * 0.32;
            let [a, b] = p.at;
            let over = (a.abs() - x).max(b.abs() - y);
            // Up into the body, or as high as the shoulder of a leg beside it.
            let top = if over > 0.0 {
                z * 0.5
            } else {
                (z * 0.3).min(1.0)
            };
            out.push(bx(
                [a - s, b - s, -thickness - TAIL],
                [a + s, b + s, top],
                color,
            ));
            if over > 0.0 && plain {
                let to = [a.clamp(-x + 0.1, x - 0.1), b.clamp(-y + 0.1, y - 0.1)];
                out.push(bx(
                    [a.min(to[0]) - s * 0.9, b.min(to[1]) - s * 0.9, top - 0.3],
                    [a.max(to[0]) + s * 0.9, b.max(to[1]) + s * 0.9, top],
                    color,
                ));
            }
        } else if plain {
            out.extend(
                leg(p.at, turned(p.size, p.turn), [x, y], z).map(|f| Piece { form: f, color }),
            );
        }
    }
    out
}
/// How far a turned rectangle reaches along x and y.
fn turned(size: P, turn: f64) -> P {
    let (s, c) = turn.to_radians().sin_cos();
    let (s, c) = (s.abs(), c.abs());
    [size[0] * c + size[1] * s, size[0] * s + size[1] * c]
}
/// A leg from the side of the body down to its pad: shoulder, knee and foot.
/// Nothing where the pad is under the body.
fn leg(at: P, size: P, half: P, z: f64) -> impl Iterator<Item = Form> {
    let over = [0, 1].map(|k| at[k].abs() + size[k] / 2.0 - half[k]);
    let k = usize::from(over[1] > over[0]);
    let out = over[k];
    let mut l = Vec::new();
    if out > 0.1 {
        let side = 1 - k;
        let wide = size[side] * 0.35;
        let way = at[k].signum();
        let mut add = |a: f64, b: f64, lo: f64, hi: f64| {
            let (mut p, mut q) = ([0.0, 0.0, lo], [0.0, 0.0, hi]);
            (p[side], q[side]) = (at[side] - wide, at[side] + wide);
            (p[k], q[k]) = ((way * a).min(way * b), (way * a).max(way * b));
            l.push(Form::Box(p, q));
        };
        let (from, tip) = (half[k] - 0.05, half[k] + out * 0.85);
        let thick = 0.15f64.min(z / 4.0);
        if out > 0.5 && z > 0.6 {
            let (knee, up) = (half[k] + out * 0.35, z * 0.5);
            add(from, knee, up - thick, up);
            add(knee - thick, knee, 0.0, up);
            add(knee - thick, tip, 0.0, thick);
        } else {
            add(from, tip, 0.0, (z * 0.4).max(thick));
        }
    }
    l.into_iter()
}
fn tint(said: &str) -> &'static str {
    let said = said.to_lowercase();
    for (w, c) in [
        ("green", "#4fb36a"),
        ("blue", "#4c83d9"),
        ("yellow", "#e2c23c"),
        ("amber", "#e59a2f"),
        ("white", WHITE),
    ] {
        if said.contains(w) {
            return c;
        }
    }
    "#d9483b"
}

pub fn facets(r: f64) -> i32 {
    crate::mesh::facets(r).min(48)
}
impl Form {
    pub fn solid(&self) -> Manifold {
        match *self {
            Form::Box(a, b) => {
                let size = Vec3::new(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
                Manifold::cube(size, false).translate(Vec3::new(a[0], a[1], a[2]))
            }
            Form::Rod(p, r, a, b) => {
                Manifold::cylinder(b - a, r, r, facets(r)).translate(Vec3::new(p[0], p[1], a))
            }
            Form::Dome(p, r, z) => {
                let n = facets(r);
                let ball = Manifold::sphere(r, n);
                let half = Manifold::cube(Vec3::new(3.0 * r, 3.0 * r, 2.0 * r), true)
                    .translate(Vec3::new(0.0, 0.0, r));
                ball.intersection(&half).translate(Vec3::new(p[0], p[1], z))
            }
            Form::Pill(x, y, a, b) => {
                let r = y.min(x);
                let c = CrossSection::circle(r, facets(r));
                let side = Vec2::new((x - r).max(0.0), 0.0);
                let line = CrossSection::hull_cross_sections(&[
                    c.translate(side),
                    c.translate(Vec2::new(-side.x, 0.0)),
                ]);
                Manifold::extrude(&line.to_polygons(), b - a, 0, 0.0, Vec2::new(1.0, 1.0))
                    .translate(Vec3::new(0.0, 0.0, a))
            }
        }
    }
}

/// Stands a part made about its own middle where it is on the board: over
/// onto the back first, then turned, then moved.
pub fn seat(m: &Manifold, at: &Place, thickness: f64) -> Manifold {
    let m = if at.back {
        m.rotate(0.0, 180.0, 0.0)
    } else {
        m.clone()
    };
    let z = if at.back { 0.0 } else { thickness };
    m.rotate(0.0, 0.0, at.turn)
        .translate(Vec3::new(at.at[0], at.at[1], z))
}
/// The same for a point and for a direction.
pub fn seated(p: [f64; 3], at: &Place, thickness: f64) -> [f64; 3] {
    let q = on_board(at, [p[0], p[1]]);
    [q[0], q[1], if at.back { -p[2] } else { thickness + p[2] }]
}
pub fn faced(v: [f64; 3], at: &Place) -> [f64; 3] {
    let still = Place {
        at: [0.0; 2],
        ..at.clone()
    };
    seated(v, &still, 0.0)
}

/// A ring that is a drilled hole: middle and diameter.
pub fn round(ring: &[P]) -> Option<(P, f64)> {
    if ring.len() < 24 {
        return None;
    }
    let n = ring.len() as f64;
    let c = [0, 1].map(|k| ring.iter().map(|p| p[k]).sum::<f64>() / n);
    let r = ring.iter().map(|p| dist(*p, c)).sum::<f64>() / n;
    (ring
        .iter()
        .all(|p| (dist(*p, c) - r).abs() < 0.01 * r + 1e-3))
    .then_some((c, 2.0 * r))
}

/// A hole for a screw.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Hole {
    pub at: P,
    pub d: f64,
    /// The largest screw that passes, "M3", or empty.
    pub screw: &'static str,
    /// The part it belongs to, when it is one.
    pub part: Option<u32>,
}
/// A place where a plug, a cable or a finger comes from outside.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Opening {
    pub part: u32,
    pub name: String,
    /// The middle of its mouth, from the board's underside.
    pub at: [f64; 3],
    /// Away from the part, along a true direction.
    pub way: [f64; 3],
    /// Along the board and across `way`.
    pub across: P,
    pub width: f64,
    pub height: f64,
    /// From its mouth to the edge of the board along `way`; less than zero
    /// when it sticks out. None when that way leads nowhere near an edge.
    pub inset: Option<f64>,
}

/// A component as it stands on the board.
#[derive(Clone, Debug)]
pub struct Comp {
    pub part: u32,
    pub name: String,
    /// About its own middle.
    pub pieces: Vec<Piece>,
    pub place: Place,
    /// Of its body, from the face it stands on.
    pub height: f64,
    pub half: P,
}

/// The board and all on it.
#[derive(Clone, Debug, Default)]
pub struct Built {
    /// The edge, turning left, and every hole in it.
    pub edge: Vec<P>,
    pub cuts: Vec<Vec<P>>,
    pub thickness: f64,
    pub comps: Vec<Comp>,
    pub holes: Vec<Hole>,
    pub openings: Vec<Opening>,
    /// How far things reach above the front and below the back.
    pub above: f64,
    pub below: f64,
    pub notes: Vec<String>,
}

fn screw(d: f64) -> &'static str {
    let all = [
        ("M5", 5.0),
        ("M4", 4.0),
        ("M3", 3.0),
        ("M2.5", 2.5),
        ("M2", 2.0),
    ];
    all.iter()
        .find(|m| m.1 + 0.1 <= d + 1e-6)
        .map_or("", |m| m.0)
}
fn circle(c: P, d: f64) -> Vec<P> {
    let n = facets(d / 2.0).max(24);
    (0..n)
        .map(|i| {
            let a = std::f64::consts::TAU * f64::from(i) / f64::from(n);
            [c[0] + d / 2.0 * a.cos(), c[1] + d / 2.0 * a.sin()]
        })
        .collect()
}
/// From a point straight on to the first crossing of a closed line.
fn ahead(line: &[P], p: P, way: P) -> Option<f64> {
    let n = line.len();
    let hits = (0..n).filter_map(|i| {
        let (a, b) = (line[i], line[(i + 1) % n]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let det = way[0] * e[1] - way[1] * e[0];
        if det.abs() < 1e-12 {
            return None;
        }
        let d = [a[0] - p[0], a[1] - p[1]];
        let t = (d[0] * e[1] - d[1] * e[0]) / det;
        let s = (d[0] * way[1] - d[1] * way[0]) / det;
        ((-1e-9..=1.0 + 1e-9).contains(&s) && t >= 0.0).then_some(t)
    });
    hits.min_by(f64::total_cmp)
}

fn opening(p: &Part, f: &Footprint, at: &Place, thickness: f64, edge: &[P]) -> Option<Opening> {
    let look = look(p, f);
    let said = p.fields.get("opening").map(|s| s.to_lowercase());
    let side = match said.as_deref() {
        Some("side") => true,
        Some("top") => false,
        Some(_) => return None,
        None if matches!(look, Look::Socket(_) | Look::Terminal) => true,
        None => return None,
    };
    let [x, y, z] = f.body;
    let (mouth, way, height) = if side {
        ([0.0, -y / 2.0, z / 2.0], [0.0, -1.0, 0.0], z)
    } else {
        ([0.0, 0.0, z], [0.0, 0.0, 1.0], y)
    };
    let (from, way) = (seated(mouth, at, thickness), faced(way, at));
    // From the part's middle, which is on the board when the part is.
    let inset = side
        .then(|| ahead(edge, at.at, [way[0], way[1]]).map(|d| d - y / 2.0))
        .flatten();
    Some(Opening {
        part: p.id,
        name: named(p),
        at: from,
        way,
        across: {
            let v = faced([1.0, 0.0, 0.0], at);
            [v[0], v[1]]
        },
        width: x,
        height,
        inset,
    })
}
impl Opening {
    /// The way in: as wide as the mouth and `more` on each side, from one
    /// distance in front of it to another.
    pub fn path(&self, more: f64, from: f64, to: f64) -> Manifold {
        let (w, h) = (self.width + 2.0 * more, self.height + 2.0 * more);
        let turn = self.across[1].atan2(self.across[0]).to_degrees();
        let up = self.way[2].abs() > 0.5;
        let size = if up {
            Vec3::new(w, h, to - from)
        } else {
            Vec3::new(w, to - from, h)
        };
        let mid = [0, 1, 2].map(|k| self.at[k] + self.way[k] * (from + to) / 2.0);
        Manifold::cube(size, true)
            .rotate(0.0, 0.0, turn)
            .translate(Vec3::new(mid[0], mid[1], mid[2]))
    }
}
pub fn named(p: &Part) -> String {
    if p.name.is_empty() {
        format!("Part {}", p.id)
    } else {
        p.name.clone()
    }
}

/// Everything a script and a check want to know of a design's board.
pub fn built(d: &Design) -> Result<Built, String> {
    let mut edge = d.board.outline.first().cloned().unwrap_or_default();
    if edge.len() < 3 || area(&edge).abs() < 1.0 {
        return Err("The board has no edge yet. Draw its outline on the Board page.".into());
    }
    if area(&edge) < 0.0 {
        edge.reverse();
    }
    let thickness = d.board.thickness;
    if !(0.05..=20.0).contains(&thickness) {
        return Err("The board's thickness must be between 0.05 and 20 mm.".into());
    }
    let mut out = Built {
        thickness,
        ..Built::default()
    };
    for ring in d.board.outline.iter().skip(1).filter(|r| r.len() > 2) {
        if let Some((at, d)) = round(ring) {
            // Larger than that it is a window, not a hole for a screw.
            if (1.6..=8.0).contains(&d) {
                out.holes.push(Hole {
                    at,
                    d,
                    screw: screw(d),
                    part: None,
                });
            }
        }
        out.cuts.push(ring.clone());
    }
    let feet = footprints(d);
    let mut lost = 0;
    for p in &d.parts {
        let Some(at) = &p.place else { continue };
        let Some(f) = feet.get(p.footprint.as_str()) else {
            lost += 1;
            continue;
        };
        let mount = format!("{} {}", p.footprint, p.kind)
            .to_lowercase()
            .replace(['_', '-'], " ")
            .contains("mounting hole");
        for pad in f.pads.iter().filter(|p| p.drill > 0.0) {
            let c = on_board(at, pad.at);
            out.cuts.push(if pad.slot[0] > 0.0 {
                let own = if at.back { -pad.turn } else { pad.turn };
                Shape::rect(c, pad.slot, at.turn + own, f64::MAX).outline(0.0)
            } else {
                circle(c, pad.drill)
            });
            if mount || (pad.bare && pad.drill >= 2.0) {
                out.holes.push(Hole {
                    at: c,
                    d: pad.drill,
                    screw: screw(pad.drill),
                    part: Some(p.id),
                });
            }
        }
        let pieces = body(p, f, thickness);
        if pieces.is_empty() {
            continue;
        }
        let legs = f.pads.iter().any(|p| p.drill > 0.0 && !p.bare);
        let (own, other) = if at.back {
            (&mut out.below, &mut out.above)
        } else {
            (&mut out.above, &mut out.below)
        };
        *own = own.max(f.body[2]);
        if legs {
            *other = other.max(TAIL);
        }
        out.openings.extend(opening(p, f, at, thickness, &edge));
        out.comps.push(Comp {
            part: p.id,
            name: named(p),
            pieces,
            place: at.clone(),
            height: f.body[2],
            half: [f.body[0] / 2.0, f.body[1] / 2.0],
        });
    }
    if lost > 0 {
        let s = if lost == 1 { "part has" } else { "parts have" };
        out.notes.push(format!(
            "{lost} {s} no known footprint and cannot be shown."
        ));
    }
    out.edge = edge;
    Ok(out)
}

impl Built {
    /// The board seen from above with its holes, none of them joined to the edge.
    pub fn flat(&self) -> CrossSection {
        let line = |l: &Vec<P>| l.iter().map(|p| Vec2::new(p[0], p[1])).collect::<Vec<_>>();
        let whole = CrossSection::from_polygons_fill(vec![line(&self.edge)]);
        let cuts: Vec<_> = self
            .cuts
            .iter()
            .map(|c| {
                let mut c = line(c);
                let twice: f64 = (0..c.len())
                    .map(|i| {
                        let (a, b) = (c[i], c[(i + 1) % c.len()]);
                        a.x * b.y - b.x * a.y
                    })
                    .sum();
                if twice < 0.0 {
                    c.reverse();
                }
                CrossSection::from_polygons_fill(vec![c])
            })
            .collect();
        if cuts.is_empty() {
            return whole;
        }
        whole.difference(&CrossSection::batch_boolean(&cuts, OpType::Add))
    }
    pub fn board(&self) -> Manifold {
        Manifold::extrude(
            &self.flat().to_polygons(),
            self.thickness,
            0,
            0.0,
            Vec2::new(1.0, 1.0),
        )
    }
    pub fn bounds(&self) -> (P, P) {
        let get = |f: fn(f64, f64) -> f64, from: f64| {
            [0, 1].map(|k| self.edge.iter().map(|p| p[k]).fold(from, f))
        };
        (get(f64::min, f64::MAX), get(f64::max, f64::MIN))
    }
}
impl Comp {
    /// The whole part as one solid, about its own middle.
    pub fn solid(&self) -> Manifold {
        let all: Vec<_> = self.pieces.iter().map(|p| p.form.solid()).collect();
        Manifold::batch_boolean(&all, OpType::Add)
    }
}
