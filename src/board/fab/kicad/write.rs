//! Writing .kicad_pcb, in the form of KiCad 8, which 9 and 10 open as well.
use super::super::super::check::{dist, footprints, room};
use super::super::super::{Design, P};
use super::super::shape::bounds;
use super::Lost;
use serde_json::Value;
use std::fmt::Write;
use std::sync::atomic::AtomicBool;

fn quoted(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    )
}
fn n(x: f64) -> String {
    let s = format!("{x:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Marks that tell things apart, the same each time for the same design.
struct Marks(u64);
impl Marks {
    fn next(&mut self) -> String {
        // SplitMix64, so neighbours look nothing like each other.
        let mut one = || {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let (a, b) = (one(), one());
        format!(
            "(uuid \"{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}\")",
            a >> 32,
            (a >> 16) & 0xFFFF,
            a & 0xFFF,
            0x8000 | ((b >> 48) & 0x3FFF),
            b & 0xFFFF_FFFF_FFFF
        )
    }
}

pub fn write(d: &Design, _stop: &AtomicBool) -> Result<(String, Value), String> {
    let b = &d.board;
    let mut lost = Lost::default();
    let mut id = Marks(1);
    let edge = b.outline.first().and_then(bounds);
    let (lo, hi) = edge.ok_or("The board has no edge yet. Draw it on the Board page first.")?;
    // On the sheet, 40 mm in from its upper left corner, and y down.
    let at = |p: P| [p[0] - lo[0] + 40.0, hi[1] - p[1] + 40.0];
    let xy = |p: P| {
        let p = at(p);
        format!("{} {}", n(p[0]), n(p[1]))
    };
    let count = b.layers.max(2);
    let layer = |l: u8| match l {
        0 => "F.Cu".to_string(),
        l if l + 1 >= count => "B.Cu".into(),
        l => format!("In{l}.Cu"),
    };
    let mut o = format!(
        "(kicad_pcb (version 20240108) (generator \"tessel\") (generator_version \"8.0\")\n (general (thickness {}) (legacy_teardrops no))\n (paper \"A4\")\n (layers\n  (0 \"F.Cu\" signal)\n",
        n(b.thickness)
    );
    for l in 1..count - 1 {
        writeln!(o, "  ({l} \"In{l}.Cu\" signal)").unwrap();
    }
    o.push_str("  (31 \"B.Cu\" signal)\n");
    let more = [
        (32, "B.Adhes"),
        (33, "F.Adhes"),
        (34, "B.Paste"),
        (35, "F.Paste"),
        (36, "B.SilkS"),
        (37, "F.SilkS"),
        (38, "B.Mask"),
        (39, "F.Mask"),
        (40, "Dwgs.User"),
        (41, "Cmts.User"),
        (42, "Eco1.User"),
        (43, "Eco2.User"),
        (44, "Edge.Cuts"),
        (45, "Margin"),
        (46, "B.CrtYd"),
        (47, "F.CrtYd"),
        (48, "B.Fab"),
        (49, "F.Fab"),
    ];
    for (i, l) in more {
        writeln!(o, "  ({i} \"{l}\" user)").unwrap();
    }
    o.push_str(" )\n (setup (pad_to_mask_clearance 0))\n (net 0 \"\")\n");
    let mut names: Vec<&str> = d.nets.iter().map(|n| n.name.as_str()).collect();
    names.extend(b.tracks.iter().map(|t| t.net.as_str()));
    names.extend(b.vias.iter().map(|t| t.net.as_str()));
    names.extend(b.zones.iter().map(|t| t.net.as_str()));
    names.retain(|s| !s.is_empty());
    names.sort_unstable();
    names.dedup();
    for (i, s) in names.iter().enumerate() {
        writeln!(o, " (net {} {})", i + 1, quoted(s)).unwrap();
    }
    let number = |s: &str| names.binary_search(&s).map_or(0, |i| i + 1);

    let feet = footprints(d);
    let nets = super::super::super::check::nets_of(d);
    for p in &d.parts {
        let (Some(place), Some(f)) = (&p.place, feet.get(p.footprint.as_str())) else {
            lost.add("Parts that are not on the board, or whose pads are not known");
            continue;
        };
        let (side, turn) = if place.back {
            ("B", place.turn + 180.0)
        } else {
            ("F", place.turn)
        };
        // Back into KiCad's own flip, y down.
        let own = |q: P| format!("{} {}", n(q[0]), n(if place.back { q[1] } else { -q[1] }));
        writeln!(
            o,
            " (footprint {} (layer \"{side}.Cu\") {}\n  (at {} {})",
            quoted(&format!("Tessel:{}", p.footprint)),
            id.next(),
            xy(place.at),
            n(turn.rem_euclid(360.0))
        )
        .unwrap();
        if place.fixed {
            o.push_str("  (locked yes)\n");
        }
        let high = bounds(&room(p, f)).map_or(1.0, |(a, b)| (b[1] - a[1]) / 2.0) + 0.8;
        let mirror = if place.back { " (justify mirror)" } else { "" };
        let mut property = |o: &mut String, k: &str, v: &str, y: f64, layer: &str, hide: bool| {
            writeln!(
                o,
                "  (property {} {} (at 0 {} 0) (layer \"{side}.{layer}\"){} {} (effects (font (size 1 1) (thickness 0.15)){mirror}))",
                quoted(k), quoted(v), n(y), if hide { " (hide yes)" } else { "" }, id.next()
            )
            .unwrap();
        };
        property(&mut o, "Reference", &p.name, -high, "SilkS", false);
        property(&mut o, "Value", &p.value, high, "Fab", false);
        for (k, v) in p
            .fields
            .iter()
            .filter(|(k, _)| !["Reference", "Value"].contains(&k.as_str()))
        {
            property(&mut o, k, v, 0.0, "Fab", true);
        }
        let kind = if f.pads.iter().any(|p| p.drill == 0.0) {
            "smd"
        } else {
            "through_hole"
        };
        writeln!(o, "  (attr {kind}{})", if p.skip { " dnp" } else { "" }).unwrap();
        for l in &f.silk {
            for w in l.windows(2) {
                writeln!(o, "  (fp_line (start {}) (end {}) (stroke (width 0.15) (type solid)) (layer \"{side}.SilkS\") {})", own(w[0]), own(w[1]), id.next()).unwrap();
            }
        }
        if f.court.len() > 2 {
            let l: String = f
                .court
                .iter()
                .map(|p| format!(" (xy {})", own(*p)))
                .collect();
            writeln!(o, "  (fp_poly (pts{l}) (stroke (width 0.05) (type solid)) (fill none) (layer \"{side}.CrtYd\") {})", id.next()).unwrap();
        }
        if f.body[0] > 0.0 && f.body[1] > 0.0 {
            let (x, y) = (f.body[0] / 2.0, f.body[1] / 2.0);
            writeln!(o, "  (fp_rect (start {}) (end {}) (stroke (width 0.1) (type solid)) (fill none) (layer \"{side}.Fab\") {})", own([-x, -y]), own([x, y]), id.next()).unwrap();
        }
        for q in &f.pads {
            let small = q.size[0].min(q.size[1]);
            let shape = match q.round {
                r if r <= 1e-9 => "rect".to_string(),
                r if r >= small / 2.0 - 1e-6 && (q.size[0] - q.size[1]).abs() < 1e-6 => {
                    "circle".into()
                }
                r if r >= small / 2.0 - 1e-6 => "oval".into(),
                _ => "roundrect".into(),
            };
            let long = q.slot[0].min(q.slot[1]) > 0.0;
            let drill = if long {
                format!(" (drill oval {} {})", n(q.slot[0]), n(q.slot[1]))
            } else {
                format!(" (drill {})", n(q.drill))
            };
            let (kind, on, hole) = if q.bare {
                (
                    "np_thru_hole",
                    "\"*.Cu\" \"*.Mask\"".to_string(),
                    drill.clone(),
                )
            } else if q.drill > 0.0 {
                ("thru_hole", "\"*.Cu\" \"*.Mask\"".into(), drill.clone())
            } else {
                (
                    "smd",
                    format!("\"{side}.Cu\" \"{side}.Paste\" \"{side}.Mask\""),
                    String::new(),
                )
            };
            let shape = if q.bare && long {
                "oval".into()
            } else if q.bare {
                "circle".into()
            } else {
                shape
            };
            let size = match (q.bare, long) {
                (true, true) => q.slot,
                (true, false) => [q.drill; 2],
                _ => q.size,
            };
            // Its angle counts from the board.
            let angle = if place.back {
                place.turn - q.turn
            } else {
                place.turn + q.turn
            };
            let corner = if shape == "roundrect" {
                format!(" (roundrect_rratio {})", n(q.round / small))
            } else {
                String::new()
            };
            let net = nets
                .get(&(p.id, q.pin.as_str()))
                .copied()
                .filter(|n| !n.is_empty() && !q.bare);
            let net = net.map_or(String::new(), |s| {
                format!(" (net {} {})", number(s), quoted(s))
            });
            writeln!(
                o,
                "  (pad {} {kind} {shape} (at {} {}) (size {} {}){hole} (layers {on}){corner}{net} {})",
                quoted(if q.bare { "" } else { &q.pin }), own(q.at), n(angle.rem_euclid(360.0)), n(size[0]), n(size[1]), id.next()
            )
            .unwrap();
        }
        o.push_str(" )\n");
    }

    let line = |o: &mut String, a: P, c: P, id: &mut Marks| {
        writeln!(o, " (gr_line (start {}) (end {}) (stroke (width 0.1) (type solid)) (layer \"Edge.Cuts\") {})", xy(a), xy(c), id.next()).unwrap();
    };
    for l in b.outline.iter().filter(|l| l.len() > 2) {
        if let Some((c, w)) = super::super::art::ring(l) {
            writeln!(o, " (gr_circle (center {}) (end {}) (stroke (width 0.1) (type solid)) (fill none) (layer \"Edge.Cuts\") {})", xy(c), xy([c[0] + w / 2.0, c[1]]), id.next()).unwrap();
        } else {
            for i in 0..l.len() {
                line(&mut o, l[i], l[(i + 1) % l.len()], &mut id);
            }
        }
    }
    for t in &b.texts {
        let (side, mirror) = if t.back {
            ("B", " (justify mirror)")
        } else {
            ("F", "")
        };
        writeln!(
            o,
            " (gr_text {} (at {} {}) (layer \"{side}.SilkS\") {} (effects (font (size {h} {h}) (thickness {})){mirror}))",
            quoted(&t.text), xy(t.at), n(t.turn.rem_euclid(360.0)), id.next(), n(super::super::letters::width(t.height)), h = n(t.height)
        )
        .unwrap();
    }
    for t in &b.tracks {
        for w in t.path.windows(2).filter(|w| dist(w[0], w[1]) > 1e-6) {
            writeln!(
                o,
                " (segment (start {}) (end {}) (width {}){} (layer \"{}\") (net {}) {})",
                xy(w[0]),
                xy(w[1]),
                n(t.width),
                if t.fixed { " (locked yes)" } else { "" },
                layer(t.layer),
                number(&t.net),
                id.next()
            )
            .unwrap();
        }
    }
    for v in &b.vias {
        writeln!(
            o,
            " (via (at {}) (size {}) (drill {}) (layers \"F.Cu\" \"B.Cu\"){} (net {}) {})",
            xy(v.at),
            n(v.size),
            n(v.drill),
            if v.fixed { " (locked yes)" } else { "" },
            number(&v.net),
            id.next()
        )
        .unwrap();
    }
    for z in b.zones.iter().filter(|z| z.outline.len() > 2) {
        let l: String = z
            .outline
            .iter()
            .map(|p| format!(" (xy {})", xy(*p)))
            .collect();
        writeln!(
            o,
            " (zone (net {}) (net_name {}) (layer \"{}\") {} (hatch edge 0.5) (connect_pads (clearance {})) (min_thickness 0.2) (fill yes (thermal_gap 0.3) (thermal_bridge_width 0.3)) (polygon (pts{l})))",
            number(&z.net), quoted(&z.net), layer(z.layer), id.next(), n(d.rules.clearance)
        )
        .unwrap();
    }
    o.push_str(")\n");

    if d.sheets.iter().any(|s| !s.wires.is_empty()) || d.parts.iter().any(|p| p.symbol.is_some()) {
        lost.add("The diagram. Only the board is written");
    }
    if !b.zones.is_empty() {
        lost.add("The filling of areas. Press B in KiCad to fill them");
    }
    lost.add("Rules for tracks, gaps and vias. Set them in KiCad under Board Setup");
    if b.layers < 2 {
        lost.add("That the board has one layer of copper. KiCad always has two");
    }
    Ok((o, lost.list()))
}
