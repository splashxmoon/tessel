//! SVG: logos and outlines for cutting, as flat areas to raise. What is dark
//! counts, white cuts it away again, and closed lines without a fill are
//! outlines: one inside another is a hole.
use super::*;
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::Vec2;

/// So that a small file can't fill the memory.
const MOST_NODES: usize = 400_000;
const MOST_POINTS: usize = 3_000_000;
/// One CSS pixel: 96 to an inch (CSS Values 4, 6.2).
const PIXEL: f64 = 25.4 / 96.0;

type P = [f64; 2];
/// x' = a x + c y + e, y' = b x + d y + f, as SVG writes it.
#[derive(Clone, Copy)]
struct Turn([f64; 6]);
impl Turn {
    const NONE: Turn = Turn([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    fn of(&self, p: P) -> P {
        let m = self.0;
        [
            m[0] * p[0] + m[2] * p[1] + m[4],
            m[1] * p[0] + m[3] * p[1] + m[5],
        ]
    }
    /// First `inner`, then this.
    fn then(&self, inner: Turn) -> Turn {
        let (m, n) = (self.0, inner.0);
        let at = self.of([n[4], n[5]]);
        Turn([
            m[0] * n[0] + m[2] * n[1],
            m[1] * n[0] + m[3] * n[1],
            m[0] * n[2] + m[2] * n[3],
            m[1] * n[2] + m[3] * n[3],
            at[0],
            at[1],
        ])
    }
    fn read(s: &str) -> Turn {
        let mut out = Turn::NONE;
        for one in s.split(')') {
            let Some((what, n)) = one.split_once('(') else {
                continue;
            };
            let n = numbers(n);
            let g = |i: usize, d: f64| n.get(i).copied().unwrap_or(d);
            let what = what.trim_matches(|c: char| c == ',' || c.is_whitespace());
            let t = match what {
                "matrix" if n.len() == 6 => [n[0], n[1], n[2], n[3], n[4], n[5]],
                "translate" => [1.0, 0.0, 0.0, 1.0, g(0, 0.0), g(1, 0.0)],
                "scale" => [g(0, 1.0), 0.0, 0.0, g(1, g(0, 1.0)), 0.0, 0.0],
                "rotate" => {
                    let (s, c) = g(0, 0.0).to_radians().sin_cos();
                    let (x, y) = (g(1, 0.0), g(2, 0.0));
                    [c, s, -s, c, x - c * x + s * y, y - s * x - c * y]
                }
                "skewX" => [1.0, 0.0, g(0, 0.0).to_radians().tan(), 1.0, 0.0, 0.0],
                "skewY" => [1.0, g(0, 0.0).to_radians().tan(), 0.0, 1.0, 0.0, 0.0],
                _ => continue,
            };
            out = out.then(Turn(t));
        }
        out
    }
}

/// Numbers as SVG packs them: "1-2.5.5e1" is three of them.
struct Scan<'a>(&'a [u8]);
impl Scan<'_> {
    fn space(&mut self) {
        while let Some((b, r)) = self.0.split_first() {
            if !b.is_ascii_whitespace() && *b != b',' {
                break;
            }
            self.0 = r;
        }
    }
    fn number(&mut self) -> Option<f64> {
        self.space();
        let d = self.0;
        let digits = |mut i: usize| {
            while d.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
            i
        };
        let from = usize::from(matches!(d.first(), Some(b'+' | b'-')));
        let mut i = digits(from);
        if d.get(i) == Some(&b'.') {
            i = digits(i + 1);
        }
        if matches!(d.get(i), Some(b'e' | b'E')) {
            let k = i + 1 + usize::from(matches!(d.get(i + 1), Some(b'+' | b'-')));
            let end = digits(k);
            i = if end > k { end } else { i };
        }
        let x: f64 = std::str::from_utf8(&d[..i]).ok()?.parse().ok()?;
        self.0 = &d[i..];
        x.is_finite().then_some(x)
    }
    /// The flags of an arc may stand without a space: "011".
    fn flag(&mut self) -> Option<bool> {
        self.space();
        let (b, r) = self.0.split_first()?;
        self.0 = r;
        matches!(b, b'0' | b'1').then_some(*b == b'1')
    }
}
fn numbers(s: &str) -> Vec<f64> {
    let mut s = Scan(s.as_bytes());
    std::iter::from_fn(|| s.number()).take(1_000_000).collect()
}
/// A length and what it is written in; "" for none.
fn length(s: &str) -> Option<(f64, &str)> {
    let s = s.trim();
    let mut scan = Scan(s.as_bytes());
    let x = scan.number()?;
    Some((x, s[s.len() - scan.0.len()..].trim()))
}
fn mm(x: f64, unit: &str) -> Option<f64> {
    Some(match unit {
        "mm" => x,
        "cm" => x * 10.0,
        "in" => x * 25.4,
        "pt" => x * 25.4 / 72.0,
        "pc" => x * 25.4 / 6.0,
        "Q" | "q" => x / 4.0,
        _ => return None,
    })
}

#[derive(Default)]
struct El {
    name: String,
    attrs: HashMap<String, String>,
    kids: Vec<usize>,
}

/// Lines of one element, each with whether it was closed on purpose.
struct Lines {
    all: Vec<(Vec<P>, bool)>,
    /// How far a curve may be from its line, in the element's own units.
    fine: f64,
    points: usize,
}
impl Lines {
    fn start(&mut self, p: P) {
        self.all.push((vec![p], false));
    }
    fn to(&mut self, p: P) {
        self.points += 1;
        if let Some(l) = self.all.last_mut() {
            l.0.push(p);
        }
    }
    fn curve(&mut self, a: P, b: P, c: P, d: P) {
        // The second differences bound how far it is from straight.
        let bow = |k: usize| {
            let (u, v) = (a[k] - 2.0 * b[k] + c[k], b[k] - 2.0 * c[k] + d[k]);
            u.abs().max(v.abs())
        };
        let n = (0.75 * bow(0).hypot(bow(1)) / self.fine).sqrt().ceil();
        let n = n.clamp(1.0, 200.0) as usize;
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let s = 1.0 - t;
            self.to([0, 1].map(|k| {
                s * s * s * a[k]
                    + 3.0 * s * s * t * b[k]
                    + 3.0 * s * t * t * c[k]
                    + t * t * t * d[k]
            }));
        }
    }
    /// From the ends of an arc to its middle: SVG 2, appendix B.2.4.
    fn arc(&mut self, a: P, r: P, turn: f64, large: bool, sweep: bool, b: P) {
        let (mut rx, mut ry) = (r[0].abs(), r[1].abs());
        if rx == 0.0 || ry == 0.0 || a == b {
            return self.to(b);
        }
        let (s, c) = turn.to_radians().sin_cos();
        let (dx, dy) = ((a[0] - b[0]) / 2.0, (a[1] - b[1]) / 2.0);
        let (x, y) = (c * dx + s * dy, c * dy - s * dx);
        let over = (x / rx).powi(2) + (y / ry).powi(2);
        if over > 1.0 {
            (rx, ry) = (rx * over.sqrt(), ry * over.sqrt());
        }
        let below = (rx * y).powi(2) + (ry * x).powi(2);
        let k = (((rx * ry).powi(2) - below) / below).max(0.0).sqrt();
        let k = if large == sweep { -k } else { k };
        let (mx, my) = (k * rx * y / ry, -k * ry * x / rx);
        let mid = [
            c * mx - s * my + (a[0] + b[0]) / 2.0,
            s * mx + c * my + (a[1] + b[1]) / 2.0,
        ];
        let at = |x: f64, y: f64| (y / ry).atan2(x / rx);
        let (from, mut by) = (at(x - mx, y - my), at(-x - mx, -y - my));
        by -= from;
        let round = std::f64::consts::TAU;
        if sweep && by < 0.0 {
            by += round;
        } else if !sweep && by > 0.0 {
            by -= round;
        }
        let step = 2.0 * (1.0 - (self.fine / rx.max(ry)).min(0.5)).acos();
        let n = (by.abs() / step).ceil().clamp(1.0, 720.0) as usize;
        for i in 1..n {
            let t = from + by * i as f64 / n as f64;
            let (x, y) = (rx * t.cos(), ry * t.sin());
            self.to([mid[0] + c * x - s * y, mid[1] + s * x + c * y]);
        }
        self.to(b);
    }
    fn path(&mut self, d: &str) {
        let mut s = Scan(d.as_bytes());
        let (mut at, mut first) = ([0.0; 2], [0.0; 2]);
        // The last control point, for curves that go on smoothly.
        let (mut cubic, mut quad) = (None::<P>, None::<P>);
        let (mut cmd, mut open) = (0u8, false);
        loop {
            s.space();
            let Some(&b) = s.0.first() else { return };
            if b.is_ascii_alphabetic() {
                cmd = b;
                s.0 = &s.0[1..];
            } else if cmd == 0 || matches!(cmd, b'z' | b'Z') {
                return;
            }
            let rel = cmd.is_ascii_lowercase();
            let from = at;
            let base = if rel { at } else { [0.0; 2] };
            let two = |s: &mut Scan| Some([s.number()? + base[0], s.number()? + base[1]]);
            // What is wrong ends the path there, as browsers draw it.
            let mut step = || -> Option<()> {
                let up = cmd.to_ascii_uppercase();
                if up != b'M' && up != b'Z' && !open {
                    self.start(at);
                    open = true;
                }
                let (mut c, mut q) = (None, None);
                match up {
                    b'M' => {
                        at = two(&mut s)?;
                        first = at;
                        self.start(at);
                        open = true;
                        // More pairs after it are lines.
                        cmd = if rel { b'l' } else { b'L' };
                    }
                    b'L' => {
                        at = two(&mut s)?;
                        self.to(at);
                    }
                    b'H' => {
                        at[0] = s.number()? + base[0];
                        self.to(at);
                    }
                    b'V' => {
                        at[1] = s.number()? + base[1];
                        self.to(at);
                    }
                    b'C' | b'S' => {
                        let mirror = |p: P| [2.0 * from[0] - p[0], 2.0 * from[1] - p[1]];
                        let b = if up == b'C' {
                            two(&mut s)?
                        } else {
                            cubic.map_or(from, mirror)
                        };
                        let e = two(&mut s)?;
                        at = two(&mut s)?;
                        self.curve(from, b, e, at);
                        c = Some(e);
                    }
                    b'Q' | b'T' => {
                        let mirror = |p: P| [2.0 * from[0] - p[0], 2.0 * from[1] - p[1]];
                        let b = if up == b'Q' {
                            two(&mut s)?
                        } else {
                            quad.map_or(from, mirror)
                        };
                        at = two(&mut s)?;
                        let near = |p: P| [0, 1].map(|k| p[k] + (b[k] - p[k]) * 2.0 / 3.0);
                        self.curve(from, near(from), near(at), at);
                        q = Some(b);
                    }
                    b'A' => {
                        let r = [s.number()?, s.number()?];
                        let turn = s.number()?;
                        let (large, sweep) = (s.flag()?, s.flag()?);
                        at = two(&mut s)?;
                        self.arc(from, r, turn, large, sweep, at);
                    }
                    b'Z' => {
                        if let Some(l) = self.all.last_mut().filter(|_| open) {
                            l.1 = true;
                        }
                        (at, open) = (first, false);
                    }
                    _ => return None,
                }
                (cubic, quad) = (c, q);
                Some(())
            };
            if step().is_none() || self.points > MOST_POINTS {
                return;
            }
        }
    }
}

/// How an element is painted; children take it over.
#[derive(Clone)]
struct Ink {
    fill: String,
    stroke: String,
    odd: bool,
    color: String,
}

struct Draw<'a> {
    els: &'a [El],
    ids: HashMap<&'a str, usize>,
    classes: HashMap<String, Vec<(String, String)>>,
    fine: f64,
    points: usize,
    visits: usize,
    /// What is painted so far, and shapes waiting to be put with it.
    done: CrossSection,
    dark: Vec<CrossSection>,
    outlines: Vec<Vec<P>>,
    open: Vec<Vec<P>>,
    colors: HashSet<[u8; 3]>,
    text: usize,
    clipped: bool,
    pictures: usize,
    cancel: &'a AtomicBool,
}

fn vecs(l: &[P]) -> Vec<Vec2> {
    l.iter().map(|p| Vec2::new(p[0], p[1])).collect()
}
fn all_of(
    mut l: Vec<CrossSection>,
    f: impl Fn(&CrossSection, &CrossSection) -> CrossSection,
) -> CrossSection {
    // In pairs, so that a thousand letters take ten rounds, not a thousand.
    while l.len() > 1 {
        l = l
            .chunks(2)
            .map(|p| {
                if p.len() == 2 {
                    f(&p[0], &p[1])
                } else {
                    p[0].clone()
                }
            })
            .collect();
    }
    l.pop().unwrap_or_default()
}
/// One line as an area, whichever way it runs.
fn area(l: &[P]) -> CrossSection {
    non_zero(&[l.to_vec()])
}
fn filled(l: &[Vec<P>]) -> CrossSection {
    CrossSection::from_polygons_fill(l.iter().map(|l| vecs(l)).collect())
}
/// Areas inside an even number of the others are holes.
fn even_odd(l: &[Vec<P>]) -> CrossSection {
    all_of(l.iter().map(|l| area(l)).collect(), |a, b| {
        a.union(b).difference(&a.intersection(b))
    })
}
fn non_zero(l: &[Vec<P>]) -> CrossSection {
    let back: Vec<Vec<P>> = l
        .iter()
        .map(|l| l.iter().rev().copied().collect())
        .collect();
    filled(l).union(&filled(&back))
}

fn shade(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().to_ascii_lowercase();
    if let Some(h) = s.strip_prefix('#') {
        if h.len() == 3 && h.is_ascii() {
            let one = |i: usize| u8::from_str_radix(&h[i..=i], 16).ok().map(|x| x * 17);
            return Some([one(0)?, one(1)?, one(2)?]);
        }
        return color(&s);
    }
    if let Some(l) = s.strip_prefix("rgb(").or(s.strip_prefix("rgba(")) {
        let part = if l.contains('%') { 2.55 } else { 1.0 };
        let n = numbers(&l.replace('%', " "));
        return (n.len() >= 3).then(|| [0, 1, 2].map(|i| (n[i] * part).clamp(0.0, 255.0) as u8));
    }
    match s.as_str() {
        "white" => Some([255; 3]),
        "black" => Some([0; 3]),
        "red" => Some([255, 0, 0]),
        _ => None,
    }
}

impl Draw<'_> {
    fn flush(&mut self) {
        let mut l = std::mem::take(&mut self.dark);
        if !l.is_empty() {
            l.push(std::mem::take(&mut self.done));
            self.done = all_of(l, |a, b| a.union(b));
        }
    }

    fn visit(&mut self, i: usize, outer: Turn, ink: &Ink, deep: usize) -> Result<(), String> {
        self.visits += 1;
        if self.visits.is_multiple_of(256) {
            go_on(self.cancel)?;
        }
        if deep > DEEPEST || self.visits > MOST_NODES || self.points > MOST_POINTS {
            return Err("its shapes are inside each other without end, or far too many".into());
        }
        let e = &self.els[i];
        let get = |k: &str| e.attrs.get(k).map(String::as_str);
        let mut ink = ink.clone();
        let (mut shown, mut clear) = (true, false);
        let mut set = |k: &str, v: &str| match k {
            _ if v == "inherit" => {}
            "fill" => ink.fill = v.into(),
            "stroke" => ink.stroke = v.into(),
            "fill-rule" => ink.odd = v == "evenodd",
            "color" => ink.color = v.into(),
            "display" => shown = v != "none",
            "visibility" => shown &= v == "visible",
            "opacity" | "fill-opacity" => clear |= v.parse() == Ok(0.0),
            "clip-path" | "mask" => self.clipped |= v != "none",
            _ => {}
        };
        let keys = [
            "fill",
            "stroke",
            "fill-rule",
            "color",
            "display",
            "visibility",
        ];
        for k in keys
            .iter()
            .chain(&["opacity", "fill-opacity", "clip-path", "mask"])
        {
            if let Some(v) = get(k) {
                set(k, v.trim());
            }
        }
        // Classes are stronger than those, and "style" stronger still.
        for c in get("class").unwrap_or("").split_whitespace() {
            for (k, v) in self.classes.get(c).into_iter().flatten() {
                set(k, v);
            }
        }
        for (k, v) in rules(get("style").unwrap_or("")) {
            set(&k, &v);
        }
        if !shown {
            return Ok(());
        }
        let at = outer.then(Turn::read(get("transform").unwrap_or("")));
        let n = |k: &str| {
            get(k)
                .and_then(length)
                .map_or(0.0, |l| mm(l.0, l.1).map_or(l.0, |m| m / PIXEL))
        };
        // How much bigger this comes out sets how fine it has to be.
        let grow = (at.0[0] * at.0[3] - at.0[1] * at.0[2]).abs().sqrt();
        let mut l = Lines {
            all: Vec::new(),
            fine: self.fine / grow.max(1e-9),
            points: 0,
        };
        match e.name.as_str() {
            "svg" | "g" | "a" | "switch" => {
                let at = if e.name == "svg" && deep > 0 {
                    at.then(Turn([1.0, 0.0, 0.0, 1.0, n("x"), n("y")]))
                } else {
                    at
                };
                for &k in &e.kids {
                    self.visit(k, at, &ink, deep + 1)?;
                }
                return Ok(());
            }
            "use" => {
                let to = get("href").and_then(|h| h.strip_prefix('#'));
                let Some(&to) = to.and_then(|h| self.ids.get(h)) else {
                    return Ok(());
                };
                let at = at.then(Turn([1.0, 0.0, 0.0, 1.0, n("x"), n("y")]));
                if self.els[to].name == "symbol" {
                    for &k in &self.els[to].kids {
                        self.visit(k, at, &ink, deep + 1)?;
                    }
                    return Ok(());
                }
                return self.visit(to, at, &ink, deep + 1);
            }
            "text" => {
                self.text += 1;
                return Ok(());
            }
            "image" => {
                self.pictures += 1;
                return Ok(());
            }
            "path" => l.path(get("d").unwrap_or("")),
            "rect" => {
                let (x, y, w, h) = (n("x"), n("y"), n("width"), n("height"));
                let (rx, ry) = (get("rx").map(|_| n("rx")), get("ry").map(|_| n("ry")));
                let r = [
                    rx.or(ry).unwrap_or(0.0).min(w / 2.0),
                    ry.or(rx).unwrap_or(0.0).min(h / 2.0),
                ];
                if w <= 0.0 || h <= 0.0 {
                    return Ok(());
                }
                l.start([x + r[0], y]);
                let round = r[0] > 0.0 && r[1] > 0.0;
                for (a, b) in [
                    ([x + w - r[0], y], [x + w, y + r[1]]),
                    ([x + w, y + h - r[1]], [x + w - r[0], y + h]),
                    ([x + r[0], y + h], [x, y + h - r[1]]),
                    ([x, y + r[1]], [x + r[0], y]),
                ] {
                    l.to(a);
                    if round {
                        l.arc(a, r, 0.0, false, true, b);
                    }
                }
                l.all[0].1 = true;
            }
            "circle" | "ellipse" => {
                let r = if e.name == "circle" {
                    [n("r"); 2]
                } else {
                    [n("rx"), n("ry")]
                };
                let c = [n("cx"), n("cy")];
                if r[0] <= 0.0 || r[1] <= 0.0 {
                    return Ok(());
                }
                let (a, b) = ([c[0] - r[0], c[1]], [c[0] + r[0], c[1]]);
                l.start(a);
                l.arc(a, r, 0.0, false, true, b);
                l.arc(b, r, 0.0, false, true, a);
                l.all[0].1 = true;
            }
            "polygon" | "polyline" => {
                let p = numbers(get("points").unwrap_or(""));
                let mut p = p.chunks_exact(2).map(|c| [c[0], c[1]]);
                if let Some(a) = p.next() {
                    l.start(a);
                    p.for_each(|q| l.to(q));
                    l.all[0].1 = e.name == "polygon";
                }
            }
            "line" => {
                l.start([n("x1"), n("y1")]);
                l.to([n("x2"), n("y2")]);
            }
            _ => return Ok(()),
        }
        self.points += l.points;
        let mut all: Vec<(Vec<P>, bool)> = l
            .all
            .into_iter()
            .map(|(l, z)| (l.into_iter().map(|p| at.of(p)).collect(), z))
            .collect();
        if all.iter().any(|l| {
            l.0.iter()
                .flatten()
                .any(|x| !x.is_finite() || x.abs() > 1e7)
        }) {
            return Err("a corner in it is out of reach".into());
        }
        let fill = if ink.fill == "currentColor" {
            &ink.color
        } else {
            &ink.fill
        };
        if fill != "none" && fill != "transparent" && !clear && e.name != "line" {
            let c = shade(fill);
            let lines: Vec<Vec<P>> = all
                .into_iter()
                .map(|l| l.0)
                .filter(|l| l.len() > 2)
                .collect();
            let s = if ink.odd {
                even_odd(&lines)
            } else {
                non_zero(&lines)
            };
            // White on dark is a hole to the eye.
            if c.is_some_and(|c| c.iter().all(|v| *v > 247)) {
                self.flush();
                self.done = self.done.difference(&s);
            } else {
                self.colors.insert(c.unwrap_or([0; 3]));
                self.dark.push(s);
            }
        } else if ink.stroke != "none" && !ink.stroke.is_empty() {
            for (l, z) in &mut all {
                *z |= l.len() > 2 && apart(l[0], l[l.len() - 1]) <= self.fine;
            }
            for (l, z) in all {
                if z && l.len() > 2 {
                    self.outlines.push(l);
                } else if l.len() > 1 {
                    self.open.push(l);
                }
            }
        }
        Ok(())
    }

    /// Outlines drawn as one line after another are put together.
    fn chain(&mut self) {
        let near = self.fine * 2.0;
        let cell = |p: P| p.map(|x| (x / near).round() as i64);
        let mut ends: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
        for (i, l) in self.open.iter().enumerate() {
            ends.entry(cell(l[0])).or_default().push(i);
            ends.entry(cell(l[l.len() - 1])).or_default().push(i);
        }
        let mut free = vec![true; self.open.len()];
        let mut left = Vec::new();
        for i in 0..self.open.len() {
            if !std::mem::take(&mut free[i]) {
                continue;
            }
            let mut l = self.open[i].clone();
            let mut whole = false;
            loop {
                let end = l[l.len() - 1];
                if l.len() > 2 && apart(l[0], end) <= near {
                    whole = true;
                    break;
                }
                let c = cell(end);
                let mut next = None;
                for k in 0..9i64 {
                    let at = [c[0] + k % 3 - 1, c[1] + k / 3 - 1];
                    for &j in ends.get(&at).into_iter().flatten().filter(|j| free[**j]) {
                        let o = &self.open[j];
                        if apart(o[0], end) <= near {
                            next = Some((j, false));
                        } else if apart(o[o.len() - 1], end) <= near {
                            next = Some((j, true));
                        }
                    }
                }
                let Some((j, back)) = next else { break };
                free[j] = false;
                let o = &self.open[j];
                if back {
                    l.extend(o.iter().rev().skip(1));
                } else {
                    l.extend(o.iter().skip(1));
                }
            }
            if whole {
                self.outlines.push(l);
            } else {
                left.push(l);
            }
        }
        self.open = left;
    }
}
fn apart(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// "fill:none;stroke:#000" one by one.
fn rules(s: &str) -> Vec<(String, String)> {
    s.split(';')
        .filter_map(|r| r.split_once(':'))
        .map(|(k, v)| {
            let v = v.trim().trim_end_matches("!important").trim();
            (k.trim().to_ascii_lowercase(), v.to_string())
        })
        .collect()
}
/// The classes of a style sheet, as drawing programs write them.
fn sheet(css: &str) -> HashMap<String, Vec<(String, String)>> {
    let mut out: HashMap<String, Vec<_>> = HashMap::new();
    for block in css.split('}') {
        let Some((who, what)) = block.split_once('{') else {
            continue;
        };
        for w in who.split(',') {
            if let Some(c) = w.trim().strip_prefix('.') {
                out.entry(c.into()).or_default().extend(rules(what));
            }
        }
    }
    out
}

pub(super) fn read(
    name: &str,
    data: &[u8],
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Import, String> {
    let text = std::str::from_utf8(data).map_err(|_| "it is not readable text")?;
    let mut r = quick_xml::Reader::from_str(text);
    let mut els: Vec<El> = Vec::new();
    let mut path: Vec<usize> = Vec::new();
    let mut css = String::new();
    let mut root = None;
    loop {
        if els.len().is_multiple_of(4096) {
            go_on(cancel)?;
        }
        let ev = r
            .read_event()
            .map_err(|e| format!("it is damaged at byte {}: {e}", r.error_position()))?;
        let (e, open) = match ev {
            Event::Start(e) => (e, true),
            Event::Empty(e) => (e, false),
            Event::End(_) => {
                path.pop();
                continue;
            }
            Event::Text(t) if path.last().is_some_and(|i| els[*i].name == "style") => {
                css += &t.xml10_content();
                continue;
            }
            Event::CData(t) if path.last().is_some_and(|i| els[*i].name == "style") => {
                css += &t.into_inner();
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        if els.len() >= MOST_NODES || path.len() > 256 {
            return Err("it has too many shapes in it to open".into());
        }
        let mut el = El {
            name: e.local_name().as_ref().to_string(),
            ..Default::default()
        };
        for a in e.attributes().flatten() {
            let v = a.normalized_value(XmlVersion::Implicit1_0);
            if let Ok(v) = v {
                el.attrs
                    .insert(a.key.local_name().as_ref().to_string(), v.into_owned());
            }
        }
        let i = els.len();
        if let Some(&up) = path.last() {
            els[up].kids.push(i);
        }
        if el.name == "svg" && root.is_none() {
            root = Some(i);
        }
        els.push(el);
        if open {
            path.push(i);
        }
    }
    let root = root.ok_or("there is no drawing in it")?;
    if !path.is_empty() {
        return Err("the file is cut short".into());
    }
    let get = |k: &str| els[root].attrs.get(k).map(String::as_str);
    let view = numbers(get("viewBox").unwrap_or(""));
    let view = (view.len() == 4 && view[2] > 0.0 && view[3] > 0.0).then_some(view);
    let (w, h) = (
        get("width").and_then(length),
        get("height").and_then(length),
    );
    // One unit of the drawing in mm, when the file says how big it is.
    let sure = match (&view, w, h) {
        (Some(v), Some(w), _) if mm(w.0, w.1).is_some_and(|w| w > 0.0) => {
            mm(w.0, w.1).map(|w| w / v[2])
        }
        (Some(v), _, Some(h)) if mm(h.0, h.1).is_some_and(|h| h > 0.0) => {
            mm(h.0, h.1).map(|h| h / v[3])
        }
        (None, Some(w), _) if mm(w.0, w.1).is_some() => Some(PIXEL),
        _ => None,
    };
    let k = sure.unwrap_or_else(|| match (&view, w) {
        (Some(v), Some((w, "" | "px"))) if w > 0.0 => PIXEL * w / v[2],
        _ => PIXEL,
    });
    let size = view.as_ref().map_or_else(
        || w.map_or(100.0, |w| w.0).max(h.map_or(100.0, |h| h.0)),
        |v| v[2].max(v[3]),
    );
    let ids = els
        .iter()
        .enumerate()
        .filter_map(|(i, e)| Some((e.attrs.get("id")?.as_str(), i)))
        .collect();
    let mut d = Draw {
        els: &els,
        ids,
        classes: sheet(&css),
        // Fine enough that a hand-wide logo has no corners to feel.
        fine: (size / 25_000.0).clamp(1e-6, 1e3),
        points: 0,
        visits: 0,
        done: CrossSection::default(),
        dark: Vec::new(),
        outlines: Vec::new(),
        open: Vec::new(),
        colors: HashSet::new(),
        text: 0,
        clipped: false,
        pictures: 0,
        cancel,
    };
    let ink = Ink {
        fill: "black".into(),
        stroke: "none".into(),
        odd: false,
        color: "black".into(),
    };
    progress(0.2);
    d.visit(root, Turn::NONE, &ink, 0)?;
    progress(0.6);
    d.flush();
    d.chain();
    let cut = even_odd(&d.outlines);
    let all = if cut.is_empty() {
        d.done.clone()
    } else {
        d.done.union(&cut)
    };
    let mut notes = Vec::new();
    let mut say = |n: usize, one: &str, many: &str| {
        if n > 0 {
            notes.push(if n == 1 {
                format!("1 {one}")
            } else {
                format!("{n} {many}")
            });
        }
    };
    say(
        d.text,
        "piece of text was left out. Turn text into paths in the drawing program to keep it.",
        "pieces of text were left out. Turn text into paths in the drawing program to keep them.",
    );
    say(
        d.pictures,
        "picture in it was left out.",
        "pictures in it were left out.",
    );
    say(
        d.open.len(),
        "line that encloses nothing was left out.",
        "lines that enclose nothing were left out.",
    );
    if d.clipped {
        notes.push(
            "It hides parts behind a mask, which Tessel does not do, so more may show than should."
                .into(),
        );
    }
    if all.is_empty() {
        let why = notes.join(" ");
        return Err(format!("it has no filled or closed shapes in it. {why}")
            .trim_end()
            .into());
    }
    let b = all.bounds();
    let mid = Vec2::new(-(b.min.x + b.max.x) / 2.0, -(b.min.y + b.max.y) / 2.0);
    // y runs down in an SVG. Turning it over also turns the outlines round.
    let lines: Vec<Vec<Vec2>> = all
        .translate(mid)
        .to_polygons()
        .iter()
        .map(|l| {
            l.iter()
                .rev()
                .map(|p| Vec2::new(p.x * k, -p.y * k))
                .collect()
        })
        .collect();
    let solid = Manifold::extrude(&lines, 1.0, 0, 0.0, Vec2::new(1.0, 1.0));
    if solid.is_empty() {
        return Err("its shapes could not be made into an area".into());
    }
    let color = match (d.colors.len(), d.colors.iter().next()) {
        (1, Some(c)) if *c != [0; 3] => Some(*c),
        _ => None,
    };
    let part = Imported::new(name.into(), Vec::new(), color, Mesh::from_solid(&solid));
    Ok(Import {
        format: "SVG",
        unit: Unit::Millimeter,
        unit_from: if sure.is_some() {
            UnitFrom::File
        } else {
            UnitFrom::Assumed
        },
        parts: vec![part],
        notes,
    })
}
