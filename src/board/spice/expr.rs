//! Numbers as people and makers write them, and the sums in makers' models.
use super::dual::Dual;
use std::collections::HashMap;

/// A number the SPICE way: "1k", "10MEG", "3mA". There M is a thousandth.
pub fn number(s: &str) -> Option<f64> {
    let (v, rest) = lead(s.trim())?;
    let r = rest.to_ascii_lowercase();
    let by = if r.starts_with("meg") {
        1e6
    } else if r.starts_with("mil") {
        25.4e-6
    } else {
        match r.chars().next() {
            Some('t') => 1e12,
            Some('g') => 1e9,
            Some('k') => 1e3,
            Some('m') => 1e-3,
            Some('u' | 'µ' | 'μ') => 1e-6,
            Some('n') => 1e-9,
            Some('p') => 1e-12,
            Some('f') => 1e-15,
            Some(c) if c.is_ascii_digit() || "+-*/.(".contains(c) => return None,
            _ => 1.0,
        }
    };
    Some(v * by)
}

fn lead(s: &str) -> Option<(f64, &str)> {
    let b = s.as_bytes();
    let mut i = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    let digits = |mut i: usize| {
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        i
    };
    i = digits(i);
    if b.get(i) == Some(&b'.') {
        i = digits(i + 1);
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let j = i + 1 + usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
        if digits(j) > j {
            i = digits(j);
        }
    }
    Some((s[..i].parse().ok()?, &s[i..]))
}

/// A value the way it is written on a diagram: "4.7k", "4k7", "4R7", "100n",
/// "10 uF", "1M", "1/4W", "5 V". Here M is a million and m a thousandth.
pub fn value(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let (v, rest) = lead(&s)?;
    let rest = rest.trim_start();
    if let Some(d) = rest.strip_prefix('/')
        && let Some((d, _)) = lead(d.trim())
    {
        return Some(v / d);
    }
    let mut c = rest.chars();
    let by = match c.next() {
        Some('T') => 1e12,
        Some('G') => 1e9,
        Some('M') => 1e6,
        Some('k' | 'K') => 1e3,
        Some('m') if rest.to_ascii_lowercase().starts_with("meg") => 1e6,
        Some('m') => 1e-3,
        Some('u' | 'µ' | 'μ') => 1e-6,
        Some('n') => 1e-9,
        Some('p') => 1e-12,
        Some('f') if !rest.starts_with("farad") => 1e-15,
        Some('R' | 'r' | 'V' | 'v' | 'F' | 'H' | 'L' | '\u{3a9}' | '\u{2126}') => 1.0,
        _ => return Some(v),
    };
    // "4k7": the letter stands where the point would.
    let tail: String = c.clone().take_while(|c| c.is_ascii_digit()).collect();
    if !tail.is_empty() && v.fract() == 0.0 && !s.contains('.') {
        return Some(format!("{v}.{tail}").parse::<f64>().ok()? * by);
    }
    Some(v * by)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Less,
    More,
    And,
    Or,
    Same,
}

/// A sum. `Var` counts through what it reads from the circuit.
#[derive(Clone, Debug)]
pub enum Ex {
    Num(f64),
    Var(usize),
    Time,
    Bin(Op, Box<Ex>, Box<Ex>),
    Fun(String, Vec<Ex>),
}

/// What a sum reads: the volts between two nodes, or the amps in a source.
#[derive(Clone, Debug, PartialEq)]
pub enum Reads {
    Volts(String, String),
    Amps(String),
}

type D = Dual<1>;
impl Ex {
    /// `x` is what the circuit has now; the slope is for x[by].
    pub fn at(&self, x: &[f64], by: usize, t: f64) -> D {
        match self {
            Ex::Num(v) => D::of(*v),
            Ex::Time => D::of(t),
            Ex::Var(i) => Dual {
                v: x[*i],
                d: [f64::from(*i == by)],
            },
            Ex::Bin(op, a, b) => {
                let (a, b) = (a.at(x, by, t), b.at(x, by, t));
                let yes = |c: bool| D::of(f64::from(c));
                match op {
                    Op::Add => a + b,
                    Op::Sub => a - b,
                    Op::Mul => a * b,
                    Op::Div => a / if b.v.abs() < 1e-30 { D::of(1e-30) } else { b },
                    Op::Pow => power(a, b),
                    Op::Less => yes(a.v < b.v),
                    Op::More => yes(a.v > b.v),
                    Op::Same => yes(a.v == b.v),
                    Op::And => yes(a.v > 0.5 && b.v > 0.5),
                    Op::Or => yes(a.v > 0.5 || b.v > 0.5),
                }
            }
            Ex::Fun(f, a) => {
                let g = |i: usize| a[i].at(x, by, t);
                let u = g(0);
                match f.as_str() {
                    "abs" => {
                        if u.v < 0.0 {
                            -u
                        } else {
                            u
                        }
                    }
                    "sqrt" => u.sqrt(),
                    "exp" => u.exp(),
                    "ln" | "log" => u.max(D::of(1e-300)).ln(),
                    "log10" => u.max(D::of(1e-300)).ln() / std::f64::consts::LN_10,
                    "sin" => u.chain(u.v.sin(), u.v.cos()),
                    "cos" => u.chain(u.v.cos(), -u.v.sin()),
                    "tan" => u.chain(u.v.tan(), 1.0 / u.v.cos().powi(2)),
                    "atan" | "arctan" => u.chain(u.v.atan(), 1.0 / (1.0 + u.v * u.v)),
                    "sinh" => u.chain(u.v.sinh(), u.v.cosh()),
                    "cosh" => u.chain(u.v.cosh(), u.v.sinh()),
                    "tanh" => u.tanh(),
                    "min" => u.min(g(1)),
                    "max" => u.max(g(1)),
                    "limit" => {
                        let (a, b) = (g(1), g(2));
                        u.max(a.min(b)).min(a.max(b))
                    }
                    "pow" | "pwr" => power(if f == "pwr" && u.v < 0.0 { -u } else { u }, g(1)),
                    "pwrs" if u.v < 0.0 => -power(-u, g(1)),
                    "pwrs" => power(u, g(1)),
                    "sgn" => D::of(if u.v == 0.0 { 0.0 } else { u.v.signum() }),
                    "u" | "stp" => D::of(f64::from(u.v > 0.0)),
                    "uramp" => u.max(D::of(0.0)),
                    "int" => D::of(u.v.trunc()),
                    "not" => D::of(f64::from(u.v <= 0.5)),
                    "if" => g(if u.v > 0.5 { 1 } else { 2 }),
                    // table(x, x0, y0, x1, y1...)
                    _ => {
                        let n = (a.len() - 1) / 2;
                        let p = |k: usize| (g(1 + 2 * k).v, g(2 + 2 * k).v);
                        let (first, last) = (p(0), p(n - 1));
                        if u.v <= first.0 {
                            return D::of(first.1);
                        }
                        if u.v >= last.0 {
                            return D::of(last.1);
                        }
                        let k = (1..n).find(|k| p(*k).0 >= u.v).unwrap_or(n - 1);
                        let (a, b) = (p(k - 1), p(k));
                        let m = (b.1 - a.1) / (b.0 - a.0).max(1e-300);
                        u.chain(a.1 + m * (u.v - a.0), m)
                    }
                }
            }
        }
    }
}

fn power(a: D, b: D) -> D {
    if b.d[0] != 0.0 && a.v > 0.0 {
        return (a.ln() * b).exp();
    }
    // A negative number to a power that is not whole is taken as zero.
    let v = a.v.powf(b.v);
    if v.is_nan() || (a.v == 0.0 && b.v < 1.0) {
        return D::of(if b.v == 0.0 { 1.0 } else { 0.0 });
    }
    let s = if b.v == 0.0 {
        0.0
    } else {
        b.v * a.v.powf(b.v - 1.0)
    };
    a.chain(v, s)
}

const FUNS: [(&str, usize); 31] = [
    ("abs", 1),
    ("sqrt", 1),
    ("exp", 1),
    ("ln", 1),
    ("log", 1),
    ("log10", 1),
    ("sin", 1),
    ("cos", 1),
    ("tan", 1),
    ("atan", 1),
    ("arctan", 1),
    ("sinh", 1),
    ("cosh", 1),
    ("tanh", 1),
    ("min", 2),
    ("max", 2),
    ("limit", 3),
    ("pow", 2),
    ("pwr", 2),
    ("pwrs", 2),
    ("sgn", 1),
    ("u", 1),
    ("stp", 1),
    ("uramp", 1),
    ("int", 1),
    ("not", 1),
    ("if", 3),
    ("table", 5),
    ("tbl", 5),
    ("inv", 1),
    ("buf", 1),
];

/// Reads a sum. `known` are the parameters; what it reads from the circuit is
/// added to `reads`.
pub fn read(s: &str, known: &HashMap<String, f64>, reads: &mut Vec<Reads>) -> Result<Ex, String> {
    let mut r = Reader {
        c: s.chars().filter(|c| !"{}'\"".contains(*c)).collect(),
        i: 0,
        known,
        reads,
        deep: 0,
    };
    let e = r.pick()?;
    match r.peek() {
        None => Ok(e),
        Some(c) => Err(format!("\"{c}\" was not expected in \"{}\"", s.trim())),
    }
}

/// A plain number, or a sum of parameters.
pub fn constant(s: &str, known: &HashMap<String, f64>) -> Result<f64, String> {
    if let Some(v) = number(s) {
        return Ok(v);
    }
    let mut reads = vec![];
    let e = read(s, known, &mut reads)?;
    if !reads.is_empty() {
        return Err(format!("\"{s}\" must be a plain number"));
    }
    let v = e.at(&[], 0, 0.0).v;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(format!("\"{s}\" does not come to a number"))
    }
}

struct Reader<'a> {
    c: Vec<char>,
    i: usize,
    known: &'a HashMap<String, f64>,
    reads: &'a mut Vec<Reads>,
    deep: usize,
}

impl Reader<'_> {
    fn peek(&mut self) -> Option<char> {
        while self.c.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
        self.c.get(self.i).copied()
    }
    fn eat(&mut self, s: &str) -> bool {
        self.peek();
        let n = s.chars().count();
        if self.c.len() >= self.i + n && self.c[self.i..self.i + n].iter().copied().eq(s.chars()) {
            self.i += n;
            true
        } else {
            false
        }
    }
    fn need(&mut self, s: &str) -> Result<(), String> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(format!(
                "a \"{s}\" is missing in \"{}\"",
                self.c.iter().collect::<String>().trim()
            ))
        }
    }
    fn pick(&mut self) -> Result<Ex, String> {
        self.deep += 1;
        if self.deep > 60 {
            return Err("a sum has too many brackets inside each other".into());
        }
        let c = self.level(0)?;
        let e = if self.eat("?") {
            let a = self.pick()?;
            self.need(":")?;
            let b = self.pick()?;
            Ex::Fun("if".into(), vec![c, a, b])
        } else {
            c
        };
        self.deep -= 1;
        Ok(e)
    }
    fn level(&mut self, l: usize) -> Result<Ex, String> {
        const OPS: [&[(&str, Op)]; 5] = [
            &[("||", Op::Or), ("|", Op::Or)],
            &[("&&", Op::And), ("&", Op::And)],
            &[
                ("==", Op::Same),
                ("<=", Op::Less),
                (">=", Op::More),
                ("<", Op::Less),
                (">", Op::More),
            ],
            &[("+", Op::Add), ("-", Op::Sub)],
            &[("*", Op::Mul), ("/", Op::Div)],
        ];
        if l == OPS.len() {
            return self.sign();
        }
        let mut a = self.level(l + 1)?;
        'more: loop {
            for (s, op) in OPS[l] {
                if self.eat(s) {
                    let b = self.level(l + 1)?;
                    a = Ex::Bin(*op, Box::new(a), Box::new(b));
                    continue 'more;
                }
            }
            return Ok(a);
        }
    }
    fn sign(&mut self) -> Result<Ex, String> {
        if self.eat("-") {
            let e = self.sign()?;
            return Ok(Ex::Bin(Op::Mul, Box::new(Ex::Num(-1.0)), Box::new(e)));
        }
        if self.eat("+") {
            return self.sign();
        }
        if self.eat("!") || self.eat("~") {
            return Ok(Ex::Fun("not".into(), vec![self.sign()?]));
        }
        let a = self.atom()?;
        if self.eat("**") || self.eat("^") {
            let b = self.sign()?;
            return Ok(Ex::Bin(Op::Pow, Box::new(a), Box::new(b)));
        }
        Ok(a)
    }
    fn name(&mut self) -> String {
        self.peek();
        let from = self.i;
        while self
            .c
            .get(self.i)
            .is_some_and(|c| c.is_alphanumeric() || "_.#$:".contains(*c))
        {
            self.i += 1;
        }
        self.c[from..self.i]
            .iter()
            .collect::<String>()
            .to_lowercase()
    }
    fn node(&mut self) -> String {
        self.peek();
        let from = self.i;
        while self
            .c
            .get(self.i)
            .is_some_and(|c| !c.is_whitespace() && !",()".contains(*c))
        {
            self.i += 1;
        }
        self.c[from..self.i]
            .iter()
            .collect::<String>()
            .to_lowercase()
    }
    fn var(&mut self, r: Reads) -> Ex {
        let i = self.reads.iter().position(|x| *x == r).unwrap_or_else(|| {
            self.reads.push(r);
            self.reads.len() - 1
        });
        Ex::Var(i)
    }
    fn atom(&mut self) -> Result<Ex, String> {
        let whole = |r: &Self| r.c.iter().collect::<String>().trim().to_string();
        match self.peek() {
            Some('(') => {
                self.i += 1;
                let e = self.pick()?;
                self.need(")")?;
                Ok(e)
            }
            Some(c) if c.is_ascii_digit() || c == '.' => {
                // The digits, a power of ten, then letters for the size and unit.
                let from = self.i;
                while self
                    .c
                    .get(self.i)
                    .is_some_and(|c| c.is_ascii_digit() || *c == '.')
                {
                    self.i += 1;
                }
                if matches!(self.c.get(self.i), Some('e' | 'E')) {
                    let s = usize::from(matches!(self.c.get(self.i + 1), Some('+' | '-')));
                    if self.c.get(self.i + 1 + s).is_some_and(char::is_ascii_digit) {
                        self.i += 2 + s;
                    }
                }
                while self.c.get(self.i).is_some_and(|c| c.is_alphanumeric()) {
                    self.i += 1;
                }
                let s: String = self.c[from..self.i].iter().collect();
                number(&s)
                    .map(Ex::Num)
                    .ok_or(format!("\"{s}\" is not a number"))
            }
            Some(c) if c.is_alphabetic() || c == '_' => {
                let n = self.name();
                if self.peek() != Some('(') {
                    return match n.as_str() {
                        "time" => Ok(Ex::Time),
                        "pi" => Ok(Ex::Num(std::f64::consts::PI)),
                        _ => self.known.get(&n).map(|v| Ex::Num(*v)).ok_or(format!(
                            "nothing says what \"{n}\" is in \"{}\"",
                            whole(self)
                        )),
                    };
                }
                self.i += 1;
                if n == "v" {
                    let a = self.node();
                    let b = if self.eat(",") {
                        self.node()
                    } else {
                        "0".into()
                    };
                    self.need(")")?;
                    return Ok(self.var(Reads::Volts(a, b)));
                }
                if n == "i" {
                    let a = self.node();
                    self.need(")")?;
                    return Ok(self.var(Reads::Amps(a)));
                }
                let mut a = vec![self.pick()?];
                while self.eat(",") {
                    a.push(self.pick()?);
                }
                self.need(")")?;
                let want = FUNS.iter().find(|f| f.0 == n).map(|f| f.1);
                let table = n == "table" || n == "tbl";
                match want {
                    Some(w) if a.len() == w || (table && a.len() >= w && a.len() % 2 == 1) => {}
                    Some(_) => {
                        return Err(format!(
                            "{n}() has the wrong number of values in \"{}\"",
                            whole(self)
                        ));
                    }
                    None => return Err(format!("the function {n}() is not known here")),
                }
                Ok(match n.as_str() {
                    "inv" => Ex::Fun("not".into(), a),
                    "buf" => Ex::Fun(
                        "u".into(),
                        vec![Ex::Bin(
                            Op::Sub,
                            Box::new(a.remove(0)),
                            Box::new(Ex::Num(0.5)),
                        )],
                    ),
                    _ => Ex::Fun(n, a),
                })
            }
            _ => Err(format!("something is missing in \"{}\"", whole(self))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_read_as_people_write_them() {
        for (s, v) in [
            ("4.7k", 4700.0),
            ("4k7", 4700.0),
            ("4R7", 4.7),
            ("100n", 1e-7),
            ("10 uF", 1e-5),
            ("1M", 1e6),
            ("1m", 1e-3),
            ("1/4W", 0.25),
            ("5 V", 5.0),
            ("2n2", 2.2e-9),
            ("220", 220.0),
            ("0,1", 0.1),
            ("250mW", 0.25),
            ("1kHz", 1e3),
            ("100nF 50V", 1e-7),
            ("10V", 10.0),
        ] {
            let got = value(s).unwrap();
            assert!((got / v - 1.0).abs() < 1e-12, "{s}: {got}");
        }
        assert_eq!(value("ATmega"), None);
        assert_eq!(number("10MEG"), Some(1e7));
        assert_eq!(number("3mA"), Some(3e-3));
    }

    #[test]
    fn sums_and_their_slopes() {
        let known = HashMap::from([("gain".to_string(), 3.0)]);
        let mut r = vec![];
        let e = read(
            "{gain*V(a,b)^2 + if(V(c)>1, 2k, -1) + limit(I(V1), -1, 1)}",
            &known,
            &mut r,
        )
        .unwrap();
        assert_eq!(r.len(), 3);
        let y = e.at(&[2.0, 5.0, 9.0], 0, 0.0);
        assert_eq!((y.v, y.d[0]), (12.0 + 2000.0 + 1.0, 12.0));
        assert_eq!(constant("2*gain+1", &known), Ok(7.0));
        assert!(read("nope+1", &known, &mut r).unwrap_err().contains("nope"));
        assert_eq!(constant("table(1.5, 0,0, 1,10, 2,30)", &known), Ok(20.0));
        assert_eq!(constant("-2**2", &known), Ok(-4.0));
    }
}
