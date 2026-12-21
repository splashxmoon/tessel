// A simple car body for drag studies: change the slopes, run the flow again.
let length = param("length", 160.0, 100.0, 260.0);
let width = param("width", 66.0, 40.0, 110.0);
let height = param("height", 50.0, 30.0, 90.0);
let screen = param("windscreen slope", 38.0, 15.0, 60.0);
let tail = param("tail length", 40.0, 5.0, 70.0);

let l = length / 2;
let h = height;
let bonnet = h * 0.52;
let rise = h - bonnet;
let start = -l + length * 0.24;
let top = min(start + rise / tand(screen), l - tail - 5);
let side = polygon([
    [-l, 6], [-l, bonnet * 0.72], [-l + 10, bonnet * 0.9], [start, bonnet],
    [top, h], [l - tail, h], [l, bonnet * 1.05], [l, 8], [l - 6, 5], [-l + 6, 5]
]).fillet(3);
let body = side.extrude(width).rotate(90, 0, 0).on_bed().move(0, 0, h * 0.18);
let wheel = cylinder(h * 0.2, 11).rotate(90, 0, 0);
let car = body;
for x in [-l * 0.62, l * 0.6] {
    for y in [-width / 2 + 11, width / 2] {
        car += wheel.move(x, y, h * 0.2);
    }
}
car
