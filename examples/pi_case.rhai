// A case for a Raspberry Pi 4 or 5 size board: 85 x 56 mm, four M2.5 screws on 58 x 49 mm.
let wall = param("wall", 2.0, 1.6, 4.0);
let room = param("room above the board", 20.0, 16.0, 45.0);
let loose = param("room around it", 1.0, 0.5, 3.0);
let post = param("post height", 4.0, 3.0, 10.0);
let slots = count("vent slots", 8, 0, 12);

let board = [85.0, 56.0, 1.6];
let x = board[0] + 2 * loose;
let y = board[1] + 2 * loose;
let z = wall + post + board[2] + room;
let base = rounded_box(x + 2 * wall, y + 2 * wall, z, 4) - rounded_box(x, y, z, 2.5).move(0, 0, wall);
// The screws sit 3.5 mm in from the left end and the long sides.
let at = [[-39.0, -24.5], [19.0, -24.5], [-39.0, 24.5], [19.0, 24.5]];
for p in at { base += boss("M2.5", post + 1, "tap").move(p[0], p[1], wall - 1); }
// Open where the plugs are: network and USB at the right, power and screens in front, the card at the left.
let deck = wall + post;
base -= box(20, 53, room - 2).move(x / 2, 0, deck + 1);
base -= box(56, 20, 9).move(-9, -y / 2, deck + 0.5);
base -= box(20, 14, 5).move(-x / 2, 0, deck - 3.5);

let lid = rounded_box(x + 2 * wall, y + 2 * wall, wall, 4)
    + (rounded_box(x - fit("slide"), y - fit("slide"), 4, 2.3) - rounded_box(x - 4, y - 4, 10, 1.5).move(0, 0, -1)).move(0, 0, -4);
// The lip steps aside for the plugs.
lid -= box(20, 54, 6).move(x / 2, 0, -6);
if slots > 0 { lid -= slot(34, 2.4).extrude(20).rotate(0, 0, 90).move(0, 0, -10).move(-(slots - 1) * 3, 0, 0).repeat(slots, 6, 0, 0); }

part("base", base, "#4f6b8f");
part("lid", lid.move(0, 0, z), "#e08a3c");
part("board", box(board[0], board[1], board[2]).move(0, 0, deck), "#3d8f5f");
not_printed("board");
check(clash(base, lid.move(0, 0, z)) < 0.01, "the lid runs into the base");
goal("weight < 90 g");
goal("Slips behind a monitor", "size <= 100 x 70 x 40 mm");
