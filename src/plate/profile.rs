//! Printers, nozzles and filaments: the ones Tessel knows, and the person's
//! own copies of them.
//!
//! Sizes and limits are the makers' own, as they stand in the settings files
//! that come with PrusaSlicer 2.9.8 and Bambu Studio 2.9.2.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Machine {
    pub name: &'static str,
    pub bed: [f64; 3],
    /// Bambu machines take a file sliced with Bambu's own profile, not ours.
    pub bambu: bool,
    /// The front left corner the printer needs for itself, or nothing.
    pub avoid: [f64; 2],
    /// Walls and a door around the print keep it warm.
    pub closed: bool,
    /// The hottest its bed gets.
    pub bed_heat: u32,
    /// The hottest its nozzle may get.
    pub nozzle_heat: u32,
    /// The hole in the nozzle, mm.
    pub nozzle: f64,
    /// What it moves and speeds up at without trouble, mm/s and mm/s2.
    pub speed: f64,
    pub accel: f64,
    pub travel: f64,
    /// How far filament is pulled back before a move, mm.
    pub retract: f64,
    /// "marlin", "prusa" or "klipper": what a pause is called.
    pub firmware: &'static str,
    /// How many filaments it changes between by itself.
    pub tools: u32,
    /// G-code of its own for before and after the print, or nothing for the
    /// plain steps: home, heat, prime.
    pub start: &'static str,
    pub end: &'static str,
    /// One the person made.
    pub own: bool,
}

const fn at(name: &'static str, bed: [f64; 3]) -> Machine {
    Machine {
        name,
        bed,
        bambu: false,
        avoid: [0.0, 0.0],
        closed: false,
        bed_heat: 100,
        nozzle_heat: 300,
        nozzle: 0.4,
        speed: 200.0,
        accel: 5000.0,
        travel: 300.0,
        retract: 0.8,
        firmware: "klipper",
        tools: 1,
        start: "",
        end: "",
        own: false,
    }
}
impl Machine {
    const fn bambu(mut self, corner: bool, closed: bool, bed_heat: u32) -> Machine {
        self.bambu = true;
        self.closed = closed;
        self.bed_heat = bed_heat;
        if corner {
            self.avoid = [18.0, 28.0];
        }
        // The pace of Bambu's own 0.20 mm Standard setting.
        self.speed = 270.0;
        self.accel = 8000.0;
        self.travel = 500.0;
        self.firmware = "marlin";
        self.tools = 4;
        self
    }
    const fn pace(mut self, speed: f64, accel: f64, travel: f64) -> Machine {
        self.speed = speed;
        self.accel = accel;
        self.travel = travel;
        self
    }
    const fn prusa(mut self) -> Machine {
        self.firmware = "prusa";
        self.bed_heat = 120;
        self.nozzle_heat = 290;
        self.retract = 0.7;
        self
    }
    const fn marlin(mut self, retract: f64, nozzle_heat: u32) -> Machine {
        self.firmware = "marlin";
        self.retract = retract;
        self.nozzle_heat = nozzle_heat;
        self
    }
    const fn walls(mut self) -> Machine {
        self.closed = true;
        self
    }
    const fn bed_to(mut self, c: u32) -> Machine {
        self.bed_heat = c;
        self
    }
    /// How wide it lays a line: a little over the nozzle.
    pub fn line(&self) -> f64 {
        self.nozzle * 1.125
    }
    /// The thinnest and thickest layer that nozzle does well.
    pub fn layers(&self) -> [f64; 2] {
        [
            (self.nozzle * 0.2).max(0.04),
            (self.nozzle * 0.8 * 100.0).round() / 100.0,
        ]
    }
}

pub const MACHINES: &[Machine] = &[
    at("Bambu Lab A1", [256.0, 256.0, 256.0]).bambu(false, false, 100),
    at("Bambu Lab A1 mini", [180.0, 180.0, 180.0]).bambu(false, false, 80),
    at("Bambu Lab P1S", [256.0, 256.0, 250.0]).bambu(true, true, 100),
    at("Bambu Lab X1 Carbon", [256.0, 256.0, 250.0]).bambu(true, true, 120),
    at("Bambu Lab P1P", [256.0, 256.0, 250.0]).bambu(true, false, 100),
    at("Bambu Lab P2S", [256.0, 256.0, 256.0]).bambu(false, true, 110),
    at("Bambu Lab X1E", [256.0, 256.0, 250.0]).bambu(true, true, 120),
    at("Bambu Lab H2S", [340.0, 320.0, 340.0]).bambu(false, true, 120),
    at("Bambu Lab H2D", [350.0, 320.0, 325.0]).bambu(false, true, 120),
    at("Prusa MK4", [250.0, 210.0, 220.0])
        .prusa()
        .pace(170.0, 2500.0, 300.0),
    at("Prusa CORE One", [250.0, 220.0, 270.0])
        .prusa()
        .walls()
        .pace(200.0, 4000.0, 350.0),
    at("Prusa MK3S+", [250.0, 210.0, 210.0])
        .prusa()
        .pace(80.0, 1000.0, 180.0),
    at("Prusa MINI+", [180.0, 180.0, 180.0])
        .prusa()
        .pace(80.0, 1000.0, 150.0)
        .bed_to(100),
    at("Creality Ender 3", [220.0, 220.0, 250.0])
        .marlin(5.0, 255)
        .pace(60.0, 500.0, 150.0)
        .bed_to(110),
    at("Creality Ender 3 V3 KE", [220.0, 220.0, 245.0]).pace(200.0, 5000.0, 400.0),
    at("Creality K1", [220.0, 220.0, 250.0])
        .walls()
        .pace(250.0, 10000.0, 500.0)
        .bed_to(110),
    at("Creality K1 Max", [300.0, 300.0, 300.0])
        .walls()
        .pace(250.0, 10000.0, 500.0)
        .bed_to(120),
    at("Anycubic Kobra 2", [220.0, 220.0, 250.0])
        .marlin(2.0, 260)
        .pace(150.0, 2500.0, 300.0)
        .bed_to(110),
    at("Elegoo Neptune 4 Pro", [235.0, 230.0, 265.0])
        .pace(200.0, 5000.0, 400.0)
        .bed_to(110),
    at("Qidi X-Plus 4", [305.0, 305.0, 280.0])
        .walls()
        .pace(250.0, 10000.0, 500.0)
        .bed_to(120),
    at("Voron 2.4, 350 mm", [350.0, 350.0, 330.0])
        .walls()
        .pace(200.0, 5000.0, 400.0)
        .bed_to(110),
];

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Material {
    pub name: &'static str,
    /// What it is, as printers and other slicers call it: "PLA".
    pub kind: &'static str,
    /// g/cm3
    pub density: f64,
    pub nozzle: u32,
    pub bed: u32,
    /// The coolest and hottest nozzle it is sold for.
    pub range: [u32; 2],
    /// The most that melts in a second, mm3.
    pub melt: f64,
    /// How much air it wants once past the first layers, percent.
    pub fan: u32,
    /// It lifts or cracks without warm air around it.
    pub warps: bool,
    pub own: bool,
}
#[allow(clippy::too_many_arguments)]
const fn stuff(
    name: &'static str,
    density: f64,
    nozzle: u32,
    bed: u32,
    range: [u32; 2],
    melt: f64,
    fan: u32,
    warps: bool,
) -> Material {
    Material {
        name,
        kind: name,
        density,
        nozzle,
        bed,
        range,
        melt,
        fan,
        warps,
        own: false,
    }
}

pub const MATERIALS: &[Material] = &[
    stuff("PLA", 1.24, 215, 60, [190, 230], 15.0, 100, false),
    stuff("PETG", 1.27, 240, 80, [220, 260], 12.0, 50, false),
    stuff("ABS", 1.04, 250, 100, [240, 280], 14.0, 0, true),
    stuff("TPU", 1.21, 228, 50, [200, 250], 4.0, 80, false),
    stuff("ASA", 1.07, 260, 100, [240, 280], 14.0, 15, true),
    stuff("PC", 1.20, 280, 110, [260, 290], 12.0, 15, true),
    stuff("PA", 1.14, 285, 100, [260, 300], 8.0, 15, true),
];

/// A printer of the person's own, as it is kept and as the window sends it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnMachine {
    pub name: String,
    pub bed: [f64; 3],
    pub closed: bool,
    pub bed_heat: u32,
    pub nozzle_heat: u32,
    pub nozzle: f64,
    pub speed: f64,
    pub accel: f64,
    pub travel: f64,
    pub retract: f64,
    pub firmware: String,
    pub tools: u32,
    pub start: String,
    pub end: String,
    /// Kept from a Bambu printer: another nozzle in the same machine.
    pub bambu: bool,
    pub avoid: [f64; 2],
}
impl Default for OwnMachine {
    fn default() -> Self {
        OwnMachine::of(&at("", [220.0, 220.0, 250.0]).marlin(0.8, 260))
    }
}
impl OwnMachine {
    pub fn of(m: &Machine) -> OwnMachine {
        OwnMachine {
            name: m.name.into(),
            bed: m.bed,
            closed: m.closed,
            bed_heat: m.bed_heat,
            nozzle_heat: m.nozzle_heat,
            nozzle: m.nozzle,
            speed: m.speed,
            accel: m.accel,
            travel: m.travel,
            retract: m.retract,
            firmware: m.firmware.into(),
            tools: m.tools,
            start: m.start.into(),
            end: m.end.into(),
            bambu: m.bambu,
            avoid: m.avoid,
        }
    }
    fn sound(&self) -> Result<(), String> {
        named(&self.name)?;
        let within = |what: &str, v: f64, lo: f64, hi: f64, unit: &str| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{what} has to be between {lo} and {hi} {unit}."))
            }
        };
        for (what, v) in ["The width", "The depth", "The height"]
            .iter()
            .zip(self.bed)
        {
            within(what, v, 30.0, 2000.0, "mm")?;
        }
        within("The nozzle", self.nozzle, 0.1, 2.0, "mm")?;
        within("The speed", self.speed, 5.0, 1000.0, "mm/s")?;
        within("The acceleration", self.accel, 50.0, 50000.0, "mm/s²")?;
        within("The travel speed", self.travel, 5.0, 2000.0, "mm/s")?;
        within("The pull back", self.retract, 0.0, 15.0, "mm")?;
        within(
            "The hottest nozzle",
            self.nozzle_heat as f64,
            150.0,
            500.0,
            "°",
        )?;
        within("The hottest bed", self.bed_heat as f64, 0.0, 200.0, "°")?;
        within("The number of filaments", self.tools as f64, 1.0, 16.0, "")?;
        within("The free corner", self.avoid[0], 0.0, self.bed[0], "mm")?;
        within("The free corner", self.avoid[1], 0.0, self.bed[1], "mm")
    }
    /// Kept for as long as the app runs: everything else hands these around
    /// as plain references, and a person makes a handful, not thousands.
    fn settle(&self) -> &'static Machine {
        Box::leak(Box::new(Machine {
            name: self.name.clone().leak(),
            bed: self.bed,
            bambu: self.bambu,
            avoid: self.avoid,
            closed: self.closed,
            bed_heat: self.bed_heat,
            nozzle_heat: self.nozzle_heat,
            nozzle: self.nozzle,
            speed: self.speed,
            accel: self.accel,
            travel: self.travel,
            retract: self.retract,
            firmware: match self.firmware.as_str() {
                "prusa" => "prusa",
                "klipper" => "klipper",
                _ => "marlin",
            },
            tools: self.tools,
            start: self.start.clone().leak(),
            end: self.end.clone().leak(),
            own: true,
        }))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnMaterial {
    pub name: String,
    pub kind: String,
    pub density: f64,
    pub nozzle: u32,
    pub bed: u32,
    pub range: [u32; 2],
    pub melt: f64,
    pub fan: u32,
    pub warps: bool,
}
impl Default for OwnMaterial {
    fn default() -> Self {
        OwnMaterial::of(&MATERIALS[0])
    }
}
impl OwnMaterial {
    pub fn of(m: &Material) -> OwnMaterial {
        OwnMaterial {
            name: m.name.into(),
            kind: m.kind.into(),
            density: m.density,
            nozzle: m.nozzle,
            bed: m.bed,
            range: m.range,
            melt: m.melt,
            fan: m.fan,
            warps: m.warps,
        }
    }
    fn sound(&self) -> Result<(), String> {
        named(&self.name)?;
        if self.kind.trim().is_empty() {
            return Err("Say what it is made of, such as PLA or PETG.".into());
        }
        if !(0.5..=10.0).contains(&self.density) {
            return Err("The density has to be between 0.5 and 10 g/cm³.".into());
        }
        if !(150..=500).contains(&self.nozzle) {
            return Err("The nozzle has to be between 150 and 500°.".into());
        }
        if self.bed > 200 {
            return Err("The bed cannot be over 200°.".into());
        }
        if !(0.2..=100.0).contains(&self.melt) {
            return Err("The melting speed has to be between 0.2 and 100 mm³ a second.".into());
        }
        Ok(())
    }
    fn settle(&self) -> &'static Material {
        let (lo, hi) = (
            self.range[0].min(self.nozzle),
            self.range[1].max(self.nozzle),
        );
        Box::leak(Box::new(Material {
            name: self.name.clone().leak(),
            kind: self.kind.trim().to_uppercase().leak(),
            density: self.density,
            nozzle: self.nozzle,
            bed: self.bed,
            range: [lo, hi],
            melt: self.melt,
            fan: self.fan.min(100),
            warps: self.warps,
            own: true,
        }))
    }
}

/// Slicer settings kept under a name.
#[derive(Clone, Serialize, Deserialize)]
pub struct Recipe {
    pub name: String,
    pub set: crate::slicer::Settings,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub printers: Vec<OwnMachine>,
    pub filaments: Vec<OwnMaterial>,
    pub recipes: Vec<Recipe>,
}

fn named(n: &str) -> Result<(), String> {
    match n.trim().chars().count() {
        0 => Err("Give it a name.".into()),
        1..=60 => Ok(()),
        _ => Err("That name is too long.".into()),
    }
}

/// The person's own ones, newest version of each only.
static KNOWN: RwLock<(Vec<&'static Machine>, Vec<&'static Material>)> =
    RwLock::new((Vec::new(), Vec::new()));

fn known<T>(f: impl FnOnce(&(Vec<&'static Machine>, Vec<&'static Material>)) -> T) -> T {
    f(&KNOWN.read().unwrap_or_else(|e| e.into_inner()))
}

pub fn machines() -> Vec<&'static Machine> {
    known(|k| MACHINES.iter().chain(k.0.iter().copied()).collect())
}
pub fn materials() -> Vec<&'static Material> {
    known(|k| MATERIALS.iter().chain(k.1.iter().copied()).collect())
}
pub fn machine(name: &str) -> &'static Machine {
    (machines().into_iter())
        .find(|m| m.name == name)
        .unwrap_or(&MACHINES[0])
}
pub fn material(name: &str) -> &'static Material {
    (materials().into_iter())
        .find(|m| m.name == name)
        .unwrap_or(&MATERIALS[0])
}

/// The bed of a Bambu printer by its model name. Ones not listed are taken as
/// the closest: the older P and X printers keep a corner free, the others not.
pub fn bambu(model: &str) -> &'static Machine {
    let full = format!("Bambu Lab {}", model.trim_start_matches("Bambu Lab "));
    let like = if model.starts_with(['P', 'X']) {
        "Bambu Lab X1 Carbon"
    } else {
        "Bambu Lab A1"
    };
    MACHINES
        .iter()
        .find(|m| m.name == full)
        .unwrap_or_else(|| machine(like))
}

/// The printer model a Bambu entry stands for, and so its own copies too.
pub fn bambu_model(m: &Machine) -> Option<&'static str> {
    MACHINES
        .iter()
        .filter(|b| b.bambu && (m.name == b.name || (m.own && m.bambu && m.bed == b.bed)))
        .max_by_key(|b| m.name.starts_with(b.name) as usize * b.name.len())
        .map(|b| b.name.trim_start_matches("Bambu Lab "))
}

fn file(dir: &Path) -> PathBuf {
    dir.join("print-profiles.json")
}

impl Own {
    /// What was kept, made known to the rest of the app. A damaged file is
    /// put aside, never written over.
    pub fn load(dir: &Path) -> Own {
        let f = file(dir);
        let own = match std::fs::read(&f) {
            Ok(b) => serde_json::from_slice::<Own>(&b).unwrap_or_else(|_| {
                let _ = std::fs::rename(&f, f.with_extension("damaged.json"));
                Own::default()
            }),
            Err(_) => Own::default(),
        };
        own.publish();
        own
    }
    fn publish(&self) {
        let mut k = KNOWN.write().unwrap_or_else(|e| e.into_inner());
        for m in self.printers.iter().filter(|m| m.sound().is_ok()) {
            let new = m.settle();
            k.0.retain(|x| x.name != new.name);
            k.0.push(new);
        }
        for m in self.filaments.iter().filter(|m| m.sound().is_ok()) {
            let new = m.settle();
            k.1.retain(|x| x.name != new.name);
            k.1.push(new);
        }
    }
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let b = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        crate::api::write(&file(dir), &b)
    }

    /// Keeps a printer. `was` is the name it had, when it is being changed.
    pub fn keep_printer(&mut self, mut m: OwnMachine, was: Option<&str>) -> Result<(), String> {
        m.name = m.name.trim().into();
        m.sound()?;
        if MACHINES.iter().any(|b| b.name == m.name) {
            return Err(format!(
                "\"{}\" comes with Tessel. Give yours another name.",
                m.name
            ));
        }
        if was != Some(&m.name) && self.printers.iter().any(|p| p.name == m.name) {
            return Err(format!("You already have a printer called \"{}\".", m.name));
        }
        if let Some(w) = was.filter(|w| *w != m.name) {
            self.drop_printer(w);
        }
        self.printers.retain(|p| p.name != m.name);
        self.printers.push(m);
        self.publish();
        Ok(())
    }
    pub fn keep_filament(&mut self, mut m: OwnMaterial, was: Option<&str>) -> Result<(), String> {
        m.name = m.name.trim().into();
        m.sound()?;
        if MATERIALS.iter().any(|b| b.name == m.name) {
            return Err(format!(
                "\"{}\" comes with Tessel. Give yours another name.",
                m.name
            ));
        }
        if was != Some(&m.name) && self.filaments.iter().any(|p| p.name == m.name) {
            return Err(format!(
                "You already have a filament called \"{}\".",
                m.name
            ));
        }
        if let Some(w) = was.filter(|w| *w != m.name) {
            self.drop_filament(w);
        }
        self.filaments.retain(|p| p.name != m.name);
        self.filaments.push(m);
        self.publish();
        Ok(())
    }
    pub fn keep_recipe(&mut self, mut r: Recipe) -> Result<(), String> {
        r.name = r.name.trim().into();
        named(&r.name)?;
        self.recipes.retain(|x| x.name != r.name);
        self.recipes.push(r);
        Ok(())
    }
    pub fn drop_printer(&mut self, name: &str) {
        self.printers.retain(|p| p.name != name);
        let mut k = KNOWN.write().unwrap_or_else(|e| e.into_inner());
        k.0.retain(|m| m.name != name);
    }
    pub fn drop_filament(&mut self, name: &str) {
        self.filaments.retain(|p| p.name != name);
        let mut k = KNOWN.write().unwrap_or_else(|e| e.into_inner());
        k.1.retain(|m| m.name != name);
    }
    /// A name nobody has yet: "PLA, mine", "PLA, mine 2".
    pub fn free_name(&self, like: &str) -> String {
        let taken = |n: &str| {
            machines().iter().any(|m| m.name == n)
                || materials().iter().any(|m| m.name == n)
                || self.recipes.iter().any(|r| r.name == n)
        };
        let like = like.trim();
        if !like.is_empty() && !taken(like) {
            return like.into();
        }
        (2..)
            .map(|i| format!("{like} {i}"))
            .find(|n| !taken(n))
            .unwrap_or_default()
    }
}
