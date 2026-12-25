// Joins a shop vacuum hose to a tool with another outlet. Measure both with a caliper and set the two sizes.
let hose = param("hose inside", 35.0, 20.0, 70.0);
let tool = param("tool outlet outside", 27.0, 15.0, 70.0);
let wall = param("wall", 2.4, 1.6, 5.0);
let grip = param("grip length", 28.0, 15.0, 50.0);
let lean = param("taper", 0.6, 0.0, 2.0);

// The hose slips over the bottom, the tool's outlet goes into the top. Both taper a little, so they jam tight.
let a = hose / 2;
let b = tool / 2 + wall;
let mid = max(12.0, abs(a - b) * 1.6);
let outside = polygon([[0, 0], [a - lean / 2, 0], [a + lean / 2, grip], [b, grip + mid], [b, 2 * grip + mid], [0, 2 * grip + mid]]).revolve();
let inside = polygon([[0, -1], [a - wall - lean / 2, -1], [a - wall, grip], [tool / 2 - lean / 2 - 1.2, grip + mid], [tool / 2 - lean / 2, grip + mid], [tool / 2 + lean / 2, 2 * grip + mid + 1], [0, 2 * grip + mid + 1]]).revolve();
let adapter = outside - inside;
part("adapter", adapter, "#e0b43c");

check(adapter.bodies == 1, "the two ends do not meet: use a thicker wall");
goal("weight < 60 g");
goal("Prints standing up", "height <= 150 mm");
