//! What an agent is told of an assembly: screws, clashes, the order, the bill.
use super::*;

const MOST: usize = 20;
fn some(out: &mut String, l: Vec<String>) {
    let n = l.len();
    for s in l.into_iter().take(MOST) {
        out.push_str(&format!("- {s}\n"));
    }
    if n > MOST {
        out.push_str(&format!("- and {} more\n", n - MOST));
    }
}

/// `{"least": 0.2}`: parts closer than that are listed.
pub fn told(m: &Model, ask: &str) -> Result<String, String> {
    let a: Value = match ask.trim() {
        "" => json!({}),
        s => serde_json::from_str(s).map_err(|e| format!("That is not JSON: {e}"))?,
    };
    let least = match &a["least"] {
        Value::Null => 0.2,
        v => v
            .as_f64()
            .filter(|v| (0.0..=1000.0).contains(v))
            .ok_or("\"least\" is a distance in mm, such as 0.2")?,
    };
    if m.parts.len() < 2 {
        return Err("There is only one part, so there is nothing to put together.".into());
    }
    let name = |i: usize| format!("\"{}\"", m.parts[i].name);
    let mut out = String::new();

    let screws = fasten::check(m);
    let wrong: Vec<String> = screws
        .iter()
        .filter(|r| r.state != "good")
        .map(|r| {
            let better = r.better.as_ref();
            let better = better.map_or(String::new(), |b| format!(" The size that fits: {b}."));
            let word = if r.state == "bad" { "WRONG" } else { "NOTE" };
            format!("{word} {}: {}{better}", name(r.part), r.says.join(" "))
        })
        .collect();
    out.push_str(&match (screws.len(), wrong.len()) {
        (0, _) => "SCREWS: none from the catalogue, so none were checked.\n".to_string(),
        (n, 0) => format!("SCREWS: all {n} hold, have the right length and can be reached.\n"),
        (n, w) => format!("SCREWS: {n} checked, {w} to look at.\n"),
    });
    some(&mut out, wrong);

    let all = touches(m, least);
    let odd: Vec<&Touch> = all.iter().filter(|t| t.meant.is_empty()).collect();
    let bad: Vec<String> = odd
        .iter()
        .filter(|t| t.clash_mm3 > 0.0)
        .map(|t| {
            let (a, b) = (name(t.a), name(t.b));
            format!("{a} and {b} share {:.2} mm3", t.clash_mm3)
        })
        .collect();
    out.push_str(&match bad.len() {
        0 => "CLASHES: none.\n".to_string(),
        n => format!("CLASHES: {n}.\n"),
    });
    some(&mut out, bad);
    // Parts that rest on each other are meant to.
    let tight: Vec<String> = odd
        .iter()
        .filter(|t| t.clash_mm3 <= 0.0 && t.gap > 1e-4)
        .map(|t| format!("{} and {} are {:.3} mm apart", name(t.a), name(t.b), t.gap))
        .collect();
    if !tight.is_empty() {
        out.push_str(&format!("CLOSER THAN {} mm:\n", short(least)));
        some(&mut out, tight);
    }

    let plan = order::steps(m);
    out.push_str(if plan.given {
        "ORDER, as the script gives it:\n"
    } else {
        "ORDER, worked out from the mates and not tried by anyone:\n"
    });
    let steps = plan.steps.iter().map(|s| match s.warn.as_str() {
        "" => s.say.clone(),
        w => format!("{} PROBLEM: {w}", s.say),
    });
    some(&mut out, steps.collect());

    out.push_str("BILL OF MATERIALS:\n");
    let rows = bill(m).into_iter().map(|r| {
        let mut s = format!("{} x {}, {}", r.count, r.name, r.kind);
        for (k, v) in [
            ("", &r.code),
            ("", &r.material),
            ("approximate: ", &r.rough),
        ] {
            if !v.is_empty() {
                s.push_str(&format!(", {k}{v}"));
            }
        }
        match r.grams {
            Some(g) => s.push_str(&format!(", {g:.1} g each")),
            None => s.push_str(", weight not known"),
        }
        s
    });
    some(&mut out, rows.collect());
    Ok(out)
}
