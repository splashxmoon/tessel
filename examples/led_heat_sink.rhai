// An aluminium heat sink for a 5 W LED. More fins cool better, until they stand too close for the air.
let wide = param("width", 50.0, 30.0, 90.0);
let tall = param("fin height", 22.0, 8.0, 45.0);
let fins = count("fins", 7, 3, 12);
let fin = param("fin thickness", 1.8, 1.2, 4.0);
let watts = param("LED watts", 5.0, 1.0, 15.0);

let base = 5.0;
// Air needs 3 mm to rise between two fins, so a narrow sink gets fewer of them.
let n = min(fins, ((wide - fin) / (fin + 3)).floor().to_int() + 1);
let step = (wide - fin) / (n - 1);
let sink = box(wide, wide, base) + box(fin, wide, tall + 1).move(-(wide - fin) / 2, 0, base - 1).repeat(n, step, 0, 0);
// The LED board screws on from below, on a 20 mm star.
for x in [-1, 1] { sink = sink.hole([x * 9.5, 0, 0], [0, 0, -1], 2.5, 4); }
part("sink", sink, "#b9c0c8");
made_of("sink", "6061");

// Still air at 25 C takes about 8 W from each square metre for each degree.
goal("The LED stays cool", "hottest < 70 C", #{ part: "sink",
    sources: [#{ lo: [-10, -10, 0], hi: [10, 10, 2], watts: watts }],
    surfaces: [#{ Film: #{ on: "All", w_m2k: 8, celsius: 25 } }] });
goal("weight < 120 g");
goal("size <= 60 x 60 x 40 mm");
