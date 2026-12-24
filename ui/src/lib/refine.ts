/** Cutting a model's triangles up finely enough to bend. A flat face is two
 *  large triangles, and those can tilt but never curve. */

/** Halve edges until none is longer than `h`. An edge is always cut in its
 *  middle and only for its own length, so triangles that share one stay joined.
 *  Three corners a triangle, three numbers a corner; the normals follow. */
export function refine(pos: Float32Array, normal: Float32Array, h: number, most = 600_000): { pos: Float32Array; normal: Float32Array } {
  // A mesh that is finer than asked for stays as it is.
  most = Math.max(most, pos.length / 9);
  let n = count(pos, h, most);
  while (n > most) n = count(pos, (h *= 1.4), most);
  const out = new Float32Array(n * 9), side = new Float32Array(n * 9);
  let at = 0;
  // Each triangle on the stack: nine numbers of place, nine of normal.
  const stack: number[][] = [];
  for (let t = 0; t < pos.length; t += 9) {
    if (longest(pos, h, t) < 0) { out.set(pos.subarray(t, t + 9), at); side.set(normal.subarray(t, t + 9), at); at += 9; continue; }
    stack.push([...pos.subarray(t, t + 9), ...normal.subarray(t, t + 9)]);
    while (stack.length) {
      const v = stack.pop()!, e = longest(v, h);
      if (e < 0) {
        for (let i = 0; i < 9; i++) { out[at + i] = v[i]; side[at + i] = v[9 + i]; }
        at += 9;
        continue;
      }
      const a = e, b = (e + 1) % 3, c = (e + 2) % 3, one = v.slice(), two = v.slice();
      for (let k = 0; k < 3; k++) for (const o of [0, 9]) {
        const m = (v[o + a * 3 + k] + v[o + b * 3 + k]) / 2;
        one[o + b * 3 + k] = m;
        two[o + a * 3 + k] = m;
        one[o + c * 3 + k] = two[o + c * 3 + k] = v[o + c * 3 + k];
      }
      stack.push(one, two);
    }
  }
  return { pos: out, normal: side };
}
/** The edge (from corner i to the next) that is longest and longer than `h`, or -1. */
function longest(v: ArrayLike<number>, h: number, from = 0): number {
  let best = h * h, at = -1;
  for (let i = 0; i < 3; i++) {
    const j = from + ((i + 1) % 3) * 3, k = from + i * 3, d = (v[k] - v[j]) ** 2 + (v[k + 1] - v[j + 1]) ** 2 + (v[k + 2] - v[j + 2]) ** 2;
    if (d > best) { best = d; at = i; }
  }
  return at;
}
/** How many triangles that makes; it stops counting past `most`. */
function count(pos: Float32Array, h: number, most: number): number {
  let n = 0;
  const stack: number[][] = [];
  for (let t = 0; t < pos.length && n <= most; t += 9) {
    if (longest(pos, h, t) < 0) { n++; continue; }
    stack.push([...pos.subarray(t, t + 9)]);
    while (stack.length && n <= most) {
      const v = stack.pop()!, e = longest(v, h);
      if (e < 0) { n++; continue; }
      const a = e, b = (e + 1) % 3, one = v.slice(), two = v.slice();
      for (let k = 0; k < 3; k++) one[b * 3 + k] = two[a * 3 + k] = (v[a * 3 + k] + v[b * 3 + k]) / 2;
      stack.push(one, two);
    }
    stack.length = 0;
  }
  return n;
}
/** The same for lines, two ends each. */
export function refineLines(pos: Float32Array, h: number): Float32Array {
  const out: number[] = [];
  for (let i = 0; i < pos.length; i += 6) {
    const d = Math.hypot(pos[i + 3] - pos[i], pos[i + 4] - pos[i + 1], pos[i + 5] - pos[i + 2]);
    const n = 2 ** Math.min(10, Math.max(0, Math.ceil(Math.log2(d / h)))), p = (s: number) => { for (let k = 0; k < 3; k++) out.push(pos[i + k] + ((pos[i + 3 + k] - pos[i + k]) * s) / n); };
    for (let s = 0; s < n; s++) { p(s); p(s + 1); }
  }
  return new Float32Array(out);
}
