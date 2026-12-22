Units are millimetres and degrees. Z is up. Statements end with `;`. The last expression is the model, or call `part(...)` for several coloured parts.

PARAMETERS (each becomes a slider)
  param("width", 40.0, 10.0, 120.0)     name, default, min, max -> decimal
  count("holes", 4, 1, 12)              the same, a whole number

SOLIDS (centred in x and y, sitting on z = 0; sphere and torus are centred on the origin)
  box(x, y, z)          rounded_box(x, y, z, r)  upright edges rounded     soft_box(x, y, z, r)  all edges rounded
  cylinder(r, h)        cone(r_bottom, r_top, h)       tube(r_outer, r_inner, h)
  sphere(r)             torus(r_ring, r_tube)
  wedge(x, y, z)        a ramp, high at the left (-x)       pyramid(sides, r, h)
  spring(r_coil, r_wire, pitch, turns)        a coil of round wire
  screw_thread(diameter, pitch, length)       rounded screw thread; for a nut, cut screw_thread(d + 0.4, pitch, length)
  gyroid(x, y, z, cell, wall)           porous lattice block
  hull([a, b, ...])     union([a, b, ...])      nothing()   an empty solid

SKETCHES (flat outlines in x, y, centred on the origin)
  circle(r)   rect(w, h)   rounded_rect(w, h, r)   polygon([[x, y], ...])
  svg(d, width)         outline from SVG path data: d is a path's d="..." or a list of them; width in mm, height follows,
                        turned upright and centred. svg(d, width, [x, y, w, h]) takes the viewBox as what is width wide and
                        centred, so paths of one logo made one by one still line up (use - to cut one from another)
  naca("2412", chord)   leading edge at x = 0, chord along +x, thickness along y
  gear(module, teeth)   mesh two gears at a distance of module * (teeth1 + teeth2) / 2
  text("Hello", size)   bold letters, size being the height of a capital; .extrude() them, then join or cut
  a + b, a - b, a & b, .move(x, y), .rotate(deg), .offset(d), .fillet(r)
  .extrude(h)   .extrude(h, twist_degrees, top_scale)   .revolve()   .revolve(deg)
  .sweep([[x, y, z], ...])   carries the sketch along a smooth curve through the points (pipes, handles, cables)
  loft([sketch, ...], [z, ...])   blends from one outline to the next; each sketch without holes
  revolve spins around the vertical axis: sketch x is the radius, sketch y becomes z.

COMBINING AND PLACING SOLIDS (each returns a new solid)
  a + b joins, a - b cuts, a & b keeps the overlap
  .move(x, y, z)  .rotate(x, y, z)  .scale(k)  .scale(x, y, z)  .mirror_x()  .mirror_y()  .mirror_z()
  .shell(wall)          hollow, closed all round. .shell(wall, [x, y, z], [nx, ny, nz]) leaves the face there open. For simple solids
  .on_bed()             centre it and drop it onto z = 0
  .repeat(n, dx, dy, dz)   .around(n)   n copies spaced around the z axis
  .width .depth .height .volume .min_x .max_x .min_y .max_y .min_z .max_z

WORKING ON A FACE OR AN EDGE (p = [x, y, z], a point on it where it is now; n = [nx, ny, nz], the way the face looks)
  .round_edges([p, ...], r)   .bevel_edges([p, ...], size)   the edges at those points, each with all it runs on into smoothly;
                              outside edges are cut, inside corners are filled
  .push_face(p, n, d)         pull a face out by d, or press it in when d < 0; a round hole or a cylinder changes its radius
  .hole(p, n, diameter)       right through; .hole(p, n, diameter, depth) stops
  .counterbore(p, n, diameter, depth, wide, deep)   .countersink(p, n, diameter, depth, wide)   depth 0 goes right through
  .keep_side(p, n)            cut flat at p and keep the side n looks to
  These find the nearest face or edge, so write the point with the same sizes the shape uses: [0, -y / 2, z] stays right when y changes.

PARTS AND MESSAGES
  part("lid", solid)   part("lid", solid, "#e08a3c")   print("text")
  made("leg", 2)              the second part named "leg" so far; redo("leg", 2, solid) puts another solid in its place (add a colour
                              to change that too), drop_part("leg", 2) takes it out,
                              rename_part("leg", 2, "back leg") names it. The number can be left out for the first

LANGUAGE (Rhai)
  let x = 1.0;   x += 2.0;   if a > b { } else { }   for i in 0..6 { }   fn rib(h) { box(2, 20, h) }
  Functions cannot see outer variables: pass everything in as arguments.
  7 / 2 is 3.5. sin, cos, tan take radians; sind, cosd, tand take degrees. PI is a constant. x.to_int() makes a whole number.
  To cut cleanly, let the cutter stick out past the surface by 1 mm on each side.
