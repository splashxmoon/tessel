// A printed wall bracket for one end of a shelf. Two of them hold 20 kg of books.
let deep = param("shelf depth", 140.0, 90.0, 200.0);
let tall = param("height", 110.0, 80.0, 160.0);
let wide = param("width", 28.0, 22.0, 45.0);
let thick = param("thickness", 7.0, 5.0, 12.0);
let kilos = param("load kg", 10.0, 1.0, 25.0);

// Drawn from the side, x being the way out from the wall: a triangle on a foot, with a round-cornered window.
let foot = 26.0;
let outline = polygon([[0, 0], [thick, 0], [thick, foot], [deep, tall - thick], [deep, tall], [0, tall]]);
let window = polygon([[thick, foot + thick * 1.6], [deep - thick * 3.2, tall - thick], [thick, tall - thick]]).fillet(9);
let bracket = (outline - window).extrude(wide).rotate(90, 0, -90).move(wide / 2, 0, 0);

// Flat-head screws: one in the foot, one in the window, where a stubby screwdriver fits.
for z in [12.0, tall - thick - 14] { bracket = bracket.countersink([0, -thick, z], [0, -1, 0], 4.5, 0, 9); }
// Two small holes up into the shelf.
for y in [-deep + 24, -30.0] { bracket = bracket.hole([wide / 2 - 5, y, tall], [0, 0, 1], 3.5); }
part("bracket", bracket, "#e08a3c");

let held = #{ part: "bracket",
    holds: [#{ Box: #{ lo: [-wide / 2 - 1, -0.5, -1], hi: [wide / 2 + 1, 0.5, tall + 1] } }],
    loads: [#{ Force: #{ at: [0, -deep * 0.6, tall], newtons: [0, 0, -kilos * 9.81], spread_mm: 12 } }] };
goal("Holds its half of the shelf", "safety >= 3", held);
goal("bend < 1 mm", held);
goal("weight < 150 g");
goal("Fits a 220 mm printer", "size <= 220 x 220 x 220 mm");
