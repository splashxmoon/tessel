//! Values as people write them: 4k7, 4.7k, 4R7, 100n, 0.1uF, 1M, 10 kΩ, 1/4W.

/// What a value is measured in, by the kind of part.
pub fn unit_of(kind: &str) -> &'static str {
    let k = kind.to_lowercase();
    match () {
        _ if k.starts_with("resistor") => "ohm",
        _ if k.starts_with("capacitor") => "F",
        _ if k.starts_with("inductor") => "H",
        _ if k.starts_with("crystal") => "Hz",
        _ if k.starts_with("fuse") => "A",
        _ if k.starts_with("battery") => "V",
        _ => "",
    }
}

/// How much a letter in front of a unit stands for. A capital M is a million
/// and a small one a thousandth; K is taken for k, U for u and N for n.
fn scale(c: char) -> Option<f64> {
    Some(match c {
        'f' => 1e-15,
        'p' | 'P' => 1e-12,
        'n' | 'N' => 1e-9,
        'u' | 'U' | 'µ' | 'μ' => 1e-6,
        'm' => 1e-3,
        'k' | 'K' => 1e3,
        'M' => 1e6,
        'G' => 1e9,
        _ => return None,
    })
}

/// The unit written at the end of `s`, and what is left before it.
fn unit(s: &str) -> (&str, Option<&'static str>) {
    // The longer ones first. A bare F alone is farads: femto needs its unit.
    for (word, name) in [
        ("ohms", "ohm"),
        ("ohm", "ohm"),
        ("Ω", "ohm"),
        ("Ω", "ohm"),
        ("hz", "Hz"),
        ("f", "F"),
        ("h", "H"),
        ("v", "V"),
        ("a", "A"),
        ("w", "W"),
    ] {
        let cut = s.len().wrapping_sub(word.len());
        if s.is_char_boundary(cut.min(s.len()))
            && let Some(end) = s.get(cut..)
            && (end == word || end.eq_ignore_ascii_case(word))
        {
            return (s[..cut].trim_end(), Some(name));
        }
    }
    (s, None)
}

/// The number in a value. `expect` is the unit it should have, or empty when
/// any will do; a value may leave its unit out but not have another one.
pub fn read(text: &str, expect: &str) -> Result<f64, String> {
    let bad = || {
        format!(
            "\"{}\" is not a value Tessel can read. Write it like {}.",
            text.trim(),
            example(expect)
        )
    };
    // Only the value itself: "100n 16V X7R" and "10k 1%" say more after it.
    let whole = text.trim().replace(',', ".");
    let mut words = whole.split_whitespace();
    let first = words.next().ok_or("There is no value yet.")?;
    let mut s = first.to_string();
    if s.ends_with(|c: char| c.is_ascii_digit())
        && let Some(next) = words.next()
        && next.starts_with(|c: char| c.is_alphabetic() || c == 'Ω' || c == 'Ω')
    {
        // "10 kΩ" is one value, "10 X7R" is not.
        let (rest, u) = unit(next);
        if (u.is_some() && rest.chars().count() <= 1 && rest.chars().all(|c| scale(c).is_some()))
            || (next.chars().count() == 1 && scale(next.chars().next().unwrap_or(' ')).is_some())
        {
            s.push_str(next);
        }
    }
    let (body, found) = unit(&s);
    if let Some(u) = found
        && !expect.is_empty()
        && u != expect
    {
        return Err(format!(
            "\"{}\" is in {}, and this part is in {}. Write it like {}.",
            text.trim(),
            said(u),
            said(expect),
            example(expect)
        ));
    }
    let v = number(body).ok_or_else(bad)?;
    if !v.is_finite() || v < 0.0 {
        return Err(bad());
    }
    Ok(v)
}

fn number(s: &str) -> Option<f64> {
    // Only plain figures: "inf", "nan" and "1e9" would pass as numbers otherwise.
    let figure = |s: &str| -> Option<f64> {
        let ok = s.chars().all(|c| c.is_ascii_digit() || c == '.');
        (ok && s.contains(|c: char| c.is_ascii_digit())).then(|| s.parse().ok())?
    };
    if let Some((a, b)) = s.split_once('/') {
        let (a, b) = (figure(a)?, figure(b)?);
        return (b > 0.0).then(|| a / b);
    }
    // A letter in place of the point: 4k7, 4R7, R47, 2u2.
    let at = s
        .char_indices()
        .find(|(_, c)| !c.is_ascii_digit() && *c != '.');
    let Some((i, c)) = at else {
        return figure(s);
    };
    let by = if c == 'R' || c == 'r' { 1.0 } else { scale(c)? };
    let (before, after) = (&s[..i], &s[i + c.len_utf8()..]);
    if after.is_empty() {
        return Some(figure(before)? * by);
    }
    if before.contains('.') || after.contains('.') {
        return None;
    }
    if before.is_empty() && by != 1.0 {
        return None;
    }
    let before = if before.is_empty() { "0" } else { before };
    Some(figure(&format!("{before}.{after}"))? * by)
}

fn said(unit: &str) -> &'static str {
    match unit {
        "ohm" => "ohms",
        "F" => "farads",
        "H" => "henries",
        "Hz" => "hertz",
        "A" => "amps",
        "V" => "volts",
        "W" => "watts",
        _ => "another unit",
    }
}
fn example(unit: &str) -> &'static str {
    match unit {
        "F" => "100n or 4.7uF",
        "H" => "10uH",
        "Hz" => "16MHz",
        "A" => "500mA",
        "V" => "3.7V",
        "W" => "0.25W or 1/4W",
        _ => "4k7, 4.7k or 330",
    }
}

/// The value the short way: "4.7k", "100n", "16M". Two spellings of the same
/// value come out the same.
pub fn neat(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let steps = [
        (1e9, "G"),
        (1e6, "M"),
        (1e3, "k"),
        (1.0, ""),
        (1e-3, "m"),
        (1e-6, "u"),
        (1e-9, "n"),
        (1e-12, "p"),
        (1e-15, "f"),
    ];
    let (by, letter) = (steps.iter().find(|(by, _)| v >= by * 0.9999999)).unwrap_or(&steps[8]);
    // Six figures are more than any part is made to.
    let n = v / by;
    let figures = (5 - n.log10().floor() as i32).clamp(0, 9) as usize;
    let mut s = format!("{n:.figures$}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').into();
    }
    s + *letter
}
