// Both halves of a model aircraft wing with a tube for a carbon spar, and its figures.
let half = param("half span", 300.0, 150.0, 500.0);
let root = param("root chord", 120.0, 80.0, 180.0);
let tip = param("tip chord", 70.0, 50.0, 80.0);
let sweep = param("sweep back", 30.0, 0.0, 80.0);
let rise = param("dihedral", 15.0, 0.0, 40.0);
let washout = param("washout", 3.0, 0.0, 6.0);
let spar = param("spar", 6.0, 4.0, 8.0);

let plan = [[0, root, 0, 0, 0, "2412"], [half, tip, sweep, rise, -washout, "2410"]];
let size = wing_size(plan);
let right = wing(plan);
// The spar runs along the thickest part, a little above the quarter chord, two thirds of the way out.
let f = 0.65;
let x = root * 0.3 + (sweep + tip * 0.3 - root * 0.3) * f;
right -= strut([root * 0.3, -1, root * 0.02], [x, half * f, rise * f + root * 0.015], spar / 2 + 0.1);
check(right.bodies == 1, "the spar cuts through the skin: make it thinner");
print(`Area ${2 * size.area / 10000} dm², mean chord ${size.mac} mm`);
print(`Balance at x = ${size.quarter_x} mm, a quarter of the mean chord back`);
part("right wing", right, "#7aa2d6");
part("left wing", right.mirror_y(), "#7aa2d6");
