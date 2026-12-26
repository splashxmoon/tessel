import assert from "node:assert/strict";
import { test } from "node:test";
import { ease, far, focus, framed, glide, glideFlat, pin, soft, turn, zoom, type Eye, type V3 } from "./camera.ts";

const near = (a: number, b: number, e = 1e-6) => assert.ok(Math.abs(a - b) < e, `${a} is not ${b}`);
/** Where a point falls on the picture: right, up. */
function seen(e: Eye, p: V3): [number, number] {
  const n = e.at.map((v, k) => v - e.to[k]) as V3, r = far(e), f = Math.hypot(n[0], n[1]), x: V3 = [-n[1] / f, n[0] / f, 0], z = n.map((v) => v / r) as V3;
  const y: V3 = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]], v = p.map((c, k) => c - e.at[k]) as V3, dot = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  return [dot(v, x) / -dot(v, z), dot(v, y) / -dot(v, z)];
}
const E: Eye = { at: [-60, -100, 70], to: [3, 4, 5] }, P: V3 = [20, -10, 12];

test("what is under the pointer stays there while turning, zooming and refocusing", () => {
  const [x, y] = seen(E, P);
  for (const e of [turn(E, P, 0.7, 0), turn(E, P, -2, 0.3), turn(E, P, 0.1, -0.4), zoom(E, P, 0.2), zoom(E, P, 6), focus(E, P)]) { const q = seen(e, P); near(q[0], x); near(q[1], y); }
});
test("turning keeps the distance and stops at the poles", () => {
  const up = turn(E, P, 0, -9), down = turn(E, P, 0, 9);
  near(far(up), far(E)); near(far(down), far(E));
  assert.ok(up.at[2] - up.to[2] > 0.999 * far(E) && down.at[2] - down.to[2] < -0.999 * far(E));
  // From the pole one can still come back the way one went.
  const back = turn(up, P, 0, 9);
  assert.ok(back.at[2] < back.to[2]);
});
test("zooming never passes through what is under the pointer, and has an end", () => {
  let e = E;
  for (let i = 0; i < 200; i++) e = zoom(e, P, 0.8);
  near(far(e), 0.05);
  const d = Math.hypot(...P.map((v, k) => v - e.at[k])), way = E.at.map((v, k) => (v - P[k]) * (e.at[k] - P[k])).reduce((a, b) => a + b);
  assert.ok(d > 0 && way > 0);
});
test("a glide goes round the model by the short way and ends exactly", () => {
  const a: Eye = { at: [100, -1, 0], to: [0, 0, 0] }, b: Eye = { at: [-100, -1, 0], to: [0, 0, 0] };
  for (let k = 0; k <= 1; k += 0.1) assert.ok(far(glide(a, b, k)) > 99);
  assert.ok(glide(a, b, 0.5).at[1] < -99);
  assert.deepEqual(glide(a, b, 1), b);
  const s = glide(E, b, 0);
  s.at.forEach((v, k) => near(v, E.at[k]));
  near(ease(0), 0); near(ease(1), 1);
  // Two short frames do as much as one long one.
  near(1 - (1 - soft(8)) ** 2, soft(16));
});
test("a drawing glides about one fixed place", () => {
  const a = { x: 0, y: 0, k: 1 }, b = { x: 30, y: -10, k: 4 }, on = (v: typeof a, p: number) => (p - v.x) * v.k;
  // The point that both views show at one place of the window.
  const still = (b.x * b.k - a.x * a.k) / (b.k - a.k);
  for (const k of [0, 0.3, 0.8, 1]) near(on(glideFlat(a, b, k), still), on(a, still));
  assert.deepEqual(glideFlat(a, b, 1), b);
  near(glideFlat(a, { ...a, x: 10 }, 0.5).x, 5);
});
test("framed, and held inside the room between the panels", () => {
  const r = { x0: 300, y0: 100, x1: 1000, y1: 700 };
  assert.ok(framed([[400, 200], [800, 600]], r));
  assert.ok(!framed([[200, 200], [800, 600]], r));
  assert.ok(!framed([[500, 300], [520, 320]], r));
  assert.deepEqual(pin([500, 300], r, 20), { at: [500, 300], off: false });
  assert.deepEqual(pin([0, 900], r, 20), { at: [320, 680], off: true });
});
