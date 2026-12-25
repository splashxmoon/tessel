//! Pulling a mated part along by hand. Every mate keeps holding while it goes:
//! only the motions the mates leave are used, and the parts that hang on it
//! come along.
use super::knot::{Knot, untie};
use super::*;

/// The parts as their mates placed them, and what is needed to move them on.
#[derive(Debug)]
pub struct Tied {
    names: Vec<String>,
    rules: Vec<Rule>,
    loose: Vec<bool>,
    mid: Vec<Vec3>,
    long: Vec<f64>,
    /// Where the model shows them, from where they were made.
    pose: Vec<Pose>,
    /// Where a drag has taken them since.
    now: Mutex<Vec<Pose>>,
}
/// Where a part went from where the model shows it: turned, then moved.
#[derive(Clone, Debug, Serialize)]
pub struct Moved {
    pub part: usize,
    pub lin: Turn,
    pub at: [f64; 3],
}
/// The place of a part to write into the script: `rests_at(part, at, turn)`.
#[derive(Clone, Debug, Serialize)]
pub struct Stood {
    pub part: String,
    pub at: [f64; 3],
    pub turn: [f64; 3],
}

fn back(r: &Turn) -> Turn {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| r[j][i]))
}
/// The angles rotate() takes for a turn, in degrees.
pub fn angles(r: &Turn) -> [f64; 3] {
    let y = (-r[2][0]).clamp(-1.0, 1.0).asin();
    let (x, z) = if y.cos().abs() > 1e-7 {
        (r[2][1].atan2(r[2][2]), r[1][0].atan2(r[0][0]))
    } else {
        // Straight up or down, x and z turn about the same line.
        ((-r[1][2]).atan2(r[1][1]), 0.0)
    };
    [x, y, z].map(f64::to_degrees)
}

impl Tied {
    pub(super) fn new(
        names: Vec<String>,
        rules: Vec<Rule>,
        loose: Vec<bool>,
        mid: Vec<Vec3>,
        long: Vec<f64>,
        pose: Vec<Pose>,
    ) -> Tied {
        Tied {
            now: Mutex::new(pose.clone()),
            names,
            rules,
            loose,
            mid,
            long,
            pose,
        }
    }
    /// The part that one is seated in, as a screw is in its hole.
    pub fn seat(&self, part: usize) -> Option<usize> {
        let r = self
            .rules
            .iter()
            .find(|r| r.hold == Hold::Seated && r.a == part)?;
        (r.b < self.names.len()).then_some(r.b)
    }
    /// Pulls the point `grab` of a part, as the model shows it, to `to`, as
    /// near as its mates let it. `fresh` starts from the model again.
    pub fn drag(
        &self,
        part: usize,
        grab: [f64; 3],
        to: [f64; 3],
        fresh: bool,
    ) -> Result<Vec<Moved>, String> {
        let name = self.names.get(part).ok_or("That part is gone.")?;
        if !self.loose[part] {
            return Err(format!(
                "\"{name}\" stands still: the others are brought to it."
            ));
        }
        let v = |p: [f64; 3]| Vec3::new(p[0], p[1], p[2]);
        // The same point on the part as it was made.
        let own = by(&back(&self.pose[part].r), v(grab) - self.pose[part].t);
        let to = v(to);
        let mut now = self.now.lock().unwrap_or_else(|e| e.into_inner());
        if fresh {
            now.clone_from(&self.pose);
        }
        let bunches = untie(&self.rules, &self.loose, Some(part));
        let Some(at) = bunches.iter().position(|b| b.parts.contains(&part)) else {
            return Err(format!("No mate holds \"{name}\"."));
        };
        let b = &bunches[at];
        let l = b.parts.iter().map(|i| self.long[*i]).fold(1.0, f64::max);
        let knot = Knot {
            rules: b.rules.iter().map(|i| &self.rules[*i]).collect(),
            loose: b.parts.clone(),
            mid: &self.mid,
            l,
        };
        let k = b.parts.iter().position(|i| *i == part).unwrap_or(0) * 6;
        let mut pose = now.clone();
        for _ in 0..16 {
            let short = to - pose[part].put(own);
            if size(short) < 1e-4 {
                break;
            }
            let free = knot.free(&pose);
            if free.is_empty() {
                return Err(format!("\"{name}\" is held fast by its mates."));
            }
            let arm = pose[part].put(own) - pose[part].put(self.mid[part]);
            // How each free motion takes the point along.
            let goes: Vec<Vec3> = free
                .iter()
                .map(|f| {
                    let w = Vec3::new(f[k + 3], f[k + 4], f[k + 5]) * (1.0 / l);
                    Vec3::new(f[k], f[k + 1], f[k + 2]) + cross(w, arm)
                })
                .collect();
            let m = free.len();
            // Rather slide than turn, where either would do.
            let cost = |f: &[f64], g: &[f64]| -> f64 {
                let k = |i: usize| if i % 6 < 3 { 1.0 } else { 9.0 };
                (0..f.len()).map(|i| f[i] * g[i] * k(i)).sum()
            };
            let mut a = vec![vec![0.0; m]; m];
            for i in 0..m {
                for j in 0..m {
                    a[i][j] = dot(goes[i], goes[j]) + 1e-6 * cost(&free[i], &free[j]);
                }
            }
            let g: Vec<f64> = goes.iter().map(|d| dot(*d, short)).collect();
            let Some(z) = knot::solved(&a, &g, 1e-12) else {
                break;
            };
            let mut x = vec![0.0; free[0].len()];
            for (f, z) in free.iter().zip(&z) {
                x.iter_mut().zip(f).for_each(|(x, f)| *x += f * z);
            }
            // A long way round is taken in steps.
            let turn = (0..x.len())
                .filter(|i| i % 6 >= 3)
                .map(|i| x[i].abs() / l)
                .fold(0.0, f64::max);
            let less = (0.4 / turn.max(1e-12)).min(1.0);
            x.iter_mut().for_each(|x| *x *= less);
            let Some(next) = knot.settle(knot.nudged(&pose, &x)) else {
                break;
            };
            let gone = size(next[part].put(own) - pose[part].put(own));
            let nearer = size(to - next[part].put(own)) < size(short) - 1e-6;
            if !nearer && less == 1.0 {
                break;
            }
            pose = next;
            if gone < 1e-5 && less == 1.0 {
                break;
            }
        }
        // What hangs on a part that went goes with it.
        for b in &bunches[at + 1..] {
            if let (Some(p), [i]) = (b.on, &b.parts[..]) {
                let step = turn(pose[p].r, back(&now[p].r));
                pose[*i] = Pose {
                    r: turn(step, pose[*i].r),
                    t: by(&step, pose[*i].t - now[p].t) + pose[p].t,
                };
            }
        }
        *now = pose;
        Ok(self.gone(&now))
    }
    fn gone(&self, now: &[Pose]) -> Vec<Moved> {
        let mut out = Vec::new();
        for i in 0..self.names.len() {
            let (a, b) = (&self.pose[i], &now[i]);
            let lin = turn(b.r, back(&a.r));
            let t = b.t - by(&lin, a.t);
            let still = size(t) < 1e-9
                && (0..3).all(|r| (0..3).all(|c| (lin[r][c] - STILL[r][c]).abs() < 1e-12));
            if !still {
                out.push(Moved {
                    part: i,
                    lin,
                    at: [t.x, t.y, t.z],
                });
            }
        }
        out
    }
    /// What to write into the script so that the parts stay where the drag
    /// left them.
    pub fn rest(&self) -> Vec<Stood> {
        let now = self.now.lock().unwrap_or_else(|e| e.into_inner());
        let round = |v: f64| (v * 1e4).round() / 1e4 + 0.0;
        self.gone(&now)
            .into_iter()
            .map(|m| Stood {
                part: self.names[m.part].clone(),
                at: [now[m.part].t.x, now[m.part].t.y, now[m.part].t.z].map(round),
                turn: angles(&now[m.part].r).map(round),
            })
            .collect()
    }
}
