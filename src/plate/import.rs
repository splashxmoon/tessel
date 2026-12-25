//! Reads printer, filament and print settings that other slicers save: the
//! JSON of Bambu Studio and OrcaSlicer, alone or bundled (.zip, .bbscfg,
//! .bbsflmt, .orca_printer, .orca_filament), and PrusaSlicer's .ini, alone, as
//! a bundle, or at the end of its G-code.
use crate::bambu::Zip;
use crate::plate::profile::{MACHINES, MATERIALS, OwnMachine, OwnMaterial, Recipe};
use crate::slicer::Settings;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

#[derive(Default, Serialize)]
pub struct Found {
    pub printers: Vec<OwnMachine>,
    pub filaments: Vec<OwnMaterial>,
    pub recipes: Vec<Recipe>,
    /// What was left out or filled in, in plain words.
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Sort {
    Printer,
    Filament,
    Print,
}
/// Settings by name, whichever program they come from.
type Set = BTreeMap<String, String>;
type Sets = BTreeMap<(Sort, String), Set>;

const MOST: usize = 20_000_000;

pub fn read(name: &str, data: &[u8]) -> Result<Found, String> {
    if data.len() > 200_000_000 {
        return Err("That file is too large to be settings.".into());
    }
    let mut sets = Sets::new();
    if data.starts_with(b"PK") {
        let z = Zip::read(data).ok_or("That bundle is damaged.")?;
        let mut total = 0;
        for e in z.names() {
            let low = e.to_lowercase();
            if !(low.ends_with(".json") || low.ends_with(".ini"))
                || low.ends_with("bundle_structure.json")
            {
                continue;
            }
            total += z.size(&e);
            if total > MOST {
                return Err("That bundle is too large to be settings.".into());
            }
            if let Some(b) = z.get(&e) {
                one(&e, &String::from_utf8_lossy(&b), &mut sets);
            }
        }
    } else {
        // Of G-code only the end matters, where the settings are.
        let from = data.len().saturating_sub(MOST);
        one(name, &String::from_utf8_lossy(&data[from..]), &mut sets);
    }
    if sets.is_empty() {
        return Err("There are no printer, filament or print settings in that file. Tessel reads the .json and bundles that Bambu Studio and OrcaSlicer export, and PrusaSlicer's .ini.".into());
    }
    let mut out = Found::default();
    let names: Vec<_> = sets.keys().cloned().collect();
    for key in names {
        // The base ones in a bundle, not for use by themselves.
        if key.1.starts_with('*') {
            continue;
        }
        let mut missing = None;
        let set = whole(&sets, &key, &mut missing, &mut HashSet::new());
        if let Some(m) = missing {
            out.notes.push(format!(
                "\"{}\" builds on \"{m}\", which is not in the file. What it does not say itself comes from Tessel.",
                key.1
            ));
        }
        match key.0 {
            Sort::Printer => out.printers.push(printer(&key.1, &set)),
            Sort::Filament => out.filaments.push(filament(&key.1, &set)),
            Sort::Print => out.recipes.push(recipe(&key.1, &set)),
        }
    }
    Ok(out)
}

fn one(name: &str, text: &str, sets: &mut Sets) {
    let stem = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = stem.rsplit_once('.').map_or(stem, |s| s.0);
    if text.trim_start().starts_with('{') {
        let Ok(Value::Object(o)) = serde_json::from_str::<Value>(text) else {
            return;
        };
        let word = |v: &Value| match v {
            Value::String(s) => Some(s.clone()),
            Value::Array(a) => Some(
                a.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        };
        let mut set: Set = o
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), word(v)?)))
            .collect();
        let sort = match set.get("type").map(String::as_str) {
            Some("machine") => Some(Sort::Printer),
            Some("filament") => Some(Sort::Filament),
            Some("process") => Some(Sort::Print),
            _ => None,
        };
        let has = |k: &[&str]| k.iter().any(|k| set.contains_key(*k));
        let sort = sort.or(
            if has(&[
                "printable_area",
                "machine_start_gcode",
                "printer_settings_id",
            ]) {
                Some(Sort::Printer)
            } else if has(&[
                "filament_type",
                "nozzle_temperature",
                "filament_settings_id",
            ]) {
                Some(Sort::Filament)
            } else if has(&["wall_loops", "sparse_infill_density", "print_settings_id"]) {
                Some(Sort::Print)
            } else {
                None
            },
        );
        if let Some(sort) = sort {
            let name = set.remove("name").filter(|n| !n.trim().is_empty());
            sets.insert((sort, name.unwrap_or(stem.into())), set);
        }
        return;
    }
    let mut now: Option<(Sort, String)> = None;
    let mut flat = Set::new();
    for l in text.lines() {
        let l = l.trim();
        if let Some(h) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            now = h.split_once(':').and_then(|(k, n)| {
                let k = match k.trim() {
                    "printer" => Sort::Printer,
                    "filament" => Sort::Filament,
                    "print" => Sort::Print,
                    _ => return None,
                };
                Some((k, n.trim().to_string()))
            });
            if let Some(k) = &now {
                sets.entry(k.clone()).or_default();
            }
            continue;
        }
        // "; key = value" is how it ends its G-code.
        let l = l.trim_start_matches(';').trim_start();
        let Some((k, v)) = l.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim());
        if k.is_empty() || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            continue;
        }
        match now.as_ref().and_then(|n| sets.get_mut(n)) {
            Some(s) => s.insert(k.into(), v.into()),
            None => flat.insert(k.into(), v.into()),
        };
    }
    // One file with all three together.
    for (sort, tell, id) in [
        (Sort::Printer, "bed_shape", "printer_settings_id"),
        (Sort::Filament, "filament_type", "filament_settings_id"),
        (Sort::Print, "perimeters", "print_settings_id"),
    ] {
        if flat.contains_key(tell) {
            let name = flat.get(id).map(|n| first(n).trim_matches('"').to_string());
            let name = name.filter(|n| !n.is_empty()).unwrap_or(stem.into());
            sets.insert((sort, name), flat.clone());
        }
    }
}

/// A set with everything it builds on.
fn whole(
    sets: &Sets,
    key: &(Sort, String),
    missing: &mut Option<String>,
    seen: &mut HashSet<String>,
) -> Set {
    let own = sets.get(key).cloned().unwrap_or_default();
    let mut out = Set::new();
    if seen.insert(key.1.clone()) {
        let from = own.get("inherits").cloned().unwrap_or_default();
        for base in from
            .split(';')
            .map(|b| b.trim().trim_matches('"'))
            .filter(|b| !b.is_empty())
        {
            let up = (key.0, base.to_string());
            if sets.contains_key(&up) {
                out.extend(whole(sets, &up, missing, seen));
            } else {
                *missing = Some(base.into());
            }
        }
    }
    out.extend(own);
    out
}

fn first(v: &str) -> &str {
    v.split([',', ';']).next().unwrap_or("").trim()
}
fn num(s: &Set, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|k| {
        let v = first(s.get(*k)?);
        v.trim_end_matches('%')
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
    })
}
fn on(s: &Set, keys: &[&str]) -> Option<bool> {
    keys.iter()
        .find_map(|k| s.get(*k))
        .map(|v| matches!(first(v), "1" | "true"))
}

fn printer(name: &str, s: &Set) -> OwnMachine {
    // Of the ones Tessel knows, the one it is named or built after.
    let all = format!(
        "{name} {} {}",
        s.get("printer_model").map_or("", |v| v),
        s.get("inherits").map_or("", |v| v)
    )
    .to_lowercase();
    let like = (MACHINES.iter())
        .filter(|m| all.contains(&m.name.to_lowercase()))
        .max_by_key(|m| m.name.len());
    let mut m = like.map_or_else(OwnMachine::default, OwnMachine::of);
    m.name = name.into();
    if let Some(area) = s.get("printable_area").or(s.get("bed_shape")) {
        let pts: Vec<[f64; 2]> = (area.split(','))
            .filter_map(|p| {
                let (x, y) = p.trim().split_once('x')?;
                Some([x.parse().ok()?, y.parse().ok()?])
            })
            .collect();
        for k in 0..2 {
            let (lo, hi) = pts
                .iter()
                .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[k]), a.1.max(p[k])));
            if hi > lo {
                m.bed[k] = hi - lo;
            }
        }
    }
    let take = |to: &mut f64, keys: &[&str]| {
        if let Some(v) = num(s, keys).filter(|v| *v > 0.0) {
            *to = v;
        }
    };
    take(&mut m.bed[2], &["printable_height", "max_print_height"]);
    take(&mut m.nozzle, &["nozzle_diameter"]);
    take(&mut m.accel, &["machine_max_acceleration_extruding"]);
    take(
        &mut m.travel,
        &["machine_max_speed_x", "machine_max_feedrate_x"],
    );
    if let Some(r) = num(s, &["retraction_length", "retract_length"]) {
        m.retract = r.max(0.0);
    }
    if let Some(f) = s.get("gcode_flavor") {
        m.firmware = match first(f) {
            "klipper" => "klipper",
            "marlin2" | "marlin" if all.contains("prusa") => "prusa",
            _ => "marlin",
        }
        .into();
    }
    if !m.bambu {
        for (to, keys) in [
            (&mut m.start, ["machine_start_gcode", "start_gcode"]),
            (&mut m.end, ["machine_end_gcode", "end_gcode"]),
        ] {
            if let Some(c) = keys.iter().find_map(|k| s.get(*k)) {
                *to = c.trim_matches('"').replace("\\n", "\n");
            }
        }
    }
    m
}

fn filament(name: &str, s: &Set) -> OwnMaterial {
    let kind = s
        .get("filament_type")
        .map(|k| first(k).trim_matches('"').to_uppercase());
    let all = name.to_uppercase();
    let like = (MATERIALS.iter())
        .find(|m| kind.as_deref() == Some(m.kind))
        .or_else(|| {
            let starts = |m: &&_| {
                let m: &&crate::print::Material = m;
                kind.as_ref().is_some_and(|k| k.starts_with(m.kind))
                    || (kind.is_none() && all.contains(m.kind))
            };
            MATERIALS.iter().find(starts)
        });
    let mut m = OwnMaterial::of(like.unwrap_or(&MATERIALS[0]));
    m.name = name.into();
    if let Some(k) = kind.filter(|k| !k.is_empty()) {
        m.kind = k;
    }
    if let Some(v) = num(s, &["filament_density"]).filter(|v| *v > 0.0) {
        m.density = v;
    }
    if let Some(v) = num(s, &["nozzle_temperature", "temperature"]).filter(|v| *v > 0.0) {
        m.nozzle = v as u32;
    }
    if let Some(v) = num(
        s,
        &["hot_plate_temp", "textured_plate_temp", "bed_temperature"],
    )
    .filter(|v| *v > 0.0)
    {
        m.bed = v as u32;
    }
    if let (Some(a), Some(b)) = (
        num(s, &["nozzle_temperature_range_low"]),
        num(s, &["nozzle_temperature_range_high"]),
    ) && a > 0.0
        && b >= a
    {
        m.range = [a as u32, b as u32];
    }
    m.range = [m.range[0].min(m.nozzle), m.range[1].max(m.nozzle)];
    if let Some(v) = num(s, &["filament_max_volumetric_speed"]).filter(|v| *v > 0.0) {
        m.melt = v;
    }
    if let Some(v) = num(s, &["fan_max_speed", "max_fan_speed"]) {
        m.fan = v.clamp(0.0, 100.0) as u32;
    }
    m
}

fn recipe(name: &str, s: &Set) -> Recipe {
    let mut q = Settings::default();
    if let Some(v) = num(s, &["layer_height"]) {
        q.layer = v;
    }
    // A share of the layer is written with a percent sign.
    let raw = s
        .get("initial_layer_print_height")
        .or(s.get("first_layer_height"));
    if let Some(v) = raw
        .filter(|v| !v.contains('%'))
        .and_then(|v| first(v).parse().ok())
    {
        q.first = v;
    }
    let whole = |keys: &[&str]| num(s, keys).filter(|v| *v >= 0.0).map(|v| v as usize);
    if let Some(v) = whole(&["wall_loops", "perimeters"]) {
        q.walls = v.max(1);
    }
    q.top = whole(&["top_shell_layers", "top_solid_layers"]);
    q.bottom = whole(&["bottom_shell_layers", "bottom_solid_layers"]);
    if let Some(v) = num(s, &["sparse_infill_density", "fill_density"]) {
        q.infill = v;
    }
    if let Some(p) = s.get("sparse_infill_pattern").or(s.get("fill_pattern")) {
        let p = first(p);
        q.pattern = match p {
            "grid" | "triangles" | "cubic" | "gyroid" | "concentric" => p,
            "adaptivecubic" | "supportcubic" => "cubic",
            "tri-hexagon" | "stars" => "triangles",
            _ => "lines",
        }
        .into();
    }
    if let Some(p) = s.get("seam_position") {
        q.seam = match first(p) {
            "back" | "rear" => "back",
            "nearest" => "nearest",
            "random" => "random",
            _ => "aligned",
        }
        .into();
    }
    q.supports = on(s, &["enable_support", "support_material"]).unwrap_or(false);
    let style = s.get("support_type").or(s.get("support_material_style"));
    if style.is_some_and(|t| t.contains("tree") || t.contains("organic")) {
        q.support_style = "tree".into();
    }
    if let Some(v) = num(
        s,
        &["support_threshold_angle", "support_material_threshold"],
    )
    .filter(|v| *v > 0.0)
    {
        q.support_angle = 90.0 - v;
    }
    q.support_bed_only = on(
        s,
        &[
            "support_on_build_plate_only",
            "support_material_buildplate_only",
        ],
    )
    .unwrap_or(false);
    q.ironing = match s.get("ironing_type") {
        Some(t) => first(t) != "no ironing",
        None => on(s, &["ironing"]).unwrap_or(false),
    };
    if let Some(v) = num(s, &["brim_width"]).filter(|v| *v > 0.0) {
        q.brim_width = v;
        let kind = s.get("brim_type").map_or("", |t| first(t));
        q.brim = matches!(kind, "outer_only" | "outer_and_inner");
    }
    if let Some(v) = whole(&["raft_layers"]) {
        q.raft = v;
    }
    if let Some(v) = num(s, &["elefant_foot_compensation"]) {
        q.foot = v;
    }
    if let Some(v) = num(s, &["xy_contour_compensation", "xy_size_compensation"]) {
        q.xy = v;
    }
    if let Some(v) = num(s, &["print_flow_ratio", "extrusion_multiplier"]).filter(|v| *v > 0.0) {
        q.flow = v;
    }
    Recipe {
        name: name.into(),
        set: q,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bambu_and_orca_presets_come_over() {
        let zip = crate::export::zip(&[
            ("printer/Mine.json", br#"{"type":"machine","name":"Shop P1S 0.6","inherits":"Bambu Lab P1S 0.4 nozzle","nozzle_diameter":["0.6"]}"#),
            ("filament/base.json", br#"{"type":"filament","name":"Base PETG","filament_type":["PETG"],"filament_density":["1.29"],"nozzle_temperature":["245"]}"#),
            ("filament/mine.json", br#"{"type":"filament","name":"Blue PETG","inherits":"Base PETG","hot_plate_temp":["75"],"filament_max_volumetric_speed":["9"]}"#),
            ("process/p.json", br#"{"type":"process","name":"Strong","layer_height":"0.24","wall_loops":"5","sparse_infill_density":"40%","sparse_infill_pattern":"gyroid","enable_support":"1","support_type":"tree(auto)","support_threshold_angle":"30","seam_position":"back","ironing_type":"no ironing"}"#),
        ]);
        let f = read("x.bbscfg", &zip).unwrap();
        let m = &f.printers[0];
        assert_eq!(
            (m.name.as_str(), m.nozzle, m.bambu, m.bed[2]),
            ("Shop P1S 0.6", 0.6, true, 250.0)
        );
        assert!(
            f.notes[0].contains("Bambu Lab P1S 0.4 nozzle"),
            "{:?}",
            f.notes
        );
        let blue = f.filaments.iter().find(|x| x.name == "Blue PETG").unwrap();
        assert_eq!(
            (
                blue.kind.as_str(),
                blue.density,
                blue.nozzle,
                blue.bed,
                blue.melt
            ),
            ("PETG", 1.29, 245, 75, 9.0)
        );
        let q = &f.recipes[0].set;
        assert_eq!(
            (q.layer, q.walls, q.infill, q.pattern.as_str()),
            (0.24, 5, 40.0, "gyroid")
        );
        assert_eq!(
            (q.supports, q.support_style.as_str(), q.support_angle),
            (true, "tree", 60.0)
        );
        assert!(q.seam == "back" && !q.ironing);
    }

    #[test]
    fn a_prusa_bundle_and_a_flat_ini_come_over() {
        let ini = "[print:*common*]\nperimeters = 2\nfill_density = 15%\n\n[print:0.20mm mine]\ninherits = *common*\nlayer_height = 0.2\nfill_pattern = cubic\n\n[printer:My MK4]\nprinter_model = Prusa MK4\nbed_shape = 0x0,250x0,250x210,0x210\nmax_print_height = 220\nnozzle_diameter = 0.6\nstart_gcode = G28\\nM109 S[first_layer_temperature]\ngcode_flavor = marlin2\n";
        let f = read("b.ini", ini.as_bytes()).unwrap();
        assert_eq!(f.recipes.len(), 1);
        assert_eq!(
            (f.recipes[0].set.walls, f.recipes[0].set.pattern.as_str()),
            (2, "cubic")
        );
        let m = &f.printers[0];
        assert_eq!(
            (m.nozzle, m.bed, m.start.lines().count()),
            (0.6, [250.0, 210.0, 220.0], 2)
        );
        let flat = "; perimeters = 4\n; bed_shape = 0x0,180x0,180x180,0x180\n; filament_type = PLA\n; temperature = 212\n; filament_settings_id = \"Red PLA\"\n";
        let f = read("print.gcode", flat.as_bytes()).unwrap();
        assert_eq!(
            (
                f.recipes.len(),
                f.filaments[0].name.as_str(),
                f.filaments[0].nozzle
            ),
            (1, "Red PLA", 212)
        );
        assert!(read("x.txt", b"hello").is_err());
        assert!(read("x.zip", b"PK\x03\x04rubbish").is_err());
        assert!(read("x.json", b"{\"a\": 1}").is_err());
    }

    #[test]
    fn one_that_builds_on_itself_does_not_hang() {
        let f = read(
            "x.json",
            br#"{"type":"process","name":"A","inherits":"A","wall_loops":"4"}"#,
        )
        .unwrap();
        assert_eq!(f.recipes[0].set.walls, 4);
    }
}
