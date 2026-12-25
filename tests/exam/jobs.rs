//! The jobs. Each is asked the way a person would, with enough said about
//! where the part lies that it can be measured, and comes with a right answer
//! and ways to get it wrong, which test the examiner.
use crate::marks::{Sheet, block, moved, pin, shared, tool};
use serde_json::json;
use std::f64::consts::PI;
use std::sync::atomic::AtomicBool;

pub struct Job {
    pub name: &'static str,
    pub ask: &'static str,
    /// What is in the editor when it is asked.
    pub from: &'static str,
    pub right: &'static str,
    /// Text of the right answer, what to put there, and the mark that costs.
    pub wrong: &'static [(&'static str, &'static str, &'static str)],
    pub measure: fn(&mut Sheet),
}

const UP: [f64; 3] = [0.0, 0.0, 1.0];

pub const JOBS: &[Job] = &[
    Job {
        name: "plate",
        ask: "A flat plate 80 mm along x, 50 mm along y and 6 mm thick, centred on the origin with its underside on z = 0. Four 5.5 mm holes right through it, each centre 10 mm in from the two nearest edges. Square edges, nothing rounded.",
        from: "",
        right: "let p = box(80, 50, 6);
            for x in [-30, 30] { for y in [-15, 15] { p -= cylinder(2.75, 8).move(x, y, -1); } }
            part(\"plate\", p);",
        wrong: &[
            ("2.75", "2.5", "hole"),
            ("[-30, 30]", "[-28, 28]", "in place"),
            ("80, 50, 6", "80, 50, 5", "size"),
        ],
        measure: |s| {
            s.sits([-40.0, -25.0, 0.0], [40.0, 25.0, 6.0], 0.02);
            for x in [-30.0, 30.0] {
                for y in [-15.0, 15.0] {
                    s.bore("hole", [x, y, 3.0], UP, 5.5, 0.1);
                    s.free("right through", &pin([x, y, -1.0], UP, 5.0, 8.0));
                }
            }
            s.volume(24000.0 - 4.0 * PI * 2.75 * 2.75 * 6.0, 0.003);
        },
    },
    Job {
        name: "angle bracket",
        ask: "An L bracket, 60 mm wide along x and centred there, 5 mm thick everywhere. The foot lies on z = 0 and runs from y = 0 to y = 40. The upright stands on the y = 0 end, with its back face on y = 0, and the whole bracket is 50 mm tall. Two 6.6 mm holes through the foot at x = -20 and x = 20, y = 25, and two through the upright at x = -20 and x = 20, 35 mm above the bottom. Keep all corners sharp.",
        from: "",
        right: "let b = box(60, 40, 5).move(0, 20, 0) + box(60, 5, 50).move(0, 2.5, 0);
            for x in [-20, 20] {
                b -= cylinder(3.3, 7).move(x, 25, -1);
                b -= cylinder(3.3, 7).at([x, -1, 35], [0, 1, 0]);
            }
            part(\"bracket\", b);",
        wrong: &[
            ("[x, -1, 35]", "[x, -1, 30]", "upright"),
            ("box(60, 5, 50)", "box(60, 4, 50)", "volume"),
        ],
        measure: |s| {
            s.sits([-30.0, 0.0, 0.0], [30.0, 40.0, 50.0], 0.02);
            for x in [-20.0, 20.0] {
                s.bore("foot hole", [x, 25.0, 2.5], UP, 6.6, 0.1);
                s.bore("upright hole", [x, 2.5, 35.0], [0.0, 1.0, 0.0], 6.6, 0.1);
            }
            s.volume(25500.0 - 4.0 * PI * 3.3 * 3.3 * 5.0, 0.003);
        },
    },
    Job {
        name: "stepped shaft",
        ask: "A turned shaft standing on z = 0 along the z axis: the first 20 mm are 10 mm in diameter, the next 30 mm are 16 mm, the last 20 mm are 10 mm again. No chamfers.",
        from: "",
        right: "part(\"shaft\", cylinder(5, 70) + cylinder(8, 30).move(0, 0, 20));",
        wrong: &[
            ("move(0, 0, 20)", "move(0, 0, 25)", "right answer"),
            ("cylinder(8", "cylinder(16", "size"),
        ],
        measure: |s| {
            s.sits([-8.0, -8.0, 0.0], [8.0, 8.0, 70.0], 0.03);
            s.volume(PI * (25.0 * 40.0 + 64.0 * 30.0), 0.005);
            s.same_as("cylinder(5, 70) + cylinder(8, 30).move(0, 0, 20)", 40.0);
        },
    },
    Job {
        name: "flange",
        ask: "A round flange on z = 0, centred on the origin: 100 mm outside diameter, 10 mm thick, a 40 mm bore, and six 9 mm holes for M8 bolts evenly spaced on a 75 mm bolt circle, the first one on the +x axis. No chamfers or rounding.",
        from: "",
        right: "part(\"flange\", cylinder(50, 10) - cylinder(20, 12).move(0, 0, -1) - cylinder(4.5, 12).move(37.5, 0, -1).around(6));",
        wrong: &[
            ("around(6)", "around(5)", "bolt hole"),
            ("37.5", "75", "bolt hole"),
            ("cylinder(20,", "cylinder(19.5,", "bore"),
        ],
        measure: |s| {
            s.sits([-50.0, -50.0, 0.0], [50.0, 50.0, 10.0], 0.06);
            s.bore("bore", [0.0, 0.0, 5.0], UP, 40.0, 0.1);
            for i in 0..6 {
                let (y, x) = (f64::from(i) * PI / 3.0).sin_cos();
                s.bore("bolt hole", [37.5 * x, 37.5 * y, 5.0], UP, 9.0, 0.1);
            }
            s.volume(PI * 10.0 * (2500.0 - 400.0 - 6.0 * 20.25), 0.004);
        },
    },
    Job {
        name: "box and lid",
        ask: "A box with a lift-off lid, two parts called \"box\" and \"lid\", shown closed. The space inside the box is 100 x 60 x 30 mm (x, y, z), its walls and floor are 2 mm thick, it is centred on the origin in x and y and its underside is on z = 0. The lid is a flat 2 mm plate as large as the box outside, lying on the rim, with a lip under it that goes 4 mm down into the box and leaves 0.2 mm on every side. Square corners.",
        from: "",
        right: "part(\"box\", box(104, 64, 32) - box(100, 60, 31).move(0, 0, 2));
            let lip = box(99.6, 59.6, 5) - box(95.6, 55.6, 6).move(0, 0, -0.5);
            part(\"lid\", box(104, 64, 2).move(0, 0, 32) + lip.move(0, 0, 28));",
        wrong: &[
            ("99.6, 59.6", "100.4, 60.4", "do not run into"),
            ("99.6, 59.6", "98, 58", "cannot shift"),
            ("0, 0, 28", "0, 0, 30", "lip"),
        ],
        measure: |s| {
            s.sits([-52.0, -32.0, 0.0], [52.0, 32.0, 34.0], 0.02);
            let (Some(tub), Some(lid)) = (s.part("box"), s.part("lid")) else {
                return;
            };
            let v = shared(&tub, &block([-49.95, -29.95, 2.05], [49.95, 29.95, 32.0]));
            s.yes("room in the box", v < 0.5, format!("{v:.1} mm³"), "none");
            s.volume_of("box", &tub, 104.0 * 64.0 * 32.0 - 100.0 * 60.0 * 30.0, 0.003);
            let v = shared(&tub, &lid);
            s.yes("box and lid do not run into each other", v < 0.5, format!("{v:.1} mm³"), "0");
            let v = shared(&tub, &moved(&lid, [0.0, 0.0, 15.0]));
            s.yes("the lid lifts off", v < 0.5, format!("{v:.1} mm³"), "0");
            for by in [[0.15, 0.0, 0.0], [0.0, 0.15, 0.0]] {
                let v = shared(&tub, &moved(&lid, by));
                s.yes("the lid has 0.2 mm of play", v < 0.5, format!("{v:.1} mm³"), "0");
            }
            for by in [[0.3, 0.0, 0.0], [0.0, 0.3, 0.0]] {
                let v = shared(&tub, &moved(&lid, by));
                s.yes("the lid cannot shift further", v > 0.5, format!("{v:.1} mm³"), "it stops");
            }
            let low = lid.bounding_box().min.z;
            s.near("bottom of the lip", low, 28.0, 0.02);
        },
    },
    Job {
        name: "sliding collar",
        ask: "Two printed parts that slide on each other, called \"pin\" and \"collar\". The pin is 12 mm in diameter and 60 mm long, standing on z = 0 along the z axis. The collar is a ring 24 mm outside and 10 mm high, sitting round the pin from z = 20 to z = 30. Its hole is 0.3 mm larger in diameter than the pin.",
        from: "",
        right: "part(\"pin\", cylinder(6, 60));
            part(\"collar\", tube(12, 6.15, 10).move(0, 0, 20));",
        wrong: &[
            ("6.15", "6", "clearance"),
            ("6.15", "6.3", "clearance"),
            ("0, 0, 20", "0, 0, 25", "collar's height"),
        ],
        measure: |s| {
            let (Some(rod), Some(ring)) = (s.part("pin"), s.part("collar")) else {
                return;
            };
            s.sits([-12.0, -12.0, 0.0], [12.0, 12.0, 60.0], 0.03);
            s.volume_of("pin", &rod, PI * 36.0 * 60.0, 0.006);
            let hole = (144.0 - ring.volume() / (PI * 10.0)).max(0.0).sqrt() * 2.0;
            let across = (rod.volume() / (PI * 60.0)).sqrt() * 2.0;
            s.near("clearance", hole - across, 0.3, 0.08);
            let v = shared(&rod, &ring);
            s.yes("they do not run into each other", v < 0.01, format!("{v:.2} mm³"), "0");
            let b = ring.bounding_box();
            s.near("collar's height off the bed", b.min.z, 20.0, 0.02);
            s.near("top of the collar", b.max.z, 30.0, 0.02);
        },
    },
    Job {
        name: "weigh 100 g",
        ask: "A plain rectangular block of 6061 aluminium that weighs exactly 100 g. Its base is 50 mm along x and 40 mm along y, centred on the origin, on z = 0. Work out the height. Set its material too.",
        from: "",
        right: "part(\"block\", box(50, 40, 100 / 2.7 / 2)); made_of(\"block\", \"6061\");",
        wrong: &[
            ("100 / 2.7 / 2", "20", "grams"),
            ("\"6061\"", "\"steel\"", "material"),
        ],
        measure: |s| {
            let h = 100.0 / 2.7 / 2.0;
            s.sits([-25.0, -20.0, 0.0], [25.0, 20.0, h], 0.2);
            // 6061 is 2.70 g/cm3 (ASM Handbook, volume 2).
            s.near("grams", s.m.solid.volume() * 2.7e-3, 100.0, 1.0);
            let made = s.m.parts[0].material.clone();
            s.yes("material", made.contains("6061"), made, "6061");
        },
    },
    Job {
        name: "width slider",
        ask: "A mounting strip 40 mm along y and 5 mm thick, centred on the origin, on z = 0. Its length along x is a slider called \"width\" that goes from 60 to 160 and starts at 100. Two 4.5 mm holes through it on the centre line, each always 10 mm in from its end, whatever the slider says.",
        from: "",
        right: "let w = param(\"width\", 100.0, 60.0, 160.0);
            let p = box(w, 40, 5);
            for x in [-1, 1] { p -= cylinder(2.25, 7).move(x * (w / 2 - 10), 0, -1); }
            part(\"strip\", p);",
        wrong: &[
            ("(w / 2 - 10)", "40", "in place"),
            ("60.0, 160.0", "80.0, 160.0", "slider"),
        ],
        measure: |s| {
            let p = s.m.params.iter().find(|p| p.name == "width");
            let got = p.map_or([0.0; 3], |p| [p.min, p.value, p.max]);
            s.yes("slider", got == [60.0, 100.0, 160.0], format!("{got:?}"), "60, 100, 160");
            for w in [60.0, 100.0, 160.0] {
                let Some(mut t) = s.at("width", w) else { continue };
                t.sits([-w / 2.0, -20.0, 0.0], [w / 2.0, 20.0, 5.0], 0.02);
                for x in [-1.0, 1.0] {
                    t.bore("hole", [x * (w / 2.0 - 10.0), 0.0, 2.5], UP, 4.5, 0.1);
                }
                for m in &mut t.marks {
                    m.name = format!("{} at {w}", m.name);
                }
                s.marks.append(&mut t.marks);
            }
        },
    },
    Job {
        name: "edit holes",
        ask: "Make the four holes 6.6 mm in diameter instead of 5.5. Change nothing else.",
        from: "// Plate with a boss, drawn by hand
let plate = rounded_box(90, 60, 8, 6);
let hub = cylinder(14, 20) - cylinder(8, 22).move(0, 0, -1);
let hole = cylinder(2.75, 12);
plate -= cylinder(8, 12).move(0, 0, -1);
for x in [-36, 36] { for y in [-21, 21] { plate -= hole.move(x, y, -1); } }
part(\"base\", plate + hub, \"#7aa2d6\");",
        right: "let plate = rounded_box(90, 60, 8, 6);
let hub = cylinder(14, 20) - cylinder(8, 22).move(0, 0, -1);
let hole = cylinder(3.3, 12);
plate -= cylinder(8, 12).move(0, 0, -1);
for x in [-36, 36] { for y in [-21, 21] { plate -= hole.move(x, y, -1); } }
part(\"base\", plate + hub, \"#7aa2d6\");",
        wrong: &[
            ("3.3, 12", "2.75, 12", "hole"),
            ("cylinder(14, 20)", "cylinder(15, 20)", "right answer"),
        ],
        measure: |s| {
            for x in [-36.0, 36.0] {
                for y in [-21.0, 21.0] {
                    s.bore("hole", [x, y, 4.0], UP, 6.6, 0.1);
                }
            }
            s.same_as(
                "let p = rounded_box(90, 60, 8, 6) + cylinder(14, 20) - cylinder(8, 22).move(0, 0, -1);
                for x in [-36, 36] { for y in [-21, 21] { p -= cylinder(3.3, 12).move(x, y, -1); } }
                p",
                30.0,
            );
            let c = s.m.parts[0].color;
            s.yes("its colour is kept", c == [0x7a, 0xa2, 0xd6], format!("{c:?}"), "as it was");
        },
    },
    Job {
        name: "edit rail",
        ask: "Take out the middle hole, and make the rail 20 mm longer at the +x end. The other holes stay exactly where they are.",
        from: "let rail = box(120, 20, 10);
for x in [-45, 0, 45] { rail -= cylinder(3, 12).move(x, 0, -1); }
part(\"rail\", rail);",
        right: "let rail = box(140, 20, 10).move(10, 0, 0);
for x in [-45, 45] { rail -= cylinder(3, 12).move(x, 0, -1); }
part(\"rail\", rail);",
        wrong: &[
            (".move(10, 0, 0)", "", "size and place"),
            ("[-45, 45]", "[-35, 55]", "in place"),
            ("[-45, 45]", "[-45, 0, 45]", "middle"),
        ],
        measure: |s| {
            s.sits([-60.0, -10.0, 0.0], [80.0, 10.0, 10.0], 0.02);
            for x in [-45.0, 45.0] {
                s.bore("hole", [x, 0.0, 5.0], UP, 6.0, 0.1);
            }
            let plug = pin([0.0, 0.0, 0.0], UP, 6.0, 10.0);
            let full = shared(&s.m.solid, &plug) / plug.volume();
            s.near("the middle hole is filled, share", full, 1.0, 0.01);
            s.volume(28000.0 - 2.0 * PI * 90.0, 0.003);
        },
    },
    Job {
        name: "countersunk",
        ask: "A plate 60 x 40 x 8 mm centred on the origin, on z = 0, with two M4 countersunk screws going down through it from the top at x = -20 and x = 20, y = 0. The screw heads must end up level with the top or just below it, never standing proud. Only the plate is wanted, not the screws.",
        from: "",
        right: "let p = box(60, 40, 8);
            for x in [-20, 20] { p = p.screw_hole([x, 0, 8], [0, 0, 1], \"M4\", \"countersunk\"); }
            part(\"plate\", p);",
        wrong: &[
            ("\"countersunk\"", "\"clear\"", "head goes in"),
            ("\"countersunk\"", "\"cap\"", "carries the head"),
        ],
        measure: |s| {
            s.sits([-30.0, -20.0, 0.0], [30.0, 20.0, 8.0], 0.02);
            for x in [-20.0, 20.0] {
                // ISO 10642, M4: a 90 degree head, 8.0 across as made at most
                // here, on a 4 mm shank.
                let screw = "cylinder(2, 30).move(0, 0, -30) + cone(2, 4, 2).move(0, 0, -2)";
                let screw = tool(&format!("({screw}).move({x:?}, 0, 8)"));
                s.free("the head goes in flush", &screw);
                let deep = shared(&s.m.solid, &moved(&screw, [0.0, 0.0, -1.0]));
                s.yes("the cone carries the head", deep > 2.0, format!("{deep:.1} mm³"), "it sits");
            }
        },
    },
    Job {
        name: "bearing seat",
        ask: "A block 40 x 40 mm and 12 mm high, centred on the origin, on z = 0. In its top, in the middle, a pocket for a 608 ball bearing (8 x 22 x 7 mm) that sits level with the top. Below the bearing the hole goes on right through so an 8 mm shaft can pass, but leaves a shoulder under the bearing's outer ring only. Nothing else.",
        from: "",
        right: "part(\"block\", box(40, 40, 12) - bearing_seat(\"608\").move(0, 0, 12) - cylinder(9, 14).move(0, 0, -1));",
        wrong: &[
            ("bearing_seat(\"608\")", "bearing_seat(\"625\")", "bearing goes in"),
            ("cylinder(9, 14)", "cylinder(11.1, 14)", "shoulder"),
            ("cylinder(9, 14)", "cylinder(3, 14)", "shaft"),
        ],
        measure: |s| {
            s.sits([-20.0, -20.0, 0.0], [20.0, 20.0, 12.0], 0.02);
            let at = |d: f64, z: f64, h: f64| pin([0.0, 0.0, z], UP, d, h);
            s.free("the bearing goes in", &at(22.0, 5.0, 7.0));
            let v = shared(&s.m.solid, &at(22.7, 5.0, 7.0));
            s.yes("it is not loose", v > 5.0, format!("{v:.1} mm³"), "a 22.7 mm disc does not fit");
            let v = shared(&s.m.solid, &at(22.0, 4.0, 1.0));
            s.yes("the shoulder stops it", v > 20.0, format!("{v:.1} mm³"), "it stops there");
            // The inner ring of a 608 is about 12 mm outside.
            s.free("the shaft and the inner ring turn free", &at(12.0, -1.0, 14.0));
        },
    },
    Job {
        name: "gears",
        ask: "Two spur gears that mesh, parts called \"small\" and \"large\": module 2, 20 degree teeth, 18 and 36 teeth, both 8 mm thick on z = 0, each with a 6 mm bore. The small one is centred on the origin and the large one on the +x axis at the right centre distance, teeth in mesh without running into each other.",
        from: "",
        right: "let bore = cylinder(3, 10).move(0, 0, -1);
            part(\"small\", gear(2, 18).extrude(8) - bore);
            part(\"large\", (gear(2, 36).rotate(5).extrude(8) - bore).move(54, 0, 0));",
        wrong: &[
            (".rotate(5)", "", "do not run into"),
            ("54, 0, 0", "56, 0, 0", "centre distance"),
            ("gear(2, 36)", "gear(2, 34)", "tip"),
        ],
        measure: |s| {
            let (Some(a), Some(b)) = (s.part("small"), s.part("large")) else {
                return;
            };
            // Tip diameter is module x (teeth + 2).
            let across = |m: &manifold_rust::manifold::Manifold| {
                let b = m.bounding_box();
                b.max.y - b.min.y
            };
            s.near("tip of the small gear", across(&a), 40.0, 0.7);
            s.near("tip of the large gear", across(&b), 76.0, 0.4);
            let c = b.bounding_box();
            s.near("centre distance", (c.min.x + c.max.x) / 2.0, 54.0, 0.15);
            let v = shared(&a, &b);
            s.yes("they do not run into each other", v < 2.0, format!("{v:.1} mm³"), "under 2");
            let gap = a.min_gap(&b, 3.0);
            s.near("gap between the teeth", gap, 0.15, 0.2);
            // Half a tooth on, as they turn together.
            let on = a.rotate(0.0, 0.0, 10.0);
            let back = moved(&b, [-54.0, 0.0, 0.0]).rotate(0.0, 0.0, -5.0);
            let v = shared(&on, &moved(&back, [54.0, 0.0, 0.0]));
            s.yes("nor half a tooth further", v < 2.0, format!("{v:.1} mm³"), "under 2");
            for (n, x) in [("small bore", 0.0), ("large bore", 54.0)] {
                s.bore(n, [x, 0.0, 4.0], UP, 6.0, 0.1);
            }
        },
    },
    Job {
        name: "pipe bend",
        ask: "One piece of round pipe, 20 mm outside and 16 mm inside. It starts at the origin and goes straight up 50 mm, then turns 90 degrees towards +x with a bend radius of 40 mm on its centre line, then runs straight on along +x for 50 mm. Open at both ends.",
        from: "",
        right: "let way = [[0, 0, 0], [0, 0, 90], [90, 0, 90]];
            part(\"pipe\", circle(10).sweep(way, 40) - circle(8).sweep([[0, 0, -1], [0, 0, 90], [91, 0, 90]], 40));",
        wrong: &[
            ("circle(8)", "circle(6)", "volume"),
            ("[0, 0, -1]", "[0, 0, 2]", "open at the start"),
        ],
        measure: |s| {
            s.sits([-10.0, -10.0, 0.0], [90.0, 10.0, 100.0], 0.1);
            s.volume(PI * 36.0 * (100.0 + 20.0 * PI), 0.012);
            s.free("open at the start", &pin([0.0, 0.0, -1.0], UP, 15.4, 50.0));
            s.free("open at the end", &pin([91.0, 0.0, 90.0], [-1.0, 0.0, 0.0], 15.4, 50.0));
            for i in 1..6 {
                let (up, along) = (f64::from(i) * PI / 12.0).sin_cos();
                let at = [40.0 - 40.0 * along, 0.0, 50.0 + 40.0 * up];
                let ball = tool(&format!("sphere(7.6).move({:?}, 0, {:?})", at[0], at[2]));
                s.free("open round the bend", &ball);
            }
        },
    },
    Job {
        name: "shelf bracket",
        ask: "A wall bracket in 6061 aluminium, one part. Its back is flat on the wall at y = 0 and it sticks out towards -y; it is centred in x and its lowest point is on z = 0. Overall it is exactly 40 x 80 x 80 mm (x, y, z), with a flat top at z = 80 reaching out to y = -80. The whole back face is held to the wall, no screw holes needed. A 20 kg load sits on the top at y = -70. It needs a safety factor of at least 2, must bend less than 0.5 mm there and weigh less than 150 g.",
        from: "",
        right: "let back = box(40, 5, 80).move(0, -2.5, 0);
            let arm = box(40, 80, 5).move(0, -40, 75);
            let web = polygon([[0, 0], [70, 72], [0, 72]]).extrude(6).rotate(90, 0, -90).move(3, -3, 4);
            part(\"bracket\", back + arm + web); made_of(\"bracket\", \"6061\");",
        wrong: &[
            ("back + arm + web", "back + arm", "bend"),
            ("extrude(6)", "extrude(40)", "weight"),
        ],
        measure: |s| {
            s.sits([-20.0, -80.0, 0.0], [20.0, 0.0, 80.0], 0.5);
            let held = json!({"material": "6061",
                "holds": [{"Box": {"lo": [-21, -0.5, -1], "hi": [21, 0.5, 81]}}],
                "loads": [{"Force": {"at": [0, -70, 80], "newtons": [0, 0, -196.2], "spread_mm": 8}}]});
            s.goals(&[("safety >= 2", held.clone()), ("bend < 0.5 mm", held), ("weight < 150 g", json!({}))]);
            let made = s.m.parts[0].material.clone();
            s.yes("material", made.contains("6061"), made, "6061");
        },
    },
    Job {
        name: "lighten",
        ask: "This arm is held at its y = 0 end and carries 300 N straight down at the far end. It is far too heavy. Bring it under 110 g without making it any wider, longer or taller, keep the 8 mm hole at the far end, and keep a safety factor of at least 2.",
        from: "part(\"arm\", box(30, 120, 20).move(0, 60, 0) - cylinder(4, 22).move(0, 110, -1));
made_of(\"arm\", \"6061\");",
        right: "let arm = box(30, 120, 20).move(0, 60, 0);
arm -= rounded_box(11, 96, 22, 5).move(-9.5, 53, 4) + rounded_box(11, 96, 22, 5).move(9.5, 53, 4);
part(\"arm\", arm - cylinder(4, 22).move(0, 110, -1));
made_of(\"arm\", \"6061\");",
        wrong: &[
            ("rounded_box(11, 96, 22, 5)", "rounded_box(1, 96, 22, 0.2)", "weight"),
            ("box(30, 120, 20)", "box(30, 118, 20)", "size"),
            ("cylinder(4, 22)", "cylinder(3, 22)", "hole"),
        ],
        measure: |s| {
            s.sits([-15.0, 0.0, 0.0], [15.0, 120.0, 20.0], 0.1);
            s.free("the hole is still there", &pin([0.0, 110.0, -1.0], UP, 7.8, 22.0));
            let held = json!({"material": "6061",
                "holds": [{"Box": {"lo": [-16, -0.5, -1], "hi": [16, 0.5, 21]}}],
                "loads": [{"Force": {"at": [0, 118, 20], "newtons": [0, 0, -300], "spread_mm": 8}}]});
            s.goals(&[("safety >= 2", held), ("weight < 110 g", json!({}))]);
        },
    },
    Job {
        name: "printed hook",
        ask: "A wall hook for a round bar 20 mm in diameter, to be printed lying on its side with no supports, so model it lying as it prints: 15 mm thick from z = 0 to z = 15, its flat back on the plane y = 0, up the wall being +x and away from the wall -y. The bar runs along z with its centre at x = 15, y = -20. It must rest in the hook, lift out upwards (+x), and not be able to fall down (-x) or roll away from the wall (-y). The back plate reaches from x = 0 to x = 60.",
        from: "",
        right: "let plate = rect(60, 5).move(30, -2.5);
            let cup = circle(14.5).move(15, -20) - circle(10.3).move(15, -20) - rect(40, 20.6).move(35, -20);
            part(\"hook\", (plate + cup + rect(8, 12).move(4, -6) - circle(10.3).move(15, -20)).extrude(15));",
        wrong: &[
            ("rect(8, 12).move(4, -6) - circle(10.3)", "rect(8, 12).move(4, -6) + circle(9)", "rests in"),
            (" - rect(40, 20.6).move(35, -20)", "", "lifts out"),
            ("extrude(15)", "extrude(15).rotate(0, 0, 180).move(60, 0, 0)", "in the hook"),
        ],
        measure: |s| {
            let (lo, hi) = s.m.mesh.bounds();
            s.near("thickness", f64::from(hi[2] - lo[2]), 15.0, 0.05);
            s.near("back plate", f64::from(hi[0]), 60.0, 0.1);
            s.near("back on the wall", f64::from(hi[1]), 0.0, 0.05);
            let bar = |x: f64, y: f64| pin([x, y, -5.0], UP, 20.0, 25.0);
            s.free("the bar rests in the hook", &bar(15.0, -20.0));
            for x in [25.0, 40.0, 75.0] {
                s.free("it lifts out", &bar(x, -20.0));
            }
            let v = shared(&s.m.solid, &bar(12.0, -20.0));
            s.yes("it is in the hook and cannot fall", v > 5.0, format!("{v:.1} mm³"), "it is stopped");
            let v = shared(&s.m.solid, &bar(15.0, -25.0));
            s.yes("it cannot roll away", v > 5.0, format!("{v:.1} mm³"), "it is stopped");
            let c = tessel::print::check(&s.m, &tessel::print::MACHINES[0], &tessel::print::MATERIALS[0]);
            s.near("overhang, mm²", c.overhang_mm2, 0.0, 1.0);
            s.yes("it can be sliced", !c.blocked, if c.blocked { "no" } else { "yes" }, "yes");
            s.near("pieces", c.bodies as f64, 1.0, 0.0);
        },
    },
    Job {
        name: "crank",
        ask: "A crank that drives a piston, able to move: parts \"crank\", \"rod\" and \"piston\", all 6061. The crank turns about the z axis at the origin, the piston slides along the x axis with a stroke of 40 mm in all, and the rod is 70 mm between its pins. The crank turns at a steady 120 rpm for one second. No part may run into another while it turns.",
        from: "",
        right: "let r = 20.0; let rod = 70.0;
            part(\"crank\", hull([cylinder(6, 4), cylinder(6, 4).move(r, 0, 0)]));
            part(\"rod\", hull([cylinder(5, 4), cylinder(5, 4).move(rod, 0, 0)]).move(r, 0, 4.2));
            part(\"piston\", box(20, 16, 4).move(r + rod, 0, 8.4));
            for p in [\"crank\", \"rod\", \"piston\"] { made_of(p, \"6061\"); }
            hinge(\"shaft\", \"ground\", \"crank\", [0, 0, 0], [0, 0, 1]);
            hinge(\"big end\", \"crank\", \"rod\", [r, 0, 4], [0, 0, 1]);
            hinge(\"small end\", \"rod\", \"piston\", [r + rod, 0, 8], [0, 0, 1]);
            slider(\"bore\", \"ground\", \"piston\", [r + rod, 0, 8], [1, 0, 0]);
            motor_speed(\"shaft\", 120);
            motion_time(1);",
        wrong: &[
            ("let r = 20.0", "let r = 25.0", "stroke"),
            ("motor_speed(\"shaft\", 120);", "", "stroke"),
            ("move(r, 0, 4.2)", "move(r, 0, 2)", "runs into"),
        ],
        measure: |s| {
            let m = s.m.clone();
            // A joint's own two parts are left out of the hits, so look at
            // them as they stand.
            let v: f64 = tessel::inspect::facts(&m).clashes.iter().map(|c| c.volume_mm3).sum();
            s.yes("nothing runs into anything as built", v < 0.5, format!("{v:.1} mm³"), "0");
            let Some(setup) = &m.motion else {
                return s.yes("it can move", false, "there are no joints", "joints");
            };
            let ran = tessel::motion::run(&m, setup, &AtomicBool::new(false), &|_| {});
            let (r, t) = match ran {
                Ok(r) => r,
                Err(e) => return s.yes("it can move", false, e, "it runs"),
            };
            let Some(i) = t.parts.iter().position(|p| p.to_lowercase().contains("piston")) else {
                return s.yes("a part called piston", false, t.parts.join(", "), "piston");
            };
            let span = |k: usize| {
                let l = t.poses.iter().map(|p| f64::from(p[i][k]));
                l.clone().fold(f64::MIN, f64::max) - l.fold(f64::MAX, f64::min)
            };
            s.near("stroke", span(0), 40.0, 0.4);
            s.near("sideways", span(1).max(span(2)), 0.0, 0.05);
            // Two whole turns in a second: it is back where it began at each half.
            let time = f64::from(*t.times.last().unwrap_or(&0.0));
            s.near("seconds", time, 1.0, 0.02);
            let at = |f: f64| f64::from(t.poses[((t.poses.len() - 1) as f64 * f) as usize][i][0]);
            s.near("back after one turn", at(0.5) - at(0.0), 0.0, 1.5);
            // Wherever it began, half a turn later it has moved, unless both
            // ends of the stroke are equally far; a quarter turn tells then.
            let far = (at(0.25) - at(0.0)).abs().max((at(0.125) - at(0.0)).abs());
            s.yes("it moves within a turn", far > 10.0, format!("{far:.1} mm"), "over 10 mm");
            let hits: Vec<_> = r.hits.iter().map(|h| format!("{} and {}", h.a, h.b)).collect();
            s.yes("nothing runs into anything", hits.is_empty(), hits.join("; "), "no hits");
        },
    },
    Job {
        name: "inches",
        ask: "A steel plate, 4 inches along x, 2 inches along y and a quarter inch thick, centred on the origin and lying on z = 0. Four quarter inch holes through it, each centre half an inch in from both edges. Sharp edges.",
        from: "",
        right: "let i = 25.4; let p = box(4 * i, 2 * i, i / 4);
            for x in [-1.5, 1.5] { for y in [-0.5, 0.5] { p -= cylinder(i / 8, 9).move(x * i, y * i, -1); } }
            part(\"plate\", p); made_of(\"plate\", \"1018\");",
        wrong: &[
            ("let i = 25.4", "let i = 25.0", "size"),
            ("cylinder(i / 8, 9)", "cylinder(i / 4, 9)", "hole"),
        ],
        measure: |s| {
            s.sits([-50.8, -25.4, 0.0], [50.8, 25.4, 6.35], 0.03);
            for x in [-38.1, 38.1] {
                for y in [-12.7, 12.7] {
                    s.bore("hole", [x, y, 3.0], UP, 6.35, 0.1);
                }
            }
            s.volume(101.6 * 50.8 * 6.35 - 4.0 * PI * 3.175 * 3.175 * 6.35, 0.004);
        },
    },
    Job {
        name: "clash",
        ask: "The motor shaft runs into the cover. Open the hole in the cover so that there is 0.5 mm of air all round the shaft, and change nothing else.",
        from: "part(\"motor\", cylinder(18, 30) + cylinder(5, 50), \"#c9ccd1\");
not_printed(\"motor\");
part(\"cover\", box(60, 60, 4).move(0, 0, 32) - cylinder(4, 8).move(0, 0, 30));",
        right: "part(\"motor\", cylinder(18, 30) + cylinder(5, 50), \"#c9ccd1\");
not_printed(\"motor\");
part(\"cover\", box(60, 60, 4).move(0, 0, 32) - cylinder(5.5, 8).move(0, 0, 30));",
        wrong: &[
            ("cylinder(5.5, 8)", "cylinder(5, 8)", "hole"),
            ("cylinder(5, 50)", "cylinder(4, 50)", "motor"),
        ],
        measure: |s| {
            let (Some(motor), Some(cover)) = (s.part("motor"), s.part("cover")) else {
                return;
            };
            let plug = pin([0.0, 0.0, 33.0], UP, 14.0, 2.0);
            let gone = 1.0 - shared(&cover, &plug) / plug.volume();
            s.near("hole in the cover", 14.0 * gone.max(0.0).sqrt(), 11.0, 0.1);
            let v = shared(&motor, &cover);
            s.yes("they do not run into each other", v < 0.01, format!("{v:.2} mm³"), "0");
            s.near("air round the shaft", motor.min_gap(&cover, 3.0), 0.5, 0.06);
            s.volume_of("motor", &motor, tool("cylinder(18, 30) + cylinder(5, 50)").volume(), 0.001);
            s.volume_of("cover", &cover, 14400.0 - PI * 30.25 * 4.0, 0.002);
        },
    },
];
