//! Reading Gerber and Excellon back, to show what a shop will get and to test
//! that it is what was designed. The numbers in brackets are sections of the
//! Gerber Layer Format Specification, revision 2026.05, and of the XNC Format
//! Specification, revision 2021.11, where it says XNC.
use super::super::P;
use super::super::check::{Shape, area};
use super::gerber::corners;
use super::shape::{add, cover, len, loops, outlines, sides, stroke, sub, turned};
use manifold_rust::cross_section::CrossSection;
use std::collections::HashMap;

/// Full (true) or taken away (false), and the outlines it covers.
type Piece = (bool, Vec<Vec<P>>);

/// A mirror, a turn and a size, put on an aperture as it is flashed (4.9).
#[derive(Clone, Copy)]
struct Put {
    x: bool,
    y: bool,
    turn: f64,
    scale: f64,
}
impl Put {
    fn on(&self, l: &[Vec<P>], at: P) -> Vec<Vec<P>> {
        (l.iter())
            .map(|l| {
                let mut l: Vec<P> = (l.iter())
                    .map(|p| {
                        let p = [
                            if self.x { -p[0] } else { p[0] } * self.scale,
                            if self.y { -p[1] } else { p[1] } * self.scale,
                        ];
                        add(turned(p, self.turn), at)
                    })
                    .collect();
                if self.x != self.y {
                    l.reverse();
                }
                l
            })
            .collect()
    }
}

#[derive(Clone)]
enum Tool {
    /// A plain circle, drawn with as well as flashed.
    Round(f64),
    /// Anything else, as the area it covers.
    Area(Vec<Vec<P>>),
    /// A block of its own (4.11).
    Block(Vec<Piece>),
}

pub struct Image {
    /// What the file says it is, as in "Copper,L1,Top".
    #[cfg_attr(not(test), allow(dead_code))]
    pub function: String,
    pub cover: CrossSection,
}

fn ring(at: P, across: f64) -> Vec<P> {
    stroke(&[at], across).remove(0)
}
fn polygon(n: usize, across: f64, turn: f64) -> Vec<P> {
    (0..n)
        .map(|i| turned([across / 2.0, 0.0], turn + 360.0 * i as f64 / n as f64))
        .collect()
}
fn less(a: Vec<Vec<P>>, hole: f64) -> Vec<Vec<P>> {
    if hole > 0.0 {
        loops(&cover(a).difference(&cover([ring([0.0; 2], hole)])))
    } else {
        a
    }
}

/// Points on an arc after its start, up to and with its end.
fn arc(a: P, b: P, mid: P, left: bool) -> Vec<P> {
    let (u, v) = (sub(a, mid), sub(b, mid));
    let r = len(u);
    let from = u[1].atan2(u[0]).to_degrees();
    let mut sweep = v[1].atan2(v[0]).to_degrees() - from;
    if left && sweep <= 1e-9 {
        sweep += 360.0;
    } else if !left && sweep >= -1e-9 {
        sweep -= 360.0;
    }
    let n = ((sides(r) as f64 * sweep.abs() / 360.0).ceil() as usize).max(1);
    let mut l: Vec<P> = (1..n)
        .map(|i| add(mid, turned([r, 0.0], from + sweep * i as f64 / n as f64)))
        .collect();
    l.push(b);
    l
}

/// A sum in a macro (4.5.4.3): + - x / and brackets, with $1 for a value.
fn sum(s: &str, v: &HashMap<u32, f64>) -> Option<f64> {
    struct Read<'a>(&'a [u8], usize, &'a HashMap<u32, f64>);
    impl Read<'_> {
        fn next(&self) -> u8 {
            self.0.get(self.1).copied().unwrap_or(0)
        }
        fn all(&mut self, deep: u8) -> Option<f64> {
            let mut a = self.part(deep)?;
            while let c @ (b'+' | b'-') = self.next() {
                self.1 += 1;
                let b = self.part(deep)?;
                a = if c == b'+' { a + b } else { a - b };
            }
            Some(a)
        }
        fn part(&mut self, deep: u8) -> Option<f64> {
            let mut a = self.one(deep)?;
            while let c @ (b'x' | b'X' | b'/') = self.next() {
                self.1 += 1;
                let b = self.one(deep)?;
                a = if c == b'/' { a / b } else { a * b };
            }
            Some(a)
        }
        fn one(&mut self, deep: u8) -> Option<f64> {
            let c = self.next();
            if matches!(c, b'-' | b'+' | b'(' | b'$') {
                self.1 += 1;
            }
            match c {
                _ if deep > 40 => None,
                b'-' => self.one(deep + 1).map(|x| -x),
                b'+' => self.one(deep + 1),
                b'(' => {
                    let a = self.all(deep + 1)?;
                    (self.next() == b')').then_some(())?;
                    self.1 += 1;
                    Some(a)
                }
                b'$' => {
                    let n = self.digits(|c| c.is_ascii_digit())?;
                    Some(self.2.get(&n.parse().ok()?).copied().unwrap_or(0.0))
                }
                _ => self
                    .digits(|c| c.is_ascii_digit() || c == b'.')?
                    .parse()
                    .ok(),
            }
        }
        fn digits(&mut self, ok: fn(u8) -> bool) -> Option<String> {
            let from = self.1;
            while ok(self.next()) {
                self.1 += 1;
            }
            Some(String::from_utf8_lossy(&self.0[from..self.1]).into())
        }
    }
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let mut r = Read(s.as_bytes(), 0, v);
    let a = r.all(0)?;
    (r.1 == s.len() && a.is_finite()).then_some(a)
}

/// The area a macro covers with these values (4.5.1), in millimetres.
fn shaped(body: &[String], given: &[f64], k: f64) -> Result<Vec<Vec<P>>, String> {
    let mut v: HashMap<u32, f64> = (1..).zip(given.iter().copied()).collect();
    let mut all = CrossSection::from_polygons_fill(vec![]);
    for line in body {
        let bad = || format!("a shape in it can't be read: {line}");
        if let Some((n, s)) = line.strip_prefix('$').and_then(|l| l.split_once('=')) {
            let x = sum(s, &v).ok_or_else(bad)?;
            v.insert(n.trim().parse().map_err(|_| bad())?, x);
            continue;
        }
        if line.starts_with('0') || line.is_empty() {
            continue;
        }
        let f = (line
            .split(',')
            .map(|s| sum(s, &v))
            .collect::<Option<Vec<f64>>>())
        .ok_or_else(bad)?;
        let at = |i: usize| f.get(i).copied().ok_or_else(bad);
        let mm = |i: usize| at(i).map(|x| x * k);
        let turn = |i: usize| f.get(i).copied().unwrap_or(0.0);
        let spin = |l: Vec<P>, t: f64| -> Vec<P> { l.into_iter().map(|p| turned(p, t)).collect() };
        let bar = |a: P, b: P, w: f64| -> Vec<P> {
            let (d, m) = (sub(b, a), [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
            let t = d[1].atan2(d[0]).to_degrees();
            (corners([len(d), w], [0.0; 2], t).into_iter())
                .map(|p| add(p, m))
                .collect()
        };
        let l: Vec<Vec<P>> = match f[0] as i64 {
            1 => vec![spin(ring([mm(3)?, mm(4)?], mm(2)?), turn(5))],
            20 | 2 => vec![spin(
                bar([mm(3)?, mm(4)?], [mm(5)?, mm(6)?], mm(2)?),
                turn(7),
            )],
            21 => vec![corners([mm(2)?, mm(3)?], [mm(4)?, mm(5)?], turn(6))],
            22 => {
                let (w, h) = (mm(2)?, mm(3)?);
                vec![corners(
                    [w, h],
                    [mm(4)? + w / 2.0, mm(5)? + h / 2.0],
                    turn(6),
                )]
            }
            4 => {
                let n = at(2)? as usize;
                if n > 20_000 {
                    return Err(bad());
                }
                let l = (0..n)
                    .map(|i| Ok([mm(3 + 2 * i)?, mm(4 + 2 * i)?]))
                    .collect::<Result<Vec<P>, String>>()?;
                vec![spin(l, turn(5 + 2 * n))]
            }
            5 => {
                let n = (at(2)? as usize).clamp(3, 12);
                let m = [mm(3)?, mm(4)?];
                let l = polygon(n, mm(5)?, 0.0).iter().map(|p| add(*p, m)).collect();
                vec![spin(l, turn(6))]
            }
            7 => {
                let (m, out, gap) = ([mm(1)?, mm(2)?], mm(3)?, mm(5)?);
                let c = less(vec![ring([0.0; 2], out)], mm(4)?);
                let cross = cover([
                    corners([out, gap], [0.0; 2], 0.0),
                    corners([gap, out], [0.0; 2], 0.0),
                ]);
                let l = loops(&cover(c).difference(&cross));
                (l.into_iter())
                    .map(|l| spin(l.iter().map(|p| add(*p, m)).collect(), turn(6)))
                    .collect()
            }
            6 => {
                let (m, thick, gap) = ([mm(1)?, mm(2)?], mm(4)?, mm(5)?);
                let (wide, long) = (mm(7)?, mm(8)?);
                let mut c = cover([
                    corners([long, wide], [0.0; 2], 0.0),
                    corners([wide, long], [0.0; 2], 0.0),
                ]);
                let mut d = mm(3)?;
                for _ in 0..(at(6)? as usize).min(100) {
                    if d <= 0.0 {
                        break;
                    }
                    let r = less(vec![ring([0.0; 2], d)], (d - 2.0 * thick).max(0.0));
                    c = c.union(&cover(r));
                    d -= 2.0 * (thick + gap);
                }
                (loops(&c).into_iter())
                    .map(|l| spin(l.iter().map(|p| add(*p, m)).collect(), turn(9)))
                    .collect()
            }
            _ => return Err(bad()),
        };
        // Only the thermal and the rings have no say in full or empty.
        let on = matches!(f[0] as i64, 6 | 7) || at(1)? != 0.0;
        let l = if matches!(f[0] as i64, 6 | 7) {
            l
        } else {
            l.into_iter().map(left).collect()
        };
        all = if on {
            all.union(&cover(l))
        } else {
            all.difference(&cover(l))
        };
    }
    Ok(loops(&all))
}

fn left(mut l: Vec<P>) -> Vec<P> {
    if area(&l) < 0.0 {
        l.reverse();
    }
    l
}

/// The inside of a line that goes round, cut-ins and all.
fn filled(l: Vec<P>) -> Vec<Vec<P>> {
    use manifold_rust::linalg::Vec2;
    if l.len() < 3 {
        return vec![];
    }
    let l = l.iter().map(|p| Vec2::new(p[0], p[1])).collect();
    // Even-odd: a hole joined by a cut-in is gone round once more, so out.
    loops(&CrossSection::from_polygon_with_fill_rule(l, 0))
}

/// Words of a file: plain ones, and extended ones that stand between % signs.
fn words(s: &str) -> Vec<(bool, Vec<String>)> {
    let mut out = Vec::new();
    let clean = |s: &str| {
        s.chars()
            .filter(|c| !matches!(c, '\r' | '\n'))
            .collect::<String>()
    };
    for (i, part) in s.split('%').enumerate() {
        let l: Vec<String> = part
            .split('*')
            .map(clean)
            .filter(|w| !w.trim().is_empty())
            .collect();
        if i % 2 == 1 {
            out.push((true, l));
        } else {
            out.extend(l.into_iter().map(|w| (false, vec![w])));
        }
    }
    out
}

/// The numbers behind letters, as in X100Y-20D01.
fn letters(s: &str) -> Vec<(char, &str)> {
    let mut out = Vec::new();
    let mut at = s
        .char_indices()
        .filter(|(_, c)| c.is_ascii_alphabetic())
        .peekable();
    while let Some((i, c)) = at.next() {
        let end = at.peek().map_or(s.len(), |n| n.0);
        out.push((c.to_ascii_uppercase(), s[i + 1..end].trim()));
    }
    out
}

pub fn gerber(s: &str) -> Result<Image, String> {
    // Digits before and after the point, zeros left out at the end, steps.
    let (mut whole, mut parts, mut tail, mut steps) = (4usize, 6usize, false, false);
    let mut k = 1.0;
    let mut tools: HashMap<u32, Tool> = HashMap::new();
    let mut macros: HashMap<String, Vec<String>> = HashMap::new();
    let mut now: u32 = 0;
    let (mut at, mut how, mut quarter, mut op) = ([0.0; 2], 1u8, false, 2u8);
    let mut dark = true;
    let mut put = Put {
        x: false,
        y: false,
        turn: 0.0,
        scale: 1.0,
    };
    let mut region: Option<Vec<Vec<P>>> = None;
    let mut out: Vec<Piece> = Vec::new();
    // Blocks and repeats that are still open: what was there before.
    let mut open: Vec<(Option<u32>, [f64; 4], Vec<Piece>)> = Vec::new();
    let mut function = String::new();
    let mut count = 0usize;

    fn repeat(
        out: &mut Vec<Piece>,
        before: Vec<Piece>,
        [nx, ny, dx, dy]: [f64; 4],
    ) -> Result<(), String> {
        let block = std::mem::replace(out, before);
        if nx * ny * block.len() as f64 > 2e6 {
            return Err("it repeats more than Tessel can draw".into());
        }
        for x in 0..nx as usize {
            for y in 0..ny as usize {
                let by = [x as f64 * dx, y as f64 * dy];
                out.extend(block.iter().map(|(d, l)| {
                    let l = l
                        .iter()
                        .map(|l| l.iter().map(|p| add(*p, by)).collect())
                        .collect();
                    (*d, l)
                }));
            }
        }
        Ok(())
    }

    'all: for (extended, l) in words(s) {
        if extended {
            let Some(first) = l.first().map(|w| w.trim().to_string()) else {
                continue;
            };
            if let Some(name) = first.strip_prefix("AM") {
                macros.insert(
                    name.to_string(),
                    l[1..].iter().map(|s| s.trim().to_string()).collect(),
                );
                continue;
            }
            for w in &l {
                let w = w.trim();
                let two: String = w.chars().take(2).collect();
                let rest = w.get(2..).unwrap_or("");
                match two.as_str() {
                    "FS" => {
                        tail = rest.contains('T'); // (8.2.1)
                        steps = rest.contains('I');
                        let x = rest.split('X').nth(1).unwrap_or("46");
                        let d: Vec<usize> = (x.chars().take(2))
                            .filter_map(|c| c.to_digit(10).map(|d| d as usize))
                            .collect();
                        if d.len() == 2 {
                            (whole, parts) = (d[0], d[1]);
                        }
                    }
                    "MO" => k = if rest.starts_with("IN") { 25.4 } else { 1.0 },
                    "AD" => {
                        let r = rest.trim_start_matches('D');
                        let n = r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len());
                        let bad = || format!("an aperture can't be read: {w}");
                        let code: u32 = r[..n].parse().map_err(|_| bad())?;
                        let (name, v) = r[n..].split_once(',').unwrap_or((&r[n..], ""));
                        let v: Vec<f64> = v
                            .split(['X', 'x'])
                            .filter(|s| !s.trim().is_empty())
                            .map(|s| s.trim().parse().map_err(|_| bad()))
                            .collect::<Result<_, _>>()?;
                        let m = |i: usize| v.get(i).map(|x| x * k);
                        let size = |i| m(i).ok_or_else(bad);
                        let tool = match name {
                            "C" if m(1).unwrap_or(0.0) == 0.0 => Tool::Round(size(0)?),
                            "C" => Tool::Area(less(
                                vec![ring([0.0; 2], size(0)?)],
                                m(1).unwrap_or(0.0),
                            )),
                            "R" => Tool::Area(less(
                                vec![corners([size(0)?, size(1)?], [0.0; 2], 0.0)],
                                m(2).unwrap_or(0.0),
                            )),
                            "O" => {
                                let (w, h) = (size(0)?, size(1)?);
                                let l =
                                    outlines(&Shape::rect([0.0; 2], [w, h], 0.0, w.min(h) / 2.0));
                                Tool::Area(less(l, m(2).unwrap_or(0.0)))
                            }
                            "P" => {
                                let n = (*v.get(1).ok_or_else(bad)? as usize).clamp(3, 12);
                                let l = polygon(n, size(0)?, v.get(2).copied().unwrap_or(0.0));
                                Tool::Area(less(vec![l], m(3).unwrap_or(0.0)))
                            }
                            name => {
                                let body = macros.get(name).ok_or_else(bad)?;
                                Tool::Area(shaped(body, &v, k)?)
                            }
                        };
                        tools.insert(code, tool);
                    }
                    "LP" => dark = !rest.starts_with('C'),
                    "LM" => (put.x, put.y) = (rest.contains('X'), rest.contains('Y')),
                    "LR" => put.turn = rest.parse().unwrap_or(0.0),
                    "LS" => put.scale = rest.parse().unwrap_or(1.0),
                    "AB" => {
                        if let Some(n) = rest.strip_prefix('D') {
                            let n = n
                                .parse()
                                .map_err(|_| format!("a block can't be read: {w}"))?;
                            open.push((Some(n), [0.0; 4], std::mem::take(&mut out)));
                        } else if let Some((Some(n), _, before)) = open.pop() {
                            tools.insert(n, Tool::Block(std::mem::replace(&mut out, before)));
                        }
                    }
                    "SR" => {
                        // A new repeat also ends the one before (8.3.4).
                        if let Some((None, by, before)) = open.pop_if(|o| o.0.is_none()) {
                            repeat(&mut out, before, by)?;
                        }
                        let mut by = [1.0, 1.0, 0.0, 0.0];
                        for (c, n) in letters(rest) {
                            let n: f64 = n.parse().unwrap_or(0.0);
                            match c {
                                'X' => by[0] = n.max(1.0),
                                'Y' => by[1] = n.max(1.0),
                                'I' => by[2] = n * k,
                                'J' => by[3] = n * k,
                                _ => {}
                            }
                        }
                        if by[0] * by[1] > 1.0 {
                            open.push((None, by, std::mem::take(&mut out)));
                        }
                    }
                    "TF" => {
                        if let Some(f) = rest.strip_prefix(".FileFunction,") {
                            function = f.into();
                        }
                    }
                    "IP" if rest.starts_with("NEG") => {
                        return Err(
                            "it is a negative picture, an old way of writing Tessel does not read"
                                .into(),
                        );
                    }
                    _ => {}
                }
            }
            continue;
        }
        let w = l[0].trim();
        if let Some(note) = w.strip_prefix("G04").or_else(|| w.strip_prefix("G4 ")) {
            // Attributes may hide in comments (5.1.1).
            if let Some(f) = note.trim().strip_prefix("#@! TF.FileFunction,") {
                function = f.into();
            }
            continue;
        }
        let (mut to, mut mid, mut moves, mut asked) = (at, [0.0; 2], false, None);
        for (c, n) in letters(w) {
            let coordinate = || -> Option<f64> {
                let (minus, d) = match n.strip_prefix('-') {
                    Some(d) => (true, d),
                    None => (false, n.trim_start_matches('+')),
                };
                let x: f64 = if d.contains('.') {
                    d.parse().ok()?
                } else {
                    let all = whole + parts;
                    let d = if tail {
                        format!("{d:0<all$}")
                    } else {
                        d.to_string()
                    };
                    d.parse::<f64>().ok()? / 10f64.powi(parts as i32)
                };
                Some(if minus { -x } else { x } * k)
            };
            let bad = || format!("a place in it can't be read: {w}");
            match c {
                'G' => match n.parse::<u32>().unwrap_or(999) {
                    g @ 1..=3 => how = g as u8,
                    36 => region = Some(vec![]),
                    37 => {
                        for l in region.take().unwrap_or_default() {
                            out.push((dark, filled(l)));
                        }
                    }
                    70 => k = 25.4,
                    71 => k = 1.0,
                    74 => quarter = true,
                    75 => quarter = false,
                    90 => steps = false,
                    91 => steps = true,
                    _ => {}
                },
                'X' | 'Y' => {
                    let i = usize::from(c == 'Y');
                    let x = coordinate().ok_or_else(bad)?;
                    to[i] = if steps { at[i] + x } else { x };
                    moves = true;
                }
                'I' | 'J' => mid[usize::from(c == 'J')] = coordinate().ok_or_else(bad)?,
                'D' => {
                    let n: u32 = n.parse().map_err(|_| bad())?;
                    if n >= 10 {
                        now = n;
                    } else {
                        asked = Some(n as u8);
                    }
                }
                'M' if matches!(n.parse::<u32>(), Ok(0 | 2)) => break 'all,
                _ => {}
            }
        }
        // A place without an operation does what the last one did (8.3.2).
        let Some(todo) = asked.or(moves.then_some(op)) else {
            continue;
        };
        op = todo;
        count += 1;
        if count > 3_000_000 {
            return Err("it is larger than Tessel can draw".into());
        }
        let path = |a: P, b: P| -> Vec<P> {
            if how == 1 {
                return vec![a, b];
            }
            let turn_left = how == 3;
            let mut m = add(a, mid);
            if quarter {
                // The signs were left out: take the middle that fits (8.1.10).
                let r = |m: P| (len(sub(a, m)) - len(sub(b, m))).abs();
                let sweep = |m: P| {
                    let (u, v) = (sub(a, m), sub(b, m));
                    let t = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
                    if turn_left { t } else { -t }
                };
                let all = [[1.0, 1.0], [1.0, -1.0], [-1.0, 1.0], [-1.0, -1.0]]
                    .map(|s| add(a, [mid[0] * s[0], mid[1] * s[1]]));
                m = (all.into_iter())
                    .filter(|m| (-1e-6..1.572).contains(&sweep(*m)))
                    .min_by(|p, q| r(*p).total_cmp(&r(*q)))
                    .unwrap_or(m);
                if len(sub(a, b)) < 1e-9 {
                    return vec![a, b];
                }
            }
            let mut l = vec![a];
            l.extend(arc(a, b, m, turn_left));
            l
        };
        match (todo, &mut region) {
            (1, Some(l)) => {
                let p = path(at, to);
                match l.last_mut() {
                    Some(l) => l.extend(&p[1..]),
                    None => l.push(p),
                }
            }
            (2, Some(l)) => l.push(vec![to]),
            (1, None) => match tools.get(&now) {
                Some(Tool::Round(w)) => {
                    out.push((dark, stroke(&path(at, to), w * put.scale)));
                }
                Some(Tool::Area(a)) => {
                    // The whole shape dragged along the line (8.2.3).
                    let p = path(at, to);
                    for q in p.windows(2) {
                        let ends: Vec<Vec<P>> =
                            put.on(a, q[0]).into_iter().chain(put.on(a, q[1])).collect();
                        let points: Vec<_> = ends
                            .iter()
                            .flatten()
                            .map(|p| manifold_rust::linalg::Vec2::new(p[0], p[1]))
                            .collect();
                        out.push((dark, loops(&CrossSection::hull_points(&points))));
                    }
                }
                _ => {
                    return Err(format!(
                        "it draws with D{now}, which it never says the shape of"
                    ));
                }
            },
            (3, None) => match tools.get(&now) {
                Some(Tool::Round(w)) => out.push((dark, vec![ring(to, w * put.scale)])),
                Some(Tool::Area(a)) => out.push((dark, put.on(a, to))),
                Some(Tool::Block(b)) => {
                    out.extend(b.iter().map(|(d, l)| (*d == dark, put.on(l, to))));
                }
                None => {
                    return Err(format!(
                        "it draws with D{now}, which it never says the shape of"
                    ));
                }
            },
            _ => {}
        }
        at = to;
    }
    if let Some((None, by, before)) = open.pop() {
        repeat(&mut out, before, by)?;
    }
    Ok(Image {
        function,
        cover: painted(out),
    })
}

/// Full and empty laid over each other in the order they came (4.9.2).
fn painted(l: Vec<Piece>) -> CrossSection {
    let mut all = CrossSection::from_polygons_fill(vec![]);
    let mut l = l.into_iter().peekable();
    while let Some((dark, mut now)) = l.next() {
        while let Some((_, more)) = l.next_if(|n| n.0 == dark) {
            now.extend(more);
        }
        let c = cover(now);
        all = match (dark, all.is_empty()) {
            (true, true) => c,
            (true, false) => all.union(&c),
            (false, _) => all.difference(&c),
        };
    }
    all
}

/// Holes as a drill file has them: across, and the way the drill goes, which
/// is one point for a plain hole.
pub struct Drills {
    pub function: String,
    pub holes: Vec<(f64, Vec<P>)>,
}

impl Drills {
    pub fn cover(&self) -> CrossSection {
        cover((self.holes.iter()).flat_map(|(w, l)| stroke(l, *w)))
    }
}

pub fn excellon(s: &str) -> Result<Drills, String> {
    let mut k = 25.4;
    // Digits before and after the point where it is left out, and whether the
    // zeros in front are written. Nothing in the file says for sure: these are
    // the usual 2.4 inches and 3.3 millimetres (XNC 1).
    let (mut digits, mut lead) = ((2usize, 4usize), true);
    let mut tools: HashMap<u32, f64> = HashMap::new();
    let (mut now, mut at, mut steps) = (0.0, [0.0; 2], false);
    let (mut route, mut down, mut how) = (false, false, 1u8);
    let mut out = Drills {
        function: String::new(),
        holes: vec![],
    };
    let mut head = false;
    for line in s.lines() {
        let w = line.trim();
        if let Some(note) = w.strip_prefix(';') {
            let note = note.trim();
            if let Some(f) = note.strip_prefix("#@! TF.FileFunction,") {
                out.function = f.into();
            } else if let Some((a, b)) = note
                .strip_prefix("FILE_FORMAT=")
                .and_then(|f| f.split_once(':'))
                && let (Ok(a), Ok(b)) = (a.trim().parse(), b.trim().parse())
            {
                digits = (a, b);
            }
            continue;
        }
        let up = w.to_ascii_uppercase();
        if up == "M48" {
            head = true;
        }
        if up.starts_with("METRIC") || up.starts_with("INCH") || up == "M71" || up == "M72" {
            let metric = up.starts_with("METRIC") || up == "M71";
            (k, digits) = if metric {
                (1.0, (3, 3))
            } else {
                (25.4, (2, 4))
            };
            if up.contains("TZ") {
                lead = false;
            } else if up.contains("LZ") {
                lead = true;
            }
            // Some write the digits out: METRIC,LZ,000.000
            if let Some(f) = up
                .split(',')
                .find(|f| f.contains('.') && f.chars().all(|c| "0.".contains(c)))
            {
                let (a, b) = f.split_once('.').unwrap_or_default();
                digits = (a.len(), b.len());
            }
            continue;
        }
        if matches!(up.as_str(), "%" | "M95") {
            head = false;
            continue;
        }
        if up == "M30" || up == "M00" {
            break;
        }
        if up.starts_with("FMAT")
            || up.starts_with("VER")
            || up.starts_with("ICI")
            || up.starts_with("DETECT")
            || up.starts_with("ATC")
        {
            steps |= up == "ICI,ON";
            continue;
        }
        if up.starts_with('T') {
            let l = letters(&up);
            let Some(n) = l.first().and_then(|t| {
                let d: String = t.1.chars().take_while(|c| c.is_ascii_digit()).collect();
                d.parse::<u32>().ok()
            }) else {
                continue;
            };
            if let Some((_, c)) = l.iter().find(|t| t.0 == 'C') {
                let c: f64 = c
                    .parse()
                    .map_err(|_| format!("a drill can't be read: {w}"))?;
                tools.insert(n, c * k);
            }
            if !head {
                now = match (n, tools.get(&n)) {
                    (0, _) => now,
                    (_, Some(d)) => *d,
                    _ => {
                        return Err(format!(
                            "it uses drill T{n}, which it never gives the size of"
                        ));
                    }
                };
            }
            continue;
        }
        for (c, n) in letters(&up) {
            match (c, n.parse::<u32>().unwrap_or(999)) {
                ('G', 0) => (route, down) = (true, false),
                ('G', g @ 1..=3) if route => how = g as u8,
                ('G', 5 | 81) => (route, down) = (false, false),
                ('G', 90) => steps = false,
                ('G', 91) => steps = true,
                ('M', 15) => down = true,
                ('M', 16 | 17) => down = false,
                ('M', 71) => k = 1.0,
                ('M', 72) => k = 25.4,
                _ => {}
            }
        }
        let place = |s: &str, from: P| -> Result<(P, bool, Option<f64>, usize), String> {
            let (mut to, mut any, mut radius, mut times) = (from, false, None, 0);
            for (c, n) in letters(s) {
                let bad = || format!("a place in it can't be read: {w}");
                if !matches!(c, 'X' | 'Y' | 'A' | 'R') {
                    continue;
                }
                if c == 'R' {
                    times = n.parse().map_err(|_| bad())?;
                    continue;
                }
                let (minus, d) = (n.starts_with('-'), n.trim_start_matches(['-', '+']));
                let x: f64 = if d.contains('.') {
                    d.parse().map_err(|_| bad())?
                } else {
                    let all = digits.0 + digits.1;
                    let d = if lead {
                        format!("{d:0<all$}")
                    } else {
                        d.to_string()
                    };
                    d.parse::<f64>().map_err(|_| bad())? / 10f64.powi(digits.1 as i32)
                } * k;
                let x = if minus { -x } else { x };
                match c {
                    'A' => radius = Some(x),
                    _ => {
                        let i = usize::from(c == 'Y');
                        to[i] = if steps { from[i] + x } else { x };
                        any = true;
                    }
                }
            }
            Ok((to, any, radius, times))
        };
        // A slot from one place to another.
        if let Some((a, b)) = up.split_once("G85") {
            let a = place(a, at)?.0;
            let b = place(b, a)?.0;
            out.holes.push((now, vec![a, b]));
            at = b;
            continue;
        }
        let (to, any, radius, times) = place(&up, at)?;
        if head || (!any && times == 0) {
            continue;
        }
        if times > 100_000 || out.holes.len() > 1_000_000 {
            return Err("it has more holes than Tessel can draw".into());
        }
        if !route {
            if times > 0 {
                // The same step again and again.
                let by = place(&up.replacen(&format!("R{times}"), "", 1), [0.0; 2])?.0;
                for i in 1..=times {
                    let p = add(at, [by[0] * i as f64, by[1] * i as f64]);
                    out.holes.push((now, vec![p]));
                }
                at = add(at, [by[0] * times as f64, by[1] * times as f64]);
                continue;
            }
            out.holes.push((now, vec![to]));
        } else if down {
            let l = match radius {
                Some(r) if how != 1 && len(sub(to, at)) > 1e-9 => {
                    // The short way round, with the middle on the proper side (XNC 3.13).
                    let d = sub(to, at);
                    let half = len(d) / 2.0;
                    let up = (r * r - half * half).max(0.0).sqrt() / (2.0 * half);
                    let side = if how == 3 { 1.0 } else { -1.0 };
                    let m = [
                        (at[0] + to[0]) / 2.0 - d[1] * up * side,
                        (at[1] + to[1]) / 2.0 + d[0] * up * side,
                    ];
                    let mut l = vec![at];
                    l.extend(arc(at, to, m, how == 3));
                    l
                }
                _ => vec![at, to],
            };
            out.holes.push((now, l));
        }
        at = to;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covers(s: &str) -> f64 {
        gerber(s).unwrap().cover.area()
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 0.003 * b.abs().max(1.0), "{a} is not {b}");
    }
    const HEAD: &str = "%FSLAX26Y26*%%MOMM*%";
    const PI: f64 = std::f64::consts::PI;

    #[test]
    fn standard_shapes_cover_what_the_specification_says() {
        near(
            covers(&format!("{HEAD}%ADD10C,2X1*%D10*X0Y0D03*M02*")),
            PI * 0.75,
        );
        near(covers(&format!("{HEAD}%ADD10R,2X1*%D10*X0Y0D03*M02*")), 2.0);
        near(
            covers(&format!("{HEAD}%ADD10O,2X1*%D10*X0Y0D03*M02*")),
            1.0 + PI / 4.0,
        );
        // Six corners, two across.
        near(
            covers(&format!("{HEAD}%ADD10P,2X6*%D10*X0Y0D03*M02*")),
            1.5 * 3f64.sqrt(),
        );
        // A line keeps its round ends.
        near(
            covers(&format!(
                "{HEAD}%ADD10C,1*%D10*G01*X0Y0D02*X3000000Y0D01*M02*"
            )),
            3.0 + PI / 4.0,
        );
    }

    #[test]
    fn a_macro_works_out_its_sums_and_takes_away() {
        // A square with a hole, whose size is worked out from the first value.
        let m = "%AMDonut*$2=$1x2*21,1,$2,$2,0,0,45*1,0,$1,0,0*%%ADD10Donut,1*%";
        near(
            covers(&format!("{HEAD}{m}D10*X0Y0D03*M02*")),
            4.0 - PI / 4.0,
        );
        // The turn is about the origin, not the middle of the bar (4.5.3).
        let m = "%AMBar*21,1,2,1,5,0,90*%%ADD10Bar*%";
        let c = gerber(&format!("{HEAD}{m}D10*X0Y0D03*M02*")).unwrap().cover;
        let b = c.bounds();
        near(b.min.y, 4.0);
        near(b.max.x, 0.5);
    }

    #[test]
    fn areas_arcs_clearing_and_repeats_are_drawn() {
        // A disc drawn as two half turns, with a square cleared from it.
        let disc =
            "G36*G75*X1000000Y0D02*G03*X-1000000Y0I-1000000J0D01*X1000000Y0I1000000J0D01*G37*";
        near(covers(&format!("{HEAD}{disc}M02*")), PI);
        let hole = "%LPC*%%ADD10R,1X1*%D10*X0Y0D03*";
        near(covers(&format!("{HEAD}{disc}{hole}M02*")), PI - 1.0);
        let many = "%ADD10R,1X1*%%SRX3Y2I2J2*%D10*X0Y0D03*%SR*%";
        near(covers(&format!("{HEAD}{many}M02*")), 6.0);
        // One full turn when it ends where it began.
        let full = "%ADD10C,0.2*%D10*X1000000Y0D02*G75*G03*X1000000Y0I-1000000J0D01*";
        near(covers(&format!("{HEAD}{full}M02*")), 2.0 * PI * 0.2);
        // A quarter turn with signs left out, as files once had it.
        let old =
            "G36*X1000000Y0D02*G74*G03*X0Y1000000I1000000J0D01*G01*X0Y0D01*X1000000Y0D01*G37*";
        near(covers(&format!("{HEAD}{old}M02*")), PI / 4.0);
    }

    #[test]
    fn a_shape_that_was_never_given_is_an_error_and_not_a_gap() {
        let e = gerber(&format!("{HEAD}D12*X0Y0D03*M02*")).err().unwrap();
        assert!(e.contains("D12"), "{e}");
    }

    #[test]
    fn older_drill_files_are_read_with_their_left_out_points() {
        let a = excellon("M48\nINCH,LZ\nT1C0.0400\n%\nT1\nX01Y005\nX015Y005\nM30\n").unwrap();
        near(a.holes[0].0, 1.016);
        near(a.holes[0].1[0][0], 25.4);
        near(a.holes[1].1[0][0], 38.1);
        near(a.holes[0].1[0][1], 12.7);
        let b =
            excellon("M48\nMETRIC,TZ\nT01C1.000\n%\nG05\nT01\nX1500Y-2000\nX0Y0G85X3000Y0\nM30\n")
                .unwrap();
        near(b.holes[0].1[0][1], -2.0);
        near(b.cover().area(), 2.0 * PI / 4.0 + 3.0);
        // The specification's own example of a rout.
        let c = excellon(
            "M48\nMETRIC\nT01C0.300\n%\nG05\nT01\nG00X8.01Y3.825\nM15\nG01X6.54Y3.825\nM16\nM30\n",
        )
        .unwrap();
        near(len(sub(c.holes[0].1[0], c.holes[0].1[1])), 1.47);
    }
}
