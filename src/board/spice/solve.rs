//! Works a circuit out: standing still, over time, over frequency, and its noise.
//!
//! Every part gives amps f(x) and charges q(x); what is solved is
//! f(x) + dq/dt = 0 at every node, with one more line for each source and coil.
use super::parts::{Kind, Sheet, Wave};
use super::sparse::{Complex, Lu, Pattern, cx};
use super::text::Circuit;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};

const RELATIVE: f64 = 1e-4;
const VOLTS: f64 = 1e-7;
const AMPS: f64 = 1e-12;
const COULOMBS: f64 = 1e-15;
/// How far a charge may bend away in one step.
const CURVE: f64 = 2e-4;
const NOWHERE: usize = usize::MAX;
pub const STOPPED: &str = "Stopped.";

pub struct Solver<'a> {
    pub c: &'a Circuit,
    n: usize,
    pub x: Vec<f64>,
    /// Which latched parts are on.
    pub on: Vec<bool>,
    last: Vec<f64>,
    f: Vec<f64>,
    busy: Vec<f64>,
    g: Vec<(usize, usize, f64)>,
    q: Vec<f64>,
    rows: Vec<(usize, usize)>,
    ch: Vec<(usize, usize, f64)>,
    /// Where each part's charges start.
    first: Vec<usize>,
    pattern: Pattern,
    slots: Vec<usize>,
    lu: Option<Lu<f64>>,
    a: Vec<f64>,
    stop: &'a AtomicBool,
    pub tries: usize,
}

/// How the charges move over a step: dq/dt = by * q + past.
struct Move<'a> {
    by: f64,
    past: &'a [f64],
}

struct At {
    t: f64,
    still: bool,
    scale: f64,
    /// From every node to ground, to help a hard start.
    gmin: f64,
    /// Holds every unknown near where it was, by this much.
    tie: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Trace {
    /// Seconds, hertz, or what was swept.
    pub at: Vec<f64>,
    /// Every unknown at each of them.
    pub x: Vec<Vec<f64>>,
    /// Amps into the pins of each part and the watts it takes, as `loads` gives them.
    pub amps: Vec<Vec<f64>>,
    /// There were too many swings to keep them all: the oldest are gone.
    pub cut: bool,
}

/// Which pins of which parts have their amps kept: element groups and nodes.
#[derive(Clone, Debug, Default)]
pub struct Meters {
    /// For each element, its part, or `NOWHERE`.
    pub part: Vec<usize>,
    /// For each part, the nodes it stands on.
    pub nodes: Vec<Vec<usize>>,
}
impl Meters {
    pub fn width(&self) -> usize {
        self.nodes.iter().map(|n| n.len() + 1).sum()
    }
}

#[derive(Clone, Debug)]
pub struct Over {
    pub seconds: f64,
    /// The longest step, or 0 to leave it to the solver.
    pub step: f64,
    /// Everything starts empty instead of settled.
    pub cold: bool,
    pub gear: bool,
    /// Keep nothing before this.
    pub from: f64,
}

impl<'a> Solver<'a> {
    pub fn new(c: &'a Circuit, stop: &'a AtomicBool) -> Result<Self, String> {
        let n = c.names.len();
        let memory: usize = c.elems.iter().map(|e| e.memory()).sum();
        let mut s = Solver {
            c,
            n,
            x: vec![0.0; n],
            on: vec![false; c.elems.len()],
            last: vec![0.0; memory],
            f: vec![0.0; n],
            busy: vec![0.0; n],
            g: vec![],
            q: vec![],
            rows: vec![],
            ch: vec![],
            first: vec![],
            pattern: Pattern::default(),
            slots: vec![],
            lu: None,
            a: vec![],
            stop,
            tries: 0,
        };
        s.load(
            &At {
                t: 0.0,
                still: true,
                scale: 1.0,
                gmin: 0.0,
                tie: 0.0,
            },
            true,
        );
        // The order of the entries never changes, so where each goes is kept.
        let mut at = vec![];
        let mut which = vec![];
        let mut put = |r: usize, c: usize| {
            if r == 0 || c == 0 {
                which.push(NOWHERE);
            } else {
                which.push(at.len());
                at.push((r - 1, c - 1));
            }
        };
        for &(r, c, _) in &s.g {
            put(r, c);
        }
        for &(k, c, _) in &s.ch {
            put(s.rows[k].0, c);
            put(s.rows[k].1, c);
        }
        for i in 1..n {
            put(i, i);
        }
        let (p, slot) = Pattern::new(n - 1, &at);
        s.pattern = p;
        s.slots = which
            .iter()
            .map(|w| if *w == NOWHERE { NOWHERE } else { slot[*w] })
            .collect();
        Ok(s)
    }

    /// Goes through every part at x. True when a junction was held back.
    fn load(&mut self, at: &At, exact: bool) -> bool {
        self.f.fill(0.0);
        self.busy.fill(0.0);
        self.g.clear();
        self.q.clear();
        self.rows.clear();
        self.ch.clear();
        self.first.clear();
        let mut s = Sheet {
            x: &self.x,
            t: at.t,
            still: at.still,
            scale: at.scale,
            gmin: 1e-12,
            last: if exact { None } else { Some(&mut self.last) },
            at: 0,
            held: false,
            f: &mut self.f,
            busy: &mut self.busy,
            g: &mut self.g,
            q: &mut self.q,
            rows: &mut self.rows,
            c: &mut self.ch,
        };
        for (e, on) in self.c.elems.iter().zip(&self.on) {
            self.first.push(s.q.len());
            e.load(&mut s, *on);
        }
        s.held
    }

    /// The lines of numbers for the amps `f` and charges, added up.
    fn fill(&mut self, by: f64, diag: impl Fn(usize) -> f64) {
        self.a.clear();
        self.a.resize(self.pattern.len(), 0.0);
        let mut k = 0;
        for &(_, _, v) in &self.g {
            if self.slots[k] != NOWHERE {
                self.a[self.slots[k]] += v;
            }
            k += 1;
        }
        for &(_, _, v) in &self.ch {
            for s in [by * v, -by * v] {
                if self.slots[k] != NOWHERE {
                    self.a[self.slots[k]] += s;
                }
                k += 1;
            }
        }
        for i in 1..self.n {
            self.a[self.slots[k]] += diag(i);
            k += 1;
        }
    }

    fn halt(&self) -> Result<(), String> {
        if self.stop.load(Ordering::Relaxed) {
            Err(STOPPED.into())
        } else {
            Ok(())
        }
    }

    /// Newton's way to the answer from where x is. The answer is where it settles.
    fn settle(&mut self, at: &At, m: &Move, most: usize) -> Result<(), String> {
        let from = if at.tie > 0.0 { self.x.clone() } else { vec![] };
        let mut near = false;
        for _ in 0..most {
            self.halt()?;
            self.tries += 1;
            let held = self.load(at, false);
            for (k, &(a, b)) in self.rows.iter().enumerate() {
                let i = m.by * self.q[k] + m.past.get(k).copied().unwrap_or(0.0);
                self.f[a] += i;
                self.f[b] -= i;
                self.busy[a] += i.abs();
                self.busy[b] += i.abs();
            }
            let volts = &self.c.volts;
            let hold = |i: usize| if volts[i] { at.gmin + at.tie } else { -at.tie };
            for i in 1..self.n {
                if volts[i] {
                    self.f[i] += at.gmin * self.x[i];
                }
                if at.tie > 0.0 {
                    self.f[i] += if volts[i] { at.tie } else { -at.tie } * (self.x[i] - from[i]);
                }
            }
            if near
                && !held
                && (1..self.n).all(|i| {
                    self.f[i].abs() <= RELATIVE * self.busy[i] + if volts[i] { AMPS } else { VOLTS }
                })
            {
                return Ok(());
            }
            self.fill(m.by, hold);
            let again = self
                .lu
                .as_mut()
                .is_some_and(|l| l.again(&self.pattern, &self.a));
            if !again {
                self.lu =
                    Some(Lu::new(&self.pattern, &self.a).map_err(|i| self.c.names[i + 1].clone())?);
            }
            let mut b: Vec<f64> = self.f[1..].iter().map(|v| -v).collect();
            self.lu.as_ref().unwrap().solve(&mut b);
            if b.iter().any(|v| !v.is_finite() || v.abs() > 1e15) {
                self.lu = None;
                return Err(String::new());
            }
            near = true;
            for i in 1..self.n {
                let (old, new) = (self.x[i], self.x[i] + b[i - 1]);
                let room = RELATIVE * old.abs().max(new.abs())
                    + if volts[i] { VOLTS } else { AMPS.max(1e-9) };
                near &= b[i - 1].abs() <= room;
                self.x[i] = new;
            }
        }
        Err(String::new())
    }

    /// The still point. Tries straight on, then with help, and says why not.
    pub fn still(&mut self, t: Option<f64>) -> Result<(), String> {
        let first = self.x.clone();
        for round in 0..12 {
            self.still_once(t, &first)?;
            // Latched parts may click over for the volts found.
            let mut moved = false;
            for (e, on) in self.c.elems.iter().zip(&mut self.on) {
                if let Some((new, _)) = e.click(&self.x, *on)
                    && new != *on
                {
                    *on = new;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
            if round == 11 {
                return Err("A switch or timer keeps clicking over, so this circuit has no still point. Run it over time to see it.".into());
            }
        }
        Ok(())
    }

    fn still_once(&mut self, t: Option<f64>, first: &[f64]) -> Result<(), String> {
        let at = |scale: f64, gmin: f64, tie: f64| At {
            t: t.unwrap_or(0.0),
            still: t.is_none(),
            scale,
            gmin,
            tie,
        };
        let none = Move { by: 0.0, past: &[] };
        let lost = |e: &String| e == STOPPED;
        let start = |s: &mut Self| {
            s.x.copy_from_slice(first);
            s.last.fill(0.0);
            s.lu = None;
        };
        match self.settle(&at(1.0, 0.0, 0.0), &none, 60) {
            Ok(()) => return Ok(()),
            Err(e) if lost(&e) => return Err(e),
            _ => {}
        }
        // A little conductance to ground everywhere, taken away bit by bit.
        start(self);
        let (mut g, mut by) = (1e-2, 10.0f64);
        let mut good = self.x.clone();
        for _ in 0..80 {
            match self.settle(&at(1.0, g, 0.0), &none, 60) {
                Ok(()) => {
                    good.copy_from_slice(&self.x);
                    if g < 1e-12 {
                        if self.settle(&at(1.0, 0.0, 0.0), &none, 60).is_ok() {
                            return Ok(());
                        }
                        break;
                    }
                    by = (by * 1.5).min(10.0);
                }
                Err(e) if lost(&e) => return Err(e),
                Err(_) => {
                    self.x.copy_from_slice(&good);
                    self.lu = None;
                    g *= by;
                    by = by.sqrt();
                    if by < 1.01 {
                        break;
                    }
                }
            }
            g /= by;
        }
        // The sources turned up from nothing.
        start(self);
        self.x.fill(0.0);
        let (mut share, mut step) = (0.0f64, 0.1f64);
        let mut good = self.x.clone();
        while step > 1e-5 {
            let next = (share + step).min(1.0);
            match self.settle(&at(next, 0.0, 0.0), &none, 60) {
                Ok(()) if next == 1.0 => return Ok(()),
                Ok(()) => {
                    share = next;
                    step *= 1.7;
                    good.copy_from_slice(&self.x);
                }
                Err(e) if lost(&e) => return Err(e),
                Err(_) => {
                    step /= 4.0;
                    self.x.copy_from_slice(&good);
                    self.lu = None;
                }
            }
        }
        // As if left to come to rest: each round may go less far from the last.
        start(self);
        self.x.fill(0.0);
        let mut tie = 1.0;
        let mut why = String::new();
        for _ in 0..400 {
            let before = self.x.clone();
            match self.settle(&at(1.0, 0.0, tie), &none, 40) {
                Ok(()) => {
                    tie /= 3.0;
                    if tie < 1e-13 {
                        match self.settle(&at(1.0, 0.0, 0.0), &none, 100) {
                            Ok(()) => return Ok(()),
                            Err(e) => why = e,
                        }
                        break;
                    }
                }
                Err(e) if lost(&e) => return Err(e),
                Err(e) => {
                    why = e;
                    self.x = before;
                    self.lu = None;
                    tie *= 8.0;
                    if tie > 1e6 {
                        break;
                    }
                }
            }
        }
        Err(if why.is_empty() {
            "No still point was found: the volts never settled. A circuit that swings by itself has none, so run it over time from a cold start. Otherwise look for a part the wrong way round or a supply that is missing.".into()
        } else {
            format!(
                "The circuit does not say what {why} should be. Look for a part that is joined at one end only."
            )
        })
    }

    /// The amps into the pins of each part and the watts it takes, at x as it is.
    pub fn loads(&mut self, at_t: Option<f64>, dq: &[f64], m: &Meters) -> Vec<f64> {
        let mut out = Vec::with_capacity(m.width());
        let mut sums: Vec<Vec<f64>> = m.nodes.iter().map(|n| vec![0.0; n.len() + 1]).collect();
        self.f.fill(0.0);
        self.g.clear();
        self.q.clear();
        self.rows.clear();
        self.ch.clear();
        let mut touched: Vec<usize> = vec![];
        for (i, e) in self.c.elems.iter().enumerate() {
            let from = self.q.len();
            self.g.clear();
            let mut s = Sheet {
                x: &self.x,
                t: at_t.unwrap_or(0.0),
                still: at_t.is_none(),
                scale: 1.0,
                gmin: 1e-12,
                last: None,
                at: 0,
                held: false,
                f: &mut self.f,
                busy: &mut self.busy,
                g: &mut self.g,
                q: &mut self.q,
                rows: &mut self.rows,
                c: &mut self.ch,
            };
            e.load(&mut s, self.on[i]);
            for k in from..self.q.len() {
                let (a, b) = self.rows[k];
                let v = dq.get(k).copied().unwrap_or(0.0);
                self.f[a] += v;
                self.f[b] -= v;
                touched.extend([a, b]);
            }
            touched.extend(self.g.iter().map(|e| e.0));
            touched.extend(&e.nodes);
            touched.push(0);
            let p = m.part[i];
            for &r in &touched {
                let v = std::mem::take(&mut self.f[r]);
                if p != NOWHERE && v != 0.0 && self.c.volts[r] {
                    let last = sums[p].len() - 1;
                    sums[p][last] += v * self.x[r];
                    if let Some(k) = m.nodes[p].iter().position(|n| *n == r) {
                        sums[p][k] += v;
                    }
                }
            }
            touched.clear();
        }
        for s in sums {
            out.extend(s);
        }
        out
    }

    /// Over time. `each` hears how far it is and what there is so far.
    pub fn time(
        &mut self,
        o: &Over,
        meters: &Meters,
        each: &mut dyn FnMut(f64, &Trace),
    ) -> Result<Trace, String> {
        let end = o.seconds;
        if !(end > 0.0 && end.is_finite()) {
            return Err("How long to run must be more than nought.".into());
        }
        let mut corners = vec![end];
        let mut longest = if o.step > 0.0 { o.step } else { f64::INFINITY }
            .min((end - o.from).max(end * 1e-3) / 100.0);
        for e in &self.c.elems {
            match &e.kind {
                Kind::V { wave, .. } | Kind::I { wave } => {
                    let w: &Wave = wave;
                    w.corners(end, &mut corners);
                    longest = longest.min(w.longest());
                }
                Kind::T { at, .. } => corners.extend(at),
                _ => {}
            }
        }
        if corners.len() > 3_000_000 || end / longest > 2e7 {
            return Err("That is too long for a source this quick: it would take millions of swings. Run it for a shorter time.".into());
        }
        corners.retain(|t| *t > 0.0 && *t <= end);
        corners.sort_by(f64::total_cmp);
        corners.dedup_by(|a, b| *a - *b < end * 1e-13);

        if o.cold {
            self.x.fill(0.0);
            self.last.fill(0.0);
            for e in &self.c.elems {
                if let Kind::L {
                    br, start: Some(i), ..
                } = &e.kind
                {
                    self.x[*br] = *i;
                }
            }
        } else {
            self.still(Some(0.0))?;
        }
        self.load(
            &At {
                t: 0.0,
                still: false,
                scale: 1.0,
                gmin: 0.0,
                tie: 0.0,
            },
            true,
        );
        let mut q0 = self.q.clone();
        if o.cold {
            // Capacitors told to start with some volts hold their charge.
            for (e, k) in self.c.elems.iter().zip(&self.first) {
                if let Kind::C {
                    farads,
                    start: Some(v),
                } = &e.kind
                {
                    q0[*k] = farads * v;
                }
            }
        }
        // Charges and how fast they moved, newest first.
        let mut qs: Vec<(f64, Vec<f64>)> = vec![(0.0, q0)];
        let mut dq = vec![0.0; self.q.len()];
        let mut out = Trace::default();
        let least = end * 1e-15;
        let mut t = 0.0;
        let mut h = (longest * 0.01).min(corners[0] * 0.01).max(least * 10.0);
        if o.cold {
            h = h.min(end * 1e-9);
        } else if o.from <= 0.0 {
            out.at.push(0.0);
            out.x.push(self.x.clone());
            let l = self.loads(Some(0.0), &dq, meters);
            out.amps.push(l);
        }
        // Steps since the last corner. The first two are taken the plain way:
        // one takes the jump, the other lets its rush of amps die, which
        // trapezoids would hand on for ever.
        let mut since = 0usize;
        let mut corner = 0;
        let mut told = std::time::Instant::now();
        let mut xold: Option<(f64, Vec<f64>)> = None;
        let mut steps = 0usize;
        let mut retry = 0;
        while t < end * (1.0 - 1e-13) {
            self.halt()?;
            let mut to = t + h;
            let mut lands = false;
            if to >= corners[corner] - 0.1 * h.min(longest * 0.1) || to >= corners[corner] {
                to = corners[corner];
                lands = true;
            }
            let h1 = to - t;
            // How the charges move: backward Euler, then trapezoids or Gear.
            let gear = o.gear && since > 1;
            let (by, past): (f64, Vec<f64>) = if since < 2 {
                (1.0 / h1, qs[0].1.iter().map(|q| -q / h1).collect())
            } else if gear {
                let h2 = qs[0].0 - qs[1].0;
                let r = h1 / h2;
                let (a0, a1, a2) = (
                    (1.0 + 2.0 * r) / (h1 * (1.0 + r)),
                    -(1.0 + r) / h1,
                    r * r / (h1 * (1.0 + r)),
                );
                (
                    a0,
                    qs[0]
                        .1
                        .iter()
                        .zip(&qs[1].1)
                        .map(|(q, p)| a1 * q + a2 * p)
                        .collect(),
                )
            } else {
                (
                    2.0 / h1,
                    qs[0]
                        .1
                        .iter()
                        .zip(&dq)
                        .map(|(q, d)| -2.0 * q / h1 - d)
                        .collect(),
                )
            };
            let before = self.x.clone();
            let kept = self.last.clone();
            if since > 0
                && let Some((tp, xp)) = &xold
            {
                let r = h1 / (t - tp);
                if r < 4.0 {
                    for i in 1..self.n {
                        self.x[i] += (self.x[i] - xp[i]) * r;
                    }
                }
            }
            let at = At {
                t: to,
                still: false,
                scale: 1.0,
                gmin: 0.0,
                tie: 0.0,
            };
            let solved = self.settle(&at, &Move { by, past: &past }, 30);
            let back = |s: &mut Self, h_new: f64, h: &mut f64| {
                s.x.copy_from_slice(&before);
                s.last.copy_from_slice(&kept);
                *h = h_new;
            };
            if let Err(e) = solved {
                if e == STOPPED {
                    return Err(e);
                }
                self.lu = None;
                back(self, h1 / 8.0, &mut h);
                since = 0;
                if h < least {
                    let i = (1..self.n)
                        .filter(|i| self.c.volts[*i])
                        .max_by(|a, b| {
                            (self.f[*a].abs() / (self.busy[*a] + 1e-12))
                                .total_cmp(&(self.f[*b].abs() / (self.busy[*b] + 1e-12)))
                        })
                        .unwrap_or(0);
                    return Err(format!(
                        "At {t:.4e} s the volts jump in a way that cannot be followed, near {}. A capacitor straight across a source, or a switch with nothing to slow it, does this.",
                        self.c.names[i]
                    ));
                }
                continue;
            }
            // A latched part that clicks over: come back to just past the moment.
            let mut turned = vec![];
            let mut frac = 1.0f64;
            for (i, e) in self.c.elems.iter().enumerate() {
                if let Some((new, over)) = e.click(&self.x, self.on[i])
                    && new != self.on[i]
                {
                    turned.push(i);
                    if let Some((_, was)) = e.click(&before, self.on[i])
                        && was < 0.0
                        && over > 0.0
                    {
                        frac = frac.min(-was / (over - was));
                    }
                }
            }
            if !turned.is_empty() && frac < 0.995 && h1 > end * 1e-9 && retry < 12 {
                retry += 1;
                // A hair past the moment, so it does click.
                let aim = (h1 * (frac + 0.002)).max(end * 1e-10);
                back(self, aim, &mut h);
                continue;
            }
            // How wrong the step may be, from how the charges bend.
            let order = if since < 2 { 1 } else { 2 };
            let mut next = f64::INFINITY;
            if qs.len() > order {
                let new_dq = |k: usize| by * self.q[k] + past[k];
                for k in 0..self.q.len() {
                    let (q1, q2) = (qs[0].1[k], qs[1].1[k]);
                    let h2 = qs[0].0 - qs[1].0;
                    let d1 = (self.q[k] - q1) / h1;
                    let d2 = (q1 - q2) / h2;
                    let e1 = (d1 - d2) / (h1 + h2);
                    let bend = if order == 1 {
                        e1.abs()
                    } else {
                        let h3 = qs[1].0 - qs[2].0;
                        let e2 = (d2 - (q2 - qs[2].1[k]) / h3) / (h2 + h3);
                        ((e1 - e2) / (h1 + h2 + h3)).abs()
                            * if gear { 2.0 / 9.0 * 6.0 } else { 0.5 }
                    };
                    let slack = (AMPS + CURVE * new_dq(k).abs().max(dq[k].abs()))
                        .max(CURVE * self.q[k].abs().max(q1.abs()).max(COULOMBS) / h1);
                    let d = slack / bend.max(1e-300);
                    next = next.min(if order == 1 { d } else { d.sqrt() });
                }
                if next < 0.8 * h1 && h1 > least * 100.0 && turned.is_empty() {
                    back(self, (next * 0.9).max(h1 * 0.1), &mut h);
                    continue;
                }
            }
            // Good: take it.
            steps += 1;
            retry = 0;
            for k in 0..dq.len() {
                dq[k] = by * self.q[k] + past[k];
            }
            qs.insert(0, (to, self.q.clone()));
            qs.truncate(3);
            xold = Some((t, before));
            t = to;
            if t >= o.from {
                out.at.push(
                    t - if o.cold && o.from <= 0.0 && out.at.is_empty() {
                        t
                    } else {
                        0.0
                    },
                );
                out.x.push(self.x.clone());
                let l = self.loads(Some(t), &dq, meters);
                out.amps.push(l);
                if out.at.len() >= 40_000 {
                    thin(&mut out, 1e-3);
                }
            }
            since += 1;
            h = (h1 * 2.0).min(next * 0.9).min(longest).max(least * 10.0);
            if lands {
                corner += 1;
                let gap = corners.get(corner).map_or(end, |c| c - t);
                since = 0;
                h = h.min(gap * 0.02).min(longest * 1e-3).max(least * 10.0);
            }
            if !turned.is_empty() {
                for i in turned {
                    self.on[i] = !self.on[i];
                }
                since = 0;
                h = (h1 * 0.05).min(longest * 1e-4).max(least * 10.0);
            }
            if since == 0 {
                qs.truncate(1);
            }
            if steps.is_multiple_of(16) && told.elapsed().as_millis() > 120 {
                each(t / end, &out);
                told = std::time::Instant::now();
            }
            if corner >= corners.len() {
                break;
            }
        }
        thin(&mut out, 5e-4);
        Ok(out)
    }

    /// Fills the lines for one frequency.
    fn turned(&mut self, w: f64) -> Result<Lu<Complex>, String> {
        let mut a = vec![Complex::default(); self.pattern.len()];
        let mut k = 0;
        for &(_, _, v) in &self.g {
            if self.slots[k] != NOWHERE {
                a[self.slots[k]].re += v;
            }
            k += 1;
        }
        for &(_, _, v) in &self.ch {
            for s in [v, -v] {
                if self.slots[k] != NOWHERE {
                    a[self.slots[k]].im += w * s;
                }
                k += 1;
            }
        }
        Lu::new(&self.pattern, &a).map_err(|i| {
            format!(
                "At this frequency the circuit does not say what {} should be.",
                self.c.names[i + 1]
            )
        })
    }

    /// Small swings about the still point, which must have been found.
    pub fn frequency(
        &mut self,
        hz: &[f64],
        drive: &HashMap<usize, (f64, f64)>,
        each: &mut dyn FnMut(f64),
    ) -> Result<Vec<Vec<Complex>>, String> {
        self.load(
            &At {
                t: 0.0,
                still: true,
                scale: 1.0,
                gmin: 0.0,
                tie: 0.0,
            },
            true,
        );
        let mut b0 = vec![Complex::default(); self.n];
        for (i, (size, degrees)) in drive {
            let v = cx(
                size * degrees.to_radians().cos(),
                size * degrees.to_radians().sin(),
            );
            let e = &self.c.elems[*i];
            match &e.kind {
                Kind::V { br, .. } => b0[*br] = b0[*br] + v,
                Kind::I { .. } => {
                    b0[e.nodes[0]] = b0[e.nodes[0]] - v;
                    b0[e.nodes[1]] = b0[e.nodes[1]] + v;
                }
                _ => {}
            }
        }
        let mut out = vec![];
        for (k, f) in hz.iter().enumerate() {
            self.halt()?;
            let lu = self.turned(2.0 * PI * f)?;
            let mut b = b0[1..].to_vec();
            lu.solve(&mut b);
            b.insert(0, Complex::default());
            out.push(b);
            if k % 20 == 0 {
                each(k as f64 / hz.len() as f64);
            }
        }
        Ok(out)
    }

    /// Volts squared per hertz at `node` for each frequency, and how much each element gives.
    pub fn noise(&mut self, hz: &[f64], node: usize) -> Result<(Vec<f64>, Vec<Vec<f64>>), String> {
        self.load(
            &At {
                t: 0.0,
                still: true,
                scale: 1.0,
                gmin: 0.0,
                tie: 0.0,
            },
            true,
        );
        let from: Vec<_> = self
            .c
            .elems
            .iter()
            .map(|e| e.noise(&self.x, self.c.kelvin))
            .collect();
        let (mut sum, mut each) = (vec![], vec![]);
        for f in hz {
            self.halt()?;
            let lu = self.turned(2.0 * PI * f)?;
            // One turned solve gives the way from every node to this one.
            let mut b = vec![Complex::default(); self.n - 1];
            b[node - 1] = cx(1.0, 0.0);
            lu.solve_turned(&mut b);
            let at = |i: usize| if i == 0 { Complex::default() } else { b[i - 1] };
            let l: Vec<f64> = from
                .iter()
                .map(|e| {
                    e.iter()
                        .map(|(a, c, white, pink)| {
                            let h = at(*a) - at(*c);
                            (h.re * h.re + h.im * h.im) * (white + pink / f)
                        })
                        .sum()
                })
                .collect();
            sum.push(l.iter().sum());
            each.push(l);
        }
        Ok((sum, each))
    }
}

/// Drops points that a straight line between their neighbours gives, to
/// `part` of each curve's reach.
fn thin(t: &mut Trace, part: f64) {
    let n = t.at.len();
    if n < 1500 {
        return;
    }
    let wide = t.x[0].len();
    let all = wide + t.amps[0].len();
    let get = |t: &Trace, i: usize, k: usize| {
        if k < wide {
            t.x[i][k]
        } else {
            t.amps[i][k - wide]
        }
    };
    let mut room: Vec<f64> = (0..all)
        .map(|k| {
            let (lo, hi) = (0..n).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), i| {
                (a.min(get(t, i, k)), b.max(get(t, i, k)))
            });
            // What is flat but for rounding has no shape to keep.
            (part * (hi - lo))
                .max(2e-6 * hi.abs().max(lo.abs()))
                .max(1e-15)
        })
        .collect();
    let mut rounds = 0;
    loop {
        let mut keep = vec![0];
        let mut from = 0;
        let (mut up, mut down) = (vec![f64::INFINITY; all], vec![f64::NEG_INFINITY; all]);
        let mut i = 1;
        while i < t.at.len() {
            let w = (t.at[i] - t.at[from]).max(1e-300);
            let fits = (0..all).all(|k| {
                let m = (get(t, i, k) - get(t, from, k)) / w;
                m <= up[k] && m >= down[k]
            });
            if fits || i == from + 1 {
                for k in 0..all {
                    let d = get(t, i, k) - get(t, from, k);
                    up[k] = up[k].min((d + room[k]) / w);
                    down[k] = down[k].max((d - room[k]) / w);
                }
                i += 1;
            } else {
                from = i - 1;
                keep.push(from);
                up.fill(f64::INFINITY);
                down.fill(f64::NEG_INFINITY);
            }
        }
        keep.push(t.at.len() - 1);
        let mut mask = vec![false; t.at.len()];
        for k in keep {
            mask[k] = true;
        }
        let mut m = mask.iter();
        t.at.retain(|_| *m.next().unwrap());
        let mut m = mask.iter();
        t.x.retain(|_| *m.next().unwrap());
        let mut m = mask.iter();
        t.amps.retain(|_| *m.next().unwrap());
        if t.at.len() <= 20_000 {
            return;
        }
        rounds += 1;
        if rounds > 3 {
            // More swings than can be kept. Thinning further would draw
            // slower swings that are not there, so the oldest go instead and
            // what stays is whole.
            let gone = t.at.len() - 20_000;
            t.at.drain(..gone);
            t.x.drain(..gone);
            t.amps.drain(..gone);
            t.cut = true;
            return;
        }
        for r in &mut room {
            *r *= 2.0;
        }
    }
}
