/** What can be measured between and on faces, edges and corners. */
import { area, circle, dot, len, run, type Spot, type V3 } from "./spots.ts";

export type Fact = { label: string; value: number; unit: "mm" | "mm²" | "°"; /** True to a few percent, not exact. */ about?: boolean };
/** A direction through a point: the axis of something round, or a straight edge. */
export type Line = { p: V3; n: V3; r: number | null };

/** What a pick is on the exact shape. `size` is its area or length, `other` a cone's half angle or the radius of a ring. */
export type Truth = { kind: "flat" | "cylinder" | "cone" | "sphere" | "torus" | "line" | "circle" | "corner" | "free"; at: V3; axis: V3; r: number | null; other: number | null; size: number | null; /** The mesh runs several faces into one: this is the one clicked, and `size` is that of all. */ among?: boolean };

export const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const add = (a: V3, b: V3, k = 1): V3 => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
export const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const unit = (a: V3): V3 => { const l = len(a) || 1; return [a[0] / l, a[1] / l, a[2] / l]; };
const at = (l: Float32Array, i: number): V3 => [l[i * 3], l[i * 3 + 1], l[i * 3 + 2]];

const kept = new WeakMap<Float32Array, Line | null>();
/** The axis and radius of a round face: a hole, a shaft or part of one. */
export function roundOf(pts: Float32Array): Line | null {
  const old = kept.get(pts);
  if (old !== undefined) return old;
  const r = fit(pts);
  kept.set(pts, r);
  return r;
}
function fit(pts: Float32Array): Line | null {
  const n = pts.length / 9, step = Math.max(1, Math.floor(n / 400)), ns: V3[] = [];
  for (let i = 0; i < n; i += step) { const a = at(pts, i * 3), w = cross(sub(at(pts, i * 3 + 1), a), sub(at(pts, i * 3 + 2), a)); if (len(w) > 1e-9) ns.push(unit(w)); }
  // Every way it faces is square to the axis: the two that differ most settle it.
  const a = ns[0];
  if (!a) return null;
  const b = ns.reduce((x, y) => (len(cross(a, y)) > len(cross(a, x)) ? y : x)), z = cross(a, b);
  if (len(z) < 0.05) return null;
  const n1 = unit(z);
  if (ns.some((v) => Math.abs(dot(v, n1)) > 0.02)) return null;
  // Points on it, seen along the axis, lie on a circle.
  const u = a, v = cross(n1, u), seen: [number, number][] = [];
  for (let i = 0; i < pts.length / 3; i += step) { const p = at(pts, i); seen.push([dot(p, u), dot(p, v)]); }
  let sx = 0, sy = 0;
  for (const [x, y] of seen) { sx += x; sy += y; }
  const mx = sx / seen.length, my = sy / seen.length;
  let xx = 0, yy = 0, xy = 0, xz = 0, yz = 0;
  for (const [x0, y0] of seen) { const x = x0 - mx, y = y0 - my, q = x * x + y * y; xx += x * x; yy += y * y; xy += x * y; xz += x * q; yz += y * q; }
  const det = xx * yy - xy * xy;
  if (Math.abs(det) < 1e-12) return null;
  const cx = (xz * yy - yz * xy) / (2 * det), cy = (yz * xx - xz * xy) / (2 * det), ds = seen.map(([x, y]) => Math.hypot(x - mx - cx, y - my - cy)), r = Math.max(...ds);
  if (ds.some((d) => Math.abs(d - r) > r * 0.01 + 0.01)) return null;
  // On the axis, halfway along the face.
  let lo = Infinity, hi = -Infinity;
  for (let i = 0; i < pts.length / 3; i++) { const h = dot(at(pts, i), n1); lo = Math.min(lo, h); hi = Math.max(hi, h); }
  const p = add(add(add([0, 0, 0], u, mx + cx), v, my + cy), n1, (lo + hi) / 2);
  return { p, n: n1, r };
}
/** The line something stands for: a hole's axis, a circle's axis, or a straight edge. */
export function lineOf(s: Spot, t?: Truth | null): Line | null {
  if (t && s.kind !== "corner") return t.kind === "cylinder" || t.kind === "circle" ? { p: t.at, n: t.axis, r: t.r } : t.kind === "cone" || t.kind === "torus" ? { p: t.at, n: t.axis, r: 0 } : t.kind === "line" ? { p: t.at, n: t.axis, r: null } : null;
  if (s.kind === "corner") return null;
  if (s.kind === "face") return s.flat ? null : roundOf(s.pts);
  const c = circle(s.pts);
  if (c) return { p: c.mid, n: c.axis, r: c.r };
  return straight(s) ? { p: s.p, n: unit(s.n), r: null } : null;
}
const straight = (s: Spot) => { for (let i = 0; i < s.pts.length / 3; i++) if (len(cross(sub(at(s.pts, i), s.p), unit(s.n))) > 0.01) return false; return true; };

/** Between two endless lines, and the angle between them. */
export function lines(a: Line, b: Line): { apart: number; angle: number } {
  const w = cross(a.n, b.n), l = len(w), d = sub(b.p, a.p), angle = (Math.asin(Math.min(1, l)) * 180) / Math.PI;
  return { angle, apart: l < 1e-4 ? len(cross(d, a.n)) : Math.abs(dot(d, w)) / l };
}

/** The point of a triangle (or a line, or a point) nearest to `p`. */
function nearest(p: V3, a: V3, b: V3, c: V3): V3 {
  const ab = sub(b, a), ac = sub(c, a), ap = sub(p, a), d1 = dot(ab, ap), d2 = dot(ac, ap);
  if (d1 <= 0 && d2 <= 0) return a;
  const bp = sub(p, b), d3 = dot(ab, bp), d4 = dot(ac, bp);
  if (d3 >= 0 && d4 <= d3) return b;
  const vc = d1 * d4 - d3 * d2;
  if (vc <= 0 && d1 >= 0 && d3 <= 0) return add(a, ab, d1 / (d1 - d3 || 1));
  const cp = sub(p, c), d5 = dot(ab, cp), d6 = dot(ac, cp);
  if (d6 >= 0 && d5 <= d6) return c;
  const vb = d5 * d2 - d1 * d6;
  if (vb <= 0 && d2 >= 0 && d6 <= 0) return add(a, ac, d2 / (d2 - d6 || 1));
  const va = d3 * d6 - d5 * d4;
  if (va <= 0 && d4 - d3 >= 0 && d5 - d6 >= 0) return add(b, sub(c, b), (d4 - d3) / (d4 - d3 + (d5 - d6) || 1));
  const k = 1 / (va + vb + vc || 1);
  return add(add(a, ab, vb * k), ac, vc * k);
}
function segments(p: V3, q: V3, r: V3, s: V3): [V3, V3] {
  const d1 = sub(q, p), d2 = sub(s, r), w = sub(p, r), a = dot(d1, d1), e = dot(d2, d2), f = dot(d2, w), hold = (v: number) => Math.max(0, Math.min(1, v));
  if (a < 1e-12) return [p, add(r, d2, e < 1e-12 ? 0 : hold(f / e))];
  const c = dot(d1, w);
  if (e < 1e-12) return [add(p, d1, hold(-c / a)), r];
  const b = dot(d1, d2), den = a * e - b * b;
  let t = den > 1e-12 ? hold((b * f - c * e) / den) : 0, u = (b * t + f) / e;
  if (u < 0) { u = 0; t = hold(-c / a); } else if (u > 1) { u = 1; t = hold((b - c) / a); }
  return [add(p, d1, t), add(r, d2, u)];
}
const size = (s: Spot) => (s.kind === "face" ? 3 : s.kind === "edge" ? 2 : 1);
/** The closest two picks come, and where. Very fine ones are sampled, and the answer says so. */
export function closest(a: Spot, b: Spot): { d: number; from: V3; to: V3; about: boolean } {
  const na = size(a), nb = size(b), ca = a.pts.length / 3 / na, cb = b.pts.length / 3 / nb, MOST = 1.5e6;
  const thin = Math.max(1, Math.ceil(Math.sqrt((ca * cb) / MOST))), get = (s: Spot, n: number, i: number) => Array.from({ length: n }, (_, k) => at(s.pts, i * n + k));
  let best = { d: Infinity, from: a.p, to: b.p, about: thin > 1 };
  const put = (p: V3, q: V3) => { const d = len(sub(p, q)); if (d < best.d) best = { d, from: p, to: q, about: thin > 1 }; };
  const others: { l: V3[]; mid: V3; r: number }[] = [];
  const round = (l: V3[]) => { const mid = l.reduce((x, y) => add(x, y, 1 / l.length), [0, 0, 0] as V3); return { l, mid, r: Math.max(...l.map((p) => len(sub(p, mid)))) }; };
  for (let j = 0; j < cb; j += thin) others.push(round(get(b, nb, j)));
  for (let i = 0; i < ca; i += thin) {
    const A = round(get(a, na, i));
    for (const B of others) {
      if (len(sub(A.mid, B.mid)) - A.r - B.r >= best.d) continue;
      const tri = (l: V3[]): [V3, V3, V3] => [l[0], l[1] ?? l[0], l[2] ?? l[0]];
      for (const p of A.l) put(p, nearest(p, ...tri(B.l)));
      for (const p of B.l) put(nearest(p, ...tri(A.l)), p);
      if (na > 1 && nb > 1) for (let x = 0; x < (na === 3 ? 3 : 1); x++) for (let y = 0; y < (nb === 3 ? 3 : 1); y++) put(...segments(A.l[x], A.l[(x + 1) % na], B.l[y], B.l[(y + 1) % nb]));
    }
  }
  return best;
}

/** The place on a surface or curve nearest to `p`; null for one with no formula here. */
function onto(p: V3, t: Truth): V3 | null {
  const d = sub(p, t.at), h = dot(d, t.axis), foot = add(t.at, t.axis, h), out = sub(p, foot), l = len(out);
  if (t.kind === "corner") return t.at;
  if (t.kind === "flat") return add(p, t.axis, -h);
  if (t.kind === "line") return foot;
  if (t.kind === "sphere") return len(d) ? add(t.at, d, t.r! / len(d)) : null;
  if (!l) return null;
  if (t.kind === "cylinder") return add(foot, out, t.r! / l);
  if (t.kind === "circle") return add(t.at, out, t.r! / l);
  if (t.kind === "torus") { const m = add(t.at, out, t.other! / l), v = sub(p, m), k = len(v); return k ? add(m, v, t.r! / k) : null; }
  return null;
}
/** How far the middles of a pick's facets lie from its true surface. */
function sag(s: Spot, t: Truth): number {
  const n = size(s), c = s.pts.length / 3 / n, step = Math.max(1, Math.floor(c / 500));
  let most = 0;
  for (let i = 0; i < c; i += step) {
    const l = Array.from({ length: n }, (_, k) => at(s.pts, i * n + k)), mids = n === 3 ? [...l.map((p, k) => add(p, sub(l[(k + 1) % 3], p), 0.5)), l.reduce((x, y) => add(x, y, 1 / 3), [0, 0, 0] as V3)] : [add(l[0], sub(l[1] ?? l[0], l[0]), 0.5)];
    for (const m of mids) { const p = onto(m, t); if (p) most = Math.max(most, len(sub(p, m))); }
  }
  return most;
}
/** The closest points found on two meshes, moved onto the true surfaces. Null when that leads off what was picked. */
export function settle(from: V3, to: V3, a: Spot, b: Spot, ta: Truth, tb: Truth): { d: number; from: V3; to: V3 } | null {
  // Flat and straight things are true on the mesh already, up to their very ends.
  const plain = (t: Truth) => t.kind === "flat" || t.kind === "line" || t.kind === "corner", found = len(sub(from, to));
  if (plain(ta) && plain(tb)) return { d: found, from, to };
  if (ta.among || tb.among) return null;
  let p: V3 | null = from, q: V3 | null = to;
  for (let i = 0; i < 200; i++) {
    const was: V3 = p;
    p = onto(q, ta);
    q = p && onto(p, tb);
    if (!p || !q) return null;
    if (len(sub(p, was)) > 1e-9) continue;
    // A true surface goes on past the end of a face, and a closest place there is not on the pick.
    const sa = sag(a, ta) * 1.5 + 1e-3, sb = sag(b, tb) * 1.5 + 1e-3, d = len(sub(p, q)), here = (p: V3): Spot => ({ key: "", kind: "corner", part: 0, p, n: [0, 0, 1], pts: new Float32Array(p), flat: false });
    return Math.abs(d - found) <= sa + sb && closest(here(p), a).d <= sa && closest(here(q), b).d <= sb ? { d, from: p, to: q } : null;
  }
  return null;
}

/** What to say about what is chosen: from the exact shape for each one it is known of, else from the mesh. */
export function facts(l: Spot[], truth: (Truth | null)[] = []): Fact[] {
  const out: Fact[] = [], put = (label: string, value: number, unit: Fact["unit"], about = false) => out.push({ label, value, unit, ...(about && { about }) });
  if (l.length === 1) {
    const s = l[0], t = truth[0];
    if (s.kind === "corner") return [];
    if (t) {
      put(s.kind === "face" ? "Area" : "Length", t.size ?? (s.kind === "face" ? area(s.pts) : run(s.pts)), s.kind === "face" ? "mm²" : "mm", t.size === null);
      const here = t.among ? " here" : "";
      if (t.r !== null) { put(`Radius${here}`, t.r, "mm"); if (t.kind !== "torus") put("Diameter", t.r * 2, "mm"); }
      if (t.kind === "torus") put("Ring radius", t.other!, "mm");
      if (t.kind === "cone") put("Cone angle", t.other! * 2, "°");
      return out;
    }
    if (s.kind === "face") {
      put("Area", area(s.pts), "mm²");
      const r = s.flat ? null : roundOf(s.pts);
      if (r) { put("Radius", r.r!, "mm"); put("Diameter", r.r! * 2, "mm"); }
      return out;
    }
    const c = circle(s.pts);
    put("Length", run(s.pts), "mm");
    if (c) { put("Radius", c.r, "mm"); put("Diameter", c.r * 2, "mm"); }
    return out;
  }
  const unsure = truth.some((t) => t && t.size === null);
  if (l.every((s) => s.kind === "edge")) put("Length", l.reduce((n, s, i) => n + (truth[i]?.size ?? run(s.pts)), 0), "mm", unsure);
  else if (l.every((s) => s.kind === "face")) put("Area", l.reduce((n, s, i) => n + (truth[i]?.size ?? area(s.pts)), 0), "mm²", unsure);
  if (l.length !== 2) return out;
  const [ta, tb] = truth, c = closest(l[0], l[1]), true2 = ta && tb ? settle(c.from, c.to, l[0], l[1], ta, tb) : null;
  // Two curved things are measured between their facets when no better is known.
  if (c.d > 0.005) put("Closest", true2?.d ?? c.d, "mm", !true2 && (c.about || [ta, tb].some((t) => t && !["flat", "line", "corner"].includes(t.kind))));
  const mend = (s: Spot, t?: Truth | null): Spot => (t && (t.kind === "corner" || t.kind === "flat") ? { ...s, p: t.at, n: t.kind === "flat" ? t.axis : s.n } : s);
  const a = mend(l[0], ta), b = mend(l[1], tb), flat = (s: Spot) => s.kind === "face" && s.flat, A = lineOf(a, ta), B = lineOf(b, tb), DEG = 180 / Math.PI;
  if (flat(a) && flat(b)) {
    const c = Math.max(-1, Math.min(1, dot(a.n, b.n)));
    if (Math.abs(c) > 0.9999) { put("Apart", Math.abs(dot(sub(b.p, a.p), a.n)), "mm"); return out; }
    put("Angle", 180 - Math.acos(c) * DEG, "°");
  } else if (A && B) {
    const { apart, angle } = lines(A, B), round = A.r !== null && B.r !== null;
    if (angle > 0.05) put("Angle", angle, "°");
    put(round ? "Centre to centre" : A.r !== null || B.r !== null ? "Edge to axis" : "Apart", apart, "mm");
  } else if ((flat(a) && B) || (flat(b) && A)) {
    const f = flat(a) ? a : b, L = (flat(a) ? B : A)!, angle = Math.asin(Math.min(1, Math.abs(dot(f.n, L.n)))) * DEG;
    if (angle < 0.05) put(L.r !== null ? "Axis to face" : "Edge to face", Math.abs(dot(sub(L.p, f.p), f.n)), "mm"); else put("Angle", angle, "°");
  } else if (a.kind === "corner" && b.kind === "corner") { sub(b.p, a.p).forEach((v, k) => put("XYZ"[k], Math.abs(v), "mm")); }
  else if (a.kind === "corner" || b.kind === "corner") {
    const c = a.kind === "corner" ? a : b, o = c === a ? b : a, L = c === a ? B : A;
    if (flat(o)) put("Corner to face", Math.abs(dot(sub(c.p, o.p), o.n)), "mm"); else if (L && L.r !== null) put("Corner to axis", len(cross(sub(c.p, L.p), L.n)), "mm");
  }
  return out;
}

// ---- Colours over the whole surface ----

export type Map3 = "draft" | "curve";
/** The angle of each corner's surface to the way a mould opens, in degrees: below zero it cannot come out. */
export function draftOf(normals: Float32Array, pull: V3): Float32Array {
  const p = unit(pull), out = new Float32Array(normals.length / 3);
  for (let i = 0; i < out.length; i++) out[i] = Math.asin(Math.max(-1, Math.min(1, normals[i * 3] * p[0] + normals[i * 3 + 1] * p[1] + normals[i * 3 + 2] * p[2]))) * (180 / Math.PI);
  return out;
}
/** How tightly the surface bends at each triangle, as one over the smallest radius, 1/mm. */
export function bendOf(pos: Float32Array, normals: Float32Array): Float32Array {
  const out = new Float32Array(pos.length / 3);
  for (let t = 0; t < pos.length; t += 9) {
    let k = 0;
    for (let e = 0; e < 3; e++) {
      const i = t + e * 3, j = t + ((e + 1) % 3) * 3, d = Math.hypot(pos[i] - pos[j], pos[i + 1] - pos[j + 1], pos[i + 2] - pos[j + 2]);
      if (d > 1e-6) k = Math.max(k, Math.hypot(normals[i] - normals[j], normals[i + 1] - normals[j + 1], normals[i + 2] - normals[j + 2]) / d);
    }
    out[t / 3] = out[t / 3 + 1] = out[t / 3 + 2] = k;
  }
  return out;
}
