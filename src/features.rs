//! What the Design tab needs from the language besides shapes: rolling back,
//! reference planes and axes, configurations with equations, mates, and the
//! tools that change a face or make a pattern.
use super::*;
use crate::faces::{heal, reshape};
use rhai::{Map, NativeCallContext};
use serde::Serialize;

#[path = "mates.rs"]
pub mod mates;
use mates::{Free, Hold, Mate, Rest, drag::Tied};
#[path = "carry.rs"]
mod carry;
#[path = "holes.rs"]
pub mod holes;
#[path = "wrap.rs"]
mod wrap;

/// A plane (`n` is what it faces) or an axis (`n` is where it runs).
#[derive(Clone, Debug, Serialize)]
pub struct Reference {
    pub name: String,
    pub plane: bool,
    pub p: [f64; 3],
    pub n: [f64; 3],
}

/// Sets of values for one part, and the set in use.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Table {
    pub active: String,
    pub sets: Vec<String>,
    #[serde(skip)]
    values: HashMap<String, Entry>,
}
#[derive(Clone, Debug)]
enum Entry {
    Number(f64),
    /// Worked out from other sizes, by their names.
    Sum(String),
}

/// What a model carries besides its shape.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Extra {
    pub refs: Vec<Reference>,
    pub table: Option<Table>,
    /// Sizes the script works out for itself, at the top level.
    pub worked: Vec<(String, f64)>,
    /// What the mates leave free, part by part.
    pub free: Vec<Free>,
    /// Why this is not the whole model, when it was rolled back.
    pub rolled: Option<String>,
    /// How often the person's own materials had been changed when it was made.
    #[serde(skip)]
    pub stuff: usize,
    /// Which parts are sheet metal, and which are frames.
    pub work: crate::sheet::Work,
    /// Threads, for the view to draw.
    pub threads: Vec<holes::Thread>,
    /// Every thread the script made, whether or not it is still there.
    #[serde(skip)]
    pub(super) marks: Vec<holes::Thread>,
    /// What is bought, noted, grouped, and in which order it goes together.
    pub kept: words::Kept,
    /// Where place_board() put the circuit board.
    pub placed: Option<crate::board::physical::Pose>,
    #[serde(skip)]
    pub(super) mates: Vec<Mate>,
    #[serde(skip)]
    pub(super) rests: Vec<Rest>,
    /// The mates as solved, to drag parts within them.
    #[serde(skip)]
    pub tied: Option<Arc<Tied>>,
}

/// The mark on the name of something that is still being made.
pub const UNDONE: char = '…';

/// The part of a script a roll-back builds, and what to say about it.
pub(super) fn cut(src: &str, upto: Option<usize>) -> (&str, Option<String>) {
    let Some(end) = upto else { return (src, None) };
    let mut end = end.min(src.len());
    while !src.is_char_boundary(end) {
        end -= 1;
    }
    let after = {
        // The last step may end without a semicolon.
        let rest = &src[end..];
        let ends = live::statements(rest);
        let tail = &rest[ends.last().copied().unwrap_or(0)..];
        let bare = tail
            .lines()
            .any(|l| !l.trim().is_empty() && !l.trim_start().starts_with("//"));
        ends.len() + usize::from(bare)
    };
    if after == 0 {
        return (src, None);
    }
    let many = if after == 1 { "step is" } else { "steps are" };
    (
        &src[..end],
        Some(format!(
            "Rolled back: the last {after} {many} left out of this model"
        )),
    )
}

/// After the script has run: what stands unfinished in a rolled-back model,
/// the sizes it worked out, and the parts put where their mates want them.
pub(super) fn finish(st: &mut State, scope: &Scope, src: &str) -> Result<(), String> {
    if st.extra.rolled.is_some() {
        let ends = live::statements(src);
        let list: Vec<&str> = (0..ends.len())
            .map(|i| &src[if i == 0 { 0 } else { ends[i - 1] }..ends[i]])
            .collect();
        let mut tone = 0;
        for (name, _, value) in scope.iter() {
            let solids: Vec<Solid> = match value.clone().try_cast::<Solid>() {
                Some(s) => vec![s],
                None => match value.clone().try_cast::<Sketch>() {
                    Some(s) => extrude(&s, 0.4, 0.0, 1.0).into_iter().collect(),
                    None => (value.try_cast::<Array>().unwrap_or_default())
                        .into_iter()
                        .filter_map(|d| d.try_cast::<Solid>())
                        .collect(),
                },
            };
            if solids.is_empty() {
                continue;
            }
            tone += 1;
            if !live::standing(&list, name) {
                continue;
            }
            for s in solids {
                if !s.0.is_empty() && !st.parts.iter().any(|p| Arc::ptr_eq(&p.2.0, &s.0)) {
                    let color = TONES[(tone - 1) % TONES.len()];
                    st.parts.push((format!("{name}{UNDONE}"), color, s));
                }
            }
        }
        if st.parts.iter().all(|p| p.2.0.is_empty()) {
            return Err("Nothing solid is made up to that step yet. Roll forward a little".into());
        }
    }
    st.extra.worked = scope
        .iter()
        .filter(|(name, _, _)| *name != "PI")
        .filter_map(|(name, _, v)| {
            let v = v
                .as_float()
                .or_else(|_| v.as_int().map(|i| i as f64))
                .ok()?;
            Some((name.to_string(), v))
        })
        .collect();
    if let Some(t) = &st.extra.table {
        let mut odd: Vec<_> = (t.values.keys())
            .filter(|k| !st.params.iter().any(|p| p.name == **k))
            .cloned()
            .collect();
        odd.sort();
        if !odd.is_empty() && st.extra.rolled.is_none() {
            note(format!(
                "the configuration \"{}\" sets \"{}\", and no size is called that",
                t.active,
                odd.join("\" and \"")
            ));
        }
    }
    let mates = std::mem::take(&mut st.extra.mates);
    // Up to a step in between, some parts are not there yet.
    let mates: Vec<Mate> = if st.extra.rolled.is_some() {
        let has = |n: &str| n == motion::GROUND || st.parts.iter().any(|p| p.0 == n);
        mates
            .into_iter()
            .filter(|m| has(&m.a) && has(&m.b))
            .collect()
    } else {
        mates
    };
    let rests = std::mem::take(&mut st.extra.rests);
    (st.extra.free, st.extra.tied) =
        mates::place(&mut st.parts, &mates, &rests, st.motion.as_ref())?;
    st.extra.threads = holes::standing(st);
    words::finish(st);
    st.log.extend(st.extra.rolled.clone());
    st.log.extend(NOTES.take());
    Ok(())
}

/// What the configuration in use says a size is, if it says anything.
pub(super) fn configured(st: &State, set: &HashMap<String, f64>, name: &str) -> Res<Option<f64>> {
    match &st.extra.table {
        Some(t) if t.values.contains_key(name) => value(st, t, set, name, 0).map(Some),
        _ => Ok(None),
    }
}
fn value(st: &State, t: &Table, set: &HashMap<String, f64>, name: &str, deep: usize) -> Res<f64> {
    if deep > 20 {
        return err(format!(
            "the sizes of the configuration \"{}\" go round in a circle at \"{name}\"",
            t.active
        ));
    }
    // A name in a sum may be written with _ where the size has a space.
    let same = |a: &str| a == name || a.replace(' ', "_") == name;
    if let Some((_, v)) = set.iter().find(|(k, _)| same(k)) {
        return Ok(*v);
    }
    if let Some((_, e)) = t.values.iter().find(|(k, _)| same(k)) {
        return match e {
            Entry::Number(v) => Ok(*v),
            Entry::Sum(s) => told(Sum::worked(s, &|n| {
                value(st, t, set, n, deep + 1).map_err(|e| match *e {
                    EvalAltResult::ErrorRuntime(d, _) => d.to_string(),
                    e => e.to_string(),
                })
            })),
        };
    }
    match st.params.iter().find(|p| same(&p.name)) {
        Some(p) => Ok(p.value),
        None => err(format!(
            "the configuration \"{}\" uses \"{name}\", which is no size, or one that comes later in the script",
            t.active
        )),
    }
}

/// A sum such as "width / 2 + 3", worked out.
struct Sum<'a> {
    s: &'a [u8],
    i: usize,
    of: &'a dyn Fn(&str) -> Result<f64, String>,
}
impl Sum<'_> {
    fn worked(s: &str, of: &dyn Fn(&str) -> Result<f64, String>) -> Result<f64, String> {
        let mut p = Sum {
            s: s.as_bytes(),
            i: 0,
            of,
        };
        let v = p.sum(0)?;
        if p.next() != 0 {
            return Err(format!(
                "\"{s}\" is not a sum: it stops making sense at \"{}\"",
                &s[p.i..]
            ));
        }
        if v.is_finite() {
            Ok(v)
        } else {
            Err(format!("\"{s}\" does not come out as a number"))
        }
    }
    fn next(&mut self) -> u8 {
        while self.s.get(self.i).is_some_and(u8::is_ascii_whitespace) {
            self.i += 1;
        }
        self.s.get(self.i).copied().unwrap_or(0)
    }
    fn eat(&mut self, c: u8) -> bool {
        let yes = self.next() == c;
        self.i += usize::from(yes);
        yes
    }
    fn sum(&mut self, deep: usize) -> Result<f64, String> {
        if deep > 40 {
            return Err("that sum has too many brackets".into());
        }
        let mut v = self.product(deep)?;
        loop {
            if self.eat(b'+') {
                v += self.product(deep)?;
            } else if self.eat(b'-') {
                v -= self.product(deep)?;
            } else {
                return Ok(v);
            }
        }
    }
    fn product(&mut self, deep: usize) -> Result<f64, String> {
        let mut v = self.power(deep)?;
        loop {
            if self.eat(b'*') {
                v *= self.power(deep)?;
            } else if self.eat(b'/') {
                v /= self.power(deep)?;
            } else {
                return Ok(v);
            }
        }
    }
    fn power(&mut self, deep: usize) -> Result<f64, String> {
        if self.eat(b'-') {
            return Ok(-self.power(deep + 1)?);
        }
        let v = self.one(deep)?;
        Ok(if self.eat(b'^') {
            v.powf(self.power(deep + 1)?)
        } else {
            v
        })
    }
    fn one(&mut self, deep: usize) -> Result<f64, String> {
        if deep > 40 {
            return Err("that sum has too many brackets".into());
        }
        if self.eat(b'(') {
            let v = self.sum(deep + 1)?;
            return if self.eat(b')') {
                Ok(v)
            } else {
                Err("a bracket is not closed".into())
            };
        }
        let c = self.next();
        let from = self.i;
        let word = |s: &[u8]| String::from_utf8_lossy(s).into_owned();
        if c.is_ascii_digit() || c == b'.' {
            while self
                .s
                .get(self.i)
                .is_some_and(|c| c.is_ascii_digit() || *c == b'.')
            {
                self.i += 1;
            }
            let t = word(&self.s[from..self.i]);
            return t.parse().map_err(|_| format!("\"{t}\" is not a number"));
        }
        while self
            .s
            .get(self.i)
            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c >= 128)
        {
            self.i += 1;
        }
        let name = word(&self.s[from..self.i]);
        if name.is_empty() {
            return Err("a sum needs a number or the name of a size here".into());
        }
        if !self.eat(b'(') {
            return if name == "PI" {
                Ok(PI)
            } else {
                (self.of)(&name)
            };
        }
        let mut l = vec![self.sum(deep + 1)?];
        while self.eat(b',') {
            l.push(self.sum(deep + 1)?);
        }
        if !self.eat(b')') {
            return Err("a bracket is not closed".into());
        }
        Ok(match (name.as_str(), &l[..]) {
            ("min", [a, b]) => a.min(*b),
            ("max", [a, b]) => a.max(*b),
            ("round", [a]) => a.round(),
            ("floor", [a]) => a.floor(),
            ("ceil" | "ceiling", [a]) => a.ceil(),
            ("abs", [a]) => a.abs(),
            ("sqrt", [a]) => a.sqrt(),
            // In degrees, as angles are everywhere else.
            ("sin", [a]) => a.to_radians().sin(),
            ("cos", [a]) => a.to_radians().cos(),
            ("tan", [a]) => a.to_radians().tan(),
            _ => {
                return Err(format!(
                    "\"{name}\" does not work in a sum. There are min, max, round, floor, ceil, abs, sqrt, sin, cos and tan"
                ));
            }
        })
    }
}

/// The numbers of a skip list, counted from 1.
fn skipped(l: &Array, n: i64) -> Res<Vec<i64>> {
    let l: Vec<i64> = l.iter().map(whole).collect::<Res<_>>()?;
    match l.iter().find(|i| !(1..=n).contains(*i)) {
        Some(i) => err(format!(
            "there is no copy {i} to skip; they count from 1 to {n}"
        )),
        None if (1..=n).all(|i| l.contains(&i)) => err("that skips every copy"),
        None => Ok(l),
    }
}
fn listed(p: Vec3) -> Dynamic {
    Dynamic::from_array(vec![p.x.into(), p.y.into(), p.z.into()])
}
/// Copies of a solid, some left out, joined into one.
fn some(s: &Solid, n: i64, skip: &[i64], at: impl Fn(f64) -> (Turn, Vec3)) -> Res<Solid> {
    if !(1..=2000).contains(&n) {
        return err("that takes 1 to 2000 copies");
    }
    let mut all = Array::new();
    for i in (0..n).filter(|i| !skip.contains(&(i + 1))) {
        let (t, d) = at(i as f64);
        let m = matrix(t, d);
        all.push(Dynamic::from(s.place(t, d, |x| x.transform(&m))?));
    }
    gather(all, side_by_side)
}
/// The turn by `deg` about an axis.
fn about(axis: Vec3, deg: f64) -> Turn {
    let (z, a) = (unit(axis), turning(0.0, 0.0, deg));
    let x = faces::stand_way(z, Vec3::new(1.0, 0.0, 0.0));
    let y = cross(z, x);
    let to = [[x.x, y.x, z.x], [x.y, y.y, z.y], [x.z, y.z, z.z]];
    let back = [[x.x, x.y, x.z], [y.x, y.y, y.z], [z.x, z.y, z.z]];
    turn(to, turn(a, back))
}
fn applied(t: Turn, v: Vec3) -> Vec3 {
    let f = |r: usize| t[r][0] * v.x + t[r][1] * v.y + t[r][2] * v.z;
    Vec3::new(f(0), f(1), f(2))
}
fn direction(a: &Array, what: &str) -> Res<Vec3> {
    let d = point(a)?;
    if size(d) < 1e-9 {
        return err(format!("{what} cannot be [0, 0, 0]"));
    }
    Ok(unit(d))
}
/// Places spread evenly along a line of points.
fn along(path: &[Vec3], n: i64) -> Res<Vec<Vec3>> {
    let long: f64 = path.windows(2).map(|w| size(w[1] - w[0])).sum();
    if path.len() < 2 || long < 1e-9 {
        return err("a path needs two points or more that lie apart");
    }
    if !(2..=2000).contains(&n) {
        return err("a pattern along a path takes 2 to 2000 copies");
    }
    // Round a closed path the last copy would fall on the first.
    let closed = path.len() > 2 && size(path[0] - path[path.len() - 1]) < 1e-6;
    let step = long / if closed { n as f64 } else { (n - 1) as f64 };
    Ok((0..n)
        .map(|i| {
            let mut left = step * i as f64;
            for w in path.windows(2) {
                let l = size(w[1] - w[0]);
                if left <= l + 1e-9 && l > 0.0 {
                    return w[0] + (w[1] - w[0]) * (left / l).min(1.0);
                }
                left -= l;
            }
            path[path.len() - 1]
        })
        .collect())
}

pub(super) fn add(e: &mut Engine, state: &Arc<Mutex<State>>) {
    holes::add(e, state);
    carry::add(e);
    wrap::add(e);

    // ---- Reference planes and axes ----
    for (word, plane) in [("ref_plane", true), ("ref_axis", false)] {
        let st = state.clone();
        e.register_fn(word, move |name: &str, p: Array, n: Array| -> Res<Map> {
            let n = direction(&n, "the direction")?;
            let p = point(&p)?;
            let mut st = st.lock().unwrap();
            if st.extra.refs.iter().any(|r| r.name == name) {
                return err(format!("two references are called \"{name}\""));
            }
            st.extra.refs.push(Reference {
                name: name.into(),
                plane,
                p: [p.x, p.y, p.z],
                n: [n.x, n.y, n.z],
            });
            Ok(Map::from([
                ("p".into(), listed(p)),
                ("n".into(), listed(n)),
            ]))
        });
    }

    // ---- Configurations ----
    let st = state.clone();
    e.register_fn(
        "configurations",
        move |active: &str, sets: Map| -> Res<()> {
            let mut st = st.lock().unwrap();
            if st.extra.table.is_some() {
                return err("a script has one configurations() table");
            }
            if !st.params.is_empty() {
                return err(
                    "configurations() goes above the first param(), so that every size can follow it",
                );
            }
            let names: Vec<String> = sets.keys().map(|k| k.to_string()).collect();
            let Some(set) = sets.get(active) else {
                return err(format!(
                    "there is no configuration \"{active}\". There are: {}",
                    names.join(", ")
                ));
            };
            for (name, s) in &sets {
                if !s.is_map() {
                    return err(format!(
                        "the configuration \"{name}\" is written #{{ width: 40.0, height: \"width / 2\" }}"
                    ));
                }
            }
            let set = set.clone().cast::<Map>();
            let mut values = HashMap::new();
            for (k, v) in set {
                let e = if v.is_string() {
                    Entry::Sum(v.into_string().unwrap_or_default())
                } else {
                    Entry::Number(num(&v)?)
                };
                values.insert(k.to_string(), e);
            }
            st.extra.table = Some(Table {
                active: active.into(),
                sets: names,
                values,
            });
            Ok(())
        },
    );

    // ---- Mates ----
    let st = state.clone();
    #[allow(clippy::too_many_arguments)]
    let put = move |c: &NativeCallContext,
                    kind: &str,
                    a: &str,
                    [p, n]: [Array; 2],
                    b: &str,
                    [q, m]: [Array; 2],
                    v: Option<Dynamic>,
                    flip: Option<&str>|
          -> Res<()> {
        let hold = Hold::named(kind)?;
        // The word may stand where a value would.
        let (v, flip) = match (&v, flip) {
            (Some(w), None) if w.is_string() => (None, v.as_ref().map(ToString::to_string)),
            _ => (v, flip.map(String::from)),
        };
        if flip.as_ref().is_some_and(|w| w != "flipped") {
            return err(
                "the word after a mate is \"flipped\", to put the part in the other way round",
            );
        }
        if flip.is_some() && !hold.flips() {
            return err(format!(
                "a {kind} mate cannot be flipped. Coincident and flush are each other's other way round"
            ));
        }
        let value = v.as_ref().map(num).transpose()?;
        match (hold, value) {
            (Hold::Distance | Hold::Angle, None) => {
                return err(format!(
                    "a {kind} mate ends with its value, in {}",
                    if hold == Hold::Angle { "degrees" } else { "mm" }
                ));
            }
            (Hold::Distance | Hold::Angle, _) | (_, None) => {}
            _ => return err(format!("a {kind} mate takes no value")),
        }
        st.lock().unwrap().extra.mates.push(Mate {
            hold,
            a: a.into(),
            at_a: [point(&p)?, direction(&n, "the way a face looks")?],
            b: b.into(),
            at_b: [point(&q)?, direction(&m, "the way a face looks")?],
            value,
            flipped: flip.is_some(),
            place: c.call_position(),
        });
        Ok(())
    };
    let one = put.clone();
    e.register_fn(
        "mate",
        move |c: NativeCallContext,
              kind: &str,
              a: &str,
              p: Array,
              n: Array,
              b: &str,
              q: Array,
              m: Array| { one(&c, kind, a, [p, n], b, [q, m], None, None) },
    );
    let two = put.clone();
    e.register_fn(
        "mate",
        move |c: NativeCallContext,
              kind: &str,
              a: &str,
              p: Array,
              n: Array,
              b: &str,
              q: Array,
              m: Array,
              v: Dynamic| { two(&c, kind, a, [p, n], b, [q, m], Some(v), None) },
    );
    e.register_fn(
        "mate",
        move |c: NativeCallContext,
              kind: &str,
              a: &str,
              p: Array,
              n: Array,
              b: &str,
              q: Array,
              m: Array,
              v: Dynamic,
              flip: &str| { put(&c, kind, a, [p, n], b, [q, m], Some(v), Some(flip)) },
    );
    let st = state.clone();
    e.register_fn(
        "rests_at",
        move |part: &str, at: Array, turn: Array| -> Res<()> {
            let (at, t) = (point(&at)?, point(&turn)?);
            let l = &mut st.lock().unwrap().extra.rests;
            // The last word counts.
            l.retain(|r| r.part != part);
            l.push(Rest {
                part: part.into(),
                at,
                turn: turning(t.x, t.y, t.z),
            });
            Ok(())
        },
    );

    // ---- Faces ----
    e.register_fn(
        "draft",
        |s: Solid, faces: Array, at: Array, pull: Array, deg: Dynamic| -> Res<Solid> {
            let faces: Vec<(Vec3, Vec3)> = faces
                .into_iter()
                .map(|f| match f.into_array() {
                    Ok(f) if f.len() == 2 => {
                        let l = points(f)?;
                        Ok((l[0], l[1]))
                    }
                    _ => err("draft() takes a list of faces, each [[x, y, z], [nx, ny, nz]]"),
                })
                .collect::<Res<_>>()?;
            if faces.is_empty() {
                return err("draft() needs a face or more");
            }
            s.keeps(told(reshape::draft(
                &s.0,
                &faces,
                point(&at)?,
                point(&pull)?,
                num(&deg)?,
            ))?)
        },
    );
    e.register_fn(
        "move_face",
        |s: Solid, p: Array, n: Array, d: Array| -> Res<Solid> {
            let (p, n, d) = (point(&p)?, point(&n)?, point(&d)?);
            s.keeps(told(reshape::move_face(&s.0, p, n, d))?)
        },
    );
    e.register_fn(
        "rib",
        |s: Solid, line: Array, way: Array, wide: Dynamic| -> Res<Solid> {
            let wide = pos(&wide, "the thickness of a rib")?;
            s.keeps(told(reshape::rib(
                &s.0,
                &points(line)?,
                point(&way)?,
                wide,
            ))?)
        },
    );

    // ---- Patterns ----
    e.register_fn("mirror", |s: Solid, p: Array, n: Array| -> Res<Solid> {
        let (p, n) = (point(&p)?, direction(&n, "the way a mirror faces")?);
        let k = [n.x, n.y, n.z];
        let t =
            [0, 1, 2].map(|r| [0, 1, 2].map(|c| f64::from(u8::from(r == c)) - 2.0 * k[r] * k[c]));
        let d = n * (2.0 * dot(p, n));
        let m = matrix(t, d);
        s.place(t, d, |x| x.transform(&m))
    });
    e.register_fn(
        "repeat",
        |s: Solid, n: Dynamic, x: Dynamic, y: Dynamic, z: Dynamic, skip: Array| -> Res<Solid> {
            let (n, d) = (whole(&n)?, Vec3::new(num(&x)?, num(&y)?, num(&z)?));
            some(&s, n, &skipped(&skip, n)?, |i| (STILL, d * i))
        },
    );
    e.register_fn(
        "around",
        |s: Solid, n: Dynamic, skip: Array| -> Res<Solid> {
            let n = whole(&n)?;
            some(&s, n, &skipped(&skip, n)?, |i| {
                (turning(0.0, 0.0, 360.0 / n as f64 * i), HERE)
            })
        },
    );
    let ring = |s: &Solid, n: &Dynamic, p: &Array, axis: &Array, skip: Array| -> Res<Solid> {
        let (n, p, axis) = (whole(n)?, point(p)?, direction(axis, "the axis")?);
        some(s, n, &skipped(&skip, n)?, |i| {
            let t = about(axis, 360.0 / n as f64 * i);
            (t, p - applied(t, p))
        })
    };
    e.register_fn(
        "around",
        move |s: Solid, n: Dynamic, p: Array, axis: Array| ring(&s, &n, &p, &axis, Array::new()),
    );
    e.register_fn(
        "around",
        move |s: Solid, n: Dynamic, p: Array, axis: Array, skip: Array| {
            ring(&s, &n, &p, &axis, skip)
        },
    );
    let follow = |s: &Solid, path: Array, n: &Dynamic, skip: Array| -> Res<Solid> {
        let n = whole(n)?;
        let at = along(&points(path)?, n)?;
        some(s, n, &skipped(&skip, n)?, |i| {
            (STILL, at[i as usize] - at[0])
        })
    };
    e.register_fn("along", move |s: Solid, path: Array, n: Dynamic| {
        follow(&s, path, &n, Array::new())
    });
    e.register_fn(
        "along",
        move |s: Solid, path: Array, n: Dynamic, skip: Array| follow(&s, path, &n, skip),
    );

    // Lists of places, for holes: a whole pattern is one step.
    let row = |p: Array, step: Array, n: Dynamic, skip: Array| -> Res<Array> {
        let (p, d, n) = (point(&p)?, point(&step)?, whole(&n)?);
        if !(1..=2000).contains(&n) {
            return err("a row takes 1 to 2000 places");
        }
        let skip = skipped(&skip, n)?;
        Ok((1..=n)
            .filter(|i| !skip.contains(i))
            .map(|i| listed(p + d * (i - 1) as f64))
            .collect())
    };
    e.register_fn("row", move |p: Array, step: Array, n: Dynamic| {
        row(p, step, n, Array::new())
    });
    e.register_fn("row", row);
    let circle = |p: Array, mid: Array, axis: Array, n: Dynamic, skip: Array| -> Res<Array> {
        let (p, mid, n) = (point(&p)?, point(&mid)?, whole(&n)?);
        let axis = direction(&axis, "the axis")?;
        if !(1..=2000).contains(&n) {
            return err("a ring takes 1 to 2000 places");
        }
        let skip = skipped(&skip, n)?;
        Ok((1..=n)
            .filter(|i| !skip.contains(i))
            .map(|i| {
                let t = about(axis, 360.0 / n as f64 * (i - 1) as f64);
                listed(mid + applied(t, p - mid))
            })
            .collect())
    };
    e.register_fn(
        "ring",
        move |p: Array, mid: Array, axis: Array, n: Dynamic| circle(p, mid, axis, n, Array::new()),
    );
    e.register_fn("ring", circle);
}
