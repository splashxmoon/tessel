//! Drill files, after the XNC Format Specification, revision 2021.11, the
//! strict kind of Excellon every reader of it understands. The numbers in
//! brackets are its sections.
use super::super::P;
use super::art::Hole;
use std::fmt::Write;

/// One file for the plated holes or for the bare ones, never both (4.1).
pub fn write(holes: &[Hole], plated: bool, layers: u8, inch: bool) -> String {
    let k = if inch { 25.4 } else { 1.0 };
    let size = |h: &Hole| (h.across / k * 1e4).round() as i64;
    let mut l: Vec<(i64, &str, &Hole)> = (holes.iter())
        .filter(|h| h.plated == plated)
        .map(|h| (size(h), h.role, h))
        .collect();
    l.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    let mut tools: Vec<(i64, &str)> = l.iter().map(|t| (t.0, t.1)).collect();
    tools.dedup();
    let kind = if plated { "Plated" } else { "NonPlated" };
    let mut o = format!(
        "M48\n; Made by Tessel\n; #@! TF.FileFunction,{kind},1,{},{}\n{}\n",
        layers.max(1),
        if plated { "PTH" } else { "NPTH" },
        if inch { "INCH" } else { "METRIC" }, // (3.3)
    );
    for (i, (d, role)) in tools.iter().enumerate() {
        // (3.4)
        let d = *d as f64 / 1e4;
        write!(o, "; #@! TA.AperFunction,{role}\nT{:02}C{d:.4}\n", i + 1).unwrap();
    }
    o.push_str("%\nG05\n"); // (3.5, 3.6)
    for (i, t) in tools.iter().enumerate() {
        writeln!(o, "T{:02}", i + 1).unwrap();
        for h in l.iter().filter(|h| (h.0, h.1) == *t) {
            // The point is always written, so nothing is left to guess (2.6).
            let n = |x: f64| format!("{:.4}", (x / k * 1e4).round() / 1e4 + 0.0);
            let xy = |p: P| format!("X{}Y{}", n(p[0]), n(p[1]));
            match h.2.slot {
                // A long hole is routed (3.7, 3.10 to 3.12), then back to drilling.
                Some([a, b]) => {
                    write!(o, "G00{}\nM15\nG01{}\nM16\nG05\n", xy(a), xy(b)).unwrap();
                }
                None => writeln!(o, "{}", xy(h.2.at)).unwrap(),
            }
        }
    }
    o.push_str("M30\n"); // (3.15)
    o
}
