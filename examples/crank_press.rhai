// A small crank press: a motor turns the disc, the rod pushes the ram up and down in its guide.
let crank = param("crank radius", 14.0, 8.0, 18.0);
let rod = param("rod length", 60.0, 50.0, 90.0);
let speed = param("motor rpm", 60.0, 10.0, 200.0);
let push = param("push at the ram", 40.0, 0.0, 150.0);

// Everything turns about y. The shaft is at the origin, the ram slides along z below it.
fn lying(r, h, x, y, z) { cylinder(r, h).at([x, y, z], [0, 1, 0]) }
let low = -(crank + rod);
let disc = lying(crank + 7, 6, 0, 0, 0) + lying(4, 8, 0, 5, -crank);
let link = hull([lying(7, 5, 0, 7, -crank), lying(7, 5, 0, 7, low)]) - lying(4.2, 9, 0, 5, -crank) - lying(4.2, 9, 0, 5, low);
let ram = box(14, 14, 50).move(0, 0, low - 42) + lying(4, 14, 0, -1, low) - box(30, 6, 24).move(0, 9.5, low - 12);
let guide = box(34, 30, 20).move(0, 0, low - 40) - box(14.4, 14.4, 60).move(0, 0, low - 60);
part("disc", disc, "#e08a3c");
part("rod", link, "#7aa2d6");
part("ram", ram, "#c9ccd1");
part("guide", guide, "#5b6472");
for p in ["disc", "rod", "ram", "guide"] { made_of(p, "6061"); }

fix("guide");
hinge("shaft", "ground", "disc", [0, 0, 0], [0, 1, 0]);
hinge("crank pin", "disc", "rod", [0, 9, -crank], [0, 1, 0]);
hinge("ram pin", "rod", "ram", [0, 9, low], [0, 1, 0]);
slider("slide", "ground", "ram", [0, 0, low], [0, 0, 1]);
motor_speed("shaft", speed, 0.1);
push_on("ram", [0, 0, low - 42], [0, 0, push]);
motion_time(2);

goal("Turns without bumping into itself", "no collisions");
goal("weight < 400 g");
