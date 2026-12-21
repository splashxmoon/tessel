// A gyroid core in a pipe: a shape only a printer can make.
let r = param("radius", 22.0, 12.0, 40.0);
let h = param("height", 50.0, 20.0, 90.0);
let cell = param("cell", 12.0, 8.0, 20.0);
let wall = param("wall", 1.4, 0.8, 3.0);

let core = gyroid(2 * r, 2 * r, h, cell, wall) & cylinder(r - 0.5, h);
part("core", core, "#ef8f6c");
part("pipe", tube(r + 2, r - 0.8, h), "#8fb3e8");
