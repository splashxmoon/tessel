//! A simple case to start from, written as script: a box that follows the
//! board's edge, posts at its holes, an opening at each connector and a lid.
use super::shape;
use crate::board::Design;

pub fn script(d: &Design) -> Result<String, String> {
    let b = shape::built(d)?;
    let screwed = b.holes.iter().any(|h| !h.screw.is_empty());
    // Room for what sticks out below, in half millimetres.
    let lift = ((b.below + 1.0) * 2.0).ceil().max(8.0) / 2.0;
    let holds = if screwed {
        "// Posts that screws cut their own thread into. \"insert\" makes room for heat-set inserts instead.
for h in circuit.holes {
  if h.screw != \"\" { base += boss(h.screw, lift, \"tap\").move(h.at[0], h.at[1], wall); }
}"
    } else {
        "// The board has no holes for screws, so it rests on a ledge all round.
base += (inside - circuit.outline.offset(-1.2)).extrude(lift).move(0, 0, wall);"
    };
    Ok(format!(
        r##"// A case round the circuit board. It follows the board when that changes on the Electronics tab.
let wall = param("case wall", 2.0, 1.2, 5.0);
let room = param("room round the board", 1.0, 0.3, 10.0);
let lift = param("height under the board", {lift:.1}, 2.0, 30.0);
let over = param("room above the parts", 1.5, 0.3, 40.0);
let lip = 2.0;
let circuit = place_board([0, 0, wall + lift]);
check(lift > circuit.below, "the legs under the board touch the floor of the case");
let inside = circuit.outline.offset(room);
// A screw head needs 3.5 mm, even where all parts are lower.
let tall = if circuit.tallest > 3.5 {{ circuit.tallest }} else {{ 3.5 }};
let high = circuit.top + tall + over;
let base = circuit.outline.offset(room + wall).extrude(high + lip) - inside.extrude(high + lip).move(0, 0, wall);
{holds}
// The lid has a rim that slides into the case.
let rim = circuit.outline.offset(room - fit("slide") / 2);
let lid = circuit.outline.offset(room + wall).extrude(wall).move(0, 0, high + lip);
lid += (rim - rim.offset(-1.2)).extrude(lip + 0.1).move(0, 0, high);
for o in circuit.openings {{ base -= o.cut; lid -= o.cut; }}
part("case", base, "#8d99a6");
part("lid", lid, "#b9c2cb");
"##
    ))
}
