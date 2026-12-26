//! Does the circuit make sense, by what the design itself shows: its nets, and
//! what the library says each pin does.
use super::shapes::*;
use super::{list, mm, tidy};
use crate::board::library::{PinKind, Symbol, SymbolPin};
use crate::board::{Design, Finding, P, Part};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A capacitor further from the supply pin than this does little for the chip.
const CLOSE: f64 = 10.0;

/// A part's pin on a net.
struct End<'a> {
    part: &'a Part,
    pin: &'a str,
    /// What the library says of it; nothing when it does not know the part.
    is: Option<&'a SymbolPin>,
}

impl End<'_> {
    fn does(&self) -> Option<PinKind> {
        self.is.map(|p| p.does)
    }
    fn called(&self) -> &str {
        self.is.map_or("", |p| p.name.as_str())
    }
    /// "U1 pin 4 (VCC)".
    fn says(&self) -> String {
        let name = self.called();
        if name.is_empty() || name == self.pin {
            format!("{} pin {}", title(self.part), self.pin)
        } else {
            format!("{} pin {} ({name})", title(self.part), self.pin)
        }
    }
}

struct Net<'a> {
    name: &'a str,
    ends: Vec<End<'a>>,
    ground: bool,
    supply: bool,
}

fn title(p: &Part) -> String {
    if p.name.is_empty() {
        format!("part {}", p.id)
    } else {
        p.name.clone()
    }
}

fn is(p: &Part, words: &[&str]) -> bool {
    let k = p.kind.to_lowercase();
    words.iter().any(|w| k.contains(w))
}

fn resistor(p: &Part) -> bool {
    is(p, &["resistor", "potentiometer"])
}
fn capacitor(p: &Part) -> bool {
    is(p, &["capacitor"])
}
/// "led" as a word of its own, for a "led driver" is a chip.
fn led(p: &Part) -> bool {
    let k = p.kind.to_lowercase();
    k.split(|c: char| !c.is_alphanumeric()).any(|w| w == "led") && !k.contains("driver")
}
/// Not a real part: a source for simulating, or a mark on the diagram.
fn ideal(p: &Part) -> bool {
    matches!(p.kind.as_str(), "sim_source" | "ground" | "supply")
}

/// GND, AGND, VSS, 0V: a name that says ground.
fn says_ground(name: &str) -> bool {
    let n = name.to_uppercase();
    n == "0V"
        || n.split(|c: char| !c.is_alphanumeric())
            .any(|w| w.ends_with("GND") || w.starts_with("GND") || w.starts_with("VSS"))
}

/// VCC, VDD_IO, +5V, 3V3, VBAT: a name that says a supply above ground.
fn says_supply(name: &str) -> bool {
    let n = name.trim().to_uppercase();
    if n.starts_with('-') || n.starts_with("VEE") {
        return false;
    }
    let n = n.trim_start_matches('+');
    let known = [
        "VCC", "VDD", "AVCC", "AVDD", "DVDD", "VBUS", "VBAT", "VIN", "VSYS",
    ];
    if known.iter().any(|k| n.starts_with(k)) {
        return true;
    }
    // 5V, 3.3V, 3V3, 12V_IN. Digits, a V, perhaps digits, and then the word ends.
    let tail = n.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let number = &n[..n.len() - tail.len()];
    number.chars().any(|c| ('1'..='9').contains(&c))
        && tail.strip_prefix('V').is_some_and(|t| {
            let t = t.trim_start_matches(|c: char| c.is_ascii_digit());
            !t.starts_with(char::is_alphabetic)
        })
}

/// SDA or SCL, when a name says one of the two wires of I2C.
fn two_wire(name: &str) -> bool {
    name.to_uppercase()
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w == "SDA" || w == "SCL")
}

/// A chip made from a list of names ("ic:VCC,GND,IN") says nothing of what its
/// pins do. The supply pins are told by their names; any other may be either way.
fn read_names(kind: &str, s: &mut Symbol) {
    if !kind.starts_with("ic") {
        return;
    }
    for p in s.pins.iter_mut().filter(|p| p.does == PinKind::Passive) {
        p.does = if says_ground(&p.name) || says_supply(&p.name) {
            PinKind::PowerIn
        } else {
            PinKind::Both
        };
    }
}

struct Check<'a> {
    d: &'a Design,
    symbols: HashMap<&'a str, Symbol>,
    out: Vec<Finding>,
}

pub(super) fn circuit(d: &Design) -> Vec<Finding> {
    let mut symbols = HashMap::new();
    for p in &d.parts {
        if !symbols.contains_key(p.kind.as_str())
            && let Some(mut s) = d.symbol(&p.kind)
        {
            read_names(&p.kind, &mut s);
            symbols.insert(p.kind.as_str(), s);
        }
    }
    let symbols_for_nets = symbols.clone();
    let parts: HashMap<u32, &Part> = d.parts.iter().map(|p| (p.id, p)).collect();
    let mut c = Check {
        d,
        symbols,
        out: vec![],
    };
    c.names();
    c.parts();
    c.lost_pins(&parts);
    let nets: Vec<Net> = d
        .nets
        .iter()
        .map(|n| {
            let mut seen = BTreeSet::new();
            let ends: Vec<End> = n
                .pins
                .iter()
                .filter(|p| seen.insert((p.part, p.pin.as_str())))
                .filter_map(|p| {
                    let part = *parts.get(&p.part)?;
                    let s = symbols_for_nets.get(part.kind.as_str());
                    Some(End {
                        part,
                        pin: &p.pin,
                        is: s.and_then(|s| s.pins.iter().find(|q| q.pin == p.pin)),
                    })
                })
                .collect();
            // The net's own name goes before those of its pins.
            let ground = says_ground(&n.name)
                || !says_supply(&n.name) && ends.iter().any(|e| says_ground(e.called()));
            let below = n.name.trim().starts_with('-')
                || ends.iter().any(|e| matches!(e.called(), "V-" | "VEE"));
            let feeds = |e: &End| matches!(e.does(), Some(PinKind::PowerIn | PinKind::PowerOut));
            Net {
                name: &n.name,
                supply: !ground && !below && (says_supply(&n.name) || ends.iter().any(feeds)),
                ground,
                ends,
            }
        })
        .collect();
    c.open_pins(&nets);
    c.each_net(&nets);
    c.supplies(&nets);
    c.wrong_way(&nets);
    c.capacitors(&nets);
    c.leds(&nets);
    c.pull_ups(&nets);
    tidy(c.out)
}

impl<'a> Check<'a> {
    fn say(&mut self, bad: bool, rule: &str, says: String, parts: &[&Part], nets: &[&str]) {
        let mut ids: Vec<u32> = Vec::new();
        for p in parts {
            if !ids.contains(&p.id) {
                ids.push(p.id);
            }
        }
        self.out.push(Finding {
            bad,
            rule: rule.into(),
            says,
            at: parts.iter().find_map(|p| p.symbol.as_ref()).map(|s| s.at),
            parts: ids,
            nets: nets.iter().map(|n| n.to_string()).collect(),
            layer: None,
        });
    }

    fn names(&mut self) {
        let mut parts: BTreeMap<&str, Vec<&Part>> = BTreeMap::new();
        for p in self.d.parts.iter().filter(|p| !ideal(p)) {
            parts.entry(&p.name).or_default().push(p);
        }
        for (name, all) in parts {
            if name.is_empty() {
                let says = format!(
                    "{} without a name. Give each one its own, such as R1.",
                    if all.len() == 1 {
                        "A part is".to_string()
                    } else {
                        format!("{} parts are", all.len())
                    }
                );
                self.say(false, "no_name", says, &all, &[]);
            } else if all.len() > 1 {
                let says = format!(
                    "{} parts are called {name}. Give each one its own name.",
                    all.len()
                );
                self.say(true, "same_name", says, &all, &[]);
            }
        }
        let mut nets: BTreeMap<&str, usize> = BTreeMap::new();
        for n in &self.d.nets {
            *nets.entry(&n.name).or_default() += 1;
        }
        for (name, count) in nets.into_iter().filter(|n| n.1 > 1) {
            let says = format!(
                "{count} nets are called \"{name}\". Join them, or give each one its own name."
            );
            self.say(true, "same_name", says, &[], &[name]);
        }
    }

    /// What each part lacks, and pins without a pad.
    fn parts(&mut self) {
        let feet = footprints(self.d);
        for p in self.d.parts.iter().filter(|p| !ideal(p)) {
            let t = title(p);
            let valued = ["resistor", "capacitor", "inductor", "crystal", "fuse"];
            if !p.skip && p.value.trim().is_empty() && is(p, &valued) {
                let says = format!("{t} has no value. Give it one, so it can be bought.");
                self.say(true, "no_value", says, &[p], &[]);
            }
            let symbol = self.symbols.get(p.kind.as_str());
            if symbol.is_none() {
                let says = format!(
                    "The library does not know what {t} is (\"{}\"), so its pins are not checked.",
                    p.kind
                );
                self.say(false, "unknown_part", says, &[p], &[]);
            }
            if p.footprint.is_empty() {
                let says = format!("{t} has no footprint. Choose one, so it can go on the board.");
                self.say(true, "no_footprint", says, &[p], &[]);
                continue;
            }
            let Some(f) = feet.get(p.footprint.as_str()) else {
                let says = format!(
                    "{t} has the footprint \"{}\", which the library does not have. Choose another.",
                    p.footprint
                );
                self.say(true, "no_footprint", says, &[p], &[]);
                continue;
            };
            let has = |pin: &str| f.pads.iter().any(|q| q.pin == pin && !q.bare);
            // What the diagram shows, and what the nets use besides.
            let mut lacks: BTreeSet<String> = BTreeSet::new();
            let drawn = self.symbols.get(p.kind.as_str());
            for q in drawn.iter().flat_map(|s| &s.pins) {
                if q.does != PinKind::Unused && !has(&q.pin) {
                    lacks.insert(q.pin.clone());
                }
            }
            for q in self.d.nets.iter().flat_map(|n| &n.pins) {
                if q.part == p.id && !has(&q.pin) {
                    lacks.insert(q.pin.clone());
                }
            }
            if !lacks.is_empty() {
                let l: Vec<String> = lacks.into_iter().collect();
                let says = format!(
                    "{t} pin{} {} {} no pad in the footprint {}. Choose a footprint that fits.",
                    if l.len() == 1 { "" } else { "s" },
                    list(&l),
                    if l.len() == 1 { "has" } else { "have" },
                    p.footprint
                );
                self.say(true, "no_pad", says, &[p], &[]);
            }
        }
    }

    /// Nets that name a part that is gone, and pins on two nets.
    fn lost_pins(&mut self, parts: &HashMap<u32, &'a Part>) {
        let mut on: BTreeMap<(u32, &str), Vec<&str>> = BTreeMap::new();
        for n in &self.d.nets {
            if n.pins.iter().any(|p| !parts.contains_key(&p.part)) {
                let says = format!(
                    "{} joins a pin of a part that is no longer there. Take it off the net.",
                    n.name
                );
                self.say(true, "lost_pin", says, &[], &[&n.name]);
            }
            for p in &n.pins {
                let l = on.entry((p.part, &p.pin)).or_default();
                if !l.contains(&n.name.as_str()) {
                    l.push(&n.name);
                }
            }
        }
        for ((part, pin), nets) in on.into_iter().filter(|o| o.1.len() > 1) {
            let Some(p) = parts.get(&part) else { continue };
            let names: Vec<String> = nets.iter().map(|n| n.to_string()).collect();
            let says = format!(
                "{} pin {pin} is on {} at once. Leave it on one.",
                title(p),
                list(&names)
            );
            self.say(true, "two_nets", says, &[p], &nets);
        }
    }

    /// Pins left open. Outputs and pins that can go either way may be left so.
    fn open_pins(&mut self, nets: &[Net]) {
        let used: BTreeSet<(u32, &str)> = nets
            .iter()
            .flat_map(|n| n.ends.iter().map(|e| (e.part.id, e.pin)))
            .collect();
        for p in self.d.parts.iter().filter(|p| !ideal(p)) {
            let Some(s) = self.symbols.get(p.kind.as_str()) else {
                continue;
            };
            if !s.pins.is_empty() && !s.pins.iter().any(|q| used.contains(&(p.id, &q.pin))) {
                let says = format!(
                    "{} is joined to nothing. Join it, or take it away.",
                    title(p)
                );
                self.say(true, "open_pin", says, &[p], &[]);
                continue;
            }
            let mut open: Vec<String> = Vec::new();
            let mut hungry: Vec<String> = Vec::new();
            let two = s.pins.len() == 2;
            let mut plain = 0;
            for q in s.pins.iter().filter(|q| !used.contains(&(p.id, &q.pin))) {
                let name = if q.name.is_empty() || q.name == q.pin {
                    q.pin.clone()
                } else {
                    format!("{} ({})", q.pin, q.name)
                };
                match q.does {
                    PinKind::PowerIn => hungry.push(name),
                    PinKind::Input => open.push(name),
                    PinKind::Passive => {
                        plain += 1;
                        open.push(name);
                    }
                    _ => {}
                }
            }
            let pins =
                |l: &[String]| format!("pin{} {}", if l.len() == 1 { "" } else { "s" }, list(l));
            let t = title(p);
            if !hungry.is_empty() {
                let says = format!(
                    "{t} gets no supply at {}. Join {} to one.",
                    pins(&hungry),
                    if hungry.len() == 1 { "it" } else { "them" }
                );
                self.say(true, "no_supply", says, &[p], &[]);
            }
            if open.is_empty() {
                continue;
            }
            // Half of a two-pin part does nothing at all.
            let (bad, says) = if two && plain > 0 {
                let says = format!(
                    "{t} is open at {}, so it does nothing. Join it.",
                    pins(&open)
                );
                (true, says)
            } else {
                let says = format!(
                    "{t} has nothing on {}. Fine if you mean it, otherwise join {}.",
                    pins(&open),
                    if open.len() == 1 { "it" } else { "them" }
                );
                (false, says)
            };
            self.say(bad, "open_pin", says, &[p], &[]);
        }
    }

    /// Faults one net shows by itself.
    fn each_net(&mut self, nets: &[Net]) {
        for n in nets {
            let name = [n.name];
            if let [e] = n.ends.as_slice() {
                let says = format!(
                    "{} joins only {}. Join something else to it, or take it away.",
                    n.name,
                    e.says()
                );
                self.say(false, "one_pin", says, &[e.part], &name);
            }
            for e in &n.ends {
                if e.does() == Some(PinKind::Unused) {
                    let says = format!(
                        "{} is on {}, but the maker says to leave it alone. Take it off.",
                        e.says(),
                        n.name
                    );
                    self.say(true, "leave_alone", says, &[e.part], &name);
                }
            }
            let of = |k: &[PinKind]| -> Vec<&End> {
                let hit = |e: &&End| e.does().is_some_and(|d| k.contains(&d));
                n.ends.iter().filter(hit).collect()
            };
            // Two pins of one part may be meant to work side by side.
            let drive = of(&[PinKind::Output, PinKind::PowerOut]);
            let who: BTreeSet<u32> = drive.iter().map(|e| e.part.id).collect();
            if drive.len() > 1 {
                let parts: Vec<&Part> = drive.iter().map(|e| e.part).collect();
                let l: Vec<String> = drive.iter().map(|e| e.says()).collect();
                let feeds = drive.iter().all(|e| e.does() == Some(PinKind::PowerOut));
                if who.len() > 1 && feeds {
                    let says = format!(
                        "{} each feed {}. Two supplies joined straight fight each other. Keep them apart, or put a diode in each.",
                        list(&l),
                        n.name
                    );
                    self.say(true, "supplies_joined", says, &parts, &name);
                } else if who.len() > 1 {
                    let says = format!(
                        "{} both drive {}. Two outputs on one net fight each other. Take one off.",
                        list(&l),
                        n.name
                    )
                    .replace(" both ", if l.len() == 2 { " both " } else { " all " });
                    self.say(true, "outputs_fight", says, &parts, &name);
                } else if !feeds {
                    let says = format!(
                        "{} are joined on {}. Worth a look: they fight unless they always do the same.",
                        list(&l),
                        n.name
                    );
                    self.say(false, "outputs_fight", says, &parts, &name);
                }
            }
            // Only inputs, and at most capacitors: nothing sets a level.
            let input = of(&[PinKind::Input]);
            let only = n
                .ends
                .iter()
                .all(|e| e.does() == Some(PinKind::Input) || (e.is.is_some() && capacitor(e.part)));
            if !input.is_empty() && n.ends.len() > 1 && only {
                let l: Vec<String> = input.iter().map(|e| e.says()).collect();
                let parts: Vec<&Part> = input.iter().map(|e| e.part).collect();
                let says = format!(
                    "Nothing drives {}, which {} reads. Join an output or a resistor to it.",
                    n.name,
                    list(&l)
                )
                .replace(" reads.", if l.len() == 1 { " reads." } else { " read." });
                self.say(true, "not_driven", says, &parts, &name);
            }
            // A supply pin and a ground pin on one net.
            let feed = |e: &&End| match e.does() {
                Some(PinKind::PowerIn) => says_supply(e.called()) || e.called() == "V+",
                Some(PinKind::PowerOut) => !says_ground(e.called()),
                _ => false,
            };
            let high = n.ends.iter().find(feed);
            let low = n.ends.iter().find(|e| says_ground(e.called()));
            if let (Some(h), Some(l)) = (high, low) {
                let says = format!(
                    "{} joins {} and {}, which shorts the supply to ground. Take one off.",
                    n.name,
                    h.says(),
                    l.says()
                );
                self.say(true, "supply_short", says, &[h.part, l.part], &name);
            }
        }
        // Both ends of a two-pin part on one net.
        for p in self.d.parts.iter().filter(|p| !ideal(p)) {
            let two = self.symbols.get(p.kind.as_str());
            if two.is_none_or(|s| s.pins.len() != 2) {
                continue;
            }
            let both = |n: &&Net| n.ends.iter().filter(|e| e.part.id == p.id).count() == 2;
            if let Some(n) = nets.iter().find(both) {
                let source = is(p, &["battery"])
                    || n.ends
                        .iter()
                        .any(|e| e.part.id == p.id && e.does() == Some(PinKind::PowerOut));
                let says = if source {
                    format!(
                        "Both ends of {} are on {}, which shorts it. Take one off.",
                        title(p),
                        n.name
                    )
                } else {
                    format!(
                        "Both ends of {} are on {}, so it does nothing. Worth a look.",
                        title(p),
                        n.name
                    )
                };
                let rule = if source { "supply_short" } else { "bridged" };
                self.say(source, rule, says, &[p], &[n.name]);
            }
        }
    }

    /// Supply pins whose net no supply reaches, not even through a coil or a fuse.
    fn supplies(&mut self, nets: &[Net]) {
        // A connector, a battery or a part nobody knows may bring the supply.
        let brings = |e: &End| {
            e.part.kind == "sim_source"
                || match e.does() {
                    None | Some(PinKind::PowerOut) => true,
                    Some(PinKind::Passive) => {
                        is(
                            e.part,
                            &[
                                "connector",
                                "header",
                                "battery",
                                "usb",
                                "jack",
                                "terminal",
                                "socket",
                                "plug",
                                "module",
                                "testpoint",
                                "test_point",
                                "test point",
                                "solar",
                            ],
                        ) || e.part.name.starts_with('J')
                    }
                    _ => false,
                }
        };
        let mut fed: Vec<bool> = nets.iter().map(|n| n.ends.iter().any(brings)).collect();
        let mut via: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (i, n) in nets.iter().enumerate() {
            for e in &n.ends {
                if e.does() == Some(PinKind::Passive) && !capacitor(e.part) {
                    via.entry(e.part.id).or_default().push(i);
                }
            }
        }
        loop {
            let mut more = false;
            for l in via.values() {
                if l.iter().any(|i| fed[*i]) {
                    for i in l {
                        more |= !std::mem::replace(&mut fed[*i], true);
                    }
                }
            }
            if !more {
                break;
            }
        }
        for (n, fed) in nets.iter().zip(fed) {
            // A pin of a controller can feed a small part by itself.
            let signal = |e: &End| matches!(e.does(), Some(PinKind::Output | PinKind::Both));
            let takes: Vec<&End> = n
                .ends
                .iter()
                .filter(|e| e.does() == Some(PinKind::PowerIn) && !ideal(e.part))
                .collect();
            if fed || takes.is_empty() || n.ends.len() < 2 || n.ends.iter().any(signal) {
                continue;
            }
            let l: Vec<String> = takes.iter().map(|e| e.says()).collect();
            let parts: Vec<&Part> = takes.iter().map(|e| e.part).collect();
            let says = format!(
                "No supply reaches {}, which {} need{}. Join a connector, a battery or a regulator to it.",
                n.name,
                list(&l),
                if l.len() == 1 { "s" } else { "" }
            );
            self.say(true, "no_supply", says, &parts, &[n.name]);
        }
    }

    /// The net a part's pin is on, found by the names its pin may have.
    fn net_at<'n, 'x>(&self, nets: &'n [Net<'x>], p: &Part, names: &[&str]) -> Option<&'n Net<'x>> {
        nets.iter().find(|n| {
            n.ends.iter().any(|e| {
                e.part.id == p.id && names.iter().any(|m| e.called().eq_ignore_ascii_case(m))
            })
        })
    }

    /// Parts with a right way round, straight between a supply and ground.
    fn wrong_way(&mut self, nets: &[Net]) {
        for p in self.d.parts.iter().filter(|p| !ideal(p)) {
            let plus = self.net_at(nets, p, &["+", "plus", "pos"]);
            let minus = self.net_at(nets, p, &["-", "minus", "neg"]);
            if let (Some(a), Some(b)) = (plus, minus)
                && self.symbols[p.kind.as_str()].pins.len() == 2
                && a.ground
                && b.supply
            {
                let says = format!(
                    "{} is the wrong way round: its + is on {} and its - on {}. Turn it round.",
                    title(p),
                    a.name,
                    b.name
                );
                self.say(true, "wrong_way", says, &[p], &[a.name, b.name]);
            }
            let anode = self.net_at(nets, p, &["A", "anode"]);
            let cathode = self.net_at(nets, p, &["K", "cathode"]);
            let (Some(a), Some(k)) = (anode, cathode) else {
                continue;
            };
            if self.symbols[p.kind.as_str()].pins.len() != 2 {
                continue;
            }
            if led(p) {
                // Through its resistor too, whichever side that is on.
                if self.leads(nets, a, p, true) && self.leads(nets, k, p, false) {
                    let says = format!(
                        "{} is the wrong way round: its anode goes to ground and its cathode to the supply, so it never lights. Turn it round.",
                        title(p)
                    );
                    self.say(true, "wrong_way", says, &[p], &[a.name, k.name]);
                }
            } else if a.supply && k.ground && is(p, &["diode", "zener", "tvs", "schottky"]) {
                let says = format!(
                    "{} is the wrong way round: it leads straight from {} to {}, which shorts the supply. Turn it round.",
                    title(p),
                    a.name,
                    k.name
                );
                self.say(true, "wrong_way", says, &[p], &[a.name, k.name]);
            }
        }
    }

    /// Whether a net is ground (or a supply), or has nothing on it besides
    /// `from` but one resistor that leads there.
    fn leads(&self, nets: &[Net], n: &Net, from: &Part, ground: bool) -> bool {
        let there = |n: &Net| if ground { n.ground } else { n.supply };
        if there(n) {
            return true;
        }
        let others: Vec<&End> = n.ends.iter().filter(|e| e.part.id != from.id).collect();
        let [r] = others.as_slice() else { return false };
        resistor(r.part)
            && nets.iter().any(|m| {
                !std::ptr::eq(m, n) && there(m) && m.ends.iter().any(|e| e.part.id == r.part.id)
            })
    }

    /// Every supply pin of a chip wants a capacitor to ground beside it.
    fn capacitors(&mut self, nets: &[Net]) {
        let pads = pads_on_board(self.d);
        let spot = |part: u32, pin: &str| -> Option<P> {
            let hit = |p: &&PadOnBoard| p.part == part && p.pin == pin;
            pads.iter().find(hit).map(|p| p.at)
        };
        let to_ground: BTreeSet<u32> = nets
            .iter()
            .filter(|n| n.ground)
            .flat_map(|n| n.ends.iter().filter(|e| capacitor(e.part)))
            .map(|e| e.part.id)
            .collect();
        for n in nets.iter().filter(|n| !n.ground) {
            let caps: Vec<&End> = n
                .ends
                .iter()
                .filter(|e| to_ground.contains(&e.part.id))
                .collect();
            let mut chips: BTreeMap<u32, Vec<&End>> = BTreeMap::new();
            for e in &n.ends {
                let pins = self
                    .symbols
                    .get(e.part.kind.as_str())
                    .map_or(0, |s| s.pins.len());
                if e.does() == Some(PinKind::PowerIn) && pins > 2 {
                    chips.entry(e.part.id).or_default().push(e);
                }
            }
            for ends in chips.into_values() {
                let e = ends[0];
                if caps.is_empty() {
                    let says = format!(
                        "{} has no capacitor from {} to ground. Most chips want 100 nF right beside the pin.",
                        title(e.part),
                        n.name
                    );
                    self.say(false, "no_capacitor", says, &[e.part], &[n.name]);
                    continue;
                }
                // The nearest one, once the chip and all of them are placed.
                let mut best: Option<(f64, &End)> = None;
                let mut placed = true;
                for c in &caps {
                    let Some(q) = spot(c.part.id, c.pin) else {
                        placed = false;
                        break;
                    };
                    for e in &ends {
                        if let Some(p) = spot(e.part.id, e.pin)
                            && best.is_none_or(|b| dist(p, q) < b.0)
                        {
                            best = Some((dist(p, q), c));
                        }
                    }
                }
                if let Some((far, c)) = best.filter(|b| placed && b.0 > CLOSE) {
                    let says = format!(
                        "The nearest capacitor to {} on {} is {}, {} away. Worth a look: within a few millimetres it works best.",
                        title(e.part),
                        n.name,
                        title(c.part),
                        mm((far * 10.0).round() / 10.0)
                    );
                    self.say(false, "capacitor_far", says, &[e.part, c.part], &[n.name]);
                }
            }
        }
    }

    /// An LED with nothing in its path that limits the current.
    fn leds(&mut self, nets: &[Net]) {
        let mut on: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (i, n) in nets.iter().enumerate() {
            for e in &n.ends {
                on.entry(e.part.id).or_default().push(i);
            }
        }
        for p in self.d.parts.iter().filter(|p| led(p)) {
            let Some(s) = self.symbols.get(p.kind.as_str()) else {
                continue;
            };
            let own = on.get(&p.id).cloned().unwrap_or_default();
            // Open or bridged ends have their own findings.
            if s.pins.len() != 2 || own.len() != 2 || own[0] == own[1] {
                continue;
            }
            // Along the path, from net to net, stopping at supplies and ground.
            let rail = |i: usize| nets[i].ground || nets[i].supply;
            let mut seen: BTreeSet<usize> = own.iter().copied().collect();
            let mut next: Vec<usize> = own.clone();
            let mut limited = false;
            let mut chip = false;
            while let Some(i) = next.pop() {
                if rail(i) {
                    continue;
                }
                for e in nets[i].ends.iter().filter(|e| e.part.id != p.id) {
                    if resistor(e.part) || e.is.is_none() || ideal(e.part) {
                        limited = true;
                    } else if e.does() != Some(PinKind::Passive) {
                        chip = true;
                    } else if !capacitor(e.part) {
                        let more = on.get(&e.part.id).into_iter().flatten();
                        next.extend(more.filter(|j| seen.insert(**j)));
                    }
                }
            }
            if limited {
                continue;
            }
            let names = [nets[own[0]].name, nets[own[1]].name];
            let across = own.iter().any(|i| nets[*i].supply) && own.iter().any(|i| nets[*i].ground);
            let says = if across {
                format!(
                    "{} sits straight between {} and {} and will burn out. Put a resistor in line with it.",
                    title(p),
                    names[0],
                    names[1]
                )
            } else if chip {
                format!(
                    "{} has no resistor in line with it. Worth a look: it needs one unless the chip limits the current.",
                    title(p)
                )
            } else {
                format!(
                    "{} has no resistor in line with it. Worth a look: something must limit its current.",
                    title(p)
                )
            };
            self.say(across, "led_no_resistor", says, &[p], &names);
        }
    }

    /// The two wires of I2C need a resistor up to the supply each.
    fn pull_ups(&mut self, nets: &[Net]) {
        for n in nets.iter().filter(|n| !n.ground && !n.supply) {
            let exact = |e: &&End| {
                let c = e.called().to_uppercase();
                c == "SDA" || c == "SCL"
            };
            let able = n.ends.iter().filter(|e| two_wire(e.called())).count();
            let wire = two_wire(n.name) || able > 1 || n.ends.iter().any(|e| exact(&e));
            let mut who: Vec<&Part> = n
                .ends
                .iter()
                .map(|e| e.part)
                .filter(|p| !resistor(p) && !capacitor(p))
                .collect();
            who.sort_by_key(|p| p.id);
            who.dedup_by_key(|p| p.id);
            if !wire || who.len() < 2 {
                continue;
            }
            let up = n.ends.iter().filter(|e| resistor(e.part)).any(|r| {
                nets.iter()
                    .any(|m| m.supply && m.ends.iter().any(|e| e.part.id == r.part.id))
            });
            if !up {
                let says = format!(
                    "{} has no resistor up to the supply. I2C needs one on each wire, often 4.7k, unless a module on it has its own.",
                    n.name
                );
                self.say(false, "no_pull_up", says, &who, &[n.name]);
            }
        }
    }
}
