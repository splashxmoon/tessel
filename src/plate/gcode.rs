//! Writes layers down as G-code, and works out how long and how heavy they are.
use crate::plate::flat::{P, dist, long};
use crate::print::{Machine, Material};
use crate::slicer::{KINDS, Kind, Layer, Pause, Settings, Summary};
use std::f64::consts::PI;
use std::fmt::Write;

/// The least time a layer gets, so that it is hard before the next one, s.
const COOL: f64 = 6.0;
const FILAMENT_AREA: f64 = PI * 1.75 * 1.75 / 4.0;
/// How suddenly the head may change its speed, mm/s: what Marlin calls jerk.
const JERK: f64 = 8.0;
/// How fast filament is pulled back and pushed in again, mm/s.
const PULL: f64 = 35.0;
/// Heating up, homing and priming, minutes: a round guess, the same for all.
pub const WARM_UP: f64 = 4.0;

/// Plastic per millimetre of line, in mm3: a flat bead with round sides.
pub fn bead(h: f64, width: f64) -> f64 {
    if width <= h {
        PI * width * h / 4.0
    } else {
        (width - h) * h + PI * h * h / 4.0
    }
}

/// What other slicers call each kind, so that their viewers colour them.
fn called(k: Kind) -> &'static str {
    match k {
        Kind::Outer => "External perimeter",
        Kind::Inner => "Perimeter",
        Kind::Solid => "Solid infill",
        Kind::Infill => "Internal infill",
        Kind::Support | Kind::Raft => "Support material",
        Kind::Skirt => "Skirt/Brim",
        Kind::Bridge => "Bridge infill",
        Kind::Thin => "Gap fill",
        Kind::Top => "Top solid infill",
        Kind::Ironing => "Ironing",
        Kind::Roof => "Support material interface",
        Kind::Purge => "Wipe tower",
    }
}

/// How fast each kind goes, for a print at `speed`.
fn pace(k: Kind, speed: f64) -> f64 {
    match k {
        Kind::Outer | Kind::Thin | Kind::Top => speed * 0.5,
        Kind::Inner | Kind::Solid => speed * 0.8,
        Kind::Infill | Kind::Support | Kind::Purge => speed,
        // Threads in the air need time to stiffen, on any printer.
        Kind::Bridge => (speed * 0.5).min(50.0),
        Kind::Roof => (speed * 0.5).min(80.0),
        Kind::Raft | Kind::Skirt => (speed * 0.6).min(80.0),
        Kind::Ironing => (speed * 0.2).clamp(10.0, 30.0),
    }
}

/// One straight move, for the clock.
struct Move {
    long: f64,
    /// Which way it goes.
    way: P,
    fast: f64,
    /// Its path, or none for a move without plastic.
    path: Option<usize>,
}

/// How long moves take that speed up and slow down as a printer does: at each
/// corner no faster than `JERK` lets it turn, and never faster than there is
/// room to stop. `slow` holds back the ones that lay plastic.
fn clock(moves: &[Move], accel: f64, slow: f64, took: &mut Vec<f64>) -> f64 {
    let n = moves.len();
    let fast = |m: &Move| {
        if m.path.is_some() {
            m.fast * slow
        } else {
            m.fast
        }
    };
    // The speed at the start of each move, and at the end of the last.
    let mut v = vec![0.0; n + 1];
    for i in 1..n {
        let (a, b) = (&moves[i - 1], &moves[i]);
        let turn = dist(a.way, b.way);
        let least = fast(a).min(fast(b));
        v[i] = if turn < 1e-6 {
            least
        } else {
            least.min(JERK / turn)
        };
    }
    for i in 0..n {
        let reach = (v[i] * v[i] + 2.0 * accel * moves[i].long).sqrt();
        v[i + 1] = v[i + 1].min(reach);
    }
    for i in (0..n).rev() {
        let reach = (v[i + 1] * v[i + 1] + 2.0 * accel * moves[i].long).sqrt();
        v[i] = v[i].min(reach);
    }
    took.clear();
    took.extend(moves.iter().enumerate().map(|(i, m)| {
        let (a, b) = (v[i], v[i + 1]);
        let top = ((2.0 * accel * m.long + a * a + b * b) / 2.0)
            .sqrt()
            .min(fast(m).max(a).max(b));
        let ramps = (top * top - a * a + top * top - b * b) / (2.0 * accel);
        (2.0 * top - a - b) / accel + (m.long - ramps).max(0.0) / top.max(1e-6)
    }));
    took.iter().sum()
}

/// Fills in the names that other slicers' start code uses. None when it asks
/// for something Tessel does not know: half a start code is worse than none.
fn filled(code: &str, known: &dyn Fn(&str) -> Option<f64>) -> Option<String> {
    let mut out = String::new();
    for line in code.replace("\\n", "\n").lines() {
        let mut l = String::new();
        let mut rest = line;
        let mut fine = true;
        while let Some(i) = rest.find(['[', '{']) {
            let close = if rest.as_bytes()[i] == b'[' { ']' } else { '}' };
            l.push_str(&rest[..i]);
            // "[0]" after a name is the first filament's.
            let inner = rest[i + 1..].replacen("[0]", "   ", 1).replacen(
                "[initial_tool]",
                "              ",
                1,
            );
            let Some(j) = inner.find(close) else {
                fine = false;
                break;
            };
            match value(&inner[..j], known) {
                Some(v) => {
                    let _ = write!(l, "{}", (v * 1000.0).round() / 1000.0);
                }
                None => fine = false,
            }
            rest = &rest[i + 1 + j + 1..];
        }
        l.push_str(rest);
        if !fine {
            // A remark can go; a command cannot.
            if line.trim_start().starts_with(';') {
                continue;
            }
            return None;
        }
        out.push_str(&l);
        out.push('\n');
    }
    Some(out)
}
/// A name, a number, or two of them added or taken away.
fn value(s: &str, known: &dyn Fn(&str) -> Option<f64>) -> Option<f64> {
    let s = s.trim();
    let one = |s: &str| s.trim().parse().ok().or_else(|| known(s.trim()));
    if let Some(v) = one(s) {
        return Some(v);
    }
    let i = s.rfind(['+', '-'])?;
    let (a, b) = (one(&s[..i])?, one(&s[i + 1..])?);
    Some(if s.as_bytes()[i] == b'+' {
        a + b
    } else {
        a - b
    })
}

/// The file, what it comes to, and seconds and grams of each layer.
pub fn write(
    layers: &[Layer],
    pauses: &[Pause],
    heats: &[(f64, u32)],
    s: &Settings,
    m: &Machine,
    stuff: &[&Material],
) -> (String, Summary, Vec<[f64; 2]>) {
    let mut g = String::with_capacity(1 << 20);
    let mut notes = Vec::new();
    let first = layers
        .iter()
        .flat_map(|l| &l.paths)
        .next()
        .map_or(0, |p| p.tool);
    let mat = |t: usize| stuff[t.min(stuff.len() - 1)];
    let begin = mat(first);
    let hot = |z: f64, t: usize| {
        let by = heats.iter().rev().find(|h| z >= h.0 - 1e-6).map(|h| h.1);
        by.unwrap_or(mat(t).nozzle).min(m.nozzle_heat)
    };
    let warm = begin.bed.min(m.bed_heat);
    let mut heat = hot(0.0, first);
    let count = layers.len();
    let _ = write!(
        g,
        "; Tessel, {} / {}\n; layer {} mm, nozzle {} mm, {count} layers\nG21\nG90\n",
        m.name, begin.name, s.layer, m.nozzle
    );
    let start = heat;
    let names = |n: &str| -> Option<f64> {
        Some(match n {
            "first_layer_bed_temperature"
            | "bed_temperature"
            | "bed_temperature_initial_layer"
            | "bed_temperature_initial_layer_single"
            | "hot_plate_temp_initial_layer"
            | "hot_plate_temp" => warm as f64,
            "first_layer_temperature"
            | "temperature"
            | "nozzle_temperature_initial_layer"
            | "nozzle_temperature" => start as f64,
            "initial_tool" | "initial_extruder" | "current_extruder" => first as f64,
            "nozzle_diameter" => m.nozzle,
            "layer_height" => s.layer,
            "first_layer_height" | "initial_layer_print_height" => layers.first()?.h,
            "max_print_height" | "printable_height" => m.bed[2],
            "print_bed_max_x" => m.bed[0],
            "print_bed_max_y" => m.bed[1],
            "layer_z" | "max_layer_z" => layers.last()?.z,
            "total_layer_count" => count as f64,
            _ => return None,
        })
    };
    let own = |code: &str, which: &str, notes: &mut Vec<String>| -> Option<String> {
        if code.trim().is_empty() {
            return None;
        }
        let f = filled(code, &names);
        if f.is_none() {
            notes.push(format!("The {which} code of the {} uses words Tessel does not know, so the plain steps were used instead.", m.name));
        }
        f
    };
    match own(m.start, "start", &mut notes) {
        Some(code) => {
            if !["M104", "M109", "START", "PRINT"]
                .iter()
                .any(|w| code.contains(w))
            {
                let _ = write!(
                    g,
                    "M140 S{warm}\nM104 S{heat}\nM190 S{warm}\nM109 S{heat}\n"
                );
            }
            g.push_str(&code);
            g.push_str("G90\nM83\nG92 E0\nM107\n");
        }
        None => {
            let _ = write!(
                g,
                "M83\nM140 S{warm}\nM104 S{heat}\nG28\nM190 S{warm}\nM109 S{heat}\nG92 E0\nM107\n"
            );
        }
    }
    if m.tools > 1 {
        let _ = writeln!(g, "T{first}");
    }

    // A printer with one filament needs a person for every change, back to the
    // first one too; so does a spool beyond those a changer holds.
    let by_itself = |from: usize, to: usize| m.tools > 1 && from.max(to) < m.tools as usize;
    let mut stops: Vec<Pause> = pauses.to_vec();
    stops.sort_by(|a, b| a.z.total_cmp(&b.z));
    let mut stops = stops.into_iter().peekable();
    let (mut filament, mut seconds) = (0.0, 0.0);
    let mut kinds = [[0.0f64; 2]; KINDS];
    let mut each = Vec::with_capacity(count);
    let mut tools = vec![0.0; stuff.len()];
    let (mut changes, mut by_hand) = (0, 0);
    let mut at: P = [0.0, 0.0];
    let (mut pulled, mut tool) = (false, first);
    let mut fan = 0;
    let mut moves: Vec<Move> = Vec::new();
    let (mut took, mut lines) = (Vec::new(), Vec::new());
    for (i, l) in layers.iter().enumerate() {
        let _ = write!(g, ";LAYER:{i}\n;HEIGHT:{:.3}\n", l.h);
        while let Some(p) = stops.next_if(|p| p.z <= l.z - l.h * 0.5) {
            if p.z <= 0.0 {
                continue;
            }
            stop(&mut g, m, p.what == "filament", l.z, at);
        }
        let _ = writeln!(g, "G1 Z{:.3} F600", l.z);
        let now = hot(l.z - l.h / 2.0, tool);
        if now != heat {
            heat = now;
            let _ = writeln!(g, "M104 S{heat}");
        }
        let blow = if i < 2 { 0 } else { mat(tool).fan };
        if blow != fan {
            fan = blow;
            let _ = writeln!(g, "M106 S{}", fan * 255 / 100);
        }

        // The clock first: how much a small layer has to be held back.
        moves.clear();
        let mut from = at;
        let push = |a: P, b: P, fast: f64, path: Option<usize>, moves: &mut Vec<Move>| {
            let d = dist(a, b);
            if d > 1e-6 {
                moves.push(Move {
                    long: d,
                    way: [(b[0] - a[0]) / d, (b[1] - a[1]) / d],
                    fast,
                    path,
                });
            }
        };
        lines.clear();
        for (k, p) in l.paths.iter().enumerate() {
            let area = bead(l.h, p.width) * p.flow;
            let mut v = pace(p.kind, s.speed);
            if i == 0 {
                v = v.min((s.speed * 0.25).clamp(25.0, 50.0));
            }
            // No faster than the nozzle can melt it.
            v = v.min(mat(p.tool).melt / area.max(1e-6)).max(1.0);
            lines.push((area, v));
            if dist(from, p.pts[0]) > 0.01 {
                push(from, p.pts[0], m.travel, None, &mut moves);
            }
            for w in p.pts.windows(2) {
                push(w[0], w[1], v, Some(k), &mut moves);
            }
            from = p.pts[p.pts.len() - 1];
        }
        let mut slow = 1.0;
        // The outer wall never slower than 5 mm/s: a crawling nozzle melts more
        // than it cools.
        let least = (10.0 / s.speed).min(1.0);
        let mut total = clock(&moves, m.accel, slow, &mut took);
        for _ in 0..12 {
            if total >= COOL || moves.is_empty() || slow <= least {
                break;
            }
            let idle: f64 = (moves.iter().zip(&took))
                .filter(|x| x.0.path.is_none())
                .map(|x| x.1)
                .sum();
            let want = (COOL - idle).max(0.5);
            slow = (slow * (total - idle) / want * 0.995).clamp(least, 1.0);
            total = clock(&moves, m.accel, slow, &mut took);
        }
        let (began, mut weight) = (seconds, 0.0);
        seconds += total;
        for (mv, t) in moves.iter().zip(&took) {
            if let Some(k) = mv.path {
                kinds[l.paths[k].kind as usize][0] += t / 60.0;
            }
        }

        let mut last = None;
        for (p, (area, v)) in l.paths.iter().zip(&lines) {
            if p.tool != tool {
                changes += 1;
                pull(&mut g, m, &mut pulled, &mut seconds);
                if by_itself(tool, p.tool) {
                    let _ = writeln!(g, "T{}", p.tool);
                } else {
                    by_hand += 1;
                    let _ = writeln!(g, "; change to {}", mat(p.tool).name);
                    stop(&mut g, m, true, l.z, at);
                }
                tool = p.tool;
                let now = hot(l.z - l.h / 2.0, tool);
                if now != heat {
                    heat = now;
                    let _ = writeln!(g, "M109 S{heat}");
                }
                let blow = if i < 2 { 0 } else { mat(tool).fan };
                if blow != fan {
                    fan = blow;
                    let _ = writeln!(g, "M106 S{}", fan * 255 / 100);
                }
            }
            if last != Some(p.kind) {
                let _ = writeln!(g, ";TYPE:{}", called(p.kind));
                last = Some(p.kind);
            }
            let d = dist(at, p.pts[0]);
            if d > 0.01 {
                if d > 2.0 {
                    pull(&mut g, m, &mut pulled, &mut seconds);
                }
                let _ = writeln!(
                    g,
                    "G0 X{:.3} Y{:.3} F{:.0}",
                    p.pts[0][0],
                    p.pts[0][1],
                    m.travel * 60.0
                );
            }
            if pulled {
                let _ = writeln!(g, "G1 E{} F{:.0}", m.retract, PULL * 60.0);
                pulled = false;
                seconds += m.retract / PULL;
            }
            let per = area / FILAMENT_AREA;
            let mut set = false;
            for w in p.pts.windows(2) {
                let _ = write!(
                    g,
                    "G1 X{:.3} Y{:.3} E{:.5}",
                    w[1][0],
                    w[1][1],
                    dist(w[0], w[1]) * per
                );
                if !set {
                    let _ = write!(g, " F{:.0}", v * slow * 60.0);
                    set = true;
                }
                g.push('\n');
            }
            let mm = long(&p.pts) * per;
            let grams = mm * FILAMENT_AREA / 1000.0 * mat(p.tool).density;
            filament += mm;
            weight += grams;
            tools[p.tool.min(stuff.len() - 1)] += grams;
            kinds[p.kind as usize][1] += grams;
            at = p.pts[p.pts.len() - 1];
        }
        each.push([seconds - began, weight]);
    }
    if stops.peek().is_some() {
        notes.push("A pause is higher than the print, so it never comes.".into());
    }
    if !pauses.is_empty() {
        notes.push("The time does not count what you do while it is paused.".into());
    }
    if by_hand > 0 {
        notes.push(format!(
            "The {} does not change filament by itself: it stops {by_hand} time{} for you to do it.",
            m.name,
            if by_hand == 1 { "" } else { "s" }
        ));
    }
    let high = layers.last().map_or(0.0, |l| l.z);
    match own(m.end, "end", &mut notes) {
        Some(code) => {
            g.push_str(&code);
            // Whatever it says, nothing stays hot.
            g.push_str("M104 S0\nM140 S0\n");
        }
        None => {
            let _ = write!(
                g,
                "G1 E-2 F2100\nM107\nM104 S0\nM140 S0\nG1 Z{:.2} F600\nG0 X5 Y{:.0} F6000\nM84\n",
                (high + 10.0).min(m.bed[2]),
                m.bed[1] - 5.0
            );
        }
    }
    let minutes = seconds / 60.0 + WARM_UP;
    let grams: f64 = tools.iter().sum();
    // Printers show these before they start.
    let t = (minutes * 60.0).round() as u64;
    let _ = write!(
        g,
        "; filament used [mm] = {filament:.2}\n; filament used [g] = {grams:.2}\n; estimated printing time (normal mode) = {}h {}m {}s\n",
        t / 3600,
        t / 60 % 60,
        t % 60
    );
    let summary = Summary {
        layers: count,
        minutes,
        height: s.layer,
        grams,
        metres: filament / 1000.0,
        kinds,
        tools,
        changes,
        waste: kinds[Kind::Purge as usize][1],
        notes,
    };
    (g, summary, each)
}

fn pull(g: &mut String, m: &Machine, pulled: &mut bool, seconds: &mut f64) {
    if !*pulled && m.retract > 0.0 {
        let _ = writeln!(g, "G1 E-{} F{:.0}", m.retract, PULL * 60.0);
        *pulled = true;
        *seconds += m.retract / PULL;
    }
}

/// Stops for a person, in the words of the printer's firmware.
fn stop(g: &mut String, m: &Machine, filament: bool, z: f64, at: P) {
    match (m.firmware, filament) {
        ("klipper", _) => g.push_str("PAUSE\n"),
        (_, true) => g.push_str("M600\n"),
        ("prusa", _) => g.push_str("M601\n"),
        // A bare stop leaves the hot nozzle on the print: step aside first.
        _ => {
            let up = (z + 5.0).min(m.bed[2]);
            let _ = write!(
                g,
                "G1 Z{up:.2} F600\nG0 X5 Y5 F6000\nM0\nG0 X{:.3} Y{:.3} F6000\n",
                at[0], at[1]
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_agrees_with_the_school_formulas() {
        let go = |long: f64, way: P, fast: f64| Move {
            long,
            way,
            fast,
            path: Some(0),
        };
        let mut t = Vec::new();
        // From rest to 100 mm/s and back at 1000 mm/s2 over 50 mm: 0.1 s up,
        // 40 mm at full speed, 0.1 s down.
        let one = clock(&[go(50.0, [1.0, 0.0], 100.0)], 1000.0, 1.0, &mut t);
        assert!((one - 0.6).abs() < 1e-9, "{one}");
        // Too short to get there: 2 * sqrt(d / a).
        let short = clock(&[go(4.0, [1.0, 0.0], 100.0)], 1000.0, 1.0, &mut t);
        assert!((short - 2.0 * (0.004f64).sqrt()).abs() < 1e-9, "{short}");
        // Straight on costs nothing, a corner does.
        let on = clock(
            &[go(25.0, [1.0, 0.0], 100.0), go(25.0, [1.0, 0.0], 100.0)],
            1000.0,
            1.0,
            &mut t,
        );
        assert!((on - 0.6).abs() < 1e-9, "{on}");
        let bent = clock(
            &[go(25.0, [1.0, 0.0], 100.0), go(25.0, [0.0, 1.0], 100.0)],
            1000.0,
            1.0,
            &mut t,
        );
        // Down to 8 / sqrt(2) mm/s: nearly two trips of 0.35 s.
        assert!(bent > 0.66 && bent < 0.7, "{bent}");
    }

    #[test]
    fn start_code_of_other_slicers_is_filled_in_or_refused() {
        let known = |n: &str| match n {
            "first_layer_temperature" => Some(215.0),
            "bed_temperature" => Some(60.0),
            _ => None,
        };
        assert_eq!(
            filled(
                "M109 S{first_layer_temperature[0]+5}\nM190 S[bed_temperature]",
                &known
            )
            .unwrap(),
            "M109 S220\nM190 S60\n"
        );
        assert_eq!(filled("; [who_knows]\nG28", &known).unwrap(), "G28\n");
        assert!(filled("{if who_knows}G1 X5{endif}", &known).is_none());
    }
}
