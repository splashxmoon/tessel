//! What a script says about how its parts move. Everything here is in the
//! units a script is written in: mm, degrees, rpm, newtons and newton metres.
use serde::{Deserialize, Serialize};

/// The name a joint uses for the world itself.
pub const GROUND: &str = "ground";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// Welded together.
    Fixed,
    /// Turns about the axis.
    Hinge,
    /// Slides along the axis, without turning.
    Slider,
    /// Turns about the axis and slides along it.
    Cylindrical,
    /// Turns every way about the point.
    Ball,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Fixed => "fixed",
            Kind::Hinge => "hinge",
            Kind::Slider => "slider",
            Kind::Cylindrical => "cylindrical",
            Kind::Ball => "ball",
        }
    }
    /// How many of the six ways to move it takes away.
    pub(super) fn holds(self) -> usize {
        match self {
            Kind::Ball => 3,
            Kind::Cylindrical => 4,
            Kind::Hinge | Kind::Slider => 5,
            Kind::Fixed => 6,
        }
    }
}

/// Holds `b` to `a`. Its position counts how far `b` has moved from where it
/// was built, seen from `a`: right-handed about the axis, or along it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Joint {
    pub name: String,
    pub kind: Kind,
    pub a: String,
    pub b: String,
    /// A point on the joint and its axis, in the model as built.
    pub at_mm: [f64; 3],
    pub axis: [f64; 3],
}

/// Two joints that move in step: `b` moves `ratio` times as far as `a`, in
/// degrees and mm. Gear pairs, belts, racks and screws are all this.
///
/// A joint is named as itself, or for a cylindrical one as `name:slide` for
/// how far it has slid.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Link {
    /// "gears", "belt", "rack" or "screw".
    pub kind: String,
    pub a: String,
    pub b: String,
    pub ratio: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Drive {
    /// Holds a speed (rpm or mm/s), reached over `ramp_s`, with at most this
    /// much torque or force; with `most` empty it always keeps up.
    Speed {
        speed: f64,
        ramp_s: f64,
        most: Option<f64>,
    },
    /// Always this much, N m or N.
    Push { value: f64 },
    /// Torque against speed, [rpm, N m] or [mm/s, N], slowest first. Below
    /// the first point the torque stays; past the last its line runs on, so
    /// a motor driven too fast brakes.
    Curve { points: Vec<[f64; 2]> },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Motor {
    pub joint: String,
    pub drive: Drive,
}

/// How far a joint goes, degrees or mm from where it was built.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Limit {
    pub joint: String,
    pub lo: f64,
    pub hi: f64,
}

/// Dry friction in a joint, N m or N, whatever the speed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Friction {
    pub joint: String,
    pub most: f64,
}

/// A spring and damper in a joint: N m/rad and N m s/rad with the rest
/// position in degrees, or N/mm and N s/mm with it in mm.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JointSpring {
    pub joint: String,
    pub stiffness: f64,
    pub rest: f64,
    pub damping: f64,
}

/// A spring between a point on one part and a point on another, N/mm and
/// N s/mm. The points are where they are in the model as built.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Spring {
    pub a: String,
    pub at_a_mm: [f64; 3],
    pub b: String,
    pub at_b_mm: [f64; 3],
    pub stiffness: f64,
    pub free_mm: f64,
    pub damping: f64,
}

/// A steady force at a point of a part and a torque on it, along the model's
/// own axes however the part turns.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Load {
    pub part: String,
    pub at_mm: [f64; 3],
    pub newtons: [f64; 3],
    pub newton_metres: [f64; 3],
}

/// Two parts that push on each other where they touch.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Contact {
    pub a: String,
    pub b: String,
    pub friction: f64,
    /// 0 lands dead, 1 bounces back as fast as it came.
    pub bounce: f64,
}

/// How something moves at the start.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Start {
    /// A joint's speed, rpm or mm/s.
    Joint { joint: String, speed: f64 },
    /// A part's own speed: its centre of mass, and its turning.
    Part {
        part: String,
        mm_s: [f64; 3],
        rpm: [f64; 3],
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    /// Parts that never move.
    pub fixed: Vec<String>,
    pub joints: Vec<Joint>,
    pub links: Vec<Link>,
    pub motors: Vec<Motor>,
    pub limits: Vec<Limit>,
    pub friction: Vec<Friction>,
    pub joint_springs: Vec<JointSpring>,
    pub springs: Vec<Spring>,
    pub loads: Vec<Load>,
    pub contacts: Vec<Contact>,
    pub starts: Vec<Start>,
    /// m/s2.
    pub gravity: [f64; 3],
    pub seconds: f64,
    /// How often the results are written down.
    pub frames_per_second: f64,
    /// The solver's own step, in seconds; chosen from the speeds when empty.
    pub step_s: Option<f64>,
    /// For parts without a material of their own, g/cm3.
    pub other_density: f64,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            fixed: Vec::new(),
            joints: Vec::new(),
            links: Vec::new(),
            motors: Vec::new(),
            limits: Vec::new(),
            friction: Vec::new(),
            joint_springs: Vec::new(),
            springs: Vec::new(),
            loads: Vec::new(),
            contacts: Vec::new(),
            starts: Vec::new(),
            gravity: [0.0, 0.0, -9.80665],
            seconds: 2.0,
            frames_per_second: 100.0,
            step_s: None,
            other_density: 1.24,
        }
    }
}

fn listed(names: &[&str]) -> String {
    match names {
        [] => "there are none".into(),
        _ => format!("there is {}", names.join(", ")),
    }
}

impl Setup {
    /// Every part named, with what names it.
    fn named(&mut self) -> Vec<(String, &mut String)> {
        let mut out: Vec<(String, &mut String)> = Vec::new();
        for p in &mut self.fixed {
            out.push(("fix()".into(), p));
        }
        for j in &mut self.joints {
            let what = format!("the {} joint \"{}\"", j.kind.name(), j.name);
            out.push((what.clone(), &mut j.a));
            out.push((what, &mut j.b));
        }
        for s in &mut self.springs {
            out.push(("spring_between()".into(), &mut s.a));
            out.push(("spring_between()".into(), &mut s.b));
        }
        for l in &mut self.loads {
            out.push(("a load".into(), &mut l.part));
        }
        for c in &mut self.contacts {
            out.push(("contact()".into(), &mut c.a));
            out.push(("contact()".into(), &mut c.b));
        }
        for s in &mut self.starts {
            if let Start::Part { part, .. } = s {
                out.push(("launch()".into(), part));
            }
        }
        out
    }

    /// Follow a part that was given another name.
    pub fn rename(&mut self, from: &str, to: &str) {
        for (_, n) in self.named() {
            if n == from {
                *n = to.into();
            }
        }
    }

    /// The joint a name stands for, and whether it means the sliding.
    pub(super) fn axis(&self, name: &str) -> Result<(usize, bool), String> {
        let (n, slide) = match name.strip_suffix(":slide") {
            Some(n) => (n, true),
            None => (name, false),
        };
        let i = self
            .joints
            .iter()
            .position(|j| j.name == n)
            .ok_or_else(|| {
                let all: Vec<&str> = self.joints.iter().map(|j| j.name.as_str()).collect();
                format!("There is no joint called \"{n}\"; {}.", listed(&all))
            })?;
        match self.joints[i].kind {
            Kind::Hinge | Kind::Cylindrical if !slide => Ok((i, false)),
            Kind::Slider | Kind::Cylindrical => Ok((i, true)),
            k => Err(format!(
                "\"{name}\" is a {} joint, which has no {} to drive, limit or measure.",
                k.name(),
                if slide { "sliding" } else { "single axis" }
            )),
        }
    }

    /// Whether every name is known and every number makes sense.
    pub fn check(&self, parts: &[&str]) -> Result<(), String> {
        for (what, n) in self.clone().named() {
            let count = parts.iter().filter(|p| **p == *n).count();
            if count > 1 {
                return Err(format!(
                    "Motion: {what} names \"{n}\", but {count} parts are called that. Give each its own name."
                ));
            }
            if count == 0 && *n != GROUND {
                return Err(format!(
                    "Motion: {what} names \"{n}\", but no part is called that; {}, and \"{GROUND}\" for the world.",
                    listed(parts)
                ));
            }
        }
        let bad = |m: String| Err(format!("Motion: {m}"));
        for (i, j) in self.joints.iter().enumerate() {
            let n = &j.name;
            if self.joints[..i].iter().any(|k| k.name == *n) {
                return bad(format!("two joints are called \"{n}\"."));
            }
            if n.ends_with(":slide") {
                return bad(format!("a joint cannot be called \"{n}\"."));
            }
            if j.a == j.b {
                return bad(format!("the joint \"{n}\" holds \"{}\" to itself.", j.a));
            }
            let long = j.axis.iter().map(|v| v * v).sum::<f64>();
            if !(long > 1e-18 && long.is_finite() && j.at_mm.iter().all(|v| v.is_finite())) {
                return bad(format!("the joint \"{n}\" needs an axis with a direction."));
            }
        }
        let joints = (self.motors.iter().map(|m| &m.joint))
            .chain(self.limits.iter().map(|m| &m.joint))
            .chain(self.friction.iter().map(|m| &m.joint))
            .chain(self.joint_springs.iter().map(|m| &m.joint))
            .chain(self.links.iter().flat_map(|l| [&l.a, &l.b]))
            .chain(self.starts.iter().filter_map(|s| match s {
                Start::Joint { joint, .. } => Some(joint),
                Start::Part { .. } => None,
            }));
        for j in joints {
            self.axis(j).map_err(|e| format!("Motion: {e}"))?;
        }
        for l in &self.links {
            if self.axis(&l.a) == self.axis(&l.b) {
                return bad(format!("the {} link \"{}\" to itself.", l.kind, l.a));
            }
            if !(l.ratio.is_finite() && l.ratio != 0.0) {
                return bad(format!("the {} need a ratio that is not zero.", l.kind));
            }
        }
        for m in &self.motors {
            let ok = match &m.drive {
                Drive::Speed {
                    speed,
                    ramp_s,
                    most,
                } => speed.is_finite() && *ramp_s >= 0.0 && most.is_none_or(|m| m > 0.0),
                Drive::Push { value } => value.is_finite(),
                Drive::Curve { points } => {
                    points.len() > 1
                        && points.iter().flatten().all(|v| v.is_finite())
                        && points.windows(2).all(|w| w[1][0] > w[0][0])
                }
            };
            if !ok {
                return bad(format!(
                    "the motor on \"{}\" needs proper numbers; a curve needs two points or more, slowest first.",
                    m.joint
                ));
            }
        }
        for l in &self.limits {
            if l.lo.is_nan() || l.hi.is_nan() || l.lo > 0.0 || l.hi < 0.0 || l.lo >= l.hi {
                return bad(format!(
                    "the limits of \"{}\" must reach from 0 or below to 0 or above: 0 is where it was built.",
                    l.joint
                ));
            }
        }
        let least = |v: f64| v >= 0.0 && v.is_finite();
        if !self.friction.iter().all(|f| least(f.most))
            || !(self.joint_springs.iter())
                .all(|s| least(s.stiffness) && least(s.damping) && s.rest.is_finite())
            || !(self.springs.iter())
                .all(|s| least(s.stiffness) && least(s.damping) && least(s.free_mm))
        {
            return bad("friction, stiffness, damping and lengths cannot be below zero.".into());
        }
        for c in &self.contacts {
            if c.a == c.b || c.a == GROUND && !parts.contains(&GROUND) {
                return bad("contact() takes two different parts.".into());
            }
            if c.b == GROUND && !parts.contains(&GROUND) {
                return bad(
                    "contact() needs a part to touch: make the floor a part and fix() it.".into(),
                );
            }
            if !(least(c.friction) && (0.0..=1.0).contains(&c.bounce)) {
                return bad(
                    "contact() takes a friction of 0 or more and a bounce of 0 to 1.".into(),
                );
            }
        }
        if !(self.seconds > 0.0
            && self.seconds <= 3600.0
            && self.frames_per_second >= 1.0
            && self.seconds * self.frames_per_second <= 20_000.0)
        {
            return bad("a run takes up to an hour and at most 20,000 frames in all.".into());
        }
        if self.step_s.is_some_and(|h| !(1e-7..=0.02).contains(&h)) {
            return bad("the step must be 0.0000001 to 0.02 s.".into());
        }
        if !(self.other_density > 0.0 && self.gravity.iter().all(|g| g.is_finite())) {
            return bad("the density must be above zero and gravity a proper number.".into());
        }
        Ok(())
    }
}
