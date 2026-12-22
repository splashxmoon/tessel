// A bearing block: seat for a 608 with a shoulder, bolted down with two M4 screws.
let w = param("width", 60.0, 50.0, 100.0);
let axis = param("shaft height", 30.0, 22.0, 60.0);
let deep = 20.0;
let b = bearing_size("608");
let block = rounded_box(w, deep, 10, 4) + box(b.od + 12, deep, axis) + cylinder(b.od / 2 + 6, deep).at([0, deep / 2, axis], [0, -1, 0]);
block = block.bevel_edges("bottom", 0.6);
// Seat from the front, open behind so the bearing can be pushed out.
block -= bearing_seat("608").at([0, -deep / 2, axis], [0, -1, 0]) + cylinder(b.od / 2 - 2, 60).at([0, 30, axis], [0, -1, 0]);
for x in [-1, 1] { block = block.screw_hole([x * (w / 2 - 7), 0, 10], [0, 0, 1], "M4", "cap"); }
let race = bearing("608").at([0, -deep / 2 + b.width, axis], [0, -1, 0]);
check(clash(block, race) < 0.01, "the bearing does not fit its seat");
part("block", block, "#7aa2d6");
part("608 bearing", race, "#c9ccd1");
not_printed("608 bearing");
