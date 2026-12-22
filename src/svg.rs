//! Outlines from SVG path data, so a logo can be raised or cut as it is.

/// The closed outlines of a path, y down as SVG has it.
pub fn outlines(d: &str) -> Result<Vec<Vec<[f64; 2]>>, String> {
    let mut r = Reader {
        s: d.as_bytes(),
        i: 0,
    };
    let mut all: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut now: Vec<[f64; 2]> = Vec::new();
    let (mut p, mut start) = ([0.0; 2], [0.0; 2]);
    // The last control point, and what kind of curve it belonged to.
    let mut ctrl: Option<(u8, [f64; 2])> = None;
    let mut cmd = 0u8;
    while r.more() {
        let c = r.s[r.i];
        if c.is_ascii_alphabetic() {
            cmd = c;
            r.i += 1;
        } else if cmd == 0 || cmd.eq_ignore_ascii_case(&b'z') {
            return Err(r.wrong());
        }
        let rel = cmd.is_ascii_lowercase();
        let o = if rel { p } else { [0.0; 2] };
        let kind = cmd.to_ascii_uppercase();
        let was = ctrl.take();
        let mirror = |k: u8| match was {
            Some((w, c)) if w == k => [2.0 * p[0] - c[0], 2.0 * p[1] - c[1]],
            _ => p,
        };
        if kind != b'M' && kind != b'Z' && now.is_empty() {
            now.push(p);
        }
        match kind {
            b'M' => {
                p = r.point(o)?;
                start = p;
                all.push(std::mem::replace(&mut now, vec![p]));
                // More pairs after a move are lines.
                cmd = if rel { b'l' } else { b'L' };
            }
            b'Z' => {
                all.push(std::mem::take(&mut now));
                p = start;
            }
            b'L' => {
                p = r.point(o)?;
                now.push(p);
            }
            b'H' => {
                p[0] = o[0] + r.num()?;
                now.push(p);
            }
            b'V' => {
                p[1] = o[1] + r.num()?;
                now.push(p);
            }
            b'C' | b'S' => {
                let a = if kind == b'C' {
                    r.point(o)?
                } else {
                    mirror(b'C')
                };
                let (b, e) = (r.point(o)?, r.point(o)?);
                curve(&mut now, [p, a, b, e]);
                ctrl = Some((b'C', b));
                p = e;
            }
            b'Q' | b'T' => {
                let a = if kind == b'Q' {
                    r.point(o)?
                } else {
                    mirror(b'Q')
                };
                let e = r.point(o)?;
                let to = |q: [f64; 2]| [0, 1].map(|i| q[i] + (a[i] - q[i]) * 2.0 / 3.0);
                curve(&mut now, [p, to(p), to(e), e]);
                ctrl = Some((b'Q', a));
                p = e;
            }
            b'A' => {
                let (rx, ry, turn) = (r.num()?.abs(), r.num()?.abs(), r.num()?.to_radians());
                let (large, sweep) = (r.flag()?, r.flag()?);
                let e = r.point(o)?;
                arc(&mut now, p, e, [rx, ry], turn, large, sweep);
                p = e;
            }
            _ => return Err(format!("\"{}\" is not an SVG path command", cmd as char)),
        }
    }
    all.push(now);
    all.retain(|l| l.len() > 2);
    if all.is_empty() {
        return Err("the path has no closed outline".into());
    }
    Ok(all)
}

fn curve(to: &mut Vec<[f64; 2]>, [a, b, c, d]: [[f64; 2]; 4]) {
    for n in 1..=20 {
        let t = n as f64 / 20.0;
        let u = 1.0 - t;
        let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        to.push([0, 1].map(|i| k[0] * a[i] + k[1] * b[i] + k[2] * c[i] + k[3] * d[i]));
    }
}

/// From two ends to a centre and angles, as the SVG standard lays it out.
fn arc(
    to: &mut Vec<[f64; 2]>,
    a: [f64; 2],
    b: [f64; 2],
    [mut rx, mut ry]: [f64; 2],
    turn: f64,
    large: bool,
    sweep: bool,
) {
    if rx == 0.0 || ry == 0.0 || a == b {
        return to.push(b);
    }
    let (sin, cos) = turn.sin_cos();
    let h = [(a[0] - b[0]) / 2.0, (a[1] - b[1]) / 2.0];
    let (x, y) = (cos * h[0] + sin * h[1], cos * h[1] - sin * h[0]);
    let over = (x / rx).powi(2) + (y / ry).powi(2);
    if over > 1.0 {
        rx *= over.sqrt();
        ry *= over.sqrt();
    }
    let under = (rx * y).powi(2) + (ry * x).powi(2);
    let k = (((rx * ry).powi(2) - under) / under).max(0.0).sqrt();
    let k = if large == sweep { -k } else { k };
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let from = ((y - cy) / ry).atan2((x - cx) / rx);
    let mut by = ((-y - cy) / ry).atan2((-x - cx) / rx) - from;
    let whole = std::f64::consts::TAU;
    if sweep && by < 0.0 {
        by += whole;
    } else if !sweep && by > 0.0 {
        by -= whole;
    }
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let n = (by.abs() / whole * 72.0).ceil().max(2.0) as usize;
    for i in 1..n {
        let (s, c) = (from + by * i as f64 / n as f64).sin_cos();
        let (x, y) = (cx + rx * c, cy + ry * s);
        to.push([mid[0] + cos * x - sin * y, mid[1] + sin * x + cos * y]);
    }
    to.push(b);
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
}
impl Reader<'_> {
    fn more(&mut self) -> bool {
        while self.i < self.s.len()
            && (self.s[self.i] == b',' || self.s[self.i].is_ascii_whitespace())
        {
            self.i += 1;
        }
        self.i < self.s.len()
    }
    fn wrong(&self) -> String {
        format!("the SVG path cannot be read at character {}", self.i + 1)
    }
    fn num(&mut self) -> Result<f64, String> {
        self.more();
        let from = self.i;
        let (mut dot, mut exp) = (false, false);
        while let Some(&c) = self.s.get(self.i) {
            let ok = match c {
                b'0'..=b'9' => true,
                b'+' | b'-' => self.i == from || matches!(self.s[self.i - 1], b'e' | b'E'),
                b'.' => !dot && !exp,
                b'e' | b'E' => !exp && self.i > from,
                _ => false,
            };
            if !ok {
                break;
            }
            dot |= c == b'.';
            exp |= c.eq_ignore_ascii_case(&b'e');
            self.i += 1;
        }
        std::str::from_utf8(&self.s[from..self.i])
            .ok()
            .and_then(|t| t.parse::<f64>().ok())
            .filter(|n| n.is_finite())
            .ok_or_else(|| self.wrong())
    }
    fn point(&mut self, o: [f64; 2]) -> Result<[f64; 2], String> {
        Ok([o[0] + self.num()?, o[1] + self.num()?])
    }
    /// Flags may stand against what follows: `a1 1 0 01.5.5`.
    fn flag(&mut self) -> Result<bool, String> {
        self.more();
        let c = self.s.get(self.i).copied();
        self.i += 1;
        match c {
            Some(b'0') => Ok(false),
            Some(b'1') => Ok(true),
            _ => Err(self.wrong()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(l: &[[f64; 2]]) -> f64 {
        (0..l.len())
            .map(|i| {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                (a[0] * b[1] - b[0] * a[1]) / 2.0
            })
            .sum()
    }

    #[test]
    fn reads_every_kind_of_command() {
        let one = |d: &str| area(&outlines(d).unwrap()[0]).abs();
        assert_eq!(one("M0 0h10v5H0z"), 50.0);
        assert_eq!(one("m1,1 10,0 0,5-10,0z"), 50.0);
        let round = std::f64::consts::PI * 25.0;
        for d in [
            "M-5 0A5 5 0 1 0 5 0A5 5 0 1 0-5 0Z",
            "M-5 0a5 5 0 1010 0a5 5 0 10-10 0",
            "M-5 0C-5-2.761-2.761-5 0-5S5-2.761 5 0 2.761 5 0 5-5 2.761-5 0z",
        ] {
            assert!((one(d) - round).abs() < 0.3, "{d}: {}", one(d));
        }
        assert!((one("M0 0Q5 10 10 0z") - 100.0 / 3.0).abs() < 0.2);
        assert!((one("M0 0Q5 10 10 0T20 0V-10H0z") - 200.0).abs() < 0.5);
        // After a close, drawing goes on from where that outline began.
        let two = outlines("M0 0h4v4h-4zm10 0h4v4h-4zl1 0 0 1z").unwrap();
        assert_eq!(
            (two.len(), two[1][0], two[2][0]),
            (3, [10.0, 0.0], [10.0, 0.0])
        );
        for bad in [
            "",
            "M0 0",
            "10 10",
            "M0 0 L5",
            "M0 0 X5 5",
            "M0 0h1v1z 5",
            "M0 0L1 e",
        ] {
            assert!(outlines(bad).is_err(), "{bad}");
        }
    }
}
