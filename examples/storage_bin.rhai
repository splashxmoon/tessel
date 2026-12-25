// A drawer bin on the Gridfinity 42 mm grid: set how many squares it takes and how many rooms it has.
let nx = count("squares wide", 2, 1, 5);
let ny = count("squares deep", 1, 1, 5);
let units = count("height units", 6, 2, 12);
let rooms = count("rooms", 3, 1, 6);
let wall = param("wall", 1.2, 0.8, 2.4);

let x = nx * 42 - 0.5;
let y = ny * 42 - 0.5;
let z = units * 7.0;
let foot = 4.75;

// One foot, the shape that drops into the base plate: bevel, straight, bevel.
let one = hull([rounded_box(35.8, 35.8, 0.1, 0.8), rounded_box(37.2, 37.2, 0.1, 1.6).move(0, 0, 0.8)])
    + rounded_box(37.2, 37.2, 1.9, 1.6).move(0, 0, 0.8)
    + hull([rounded_box(37.2, 37.2, 0.1, 1.6).move(0, 0, 2.6), rounded_box(41.5, 41.5, 0.1, 3.75).move(0, 0, foot - 0.05)]);
let bin = one.grid(nx, ny, 42, 42) + rounded_box(x, y, z - foot + 0.05, 3.75).move(0, 0, foot - 0.05);

// The rooms, with a rounded floor so small screws slide up to a finger.
let long = (x - wall * (rooms + 1)) / rooms;
let room = soft_box(long, y - 2 * wall, z * 2, min(3.0, long / 3)).move(0, 0, foot + 1.2);
bin -= room.move(-(rooms - 1) * (long + wall) / 2, 0, 0).repeat(rooms, long + wall, 0, 0);
part("bin", bin, "#5f9ea0");

goal("Fits the grid", "size <= 210 x 210 x 84 mm");
goal("weight < 80 g");
