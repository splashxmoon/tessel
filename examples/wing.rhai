// A short wing section with rounded tip, for the wind tunnel.
let chord = param("chord", 80.0, 30.0, 200.0);
let span = param("span", 120.0, 40.0, 300.0);
let angle = param("angle of attack", 6.0, -5.0, 20.0);

let wing = naca("2412", chord).extrude(span);
// Stand the profile up so the span runs along y and the air comes from -x.
wing.rotate(90, 0, 0).rotate(0, angle, 0).on_bed()
