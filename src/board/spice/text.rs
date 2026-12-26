//! Reads circuits and makers' models written for SPICE.
use super::expr::{self, Ex, Op, Reads};
use super::parts::{Amp, Bipolar, Diode, Elem, Kind, Model, Mos, Regulator, Shape, Take, Wave};
use std::collections::HashMap;

type Known = HashMap<String, f64>;
/// The sum, what it reads, and whether it gives volts.
type Controlled = (Ex, Vec<(usize, usize)>, bool);

#[derive(Clone, Debug)]
pub struct Sub {
    pub pins: Vec<String>,
    set: Vec<(String, String)>,
    lines: Vec<String>,
    models: Vec<String>,
}

/// Models and parts made of parts, by name in small letters.
#[derive(Clone, Debug, Default)]
pub struct Shelf {
    pub subs: HashMap<String, Sub>,
    models: HashMap<String, String>,
    set: Vec<(String, String)>,
}

/// A circuit ready to be worked out. Unknown 0 is ground.
#[derive(Clone, Debug)]
pub struct Circuit {
    pub names: Vec<String>,
    /// Volts of a node, or else the amps of a branch.
    pub volts: Vec<bool>,
    pub elems: Vec<Elem>,
    pub notes: Vec<String>,
    pub kelvin: f64,
    find: HashMap<String, usize>,
}

impl Circuit {
    pub fn find(&self, name: &str) -> Option<usize> {
        self.find.get(&name.to_lowercase()).copied()
    }
    #[cfg(test)]
    pub fn elem(&self, name: &str) -> Option<&Elem> {
        self.elems
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(name))
    }
    fn unknown(&mut self, name: &str, volts: bool) -> usize {
        let name = name.to_lowercase();
        if let Some(i) = self.find.get(&name) {
            return *i;
        }
        self.names.push(name.clone());
        self.volts.push(volts);
        self.find.insert(name, self.names.len() - 1);
        self.names.len() - 1
    }
    fn note(&mut self, s: String) {
        if !self.notes.contains(&s) {
            self.notes.push(s);
        }
    }

    /// Reads a whole circuit: elements, `.model`, `.subckt` and `.param`.
    pub fn read(text: &str, shelf: &Shelf, celsius: f64) -> Result<Circuit, String> {
        let mut shelf = shelf.clone();
        let top = shelf.add(text)?;
        let mut c = Circuit {
            names: vec!["0".into()],
            volts: vec![true],
            elems: vec![],
            notes: vec![],
            kelvin: celsius + 273.15,
            find: HashMap::from([("0".into(), 0), ("gnd".into(), 0)]),
        };
        let mut known = Known::from([("temp".to_string(), celsius)]);
        settle(&shelf.set, &mut known)?;
        let mut coils = vec![];
        let scope = Scope {
            shelf: &shelf,
            within: String::new(),
            pins: HashMap::new(),
            local: &HashMap::new(),
            deep: 0,
        };
        for l in &top {
            c.line(l, &scope, &known, &mut coils)?;
        }
        for (a, b, k) in coils {
            c.couple(&a, &b, k)?;
        }
        // Everything whose amps are read must be there.
        for (i, n) in c.names.iter().enumerate() {
            if !c.volts[i]
                && !c.elems.iter().any(|e| {
                    matches!(&e.kind, Kind::V { br, .. } | Kind::L { br, .. } | Kind::B { br: Some(br), .. } if *br == i)
                })
            {
                return Err(format!("the amps in {} are read, but it is not in the circuit", &n[2..]));
            }
        }
        Ok(c)
    }

    fn couple(&mut self, a: &str, b: &str, k: f64) -> Result<(), String> {
        let coil = |c: &Self, n: &str| {
            c.elems
                .iter()
                .enumerate()
                .find_map(|(i, e)| match &e.kind {
                    Kind::L { henries, br, .. } if e.name == n => Some((i, *henries, *br)),
                    _ => None,
                })
                .ok_or(format!(
                    "the coil {n} is coupled to another, but it is not in the circuit"
                ))
        };
        let ((ia, la, ba), (ib, lb, bb)) = (coil(self, a)?, coil(self, b)?);
        if k.abs() > 1.0 {
            return Err(format!(
                "coils {a} and {b} share more than all of their field ({k})"
            ));
        }
        let m = k * (la * lb).sqrt();
        for (i, br) in [(ia, bb), (ib, ba)] {
            if let Kind::L { with, .. } = &mut self.elems[i].kind {
                with.push((br, m));
            }
        }
        Ok(())
    }

    fn line(
        &mut self,
        line: &str,
        s: &Scope,
        known: &Known,
        coils: &mut Vec<(String, String, f64)>,
    ) -> Result<(), String> {
        self.read_line(line, s, known, coils).map_err(|e| {
            if e.contains("in the line") {
                e
            } else {
                format!("{e}, in the line \"{line}\"")
            }
        })
    }

    fn read_line(
        &mut self,
        line: &str,
        s: &Scope,
        known: &Known,
        coils: &mut Vec<(String, String, f64)>,
    ) -> Result<(), String> {
        let w = words(line);
        let short = w[0].to_lowercase();
        let name = format!("{}{short}", s.within);
        let first = short.chars().next().unwrap_or(' ');
        let num = |i: usize| -> Result<f64, String> {
            let t = w.get(i).ok_or("a value is missing")?;
            expr::constant(t, known)
        };
        let set = |k: &str| -> Result<Option<f64>, String> {
            w.iter()
                .find_map(|t| t.split_once('=').filter(|p| p.0.eq_ignore_ascii_case(k)))
                .map(|p| expr::constant(p.1, known))
                .transpose()
        };
        let most = match first {
            // The bulk of a transistor may be left out.
            'q' | 'm' if w.len() > 4 && s.has(&w[4]) => 3,
            'q' | 'm' | 's' | 'e' | 'g' => 4,
            'u' => w.len().saturating_sub(2),
            'k' | 'x' => 0,
            _ => 2,
        };
        if w.len() < most + 2 {
            return Err("something is missing".into());
        }
        let mut nodes: Vec<usize> = vec![];
        for n in &w[1..=most] {
            // What a source reads is looked up later.
            if !(first == 'e' || first == 'g') || nodes.len() < 2 {
                nodes.push(self.node(s, n));
            }
        }
        let positive = |v: f64, what: &str| {
            if v > 0.0 && v.is_finite() {
                Ok(v)
            } else {
                Err(format!("{what} must be more than nought"))
            }
        };
        let kind = match first {
            'r' => {
                let v = if w[3].contains('=') {
                    set("r")?.ok_or("its ohms are missing")?
                } else {
                    num(3)?
                };
                if v == 0.0 {
                    self.note(format!(
                        "{} has no resistance, so it is taken as a thousandth of an ohm.",
                        w[0]
                    ));
                }
                Kind::R {
                    ohms: if v == 0.0 { 1e-3 } else { v },
                }
            }
            'c' => Kind::C {
                farads: if w[3].contains('=') {
                    set("c")?.ok_or("its farads are missing")?
                } else {
                    num(3)?
                },
                start: set("ic")?,
            },
            'l' => {
                let henries = positive(
                    if w[3].contains('=') {
                        set("l")?.ok_or("its henries are missing")?
                    } else {
                        num(3)?
                    },
                    "the inductance",
                )?;
                let br = self.unknown(&format!("i:{name}"), false);
                Kind::L {
                    henries,
                    br,
                    start: set("ic")?,
                    with: vec![],
                }
            }
            'k' => {
                let coil = |i: usize| {
                    w.get(i)
                        .map(|n| format!("{}{}", s.within, n.to_lowercase()))
                        .ok_or("a coil is missing")
                };
                coils.push((coil(1)?, coil(2)?, num(3)?));
                return Ok(());
            }
            'v' => {
                let br = self.unknown(&format!("i:{name}"), false);
                Kind::V {
                    wave: wave(&w[3..], known)?,
                    br,
                }
            }
            'i' => Kind::I {
                wave: wave(&w[3..], known)?,
            },
            'e' | 'g' | 'f' | 'h' | 'b' => {
                let (sum, reads, volts) = self.controlled(first, line, &w, s, known)?;
                let br = volts.then(|| self.unknown(&format!("i:{name}"), false));
                Kind::B { br, sum, reads }
            }
            'd' => {
                let m = s.model(&w[3], known)?;
                if m.kind != "d" {
                    return Err(format!("{} is not a diode model", m.name));
                }
                let mut t = Take::new(&m);
                let area = w
                    .get(4)
                    .filter(|x| !x.contains('='))
                    .map(|x| expr::constant(x, known))
                    .transpose()?
                    .or(set("area")?)
                    .unwrap_or(1.0)
                    * set("m")?.unwrap_or(1.0);
                let d = Diode::new(&mut t, positive(area, "the area")?, self.kelvin);
                self.unread(&m, &t);
                if d.rs > 0.0 {
                    let inside = self.unknown(&format!("{name}:a"), true);
                    self.elems.push(Elem {
                        name: name.clone(),
                        nodes: vec![nodes[0], inside],
                        kind: Kind::R { ohms: d.rs },
                    });
                    nodes[0] = inside;
                }
                Kind::D(Box::new(d))
            }
            'q' => {
                // Q c b e [bulk] model
                let at = most + 1;
                let m = s.model(w.get(at).ok_or("its model is missing")?, known)?;
                if m.kind != "npn" && m.kind != "pnp" {
                    return Err(format!("{} is not a transistor model", m.name));
                }
                let mut t = Take::new(&m);
                let area = w
                    .get(at + 1)
                    .filter(|x| !x.contains('='))
                    .map(|x| expr::constant(x, known))
                    .transpose()?
                    .or(set("area")?)
                    .unwrap_or(1.0)
                    * set("m")?.unwrap_or(1.0);
                let q = Bipolar::new(&mut t, positive(area, "the area")?, self.kelvin);
                self.unread(&m, &t);
                nodes.truncate(3);
                let at = self.inside(&name, &nodes, [q.rc, q.rb, q.re]);
                Kind::Q {
                    m: Box::new(q),
                    at,
                    pnp: m.kind == "pnp",
                }
            }
            'm' => {
                let at = most + 1;
                let m = s.model(w.get(at).ok_or("its model is missing")?, known)?;
                if at == 4 {
                    nodes.push(nodes[2]);
                }
                let power = m.kind == "vdmos" || m.kind == "vdmosp";
                if !power && m.kind != "nmos" && m.kind != "pmos" {
                    return Err(format!("{} is not a MOSFET model", m.name));
                }
                let pmos = m.kind == "pmos" || m.kind == "vdmosp";
                let mut t = Take::new(&m);
                let areas = [
                    set("ad")?.unwrap_or(0.0),
                    set("as")?.unwrap_or(0.0),
                    set("pd")?.unwrap_or(0.0),
                    set("ps")?.unwrap_or(0.0),
                ];
                let (wd, l) = (
                    set("w")?.or(t.maybe("w")).unwrap_or(1e-4),
                    set("l")?.or(t.maybe("l")).unwrap_or(1e-4),
                );
                let q = Mos::new(
                    &mut t,
                    wd,
                    l,
                    areas,
                    set("m")?.unwrap_or(1.0),
                    power,
                    if pmos { -1.0 } else { 1.0 },
                    self.kelvin,
                )?;
                self.unread(&m, &t);
                let at = self.inside(&name, &[nodes[0], nodes[1], nodes[2]], [q.rd, q.rg, q.rs]);
                Kind::M {
                    m: Box::new(q),
                    at,
                    pmos,
                }
            }
            's' => {
                let m = s.model(&w[5], known)?;
                let mut t = Take::new(&m);
                let (on, off) = (t.get("ron", 1.0), t.get("roff", 1e6));
                let (low, high, latch) = match (t.maybe("von"), t.maybe("voff")) {
                    (Some(a), b) => (b.unwrap_or(0.0), a, false),
                    (None, _) => {
                        let (vt, vh) = (t.get("vt", 0.0), t.get("vh", 0.0));
                        if vh > 0.0 {
                            (vt - vh, vt + vh, true)
                        } else {
                            let w = vh.abs().max(1e-3 * vt.abs().max(1.0));
                            (vt - w, vt + w, false)
                        }
                    }
                };
                self.unread(&m, &t);
                // A switch that closes as the volts fall is one that opens as they rise.
                let (on, off, low, high) = if low > high {
                    (off, on, high, low)
                } else {
                    (on, off, low, high)
                };
                Kind::S {
                    on: positive(on, "its resistance")?,
                    off: positive(off, "its resistance")?,
                    low,
                    high,
                    latch,
                }
            }
            // Tessel's own: parts no SPICE letter stands for.
            'u' => {
                let m = s.model(w.last().unwrap(), known)?;
                let mut t = Take::new(&m);
                let kind = match m.kind.as_str() {
                    "opamp" => Kind::Amp {
                        m: Amp::new(&mut t),
                        stage: self.unknown(&format!("{name}:s"), true),
                    },
                    "regulator" => Kind::Reg(Regulator::new(&mut t)),
                    "timer" => Kind::Timer {
                        rout: t.get("rout", 10.0),
                        top: t.get("top", 1.2),
                        rdis: t.get("rdis", 10.0),
                    },
                    "timed" => {
                        let mut at: Vec<f64> = (0..8)
                            .filter_map(|k| {
                                t.maybe(["t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7"][k])
                            })
                            .collect();
                        at.sort_by(f64::total_cmp);
                        Kind::T {
                            on: t.get("ron", 0.01),
                            off: t.get("roff", 1e9),
                            closed: t.get("closed", 0.0) > 0.5,
                            at,
                        }
                    }
                    x => return Err(format!("\"{x}\" is not a kind of part known here")),
                };
                self.unread(&m, &t);
                kind
            }
            'x' => {
                if s.deep > 20 {
                    return Err("parts are made of each other without end".into());
                }
                let end = w
                    .iter()
                    .position(|t| t.contains('=') || t.eq_ignore_ascii_case("params:"))
                    .unwrap_or(w.len());
                let sub = s
                    .shelf
                    .subs
                    .get(&w[end - 1].to_lowercase())
                    .ok_or(format!("there is no model called {}", w[end - 1]))?;
                let given: Vec<usize> = w[1..end - 1].iter().map(|n| self.node(s, n)).collect();
                if given.len() != sub.pins.len() {
                    return Err(format!(
                        "{} has {} pins and {} are joined",
                        w[end - 1],
                        sub.pins.len(),
                        given.len()
                    ));
                }
                let mut inner = Known::from([("temp".to_string(), known["temp"])]);
                settle(&s.shelf.set, &mut inner)?;
                for t in &w[end..] {
                    if let Some((k, v)) = t.split_once('=') {
                        inner.insert(k.to_lowercase(), expr::constant(v, known)?);
                    }
                }
                let told: Vec<String> = inner.keys().cloned().collect();
                let rest: Vec<_> = sub
                    .set
                    .iter()
                    .filter(|p| {
                        !told.contains(&p.0)
                            || s.shelf.set.iter().any(|q| q.0 == p.0)
                                && !w[end..].iter().any(|t| {
                                    t.split_once('=')
                                        .is_some_and(|q| q.0.eq_ignore_ascii_case(&p.0))
                                })
                    })
                    .cloned()
                    .collect();
                settle(&rest, &mut inner)?;
                let local = by_name(&sub.models)?;
                let scope = Scope {
                    shelf: s.shelf,
                    within: format!("{name}."),
                    pins: sub.pins.iter().cloned().zip(given).collect(),
                    local: &local,
                    deep: s.deep + 1,
                };
                for l in &sub.lines {
                    self.line(l, &scope, &inner, coils)?;
                }
                return Ok(());
            }
            _ => {
                return Err(format!(
                    "parts that start with \"{}\" are not known here",
                    first.to_uppercase()
                ));
            }
        };
        if self
            .elems
            .iter()
            .any(|e| e.name == name && !matches!(e.kind, Kind::R { .. }))
        {
            return Err(format!("there are two parts called {}", w[0]));
        }
        self.elems.push(Elem { name, nodes, kind });
        Ok(())
    }

    fn unread(&mut self, m: &Model, t: &Take) {
        let l = t.unread();
        if !l.is_empty() {
            self.note(format!(
                "The model {} also gives {}, which this solver leaves out.",
                m.name.to_uppercase(),
                l.join(", ")
            ));
        }
    }
    /// Nodes behind the resistance of the leads.
    fn inside(&mut self, name: &str, nodes: &[usize], ohms: [f64; 3]) -> [usize; 3] {
        [0, 1, 2].map(|i| {
            if ohms[i] > 0.0 {
                self.unknown(&format!("{name}:{i}"), true)
            } else {
                nodes[i]
            }
        })
    }
    fn node(&mut self, s: &Scope, n: &str) -> usize {
        let n = n.to_lowercase();
        if let Some(i) = s.pins.get(&n) {
            return *i;
        }
        if n == "0" || n == "gnd" || n.starts_with("$g_") || s.within.is_empty() {
            return self.unknown(&n, true);
        }
        self.unknown(&format!("{}{n}", s.within), true)
    }

    /// E, G, F, H and B: volts or amps worked out from others.
    fn controlled(
        &mut self,
        first: char,
        line: &str,
        w: &[String],
        s: &Scope,
        known: &Known,
    ) -> Result<Controlled, String> {
        let mut volts = first == 'e' || first == 'h';
        let mut reads: Vec<Reads> = vec![];
        let low = line.to_lowercase();
        let after = |k: &str| {
            low.find(k)
                .map(|i| low[i + k.len()..].trim_start())
                .filter(|r| r.starts_with('='))
                .map(|r| r[1..].trim().to_string())
        };
        let third = w[3].to_lowercase();
        let sum = if first == 'b' {
            let v = after("v");
            volts = low
                .split_whitespace()
                .nth(3)
                .is_some_and(|t| t.starts_with('v'));
            let r = if volts { v } else { after("i") };
            // "B1 a b V=..." : the first "v=" or "i=" after the nodes.
            let tail = low
                .splitn(4, char::is_whitespace)
                .nth(3)
                .unwrap_or("")
                .trim_start()
                .to_string();
            let r = tail
                .split_once('=')
                .map(|p| p.1.trim().to_string())
                .or(r)
                .ok_or("its sum is missing")?;
            expr::read(&r, known, &mut reads)?
        } else if third.starts_with("value") {
            expr::read(
                &after("value").ok_or("its sum is missing")?,
                known,
                &mut reads,
            )?
        } else if third.starts_with("table") {
            // TABLE {sum} = (x, y) (x, y)
            let r = low[low.find("table").unwrap() + 5..]
                .trim_start()
                .trim_start_matches('=');
            let (e, pts) = r.split_once('=').ok_or("the table has no points")?;
            let e = expr::read(e, known, &mut reads)?;
            let mut a = vec![e];
            for p in words(pts) {
                a.push(Ex::Num(expr::constant(&p, known)?));
            }
            if a.len() < 5 || a.len() % 2 == 0 {
                return Err("the table needs pairs of numbers".into());
            }
            Ex::Fun("table".into(), a)
        } else if third.starts_with("laplace") || third.starts_with("freq") {
            return Err(format!("{} is not known here", third.to_uppercase()));
        } else {
            // Linear, or POLY(n).
            let amps = first == 'f' || first == 'h';
            let (n, mut i) = if third == "poly" {
                (expr::constant(&w[4], known)? as usize, 5)
            } else {
                (1, 3)
            };
            let mut vars = vec![];
            for _ in 0..n {
                let get = |i: usize| w.get(i).cloned().ok_or("what it reads is missing");
                vars.push(reads.len());
                if amps {
                    reads.push(Reads::Amps(get(i)?.to_lowercase()));
                    i += 1;
                } else {
                    reads.push(Reads::Volts(
                        get(i)?.to_lowercase(),
                        get(i + 1)?.to_lowercase(),
                    ));
                    i += 2;
                }
            }
            let k: Vec<f64> = w[i.min(w.len())..]
                .iter()
                .filter(|t| !t.contains('='))
                .map(|t| expr::constant(t, known))
                .collect::<Result<_, _>>()?;
            if k.is_empty() {
                return Err("its gain is missing".into());
            }
            let mul = |a: Ex, b: Ex| Ex::Bin(Op::Mul, Box::new(a), Box::new(b));
            if third != "poly" {
                mul(Ex::Num(k[0]), Ex::Var(0))
            } else {
                // One number alone for one input is its gain, as SPICE has it.
                let k = if k.len() == 1 && n == 1 {
                    vec![0.0, k[0]]
                } else {
                    k
                };
                let mut e = Ex::Num(k[0]);
                let mut terms: Vec<Vec<usize>> = (0..n).map(|v| vec![v]).collect();
                for (at, c) in k[1..].iter().enumerate() {
                    if at == terms.len() {
                        let last = terms[at - 1].len();
                        let more: Vec<Vec<usize>> = terms
                            .iter()
                            .filter(|t| t.len() == last)
                            .flat_map(|t| {
                                (*t.last().unwrap()..n)
                                    .map(|v| [t.clone(), vec![v]].concat())
                                    .collect::<Vec<_>>()
                            })
                            .collect();
                        terms.extend(more);
                    }
                    if *c != 0.0 {
                        let t = terms[at]
                            .iter()
                            .fold(Ex::Num(*c), |e, v| mul(e, Ex::Var(vars[*v])));
                        e = Ex::Bin(Op::Add, Box::new(e), Box::new(t));
                    }
                }
                e
            }
        };
        let reads = reads
            .into_iter()
            .map(|r| match r {
                Reads::Volts(a, b) => (self.node(s, &a), self.node(s, &b)),
                Reads::Amps(v) => (self.unknown(&format!("i:{}{v}", s.within), false), 0),
            })
            .collect();
        Ok((sum, reads, volts))
    }
}

struct Scope<'a> {
    shelf: &'a Shelf,
    within: String,
    pins: HashMap<String, usize>,
    local: &'a HashMap<String, String>,
    deep: usize,
}
impl Scope<'_> {
    fn text(&self, n: &str) -> Option<&String> {
        let n = n.to_lowercase();
        self.local.get(&n).or_else(|| self.shelf.models.get(&n))
    }
    fn has(&self, n: &str) -> bool {
        self.text(n).is_some()
    }
    fn model(&self, n: &str, known: &Known) -> Result<Model, String> {
        let t = self
            .text(n)
            .ok_or(format!("there is no model called {n}"))?;
        model(t, known, |base| self.text(base).cloned())
    }
}

fn model(
    line: &str,
    known: &Known,
    other: impl Fn(&str) -> Option<String> + Copy,
) -> Result<Model, String> {
    let w = words(line);
    if w.len() < 3 {
        return Err(format!("the model line \"{line}\" is not whole"));
    }
    let mut m = Model {
        name: w[1].to_lowercase(),
        kind: w[2].to_lowercase(),
        p: HashMap::new(),
    };
    let mut rest = &w[3..];
    if let Some(base) = m.kind.strip_prefix("ako:") {
        let b = other(base).ok_or(format!("there is no model called {base}"))?;
        let b = model(&b, known, other)?;
        (m.kind, m.p) = (b.kind, b.p);
        rest = &rest[usize::from(rest.first().is_some_and(|t| !t.contains('=')))..];
    }
    for t in rest {
        if let Some((k, v)) = t.split_once('=') {
            // Words such as mfg=Onsemi are not figures.
            if let Ok(v) = expr::constant(v, known) {
                m.p.insert(k.to_lowercase(), v);
            } else if v.starts_with('{') {
                expr::constant(v, known)?;
            }
        } else if t.eq_ignore_ascii_case("pchan") {
            m.kind = "vdmosp".into();
        }
    }
    Ok(m)
}

fn by_name(models: &[String]) -> Result<HashMap<String, String>, String> {
    models
        .iter()
        .map(|m| {
            Ok((
                words(m)
                    .get(1)
                    .ok_or("a .model line has no name")?
                    .to_lowercase(),
                m.clone(),
            ))
        })
        .collect()
}

/// Works out parameters that may need each other, in any order.
fn settle(set: &[(String, String)], known: &mut Known) -> Result<(), String> {
    let mut left: Vec<_> = set.iter().collect();
    while !left.is_empty() {
        let n = left.len();
        let mut why = String::new();
        left.retain(|(k, v)| match expr::constant(v, known) {
            Ok(v) => {
                known.insert(k.clone(), v);
                false
            }
            Err(e) => {
                why = e;
                true
            }
        });
        if left.len() == n {
            return Err(why);
        }
    }
    Ok(())
}

impl Shelf {
    /// Puts models on the shelf and gives back the lines that are parts.
    pub fn add(&mut self, text: &str) -> Result<Vec<String>, String> {
        let mut lines: Vec<String> = vec![];
        for l in text.lines() {
            let l = l.split(';').next().unwrap_or("");
            let l = l.split(" $").next().unwrap_or("").trim();
            if l.is_empty() || l.starts_with('*') {
                continue;
            }
            if let Some(more) = l.strip_prefix('+') {
                let last = lines
                    .last_mut()
                    .ok_or("the text starts with a line that goes on from another")?;
                last.push(' ');
                last.push_str(more);
            } else {
                lines.push(l.into());
            }
        }
        let mut top = vec![];
        let mut open: Vec<(String, Sub)> = vec![];
        for l in lines {
            let low = l.to_lowercase();
            let sets = |l: &str| -> Vec<(String, String)> {
                words(l)
                    .iter()
                    .filter_map(|t| t.split_once('='))
                    .map(|(k, v)| (k.to_lowercase(), v.to_string()))
                    .collect()
            };
            if low.starts_with(".subckt") {
                let w = words(&l);
                let end = w
                    .iter()
                    .position(|t| t.contains('=') || t.eq_ignore_ascii_case("params:"))
                    .unwrap_or(w.len());
                if end < 2 {
                    return Err("a .subckt line has no name".into());
                }
                let pins = w[2..end].iter().map(|p| p.to_lowercase()).collect();
                open.push((
                    w[1].to_lowercase(),
                    Sub {
                        pins,
                        set: sets(&l),
                        lines: vec![],
                        models: vec![],
                    },
                ));
            } else if low.starts_with(".ends") {
                let (n, s) = open.pop().ok_or("there is an .ends without a .subckt")?;
                self.subs.insert(n, s);
            } else if low.starts_with(".model") {
                if let Some((_, s)) = open.last_mut() {
                    s.models.push(l);
                } else {
                    self.models.extend(by_name(&[l])?);
                }
            } else if low.starts_with(".param") {
                match open.last_mut() {
                    Some((_, s)) => s.set.extend(sets(&l)),
                    None => self.set.extend(sets(&l)),
                }
            } else if low.starts_with('.') {
                // .end, .options, .lib and the like change nothing here.
            } else if let Some((_, s)) = open.last_mut() {
                s.lines.push(l);
            } else {
                top.push(l);
            }
        }
        if let Some((n, _)) = open.first() {
            return Err(format!("the .subckt {n} has no .ends"));
        }
        Ok(top)
    }
    /// What kind a model is: "npn", "d".
    pub fn kind(&self, n: &str) -> Option<String> {
        words(self.models.get(&n.to_lowercase())?)
            .get(2)
            .map(|k| k.to_lowercase())
    }
}

/// Splits a line at spaces, commas and brackets, and keeps "a=b" and what is
/// in curly brackets or quotes together.
pub fn words(l: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut now = String::new();
    let (mut deep, mut quote) = (0, false);
    for c in l.chars() {
        match c {
            '{' => deep += 1,
            '}' => deep -= 1,
            '\'' => {
                quote = !quote;
                now.push(if quote { '{' } else { '}' });
                continue;
            }
            '"' => continue,
            _ if deep > 0 || quote => {}
            _ if c.is_whitespace() || ",()".contains(c) => {
                if !now.is_empty() {
                    out.push(std::mem::take(&mut now));
                }
                continue;
            }
            '=' if now.is_empty() && !out.is_empty() => now = out.pop().unwrap(),
            _ => {}
        }
        if !now.is_empty() || out.last().is_none_or(|w| !w.ends_with('=')) || c == '=' {
            now.push(c);
        } else {
            now = out.pop().unwrap();
            now.push(c);
        }
    }
    if !now.is_empty() {
        out.push(now);
    }
    out
}

/// "DC 5 AC 1 90 SIN(0 1 1k)" and its like.
pub fn wave(w: &[String], known: &Known) -> Result<Wave, String> {
    let mut out = Wave {
        dc: None,
        ac: (0.0, 0.0),
        shape: Shape::Steady,
    };
    let mut i = 0;
    let run = |from: usize| -> Vec<f64> {
        w[from.min(w.len())..]
            .iter()
            .map_while(|t| expr::constant(t, known).ok())
            .collect()
    };
    while i < w.len() {
        let k = w[i].to_lowercase();
        let v = run(i + 1);
        let g = |k: usize, or: f64| v.get(k).copied().unwrap_or(or);
        i += 1 + v.len();
        match k.as_str() {
            "dc" => {
                out.dc = Some(*v.first().ok_or("DC has no value")?);
                i -= v.len() - 1;
            }
            "ac" => {
                out.ac = (g(0, 1.0), g(1, 0.0));
                i -= v.len().saturating_sub(2);
            }
            "sin" | "sine" => {
                if g(2, 0.0) <= 0.0 {
                    return Err("a sine needs its middle, height and frequency: SIN(0 1 1k)".into());
                }
                out.shape = Shape::Sine {
                    mid: g(0, 0.0),
                    high: g(1, 0.0),
                    hz: g(2, 0.0),
                    delay: g(3, 0.0),
                    decay: g(4, 0.0),
                    degrees: g(5, 0.0),
                };
            }
            "pulse" => {
                if v.len() < 2 {
                    return Err("a pulse needs its two levels: PULSE(0 5 0 1n 1n 5u 10u)".into());
                }
                let period = g(6, 0.0);
                let width = g(5, if period > 0.0 { period / 2.0 } else { 1e30 });
                // An edge that takes no time has no answer, so it gets a little.
                let least = if period > 0.0 {
                    period * 1e-5
                } else if width < 1e29 {
                    width * 1e-4
                } else {
                    1e-9
                };
                let (rise, fall) = (g(3, 0.0), g(4, 0.0));
                let (rise, fall) = (
                    if rise > 0.0 { rise } else { least },
                    if fall > 0.0 { fall } else { least },
                );
                if period > 0.0 && rise + fall + width > period * (1.0 + 1e-4) {
                    return Err("the pulse is longer than its period".into());
                }
                out.shape = Shape::Pulse {
                    low: v[0],
                    high: v[1],
                    delay: g(2, 0.0),
                    rise,
                    fall,
                    width,
                    period,
                };
            }
            "pwl" => {
                let mut p: Vec<(f64, f64)> = v.chunks_exact(2).map(|c| (c[0], c[1])).collect();
                if p.is_empty() || v.len() % 2 == 1 {
                    return Err("points come in pairs of a time and a value: PWL(0 0 1m 5)".into());
                }
                for k in 1..p.len() {
                    if p[k].0 < p[k - 1].0 {
                        return Err("the times of the points must go up".into());
                    }
                    if p[k].0 == p[k - 1].0 {
                        p[k].0 += 1e-9 * p[k].0.abs().max(1e-3);
                    }
                }
                out.shape = Shape::Points(p);
            }
            "exp" => {
                out.shape = Shape::Exp {
                    low: g(0, 0.0),
                    high: g(1, 0.0),
                    d1: g(2, 0.0),
                    t1: g(3, 1e-6).max(1e-15),
                    d2: g(4, 1e30),
                    t2: g(5, 1e-6).max(1e-15),
                }
            }
            _ => {
                if out.dc.is_some() {
                    return Err(format!("\"{k}\" is not a kind of source known here"));
                }
                out.dc = Some(expr::constant(&k, known)?);
                i -= v.len();
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_split_and_waves_read() {
        assert_eq!(
            words("D1 a  b DX(IS = 1n, N=2) {a + b} V='x y'"),
            ["D1", "a", "b", "DX", "IS=1n", "N=2", "{a + b}", "V={x y}"]
        );
        let w = wave(&words("DC 2 AC 1 90 SIN(0 1 1k)"), &Known::new()).unwrap();
        assert_eq!((w.dc, w.ac), (Some(2.0), (1.0, 90.0)));
        assert!((w.at(0.25e-3) - 1.0).abs() < 1e-12);
        let p = wave(&words("PULSE(0 5 1u 1n 1n 4u 10u)"), &Known::new()).unwrap();
        assert_eq!(
            (p.at(0.0), p.at(3e-6), p.at(8e-6), p.at(13e-6)),
            (0.0, 5.0, 0.0, 5.0)
        );
        assert!(wave(&words("wobble 3"), &Known::new()).is_err());
    }

    #[test]
    fn a_makers_subcircuit_opens_up() {
        let c = Circuit::read(
            "* a part made of parts\n.subckt half in out PARAMS: r=1k\n.param twice={2*r}\nR1 in mid {r}\nR2 mid out {twice}\n+ \nD1 mid 0 dd\n.model dd d(is=1e-15\n+ rs=2)\n.ends\nV1 a 0 5\nX1 a b half r=2k\nRL b 0 1k\nE1 c 0 POLY(2) a 0 b 0 1 2 3 0 0 4",
            &Shelf::default(), 27.0,
        ).unwrap();
        assert!(matches!(c.elem("x1.r2").unwrap().kind, Kind::R { ohms } if ohms == 4000.0));
        assert!(c.find("x1.mid").is_some() && c.elem("x1.d1").is_some());
        let Kind::B { sum, .. } = &c.elem("e1").unwrap().kind else {
            panic!()
        };
        // 1 + 2a + 3b + 0a² + 0ab + 4b²
        assert_eq!(sum.at(&[1.0, 2.0], 0, 0.0).v, 1.0 + 2.0 + 6.0 + 16.0);
        let e = Circuit::read("R1 a 0 zz", &Shelf::default(), 27.0).unwrap_err();
        assert!(e.contains("zz") && e.contains("R1"), "{e}");
    }
}
