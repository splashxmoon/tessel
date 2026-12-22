/** The sums behind the airflow picture: tracing lines through the measured
 *  flow, where a rake sits, where the air spins, and the colours. Nothing is
 *  drawn here, so all of it runs under the tests. */
export type V3 = [number, number, number];
/** The flow as the core sends it: per cell vx, vy, vz over the wind speed and the
 *  pressure coefficient, x fastest. `origin` is the centre of cell 0, in mm. */
export type Grid = { dims: V3; origin: V3; cell: number; data: Float32Array };

export function parseField(buf: ArrayBuffer): Grid {
  const d = new Uint32Array(buf, 0, 3), f = new Float32Array(buf, 12, 4);
  return { dims: [d[0], d[1], d[2]], origin: [f[0], f[1], f[2]], cell: f[3], data: new Float32Array(buf, 28) };
}

/** The wind's axes, as the core names them: drag along the wind, lift along z
 *  (y when the wind blows along z), and the axis that is left. */
export function windAxes(direction: string) {
  const along = Math.max(0, "xyz".indexOf(direction[1])), sign = direction[0] === "-" ? -1 : 1;
  const up = along === 2 ? 1 : 2;
  return { along, sign, up, across: 3 - along - up };
}

/** Velocity over the wind speed at a point in mm, between the cells around it.
 *  Fills `out` and gives the speed, or -1 outside the measured space. */
export function velocity(g: Grid, x: number, y: number, z: number, out: Float32Array | number[]): number {
  const [nx, ny, nz] = g.dims, d = g.data;
  const gx = (x - g.origin[0]) / g.cell, gy = (y - g.origin[1]) / g.cell, gz = (z - g.origin[2]) / g.cell;
  if (!(gx >= 0 && gy >= 0 && gz >= 0 && gx <= nx - 1 && gy <= ny - 1 && gz <= nz - 1)) return -1;
  const i = Math.min(gx | 0, nx - 2), j = Math.min(gy | 0, ny - 2), k = Math.min(gz | 0, nz - 2);
  const fx = gx - i, fy = gy - j, fz = gz - k;
  let vx = 0, vy = 0, vz = 0;
  for (let c = 0; c < 8; c++) {
    const a = c & 1, b = (c >> 1) & 1, e = c >> 2;
    const w = (a ? fx : 1 - fx) * (b ? fy : 1 - fy) * (e ? fz : 1 - fz);
    if (w === 0) continue;
    const at = (((k + e) * ny + j + b) * nx + i + a) * 4;
    vx += w * d[at]; vy += w * d[at + 1]; vz += w * d[at + 2];
  }
  out[0] = vx; out[1] = vy; out[2] = vz;
  return Math.hypot(vx, vy, vz);
}

/** Slower than this the air is the body, or a place a line would never leave. */
const STILL = 0.02;

/** The real surface of the body, as triangles filed by the boxes of a grid
 *  they come near, so a line can keep outside it. The tunnel sees the body as
 *  cubes of its grid, and a line traced in that flow alone runs along the
 *  cubes and cuts into the smooth surface wherever it is rounder. */
export class Wall {
  private boxes = new Map<number, number[]>();
  private lo: V3 = [Infinity, Infinity, Infinity];
  private n: V3 = [1, 1, 1];
  /** `tris` is nine numbers per triangle, corners counter-clockwise seen from outside. */
  private tris: Float32Array;
  private size: number;
  constructor(tris: Float32Array, size: number) {
    this.tris = tris;
    this.size = size;
    const hi: V3 = [-Infinity, -Infinity, -Infinity];
    for (let i = 0; i < tris.length; i += 3) for (let k = 0; k < 3; k++) { this.lo[k] = Math.min(this.lo[k], tris[i + k] - size); hi[k] = Math.max(hi[k], tris[i + k] + size); }
    if (!(this.lo[0] < Infinity)) return;
    this.n = hi.map((v, k) => Math.ceil((v - this.lo[k]) / size) + 1) as V3;
    for (let t = 0; t < tris.length / 9; t++) {
      const a = [0, 1, 2].map((k) => Math.min(tris[t * 9 + k], tris[t * 9 + 3 + k], tris[t * 9 + 6 + k]));
      const b = [0, 1, 2].map((k) => Math.max(tris[t * 9 + k], tris[t * 9 + 3 + k], tris[t * 9 + 6 + k]));
      const c0 = a.map((v, k) => Math.floor((v - size - this.lo[k]) / size)), c1 = b.map((v, k) => Math.floor((v + size - this.lo[k]) / size));
      for (let z = c0[2]; z <= c1[2]; z++) for (let y = c0[1]; y <= c1[1]; y++) for (let x = c0[0]; x <= c1[0]; x++) {
        const key = (z * this.n[1] + y) * this.n[0] + x, l = this.boxes.get(key);
        if (l) l.push(t); else this.boxes.set(key, [t]);
      }
    }
  }

  /** Signed distance to the surface (negative inside), the nearest point on it
   *  and the way out there, for a point within reach; null further away. */
  near(p: V3): { dist: number; at: V3; out: V3 } | null {
    const c = p.map((v, k) => Math.floor((v - this.lo[k]) / this.size));
    if (c.some((v, k) => v < 0 || v >= this.n[k])) return null;
    const list = this.boxes.get((c[2] * this.n[1] + c[1]) * this.n[0] + c[0]);
    if (!list) return null;
    let best = Infinity, square = -1, side = 1, at: V3 = [0, 0, 0], face: V3 = [0, 0, 1];
    for (const t of list) {
      const T = this.tris, o = t * 9;
      const q = nearest(p, [T[o], T[o + 1], T[o + 2]], [T[o + 3], T[o + 4], T[o + 5]], [T[o + 6], T[o + 7], T[o + 8]]);
      const u = [T[o + 3] - T[o], T[o + 4] - T[o + 1], T[o + 5] - T[o + 2]], v = [T[o + 6] - T[o], T[o + 7] - T[o + 1], T[o + 8] - T[o + 2]];
      const n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]], nl = Math.hypot(n[0], n[1], n[2]) || 1;
      const d = [p[0] - q[0], p[1] - q[1], p[2] - q[2]], dd = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
      const f = (d[0] * n[0] + d[1] * n[1] + d[2] * n[2]) / nl, sq = dd > 0 ? Math.abs(f) / Math.sqrt(dd) : 1;
      // Ties are corners and edges several triangles share: the one facing the point most squarely tells the side.
      if (dd < best * (1 - 1e-5) || (dd <= best * (1 + 1e-5) && sq > square)) {
        best = dd; square = sq; at = q; side = f < 0 ? -1 : 1; face = [n[0] / nl, n[1] / nl, n[2] / nl];
      }
    }
    if (best === Infinity) return null;
    const dist = Math.sqrt(best);
    const out: V3 = dist > 1e-5 ? [(p[0] - at[0]) * side / dist, (p[1] - at[1]) * side / dist, (p[2] - at[2]) * side / dist] : face;
    return { dist: dist * side, at, out };
  }
}

/** The point of triangle a b c nearest to p (Ericson, 5.1.5). */
function nearest(p: V3, a: V3, b: V3, c: V3): V3 {
  const sub = (x: V3, y: V3): V3 => [x[0] - y[0], x[1] - y[1], x[2] - y[2]], dot = (x: V3, y: V3) => x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
  const go = (x: V3, d: V3, t: number): V3 => [x[0] + d[0] * t, x[1] + d[1] * t, x[2] + d[2] * t];
  const ab = sub(b, a), ac = sub(c, a), ap = sub(p, a), d1 = dot(ab, ap), d2 = dot(ac, ap);
  if (d1 <= 0 && d2 <= 0) return a;
  const bp = sub(p, b), d3 = dot(ab, bp), d4 = dot(ac, bp);
  if (d3 >= 0 && d4 <= d3) return b;
  const vc = d1 * d4 - d3 * d2;
  if (vc <= 0 && d1 >= 0 && d3 <= 0) return go(a, ab, d1 / (d1 - d3));
  const cp = sub(p, c), d5 = dot(ab, cp), d6 = dot(ac, cp);
  if (d6 >= 0 && d5 <= d6) return c;
  const vb = d5 * d2 - d1 * d6;
  if (vb <= 0 && d2 >= 0 && d6 <= 0) return go(a, ac, d2 / (d2 - d6));
  const va = d3 * d6 - d5 * d4;
  if (va <= 0 && d4 - d3 >= 0 && d5 - d6 >= 0) return go(b, sub(c, b), (d4 - d3) / (d4 - d3 + (d5 - d6)));
  const k = 1 / (va + vb + vc);
  return go(go(a, ab, vb * k), ac, vc * k);
}

/** One way along the flow from a point, in steps of half a cell, each steered
 *  by the flow at four places (Runge-Kutta 4). x, y, z and speed per point.
 *  With the body's `wall`, within a cell of the real surface the line goes the
 *  way the air a cell further out goes, less any part of that into the body,
 *  and it never ends a step inside, as the core's lines do. */
function march(g: Grid, seed: V3, way: 1 | -1, most: number, wall?: Wall | null): number[] {
  const h = g.cell * 0.5 * way, v = [0, 0, 0], out: number[] = [], gap = 0.15 * g.cell;
  let [x, y, z] = seed;
  const dir = (px: number, py: number, pz: number, o: number[]) => {
    const here = velocity(g, px, py, pz, v), w = wall?.near([px, py, pz]);
    if (w && w.dist < g.cell) {
      // The air a cell further out, turned along the surface.
      if (velocity(g, w.at[0] + w.out[0] * g.cell, w.at[1] + w.out[1] * g.cell, w.at[2] + w.out[2] * g.cell, v) < 0) {
        if (here < 0) return -1;
        velocity(g, px, py, pz, v);
      }
      const into = Math.min(0, v[0] * w.out[0] + v[1] * w.out[1] + v[2] * w.out[2]);
      v[0] -= into * w.out[0]; v[1] -= into * w.out[1]; v[2] -= into * w.out[2];
      const t = Math.hypot(v[0], v[1], v[2]);
      if (t < STILL) return -1;
      o[0] = v[0] / t; o[1] = v[1] / t; o[2] = v[2] / t;
      return here >= STILL ? here : t;
    }
    if (here < STILL) return -1;
    o[0] = v[0] / here; o[1] = v[1] / here; o[2] = v[2] / here;
    return here;
  };
  const off = () => {
    const w = wall?.near([x, y, z]);
    if (w && w.dist < gap) { x = w.at[0] + w.out[0] * gap; y = w.at[1] + w.out[1] * gap; z = w.at[2] + w.out[2] * gap; }
  };
  const a = [0, 0, 0], b = [0, 0, 0], c = [0, 0, 0], d = [0, 0, 0];
  for (let n = 0; n < most; n++) {
    const s = dir(x, y, z, a);
    if (s < 0) break;
    out.push(x, y, z, s);
    if (dir(x + a[0] * h / 2, y + a[1] * h / 2, z + a[2] * h / 2, b) < 0) break;
    if (dir(x + b[0] * h / 2, y + b[1] * h / 2, z + b[2] * h / 2, c) < 0) break;
    if (dir(x + c[0] * h, y + c[1] * h, z + c[2] * h, d) < 0) break;
    x += (h / 6) * (a[0] + 2 * b[0] + 2 * c[0] + d[0]);
    y += (h / 6) * (a[1] + 2 * b[1] + 2 * c[1] + d[1]);
    z += (h / 6) * (a[2] + 2 * b[2] + 2 * c[2] + d[2]);
    off();
  }
  return out;
}

/** The path of the air through a point: where it came from and where it goes. */
export function trace(g: Grid, seed: V3, most = 3 * (g.dims[0] + g.dims[1] + g.dims[2]), wall?: Wall | null): Float32Array {
  const back = march(g, seed, -1, most, wall), on = march(g, seed, 1, most, wall);
  const n = Math.max(0, back.length / 4 - 1), out = new Float32Array(n * 4 + on.length);
  // The way back is laid down in reverse, without the seed it shares.
  for (let i = 0; i < n; i++) for (let k = 0; k < 4; k++) out[i * 4 + k] = back[(n - i) * 4 + k];
  out.set(on, n * 4);
  return out;
}

export type Box = { lo: V3; hi: V3 };
/** The body's bounds in mm: the cells where nothing moves at all. */
export function bodyBox(g: Grid): Box | null {
  const [nx, ny] = g.dims, d = g.data, lo: V3 = [Infinity, Infinity, Infinity], hi: V3 = [-Infinity, -Infinity, -Infinity];
  for (let i = 0, n = d.length / 4; i < n; i++) {
    if (d[i * 4] !== 0 || d[i * 4 + 1] !== 0 || d[i * 4 + 2] !== 0) continue;
    const c = [i % nx, ((i / nx) | 0) % ny, (i / nx / ny) | 0];
    for (let k = 0; k < 3; k++) { if (c[k] < lo[k]) lo[k] = c[k]; if (c[k] > hi[k]) hi[k] = c[k]; }
  }
  if (lo[0] === Infinity) return null;
  const at = (c: V3, by: number) => c.map((v, k) => g.origin[k] + (v + by) * g.cell) as V3;
  return { lo: at(lo, -0.5), hi: at(hi, 0.5) };
}

/** Where a slice across axis `k` may go, in mm. Along the wind it reaches
 *  through the wake; across it, from one side of the body to the other with a
 *  little air beyond, so the whole slider moves through the build rather than
 *  through empty air or past what was measured. */
export function sliceRange(g: Grid, box: Box, k: number, direction: string): { from: number; to: number; way: "along" | "up" | "across" } {
  const w = windAxes(direction), lo = g.origin[k] - g.cell / 2, span = g.dims[k] * g.cell;
  const inLo = lo + g.cell, inHi = lo + span - g.cell, pad = Math.max((box.hi[k] - box.lo[k]) * 0.05, g.cell);
  const from = k === w.along ? inLo : Math.max(inLo, box.lo[k] - pad), to = k === w.along ? inHi : Math.min(inHi, box.hi[k] + pad);
  return { from, to, way: k === w.along ? "along" : k === w.up ? "up" : "across" };
}

/** A line of seeds, placed against the body. `along` is in body lengths from
 *  the nose (negative is ahead of it), `across` and `up` move its middle by
 *  that share of the body's width and height, `turn` leans it over in degrees
 *  and `length` is its reach in body heights. */
export type Rake = { along: number; across: number; up: number; turn: number; length: number };
export const RAKE: Rake = { along: -0.35, across: 0, up: 0, turn: 0, length: 1.5 };

export function rakeEnds(box: Box, direction: string, r: Rake): [V3, V3] {
  const ax = windAxes(direction), size = box.hi.map((v, k) => v - box.lo[k]), mid = box.hi.map((v, k) => (v + box.lo[k]) / 2);
  const c: V3 = [0, 0, 0];
  c[ax.along] = (ax.sign > 0 ? box.lo : box.hi)[ax.along] + ax.sign * r.along * size[ax.along];
  c[ax.across] = mid[ax.across] + r.across * size[ax.across];
  c[ax.up] = mid[ax.up] + r.up * size[ax.up];
  const half = (r.length * size[ax.up]) / 2, t = (r.turn * Math.PI) / 180;
  const a: V3 = [...c], b: V3 = [...c];
  a[ax.up] -= Math.cos(t) * half; b[ax.up] += Math.cos(t) * half;
  a[ax.across] -= Math.sin(t) * half; b[ax.across] += Math.sin(t) * half;
  return [a, b];
}

/** The lines through `count` points evenly along a rake. */
export function rakeLines(g: Grid, a: V3, b: V3, count: number, wall?: Wall | null): Float32Array[] {
  const out: Float32Array[] = [];
  for (let i = 0; i < count; i++) {
    const t = count > 1 ? i / (count - 1) : 0.5;
    const l = trace(g, [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t], undefined, wall);
    if (l.length >= 8) out.push(l);
  }
  return out;
}

/** Lines as the core sends them: a count, then per line its points and x, y, z, speed each. */
export function parseLines(buf: ArrayBuffer): Float32Array[] {
  const u = new Uint32Array(buf), f = new Float32Array(buf), out: Float32Array[] = [];
  for (let i = 0, at = 1; i < u[0]; i++) { const n = u[at++]; out.push(f.subarray(at, at + n * 4)); at += n * 4; }
  return out;
}

/** A scalar on a coarser lattice of the flow's cells. */
export type Volume = { dims: V3; origin: V3; cell: number; values: Float32Array };

/** Where the air spins more than it shears: Q = (|spin|² − |strain|²) / 2, in
 *  units of (wind speed / mm)². Positive in the core of a vortex. Cells next
 *  to the body are left out, where the wall makes its own. */
export function qCriterion(g: Grid, most = 900_000): Volume {
  const [nx, ny, nz] = g.dims, d = g.data, s = Math.max(1, Math.ceil(Math.cbrt((nx * ny * nz) / most)));
  const dims: V3 = [Math.floor((nx - 1) / s) + 1, Math.floor((ny - 1) / s) + 1, Math.floor((nz - 1) / s) + 1];
  const values = new Float32Array(dims[0] * dims[1] * dims[2]), h = 1 / (2 * s * g.cell);
  const solid = (a: number) => d[a] === 0 && d[a + 1] === 0 && d[a + 2] === 0;
  const sx = 4 * s, sy = 4 * nx * s, sz = 4 * nx * ny * s;
  // The outermost cells are where the measured space ends, not where the air spins.
  const e = Math.min(3, Math.floor((Math.min(...dims) - 1) / 4)) || 1;
  for (let k = e; k < dims[2] - e; k++) for (let j = e; j < dims[1] - e; j++) for (let i = e; i < dims[0] - e; i++) {
    const a = ((k * s * ny + j * s) * nx + i * s) * 4;
    if (solid(a) || solid(a - sx) || solid(a + sx) || solid(a - sy) || solid(a + sy) || solid(a - sz) || solid(a + sz)) continue;
    // du/dx du/dy du/dz, then v, then w
    const xx = (d[a + sx] - d[a - sx]) * h, xy = (d[a + sy] - d[a - sy]) * h, xz = (d[a + sz] - d[a - sz]) * h;
    const yx = (d[a + sx + 1] - d[a - sx + 1]) * h, yy = (d[a + sy + 1] - d[a - sy + 1]) * h, yz = (d[a + sz + 1] - d[a - sz + 1]) * h;
    const zx = (d[a + sx + 2] - d[a - sx + 2]) * h, zy = (d[a + sy + 2] - d[a - sy + 2]) * h, zz = (d[a + sz + 2] - d[a - sz + 2]) * h;
    values[(k * dims[1] + j) * dims[0] + i] = -0.5 * (xx * xx + yy * yy + zz * zz) - (xy * yx + xz * zx + yz * zy);
  }
  return { dims, origin: g.origin, cell: g.cell * s, values };
}

/** The size of the flow's spin, |curl v|, that all but one cell in 200 stay under: the
 *  top of the vorticity scale, in wind speeds per mm. */
export function vorticityTop(g: Grid): number {
  const [nx, ny, nz] = g.dims, d = g.data, n = nx * ny * nz, step = Math.max(1, Math.floor(n / 60_000)), seen: number[] = [];
  const sx = 4, sy = 4 * nx, sz = 4 * nx * ny, h = 1 / (2 * g.cell);
  for (let c = 0; c < n; c += step) {
    const i = c % nx, j = ((c / nx) | 0) % ny, k = (c / nx / ny) | 0, a = c * 4;
    if (!i || !j || !k || i === nx - 1 || j === ny - 1 || k === nz - 1) continue;
    if (d[a] === 0 && d[a + 1] === 0 && d[a + 2] === 0) continue;
    const x = (d[a + sy + 2] - d[a - sy + 2] - d[a + sz + 1] + d[a - sz + 1]) * h;
    const y = (d[a + sz] - d[a - sz] - d[a + sx + 2] + d[a - sx + 2]) * h;
    const z = (d[a + sx + 1] - d[a - sx + 1] - d[a + sy] + d[a - sy]) * h;
    seen.push(Math.hypot(x, y, z));
  }
  seen.sort((a, b) => a - b);
  return seen.length ? Math.max(seen[Math.floor(seen.length * 0.995)], 1e-9) : 1;
}

/** The positive values of a volume in order, thinned to a few thousand, to
 *  pick a level by how much of the flow it should take in. */
export function positives(v: Volume): Float32Array {
  const step = Math.max(1, Math.floor(v.values.length / 80_000)), out: number[] = [];
  for (let i = 0; i < v.values.length; i += step) if (v.values[i] > 0) out.push(v.values[i]);
  return Float32Array.from(out).sort();
}
export const quantile = (sorted: Float32Array, p: number) => (sorted.length ? sorted[Math.min(sorted.length - 1, Math.max(0, Math.floor(p * sorted.length)))] : 0);

// A cube cut into six tetrahedra around one diagonal; corners count x, then y, then z.
const TETS = [[0, 5, 1, 7], [0, 1, 3, 7], [0, 3, 2, 7], [0, 2, 6, 7], [0, 6, 4, 7], [0, 4, 5, 7]];

/** The surface where a volume passes `level`, as triangles with a normal per
 *  corner that points towards the lower side. Stops at `most` triangles. */
export function isosurface(v: Volume, level: number, most = 400_000): { positions: Float32Array; normals: Float32Array } {
  const [nx, ny, nz] = v.dims, q = v.values, pos: number[] = [], nor: number[] = [];
  const at = (i: number, j: number, k: number) => q[(k * ny + j) * nx + i];
  const grad = (i: number, j: number, k: number): V3 => [
    at(Math.min(i + 1, nx - 1), j, k) - at(Math.max(i - 1, 0), j, k),
    at(i, Math.min(j + 1, ny - 1), k) - at(i, Math.max(j - 1, 0), k),
    at(i, j, Math.min(k + 1, nz - 1)) - at(i, j, Math.max(k - 1, 0)),
  ];
  const val = new Float64Array(8), cut: number[] = [];
  const corner = (c: number, i: number, j: number, k: number): V3 => [i + (c & 1), j + ((c >> 1) & 1), k + (c >> 2)];
  for (let k = 0; k < nz - 1 && pos.length < most * 9; k++) for (let j = 0; j < ny - 1; j++) for (let i = 0; i < nx - 1; i++) {
    let above = 0;
    for (let c = 0; c < 8; c++) { const p = corner(c, i, j, k); val[c] = at(p[0], p[1], p[2]); if (val[c] >= level) above++; }
    if (above === 0 || above === 8) continue;
    for (const t of TETS) {
      const inside = t.filter((c) => val[c] >= level), outside = t.filter((c) => val[c] < level);
      if (!inside.length || !outside.length) continue;
      // Each edge from inside to outside is crossed once.
      cut.length = 0;
      for (const a of inside) for (const b of outside) {
        const f = (level - val[a]) / (val[b] - val[a]), p = corner(a, i, j, k), r = corner(b, i, j, k);
        const ga = grad(p[0], p[1], p[2]), gb = grad(r[0], r[1], r[2]);
        for (let m = 0; m < 3; m++) cut.push(v.origin[m] + (p[m] + (r[m] - p[m]) * f) * v.cell);
        const n = [0, 1, 2].map((m) => -(ga[m] + (gb[m] - ga[m]) * f)), l = Math.hypot(n[0], n[1], n[2]) || 1;
        cut.push(n[0] / l, n[1] / l, n[2] / l);
      }
      // Three crossings make one triangle, four make two that share an edge.
      const order = cut.length === 18 ? [0, 1, 2] : inside.length === 2 ? [0, 1, 2, 2, 1, 3] : [0, 1, 2];
      for (let o = 0; o < order.length; o += 3) {
        // Wound so the front of the triangle is the side its normals point to.
        const [A, B, C] = [order[o] * 6, order[o + 1] * 6, order[o + 2] * 6];
        const ux = cut[B] - cut[A], uy = cut[B + 1] - cut[A + 1], uz = cut[B + 2] - cut[A + 2], wx = cut[C] - cut[A], wy = cut[C + 1] - cut[A + 1], wz = cut[C + 2] - cut[A + 2];
        const facing = (uy * wz - uz * wy) * cut[A + 3] + (uz * wx - ux * wz) * cut[A + 4] + (ux * wy - uy * wx) * cut[A + 5];
        for (const e of facing < 0 ? [A, C, B] : [A, B, C]) { pos.push(cut[e], cut[e + 1], cut[e + 2]); nor.push(cut[e + 3], cut[e + 4], cut[e + 5]); }
      }
    }
  }
  return { positions: Float32Array.from(pos), normals: Float32Array.from(nor) };
}

/** Colours that read on a dark and on a light view: slow to fast. */
export const SPEED: [number, V3][] = [[0, [0.27, 0.36, 0.92]], [0.25, [0.16, 0.66, 0.9]], [0.5, [0.24, 0.76, 0.5]], [0.75, [0.93, 0.72, 0.2]], [1, [0.92, 0.31, 0.24]]];
/** Suction, the still air's own pressure, and pressure. */
export const PRESSURE: [number, V3][] = [[0, [0.17, 0.36, 0.9]], [0.5, [0.9, 0.9, 0.92]], [1, [0.91, 0.27, 0.22]]];
/** Calm to spinning hard. */
export const SPIN: [number, V3][] = [[0, [0.22, 0.24, 0.42]], [0.35, [0.45, 0.3, 0.75]], [0.7, [0.92, 0.42, 0.52]], [1, [0.99, 0.82, 0.45]]];

export function colourAt(stops: [number, V3][], t: number): V3 {
  t = Math.min(1, Math.max(0, t));
  let i = 1;
  while (i < stops.length - 1 && t > stops[i][0]) i++;
  const [a, ca] = stops[i - 1], [b, cb] = stops[i], f = (t - a) / (b - a);
  return [ca[0] + (cb[0] - ca[0]) * f, ca[1] + (cb[1] - ca[1]) * f, ca[2] + (cb[2] - ca[2]) * f];
}
/** The same colours for a legend drawn by the page. */
export const cssRamp = (stops: [number, V3][]) =>
  `linear-gradient(90deg, ${stops.map(([t, c]) => `rgb(${c.map((v) => Math.round(v * 255)).join(" ")}) ${t * 100}%`).join(", ")})`;
/** And for a shader: `vec3 name(float t)`. */
export function glslRamp(name: string, stops: [number, V3][]): string {
  const v = (c: V3) => `vec3(${c.map((x) => x.toFixed(3)).join(", ")})`;
  let s = `vec3 ${name}(float t) { t = clamp(t, 0.0, 1.0);`;
  for (let i = 1; i < stops.length; i++) {
    const [a, ca] = stops[i - 1], [b, cb] = stops[i];
    s += ` if (t <= ${b.toFixed(3)}) return mix(${v(ca)}, ${v(cb)}, (t - ${a.toFixed(3)}) / ${(b - a).toFixed(3)});`;
  }
  return `${s} return ${v(stops[stops.length - 1][1])}; }`;
}

/** Round numbers to mark an axis with, about `about` of them, covering lo to hi. */
export function ticks(lo: number, hi: number, about = 5): number[] {
  if (!(hi > lo)) return [lo];
  const raw = (hi - lo) / Math.max(1, about), mag = 10 ** Math.floor(Math.log10(raw)), r = raw / mag;
  const step = (r < 1.5 ? 1 : r < 3.5 ? 2 : r < 7.5 ? 5 : 10) * mag, out: number[] = [];
  for (let v = Math.ceil(lo / step - 1e-9) * step; v <= hi + step * 1e-9; v += step) out.push(+v.toPrecision(12));
  return out;
}
/** A number as short as it can be said without losing what matters. */
export function short(v: number, span = Math.abs(v)): string {
  if (v === 0 || Math.abs(v) < span * 1e-9) return "0";
  const a = Math.abs(span), digits = a >= 100 ? 0 : a >= 10 ? 1 : a >= 1 ? 2 : a >= 0.1 ? 3 : 4;
  return (+v.toFixed(digits)).toString().replace("-", "−");
}
