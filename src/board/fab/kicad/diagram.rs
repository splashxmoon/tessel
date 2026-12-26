//! Reading .kicad_sch, with the sheets below it.
use super::super::super::library::{PinKind, Symbol, SymbolPin};
use super::super::super::{Design, Label, Net, P, Part, Pin, Sheet, Spot, Wire};
use super::super::shape::{add, sub, turned};
use super::{Lost, Node, arc, load, plain, short};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// Places are compared in whole ten-thousandths of a millimetre.
type I = (i64, i64);
fn key(p: P) -> I {
    ((p[0] * 1e4).round() as i64, (p[1] * 1e4).round() as i64)
}
fn on(p: I, a: I, b: I) -> bool {
    let (d, e) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let cross = i128::from(d.0) * i128::from(e.1) - i128::from(d.1) * i128::from(e.0);
    let along = i128::from(d.0) * i128::from(e.0) + i128::from(d.1) * i128::from(e.1);
    cross == 0 && along >= 0 && along <= i128::from(d.0).pow(2) + i128::from(d.1).pow(2)
}

/// How a symbol stands, in Tessel's way: flipped left to right first, then
/// turned left. KiCad turns first and flips after.
fn stands(l: &Node) -> (f64, bool) {
    let t = l.get("at").map_or(0.0, |a| a.num(3));
    let (turn, mirror) = match l.says("mirror") {
        "y" => (-t, true),
        "x" => (180.0 - t, true),
        _ => (t, false),
    };
    (turn.rem_euclid(360.0), mirror)
}
fn put(p: P, at: P, turn: f64, mirror: bool) -> P {
    add(turned(if mirror { [-p[0], p[1]] } else { p }, turn), at)
}
fn taken(p: P, at: P, turn: f64, mirror: bool) -> P {
    let p = turned(sub(p, at), -turn);
    if mirror { [-p[0], p[1]] } else { p }
}

/// Names that join more than they touch, the strongest first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Global,
    Power,
    Local,
    Down,
}

#[derive(Default)]
struct Groups(Vec<usize>);
impl Groups {
    fn add(&mut self) -> usize {
        self.0.push(self.0.len());
        self.0.len() - 1
    }
    fn top(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.top(a), self.top(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// One drawn unit of a part.
struct Unit {
    sheet: usize,
    at: P,
    turn: f64,
    mirror: bool,
    symbol: Symbol,
}
struct Found {
    value: String,
    footprint: String,
    fields: BTreeMap<String, String>,
    skip: bool,
    kind: String,
    units: Vec<Unit>,
}

#[derive(Default)]
struct All {
    sheets: Vec<Sheet>,
    groups: Groups,
    names: Vec<(usize, Rank, String)>,
    /// Part's name, pin and the group it is in.
    pins: Vec<(String, String, usize)>,
    parts: BTreeMap<String, Found>,
    order: Vec<String>,
    wires: Vec<(usize, usize, usize)>,
    labels: Vec<(usize, usize, usize)>,
}

pub fn read(n: &Node, path: &Path, lost: &mut Lost) -> Result<Design, String> {
    let mut all = All::default();
    let root = format!("/{}", n.says("uuid"));
    sheet(n, path, "Main", "", &root, &[], n, 0, &mut all, lost)?;

    // The strongest name of each group is the net's; the shortest of equals.
    let mut best: HashMap<usize, (Rank, usize, String)> = HashMap::new();
    let mut same: HashMap<String, usize> = HashMap::new();
    for (g, rank, name) in &all.names {
        // Names for the whole design join wherever they stand.
        if matches!(rank, Rank::Global | Rank::Power) {
            match same.get(name) {
                Some(o) => all.groups.join(*g, *o),
                None => {
                    same.insert(name.clone(), *g);
                }
            }
        }
    }
    for (g, rank, name) in &all.names {
        let g = all.groups.top(*g);
        let it = (*rank, name.len(), name.clone());
        match best.get_mut(&g) {
            Some(b) if it < *b => *b = it,
            Some(_) => {}
            None => {
                best.insert(g, it);
            }
        }
    }
    let mut pins: BTreeMap<usize, Vec<(String, String)>> = BTreeMap::new();
    for (part, pin, g) in &all.pins {
        let g = all.groups.top(*g);
        let l = pins.entry(g).or_default();
        if !l.iter().any(|p| p.0 == *part && p.1 == *pin) {
            l.push((part.clone(), pin.clone()));
        }
    }
    let ids: HashMap<&str, u32> = (all.order.iter().zip(1..))
        .map(|(n, i)| (n.as_str(), i))
        .collect();
    let mut nets: BTreeMap<String, Net> = BTreeMap::new();
    let mut called: HashMap<usize, String> = HashMap::new();
    for (g, l) in &pins {
        let name = match best.get(g) {
            Some(b) => b.2.clone(),
            None if l.len() > 1 => format!("Net-({}-Pad{})", l[0].0, l[0].1),
            None => continue,
        };
        called.insert(*g, name.clone());
        let net = nets.entry(name.clone()).or_insert_with(|| Net {
            name,
            ..Default::default()
        });
        net.pins.extend(l.iter().filter_map(|(p, pin)| {
            Some(Pin {
                part: *ids.get(p.as_str())?,
                pin: pin.clone(),
            })
        }));
    }
    for (sheet, i, g) in std::mem::take(&mut all.wires) {
        let g = all.groups.top(g);
        let name = called
            .get(&g)
            .cloned()
            .or_else(|| best.get(&g).map(|b| b.2.clone()));
        all.sheets[sheet].wires[i].net = name.unwrap_or_default();
    }
    for (sheet, i, g) in std::mem::take(&mut all.labels) {
        let g = all.groups.top(g);
        if let Some(b) = best.get(&g) {
            all.sheets[sheet].labels[i].text = b.2.clone();
        }
    }

    let mut d = Design {
        sheets: all.sheets,
        nets: nets.into_values().collect(),
        ..Default::default()
    };
    for name in &all.order {
        let Some(f) = all.parts.remove(name) else {
            continue;
        };
        let mut units = f.units.into_iter();
        let Some(first) = units.next() else { continue };
        let mut symbol = first.symbol;
        let mut whole = true;
        for u in units {
            if u.sheet != first.sheet {
                lost.add("Units of a part that stand on another sheet than its first. Their pins are joined but not drawn");
                continue;
            }
            // Drawn where they stand, but as one symbol with the first.
            whole = false;
            let to = |p: P| {
                taken(
                    put(p, u.at, u.turn, u.mirror),
                    first.at,
                    first.turn,
                    first.mirror,
                )
            };
            let way = |t: f64| {
                let o = to([0.0; 2]);
                let q = sub(to(turned([1.0, 0.0], t)), o);
                (q[1].atan2(q[0]).to_degrees().round()).rem_euclid(360.0)
            };
            symbol.pins.extend(u.symbol.pins.iter().map(|p| SymbolPin {
                at: tidy(to(p.at)),
                turn: way(p.turn),
                ..p.clone()
            }));
            symbol.lines.extend(
                u.symbol
                    .lines
                    .iter()
                    .map(|l| l.iter().map(|p| tidy(to(*p))).collect()),
            );
            symbol
                .circles
                .extend(u.symbol.circles.iter().map(|c| (tidy(to(c.0)), c.1)));
        }
        symbol.kind = if whole {
            f.kind.clone()
        } else {
            format!("{} ({name})", f.kind)
        };
        if !f.footprint.is_empty() {
            symbol.footprints = vec![f.footprint.clone()];
        }
        let base = symbol.kind.clone();
        for i in 2.. {
            match d.symbols.iter_mut().find(|s| s.kind == symbol.kind) {
                Some(s) if s.pins == symbol.pins && s.lines == symbol.lines => {
                    let new = (symbol.footprints.iter()).filter(|f| !s.footprints.contains(f));
                    let new: Vec<String> = new.cloned().collect();
                    s.footprints.extend(new);
                    break;
                }
                Some(_) => symbol.kind = format!("{base}-{i}"),
                None => {
                    d.symbols.push(symbol.clone());
                    break;
                }
            }
        }
        d.parts.push(Part {
            id: ids[name.as_str()],
            name: name.clone(),
            kind: symbol.kind,
            value: f.value,
            footprint: f.footprint,
            fields: f.fields,
            skip: f.skip,
            symbol: Some(Spot {
                sheet: first.sheet,
                at: first.at,
                turn: first.turn,
                mirror: first.mirror,
            }),
            place: None,
        });
    }
    Ok(d)
}

fn tidy(p: P) -> P {
    [
        (p[0] * 1e4).round() / 1e4 + 0.0,
        (p[1] * 1e4).round() / 1e4 + 0.0,
    ]
}

/// The pins and lines of one unit; unit 0 and style 0 belong to all.
fn symbol(l: &Node, unit: u32, style: u32, lib: &HashMap<&str, &Node>) -> Symbol {
    let name = short(l.word(1));
    // One symbol may be another with a few words changed.
    let base = l
        .get("extends")
        .and_then(|e| lib.get(e.word(1)))
        .copied()
        .unwrap_or(l);
    let mut s = Symbol {
        kind: name.into(),
        label: name.into(),
        prefix: l
            .property("Reference")
            .or(base.property("Reference"))
            .unwrap_or("U")
            .into(),
        ..Default::default()
    };
    for sub in base.all("symbol") {
        let mut end = sub.word(1).rsplitn(3, '_');
        let st: u32 = end.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let un: u32 = end.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        if (un != 0 && un != unit) || (st != 0 && st != style) {
            continue;
        }
        // Symbols have y up already.
        let up = |p: P| [p[0], -p[1] + 0.0];
        for g in &sub.lists {
            match g.name() {
                "pin" => s.pins.push(SymbolPin {
                    pin: g.says("number").into(),
                    name: Some(g.says("name"))
                        .filter(|n| *n != "~")
                        .unwrap_or("")
                        .replace("~{", "")
                        .replace('}', ""),
                    at: tidy(up(g.at("at"))),
                    // It says where the body is; the wire leaves the other way.
                    turn: (g.get("at").map_or(0.0, |a| a.num(3)) + 180.0).rem_euclid(360.0),
                    does: match g.word(1) {
                        "input" => PinKind::Input,
                        "output" | "tri_state" => PinKind::Output,
                        "bidirectional" => PinKind::Both,
                        "open_collector" | "open_emitter" => PinKind::OpenDrain,
                        "power_in" => PinKind::PowerIn,
                        "power_out" => PinKind::PowerOut,
                        "no_connect" => PinKind::Unused,
                        _ => PinKind::Passive,
                    },
                }),
                "polyline" => {
                    let l: Vec<P> = (g.get("pts").iter())
                        .flat_map(|p| p.all("xy"))
                        .map(|p| [p.num(1), p.num(2)])
                        .collect();
                    s.lines.extend(Some(l).filter(|l| l.len() > 1));
                }
                "rectangle" => {
                    let (a, b) = (up(g.at("start")), up(g.at("end")));
                    s.lines.push(vec![a, [b[0], a[1]], b, [a[0], b[1]], a]);
                }
                "arc" if g.get("mid").is_some() => {
                    s.lines
                        .push(arc(up(g.at("start")), up(g.at("mid")), up(g.at("end"))));
                }
                "circle" => s.circles.push((
                    up(g.at("center")),
                    g.get("radius").map_or(1.0, |r| r.num(1)),
                )),
                _ => {}
            }
        }
        // A pin is drawn from where it joins to the body.
        for g in sub.all("pin").filter(|g| !g.is("hide")) {
            let (a, long) = (up(g.at("at")), g.get("length").map_or(0.0, |l| l.num(1)));
            if long > 0.0 {
                let b = add(
                    a,
                    turned([long, 0.0], g.get("at").map_or(0.0, |a| a.num(3))),
                );
                s.lines.push(vec![a, tidy(b)]);
            }
        }
    }
    s
}

#[allow(clippy::too_many_arguments)]
fn sheet(
    n: &Node,
    path: &Path,
    name: &str,
    prefix: &str,
    place: &str,
    above: &[(String, usize)],
    root: &Node,
    deep: usize,
    all: &mut All,
    lost: &mut Lost,
) -> Result<(), String> {
    if deep > 20 || all.sheets.len() > 500 {
        return Err("its sheets lie in each other without end".into());
    }
    if n.get("version").map_or(0.0, |v| v.num(1)) < 20_200_000.0 {
        return Err("This diagram is from KiCad 5 or older. Open it in a newer KiCad, save it, and try again.".into());
    }
    let me = all.sheets.len();
    all.sheets.push(Sheet {
        name: name.into(),
        ..Default::default()
    });

    // Everything that can touch: places with their group, and the wires.
    let mut spots: HashMap<I, usize> = HashMap::new();
    let mut lines: Vec<(I, I, usize)> = Vec::new();
    let mut ends: Vec<(I, usize)> = Vec::new();
    for w in n.all("wire") {
        let l: Vec<P> = (w.get("pts").iter())
            .flat_map(|p| p.all("xy"))
            .map(|p| [p.num(1), -p.num(2)])
            .collect();
        for q in l.windows(2) {
            let g = all.groups.add();
            let (a, b) = (key(q[0]), key(q[1]));
            lines.push((a, b, g));
            ends.extend([(a, g), (b, g)]);
            all.wires.push((me, all.sheets[me].wires.len(), g));
            all.sheets[me].wires.push(Wire {
                net: String::new(),
                path: q.iter().map(|p| tidy(*p)).collect(),
            });
        }
    }
    lost.many(
        "Buses. Wires in them are joined by their own labels only",
        n.all("bus").count(),
    );
    for j in n.all("junction") {
        let g = all.groups.add();
        ends.push((key(j.at("at")), g));
    }

    let lib: HashMap<&str, &Node> = (n.get("lib_symbols").iter())
        .flat_map(|l| l.all("symbol"))
        .map(|s| (s.word(1), s))
        .collect();
    for s in n.all("symbol") {
        let id = s.get("lib_name").map_or(s.says("lib_id"), |l| l.word(1));
        let Some(l) = lib.get(id).or_else(|| lib.get(s.says("lib_id"))).copied() else {
            lost.add("Symbols the file names but does not hold");
            continue;
        };
        // The same sheet may be used many times; each time has its own names.
        let own = (s.get("instances").iter())
            .flat_map(|i| i.all("project"))
            .flat_map(|p| p.all("path"))
            .find(|p| p.word(1) == place);
        // Version 6 has them all at the end of the first sheet.
        let mark = format!(
            "{}/{}",
            place
                .split_once('/')
                .and_then(|p| p.1.split_once('/'))
                .map_or(String::new(), |p| format!("/{}", p.1)),
            s.says("uuid")
        );
        let old = (root.get("symbol_instances").iter())
            .flat_map(|i| i.all("path"))
            .find(|p| p.word(1) == mark);
        let it = own.or(old);
        let said = |k: &str| s.property(k).unwrap_or("").to_string();
        let part = it
            .map(|i| i.says("reference").to_string())
            .filter(|r| !r.is_empty())
            .unwrap_or_else(|| said("Reference"));
        let unit = it
            .and_then(|i| i.get("unit"))
            .or(s.get("unit"))
            .map_or(1.0, |u| u.num(1)) as u32;
        let style = s
            .get("body_style")
            .or(s.get("convert"))
            .map_or(1.0, |c| c.num(1)) as u32;
        let ((turn, mirror), at) = (stands(s), s.at("at"));
        let symbol = symbol(l, unit, style, &lib);
        let power = l.get("power").is_some();
        for p in &symbol.pins {
            let g = all.groups.add();
            let spot = put(p.at, at, turn, mirror);
            ends.push((key(spot), g));
            if power {
                let name = plain(&said("Value"));
                all.names.push((g, Rank::Power, name.clone()));
                // A flag only tells KiCad's checks that there is power.
                if name != "PWR_FLAG" {
                    all.labels.push((me, all.sheets[me].labels.len(), g));
                    all.sheets[me].labels.push(Label {
                        text: name,
                        at: tidy(spot),
                        turn: 0.0,
                    });
                } else {
                    all.names.pop();
                }
            } else {
                all.pins.push((part.clone(), p.pin.clone(), g));
            }
        }
        if power || part.starts_with('#') {
            continue;
        }
        let u = Unit {
            sheet: me,
            at: tidy(at),
            turn,
            mirror,
            symbol,
        };
        match all.parts.get_mut(&part) {
            Some(f) => f.units.push(u),
            None => {
                let fields = (s.all("property"))
                    .map(|p| (p.word(1), p.word(2)))
                    .filter(|(k, v)| !v.is_empty() && *v != "~" && !k.starts_with("ki_"))
                    .filter(|(k, _)| {
                        !["Reference", "Value", "Footprint", "Description"].contains(k)
                    })
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect();
                let f = Found {
                    value: said("Value"),
                    footprint: short(&said("Footprint")).into(),
                    fields,
                    skip: s.says("dnp") == "yes" || s.says("in_bom") == "no",
                    kind: u.symbol.kind.clone(),
                    units: vec![u],
                };
                all.order.push(part.clone());
                all.parts.insert(part, f);
            }
        }
    }

    for l in n.lists.iter() {
        let rank = match l.name() {
            "label" => Rank::Local,
            "global_label" => Rank::Global,
            "hierarchical_label" => Rank::Down,
            "text" => {
                let turn = l.get("at").map_or(0.0, |a| a.num(3));
                let at = tidy(l.at("at"));
                all.sheets[me].notes.push(Label {
                    text: l.word(1).into(),
                    at,
                    turn,
                });
                continue;
            }
            _ => continue,
        };
        let (g, said) = (all.groups.add(), plain(l.word(1)));
        let said = said.as_str();
        if said.contains(['[', '{']) && !said.starts_with("~{") {
            lost.add("Labels that stand for many wires at once");
        }
        ends.push((key(l.at("at")), g));
        let name = if rank == Rank::Global {
            said.to_string()
        } else {
            format!("{prefix}{said}")
        };
        // The same label on one sheet joins, wherever it stands.
        if let Some(o) = all
            .names
            .iter()
            .filter(|n| n.1 == rank && n.2 == name)
            .map(|n| n.0)
            .next()
        {
            all.groups.join(o, g);
        }
        all.names.push((g, rank, name.clone()));
        if rank == Rank::Down
            && let Some(a) = above.iter().find(|a| a.0 == said)
        {
            all.groups.join(a.1, g);
        }
        all.labels.push((me, all.sheets[me].labels.len(), g));
        let turn = l.get("at").map_or(0.0, |a| a.num(3));
        all.sheets[me].labels.push(Label {
            text: name,
            at: tidy(l.at("at")),
            turn,
        });
    }

    let mut below = Vec::new();
    for s in n.all("sheet") {
        let mut pins = Vec::new();
        for p in s.all("pin") {
            let g = all.groups.add();
            ends.push((key(p.at("at")), g));
            // Only a name to go by if nothing better is there.
            all.names
                .push((g, Rank::Down, format!("{prefix}{}", p.word(1))));
            all.labels.push((me, all.sheets[me].labels.len(), g));
            all.sheets[me].labels.push(Label {
                text: p.word(1).into(),
                at: tidy(p.at("at")),
                turn: p.get("at").map_or(0.0, |a| a.num(3)),
            });
            pins.push((p.word(1).to_string(), g));
        }
        let title = s
            .property("Sheetname")
            .or(s.property("Sheet name"))
            .unwrap_or("Sheet")
            .to_string();
        let file = s
            .property("Sheetfile")
            .or(s.property("Sheet file"))
            .unwrap_or("")
            .to_string();
        below.push((title, file, s.says("uuid").to_string(), pins));
    }

    for (p, g) in &ends {
        match spots.get(p) {
            Some(o) => all.groups.join(*o, *g),
            None => {
                spots.insert(*p, *g);
            }
        }
    }
    // Anything that ends on a wire is joined to it; wires that only cross are not.
    let mut order: Vec<(I, usize)> = spots.into_iter().collect();
    order.sort_unstable();
    for (a, b, g) in &lines {
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let from = order.partition_point(|s| s.0.0 < x0);
        for (p, o) in order[from..].iter().take_while(|s| s.0.0 <= x1) {
            if on(*p, *a, *b) {
                all.groups.join(*g, *o);
            }
        }
    }

    for (title, file, uuid, pins) in below {
        // Only a file beside this one, by its own name: never somewhere else.
        let beside = path.parent().unwrap_or(Path::new("")).join(&file);
        let plain = Path::new(&file)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
        if !plain || file.is_empty() || !beside.is_file() {
            lost.add(&format!("The sheet {title}: its file {file} is not there"));
            continue;
        }
        let m = load(&beside)?;
        let (prefix, place) = (format!("{prefix}{title}/"), format!("{place}/{uuid}"));
        sheet(
            &m,
            &beside,
            &title,
            &prefix,
            &place,
            &pins,
            root,
            deep + 1,
            all,
            lost,
        )?;
    }
    Ok(())
}
