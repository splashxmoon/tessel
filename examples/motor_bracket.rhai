// NEMA 17 motor bracket: L plate, two gussets, slotted feet, belt-tension slots on the motor face.
let w = param("width", 50.0, 44.0, 80.0);
let t = param("plate thickness", 5.0, 3.0, 8.0);
let foot = param("foot length", 45.0, 30.0, 80.0);
let adjust = param("motor adjust", 6.0, 0.0, 12.0);
let gusset = 4.0;
let pitch = 31.0;          // NEMA 17 bolt square
let tall = t + 4 + 42.3 + adjust;
let axis = t + 3 + 42.3 / 2 + adjust / 2;

fn slot(len, d) { rounded_rect(len + d, d, d / 2) }

// Motor plate, drawn flat (sketch y is height), then stood up with its back on y = 0.
let face = rounded_rect(w, tall, 3).move(0, tall / 2) + rect(w, 10).move(0, 5);
face -= slot(adjust, 22.6).rotate(90).move(0, axis);
for x in [-1, 1] { for y in [-1, 1] {
    face -= slot(adjust, 3.4).rotate(90).move(x * pitch / 2, axis + y * pitch / 2);
} }
let plate = face.extrude(t).rotate(90, 0, 0);

// Foot runs towards -y; slots run along y so the bracket can slide.
let base = rounded_rect(w, foot, 4) + rect(w, 10).move(0, foot / 2 - 5);
for x in [-1, 1] { base -= slot(12, 5.5).rotate(90).move(x * 13, -4); }
let base = base.extrude(t).move(0, -foot / 2, 0);

let rib = polygon([[0, 0], [foot - t - 3, 0], [0, tall - t - 8]]).extrude(gusset)
    .rotate(90, 0, -90).move(0, -t, t);
let left = rib.move(-w / 2 + gusset, 0, 0);
let right = rib.move(w / 2, 0, 0);
let body = plate + base + left + right;
// Fillet in the inside corner between the gussets
body.round_edges([[0, -t, t]], 3)
