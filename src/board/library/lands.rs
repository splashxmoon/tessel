//! Footprints, worked out from the sizes of the package.
//!
//! Surface parts follow IPC-7351B, nominal density: the pad reaches past the
//! lead by a toe, heel and side fillet, and by the root of the squares of the
//! lead's own spread, 0.1 mm for making the board and 0.05 mm for placing the
//! part. Parts with a drawing of the pads from their maker use that instead.
//!
//! Every size has its source beside it. Those marked "by KiCad" were read from
//! the data of KiCad's footprint generator (gitlab.com/kicad/libraries/
//! kicad-footprint-generator, c3da033), which names the drawing given here;
//! the drawing itself was not opened. The others were read in the drawing.
use super::{Footprint, P, Pad};

/// Least and most.
type T = [f64; 2];

// ---------------------------------------------------------------- the sum

/// Fillets in millimetres, and what sizes are rounded to.
struct Fillet {
    toe: f64,
    heel: f64,
    side: f64,
    step: f64,
    court: f64,
}
const fn fillet(toe: f64, heel: f64, side: f64, step: f64, court: f64) -> Fillet {
    Fillet {
        toe,
        heel,
        side,
        step,
        court,
    }
}
// IPC-7351B, nominal density (level B); the tables as KiCad's generator has them.
/// Table 3-2: gull wings more than 0.625 mm apart.
const WING: Fillet = fillet(0.35, 0.35, 0.03, 0.05, 0.25);
/// Table 3-3: gull wings 0.625 mm apart or less.
const FINE_WING: Fillet = fillet(0.35, 0.35, -0.02, 0.05, 0.25);
/// Table 3-15: flat, no lead (QFN).
const FLAT: Fillet = fillet(0.3, 0.0, -0.04, 0.05, 0.25);
/// Chips with a cap at each end, 0603 and larger.
const CHIP: Fillet = fillet(0.35, 0.0, 0.0, 0.05, 0.25);
/// The same, smaller than 0603.
const SMALL_CHIP: Fillet = fillet(0.2, 0.0, 0.0, 0.02, 0.15);

/// Across the outer ends, across the gap, and the width of a pad, for a part
/// `l` across its leads, each `t` long and `w` wide.
fn sum(f: &Fillet, l: T, t: T, w: T) -> [f64; 3] {
    let slack = |a: f64| (a * a + 0.1 * 0.1 + 0.05 * 0.05).sqrt();
    let near = |x: f64| (x / f.step).round() * f.step;
    let (dl, dt) = (l[1] - l[0], t[1] - t[0]);
    let rms = (dl * dl + 2.0 * dt * dt).sqrt();
    let inside = l[1] - 2.0 * t[0] - (dl + 2.0 * dt - rms) / 2.0;
    [
        near(l[0] + 2.0 * f.toe + slack(dl)),
        near(inside - 2.0 * f.heel - slack(rms)),
        near(w[0] + 2.0 * f.side + slack(w[1] - w[0])),
    ]
}

// ---------------------------------------------------------------- drawing

fn tidy(x: f64) -> f64 {
    let x = (x * 1e4).round() / 1e4;
    if x == 0.0 { 0.0 } else { x }
}
/// A pad on the surface, its corners a quarter of its short side, 0.25 at most.
pub(super) fn flat(pin: impl ToString, at: P, size: P) -> Pad {
    Pad {
        pin: pin.to_string(),
        at: at.map(tidy),
        size: size.map(tidy),
        round: tidy((size[0].min(size[1]) / 4.0).min(0.25)),
        ..Pad::default()
    }
}
/// A pad with a hole. The first pin's is square, so it can be told apart.
fn through(pin: usize, at: P, size: P, drill: f64) -> Pad {
    Pad {
        round: if pin == 1 {
            0.0
        } else {
            tidy(size[0].min(size[1]) / 2.0)
        },
        drill,
        ..flat(pin, at, size)
    }
}
/// A hole without copper.
fn bare(at: P, drill: f64) -> Pad {
    Pad {
        round: drill / 2.0,
        drill,
        bare: true,
        ..flat("", at, [drill, drill])
    }
}
/// The room a pad takes, turned as it is: left, bottom, right, top.
pub(super) fn bounds(p: &Pad) -> [f64; 4] {
    let (s, c) = p.turn.to_radians().sin_cos();
    let w = (p.size[0] * c).abs() + (p.size[1] * s).abs();
    let h = (p.size[0] * s).abs() + (p.size[1] * c).abs();
    [
        p.at[0] - w / 2.0,
        p.at[1] - h / 2.0,
        p.at[0] + w / 2.0,
        p.at[1] + h / 2.0,
    ]
}
/// What is left of a straight line, level or upright, clear of every pad.
fn clear(a: P, b: P, pads: &[Pad]) -> Vec<Vec<P>> {
    const GAP: f64 = 0.26;
    let i = usize::from(a[0] == b[0]);
    let mut left = vec![(a[i].min(b[i]), a[i].max(b[i]))];
    for r in pads.iter().map(bounds) {
        if a[1 - i] <= r[1 - i] - GAP || a[1 - i] >= r[3 - i] + GAP {
            continue;
        }
        let (lo, hi) = (r[i] - GAP, r[i + 2] + GAP);
        left = left
            .into_iter()
            .flat_map(|(s, e)| [(s, e.min(lo)), (s.max(hi), e)])
            // Empty pieces go at once, or they would double with every pad.
            .filter(|(s, e)| e - s > 0.15)
            .collect();
    }
    left.iter()
        .map(|&(s, e)| {
            let at = |v: f64| {
                let mut p = a;
                p[i] = v;
                p.map(tidy)
            };
            vec![at(s), at(e)]
        })
        .collect()
}
fn ring(at: P, r: f64) -> Vec<P> {
    (0..=32)
        .map(|k| {
            let (s, c) = (k as f64 * std::f64::consts::TAU / 32.0).sin_cos();
            [tidy(at[0] + r * c), tidy(at[1] + r * s)]
        })
        .collect()
}
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    None,
    /// A small arrow at the first pin.
    First,
    /// A bar beside the first pad: the cathode.
    Bar,
}
/// The whole footprint: the edge of the body where no pad is in the way, a
/// mark for the first pin, and the room round everything.
fn finish(pads: Vec<Pad>, body: [f64; 3], court: f64, mark: Mark) -> Footprint {
    let (x, y) = (body[0] / 2.0 + 0.11, body[1] / 2.0 + 0.11);
    let mut silk = vec![];
    for (a, b) in [
        ([-x, y], [x, y]),
        ([x, y], [x, -y]),
        ([x, -y], [-x, -y]),
        ([-x, -y], [-x, y]),
    ] {
        silk.extend(clear(a, b, &pads));
    }
    let mut room = [-x + 0.11, -y + 0.11, x - 0.11, y - 0.11];
    for r in pads.iter().map(bounds) {
        room = [
            room[0].min(r[0]),
            room[1].min(r[1]),
            room[2].max(r[2]),
            room[3].max(r[3]),
        ];
    }
    let one = pads.first().map(bounds).unwrap_or_default();
    match mark {
        Mark::None => {}
        Mark::First => {
            // Outside the pad, on the side away from the body.
            let mid = pads.first().map_or([0.0; 2], |p| p.at);
            let tip = if room[0] == one[0] || mid[0] < -body[0] / 2.0 {
                [one[0] - 0.3, mid[1]]
            } else if mid[1] > 0.0 && one[3] >= body[1] / 2.0 {
                [mid[0], one[3] + 0.3]
            } else {
                [-body[0] / 2.0 - 0.3, mid[1]]
            };
            let up = tip[1] > one[3];
            let back = |s: f64| {
                if up {
                    [tidy(tip[0] + 0.25 * s), tidy(tip[1] + 0.35)]
                } else {
                    [tidy(tip[0] - 0.35), tidy(tip[1] + 0.25 * s)]
                }
            };
            let tip = tip.map(tidy);
            silk.push(vec![tip, back(1.0), back(-1.0), tip]);
        }
        Mark::Bar => {
            let (l, h) = (one[0] - 0.26, one[3].max(body[1] / 2.0) + 0.26);
            silk.push(
                vec![[0.0, h], [l, h], [l, -h], [0.0, -h]]
                    .into_iter()
                    .map(|p| p.map(tidy))
                    .collect(),
            );
        }
    }
    let out = |v: f64| (v / 0.05 - 1e-6).ceil() * 0.05;
    let [l, b, r, t] = [
        -out(-room[0] + court),
        -out(-room[1] + court),
        out(room[2] + court),
        out(room[3] + court),
    ]
    .map(tidy);
    Footprint {
        name: String::new(),
        pads,
        silk,
        court: vec![[l, b], [r, b], [r, t], [l, t]],
        body,
    }
}

// ---------------------------------------------------------------- families

/// Two pads, one at each end.
fn pair(gap: f64, outer: f64, wide: f64) -> Vec<Pad> {
    let size = [(outer - gap) / 2.0, wide];
    let x = (outer + gap) / 4.0;
    vec![flat(1, [-x, 0.0], size), flat(2, [x, 0.0], size)]
}
fn chip(l: T, w: T, t: T, high: f64, mark: Mark) -> Footprint {
    let f = if l[1] < 1.2 { &SMALL_CHIP } else { &CHIP };
    let [z, g, x] = sum(f, l, t, w);
    let body = [(l[0] + l[1]) / 2.0, (w[0] + w[1]) / 2.0, high].map(tidy);
    finish(pair(g, z, x), body, f.court, mark)
}
/// Pads down the left side and up the right. `gone` are places left empty.
fn two_rows(n: usize, x: f64, size: P, pitch: f64, gone: &[usize]) -> Vec<Pad> {
    let side = n / 2;
    let mut pin = 0;
    (0..n)
        .filter(|k| !gone.contains(k))
        .map(|k| {
            pin += 1;
            let row = if k < side { k } else { n - 1 - k };
            let y = ((side - 1) as f64 / 2.0 - row as f64) * pitch;
            flat(pin, [if k < side { -x } else { x }, y], size)
        })
        .collect()
}
/// Pads round four sides, down the left first.
fn four_sides(n: usize, x: f64, size: P, pitch: f64) -> Vec<Pad> {
    let side = n / 4;
    (0..n)
        .map(|k| {
            let along = ((side - 1) as f64 / 2.0 - (k % side) as f64) * pitch;
            let (at, size) = match k / side {
                0 => ([-x, along], size),
                1 => ([-along, -x], [size[1], size[0]]),
                2 => ([x, -along], size),
                _ => ([along, x], [size[1], size[0]]),
            };
            flat(k + 1, at, size)
        })
        .collect()
}
/// Gull wings on two sides or four.
struct Wing {
    /// The names it goes by.
    names: &'static [&'static str],
    pins: usize,
    across: T,
    lead: T,
    wide: T,
    pitch: f64,
    body: [f64; 3],
    /// Reckoned as closely set although it is not quite: the gaps would be too small.
    fine: bool,
    gone: &'static [usize],
    source: &'static str,
}
impl Wing {
    fn make(&self) -> Footprint {
        let f = if self.fine || self.pitch <= 0.625 {
            &FINE_WING
        } else {
            &WING
        };
        let [z, g, w] = sum(f, self.across, self.lead, self.wide);
        let (x, size) = ((z + g) / 4.0, [(z - g) / 2.0, w]);
        let four = self.names[0].contains("QFP");
        let pads = if four {
            four_sides(self.pins, x, size, self.pitch)
        } else {
            two_rows(self.pins, x, size, self.pitch, self.gone)
        };
        finish(pads, self.body, f.court, Mark::First)
    }
}
#[allow(clippy::too_many_arguments)]
const fn wing(
    names: &'static [&'static str],
    pins: usize,
    across: T,
    lead: T,
    wide: T,
    pitch: f64,
    body: [f64; 3],
    source: &'static str,
) -> Wing {
    Wing {
        names,
        pins,
        across,
        lead,
        wide,
        pitch,
        body,
        fine: false,
        gone: &[],
        source,
    }
}
const fn fine(w: Wing) -> Wing {
    Wing { fine: true, ..w }
}
const fn without(gone: &'static [usize], w: Wing) -> Wing {
    Wing { gone, ..w }
}

const MO178: &str = "JEDEC MO-178, by KiCad";
const MS012: &str = "JEDEC MS-012, by KiCad";
const MS013: &str = "JEDEC MS-013, by KiCad";
const MO153: &str = "JEDEC MO-153, by KiCad";
const MO150: &str = "JEDEC MO-150, by KiCad";
const MO187: &str = "JEDEC MO-187F, by KiCad";
const MS026: &str = "JEDEC MS-026, by KiCad";
const SO: T = [0.31, 0.51];
const SO_LEAD: T = [0.4, 1.27];
const TS: T = [0.17, 0.3];
const LEAD: T = [0.45, 0.75];
const Q8: T = [0.3, 0.45];
const Q5: T = [0.17, 0.27];

#[rustfmt::skip]
const WINGS: &[Wing] = &[
    // SOT-23 has three leads in six places: the empty ones are 2, 4 and 6.
    without(&[1, 3, 5], wing(&["SOT-23"], 6, [2.1, 2.64], [0.4, 0.6], [0.3, 0.5], 0.95, [1.3, 2.9, 1.0], "JEDEC TO-236 AB, by KiCad")),
    without(&[4], wing(&["SOT-23-5"], 6, [2.8, 2.8], [0.3, 0.6], [0.3, 0.5], 0.95, [1.6, 2.9, 1.3], MO178)),
    wing(&["SOT-23-6"], 6, [2.8, 2.8], [0.3, 0.6], [0.3, 0.5], 0.95, [1.6, 2.9, 1.3], MO178),
    wing(&["SOIC-8"], 8, [5.8, 6.2], SO_LEAD, SO, 1.27, [3.9, 4.9, 1.75], MS012),
    wing(&["SOIC-14"], 14, [5.8, 6.2], SO_LEAD, SO, 1.27, [3.9, 8.65, 1.75], MS012),
    wing(&["SOIC-16"], 16, [5.8, 6.2], SO_LEAD, SO, 1.27, [3.9, 9.9, 1.75], MS012),
    wing(&["SOIC-16W"], 16, [9.97, 10.63], SO_LEAD, SO, 1.27, [7.5, 10.3, 2.65], MS013),
    wing(&["SOIC-20W", "SOIC-20"], 20, [9.97, 10.63], SO_LEAD, SO, 1.27, [7.5, 12.8, 2.65], MS013),
    wing(&["SOIC-28W", "SOIC-28"], 28, [9.97, 10.63], SO_LEAD, SO, 1.27, [7.5, 17.9, 2.65], MS013),
    wing(&["TSSOP-8"], 8, [6.4, 6.4], LEAD, TS, 0.65, [4.4, 3.0, 1.2], MO153),
    wing(&["TSSOP-14"], 14, [6.4, 6.4], LEAD, TS, 0.65, [4.4, 5.0, 1.2], MO153),
    wing(&["TSSOP-16"], 16, [6.4, 6.4], LEAD, TS, 0.65, [4.4, 5.0, 1.2], MO153),
    wing(&["TSSOP-20"], 20, [6.4, 6.4], LEAD, TS, 0.65, [4.4, 6.5, 1.2], MO153),
    wing(&["TSSOP-24"], 24, [6.4, 6.4], LEAD, TS, 0.65, [4.4, 7.8, 1.2], MO153),
    wing(&["TSSOP-28"], 28, [6.4, 6.4], LEAD, TS, 0.65, [4.4, 9.7, 1.2], MO153),
    fine(wing(&["SSOP-20"], 20, [7.4, 8.2], [0.55, 0.95], [0.22, 0.38], 0.65, [5.3, 7.2, 2.0], MO150)),
    fine(wing(&["SSOP-28"], 28, [7.4, 8.2], [0.55, 0.95], [0.22, 0.38], 0.65, [5.3, 10.2, 2.0], MO150)),
    fine(wing(&["MSOP-8"], 8, [4.65, 5.15], [0.4, 0.8], [0.22, 0.38], 0.65, [3.0, 3.0, 1.1], MO187)),
    wing(&["MSOP-10"], 10, [4.9, 4.9], [0.4, 0.8], [0.17, 0.33], 0.5, [3.0, 3.0, 1.1], MO187),
    wing(&["LQFP-32"], 32, [9.0, 9.0], LEAD, Q8, 0.8, [7.0, 7.0, 1.6], MS026),
    wing(&["TQFP-32"], 32, [9.0, 9.0], LEAD, Q8, 0.8, [7.0, 7.0, 1.2], MS026),
    wing(&["TQFP-44"], 44, [12.0, 12.0], LEAD, Q8, 0.8, [10.0, 10.0, 1.2], MS026),
    wing(&["LQFP-48"], 48, [9.0, 9.0], LEAD, Q5, 0.5, [7.0, 7.0, 1.6], MS026),
    wing(&["TQFP-48"], 48, [9.0, 9.0], LEAD, Q5, 0.5, [7.0, 7.0, 1.2], MS026),
    wing(&["LQFP-64"], 64, [11.8, 12.2], LEAD, Q5, 0.5, [10.0, 10.0, 1.6], "Analog Devices AD7606 datasheet, by KiCad"),
    wing(&["LQFP-100"], 100, [16.0, 16.0], LEAD, Q5, 0.5, [14.0, 14.0, 1.6], MS026),
    wing(&["TQFP-100"], 100, [16.0, 16.0], LEAD, Q5, 0.5, [14.0, 14.0, 1.2], MS026),
    wing(&["LQFP-144"], 144, [22.0, 22.0], LEAD, Q5, 0.5, [20.0, 20.0, 1.6], MS026),
];

/// A square QFN: across, lead length, lead width, pitch, the pad beneath and height.
struct Flat {
    pins: usize,
    across: T,
    lead: T,
    wide: T,
    pitch: f64,
    under: f64,
    high: f64,
    source: &'static str,
}
#[rustfmt::skip]
const FLATS: &[Flat] = &[
    Flat { pins: 16, across: [2.9, 3.1], lead: [0.3, 0.5], wide: [0.18, 0.3], pitch: 0.5, under: 1.7, high: 1.0, source: "ST TSV521 datasheet, 3 x 3 mm, by KiCad" },
    Flat { pins: 20, across: [4.0, 4.0], lead: [0.35, 0.55], wide: [0.18, 0.3], pitch: 0.5, under: 2.6, high: 0.8, source: "Microchip doc2535, page 164, 4 x 4 mm, by KiCad" },
    Flat { pins: 24, across: [4.0, 4.0], lead: [0.3, 0.5], wide: [0.2, 0.3], pitch: 0.5, under: 2.6, high: 0.9, source: "Microchip 00000049BQ, page 278, 4 x 4 mm, by KiCad" },
    Flat { pins: 28, across: [5.0, 5.0], lead: [0.35, 0.45], wide: [0.18, 0.3], pitch: 0.5, under: 3.35, high: 1.0, source: "Microchip 00000049BQ, page 283, 5 x 5 mm, by KiCad" },
    Flat { pins: 32, across: [4.9, 5.1], lead: [0.3, 0.5], wide: [0.18, 0.3], pitch: 0.5, under: 3.1, high: 1.0, source: "Microchip 8008S, page 20, 5 x 5 mm, by KiCad" },
    Flat { pins: 48, across: [6.9, 7.1], lead: [0.3, 0.5], wide: [0.2, 0.3], pitch: 0.5, under: 5.6, high: 0.6, source: "ST STM32F042K6 datasheet, page 94, 7 x 7 mm, by KiCad" },
    Flat { pins: 56, across: [6.9, 7.1], lead: [0.3, 0.5], wide: [0.13, 0.23], pitch: 0.4, under: 3.2, high: 0.9, source: "Raspberry Pi RP2040 datasheet, 7 x 7 mm, by KiCad" },
    Flat { pins: 64, across: [9.0, 9.0], lead: [0.3, 0.5], wide: [0.2, 0.3], pitch: 0.5, under: 5.4, high: 0.9, source: "Microchip 70593d, 9 x 9 mm, by KiCad" },
];
fn no_lead(q: &Flat) -> Footprint {
    let [z, g, w] = sum(&FLAT, q.across, q.lead, q.wide);
    // At least 0.2 mm from the pad beneath.
    let g = g.max(q.under + 0.4);
    let mut pads = four_sides(q.pins, (z + g) / 4.0, [(z - g) / 2.0, w], q.pitch);
    let mut under = flat(q.pins + 1, [0.0; 2], [q.under; 2]);
    under.round = 0.0;
    pads.push(under);
    let side = (q.across[0] + q.across[1]) / 2.0;
    finish(pads, [side, side, q.high], FLAT.court, Mark::First)
}

/// Balls in a full square: how many a side, the body, pitch, ball and height.
/// The pad is 0.8 of a ball that melts flat (IPC-7352, table 3-11, by KiCad).
#[rustfmt::skip]
const BALLS: &[(usize, f64, f64, f64, f64, &str)] = &[
    (10, 8.0, 0.8, 0.4, 1.1, "ST STM32F746 datasheet, page 199, by KiCad"),
    (12, 10.0, 0.8, 0.4, 1.7, "ST STM32F103xE datasheet, page 114, by KiCad"),
    (14, 15.0, 1.0, 0.5, 1.7, "Microchip VMDS-10502, page 99, by KiCad; the height is a usual one"),
    (16, 13.0, 0.8, 0.4, 1.04, "Efinix Trion packaging guide, by KiCad"),
];
fn balls(n: usize, body: f64, pitch: f64, ball: f64, high: f64) -> Footprint {
    // Rows by letter, without those easily misread (JEDEC).
    const ROWS: &[u8] = b"ABCDEFGHJKLMNPRTUVWY";
    let mid = (n - 1) as f64 / 2.0;
    let pads = (0..n * n)
        .map(|k| {
            let (row, col) = (k / n, k % n);
            let at = [(col as f64 - mid) * pitch, (mid - row as f64) * pitch];
            let name = format!("{}{}", ROWS[row] as char, col + 1);
            Pad {
                round: tidy(ball * 0.4),
                ..flat(name, at, [ball * 0.8; 2])
            }
        })
        .collect();
    finish(pads, [body, body, high], 1.0, Mark::First)
}

/// Legs in two rows. A leg is at most 0.56 mm across its flat, so the hole is
/// 0.8 (IPC-2222, level B: 0.25 more than the leg).
fn dip(n: usize, wide: bool) -> Footprint {
    let row = if wide { 15.24 } else { 7.62 };
    let side = n / 2;
    let pads = (0..n)
        .map(|k| {
            let down = if k < side { k } else { n - 1 - k };
            let x = if k < side { -row / 2.0 } else { row / 2.0 };
            let y = ((side - 1) as f64 / 2.0 - down as f64) * 2.54;
            through(k + 1, [x, y], [1.6, 1.6], 0.8)
        })
        .collect();
    let body = [
        if wide { 13.8 } else { 6.35 },
        tidy(side as f64 * 2.54 - 0.89),
        if wide { 4.8 } else { 3.7 },
    ];
    finish(pads, body, 0.25, Mark::First)
}
/// Legs or posts in one line along x, `up` from the middle of the body.
fn line(
    n: usize,
    pitch: f64,
    up: f64,
    size: P,
    drill: f64,
    body: [f64; 3],
    mark: Mark,
) -> Footprint {
    let pads = (0..n)
        .map(|k| {
            let x = (k as f64 - (n - 1) as f64 / 2.0) * pitch;
            through(k + 1, [x, up], size, drill)
        })
        .collect();
    finish(pads, body, 0.25, mark)
}
/// Posts 0.64 mm square, 0.91 across the corners, in a 1 mm hole. Pin 1 is at
/// the top; with two columns the odd ones are on the left.
fn header(cols: usize, rows: usize) -> Footprint {
    let pads = (0..cols * rows)
        .map(|k| {
            let x = ((k % cols) as f64 - (cols - 1) as f64 / 2.0) * 2.54;
            let y = ((rows - 1) as f64 / 2.0 - (k / cols) as f64) * 2.54;
            through(k + 1, [x, y], [1.7, 1.7], 1.0)
        })
        .collect();
    let body = [cols as f64 * 2.54, rows as f64 * 2.54, 8.54].map(tidy);
    finish(pads, body, 0.25, Mark::First)
}
/// An oval hole in an oval pad.
fn slot(pin: &str, at: P, size: P, hole: P) -> Pad {
    Pad {
        round: size[0].min(size[1]) / 2.0,
        drill: hole[0].min(hole[1]),
        slot: hole,
        ..flat(pin, at, size)
    }
}

/// The USB4105 by GCT: sixteen contacts on twelve pads, those of A1 and B12,
/// A4 and B9, A9 and B4, and A12 and B1 shared and named after the A side.
fn usb_c() -> Footprint {
    let mut pads: Vec<Pad> = [
        ("A1", -3.2),
        ("A4", -2.4),
        ("A5", -1.25),
        ("A6", -0.25),
        ("A7", 0.25),
        ("A8", 1.25),
        ("A9", 2.4),
        ("A12", 3.2),
        ("B5", 1.75),
        ("B6", 0.75),
        ("B7", -0.75),
        ("B8", -1.75),
    ]
    .iter()
    .map(|&(p, x): &(&str, f64)| {
        let w = if x.abs() > 2.0 { 0.6 } else { 0.3 };
        flat(p, [x, 3.68], [w, 1.15])
    })
    .collect();
    // The body is 7.35 deep; the drawing has the front stakes 2.6 from its open edge.
    for x in [-4.32, 4.32] {
        pads.push(slot("SH", [x, 3.105], [1.0, 2.1], [0.6, 1.7]));
        pads.push(slot("SH", [x, -1.075], [1.0, 1.8], [0.6, 1.4]));
    }
    pads.push(bare([-2.89, 2.605], 0.65));
    pads.push(bare([2.89, 2.605], 0.65));
    finish(pads, [8.94, 7.35, 3.31], 0.25, Mark::None)
}
/// The PJ-102AH by Same Sky: 1 is the centre pin, 2 the spring, 3 the switch.
fn barrel_jack() -> Footprint {
    let hole = |pin: &str, at: P, hole: P| Pad {
        round: 1.3,
        ..slot(pin, at, [2.6, 2.6], hole)
    };
    finish(
        vec![
            hole("1", [0.0, 6.5], [1.6, 1.0]),
            hole("2", [0.0, 0.5], [1.6, 1.0]),
            hole("3", [4.7, 3.5], [1.0, 1.6]),
        ],
        [9.0, 14.4, 11.0],
        0.25,
        Mark::None,
    )
}
/// Down the left, along the bottom and up the right, with nine small pads
/// under the middle. All three have 1.5 x 0.9 pads, 17.5 mm between columns.
#[allow(clippy::too_many_arguments)]
fn module(
    side: usize,
    foot: usize,
    top: f64,
    pitch: f64,
    tall: f64,
    under: P,
    small: f64,
    apart: f64,
) -> Footprint {
    let mut pads = vec![];
    let mut add = |at: P, size: P| {
        pads.push(Pad {
            round: 0.0,
            ..flat(pads.len() + 1, at, size)
        });
    };
    for k in 0..side {
        add([-8.75, top - k as f64 * pitch], [1.5, 0.9]);
    }
    for k in 0..foot {
        let x = (k as f64 - (foot as f64 - 1.0) / 2.0) * 1.27;
        add([x, 0.25 - tall / 2.0], [0.9, 1.5]);
    }
    for k in (0..side).rev() {
        add([8.75, top - k as f64 * pitch], [1.5, 0.9]);
    }
    let last = 2 * side + foot + 1;
    for k in 0..9 {
        let off = |i: usize| (i as f64 - 1.0) * apart;
        pads.push(Pad {
            round: 0.0,
            ..flat(
                last,
                [under[0] + off(k % 3), under[1] + off(k / 3)],
                [small; 2],
            )
        });
    }
    finish(pads, [18.0, tall, 3.2], 0.25, Mark::First)
}

// ---------------------------------------------------------------- by name

/// The name without case, spaces and dashes.
pub(super) fn plain(name: &str) -> String {
    let skip = |c: &char| !c.is_whitespace() && !"-_".contains(*c);
    name.to_lowercase()
        .replace('×', "x")
        .chars()
        .filter(skip)
        .collect()
}

const SM782: &str = "IPC-SM-782, page 72, by KiCad";
/// Chips: length, width, how far the ends are capped, height.
#[rustfmt::skip]
const CHIPS: &[(&str, T, T, T, f64, &str)] = &[
    ("0201", [0.55, 0.65], [0.25, 0.35], [0.1, 0.2], 0.26, "Vishay CRCW0201 datasheet, by KiCad"),
    ("0402", [1.0, 1.1], [0.48, 0.6], [0.1, 0.3], 0.4, SM782),
    ("0603", [1.5, 1.7], [0.7, 0.95], [0.15, 0.4], 0.55, SM782),
    ("0805", [1.85, 2.15], [1.1, 1.4], [0.15, 0.65], 0.6, SM782),
    ("1206", [3.05, 3.35], [1.45, 1.75], [0.25, 0.75], 0.65, SM782),
    ("1210", [3.05, 3.35], [2.34, 2.64], [0.25, 0.75], 0.65, SM782),
    ("1812", [4.3, 4.7], [3.0, 3.4], [0.3, 0.7], 0.65, "Panasonic ERJ datasheet, by KiCad"),
    ("2010", [4.85, 5.15], [2.35, 2.65], [0.35, 0.85], 0.65, SM782),
    ("2512", [6.15, 6.45], [3.05, 3.35], [0.35, 0.85], 0.65, SM782),
];
const DIODES: &str = "Suggested pad layout, Diodes Incorporated";

/// Every name, those of a family with a number once for each usual size.
pub(super) fn names() -> Vec<String> {
    let mut out: Vec<String> = CHIPS.iter().map(|c| c.0.to_string()).collect();
    let more =
        |out: &mut Vec<String>, list: &[&str]| out.extend(list.iter().map(|s| s.to_string()));
    #[rustfmt::skip]
    more(&mut out, &["LED 0603", "LED 0805", "LED 1206", "LED 5050", "SOD-123", "SOD-323", "SMA", "SMB", "SOT-89", "SOT-223", "TO-252"]);
    out.extend(WINGS.iter().map(|w| w.names[0].to_string()));
    out.extend(FLATS.iter().map(|q| format!("QFN-{}", q.pins)));
    out.extend(BALLS.iter().map(|b| format!("BGA-{}", b.0 * b.0)));
    out.extend([4, 6, 8, 14, 16, 18, 20, 24, 28, 40].map(|n| format!("DIP-{n}")));
    #[rustfmt::skip]
    more(&mut out, &[
        "DIP-24W", "DIP-28W", "TO-92", "TO-220", "Axial resistor", "DO-35", "DO-41",
        "Radial 5 mm", "Radial 6.3 mm", "Radial 8 mm", "Radial 10 mm", "Disc capacitor", "LED 3 mm", "LED 5 mm",
        "HC-49", "Crystal 3225", "Crystal 3215", "Button 6 mm", "CR2032 holder", "USB-C", "Barrel jack",
    ]);
    out.extend((1..=10).map(|n| format!("Header 1x{n}")));
    out.extend([2, 3, 4, 5, 8, 10, 13, 20].map(|n| format!("Header 2x{n}")));
    for (s, most) in [
        ("JST PH", 8),
        ("JST XH", 8),
        ("JST SH", 6),
        ("Screw terminal", 6),
    ] {
        out.extend((2..=most).map(|n| format!("{s} {n}")));
    }
    #[rustfmt::skip]
    more(&mut out, &["Mounting hole M2", "Mounting hole M2.5", "Mounting hole M3", "Mounting hole M4", "ESP32-WROOM-32E", "ESP32-S3-WROOM-1", "ESP32-C3-WROOM-02", "Raspberry Pi Pico"]);
    out
}

/// The footprint and where its sizes are from.
pub(super) fn find(name: &str) -> Option<(Footprint, String)> {
    let key = plain(name);
    let (label, mut f, source) = make(&key)?;
    f.name = label;
    Some((f, source))
}
fn make(key: &str) -> Option<(String, Footprint, String)> {
    let done =
        |label: &str, f: Footprint, source: &str| Some((label.to_string(), f, source.to_string()));
    if let Some(c) = CHIPS.iter().find(|c| c.0 == key) {
        return done(c.0, chip(c.1, c.2, c.3, c.4, Mark::None), c.5);
    }
    if let Some(c) = CHIPS.iter().find(|c| key == format!("led{}", c.0)) {
        return done(
            &format!("LED {}", c.0),
            chip(c.1, c.2, c.3, c.4, Mark::Bar),
            c.5,
        );
    }
    if let Some((w, n)) =
        (WINGS.iter()).find_map(|w| Some((w, w.names.iter().find(|n| plain(n) == key)?)))
    {
        return done(n, w.make(), w.source);
    }
    let number = |head: &str| -> Option<usize> {
        let rest = key.strip_prefix(head)?;
        rest.parse().ok().filter(|_| !rest.starts_with(['0', '+']))
    };
    if let Some(q) = number("qfn").and_then(|n| FLATS.iter().find(|q| q.pins == n)) {
        return done(&format!("QFN-{}", q.pins), no_lead(q), q.source);
    }
    if let Some(b) = number("bga").and_then(|n| BALLS.iter().find(|b| b.0 * b.0 == n)) {
        return done(
            &format!("BGA-{}", b.0 * b.0),
            balls(b.0, b.1, b.2, b.3, b.4),
            b.5,
        );
    }
    // 300 mil up to 28 legs and 600 from 32, unless "W" asks for the wide one.
    let (legs, wide) = key.strip_suffix('w').map_or((key, false), |k| (k, true));
    if let Some(n) = legs
        .strip_prefix("dip")
        .and_then(|n| n.parse::<usize>().ok())
        && n % 2 == 0
        && (4..=64).contains(&n)
        && (!wide || n >= 24)
    {
        let label = format!("DIP-{n}{}", if wide && n < 32 { "W" } else { "" });
        let source = "JEDEC MS-001 and MS-011, by KiCad; the length is reckoned from the legs";
        return done(&label, dip(n, wide || n >= 32), source);
    }
    if let Some((c, r)) = key.strip_prefix("header").and_then(|k| k.split_once('x')) {
        let (c, r) = (c.parse::<usize>().ok()?, r.parse::<usize>().ok()?);
        if !(1..=2).contains(&c) || !(1..=40).contains(&r) {
            return None;
        }
        return done(
            &format!("Header {c}x{r}"),
            header(c, r),
            "0.64 mm square posts 2.54 mm apart; pads and holes as KiCad's",
        );
    }
    let count =
        |head: &str, least: usize, most: usize| number(head).filter(|n| (least..=most).contains(n));
    if let Some(n) = count("jstph", 2, 16) {
        let body = [n as f64 * 2.0 + 1.9, 4.5, 6.0].map(tidy);
        let f = line(n, 2.0, 0.55, [1.2, 1.75], 0.75, body, Mark::First);
        return done(&format!("JST PH {n}"), f, "JST ePH.pdf, B2B-PH-K, by KiCad");
    }
    if let Some(n) = count("jstxh", 2, 16) {
        let body = [n as f64 * 2.5 + 2.4, 5.75, 7.0].map(tidy);
        let f = line(n, 2.5, 0.525, [1.7, 1.95], 0.95, body, Mark::First);
        return done(&format!("JST XH {n}"), f, "JST eXH.pdf, B2B-XH-A, by KiCad");
    }
    if let Some(n) = count("jstsh", 2, 15) {
        let half = (n - 1) as f64 / 2.0;
        let mut pads: Vec<Pad> = (0..n)
            .map(|k| flat(k + 1, [k as f64 - half, 2.0], [0.6, 1.55]))
            .collect();
        pads.push(flat("MP", [-half - 1.3, -1.875], [1.2, 1.8]));
        pads.push(flat("MP", [half + 1.3, -1.875], [1.2, 1.8]));
        let f = finish(pads, [n as f64 + 2.0, 4.25, 2.95], 0.25, Mark::First);
        return done(
            &format!("JST SH {n}"),
            f,
            "JST eSH.pdf, SM02B-SRSS-TB, by KiCad",
        );
    }
    if let Some(n) = count("screwterminal", 2, 16) {
        let body = [tidy(n as f64 * 5.08), 9.8, 13.8];
        let f = line(n, 5.08, -0.3, [2.6, 2.6], 1.3, body, Mark::First);
        return done(
            &format!("Screw terminal {n}"),
            f,
            "Phoenix Contact MKDS 1,5/2-5,08, by KiCad; the height is a usual one",
        );
    }
    let two = |x: f64, size: f64, drill: f64| {
        vec![
            through(1, [-x, 0.0], [size; 2], drill),
            through(2, [x, 0.0], [size; 2], drill),
        ]
    };
    let two_flat = |outer: f64, long: f64, wide: f64| pair(outer - 2.0 * long, outer, wide);
    // Cans and bulbs are round: the ring takes the place of the square.
    let round = |lead: f64, pad: f64, drill: f64, d: f64, high: f64, mark: bool| {
        let mut f = finish(two(lead / 2.0, pad, drill), [d, d, high], 0.25, Mark::None);
        f.silk = vec![ring([0.0; 2], d / 2.0 + 0.11)];
        if mark {
            let x = -d / 2.0 - 0.9;
            f.silk
                .push(vec![[tidy(x - 0.4), 1.2], [tidy(x + 0.4), 1.2]]);
            f.silk.push(vec![[tidy(x), 0.8], [tidy(x), 1.6]]);
        }
        f
    };
    const RADIAL: &str = "Usual leaded sizes, as KiCad has them";
    Some(match key {
        "sod123" => {
            return done(
                "SOD-123",
                finish(
                    two_flat(4.05, 0.9, 0.95),
                    [2.65, 1.55, 1.35],
                    0.25,
                    Mark::Bar,
                ),
                DIODES,
            );
        }
        "sod323" => {
            return done(
                "SOD-323",
                finish(two_flat(2.7, 0.59, 0.45), [1.7, 1.3, 1.1], 0.25, Mark::Bar),
                DIODES,
            );
        }
        "sma" | "do214ac" => {
            return done(
                "SMA",
                finish(two_flat(6.5, 2.5, 1.7), [4.3, 2.6, 2.4], 0.25, Mark::Bar),
                DIODES,
            );
        }
        "smb" | "do214aa" => {
            return done(
                "SMB",
                finish(two_flat(6.8, 2.5, 2.3), [4.32, 3.62, 2.5], 0.25, Mark::Bar),
                DIODES,
            );
        }
        "sot89" => {
            // The middle pad runs under the tab. Turned so that the legs are on the left.
            let pads = vec![
                flat(1, [-1.95, 1.5], [1.3, 0.9]),
                flat(2, [-0.35, 0.0], [4.5, 0.9]),
                flat(3, [-1.95, -1.5], [1.3, 0.9]),
            ];
            return done(
                "SOT-89",
                finish(pads, [2.5, 4.5, 1.6], 0.25, Mark::First),
                "Microchip C04-029C, by KiCad; the middle pad drawn as a plain bar",
            );
        }
        "sot223" => {
            // Pin 4 is the tab, which is joined to pin 2 inside: it is named 2 here.
            let leg = |pin, y| flat(pin, [-2.9, y], [2.15, 0.95]);
            let pads = vec![
                leg(1, 2.3),
                leg(2, 0.0),
                leg(3, -2.3),
                flat(2, [2.9, 0.0], [2.15, 3.25]),
            ];
            return done(
                "SOT-223",
                finish(pads, [3.5, 6.5, 1.8], 0.25, Mark::First),
                "Land pattern of TI's DCY0004A, drawing 4214843",
            );
        }
        "to252" | "dpak" => {
            let pads = vec![
                flat(1, [-5.04, 2.28], [2.2, 1.2]),
                flat(3, [-5.04, -2.28], [2.2, 1.2]),
                flat(2, [1.26, 0.0], [6.4, 5.8]),
            ];
            return done(
                "TO-252",
                finish(pads, [6.2, 6.5, 2.3], 0.25, Mark::First),
                "Infineon PG-TO252-3, by KiCad; the tab is pin 2",
            );
        }
        "to92" => {
            return done(
                "TO-92",
                line(
                    3,
                    1.27,
                    -0.36,
                    [1.05, 1.5],
                    0.75,
                    [4.6, 3.7, 5.2],
                    Mark::First,
                ),
                "NXP SOT54, legs straight, by KiCad",
            );
        }
        "to220" => {
            return done(
                "TO-220",
                line(
                    3,
                    2.54,
                    -0.95,
                    [1.905, 2.0],
                    1.1,
                    [10.0, 4.4, 19.0],
                    Mark::First,
                ),
                "Vishay 66542, standing, by KiCad; the height is a usual one",
            );
        }
        "axialresistor" | "axial" => {
            return done(
                "Axial resistor",
                finish(two(5.08, 1.6, 0.8), [6.3, 2.5, 2.5], 0.25, Mark::None),
                "DIN 0207, a quarter watt, legs 10.16 mm apart, by KiCad",
            );
        }
        "do35" => {
            return done(
                "DO-35",
                finish(two(3.81, 1.6, 0.8), [4.0, 2.0, 2.0], 0.25, Mark::Bar),
                "Diodes Incorporated DO-35, legs 7.62 mm apart, by KiCad",
            );
        }
        "do41" => {
            return done(
                "DO-41",
                finish(two(5.08, 2.2, 1.1), [5.2, 2.7, 2.7], 0.25, Mark::Bar),
                "Diodes Incorporated DO-41, legs 10.16 mm apart, by KiCad",
            );
        }
        "radial5mm" => return done("Radial 5 mm", round(2.0, 1.6, 0.8, 5.0, 11.0, true), RADIAL),
        "radial6.3mm" => {
            return done(
                "Radial 6.3 mm",
                round(2.5, 1.6, 0.8, 6.3, 11.0, true),
                RADIAL,
            );
        }
        "radial8mm" => return done("Radial 8 mm", round(3.5, 1.6, 0.8, 8.0, 12.0, true), RADIAL),
        "radial10mm" => {
            return done(
                "Radial 10 mm",
                round(5.0, 2.0, 1.0, 10.0, 16.0, true),
                RADIAL,
            );
        }
        "disccapacitor" | "disc" => {
            return done(
                "Disc capacitor",
                finish(two(2.5, 1.6, 0.8), [5.0, 2.5, 5.0], 0.25, Mark::None),
                "Legs 5 mm apart; a usual size, as KiCad has it",
            );
        }
        "led3mm" => return done("LED 3 mm", round(2.54, 1.8, 0.9, 3.4, 5.3, false), RADIAL),
        "led5mm" => return done("LED 5 mm", round(2.54, 1.8, 0.9, 5.4, 8.7, false), RADIAL),
        "led5050" | "ws2812b" => {
            let pads = [[-2.45, 1.65], [-2.45, -1.65], [2.45, -1.65], [2.45, 1.65]];
            let pads = pads
                .iter()
                .enumerate()
                .map(|(k, &at)| flat(k + 1, at, [1.5, 0.9]))
                .collect();
            return done(
                "LED 5050",
                finish(pads, [5.0, 5.0, 1.6], 0.25, Mark::First),
                "Worldsemi WS2812B datasheet, page 2; the height is a usual one",
            );
        }
        "hc49" => {
            return done(
                "HC-49",
                finish(two(2.44, 1.5, 0.8), [11.05, 4.65, 3.5], 0.25, Mark::None),
                "HC-49/4H, by KiCad",
            );
        }
        "crystal3225" => {
            let pads = [[-1.1, -0.85], [1.1, -0.85], [1.1, 0.85], [-1.1, 0.85]];
            let pads = pads
                .iter()
                .enumerate()
                .map(|(k, &at)| flat(k + 1, at, [1.4, 1.2]))
                .collect();
            return done(
                "Crystal 3225",
                finish(pads, [3.2, 2.5, 0.7], 0.25, Mark::First),
                "TXC 7M datasheet, page 2",
            );
        }
        "crystal3215" => {
            return done(
                "Crystal 3215",
                finish(two_flat(3.5, 1.0, 1.8), [3.2, 1.5, 0.9], 0.25, Mark::None),
                "Epson FC-135, by KiCad",
            );
        }
        "button6mm" => {
            // The two legs on one side are joined, so 1 and 2 are each there twice.
            let pads = [
                (1, -3.25, 2.25),
                (1, 3.25, 2.25),
                (2, -3.25, -2.25),
                (2, 3.25, -2.25),
            ];
            let pads = pads
                .iter()
                .map(|&(p, x, y)| Pad {
                    round: 1.0,
                    ..through(p, [x, y], [2.0, 2.0], 1.1)
                })
                .collect();
            return done(
                "Button 6 mm",
                finish(pads, [6.0, 6.0, 4.3], 0.25, Mark::None),
                "Usual 6 mm push button, as KiCad has it",
            );
        }
        "cr2032holder" | "cr2032" => {
            let mut under = flat(2, [0.0; 2], [10.0; 2]);
            under.round = 5.0;
            let side = |x| flat(1, [x, 0.0], [1.27, 5.08]);
            return done(
                "CR2032 holder",
                finish(
                    vec![side(-10.985), side(10.985), under],
                    [23.1, 16.1, 4.1],
                    0.25,
                    Mark::None,
                ),
                "Keystone 3034, catalogue page 9: 1 is plus, 2 the pad the cell rests on",
            );
        }
        "usbc" => {
            return done(
                "USB-C",
                usb_c(),
                "GCT USB4105 drawing, revision B4; the opening looks down",
            );
        }
        "barreljack" => {
            return done(
                "Barrel jack",
                barrel_jack(),
                "Same Sky PJ-102AH datasheet, page 2; pads 2.6 mm; the opening looks down",
            );
        }
        "esp32wroom32e" => {
            return done(
                "ESP32-WROOM-32E",
                module(14, 10, 5.26, 1.27, 25.5, [-1.5, -2.46], 0.9, 1.4),
                "Espressif datasheet v2.1, figure 13",
            );
        }
        "esp32s3wroom1" => {
            return done(
                "ESP32-S3-WROOM-1",
                module(14, 12, 5.26, 1.27, 25.5, [-1.5, -2.46], 0.9, 1.4),
                "Espressif datasheet v1.8, figure 11-1",
            );
        }
        "esp32c3wroom02" => {
            return done(
                "ESP32-C3-WROOM-02",
                module(9, 0, 2.9, 1.5, 20.0, [0.96, -3.3], 0.7, 1.1),
                "Espressif datasheet v1.7, figure 11-1",
            );
        }
        "raspberrypipico" | "pico" => {
            let mut f = dip(40, true);
            for p in &mut f.pads {
                p.at[0] = 8.89 * p.at[0].signum();
                p.drill = 1.0;
            }
            let pads = f.pads;
            return done(
                "Raspberry Pi Pico",
                finish(pads, [21.0, 51.0, 3.9], 0.25, Mark::First),
                "Raspberry Pi Pico datasheet, on pins, rows 17.78 mm apart; the height is a usual one",
            );
        }
        _ => {
            // The holes are the middle size of ISO 273 for M3 and M4, fine for M2 and M2.5, as KiCad's.
            let (label, d, head) = match key.strip_prefix("mountinghole")? {
                "m2" => ("M2", 2.2, 3.8),
                "m2.5" => ("M2.5", 2.7, 4.5),
                "m3" => ("M3", 3.2, 5.5),
                "m4" => ("M4", 4.3, 7.0),
                _ => return None,
            };
            let mut f = finish(vec![bare([0.0; 2], d)], [head, head, 0.0], 0.25, Mark::None);
            f.silk = vec![];
            (
                format!("Mounting hole {label}"),
                f,
                "Hole for the screw, and room for its head (ISO 4762)".into(),
            )
        }
    })
}
