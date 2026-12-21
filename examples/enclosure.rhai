// A vented electronics box with screw posts and a matching lid.
let x = param("inner width", 80.0, 30.0, 160.0);
let y = param("inner depth", 54.0, 30.0, 160.0);
let z = param("inner height", 26.0, 12.0, 80.0);
let wall = param("wall", 2.4, 1.2, 5.0);
let screw = param("screw hole", 2.6, 1.6, 4.0);
let vents = count("vents", 7, 0, 12);

let r = 6.0;
let shell = rounded_box(x + 2 * wall, y + 2 * wall, z + wall, r)
    - rounded_box(x, y, z + 5, r - wall).move(0, 0, wall);

let px = x / 2 - 4;
let py = y / 2 - 4;
let posts = [];
let holes = [];
for sx in [-1, 1] {
    for sy in [-1, 1] {
        posts.push(cylinder(4, z).move(sx * px, sy * py, wall / 2));
        holes.push(cylinder(screw / 2, z).move(sx * px, sy * py, wall + 4));
    }
}
let base = shell + union(posts) - union(holes);
if vents > 0 {
    let slot = box(2, y + 40, z * 0.5).move(-(vents - 1) * 5 / 2, 0, wall + z * 0.25);
    base -= slot.repeat(vents, 5, 0, 0);
}
part("base", base, "#7aa2d6");

let lid = rounded_box(x + 2 * wall, y + 2 * wall, wall, r);
let through = [];
for sx in [-1, 1] {
    for sy in [-1, 1] {
        through.push(cylinder(screw / 2 + 0.5, 20).move(sx * px, sy * py, -5));
    }
}
part("lid", (lid - union(through)).move(0, y + 2 * wall + 10, 0), "#e9a15f");
