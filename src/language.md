Units are millimetres and degrees. Z is up. Statements end with `;`. The last expression is the model, or call `part(...)` for several coloured parts.

PARAMETERS (each becomes a slider)
  param("width", 40.0, 10.0, 120.0)     name, default, min, max -> decimal
  count("holes", 4, 1, 12)              the same, a whole number

  let half = width / 2;                 a size worked out from others; it follows them
  configurations("small", #{ "small": #{ "width": 40.0, "height": "width / 2" }, "large": #{ "width": 90.0 } });
                                        sets of values for one part, above the first param(). The first word says which is in
                                        use; a value in quotes is an equation of other sizes (_ for a space), + - * / ^ min max
                                        round sqrt sin cos. What a set leaves out keeps its own default

SOLIDS (centred in x and y, sitting on z = 0; sphere and torus are centred on the origin). r is a RADIUS here; every hole below takes a DIAMETER.
  box(x, y, z)          rounded_box(x, y, z, r)  upright edges rounded     soft_box(x, y, z, r)  all edges rounded
  cylinder(r, h)        cone(r_bottom, r_top, h)       tube(r_outer, r_inner, h)
  sphere(r)             torus(r_ring, r_tube)
  wedge(x, y, z)        a ramp, high at the left (-x); a thin one is a gusset       pyramid(sides, r, h)
  strut([x, y, z], [x, y, z], r)        a round bar with round ends between two points
  spring(r_coil, r_wire, pitch, turns)        a coil of round wire
  gyroid(x, y, z, cell, wall)           porous lattice block
  hull([a, b, ...])     union([a, b, ...])      nothing()   an empty solid

SKETCHES (flat outlines in x, y, centred on the origin)
  circle(r)   ellipse(rx, ry)   rect(w, h)   rounded_rect(w, h, r)   slot(length, width)  round ends, length over all
  hexagon(flats)   polygon([[x, y], ...])   teardrop(r)  a hole that prints lying down: its point is +y
  honeycomb(w, h, cell, wall)   the hexagon holes that fit in w x h, to cut as a vent or grille
  path([x, y]).line([x, y]).arc([x, y], r).close()   drawn point by point: .arc(end, r) curves to the left with radius r, to the
                        right when r < 0; .arc(middle, end) goes through a point; .spline([[x, y], ...]) runs smoothly through points.
                        End with .close() for an outline, or .thicken(width) for a strip along an open line
  svg(d, width)         outline from SVG path data: d is a path's d="..." or a list of them; width in mm, height follows,
                        turned upright and centred. svg(d, width, [x, y, w, h]) takes the viewBox as what is width wide and
                        centred, so paths of one logo made one by one still line up (use - to cut one from another)
  gear(module, teeth)   20 degree involute; mesh two at a distance of module * (teeth1 + teeth2) / 2, one turned half a tooth
  ring_gear(module, teeth, rim)   teeth inside; a gear runs in it at module * (ring - gear) / 2      rack(module, teeth, base)
  text("Hello", size)   bold letters, size being the height of a capital; .extrude() them, then join or cut
  a + b, a - b, a & b, hull([a, b]), .move(x, y), .rotate(deg), .scale(k), .mirror_x(), .mirror_y(), .offset(d), .fillet(r)
  .repeat(n, dx, dy)   .around(n)   .width .height .area
  .extrude(h)   .extrude(h, twist_degrees, top_scale)   .revolve()   .revolve(deg)
  .sweep([[x, y, z], ...])   carries the sketch along a smooth curve through the points (handles, cables); last point = first makes a ring
  .sweep([[x, y, z], ...], bend)   straight legs with true bends of that radius (pipes, tube frames)
  loft([sketch, ...], [z, ...])   blends from one outline to the next; each sketch without holes: subtract a second loft to hollow it
  revolve spins around the vertical axis: sketch x is the radius, sketch y becomes z.

DRAWN SKETCHES (held together by rules; the app opens and edits these by hand, so write them as a plain list)
  let plate = sketch("top", [
    line("base", [0, 0], [40, 0]), line("side", [40, 0], [40, 20]), line("back", [40, 20], [0, 0]), circle("hole", [28, 7], 3),
    coincident("base.end", "side.start"), coincident("side.end", "back.start"), coincident("back.end", "base.start"),
    fixed("base.start"), horizontal("base"), vertical("side"), length("base", width), length("side", width / 2), radius("hole", 3),
  ]);
  part("plate", plate.extrude(5));
  Where it lies: sketch([...]) in x, y; "top" (x, y), "front" (x, z) or "right" (y, z), also "bottom", "back", "left"; or on a face,
  sketch([x, y, z], [nx, ny, nz], [...]). .extrude(h) goes the way the plane faces, h < 0 into it; .revolve() spins about its y.
  Geometry, each with its own name; places are only a start, the rules settle them:
  point("p", [x, y])   line("a", [x, y], [x, y])   circle("c", [x, y], r)   arc("r", centre, start, end)  runs anticlockwise
  ellipse("e", centre, tip, other_half_width)   spline("s", [[x, y], ...])  last point = first closes it   guide(line(...))  never an outline
  Points of them: "a.start", "a.end", "c.centre", "e.tip", "s.p1", "s.p2"; also "origin", "x_axis" and "y_axis"
  Rules: coincident(p, q)  horizontal(a) or (p, q)  vertical  parallel(a, b)  perpendicular(a, b)  tangent(a, b)  equal(a, b)
  concentric(a, b)  midpoint(p, a)  symmetric(p, q, line)  collinear(a, b)  fixed(a)  on(p, curve)
  offset(b, a, d)  shifted(copy, a, dx, dy)  turned(copy, a, centre, deg)
  Sizes, any number or formula: length("a", v)  distance(p, q, v) or (p, "a", v)  distance_x  distance_y  angle("a", "b", v)  radius  diameter
  Without a value it only measures. .at([x, y]) after it says where the number is drawn. .free is how many ways are left to move.
  Closed areas are found by themselves, one inside another is a hole. An open outline or rules that cannot all hold stop the build and are named.

CAD FILES (STEP, STL, 3MF, OBJ, SVG and others that a person opened in the app; scripts can't open files themselves)
  import_part("motor 1f0a22c4.step", "shaft")   one part of the file, in mm, where the file has it. Keep file and part names as they are
  import_part("motor 1f0a22c4.step")   all its parts joined. Use them like any solid. A STEP part keeps its true curves
  An STL never says its unit: .scale(25.4) after it means it was drawn in inches
  A STEP export has true cylinders and curves for every part whose steps can all be followed: solids, sketches, extrude, revolve, sweep,
  loft, joins, cuts, moves, patterns, holes, rounds, bevels, shells. One step that can't be (hull, twist, threads, uneven scale) makes
  that part flat facets, and the export says which. Letters stay short straight pieces
  import_sketch("logo 1f0a22c4.svg", 40)   the dark areas of an SVG as an outline about the origin, here 40 mm wide; .extrude(2) raises it

COMBINING AND PLACING SOLIDS (each returns a new solid)
  a + b joins, a - b cuts, a & b keeps the overlap. + and - bind tighter than &, so write (a & b) + c
  .move(x, y, z)  .rotate(x, y, z)  about the ORIGIN, x first, then y, then z: rotate before you move. cylinder(r, h).rotate(0, 90, 0) runs
                  from x = 0 to x = h; .rotate(90, 0, 0) runs it from y = 0 to y = -h
  .at(p, n)             stands a solid made at the origin on point p with its z axis along n: cylinder(3, 9).at([20, 0, 5], [1, 0, 0])
  .scale(k)  .scale(x, y, z)  .mirror_x()  .mirror_y()  .mirror_z()
  .shell(wall)          hollow, closed all round. .shell(wall, [x, y, z], [nx, ny, nz]) leaves the face there open. For simple solids:
                        do it before holes and roundings
  .on_bed()             centre it and drop it onto z = 0
  .repeat(n, dx, dy, dz)   .grid(nx, ny, dx, dy)  centred   .around(n)   n copies spaced around the z axis
                        Repeat one cutter and subtract once; subtracting in a loop is slow
  .around(n, p, axis)   around any axis through p      .along([p, ...], n)   n copies spread evenly along a line of points
                        A last list leaves copies out, counted from 1: .repeat(6, 10, 0, 0, [3, 4])   .around(8, [2])
  .mirror(p, n)         mirrored across the plane through p that faces n
  .width .depth .height .volume .min_x .max_x .min_y .max_y .min_z .max_z

WORKING ON A FACE OR AN EDGE (p = [x, y, z], a point on it where it is now; n = [nx, ny, nz], the way the face looks)
  .round_edges("top", r)   .bevel_edges("bottom", size)   the outside edges "top", "bottom", "vertical" or "all"
  .round_edges([p, ...], r)   .bevel_edges([p, ...], size)   the edges at those points, each with all it runs on into smoothly;
                              outside edges are cut, inside corners are filled
  .push_face(p, n, d)         pull a face out by d, or press it in when d < 0; a round hole or a cylinder changes its radius
  .hole(p, n, diameter)       right through; .hole(p, n, diameter, depth) stops
  .counterbore(p, n, diameter, depth, wide, deep)   .countersink(p, n, diameter, depth, wide)   depth 0 goes right through
  .hole, .counterbore, .countersink and .screw_hole also take a list of points, all drilled at once:
      row(p, [dx, dy, dz], n)   ring(p, centre, axis, n)  p and its copies around the axis; a last list [2, 5] leaves some out
  .move_face(p, n, [dx, dy, dz])   move a flat face any way, its neighbours stretch along; a round hole or boss moves whole
  .draft([[p, n], ...], at, pull, deg)   lean faces for a mould: they turn about where they meet the plane through at,
                              narrowing along pull; deg < 0 widens. Before holes and roundings
  .rib([p, q], way, thick)    a web from the line p to q, going the way given until it meets the part
  .engrave("text", p, n, size, depth)   letters cut into a face, upright and the right way round; depth < 0 raises them
  .keep_side(p, n)            cut flat at p and keep the side n looks to
  These find the nearest face or edge, so write the point with the same sizes the shape uses: [0, -y / 2, z] stays right when y changes.

FACES, THREADS AND FREE SHAPES (p and n as above; a list of faces is [[p, n], ...])
  .delete_face(p, n)   .delete_face([[p, n], ...])   take a hole, boss, rounding or pocket away and close the shape; name all faces of a pocket
  .thicken_face(p, n, d)   .thicken_face([[p, n], ...], d)   a new solid as thick as d on that face, d < 0 on its inner side
  .shell(wall, [[p, n], ...])   several faces open. .shell(wall, [open faces], [[p, n, wall], ...])   some walls of their own thickness
  .split(p, n)                [front, back], cut by the plane through p that faces n. Works with a ref_plane: .split(mid.p, mid.n)
  .tapped(p, n, "M6")   .tapped(p, n, "M6", depth)   .tapped(p, n, "M6", depth, "real")   a threaded hole: the tap drill, with the thread
                              marked in the view and not cut, unless "real". depth 0 goes right through
  .thread_face(p, n, "M8")   .thread_face(p, n, "M8", length, "real")   the same on the wall of a rod or a hole, from the end nearest p
      Sizes for these and for .screw_hole: M1.6 to M24, inch "#4-40" to "1/2-20"; "M8x1" is a fine pitch, for threads only
  .wrap(sketch, p, n, depth)   .wrap(sketch, p, n, depth, turn)   a sketch, text() or svg() laid on a flat, round or cone-shaped face
                              and cut in by depth, or raised when depth < 0. Its lengths stay true on the round
  .fill_face(p, n, step, edge, "hex")   places that fill a flat face in rows, none nearer its rim than edge; or "square"
  .fill_holes(p, n, d, step, edge, "hex")   the same drilled through, edge being the material left at the rim; a last number is the depth
  .at_each([p, ...])   .at_each([p, ...], n)   a copy at each place, with n stood up along it
  .along([p, ...], n, "turn")   copies that turn with the line
  sketch.sweep(path, #{ twist: deg, scale: k, bend: r })   turns and grows evenly to the end. #{ guide: [p, ...] } has a point of the outline
                              follow a second line instead. bend keeps the path straight with corners of that radius
  loft([sketch.at(p, n), ...])   loft([...], #{ smooth: false, start: 1, end: 1 })   through outlines on any planes. start and end say how
                              strongly it leaves the first and meets the last straight on. loft([sketches], [z, ...], #{...}) too
  .face_outline(p, n)   .section(p, n)   .shadow(p, n)   a flat face, the cut through a plane, or the outline seen along n, as a sketch
                              that lies there: .extrude(h) and loft() start from it
  TOOLS EXAMPLE: a grip on a vented foot
  let r = 12.0;
  let foot = box(60, 40, 8);
  let top = [0, 0, 1];
  foot = foot.fill_holes([0, 0, 8], top, 4, 7, 3, "hex");
  let grip = loft([rect(40, 26).at([0, 0, 7], top), circle(r).at([0, 0, 24], top), circle(r).at([0, 0, 50], top)]);
  grip = grip.wrap(text("Tessel", 6), [0, -r, 38], [0, -1, 0], 0.6);
  grip = grip.tapped([0, 0, 50], top, "M8", 16);
  part("foot", foot + grip, "#7aa2d6");
  part("lamp ring", rect(4, 2).sweep([[40, 0, 0], [40, 0, 40]], #{ twist: 360 }), "#e08a3c");

STANDARD HARDWARE (sizes "M2" "M2.5" "M3" "M4" "M5" "M6" "M8" "M10" "M12"; use these, never sizes from memory)
  .screw_hole(p, n, "M4", kind)   .screw_hole(p, n, "M4", kind, depth)   the right hole for a real screw, through unless depth is given:
      "clear" passes freely   "close" passes closely   "cap" with room for a socket head   "countersunk" for a flat head
      "tap" the screw cuts its own thread in plastic, M5 at most   "insert" for a heat-set insert   "thread" drill size for a cut thread
  screw_cut("M4", kind, depth)    the same as a cutter: mouth at z = 0, going down        nut_trap("M4")  nut_trap("M4", depth)   a hexagon
      pocket, going down      bearing_seat("608")   a pocket with a shoulder for a bearing, going down
  boss("M3", height, kind)        a post with its hole at the top, for "insert", "tap" or "clear"
  screw("M4", length)  screw("M4", length, "countersunk")  or "hex": head up, underside at z = 0      nut("M4")   washer("M4")
  bearing("608")   623 624 625 608 6000-6004 6200-6203. Show hardware as parts of their own to check it fits, and mark them not_printed()
  metric("M4")  gives .d .pitch .close .clear .tap .head_d .head_h .key .nut .nut_h .washer_d .washer_h .sunk_d .insert_d
  bearing_size("608")  gives .bore .od .width
  metric_thread("M8", length)     a real outside thread; metric_thread(d, pitch, length) for any size
  thread_cut("M8", length)        what to subtract for its nut, 0.4 mm looser; thread_cut(d, pitch, length, looser)
  screw_thread(diameter, pitch, length)   a rounder thread for jars and knobs; its nut: cut screw_thread(d + 0.4, pitch, length)
  fit("slide")                    printed clearance on a DIAMETER or width: "press" 0.05, "snug" 0.2, "slide" 0.3, "loose" 0.5
  snap_hook(length, width, thick, catch)   a spring arm standing up, catching towards +x, root rounded, underside of the catch at z = length
  snap_strain(length, thick, catch)   its strain in percent: keep below 1.5 for one use, 0.9 for daily use in PLA or PETG
  oring_groove(r, cord)           a face groove going down from z = 0 for 1.78, 2.62 or 3.53 mm cord

ENGINEERING FITS AND MATERIALS (for parts that are machined, moulded or bought, not printed)
  iso_fit("H7/g6", 25)   an ISO 286 fit on a nominal diameter: .hole_min .hole_max .shaft_min .shaft_max .clearance_min .clearance_max,
                        .hole and .shaft (middle of each zone, to model with) and .kind (clearance, transition or interference).
                        Holes D E F G H JS, shafts d e f g h js k m n p, grades 5 to 11, up to 500 mm. Common: H7/g6 sliding, H7/h6
                        locating, H7/k6 transition, H7/p6 press, H8/f7 running, H11/d11 loose
  made_of("bracket", "6061")   what a part is made of: its weight is measured in it. 6061 7075 5052 aluminium, 304 316 stainless,
                        1018 4140 steel, cast iron, brass, titanium, POM (Delrin), PA6, PA12, PC, ABS, PEEK, PLA, PETG, ASA,
                        A36 S355 17-4PH steel, copper, magnesium, zinc, PP, HDPE, acrylic, PVC, PTFE, TPU, carbon filled filament, pine,
                        fir, oak, plywood, MDF, G10, carbon fibre, and the person's own by name. Wood and laminates have no strength test
  material_data("6061")   gives .name .density (g/cm3) .e_gpa .yield_mpa .made, for working out stiffness and strength
  calc("beam", #{ ... })   a quick sum from a textbook, to size a part before it is tested: beam bolt shaft bearing gears spring press belt
                        oring heatsink, and for circuits track via impedance wire led divider filter battery regulator. What is left out has a usual value; a wrong name in the map is answered with the right ones.
                        Gives a map with each figure by name; .withheld lists those it cannot give, and why

THE CIRCUIT BOARD of this project, from its Electronics tab. The model follows when the board changes.
  place_board([x, y, z])   puts it in the model with its components, to see and to check a case against; they are left out of prints.
                        The board's underside is at z, its own origin at x, y. Once per script. place_board([x, y, z], [rx, ry, rz]) turns
                        it about its origin first. Move it here and not with a mate
  board([x, y, z])      the same figures and solids, with nothing put in the model
                        Both give .outline (a sketch of its edge, not moved) .width .depth .thickness .middle .bottom .top (heights of its
                        faces when it lies flat) .tallest (highest part above the front) .below (what sticks out under the back) .solid
                        .parts   each #{ name, solid, at, height }
                        .holes   each #{ at, d, screw, way }: at on the underside, screw is the largest that passes, "M3", or ""
                        .openings   each #{ name, at, way, width, height, cut }: the mouth of a connector; subtract .cut from the walls.
                        A part's field "opening" is "side", "top" or "none" where the usual is not right
  let b = place_board([0, 0, 7]);                    a floor of 2 mm, and 5 mm under the board
  let walls = b.outline.offset(3).extrude(20) - b.outline.offset(1).extrude(20).move(0, 0, 2);
  for h in b.holes { if h.screw != "" { walls += boss(h.screw, 5, "tap").move(h.at[0], h.at[1], 2); } }
  for o in b.openings { walls -= o.cut; }

AIR (noses point to -x, the air goes to +x)
  naca("2412", chord)   a sketch, leading edge at x = 0, chord along +x, thickness along y; 4 or 5 digits. Your own section: a list of
                        [x, y] from the tail over the top to the nose and back underneath, wherever a code is asked for
  wing([[y, chord, back, up, twist, "2412"], ...])   one side of a wing through stations going outwards along +y: back moves the leading
                        edge to +x, up is dihedral, twist > 0 lifts the nose. The other side is its .mirror_y()
  wing_size([...the same stations])   gives .area .span .aspect .mac .mac_x .mac_y .quarter_x for that one side
  propeller([[radius, chord, angle], ...], blades, hub_r, hub_h, "4412")   turns anticlockwise seen from above and blows down;
                        angle for a pitch P is atan(P / (2 * PI * radius)); start inside the hub
  nose("ogive", length, r)   or "von karman", "haack", "elliptic", "cone": tip up        naca_duct(length, width, depth)   an inlet to cut
                        into a flat top at z = 0, lip at x = 0

PLANES, AXES AND MATES
  let mid = ref_plane("Middle", p, n);   ref_axis("Bore", p, d)   drawn in the view, never printed. mid.p and mid.n are its point
                              and direction: .keep_side(mid.p, mid.n)   .mirror(mid.p, mid.n)
  mate(kind, "pin", p, n, "plate", q, m)   brings the first part to the second. p and q are points on their faces and n and m the way
                              those look, both as the parts were made, before any mate. The nearest face is found, so mates follow
                              sizes. A round face is picked on its wall. Parts no mate names first stay where they are
      "coincident" flat faces lie on each other   "flush" they lie in one plane, looking the same way   "concentric" one axis
      "distance" ends with mm, "angle" with 0 to 180 degrees, 0 being face to face   "tangent" "parallel" "perpendicular"
      "seated" one axis, both looking the same way: a screw in its hole. A last word "flipped" turns the first part the other way round:
      mate("distance", "lid", p, n, "base", q, m, 5, "flipped")
  rests_at("pin", [x, y, z], [rx, ry, rz])   where a part stands within what its mates leave free. The window writes it after a drag
  Mates place parts once, when the model is built; joints (under MOTION) then move them from there. Write joints for the placed parts.
  Prefer mates to numbers worked out by hand when one part sits on or in another.

CATALOGUE AND BILL OF MATERIALS
  part("screw 1", stock("ISO 4762", "M4x12"))   a bought part in its standard size, left out of prints, named and weighed in the bill.
                              Families: ISO 4762 (socket head), ISO 7380-1 (button), ISO 10642 (countersunk), ISO 4017 (hex), ISO 7045,
                              ISO 4026, ASME B18.3 (inch, "1/4-20x3/4"), nuts ISO 4032, ISO 4035, DIN 985, ASME B18.2.2, washers ISO 7089,
                              ISO 7093-1, ASME B18.21.1, RX (heat-set insert), ISO 2338 (dowel), DIN 471 and DIN 472 (circlips),
                              AS568 (O-ring), ISO 15 (bearing, "608"), LM-UU, ISO 3547, T-slot ("2020x300"), Corner bracket, MGN, MGN block,
                              Smooth rod, Tr8, Spur gear, GT2 pulley, GT2 belt, Compression spring, NEMA ("NEMA 17"), Servo, Board.
                              A wrong size is refused with the ones there are; never invent one
  bought("pump", "maker and number")   a part you modelled is bought in   remark("lid", "anodise black")   a note in the bill
  assembly("gearbox", ["housing", "shaft", "M4 screws"])   parts, or other assemblies, that are built as one
  build_step(["base", "motor"], "Press the motor in")   one step of putting it together, in order. Without any, an order is worked out

PARTS, CHECKS AND MESSAGES
  part("lid", solid)   part("lid", solid, "#e08a3c")   print("text")
  not_printed("motor")        parts of that name are only there to see and to check fits: bought hardware, stand-ins. Left out of prints
                              and print files; STEP export keeps every part
  check(condition, "message")   stops the build with your message when it is not so. Use it for what must hold at every slider setting:
                              check(clash(lid, base) < 0.01, "the lid runs into the base")
  clash(a, b)  shared volume    gap(a, b)  smallest distance    solid.bodies  separate pieces
  made("leg", 2)              the second part named "leg" so far; redo("leg", 2, solid) puts another solid in its place (add a colour
                              to change that too), drop_part("leg", 2) takes it out,
                              rename_part("leg", 2, "back leg") names it. The number can be left out for the first

SHEET METAL (one flat sheet, bent; the flat pattern is kept exact, holes across bends too)
  sheet_metal(outline, thickness)       the base, lying on z = 0. sheet_metal(outline, thickness, #{ radius: 2, k: 0.4, relief: "square",
                        corner: "closed", gap: 0.2 })   radius is inside, one thickness if left out. For the bends give one of k,
                        rule: "DIN 6935", deductions: [[radius, angle, value], ...] or allowances: [...] from the shop's table;
                        otherwise usual K factors. relief: square, round, tear. corner: closed, overlap, open
  .flange([x, y, z], height)   bends up a wall along the straight edge nearest the point; height is measured outside. The outline is the
                        outside size. .flange(p, height, angle)   angle < 0 goes down
                        .flange(p, height, #{ angle: 90, radius: 2, at: "inside", inset: [5, 5], width: 30, outline: sketch })
                        at: "outside" puts the wall outside the edge, "bend" starts the bend there; outline has x along the edge from
                        its middle and y up from the outside of the bend
  .hem([x, y, z], length)      folds an edge back on itself. .hem(p, length, "open", gap)   closed, open, teardrop or rolled
  .fold([x, y, z], [x, y, z], angle)   bends a flat part along a line on it; #{ angle: 90, radius: 2, moves: [x, y, z] } says which side goes
  .jog([x, y, z], [x, y, z], step)     a step up (or down, below 0) along a line; the same settings; as steep as fits, up to 90, if angle is left out
  .tab([x, y, z], width, out)   .tabs([x, y, z], n, width, out)   tabs that stick out of an edge      .slots_for(other, gap)   slots where another part passes
  - and .hole() cut the sheet and the flat pattern alike. + makes it an ordinary solid, so add nothing after bending
  as_sheet(solid)              a solid of one thickness as sheet metal: sharp corners get a radius, closed ones are cut open. Takes the settings above
  .unfolded()   laid flat       .folded(0.5)   half way         .flat_width   .flat_depth   size of the flat pattern
  SHEET EXAMPLE: a bracket with a hole that runs across its bend
  let t = 2.0;
  let s = sheet_metal(rect(80, 50), t, #{ radius: 2, k: 0.4 });
  s = s.flange([40, 0, 0], 40);
  s = s.flange([0, 25, 0], 12, #{ width: 40 });
  s = s.hem([-40, 0, 0], 8);
  s = s - box(14, 12, 14).move(40, 0, -5);
  part("bracket", s, "#9aa5b1");
  made_of("bracket", "steel");

FRAMES (standard bars along lines, cut to meet; the lines run through the middle of the bars)
  frame("SHS 40x40x3", lines)           lines is a list of points, or a list of such lists. Bars join where lines meet, and where one ends on another
                        #{ joint: "mitre", gap: 0, turn: 0 }   mitre, butt, cope (cut to the shape of the other) or none; gap is for the weld,
                        turn in degrees about the bar
  names                 SHS 40x40x3 and RHS 60x40x3 tube, CHS 48.3x3.2 pipe, L 50x50x5, UPE 100, IPE 100, HEA 100, T-slot 40x40, flat 40x5, rod 12.
                        " in" at the end takes inches: "SHS 2x2x0.12 in"
  .bars(name, lines)    more bars, of another profile too; same joints. .bars(name, lines, #{ turn: 90 })
                        #{ between: "square" } takes a line's two points to the middles of the bars nearest them, square to the second; "points" as given
  .joint([x, y, z], "butt")             another joint at one place. .joint(p, "butt", q)   the bar at q runs on, the others stop
  .turned([x, y, z], degrees)           turns one bar about itself
  .gusset([x, y, z], side, thickness)   a plate in each corner between bars there     .caps(thickness)   closes open tube ends
  Holes come last. Its cut list, with bars to buy, is under the shop check
  FRAME EXAMPLE: a workbench of square tube
  let w = param("length", 1200.0, 600.0, 2400.0);
  let d = param("depth", 600.0, 400.0, 900.0);
  let h = 800.0;
  let f = frame("SHS 40x40x3", [[0, 0, h], [w, 0, h], [w, d, h], [0, d, h], [0, 0, h]]);
  for x in [0.0, w] { for y in [0.0, d] { f = f.bars("SHS 40x40x3", [[x, y, 0], [x, y, h]]); } }
  f = f.bars("SHS 40x40x3", [[[0, 0, 200], [0, d, 200]], [[w, 0, 200], [w, d, 200]], [[0, d / 2, 200], [w, d / 2, 200]]]);
  f = f.caps(3);
  part("bench", f, "#5b6b7a");
  made_of("bench", "steel");

MOTION (parts by name, places as built; the Simulate workspace and the agent's motion run play it. Without any of this nothing moves)
  Joints: name, the part it hangs on, the part that moves, a point, an axis. "ground" is the world; fix("base") holds a part still.
  hinge("crank", "base", "wheel", [x, y, z], [0, 0, 1])   slider("bore", "base", "piston", [x, y, z], [1, 0, 0])
  cylindrical("bolt", "base", "bolt", [x, y, z], [0, 0, 1])   turns and slides
  ball("tip", "ground", "top", [x, y, z])   weld("stay", "a", "b", [x, y, z])
  Joints count from 0 as built, degrees or mm, right-handed about the axis; speeds are rpm or mm/s, efforts N m or N.
  gear_pair("j1", "j2", teeth1, teeth2)   two hinges in opposite turns; teeth2 < 0 for a ring gear. belt_pair("j1", "j2", d1, d2)
  rack_pair("hinge", "slider", pitch_radius)   screw_pair("j", lead)   a cylindrical joint advancing lead mm a turn
      For planet gears, hinge the sun, the ring and every planet to the carrier. "j:slide" means the sliding of a cylindrical joint
  motor_speed("j", speed)   motor_speed("j", speed, ramp_s)   motor_speed("j", speed, ramp_s, most_torque)
  motor_torque("j", nm)   motor_curve("j", [[0, 0.5], [3000, 0]])   [speed, torque] points, slowest first
  joint_limits("j", lo, hi)   joint_friction("j", nm)   joint_spring("j", stiffness, rest, damping)   N m/rad and N m s/rad with rest in
      degrees, or N/mm and N s/mm with it in mm
  spring_between("a", [x, y, z], "b", [x, y, z], n_per_mm, free_length, damping)   push_on("a", [x, y, z], [fx, fy, fz])  N
  twist_on("a", [tx, ty, tz])  N m      contact("a", "b", friction)   contact("a", "b", friction, bounce)   only these pairs push each other;
      every other pair that runs together is reported as a hit
  start_speed("j", speed)   launch("a", [mm/s in x, y, z], [rpm about x, y, z])   gravity([x, y, z])  m/s2, else 9.81 down
  motion_time(seconds)   motion_time(seconds, frames_per_second)   else 2 s at 100      motion_step(ms)   only to check or steady a run
  Give moving parts made_of(...): their weight comes from it.
  MOTION EXAMPLE: a crank and piston
  let r = 20.0; let rod = 60.0;
  part("crank", hull([cylinder(6, 4), cylinder(6, 4).move(r, 0, 0)]));
  part("rod", hull([cylinder(5, 4), cylinder(5, 4).move(rod, 0, 0)]).move(r, 0, 4.2));
  part("piston", box(20, 16, 4).move(r + rod, 0, 8.4));
  for p in ["crank", "rod", "piston"] { made_of(p, "6061"); }
  hinge("shaft", "ground", "crank", [0, 0, 0], [0, 0, 1]);
  hinge("big end", "crank", "rod", [r, 0, 4], [0, 0, 1]);
  hinge("small end", "rod", "piston", [r + rod, 0, 8], [0, 0, 1]);
  slider("bore", "ground", "piston", [r + rod, 0, 8], [1, 0, 0]);
  motor_speed("shaft", 300, 0.1);
  motion_time(1);

GOALS (what the design must do. They change nothing in the shape; Tessel checks them and tells pass, fail or unknown)
  goal("weight < 200 g");   goal("bend < 1 mm", held);   goal("Holds 50 kg on the hook", "safety >= 2", held);   a title may come first
  One figure, one of < <= > >=, one limit with its unit. A figure that needs a test takes that test's settings as a map:
  size <= 120 x 80 x 40 mm      along x, y and z as the model stands      width  depth  height   mm, cm or m      weight   g or kg
                        measured at once, on all that is made or on #{ part: "lid" }
  safety >= 2   bend < 1 mm   stress < 50 MPa      stress check: part, holds, loads, material, heat, moment, detail
  hottest < 60 C   coldest > 5 C                   heat run: part, watts, sources, surfaces, start_c, seconds, material, detail
  ringing > 120 Hz      the lowest speed at which it rings: part, holds, loads, material, detail
  folding >= 3          how many times the load could grow before a thin part folds: as for safety
  wall >= 1.2 mm        the thinnest wall, measured at once    cost < 5 USD   the material of the solid part, at a rough price
  ringing margin > 20 %     how far every speed at which it rings stays from those in avoid: [50, 120] (Hz); else as for ringing
  drag < 2 N   lift > 5 N   downforce > 5 N        wind tunnel, minutes long: speed (m/s), direction "+x", fluid "air" or "water", ground, cells
  no collisions         the movement of the joints under MOTION; seconds if not motion_time()
  holds: "Floor" (its lowest face) or #{ Box: #{ lo: [x, y, z], hi: [x, y, z] } } round the held patch of surface, a little larger than it
  loads: #{ Force: #{ at: [x, y, z], newtons: [x, y, z], spread_mm: r } } on the surface round a point   #{ Weight: #{ g: 1 } }
         #{ Torque: #{ at: p, newton_metres: [x, y, z], spread_mm: r } }   #{ Pressure: #{ lo: p, hi: q, pascals: n } }
  surfaces: #{ Film: #{ on: "All", w_m2k: 8, celsius: 25 } } air along it   #{ Fixed: #{ on: #{ Box: #{ lo: p, hi: q } }, celsius: 25 } }
  part is one part's name; without it all that is made counts as one piece. heat: true adds the heat of the goal about "hottest" on the
  same part. moment: 0.25 takes the loads of one part that far into the movement, without holds. detail is quick, normal or fine.
  Several goals with the same settings share one test, so keep the settings in a variable. Write places with the sizes the shape uses.
  GOALS EXAMPLE: a shelf bracket that carries 50 kg
  let deep = param("depth", 60.0, 30.0, 90.0);
  let thick = 8.0;
  let back = box(40, thick, 80).move(0, thick / 2, 0);
  let arm = box(40, deep, thick).move(0, -deep / 2, 80 - thick);
  // A sharp inside corner has no true highest stress, so its safety cannot be told: round it.
  part("bracket", (back + arm).round_edges([[0, 0, 80 - thick]], 8));
  made_of("bracket", "6061");
  let held = #{ part: "bracket",
    holds: [#{ Box: #{ lo: [-21, thick - 0.5, -1], hi: [21, thick + 0.5, 81] } }],
    loads: [#{ Force: #{ at: [0, -deep + 10, 80], newtons: [0, 0, -50 * 9.81], spread_mm: 8 } }] };
  goal("Holds 50 kg at the end", "safety >= 2", held);
  goal("bend < 1 mm", held);
  goal("weight < 200 g");
  goal("size <= 40 x 100 x 80 mm");

LANGUAGE (Rhai)
  let x = 1.0;   x += 2.0;   if a > b { } else { }   for i in 0..6 { }   fn rib(h) { box(2, 20, h) }
  Functions cannot see outer variables: pass everything in as arguments.
  7 / 2 is 3.5. sin, cos, tan take radians; sind, cosd, tand take degrees. PI is a constant. x.to_int() makes a whole number.
  These words cannot name a variable: case, thread, module, default, with, new, shared, match, use, var, static, go, sync, async, await.
  To cut cleanly, let the cutter stick out past the surface by 1 mm on each side. To join, let shapes overlap a little rather than just touch.

EXAMPLE: a bearing block, bolted down, with its bearing shown in place
  let w = param("width", 60.0, 50.0, 100.0);
  let axis = param("shaft height", 30.0, 22.0, 60.0);
  let deep = 20.0;
  let b = bearing_size("608");
  let block = rounded_box(w, deep, 10, 4) + box(b.od + 12, deep, axis) + cylinder(b.od / 2 + 6, deep).at([0, deep / 2, axis], [0, -1, 0]);
  block = block.bevel_edges("bottom", 0.6);
  // Seat from the front, open behind so the bearing can be pushed out.
  block -= bearing_seat("608").at([0, -deep / 2, axis], [0, -1, 0]) + cylinder(b.od / 2 - 2, 60).at([0, 30, axis], [0, -1, 0]);
  for x in [-1, 1] { block = block.screw_hole([x * (w / 2 - 7), 0, 10], [0, 0, 1], "M4", "cap"); }
  let race = bearing("608").at([0, -deep / 2 + b.width, axis], [0, -1, 0]);
  check(clash(block, race) < 0.01, "the bearing does not fit its seat");
  part("block", block, "#7aa2d6");
  part("608 bearing", race, "#c9ccd1");
  not_printed("608 bearing");
