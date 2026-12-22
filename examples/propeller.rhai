// A three-blade propeller with a true pitch: each station's angle comes from it.
let d = param("diameter", 160.0, 80.0, 250.0);
let pitch = param("pitch", 100.0, 40.0, 160.0);
let blades = count("blades", 3, 2, 6);
let shaft = param("shaft", 5.0, 3.0, 8.0);
let r = d / 2;
let hub = 5 + d * 0.05;
let stations = [];
// Radius and chord as parts of the full radius.
for s in [[0.09, 0.12], [0.2, 0.17], [0.4, 0.22], [0.6, 0.2], [0.8, 0.15], [0.95, 0.09], [1.0, 0.05]] {
    let at = r * s[0];
    stations.push([at, r * s[1], atan(pitch / (2 * PI * at)) * 180 / PI]);
}
let prop = propeller(stations, blades, hub, 7 + d * 0.05, "4412");
prop - cylinder(shaft / 2 + 0.1, 40).move(0, 0, -10)
