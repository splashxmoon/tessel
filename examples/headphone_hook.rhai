// A hook under the desk for headphones. It prints on its side, so the layers run along the bend.
let reach = param("reach", 62.0, 45.0, 90.0);
let drop = param("drop", 48.0, 35.0, 80.0);
let wide = param("width", 24.0, 20.0, 45.0);
let thick = param("thickness", 7.0, 5.0, 12.0);

// Drawn from the side: x runs away from the screws, y is up, the desk is at y = 0.
let plate = 46.0;
// Sharp inside corners are where a hook snaps, so every bend is a wide one.
let bend = 14.0;
let low = -drop;
let side = path([-plate, -thick / 2]).line([-bend, -thick / 2]).arc([0, -thick / 2 - bend], -bend).line([0, low + bend]).arc([bend, low], bend)
    .line([reach - 12, low]).arc([reach, low + 12], 12.0).line([reach, low + 16]).thicken(thick);
let hook = side.extrude(wide).rotate(90, 0, 0).move(0, wide / 2, 0);
for x in [-plate + 7, -plate + 23] { hook = hook.countersink([x, 0, -thick], [0, 0, -1], 4.2, 0, 8); }
part("hook", hook, "#7aa2d6");

let held = #{ part: "hook",
    holds: [#{ Box: #{ lo: [-plate - 1, -wide / 2 - 1, -0.5], hi: [-bend, wide / 2 + 1, 0.5] } }],
    loads: [#{ Force: #{ at: [reach * 0.6, 0, -drop + thick / 2], newtons: [0, 0, -20], spread_mm: 8 } }] };
goal("Stays up under 2 kg", "bend < 2 mm", held);
goal("weight < 60 g");
