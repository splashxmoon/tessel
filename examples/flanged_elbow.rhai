// DN50 PN16 weld-neck style flanges on a 90 degree long-radius elbow.
let od = 60.3;
let wall = param("pipe wall", 3.6, 2.0, 8.0);
let bend = param("bend radius", 76.0, 65.0, 150.0);
let fd = param("flange diameter", 165.0, 140.0, 200.0);
let ft = param("flange thickness", 18.0, 10.0, 30.0);
let bolts = count("bolts", 4, 4, 12);
let circle_d = 125.0;
let hole = 18.0;
let rf_d = 102.0;
let rf_h = 2.0;
let id = od - 2 * wall;

fn flange(fd, ft, bolts, circle_d, hole, rf_d, rf_h, od, id) {
    // Half section, spun: raised face at the bottom, tapered neck on top
    let s = polygon([[id / 2, 0], [rf_d / 2, 0], [rf_d / 2, rf_h], [fd / 2 - 1.5, rf_h], [fd / 2, rf_h + 1.5],
        [fd / 2, ft - 1.5], [fd / 2 - 1.5, ft], [od / 2 + 8, ft], [od / 2, ft + 20], [id / 2, ft + 20]]);
    s.revolve() - cylinder(hole / 2, 100).move(circle_d / 2, 0, -10).rotate(0, 0, 180 / bolts).around(bolts)
}
let f = flange(fd, ft, bolts, circle_d, hole, rf_d, rf_h, od, id);
let up = ft + 20;
// The elbow: a true arc is a revolve, so tip a ring section through 90 degrees
let elbow = (circle(od / 2) - circle(id / 2)).move(bend, 0).revolve(90)
    .rotate(90, 0, 0).move(-bend, 0, up);
f + elbow + f.rotate(0, 90, 0).move(-bend - up, 0, up + bend)
