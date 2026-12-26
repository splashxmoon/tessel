//! Symbols: how each kind of component is drawn on the diagram.
//!
//! Pin names are the ones the simulator reads: A and K, B, C and E, G, D and
//! S, IN+, IN-, OUT, V+ and V-, VIN, GND and VOUT. Two-legged parts lie along
//! x with pin 1 on the left. Pin ends sit on the 2.54 mm grid.
use super::lands::plain;
use super::{P, PinKind, Symbol, SymbolPin};
use PinKind::*;

/// One step of the grid.
const G: f64 = 2.54;

fn pin(number: impl ToString, name: &str, x: f64, y: f64, turn: f64, does: PinKind) -> SymbolPin {
    SymbolPin {
        pin: number.to_string(),
        name: name.into(),
        at: [x * G, y * G],
        turn,
        does,
    }
}
fn arc(at: P, r: f64, from: f64, to: f64) -> Vec<P> {
    (0..=12)
        .map(|k| {
            let (s, c) = (from + (to - from) * k as f64 / 12.0)
                .to_radians()
                .sin_cos();
            [at[0] + r * c, at[1] + r * s].map(|v| (v * 1e3).round() / 1e3)
        })
        .collect()
}
/// An arrow head with its tip at `b`, coming from `a`.
fn arrow(a: P, b: P, size: f64) -> Vec<P> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dy);
    let (x, y) = (dx / l * size, dy / l * size);
    let wing =
        |s: f64| [b[0] - x - s * y * 0.5, b[1] - y + s * x * 0.5].map(|v| (v * 1e3).round() / 1e3);
    vec![b, wing(1.0), wing(-1.0), b]
}
fn boxed(l: f64, b: f64, r: f64, t: f64) -> Vec<P> {
    vec![[l, b], [r, b], [r, t], [l, t], [l, b]]
}

#[derive(Default)]
struct Draw {
    pins: Vec<SymbolPin>,
    lines: Vec<Vec<P>>,
    circles: Vec<(P, f64)>,
}
/// Two legs, ending `gap` from the middle on each side.
fn legs(names: [&str; 2], gap: f64) -> Draw {
    Draw {
        pins: vec![
            pin(1, names[0], -2.0, 0.0, 180.0, Passive),
            pin(2, names[1], 2.0, 0.0, 0.0, Passive),
        ],
        lines: vec![
            vec![[-2.0 * G, 0.0], [-gap, 0.0]],
            vec![[gap, 0.0], [2.0 * G, 0.0]],
        ],
        circles: vec![],
    }
}
impl Draw {
    fn with(mut self, lines: impl IntoIterator<Item = Vec<P>>) -> Draw {
        self.lines.extend(lines);
        self
    }
}
/// The cathode is pin 1, on the left, as the bar on the board has it.
fn diode(bar: Vec<P>) -> Draw {
    let tip = vec![[-1.27, 0.0], [1.27, 1.27], [1.27, -1.27], [-1.27, 0.0]];
    legs(["K", "A"], 1.27).with([tip, bar])
}
/// `order` are the numbers of base, collector and emitter.
fn bipolar(p: bool, order: [u8; 3]) -> Draw {
    let up = if p { -1.0 } else { 1.0 };
    let (c, e) = ([G, up * 1.9], [G, -up * 1.9]);
    let out = [0.0, -up * 0.6];
    let mut d = Draw {
        pins: vec![
            pin(order[0], "B", -2.0, 0.0, 180.0, Input),
            pin(order[1], "C", 1.0, 2.0 * up, 90.0 * up, Passive),
            pin(order[2], "E", 1.0, -2.0 * up, -90.0 * up, Passive),
        ],
        lines: vec![
            vec![[-2.0 * G, 0.0], [0.0, 0.0]],
            vec![[0.0, 1.6], [0.0, -1.6]],
            vec![[0.0, up * 0.6], c, [G, up * 2.0 * G]],
            vec![out, e, [G, -up * 2.0 * G]],
        ],
        circles: vec![([1.0, 0.0], 2.8)],
    };
    d.lines.push(if p {
        arrow(e, [0.5, out[1] - (out[1] - e[1]) * 0.5 / G], 1.0)
    } else {
        arrow(out, [2.0, out[1] + (e[1] - out[1]) * 2.0 / G], 1.0)
    });
    tidy_turns(d)
}
fn tidy_turns(mut d: Draw) -> Draw {
    for p in &mut d.pins {
        p.turn = p.turn.rem_euclid(360.0);
    }
    d
}
/// `order` are the numbers of gate, drain and source.
fn mosfet(p: bool, order: [u8; 3]) -> Draw {
    let up = if p { -1.0 } else { 1.0 };
    let bar = |y: f64| vec![[0.0, y + 0.5], [0.0, y - 0.5]];
    let mut d = Draw {
        pins: vec![
            pin(order[0], "G", -2.0, 0.0, 180.0, Input),
            pin(order[1], "D", 1.0, 2.0 * up, 90.0 * up, Passive),
            pin(order[2], "S", 1.0, -2.0 * up, -90.0 * up, Passive),
        ],
        lines: vec![
            vec![[-2.0 * G, 0.0], [-0.6, 0.0]],
            vec![[-0.6, 1.6], [-0.6, -1.6]],
            bar(1.5),
            bar(0.0),
            bar(-1.5),
            vec![[0.0, up * 1.5], [G, up * 1.5], [G, up * 2.0 * G]],
            vec![[0.0, -up * 1.5], [G, -up * 1.5], [G, -up * 2.0 * G]],
            vec![[0.0, 0.0], [G, 0.0], [G, -up * 1.5]],
        ],
        circles: vec![([0.9, 0.0], 2.9)],
    };
    d.lines.push(if p {
        arrow([0.0, 0.0], [1.6, 0.0], 1.0)
    } else {
        arrow([G, 0.0], [0.2, 0.0], 1.0)
    });
    tidy_turns(d)
}
fn amplifier() -> Draw {
    let sign = |x: f64, y: f64, plus: bool| {
        let mut l = vec![vec![[x - 0.6, y], [x + 0.6, y]]];
        if plus {
            l.push(vec![[x, y - 0.6], [x, y + 0.6]]);
        }
        l
    };
    let s = 2.0 * G;
    Draw {
        // The order most makers give a single one in SOT-23-5.
        pins: vec![
            pin(1, "OUT", 3.0, 0.0, 0.0, Output),
            pin(2, "V-", 0.0, -3.0, 270.0, PowerIn),
            pin(3, "IN+", -3.0, 1.0, 180.0, Input),
            pin(4, "IN-", -3.0, -1.0, 180.0, Input),
            pin(5, "V+", 0.0, 3.0, 90.0, PowerIn),
        ],
        lines: vec![
            vec![[-s, s], [s, 0.0], [-s, -s], [-s, s]],
            vec![[-3.0 * G, G], [-s, G]],
            vec![[-3.0 * G, -G], [-s, -G]],
            vec![[s, 0.0], [3.0 * G, 0.0]],
            vec![[0.0, G], [0.0, 3.0 * G]],
            vec![[0.0, -G], [0.0, -3.0 * G]],
        ],
        circles: vec![],
    }
    .with(sign(-3.8, G, true))
    .with(sign(-3.8, -G, false))
}
/// Input on the left, output on the right, the rest below. Numbers in that
/// order; `third` is the name of the pin below.
fn regulator(order: [u8; 3], third: &str) -> Draw {
    Draw {
        pins: vec![
            pin(order[0], "VIN", -4.0, 0.0, 180.0, PowerIn),
            pin(order[1], "VOUT", 4.0, 0.0, 0.0, PowerOut),
            pin(
                order[2],
                third,
                0.0,
                -3.0,
                270.0,
                if third == "GND" { PowerIn } else { Input },
            ),
        ],
        lines: vec![
            boxed(-3.0 * G, -2.0 * G, 3.0 * G, G),
            vec![[-4.0 * G, 0.0], [-3.0 * G, 0.0]],
            vec![[3.0 * G, 0.0], [4.0 * G, 0.0]],
            vec![[0.0, -2.0 * G], [0.0, -3.0 * G]],
        ],
        circles: vec![],
    }
}

/// A box with its pins down the left and up the right, as on a chip.
fn chip(pins: &[(String, String, PinKind)]) -> Draw {
    let left = pins.len().div_ceil(2);
    let long = |p: &[(String, String, PinKind)]| {
        p.iter().map(|p| p.1.chars().count()).max().unwrap_or(0) as f64
    };
    // Room for both names at about 1.1 mm a letter, on whole steps.
    let half = (((long(&pins[..left]) + long(&pins[left..])) * 1.1 + 2.5) / 2.0 / G)
        .ceil()
        .max(2.0);
    let top = ((left - 1) / 2) as f64;
    let mut d = Draw::default();
    for (k, (n, name, does)) in pins.iter().enumerate() {
        let on_left = k < left;
        let y = top - if on_left { k } else { pins.len() - 1 - k } as f64;
        let (s, turn) = if on_left { (-1.0, 180.0) } else { (1.0, 0.0) };
        d.pins.push(pin(n, name, s * (half + 1.0), y, turn, *does));
        d.lines
            .push(vec![[s * (half + 1.0) * G, y * G], [s * half * G, y * G]]);
    }
    let bottom = top - (left - 1) as f64;
    let edge = boxed(-half * G, (bottom - 1.0) * G, half * G, (top + 1.0) * G);
    d.lines.insert(0, edge);
    // The notch, as on the chip.
    let notch = arc([0.0, (top + 1.0) * G], 1.0, 180.0, 360.0);
    d.lines.insert(1, notch);
    d
}
/// Names with what they do in front: `>` in, `<` out, `*` both, `~` open
/// drain, `+` power in, `^` power out, `!` leave alone.
pub(super) fn read_pins(list: &str) -> Vec<(String, String, PinKind)> {
    list.split_whitespace()
        .enumerate()
        .map(|(k, w)| {
            let does = match w.as_bytes()[0] {
                b'>' => Input,
                b'<' => Output,
                b'*' => Both,
                b'~' => OpenDrain,
                b'+' => PowerIn,
                b'^' => PowerOut,
                b'!' => Unused,
                _ => Passive,
            };
            let name = if does == Passive { w } else { &w[1..] };
            ((k + 1).to_string(), name.to_string(), does)
        })
        .collect()
}
fn connector(n: usize) -> Draw {
    let top = ((n - 1) / 2) as f64;
    let mut d = Draw::default();
    for k in 0..n {
        let y = top - k as f64;
        d.pins
            .push(pin(k + 1, &(k + 1).to_string(), -2.0, y, 180.0, Passive));
        d.lines.push(vec![[-2.0 * G, y * G], [0.0, y * G]]);
        d.circles.push(([0.45, y * G], 0.45));
    }
    let bottom = top - (n - 1) as f64;
    d.lines
        .push(boxed(-G, (bottom - 1.0) * G, G, (top + 1.0) * G));
    d
}
/// Where a chip with so many pins is found, the usual one first. A package may
/// have a place to spare, but never one too few.
fn packages(n: usize) -> Vec<String> {
    let of = |list: &[&str]| list.iter().map(|s| s.to_string()).collect();
    match n {
        1..=3 => of(&["SOT-23"]),
        4..=5 => of(&["SOT-23-5"]),
        6 => of(&["SOT-23-6"]),
        7..=8 => of(&["SOIC-8", "TSSOP-8", "MSOP-8", "DIP-8"]),
        9..=10 => of(&["MSOP-10"]),
        11..=14 => of(&["SOIC-14", "TSSOP-14", "DIP-14"]),
        15..=16 => of(&["SOIC-16", "TSSOP-16", "SOIC-16W", "QFN-16", "DIP-16"]),
        17..=20 => of(&["TSSOP-20", "SOIC-20W", "SSOP-20", "QFN-20", "DIP-20"]),
        21..=24 => of(&["TSSOP-24", "QFN-24", "DIP-24"]),
        25..=28 => of(&["TSSOP-28", "SOIC-28W", "SSOP-28", "QFN-28", "DIP-28"]),
        29..=32 => of(&["LQFP-32", "TQFP-32", "QFN-32"]),
        33..=44 => of(&["TQFP-44"]),
        45..=48 => of(&["LQFP-48", "TQFP-48", "QFN-48"]),
        49..=64 => of(&["LQFP-64", "QFN-64"]),
        65..=100 => of(&["LQFP-100", "TQFP-100"]),
        101..=144 => of(&["LQFP-144"]),
        _ => vec![],
    }
}

/// The kinds a person picks from, in the order they are shown.
pub(super) const KINDS: &[&str] = &[
    "resistor",
    "capacitor",
    "capacitor_polarised",
    "inductor",
    "diode",
    "schottky_diode",
    "zener",
    "led",
    "npn",
    "pnp",
    "nmos",
    "pmos",
    "npn_cbe",
    "pnp_cbe",
    "npn_ebc",
    "nmos_gds",
    "opamp",
    "opamp_dual",
    "comparator_dual",
    "timer_555",
    "regulator",
    "regulator_gov",
    "regulator_adj",
    "regulator_en",
    "crystal",
    "crystal_4pin",
    "switch",
    "fuse",
    "battery",
    "usb_c",
    "barrel_jack",
    "connector_2",
    "connector_3",
    "connector_4",
    "connector_6",
    "connector_8",
    "ic_8",
    "ic_14",
    "ic_16",
    "ic_20",
    "ic_28",
    "mounting_hole",
];

/// A symbol for a chip whose pins have names.
pub(super) fn named(kind: &str, label: &str, pins: &str, footprints: Vec<String>) -> Symbol {
    whole(kind, label, "U", chip(&read_pins(pins)), footprints)
}
fn whole(kind: &str, label: &str, prefix: &str, d: Draw, footprints: Vec<String>) -> Symbol {
    Symbol {
        kind: kind.into(),
        label: label.into(),
        prefix: prefix.into(),
        pins: d.pins,
        lines: d.lines,
        circles: d.circles,
        footprints,
    }
}

pub(super) fn find(kind: &str) -> Option<Symbol> {
    let key = plain(kind);
    let of = |label: &str, prefix: &str, d: Draw, lands: &[&str]| {
        let lands = lands.iter().map(|s| s.to_string()).collect();
        Some(whole(kind, label, prefix, d, lands))
    };
    let count = |head: &str, most: usize| -> Option<usize> {
        let n = key.strip_prefix(head)?.parse().ok()?;
        (1..=most).contains(&n).then_some(n)
    };
    if let Some(list) = kind.strip_prefix("ic:") {
        let names: Vec<_> = (list.split(',').map(str::trim).enumerate())
            .map(|(k, n)| ((k + 1).to_string(), n.to_string(), Passive))
            .collect();
        if list.trim().is_empty() || names.len() > 144 {
            return None;
        }
        let lands = packages(names.len());
        return Some(whole(kind, "Chip", "U", chip(&names), lands));
    }
    if let Some(n) = count("ic", 144) {
        let names: Vec<_> = (1..=n)
            .map(|k| (k.to_string(), k.to_string(), Passive))
            .collect();
        let label = format!("Chip, {n} pins");
        return Some(whole(kind, &label, "U", chip(&names), packages(n)));
    }
    if let Some(n) = count("connector", 80) {
        let mut lands = vec![];
        if n <= 40 {
            lands.push(format!("Header 1x{n}"));
        }
        if n % 2 == 0 {
            lands.push(format!("Header 2x{}", n / 2));
        }
        for (family, most) in [
            ("JST PH", 16),
            ("JST XH", 16),
            ("JST SH", 15),
            ("Screw terminal", 16),
        ] {
            if (2..=most).contains(&n) {
                lands.push(format!("{family} {n}"));
            }
        }
        if lands.is_empty() {
            return None;
        }
        let label = format!("Connector, {n} {}", if n == 1 { "pin" } else { "pins" });
        return Some(whole(kind, &label, "J", connector(n), lands));
    }
    const CHIPS: &[&str] = &[
        "0603",
        "0201",
        "0402",
        "0805",
        "1206",
        "1210",
        "1812",
        "2010",
        "2512",
        "Axial resistor",
    ];
    const SMALL: &[&str] = &["SOT-23"];
    let rays = |y: f64| {
        let (a, b) = ([-0.3 - y, 1.7], [-1.5 - y, 2.9]);
        [vec![a, b], arrow(a, b, 0.7)]
    };
    match key.as_str() {
        "resistor" => of(
            "Resistor",
            "R",
            legs(["1", "2"], G).with([boxed(-G, -1.0, G, 1.0)]),
            CHIPS,
        ),
        "capacitor" => {
            let plate = |x: f64| vec![[x, 1.9], [x, -1.9]];
            of(
                "Capacitor",
                "C",
                legs(["1", "2"], 0.5).with([plate(-0.5), plate(0.5)]),
                &[
                    "0603",
                    "0201",
                    "0402",
                    "0805",
                    "1206",
                    "1210",
                    "1812",
                    "Disc capacitor",
                ],
            )
        }
        "capacitorpolarised" | "capacitorpolarized" => {
            // Pin 1 is plus; the curved plate is minus.
            let d = legs(["+", "-"], 0.5).with([
                vec![[-0.5, 1.9], [-0.5, -1.9]],
                arc([3.6, 0.0], 3.1, 142.0, 218.0),
                vec![[-2.2, 1.2], [-1.2, 1.2]],
                vec![[-1.7, 0.7], [-1.7, 1.7]],
            ]);
            of(
                "Capacitor with a plus side",
                "C",
                d,
                &[
                    "Radial 5 mm",
                    "Radial 6.3 mm",
                    "Radial 8 mm",
                    "Radial 10 mm",
                ],
            )
        }
        "inductor" => {
            let r = G * 2.0 / 6.0;
            let humps = [-2.0, 0.0, 2.0].map(|k| arc([k * r, 0.0], r, 180.0, 0.0));
            of(
                "Inductor",
                "L",
                legs(["1", "2"], G).with(humps),
                &["0805", "0402", "0603", "1206", "1210", "1812", "2512"],
            )
        }
        "diode" => of(
            "Diode",
            "D",
            diode(vec![[-1.27, 1.27], [-1.27, -1.27]]),
            &["SOD-123", "SOD-323", "SMA", "SMB", "DO-35", "DO-41"],
        ),
        "schottkydiode" | "schottky" => {
            let bar = vec![
                [-1.77, 0.8],
                [-1.77, 1.27],
                [-1.27, 1.27],
                [-1.27, -1.27],
                [-0.77, -1.27],
                [-0.77, -0.8],
            ];
            of(
                "Schottky diode",
                "D",
                diode(bar),
                &["SMA", "SOD-123", "SOD-323", "SMB", "DO-41"],
            )
        }
        "zener" | "zenerdiode" => {
            let bar = vec![[-1.8, 1.6], [-1.27, 1.27], [-1.27, -1.27], [-0.74, -1.6]];
            of(
                "Zener diode",
                "D",
                diode(bar),
                &["SOD-123", "SOD-323", "SMA", "DO-35", "DO-41"],
            )
        }
        "led" => {
            let d = diode(vec![[-1.27, 1.27], [-1.27, -1.27]]);
            of(
                "LED",
                "D",
                d.with(rays(0.0)).with(rays(-1.2)),
                &["LED 0603", "LED 0805", "LED 1206", "LED 3 mm", "LED 5 mm"],
            )
        }
        "npn" => of("NPN transistor", "Q", bipolar(false, [1, 3, 2]), SMALL),
        "pnp" => of("PNP transistor", "Q", bipolar(true, [1, 3, 2]), SMALL),
        "npncbe" => of(
            "NPN transistor, legs C B E",
            "Q",
            bipolar(false, [2, 1, 3]),
            &["TO-92"],
        ),
        "pnpcbe" => of(
            "PNP transistor, legs C B E",
            "Q",
            bipolar(true, [2, 1, 3]),
            &["TO-92"],
        ),
        "npnebc" => of(
            "NPN transistor, legs E B C",
            "Q",
            bipolar(false, [2, 3, 1]),
            &["TO-92"],
        ),
        "nmos" => of("N-channel MOSFET", "Q", mosfet(false, [1, 3, 2]), SMALL),
        "pmos" => of("P-channel MOSFET", "Q", mosfet(true, [1, 3, 2]), SMALL),
        "nmosgds" => of(
            "N-channel MOSFET, legs G D S",
            "Q",
            mosfet(false, [1, 2, 3]),
            &["TO-220", "TO-252"],
        ),
        "opamp" => of("Op-amp", "U", amplifier(), &["SOT-23-5"]),
        "opampdual" | "comparatordual" => {
            let (label, out) = if key.starts_with('o') {
                ("Two op-amps", "<")
            } else {
                ("Two comparators", "~")
            };
            let pins = format!("{out}OUTA >INA- >INA+ +V- >INB+ >INB- {out}OUTB +V+");
            let lands = packages(8);
            Some(named(kind, label, &pins, lands))
        }
        "timer555" | "555" => Some(named(
            kind,
            "555 timer",
            "+GND >TRIG <OUT >RESET CONT >THRES ~DISCH +VCC",
            packages(8),
        )),
        "regulator" => of(
            "Voltage regulator",
            "U",
            regulator([1, 3, 2], "GND"),
            &["TO-220"],
        ),
        "regulatorgov" => of(
            "Voltage regulator, legs GND VOUT VIN",
            "U",
            regulator([3, 2, 1], "GND"),
            &["SOT-223", "TO-252"],
        ),
        "regulatoradj" => of(
            "Adjustable regulator, legs ADJ VOUT VIN",
            "U",
            regulator([3, 2, 1], "ADJ"),
            &["TO-220", "SOT-223", "TO-252"],
        ),
        "regulatoren" => Some(named(
            kind,
            "Voltage regulator with an enable pin",
            "+VIN +GND >EN !NC ^VOUT",
            vec!["SOT-23-5".into()],
        )),
        "crystal" => {
            let plate = |x: f64| vec![[x, 1.6], [x, -1.6]];
            of(
                "Crystal",
                "Y",
                legs(["1", "2"], 1.3).with([plate(-1.3), plate(1.3), boxed(-0.7, -1.9, 0.7, 1.9)]),
                &["HC-49", "Crystal 3215"],
            )
        }
        "crystal4pin" => {
            let plate = |x: f64| vec![[x, 1.6], [x, -1.6]];
            let mut d =
                legs(["1", "3"], 1.3).with([plate(-1.3), plate(1.3), boxed(-0.7, -1.9, 0.7, 1.9)]);
            d.pins[1].pin = "3".into();
            d.pins.push(pin(2, "GND", 0.0, -2.0, 270.0, Passive));
            d.pins.push(pin(4, "GND", 0.0, 2.0, 90.0, Passive));
            let case = [
                boxed(-1.9, -G, 1.9, G),
                vec![[0.0, G], [0.0, 2.0 * G]],
                vec![[0.0, -G], [0.0, -2.0 * G]],
            ];
            of(
                "Crystal in a grounded case",
                "Y",
                d.with(case),
                &["Crystal 3225"],
            )
        }
        "switch" | "button" => {
            let mut d = legs(["1", "2"], 1.9)
                .with([vec![[-1.9, 1.2], [1.9, 1.2]], vec![[0.0, 1.2], [0.0, 2.4]]]);
            d.circles = vec![([-1.55, 0.0], 0.35), ([1.55, 0.0], 0.35)];
            of("Push switch", "SW", d, &["Button 6 mm"])
        }
        "fuse" => of(
            "Fuse",
            "F",
            legs(["1", "2"], G).with([boxed(-G, -0.9, G, 0.9), vec![[-G, 0.0], [G, 0.0]]]),
            &["1206", "0603", "0805", "1812"],
        ),
        "battery" => {
            let plate = |x: f64, h: f64| vec![[x, h], [x, -h]];
            let sign = [
                vec![[-2.4, 1.2], [-1.4, 1.2]],
                vec![[-1.9, 0.7], [-1.9, 1.7]],
            ];
            of(
                "Battery",
                "BT",
                legs(["+", "-"], 0.9)
                    .with([
                        plate(-0.9, 1.9),
                        plate(-0.3, 0.9),
                        plate(0.3, 1.9),
                        plate(0.9, 0.9),
                    ])
                    .with(sign),
                &["CR2032 holder", "JST PH 2", "Screw terminal 2"],
            )
        }
        "usbc" => {
            let pins = [
                ("A1", "GND", PowerIn),
                ("A12", "GND", PowerIn),
                ("SH", "SHIELD", Passive),
                ("A4", "VBUS", PowerOut),
                ("A9", "VBUS", PowerOut),
                ("A5", "CC1", Both),
                ("B5", "CC2", Both),
                ("A6", "D+", Both),
                ("B6", "D+", Both),
                ("A7", "D-", Both),
                ("B7", "D-", Both),
                ("A8", "SBU1", Both),
                ("B8", "SBU2", Both),
            ];
            let pins = pins.map(|(n, name, does)| (n.to_string(), name.to_string(), does));
            of("USB-C socket, USB 2.0", "J", chip(&pins), &["USB-C"])
        }
        "barreljack" => {
            let row = |n: u8, name: &str, y: f64| pin(n, name, 3.0, y, 0.0, Passive);
            let d = Draw {
                pins: vec![
                    row(1, "PIN", 1.0),
                    row(2, "SLEEVE", -1.0),
                    row(3, "SWITCH", 0.0),
                ],
                lines: vec![
                    boxed(-2.0 * G, -2.0 * G, 2.0 * G, 2.0 * G),
                    vec![[3.0 * G, G], [-1.5 * G, G]],
                    vec![[3.0 * G, 0.0], [0.6 * G, 0.0], [0.6 * G, -0.7 * G]],
                    arrow([0.6 * G, 0.0], [0.6 * G, -G], 0.9),
                    vec![
                        [3.0 * G, -G],
                        [-0.2 * G, -G],
                        [-0.7 * G, -0.5 * G],
                        [-1.2 * G, -G],
                    ],
                ],
                circles: vec![([-1.5 * G, G], 0.5)],
            };
            of("Barrel jack", "J", d, &["Barrel jack"])
        }
        "mountinghole" => {
            let d = Draw {
                circles: vec![([0.0; 2], 1.6), ([0.0; 2], 0.8)],
                ..Draw::default()
            };
            of(
                "Mounting hole",
                "H",
                d,
                &[
                    "Mounting hole M3",
                    "Mounting hole M2",
                    "Mounting hole M2.5",
                    "Mounting hole M4",
                ],
            )
        }
        // Only for drawing the name of a net: they are not components and are not listed.
        "ground" => {
            let d = Draw {
                pins: vec![pin(1, "GND", 0.0, 0.0, 90.0, PowerIn)],
                lines: vec![
                    vec![[0.0, 0.0], [0.0, -1.27]],
                    vec![[-1.6, -1.27], [1.6, -1.27]],
                    vec![[-1.0, -1.9], [1.0, -1.9]],
                    vec![[-0.4, -2.5], [0.4, -2.5]],
                ],
                circles: vec![],
            };
            of("Ground", "", d, &[])
        }
        "supply" => {
            let d = Draw {
                pins: vec![pin(1, "VCC", 0.0, 0.0, 270.0, PowerIn)],
                lines: vec![
                    vec![[0.0, 0.0], [0.0, G]],
                    vec![[-0.9, 1.4], [0.0, G], [0.9, 1.4]],
                ],
                circles: vec![],
            };
            of("Supply", "", d, &[])
        }
        _ => None,
    }
}
