//! The order to build an assembly in: what the script says with build_step(),
//! or one worked out from what holds what and what covers what.
use super::*;

#[derive(Clone, Debug, Serialize)]
pub struct Step {
    pub parts: Vec<usize>,
    pub say: String,
    /// The subassembly this step belongs to, or empty for the whole.
    pub group: String,
    /// What cannot be done at this point, in words.
    pub warn: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct Plan {
    pub steps: Vec<Step>,
    /// Whether the script gives the order, or Tessel proposes it.
    pub given: bool,
}

/// The parts a name stands for: itself, or all in an assembly of that name.
pub(crate) fn members(m: &Model, name: &str) -> Vec<usize> {
    let groups = &m.extra.kept.groups;
    let (mut todo, mut seen, mut out) = (vec![name], Vec::new(), Vec::new());
    while let Some(n) = todo.pop() {
        if seen.contains(&n) {
            continue;
        }
        seen.push(n);
        match groups.iter().find(|g| g.name == n) {
            Some(g) => todo.extend(g.parts.iter().map(String::as_str)),
            None => out.extend((0..m.parts.len()).filter(|i| m.parts[*i].name == n)),
        }
    }
    out.sort_unstable();
    out
}
fn said(m: &Model, parts: &[usize], first: bool) -> String {
    let names: Vec<String> = if let Some(s) = m.extra.kept.of(parts[0]).and_then(Stock::item) {
        let tool = match s.family.make {
            _ if s.family.screw() => format!(", with a {}", fasten::tool_name(&s)),
            _ => String::new(),
        };
        let n = s.name();
        return if parts.len() > 1 {
            format!("Put in {} x {n}{tool}", parts.len())
        } else {
            format!("Put in the {n}{tool}")
        };
    } else {
        parts.iter().map(|i| m.parts[*i].name.clone()).collect()
    };
    let list = match &names[..] {
        [a] => a.clone(),
        l if l.len() <= 4 => format!("{} and {}", l[..l.len() - 1].join(", "), l[l.len() - 1]),
        l => format!("{} and {} more", l[..3].join(", "), l.len() - 3),
    };
    format!("{} the {list}", if first { "Start with" } else { "Add" })
}

pub fn steps(m: &Model) -> Plan {
    let kept = &m.extra.kept;
    let n = m.parts.len();
    let checks = fasten::check(m);
    let mut left = vec![true; n];
    let mut out = Vec::new();
    for s in &kept.order {
        let mut parts: Vec<usize> = s.parts.iter().flat_map(|p| members(m, p)).collect();
        parts.retain(|i| left[*i]);
        parts.iter().for_each(|i| left[*i] = false);
        if parts.is_empty() {
            continue;
        }
        let say = if s.say.is_empty() {
            said(m, &parts, out.is_empty())
        } else {
            s.say.clone()
        };
        out.push(Step {
            parts,
            say,
            group: String::new(),
            warn: String::new(),
        });
    }
    let given = !out.is_empty();
    // Which unit each part is in: its outermost assembly, or itself.
    let groups: Vec<(&str, Vec<usize>)> = kept
        .groups
        .iter()
        .filter(|g| !kept.groups.iter().any(|o| o.parts.contains(&g.name)))
        .map(|g| {
            let mut l = members(m, &g.name);
            l.retain(|i| left[*i]);
            (g.name.as_str(), l)
        })
        .filter(|g| !g.1.is_empty())
        .collect();
    let mut unit: Vec<usize> = (0..n).collect();
    for (_, l) in &groups {
        for i in l {
            unit[*i] = l[0];
        }
    }
    let seat = |i: usize| m.extra.tied.as_ref().and_then(|t| t.seat(i));
    let mut first: Vec<(usize, usize)> = Vec::new();
    for i in 0..n {
        first.extend(seat(i).map(|on| (on, i)));
    }
    // What covers a screw goes on after it, unless the screw sits on that.
    for c in &checks {
        for b in &c.before {
            let mut on = seat(c.part);
            let mut holds = false;
            for _ in 0..8 {
                holds |= on == Some(*b);
                on = on.and_then(seat);
            }
            if !holds {
                first.push((c.part, *b));
            }
        }
    }
    let b = boxes(m);
    let still = |i: usize| {
        m.extra
            .free
            .iter()
            .any(|f| f.still && f.part == m.parts[i].name)
    };
    // The part others are brought to comes first, then from the ground up.
    let key = |i: usize| {
        let bought = kept.of(i).is_some();
        (!still(i), b[i].0[2] + if bought { 1e-3 } else { 0.0 })
    };
    let sort = |all: &[usize], link: &[(usize, usize)]| -> Vec<usize> {
        let mut waits: HashMap<usize, usize> = all.iter().map(|i| (*i, 0)).collect();
        let mut then: HashMap<usize, Vec<usize>> = HashMap::new();
        for (a, b) in link {
            if a != b && waits.contains_key(a) && waits.contains_key(b) {
                *waits.entry(*b).or_default() += 1;
                then.entry(*a).or_default().push(*b);
            }
        }
        let mut done = Vec::new();
        let mut todo: Vec<usize> = all.to_vec();
        let mut last = String::new();
        while !todo.is_empty() {
            // One like the last goes next to it, so that they make one step.
            let like = |i: usize| kept.of(i).is_some_and(|s| s.code == last);
            let ready = todo.iter().enumerate().min_by(|(_, x), (_, y)| {
                let k = |i: usize| (waits[&i], !like(i), key(i));
                let (a, b) = (k(**x), k(**y));
                (a.0, a.1, a.2.0)
                    .cmp(&(b.0, b.1, b.2.0))
                    .then(a.2.1.total_cmp(&b.2.1))
            });
            let Some((at, _)) = ready else { break };
            let i = todo.swap_remove(at);
            last = kept.of(i).map_or(String::new(), |s| s.code.clone());
            for t in then.get(&i).into_iter().flatten() {
                if let Some(w) = waits.get_mut(t) {
                    *w = w.saturating_sub(1);
                }
            }
            done.push(i);
        }
        done
    };
    let tell = |l: Vec<usize>, group: &str, out: &mut Vec<Step>| {
        let mut start = true;
        let mut run: Vec<usize> = Vec::new();
        let code = |i: usize| kept.of(i).map(|s| s.code.as_str());
        let mut flush = |run: &mut Vec<usize>, start: &mut bool| {
            if !run.is_empty() {
                out.push(Step {
                    say: said(m, run, *start && !given),
                    parts: std::mem::take(run),
                    group: group.into(),
                    warn: String::new(),
                });
                *start = false;
            }
        };
        for i in l {
            let same = run.first().is_some_and(|f| match (code(*f), code(i)) {
                (Some(a), Some(b)) => a == b,
                // Copies of one made part go on together.
                (None, None) => {
                    common(&[&m.parts[*f].name, &m.parts[i].name]) != m.parts[*f].name
                        || m.parts[*f].name == m.parts[i].name
                }
                _ => false,
            });
            if !same {
                flush(&mut run, &mut start);
            }
            run.push(i);
        }
        flush(&mut run, &mut start);
    };
    for (name, l) in &groups {
        tell(sort(l, &first), name, &mut out);
    }
    let units: Vec<usize> = (0..n).filter(|i| left[*i] && unit[*i] == *i).collect();
    let link: Vec<(usize, usize)> = first.iter().map(|(a, b)| (unit[*a], unit[*b])).collect();
    let mut run = Vec::new();
    let whole = groups.len() == 1 && units.len() == 1;
    for i in sort(&units, &link) {
        match groups.iter().find(|g| g.1[0] == i) {
            Some(_) if whole => {}
            Some((name, l)) => {
                tell(std::mem::take(&mut run), "", &mut out);
                out.push(Step {
                    parts: l.clone(),
                    say: format!("Put in the {name} built before"),
                    group: String::new(),
                    warn: String::new(),
                });
            }
            None => run.push(i),
        }
    }
    tell(run, "", &mut out);
    // Screws that something put on earlier keeps the tool from.
    let mut when = vec![usize::MAX; n];
    for (k, s) in out.iter().enumerate() {
        for i in &s.parts {
            when[*i] = when[*i].min(k);
        }
    }
    for c in &checks {
        let k = when[c.part];
        if let Some(b) = c.before.iter().find(|b| when[**b] < k)
            && out[k].warn.is_empty()
        {
            out[k].warn = format!(
                "\"{}\" is on already and in the way of the {}",
                m.parts[*b].name, c.tool
            );
        }
    }
    Plan { steps: out, given }
}
