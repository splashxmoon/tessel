//! The shaders, as text. What must match the CPU line by line (`collide`,
//! `Level::step_slab`, `eddies`, `pass_border`, `hand_down`, `hand_up`,
//! `far_field`, `start`) is written here once, with the nineteen directions
//! written out where speed matters.
//!
//! How the numbers lie: a grid's populations are in four buffers, because no
//! buffer may pass 4 GB: directions 0 to 4 in the first, 5 to 9 in the second
//! and so on, each direction whole after the other. A buffer holds more slabs
//! than the grid has: a step reads the populations at one height in it
//! (`from`, in slabs) and writes them at another (`to`), see `super::Runner`.

use super::super::{C, W, WALE, WALL_SHARE, opposite};
use std::fmt::Write;

/// Directions kept in one buffer.
pub const SHARE: usize = 5;
/// The buffers of a grid's populations.
pub const PARTS: usize = 4;
/// What 16-bit numbers are multiplied by: populations are small, and halves
/// lose digits below 0.00006.
const HALF_SCALE: f32 = 32768.0;

pub const BODY: u32 = 1;
pub const GROUND: u32 = 2;
pub const SLIPPERY: u32 = 4;
pub const OUTER: u32 = 8;

/// One dispatch's orders. The layout is WGSL's for a uniform.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Job {
    /// The grid, and the slab a dispatch starts at.
    pub n: [u32; 3],
    pub z0: u32,
    /// The cells it works out itself, and where in the buffers they lie.
    pub lo: [u32; 3],
    pub from: u32,
    pub hi: [u32; 3],
    pub to: u32,
    pub hole_lo: [u32; 3],
    pub flags: u32,
    pub hole_hi: [u32; 3],
    /// Cells the buffers hold of each direction.
    pub total: u32,
    /// The box of cells a dispatch goes over, where it does not go over all.
    pub box_lo: [u32; 3],
    pub speed: f32,
    pub box_n: [u32; 3],
    pub les: f32,
    /// The finer grid, for passing populations between the two.
    pub child_n: [u32; 3],
    pub child_from: u32,
    pub child_lo: [u32; 3],
    pub child_total: u32,
    pub child_at: [u32; 3],
    pub child_flags: u32,
    pub pivot: [f32; 3],
    /// Cells beside the body: the first of this dispatch and how many, and
    /// where their sums go.
    pub first: u32,
    /// The far field: the middle of the body, its dipole and its source.
    pub centre: [f32; 3],
    pub count: u32,
    pub dipole: f32,
    pub source: f32,
    pub uneven: f32,
    pub group: u32,
}

impl Job {
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: plain numbers in C layout, without gaps.
        unsafe { std::slice::from_raw_parts((self as *const Job).cast(), size_of::<Job>()) }
    }
}

const JOB: &str = "
struct Job {
    n: vec3<u32>, z0: u32,
    lo: vec3<u32>, from_: u32,
    hi: vec3<u32>, to: u32,
    hole_lo: vec3<u32>, flags: u32,
    hole_hi: vec3<u32>, total: u32,
    box_lo: vec3<u32>, speed: f32,
    box_n: vec3<u32>, les: f32,
    child_n: vec3<u32>, child_from: u32,
    child_lo: vec3<u32>, child_total: u32,
    child_at: vec3<u32>, child_flags: u32,
    pivot: vec3<f32>, first: u32,
    centre: vec3<f32>, count: u32,
    dipole: f32, source: f32, uneven: f32, group: u32,
}
@group(0) @binding(0) var<uniform> job: Job;
const BODY = 1u; const GROUND = 2u; const SLIPPERY = 4u; const OUTER = 8u;
fn has(flag: u32) -> bool { return (job.flags & flag) != 0u; }
fn own(p: vec3<u32>) -> bool { return all(p >= job.lo) && all(p < job.hi); }
fn in_hole(p: vec3<u32>) -> bool { return all(p >= job.hole_lo) && all(p < job.hole_hi); }
/// Where a cell lies among those of one direction, `up` slabs into them.
fn cell(p: vec3<u32>, up: u32) -> u32 {
    return ((p.z + up) * job.n.y + p.y) * job.n.x + p.x;
}
";

/// Collide: from v0 to v18, `tau` and `les` to o0 to o18, with `dr` the
/// density's change. The same sums in the same order as `cfd::collide`.
fn collide() -> String {
    let mut s = String::new();
    for i in (1..19).step_by(2) {
        let j = i + 1;
        writeln!(s, "let s{i} = v{i} + v{j}; let d{i} = v{i} - v{j};").unwrap();
    }
    s += "
let dr = v0 + (s1 + s3 + s5) + (s7 + s9 + s11) + (s13 + s15 + s17);
let inv = 1.0 / (1.0 + dr);
let jx = d1 + d7 + d9 + d11 + d13;
let jy = d3 + d7 - d9 + d15 + d17;
let jz = d5 + d11 - d13 + d15 - d17;
let exx = jx * jx * inv; let eyy = jy * jy * inv; let ezz = jz * jz * inv;
let exy = jx * jy * inv; let exz = jx * jz * inv; let eyz = jy * jz * inv;
let third = dr * (1.0 / 3.0);
let mxx = s1 + s7 + s9 + s11 + s13 - third - exx;
let myy = s3 + s7 + s9 + s15 + s17 - third - eyy;
let mzz = s5 + s11 + s13 + s15 + s17 - third - ezz;
let nxy = s7 - s9 - exy; let nxz = s11 - s13 - exz; let nyz = s15 - s17 - eyz;
let mean = (mxx + myy + mzz) * (1.0 / 3.0);
let nxx = mxx - mean; let nyy = myy - mean; let nzz = mzz - mean;
let size = sqrt(nxx * nxx + nyy * nyy + nzz * nzz + 2.0 * (nxy * nxy + nxz * nxz + nyz * nyz));
let t = 0.5 * (tau + sqrt(tau * tau + les * size * inv));
let keep = 1.0 - 1.0 / t;
let axx = 4.5 * (exx + keep * nxx); let ayy = 4.5 * (eyy + keep * nyy); let azz = 4.5 * (ezz + keep * nzz);
let axy = 9.0 * (exy + keep * nxy); let axz = 9.0 * (exz + keep * nxz); let ayz = 9.0 * (eyz + keep * nyz);
let base = dr - (axx + ayy + azz) * (1.0 / 3.0);
let ux = jx * inv; let uy = jy * inv; let uz = jz * inv;
let share = select(9.0, 0.0, has(BODY));
let xyy = share * (ux * eyy + keep * (2.0 * uy * nxy + ux * nyy));
let xzz = share * (ux * ezz + keep * (2.0 * uz * nxz + ux * nzz));
let xxy = share * (uy * exx + keep * (2.0 * ux * nxy + uy * nxx));
let yzz = share * (uy * ezz + keep * (2.0 * uz * nyz + uy * nzz));
let xxz = share * (uz * exx + keep * (2.0 * ux * nxz + uz * nxx));
let yyz = share * (uz * eyy + keep * (2.0 * uy * nyz + uz * nyy));
let qx = 3.0 * jx; let qy = 3.0 * jy; let qz = 3.0 * jz;
let o0 = (1.0 / 3.0) * base;
";
    for (i, even, odd) in [
        (1, "axx", "qx - (xyy + xzz)"),
        (3, "ayy", "qy - (xxy + yzz)"),
        (5, "azz", "qz - (xxz + yyz)"),
        (7, "axx + ayy + axy", "(qx + xyy) + (qy + xxy)"),
        (9, "axx + ayy - axy", "(qx + xyy) - (qy + xxy)"),
        (11, "axx + azz + axz", "(qx + xzz) + (qz + xxz)"),
        (13, "axx + azz - axz", "(qx + xzz) - (qz + xxz)"),
        (15, "ayy + azz + ayz", "(qy + yzz) + (qz + yyz)"),
        (17, "ayy + azz - ayz", "(qy + yzz) - (qz + yyz)"),
    ] {
        let (w, j) = (
            if i < 7 {
                "(1.0 / 18.0)"
            } else {
                "(1.0 / 36.0)"
            },
            i + 1,
        );
        writeln!(
            s,
            "let e{i} = base + ({even}); let h{i} = {odd};
let o{i} = {w} * (e{i} + h{i}); let o{j} = {w} * (e{i} - h{i});"
        )
        .unwrap();
    }
    s
}

/// The populations of a grid, bound from `binding` on, with a function to
/// read and one to write any of them. `name` tells two grids apart.
fn populations(half: bool, name: &str, binding: usize, total: &str) -> String {
    let ty = if half { "f16" } else { "f32" };
    let mut s = String::new();
    for g in 0..PARTS {
        writeln!(
            s,
            "@group(0) @binding({}) var<storage, read_write> {name}{g}: array<{ty}>;",
            binding + g
        )
        .unwrap();
    }
    let (mut read, mut write) = (String::new(), String::new());
    for g in 0..PARTS {
        let case = if g + 1 == PARTS {
            "default".to_string()
        } else {
            format!("case {g}u")
        };
        writeln!(
            read,
            "{case}: {{ return {}; }}",
            decode(half, &format!("{name}{g}[k]"))
        )
        .unwrap();
        writeln!(write, "{case}: {{ {name}{g}[k] = {}; }}", encode(half, "v")).unwrap();
    }
    write!(
        s,
        "
fn {name}_get(i: u32, at: u32) -> f32 {{
    let k = (i % {SHARE}u) * {total} + at;
    switch i / {SHARE}u {{ {read} }}
}}
fn {name}_put(i: u32, at: u32, v: f32) {{
    let k = (i % {SHARE}u) * {total} + at;
    switch i / {SHARE}u {{ {write} }}
}}
"
    )
    .unwrap();
    s
}

fn decode(half: bool, v: &str) -> String {
    if half {
        format!("(f32({v}) * {:?})", 1.0 / HALF_SCALE)
    } else {
        v.into()
    }
}

fn encode(half: bool, v: &str) -> String {
    if half {
        format!("f16(({v}) * {HALF_SCALE:?})")
    } else {
        v.into()
    }
}

/// One direction of one cell, straight from its buffer.
fn slot(i: usize, at: &str) -> String {
    format!("f{}[{}u * job.total + {at}]", i / SHARE, i % SHARE)
}

fn tables() -> String {
    let list = |v: Vec<String>| v.join(", ");
    let down = |i: usize| {
        let c = C[i];
        C.iter().position(|d| *d == [c[0], c[1], -c[2]]).unwrap()
    };
    format!(
        "const DIR = array<vec3<i32>, 19>({});
const OPP = array<u32, 19>({});
const FLIP = array<u32, 19>({});
const WEIGHT = array<f32, 19>({});
",
        list(
            C.iter()
                .map(|c| format!("vec3<i32>({}, {}, {})", c[0], c[1], c[2]))
                .collect()
        ),
        list((0..19).map(|i| format!("{}u", opposite(i))).collect()),
        list((0..19).map(|i| format!("{}u", down(i))).collect()),
        list(W.iter().map(|w| format!("{w:?}")).collect()),
    )
}

/// What reaches a cell from direction `i`, the floor included, as
/// `Level::off_floor` has it.
const PULL: &str = "
fn pull(i: u32, p: vec3<u32>) -> f32 {
    let c = DIR[i];
    if (has(GROUND) && p.z == 1u && c.z == 1) {
        if (has(SLIPPERY)) {
            return f_get(FLIP[i], cell(vec3<u32>(vec3<i32>(p) - vec3<i32>(c.xy, 0)), job.from_));
        }
        return f_get(OPP[i], cell(p, job.from_)) + 6.0 * WEIGHT[i] * f32(c.x) * job.speed;
    }
    return f_get(i, cell(vec3<u32>(vec3<i32>(p) - c), job.from_));
}
";

/// The velocity and the change of density a cell holds.
fn flow() -> String {
    let mut s = String::from("fn flow(at: u32) -> vec4<f32> {\n");
    for i in 0..19 {
        writeln!(s, "let v{i} = f_get({i}u, at);").unwrap();
    }
    let sum = |axis: usize| {
        (0..19)
            .filter(|i| C[*i][axis] != 0)
            .map(|i| format!("{} v{i}", if C[i][axis] > 0 { "+" } else { "-" }))
            .collect::<String>()
    };
    let all: Vec<String> = (0..19).map(|i| format!("v{i}")).collect();
    write!(
        s,
        "let dr = {};
let j = vec3<f32>(0.0 {}, 0.0 {}, 0.0 {});
return vec4<f32>(j / (1.0 + dr), dr);
}}\n",
        all.join(" + "),
        sum(0),
        sum(1),
        sum(2)
    )
    .unwrap();
    s
}

fn head(half: bool) -> String {
    format!(
        "{}{JOB}{}",
        if half { "enable f16;\n" } else { "" },
        tables()
    )
}

/// The step of all cells that do not touch the body: `step`.
/// Bindings: populations, relaxation times, which cells to leave alone.
pub fn step(half: bool) -> String {
    let mut s = head(half) + populations(half, "f", 1, "job.total").as_str();
    s += "
@group(0) @binding(5) var<storage, read_write> taus: array<f32>;
@group(0) @binding(6) var<storage, read_write> mask: array<u32>;

/// The border: moved on, not collided, or on the outermost grid kept.
fn border(p: vec3<u32>, d: u32) {
    let stay = cell(p, job.from_);
    let first = select(0u, 1u, has(GROUND));
    if (has(OUTER) || p.z < first) {
        // The outlet's column is written by the cell before it.
        if (has(OUTER) && p.x == job.n.x - 1u && all(p.yz >= job.lo.yz) && all(p.yz < job.hi.yz)) { return; }
        for (var i = 0u; i < 19u; i++) { f_put(i, d, f_get(i, stay)); }
        return;
    }
    for (var i = 0u; i < 19u; i++) {
        let c = DIR[i];
        var come = vec3<i32>(p) - c;
        var v: f32;
        if (has(GROUND) && p.z == 1u && c.z == 1) {
            if (!has(SLIPPERY)) {
                f_put(i, d, f_get(OPP[i], stay) + 6.0 * WEIGHT[i] * f32(c.x) * job.speed);
                continue;
            }
            come.z = 1;
        }
        // Nothing comes from beyond the border: keep what is there.
        if (all(come >= vec3<i32>(0, 0, i32(first))) && all(come < vec3<i32>(job.n))) {
            v = pull(i, p);
        } else {
            v = f_get(i, stay);
        }
        f_put(i, d, v);
    }
}

@compute @workgroup_size(64, 1, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = vec3<u32>(id.x, id.y, id.z + job.z0);
    if (any(p >= job.n)) { return; }
    let d = cell(p, job.to);
    if (!own(p)) { border(p, d); return; }
    if (in_hole(p)) { return; }
    if (has(BODY)) {
        let k = cell(p, 0u);
        if (((mask[k >> 5u] >> (k & 31u)) & 1u) != 0u) {
";
    for i in 0..19 {
        writeln!(s, "{} = {};", slot(i, "d"), encode(half, "0.0")).unwrap();
    }
    s += "return; } }
    let here = cell(p, job.from_);
    let nx = job.n.x; let slab = job.n.x * job.n.y;
    let low = has(GROUND) && p.z == 1u;
";
    for (i, c) in C.iter().enumerate() {
        let mut at = String::from("here");
        for (step, name) in c.iter().zip(["1u", "nx", "slab"]) {
            match step {
                1 => write!(at, " - {name}").unwrap(),
                -1 => write!(at, " + {name}").unwrap(),
                _ => {}
            }
        }
        let plain = decode(half, &slot(i, &at));
        if c[2] == 1 {
            writeln!(
                s,
                "var v{i}: f32; if (low) {{ v{i} = pull({i}u, p); }} else {{ v{i} = {plain}; }}"
            )
        } else {
            writeln!(s, "let v{i} = {plain};")
        }
        .unwrap();
    }
    s += "let tau = taus[p.x]; let les = job.les;\n";
    s += &collide();
    for i in 0..19 {
        writeln!(s, "{} = {};", slot(i, "d"), encode(half, &format!("o{i}"))).unwrap();
    }
    s += "if (has(OUTER) && p.x + 2u == nx) {\n";
    for (i, w) in W.iter().enumerate() {
        let v = format!("o{i} - {w:?} * dr");
        writeln!(s, "{} = {};", slot(i, "d + 1u"), encode(half, &v)).unwrap();
    }
    s += "}\n}\n";
    s + PULL
}

/// The step of the cells that touch the body: `wall`. It works them out from
/// the same populations as `step` and overwrites the zeros that put there.
/// Bindings: populations, relaxation times, the cells, their links, the sums
/// of the force. A wall model finds its place here: a buffer with a row for
/// each of these cells, read beside `touches`.
pub fn wall(half: bool) -> String {
    let mut s =
        head(half) + populations(half, "f", 1, "job.total").as_str() + PULL + flow().as_str();
    write!(
        s,
        "
struct Touch {{ xy: u32, z_links: u32, first: u32 }}
struct Link {{ q: f32, nx: f32, ny: f32, nz: f32, dir_far: u32 }}
@group(0) @binding(5) var<storage, read_write> taus: array<f32>;
@group(0) @binding(6) var<storage, read_write> touches: array<Touch>;
@group(0) @binding(7) var<storage, read_write> links: array<Link>;
@group(0) @binding(8) var<storage, read_write> sums: array<vec4<f32>>;
struct Part {{ push: vec3<f32>, turn: vec3<f32>, press: vec3<f32> }}
var<workgroup> parts: array<Part, 64>;
const WALE2 = {:?};
const SHARE_LEFT = {WALL_SHARE:?};
",
        (WALE * WALE) as f32
    )
    .unwrap();
    s += "
fn speed_at(p: vec3<u32>) -> vec3<f32> { return flow(cell(p, job.from_)).xyz; }

/// The WALE eddy viscosity, from the velocities around a cell.
fn eddies(p: vec3<u32>) -> f32 {
    let ex = vec3<u32>(1u, 0u, 0u); let ey = vec3<u32>(0u, 1u, 0u); let ez = vec3<u32>(0u, 0u, 1u);
    var below: vec3<f32>;
    if (has(GROUND) && p.z == 1u) {
        let here = speed_at(p);
        if (has(SLIPPERY)) { below = here * vec3<f32>(1.0, 1.0, -1.0); }
        else { below = vec3<f32>(2.0 * job.speed, 0.0, 0.0) - here; }
    } else { below = speed_at(p - ez); }
    // gx: how fast each velocity changes along x.
    let gx = 0.5 * (speed_at(p + ex) - speed_at(p - ex));
    let gy = 0.5 * (speed_at(p + ey) - speed_at(p - ey));
    let gz = 0.5 * (speed_at(p + ez) - below);
    let gxx = gx.x; let gxy = gy.x; let gxz = gz.x;
    let gyx = gx.y; let gyy = gy.y; let gyz = gz.y;
    let gzx = gx.z; let gzy = gy.z; let gzz = gz.z;
    let sxy = 0.5 * (gxy + gyx); let sxz = 0.5 * (gxz + gzx); let syz = 0.5 * (gyz + gzy);
    let qxx = gxx * gxx + gxy * gyx + gxz * gzx;
    let qyy = gyx * gxy + gyy * gyy + gyz * gzy;
    let qzz = gzx * gxz + gzy * gyz + gzz * gzz;
    let qxy = gxx * gxy + gxy * gyy + gxz * gzy;
    let qyx = gyx * gxx + gyy * gyx + gyz * gzx;
    let qxz = gxx * gxz + gxy * gyz + gxz * gzz;
    let qzx = gzx * gxx + gzy * gyx + gzz * gzx;
    let qyz = gyx * gxz + gyy * gyz + gyz * gzz;
    let qzy = gzx * gxy + gzy * gyy + gzz * gzy;
    let third = (qxx + qyy + qzz) * (1.0 / 3.0);
    let dxx = qxx - third; let dyy = qyy - third; let dzz = qzz - third;
    let dxy = 0.5 * (qxy + qyx); let dxz = 0.5 * (qxz + qzx); let dyz = 0.5 * (qyz + qzy);
    let dd = dxx * dxx + dyy * dyy + dzz * dzz + 2.0 * (dxy * dxy + dxz * dxz + dyz * dyz);
    let ss = gxx * gxx + gyy * gyy + gzz * gzz + 2.0 * (sxy * sxy + sxz * sxz + syz * syz);
    let root = sqrt(dd);
    let bottom = ss * ss * sqrt(ss) + dd * sqrt(root);
    if (bottom > 1e-30) { return WALE2 * dd * root / bottom; }
    return 0.0;
}

@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) me: u32) {
    var part = Part(vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0));
    let k = group.x * 64u + me;
    if (k < job.count) { part = one(touches[job.first + k]); }
    parts[me] = part;
    workgroupBarrier();
    if (me == 0u) {
        var sum = parts[0];
        for (var i = 1u; i < 64u; i++) {
            sum.push += parts[i].push; sum.turn += parts[i].turn; sum.press += parts[i].press;
        }
        let at = 3u * (job.group + group.x);
        sums[at] += vec4<f32>(sum.push, 0.0);
        sums[at + 1u] += vec4<f32>(sum.turn, 0.0);
        sums[at + 2u] += vec4<f32>(sum.press, 0.0);
    }
}

fn one(touch: Touch) -> Part {
    var part = Part(vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0));
    let p = vec3<u32>(touch.xy & 0xffffu, touch.xy >> 16u, touch.z_links & 0xffffu);
    let here = cell(p, job.from_);
    let arm = vec3<f32>(p) - job.pivot;
    var f: array<f32, 19>;
    for (var i = 0u; i < 19u; i++) { f[i] = pull(i, p); }
    for (var k = 0u; k < (touch.z_links >> 16u); k++) {
        let l = links[touch.first + k];
        let i = l.dir_far & 31u;
        let o = OPP[i];
        let sent = f_get(o, here);
        var back = sent;
        if (l.q >= 0.5) {
            let k = 0.5 / l.q;
            back = k * sent + (1.0 - k) * f_get(i, here);
        } else if ((l.dir_far & 32u) != 0u) {
            let behind = cell(vec3<u32>(vec3<i32>(p) + DIR[i]), job.from_);
            back = 2.0 * l.q * sent + (1.0 - 2.0 * l.q) * f_get(o, behind);
        }
        f[i] = back;
        var push = vec3<f32>(DIR[o]) * (sent + back);
        // Off the floor and then the body: the floor takes the lift.
        let off_floor = has(SLIPPERY) && p.z == 1u && DIR[i].z == 1;
        if (off_floor) { push.z = 0.0; }
        let n = vec3<f32>(l.nx, l.ny, l.nz);
        var press = dot(push, n) * n;
        if (off_floor) { press.z = 0.0; }
        part.push += push;
        part.turn += cross(arm, push);
        part.press += press;
    }
    var tau = taus[p.x]; var les = job.les;
    if (les > 0.0) {
        tau += 3.0 * eddies(p);
        les *= SHARE_LEFT;
    }
    let d = cell(p, job.to);
";
    for i in 0..19 {
        writeln!(s, "let v{i} = f[{i}];").unwrap();
    }
    s += &collide();
    for i in 0..19 {
        writeln!(s, "{} = {};", slot(i, "d"), encode(half, &format!("o{i}"))).unwrap();
    }
    s + "return part;\n}\n"
}

/// `hand_down`: fill a box of the finer grid's border from this grid.
/// Bindings: this grid's populations, then the finer grid's.
pub fn down(half: bool) -> String {
    head(half)
        + populations(half, "f", 1, "job.total").as_str()
        + populations(half, "g", 1 + PARTS, "job.child_total").as_str()
        + "
@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id >= job.box_n)) { return; }
    let p = id + job.box_lo;
    // Counted from two cells ahead, so that halving rounds down.
    let mine = job.child_at + (p + 2u - job.child_lo) / 2u - 1u;
    let from_ = cell(mine, job.from_);
    let to = ((p.z + job.child_from) * job.child_n.y + p.y) * job.child_n.x + p.x;
    for (var i = 0u; i < 19u; i++) { g_put(i, to, f_get(i, from_)); }
}
"
}

/// `hand_up`: what left the finer grid, put where this grid will look.
/// Bindings as for `down`.
pub fn up(half: bool) -> String {
    head(half)
        + populations(half, "f", 1, "job.total").as_str()
        + populations(half, "g", 1 + PARTS, "job.child_total").as_str()
        + "
@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id >= job.box_n)) { return; }
    let p = id + job.box_lo;
    let a = vec3<i32>(job.hole_lo); let b = vec3<i32>(job.hole_hi);
    let here = cell(p, job.from_);
    let cx = job.child_n.x; let cs = cx * job.child_n.y;
    for (var i = 1u; i < 19u; i++) {
        var to = vec3<i32>(p) + DIR[i];
        var as_it_is = i;
        if (has(GROUND) && to.z < 1) {
            if (!has(SLIPPERY)) { continue; }
            to.z = 1;
            as_it_is = FLIP[i];
        }
        if (all(to >= a) && all(to < b)) { continue; }
        let first = vec3<u32>(vec3<i32>(job.child_lo) + 2 * (to - a));
        let at = ((first.z + job.child_from) * job.child_n.y + first.y) * cx + first.x;
        let v = g_get(as_it_is, at) + g_get(as_it_is, at + 1u)
            + g_get(as_it_is, at + cx) + g_get(as_it_is, at + cx + 1u)
            + g_get(as_it_is, at + cs) + g_get(as_it_is, at + cs + 1u)
            + g_get(as_it_is, at + cs + cx) + g_get(as_it_is, at + cs + cx + 1u);
        f_put(i, here, v / 8.0);
    }
}
"
}

/// The wind with no strain in it, as `cfd::populations` gives it.
const WIND: &str = "
fn wind(at: u32, dr: f32, u: vec3<f32>) {
    let rho = 1.0 + dr;
    let j = rho * u;
    let square = 4.5 * j * u;
    let cross_ = 9.0 * vec3<f32>(j.x * u.y, j.x * u.z, j.y * u.z);
    let base = dr - (square.x + square.y + square.z) * (1.0 / 3.0);
    for (var i = 0u; i < 19u; i++) {
        let c = vec3<f32>(DIR[i]);
        let even = dot(c * c, square) + dot(vec3<f32>(c.x * c.y, c.x * c.z, c.y * c.z), cross_);
        // Third order: away from the axes it adds, along them it takes off.
        let sum = dot(u, u);
        let across = c * c.yzx * c.yzx * u.yzx * u.yzx + c * c.zxy * c.zxy * u.zxy * u.zxy;
        let along = c * (vec3<f32>(sum) - u * u);
        let odd = 9.0 * select(-dot(j, along), dot(j, across), dot(c, c) > 1.5);
        f_put(i, at, WEIGHT[i] * (base + even + 3.0 * dot(c, j) + odd));
    }
}
";

/// `Level::start`. Bindings as for `step`, but the mask holds only
/// the cells in the body until this has run.
pub fn start(half: bool) -> String {
    head(half)
        + populations(half, "f", 1, "job.total").as_str()
        + WIND
        + "
@group(0) @binding(6) var<storage, read_write> solid: array<u32>;
fn part(bits: u32) -> f32 { return (f32(bits & 0xffffu) / 32768.0 - 1.0) * job.uneven; }
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = vec3<u32>(id.x, id.y, id.z + job.z0);
    if (any(p >= job.n)) { return; }
    let at = cell(p, job.from_);
    if (has(BODY)) {
        let k = cell(p, 0u);
        if (((solid[k >> 5u] >> (k & 31u)) & 1u) != 0u) {
            for (var i = 0u; i < 19u; i++) { f_put(i, at, 0.0); }
            return;
        }
    }
    let hash = ((p.x * 73856093u) ^ (p.y * 19349663u) ^ (p.z * 83492791u)) * 2654435761u;
    wind(at, 0.0, vec3<f32>(job.speed, 0.03 * job.speed + part(hash), 0.02 * job.speed + part(hash >> 16u)));
}
"
}

/// `Level::far_field` over a box of the outermost grid's border.
pub fn far(half: bool) -> String {
    head(half)
        + populations(half, "f", 1, "job.total").as_str()
        + WIND
        + "
@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id >= job.box_n)) { return; }
    let p = id + job.box_lo;
    let r = vec3<f32>(p) - job.centre;
    let r2 = dot(r, r);
    let r3 = r2 * sqrt(r2);
    let along = job.source / r3 - 3.0 * job.dipole * r.x / (r3 * r2);
    let u = job.speed * vec3<f32>(1.0 + job.dipole / r3 + along * r.x, along * r.y, along * r.z);
    wind(cell(p, job.from_), 1.5 * (job.speed * job.speed - dot(u, u)), u);
}
"
}

/// Add the flow of every cell to its running sum (binding 5).
pub fn average(half: bool) -> String {
    head(half)
        + populations(half, "f", 1, "job.total").as_str()
        + flow().as_str()
        + "
@group(0) @binding(5) var<storage, read_write> sum: array<vec4<f32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = vec3<u32>(id.x, id.y, id.z + job.z0);
    if (any(p >= job.n) || in_hole(p)) { return; }
    sum[cell(p, 0u)] += flow(cell(p, job.from_));
}
"
}

/// The square of the highest speed on a grid, as the bits of the number
/// (binding 5): for numbers above zero these sort as the numbers do, and
/// what is no number at all sorts above every speed.
pub fn fastest(half: bool) -> String {
    head(half)
        + populations(half, "f", 1, "job.total").as_str()
        + flow().as_str()
        + "
@group(0) @binding(5) var<storage, read_write> top: array<atomic<u32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = vec3<u32>(id.x, id.y, id.z + job.z0);
    if (!own(p) || in_hole(p)) { return; }
    let v = flow(cell(p, job.from_));
    var bits = bitcast<u32>(dot(v.xyz, v.xyz)) & 0x7fffffffu;
    bits = max(bits, select(0u, 0x7f800000u, (bitcast<u32>(v.w) & 0x7f800000u) == 0x7f800000u));
    if (bits > atomicLoad(&top[0])) { atomicMax(&top[0], bits); }
}
"
}

/// The flow of the cells in a list (binding 5) into another (binding 6).
pub fn gather(half: bool) -> String {
    head(half)
        + populations(half, "f", 1, "job.total").as_str()
        + flow().as_str()
        + "
@group(0) @binding(5) var<storage, read_write> list: array<u32>;
@group(0) @binding(6) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    // Two numbers, because a dispatch is at most 65,535 groups wide.
    let k = id.y * 65536u + id.x;
    if (k >= job.count) { return; }
    out[k] = flow(list[k] + job.from_ * job.n.x * job.n.y);
}
"
}
