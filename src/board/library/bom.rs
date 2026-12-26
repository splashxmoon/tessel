//! What to buy: the design's parts, the same ones on one line.
use super::value;
use crate::board::{Design, Part};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    /// Their names in order: R1, R2, R10.
    pub names: Vec<String>,
    pub ids: Vec<u32>,
    pub quantity: usize,
    pub kind: String,
    /// As the first of them has it.
    pub value: String,
    pub footprint: String,
    pub maker: String,
    pub number: String,
    /// The other things known that all of them agree on.
    pub fields: BTreeMap<String, String>,
    /// Left out when the board is put together.
    pub skip: bool,
}

/// The letters and the number of a name, so that R2 comes before R10.
fn order(name: &str) -> (String, u64, String) {
    let cut = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    (
        name[..cut].into(),
        name[cut..].parse().unwrap_or(0),
        name.into(),
    )
}

/// Two spellings of one value are the same: 4k7 and 4.7k, 0.1uF and 100n.
/// What follows the value counts too, since 100n 16V is not 100n 50V.
fn same_value(p: &Part) -> String {
    let unit = value::unit_of(&p.kind);
    let plain = p.value.trim().to_lowercase();
    if unit.is_empty() {
        return plain;
    }
    match value::read(&p.value, unit) {
        // Only when there is nothing more to it than the value.
        Ok(v) if p.value.split_whitespace().count() < 2 => value::neat(v),
        _ => plain,
    }
}

fn field<'a>(p: &'a Part, names: &[&str]) -> &'a str {
    let known = |k: &&String| names.iter().any(|n| k.eq_ignore_ascii_case(n));
    (p.fields
        .iter()
        .find(|(k, v)| known(k) && !v.trim().is_empty()))
    .map_or("", |(_, v)| v.trim())
}
const MAKER: &[&str] = &["maker", "manufacturer", "mfr"];
const NUMBER: &[&str] = &["number", "part number", "mpn", "part_number"];

/// Every line, those that are put on the board first. Sources for simulating
/// and holes in the board are not things to buy.
pub fn lines(d: &Design) -> Vec<Line> {
    let mut parts: Vec<&Part> = (d.parts.iter())
        .filter(|p| p.kind != "sim_source" && p.kind != "mounting_hole")
        .collect();
    parts.sort_by_cached_key(|p| order(&p.name));
    let mut at: BTreeMap<[String; 6], usize> = BTreeMap::new();
    let mut out: Vec<Line> = vec![];
    for p in parts {
        let (maker, number) = (field(p, MAKER), field(p, NUMBER));
        let key = [
            p.kind.to_lowercase(),
            same_value(p),
            super::lands::plain(&p.footprint),
            maker.to_lowercase(),
            number.to_lowercase(),
            p.skip.to_string(),
        ];
        // What belongs to the simulator says nothing about the thing to buy.
        let known = |(k, _): &(&String, &String)| {
            !k.starts_with("sim.")
                && !(MAKER.iter().chain(NUMBER)).any(|n| k.eq_ignore_ascii_case(n))
        };
        let fields = p.fields.iter().filter(known);
        match at.get(&key) {
            Some(&i) => {
                let l = &mut out[i];
                l.names.push(p.name.clone());
                l.ids.push(p.id);
                l.quantity += 1;
                l.fields.retain(|k, v| p.fields.get(k) == Some(v));
            }
            None => {
                at.insert(key, out.len());
                out.push(Line {
                    names: vec![p.name.clone()],
                    ids: vec![p.id],
                    quantity: 1,
                    kind: p.kind.clone(),
                    value: p.value.clone(),
                    footprint: p.footprint.clone(),
                    maker: maker.into(),
                    number: number.into(),
                    fields: fields.map(|(k, v)| (k.clone(), v.clone())).collect(),
                    skip: p.skip,
                });
            }
        }
    }
    out.sort_by_key(|l| l.skip);
    out
}
