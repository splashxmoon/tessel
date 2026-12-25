// A two-part clamp for a bike light: it closes round the bar with two M4 screws and nuts.
let bar = param("bar diameter", 31.8, 20.0, 36.0);
let wide = param("width", 20.0, 16.0, 40.0);
let wall = param("wall", 5.0, 4.0, 9.0);
let gap = param("gap", 1.6, 0.6, 3.0);

let m = metric("M4");
let r = bar / 2;
let ear = r + wall / 2 + m.nut / 2 + 1;       // from the middle to each screw
let long = 2 * (ear + m.nut / 2 + 3);
let high = r + wall;

fn half(long, wide, high, r, gap) {
    rounded_box(long, wide, 12, 3) + cylinder(high, wide).rotate(90, 0, 0).move(0, wide / 2, 0) - box(300, 300, 200).move(0, 0, -200 + gap / 2)
        - cylinder(r, 300).rotate(90, 0, 0).move(0, 150, 0)
}
let top = half(long, wide, high, r, gap);
let bottom = half(long, wide, high, r, gap);
for x in [-ear, ear] {
    top = top.screw_hole([x, 0, 12], [0, 0, 1], "M4", "cap");
    bottom = bottom.hole([x, 0, 12], [0, 0, 1], m.clear) - nut_trap("M4").move(x, 0, 12);
}
// The seat for the light: a flat pad with a hole for its own screw.
top += box(18, wide, 6).move(0, 0, high - 2) - cylinder(m.clear / 2, 40).move(0, 0, high - 1);
part("top", top, "#7aa2d6");
part("bottom", bottom.mirror_z(), "#e08a3c");
part("bar", cylinder(r - 0.1, wide + 60).rotate(90, 0, 0).move(0, wide / 2 + 30, 0), "#c9ccd1");
not_printed("bar");

check(clash(top, bottom.mirror_z()) < 0.01, "the halves run into each other");
goal("weight < 60 g");
goal("Clears the brake levers", "width <= 80 mm", #{ part: "top" });
goal("Fits any printer", "size <= 120 x 120 x 60 mm", #{ part: "top" });
