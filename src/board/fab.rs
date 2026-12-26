//! Files a board shop takes, and boards from other programs.
use super::{Design, P, Text};
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;

mod art;
mod drill;
mod gerber;
mod kicad;
mod letters;
mod read;
mod shape;
mod shops;
mod tables;
#[cfg(test)]
mod tests;

use art::{Art, What};
use shops::{Names, Shop};

/// One file for the shop.
struct Made {
    /// With its folder: Gerber and drill files lie at the top, where shops look.
    name: String,
    title: String,
    about: &'static str,
    what: Kind,
    text: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Layer(What),
    Drill { plated: bool },
    Table,
}

/// The board's name as part of a file name, on any computer.
fn stem(d: &Design) -> String {
    let s: String = (d.name.trim().chars())
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    if s.chars().all(|c| c == '_') {
        "board".into()
    } else {
        s
    }
}

fn file_name(stem: &str, what: Kind, names: Names, layers: u8) -> String {
    let side =
        |back: bool, front: &str, behind: &str| if back { behind } else { front }.to_string();
    let end = match (what, names) {
        (Kind::Layer(w), Names::Aisler) => match w {
            What::Copper(0) => ".toplayer.ger".into(),
            What::Copper(n) if n + 1 == layers => ".bottomlayer.ger".into(),
            What::Copper(n) => format!(".internalplane{n}.ger"),
            What::Mask { back } => side(back, ".topsoldermask.ger", ".bottomsoldermask.ger"),
            What::Paste { back } => side(back, ".toppaste.ger", ".bottompaste.ger"),
            What::Silk { back } => side(back, ".topsilkscreen.ger", ".bottomsilkscreen.ger"),
            What::Edge => ".boardoutline.ger".into(),
        },
        (Kind::Layer(w), _) => match w {
            What::Copper(0) => ".GTL".into(),
            What::Copper(n) if n + 1 == layers => ".GBL".into(),
            What::Copper(n) if names == Names::OshPark => format!(".G{}L", n + 1),
            What::Copper(n) => format!(".G{n}"),
            What::Mask { back } => side(back, ".GTS", ".GBS"),
            What::Paste { back } => side(back, ".GTP", ".GBP"),
            What::Silk { back } => side(back, ".GTO", ".GBO"),
            What::Edge => ".GKO".into(),
        },
        (Kind::Drill { plated }, Names::Aisler) => {
            side(!plated, ".drills_pth.xln", ".holes_npth.xln")
        }
        (Kind::Drill { plated }, Names::OshPark) => side(!plated, "-PTH.XLN", "-NPTH.XLN"),
        (Kind::Drill { plated }, _) => side(!plated, "-PTH.DRL", "-NPTH.DRL"),
        (Kind::Table, _) => String::new(),
    };
    format!("{stem}{end}")
}

fn title(what: What, layers: u8) -> (String, &'static str) {
    let side = |back: bool, s: &str| format!("{s}, {}", if back { "back" } else { "front" });
    match what {
        What::Copper(0) => ("Copper, front".into(), "Pads, tracks and filled areas"),
        What::Copper(n) if n + 1 == layers => {
            ("Copper, back".into(), "Pads, tracks and filled areas")
        }
        What::Copper(n) => (
            format!("Copper, inside {n}"),
            "Tracks and filled areas inside the board",
        ),
        What::Mask { back } => (
            side(back, "Solder mask"),
            "Where the mask is left open. All the rest is covered",
        ),
        What::Paste { back } => (side(back, "Solder paste"), "Openings of the stencil"),
        What::Silk { back } => (side(back, "Printing"), "Outlines, names and texts"),
        What::Edge => ("Board edge".into(), "Where the board is cut"),
    }
}

/// Every file, the same each time for the same design. Layers with nothing on
/// them are left out, but for copper and mask, which shops expect.
fn make(d: &Design, a: &Art, shop: &Shop) -> Vec<Made> {
    let n = d.board.layers.max(1);
    let stem = stem(d);
    let mut out = Vec::new();
    for l in &a.layers {
        let needed = matches!(l.what, What::Copper(_) | What::Mask { .. } | What::Edge);
        if l.marks.is_empty() && !needed {
            continue;
        }
        let (title, about) = title(l.what, n);
        out.push(Made {
            name: file_name(&stem, Kind::Layer(l.what), shop.names, n),
            title,
            about,
            what: Kind::Layer(l.what),
            text: gerber::write(&gerber::function(l.what, n), &d.name, &l.marks),
        });
    }
    for plated in [true, false] {
        if a.holes.iter().any(|h| h.plated == plated) {
            let what = Kind::Drill { plated };
            out.push(Made {
                name: file_name(&stem, what, shop.names, n),
                title: if plated {
                    "Holes with copper"
                } else {
                    "Holes without copper"
                }
                .into(),
                about: if plated {
                    "For vias and legs of parts"
                } else {
                    "For screws and pegs"
                },
                what,
                text: drill::write(&a.holes, plated, n, shop.inch),
            });
        }
    }
    let table = |name: &str, title: &str, about, text| Made {
        name: name.into(),
        title: title.into(),
        about,
        what: Kind::Table,
        text,
    };
    if d.parts.iter().any(|p| !p.skip && p.place.is_some()) {
        out.push(table(
            &format!("assembly/{stem}-places.csv"),
            "Pick and place",
            "Middle, side and turn of each part. Angles turn left as seen from the front, on both sides",
            tables::places(d),
        ));
        out.push(table(
            &format!("assembly/{stem}-parts.csv"),
            "Parts list",
            "What to buy and how many",
            tables::parts(d),
        ));
    }
    out.push(table(
        &format!("test/{stem}.ipc"),
        "Netlist for testing",
        "Which pads must be joined, so the shop can test the bare board (IPC-D-356)",
        tables::probes(d, a),
    ));
    out
}

/// An area as the path of an SVG, y down as screens have it.
fn svg(c: &manifold_rust::cross_section::CrossSection) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let n = |x: f64| ((x * 1e3).round() / 1e3) + 0.0;
    for l in shape::loops(c) {
        for (i, p) in l.iter().enumerate() {
            write!(
                s,
                "{}{} {}",
                if i == 0 { "M" } else { "L" },
                n(p[0]),
                n(-p[1])
            )
            .unwrap();
        }
        s.push('Z');
    }
    s
}

/// The files read again and drawn, with what the shop would say.
fn look(d: &Design, shop: &Shop, open_vias: bool, stop: &AtomicBool) -> Result<Value, String> {
    use rayon::prelude::*;
    let a = art::art(d, shop, open_vias, stop)?;
    let made = make(d, &a, shop);
    let files: Vec<Value> = (made.par_iter())
        .map(|f| {
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("Stopped.".to_string());
            }
            let wrong = |e| format!("{} could not be read back: {e}", f.name);
            let (path, kind) = match f.what {
                Kind::Layer(w) => {
                    let kind = match w {
                        What::Copper(_) => "copper",
                        What::Mask { .. } => "mask",
                        What::Paste { .. } => "paste",
                        What::Silk { .. } => "silk",
                        What::Edge => "edge",
                    };
                    (svg(&read::gerber(&f.text).map_err(wrong)?.cover), kind)
                }
                Kind::Drill { plated } => (
                    svg(&read::excellon(&f.text).map_err(wrong)?.cover()),
                    if plated { "plated" } else { "bare" },
                ),
                Kind::Table => (String::new(), "table"),
            };
            let back = match f.what {
                Kind::Layer(What::Copper(n)) => Some(n > 0 && n + 1 == d.board.layers),
                Kind::Layer(What::Mask { back } | What::Paste { back } | What::Silk { back }) => {
                    Some(back)
                }
                _ => None,
            };
            let layer = match f.what {
                Kind::Layer(What::Copper(n)) => Some(n),
                _ => None,
            };
            Ok(
                json!({"name": f.name, "title": f.title, "about": f.about, "kind": kind,
                "back": back, "layer": layer, "bytes": f.text.len(), "path": path,
                "text": if f.what == Kind::Table { f.text.as_str() } else { "" }}),
            )
        })
        .collect::<Result<_, _>>()?;
    let (lo, hi) = shape::bounds(a.edge.iter().flatten()).unwrap_or_default();
    Ok(json!({
        "files": files,
        "findings": shops::check(d, &a, shop),
        "notes": a.notes,
        "box": [lo, hi],
        "edge": svg(&shape::cover((a.edge.iter().enumerate()).map(|(i, l)| {
            let mut l = l.clone();
            if (super::check::area(&l) > 0.0) != (i == 0) {
                l.reverse();
            }
            l
        }))),
    }))
}

pub fn call(d: &Design, a: &Value, stop: &AtomicBool) -> Result<Value, String> {
    let shop = || shops::find(a["shop"].as_str().unwrap_or(""));
    let open_vias = a["open_vias"] == true;
    match a["do"].as_str().unwrap_or("") {
        "shops" => Ok(json!(shops::SHOPS)),
        "look" => look(d, shop()?, open_vias, stop),
        // One character per byte, for "save" with the kind "bytes".
        "zip" => {
            let shop = shop()?;
            let made = make(d, &art::art(d, shop, open_vias, stop)?, shop);
            let files: Vec<(&str, &[u8])> = (made.iter())
                .map(|f| (f.name.as_str(), f.text.as_bytes()))
                .collect();
            let zip: String = (crate::export::zip(&files).iter())
                .map(|b| *b as char)
                .collect();
            Ok(json!({"name": format!("{}-{}.zip", stem(d), shop.id), "bytes": zip}))
        }
        // A text as the shop prints it, for pages that want to show the same.
        "letters" => {
            let t = Text {
                text: a["text"].as_str().unwrap_or("").into(),
                at: serde_json::from_value::<P>(a["at"].clone()).unwrap_or_default(),
                turn: a["turn"].as_f64().unwrap_or(0.0),
                height: a["height"].as_f64().unwrap_or(1.0),
                back: a["back"] == true,
            };
            Ok(json!({"width": letters::width(t.height), "lines": letters::lines(&t)}))
        }
        "open" => {
            let path = std::path::PathBuf::from(a["path"].as_str().unwrap_or(""));
            kicad::open(&path)
        }
        "kicad" => {
            let (text, lost) = kicad::write(d, stop)?;
            Ok(json!({"name": format!("{}.kicad_pcb", stem(d)), "text": text, "lost": lost}))
        }
        x => Err(format!("There is nothing called \"{x}\" for board shops.")),
    }
}
