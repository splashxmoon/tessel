//! The sizes of bought parts, in millimetres, each family with where its
//! numbers come from. What a standard leaves to the maker, or what makers do
//! not agree on, is said in `rough` and shown as approximate.
use super::{Family, Fits, Make};

/// Screw lengths of ISO 888.
const LONG: &[f64] = &[
    3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 55.0,
    60.0, 65.0, 70.0, 80.0, 90.0, 100.0, 110.0, 120.0, 130.0, 140.0, 150.0, 160.0, 180.0, 200.0,
];
/// Inch screw lengths, in inches.
const INCHES: &[f64] = &[
    0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.0, 3.5, 4.0,
];
const PINS: &[f64] = &[
    4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 30.0, 32.0, 35.0, 40.0,
    45.0, 50.0, 60.0,
];
const CUT: &[f64] = &[
    50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0, 450.0, 500.0, 600.0, 800.0, 1000.0,
];
const NO: &[f64] = &[];
const STEEL: &str = "1018 steel";
const HARD: &str = "4140 steel";

/// The columns every screw starts with; `shortest` and `longest` are lengths.
const HEAD: &[&str] = &[
    "thread",
    "pitch",
    "head",
    "head height",
    "key",
    "shortest",
    "longest",
];
const ANY_LENGTH: &str = "The lengths offered are the usual ones; suppliers stock others";

#[rustfmt::skip]
pub const FAMILIES: &[Family] = &[
    // ---------------------------------------------------------------- Screws
    Family { id: "ISO 4762", name: "Socket head screw", group: "Screws", words: "cap allen hex socket shcs din 912 bolt", source: "ISO 4762", cols: HEAD, rows: &[
        ("M1.6", &[1.6, 0.35, 3.0, 1.6, 1.5, 3.0, 16.0]), ("M2", &[2.0, 0.4, 3.8, 2.0, 1.5, 3.0, 20.0]), ("M2.5", &[2.5, 0.45, 4.5, 2.5, 2.0, 4.0, 25.0]),
        ("M3", &[3.0, 0.5, 5.5, 3.0, 2.5, 5.0, 30.0]), ("M4", &[4.0, 0.7, 7.0, 4.0, 3.0, 6.0, 40.0]), ("M5", &[5.0, 0.8, 8.5, 5.0, 4.0, 8.0, 50.0]),
        ("M6", &[6.0, 1.0, 10.0, 6.0, 5.0, 10.0, 60.0]), ("M8", &[8.0, 1.25, 13.0, 8.0, 6.0, 12.0, 80.0]), ("M10", &[10.0, 1.5, 16.0, 10.0, 8.0, 16.0, 100.0]),
        ("M12", &[12.0, 1.75, 18.0, 12.0, 10.0, 20.0, 120.0]), ("M16", &[16.0, 2.0, 24.0, 16.0, 14.0, 25.0, 160.0]), ("M20", &[20.0, 2.5, 30.0, 20.0, 17.0, 30.0, 200.0]),
    ], lengths: LONG, stuff: HARD, rough: "", make: Make::Socket, fits: Fits::Screw },
    Family { id: "ISO 7380-1", name: "Button head screw", group: "Screws", words: "round low allen hex socket bhcs bolt", source: "ISO 7380-1", cols: HEAD, rows: &[
        ("M3", &[3.0, 0.5, 5.7, 1.65, 2.0, 5.0, 30.0]), ("M4", &[4.0, 0.7, 7.6, 2.2, 2.5, 6.0, 40.0]), ("M5", &[5.0, 0.8, 9.5, 2.75, 3.0, 8.0, 50.0]),
        ("M6", &[6.0, 1.0, 10.5, 3.3, 4.0, 10.0, 60.0]), ("M8", &[8.0, 1.25, 14.0, 4.4, 5.0, 12.0, 80.0]), ("M10", &[10.0, 1.5, 17.5, 5.5, 6.0, 16.0, 90.0]),
        ("M12", &[12.0, 1.75, 21.0, 6.6, 8.0, 20.0, 90.0]), ("M16", &[16.0, 2.0, 28.0, 8.8, 10.0, 25.0, 90.0]),
    ], lengths: LONG, stuff: HARD, rough: ANY_LENGTH, make: Make::Button, fits: Fits::Screw },
    Family { id: "ISO 10642", name: "Countersunk screw", group: "Screws", words: "flat head allen hex socket fhcs din 7991 bolt", source: "ISO 10642, heads to their sharp edge", cols: HEAD, rows: &[
        ("M3", &[3.0, 0.5, 6.72, 1.86, 2.0, 8.0, 30.0]), ("M4", &[4.0, 0.7, 8.96, 2.48, 2.5, 8.0, 40.0]), ("M5", &[5.0, 0.8, 11.2, 3.1, 3.0, 8.0, 50.0]),
        ("M6", &[6.0, 1.0, 13.44, 3.72, 4.0, 8.0, 60.0]), ("M8", &[8.0, 1.25, 17.92, 4.96, 5.0, 10.0, 80.0]), ("M10", &[10.0, 1.5, 22.4, 6.2, 6.0, 12.0, 100.0]),
        ("M12", &[12.0, 1.75, 26.88, 7.44, 8.0, 20.0, 100.0]), ("M16", &[16.0, 2.0, 33.6, 8.8, 10.0, 30.0, 100.0]),
    ], lengths: LONG, stuff: HARD, rough: "", make: Make::Sunk, fits: Fits::Screw },
    Family { id: "ISO 4017", name: "Hex head screw", group: "Screws", words: "hexagon bolt spanner wrench din 933", source: "ISO 4017", cols: HEAD, rows: &[
        ("M3", &[3.0, 0.5, 5.5, 2.0, 5.5, 6.0, 30.0]), ("M4", &[4.0, 0.7, 7.0, 2.8, 7.0, 8.0, 40.0]), ("M5", &[5.0, 0.8, 8.0, 3.5, 8.0, 10.0, 50.0]),
        ("M6", &[6.0, 1.0, 10.0, 4.0, 10.0, 12.0, 60.0]), ("M8", &[8.0, 1.25, 13.0, 5.3, 13.0, 16.0, 80.0]), ("M10", &[10.0, 1.5, 16.0, 6.4, 16.0, 20.0, 100.0]),
        ("M12", &[12.0, 1.75, 18.0, 7.5, 18.0, 25.0, 120.0]), ("M16", &[16.0, 2.0, 24.0, 10.0, 24.0, 30.0, 150.0]), ("M20", &[20.0, 2.5, 30.0, 12.5, 30.0, 40.0, 200.0]),
    ], lengths: LONG, stuff: HARD, rough: "", make: Make::Hex, fits: Fits::Screw },
    Family { id: "ISO 7045", name: "Pan head screw", group: "Screws", words: "phillips cross recess machine screw din 7985", source: "ISO 7045", cols: &["thread", "pitch", "head", "head height", "driver PH", "shortest", "longest"], rows: &[
        ("M2", &[2.0, 0.4, 4.0, 1.6, 0.0, 3.0, 20.0]), ("M2.5", &[2.5, 0.45, 5.0, 2.1, 1.0, 3.0, 25.0]), ("M3", &[3.0, 0.5, 5.6, 2.4, 1.0, 4.0, 30.0]),
        ("M4", &[4.0, 0.7, 8.0, 3.1, 2.0, 5.0, 40.0]), ("M5", &[5.0, 0.8, 9.5, 3.7, 2.0, 6.0, 45.0]), ("M6", &[6.0, 1.0, 12.0, 4.6, 3.0, 8.0, 60.0]),
    ], lengths: LONG, stuff: STEEL, rough: "", make: Make::Pan, fits: Fits::Screw },
    Family { id: "ISO 4026", name: "Grub screw", group: "Screws", words: "set screw headless flat point din 913", source: "ISO 4026", cols: HEAD, rows: &[
        ("M3", &[3.0, 0.5, 3.0, 0.0, 1.5, 3.0, 16.0]), ("M4", &[4.0, 0.7, 4.0, 0.0, 2.0, 4.0, 20.0]), ("M5", &[5.0, 0.8, 5.0, 0.0, 2.5, 5.0, 25.0]),
        ("M6", &[6.0, 1.0, 6.0, 0.0, 3.0, 6.0, 30.0]), ("M8", &[8.0, 1.25, 8.0, 0.0, 4.0, 8.0, 40.0]), ("M10", &[10.0, 1.5, 10.0, 0.0, 5.0, 10.0, 50.0]),
    ], lengths: LONG, stuff: HARD, rough: "", make: Make::Grub, fits: Fits::Thread },
    Family { id: "ASME B18.3", name: "Inch socket head screw", group: "Screws", words: "cap allen unc imperial us bolt 4-40 6-32 8-32 10-24 1/4-20", source: "ASME B18.3, coarse threads of ASME B1.1", cols: HEAD, rows: &[
        ("#4-40", &[2.845, 0.635, 4.648, 2.845, 2.381, 6.35, 38.1]), ("#6-32", &[3.505, 0.794, 5.74, 3.505, 2.778, 6.35, 50.8]), ("#8-32", &[4.166, 0.794, 6.858, 4.166, 3.572, 6.35, 50.8]),
        ("#10-24", &[4.826, 1.058, 7.925, 4.826, 3.969, 6.35, 76.2]), ("1/4-20", &[6.35, 1.27, 9.525, 6.35, 4.763, 9.525, 101.6]), ("5/16-18", &[7.938, 1.411, 11.913, 7.938, 6.35, 12.7, 101.6]),
        ("3/8-16", &[9.525, 1.588, 14.288, 9.525, 7.938, 12.7, 101.6]), ("1/2-13", &[12.7, 1.954, 19.05, 12.7, 9.525, 19.05, 101.6]),
    ], lengths: INCHES, stuff: HARD, rough: ANY_LENGTH, make: Make::Socket, fits: Fits::Screw },

    // ------------------------------------------------------- Nuts and washers
    Family { id: "ISO 4032", name: "Hex nut", group: "Nuts and washers", words: "hexagon din 934", source: "ISO 4032", cols: &["thread", "across flats", "height"], rows: &[
        ("M1.6", &[1.6, 3.2, 1.3]), ("M2", &[2.0, 4.0, 1.6]), ("M2.5", &[2.5, 5.0, 2.0]), ("M3", &[3.0, 5.5, 2.4]), ("M4", &[4.0, 7.0, 3.2]), ("M5", &[5.0, 8.0, 4.7]),
        ("M6", &[6.0, 10.0, 5.2]), ("M8", &[8.0, 13.0, 6.8]), ("M10", &[10.0, 16.0, 8.4]), ("M12", &[12.0, 18.0, 10.8]), ("M16", &[16.0, 24.0, 14.8]), ("M20", &[20.0, 30.0, 18.0]),
    ], lengths: NO, stuff: STEEL, rough: "", make: Make::Nut, fits: Fits::Over },
    Family { id: "ISO 4035", name: "Thin nut", group: "Nuts and washers", words: "jam lock half din 439", source: "ISO 4035", cols: &["thread", "across flats", "height"], rows: &[
        ("M3", &[3.0, 5.5, 1.8]), ("M4", &[4.0, 7.0, 2.2]), ("M5", &[5.0, 8.0, 2.7]), ("M6", &[6.0, 10.0, 3.2]), ("M8", &[8.0, 13.0, 4.0]), ("M10", &[10.0, 16.0, 5.0]), ("M12", &[12.0, 18.0, 6.0]),
    ], lengths: NO, stuff: STEEL, rough: "", make: Make::Nut, fits: Fits::Over },
    Family { id: "DIN 985", name: "Lock nut", group: "Nuts and washers", words: "nyloc nylon insert self locking", source: "DIN 985", cols: &["thread", "across flats", "height"], rows: &[
        ("M3", &[3.0, 5.5, 4.0]), ("M4", &[4.0, 7.0, 5.0]), ("M5", &[5.0, 8.0, 5.0]), ("M6", &[6.0, 10.0, 6.0]), ("M8", &[8.0, 13.0, 8.0]), ("M10", &[10.0, 17.0, 10.0]), ("M12", &[12.0, 19.0, 12.0]),
    ], lengths: NO, stuff: STEEL, rough: "", make: Make::Lock, fits: Fits::Over },
    Family { id: "ASME B18.2.2", name: "Inch hex nut", group: "Nuts and washers", words: "unc imperial us", source: "ASME B18.2.2, machine screw nuts below 1/4", cols: &["thread", "across flats", "height"], rows: &[
        ("#4-40", &[2.845, 6.35, 2.489]), ("#6-32", &[3.505, 7.938, 2.896]), ("#8-32", &[4.166, 8.731, 3.302]), ("#10-24", &[4.826, 9.525, 3.302]),
        ("1/4-20", &[6.35, 11.113, 5.74]), ("5/16-18", &[7.938, 12.7, 6.934]), ("3/8-16", &[9.525, 14.288, 8.56]), ("1/2-13", &[12.7, 19.05, 11.379]),
    ], lengths: NO, stuff: STEEL, rough: "", make: Make::Nut, fits: Fits::Over },
    Family { id: "ISO 7089", name: "Washer", group: "Nuts and washers", words: "plain flat din 125", source: "ISO 7089", cols: &["thread", "hole", "outside", "thickness"], rows: &[
        ("M1.6", &[1.6, 1.7, 4.0, 0.3]), ("M2", &[2.0, 2.2, 5.0, 0.3]), ("M2.5", &[2.5, 2.7, 6.0, 0.5]), ("M3", &[3.0, 3.2, 7.0, 0.5]), ("M4", &[4.0, 4.3, 9.0, 0.8]), ("M5", &[5.0, 5.3, 10.0, 1.0]),
        ("M6", &[6.0, 6.4, 12.0, 1.6]), ("M8", &[8.0, 8.4, 16.0, 1.6]), ("M10", &[10.0, 10.5, 20.0, 2.0]), ("M12", &[12.0, 13.0, 24.0, 2.5]), ("M16", &[16.0, 17.0, 30.0, 3.0]), ("M20", &[20.0, 21.0, 37.0, 3.0]),
    ], lengths: NO, stuff: STEEL, rough: "", make: Make::Washer, fits: Fits::Over },
    Family { id: "ISO 7093-1", name: "Large washer", group: "Nuts and washers", words: "penny fender wide din 9021", source: "ISO 7093-1", cols: &["thread", "hole", "outside", "thickness"], rows: &[
        ("M3", &[3.0, 3.2, 9.0, 0.8]), ("M4", &[4.0, 4.3, 12.0, 1.0]), ("M5", &[5.0, 5.3, 15.0, 1.0]), ("M6", &[6.0, 6.4, 18.0, 1.6]), ("M8", &[8.0, 8.4, 24.0, 2.0]), ("M10", &[10.0, 10.5, 30.0, 2.5]), ("M12", &[12.0, 13.0, 37.0, 3.0]),
    ], lengths: NO, stuff: STEEL, rough: "", make: Make::Washer, fits: Fits::Over },
    Family { id: "ASME B18.21.1", name: "Inch washer", group: "Nuts and washers", words: "sae plain flat imperial us", source: "SAE sizes, ASME B18.21.1 type A narrow", cols: &["thread", "hole", "outside", "thickness"], rows: &[
        ("#4-40", &[2.845, 3.175, 7.938, 0.813]), ("#6-32", &[3.505, 3.962, 9.525, 1.245]), ("#8-32", &[4.166, 4.775, 11.113, 1.245]), ("#10-24", &[4.826, 5.563, 12.7, 1.245]),
        ("1/4-20", &[6.35, 7.137, 15.875, 1.651]), ("5/16-18", &[7.938, 8.738, 17.463, 1.651]), ("3/8-16", &[9.525, 10.312, 20.638, 1.651]), ("1/2-13", &[12.7, 13.487, 26.988, 2.413]),
    ], lengths: NO, stuff: STEEL, rough: "", make: Make::Washer, fits: Fits::Over },

    // ------------------------------------------------ Inserts, pins and rings
    Family { id: "RX", name: "Heat-set insert", group: "Inserts, pins and rings", words: "threaded brass melt ruthex cnc kitchen 3d print", source: "ruthex RX drawings", cols: &["thread", "hole", "outside", "length"], rows: &[
        ("M2", &[2.0, 3.2, 3.6, 4.0]), ("M2.5", &[2.5, 4.0, 4.6, 5.7]), ("M3", &[3.0, 4.0, 4.6, 5.7]), ("M4", &[4.0, 5.6, 6.3, 8.1]), ("M5", &[5.0, 6.4, 7.1, 9.5]), ("M6", &[6.0, 8.0, 8.7, 12.7]), ("M8", &[8.0, 9.6, 10.1, 12.7]),
    ], lengths: NO, stuff: "", rough: "Other makers use other lengths and holes; follow the packet", make: Make::Insert, fits: Fits::Bore(1) },
    Family { id: "ISO 2338", name: "Dowel pin", group: "Inserts, pins and rings", words: "parallel locating din 7", source: "ISO 2338", cols: &["diameter", "shortest", "longest"], rows: &[
        ("1.5", &[1.5, 4.0, 16.0]), ("2", &[2.0, 6.0, 20.0]), ("2.5", &[2.5, 6.0, 24.0]), ("3", &[3.0, 8.0, 30.0]), ("4", &[4.0, 8.0, 40.0]), ("5", &[5.0, 10.0, 50.0]),
        ("6", &[6.0, 12.0, 60.0]), ("8", &[8.0, 14.0, 60.0]), ("10", &[10.0, 18.0, 60.0]), ("12", &[12.0, 24.0, 60.0]),
    ], lengths: PINS, stuff: STEEL, rough: "", make: Make::Pin, fits: Fits::Bore(0) },
    Family { id: "DIN 471", name: "Circlip for a shaft", group: "Inserts, pins and rings", words: "retaining ring external snap", source: "DIN 471, thickness and groove", cols: &["shaft", "thickness", "groove diameter", "groove width", "ring width"], rows: &[
        ("3", &[3.0, 0.4, 2.8, 0.5, 0.8]), ("4", &[4.0, 0.4, 3.8, 0.5, 0.9]), ("5", &[5.0, 0.6, 4.8, 0.7, 1.1]), ("6", &[6.0, 0.7, 5.7, 0.8, 1.3]), ("8", &[8.0, 0.8, 7.6, 0.9, 1.5]), ("10", &[10.0, 1.0, 9.6, 1.1, 1.8]),
        ("12", &[12.0, 1.0, 11.5, 1.1, 1.8]), ("15", &[15.0, 1.0, 14.3, 1.1, 2.2]), ("17", &[17.0, 1.0, 16.2, 1.1, 2.3]), ("20", &[20.0, 1.2, 19.0, 1.3, 2.6]), ("25", &[25.0, 1.2, 23.9, 1.3, 3.0]), ("30", &[30.0, 1.5, 28.6, 1.6, 3.5]),
    ], lengths: NO, stuff: "", rough: "Drawn as an even ring, without its eyes", make: Make::Clip, fits: Fits::Shaft(0) },
    Family { id: "DIN 472", name: "Circlip for a bore", group: "Inserts, pins and rings", words: "retaining ring internal snap", source: "DIN 472, thickness and groove", cols: &["bore", "thickness", "groove diameter", "groove width", "ring width"], rows: &[
        ("8", &[8.0, 0.8, 8.4, 0.9, 1.1]), ("10", &[10.0, 1.0, 10.4, 1.1, 1.4]), ("12", &[12.0, 1.0, 12.5, 1.1, 1.7]), ("16", &[16.0, 1.0, 16.8, 1.1, 2.0]), ("19", &[19.0, 1.0, 20.0, 1.1, 2.2]), ("22", &[22.0, 1.0, 23.0, 1.1, 2.5]),
        ("26", &[26.0, 1.2, 27.2, 1.3, 2.8]), ("28", &[28.0, 1.2, 29.4, 1.3, 2.9]), ("30", &[30.0, 1.2, 31.4, 1.3, 3.0]), ("32", &[32.0, 1.2, 33.7, 1.3, 3.2]), ("35", &[35.0, 1.5, 37.0, 1.6, 3.4]), ("40", &[40.0, 1.75, 42.5, 1.85, 3.9]),
    ], lengths: NO, stuff: "", rough: "Drawn as an even ring, without its eyes", make: Make::Clip, fits: Fits::Bore(0) },
    Family { id: "AS568", name: "O-ring", group: "Inserts, pins and rings", words: "seal gasket iso 3601 nbr", source: "SAE AS568; groove as in Parker's handbook for face seals", cols: &["inside", "cord", "groove depth", "groove width"], rows: &[
        ("010", &[6.07, 1.78, 1.32, 2.65]), ("012", &[9.25, 1.78, 1.32, 2.65]), ("014", &[12.42, 1.78, 1.32, 2.65]), ("016", &[15.6, 1.78, 1.32, 2.65]), ("018", &[18.77, 1.78, 1.32, 2.65]), ("020", &[21.95, 1.78, 1.32, 2.65]),
        ("022", &[25.12, 1.78, 1.32, 2.65]), ("024", &[28.3, 1.78, 1.32, 2.65]), ("026", &[31.47, 1.78, 1.32, 2.65]), ("028", &[34.65, 1.78, 1.32, 2.65]),
        ("110", &[9.19, 2.62, 1.96, 3.53]), ("112", &[12.37, 2.62, 1.96, 3.53]), ("114", &[15.54, 2.62, 1.96, 3.53]), ("116", &[18.72, 2.62, 1.96, 3.53]), ("118", &[21.89, 2.62, 1.96, 3.53]), ("120", &[25.07, 2.62, 1.96, 3.53]),
        ("122", &[28.24, 2.62, 1.96, 3.53]), ("124", &[31.42, 2.62, 1.96, 3.53]), ("126", &[34.59, 2.62, 1.96, 3.53]), ("128", &[37.77, 2.62, 1.96, 3.53]),
        ("210", &[18.64, 3.53, 2.65, 4.63]), ("214", &[24.99, 3.53, 2.65, 4.63]), ("218", &[31.34, 3.53, 2.65, 4.63]), ("222", &[37.69, 3.53, 2.65, 4.63]),
    ], lengths: NO, stuff: "", rough: "", make: Make::Oring, fits: Fits::No },

    // -------------------------------------------------- Bearings and bushings
    Family { id: "ISO 15", name: "Ball bearing", group: "Bearings and bushings", words: "deep groove radial 608 skate zz 2rs", source: "ISO 15 dimension series", cols: &["bore", "outside", "width"], rows: &[
        ("623", &[3.0, 10.0, 4.0]), ("624", &[4.0, 13.0, 5.0]), ("605", &[5.0, 14.0, 5.0]), ("625", &[5.0, 16.0, 5.0]), ("606", &[6.0, 17.0, 6.0]), ("626", &[6.0, 19.0, 6.0]), ("607", &[7.0, 19.0, 6.0]), ("608", &[8.0, 22.0, 7.0]),
        ("6800", &[10.0, 19.0, 5.0]), ("6801", &[12.0, 21.0, 5.0]), ("6802", &[15.0, 24.0, 5.0]), ("6803", &[17.0, 26.0, 5.0]), ("6804", &[20.0, 32.0, 7.0]), ("6805", &[25.0, 37.0, 7.0]),
        ("6900", &[10.0, 22.0, 6.0]), ("6901", &[12.0, 24.0, 6.0]), ("6902", &[15.0, 28.0, 7.0]),
        ("6000", &[10.0, 26.0, 8.0]), ("6001", &[12.0, 28.0, 8.0]), ("6002", &[15.0, 32.0, 9.0]), ("6003", &[17.0, 35.0, 10.0]), ("6004", &[20.0, 42.0, 12.0]), ("6005", &[25.0, 47.0, 12.0]), ("6006", &[30.0, 55.0, 13.0]),
        ("6200", &[10.0, 30.0, 9.0]), ("6201", &[12.0, 32.0, 10.0]), ("6202", &[15.0, 35.0, 11.0]), ("6203", &[17.0, 40.0, 12.0]), ("6204", &[20.0, 47.0, 14.0]), ("6205", &[25.0, 52.0, 15.0]),
        ("6300", &[10.0, 35.0, 11.0]), ("6301", &[12.0, 37.0, 12.0]), ("6302", &[15.0, 42.0, 13.0]),
    ], lengths: NO, stuff: "", rough: "", make: Make::Bearing, fits: Fits::Bore(1) },
    Family { id: "LM-UU", name: "Linear ball bearing", group: "Bearings and bushings", words: "lm8uu bushing slide rod", source: "LM series, as THK and Misumi list it", cols: &["bore", "outside", "length"], rows: &[
        ("LM6UU", &[6.0, 12.0, 19.0]), ("LM8UU", &[8.0, 15.0, 24.0]), ("LM10UU", &[10.0, 19.0, 29.0]), ("LM12UU", &[12.0, 21.0, 30.0]), ("LM16UU", &[16.0, 28.0, 37.0]), ("LM20UU", &[20.0, 32.0, 42.0]),
    ], lengths: NO, stuff: "", rough: "", make: Make::Bearing, fits: Fits::Bore(1) },
    Family { id: "ISO 3547", name: "Plain bushing", group: "Bearings and bushings", words: "sleeve du wrapped dry sliding", source: "ISO 3547", cols: &["bore", "outside", "length"], rows: &[
        ("4x4", &[4.0, 5.5, 4.0]), ("5x5", &[5.0, 7.0, 5.0]), ("6x6", &[6.0, 8.0, 6.0]), ("6x10", &[6.0, 8.0, 10.0]), ("8x8", &[8.0, 10.0, 8.0]), ("8x10", &[8.0, 10.0, 10.0]), ("10x10", &[10.0, 12.0, 10.0]), ("10x15", &[10.0, 12.0, 15.0]),
        ("12x12", &[12.0, 14.0, 12.0]), ("15x15", &[15.0, 17.0, 15.0]), ("16x15", &[16.0, 18.0, 15.0]), ("20x20", &[20.0, 23.0, 20.0]), ("25x25", &[25.0, 28.0, 25.0]),
    ], lengths: NO, stuff: "", rough: "", make: Make::Tube, fits: Fits::Bore(1) },

    // --------------------------------------------------- Frames, rails, rods
    Family { id: "T-slot", name: "Aluminium extrusion", group: "Frames, rails and rods", words: "2020 2040 3030 4040 profile v-slot frame beam", source: "Common 5, 6 and 8 mm slot profiles", cols: &["across", "deep", "slot", "slot depth", "bore"], rows: &[
        ("2020", &[20.0, 20.0, 6.0, 6.0, 4.2]), ("2040", &[20.0, 40.0, 6.0, 6.0, 4.2]), ("3030", &[30.0, 30.0, 8.0, 9.0, 6.8]), ("4040", &[40.0, 40.0, 8.0, 12.0, 6.8]),
    ], lengths: CUT, stuff: "", rough: "Outside size and slot opening are common to makers. The inside of the slot and the weight are not: use the maker's drawing", make: Make::Profile, fits: Fits::No },
    Family { id: "Corner bracket", name: "Corner bracket for extrusion", group: "Frames, rails and rods", words: "angle corner gusset 2020 3030 4040", source: "Common die-cast brackets", cols: &["leg", "wide", "wall", "hole"], rows: &[
        ("2020", &[20.0, 17.0, 3.0, 5.5]), ("3030", &[30.0, 28.0, 4.0, 6.6]), ("4040", &[40.0, 36.0, 5.0, 9.0]),
    ], lengths: NO, stuff: "", rough: "Makers differ by a millimetre or two", make: Make::Corner, fits: Fits::No },
    Family { id: "MGN", name: "Miniature linear rail", group: "Frames, rails and rods", words: "guide slide hiwin mgn9 mgn12 mgn15", source: "HIWIN MG series drawings", cols: &["wide", "high", "hole spacing", "hole", "head", "head depth"], rows: &[
        ("MGN7", &[7.0, 4.8, 15.0, 2.4, 4.2, 2.3]), ("MGN9", &[9.0, 6.5, 20.0, 3.5, 6.0, 3.5]), ("MGN12", &[12.0, 8.0, 25.0, 3.5, 6.0, 4.5]), ("MGN15", &[15.0, 10.0, 40.0, 3.5, 6.0, 4.5]),
    ], lengths: CUT, stuff: HARD, rough: "Drawn without the grooves the balls run in", make: Make::Rail, fits: Fits::No },
    Family { id: "MGN block", name: "Miniature rail carriage", group: "Frames, rails and rods", words: "slide wagon hiwin mgn9h mgn12h mgn15h", source: "HIWIN MG series drawings", cols: &["wide", "long", "total height", "holes across", "holes along", "thread", "rail wide", "rail high"], rows: &[
        ("MGN7C", &[17.0, 22.5, 8.0, 12.0, 8.0, 2.0, 7.0, 4.8]), ("MGN7H", &[17.0, 30.8, 8.0, 12.0, 13.0, 2.0, 7.0, 4.8]), ("MGN9C", &[20.0, 28.9, 10.0, 15.0, 10.0, 3.0, 9.0, 6.5]), ("MGN9H", &[20.0, 39.9, 10.0, 15.0, 16.0, 3.0, 9.0, 6.5]),
        ("MGN12C", &[27.0, 34.7, 13.0, 20.0, 15.0, 3.0, 12.0, 8.0]), ("MGN12H", &[27.0, 45.4, 13.0, 20.0, 20.0, 3.0, 12.0, 8.0]), ("MGN15C", &[32.0, 42.1, 16.0, 25.0, 20.0, 3.0, 15.0, 10.0]), ("MGN15H", &[32.0, 58.8, 16.0, 25.0, 25.0, 3.0, 15.0, 10.0]),
    ], lengths: NO, stuff: "", rough: "Drawn as a plain block", make: Make::Wagon, fits: Fits::No },
    Family { id: "Smooth rod", name: "Smooth rod", group: "Frames, rails and rods", words: "linear shaft h6 ground hardened round bar", source: "Metric shaft sizes, h6", cols: &["diameter"], rows: &[
        ("3", &[3.0]), ("4", &[4.0]), ("5", &[5.0]), ("6", &[6.0]), ("8", &[8.0]), ("10", &[10.0]), ("12", &[12.0]), ("16", &[16.0]), ("20", &[20.0]),
    ], lengths: CUT, stuff: HARD, rough: "", make: Make::Rod, fits: Fits::Bore(0) },
    Family { id: "Tr8", name: "Lead screw", group: "Frames, rails and rods", words: "trapezoidal threaded rod z axis t8", source: "ISO 2904, Tr8x1.5 to Tr12x3; 8 mm rods with 2, 4 and 8 mm lead are common", cols: &["diameter", "lead"], rows: &[
        ("8x2", &[8.0, 2.0]), ("8x4", &[8.0, 4.0]), ("8x8", &[8.0, 8.0]), ("10x2", &[10.0, 2.0]), ("12x3", &[12.0, 3.0]),
    ], lengths: CUT, stuff: STEEL, rough: "Drawn as a plain rod of its outside size", make: Make::Rod, fits: Fits::Bore(0) },

    // ------------------------------------------- Gears, belts and springs
    Family { id: "Spur gear", name: "Spur gear", group: "Gears, belts and springs", words: "module m1 cog pinion wheel", source: "ISO 53 and ISO 54, 20 degrees", cols: &["module", "teeth", "bore", "width", "pitch diameter"], rows: &[
        ("m0.5 z20", &[0.5, 20.0, 5.0, 5.0, 10.0]), ("m0.5 z40", &[0.5, 40.0, 5.0, 5.0, 20.0]), ("m0.5 z60", &[0.5, 60.0, 5.0, 5.0, 30.0]),
        ("m1 z15", &[1.0, 15.0, 5.0, 10.0, 15.0]), ("m1 z20", &[1.0, 20.0, 6.0, 10.0, 20.0]), ("m1 z30", &[1.0, 30.0, 8.0, 10.0, 30.0]), ("m1 z40", &[1.0, 40.0, 8.0, 10.0, 40.0]), ("m1 z60", &[1.0, 60.0, 8.0, 10.0, 60.0]),
        ("m1.5 z20", &[1.5, 20.0, 8.0, 15.0, 30.0]), ("m1.5 z40", &[1.5, 40.0, 10.0, 15.0, 60.0]), ("m2 z20", &[2.0, 20.0, 10.0, 20.0, 40.0]), ("m2 z40", &[2.0, 40.0, 12.0, 20.0, 80.0]),
    ], lengths: NO, stuff: STEEL, rough: "Teeth and pitch follow the standard; bore and width are the maker's choice", make: Make::Gear, fits: Fits::Shaft(2) },
    Family { id: "GT2 pulley", name: "GT2 belt pulley", group: "Gears, belts and springs", words: "timing belt 2gt toothed", source: "Gates 2GT, 2 mm pitch", cols: &["teeth", "bore", "belt", "flange", "height", "pitch diameter"], rows: &[
        ("16T", &[16.0, 5.0, 6.0, 13.0, 16.0, 10.186]), ("20T", &[20.0, 5.0, 6.0, 16.0, 16.0, 12.732]), ("20T 8", &[20.0, 8.0, 6.0, 16.0, 16.0, 12.732]), ("36T", &[36.0, 8.0, 6.0, 28.0, 16.0, 22.918]), ("60T", &[60.0, 8.0, 6.0, 42.0, 16.0, 38.197]),
    ], lengths: NO, stuff: "", rough: "Pitch and teeth are exact; flange, hub and height differ by maker. Drawn without teeth", make: Make::Pulley, fits: Fits::Shaft(1) },
    Family { id: "GT2 belt", name: "GT2 closed belt", group: "Gears, belts and springs", words: "timing belt 2gt loop toothed", source: "Gates 2GT, 2 mm pitch, 1.38 mm thick", cols: &["length", "wide", "between centres on 20T"], rows: &[
        ("110", &[110.0, 6.0, 35.0]), ("158", &[158.0, 6.0, 59.0]), ("200", &[200.0, 6.0, 80.0]), ("232", &[232.0, 6.0, 96.0]), ("280", &[280.0, 6.0, 120.0]), ("400", &[400.0, 6.0, 180.0]),
    ], lengths: NO, stuff: "", rough: "Drawn smooth, round two 20 tooth pulleys", make: Make::Belt, fits: Fits::No },
    Family { id: "Compression spring", name: "Compression spring", group: "Gears, belts and springs", words: "coil round wire", source: "Common sizes", cols: &["wire", "outside", "free length", "turns"], rows: &[
        ("0.5x5x15", &[0.5, 5.0, 15.0, 9.0]), ("0.8x8x20", &[0.8, 8.0, 20.0, 8.0]), ("1x8x25", &[1.0, 8.0, 25.0, 9.0]), ("1x10x30", &[1.0, 10.0, 30.0, 8.0]), ("1.5x12x40", &[1.5, 12.0, 40.0, 9.0]),
    ], lengths: NO, stuff: "", rough: "No standard fixes these. Take the turns and the stiffness from the maker", make: Make::Spring, fits: Fits::No },

    // ------------------------------------------------- Motors and electronics
    Family { id: "NEMA", name: "Stepper motor", group: "Motors and electronics", words: "nema17 nema23 step 17hs", source: "NEMA ICS 16 for the face", cols: &["face", "hole spacing", "shaft", "shaft length", "pilot", "pilot height", "hole", "body length"], rows: &[
        ("NEMA 11", &[28.2, 23.0, 5.0, 20.0, 22.0, 2.0, 2.5, 45.0]), ("NEMA 14", &[35.2, 26.0, 5.0, 24.0, 22.0, 2.0, 3.0, 36.0]), ("NEMA 17 34 mm", &[42.3, 31.0, 5.0, 24.0, 22.0, 2.0, 3.0, 34.0]),
        ("NEMA 17", &[42.3, 31.0, 5.0, 24.0, 22.0, 2.0, 3.0, 40.0]), ("NEMA 17 48 mm", &[42.3, 31.0, 5.0, 24.0, 22.0, 2.0, 3.0, 48.0]), ("NEMA 23", &[56.4, 47.14, 6.35, 21.0, 38.1, 1.6, 5.1, 56.0]), ("NEMA 34", &[86.0, 69.6, 14.0, 37.0, 73.0, 1.6, 6.5, 80.0]),
    ], lengths: NO, stuff: "", rough: "The face, holes and pilot are standard. Body and shaft lengths are the maker's: check the motor you buy", make: Make::Stepper, fits: Fits::No },
    Family { id: "Servo", name: "Hobby servo", group: "Motors and electronics", words: "sg90 mg90 mg996r rc", source: "TowerPro drawings", cols: &["long", "wide", "body height", "tab span", "tab height", "hole spacing", "hole", "shaft from end"], rows: &[
        ("SG90", &[22.8, 12.2, 22.5, 32.2, 15.9, 27.8, 2.0, 6.0]), ("MG996R", &[40.7, 19.7, 37.0, 54.0, 26.6, 49.5, 4.4, 10.0]),
    ], lengths: NO, stuff: "", rough: "Copies differ by up to half a millimetre. Measure yours", make: Make::Servo, fits: Fits::No },
    Family { id: "Board", name: "Electronics board", group: "Motors and electronics", words: "arduino raspberry pi esp32 pico microcontroller pcb", source: "Raspberry Pi and Arduino mechanical drawings", cols: &["long", "wide", "room above", "hole"], rows: &[
        ("Raspberry Pi 4", &[85.0, 56.0, 16.0, 2.7]), ("Raspberry Pi Zero", &[65.0, 30.0, 5.0, 2.75]), ("Raspberry Pi Pico", &[51.0, 21.0, 3.0, 2.1]), ("Arduino Uno", &[68.6, 53.4, 13.0, 3.2]), ("Arduino Nano", &[43.2, 18.0, 6.0, 1.8]), ("ESP32 DevKitC", &[54.4, 27.9, 6.0, 0.0]),
    ], lengths: NO, stuff: "", rough: "The outline and holes follow the drawings. The block above only keeps room for what stands on the board, and plugs may stick out further", make: Make::Board, fits: Fits::No },
];

/// Holes a screw passes through, by its thread: close and normal. ISO 273 fine
/// and medium; the inch ones are ASME B18.2.8 close and normal.
#[rustfmt::skip]
pub const CLEAR: &[(f64, f64, f64)] = &[
    (1.6, 1.7, 1.8), (2.0, 2.2, 2.4), (2.5, 2.7, 2.9), (3.0, 3.2, 3.4), (4.0, 4.3, 4.5), (5.0, 5.3, 5.5), (6.0, 6.4, 6.6), (8.0, 8.4, 9.0), (10.0, 10.5, 11.0), (12.0, 13.0, 13.5), (16.0, 17.0, 17.5), (20.0, 21.0, 22.0),
    (2.845, 3.048, 3.251), (3.505, 3.734, 3.912), (4.166, 4.394, 4.572), (4.826, 5.055, 5.232), (6.35, 6.756, 7.137), (7.938, 8.331, 8.738), (9.525, 9.931, 10.312), (12.7, 13.487, 14.288),
];
/// Where the holes of each board are: from its corner, mm.
#[rustfmt::skip]
pub const BOARDS: &[(&str, &[[f64; 2]])] = &[
    ("Raspberry Pi 4", &[[3.5, 3.5], [61.5, 3.5], [3.5, 52.5], [61.5, 52.5]]), ("Raspberry Pi Zero", &[[3.5, 3.5], [61.5, 3.5], [3.5, 26.5], [61.5, 26.5]]),
    ("Raspberry Pi Pico", &[[2.0, 4.8], [49.0, 4.8], [2.0, 16.2], [49.0, 16.2]]), ("Arduino Uno", &[[13.97, 2.54], [66.04, 7.62], [66.04, 35.56], [15.24, 50.8]]),
    ("Arduino Nano", &[[1.28, 1.38], [41.92, 1.38], [1.28, 16.62], [41.92, 16.62]]), ("ESP32 DevKitC", &[]),
];
