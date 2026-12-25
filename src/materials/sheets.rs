//! What is known of each built-in material besides the figures the tests use:
//! the least and the most, by whom, how warm it may get and a rough price.
//!
//! Every figure was read in the source it names. Where only a least is known,
//! as in a standard, there is no most. What was not found is not here.

/// How far a figure spreads, and who says so.
pub struct Range {
    pub key: &'static str,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub source: &'static str,
}
impl Range {
    /// For a price or a temperature, which the tests do not use. A price that
    /// goes from 10 to 40 is more often near 20 than 25.
    pub fn typical(&self) -> Option<f64> {
        match (self.key, self.low, self.high) {
            ("price", Some(l), Some(h)) => Some(((l * h).sqrt() * 10.0).round() / 10.0),
            // One price only, or how warm it may get.
            ("price" | "most_c", low, _) => low,
            _ => None,
        }
    }
}
pub struct Sheet {
    pub name: &'static str,
    /// Where the figures without a spread are from.
    pub source: &'static str,
    pub note: &'static str,
    pub ranges: &'static [Range],
}
const fn r(key: &'static str, low: Option<f64>, high: Option<f64>, source: &'static str) -> Range {
    Range {
        key,
        low,
        high,
        source,
    }
}

pub const SHEETS: &[Sheet] = &[
    Sheet {
        name: "6061-T6 aluminium",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "",
        ranges: &[
            r(
                "yield_mpa",
                Some(241.0),
                None,
                "MIL-HDBK-5J, the least the standard lets it have, sheet",
            ),
            r(
                "ultimate_mpa",
                Some(290.0),
                None,
                "MIL-HDBK-5J, the least the standard lets it have, sheet",
            ),
            r(
                "price",
                Some(17.3),
                Some(34.5),
                "Speedy Metals, 1 in bar, 6 ft and 1 ft long, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "7075-T6 aluminium",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "",
        ranges: &[
            r(
                "yield_mpa",
                Some(434.0),
                None,
                "MIL-HDBK-5J, the least the standard lets it have, thinnest sheet",
            ),
            r(
                "ultimate_mpa",
                Some(510.0),
                None,
                "MIL-HDBK-5J, the least the standard lets it have, thinnest sheet",
            ),
            r(
                "price",
                Some(38.3),
                Some(76.7),
                "Speedy Metals, 1 in bar, 6 ft and 1 ft long, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "5052-H32 aluminium",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "",
        ranges: &[
            r(
                "yield_mpa",
                Some(152.0),
                None,
                "MIL-HDBK-5J, the least the standard lets it have",
            ),
            r(
                "ultimate_mpa",
                Some(214.0),
                None,
                "MIL-HDBK-5J, the least the standard lets it have",
            ),
            r(
                "price",
                Some(21.8),
                Some(29.1),
                "Speedy Metals, 1/8 in plate, 2 sq ft and 1 sq ft, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "2024-T3 aluminium",
        source: "Aluminum Association typicals, as repeated by suppliers",
        note: "",
        ranges: &[
            r(
                "yield_mpa",
                Some(290.0),
                None,
                "MIL-HDBK-5J, the least the standard lets it have, sheet",
            ),
            r(
                "ultimate_mpa",
                Some(434.0),
                None,
                "MIL-HDBK-5J, the least the standard lets it have, sheet",
            ),
            r(
                "price",
                Some(23.9),
                Some(47.8),
                "Speedy Metals, 1 in bar, 6 ft and 1 ft long, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "304 stainless steel",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "",
        ranges: &[
            r(
                "yield_mpa",
                Some(179.0),
                None,
                "MIL-HDBK-5J, the least the standard lets it have, annealed",
            ),
            r(
                "ultimate_mpa",
                Some(503.0),
                None,
                "MIL-HDBK-5J, the least the standard lets it have, annealed",
            ),
            r(
                "price",
                Some(17.0),
                Some(24.5),
                "Speedy Metals, 1 in bar, 6 ft and 1 ft long, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "316 stainless steel",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "",
        ranges: &[
            r(
                "yield_mpa",
                Some(179.0),
                None,
                "MIL-HDBK-5J, the least the standard lets it have, annealed",
            ),
            r(
                "ultimate_mpa",
                Some(503.0),
                None,
                "MIL-HDBK-5J, the least the standard lets it have, annealed",
            ),
            r(
                "price",
                Some(25.4),
                Some(36.7),
                "Speedy Metals, 1 in bar, 6 ft and 1 ft long, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "17-4PH H900 stainless steel",
        source: "MIL-HDBK-5J, and Ulbrich, 17-4 PH wire data sheet",
        note: "The strengths are the least the standard lets it have, so real ones are higher.",
        ranges: &[r(
            "price",
            Some(30.2),
            Some(43.7),
            "Speedy Metals, 1 in bar, 6 ft and 1 ft long, seen December 2026, before shipping. Ageing it costs extra",
        )],
    },
    Sheet {
        name: "1018 steel",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "Cold drawn. Hot rolled it gives much sooner, so ask the supplier which it is.",
        ranges: &[r(
            "price",
            Some(6.7),
            Some(8.3),
            "Speedy Metals, 1 in bar, 6 ft and 1 ft long, seen December 2026, before shipping",
        )],
    },
    Sheet {
        name: "A36 steel",
        source: "ASTM A36 as given by AZoM and SSAB",
        note: "The strength before it gives is the least the standard lets it have.",
        ranges: &[
            r(
                "ultimate_mpa",
                Some(400.0),
                Some(550.0),
                "ASTM A36 as given by SSAB",
            ),
            r(
                "price",
                Some(3.5),
                Some(6.5),
                "Speedy Metals, 1 in bar, 5 ft and 1 ft long, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "S355 steel",
        source: "Ovako, S355 data sheet",
        note: "The strengths are the least the standard lets it have, up to 16 mm thick.",
        ranges: &[
            r(
                "yield_mpa",
                Some(335.0),
                None,
                "Ovako, S355: from 40 to 63 mm thick",
            ),
            r(
                "ultimate_mpa",
                Some(470.0),
                Some(630.0),
                "Ovako, S355 data sheet",
            ),
            r(
                "conductivity",
                Some(40.0),
                Some(45.0),
                "Ovako, S355 data sheet",
            ),
            r(
                "capacity",
                Some(460.0),
                Some(480.0),
                "Ovako, S355 data sheet",
            ),
        ],
    },
    Sheet {
        name: "4140 steel",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "Heat treated. Its strength follows the treatment, so take the figure on the certificate.",
        ranges: &[r(
            "price",
            Some(11.0),
            Some(13.7),
            "Speedy Metals, 1 in bar, 6 ft and 1 ft long, seen December 2026, before shipping. Annealed: hardening costs extra",
        )],
    },
    Sheet {
        name: "Grey cast iron",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "It breaks without giving first, and is some three times stronger pressed than pulled.",
        ranges: &[r(
            "price",
            Some(4.4),
            Some(8.8),
            "Speedy Metals, 2 in bar, 6 ft and 1 ft long, seen December 2026, before shipping",
        )],
    },
    Sheet {
        name: "C360 brass",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "",
        ranges: &[r(
            "price",
            Some(33.1),
            Some(66.1),
            "Speedy Metals, 1 in bar, 6 ft and 1 ft long, seen December 2026, before shipping",
        )],
    },
    Sheet {
        name: "C110 copper",
        source: "Aurubis, C11000 data sheet",
        note: "Half hard. Soft copper gives far sooner.",
        ranges: &[
            r(
                "yield_mpa",
                Some(248.0),
                Some(255.0),
                "National Bronze and Aurubis, C11000 half hard, at 0.5 % stretch",
            ),
            r(
                "ultimate_mpa",
                Some(255.0),
                Some(317.0),
                "Aurubis, C11000 half hard",
            ),
            r(
                "fatigue_mpa",
                None,
                None,
                "National Bronze, C11000 half hard",
            ),
            r(
                "fatigue_cycles",
                None,
                None,
                "National Bronze, C11000 half hard",
            ),
            r(
                "price",
                Some(53.3),
                Some(106.6),
                "Speedy Metals, 1 in bar, 6 ft and 1 ft long, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "Ti-6Al-4V titanium",
        source: "TIMET 6-4 data sheet",
        note: "",
        ranges: &[
            r(
                "yield_mpa",
                Some(827.0),
                None,
                "MIL-HDBK-5J, the least the standard lets it have, annealed plate",
            ),
            r(
                "price",
                Some(149.0),
                Some(172.0),
                "RaceTech Titanium, 1/8 in sheet, 1 sq ft, seen December 2026; the page's weight and the worked out one differ",
            ),
        ],
    },
    Sheet {
        name: "Inconel 718 nickel alloy",
        source: "Special Metals bulletin SMC-045",
        note: "Yield and tensile are the least AMS 5662/5663 lets it have.",
        ranges: &[r(
            "price",
            Some(71.5),
            Some(82.9),
            "Online Metal Supply, thin sheet, seen December 2026, before shipping",
        )],
    },
    Sheet {
        name: "AZ31B magnesium",
        source: "MIL-HDBK-5J, H24 sheet",
        note: "The strengths are the least the standard lets it have. Its chips burn: take care when cutting it.",
        ranges: &[],
    },
    Sheet {
        name: "Zamak 3 zinc",
        source: "A die caster's table of zinc alloys",
        note: "It creeps under a steady load, more so when warm.",
        ranges: &[r(
            "price",
            Some(13.2),
            None,
            "RotoMetals, one ingot, seen December 2026, before shipping",
        )],
    },
    Sheet {
        name: "POM (Delrin)",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "",
        ranges: &[
            r(
                "most_c",
                Some(82.0),
                None,
                "Quadrant (Mitsubishi Chemical) application guide, in air for long, without load",
            ),
            r(
                "price",
                Some(26.8),
                Some(64.0),
                "Speedy Metals, 1 and 3 in bar, 6 ft and 1 ft long, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "Nylon PA6",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "Dry. It takes up water from the air, and is then softer and weaker, and larger.",
        ranges: &[],
    },
    Sheet {
        name: "Nylon PA66",
        source: "DuPont, Zytel 101L data sheet",
        note: "Dry. It takes up water from the air, and is then softer and weaker, and larger.",
        ranges: &[
            r(
                "most_c",
                Some(99.0),
                None,
                "Quadrant (Mitsubishi Chemical) application guide, in air for long, without load",
            ),
            r(
                "expansion",
                Some(100.0),
                Some(110.0),
                "DuPont, Zytel 101L data sheet",
            ),
            r(
                "price",
                Some(31.9),
                Some(63.8),
                "Speedy Metals, 3 in bar, 6 ft and 1 ft long, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "Nylon PA12",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "",
        ranges: &[],
    },
    Sheet {
        name: "Polycarbonate",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "Solvents and strong cleaners crack it.",
        ranges: &[
            r(
                "most_c",
                Some(121.0),
                None,
                "Quadrant (Mitsubishi Chemical) application guide, in air for long, without load",
            ),
            r(
                "price",
                Some(15.6),
                Some(19.8),
                "ePlastics, sheet, large and small, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "ABS",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "Taken as a print. The strength across the layers is a guess at six tenths; Bambu Lab measured eight.",
        ranges: &[
            r(
                "yield_mpa",
                Some(40.0),
                Some(42.0),
                "Bambu Lab, ABS data sheet, printed solid, dried and annealed",
            ),
            r(
                "most_c",
                Some(87.0),
                None,
                "Bambu Lab, ABS data sheet: it bends under a light load (0.45 MPa) from here",
            ),
            r(
                "price",
                Some(12.0),
                Some(30.0),
                "QIDI and Snapmaker price guides, 1 kg spools, 2026",
            ),
        ],
    },
    Sheet {
        name: "PEEK",
        source: "Suppliers' data sheets (Quickparts, Protolabs, AZoM, TIMET, Ensinger, Matmatch)",
        note: "",
        ranges: &[
            r(
                "most_c",
                Some(249.0),
                None,
                "Quadrant (Mitsubishi Chemical) application guide, in air for long, without load",
            ),
            r(
                "price",
                Some(194.0),
                Some(222.0),
                "ePlastics, sheet, large and small, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "Polypropylene (PP)",
        source: "Roechling, Polystone P homopolymer data sheet",
        note: "It creeps under a steady load.",
        ranges: &[
            r(
                "most_c",
                Some(100.0),
                None,
                "Roechling, Polystone P homopolymer data sheet",
            ),
            r(
                "expansion",
                Some(120.0),
                Some(190.0),
                "Roechling, Polystone P homopolymer data sheet",
            ),
            r(
                "price",
                Some(10.0),
                Some(12.7),
                "ePlastics, sheet, large and small, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "Polyethylene (HDPE)",
        source: "Roechling, Polystone G black data sheet",
        note: "It creeps under a steady load.",
        ranges: &[
            r(
                "most_c",
                Some(80.0),
                None,
                "Roechling, Polystone G black data sheet",
            ),
            r(
                "expansion",
                Some(150.0),
                Some(230.0),
                "Roechling, Polystone G black data sheet",
            ),
            r(
                "price",
                Some(11.3),
                Some(11.4),
                "ePlastics, sheet, large and small, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "Acrylic (PMMA)",
        source: "Plexiglas GS and Perspex cast sheet",
        note: "It breaks without giving first. The strength is where it tears.",
        ranges: &[
            r(
                "ultimate_mpa",
                Some(75.0),
                Some(80.0),
                "Perspex and Plexiglas GS, cast sheet",
            ),
            r(
                "yield_mpa",
                Some(75.0),
                Some(80.0),
                "Perspex and Plexiglas GS, cast sheet: where it tears",
            ),
            r(
                "expansion",
                Some(70.0),
                Some(77.0),
                "Plexiglas GS and Perspex cast sheet",
            ),
            r(
                "most_c",
                Some(80.0),
                None,
                "Plexiglas GS technical information",
            ),
            r(
                "price",
                Some(17.2),
                Some(81.0),
                "ePlastics, sheet, large and small, seen December 2026, before shipping. The dearest is a very small piece",
            ),
        ],
    },
    Sheet {
        name: "Rigid PVC",
        source: "Roechling, Trovidur PVC-U data sheet",
        note: "",
        ranges: &[
            r(
                "most_c",
                Some(60.0),
                None,
                "Roechling, Trovidur PVC-U data sheet",
            ),
            r(
                "price",
                Some(8.4),
                Some(11.0),
                "ePlastics, sheet, large and small, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "PTFE (Teflon)",
        source: "Chemours, Teflon PTFE Properties Handbook",
        note: "It creeps even at room temperature, so it does not keep a clamp tight.",
        ranges: &[
            r(
                "e_gpa",
                Some(0.345),
                Some(0.62),
                "Chemours, Teflon handbook, in bending",
            ),
            r(
                "ultimate_mpa",
                Some(20.7),
                None,
                "Chemours, Teflon handbook, the least for fine powder",
            ),
            r("most_c", Some(260.0), None, "Chemours, Teflon handbook"),
            r(
                "price",
                Some(62.3),
                Some(67.4),
                "ePlastics, sheet, large and small, seen December 2026, before shipping",
            ),
        ],
    },
    Sheet {
        name: "PLA",
        source: "Suppliers' data sheets",
        note: "Makes differ a lot. Bambu Lab measured 39 MPa and 2.7 GPa for its PLA Basic. It softens in a warm car.",
        ranges: &[
            r(
                "yield_mpa",
                Some(37.0),
                None,
                "Bambu Lab, PLA Basic data sheet, printed solid, dried and annealed",
            ),
            r(
                "e_gpa",
                Some(2.55),
                None,
                "Bambu Lab, PLA Basic data sheet, printed solid, dried and annealed",
            ),
            r(
                "most_c",
                Some(57.0),
                None,
                "Bambu Lab, PLA Basic data sheet: it bends under a light load (0.45 MPa) from here",
            ),
            r(
                "price",
                Some(11.0),
                Some(25.0),
                "QIDI and Snapmaker price guides, 1 kg spools, 2026",
            ),
        ],
    },
    Sheet {
        name: "PETG",
        source: "Suppliers' data sheets",
        note: "Makes differ a lot. Bambu Lab measured 34 MPa for its PETG HF.",
        ranges: &[
            r(
                "yield_mpa",
                Some(30.0),
                None,
                "Bambu Lab, PETG HF data sheet, printed solid, dried and annealed",
            ),
            r(
                "e_gpa",
                Some(1.62),
                None,
                "Bambu Lab, PETG HF data sheet, printed solid, dried and annealed",
            ),
            r(
                "most_c",
                Some(69.0),
                None,
                "Bambu Lab, PETG HF data sheet: it bends under a light load (0.45 MPa) from here",
            ),
            r(
                "price",
                Some(12.0),
                Some(26.0),
                "QIDI and Snapmaker price guides, 1 kg spools, 2026",
            ),
        ],
    },
    Sheet {
        name: "ASA",
        source: "Suppliers' data sheets",
        note: "Stands sunlight, unlike ABS.",
        ranges: &[
            r(
                "yield_mpa",
                None,
                Some(57.0),
                "Bambu Lab, ASA data sheet, printed solid, dried and annealed",
            ),
            r(
                "e_gpa",
                None,
                Some(2.72),
                "Bambu Lab, ASA data sheet, printed solid, dried and annealed",
            ),
            r(
                "most_c",
                Some(100.0),
                None,
                "Bambu Lab, ASA data sheet: it bends under a light load (0.45 MPa) from here",
            ),
            r(
                "price",
                Some(16.0),
                Some(45.0),
                "QIDI and Snapmaker price guides, 1 kg spools, 2026",
            ),
        ],
    },
    Sheet {
        name: "PC filament",
        source: "Bambu Lab, PC data sheet, printed solid, dried and annealed",
        note: "Prints well only in a warm, closed printer.",
        ranges: &[
            r(
                "yield_mpa",
                Some(60.0),
                Some(64.0),
                "Bambu Lab, PC data sheet, printed solid, dried and annealed",
            ),
            r(
                "e_gpa",
                Some(2.07),
                Some(2.15),
                "Bambu Lab, PC data sheet, printed solid, dried and annealed",
            ),
            r(
                "most_c",
                Some(112.0),
                None,
                "Bambu Lab, PC data sheet: it bends under a light load (0.45 MPa) from here",
            ),
            r(
                "price",
                Some(25.0),
                Some(150.0),
                "Engineering filament, QIDI price guide, 1 kg spools, 2026",
            ),
        ],
    },
    Sheet {
        name: "PLA-CF",
        source: "Bambu Lab, PLA-CF data sheet, printed solid, dried and annealed",
        note: "The fibres wear a brass nozzle out. They lie along the lines, so it is weaker across them.",
        ranges: &[
            r(
                "yield_mpa",
                Some(34.0),
                Some(42.0),
                "Bambu Lab, PLA-CF data sheet, printed solid, dried and annealed",
            ),
            r(
                "e_gpa",
                Some(2.67),
                Some(2.91),
                "Bambu Lab, PLA-CF data sheet, printed solid, dried and annealed",
            ),
            r(
                "most_c",
                Some(55.0),
                None,
                "Bambu Lab, PLA-CF data sheet: it bends under a light load (0.45 MPa) from here",
            ),
            r(
                "price",
                Some(25.0),
                Some(150.0),
                "Reinforced filament, QIDI price guide, 1 kg spools, 2026",
            ),
        ],
    },
    Sheet {
        name: "PETG-CF",
        source: "Bambu Lab, PETG-CF data sheet, printed solid, dried and annealed",
        note: "The fibres wear a brass nozzle out. They lie along the lines, so it is weaker across them.",
        ranges: &[
            r(
                "yield_mpa",
                Some(55.0),
                Some(63.0),
                "Bambu Lab, PETG-CF data sheet, printed solid, dried and annealed",
            ),
            r(
                "e_gpa",
                Some(2.23),
                Some(2.69),
                "Bambu Lab, PETG-CF data sheet, printed solid, dried and annealed",
            ),
            r(
                "most_c",
                Some(74.0),
                None,
                "Bambu Lab, PETG-CF data sheet: it bends under a light load (0.45 MPa) from here",
            ),
            r(
                "price",
                Some(25.0),
                Some(150.0),
                "Reinforced filament, QIDI price guide, 1 kg spools, 2026",
            ),
        ],
    },
    Sheet {
        name: "PA6-CF",
        source: "Bambu Lab, PA6-CF data sheet, printed solid, dried and annealed",
        note: "Dry. It takes up water from the air, and is then softer and weaker. The fibres wear a brass nozzle out.",
        ranges: &[
            r(
                "yield_mpa",
                Some(95.0),
                Some(109.0),
                "Bambu Lab, PA6-CF data sheet, printed solid, dried and annealed",
            ),
            r(
                "e_gpa",
                Some(4.12),
                Some(4.74),
                "Bambu Lab, PA6-CF data sheet, printed solid, dried and annealed",
            ),
            r(
                "most_c",
                Some(186.0),
                None,
                "Bambu Lab, PA6-CF data sheet: it bends under a light load (0.45 MPa) from here",
            ),
            r(
                "across",
                None,
                None,
                "Bambu Lab, PA6-CF data sheet, printed solid, dried and annealed",
            ),
            r(
                "price",
                Some(25.0),
                Some(150.0),
                "Reinforced filament, QIDI price guide, 1 kg spools, 2026",
            ),
        ],
    },
    Sheet {
        name: "TPU 95A",
        source: "Bambu Lab, TPU 95A HF data sheet, printed solid, dried and annealed",
        note: "Stretches many times its length before it tears.",
        ranges: &[
            r(
                "yield_mpa",
                Some(26.5),
                Some(28.1),
                "Bambu Lab, TPU 95A HF data sheet, printed solid, dried and annealed: where it tears",
            ),
            r(
                "e_gpa",
                Some(0.0091),
                Some(0.0105),
                "Bambu Lab, TPU 95A HF data sheet, printed solid, dried and annealed",
            ),
            r(
                "price",
                Some(18.0),
                Some(50.0),
                "QIDI and Snapmaker price guides, 1 kg spools, 2026",
            ),
        ],
    },
    Sheet {
        name: "Eastern white pine",
        source: "Worked out from its specific gravity in the USDA Wood Handbook, table 5-3a",
        note: "Along the grain; across it a tenth or less. What it takes before it gives is crushing, and what it tears at is bending. Knots and wet wood take away much of it.",
        ranges: &[
            r(
                "density",
                Some(0.35),
                Some(0.43),
                "Worked out from its specific gravity in the USDA Wood Handbook, table 5-3a",
            ),
            r(
                "e_gpa",
                Some(6.6),
                Some(10.4),
                "USDA Wood Handbook GTR-282, table 5-3a at 12 % moisture; spread from table 5-6, two thirds of pieces",
            ),
            r(
                "yield_mpa",
                Some(27.1),
                Some(39.1),
                "USDA Wood Handbook GTR-282, table 5-3a at 12 % moisture; spread from table 5-6, two thirds of pieces",
            ),
            r(
                "ultimate_mpa",
                Some(49.6),
                Some(68.4),
                "USDA Wood Handbook GTR-282, table 5-3a at 12 % moisture; spread from table 5-6, two thirds of pieces",
            ),
        ],
    },
    Sheet {
        name: "Douglas fir",
        source: "Worked out from its specific gravity in the USDA Wood Handbook, table 5-3a",
        note: "Along the grain; across it a tenth or less. What it takes before it gives is crushing, and what it tears at is bending. Knots and wet wood take away much of it.",
        ranges: &[
            r(
                "density",
                Some(0.49),
                Some(0.59),
                "Worked out from its specific gravity in the USDA Wood Handbook, table 5-3a",
            ),
            r(
                "e_gpa",
                Some(10.5),
                Some(16.3),
                "USDA Wood Handbook GTR-282, table 5-3a at 12 % moisture; spread from table 5-6, two thirds of pieces",
            ),
            r(
                "yield_mpa",
                Some(40.9),
                Some(58.9),
                "USDA Wood Handbook GTR-282, table 5-3a at 12 % moisture; spread from table 5-6, two thirds of pieces",
            ),
            r(
                "ultimate_mpa",
                Some(71.4),
                Some(98.6),
                "USDA Wood Handbook GTR-282, table 5-3a at 12 % moisture; spread from table 5-6, two thirds of pieces",
            ),
            r(
                "price",
                Some(6.5),
                Some(10.2),
                "Twin Creeks, clear trim boards, seen December 2026. Framing timber is cheaper",
            ),
        ],
    },
    Sheet {
        name: "Red oak",
        source: "Worked out from its specific gravity in the USDA Wood Handbook, table 5-3a",
        note: "Along the grain; across it a tenth or less. What it takes before it gives is crushing, and what it tears at is bending. Knots and wet wood take away much of it.",
        ranges: &[
            r(
                "density",
                Some(0.64),
                Some(0.78),
                "Worked out from its specific gravity in the USDA Wood Handbook, table 5-3a",
            ),
            r(
                "e_gpa",
                Some(9.8),
                Some(15.2),
                "USDA Wood Handbook GTR-282, table 5-3a at 12 % moisture; spread from table 5-6, two thirds of pieces",
            ),
            r(
                "yield_mpa",
                Some(38.2),
                Some(55.0),
                "USDA Wood Handbook GTR-282, table 5-3a at 12 % moisture; spread from table 5-6, two thirds of pieces",
            ),
            r(
                "ultimate_mpa",
                Some(83.2),
                Some(114.8),
                "USDA Wood Handbook GTR-282, table 5-3a at 12 % moisture; spread from table 5-6, two thirds of pieces",
            ),
            r(
                "price",
                Some(5.6),
                Some(14.1),
                "Woodworkers Source, white oak, 1 and 3 in thick, seen December 2026",
            ),
        ],
    },
    Sheet {
        name: "Birch plywood",
        source: "Riga Wood Plywood Handbook, 18 mm birch",
        note: "Along the face; across it about an eighth less. What it gives at is pulling, and what it tears at is bending.",
        ranges: &[
            r(
                "density",
                Some(0.67),
                Some(0.76),
                "Riga Wood Plywood Handbook, 18 mm birch",
            ),
            r(
                "e_gpa",
                Some(7.42),
                None,
                "Riga Wood Plywood Handbook, 18 mm birch, the lowest twentieth",
            ),
            r(
                "yield_mpa",
                Some(37.2),
                None,
                "Riga Wood Plywood Handbook, 18 mm birch, across the face",
            ),
            r(
                "ultimate_mpa",
                Some(61.7),
                None,
                "Riga Wood Plywood Handbook, 18 mm birch, the lowest twentieth",
            ),
            r(
                "price",
                Some(2.3),
                None,
                "Woodworkers Source, seen December 2026, before shipping, 3/4 in with birch faces, one sheet. Baltic birch costs more",
            ),
        ],
    },
    Sheet {
        name: "MDF",
        source: "USDA Wood Handbook, table 12-1, eight mills",
        note: "In bending, where it breaks without giving first. Pulled apart through its thickness it takes 1 to 2 MPa. It swells when wet.",
        ranges: &[
            r(
                "density",
                Some(0.71),
                Some(0.95),
                "USDA Wood Handbook, table 12-1, eight mills",
            ),
            r(
                "e_gpa",
                Some(2.98),
                Some(4.38),
                "USDA Wood Handbook, table 12-1, eight mills",
            ),
            r(
                "yield_mpa",
                Some(23.2),
                Some(39.3),
                "USDA Wood Handbook, table 12-1, eight mills",
            ),
            r(
                "ultimate_mpa",
                Some(23.2),
                Some(39.3),
                "USDA Wood Handbook, table 12-1, eight mills",
            ),
            r(
                "price",
                Some(2.0),
                None,
                "Woodworkers Source, seen December 2026, before shipping, 3/4 in light MDF, one sheet",
            ),
        ],
    },
    Sheet {
        name: "G10 / FR-4 glass epoxy",
        source: "Acculam, G10/FR4 data sheet; stiffness and heat from Isola FR406, second hand",
        note: "Along the sheet. It breaks without giving first, and its dust is bad for the lungs.",
        ranges: &[
            r(
                "e_gpa",
                Some(21.5),
                None,
                "Isola FR406, across the sheet, second hand",
            ),
            r(
                "yield_mpa",
                Some(241.0),
                None,
                "Acculam, G10/FR4, across the sheet",
            ),
            r(
                "ultimate_mpa",
                Some(241.0),
                None,
                "Acculam, G10/FR4, across the sheet",
            ),
            r(
                "conductivity",
                Some(0.29),
                Some(0.34),
                "Isola FR406, through the sheet, second hand",
            ),
            r(
                "price",
                Some(56.0),
                Some(56.5),
                "Rock West Composites, 1 sq ft sheets, seen December 2026",
            ),
        ],
    },
    Sheet {
        name: "Carbon fibre, 0/90 cloth",
        source: "Performance Composites, table of carbon fibre, 50 % fibre",
        note: "Along either set of fibres; at 45° to them it is many times softer. It breaks without giving first. What it takes pressed stands before what it takes pulled.",
        ranges: &[r(
            "price",
            Some(172.0),
            Some(206.0),
            "DragonPlate, economy plate, 1 and 2 sq ft, seen December 2026",
        )],
    },
    Sheet {
        name: "Carbon fibre, all one way",
        source: "Performance Composites, table of carbon fibre, 60 % fibre",
        note: "Along the fibres only. Across them it is 10 GPa stiff and tears at 50 MPa. What it takes pressed stands before what it takes pulled.",
        ranges: &[r(
            "ultimate_mpa",
            Some(1500.0),
            Some(1860.0),
            "Performance Composites, table of carbon fibre, 60 % fibre, and Toray T300",
        )],
    },
];
