// A one-piece phone stand that prints on its side with no supports.
let width = param("width", 70.0, 40.0, 120.0);
let lean = param("lean", 68.0, 50.0, 80.0);
let slot = param("phone thickness", 11.0, 7.0, 18.0);
let wall = param("wall", 4.0, 2.4, 8.0);

let back = 95.0;
let foot = 85.0;
let up = [cosd(lean), sind(lean)];

// Side profile: a foot, a leaning back and a lip that holds the phone.
let base = rect(foot, wall).move(foot / 2, wall / 2);
let spine = rect(back, wall).move(back / 2, 0).rotate(lean).move(slot + 14, wall);
let shelf = rect(slot + 16, wall).move((slot + 16) / 2, wall / 2 + 10);
let lip = rect(wall, 24).move(wall / 2, 12);
let profile = (base + spine + shelf + lip).fillet(1.2);

let stand = profile.extrude(width);
// A slot through the lip for the charging cable.
stand - box(20, 40, 14).move(wall + 5, 29, width / 2 - 7)
