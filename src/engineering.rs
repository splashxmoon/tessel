//! Engineering data: materials with their properties, and ISO 286 fits.
//!
//! Values are typical handbook figures (room temperature, as supplied). They
//! are for choosing and checking a design, not a substitute for the supplier's
//! data sheet.
//!
//! What heat and repeated loads do to a material is `None`, or an empty list,
//! where no source was found. Nothing is filled in from a similar material.
//! Where the figures come from:
//! - Inconel 718, aged: Special Metals bulletin SMC-045. Yield and tensile are
//!   the AMS 5662/5663 minimums; how strength falls with heat is its Table 19,
//!   one heat with another ageing; fatigue is bar in rotating bending (a
//!   large forging had 479 MPa).
//! - 6061 and its hot strength: EN 1999-1-2, as repeated in Gradevinar 72
//!   (2020) 3; hot stiffness of all aluminium: Metals 2017, 7, 126. 7075 hot:
//!   NASA CR-123772, a chart read by eye, for short heating only: held hot
//!   for long it falls to a quarter. 5052 hot: none found.
//! - Stainless hot: EN 1993-1-2 Annex C. 1018 hot: EN 1993-1-2 Table 3.1 for
//!   stiffness and Annex E for the 0.2 % proof strength. Those are for
//!   hot-rolled structural steel, and cold-drawn bar loses more once it is
//!   above some 400 C. 4140 hot: none found.
//! - Titanium: TIMET 6-4 data sheet; the stiffness is only known to 230 C.
//! - The rest at room temperature: suppliers' data sheets (Quickparts,
//!   Protolabs, AZoM, TIMET, Ensinger, Piedmont Plastics, Matmatch). Cast
//!   iron, POM and PEEK conductivity and heat capacity were only seen quoted.
//! - 2024-T3: Aluminum Association typicals. Copper: Aurubis and National
//!   Bronze, C11000 half hard, yield at 0.5 % stretch. AZ31B-H24: MIL-HDBK-5J,
//!   sheet, the least it must have. A36: AZoM and SSAB. S355: Ovako, up to
//!   16 mm. 17-4PH: MIL-HDBK-5J and Ulbrich. Zamak 3: a die caster's table.
//! - PA66 Zytel 101L, dry. PP, HDPE and PVC: Roechling. PMMA: Plexiglas GS.
//!   PTFE: Chemours' Teflon handbook, stiffness in bending.
//! - Filaments added with a make: Bambu Lab's sheets, printed solid, dried and
//!   annealed. Wood: USDA Wood Handbook, table 5-3a, at 12 % moisture; what it
//!   takes before it gives is crushing along the grain, and what it tears at
//!   is bending. Birch plywood: Riga Wood, 18 mm, along the face. MDF: Wood
//!   Handbook, table 12-1, in bending. G10: Acculam and Isola. Carbon fibre:
//!   Performance Composites, pressed before pulled.
//! - The spread of each figure, and its source, is in `materials/sheets.rs`.
//! - Fatigue strengths are for smooth, polished bars. For a real part divide
//!   by its surface, size and notches.

/// A material a part can be made of.
#[derive(Clone, Copy, Debug)]
pub struct Material {
    pub name: &'static str,
    /// Other names it is asked for by, lower case.
    pub also: &'static [&'static str],
    /// g/cm3.
    pub density: f64,
    /// Young's modulus, GPa.
    pub e_gpa: f64,
    /// Yield strength (0.2 % proof), MPa; for plastics the tensile strength.
    pub yield_mpa: f64,
    /// How it is usually made into parts.
    pub made: &'static str,
    /// Tensile strength, MPa: where it tears.
    pub ultimate_mpa: Option<f64>,
    pub heat: Heat,
    /// How it changes as it gets hot, coolest first. Empty if not known.
    pub hot: &'static [Hot],
    pub fatigue: Option<Fatigue>,
    /// "metal", "plastic", "filament", "wood" or "composite".
    pub kind: &'static str,
    /// How much it thins sideways when stretched (Poisson's ratio).
    pub poisson: Option<f64>,
    /// The share of its strength it keeps when pulled across its layers; 1
    /// for anything not built up in layers.
    pub across: f64,
    /// Why the strength tests cannot take it, when they cannot: they reckon
    /// with one stiffness and one strength, the same every way.
    pub unfit: Option<&'static str>,
}

/// How a material takes heat, at room temperature.
#[derive(Clone, Copy, Debug, Default)]
pub struct Heat {
    /// W/(m K).
    pub conductivity: Option<f64>,
    /// J/(kg K).
    pub capacity: Option<f64>,
    /// How much longer it gets for each degree, 1/K.
    pub expansion: Option<f64>,
}

/// A material at one temperature.
#[derive(Clone, Copy, Debug)]
pub struct Hot {
    pub celsius: f64,
    /// Young's modulus and yield strength as a share of those at 20 C.
    pub stiffness: f64,
    pub strength: f64,
    /// W/(m K).
    pub conductivity: Option<f64>,
    /// The mean for each degree from 20 C up to here, 1/K.
    pub expansion: Option<f64>,
}

/// The stress, to and fro about nothing, that a smooth bar takes so many
/// times.
#[derive(Clone, Copy, Debug)]
pub struct Fatigue {
    pub mpa: f64,
    pub cycles: f64,
}

const fn h(celsius: f64, stiffness: f64, strength: f64) -> Hot {
    Hot {
        celsius,
        stiffness,
        strength,
        conductivity: None,
        expansion: None,
    }
}

const fn w(celsius: f64, stiffness: f64, strength: f64, conductivity: f64, micro: f64) -> Hot {
    Hot {
        celsius,
        stiffness,
        strength,
        conductivity: Some(conductivity),
        expansion: Some(micro * 1e-6),
    }
}

const ALUMINIUM_6061: &[Hot] = &[
    h(20.0, 1.0, 1.0),
    h(100.0, 0.97, 0.95),
    h(150.0, 0.93, 0.91),
    h(200.0, 0.86, 0.79),
    h(250.0, 0.78, 0.55),
    h(300.0, 0.68, 0.31),
    h(350.0, 0.54, 0.10),
];
const ALUMINIUM_7075: &[Hot] = &[
    h(20.0, 1.0, 1.0),
    h(93.0, 0.97, 0.92),
    h(121.0, 0.95, 0.85),
    h(149.0, 0.93, 0.77),
    h(177.0, 0.89, 0.69),
    h(204.0, 0.85, 0.61),
];
const STAINLESS_304: &[Hot] = &[
    h(20.0, 1.0, 1.0),
    h(100.0, 0.96, 0.82),
    h(200.0, 0.92, 0.68),
    h(300.0, 0.88, 0.64),
    h(400.0, 0.84, 0.60),
    h(500.0, 0.80, 0.54),
    h(600.0, 0.76, 0.49),
    h(700.0, 0.71, 0.40),
    h(800.0, 0.63, 0.27),
];
const STAINLESS_316: &[Hot] = &[
    h(20.0, 1.0, 1.0),
    h(100.0, 0.96, 0.88),
    h(200.0, 0.92, 0.76),
    h(300.0, 0.88, 0.71),
    h(400.0, 0.84, 0.66),
    h(500.0, 0.80, 0.63),
    h(600.0, 0.76, 0.61),
    h(700.0, 0.71, 0.51),
    h(800.0, 0.63, 0.40),
];
const STEEL: &[Hot] = &[
    h(20.0, 1.0, 1.0),
    h(100.0, 1.0, 1.0),
    h(200.0, 0.90, 0.89),
    h(300.0, 0.80, 0.78),
    h(400.0, 0.70, 0.65),
    h(500.0, 0.60, 0.53),
    h(600.0, 0.31, 0.30),
    h(700.0, 0.13, 0.13),
    h(800.0, 0.09, 0.07),
];
const TITANIUM: &[Hot] = &[
    h(20.0, 1.0, 1.0),
    h(100.0, 0.96, 0.88),
    h(200.0, 0.91, 0.77),
    h(230.0, 0.90, 0.75),
];
const INCONEL: &[Hot] = &[
    w(21.0, 1.0, 1.0, 11.4, 13.2),
    w(100.0, 0.978, 0.988, 12.7, 13.2),
    w(200.0, 0.953, 0.974, 14.3, 13.5),
    w(300.0, 0.925, 0.959, 15.9, 13.9),
    w(400.0, 0.896, 0.938, 17.5, 14.2),
    w(500.0, 0.867, 0.916, 19.0, 14.5),
    w(600.0, 0.832, 0.881, 20.6, 14.9),
    w(700.0, 0.795, 0.829, 22.2, 15.5),
    w(760.0, 0.768, 0.712, 23.1, 16.0),
];

impl Material {
    /// Conductivity, W/(m K); heat capacity, J/(kg K); and expansion,
    /// millionths for each degree. Zero for one that is not known.
    const fn heats(mut self, conductivity: f64, capacity: f64, micro: f64) -> Material {
        if conductivity > 0.0 {
            self.heat.conductivity = Some(conductivity);
        }
        if capacity > 0.0 {
            self.heat.capacity = Some(capacity);
        }
        if micro > 0.0 {
            self.heat.expansion = Some(micro * 1e-6);
        }
        self
    }

    const fn tears(mut self, ultimate_mpa: f64) -> Material {
        self.ultimate_mpa = Some(ultimate_mpa);
        self
    }

    const fn hot(mut self, hot: &'static [Hot]) -> Material {
        self.hot = hot;
        self
    }

    const fn thins(mut self, poisson: f64) -> Material {
        self.poisson = Some(poisson);
        self
    }

    const fn plastic(mut self) -> Material {
        self.kind = "plastic";
        self
    }

    /// Laid down layer by layer. Makers' sheets and tests put the strength
    /// across the layers anywhere from a third to most of that along them;
    /// six tenths is taken.
    const fn filament(mut self) -> Material {
        self.kind = "filament";
        self.across = 0.6;
        self
    }

    const fn weaker_across(mut self, across: f64) -> Material {
        self.across = across;
        self
    }

    /// Moulded as well as printed: taken as a print, the weaker of the two.
    const fn layered(mut self) -> Material {
        self.across = 0.6;
        self
    }

    const fn unlike(mut self, kind: &'static str, why: &'static str) -> Material {
        self.kind = kind;
        self.unfit = Some(why);
        self
    }

    const fn tires(mut self, mpa: f64, cycles: f64) -> Material {
        self.fatigue = Some(Fatigue { mpa, cycles });
        self
    }
}

const fn m(
    name: &'static str,
    also: &'static [&'static str],
    density: f64,
    e_gpa: f64,
    yield_mpa: f64,
    made: &'static str,
) -> Material {
    Material {
        name,
        also,
        density,
        e_gpa,
        yield_mpa,
        made,
        ultimate_mpa: None,
        heat: Heat {
            conductivity: None,
            capacity: None,
            expansion: None,
        },
        hot: &[],
        fatigue: None,
        kind: "metal",
        poisson: None,
        across: 1.0,
        unfit: None,
    }
}

pub(crate) const WOOD: &str = "wood is many times stronger and stiffer along the grain than across it, and the tests take a part as the same every way";
pub(crate) const PLIES: &str = "it is made of layers and far weaker through them than along them, and the tests take a part as the same every way";
const RUBBER: &str = "it stretches like rubber, to many times its length, and the tests are for parts that hardly change shape";

pub const MATERIALS: &[Material] = &[
    m(
        "6061-T6 aluminium",
        &["6061", "6061-t6", "aluminium", "aluminum", "al"],
        2.70,
        68.9,
        276.0,
        "CNC machining, sheet, extrusion",
    )
    .heats(167.0, 896.0, 23.6)
    .tears(310.0)
    .hot(ALUMINIUM_6061)
    .tires(96.5, 5e8)
    .thins(0.33),
    m(
        "7075-T6 aluminium",
        &["7075", "7075-t6"],
        2.81,
        71.7,
        503.0,
        "CNC machining",
    )
    .heats(130.0, 960.0, 23.6)
    .tears(572.0)
    .hot(ALUMINIUM_7075)
    .tires(159.0, 5e8)
    .thins(0.33),
    m(
        "5052-H32 aluminium",
        &["5052", "5052-h32"],
        2.68,
        70.3,
        193.0,
        "sheet metal",
    )
    .heats(138.0, 880.0, 23.8)
    .tears(228.0)
    .tires(117.0, 5e8)
    .thins(0.33),
    m(
        "304 stainless steel",
        &["304", "stainless", "ss304", "a2"],
        8.00,
        193.0,
        215.0,
        "CNC machining, sheet",
    )
    .heats(16.2, 500.0, 17.3)
    .tears(505.0)
    .hot(STAINLESS_304)
    .thins(0.29),
    m(
        "316 stainless steel",
        &["316", "ss316", "a4"],
        8.00,
        193.0,
        205.0,
        "CNC machining, sheet",
    )
    .heats(16.3, 500.0, 16.0)
    .tears(550.0)
    .hot(STAINLESS_316)
    .thins(0.29),
    m(
        "1018 steel",
        &["1018", "mild steel", "steel", "s235"],
        7.87,
        205.0,
        370.0,
        "CNC machining, sheet, welding",
    )
    .heats(51.9, 486.0, 0.0)
    .tears(440.0)
    .hot(STEEL)
    .thins(0.29),
    m(
        "4140 steel",
        &["4140", "42crmo4"],
        7.85,
        205.0,
        655.0,
        "CNC machining, heat treated",
    )
    .heats(42.6, 473.0, 12.2)
    .tears(850.0)
    .thins(0.29),
    m(
        "Grey cast iron",
        &["cast iron", "gg25"],
        7.20,
        110.0,
        250.0,
        "casting",
    )
    .heats(50.0, 460.0, 10.5)
    .tears(250.0)
    .thins(0.26),
    m(
        "C360 brass",
        &["brass", "c360"],
        8.50,
        97.0,
        310.0,
        "CNC turning",
    )
    .heats(115.0, 380.0, 20.5)
    .tears(386.0)
    .thins(0.31),
    m(
        "Ti-6Al-4V titanium",
        &["titanium", "ti64", "ti-6al-4v"],
        4.43,
        114.0,
        880.0,
        "CNC machining, metal printing",
    )
    .heats(6.6, 580.0, 9.0)
    .tears(895.0)
    .hot(TITANIUM)
    .tires(430.0, 1e7)
    .thins(0.34),
    m(
        "Inconel 718 nickel alloy",
        &[
            "inconel",
            "inconel 718",
            "718",
            "in718",
            "nickel superalloy",
        ],
        8.22,
        200.0,
        1034.0,
        "forging, CNC machining, metal printing; aged",
    )
    .heats(11.4, 435.0, 13.2)
    .tears(1276.0)
    .hot(INCONEL)
    .tires(621.0, 1e8)
    .thins(0.29),
    m(
        "POM (Delrin)",
        &["pom", "delrin", "acetal"],
        1.41,
        3.1,
        65.0,
        "CNC machining, injection moulding",
    )
    .heats(0.39, 1400.0, 122.0)
    .tears(65.0)
    .thins(0.35)
    .plastic(),
    m(
        "Nylon PA6",
        &["pa6", "pa", "nylon"],
        1.14,
        2.8,
        70.0,
        "injection moulding, CNC machining",
    )
    .heats(0.0, 0.0, 81.0)
    .tears(70.0)
    .thins(0.39)
    .plastic(),
    m(
        "Nylon PA12",
        &["pa12", "sls nylon"],
        1.01,
        1.7,
        48.0,
        "SLS / MJF printing",
    )
    .tears(48.0)
    .thins(0.39)
    .plastic(),
    m(
        "Polycarbonate",
        &["pc"],
        1.20,
        2.4,
        62.0,
        "injection moulding",
    )
    .heats(0.0, 1120.0, 65.0)
    .tears(62.0)
    .thins(0.37)
    .plastic(),
    m(
        "ABS",
        &["abs"],
        1.05,
        2.2,
        40.0,
        "injection moulding, FDM printing",
    )
    .heats(0.17, 850.0, 90.0)
    .tears(40.0)
    .thins(0.35)
    .plastic()
    .layered(),
    m(
        "PEEK",
        &["peek"],
        1.30,
        3.6,
        95.0,
        "CNC machining, injection moulding",
    )
    .heats(0.27, 1100.0, 47.0)
    .tears(95.0)
    .thins(0.38)
    .plastic(),
    m("PLA", &["pla"], 1.24, 3.5, 50.0, "FDM printing")
        .heats(0.18, 0.0, 0.0)
        .tears(50.0)
        .thins(0.36)
        .filament(),
    m("PETG", &["petg"], 1.27, 2.1, 50.0, "FDM printing")
        .heats(0.20, 1070.0, 66.0)
        .tears(50.0)
        .thins(0.38)
        .filament(),
    m("ASA", &["asa"], 1.07, 2.0, 40.0, "FDM printing")
        .tears(40.0)
        .thins(0.35)
        .filament(),
    m(
        "2024-T3 aluminium",
        &["2024", "2024-t3"],
        2.78,
        73.1,
        345.0,
        "CNC machining, sheet",
    )
    .heats(121.0, 875.0, 23.2)
    .tears(483.0)
    .tires(138.0, 5e8)
    .thins(0.33),
    m(
        "A36 steel",
        &["a36", "structural steel"],
        7.85,
        200.0,
        250.0,
        "plate, sections, welding",
    )
    .tears(400.0)
    .thins(0.26),
    m(
        "S355 steel",
        &["s355", "s355jr", "s355j2"],
        7.8,
        210.0,
        355.0,
        "plate, sections, welding",
    )
    .heats(42.0, 470.0, 12.0)
    .tears(470.0)
    .thins(0.30),
    m(
        "17-4PH H900 stainless steel",
        &["17-4", "17-4ph", "17-4 ph", "1.4542"],
        7.81,
        196.5,
        1170.0,
        "CNC machining, metal printing; aged",
    )
    .heats(17.9, 460.0, 10.8)
    .tears(1310.0)
    .thins(0.27),
    m(
        "C110 copper",
        &["copper", "c110", "etp copper"],
        8.9,
        117.0,
        250.0,
        "CNC machining, sheet; half hard",
    )
    .heats(391.0, 394.0, 17.6)
    .tears(290.0)
    .tires(90.0, 1e8),
    m(
        "AZ31B magnesium",
        &["magnesium", "az31", "az31b"],
        1.77,
        44.8,
        200.0,
        "sheet, CNC machining",
    )
    .heats(76.0, 990.0, 25.0)
    .tears(269.0)
    .thins(0.35),
    m(
        "Zamak 3 zinc",
        &["zinc", "zamak", "zamak 3"],
        6.6,
        85.5,
        221.0,
        "die casting",
    )
    .heats(113.0, 419.0, 27.4)
    .tears(283.0)
    .thins(0.27),
    m(
        "Nylon PA66",
        &["pa66", "nylon 66"],
        1.14,
        3.1,
        82.0,
        "injection moulding, CNC machining",
    )
    .heats(0.24, 0.0, 100.0)
    .tears(82.0)
    .thins(0.37)
    .plastic(),
    m(
        "Polypropylene (PP)",
        &["pp", "polypropylene"],
        0.9,
        1.5,
        30.0,
        "injection moulding, sheet",
    )
    .heats(0.20, 1700.0, 150.0)
    .tears(30.0)
    .plastic(),
    m(
        "Polyethylene (HDPE)",
        &["hdpe", "pe-hd", "polyethylene"],
        0.95,
        1.0,
        25.0,
        "sheet, injection moulding",
    )
    .heats(0.40, 1900.0, 190.0)
    .tears(25.0)
    .plastic(),
    m(
        "Acrylic (PMMA)",
        &["pmma", "acrylic", "plexiglas", "perspex"],
        1.19,
        3.3,
        75.0,
        "laser cutting, sheet",
    )
    .heats(0.19, 1470.0, 70.0)
    .tears(75.0)
    .thins(0.37)
    .plastic(),
    m(
        "Rigid PVC",
        &["pvc", "pvc-u"],
        1.45,
        3.0,
        45.0,
        "sheet, pipe, CNC machining",
    )
    .heats(0.20, 0.0, 80.0)
    .tears(45.0)
    .plastic(),
    m(
        "PTFE (Teflon)",
        &["ptfe", "teflon"],
        2.16,
        0.5,
        9.0,
        "CNC machining",
    )
    .heats(0.25, 1400.0, 100.0)
    .tears(31.0)
    .thins(0.46)
    .plastic(),
    m(
        "PC filament",
        &["printed pc"],
        1.2,
        2.11,
        62.0,
        "FDM printing",
    )
    .tears(62.0)
    .filament(),
    m(
        "PLA-CF",
        &["pla cf", "pla-carbon"],
        1.22,
        2.79,
        38.0,
        "FDM printing",
    )
    .tears(38.0)
    .filament(),
    m("PETG-CF", &["petg cf"], 1.25, 2.46, 59.0, "FDM printing")
        .tears(59.0)
        .filament(),
    m(
        "PA6-CF",
        &["pa6 cf", "nylon-cf", "nylon cf"],
        1.09,
        4.43,
        102.0,
        "FDM printing",
    )
    .tears(102.0)
    .filament()
    .weaker_across(0.47),
    m("TPU 95A", &["tpu"], 1.22, 0.0098, 27.3, "FDM printing")
        .tears(27.3)
        .filament()
        .unlike("filament", RUBBER),
    m(
        "Eastern white pine",
        &["pine", "white pine"],
        0.39,
        8.5,
        33.1,
        "sawing, CNC routing",
    )
    .tears(59.0)
    .unlike("wood", WOOD),
    m(
        "Douglas fir",
        &["fir"],
        0.54,
        13.4,
        49.9,
        "sawing, CNC routing",
    )
    .tears(85.0)
    .unlike("wood", WOOD),
    m("Red oak", &["oak"], 0.71, 12.5, 46.6, "sawing, CNC routing")
        .tears(99.0)
        .unlike("wood", WOOD),
    m(
        "Birch plywood",
        &["plywood", "baltic birch"],
        0.71,
        8.99,
        40.8,
        "laser cutting, CNC routing",
    )
    .heats(0.17, 0.0, 0.0)
    .tears(77.7)
    .unlike("wood", PLIES),
    m(
        "MDF",
        &["mdf"],
        0.8,
        3.59,
        35.8,
        "laser cutting, CNC routing",
    )
    .tears(35.8)
    .unlike("wood", PLIES),
    m(
        "G10 / FR-4 glass epoxy",
        &["g10", "fr4", "fr-4", "garolite"],
        1.85,
        25.4,
        276.0,
        "sheet, CNC routing",
    )
    .heats(0.29, 0.0, 13.0)
    .tears(276.0)
    .unlike("composite", PLIES),
    m(
        "Carbon fibre, 0/90 cloth",
        &["carbon fibre", "carbon fiber", "cfrp"],
        1.6,
        70.0,
        570.0,
        "sheet, moulding",
    )
    .heats(0.0, 0.0, 2.1)
    .tears(600.0)
    .unlike("composite", PLIES),
    m(
        "Carbon fibre, all one way",
        &["ud carbon"],
        1.6,
        135.0,
        1200.0,
        "sheet, moulding",
    )
    .tears(1500.0)
    .unlike("composite", PLIES),
];

/// The material asked for by any of its names: one of those above, or one the
/// person added (`materials`).
pub fn material(name: &str) -> Option<&'static Material> {
    let listed = |name: &str| {
        let n = name.trim().to_lowercase();
        MATERIALS
            .iter()
            .find(|m| m.name.to_lowercase() == n || m.also.contains(&n.as_str()))
            .or_else(|| crate::materials::own(&n))
    };
    // A filament of the person's own is as strong as the plastic it is.
    listed(name).or_else(|| {
        let own = crate::print::materials();
        listed(own.iter().find(|m| m.own && m.name == name.trim())?.kind)
    })
}

/// The names of all of them, the person's own last.
pub fn names() -> Vec<&'static str> {
    let own = crate::materials::all_own();
    MATERIALS.iter().chain(own).map(|m| m.name).collect()
}

/// Where to look when a name is not in the list: the few most like it, by the
/// share of letter pairs they have in common, since all of them are too many
/// to read in an error.
pub fn meant(name: &str) -> String {
    let pairs = |s: &str| -> Vec<(char, char)> {
        let l: Vec<char> = s.to_lowercase().chars().collect();
        let l = l
            .windows(2)
            .filter(|w| w.iter().all(|c| c.is_alphanumeric()));
        l.map(|w| (w[0], w[1])).collect()
    };
    let asked = pairs(name);
    let like = |s: &str| {
        let p = pairs(s);
        let both = p.iter().filter(|x| asked.contains(x)).count();
        2.0 * both as f64 / (p.len() + asked.len()).max(1) as f64
    };
    let own = crate::materials::all_own();
    let mut near: Vec<(f64, &str)> = (MATERIALS.iter().chain(own))
        .map(|m| {
            let names = std::iter::once(&m.name).chain(m.also);
            (names.map(|n| like(n)).fold(0.0, f64::max), m.name)
        })
        .filter(|(l, _)| *l >= 0.4)
        .collect();
    near.sort_by(|a, b| b.0.total_cmp(&a.0));
    let near: Vec<&str> = near.iter().take(3).map(|n| n.1).collect();
    match &near[..] {
        [] => "The materials panel lists all there are.".into(),
        [one] => format!("Did you mean {one}?"),
        [rest @ .., last] => format!("Did you mean {} or {last}?", rest.join(", ")),
    }
}

// ---------------------------------------------------------------- ISO 286

/// Upper ends of the ISO 286 size ranges, mm.
const SIZES: [f64; 13] = [
    3.0, 6.0, 10.0, 18.0, 30.0, 50.0, 80.0, 120.0, 180.0, 250.0, 315.0, 400.0, 500.0,
];

/// Standard tolerance grades IT5 to IT11, µm, per size range.
const IT: [[f64; 13]; 7] = [
    [4., 5., 6., 8., 9., 11., 13., 15., 18., 20., 23., 25., 27.],
    [6., 8., 9., 11., 13., 16., 19., 22., 25., 29., 32., 36., 40.],
    [
        10., 12., 15., 18., 21., 25., 30., 35., 40., 46., 52., 57., 63.,
    ],
    [
        14., 18., 22., 27., 33., 39., 46., 54., 63., 72., 81., 89., 97.,
    ],
    [
        25., 30., 36., 43., 52., 62., 74., 87., 100., 115., 130., 140., 155.,
    ],
    [
        40., 48., 58., 70., 84., 100., 120., 140., 160., 185., 210., 230., 250.,
    ],
    [
        60., 75., 90., 110., 130., 160., 190., 220., 250., 290., 320., 360., 400.,
    ],
];

/// Shaft fundamental deviations, µm: the upper one (es) for d to h, the lower
/// one (ei) for k to p.
const SHAFT: [(char, [f64; 13]); 9] = [
    (
        'd',
        [
            -20., -30., -40., -50., -65., -80., -100., -120., -145., -170., -190., -210., -230.,
        ],
    ),
    (
        'e',
        [
            -14., -20., -25., -32., -40., -50., -60., -72., -85., -100., -110., -125., -135.,
        ],
    ),
    (
        'f',
        [
            -6., -10., -13., -16., -20., -25., -30., -36., -43., -50., -56., -62., -68.,
        ],
    ),
    (
        'g',
        [
            -2., -4., -5., -6., -7., -9., -10., -12., -14., -15., -17., -18., -20.,
        ],
    ),
    ('h', [0.; 13]),
    ('k', [0., 1., 1., 1., 2., 2., 2., 3., 3., 4., 4., 4., 5.]),
    (
        'm',
        [2., 4., 6., 7., 8., 9., 11., 13., 15., 17., 20., 21., 23.],
    ),
    (
        'n',
        [
            4., 8., 10., 12., 15., 17., 20., 23., 27., 31., 34., 37., 40.,
        ],
    ),
    (
        'p',
        [
            6., 12., 15., 18., 22., 26., 32., 37., 43., 50., 56., 62., 68.,
        ],
    ),
];

/// The limits of a tolerance zone such as "H7" (a hole) or "g6" (a shaft) on
/// a nominal size: (lowest, highest) deviation in mm.
pub fn zone(z: &str, size: f64) -> Result<(f64, f64), String> {
    let bad = || {
        format!(
            "\"{z}\" is not a tolerance zone Tessel knows: holes D E F G H JS with grades 5 to 11 (H7), shafts d e f g h js k m n p (g6)"
        )
    };
    if !(size > 0.0 && size <= 500.0) {
        return Err(format!(
            "ISO 286 fits here cover sizes up to 500 mm, not {size}"
        ));
    }
    let at = SIZES.iter().position(|&s| size <= s).unwrap_or(12);
    let split = z.find(|c: char| c.is_ascii_digit()).ok_or_else(bad)?;
    let (letters, grade) = z.split_at(split);
    let grade: usize = grade.parse().map_err(|_| bad())?;
    if !(5..=11).contains(&grade) {
        return Err(bad());
    }
    let it = IT[grade - 5][at];
    let hole = letters
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_uppercase());
    let um = match letters.to_lowercase().as_str() {
        "js" => (-it / 2.0, it / 2.0),
        l if l.len() == 1 => {
            let c = l.chars().next().unwrap_or(' ');
            let (_, dev) = SHAFT.iter().find(|(k, _)| *k == c).ok_or_else(bad)?;
            let d = dev[at];
            let k_out = c == 'k' && !(4..=7).contains(&grade);
            let shaft = if c <= 'h' {
                (d - it, d)
            } else if k_out {
                (0.0, it)
            } else {
                (d, d + it)
            };
            if hole {
                // Holes mirror shafts: only D to H are the simple rule.
                if c > 'h' {
                    return Err(bad());
                }
                (-shaft.1, -shaft.0)
            } else {
                shaft
            }
        }
        _ => return Err(bad()),
    };
    Ok((um.0 / 1000.0, um.1 / 1000.0))
}

/// A fit such as "H7/g6" on a nominal diameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// Smallest and largest hole, mm.
    pub hole: (f64, f64),
    /// Smallest and largest shaft, mm.
    pub shaft: (f64, f64),
    /// Least and most clearance, mm; below zero it is interference.
    pub clearance: (f64, f64),
}

impl Fit {
    pub fn kind(&self) -> &'static str {
        if self.clearance.0 >= 0.0 {
            "clearance"
        } else if self.clearance.1 <= 0.0 {
            "interference"
        } else {
            "transition"
        }
    }
}

pub fn fit(spec: &str, size: f64) -> Result<Fit, String> {
    let (h, s) = spec
        .split_once('/')
        .ok_or_else(|| format!("a fit is written hole/shaft, such as \"H7/g6\", not \"{spec}\""))?;
    let (hl, hh) = zone(h.trim(), size)?;
    let (sl, sh) = zone(s.trim(), size)?;
    if !h.trim().starts_with(|c: char| c.is_ascii_uppercase())
        || !s.trim().starts_with(|c: char| c.is_ascii_lowercase())
    {
        return Err(format!(
            "in \"{spec}\" the hole comes first in capitals and the shaft second in small letters, as in \"H7/g6\""
        ));
    }
    Ok(Fit {
        hole: (size + hl, size + hh),
        shaft: (size + sl, size + sh),
        clearance: (hl - sh, hh - sl),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    }

    #[test]
    fn fits_match_the_iso_tables() {
        // 25 mm H7/g6: hole +0 / +21 µm, shaft -7 / -20 µm.
        let f = fit("H7/g6", 25.0).unwrap();
        near(f.hole.0, 25.0);
        near(f.hole.1, 25.021);
        near(f.shaft.0, 24.980);
        near(f.shaft.1, 24.993);
        near(f.clearance.0, 0.007);
        near(f.clearance.1, 0.041);
        assert_eq!(f.kind(), "clearance");
        // 10 mm H7/p6 presses: shaft +15 / +24 µm against a hole of +0 / +15.
        let p = fit("H7/p6", 10.0).unwrap();
        near(p.shaft.0, 10.015);
        near(p.shaft.1, 10.024);
        assert_eq!(p.kind(), "interference");
        assert_eq!(fit("H7/k6", 40.0).unwrap().kind(), "transition");
        assert_eq!(zone("js6", 20.0).unwrap(), (-0.0065, 0.0065));
        assert!(
            fit("H7g6", 10.0).is_err() && fit("H7/g6", 600.0).is_err() && zone("x7", 10.0).is_err()
        );
    }

    #[test]
    fn materials_are_found_by_any_name() {
        assert_eq!(material("6061").unwrap().name, "6061-T6 aluminium");
        assert_eq!(material("Aluminum").unwrap().density, 2.70);
        assert_eq!(material("delrin").unwrap().name, "POM (Delrin)");
        assert!(material("unobtainium").is_none());
        assert!(meant("My S355 steel").starts_with("Did you mean S355 steel, "));
        assert!(meant("6061 T6").starts_with("Did you mean 6061-T6 aluminium"));
        assert!(meant("zzz").contains("materials panel"));
    }

    #[test]
    fn what_heat_does_is_in_order_or_missing() {
        for m in MATERIALS {
            assert!(m.hot.windows(2).all(|w| w[0].celsius < w[1].celsius
                && w[0].stiffness >= w[1].stiffness
                && w[0].strength >= w[1].strength));
            if let Some(first) = m.hot.first() {
                assert!(first.celsius <= 21.0 && first.stiffness == 1.0 && first.strength == 1.0);
            }
            assert!(
                m.ultimate_mpa.is_none_or(|u| u >= m.yield_mpa),
                "{}",
                m.name
            );
        }
        let inconel = material("Inconel 718").unwrap();
        assert_eq!(inconel.hot.last().unwrap().conductivity, Some(23.1));
        assert_eq!(inconel.fatigue.unwrap().mpa, 621.0);
        // No source, no figure.
        assert!(material("316").unwrap().fatigue.is_none());
        assert!(material("PLA").unwrap().heat.expansion.is_none());
    }
}
