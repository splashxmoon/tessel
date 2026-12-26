//! From the design to a circuit that can be worked out: which model each part
//! gets, where the sources are, and what is wrong before any sums are done.
//! What a person adds is told in `super`.
use super::expr::value;
use super::parts::{Elem, Kind};
use super::solve::Meters;
use super::text::{Circuit, Shelf, words};
use crate::board::{Design, Part, library::Symbol};
use std::collections::{BTreeMap, HashMap};

/// Why there is no answer, in plain words.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Trouble {
    pub says: String,
    pub parts: Vec<u32>,
    pub nets: Vec<String>,
    /// The parts have no model, and could be left out if the person agrees.
    pub leave: bool,
}
impl From<String> for Trouble {
    fn from(says: String) -> Self {
        Trouble {
            says,
            ..Default::default()
        }
    }
}

pub struct Built {
    pub c: Circuit,
    pub meters: Meters,
    /// The parts measured, in the order of `meters`, with the pins at each node.
    pub parts: Vec<(u32, Vec<Vec<String>>)>,
    /// Each net and the unknown its volts are.
    pub nets: Vec<(String, usize)>,
    pub notes: Vec<String>,
    pub warnings: Vec<Trouble>,
    /// What a person calls each source, and its place among the elements.
    pub sources: Vec<(String, usize)>,
}

const MODELS: &str = include_str!("models.lib");

/// The first number in a name such as "BZX84C5V1", read as volts.
fn volts_in(s: &str) -> Option<f64> {
    let b: Vec<char> = s.chars().collect();
    for i in 0..b.len() {
        if matches!(b[i], 'V' | 'v') && i > 0 && b[i - 1].is_ascii_digit() {
            let mut j = i;
            while j > 0 && (b[j - 1].is_ascii_digit() || b[j - 1] == '.') {
                j -= 1;
            }
            let k = (i + 1..b.len())
                .find(|k| !b[*k].is_ascii_digit())
                .unwrap_or(b.len());
            return value(&b[j..k].iter().collect::<String>());
        }
    }
    None
}

fn zener(s: &str) -> Option<f64> {
    const FROM_4728: [f64; 37] = [
        3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6, 6.2, 6.8, 7.5, 8.2, 9.1, 10.0, 11.0, 12.0, 13.0, 15.0,
        16.0, 18.0, 20.0, 22.0, 24.0, 27.0, 30.0, 33.0, 36.0, 39.0, 43.0, 47.0, 51.0, 56.0, 62.0,
        68.0, 75.0, 82.0, 91.0, 100.0,
    ];
    let up = s.to_uppercase();
    if let Some(n) = up
        .strip_prefix("1N")
        .and_then(|r| r.get(..4))
        .and_then(|r| r.parse::<usize>().ok())
        && let Some(v) = n.checked_sub(4728).and_then(|k| FROM_4728.get(k))
    {
        return Some(*v);
    }
    volts_in(s).or_else(|| {
        s.starts_with(|c: char| c.is_ascii_digit())
            .then(|| value(s))
            .flatten()
            .filter(|_| !up.starts_with("1N"))
    })
}

fn regulator_volts(s: &str) -> Option<f64> {
    let up = s.to_uppercase();
    if let Some(i) = up.find("78") {
        let d: String = up[i + 2..]
            .chars()
            .skip_while(|c| c.is_alphabetic())
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if d.len() == 2 {
            return d.parse().ok();
        }
    }
    let end = up.rsplit(['-', '_', ' ']).next()?;
    if end.len() < up.len() {
        if let Some(v) = value(end).filter(|v| *v > 0.5 && *v < 40.0) {
            // "-33" and "-50" are 3.3 and 5.0.
            return Some(
                if v >= 10.0 && end.len() == 2 && !matches!(end, "10" | "12" | "15" | "24") {
                    v / 10.0
                } else {
                    v
                },
            );
        }
        if let Some(v) = value(end).filter(|v| *v >= 100.0 && *v < 1000.0) {
            return Some(v / 100.0);
        }
    }
    volts_in(s)
}

struct Maker<'a> {
    d: &'a Design,
    net: HashMap<(u32, &'a str), usize>,
    ground: Option<usize>,
    text: String,
    shelf: Shelf,
    notes: Vec<String>,
    missing: Vec<(u32, String)>,
    sources: Vec<(String, String)>,
}

type Res<T> = Result<T, Trouble>;
fn bad<T>(p: &Part, says: String) -> Res<T> {
    Err(Trouble {
        says,
        parts: vec![p.id],
        ..Default::default()
    })
}

impl Maker<'_> {
    fn node(&self, p: &Part, pin: &str) -> String {
        match self.net.get(&(p.id, pin)) {
            Some(i) if Some(*i) == self.ground => "0".into(),
            Some(i) => format!("n{i}"),
            None => format!(
                "nc{}_{}",
                p.id,
                pin.replace(|c: char| c.is_whitespace() || "(){}=,;'\"".contains(c), "_")
            ),
        }
    }
    /// The pin with one of these names, or else the one with this number.
    fn pin(&self, p: &Part, s: &Option<Symbol>, names: &[&str], or: &str) -> String {
        for n in names {
            if let Some(q) = s
                .iter()
                .flat_map(|s| &s.pins)
                .find(|q| q.name.eq_ignore_ascii_case(n))
            {
                return self.node(p, &q.pin);
            }
            if self.net.contains_key(&(p.id, *n)) {
                return self.node(p, n);
            }
        }
        self.node(p, or)
    }
    fn put(&mut self, line: String) {
        self.text.push_str(&line);
        self.text.push('\n');
    }
    fn number(&self, p: &Part, what: &str) -> Res<f64> {
        match value(&p.value) {
            Some(v) if v.is_finite() => Ok(v),
            _ if p.value.trim().is_empty() => {
                bad(p, format!("{} has no value. Give it its {what}.", p.name))
            }
            _ => bad(
                p,
                format!(
                    "\"{}\" on {} cannot be read as {what}. Write it like 4.7k or 100n.",
                    p.value, p.name
                ),
            ),
        }
    }
    fn field(&self, p: &Part, names: &[&str]) -> Option<f64> {
        names
            .iter()
            .find_map(|n| p.fields.iter().find(|f| f.0.eq_ignore_ascii_case(n)))
            .and_then(|f| value(f.1))
    }
    /// A model for this value: its own, one on the shelf, or the usual one.
    fn pick(&mut self, p: &Part, kinds: &[&str], usual: &str) -> String {
        let v: String = p
            .value
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect();
        let l = v.len();
        for n in (4..=l).rev() {
            let Some(n) = v.get(..n) else { continue };
            if self
                .shelf
                .kind(n)
                .is_some_and(|k| kinds.contains(&k.as_str()))
            {
                return n.to_string();
            }
        }
        // Makers put letters in front: "MMBT3904", "PMBT2222".
        for (tail, m) in [
            ("t3904", "2n3904"),
            ("t3906", "2n3906"),
            ("t2222", "2n2222"),
            ("t2907", "2n2907"),
        ] {
            if v.contains(tail)
                && self
                    .shelf
                    .kind(m)
                    .is_some_and(|k| kinds.contains(&k.as_str()))
            {
                return m.into();
            }
        }
        let what = if p.value.is_empty() {
            p.name.clone()
        } else {
            format!("{} ({})", p.name, p.value)
        };
        self.notes.push(format!("{what} has no model of its own here, so a usual one of its kind stands in. Paste its maker's model for closer figures."));
        usual.into()
    }

    fn part(&mut self, p: &Part) -> Res<()> {
        let id = p.id;
        let kind = p.kind.to_lowercase().replace(['-', ' ', '_'], "");
        let has = |w: &[&str]| w.iter().any(|w| kind.contains(w));
        let sym = self.d.symbol(&p.kind);
        // What a person set up comes first.
        if let Some(s) = p.fields.get("sim.source") {
            for (k, one) in s
                .split(';')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .enumerate()
            {
                let w = words(one);
                if w.len() < 3 {
                    return bad(
                        p,
                        format!(
                            "The source on {} is not whole: it needs two pins, V, I or R, and a value.",
                            p.name
                        ),
                    );
                }
                let l = w[2].to_lowercase();
                if !matches!(l.as_str(), "v" | "i" | "r") {
                    return bad(
                        p,
                        format!(
                            "The source on {} must be V (volts), I (amps) or R (a load), not \"{}\".",
                            p.name, w[2]
                        ),
                    );
                }
                let (mut a, mut b) = (self.node(p, &w[0]), self.node(p, &w[1]));
                // Its amps come out of the first pin, as a person means it.
                if l == "i" {
                    (a, b) = (b, a);
                }
                let spec = one.splitn(4, char::is_whitespace).nth(3).unwrap_or("0");
                let name = format!("{l}#{id}_{k}");
                if l == "r" {
                    let Some(r) = value(spec).filter(|r| *r > 0.0) else {
                        return bad(p, format!("The load on {} needs its ohms.", p.name));
                    };
                    self.put(format!("{name} {a} {b} {r:e}"));
                } else {
                    let spec = value_words(spec);
                    self.put(format!("{name} {a} {b} {spec}"));
                    self.sources.push((
                        if k == 0 {
                            p.name.clone()
                        } else {
                            format!("{}.{}", p.name, k + 1)
                        },
                        name,
                    ));
                }
            }
            return Ok(());
        }
        if let Some(text) = p.fields.get("sim.model").filter(|t| !t.trim().is_empty()) {
            let mut own = Shelf::default();
            own.add(text).map_err(|e| Trouble {
                says: format!("The model on {} cannot be read: {e}.", p.name),
                parts: vec![id],
                ..Default::default()
            })?;
            self.shelf.add(text).ok();
            if !own.subs.is_empty() {
                let low = p.value.to_lowercase();
                let mut l: Vec<_> = own.subs.iter().collect();
                // The one named like the part, or else the one written first.
                l.sort_by_key(|(n, _)| {
                    (
                        **n != low,
                        text.to_lowercase()
                            .find(&format!("subckt {n}"))
                            .unwrap_or(usize::MAX),
                    )
                });
                let (n, s) = l[0];
                let pins: Vec<String> = match p.fields.get("sim.pins") {
                    Some(t) => t
                        .split([' ', ','])
                        .filter(|t| !t.is_empty())
                        .map(String::from)
                        .collect(),
                    None => {
                        let all = sym.as_ref().map(|s| s.pins.clone()).unwrap_or_default();
                        s.pins
                            .iter()
                            .map(|q| {
                                all.iter()
                                    .find(|a| {
                                        a.name.eq_ignore_ascii_case(q)
                                            || a.pin.eq_ignore_ascii_case(q)
                                    })
                                    .map(|a| a.pin.clone())
                                    .or_else(|| {
                                        self.net.contains_key(&(id, q.as_str())).then(|| q.clone())
                                    })
                                    .unwrap_or_default()
                            })
                            .collect()
                    }
                };
                if pins.len() != s.pins.len() || pins.iter().any(String::is_empty) {
                    return bad(
                        p,
                        format!(
                            "The model of {} has the pins {}. Say which pins of the part they are, in that order.",
                            p.name,
                            s.pins.join(", ").to_uppercase()
                        ),
                    );
                }
                let nodes: Vec<String> = pins.iter().map(|q| self.node(p, q)).collect();
                self.put(format!("x#{id} {} {n}", nodes.join(" ")));
                return Ok(());
            }
        }
        // A pasted .model stands in for the usual one.
        let own = p
            .fields
            .get("sim.model")
            .and_then(|t| {
                t.lines()
                    .map(words)
                    .find(|w| w.len() > 2 && w[0].eq_ignore_ascii_case(".model"))
            })
            .map(|w| w[1].to_lowercase());
        let two = [self.node(p, "1"), self.node(p, "2")];
        let [a, b] = &two;

        if has(&[
            "mountinghole",
            "fiducial",
            "logo",
            "testpoint",
            "connector",
            "header",
            "terminal",
            "socket",
            "jack",
            "usb",
            "ground",
            "powerflag",
            "simsource",
            "antenna",
            "heatsink",
        ]) || kind == "gnd"
            || kind == "power"
            || kind.is_empty() && p.value.is_empty()
        {
            return Ok(());
        }
        if has(&["potentiometer", "trimmer"]) {
            let r = self.number(p, "ohms")?;
            let turn = p
                .fields
                .get("sim.turn")
                .and_then(|t| value(t))
                .unwrap_or(0.5)
                .clamp(0.001, 0.999);
            let c = self.node(p, "3");
            self.put(format!(
                "r#{id}_a {a} {b} {:e}\nr#{id}_b {b} {c} {:e}",
                r * turn,
                r * (1.0 - turn)
            ));
        } else if has(&["resistor", "thermistor", "heater", "lamp", "shunt"]) {
            let r = self.number(p, "ohms")?;
            if r < 0.0 {
                return bad(p, format!("{} has less than no resistance.", p.name));
            }
            self.put(format!("r#{id} {a} {b} {r:e}"));
        } else if has(&["capacitor"]) {
            let c = self.number(p, "farads")?;
            if c <= 0.0 || c > 1e4 {
                return bad(
                    p,
                    format!("{} is {} farads. Write it like 100n or 10u.", p.name, c),
                );
            }
            if c >= 0.5 && !p.value.to_uppercase().contains('F') {
                return bad(
                    p,
                    format!(
                        "{} would be {c} farads. Write 100n or 10u, with the letter for its size.",
                        p.name
                    ),
                );
            }
            let start = p
                .fields
                .get("sim.start")
                .and_then(|t| value(t))
                .map_or(String::new(), |v| format!(" ic={v:e}"));
            let end = if let Some(r) = self.field(p, &["esr"]).filter(|r| *r > 0.0) {
                self.put(format!("r#{id}_s x#{id}_s {b} {r:e}"));
                format!("x#{id}_s")
            } else {
                b.clone()
            };
            self.put(format!("c#{id} {a} {end} {c:e}{start}"));
        } else if has(&["transformer", "coupled"]) {
            // "1m:4m": the henries of the two sides.
            let l: Vec<f64> = p.value.split([':', '/']).filter_map(value).collect();
            if l.len() != 2 || l.iter().any(|v| *v <= 0.0) {
                return bad(
                    p,
                    format!(
                        "{} needs the henries of its two sides, like 1m:4m. Turns go with the square: twice the turns is four times the henries.",
                        p.name
                    ),
                );
            }
            let k = p
                .fields
                .get("sim.share")
                .and_then(|t| value(t))
                .unwrap_or(0.999);
            let r = self.field(p, &["dcr"]).unwrap_or(0.01).max(1e-6);
            let (c, d) = (self.node(p, "3"), self.node(p, "4"));
            self.put(format!("r#{id}_a {a} x#{id}_a {r:e}\nl#{id}_a x#{id}_a {b} {:e}\nr#{id}_b {c} x#{id}_b {:e}\nl#{id}_b x#{id}_b {d} {:e}\nk#{id} l#{id}_a l#{id}_b {k}", l[0], r * l[1] / l[0], l[1]));
        } else if has(&["ferrite", "fuse", "jumper", "netttie", "nettie", "link"]) {
            let r = self.field(p, &["dcr", "ohms"]).unwrap_or(0.01).max(1e-4);
            if !(kind.contains("jumper")
                && (kind.contains("open")
                    || p.fields.get("sim.switch").is_some_and(|s| s == "open")))
            {
                self.put(format!("r#{id} {a} {b} {r:e}"));
            }
        } else if has(&["inductor", "coil", "choke"]) {
            let l = self.number(p, "henries")?;
            if l <= 0.0 {
                return bad(
                    p,
                    format!("{} needs more than no henries. Write it like 10u.", p.name),
                );
            }
            let start = p
                .fields
                .get("sim.start")
                .and_then(|t| value(t))
                .map_or(String::new(), |v| format!(" ic={v:e}"));
            let from = if let Some(r) = self.field(p, &["dcr", "esr"]).filter(|r| *r > 0.0) {
                self.put(format!("r#{id}_s {a} x#{id}_s {r:e}"));
                format!("x#{id}_s")
            } else {
                a.clone()
            };
            self.put(format!("l#{id} {from} {b} {l:e}{start}"));
        } else if has(&["crystal", "resonator"]) {
            let f = self.number(p, "hertz")?;
            // In a can with four pins the crystal is on 1 and 3.
            let four = sym.as_ref().is_some_and(|s| s.pins.len() == 4);
            let b = &if four { self.node(p, "3") } else { b.clone() };
            // The usual moving part of a crystal: 5 fF, 40 ohms, with 3 pF across.
            let (c, w) = (5e-15, 2.0 * std::f64::consts::PI * f);
            self.put(format!("r#{id} {a} x#{id}_1 40\nl#{id} x#{id}_1 x#{id}_2 {:e}\nc#{id}_m x#{id}_2 {b} {c:e}\nc#{id}_p {a} {b} 3e-12", 1.0 / (w * w * c)));
            self.notes.push(format!("{} is worked out as a usual crystal of its frequency (40 ohms, 5 fF, 3 pF across). It takes many thousands of swings to start.", p.name));
        } else if has(&["battery", "cell"]) {
            let v = self.number(p, "volts")?;
            let (plus, minus) = (
                self.pin(p, &sym, &["+", "V+", "POS"], "1"),
                self.pin(p, &sym, &["-", "V-", "NEG"], "2"),
            );
            let r = self.field(p, &["esr", "ohms"]).unwrap_or(0.0);
            let from = if r > 0.0 {
                format!("x#{id}_s")
            } else {
                plus.clone()
            };
            if r > 0.0 {
                self.put(format!("r#{id} {plus} {from} {r:e}"));
            }
            self.put(format!("v#{id}_0 {from} {minus} {v:e}"));
            self.sources.push((p.name.clone(), format!("v#{id}_0")));
        } else if has(&["bridgerectifier", "diodebridge", "rectifierbridge"]) {
            let (x, y) = (
                self.pin(p, &sym, &["AC1", "~1", "AC", "~"], "1"),
                self.pin(p, &sym, &["AC2", "~2"], "2"),
            );
            let (plus, minus) = (
                self.pin(p, &sym, &["+", "DC+"], "3"),
                self.pin(p, &sym, &["-", "DC-"], "4"),
            );
            let m = own.unwrap_or_else(|| "1n4007".into());
            self.put(format!("d#{id}_1 {x} {plus} {m}\nd#{id}_2 {y} {plus} {m}\nd#{id}_3 {minus} {x} {m}\nd#{id}_4 {minus} {y} {m}"));
        } else if has(&["optocoupler", "optoisolator"]) {
            let [an, k, e, c] = [
                (&["A", "AN"][..], "1"),
                (&["K", "CA"][..], "2"),
                (&["E"][..], "3"),
                (&["C"][..], "4"),
            ]
            .map(|(n, o)| self.pin(p, &sym, n, o));
            let ctr = self.field(p, &["ctr"]).unwrap_or(1.0);
            self.put(format!("x#{id} {an} {k} {c} {e} tessel_opto ctr={ctr:e}"));
        } else if has(&["diode", "led", "zener", "schottky", "tvs", "rectifier"])
            && !has(&["photodiode"])
        {
            let (an, k) = (
                self.pin(p, &sym, &["A"], "2"),
                self.pin(p, &sym, &["K", "C"], "1"),
            );
            let light = kind.starts_with("led") || kind.ends_with("led");
            let m = if let Some(m) = own {
                m
            } else if light {
                let what = format!(
                    "{} {}",
                    p.value,
                    p.fields
                        .iter()
                        .map(|f| f.1.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                )
                .to_lowercase();
                let (n, vf) = [
                    ("infra", 1.25),
                    ("ir", 1.25),
                    ("red", 1.9),
                    ("orange", 2.0),
                    ("amber", 2.0),
                    ("yellow", 2.05),
                    ("blue", 3.1),
                    ("white", 3.1),
                    ("pink", 3.1),
                    ("green", 2.2),
                ]
                .iter()
                .find(|c| {
                    what.split(|c: char| !c.is_alphanumeric())
                        .any(|w| w.starts_with(c.0))
                })
                .copied()
                .unwrap_or(("", 2.0));
                let given = self.field(p, &["vf", "forward"]);
                if n.is_empty() && given.is_none() {
                    self.notes.push(format!("{} says no colour, so it is taken to drop 2 V. Write its colour or its volts (field vf).", p.name));
                }
                let (vf, i, r, n) = (
                    given.unwrap_or(vf),
                    self.field(p, &["if"]).unwrap_or(0.01),
                    4.0,
                    2.0,
                );
                let is = i / (((vf - i * r) / (n * 0.025865)).exp() - 1.0);
                self.put(format!(
                    ".model led_{id} d(is={is:e} n={n} rs={r} cjo=30p bv=5 ibv=1e-5)"
                ));
                format!("led_{id}")
            } else if has(&["zener", "tvs"]) {
                let Some(v) = zener(&p.value)
                    .or(self.field(p, &["vz", "voltage"]))
                    .filter(|v| *v > 0.5)
                else {
                    return bad(p, format!("{} needs its volts, like 5.1V.", p.name));
                };
                let i = self.field(p, &["iz"]).unwrap_or(5e-3);
                self.put(format!(
                    ".model zen_{id} d(is=1e-14 n=1.1 rs=2 cjo=100p bv={:e} ibv={i:e} nbv=1.5)",
                    v - 2.0 * i
                ));
                format!("zen_{id}")
            } else {
                self.pick(
                    p,
                    &["d"],
                    if has(&["schottky"]) {
                        "1n5819"
                    } else {
                        "tessel_diode"
                    },
                )
            };
            self.put(format!("d#{id} {an} {k} {m}"));
        } else if has(&["npn", "pnp"]) {
            let t = if has(&["pnp"]) { "pnp" } else { "npn" };
            let m = match own {
                Some(m) => m,
                None => self.pick(p, &[t], if t == "pnp" { "2n3906" } else { "2n3904" }),
            };
            let [b, e, c] =
                [("B", "1"), ("E", "2"), ("C", "3")].map(|(n, o)| self.pin(p, &sym, &[n], o));
            self.put(format!("q#{id} {c} {b} {e} {m}"));
        } else if has(&["nmos", "pmos", "mosfetn", "mosfetp", "nchannel", "pchannel"]) {
            let pm = has(&["pmos", "mosfetp", "pchannel"]);
            let m = if let Some(m) = own {
                m
            } else if let (Some(r), Some(v)) = (
                self.field(p, &["rds", "rds_on"]),
                self.field(p, &["vth", "vgs_th"]),
            ) {
                // Half of the ohms are the channel's, driven 4 V past where it starts.
                let kp = 1.0 / (0.5 * r * 4.0);
                self.put(format!(".model mos_{id} vdmos({} vto={:e} kp={kp:e} rd={:e} rg=3 cgs=500p cgdmax=300p cgdmin=30p cjo=200p is=1e-12 rb={:e})", if pm { "pchan" } else { "" }, if pm { -v.abs() } else { v }, r / 2.0, r / 2.0));
                format!("mos_{id}")
            } else {
                self.pick(
                    p,
                    if pm {
                        &["pmos", "vdmosp"]
                    } else {
                        &["nmos", "vdmos"]
                    },
                    if pm { "tessel_pmos" } else { "tessel_nmos" },
                )
            };
            let [g, s, d] =
                [("G", "1"), ("S", "2"), ("D", "3")].map(|(n, o)| self.pin(p, &sym, &[n], o));
            let b = self.pin(p, &sym, &["B", "BULK"], "\u{1}");
            let b = if b.starts_with("nc") { s.clone() } else { b };
            self.put(format!("m#{id} {d} {g} {s} {b} {m}"));
        } else if has(&["opamp", "comparator", "amplifier"]) {
            let comp = has(&["comparator"]);
            let m = match own {
                Some(m) => m,
                None => self.pick(
                    p,
                    &["opamp"],
                    if comp {
                        "tessel_comparator"
                    } else {
                        "tessel_opamp"
                    },
                ),
            };
            let mut supply = [
                self.pin(p, &sym, &["V+", "VCC", "VDD", "VS+", "VCC+"], "7"),
                self.pin(p, &sym, &["V-", "VEE", "VSS", "GND", "VS-", "VCC-"], "4"),
            ];
            if supply.iter().all(|s| s.starts_with("nc")) {
                self.put(format!("v#{id}_p x#{id}_p 0 15\nv#{id}_n x#{id}_n 0 -15"));
                supply = [format!("x#{id}_p"), format!("x#{id}_n")];
                self.notes.push(format!(
                    "The supply pins of {} are not joined, so it is run from plus and minus 15 V.",
                    p.name
                ));
            }
            let mut some = false;
            for u in ["", "1", "2", "3", "4", "A", "B", "C", "D"] {
                let find = |forms: &[String]| {
                    sym.iter()
                        .flat_map(|s| &s.pins)
                        .find(|q| {
                            forms
                                .iter()
                                .any(|f| q.name.replace(['_', ' '], "").eq_ignore_ascii_case(f))
                        })
                        .map(|q| self.node(p, &q.pin))
                };
                let side = |s: &str| {
                    find(&[
                        format!("IN{s}{u}"),
                        format!("IN{u}{s}"),
                        format!("{u}IN{s}"),
                        format!("{s}IN{u}"),
                        format!("{s}{u}"),
                        format!("{u}{s}"),
                    ])
                };
                if let (Some(p), Some(n), Some(o)) = (
                    side("+"),
                    side("-"),
                    find(&[format!("OUT{u}"), format!("{u}OUT"), format!("O{u}")]),
                ) {
                    some = true;
                    // A half that nothing is joined to does nothing.
                    if [&p, &n, &o].iter().all(|x| x.starts_with("nc")) {
                        continue;
                    }
                    self.put(format!(
                        "u#{id}_{u} {p} {n} {o} {} {} {m}",
                        supply[0], supply[1]
                    ));
                }
            }
            if !some {
                let [x, y, o] = [("IN+", "3"), ("IN-", "2"), ("OUT", "6")]
                    .map(|(n, o)| self.pin(p, &sym, &[n], o));
                self.put(format!(
                    "u#{id} {x} {y} {o} {} {} {m}",
                    supply[0], supply[1]
                ));
            }
        } else if has(&["regulator", "ldo"]) {
            let up = p.value.to_uppercase();
            if up.contains("LM337")
                || up.contains("79")
                    && up.find("79").is_some_and(|i| {
                        up[i + 2..]
                            .starts_with(|c: char| c.is_ascii_digit() || c == 'L' || c == 'M')
                    })
                || has(&["switching", "buck", "boost"])
            {
                self.missing.push((id, p.name.clone()));
                return Ok(());
            }
            let low = p.value.to_lowercase();
            let fam = [
                ("lm317", 1.25, 1.7, 1.5, 5e-5),
                ("1117", 0.0, 1.15, 1.0, 5e-3),
                ("78l", 0.0, 1.7, 0.1, 3e-3),
                ("78", 0.0, 2.0, 1.0, 5e-3),
                ("mcp1700", 0.0, 0.18, 0.25, 1.6e-6),
                ("ap2112", 0.0, 0.25, 0.6, 55e-6),
                ("lp2985", 0.0, 0.28, 0.15, 1e-4),
                ("ht73", 0.0, 0.1, 0.25, 4e-6),
                ("xc6206", 0.0, 0.25, 0.2, 1e-6),
            ]
            .into_iter()
            .find(|f| low.contains(f.0));
            let (_, set, drop, amps, idle) = fam.unwrap_or(("", 0.0, 0.5, 1.0, 1e-3));
            let adjust = low.contains("adj") || set > 0.0;
            let fb = self.pin(p, &sym, &["FB"], "\u{1}");
            let feedback = !fb.starts_with("nc");
            let Some(v) = self
                .field(p, &["vout", "output"])
                .filter(|_| !adjust && !feedback)
                .or(self.field(p, &["vref"]))
                .or((adjust || low.contains("lm317")).then_some(1.25))
                .or(regulator_volts(&p.value).filter(|_| !feedback))
            else {
                return bad(
                    p,
                    format!(
                        "{} does not say how many volts it gives. Write it in its value, like AMS1117-3.3, or in the field {}.",
                        p.name,
                        if feedback { "vref" } else { "vout" }
                    ),
                );
            };
            if fam.is_none() {
                self.notes.push(format!("{} is worked out as a usual linear regulator: 1 A at most and 0.5 V lost at least. Set the fields dropout and amps to its own.", p.name));
            }
            let drop = self.field(p, &["dropout"]).unwrap_or(drop);
            let amps = self.field(p, &["amps", "current"]).unwrap_or(amps);
            let (i, g, o) = (
                self.pin(p, &sym, &["VIN", "IN", "VI"], "1"),
                self.pin(p, &sym, &["GND", "ADJ", "VSS"], "2"),
                self.pin(p, &sym, &["VOUT", "OUT", "VO"], "3"),
            );
            self.put(format!(".model reg_{id} regulator(vout={v:e} drop={drop:e} imax={amps:e} iq={idle:e} fb={})", u8::from(feedback)));
            self.put(if feedback {
                format!("u#{id} {i} {g} {o} {fb} reg_{id}")
            } else {
                format!("u#{id} {i} {g} {o} reg_{id}")
            });
        } else if has(&["555", "timer"]) && (kind.contains("555") || p.value.contains("555")) {
            let pins = [
                (&["GND", "VSS"][..], "1"),
                (&["TRIG", "TR", "TRIGGER"], "2"),
                (&["OUT", "Q"], "3"),
                (&["RESET", "R", "RST"], "4"),
                (&["CTRL", "CV", "CONT"], "5"),
                (&["THR", "THRES", "THRESHOLD"], "6"),
                (&["DIS", "DISCH", "DISCHARGE"], "7"),
                (&["VCC", "VDD", "V+"], "8"),
            ]
            .map(|(n, o)| self.pin(p, &sym, n, o));
            let up = p.value.to_uppercase();
            let cmos = ["7555", "TLC", "LMC", "CMOS"]
                .iter()
                .any(|w| up.contains(w));
            self.put(format!(
                "x#{id} {} {}",
                pins.join(" "),
                if cmos { "tessel_7555" } else { "tessel_555" }
            ));
        } else if has(&["switch", "button"]) {
            // "open", "closed", "close 1m", "open 2m 5m": it changes over at each time.
            let s = p
                .fields
                .get("sim.switch")
                .map_or("open", |s| s.trim())
                .to_lowercase();
            let w: Vec<&str> = s.split_whitespace().collect();
            let times: Vec<f64> = w.iter().skip(1).filter_map(|t| value(t)).collect();
            let closed =
                w.first() == Some(&"closed") || w.first() == Some(&"open") && !times.is_empty();
            let at: String = times
                .iter()
                .take(8)
                .enumerate()
                .map(|(k, t)| format!(" t{k}={t:e}"))
                .collect();
            self.put(format!(
                ".model sw_{id} timed(closed={}{at})\nu#{id} {a} {b} sw_{id}",
                u8::from(closed)
            ));
        } else if has(&["speaker", "motor", "buzzer", "relay", "fan"])
            && (self.field(p, &["ohms", "resistance"]).is_some() || kind.contains("speaker"))
        {
            let r = self
                .field(p, &["ohms", "resistance"])
                .or(value(&p.value))
                .filter(|r| *r > 0.0)
                .unwrap_or(8.0);
            self.put(format!("r#{id} {a} {b} {r:e}"));
        } else {
            self.missing.push((id, p.name.clone()));
        }
        Ok(())
    }
}

/// Sizes in a source as people write them, turned into plain numbers.
fn value_words(s: &str) -> String {
    words(s)
        .iter()
        .map(|w| {
            if w.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c)) {
                value(w).map_or(w.clone(), |v| format!("{v:e}"))
            } else {
                w.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn is_ground(n: &str) -> bool {
    matches!(
        n.to_uppercase().as_str(),
        "GND"
            | "0"
            | "GROUND"
            | "0V"
            | "AGND"
            | "DGND"
            | "PGND"
            | "VSS"
            | "EARTH"
            | "GNDA"
            | "GNDD"
            | "GNDPWR"
    )
}

/// `cold`: a run over time in which nothing has to have settled.
pub fn build(d: &Design, celsius: f64, cold: bool) -> Result<Built, Trouble> {
    let mut net = HashMap::new();
    for (i, n) in d.nets.iter().enumerate() {
        for p in &n.pins {
            net.insert((p.part, p.pin.as_str()), i);
        }
    }
    if d.parts.is_empty() {
        return Err(
            "There is no circuit yet. Draw one on the diagram, then run it here."
                .to_string()
                .into(),
        );
    }
    let rank = |n: &str| {
        ["GND", "0", "GROUND", "0V"]
            .iter()
            .position(|g| n.eq_ignore_ascii_case(g))
            .unwrap_or(9)
    };
    let mut ground = d
        .nets
        .iter()
        .enumerate()
        .filter(|n| is_ground(&n.1.name) && !n.1.pins.is_empty())
        .min_by_key(|n| rank(&n.1.name))
        .map(|n| n.0);
    let mut notes = vec![];
    if ground.is_none() {
        // The minus of the first source will do.
        for p in &d.parts {
            let pin = p
                .fields
                .get("sim.source")
                .and_then(|s| words(s).get(1).cloned())
                .or_else(|| {
                    p.kind
                        .to_lowercase()
                        .contains("battery")
                        .then(|| "2".into())
                });
            if let Some(i) = pin.and_then(|q| net.get(&(p.id, q.as_str())).copied()) {
                notes.push(format!(
                    "No net is called GND, so volts are measured from {}.",
                    d.nets[i].name
                ));
                ground = Some(i);
                break;
            }
        }
    }
    let mut shelf = Shelf::default();
    shelf.add(MODELS)?;
    let mut m = Maker {
        d,
        net,
        ground,
        text: String::new(),
        shelf,
        notes,
        missing: vec![],
        sources: vec![],
    };
    for p in &d.parts {
        if p.fields.get("sim.skip").is_some_and(|s| s != "no") {
            m.notes
                .push(format!("{} is left out, as you chose.", p.name));
            continue;
        }
        m.part(p)?;
    }
    if !m.missing.is_empty() {
        let names: Vec<&str> = m.missing.iter().map(|p| p.1.as_str()).collect();
        let one = names.len() == 1;
        return Err(Trouble {
            says: format!(
                "There is no model for {}. Paste {} from the maker, or leave {} out of the run: then {} pins carry nothing.",
                list(&names),
                if one { "its model" } else { "their models" },
                if one { "it" } else { "them" },
                if one { "its" } else { "their" }
            ),
            parts: m.missing.iter().map(|p| p.0).collect(),
            nets: vec![],
            leave: true,
        });
    }
    if m.sources.is_empty() {
        return Err("Nothing drives this circuit. Add a source, such as 5 V between your supply net and GND.".to_string().into());
    }
    if m.ground.is_none() {
        return Err(
            "No net is ground. Call one GND, so the volts have something to be measured from."
                .to_string()
                .into(),
        );
    }
    let part_of = |name: &str| -> Option<u32> {
        name.split('#')
            .nth(1)?
            .split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse()
            .ok()
    };
    let c = Circuit::read(&m.text, &m.shelf, celsius).map_err(|e| {
        // The line names the part by its number; say its name instead.
        let id = e.rsplit("in the line").next().and_then(part_of);
        let p = id.and_then(|id| d.parts.iter().find(|p| p.id == id));
        let short = e.split(", in the line").next().unwrap_or(&e).to_string();
        Trouble {
            says: p.map_or(format!("{short}."), |p| format!("{}: {short}.", p.name)),
            parts: id.into_iter().collect(),
            ..Default::default()
        }
    })?;
    let mut notes = m.notes;
    notes.extend(c.notes.iter().map(|n| {
        match part_of(n).and_then(|i| d.parts.iter().find(|p| p.id == i)) {
            Some(p) => n
                .split_once(' ')
                .map_or(n.clone(), |r| format!("{} {}", p.name, r.1)),
            None => n.clone(),
        }
    }));
    let nets: Vec<(String, usize)> = d
        .nets
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            let at = if Some(i) == m.ground {
                0
            } else {
                c.find(&format!("n{i}"))?
            };
            Some((n.name.clone(), at))
        })
        .collect();
    let mut b = Built {
        c,
        meters: Meters::default(),
        parts: vec![],
        nets,
        notes,
        warnings: vec![],
        sources: vec![],
    };
    let pin_net = m.net;
    b.sources = m
        .sources
        .iter()
        .filter_map(|(n, e)| Some((n.clone(), b.c.elems.iter().position(|x| x.name == *e)?)))
        .collect();
    check(d, &mut b, cold, &part_of)?;
    // Every part that has elements is measured at each of its nodes.
    let mut at: BTreeMap<u32, usize> = BTreeMap::new();
    for e in &b.c.elems {
        let k = part_of(&e.name).map(|id| {
            *at.entry(id).or_insert_with(|| {
                b.parts.push((id, vec![]));
                b.meters.nodes.push(vec![]);
                b.parts.len() - 1
            })
        });
        b.meters.part.push(k.unwrap_or(usize::MAX));
    }
    let mut pins: Vec<(u32, String, usize)> = pin_net
        .iter()
        .filter_map(|((id, pin), i)| {
            let n = if Some(*i) == m.ground {
                0
            } else {
                b.c.find(&format!("n{i}"))?
            };
            Some((*id, pin.to_string(), n))
        })
        .collect();
    pins.sort_by(|a, b| (a.0, a.1.len(), &a.1).cmp(&(b.0, b.1.len(), &b.1)));
    for (id, pin, n) in pins {
        if let Some(k) = at.get(&id) {
            let l = &mut b.meters.nodes[*k];
            match l.iter().position(|x| *x == n) {
                Some(i) => b.parts[*k].1[i].push(pin),
                None => {
                    l.push(n);
                    b.parts[*k].1.push(vec![pin]);
                }
            }
        }
    }
    Ok(b)
}

pub fn list(l: &[&str]) -> String {
    match l {
        [] => String::new(),
        [a] => a.to_string(),
        [a @ .., z] => format!("{} and {z}", a.join(", ")),
    }
}

struct Groups(Vec<usize>);
impl Groups {
    fn top(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    fn join(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = (self.top(a), self.top(b));
        self.0[a.max(b)] = a.min(b);
        a != b
    }
}

/// Finds what would leave the volts or the amps open, before any sums.
fn check(
    d: &Design,
    b: &mut Built,
    cold: bool,
    part_of: &dyn Fn(&str) -> Option<u32>,
) -> Result<(), Trouble> {
    let n = b.c.names.len();
    let part = |id: u32| d.parts.iter().find(|p| p.id == id);
    // Loops of parts that each set the volts across them.
    let mut g = Groups((0..n).collect());
    let mut edges: Vec<(usize, usize, usize)> = vec![];
    for (i, e) in b.c.elems.iter().enumerate() {
        let coil = matches!(e.kind, Kind::L { .. });
        let sets = coil || matches!(e.kind, Kind::V { .. } | Kind::B { br: Some(_), .. });
        if !sets || (cold && coil) {
            continue;
        }
        let (a, c) = (e.nodes[0], e.nodes[1]);
        if g.join(a, c) {
            edges.push((a, c, i));
            continue;
        }
        // The way round through the ones before it.
        let mut way: HashMap<usize, (usize, usize)> = HashMap::from([(a, (a, i))]);
        let mut line = vec![a];
        while let Some(x) = line.pop() {
            for &(p, q, k) in &edges {
                for (p, q) in [(p, q), (q, p)] {
                    if p == x && !way.contains_key(&q) {
                        way.insert(q, (x, k));
                        line.push(q);
                    }
                }
            }
        }
        let mut round = vec![i];
        let mut x = c;
        while x != a {
            let Some(&(from, k)) = way.get(&x) else { break };
            round.push(k);
            x = from;
        }
        let mut ids: Vec<u32> = round
            .iter()
            .filter_map(|k| part_of(&b.c.elems[*k].name))
            .collect();
        ids.sort();
        ids.dedup();
        let names: Vec<&str> = ids
            .iter()
            .filter_map(|i| part(*i))
            .map(|p| p.name.as_str())
            .collect();
        let coils = round
            .iter()
            .any(|k| matches!(b.c.elems[*k].kind, Kind::L { .. }));
        let says = if names.len() == 1 && !coils {
            format!(
                "Both ends of {} are on the same net, so it is shorted. Join it to two different nets.",
                names[0]
            )
        } else if coils {
            format!(
                "{} make a loop with no resistance in it, so the amps would grow without end. Give the coil its wire resistance (field dcr), or put a resistor in the loop.",
                list(&names)
            )
        } else {
            format!(
                "{} are joined straight across each other and each wants its own volts, so there is no answer. Take one away or put a resistor between them.",
                list(&names)
            )
        };
        return Err(Trouble {
            says,
            parts: ids,
            ..Default::default()
        });
    }
    // Nodes that no steady amps can reach.
    let mut g = Groups((0..n).collect());
    for e in &b.c.elems {
        let n = &e.nodes;
        let mut join = |l: &[usize]| {
            for w in l.windows(2) {
                g.join(w[0], w[1]);
            }
        };
        match &e.kind {
            Kind::C { .. } | Kind::I { .. } | Kind::B { br: None, .. } => {}
            Kind::Q { at, .. } => join(&[n[0], at[0], at[1], n[1], n[2], at[2]]),
            Kind::M { at, .. } => {
                join(&[n[0], at[0], at[2], n[2], n[3]]);
                join(&[n[1], at[1]]);
            }
            Kind::Amp { m, stage } => {
                join(&[n[2], n[3], n[4]]);
                join(&[*stage, 0]);
                if m.rin < 1e11 {
                    join(&n[..2]);
                }
            }
            Kind::Reg(_) => join(&n[..3]),
            Kind::Timer { .. } => join(&n[5..9]),
            Kind::S { .. } => join(&n[..2]),
            _ => join(&n[..2.min(n.len())]),
        }
    }
    let mut loose: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 1..n {
        if b.c.volts[i] && g.top(i) != g.top(0) {
            loose.entry(g.top(i)).or_default().push(i);
        }
    }
    for l in loose.into_values() {
        let names: Vec<&str> = b
            .nets
            .iter()
            .filter(|n| l.contains(&n.1))
            .map(|n| n.0.as_str())
            .collect();
        let open: Vec<&String> = l
            .iter()
            .map(|i| &b.c.names[*i])
            .filter(|n| n.starts_with("nc"))
            .collect();
        if names.len() == 1 && !cold {
            let mut ids: Vec<u32> =
                b.c.elems
                    .iter()
                    .filter(|e| e.nodes.iter().any(|n| l.contains(n)))
                    .filter_map(|e| part_of(&e.name))
                    .collect();
            ids.sort();
            ids.dedup();
            return Err(Trouble {
                says: format!(
                    "Net {} is floating: only capacitors, gates or inputs touch it, so nothing says what its volts should be. Join it through a resistor to ground or to a supply.",
                    names[0]
                ),
                parts: ids,
                nets: vec![names[0].into()],
                leave: false,
            });
        }
        if cold && open.is_empty() && names.len() == 1 {
            continue;
        }
        if names.len() > 1 {
            b.warnings.push(Trouble { says: format!("{} are not joined to ground, so their volts are only right against each other.", list(&names)), nets: names.iter().map(|n| n.to_string()).collect(), ..Default::default() });
        } else {
            for o in open {
                let (id, pin) = o[2..].split_once('_').unwrap_or(("", ""));
                if let Some(p) = id.parse().ok().and_then(part) {
                    b.warnings.push(Trouble {
                        says: format!(
                            "Pin {} of {} is not joined to anything. It is taken as near 0 V.",
                            pin.to_uppercase(),
                            p.name
                        ),
                        parts: vec![p.id],
                        ..Default::default()
                    });
                }
            }
        }
        b.c.elems.push(Elem {
            name: "tie".into(),
            nodes: vec![l[0], 0],
            kind: Kind::R { ohms: 1e9 },
        });
    }
    Ok(())
}
