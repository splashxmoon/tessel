// Two meshing spur gears, laid out at their working distance.
let m = param("module", 2.0, 1.0, 4.0);
let big = count("large teeth", 32, 12, 60);
let small = count("small teeth", 14, 8, 40);
let thick = param("thickness", 8.0, 3.0, 20.0);
let bore = param("bore", 5.2, 2.0, 12.0);

fn wheel(m, teeth, thick, bore) {
    gear(m, teeth).extrude(thick) + cylinder(bore + 3, thick + 4) - cylinder(bore / 2, 60).move(0, 0, -10)
}

let distance = m * (big + small) / 2;
let lighten = cylinder(m * big * 0.09, 60).move(m * big * 0.3, 0, -10).around(6);
part("driven", wheel(m, big, thick, bore) - lighten, "#6f9ceb");
// Half a tooth of turn, so the teeth fall into the gaps.
let turn = if small % 2 == 0 { 180 / small } else { 0 };
part("pinion", wheel(m, small, thick, bore).rotate(0, 0, turn).move(distance, 0, 0), "#f0a26b");
