/** The edges of the part as they look from the sketch, to see and to take over. */
import * as G from "../draft/geom.ts";
import type { P } from "../draft/geom.ts";
import { geo, rule, type G3, type Geo, type Plane, type Rule } from "./model.ts";

/** One edge from end to end. `on` when it lies in the plane of the sketch. */
export type Edge = { pts: P[]; shut: boolean; on: boolean };

/** The edge pieces in the mesh the view draws: two corners each. */
export function pieces(data: ArrayBuffer): Float32Array {
  const n = new Uint32Array(data), f = new Float32Array(data), out: Float32Array[] = [];
  let size = 0;
  for (let p = 0, at = 1; p < n[0]; p++) { const c = n[at], e = n[at + 1]; at += 2 + c * 6; const l = f.subarray(at, at + e * 6); out.push(l); size += l.length; at += e * 7 + c / 3; }
  const all = new Float32Array(size); let i = 0;
  for (const l of out) { all.set(l, i); i += l.length; }
  return all;
}
/** Where the triangles of the mesh cross a plane, as pieces of line. */
export function crossing(data: ArrayBuffer, plane: Plane): Float32Array {
  const n = new Uint32Array(data), f = new Float32Array(data), out: number[] = [];
  for (let p = 0, at = 1; p < n[0]; p++) {
    const c = n[at], e = n[at + 1]; at += 2;
    for (let t = at; t < at + c * 3; t += 9) {
      const h = [0, 3, 6].map((k) => { const d = dot(f, t + k, plane.at, plane.n); return Math.abs(d) < 1e-4 ? 0 : d; }), cut: number[][] = [];
      // A corner on the plane counts as above it, so that an edge that lies in it is found once.
      for (const [i, j] of [[0, 1], [1, 2], [2, 0]]) if (h[i] >= 0 !== h[j] >= 0) { const k = h[i] / (h[i] - h[j]); cut.push([0, 1, 2].map((x) => f[t + i * 3 + x] + (f[t + j * 3 + x] - f[t + i * 3 + x]) * k)); }
      if (cut.length === 2) out.push(...cut[0], ...cut[1]);
    }
    at += c * 6 + e * 7 + c / 3;
  }
  return new Float32Array(out);
}
const dot = (a: ArrayLike<number>, i: number, o: G3, u: G3) => (a[i] - o[0]) * u[0] + (a[i + 1] - o[1]) * u[1] + (a[i + 2] - o[2]) * u[2];

/** Flattens the pieces onto the plane and joins what runs on smoothly. */
export function edges(all: Float32Array, plane: Plane, most = 60_000): Edge[] {
  const at: P[] = [], ids = new Map<string, number>(), next: number[][] = [], known = new Map<string, boolean>();
  const spot = (p: P) => { const k = `${Math.round(p[0] * 1e3)},${Math.round(p[1] * 1e3)}`; let i = ids.get(k); if (i === undefined) { ids.set(k, (i = at.length)); at.push(p); next.push([]); } return i; };
  for (let i = 0; i < Math.min(all.length, most * 6); i += 6) {
    const a = spot([dot(all, i, plane.at, plane.x), dot(all, i, plane.at, plane.y)]), b = spot([dot(all, i + 3, plane.at, plane.x), dot(all, i + 3, plane.at, plane.y)]);
    if (a === b) continue;
    const on = Math.abs(dot(all, i, plane.at, plane.n)) < 0.002 && Math.abs(dot(all, i + 3, plane.at, plane.n)) < 0.002, k = a < b ? `${a},${b}` : `${b},${a}`, old = known.get(k);
    if (old === undefined) { next[a].push(b); next[b].push(a); }
    known.set(k, on || !!old);
  }
  const lies = (a: number, b: number) => known.get(a < b ? `${a},${b}` : `${b},${a}`)!, used = new Set<string>(), key = (a: number, b: number) => (a < b ? `${a},${b}` : `${b},${a}`);
  // Smooth: only two pieces meet there, nearly straight on, and both in the plane or both not.
  const on = (a: number, b: number): number => { const l = next[b]; if (l.length !== 2) return -1; const c = l[0] === a ? l[1] : l[0], u = G.unit(G.sub(at[b], at[a])), v = G.unit(G.sub(at[c], at[b])); return G.dot(u, v) > 0.86 && lies(a, b) === lies(b, c) ? c : -1; };
  const out: Edge[] = [];
  for (let a = 0; a < at.length; a++) for (const b of next[a]) {
    if (used.has(key(a, b))) continue;
    used.add(key(a, b));
    const l = [a, b]; let shut = false;
    for (const ahead of [true, false]) for (;;) {
      const [p, q] = ahead ? [l[l.length - 2], l[l.length - 1]] : [l[1], l[0]], c = on(p, q);
      if (c < 0) break;
      if (used.has(key(q, c))) { shut ||= c === (ahead ? l[0] : l[l.length - 1]) || l[0] === l[l.length - 1]; break; }
      used.add(key(q, c));
      if (ahead) l.push(c); else l.unshift(c);
    }
    if (l.length > 3 && l[0] === l[l.length - 1]) { l.pop(); shut = true; }
    out.push({ pts: l.map((i) => at[i]), shut, on: lies(a, b) });
  }
  return out;
}

/** The edge as sketch geometry, held in place: a line, a circle, an arc, or a smooth curve through its corners. */
export function take(e: Edge, fresh: (kind: string) => string): { geo: Geo; rule: Rule } {
  const l = e.pts, a = l[0], b = l[l.length - 1], r4 = (p: P): P => [+p[0].toFixed(4), +p[1].toFixed(4)];
  const made = (() => {
    if (!e.shut && l.every((p) => Math.abs(G.cross(G.unit(G.sub(b, a)), G.sub(p, a))) < 0.004)) return geo(fresh("line"), "line", [r4(a), r4(b)]);
    const c = G.arc3(a, l[Math.floor(l.length / (e.shut ? 3 : 2))], e.shut ? l[Math.floor((l.length * 2) / 3)] : b);
    if (c && l.length > 3 && l.every((p) => Math.abs(G.dist(p, c.c) - c.r) < 0.004 + c.r * 2e-4)) {
      if (e.shut) return geo(fresh("circle"), "circle", [r4(c.c)], +c.r.toFixed(4));
      // Anticlockwise, whichever way the edge was followed.
      const ahead = G.cross(G.sub(l[1], a), G.sub(l[2], l[1])) > 0;
      return geo(fresh("arc"), "arc", ahead ? [r4(c.c), r4(a), r4(b)] : [r4(c.c), r4(b), r4(a)], +c.r.toFixed(4));
    }
    const step = Math.max(1, Math.ceil(l.length / 24)), some = l.filter((_, i) => i % step === 0 || (!e.shut && i === l.length - 1)).map(r4);
    return { ...geo(fresh("spline"), "spline", some), closed: e.shut && some.length > 2 };
  })();
  return { geo: made, rule: rule("fixed", [made.id]) };
}
/** The edge under a place; one in the plane of the sketch comes first. */
export function edgeAt(list: Edge[], p: P, tol: number): Edge | undefined {
  let best: Edge | undefined, d = tol;
  for (const e of list) for (let i = e.shut ? 0 : 1; i < e.pts.length; i++) { const x = G.nearSeg({ k: "l", a: e.pts[(i + e.pts.length - 1) % e.pts.length], b: e.pts[i] }, p).d - (e.on ? tol * 0.4 : 0); if (x < d) { d = x; best = e; } }
  return best;
}
